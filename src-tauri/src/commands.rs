//! The API the web UI calls. Errors are codes that the UI translates.

use crate::playtime::Played;
use crate::rtss;
use crate::screen;
use crate::sensors::Stats;
use crate::settings::{OverlaySettings, PageSettings, Preferences, Renderer};
use crate::state::Shared;
use crate::windows;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tabesh_core::art;
use tabesh_core::widgets::widgets;
use tabesh_core::{catalog, find_game, locate_manual, FeatureKind, Game, GameStatus};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
pub struct Snapshot {
    version: String,
    stats: Stats,
    /// The local date, `YYYY-MM-DD`.
    today: String,
    preferences: Preferences,
    /// Whether Windows starts Tabesh at sign-in.
    autostart: bool,
    /// Whether Tabesh runs as an administrator.
    elevated: bool,
    /// Whether RivaTuner Statistics Server is on this PC.
    rtss_installed: bool,
    widgets: Vec<&'static str>,
    /// Games taken out of the library.
    hidden: usize,
    games: Vec<GameView>,
}

#[derive(Serialize)]
struct GameView {
    id: &'static str,
    title: &'static str,
    /// `None` until the first scan has finished.
    status: Option<&'static str>,
    source: Option<&'static str>,
    note: Option<&'static str>,
    manual_path: Option<PathBuf>,
    executables: &'static [&'static str],
    overlay: OverlaySettings,
    page: PageSettings,
    played: Played,
    fill_screen: bool,
    /// Whether "full screen with overlay" can change the game's own settings.
    edits_settings: bool,
    anti_cheat: bool,
    cheats: bool,
    /// Found in a store or added by the user.
    listed: bool,
    /// There is a picture of it on this PC.
    picture: bool,
    features: Vec<FeatureView>,
    favorite: bool,
}

#[derive(Serialize)]
struct FeatureView {
    kind: &'static str,
    available: bool,
}

#[tauri::command]
pub fn snapshot(app: AppHandle, shared: State<'_, Arc<Shared>>) -> Snapshot {
    let games = catalog()
        .into_iter()
        .map(|game| {
            let state = shared.games().get(game.id()).cloned();
            let installation = state.as_ref().and_then(|s| s.detection.installation.as_ref());
            GameView {
                id: game.id(),
                title: game.title(),
                status: state.as_ref().map(|s| {
                    GameStatus::resolve(s.detection.installation.is_some(), !s.pids.is_empty())
                        .as_str()
                }),
                source: installation.map(|i| i.source),
                note: state
                    .as_ref()
                    .and_then(|s| s.detection.note)
                    .map(|n| n.code()),
                manual_path: shared.game_path(game.id()),
                executables: game.manual_executables(),
                overlay: shared.overlay_settings(game.id()),
                page: shared.page_settings(game.id()),
                played: shared.played(game.id()),
                fill_screen: shared.fills_screen(game.id()),
                edits_settings: screen::can_switch(&app, game, &shared),
                anti_cheat: game.anti_cheat(),
                cheats: game.cheats().is_some(),
                listed: game.listed(),
                picture: game.art_file().is_some(),
                features: game
                    .features()
                    .iter()
                    .map(|f| FeatureView {
                        kind: match f.kind {
                            FeatureKind::Training => "training",
                            FeatureKind::Mods => "mods",
                        },
                        available: f.available,
                    })
                    .collect(),
                favorite: shared.is_favorite(game.id()),
            }
        })
        .collect();

    Snapshot {
        version: app.package_info().version.to_string(),
        stats: shared.stats(),
        today: windows::today(),
        preferences: shared.preferences(),
        autostart: windows::autostart(),
        elevated: windows::is_elevated(),
        rtss_installed: rtss::executable().is_some(),
        widgets: widgets().iter().map(|w| w.id).collect(),
        hidden: shared.hidden_games(),
        games,
    }
}

fn known_game(id: &str) -> Result<&'static dyn Game, String> {
    find_game(id).ok_or_else(|| "unknown_game".into())
}

fn saved<T>(result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("save_failed:{error}"))
}

