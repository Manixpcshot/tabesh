//! Running a game "borderless": it fills the screen like full screen does, but
//! an overlay and the cheat menu can sit above it, and it is not minimised when
//! they take the focus. This edits the one display setting the game keeps, in
//! its settings file or (for Unity games) the registry, and can put it back.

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

    /// Whether `value` means the game takes the screen over, rather than being
    /// in a window of the player's choosing.
    fn exclusive(&self, value: &str) -> bool {
        match self.format {
            Format::Windowed => value == "0",
            Format::Fullscreen => value == "true",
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

    /// Writes `value`, returning what was there. With `only_exclusive`, a
    /// windowed game is left as it is.
    fn set(&self, value: &str, only_exclusive: bool) -> io::Result<Option<String>> {
        let mut text = fs::read_to_string(&self.path)?;
        let Some(at) = self.find(&text) else {
            return Ok(None);
        };
        let previous = text[at.clone()].to_string();
        if previous != value && (!only_exclusive || self.exclusive(&previous)) {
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
/// be put back. Returns how many files hold the setting. With `only_exclusive`
/// (Tabesh acting on its own) a windowed game is left alone.
pub fn make_borderless(
    files: &[DisplayFile],
    previous: &mut Previous,
    only_exclusive: bool,
) -> io::Result<usize> {
    let mut found = 0;
    for file in files.iter().filter(|f| f.path.is_file()) {
        let Some(was) = file.set(file.borderless(), only_exclusive)? else {
            continue;
        };
        found += 1;
        if was != file.borderless() && (!only_exclusive || file.exclusive(&was)) {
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
            file.set(value, false)?;
        }
    }
    Ok(())
}

/// A value of a Unity game's `PlayerPrefs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pref {
    Number(u32),
    Bytes(Vec<u8>),
}

/// Where Unity keeps `PlayerPrefs`: values below a key of the current user.
pub trait Prefs {
    fn read(&self, key: &str, name: &str) -> Option<Pref>;
    fn write(&self, key: &str, name: &str, value: &Pref) -> io::Result<()>;
    fn delete(&self, key: &str, name: &str) -> io::Result<()>;
}

/// Unity's own setting; the number is its hash of the name.
const SCREEN_MODE: &str = "Screenmanager Fullscreen mode_h3630240806";
/// Muck applies the mode from its own save when it starts, over Unity's.
const MUCK_SAVE: &str = "save_h2088338340";
const EXCLUSIVE: u32 = 0;
const BORDERLESS: u32 = 1;

/// The registry key of the Unity game in `game_dir`, from the company and
/// product names Unity writes beside its data. `None` for other games.
pub fn unity_key(game_dir: &Path) -> Option<String> {
    let info = fs::read_dir(game_dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with("_Data"))
        .find_map(|entry| fs::read_to_string(entry.path().join("app.info")).ok())?;
    let mut names = info
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.contains('\\'));
    let (company, product) = (names.next()?, names.next()?);
    Some(format!(r"Software\{company}\{product}"))
}

/// `save` with the mode in Muck's XML changed from `from` to `to`.
fn muck_mode(save: &[u8], from: u32, to: u32) -> Option<Vec<u8>> {
    let tag = |mode| format!("<fullscreenMode>{mode}</fullscreenMode>").into_bytes();
    let (old, new) = (tag(from), tag(to));
    let at = save.windows(old.len()).position(|part| part == old)?;
    let mut changed = save.to_vec();
    changed.splice(at..at + old.len(), new);
    Some(changed)
}

/// Turns exclusive full screen into borderless for the Unity game at `key`. A
/// windowed game is left alone.
pub fn make_unity_borderless(
    prefs: &dyn Prefs,
    key: &str,
    previous: &mut Previous,
) -> io::Result<()> {
    let mode = prefs.read(key, SCREEN_MODE);
    // Absent until the game has run once, and then full screen may be exclusive.
    if mode.is_none() || mode == Some(Pref::Number(EXCLUSIVE)) {
        prefs.write(key, SCREEN_MODE, &Pref::Number(BORDERLESS))?;
        let was = mode.map_or("", |_| "0");
        previous
            .entry(format!("{key}|{SCREEN_MODE}"))
            .or_insert_with(|| was.into());
    }
    if let Some(Pref::Bytes(save)) = prefs.read(key, MUCK_SAVE) {
        if let Some(changed) = muck_mode(&save, EXCLUSIVE, BORDERLESS) {
            prefs.write(key, MUCK_SAVE, &Pref::Bytes(changed))?;
            previous
                .entry(format!("{key}|{MUCK_SAVE}"))
                .or_insert_with(|| "0".into());
        }
    }
    Ok(())
}

/// Puts back what [`make_unity_borderless`] changed.
pub fn restore_unity(prefs: &dyn Prefs, key: &str, previous: &Previous) -> io::Result<()> {
    if let Some(was) = previous.get(&format!("{key}|{SCREEN_MODE}")) {
        match was.parse() {
            Ok(mode) => prefs.write(key, SCREEN_MODE, &Pref::Number(mode))?,
            Err(_) => prefs.delete(key, SCREEN_MODE)?,
        }
    }
    if previous.contains_key(&format!("{key}|{MUCK_SAVE}")) {
        // The rest of the save has moved on; only the mode goes back.
        if let Some(Pref::Bytes(save)) = prefs.read(key, MUCK_SAVE) {
            if let Some(changed) = muck_mode(&save, BORDERLESS, EXCLUSIVE) {
                prefs.write(key, MUCK_SAVE, &Pref::Bytes(changed))?;
            }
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
        assert_eq!(make_borderless(&files, &mut previous, false).unwrap(), 1);
        assert_eq!(fs::read_to_string(&path).unwrap(), after);
        // Doing it again must not forget the original.
        assert_eq!(make_borderless(&files, &mut previous, false).unwrap(), 1);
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
        assert_eq!(
            make_borderless(&files, &mut Previous::new(), false).unwrap(),
            0
        );
    }

    #[test]
    fn on_its_own_leaves_a_windowed_game_alone() {
        let sys = FakeSystem::new();
        let windowed = "<windowed value=\"1\" />";
        let path = sys.file("docs/Rockstar Games/GTA V/settings.xml", windowed);
        let files = display_files("gta-v", &sys.root.join("docs"), &sys.root);
        let mut previous = Previous::new();
        make_borderless(&files, &mut previous, true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), windowed);
        assert!(previous.is_empty());
    }

    #[derive(Default)]
    struct FakePrefs(std::cell::RefCell<BTreeMap<String, Pref>>);

    impl Prefs for FakePrefs {
        fn read(&self, _key: &str, name: &str) -> Option<Pref> {
            self.0.borrow().get(name).cloned()
        }

        fn write(&self, _key: &str, name: &str, value: &Pref) -> io::Result<()> {
            self.0.borrow_mut().insert(name.into(), value.clone());
            Ok(())
        }

        fn delete(&self, _key: &str, name: &str) -> io::Result<()> {
            self.0.borrow_mut().remove(name);
            Ok(())
        }
    }

    #[test]
    fn finds_a_unity_games_registry_key() {
        let sys = FakeSystem::new();
        assert_eq!(unity_key(&sys.root), None);
        sys.file("Muck/Muck_Data/app.info", "Dani\nMuck");
        assert_eq!(
            unity_key(&sys.root.join("Muck")).as_deref(),
            Some(r"Software\Dani\Muck")
        );
    }

    #[test]
    fn makes_muck_borderless_and_puts_it_back() {
        let prefs = FakePrefs::default();
        let save = |mode| {
            Pref::Bytes(format!("<a><fullscreenMode>{mode}</fullscreenMode></a>\0").into_bytes())
        };
        prefs.write("k", MUCK_SAVE, &save(0)).unwrap();
        let mut previous = Previous::new();
        make_unity_borderless(&prefs, "k", &mut previous).unwrap();
        make_unity_borderless(&prefs, "k", &mut previous).unwrap();
        assert_eq!(prefs.read("k", MUCK_SAVE), Some(save(1)));
        assert_eq!(prefs.read("k", SCREEN_MODE), Some(Pref::Number(1)));
        restore_unity(&prefs, "k", &previous).unwrap();
        assert_eq!(prefs.read("k", MUCK_SAVE), Some(save(0)));
        assert_eq!(prefs.read("k", SCREEN_MODE), None);
    }
}
