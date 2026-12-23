//! Every other game on this PC, read from the stores' own records.

use crate::games::{built_in, locate_manual, Listed};
use crate::{stores, Hive, LaunchPlan, System, MANUAL_SOURCE};
use std::fs;
use std::path::{Path, PathBuf};

/// A program the user added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub id: String,
    pub title: String,
    pub program: PathBuf,
}

/// Steam entries of the games Tabesh knows, and of things that are not games.
const SKIPPED_APPS: [u32; 12] = [
    271_590, 3_240_220, 1_174_180, 1_942_280, 1_625_450, 945_360, 2_456_740, 730, 1_062_520,
    228_980, 1_070_560, 431_960,
];

fn tool(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "proton ",
        "steam linux runtime",
        "redistributable",
        "steamworks",
        "dedicated server",
    ]
    .iter()
    .any(|part| name.contains(part))
}

/// Whether Tabesh already shows this as one of the games it knows.
fn known(title: &str, folder: &Path) -> bool {
    built_in().iter().any(|&game| {
        game.title().eq_ignore_ascii_case(title) || locate_manual(game, folder).is_some()
    })
}

struct Shelf(Vec<Listed>);

impl Shelf {
    /// Keeps the first record of each game.
    fn add(&mut self, game: Listed) {
        let twin = self.0.iter().any(|other| {
            other.id == game.id || (game.folder.is_some() && other.folder == game.folder)
        });
        let shown = game
            .folder
            .as_deref()
            .is_some_and(|folder| known(&game.title, folder));
        if !twin && !shown && !game.title.trim().is_empty() {
            self.0.push(game);
        }
    }

    fn found(
        &mut self,
        id: String,
        title: String,
        source: &'static str,
        launch: LaunchPlan,
        folder: PathBuf,
    ) {
        self.add(Listed {
            id,
            title,
            source,
            launch,
            folder: Some(folder),
            program: None,
            art: None,
        });
    }
}

fn steam(sys: &dyn System, shelf: &mut Shelf) {
    for app in stores::steam_apps(sys) {
        if SKIPPED_APPS.contains(&app.id) || tool(&app.name) {
            continue;
        }
        shelf.add(Listed {
            id: format!("steam-{}", app.id),
            title: app.name,
            source: "Steam",
            launch: LaunchPlan::Uri(format!("steam://rungameid/{}", app.id)),
            folder: Some(app.dir),
            program: None,
            art: stores::steam_art(sys, app.id),
        });
    }
}

fn epic(sys: &dyn System, shelf: &mut Shelf) {
    for game in stores::epic_games(sys) {
        if game.extra || !game.install_dir.is_dir() {
            continue;
        }
        let uri = format!(
            "com.epicgames.launcher://apps/{}?action=launch&silent=true",
            game.app_name
        );
        shelf.found(
            format!("epic-{}", slug(&game.app_name)),
            game.title,
            "Epic Games",
            LaunchPlan::Uri(uri),
            game.install_dir,
        );
    }
}

fn gog(sys: &dyn System, shelf: &mut Shelf) {
    const GAMES: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    for id in sys.registry_keys(Hive::LocalMachine, GAMES) {
        let key = format!(r"{GAMES}\{id}");
        let value = |name| sys.registry(Hive::LocalMachine, &key, name);
        // Add-ons name the game they belong to.
        if value("dependsOn").is_some() {
            continue;
        }
        let (Some(title), Some(folder), Some(program)) =
            (value("gameName"), value("path"), value("exe"))
        else {
            continue;
        };
        let program = PathBuf::from(program);
        if program.is_file() {
            shelf.found(
                format!("gog-{}", slug(&id)),
                title,
                "GOG",
                LaunchPlan::Executable(program),
                folder.into(),
            );
        }
    }
}

fn ubisoft(sys: &dyn System, shelf: &mut Shelf) {
    const INSTALLS: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
    const UNINSTALL: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    for id in sys.registry_keys(Hive::LocalMachine, INSTALLS) {
        let key = format!(r"{INSTALLS}\{id}");
        let Some(folder) = sys.registry(Hive::LocalMachine, &key, "InstallDir") else {
            continue;
        };
        let folder = PathBuf::from(folder.trim_end_matches(['/', '\\']));
        if !folder.is_dir() {
            continue;
        }
        let entry = format!(r"{UNINSTALL}\Uplay Install {id}");
        let title = sys
            .registry(Hive::LocalMachine, &entry, "DisplayName")
            .or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()));
        let Some(title) = title else {
            continue;
        };
        shelf.found(
            format!("ubisoft-{}", slug(&id)),
            title,
            "Ubisoft Connect",
            LaunchPlan::Uri(format!("uplay://launch/{id}/0")),
            folder,
        );
    }
}

/// The largest program directly in `folder`, which is nearly always the game.
fn main_program(folder: &Path) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
            let game = name.ends_with(".exe")
                && !["unins", "crash", "setup", "cleanup", "redist", "activation"]
                    .iter()
                    .any(|part| name.contains(part));
            let size = entry.metadata().ok()?.len();
            game.then_some((size, path))
        })
        .max()
        .map(|(_, path)| path)
}

fn ea(sys: &dyn System, shelf: &mut Shelf) {
    const GAMES: &str = r"SOFTWARE\WOW6432Node\EA Games";
    for name in sys.registry_keys(Hive::LocalMachine, GAMES) {
        let key = format!(r"{GAMES}\{name}");
        let Some(folder) = sys.registry(Hive::LocalMachine, &key, "Install Dir") else {
            continue;
        };
        let folder = PathBuf::from(folder.trim_end_matches(['/', '\\']));
        let Some(program) = main_program(&folder) else {
            continue;
        };
        shelf.found(
            format!("ea-{}", slug(&name)),
            name,
            "EA app",
            LaunchPlan::Executable(program),
            folder,
        );
    }
}

