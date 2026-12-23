//! The sensors of the Stats page: temperatures, power, clocks and fans.
//!
//! LibreHardwareMonitor's library reads them (`mods/sensors`), which needs an
//! administrator and, for the processor and motherboard, the PawnIO driver. An
//! elevated copy of Tabesh (`--sensors`) puts that reader where only an
//! administrator can change it and runs it. It ends with the launcher.

use crate::shm::Table;
use crate::windows::{self, WinSystem};
use serde::Serialize;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::sensors::parse_report;
use tabesh_core::{Hive, System};

/// The same name as in `mods/sensors/Program.cs`.
const NAME: &str = "Local\\TabeshSensors";
const PROGRAM: &str = "TabeshSensors.exe";
/// The reader's files; empty in a build without it.
const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/sensor_files.rs"));

/// Only administrators can write below Program Files.
fn folder() -> Option<PathBuf> {
    WinSystem
        .registry(
            Hive::LocalMachine,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion",
            "ProgramFilesDir",
        )
        .map(|programs| PathBuf::from(programs).join("Tabesh Sensors"))
}

fn unpack() -> io::Result<PathBuf> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    for (path, content) in FILES {
        let target = folder.join(path);
        // A reader left running by another copy holds its files open.
        if fs::read(&target).is_ok_and(|found| found == *content) {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, content)?;
    }
    Ok(folder.join(PROGRAM))
}

/// The elevated side.
pub fn run(launcher: u32) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Ok(program) = unpack() {
        let _ = Command::new(program)
            .arg(launcher.to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

fn table() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE.get_or_init(|| Table::map(NAME, true)).as_ref()
}

/// The last counter seen and when it changed.
static BEAT: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));

#[derive(Serialize)]
pub struct Sensor {
    kind: String,
    name: String,
    value: f64,
}

#[derive(Serialize)]
pub struct Hardware {
    kind: String,
    name: String,
    sensors: Vec<Sensor>,
}

#[derive(Serialize)]
pub struct View {
    /// Whether the reader is delivering.
    live: bool,
    /// Whether the PawnIO driver is installed.
    driver: bool,
    hardware: Vec<Hardware>,
}

fn driver() -> bool {
    WinSystem
        .registry(
            Hive::LocalMachine,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
            "DisplayVersion",
        )
        .or_else(|| {
            WinSystem.registry(
                Hive::LocalMachine,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
                "DisplayVersion",
            )
        })
        .is_some()
}

#[tauri::command]
pub fn sensors_view() -> View {
    let mut live = false;
    let mut hardware = Vec::new();
    if let Some((counter, data)) = table().and_then(Table::read) {
        let mut last = BEAT.lock().unwrap_or_else(PoisonError::into_inner);
        if counter != last.0 {
            *last = (counter, Some(Instant::now()));
        }
        live = last
            .1
            .is_some_and(|at| at.elapsed() < Duration::from_secs(15));
        if live {
            hardware = parse_report(&String::from_utf8_lossy(&data))
                .into_iter()
                .map(|found| Hardware {
                    kind: found.kind,
                    name: found.name,
                    sensors: found
                        .sensors
                        .into_iter()
                        .map(|sensor| Sensor {
                            kind: sensor.kind,
                            name: sensor.name,
                            value: sensor.value,
                        })
                        .collect(),
                })
                .collect();
        }
    }
    View {
        live,
        driver: driver(),
        hardware,
    }
}

/// Starts the reader; Windows asks the user first.
#[tauri::command]
pub async fn sensors_start() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        if FILES.is_empty() {
            return Err("sensors_read".to_string());
        }
        // Created before the reader, which only opens it.
        let before = table()
            .ok_or("sensors_read")?
            .read()
            .map(|(counter, _)| counter);
        let program = std::env::current_exe().map_err(|_| "sensors_read")?;
        let parameters = format!("--sensors {}", std::process::id());
        windows::launch_elevated(&program, &parameters)
            .map_err(|code| format!("launch_failed:{code}"))?;
        for _ in 0..60 {
            thread::sleep(Duration::from_millis(500));
            if table()
                .and_then(Table::read)
                .is_some_and(|(counter, _)| Some(counter) != before)
            {
                return Ok(());
            }
        }
        Err("sensors_read".to_string())
    })
    .await
    .map_err(|_| "sensors_read".to_string())?
}

/// Installs the PawnIO driver with Windows' package manager.
#[tauri::command]
pub async fn sensors_driver() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let done = Command::new("winget")
            .args(["install", "--id", "namazso.PawnIO", "--exact"])
            .args(["--source", "winget", "--silent"])
            .args(["--accept-package-agreements", "--accept-source-agreements"])
            .status();
        // winget also reports failure when the package is already there.
        match (driver(), done) {
            (true, _) => Ok(()),
            _ => Err("sensors_driver".to_string()),
        }
    })
    .await
    .map_err(|_| "sensors_driver".to_string())?
}
