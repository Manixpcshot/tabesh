//! Single-player cheats. Brotato is a Godot game, which reads an `override.cfg`
//! next to its executable; Tabesh uses that to load one script of its own. No
//! game file is changed and no memory is touched, and removing the two entries
//! leaves the game exactly as it was.

use std::path::{Path, PathBuf};
use std::{fs, io};

const BROTATO_SCRIPT: &str = include_str!("brotato.gd");

/// How Tabesh knows an `override.cfg` is its own.
const MARK: &str = "; Tabesh cheats";
const OVERRIDE: &str = "override.cfg";
const FOLDER: &str = "TabeshCheats";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    No,
    Yes,
    /// Another tool or mod owns `override.cfg`; Tabesh leaves it alone.
    Taken,
}

/// Where the script keeps `state.json` and `status.json`.
pub fn folder(game_dir: &Path) -> PathBuf {
    game_dir.join(FOLDER)
}

pub fn installed(game_dir: &Path) -> Installed {
    match fs::read(game_dir.join(OVERRIDE)) {
        Ok(text) if text.starts_with(MARK.as_bytes()) => Installed::Yes,
        Ok(_) => Installed::Taken,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Installed::No,
        Err(_) => Installed::Taken,
    }
}

/// Puts the script in place, also over an older copy of itself. Fails with
/// [`io::ErrorKind::AlreadyExists`] if `override.cfg` is someone else's.
pub fn install(game_dir: &Path) -> io::Result<()> {
    if installed(game_dir) == Installed::Taken {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let folder = folder(game_dir);
    fs::create_dir_all(&folder)?;
    let script = folder.join("cheats.gd");
    fs::write(&script, BROTATO_SCRIPT)?;
    // Godot paths use forward slashes.
    let script = script.to_string_lossy().replace('\\', "/");
    fs::write(
        game_dir.join(OVERRIDE),
        format!("{MARK}: switch them off in Tabesh to remove this file.\n\n[autoload]\n\nTabeshCheats=\"*{script}\"\n"),
    )
}

pub fn uninstall(game_dir: &Path) -> io::Result<()> {
    if installed(game_dir) == Installed::Yes {
        fs::remove_file(game_dir.join(OVERRIDE))?;
    }
    match fs::remove_dir_all(folder(game_dir)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Copies a game's save folder, once: an existing `backup` is kept, because it
/// is older and so more likely to be free of cheats.
pub fn backup_saves(saves: &Path, backup: &Path) -> io::Result<()> {
    if !saves.is_dir() || backup.exists() {
        return Ok(());
    }
    // Copied aside first, so that a half-made backup is never mistaken for one.
    let partial = backup.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    copy_dir(saves, &partial)?;
    fs::rename(partial, backup)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if entry.file_name() != "logs" {
                copy_dir(&entry.path(), &target)?;
            }
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    #[test]
    fn installs_and_removes_only_its_own_files() {
        let sys = FakeSystem::new();
        let exe = sys.file("Brotato/Brotato.exe", "");
        let game = exe.parent().unwrap();
        assert_eq!(installed(game), Installed::No);
        uninstall(game).unwrap();

        install(game).unwrap();
        install(game).unwrap();
        assert_eq!(installed(game), Installed::Yes);
        let config = fs::read_to_string(game.join("override.cfg")).unwrap();
        assert!(config.contains("[autoload]"));
        assert!(config.contains("/TabeshCheats/cheats.gd\""));
        assert!(folder(game).join("cheats.gd").is_file());

        uninstall(game).unwrap();
        assert_eq!(installed(game), Installed::No);
        assert!(!folder(game).exists());
        assert!(exe.is_file());
    }

    #[test]
    fn leaves_another_tools_override_alone() {
        let sys = FakeSystem::new();
        let config = sys.file("Brotato/override.cfg", "[autoload]\n");
        let game = config.parent().unwrap();
        assert_eq!(installed(game), Installed::Taken);
        assert_eq!(
            install(game).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        uninstall(game).unwrap();
        assert_eq!(fs::read_to_string(config).unwrap(), "[autoload]\n");
    }

    #[test]
    fn keeps_the_first_backup_of_the_saves() {
        let sys = FakeSystem::new();
        let save = sys.file("Brotato/123/save.json", "clean");
        sys.file("Brotato/logs/log.txt", "");
        let saves = sys.root.join("Brotato");
        let backup = sys.root.join("backup");
        backup_saves(&saves, &backup).unwrap();
        fs::write(save, "cheated").unwrap();
        backup_saves(&saves, &backup).unwrap();
        assert_eq!(
            fs::read_to_string(backup.join("123/save.json")).unwrap(),
            "clean"
        );
        assert!(!backup.join("logs").exists());
    }
}
