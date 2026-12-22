//! Detection shared by Rockstar's titles, which are sold on Steam, the Epic
//! Games Store and Rockstar's own launcher.

use crate::{stores, Detection, Hive, LaunchPlan, System};
use std::path::{Path, PathBuf};

pub struct Title {
    pub steam_app_ids: &'static [u32],
    /// Game executables; any one of them marks an install folder.
    pub executables: &'static [&'static str],
    /// `HKLM` keys whose `InstallFolder` value the Rockstar installer writes.
    pub registry_keys: &'static [&'static str],
    /// The stub that goes through the Rockstar Games Launcher.
    pub stub: &'static str,
}

// Steam and Epic installs also write Rockstar's registry keys, so the stores
// must be checked first to launch through the right one.
pub fn detect(title: &Title, sys: &dyn System) -> Detection {
    let has_game = |dir: &Path| title.executables.iter().any(|exe| dir.join(exe).is_file());
    for &app_id in title.steam_app_ids {
        if stores::steam_game_dir(sys, app_id).is_some_and(|dir| has_game(&dir)) {
            let uri = format!("steam://rungameid/{app_id}");
            return Detection::found("Steam", LaunchPlan::Uri(uri));
        }
    }
    if let Some(game) = stores::epic_games(sys)
        .into_iter()
        .find(|g| has_game(&g.install_dir))
    {
        let uri = format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            game.app_name
        );
        return Detection::found("Epic Games", LaunchPlan::Uri(uri));
    }
    for key in title.registry_keys {
        let Some(dir) = sys
            .registry(Hive::LocalMachine, key, "InstallFolder")
            .map(PathBuf::from)
        else {
            continue;
        };
        let launcher = dir.join(title.stub);
        if has_game(&dir) && launcher.is_file() {
            return Detection::found("Rockstar Games", LaunchPlan::Executable(launcher));
        }
    }
    Detection::default()
}
