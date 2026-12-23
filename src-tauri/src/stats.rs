//! The sensors of the Stats page: temperatures, power, clocks and fans.
//!
//! LibreHardwareMonitor's library reads them (`mods/sensors`), which needs an
//! administrator and, for the processor and motherboard, the PawnIO driver. An
//! elevated copy of Tabesh (`--sensors`) puts that reader where only an
//! administrator can change it and runs it. It ends with the launcher.

use crate::shm::Table;
use crate::tray;
use crate::windows::{self, WinSystem};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::sensors::{parse_report, temperatures, Alarm};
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
    controls: Vec<Control>,
}

#[derive(Serialize)]
pub struct Control {
    id: String,
    name: String,
    state: String,
    /// The speed chosen for it, if any.
    wanted: Option<u8>,
}

/// The fan speeds asked of the reader. Not saved: every start is automatic.
static FANS: Mutex<BTreeMap<String, u8>> = Mutex::new(BTreeMap::new());

fn orders() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE
        .get_or_init(|| Table::map("Local\\TabeshFans", true))
        .as_ref()
}

/// Sets one fan's speed, or gives it back to the motherboard. The reader
/// enforces the limits (`mods/sensors`).
#[tauri::command]
pub fn fan_set(id: String, percent: Option<u8>) -> Result<(), String> {
    let mut fans = FANS.lock().unwrap_or_else(PoisonError::into_inner);
    match percent {
        Some(percent) => fans.insert(id, percent.clamp(30, 100)),
        None => fans.remove(&id),
    };
    let text: String = fans
        .iter()
        .map(|(id, percent)| format!("{id}\t{percent}\n"))
        .collect();
    orders().ok_or("sensors_read")?.write(text.as_bytes());
    Ok(())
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

/// What the reader last delivered, or `None` while it is not running.
fn report() -> Option<Vec<tabesh_core::sensors::Hardware>> {
    let (counter, data) = table().and_then(Table::read)?;
    let mut last = BEAT.lock().unwrap_or_else(PoisonError::into_inner);
    if counter != last.0 {
        *last = (counter, Some(Instant::now()));
    }
    last.1
        .is_some_and(|at| at.elapsed() < Duration::from_secs(15))
        .then(|| parse_report(&String::from_utf8_lossy(&data)))
}

/// Watches the temperatures for the user's limit.
#[derive(Default)]
pub struct Heat {
    cpu: Alarm,
    gpu: Alarm,
}

impl Heat {
    pub fn check(&mut self, limit: u32, farsi: bool) {
        if limit == 0 {
            return;
        }
        let Some(hardware) = report() else {
            return;
        };
        let (cpu, gpu) = temperatures(&hardware);
        let limit = f64::from(limit);
        for (alarm, degrees, name, persian) in [
            (&mut self.cpu, cpu, "Processor", "پردازنده"),
            (&mut self.gpu, gpu, "Graphics card", "کارت گرافیک"),
        ] {
            if alarm.check(degrees, limit) {
                let degrees = degrees.unwrap_or_default().round();
                let text = if farsi {
                    format!("دمای {persian} به {degrees}° رسیده است.")
                } else {
                    format!("{name} is at {degrees}°C.")
                };
                let title = if farsi { "هشدار دما" } else { "Running hot" };
                tray::notify(title, &text);
            }
        }
    }
}

#[tauri::command]
pub fn sensors_view() -> View {
    let found = report();
    let live = found.is_some();
    let hardware = found
        .unwrap_or_default()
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
            controls: found
                .controls
                .into_iter()
                .map(|control| Control {
                    wanted: FANS
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&control.id)
                        .copied(),
                    id: control.id,
                    name: control.name,
                    state: control.state,
                })
                .collect(),
        })
        .collect();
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
