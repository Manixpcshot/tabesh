//! Background thread that keeps install and running status up to date.

use crate::benchmark;
use crate::clean;
use crate::library;
use crate::rgb;
use crate::state::Shared;
use crate::stats;
use crate::tray;
use crate::windows;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
use tabesh_core::{catalog, running_pids, with_drawers, ProcessInfo};
use tauri::AppHandle;

const PROCESS_INTERVAL: Duration = Duration::from_millis(1500);
/// Installs change rarely, so look for them every few process scans.
const DETECT_EVERY: u32 = 4;
/// Looking through the stores' records costs more.
const LIBRARY_EVERY: u32 = 20;

pub fn spawn(app: AppHandle, shared: Arc<Shared>) {
    thread::spawn(move || {
        // Only fails on unsupported platforms; statuses then stay "checking".
        let Ok(mut system) = sysinfo::System::new() else {
            return;
        };
        let mut tick = 0u32;
        let mut heat = stats::Heat::default();
        loop {
            if tick.is_multiple_of(LIBRARY_EVERY) {
                library::rescan(&shared);
            }
            let processes = list_processes(&mut system);
            let mut started = false;
            for game in catalog() {
                let detection = tick
                    .is_multiple_of(DETECT_EVERY)
                    .then(|| shared.detect(game));
                let pids = running_pids(game, &processes);
                shared.observe_play(game.id(), !pids.is_empty(), &windows::today());
                if shared.game_closed(game.id(), !pids.is_empty()) {
                    tray::show(&app);
                }
                let mut games = shared.games();
                let state = games.entry(game.id()).or_default();
                started |= state.pids.is_empty() && !pids.is_empty();
                state.since = (!pids.is_empty()).then(|| state.since.unwrap_or_else(Instant::now));
                state.drawing = with_drawers(&pids, &processes);
                state.pids = pids;
                if let Some(detection) = detection {
                    state.detection = detection;
                }
            }
            clean::automatic(&shared, started);
            rgb::follow(&shared);
            benchmark::watch(&shared);
            let preferences = shared.preferences();
            heat.check(preferences.temp_alert, preferences.language == "fa");
            tick = tick.wrapping_add(1);
            thread::sleep(PROCESS_INTERVAL);
        }
    });
}

fn list_processes(system: &mut sysinfo::System) -> Vec<ProcessInfo> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
    let mut processes: Vec<ProcessInfo> = system
        .processes()
        .values()
        .map(|p| ProcessInfo {
            pid: p.pid().as_u32(),
            parent: p.parent().map(|parent| parent.as_u32()),
            name: p.name().to_string_lossy().into_owned(),
            path: p.exe().map(Into::into),
            args: p
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
            window_titles: Vec::new(),
        })
        .collect();

    let games = catalog();
    let wants_titles = |p: &ProcessInfo| games.iter().any(|g| g.needs_window_titles(&p.name));
    if processes.iter().any(wants_titles) {
        let mut titles = windows::window_titles();
        for process in processes.iter_mut().filter(|p| wants_titles(p)) {
            process.window_titles = titles.remove(&process.pid).unwrap_or_default();
        }
    }
    processes
}
