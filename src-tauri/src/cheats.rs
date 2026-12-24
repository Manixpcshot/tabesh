//! The cheat controls, in the launcher and in the Alt+W menu: switching the
//! whole thing on and off, what is switched on, and one-off buttons. Games
//! Tabesh added something to read it all from `state.json`; for games with
//! codes of their own, Tabesh types them (see `tabesh_core::cheats`).

use crate::state::Shared;
use crate::windows::{self, WinSystem};
use crate::{menu, screen, typing};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io, thread};
use tabesh_core::cheats::codes::{Code, Typed};
use tabesh_core::cheats::{backup_saves, godot, unity, CheatKind, Installed};
use tabesh_core::{find_game, locate_manual, Game, LaunchPlan, System};
use tauri::{AppHandle, Manager, State};

/// Serialises Tabesh's own read-change-write of `state.json`.
static WRITING: Mutex<()> = Mutex::new(());

/// What Tabesh adds to a Unity game, built by `scripts/build-muck.ps1`.
const PLUGIN: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/muck_files.rs"));

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cheats {
    enabled: bool,
    god: bool,
    materials: bool,
    one_hit: bool,
    freeze_timer: bool,
    stamina: bool,
    always_day: bool,
    magnet: bool,
    infinite_jumps: bool,
    arrows: bool,
    free_chests: bool,
    free_craft: bool,
    // Floats, because the game writes every number back as one.
    multiplier: f32,
    speed: f32,
    game_speed: f32,
    jump: f32,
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
            stamina: false,
            always_day: false,
            magnet: false,
            infinite_jumps: false,
            arrows: false,
            free_chests: false,
            free_craft: false,
            multiplier: 1.0,
            speed: 1.0,
            game_speed: 1.0,
            jump: 1.0,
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
pub struct CodeView {
    id: &'static str,
    code: &'static str,
    group: &'static str,
    label: &'static str,
    newspaper: bool,
}

#[derive(Serialize)]
pub struct View {
    /// `script`, `plugin` or `typed`.
    kind: &'static str,
    /// The game's own codes, for `typed`.
    codes: Vec<CodeView>,
    /// Whether Tabesh can open the game's console itself.
    /// Which explanation goes with typed codes.
    how: &'static str,
    /// `installed`, `off`, `taken` (another mod's override) or `no_game`.
    install: &'static str,
    running: bool,
    /// The script in the running game is answering.
    connected: bool,
    in_run: bool,
    in_wave: bool,
    settings: Cheats,
}

fn cheatable(id: &str) -> Result<(&'static dyn Game, CheatKind), String> {
    find_game(id)
        .and_then(|game| game.cheats().map(|kind| (game, kind)))
        .ok_or_else(|| "unknown_game".into())
}

pub fn game_dir(game: &dyn Game, shared: &Shared) -> Option<PathBuf> {
    let manual = shared
        .game_path(game.id())
        .and_then(|path| locate_manual(game, &path));
    match manual {
        Some(LaunchPlan::Executable(exe)) => exe.parent().map(Path::to_path_buf),
        // A chosen location that no longer holds the game is passed over, as
        // detection does.
        _ => game.install_dir(&WinSystem),
    }
    .filter(|dir| dir.is_dir())
}

fn installed_in(kind: CheatKind, dir: &Path) -> Installed {
    match kind {
        CheatKind::Godot => godot::installed(dir),
        CheatKind::Unity => unity::installed(dir),
        CheatKind::Typed(_) => Installed::No,
    }
}

/// Where the installed script or plugin keeps its files.
fn folder_in(kind: CheatKind, dir: &Path) -> PathBuf {
    match kind {
        CheatKind::Unity => unity::folder(dir),
        _ => godot::folder(dir),
    }
}

fn install_in(kind: CheatKind, dir: &Path) -> io::Result<()> {
    match kind {
        CheatKind::Godot => godot::install(dir),
        CheatKind::Unity => unity::install(dir, PLUGIN),
        CheatKind::Typed(_) => Ok(()),
    }
}

fn running(shared: &Shared, game: &dyn Game) -> bool {
    shared
        .games()
        .get(game.id())
        .is_some_and(|s| !s.pids.is_empty())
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

/// Whether the player has this game's cheats switched on.
pub fn active(game: &dyn Game, shared: &Shared) -> bool {
    match game.cheats() {
        Some(CheatKind::Typed(_)) => shared.typed_cheats(game.id()),
        Some(kind) => {
            game_dir(game, shared).is_some_and(|dir| installed_in(kind, &dir) == Installed::Yes)
        }
        None => false,
    }
}

/// Rewrites an older copy of the script or plugin after Tabesh was updated.
pub fn refresh_installed(shared: &Shared) {
    for game in tabesh_core::catalog() {
        let Some(kind) = game.cheats() else {
            continue;
        };
        if let Some(dir) = game_dir(game, shared) {
            if installed_in(kind, &dir) == Installed::Yes {
                // Fails harmlessly while the game holds the files.
                let _ = install_in(kind, &dir);
            }
        }
    }
}

fn codes(typed: &Typed) -> Vec<CodeView> {
    let view = |code: &Code| CodeView {
        id: code.id,
        code: code.text,
        group: code.group,
        label: code.label,
        newspaper: code.newspaper,
    };
    typed.codes.iter().map(view).collect()
}

#[tauri::command]
pub fn cheat_games() -> Vec<&'static str> {
    tabesh_core::catalog()
        .into_iter()
        .filter(|game| !game.listed() && game.cheats().is_some())
        .map(|game| game.title())
        .chain(tabesh_core::cheats::codes::supported())
        .collect()
}

#[tauri::command]
pub fn cheats_view(id: String, shared: State<'_, Arc<Shared>>) -> Result<View, String> {
    let (game, kind) = cheatable(&id)?;
    let running = running(&shared, game);
    let mut view = View {
        kind: kind.name(),
        codes: Vec::new(),
        how: "",
        install: "no_game",
        running,
        connected: false,
        in_run: false,
        in_wave: false,
        settings: Cheats::default(),
    };
    if let CheatKind::Typed(typed) = kind {
        view.install = if shared.typed_cheats(game.id()) {
            "installed"
        } else {
            "off"
        };
        view.codes = codes(typed);
        view.how = typed.how;
        view.connected = running;
        view.in_run = running;
        return Ok(view);
    }
    let Some(dir) = game_dir(game, &shared) else {
        return Ok(view);
    };
    view.install = match installed_in(kind, &dir) {
        Installed::No => "off",
        Installed::Taken => "taken",
        Installed::Yes => "installed",
    };
    if view.install != "installed" {
        return Ok(view);
    }
    let folder = folder_in(kind, &dir);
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

/// The switch for the whole feature: adds Tabesh's script or plugin to the
/// game, or removes every trace of it.
#[tauri::command]
pub fn cheats_enable(
    id: String,
    on: bool,
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let (game, kind) = cheatable(&id)?;
    if let CheatKind::Typed(_) = kind {
        shared
            .update_settings(|settings| {
                if on {
                    settings.typed_cheats.insert(id.clone());
                } else {
                    settings.typed_cheats.remove(&id);
                }
            })
            .map_err(|error| format!("save_failed:{error}"))?;
        screen::prepare(&app, game, &shared);
        return Ok(());
    }
    let dir = game_dir(game, &shared).ok_or("not_installed")?;
    // Windows keeps a running game's libraries locked.
    if kind == CheatKind::Unity && running(&shared, game) {
        return Err("cheats_close_game".into());
    }
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    if !on {
        return match kind {
            CheatKind::Unity => unity::uninstall(&dir),
            _ => godot::uninstall(&dir),
        }
        .map_err(failed);
    }
    if installed_in(kind, &dir) == Installed::Taken {
        return Err("cheats_taken".into());
    }
    // Cheats end up in the save, so keep the save from before them.
    if kind == CheatKind::Godot {
        if let (Some(appdata), Ok(config)) = (WinSystem.dir("APPDATA"), app.path().app_config_dir())
        {
            let backups = config.join("backups");
            fs::create_dir_all(&backups).map_err(failed)?;
            let backup = backups.join(format!("{}-{}", game.id(), windows::today()));
            backup_saves(&appdata.join(game.title()), &backup).map_err(failed)?;
        }
    }
    install_in(kind, &dir).map_err(failed)?;
    write(&folder_in(kind, &dir).join("state.json"), &Cheats::default()).map_err(failed)?;
    screen::prepare(&app, game, &shared);
    Ok(())
}

/// Changes `state.json` of a game that has cheats installed.
fn change(id: &str, shared: &Shared, edit: impl FnOnce(&mut Cheats)) -> Result<(), String> {
    let (game, kind) = cheatable(id)?;
    let dir = game_dir(game, shared)
        .filter(|dir| installed_in(kind, dir) == Installed::Yes)
        .ok_or("cheats_off")?;
    let path = folder_in(kind, &dir).join("state.json");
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
        "stamina" => cheats.stamina = value != 0.0,
        "always_day" => cheats.always_day = value != 0.0,
        "magnet" => cheats.magnet = value != 0.0,
        "infinite_jumps" => cheats.infinite_jumps = value != 0.0,
        "arrows" => cheats.arrows = value != 0.0,
        "free_chests" => cheats.free_chests = value != 0.0,
        "free_craft" => cheats.free_craft = value != 0.0,
        "jump" => cheats.jump = value.clamp(1.0, 3.0),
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

/// Types one of the game's own codes into it.
#[tauri::command]
pub async fn cheats_type(
    id: String,
    code: String,
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let (game, CheatKind::Typed(typed)) = cheatable(&id)? else {
        return Err("unknown_game".into());
    };
    if !shared.typed_cheats(game.id()) {
        return Err("cheats_off".into());
    }
    let code = typed.code(&code).ok_or("unknown_code")?;
    let pids = shared
        .games()
        .get(game.id())
        .map(|s| s.pids.clone())
        .unwrap_or_default();
    let window = windows::window_of(&pids).ok_or("cheats_not_running")?;
    // Out of the way, handing the focus back to the game.
    menu::hide(&app, true);
    let window = window as usize;
    tauri::async_runtime::spawn_blocking(move || {
        typing::enter(window, &pids, code.text, typed.entry)
    })
    .await
    .map_err(|_| "cheats_focus".to_string())?
}
