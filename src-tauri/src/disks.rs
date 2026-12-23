//! The Drives page: temperature and health of every drive, as read by smartctl
//! (GPL-2.0, <https://www.smartmontools.org>). Tabesh ships none of it: when
//! the user asks, Windows' package manager installs it.
//!
//! Reading SMART needs an administrator, so an elevated copy of Tabesh
//! (`--disks`) does it and hands the reports to the running launcher through a
//! piece of shared memory. It ends with the launcher.

use crate::windows::{self, wide};
use crate::{http, updater};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::null;
use std::sync::atomic::{fence, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::update::parse_sha256;
use tabesh_core::{Hive, System};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

/// The publisher's installer and its hash, as in the winget-pkgs manifest.
const SETUP_URL: &str = "https://github.com/smartmontools/smartmontools/releases/download/RELEASE_7_5/smartmontools-7.5.win32-setup.exe";
const SETUP_SHA256: &str =
    "sha256:896337fcc253220614cf8cdbd5cf2321c5aa326a37a04160a672a281e6104c70";

const BYTES: usize = 1 << 20;
const WORDS: usize = BYTES / 4;
/// The counter (odd while writing), the length, then the text.
const HEADER: usize = 2;
/// Between readings, in milliseconds.
const PAUSE: u32 = 10_000;

/// The shared words; mapped for the rest of the process's life.
struct Table(&'static [AtomicU32]);

impl Table {
    fn map(create: bool) -> Option<Self> {
        let name = wide("Local\\TabeshDisks");
        // SAFETY: a NUL-terminated name; the handle and view are checked. The
        // view is never unmapped, so the slice stays valid, and every access
        // to it is atomic.
        unsafe {
            let mapping = if create {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    null(),
                    PAGE_READWRITE,
                    0,
                    BYTES as u32,
                    name.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr())
            };
            if mapping.is_null() {
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, BYTES);
            if view.Value.is_null() {
                CloseHandle(mapping);
                return None;
            }
            Some(Self(std::slice::from_raw_parts(view.Value.cast(), WORDS)))
        }
    }

    fn write(&self, data: &[u8]) {
        if data.len() > (WORDS - HEADER) * 4 {
            return;
        }
        let counter = self.0[0].load(Ordering::Relaxed) | 1;
        self.0[0].store(counter, Ordering::Relaxed);
        fence(Ordering::Release);
        self.0[1].store(data.len() as u32, Ordering::Relaxed);
        for (word, chunk) in self.0[HEADER..].iter().zip(data.chunks(4)) {
            let mut bytes = [0; 4];
            bytes[..chunk.len()].copy_from_slice(chunk);
            word.store(u32::from_le_bytes(bytes), Ordering::Relaxed);
        }
        self.0[0].store(counter.wrapping_add(1), Ordering::Release);
    }

    /// The counter and text of the last finished write.
    fn read(&self) -> Option<(u32, Vec<u8>)> {
        let counter = self.0[0].load(Ordering::Acquire);
        if counter == 0 || counter & 1 != 0 {
            return None;
        }
        let length = (self.0[1].load(Ordering::Relaxed) as usize).min((WORDS - HEADER) * 4);
        let mut data: Vec<u8> = self.0[HEADER..HEADER + length.div_ceil(4)]
            .iter()
            .flat_map(|word| word.load(Ordering::Relaxed).to_le_bytes())
            .collect();
        data.truncate(length);
        fence(Ordering::Acquire);
        (self.0[0].load(Ordering::Relaxed) == counter).then_some((counter, data))
    }
}

/// Where the installer puts smartctl. Asked of the registry, which only an
/// administrator can change, because the elevated reader runs what it finds.
fn smartctl() -> Option<PathBuf> {
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
    const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall\smartmontools";
    let read = |key: &str, value: &str| windows::WinSystem.registry(Hive::LocalMachine, key, value);
    // An earlier installation may be anywhere; the installer is 32-bit, so
    // Windows files its entry under WOW6432Node.
    [
        read(&format!(r"SOFTWARE\WOW6432Node\{UNINSTALL}"), "InstallLocation"),
        read(&format!(r"SOFTWARE\{UNINSTALL}"), "InstallLocation"),
        read(WINDOWS, "ProgramFilesDir").map(|folder| format!(r"{folder}\smartmontools")),
        read(WINDOWS, "ProgramFilesDir (x86)").map(|folder| format!(r"{folder}\smartmontools")),
    ]
    .into_iter()
    .flatten()
    .map(|folder| PathBuf::from(folder.trim_matches('"')).join(r"bin\smartctl.exe"))
    .find(|path| path.is_file())
}

/// smartctl's report. Its exit code flags the drive's state, so only the text
/// says whether it worked.
fn report(arguments: &[&str]) -> Option<Value> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(smartctl()?)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    serde_json::from_slice(&output.stdout).ok()
}

