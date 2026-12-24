//! State shared between the UI commands, the game monitor and the overlay.

use crate::playtime::{Played, Playtime};
use crate::sensors::{Sample, Stats};
use crate::settings::{OverlaySettings, PageSettings, Preferences, Settings};
use crate::windows::WinSystem;
use crate::rgb::Profile;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tabesh_core::display::Previous;
use tabesh_core::library::Added;
use tabesh_core::widgets::Metrics;
use tabesh_core::{Detection, Game};

/// What the monitor last saw for one game.
#[derive(Debug, Clone, Default)]
pub struct GameState {
    pub detection: Detection,
    pub pids: Vec<u32>,
    /// Those and the ones drawing for them, whose frames are counted.
    pub drawing: Vec<u32>,
    /// When the game was first seen running.
    pub since: Option<Instant>,
}

pub struct Shared {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    /// Empty until the monitor's first pass.
    games: Mutex<HashMap<&'static str, GameState>>,
    preview: Mutex<Option<(&'static str, Instant)>>,
    sample: Mutex<Sample>,
    playtime: Mutex<Playtime>,
    /// The game Tabesh minimised itself for, and whether it has been seen.
    bring_back: Mutex<Option<(&'static str, bool)>>,
}

impl Shared {
    pub fn load(settings_path: PathBuf) -> Self {
        let playtime = Playtime::load(settings_path.with_file_name("playtime.json"));
        Self {
            playtime: Mutex::new(playtime),
            settings: Mutex::new(Settings::load(&settings_path)),
            settings_path,
            games: Mutex::default(),
            preview: Mutex::default(),
            sample: Mutex::default(),
            bring_back: Mutex::default(),
        }
    }

    pub fn games(&self) -> MutexGuard<'_, HashMap<&'static str, GameState>> {
        lock(&self.games)
    }

    pub fn preferences(&self) -> Preferences {
        lock(&self.settings).preferences.clone()
    }

    pub fn overlay_settings(&self, game_id: &str) -> OverlaySettings {
        let mut overlay = lock(&self.settings)
            .overlays
            .get(game_id)
            .cloned()
            .unwrap_or_default();
        overlay.sanitize();
        overlay
    }

    pub fn page_settings(&self, game_id: &str) -> PageSettings {
        let mut page = lock(&self.settings)
            .pages
            .get(game_id)
            .cloned()
            .unwrap_or_default();
        page.sanitize();
        page
    }

    /// Where the user's picture for a game is kept.
    pub fn art_path(&self, game_id: &str) -> PathBuf {
        self.settings_path.with_file_name("art").join(game_id)
    }

    pub fn game_path(&self, game_id: &str) -> Option<PathBuf> {
        lock(&self.settings).game_paths.get(game_id).cloned()
    }

    /// Whether to list store games, the user's own programs, and what they hid.
    pub fn library_choices(&self) -> (bool, Vec<Added>, BTreeSet<String>) {
        let settings = lock(&self.settings);
        let added = settings
            .custom_games
            .iter()
            .map(|game| Added {
                id: game.id.clone(),
                title: game.title.clone(),
                program: game.program.clone(),
            })
            .collect();
        let all = settings.preferences.all_games;
        (all, added, settings.hidden_games.clone())
    }

    /// The saved lighting looks, and which game brings which.
    pub fn lighting(&self) -> (Vec<Profile>, BTreeMap<String, String>) {
        let settings = lock(&self.settings);
        (settings.lighting.clone(), settings.game_lighting.clone())
    }

    pub fn hidden_games(&self) -> usize {
        lock(&self.settings).hidden_games.len()
    }

    /// Changes the settings and writes them to disk.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = lock(&self.settings);
        change(&mut settings);
        settings.save(&self.settings_path)
    }

    pub fn export_settings(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&*lock(&self.settings))
    }

    pub fn is_favorite(&self, game_id: &str) -> bool {
        lock(&self.settings).favorites.contains(game_id)
    }

    /// Show the launcher again once this game has run and closed.
    pub fn bring_back_after(&self, game_id: &'static str) {
        *lock(&self.bring_back) = Some((game_id, false));
    }

    /// Told what the monitor sees; `true` once, when that game has closed.
    pub fn game_closed(&self, game_id: &str, running: bool) -> bool {
        let mut wait = lock(&self.bring_back);
        match wait.as_mut() {
            Some((id, seen)) if *id == game_id => {
                if running {
                    *seen = true;
                    false
                } else if *seen {
                    *wait = None;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Looks for a game now, honouring a location chosen by the user.
    pub fn detect(&self, game: &dyn Game) -> Detection {
        tabesh_core::detect(game, &WinSystem, self.game_path(game.id()).as_deref())
    }

    /// Detects and remembers, so the UI updates without waiting for the monitor.
    pub fn refresh(&self, game: &dyn Game) {
        let detection = self.detect(game);
        self.games().entry(game.id()).or_default().detection = detection;
    }

    pub fn typed_cheats(&self, game_id: &str) -> bool {
        lock(&self.settings).typed_cheats.contains(game_id)
    }

    /// The player switched the game's screen mode back.
    pub fn keeps_screen_mode(&self, game_id: &str) -> bool {
        lock(&self.settings).fill_screen_off.contains(game_id)
    }

    pub fn rtss_declined(&self) -> bool {
        lock(&self.settings).rtss_declined
    }

    pub fn fills_screen(&self, game_id: &str) -> bool {
        lock(&self.settings).fill_screen.contains_key(game_id)
    }

    pub fn screen_originals(&self, game_id: &str) -> Option<Previous> {
        lock(&self.settings).fill_screen.get(game_id).cloned()
    }

    pub fn observe_play(&self, game_id: &'static str, running: bool, today: &str) {
        lock(&self.playtime).observe(game_id, running, today);
    }

    pub fn played(&self, game_id: &str) -> Played {
        lock(&self.playtime).of(game_id)
    }

    pub fn reset_playtime(&self, game_id: &str) -> io::Result<()> {
        lock(&self.playtime).reset(game_id)
    }

    pub fn flush_playtime(&self) {
        lock(&self.playtime).flush();
    }

    pub fn set_sample(&self, sample: Sample) {
        *lock(&self.sample) = sample;
    }

    pub fn metrics(&self) -> Metrics {
        lock(&self.sample).metrics
    }

    pub fn stats(&self) -> Stats {
        lock(&self.sample).stats.clone()
    }

    /// Show a game's overlay on the desktop for a few seconds.
    pub fn start_preview(&self, game_id: &'static str) {
        let until = Instant::now() + Duration::from_secs(8);
        *lock(&self.preview) = Some((game_id, until));
    }

    pub fn preview(&self) -> Option<&'static str> {
        lock(&self.preview)
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(id, _)| id)
    }
}

/// A panic elsewhere must not take the whole app down through a poisoned lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
