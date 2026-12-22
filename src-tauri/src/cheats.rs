//! The Cheats tab: switching the whole thing on and off, what is switched on,
//! and one-off buttons. The game reads all of it from `state.json`, in the
//! folder Tabesh installed (see `tabesh_core::cheats`).

use crate::state::Shared;
use crate::windows::{self, WinSystem};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io, thread};
use tabesh_core::cheats::{backup_saves, folder, install, installed, uninstall, Installed};
use tabesh_core::{find_game, Game, System};
use tauri::{AppHandle, Manager, State};

/// Serialises Tabesh's own read-change-write of `state.json`.
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cheats {
    enabled: bool,
    god: bool,
    materials: bool,
    one_hit: bool,
    freeze_timer: bool,
    // Floats, because the game writes every number back as one.
    multiplier: f32,
    speed: f32,
    game_speed: f32,
    actions: Vec<Action>,
}

impl Default for Cheats {
    fn default() -> Self {
        Self {
            enabled: true,
            god: false,
            materials: false,
            one_hit: false,
            freeze_timer: false,
            multiplier: 1.0,
            speed: 1.0,
            game_speed: 1.0,
            actions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Action {
    seq: f64,
    id: String,
    value: i32,
}

/// What the game last said about itself.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Status {
    in_run: bool,
    in_wave: bool,
}

#[derive(Serialize)]
pub struct View {
    /// `installed`, `off`, `taken` (another mod's override) or `no_game`.
    install: &'static str,
    running: bool,
    /// The script in the running game is answering.
    connected: bool,
    in_run: bool,
    in_wave: bool,
    settings: Cheats,
}

fn cheatable(id: &str) -> Result<&'static dyn Game, String> {
    find_game(id)
        .filter(|game| game.cheats())
        .ok_or_else(|| "unknown_game".into())
}

fn game_dir(game: &dyn Game, shared: &Shared) -> Option<PathBuf> {
    match shared.game_path(game.id()) {
        Some(path) if path.is_file() => path.parent().map(Path::to_path_buf),
        Some(path) => Some(path),
        None => game.install_dir(&WinSystem),
    }
}

fn read<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The game may be reading the file just when it is replaced, so try again.
fn write(path: &Path, cheats: &Cheats) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec(cheats)?)?;
    let mut tries = 0;
    loop {
        match fs::rename(&temporary, path) {
            Err(_) if tries < 20 => thread::sleep(Duration::from_millis(10)),
            done => return done,
        }
        tries += 1;
    }
}

fn failed(error: io::Error) -> String {
    format!("cheats_failed:{error}")
}

/// Rewrites an older copy of the script after Tabesh itself was updated.
pub fn refresh_installed(shared: &Shared) {
    for game in tabesh_core::catalog().iter().filter(|g| g.cheats()) {
        if let Some(dir) = game_dir(*game, shared) {
            if installed(&dir) == Installed::Yes {
                let _ = install(&dir);
            }
        }
    }
}

#[tauri::command]
pub fn cheats_view(id: String, shared: State<'_, Arc<Shared>>) -> Result<View, String> {
    let game = cheatable(&id)?;
    let running = shared
        .games()
        .get(game.id())
        .is_some_and(|s| !s.pids.is_empty());
    let mut view = View {
        install: "no_game",
        running,
        connected: false,
        in_run: false,
        in_wave: false,
        settings: Cheats::default(),
    };
    let Some(dir) = game_dir(game, &shared).filter(|dir| dir.is_dir()) else {
        return Ok(view);
    };
    view.install = match installed(&dir) {
        Installed::No => "off",
        Installed::Taken => "taken",
        Installed::Yes => "installed",
    };
    if view.install != "installed" {
        return Ok(view);
    }
    let folder = folder(&dir);
    view.settings = read(&folder.join("state.json"));
    let status = folder.join("status.json");
    let fresh = fs::metadata(&status)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(4));
    if running && fresh {
        let status: Status = read(&status);
        view.connected = true;
        view.in_run = status.in_run;
        view.in_wave = status.in_wave;
    }
    Ok(view)
}

/// The switch for the whole feature: adds Tabesh's script to the game, or
/// removes every trace of it.
#[tauri::command]
pub fn cheats_enable(
    id: String,
    on: bool,
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let game = cheatable(&id)?;
    let dir = game_dir(game, &shared)
        .filter(|dir| dir.is_dir())
        .ok_or("not_installed")?;
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    if !on {
        return uninstall(&dir).map_err(failed);
    }
    if installed(&dir) == Installed::Taken {
        return Err("cheats_taken".into());
    }
    // Cheats end up in the save, so keep the save from before them.
    if let (Some(appdata), Ok(config)) = (WinSystem.dir("APPDATA"), app.path().app_config_dir()) {
        let backups = config.join("backups");
        fs::create_dir_all(&backups).map_err(failed)?;
        let backup = backups.join(format!("{}-{}", game.id(), windows::today()));
        backup_saves(&appdata.join(game.title()), &backup).map_err(failed)?;
    }
    install(&dir).map_err(failed)?;
    write(&folder(&dir).join("state.json"), &Cheats::default()).map_err(failed)
}

/// Changes `state.json` of a game that has cheats installed.
fn change(id: &str, shared: &Shared, edit: impl FnOnce(&mut Cheats)) -> Result<(), String> {
    let game = cheatable(id)?;
    let dir = game_dir(game, shared)
        .filter(|dir| installed(dir) == Installed::Yes)
        .ok_or("cheats_off")?;
    let path = folder(&dir).join("state.json");
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut cheats: Cheats = read(&path);
    edit(&mut cheats);
    cheats.enabled = true;
    write(&path, &cheats).map_err(failed)
}

/// One switch or choice.
#[tauri::command]
pub fn cheats_set(
    id: String,
    key: String,
    value: f32,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    change(&id, &shared, |cheats| match key.as_str() {
        "god" => cheats.god = value != 0.0,
        "materials" => cheats.materials = value != 0.0,
        "one_hit" => cheats.one_hit = value != 0.0,
        "freeze_timer" => cheats.freeze_timer = value != 0.0,
        "multiplier" => cheats.multiplier = value.clamp(1.0, 100.0),
        "speed" => cheats.speed = value.clamp(1.0, 3.0),
        "game_speed" => cheats.game_speed = value.clamp(0.25, 4.0),
        _ => {}
    })
}

/// A button: the game does it once, when it sees the new entry.
#[tauri::command]
pub fn cheats_action(
    id: String,
    action: String,
    value: i32,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let seq = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis()) as f64;
    change(&id, &shared, |cheats| {
        cheats.actions.push(Action {
            seq,
            id: action,
            value: value.clamp(0, 1_000_000),
        });
        let excess = cheats.actions.len().saturating_sub(16);
        cheats.actions.drain(..excess);
    })
}
