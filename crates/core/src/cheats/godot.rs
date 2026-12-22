//! Brotato is a Godot game, which reads an `override.cfg` next to its
//! executable; Tabesh uses that to load one script of its own.

use super::Installed;
use std::path::{Path, PathBuf};
use std::{fs, io};

const BROTATO_SCRIPT: &str = include_str!("brotato.gd");

/// How Tabesh knows an `override.cfg` is its own.
const MARK: &str = "; Tabesh cheats";
const OVERRIDE: &str = "override.cfg";
const FOLDER: &str = "TabeshCheats";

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
}
