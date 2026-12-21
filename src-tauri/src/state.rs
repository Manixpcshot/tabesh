//! State shared between the UI commands, the game monitor and the overlay.

use crate::settings::{OverlaySettings, Settings};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tabesh_core::Detection;

/// What the monitor last saw for one game.
#[derive(Debug, Clone, Default)]
pub struct GameState {
    pub detection: Detection,
    pub pids: Vec<u32>,
}

pub struct Shared {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    /// Empty until the monitor's first pass.
    games: Mutex<HashMap<&'static str, GameState>>,
    preview: Mutex<Option<(&'static str, Instant)>>,
}

impl Shared {
    pub fn load(settings_path: PathBuf) -> Self {
        Self {
            settings: Mutex::new(Settings::load(&settings_path)),
            settings_path,
            games: Mutex::default(),
            preview: Mutex::default(),
        }
    }

    pub fn games(&self) -> MutexGuard<'_, HashMap<&'static str, GameState>> {
        lock(&self.games)
    }

    pub fn overlay_settings(&self, game_id: &str) -> OverlaySettings {
        lock(&self.settings)
            .overlays
            .get(game_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_overlay_settings(
        &self,
        game_id: &str,
        mut overlay: OverlaySettings,
    ) -> std::io::Result<()> {
        let range = crate::settings::OPACITY_RANGE;
        overlay.opacity = overlay.opacity.clamp(*range.start(), *range.end());
        let mut settings = lock(&self.settings);
        settings.overlays.insert(game_id.to_owned(), overlay);
        settings.save(&self.settings_path)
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
