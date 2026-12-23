//! Readers for the install records kept by game stores, shared by all games.

use crate::system::{Hive, System};
use std::fs;
use std::path::{Path, PathBuf};

/// The bit of an app manifest's `StateFlags` set once it is all there.
const FULLY_INSTALLED: u32 = 4;

/// Directory of a Steam game if it is present in any Steam library.
pub fn steam_game_dir(sys: &dyn System, app_id: u32) -> Option<PathBuf> {
    steam_libraries(sys).into_iter().find_map(|library| {
        let steamapps = library.join("steamapps");
        let manifest =
            fs::read_to_string(steamapps.join(format!("appmanifest_{app_id}.acf"))).ok()?;
        // Steam writes the manifest and the folder when a download starts.
        let state = quoted_values(&manifest, "StateFlags")
            .first()
            .and_then(|flags| flags.parse::<u32>().ok());
        if state.is_some_and(|flags| flags & FULLY_INSTALLED == 0) {
            return None;
        }
        let install_dir = quoted_values(&manifest, "installdir").into_iter().next()?;
        let dir = steamapps.join("common").join(install_dir);
        dir.is_dir().then_some(dir)
    })
}

fn steam_libraries(sys: &dyn System) -> Vec<PathBuf> {
    let root = sys
        .registry(Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath")
        .or_else(|| {
            sys.registry(
                Hive::LocalMachine,
                r"SOFTWARE\WOW6432Node\Valve\Steam",
                "InstallPath",
            )
        });
    let Some(root) = root.map(PathBuf::from) else {
        return Vec::new();
    };
    let mut libraries = vec![root.clone()];
    if let Ok(vdf) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        libraries.extend(quoted_values(&vdf, "path").into_iter().map(PathBuf::from));
    }
    libraries
}

/// Values of `"key"  "value"` lines in Valve's KeyValues text format.
fn quoted_values(text: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix(&needle)?;
            json_string(rest.trim_start())
        })
        .collect()
}

pub struct EpicGame {
    pub app_name: String,
    pub install_dir: PathBuf,
}

/// Games recorded by the Epic Games Launcher.
pub fn epic_games(sys: &dyn System) -> Vec<EpicGame> {
    let Some(program_data) = sys.dir("ProgramData") else {
        return Vec::new();
    };
    let manifests: PathBuf = ["Epic", "EpicGamesLauncher", "Data", "Manifests"]
        .iter()
        .fold(program_data, |path, part| path.join(part));
    let Ok(entries) = fs::read_dir(manifests) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|e| parse_epic_manifest(&e.path()))
        .collect()
}

fn parse_epic_manifest(path: &Path) -> Option<EpicGame> {
    let text = fs::read_to_string(path).ok()?;
    if json_true(&text, "bIsIncompleteInstall") {
        return None;
    }
    Some(EpicGame {
        app_name: json_field(&text, "AppName")?,
        install_dir: PathBuf::from(json_field(&text, "InstallLocation")?),
    })
}

fn json_true(text: &str, key: &str) -> bool {
    let needle = format!("\"{key}\"");
    text.split_once(&needle)
        .and_then(|(_, rest)| rest.trim_start().strip_prefix(':'))
        .is_some_and(|value| value.trim_start().starts_with("true"))
}

/// The string value of a top-level `"key": "value"` pair. Epic manifests are flat
/// enough that this avoids pulling a JSON parser into the core.
fn json_field(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let after_key = &text[text.find(&needle)? + needle.len()..];
    let value = after_key.trim_start().strip_prefix(':')?;
    json_string(value.trim_start())
}

/// Decodes a quoted string at the start of `text` (handles `\\`, `\"`, `\/`).
fn json_string(text: &str) -> Option<String> {
    let mut chars = text.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => out.push(chars.next()?),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    #[test]
    fn finds_steam_games_in_secondary_libraries() {
        let mut sys = FakeSystem::new();
        let steam = sys.root.join("Steam");
        let library = sys.root.join("Games");
        let escaped = library.to_str().unwrap().replace('\\', "\\\\");
        sys.file(
            "Steam/steamapps/libraryfolders.vdf",
            &format!("\"libraryfolders\"\n{{\n \"1\"\n {{\n  \"path\"\t\t\"{escaped}\"\n }}\n}}"),
        );
        sys.file(
            "Games/steamapps/appmanifest_42.acf",
            "\"AppState\"\n{\n \"installdir\"\t\t\"Some Game\"\n}",
        );
        sys.file("Games/steamapps/common/Some Game/game.exe", "");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );

        assert_eq!(
            steam_game_dir(&sys, 42),
            Some(library.join("steamapps").join("common").join("Some Game"))
        );
        assert_eq!(steam_game_dir(&sys, 43), None);
    }

    #[test]
    fn skips_games_still_downloading() {
        let mut sys = FakeSystem::new();
        let steam = sys.root.join("Steam");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );
        sys.file("Steam/steamapps/common/Game/game.exe", "");
        for (flags, found) in [(1026, false), (4, true), (6, true)] {
            sys.file(
                "Steam/steamapps/appmanifest_7.acf",
                &format!("\"StateFlags\"\t\t\"{flags}\"\n\"installdir\"\t\t\"Game\""),
            );
            assert_eq!(steam_game_dir(&sys, 7).is_some(), found, "{flags}");
        }
        assert!(json_true(r#"{ "bIsIncompleteInstall": true }"#, "bIsIncompleteInstall"));
        assert!(!json_true(r#"{ "bIsIncompleteInstall": false }"#, "bIsIncompleteInstall"));
    }

    #[test]
    fn decodes_escaped_windows_paths() {
        let manifest = r#"{ "AppName": "abc", "InstallLocation": "D:\\Epic\\GTAV" }"#;
        assert_eq!(json_field(manifest, "AppName").as_deref(), Some("abc"));
        assert_eq!(
            json_field(manifest, "InstallLocation").as_deref(),
            Some(r"D:\Epic\GTAV")
        );
        assert_eq!(json_field(manifest, "Missing"), None);
    }
}
