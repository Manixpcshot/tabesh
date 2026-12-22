//! Grand Theft Auto V, both the Legacy and Enhanced editions.

use super::{Feature, FeatureKind, Game};
use crate::{stores, Detection, Hive, LaunchPlan, ProcessInfo, System};
use std::path::{Path, PathBuf};

const EXECUTABLES: [&str; 2] = ["GTA5_Enhanced.exe", "GTA5.exe"];
/// Enhanced first, then Legacy.
const STEAM_APP_IDS: [u32; 2] = [3_240_220, 271_590];
const ROCKSTAR_KEYS: [&str; 2] = [
    r"SOFTWARE\WOW6432Node\Rockstar Games\GTAV Enhanced",
    r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V",
];

pub struct GtaV;

impl Game for GtaV {
    fn id(&self) -> &'static str {
        "gta-v"
    }

    fn title(&self) -> &'static str {
        "GTA V"
    }

    // Steam and Epic installs also write Rockstar's registry keys, so the stores
    // must be checked first to launch through the right one.
    fn detect(&self, sys: &dyn System) -> Detection {
        for app_id in STEAM_APP_IDS {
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
        for key in ROCKSTAR_KEYS {
            let Some(dir) = sys
                .registry(Hive::LocalMachine, key, "InstallFolder")
                .map(PathBuf::from)
            else {
                continue;
            };
            // PlayGTAV.exe is the stub that goes through the Rockstar Games Launcher.
            let launcher = dir.join("PlayGTAV.exe");
            if has_game(&dir) && launcher.is_file() {
                return Detection::found("Rockstar Games", LaunchPlan::Executable(launcher));
            }
        }
        Detection::default()
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        // The launcher stub first, so a chosen folder starts the normal way.
        &["PlayGTAV.exe", "GTA5_Enhanced.exe", "GTA5.exe"]
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        EXECUTABLES
            .iter()
            .any(|exe| process.name.eq_ignore_ascii_case(exe))
    }

    fn features(&self) -> &'static [Feature] {
        &[
            Feature {
                kind: FeatureKind::Training,
                available: false,
            },
            Feature {
                kind: FeatureKind::Mods,
                available: false,
            },
        ]
    }
}

fn has_game(dir: &Path) -> bool {
    EXECUTABLES.iter().any(|exe| dir.join(exe).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    fn launch(sys: &FakeSystem) -> Option<(&'static str, LaunchPlan)> {
        GtaV.detect(sys)
            .installation
            .map(|i| (i.source, i.launch))
    }

    #[test]
    fn nothing_installed() {
        assert_eq!(launch(&FakeSystem::new()), None);
    }

    #[test]
    fn steam_enhanced_edition() {
        let mut sys = FakeSystem::new();
        sys.file(
            "Steam/steamapps/appmanifest_3240220.acf",
            "\"installdir\" \"GTAV Enhanced\"",
        );
        sys.file("Steam/steamapps/common/GTAV Enhanced/GTA5_Enhanced.exe", "");
        let steam = sys.root.join("Steam");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );
        assert_eq!(
            launch(&sys),
            Some((
                "Steam",
                LaunchPlan::Uri("steam://rungameid/3240220".into())
            ))
        );
    }

    #[test]
    fn epic_install() {
        let sys = FakeSystem::new();
        sys.file("Epic Library/GTAV/GTA5.exe", "");
        let dir = sys.root.join("Epic Library").join("GTAV");
        sys.file(
            "ProgramData/Epic/EpicGamesLauncher/Data/Manifests/x.item",
            &format!(
                r#"{{"AppName": "abc123", "InstallLocation": "{}"}}"#,
                dir.to_str().unwrap().replace('\\', "\\\\")
            ),
        );
        assert_eq!(
            launch(&sys),
            Some((
                "Epic Games",
                LaunchPlan::Uri(
                    "com.epicgames.launcher://apps/abc123?action=launch&silent=true".into()
                )
            ))
        );
    }

    #[test]
    fn rockstar_install_and_stale_registry() {
        let mut sys = FakeSystem::new();
        let dir = sys.root.join("Rockstar").join("GTAV");
        sys.set_registry(
            Hive::LocalMachine,
            ROCKSTAR_KEYS[1],
            "InstallFolder",
            dir.to_str().unwrap(),
        );
        // The registry key outlives an uninstall.
        assert_eq!(launch(&sys), None);

        sys.file("Rockstar/GTAV/GTA5.exe", "");
        let stub = sys.file("Rockstar/GTAV/PlayGTAV.exe", "");
        assert_eq!(
            launch(&sys),
            Some(("Rockstar Games", LaunchPlan::Executable(stub)))
        );
    }

    #[test]
    fn recognises_both_executables() {
        let process = |name: &str| ProcessInfo {
            name: name.into(),
            ..Default::default()
        };
        assert!(GtaV.is_game_process(&process("gta5.exe")));
        assert!(GtaV.is_game_process(&process("GTA5_Enhanced.exe")));
        assert!(!GtaV.is_game_process(&process("PlayGTAV.exe")));
    }
}
