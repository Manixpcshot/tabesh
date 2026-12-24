//! Games that need nothing special to be found and recognised: sold on Steam
//! (some on the Epic Games Store too) and started by one executable.

use super::Game;
use crate::cheats::{codes, CheatKind};
use crate::{stores, Detection, LaunchPlan, ProcessInfo, System};
use std::path::{Path, PathBuf};

pub struct Simple {
    id: &'static str,
    title: &'static str,
    steam_app_id: u32,
    /// The running game.
    process: &'static str,
    /// Where it sits below the install folder.
    path: &'static str,
    manual: &'static [&'static str],
    anti_cheat: bool,
    cheats: Option<CheatKind>,
}

pub const MUCK: Simple = Simple {
    id: "muck",
    title: "Muck",
    steam_app_id: 1_625_450,
    process: "Muck.exe",
    path: "Muck.exe",
    manual: &["Muck.exe"],
    anti_cheat: false,
    cheats: Some(CheatKind::Unity),
};

pub const AMONG_US: Simple = Simple {
    id: "among-us",
    title: "Among Us",
    steam_app_id: 945_360,
    process: "Among Us.exe",
    path: "Among Us.exe",
    manual: &["Among Us.exe"],
    anti_cheat: false,
    cheats: None,
};

pub const INZOI: Simple = Simple {
    id: "inzoi",
    title: "inZOI",
    steam_app_id: 2_456_740,
    // The `inZOI.exe` next to `BlueClient` only starts this one.
    process: "inZOI-Win64-Shipping.exe",
    path: "BlueClient/Binaries/Win64/inZOI-Win64-Shipping.exe",
    manual: &["inZOI.exe", "inZOI-Win64-Shipping.exe"],
    anti_cheat: false,
    cheats: Some(CheatKind::Typed(&codes::INZOI)),
};

pub const CS2: Simple = Simple {
    id: "cs2",
    title: "Counter-Strike 2",
    steam_app_id: 730,
    process: "cs2.exe",
    path: "game/bin/win64/cs2.exe",
    manual: &["cs2.exe"],
    anti_cheat: true,
    cheats: None,
};

pub const DINKUM: Simple = Simple {
    id: "dinkum",
    title: "Dinkum",
    steam_app_id: 1_062_520,
    process: "Dinkum.exe",
    path: "Dinkum.exe",
    manual: &["Dinkum.exe"],
    anti_cheat: false,
    cheats: None,
};

impl Simple {
    fn is_in(&self, folder: &Path) -> bool {
        self.path
            .split('/')
            .fold(PathBuf::from(folder), |path, part| path.join(part))
            .is_file()
    }
}

impl Game for Simple {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn detect(&self, sys: &dyn System) -> Detection {
        if stores::steam_game_dir(sys, self.steam_app_id).is_some_and(|dir| self.is_in(&dir)) {
            let uri = format!("steam://rungameid/{}", self.steam_app_id);
            return Detection::found("Steam", LaunchPlan::Uri(uri));
        }
        if let Some(game) = stores::epic_games(sys)
            .into_iter()
            .find(|g| self.is_in(&g.install_dir))
        {
            let uri = format!(
                "com.epicgames.launcher://apps/{}?action=launch&silent=true",
                game.app_name
            );
            return Detection::found("Epic Games", LaunchPlan::Uri(uri));
        }
        Detection::default()
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        self.manual
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        process.name.eq_ignore_ascii_case(self.process)
    }

    fn anti_cheat(&self) -> bool {
        self.anti_cheat
    }

    fn cheats(&self) -> Option<CheatKind> {
        self.cheats
    }

    fn install_dir(&self, sys: &dyn System) -> Option<PathBuf> {
        stores::steam_game_dir(sys, self.steam_app_id)
            .into_iter()
            .chain(stores::epic_games(sys).into_iter().map(|g| g.install_dir))
            .find(|dir| self.is_in(dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;
    use crate::Hive;

    #[test]
    fn each_is_found_in_steam() {
        for game in [&MUCK, &AMONG_US, &INZOI, &CS2, &DINKUM] {
            let mut sys = FakeSystem::new();
            assert_eq!(game.detect(&sys), Detection::default());
            let id = game.steam_app_id;
            sys.file(
                format!("Steam/steamapps/appmanifest_{id}.acf"),
                "\"installdir\" \"Game\"",
            );
            sys.file(format!("Steam/steamapps/common/Game/{}", game.path), "");
            let steam = sys.root.join("Steam");
            sys.set_registry(
                Hive::CurrentUser,
                r"Software\Valve\Steam",
                "SteamPath",
                steam.to_str().unwrap(),
            );
            let uri = format!("steam://rungameid/{id}");
            assert_eq!(
                game.detect(&sys),
                Detection::found("Steam", LaunchPlan::Uri(uri))
            );
        }
    }
}
