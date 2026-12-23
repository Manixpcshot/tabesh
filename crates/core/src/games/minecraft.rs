//! Minecraft: Java Edition with the official Minecraft Launcher.

use crate::cheats::{codes, CheatKind};
use super::{Feature, FeatureKind, Game};
use crate::{Detection, LaunchPlan, Note, ProcessInfo, System};
use std::fs;
use std::path::Path;

const STORE_PACKAGE: &str = "Microsoft.4297127D64EC6_8wekyb3d8bbwe";

/// Main classes of vanilla and mod-loader clients.
const CLIENT_MAIN_CLASSES: [&str; 3] = [
    "net.minecraft.client.main.Main",
    "net.fabricmc.loader.impl.launch.knot.KnotClient",
    "org.quiltmc.loader.impl.launch.knot.KnotClient",
];

pub struct MinecraftJava;

impl Game for MinecraftJava {
    fn cheats(&self) -> Option<CheatKind> {
        Some(CheatKind::Typed(&codes::MINECRAFT_JAVA))
    }

    fn id(&self) -> &'static str {
        "minecraft-java"
    }

    fn title(&self) -> &'static str {
        "Minecraft Java"
    }

    fn detect(&self, sys: &dyn System) -> Detection {
        let has_game = sys
            .dir("APPDATA")
            .is_some_and(|appdata| has_client_jar(&appdata.join(".minecraft").join("versions")));
        match (find_launcher(sys), has_game) {
            (Some((source, launch)), true) => Detection::found(source, launch),
            (Some(_), false) => Detection {
                installation: None,
                note: Some(Note::DownloadGameFirst),
            },
            (None, true) => Detection {
                installation: None,
                note: Some(Note::LauncherMissing),
            },
            (None, false) => Detection::default(),
        }
    }

    // A launcher, not the game: these start Java for us.
    fn opengl(&self) -> bool {
        true
    }

    fn manual_executables(&self) -> &'static [&'static str] {
        &[
            "MinecraftLauncher.exe",
            "Minecraft.exe",
            "prismlauncher.exe",
            "MultiMC.exe",
        ]
    }

    fn is_game_process(&self, process: &ProcessInfo) -> bool {
        if !is_java(&process.name) {
            return false;
        }
        let has = |wanted: &str| process.args.iter().any(|a| a == wanted);
        CLIENT_MAIN_CLASSES.iter().any(|class| has(class))
            // Forge and NeoForge use their own main class but keep these.
            || (has("--accessToken") && has("--assetIndex"))
            // Some third-party launchers hide the arguments; the window title remains.
            || process
                .window_titles
                .iter()
                .any(|t| t.starts_with("Minecraft") && !t.to_lowercase().contains("server"))
    }

    fn needs_window_titles(&self, executable: &str) -> bool {
        is_java(executable)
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

fn is_java(executable: &str) -> bool {
    executable.eq_ignore_ascii_case("javaw.exe") || executable.eq_ignore_ascii_case("java.exe")
}

fn find_launcher(sys: &dyn System) -> Option<(&'static str, LaunchPlan)> {
    let store_package = sys
        .dir("LOCALAPPDATA")
        .map(|dir| dir.join("Packages").join(STORE_PACKAGE));
    if store_package.is_some_and(|dir| dir.is_dir()) {
        let app_id = format!("{STORE_PACKAGE}!Minecraft");
        return Some(("Minecraft Launcher", LaunchPlan::StoreApp(app_id)));
    }

    let classic = ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(|var| sys.dir(var))
        .map(|dir| dir.join("Minecraft Launcher").join("MinecraftLauncher.exe"));
    let xbox = sys.dir("SystemDrive").map(|drive| {
        // `SystemDrive` is "C:" without a separator, so add one explicitly.
        let root = format!("{}{}", drive.display(), std::path::MAIN_SEPARATOR);
        Path::new(&root)
            .join("XboxGames")
            .join("Minecraft Launcher")
            .join("Content")
            .join("Minecraft.exe")
    });
    classic
        .chain(xbox)
        .find(|exe| exe.is_file())
        .map(|exe| ("Minecraft Launcher", LaunchPlan::Executable(exe)))
}

/// True when at least one version has actually been downloaded.
fn has_client_jar(versions: &Path) -> bool {
    let Ok(entries) = fs::read_dir(versions) else {
        return false;
    };
    entries.flatten().any(|version| {
        let mut jar = version.file_name();
        jar.push(".jar");
        version.path().join(jar).is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    const LAUNCHER: &str = "ProgramFiles(x86)/Minecraft Launcher/MinecraftLauncher.exe";
    const JAR: &str = "APPDATA/.minecraft/versions/1.21.4/1.21.4.jar";

    #[test]
    fn needs_both_launcher_and_game_files() {
        let sys = FakeSystem::new();
        assert_eq!(MinecraftJava.detect(&sys), Detection::default());

        sys.file(LAUNCHER, "");
        let launcher_only = MinecraftJava.detect(&sys);
        assert!(launcher_only.installation.is_none() && launcher_only.note.is_some());

        let jar = sys.file(JAR, "");
        assert!(matches!(
            MinecraftJava.detect(&sys).installation,
            Some(crate::Installation {
                launch: LaunchPlan::Executable(_),
                ..
            })
        ));

        fs::remove_file(sys.root.join(LAUNCHER)).unwrap();
        let game_only = MinecraftJava.detect(&sys);
        assert!(game_only.installation.is_none() && game_only.note.is_some());
        assert!(jar.is_file());
    }

    #[test]
    fn prefers_the_store_launcher() {
        let sys = FakeSystem::new();
        sys.file(JAR, "");
        sys.file(LAUNCHER, "");
        fs::create_dir_all(sys.root.join("LOCALAPPDATA/Packages").join(STORE_PACKAGE)).unwrap();
        assert_eq!(
            MinecraftJava.detect(&sys).installation.map(|i| i.launch),
            Some(LaunchPlan::StoreApp(format!("{STORE_PACKAGE}!Minecraft")))
        );
    }

    #[test]
    fn tells_the_client_apart_from_other_java_programs() {
        let java = |args: &[&str], titles: &[&str]| ProcessInfo {
            pid: 1,
            name: "javaw.exe".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            window_titles: titles.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let game = MinecraftJava;
        assert!(game.is_game_process(&java(&["net.minecraft.client.main.Main"], &[])));
        assert!(game.is_game_process(&java(&["--accessToken", "x", "--assetIndex", "19"], &[])));
        assert!(game.is_game_process(&java(&[], &["Minecraft* 1.21.4"])));
        assert!(!game.is_game_process(&java(&["-jar", "server.jar"], &["Minecraft server"])));
        assert!(!game.is_game_process(&java(&["-jar", "ide.jar"], &["IDE"])));
        let not_java = ProcessInfo {
            name: "explorer.exe".into(),
            window_titles: vec!["Minecraft".into()],
            ..Default::default()
        };
        assert!(!game.is_game_process(&not_java));
    }
}
