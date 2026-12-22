//! Getting a game ready for what Tabesh draws over it: out of exclusive full
//! screen (where Windows minimises it when the cheat menu opens, and ordinary
//! windows cannot be seen), and with RivaTuner installed for the overlay.

use crate::cheats;
use crate::rtss;
use crate::settings::Renderer;
use crate::state::Shared;
use crate::windows::{RegistryPrefs, WinSystem};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::display::{
    display_files, make_borderless, make_unity_borderless, restore, restore_unity, unity_key,
    DisplayFile,
};
use tabesh_core::{Game, System};
use tauri::{AppHandle, Manager};

/// The settings files that decide how `game` uses the screen.
fn files_of(app: &AppHandle, game: &dyn Game) -> Vec<DisplayFile> {
    let documents = app.path().document_dir().unwrap_or_default();
    let appdata = WinSystem.dir("APPDATA").unwrap_or_default();
    display_files(game.id(), &documents, &appdata)
}

/// Unity games keep the setting in the registry instead.
fn unity_of(game: &dyn Game, shared: &Shared) -> Option<String> {
    if game.anti_cheat() {
        return None;
    }
    unity_key(&cheats::game_dir(game, shared)?)
}

/// Whether "full screen with overlay" can change the game's own settings.
pub fn can_switch(app: &AppHandle, game: &dyn Game, shared: &Shared) -> bool {
    !files_of(app, game).is_empty() || is_unity(game, shared)
}

/// [`unity_of`] for the window, which asks every second: finding a game's
/// folder means reading the stores' lists, so the answer is kept for a while.
fn is_unity(game: &dyn Game, shared: &Shared) -> bool {
    type Looked = HashMap<&'static str, (Instant, bool)>;
    static LOOKED: Mutex<Option<Looked>> = Mutex::new(None);
    let mut looked = LOOKED.lock().unwrap_or_else(PoisonError::into_inner);
    let looked = looked.get_or_insert_with(HashMap::new);
    match looked.get(game.id()) {
        Some(&(at, unity)) if at.elapsed() < Duration::from_secs(30) => unity,
        _ => {
            let unity = unity_of(game, shared).is_some();
            looked.insert(game.id(), (Instant::now(), unity));
            unity
        }
    }
}

/// Returns whether one of the game's settings could be switched. With
/// `on_its_own`, a windowed game is left as it is, and nothing is remembered
/// unless something changed.
pub fn keep_borderless(
    app: &AppHandle,
    game: &dyn Game,
    shared: &Shared,
    on_its_own: bool,
) -> Result<bool, String> {
    let mut previous = shared.screen_originals(game.id()).unwrap_or_default();
    let mut result = make_borderless(&files_of(app, game), &mut previous, on_its_own);
    if let Some(key) = unity_of(game, shared) {
        result = result.and_then(|found| {
            make_unity_borderless(&RegistryPrefs, &key, &mut previous)?;
            Ok(found + 1)
        });
    }
    // Also after a failure: whatever did change must be remembered.
    if !on_its_own || !previous.is_empty() {
        shared
            .update_settings(|s| {
                s.fill_screen.insert(game.id().into(), previous);
                s.fill_screen_off.remove(game.id());
            })
            .map_err(|error| format!("save_failed:{error}"))?;
    }
    result
        .map(|found| found > 0)
        .map_err(|error| format!("save_failed:{error}"))
}

/// Puts the game's screen setting back, and remembers the player's choice.
pub fn put_back(app: &AppHandle, game: &dyn Game, shared: &Shared) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("save_failed:{error}");
    if let Some(previous) = shared.screen_originals(game.id()) {
        restore(&files_of(app, game), &previous).map_err(failed)?;
        if let Some(key) = unity_of(game, shared) {
            restore_unity(&RegistryPrefs, &key, &previous).map_err(failed)?;
        }
    }
    shared
        .update_settings(|s| {
            s.fill_screen.remove(game.id());
            s.fill_screen_off.insert(game.id().into());
        })
        .map_err(failed)
}

fn running(game: &dyn Game, shared: &Shared) -> bool {
    shared
        .games()
        .get(game.id())
        .is_some_and(|s| !s.pids.is_empty())
}

/// Does what the player would otherwise have to do by hand, for a game with the
/// overlay or cheats switched on. Nothing here stops the game from starting.
pub fn prepare(app: &AppHandle, game: &dyn Game, shared: &Arc<Shared>) {
    let overlay = shared.overlay_settings(game.id()).enabled;
    if game.anti_cheat() || !(overlay || cheats::active(game, shared)) {
        return;
    }
    let preferences = shared.preferences();
    // Games rewrite their settings when they close, so not while running.
    if preferences.auto_borderless
        && !running(game, shared)
        && !shared.keeps_screen_mode(game.id())
    {
        let _ = keep_borderless(app, game, shared, true);
    }
    if overlay && preferences.auto_rtss && preferences.renderer != Renderer::Window {
        install_rtss(shared.clone());
    }
}

/// Installs RivaTuner in the background, once. It is started with the game.
fn install_rtss(shared: Arc<Shared>) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if rtss::executable().is_some() || shared.rtss_declined() || BUSY.swap(true, Ordering::Relaxed)
    {
        return;
    }
    thread::spawn(move || {
        if rtss::install().is_err() {
            // Declined, or no winget: the button in the app still tries.
            let _ = shared.update_settings(|s| s.rtss_declined = true);
        }
        BUSY.store(false, Ordering::Relaxed);
    });
}
