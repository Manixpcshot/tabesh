//! One module per game. To add a game: implement [`Game`] in a new module, list
//! it in [`catalog`], and give it card art in `ui/`.

mod gta_v;
mod minecraft;

use crate::{Detection, ProcessInfo, System};

pub trait Game: Sync {
    /// Stable identifier used in settings and by the UI.
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn detect(&self, sys: &dyn System) -> Detection;
    fn is_game_process(&self, process: &ProcessInfo) -> bool;

    /// Whether [`ProcessInfo::window_titles`] should be collected for a process
    /// with this executable name.
    fn needs_window_titles(&self, _executable: &str) -> bool {
        false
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
    pub title: &'static str,
    pub available: bool,
}

pub fn catalog() -> &'static [&'static dyn Game] {
    &[&gta_v::GtaV, &minecraft::MinecraftJava]
}

pub fn find_game(id: &str) -> Option<&'static dyn Game> {
    catalog().iter().copied().find(|game| game.id() == id)
}
