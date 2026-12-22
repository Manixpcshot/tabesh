//! Grand Theft Auto V, both the Legacy and Enhanced editions.

use super::rockstar::{self, Title};
use super::{Feature, FeatureKind, Game};
use crate::cheats::{codes, CheatKind};
use crate::{Detection, ProcessInfo, System};

const EXECUTABLES: [&str; 2] = ["GTA5_Enhanced.exe", "GTA5.exe"];
const ROCKSTAR_KEYS: [&str; 2] = [
    r"SOFTWARE\WOW6432Node\Rockstar Games\GTAV Enhanced",
    r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V",
];
const TITLE: Title = Title {
    // Enhanced first, then Legacy.
    steam_app_ids: &[3_240_220, 271_590],
    executables: &EXECUTABLES,
    registry_keys: &ROCKSTAR_KEYS,
    stub: "PlayGTAV.exe",
};

pub struct GtaV;

impl Game for GtaV {
    fn id(&self) -> &'static str {
        "gta-v"
    }

    fn title(&self) -> &'static str {
        "GTA V"
    }

    fn detect(&self, sys: &dyn System) -> Detection {
        rockstar::detect(&TITLE, sys)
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

    fn cheats(&self) -> Option<CheatKind> {
        Some(CheatKind::Typed(&codes::GTA_V))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;
    use crate::{Hive, LaunchPlan};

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