#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    id: String,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    // RivaTuner has to be running before the game to draw inside it. It is
    // optional, so declining Windows' question must not stop the game.
    let wants_rtss = shared.overlay_settings(known_game(&id)?.id()).enabled
        && !known_game(&id)?.anti_cheat()
        && shared.preferences().renderer != Renderer::Window;
    if wants_rtss && !rtss::available() && rtss::executable().is_some() {
        let _ = blocking(|| {
            rtss::start()?;
            // Time to get ready to hook the game.
            thread::sleep(Duration::from_secs(3));
            Ok(())
        })
        .await;
    }
    let game = known_game(&id)?;
    let running = shared
        .games()
        .get(game.id())
        .is_some_and(|s| !s.pids.is_empty());
    if running {
        return Err("already_running".into());
    }
    // Re-detect so an uninstall since the last scan is not launched.
    let installation = shared.detect(game).installation.ok_or("not_installed")?;
    screen::prepare(&app, game, &shared);
    // The game may have been switched back to full screen since; a failure
    // here must not stop it from starting.
    if shared.fills_screen(game.id()) {
        let _ = screen::keep_borderless(&app, game, &shared, false);
    }
    windows::launch(&installation.launch).map_err(|code| format!("launch_failed:{code}"))?;
    let preferences = shared.preferences();
    if preferences.minimize_on_launch && preferences.restore_after_game {
        shared.bring_back_after(game.id());
    }
    Ok(())
}

/// "Full screen with overlay". Games rewrite their settings when they close, so
/// this is only done while the game is not running.
#[tauri::command]
pub fn set_fill_screen(
    app: AppHandle,
    id: String,
    on: bool,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let game = known_game(&id)?;
    if shared
        .games()
        .get(game.id())
        .is_some_and(|s| !s.pids.is_empty())
    {
        return Err("close_game".into());
    }
    if on {
        return screen::keep_borderless(&app, game, &shared, false);
    }
    screen::put_back(&app, game, &shared)?;
    Ok(true)
}

/// Work that waits stays off the threads that serve the UI.
async fn blocking(
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

/// Sets up "overlay in true full screen": installs RivaTuner if need be and
/// starts it.
#[tauri::command]
pub async fn setup_rtss() -> Result<(), String> {
    blocking(|| {
        if rtss::executable().is_none() {
            rtss::install()?;
        }
        rtss::start()
    })
    .await
}

#[tauri::command]
pub fn set_overlay(
    app: AppHandle,
    id: String,
    mut overlay: OverlaySettings,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let game = known_game(&id)?;
    overlay.sanitize();
    let switched_on = overlay.enabled && !shared.overlay_settings(game.id()).enabled;
    saved(shared.update_settings(|s| {
        s.overlays.insert(game.id().into(), overlay);
    }))?;
    if switched_on {
        screen::prepare(&app, game, &shared);
    }
    Ok(())
}

/// Back to the default look; whether the overlay is on is kept.
#[tauri::command]
pub fn reset_overlay(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = known_game(&id)?;
    let overlay = OverlaySettings {
        enabled: shared.overlay_settings(game.id()).enabled,
        ..OverlaySettings::default()
    };
    saved(shared.update_settings(|s| {
        s.overlays.insert(game.id().into(), overlay);
    }))
}

/// Copies one game's overlay look to every game, keeping each on/off switch.
#[tauri::command]
pub fn apply_overlay_to_all(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let source = shared.overlay_settings(known_game(&id)?.id());
    saved(shared.update_settings(|s| {
        for game in catalog() {
            let target = s.overlays.entry(game.id().into()).or_default();
            *target = OverlaySettings {
                enabled: target.enabled,
                ..source.clone()
            };
        }
    }))
}

#[tauri::command]
pub fn preview_overlay(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    shared.start_preview(known_game(&id)?.id());
    Ok(())
}

#[tauri::command]
pub fn reset_playtime(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    saved(shared.reset_playtime(known_game(&id)?.id()))
}

#[tauri::command]
pub fn set_page(
    id: String,
    mut page: PageSettings,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let game = known_game(&id)?;
    page.sanitize();
    // Only picking or removing a picture changes this.
    page.art = shared.page_settings(game.id()).art;
    saved(shared.update_settings(|s| {
        s.pages.insert(game.id().into(), page);
    }))
}

/// The default page, picture included.
#[tauri::command]
pub fn reset_page(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = known_game(&id)?;
    let _ = fs::remove_file(shared.art_path(game.id()));
    saved(shared.update_settings(|s| {
        s.pages.remove(game.id());
    }))
}

/// Large enough for a 4K wallpaper.
const MAX_ART: u64 = 12 << 20;

/// The picture behind the whole launcher; game pictures go by the game's id.
const WALLPAPER: &str = "wallpaper";

fn art_target(id: &str) -> Result<&'static str, String> {
    if id == WALLPAPER {
        Ok(WALLPAPER)
    } else {
        Ok(known_game(id)?.id())
    }
}

