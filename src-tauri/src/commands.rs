//! The API the web UI calls.

use crate::settings::OverlaySettings;
use crate::state::Shared;
use crate::windows;
use serde::Serialize;
use std::sync::Arc;
use tabesh_core::widgets::{widgets, Metrics};
use tabesh_core::{catalog, find_game, GameStatus};
use tauri::{AppHandle, State};

#[derive(Serialize)]
pub struct Snapshot {
    version: String,
    ram: Option<String>,
    widgets: Vec<WidgetView>,
    games: Vec<GameView>,
}

#[derive(Serialize)]
struct WidgetView {
    id: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
struct GameView {
    id: &'static str,
    title: &'static str,
    /// `None` until the first scan has finished.
    status: Option<&'static str>,
    source: Option<&'static str>,
    note: Option<&'static str>,
    overlay: OverlaySettings,
    features: Vec<FeatureView>,
}

#[derive(Serialize)]
struct FeatureView {
    title: &'static str,
    available: bool,
}

#[tauri::command]
pub fn snapshot(app: AppHandle, shared: State<'_, Arc<Shared>>) -> Snapshot {
    let metrics: Metrics = windows::metrics();
    let games = catalog()
        .iter()
        .map(|&game| {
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
                note: state.as_ref().and_then(|s| s.detection.note),
                overlay: shared.overlay_settings(game.id()),
                features: game
                    .features()
                    .iter()
                    .map(|f| FeatureView {
                        title: f.title,
                        available: f.available,
                    })
                    .collect(),
            }
        })
        .collect();

    Snapshot {
        version: app.package_info().version.to_string(),
        ram: widgets()
            .iter()
            .find(|w| w.id() == "ram")
            .and_then(|w| w.read(&metrics))
            .map(|r| r.value),
        widgets: widgets()
            .iter()
            .map(|w| WidgetView {
                id: w.id(),
                name: w.name(),
            })
            .collect(),
        games,
    }
}

#[tauri::command]
pub fn launch_game(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = find_game(&id).ok_or("بازی ناشناخته است.")?;
    let state = shared.games().get(game.id()).cloned().unwrap_or_default();
    if !state.pids.is_empty() {
        return Err("بازی همین حالا در حال اجراست.".into());
    }
    // Re-detect so an uninstall since the last scan is not launched.
    let installation = game
        .detect(&windows::WinSystem)
        .installation
        .ok_or("بازی نصب نیست.")?;
    windows::launch(&installation.launch)
        .map_err(|code| format!("اجرای لانچر ناموفق بود (کد {code})."))
}

#[tauri::command]
pub fn set_overlay(
    id: String,
    overlay: OverlaySettings,
    shared: State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let game = find_game(&id).ok_or("بازی ناشناخته است.")?;
    shared
        .set_overlay_settings(game.id(), overlay)
        .map_err(|error| format!("ذخیرهٔ تنظیمات ناموفق بود: {error}"))
}

#[tauri::command]
pub fn preview_overlay(id: String, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = find_game(&id).ok_or("بازی ناشناخته است.")?;
    shared.start_preview(game.id());
    Ok(())
}
