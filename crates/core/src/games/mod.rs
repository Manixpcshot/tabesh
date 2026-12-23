//! One module per game. To add a game: implement [`Game`] in a new module, list
//! it in [`catalog`], and give it card art in `ui/`.

mod brotato;
mod gta_v;
mod listed;
mod minecraft;
mod rdr2;
mod rockstar;
mod simple;

pub use listed::{set_listed, Listed};

use crate::cheats::CheatKind;
use crate::{Detection, LaunchPlan, ProcessInfo, System};
use std::path::{Path, PathBuf};

pub trait Game: Sync {
    /// Stable identifier used in settings and by the UI.
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn detect(&self, sys: &dyn System) -> Detection;
    /// Executable names a user may point Tabesh at when detection fails, in
    /// order of preference.
    fn manual_executables(&self) -> &'static [&'static str];
    fn is_game_process(&self, process: &ProcessInfo) -> bool;

    /// Whether [`ProcessInfo::window_titles`] should be collected for a process
    /// with this executable name.
    fn needs_window_titles(&self, _executable: &str) -> bool {
        false
    }

    /// Whether it draws with OpenGL. Windows drivers may treat such a window
    /// that exactly covers the screen as exclusive fullscreen.
    fn opengl(&self) -> bool {
        false
    }

    /// Whether anti-cheat guards it, so nothing should be loaded into it.
    fn anti_cheat(&self) -> bool {
        false
    }

    /// Whether it was found in a store or added by the user, rather than
    /// being one Tabesh knows.
    fn listed(&self) -> bool {
        false
    }

    /// A picture of it already on this PC.
    fn art_file(&self) -> Option<&Path> {
        None
    }

    /// How Tabesh can cheat in it, if it can (see [`crate::cheats`]).
    fn cheats(&self) -> Option<CheatKind> {
        None
    }

    /// The folder holding the game's executable, for games Tabesh adds to.
    fn install_dir(&self, _sys: &dyn System) -> Option<PathBuf> {
        None
    }

    /// Game-specific tools. Listed on the card; none are implemented yet.
    fn features(&self) -> &'static [Feature] {
        &[]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureKind {
    /// Practice and training tools.
    Training,
    /// Mod management.
    Mods,
}

/// A game-specific capability. Anything that changes a game must be limited to
/// single-player: Tabesh never touches online sessions or anti-cheat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feature {
    pub kind: FeatureKind,
    pub available: bool,
}

/// The games Tabesh knows about.
pub fn built_in() -> &'static [&'static dyn Game] {
    &[
        &gta_v::GtaV,
        &rdr2::Rdr2,
        &minecraft::MinecraftJava,
        &brotato::Brotato,
        &simple::MUCK,
        &simple::AMONG_US,
        &simple::INZOI,
        &simple::CS2,
        &simple::DINKUM,
    ]
}

/// The known games, then the others on this PC.
pub fn catalog() -> Vec<&'static dyn Game> {
    let mut games = built_in().to_vec();
    games.extend(listed::all());
    games
}

pub fn find_game(id: &str) -> Option<&'static dyn Game> {
    catalog().into_iter().find(|game| game.id() == id)
}

/// A game location chosen by the user: either a known executable, or a folder
/// that directly contains one.
pub fn locate_manual(game: &dyn Game, path: &Path) -> Option<LaunchPlan> {
    let names = game.manual_executables();
    let is_known = |file: &Path| {
        file.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| names.iter().any(|k| n.eq_ignore_ascii_case(k)))
    };
    let executable = if path.is_file() {
        is_known(path).then(|| path.to_path_buf())
    } else {
        names.iter().map(|n| path.join(n)).find(|p| p.is_file())
    };
    executable.map(LaunchPlan::Executable)
}
