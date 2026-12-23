//! Games Tabesh knows nothing about beyond where they are: found in a store's
//! records, or added by the user.

use super::Game;
use crate::cheats::{codes, CheatKind};
use crate::{Detection, LaunchPlan, ProcessInfo, System};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

/// What is known about one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub title: String,
    /// The store, or [`crate::MANUAL_SOURCE`].
    pub source: &'static str,
    pub launch: LaunchPlan,
    /// Any program in here is the game.
    pub folder: Option<PathBuf>,
    /// The game's own program.
    pub program: Option<PathBuf>,
    pub art: Option<PathBuf>,
}

/// A [`Listed`] with the names the rest of the program holds on to.
struct Entry {
    id: &'static str,
    title: &'static str,
    data: Listed,
}

#[derive(Default)]
struct Shelf {
    shown: Vec<&'static Entry>,
    /// Every entry ever made, so that a rescan leaks nothing new.
    made: Vec<&'static Entry>,
}

static SHELF: RwLock<Shelf> = RwLock::new(Shelf {
    shown: Vec::new(),
    made: Vec::new(),
});

/// Replaces the list.
pub fn set_listed(games: Vec<Listed>) {
    let mut shelf = SHELF.write().unwrap_or_else(PoisonError::into_inner);
    let shown = games
        .into_iter()
        .map(|data| {
            if let Some(&entry) = shelf.made.iter().find(|entry| entry.data == data) {
                return entry;
            }
            let entry: &'static Entry = Box::leak(Box::new(Entry {
                id: data.id.clone().leak(),
                title: data.title.clone().leak(),
                data,
            }));
            shelf.made.push(entry);
            entry
        })
        .collect();
    shelf.shown = shown;
}

pub(super) fn all() -> Vec<&'static dyn Game> {
    SHELF
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .shown
        .iter()
        .map(|&entry| entry as &'static dyn Game)
        .collect()
}

/// Lower case with one kind of slash, as Windows compares paths.
fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Programs that ship beside games without being one.
fn helper(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["crash", "unins", "redist", "setup", "install", "report"]
        .iter()
        .any(|part| name.contains(part))
}

impl Game for Entry {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn detect(&self, _sys: &dyn System) -> Detection {
        let there = match (&self.data.program, &self.data.folder) {
            (Some(program), _) => program.is_file(),
            (None, Some(folder)) => folder.is_dir(),
            (None, None) => true,
        };
        if there {
            Detection::found(self.data.source, self.data.launch.clone())
        } else {
            Detection::default()
        }
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        &[]
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        if let Some(folder) = &self.data.folder {
            let folder = plain(folder);
            let folder = folder.trim_end_matches('/');
            return !helper(&process.name)
                && process.path.as_deref().is_some_and(|path| {
                    plain(path)
                        .strip_prefix(folder)
                        .is_some_and(|rest| rest.starts_with('/'))
                });
        }
        let Some(program) = &self.data.program else {
            return false;
        };
        match &process.path {
            Some(path) => plain(path) == plain(program),
            None => program
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&process.name)),
        }
    }

    /// Unknown, so nothing is ever loaded into it.
    fn anti_cheat(&self) -> bool {
        true
    }

    /// Codes are typed, never loaded, so they suit a game Tabesh knows only by
    /// its title.
    fn cheats(&self) -> Option<CheatKind> {
        codes::for_title(self.title).map(CheatKind::Typed)
    }

    fn listed(&self) -> bool {
        true
    }

    fn art_file(&self) -> Option<&Path> {
        self.data.art.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(folder: Option<&str>, program: Option<&str>) -> Entry {
        Entry {
            id: "x",
            title: "X",
            data: Listed {
                id: "x".into(),
                title: "X".into(),
                source: "Steam",
                launch: LaunchPlan::Uri("x:".into()),
                folder: folder.map(PathBuf::from),
                program: program.map(PathBuf::from),
                art: None,
            },
        }
    }

    fn process(path: &str) -> ProcessInfo {
        ProcessInfo {
            name: path.rsplit('\\').next().unwrap_or_default().into(),
            path: Some(path.into()),
            ..ProcessInfo::default()
        }
    }

    #[test]
    fn knows_its_processes_by_where_they_are() {
        let store = entry(Some(r"D:\Games\Hades"), None);
        assert!(store.is_game_process(&process(r"d:\games\hades\x64\Hades.exe")));
        assert!(!store.is_game_process(&process(r"D:\Games\Hades II\Hades2.exe")));
        assert!(!store.is_game_process(&process(r"D:\Games\Hades\UnityCrashHandler.exe")));

        let own = entry(None, Some(r"C:\Old\game.exe"));
        assert!(own.is_game_process(&process(r"c:\old\GAME.EXE")));
        assert!(!own.is_game_process(&process(r"C:\Other\game.exe")));
    }
}
