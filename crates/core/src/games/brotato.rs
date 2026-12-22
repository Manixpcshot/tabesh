//! Brotato. Sold on Steam, also on the Epic Games Store.

use super::Game;
use crate::cheats::CheatKind;
use crate::{stores, Detection, LaunchPlan, ProcessInfo, System};
use std::path::PathBuf;

const EXECUTABLE: &str = "Brotato.exe";
const STEAM_APP_ID: u32 = 1_942_280;

pub struct Brotato;

impl Game for Brotato {
    fn id(&self) -> &'static str {
        "brotato"
    }

    fn title(&self) -> &'static str {
        "Brotato"
    }

    fn detect(&self, sys: &dyn System) -> Detection {
        if stores::steam_game_dir(sys, STEAM_APP_ID)
            .is_some_and(|dir| dir.join(EXECUTABLE).is_file())
        {
            let uri = format!("steam://rungameid/{STEAM_APP_ID}");
            return Detection::found("Steam", LaunchPlan::Uri(uri));
        }
        if let Some(game) = stores::epic_games(sys)
            .into_iter()
            .find(|g| g.install_dir.join(EXECUTABLE).is_file())
        {
            let uri = format!(
                "com.epicgames.launcher://apps/{}?action=launch&silent=true",
                game.app_name
            );
            return Detection::found("Epic Games", LaunchPlan::Uri(uri));
        }
        Detection::default()
    }

    fn cheats(&self) -> Option<CheatKind> {
        Some(CheatKind::Godot)
    }

    fn install_dir(&self, sys: &dyn System) -> Option<PathBuf> {
        stores::steam_game_dir(sys, STEAM_APP_ID)
            .into_iter()
            .chain(stores::epic_games(sys).into_iter().map(|g| g.install_dir))
            .find(|dir| dir.join(EXECUTABLE).is_file())
    }

    fn opengl(&self) -> bool {
        true
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        &[EXECUTABLE]
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        process.name.eq_ignore_ascii_case(EXECUTABLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;
    use crate::Hive;

    #[test]
    fn found_in_steam() {
        let mut sys = FakeSystem::new();
        assert_eq!(Brotato.detect(&sys), Detection::default());
        sys.file(
            "Steam/steamapps/appmanifest_1942280.acf",
            "\"installdir\" \"Brotato\"",
        );
        sys.file("Steam/steamapps/common/Brotato/Brotato.exe", "");
        let steam = sys.root.join("Steam");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );
        assert_eq!(
            Brotato.install_dir(&sys),
            Some(sys.root.join("Steam/steamapps/common/Brotato"))
        );
        assert_eq!(
            Brotato.detect(&sys),
            Detection::found("Steam", LaunchPlan::Uri("steam://rungameid/1942280".into()))
        );
    }
}
