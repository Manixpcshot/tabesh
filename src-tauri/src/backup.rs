//! Saving the settings to a file, bringing them back, and starting over.

use crate::settings::Preferences;
use crate::state::Shared;
use std::fs;
use std::sync::Arc;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// Far above any real settings file.
const MAX_BACKUP: u64 = 4 << 20;

/// Returns `false` if the user cancels. Async, because a blocking dialog must
/// not run on the main thread.
#[tauri::command]
pub async fn export_settings(
    app: AppHandle,
    window: WebviewWindow,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Tabesh backup", &["json"])
        .set_file_name("tabesh-settings.json")
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|_| "backup_write")?;
    let text = shared.export_settings().map_err(|_| "backup_write")?;
    fs::write(path, text).map_err(|_| "backup_write")?;
    Ok(true)
}

/// Returns `false` if the user cancels.
#[tauri::command]
pub async fn import_settings(
    app: AppHandle,
    window: WebviewWindow,
    shared: State<'_, Arc<Shared>>,
) -> Result<bool, String> {
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Tabesh backup", &["json"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(false);
    };
    let path = picked.into_path().map_err(|_| "backup_invalid")?;
    if fs::metadata(&path).map_err(|_| "backup_invalid")?.len() > MAX_BACKUP {
        return Err("backup_invalid".into());
    }
    let text = fs::read_to_string(path).map_err(|_| "backup_invalid")?;
    let mut imported = false;
    shared
        .update_settings(|s| imported = s.import(&text))
        .map_err(|error| format!("save_failed:{error}"))?;
    if !imported {
        return Err("backup_invalid".into());
    }
    // Chosen game locations may have changed.
    crate::library::rescan(&shared);
    for game in tabesh_core::catalog() {
        shared.refresh(game);
    }
    Ok(true)
}

/// Every app-wide choice back to its default. The language stays, and so do
/// the per-game settings.
#[tauri::command]
pub fn reset_preferences(shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    shared
        .update_settings(|s| {
            s.preferences = Preferences {
                language: s.preferences.language.clone(),
                wallpaper: s.preferences.wallpaper,
                ..Preferences::default()
            };
        })
        .map_err(|error| format!("save_failed:{error}"))
}
