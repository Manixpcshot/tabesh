//! Keeping the list of other games up to date, and the user's changes to it.

use crate::settings::CustomGame;
use crate::state::Shared;
use crate::windows::WinSystem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tabesh_core::games::built_in;
use tabesh_core::library::{scan, slug};
use tabesh_core::{find_game, locate_manual, set_listed};
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Looks through the stores again.
pub fn rescan(shared: &Shared) {
    // One at a time, so an older look cannot replace a newer one.
    static SCANNING: Mutex<()> = Mutex::new(());
    let _scanning = SCANNING.lock().unwrap_or_else(PoisonError::into_inner);
    let (all, added, hidden) = shared.library_choices();
    let xbox: Vec<PathBuf> = (b'C'..=b'Z')
        .map(|letter| PathBuf::from(format!(r"{}:\XboxGames", letter as char)))
        .filter(|folder| folder.is_dir())
        .collect();
    let mut games = scan(&WinSystem, all, &added, &xbox);
    games.retain(|game| !hidden.contains(&game.id));
    set_listed(games);
}

/// After a change by the user: the list, then each game on it.
fn show_changes(shared: &Shared) {
    rescan(shared);
    for game in tabesh_core::catalog() {
        if game.listed() {
            shared.refresh(game);
        }
    }
}

/// A name for a program: its own, unless that says nothing.
fn title_of(program: &Path) -> String {
    let name = |path: Option<&std::ffi::OsStr>| {
        path.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    let own = name(program.file_stem());
    let dull = ["game", "launcher", "start", "play", "run"];
    let folder = name(program.parent().and_then(Path::file_name));
    if dull.iter().any(|word| own.eq_ignore_ascii_case(word)) && !folder.is_empty() {
        folder
    } else {
        own
    }
}

/// Asks for a program and puts it in the library. Returns its id, or `None` if
/// the user cancels.
#[tauri::command]
pub async fn add_game(
    app: AppHandle,
    window: WebviewWindow,
    shared: State<'_, Arc<Shared>>,
) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Game (*.exe, *.lnk)", &["exe", "lnk"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let program = picked.into_path().map_err(|_| "invalid_path")?;
    if !program.is_file() {
        return Err("invalid_path".into());
    }
    let failed = |error| format!("save_failed:{error}");

    // One Tabesh already knows only needs to be told where it is.
    let known = built_in()
        .iter()
        .find(|&&game| locate_manual(game, &program).is_some());
    if let Some(&game) = known {
        shared
            .update_settings(|s| {
                s.game_paths.insert(game.id().into(), program);
            })
            .map_err(failed)?;
        shared.refresh(game);
        return Ok(Some(game.id().into()));
    }

    let title = title_of(&program);
    let base = format!("own-{}", slug(&title));
    let mut id = base.clone();
    let mut number = 1;
    let (_, added, _) = shared.library_choices();
    if let Some(same) = added.iter().find(|game| game.program == program) {
        return Ok(Some(same.id.clone()));
    }
    while added.iter().any(|game| game.id == id) {
        number += 1;
        id = format!("{base}-{number}");
    }
    let game = CustomGame {
        id: id.clone(),
        title,
        program,
    };
    shared
        .update_settings(|s| s.custom_games.push(game))
        .map_err(failed)?;
    show_changes(&shared);
    Ok(Some(id))
}

/// Takes a game Tabesh only lists out of the library.
#[tauri::command]
pub async fn remove_game(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    if !find_game(&id).is_some_and(|game| game.listed()) {
        return Err("unknown_game".into());
    }
    shared
        .update_settings(|s| {
            let before = s.custom_games.len();
            s.custom_games.retain(|game| game.id != id);
            if s.custom_games.len() == before {
                s.hidden_games.insert(id);
            }
        })
        .map_err(|error| format!("save_failed:{error}"))?;
    show_changes(&shared);
    Ok(())
}

#[tauri::command]
pub async fn rescan_games(shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    show_changes(&shared);
    Ok(())
}

#[tauri::command]
pub async fn show_hidden(shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    shared
        .update_settings(|s| s.hidden_games.clear())
        .map_err(|error| format!("save_failed:{error}"))?;
    show_changes(&shared);
    Ok(())
}
