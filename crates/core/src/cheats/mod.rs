//! Single-player cheats. No game file is changed and no memory is read or
//! written from outside; what Tabesh adds to a game it can remove again.
//!
//! There are three ways in, one per kind of game:
//!
//! - [`godot`]: a script the game loads by itself (Brotato).
//! - [`unity`]: a plugin loaded by BepInEx, the usual mod loader (Muck).
//! - [`codes`]: the game's own cheat codes, typed for the player (GTA V, RDR2).

pub mod codes;
pub mod godot;
pub mod unity;

use std::path::Path;
use std::{fs, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheatKind {
    Godot,
    Unity,
    Typed(&'static codes::Typed),
}

impl CheatKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Godot => "script",
            Self::Unity => "plugin",
            Self::Typed(_) => "typed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    No,
    Yes,
    /// Another tool or mod is where Tabesh would go; Tabesh leaves it alone.
    Taken,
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
