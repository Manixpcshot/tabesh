//! How long each game has been played, kept in `playtime.json` beside the
//! settings. Only time while Tabesh is running can be counted.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io};

/// Days of daily totals that are kept.
const KEPT_DAYS: usize = 90;
/// How often the file is written while a game runs.
const SAVE_EVERY: Duration = Duration::from_secs(20);
/// A longer gap between two looks means the PC slept; it is not play.
const LONGEST_STEP: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Played {
    pub seconds: u64,
    pub sessions: u32,
    /// The local date it last ran, `YYYY-MM-DD`.
    pub last: Option<String>,
    /// Seconds per local date.
    pub days: BTreeMap<String, u64>,
}

#[derive(Debug)]
struct Running {
    seen: Instant,
    /// Time not yet amounting to a whole second.
    carry: Duration,
}

#[derive(Debug)]
pub struct Playtime {
    path: PathBuf,
    games: BTreeMap<String, Played>,
    running: BTreeMap<&'static str, Running>,
    saved: Instant,
    changed: bool,
}

impl Playtime {
    pub fn load(path: PathBuf) -> Self {
        let games = fs::read_to_string(&path)
            .ok()
            .and_then(|text| {
                let parsed = serde_json::from_str(&text);
                if parsed.is_err() {
                    // Keep a damaged file aside rather than overwrite it.
                    let _ = fs::rename(&path, path.with_extension("json.bad"));
                }
                parsed.ok()
            })
            .unwrap_or_default();
        Self {
            path,
            games,
            running: BTreeMap::new(),
            saved: Instant::now(),
            changed: false,
        }
    }

    pub fn of(&self, game_id: &str) -> Played {
        self.games.get(game_id).cloned().unwrap_or_default()
    }

    /// Called every time the processes are looked at.
    pub fn observe(&mut self, game_id: &'static str, running: bool, today: &str) {
        let now = Instant::now();
        if !running {
            // Written when a game closes, and again at each look until it works.
            if self.running.remove(game_id).is_some() || self.running.is_empty() {
                self.flush();
            }
            return;
        }
        let played = self.games.entry(game_id.into()).or_default();
        if let Some(run) = self.running.get_mut(game_id) {
            let step = now - run.seen;
            run.seen = now;
            if step <= LONGEST_STEP {
                run.carry += step;
            }
            let whole = run.carry.as_secs();
            run.carry -= Duration::from_secs(whole);
            played.seconds += whole;
            *played.days.entry(today.into()).or_default() += whole;
        } else {
            let run = Running {
                seen: now,
                carry: Duration::ZERO,
            };
            self.running.insert(game_id, run);
            played.sessions += 1;
        }
        played.last = Some(today.into());
        while played.days.len() > KEPT_DAYS {
            played.days.pop_first();
        }
        self.changed = true;
        if now - self.saved >= SAVE_EVERY {
            self.flush();
        }
    }

    pub fn reset(&mut self, game_id: &str) -> io::Result<()> {
        self.games.remove(game_id);
        self.write()
    }

    /// Writes what has not been written yet. A failure is tried again later.
    pub fn flush(&mut self) {
        if self.changed {
            let _ = self.write();
        }
    }

    fn write(&mut self) -> io::Result<()> {
        self.saved = Instant::now();
        write_atomically(&self.path, &serde_json::to_vec_pretty(&self.games)?)?;
        self.changed = false;
        Ok(())
    }
}

/// Write then rename so a crash cannot leave a truncated file behind.
fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, contents)?;
    fs::rename(temporary, path)
}
