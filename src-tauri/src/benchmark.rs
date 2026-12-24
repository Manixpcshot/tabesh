//! Recording every frame's time over a stretch of play, on Ctrl+Shift+B: a
//! summary for the Stats page and the frame times as a CSV file.

use crate::fps;
use crate::state::Shared;
use crate::tray;
use crate::windows;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tabesh_core::find_game;
use tabesh_core::frames::summary;

/// A recording nobody stops ends by itself.
const LONGEST: Duration = Duration::from_secs(600);
/// How many runs the Stats page lists.
const LISTED: usize = 20;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// The game being recorded and since when.
static RUN: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub fn set_folder(folder: PathBuf) {
    let _ = FOLDER.set(folder);
}

#[derive(Serialize, Deserialize)]
pub struct Run {
    id: String,
    game: String,
    /// Local date and time.
    at: String,
    seconds: f32,
    frames: u32,
    average: f32,
    low: f32,
    lowest: f32,
    worst: f32,
    graph: Vec<f32>,
}

fn say(shared: &Shared, english: &str, persian: &str) {
    let text = if shared.preferences().language == "fa" {
        persian
    } else {
        english
    };
    tray::notify("Tabesh benchmark", text);
}

/// Whether frames are being recorded.
pub fn on() -> bool {
    fps::recording().is_some()
}

pub fn toggle(shared: &Shared) {
    if on() {
        stop(shared);
        return;
    }
    let front = windows::foreground_pid();
    let found = {
        let games = shared.games();
        games
            .iter()
            .filter(|(_, state)| !state.pids.is_empty())
            .max_by_key(|(_, state)| state.pids.contains(&front))
            .map(|(&id, state)| (id, state.drawing.clone()))
    };
    let Some((id, pids)) = found else {
        return;
    };
    // The one of its processes that draws.
    let drawing = pids
        .iter()
        .filter_map(|&pid| fps::stats(pid).map(|frames| (pid, frames.fps)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let Some((pid, _)) = drawing else {
        say(
            shared,
            "No frame timings to record. Run Tabesh as an administrator.",
            "زمان فریمی برای ثبت نیست. Tabesh را با دسترسی مدیر اجرا کنید.",
        );
        return;
    };
    let title = find_game(id).map_or(id, |game| game.title()).to_string();
    *RUN.lock().unwrap_or_else(PoisonError::into_inner) = Some((title, Instant::now()));
    fps::record(pid);
    say(
        shared,
        "Recording. Press Ctrl+Shift+B again to stop.",
        "ثبت شروع شد. برای پایان دوباره Ctrl+Shift+B را بزنید.",
    );
}

fn stop(shared: &Shared) {
    let presents = fps::finish();
    let run = RUN.lock().unwrap_or_else(PoisonError::into_inner).take();
    let (Some(presents), Some((game, _)), Some(folder)) = (presents, run, FOLDER.get()) else {
        return;
    };
    let Some(found) = summary(&presents) else {
        return;
    };
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        .to_string();
    let run = Run {
        id: id.clone(),
        game,
        at: format!("{} {}", windows::today(), windows::clock()),
        seconds: found.seconds,
        frames: found.frames,
        average: found.average,
        low: found.low,
        lowest: found.lowest,
        worst: found.worst,
        graph: found.graph,
    };
    let mut csv = String::from("frame,time_ms,frame_ms\n");
    let first = presents.first().copied().unwrap_or_default();
    for (number, pair) in presents.windows(2).enumerate() {
        let _ = writeln!(
            csv,
            "{},{:.3},{:.3}",
            number + 1,
            (pair[1] - first) as f64 / 10_000.0,
            (pair[1] - pair[0]) as f64 / 10_000.0
        );
    }
    let saved = std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(folder.join(format!("{id}.csv")), csv))
        .and_then(|()| {
            let json = serde_json::to_vec(&run)?;
            std::fs::write(folder.join(format!("{id}.json")), json)
        });
    if saved.is_ok() {
        say(
            shared,
            "Saved. See it on the Stats page.",
            "ذخیره شد. در صفحهٔ آمار ببینید.",
        );
    }
}

/// Ends a recording whose game has closed or that has run long enough.
pub fn watch(shared: &Shared) {
    let Some(pid) = fps::recording() else {
        return;
    };
    let long = RUN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|(_, since)| since.elapsed() >= LONGEST);
    let runs = shared
        .games()
        .values()
        .any(|state| state.pids.contains(&pid));
    if long || !runs {
        stop(shared);
    }
}

#[tauri::command]
pub async fn benchmarks() -> Result<Vec<Run>, String> {
    let entries = FOLDER.get().and_then(|folder| std::fs::read_dir(folder).ok());
    let mut runs: Vec<Run> = entries
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "json"))
        .filter_map(|path| serde_json::from_slice(&std::fs::read(path).ok()?).ok())
        .collect();
    runs.sort_by(|a, b| b.id.cmp(&a.id));
    runs.truncate(LISTED);
    Ok(runs)
}

#[tauri::command]
pub fn benchmark_delete(id: String) -> Result<(), String> {
    let folder = FOLDER.get().ok_or("invalid_path")?;
    // Ids are numbers, so nothing else can be named.
    let id: u64 = id.parse().map_err(|_| "invalid_path")?;
    for end in ["json", "csv"] {
        let _ = std::fs::remove_file(folder.join(format!("{id}.{end}")));
    }
    Ok(())
}

#[tauri::command]
pub fn benchmark_folder() -> Result<(), String> {
    let folder = FOLDER.get().ok_or("invalid_path")?;
    std::fs::create_dir_all(folder).map_err(|error| format!("save_failed:{error}"))?;
    Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(drop)
        .map_err(|error| format!("save_failed:{error}"))
}