/// The value of `attribute` in the first `<tag ...>` of an XML text.
fn attribute(xml: &str, tag: &str, attribute: &str) -> Option<String> {
    let open = format!("<{tag}");
    let inside = xml.split(&open).skip(1).find_map(|rest| {
        rest.starts_with(char::is_whitespace)
            .then(|| rest.split('>').next())
            .flatten()
    })?;
    let marker = format!("{attribute}=\"");
    let mut parts = inside.split(&marker);
    let before = parts.next()?;
    let value = parts.next()?.split('"').next()?;
    // Not the tail of a longer attribute's name.
    before
        .ends_with(char::is_whitespace)
        .then(|| value.replace("&amp;", "&").replace("&apos;", "'"))
}

/// Games of the Xbox app, which sit in an `XboxGames` folder on any drive.
fn xbox(sys: &dyn System, roots: &[PathBuf], shelf: &mut Shelf) {
    const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let folders = roots.iter().filter_map(|root| fs::read_dir(root).ok());
    let packages = sys.registry_keys(Hive::CurrentUser, PACKAGES);
    for entry in folders.flatten().flatten() {
        let folder = entry.path().join("Content");
        let Ok(config) = fs::read_to_string(folder.join("MicrosoftGame.config")) else {
            continue;
        };
        let Some(name) = attribute(&config, "Identity", "Name") else {
            continue;
        };
        // Full names end in the publisher's hash, which the family name keeps.
        let prefix = format!("{name}_");
        let Some(hash) = packages
            .iter()
            .filter(|full| full.starts_with(&prefix))
            .find_map(|full| full.rsplit('_').next())
        else {
            continue;
        };
        let app = attribute(&config, "Executable", "Id").unwrap_or_else(|| "Game".into());
        let title = attribute(&config, "ShellVisuals", "DefaultDisplayName")
            .filter(|title| !title.starts_with("ms-resource:"))
            .unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned());
        shelf.found(
            format!("xbox-{}", slug(&name)),
            title,
            "Xbox",
            LaunchPlan::StoreApp(format!("{name}_{hash}!{app}")),
            folder,
        );
    }
}

/// Letters, digits and dashes only, so an id is safe as a file name.
pub fn slug(text: &str) -> String {
    let slug: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug.trim_matches('-').chars().take(60).collect()
}

/// The user's own games, then with `stores` those of every store.
pub fn scan(sys: &dyn System, stores: bool, added: &[Added], xbox_roots: &[PathBuf]) -> Vec<Listed> {
    let mut shelf = Shelf(Vec::new());
    for game in added {
        shelf.add(Listed {
            id: game.id.clone(),
            title: game.title.clone(),
            source: MANUAL_SOURCE,
            launch: LaunchPlan::Executable(game.program.clone()),
            folder: None,
            program: Some(game.program.clone()),
            art: None,
        });
    }
    if stores {
        let own = shelf.0.len();
        steam(sys, &mut shelf);
        epic(sys, &mut shelf);
        gog(sys, &mut shelf);
        ubisoft(sys, &mut shelf);
        ea(sys, &mut shelf);
        xbox(sys, xbox_roots, &mut shelf);
        shelf.0[own..].sort_by_key(|game| game.title.to_lowercase());
    }
    shelf.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    #[test]
    fn lists_the_games_of_each_store() {
        let mut sys = FakeSystem::new();
        let steam = sys.root.join("Steam");
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            steam.to_str().unwrap(),
        );
        for (id, name) in [
            (620, "Portal 2"),
            (228_980, "Steamworks Common Redistributables"),
            (730, "Counter-Strike 2"),
        ] {
            sys.file(
                format!("Steam/steamapps/appmanifest_{id}.acf"),
                &format!("\"name\" \"{name}\"\n\"installdir\" \"{id}\""),
            );
            sys.file(format!("Steam/steamapps/common/{id}/game.exe"), "");
        }
        sys.file("Steam/appcache/librarycache/620/header.jpg", "");

        let exe = sys.file("Gog/Witcher/witcher.exe", "");
        let key = r"SOFTWARE\WOW6432Node\GOG.com\Games\12";
        for (name, value) in [
            ("gameName", "The Witcher"),
            ("path", exe.parent().unwrap().to_str().unwrap()),
            ("exe", exe.to_str().unwrap()),
        ] {
            sys.set_registry(Hive::LocalMachine, key, name, value);
        }

        sys.file(
            "XboxGames/Forza/Content/MicrosoftGame.config",
            r#"<Game><Identity Name="Microsoft.Forza" Publisher="CN=x"/>
            <ExecutableList><Executable Name="f.exe" Id="App"/></ExecutableList>
            <ShellVisuals DefaultDisplayName="Forza &amp; Co"/></Game>"#,
        );
        sys.set_registry(
            Hive::CurrentUser,
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\Microsoft.Forza_1.0.0.0_x64__8wekyb3d8bbwe",
            "DisplayName",
            "Forza",
        );

        let own = Added {
            id: "own-1".into(),
            title: "Mine".into(),
            program: exe.with_file_name("mine.exe"),
        };
        let roots = [sys.root.join("XboxGames")];
        let found = scan(&sys, true, std::slice::from_ref(&own), &roots);
        let titles: Vec<_> = found.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Mine", "Forza & Co", "Portal 2", "The Witcher"]);
        assert!(found[2].art.is_some());
        assert_eq!(
            found[1].launch,
            LaunchPlan::StoreApp("Microsoft.Forza_8wekyb3d8bbwe!App".into())
        );
        assert_eq!(scan(&sys, false, &[own], &roots).len(), 1);
    }
}
