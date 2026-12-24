//! Platform-neutral heart of Tabesh: which games exist, how to find and launch
//! them, how to recognise them while running, and what the overlay can show.

pub mod art;
pub mod cheats;
pub mod cleanup;
pub mod display;
pub mod effects;
pub mod frames;
pub mod games;
pub mod library;
pub mod overlay;
pub mod pads;
pub mod rgb;
pub mod sensors;
pub mod stores;
pub mod system;
pub mod update;
pub mod widgets;

pub use games::{catalog, find_game, locate_manual, set_listed, Feature, FeatureKind, Game};
pub use system::{Hive, ProcessInfo, System};

/// Where a game was found and how to start it through its own launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    /// Store or launcher shown to the user, e.g. "Steam".
    pub source: &'static str,
    pub launch: LaunchPlan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlan {
    /// A launcher protocol link such as `steam://rungameid/271590`.
    Uri(String),
    /// A Microsoft Store app, addressed by its AppUserModelID.
    StoreApp(String),
    /// A launcher executable on disk, started from its own directory.
    Executable(std::path::PathBuf),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Detection {
    pub installation: Option<Installation>,
    /// Why the user might need to act, e.g. why a half-installed game is not launchable.
    pub note: Option<Note>,
}

/// Explanations the UI translates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    DownloadGameFirst,
    LauncherMissing,
    /// The location the user chose no longer contains the game.
    ManualPathInvalid,
}

impl Note {
    pub fn code(self) -> &'static str {
        match self {
            Self::DownloadGameFirst => "download_game_first",
            Self::LauncherMissing => "launcher_missing",
            Self::ManualPathInvalid => "manual_path_invalid",
        }
    }
}

/// Source name of a location the user chose by hand.
pub const MANUAL_SOURCE: &str = "manual";

/// Detects `game`, letting a location chosen by the user win. If that location
/// has gone stale, fall back to automatic detection and say so.
pub fn detect(game: &dyn Game, sys: &dyn System, manual: Option<&std::path::Path>) -> Detection {
    let Some(path) = manual else {
        return game.detect(sys);
    };
    if let Some(launch) = locate_manual(game, path) {
        return Detection::found(MANUAL_SOURCE, launch);
    }
    let mut detection = game.detect(sys);
    detection.note = Some(Note::ManualPathInvalid);
    detection
}

impl Detection {
    pub fn found(source: &'static str, launch: LaunchPlan) -> Self {
        Self {
            installation: Some(Installation { source, launch }),
            note: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStatus {
    NotInstalled,
    Ready,
    Running,
}

impl GameStatus {
    /// A running process wins over detection: a game installed somewhere we do
    /// not know about is still running.
    pub fn resolve(installed: bool, running: bool) -> Self {
        match (running, installed) {
            (true, _) => Self::Running,
            (false, true) => Self::Ready,
            (false, false) => Self::NotInstalled,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotInstalled => "not_installed",
            Self::Ready => "ready",
            Self::Running => "running",
        }
    }
}

/// Process ids belonging to `game` among `processes`.
pub fn running_pids(game: &dyn Game, processes: &[ProcessInfo]) -> Vec<u32> {
    processes
        .iter()
        .filter(|p| game.is_game_process(p))
        .map(|p| p.pid)
        .collect()
}

/// Programs that draw a game from outside its own folder: the web view that
/// games built with web tools show their picture in, and Java.
const DRAWERS: [&str; 3] = ["msedgewebview2.exe", "java.exe", "javaw.exe"];

/// The processes whose frames are the game's: `pids`, and the drawers they
/// started, directly or through one another.
pub fn with_drawers(pids: &[u32], processes: &[ProcessInfo]) -> Vec<u32> {
    let mut all = pids.to_vec();
    let mut next = 0;
    while let Some(&parent) = all.get(next) {
        next += 1;
        for process in processes {
            if process.parent == Some(parent)
                && DRAWERS.iter().any(|d| process.name.eq_ignore_ascii_case(d))
                && !all.contains(&process.pid)
            {
                all.push(process.pid);
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    // Only the built-in games: other tests add to the listed ones meanwhile.
    use crate::games::built_in;

    use super::*;

    #[test]
    fn running_takes_priority_over_installation() {
        assert_eq!(GameStatus::resolve(false, false), GameStatus::NotInstalled);
        assert_eq!(GameStatus::resolve(true, false), GameStatus::Ready);
        assert_eq!(GameStatus::resolve(true, true), GameStatus::Running);
        assert_eq!(GameStatus::resolve(false, true), GameStatus::Running);
    }

    #[test]
    fn a_web_view_draws_for_the_game_that_started_it() {
        let process = |pid, parent, name: &str| ProcessInfo {
            pid,
            parent: Some(parent),
            name: name.into(),
            ..ProcessInfo::default()
        };
        let processes = [
            process(3, 2, "msedgewebview2.exe"),
            process(2, 1, "MsEdgeWebView2.exe"),
            process(4, 1, "chrome.exe"),
            process(5, 9, "msedgewebview2.exe"),
        ];
        assert_eq!(with_drawers(&[1], &processes), [1, 2, 3]);
    }

    #[test]
    fn game_ids_are_unique() {
        let mut ids: Vec<_> = built_in().iter().map(|g| g.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), built_in().len());
        assert!(find_game("gta-v").is_some());
        assert!(find_game("rdr2").is_some());
        assert!(find_game("minecraft-java").is_some());
        for id in ["brotato", "muck", "among-us", "inzoi", "cs2", "dinkum"] {
            assert!(find_game(id).is_some());
        }
        assert!(find_game("nope").is_none());
    }

    #[test]
    fn manual_locations() {
        use crate::system::fake::FakeSystem;
        let sys = FakeSystem::new();
        let game = find_game("brotato").unwrap();
        let exe = sys.file("Portable/Brotato/Brotato.exe", "");
        let other = sys.file("Portable/Brotato/readme.exe", "");
        let folder = exe.parent().unwrap();
        let found = Detection::found(MANUAL_SOURCE, LaunchPlan::Executable(exe.clone()));

        assert_eq!(detect(game, &sys, Some(folder)), found);
        assert_eq!(detect(game, &sys, Some(&exe)), found);
        assert_eq!(locate_manual(game, &other), None);

        std::fs::remove_file(&exe).unwrap();
        let stale = detect(game, &sys, Some(folder));
        assert_eq!(stale.installation, None);
        assert_eq!(stale.note, Some(Note::ManualPathInvalid));
        assert_eq!(detect(game, &sys, None), Detection::default());
    }
}
