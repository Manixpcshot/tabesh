//! The Cleaner page: giving memory back, and emptying temporary files.

use crate::state::Shared;
use crate::windows::{self, wide};
use serde::Serialize;
use std::collections::HashSet;
use std::env;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
use tabesh_core::cleanup::{browser_caches, sweep, Tally};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};
use windows_sys::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
    SHERB_NOSOUND, SHQUERYRBINFO,
};

/// Smaller processes are not worth naming.
const NOTABLE: u64 = 20 << 20;
/// How often `always` looks, and how full memory must be for it to act.
const EVERY: Duration = Duration::from_secs(300);
const FULL: f64 = 0.7;

#[derive(Clone, Serialize)]
pub struct Cleaned {
    before: u64,
    after: u64,
    /// The programs that gave back the most, largest first.
    names: Vec<String>,
    automatic: bool,
    /// Local time, `HH:MM`.
    at: String,
}

static LAST: Mutex<Option<Cleaned>> = Mutex::new(None);
static TIMER: Mutex<Option<Instant>> = Mutex::new(None);

fn used_memory() -> u64 {
    windows::memory().map_or(0, |(used, _)| used)
}

/// Asks Windows to take back the memory programs are not using right now. They
/// get it back as they touch it; games are left alone.
fn trim(skip: &[u32], automatic: bool) -> Cleaned {
    let before = used_memory();
    let mut names = Vec::new();
    if let Ok(mut system) = sysinfo::System::new() {
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );
        let mut processes: Vec<_> = system.processes().values().collect();
        processes.sort_by_key(|process| std::cmp::Reverse(process.memory()));
        let mut seen = HashSet::new();
        for process in processes {
            let pid = process.pid().as_u32();
            if pid == std::process::id() || skip.contains(&pid) {
                continue;
            }
            // SAFETY: the handle is checked and closed; other users' and
            // protected processes simply refuse to open.
            let trimmed = unsafe {
                let handle = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                    0,
                    pid,
                );
                if handle.is_null() {
                    false
                } else {
                    let done = K32EmptyWorkingSet(handle) != 0;
                    CloseHandle(handle);
                    done
                }
            };
            if trimmed && process.memory() >= NOTABLE && names.len() < 12 {
                let name = process.name().to_string_lossy();
                let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
                if seen.insert(name.clone()) {
                    names.push(name);
                }
            }
        }
    }
    thread::sleep(Duration::from_millis(600));
    let done = Cleaned {
        before,
        after: used_memory(),
        names,
        automatic,
        at: windows::clock(),
    };
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(done.clone());
    done
}

fn game_pids(shared: &Shared) -> Vec<u32> {
    shared
        .games()
        .values()
        .flat_map(|game| game.pids.clone())
        .collect()
}

/// Called after each look at what is running.
pub fn automatic(shared: &Arc<Shared>, game_started: bool) {
    let choice = shared.preferences().ram_auto;
    let due = match choice.as_str() {
        "game" => game_started,
        "always" => {
            let mut last = TIMER.lock().unwrap_or_else(PoisonError::into_inner);
            let full = windows::memory()
                .is_some_and(|(used, total)| used as f64 >= total as f64 * FULL);
            let due = game_started || full && last.is_none_or(|at| at.elapsed() >= EVERY);
            if due {
                *last = Some(Instant::now());
            }
            due
        }
        _ => false,
    };
    if due {
        let shared = shared.clone();
        thread::spawn(move || {
            trim(&game_pids(&shared), true);
        });
    }
}

#[derive(Serialize)]
pub struct Ram {
    used: u64,
    total: u64,
    last: Option<Cleaned>,
}

#[tauri::command]
pub fn ram_view() -> Ram {
    let (used, total) = windows::memory().unwrap_or_default();
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Ram { used, total, last }
}

#[tauri::command]
pub async fn ram_clean(shared: tauri::State<'_, Arc<Shared>>) -> Result<(), String> {
    let skip = game_pids(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        trim(&skip, false);
    })
    .await
    .map_err(|_| "clean_failed".into())
}

struct Target {
    id: &'static str,
    folders: Vec<PathBuf>,
    wanted: fn(&str) -> bool,
    /// Files changed more recently than this may still be in use.
    age: Duration,
}