/// Records whether the user's own picture is in use.
fn set_art(shared: &Shared, target: &'static str, used: bool) -> Result<(), String> {
    if target == WALLPAPER {
        return saved(shared.update_settings(|s| s.preferences.wallpaper = used));
    }
    let mut page = shared.page_settings(target);
    page.art = used;
    saved(shared.update_settings(|s| {
        s.pages.insert(target.into(), page);
    }))
}

/// Lets the user choose a picture and keeps a copy, so the original may move.
/// Returns `false` if they cancel.
#[tauri::command]
pub async fn pick_art(
    id: String,
    app: AppHandle,
    window: WebviewWindow,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let target = art_target(&id)?;
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Picture", &["png", "jpg", "jpeg", "webp"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(false);
    };
    let source = picked.into_path().map_err(|_| "image_invalid")?;
    if fs::metadata(&source).map_err(|_| "image_invalid")?.len() > MAX_ART {
        return Err("image_too_big".into());
    }
    let bytes = fs::read(&source).map_err(|_| "image_invalid")?;
    art::mime(&bytes).ok_or("image_invalid")?;
    let copy = shared.art_path(target);
    saved(
        copy.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&copy, bytes)),
    )?;
    set_art(&shared, target, true)?;
    Ok(true)
}

#[tauri::command]
pub fn clear_art(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let target = art_target(&id)?;
    let _ = fs::remove_file(shared.art_path(target));
    set_art(&shared, target, false)
}

#[tauri::command]
pub fn art_url(id: String, shared: State<'_, Arc<Shared>>) -> Option<String> {
    let target = art_target(&id).ok()?;
    if let Ok(bytes) = fs::read(shared.art_path(target)) {
        return art::data_url(&bytes);
    }
    let found = find_game(target)?.art_file()?;
    let small = fs::metadata(found).is_ok_and(|file| file.len() <= MAX_ART);
    art::data_url(&fs::read(found).ok().filter(|_| small)?)
}

#[tauri::command]
pub fn set_preferences(
    mut preferences: Preferences,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    preferences.sanitize();
    // Only picking or removing a picture changes this.
    preferences.wallpaper = shared.preferences().wallpaper;
    saved(shared.update_settings(|s| s.preferences = preferences))
}

/// Asks Windows, with its own confirmation prompt, for a helper that reads
/// frame timings right away. It also adds this user to "Performance Log Users",
/// so no helper is needed after the next sign-in.
#[tauri::command]
pub fn allow_fps() -> Result<(), String> {
    windows::start_frames_helper().map_err(|code| format!("allow_fps:{code}"))
}

/// Asks the user where a game is. Returns `false` if they cancel. Async, because
/// a blocking dialog must not run on the main thread.
#[tauri::command]
pub async fn pick_game_path(
    id: String,
    folder: bool,
    app: AppHandle,
    window: WebviewWindow,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let game = known_game(&id)?;
    let dialog = app.dialog().file().set_parent(&window);
    let picked = if folder {
        dialog.blocking_pick_folder()
    } else {
        dialog.add_filter("Game (*.exe)", &["exe"]).blocking_pick_file()
    };
    let Some(picked) = picked else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|_| "invalid_path")?;
    if locate_manual(game, &path).is_none() {
        return Err("invalid_path".into());
    }
    saved(shared.update_settings(|s| {
        s.game_paths.insert(game.id().into(), path);
    }))?;
    shared.refresh(game);
    Ok(true)
}

/// Returns a game to automatic detection.
#[tauri::command]
pub fn clear_game_path(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = known_game(&id)?;
    saved(shared.update_settings(|s| {
        s.game_paths.remove(game.id());
    }))?;
    shared.refresh(game);
    Ok(())
}

#[tauri::command]
pub fn set_favorite(id: String, on: bool, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = known_game(&id)?;
    saved(shared.update_settings(|s| {
        if on {
            s.favorites.insert(game.id().into());
        } else {
            s.favorites.remove(game.id());
        }
    }))
}

#[tauri::command]
pub fn set_autostart(on: bool) -> Result<(), String> {
    saved(windows::set_autostart(on))
}
