//! Running a game "borderless": it fills the screen like full screen does, but
//! an overlay can sit above it. This edits the one display setting in the
//! game's own settings file, and can put it back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Debug, Clone, Copy)]
enum Format {
    /// `<Windowed value="0" />`, as Rockstar writes it.
    Windowed,
    /// `fullscreen:true`, as Minecraft writes it.
    Fullscreen,
}

#[derive(Debug)]
pub struct DisplayFile {
    pub path: PathBuf,
    format: Format,
}

/// Where `game_id` may keep its display setting. Not every file need exist.
pub fn display_files(game_id: &str, documents: &Path, appdata: &Path) -> Vec<DisplayFile> {
    let rockstar = documents.join("Rockstar Games");
    let windowed = |path| DisplayFile {
        path,
        format: Format::Windowed,
    };
    match game_id {
        "gta-v" => ["GTA V", "GTAV Enhanced"]
            .map(|folder| windowed(rockstar.join(folder).join("settings.xml")))
            .into(),
        "rdr2" => vec![windowed(
            rockstar
                .join("Red Dead Redemption 2")
                .join("Settings")
                .join("system.xml"),
        )],
        "minecraft-java" => vec![DisplayFile {
            path: appdata.join(".minecraft").join("options.txt"),
            format: Format::Fullscreen,
        }],
        _ => Vec::new(),
    }
}

impl DisplayFile {
    /// The value that means "not exclusive full screen".
    fn borderless(&self) -> &'static str {
        match self.format {
            Format::Windowed => "2",
            // Minecraft has no borderless mode; Tabesh stretches its window.
            Format::Fullscreen => "false",
        }
    }

    /// Where the value of the setting sits in `text`.
    fn find(&self, text: &str) -> Option<std::ops::Range<usize>> {
        let start = match self.format {
            Format::Windowed => {
                // ASCII lowercasing keeps every byte where it was.
                const TAG: &str = "<windowed value=\"";
                text.to_ascii_lowercase().find(TAG)? + TAG.len()
            }
            Format::Fullscreen => {
                const KEY: &str = "fullscreen:";
                let line = text
                    .match_indices(KEY)
                    .find(|&(at, _)| at == 0 || text[..at].ends_with('\n'))?;
                line.0 + KEY.len()
            }
        };
        let end = text[start..].find(['"', '\r', '\n']);
        Some(start..end.map_or(text.len(), |end| start + end))
    }

    /// Writes `value`, returning what was there.
    fn set(&self, value: &str) -> io::Result<Option<String>> {
        let mut text = fs::read_to_string(&self.path)?;
        let Some(at) = self.find(&text) else {
            return Ok(None);
        };
        let previous = text[at.clone()].to_string();
        if previous != value {
            let backup = self.path.with_extension("tabesh-backup");
            if !backup.exists() {
                fs::copy(&self.path, backup)?;
            }
            text.replace_range(at, value);
            fs::write(&self.path, text)?;
        }
        Ok(Some(previous))
    }
}

/// The original values, by file path.
pub type Previous = BTreeMap<String, String>;

/// Switches every settings file that exists, noting in `previous` what has to
/// be put back. Returns how many files hold the setting.
pub fn make_borderless(files: &[DisplayFile], previous: &mut Previous) -> io::Result<usize> {
    let mut found = 0;
    for file in files.iter().filter(|f| f.path.is_file()) {
        let Some(was) = file.set(file.borderless())? else {
            continue;
        };
        found += 1;
        if was != file.borderless() {
            let key = file.path.to_string_lossy().into_owned();
            previous.entry(key).or_insert(was);
        }
    }
    Ok(found)
}

/// Puts back what [`make_borderless`] changed. Only known files are touched.
pub fn restore(files: &[DisplayFile], previous: &Previous) -> io::Result<()> {
    for file in files.iter().filter(|f| f.path.is_file()) {
        if let Some(value) = previous.get(file.path.to_string_lossy().as_ref()) {
            file.set(value)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    fn round_trip(game: &str, relative: &str, before: &str, after: &str) {
        let sys = FakeSystem::new();
        let path = sys.file(relative, before);
        let files = display_files(game, &sys.root.join("docs"), &sys.root.join("appdata"));
        let mut previous = Previous::new();
        assert_eq!(make_borderless(&files, &mut previous).unwrap(), 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), after);
        // Doing it again must not forget the original.
        assert_eq!(make_borderless(&files, &mut previous).unwrap(), 1);
        restore(&files, &previous).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }

    #[test]
    fn changes_only_the_display_setting_and_puts_it_back() {
        round_trip(
            "gta-v",
            "docs/Rockstar Games/GTA V/settings.xml",
            "<video>\r\n  <Windowed value=\"0\" />\r\n  <VSync value=\"0\" />\r\n</video>",
            "<video>\r\n  <Windowed value=\"2\" />\r\n  <VSync value=\"0\" />\r\n</video>",
        );
        round_trip(
            "rdr2",
            "docs/Rockstar Games/Red Dead Redemption 2/Settings/system.xml",
            "<windowed value=\"1\" />",
            "<windowed value=\"2\" />",
        );
        round_trip(
            "minecraft-java",
            "appdata/.minecraft/options.txt",
            "fov:0.0\nfullscreen:true\nfullscreenResolution:x\n",
            "fov:0.0\nfullscreen:false\nfullscreenResolution:x\n",
        );
    }

    #[test]
    fn leaves_other_games_and_missing_files_alone() {
        let nowhere = Path::new("nowhere");
        assert!(display_files("brotato", nowhere, nowhere).is_empty());
        let files = display_files("gta-v", nowhere, nowhere);
        assert_eq!(make_borderless(&files, &mut Previous::new()).unwrap(), 0);
    }
}
