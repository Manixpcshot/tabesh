//! Red Dead Redemption 2.

use super::rockstar::{self, Title};
use super::{Feature, FeatureKind, Game};
use crate::cheats::{codes, CheatKind};
use crate::{Detection, ProcessInfo, System};

const EXECUTABLE: &str = "RDR2.exe";
const TITLE: Title = Title {
    steam_app_ids: &[1_174_180],
    executables: &[EXECUTABLE],
    registry_keys: &[r"SOFTWARE\WOW6432Node\Rockstar Games\Red Dead Redemption 2"],
    stub: "PlayRDR2.exe",
};

pub struct Rdr2;

impl Game for Rdr2 {
    fn id(&self) -> &'static str {
        "rdr2"
    }

    fn title(&self) -> &'static str {
        "Red Dead Redemption 2"
    }

    fn detect(&self, sys: &dyn System) -> Detection {
        rockstar::detect(&TITLE, sys)
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        // The launcher stub first, so a chosen folder starts the normal way.
        &["PlayRDR2.exe", EXECUTABLE]
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        process.name.eq_ignore_ascii_case(EXECUTABLE)
    }

    fn cheats(&self) -> Option<CheatKind> {
        Some(CheatKind::Typed(&codes::RDR2))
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

    fn found(sys: &FakeSystem) -> Option<(&'static str, LaunchPlan)> {
        Rdr2.detect(sys)
            .installation
            .map(|i| (i.source, i.launch))
    }

    #[test]
    fn found_in_steam() {
        let mut sys = FakeSystem::new();
        assert_eq!(found(&sys), None);
        sys.file(
            "Steam/steamapps/appmanifest_1174180.acf",
            "\"installdir\" \"Red Dead Redemption 2\"",
        );
        sys.file(
            "Steam/steamapps/common/Red Dead Redemption 2/RDR2.exe",
            "",
        );
        let steam = sys.root.join("Steam");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );
        assert_eq!(
            found(&sys),
            Some(("Steam", LaunchPlan::Uri("steam://rungameid/1174180".into())))
        );
    }

    #[test]
    fn found_through_rockstar() {
        let mut sys = FakeSystem::new();
        let dir = sys.root.join("Rockstar").join("RDR2");
        sys.set_registry(
            Hive::LocalMachine,
            TITLE.registry_keys[0],
            "InstallFolder",
            dir.to_str().unwrap(),
        );
        assert_eq!(found(&sys), None);

        sys.file("Rockstar/RDR2/RDR2.exe", "");
        let stub = sys.file("Rockstar/RDR2/PlayRDR2.exe", "");
        assert_eq!(
            found(&sys),
            Some(("Rockstar Games", LaunchPlan::Executable(stub)))
        );
    }

    #[test]
    fn recognises_the_game_but_not_the_stub() {
        let process = |name: &str| ProcessInfo {
            name: name.into(),
            ..Default::default()
        };
        assert!(Rdr2.is_game_process(&process("rdr2.exe")));
        assert!(!Rdr2.is_game_process(&process("PlayRDR2.exe")));
    }
}
