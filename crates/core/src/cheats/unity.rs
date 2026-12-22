//! Unity games run mods through BepInEx: a `winhttp.dll` beside the game that
//! loads whatever is in `BepInEx/plugins`. Tabesh adds its plugin, and BepInEx
//! itself when the player does not have it already.

use super::Installed;
use std::path::{Component, Path, PathBuf};
use std::{fs, io};

const PLUGIN: &str = "BepInEx/plugins/TabeshCheats";
const LOADER: &str = "BepInEx/core/BepInEx.dll";
/// Present when BepInEx was put there by Tabesh, so it may be taken away.
const MARK: &str = "BepInEx/TabeshCheats.loader";
/// What BepInEx keeps outside its own folder.
const ROOT_FILES: [&str; 3] = ["winhttp.dll", "doorstop_config.ini", ".doorstop_version"];

/// The plugin's folder, where it keeps `state.json` and `status.json`.
pub fn folder(game_dir: &Path) -> PathBuf {
    game_dir.join(PLUGIN)
}

pub fn installed(game_dir: &Path) -> Installed {
    if folder(game_dir).join("TabeshCheats.dll").is_file() {
        Installed::Yes
    } else if game_dir.join("winhttp.dll").exists() && !game_dir.join(LOADER).is_file() {
        // Some other tool loads itself the same way.
        Installed::Taken
    } else {
        Installed::No
    }
}

/// Writes the plugin and, unless the player has their own, BepInEx. `files`
/// are paths below the game's folder and their contents; this also replaces an
/// older copy. Fails with [`io::ErrorKind::AlreadyExists`] if another tool is
/// in the way.
pub fn install(game_dir: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    if installed(game_dir) == Installed::Taken {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if files.is_empty() {
        return Err(io::Error::other("this build does not include the plugin"));
    }
    let players_own = game_dir.join(LOADER).is_file() && !game_dir.join(MARK).exists();
    if !players_own {
        // First, so that a half-made install can still be removed.
        write(game_dir, MARK, b"BepInEx here was installed by Tabesh.\n")?;
    }
    for (path, content) in files {
        if !players_own || path.starts_with(PLUGIN) {
            write(game_dir, path, content)?;
        }
    }
    Ok(())
}

pub fn uninstall(game_dir: &Path) -> io::Result<()> {
    missing_is_fine(fs::remove_dir_all(folder(game_dir)))?;
    if !game_dir.join(MARK).exists() {
        return Ok(());
    }
    // Other mods added since then still need the loader.
    let others = fs::read_dir(game_dir.join("BepInEx/plugins"))
        .is_ok_and(|mut entries| entries.next().is_some());
    if others {
        return fs::remove_file(game_dir.join(MARK));
    }
    for file in ROOT_FILES {
        missing_is_fine(fs::remove_file(game_dir.join(file)))?;
    }
    // The mark goes last, with the folder.
    missing_is_fine(fs::remove_dir_all(game_dir.join("BepInEx")))
}

fn missing_is_fine(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn write(game_dir: &Path, path: &str, content: &[u8]) -> io::Result<()> {
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let target = game_dir.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    const FILES: &[(&str, &[u8])] = &[
        ("winhttp.dll", b"proxy"),
        ("doorstop_config.ini", b"config"),
        ("BepInEx/core/BepInEx.dll", b"loader"),
        ("BepInEx/plugins/TabeshCheats/TabeshCheats.dll", b"plugin"),
    ];

    #[test]
    fn adds_and_removes_the_loader_and_the_plugin() {
        let sys = FakeSystem::new();
        let exe = sys.file("Muck/Muck.exe", "");
        let game = exe.parent().unwrap();
        assert_eq!(installed(game), Installed::No);
        uninstall(game).unwrap();

        install(game, FILES).unwrap();
        install(game, FILES).unwrap();
        assert_eq!(installed(game), Installed::Yes);
        assert!(game.join("winhttp.dll").is_file());
        // BepInEx writes its own things while the game runs.
        sys.file("Muck/BepInEx/config/BepInEx.cfg", "");

        uninstall(game).unwrap();
        assert_eq!(installed(game), Installed::No);
        assert!(!game.join("BepInEx").exists());
        assert!(!game.join("winhttp.dll").exists());
        assert!(exe.is_file());
    }

    #[test]
    fn leaves_the_players_own_bepinex_alone() {
        let sys = FakeSystem::new();
        let loader = sys.file("Muck/BepInEx/core/BepInEx.dll", "theirs");
        let game = sys.root.join("Muck");
        sys.file("Muck/winhttp.dll", "theirs");
        install(&game, FILES).unwrap();
        assert_eq!(fs::read_to_string(&loader).unwrap(), "theirs");
        uninstall(&game).unwrap();
        assert!(loader.is_file());
        assert!(game.join("winhttp.dll").is_file());
        assert!(!folder(&game).exists());
    }

    #[test]
    fn keeps_the_loader_for_mods_added_later() {
        let sys = FakeSystem::new();
        let game = sys.root.join("Muck");
        install(&game, FILES).unwrap();
        let other = sys.file("Muck/BepInEx/plugins/Other.dll", "");
        uninstall(&game).unwrap();
        assert!(other.is_file());
        assert!(game.join("winhttp.dll").is_file());
        assert_eq!(installed(&game), Installed::No);
    }

    #[test]
    fn refuses_another_loader_and_paths_outside_the_game() {
        let sys = FakeSystem::new();
        let other = sys.file("Muck/winhttp.dll", "other");
        let game = sys.root.join("Muck");
        assert_eq!(installed(&game), Installed::Taken);
        assert!(install(&game, FILES).is_err());
        uninstall(&game).unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "other");
        fs::remove_file(other).unwrap();
        assert!(install(&game, &[("../escape", b"")]).is_err());
        assert!(install(&game, &[]).is_err());
    }
}