fn targets() -> Vec<Target> {
    let folder = |variable: &str, rest: &str| {
        env::var_os(variable)
            .map(PathBuf::from)
            .filter(|base| base.is_absolute())
            .map(|base| base.join(rest))
    };
    let local = |rest: &str| folder("LOCALAPPDATA", rest);
    let target = |id: &'static str,
                  folders: Vec<Option<PathBuf>>,
                  wanted: fn(&str) -> bool,
                  hours: u64| Target {
        id,
        folders: folders.into_iter().flatten().collect(),
        wanted,
        age: Duration::from_secs(hours * 3600),
    };
    let any: fn(&str) -> bool = |_| true;
    let open = running_programs();
    let browsers = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|base| base.is_absolute())
        .map(|base| browser_caches(&base, |program| open.contains(program)))
        .unwrap_or_default();
    vec![
        target("temp", vec![local("Temp")], any, 1),
        target("windows", vec![folder("SystemRoot", "Temp")], any, 1),
        target("dumps", vec![local("CrashDumps")], any, 0),
        target(
            "thumbnails",
            vec![local(r"Microsoft\Windows\Explorer")],
            |name| name.starts_with("thumbcache_") || name.starts_with("iconcache_"),
            0,
        ),
        target(
            "shaders",
            vec![
                local("D3DSCache"),
                local(r"NVIDIA\DXCache"),
                local(r"NVIDIA\GLCache"),
                local(r"AMD\DxCache"),
            ],
            any,
            0,
        ),
        target("browsers", browsers.into_iter().map(Some).collect(), any, 0),
    ]
}

/// The names of the running programs, in lower case.
fn running_programs() -> HashSet<String> {
    let Ok(mut system) = sysinfo::System::new() else {
        return HashSet::new();
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system
        .processes()
        .values()
        .map(|process| process.name().to_string_lossy().to_ascii_lowercase())
        .collect()
}

fn measure(target: &Target, remove: bool) -> Tally {
    let before = SystemTime::now() - target.age;
    let mut tally = Tally::default();
    for folder in &target.folders {
        tally += sweep(folder, before, target.wanted, remove);
    }
    tally
}

fn recycle_bin() -> Tally {
    // SAFETY: the structure is plain data and its size is given; a null path
    // means the bins of all drives.
    unsafe {
        let mut info: SHQUERYRBINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
        if SHQueryRecycleBinW(std::ptr::null(), &mut info) < 0 {
            return Tally::default();
        }
        let (bytes, files) = (info.i64Size, info.i64NumItems);
        Tally {
            bytes: bytes.max(0) as u64,
            files: files.max(0) as u64,
        }
    }
}

#[derive(Serialize)]
pub struct Found {
    id: &'static str,
    bytes: u64,
    files: u64,
}

#[derive(Serialize)]
pub struct Volume {
    name: String,
    free: u64,
    total: u64,
}

#[derive(Serialize)]
pub struct Scan {
    found: Vec<Found>,
    volumes: Vec<Volume>,
}

fn volumes() -> Vec<Volume> {
    (b'A'..=b'Z')
        .filter_map(|letter| {
            let name = format!("{}:", letter as char);
            let root = wide(format!("{name}\\"));
            let (mut free, mut total) = (0, 0);
            // SAFETY: a NUL-terminated path and valid out-pointers.
            let ok = unsafe {
                GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
            };
            (ok != 0 && total > 0).then_some(Volume { name, free, total })
        })
        .collect()
}

fn scan() -> Scan {
    let mut found: Vec<Found> = targets()
        .iter()
        .map(|target| (target.id, measure(target, false)))
        .chain([("recycle", recycle_bin())])
        .map(|(id, Tally { bytes, files })| Found { id, bytes, files })
        .collect();
    found.retain(|item| item.id != "windows" || item.files > 0);
    Scan {
        found,
        volumes: volumes(),
    }
}

#[tauri::command]
pub async fn temp_scan() -> Result<Scan, String> {
    tauri::async_runtime::spawn_blocking(scan)
        .await
        .map_err(|_| "clean_failed".into())
}

/// Empties the chosen places and answers with the bytes freed.
#[tauri::command]
pub async fn temp_clean(ids: Vec<String>) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let chosen = |id: &str| ids.iter().any(|wanted| wanted == id);
        let mut freed = targets()
            .iter()
            .filter(|target| chosen(target.id))
            .map(|target| measure(target, true).bytes)
            .sum::<u64>();
        if chosen("recycle") {
            let bytes = recycle_bin().bytes;
            // SAFETY: a null path means all drives; no window is shown.
            let done = unsafe {
                SHEmptyRecycleBinW(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                )
            };
            if done >= 0 {
                freed += bytes;
            }
        }
        freed
    })
    .await
    .map_err(|_| "clean_failed".into())
}