/// One full report per drive. A sleeping drive is not woken: its previous
/// report is kept.
fn read_drives(previous: &[(String, Value)]) -> Vec<(String, Value)> {
    let Some(scan) = report(&["--scan-open", "--json"]) else {
        return Vec::new();
    };
    let drives = scan["devices"].as_array().cloned().unwrap_or_default();
    drives
        .iter()
        .filter_map(|drive| {
            let name = drive["name"].as_str()?.to_string();
            let kind = drive["type"].as_str()?;
            let found = report(&["-a", "--json", "--nocheck=standby", "-d", kind, &name])?;
            if found.get("model_name").is_none() {
                return previous.iter().find(|(known, _)| *known == name).cloned();
            }
            Some((name, found))
        })
        .collect()
}

/// The elevated reader itself.
pub fn run(launcher: u32) {
    // SAFETY: no preconditions; the handle is checked and closed.
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, launcher) };
    if parent.is_null() {
        return;
    }
    if let Some(table) = Table::map(false) {
        let mut drives = Vec::new();
        loop {
            drives = read_drives(&drives);
            let reports: Vec<&Value> = drives.iter().map(|(_, report)| report).collect();
            if let Ok(text) = serde_json::to_vec(&reports) {
                table.write(&text);
            }
            // SAFETY: a live process handle.
            if unsafe { WaitForSingleObject(parent, PAUSE) } != WAIT_TIMEOUT {
                break;
            }
        }
    }
    // SAFETY: opened above.
    unsafe { CloseHandle(parent) };
}

/// The launcher's side.
fn table() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE.get_or_init(|| Table::map(true)).as_ref()
}

/// The last counter seen and when it changed.
static BEAT: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));

#[derive(Serialize)]
pub struct View {
    installed: bool,
    /// Whether a reader is delivering.
    live: bool,
    drives: Value,
}

#[tauri::command]
pub fn disks_view() -> View {
    let mut live = false;
    let mut drives = Value::Null;
    if let Some((counter, data)) = table().and_then(Table::read) {
        let mut last = BEAT.lock().unwrap_or_else(PoisonError::into_inner);
        if counter != last.0 {
            *last = (counter, Some(Instant::now()));
        }
        // Many or slow drives take a while each round.
        live = last
            .1
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60));
        drives = serde_json::from_slice(&data).unwrap_or_default();
    }
    View {
        installed: smartctl().is_some(),
        live,
        drives,
    }
}

/// Installs smartmontools with Windows' package manager and, where that does
/// not work, with its publisher's installer.
#[tauri::command]
pub async fn disks_install() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        if smartctl().is_some() {
            return Ok(());
        }
        let done = Command::new("winget")
            .args(["install", "--id", "smartmontools.smartmontools", "--exact"])
            // Without this a broken Microsoft Store source stops the install.
            .args(["--source", "winget", "--silent"])
            .args(["--accept-package-agreements", "--accept-source-agreements"])
            .status();
        if smartctl().is_some() {
            return Ok(());
        }
        let winget = match done {
            Ok(status) => format!("winget 0x{:08X}", status.code().unwrap_or(-1)),
            Err(_) => "no winget".to_string(),
        };
        download_and_install().map_err(|error| format!("disks_install:{winget}, {error}"))
    })
    .await
    .map_err(|error| format!("disks_install:{error}"))?
}

fn download_and_install() -> Result<(), String> {
    let file = http::get(SETUP_URL, 20 << 20, |_| {})?;
    if updater::sha256(&file) != parse_sha256(SETUP_SHA256) {
        return Err("the download was damaged".into());
    }
    let folder = std::env::temp_dir().join("Tabesh-smartmontools");
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let setup = folder.join("smartmontools-setup.exe");
    fs::write(&setup, file).map_err(|error| error.to_string())?;
    windows::launch_elevated(&setup, "/S").map_err(|code| format!("launch {code}"))?;
    for _ in 0..180 {
        thread::sleep(Duration::from_secs(1));
        if smartctl().is_some() {
            // The rest of its files follow right behind.
            thread::sleep(Duration::from_secs(3));
            return Ok(());
        }
    }
    Err("the installer did not finish".into())
}

/// Starts the reader; Windows asks the user first.
#[tauri::command]
pub async fn disks_read() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        // Created before the reader, which only opens it.
        let before = table().ok_or("disks_read")?.read().map(|(counter, _)| counter);
        let program = std::env::current_exe().map_err(|_| "disks_read")?;
        let parameters = format!("--disks {}", std::process::id());
        windows::launch_elevated(&program, &parameters)
            .map_err(|code| format!("launch_failed:{code}"))?;
        for _ in 0..120 {
            thread::sleep(Duration::from_millis(500));
            if table()
                .and_then(Table::read)
                .is_some_and(|(counter, _)| Some(counter) != before)
            {
                return Ok(());
            }
        }
        Err("disks_read".to_string())
    })
    .await
    .map_err(|_| "disks_read".to_string())?
}
