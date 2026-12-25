//! User preferences, stored as JSON in the app's config directory.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};
use tabesh_core::display::Previous;
use tabesh_core::overlay::Anchor;
use tabesh_core::widgets::find_widget;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub preferences: Preferences,
    /// Per-game overlay preferences, keyed by game id.
    pub overlays: BTreeMap<String, OverlaySettings>,
    /// How each game's page and card look, keyed by game id.
    pub pages: BTreeMap<String, PageSettings>,
    /// Games kept borderless, with the original values of their settings files.
    pub fill_screen: BTreeMap<String, Previous>,
    /// Game locations chosen by hand, keyed by game id.
    pub game_paths: BTreeMap<String, PathBuf>,
    /// Games whose own cheat codes the player has switched on in Tabesh.
    pub typed_cheats: BTreeSet<String>,
    /// Games whose screen mode the player switched back; Tabesh leaves them be.
    pub fill_screen_off: BTreeSet<String>,
    /// Installing RivaTuner failed or was declined, so Tabesh stops trying.
    pub rtss_declined: bool,
    /// Games pinned to the front of the library.
    pub favorites: BTreeSet<String>,
    /// Programs the user added to the library.
    pub custom_games: Vec<CustomGame>,
    /// Store games the user took out of it.
    pub hidden_games: BTreeSet<String>,
    /// Saved lighting looks, and the one each game brings with it.
    pub lighting: Vec<crate::rgb::Profile>,
    pub game_lighting: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomGame {
    pub id: String,
    pub title: String,
    pub program: PathBuf,
}

/// App-wide choices.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// `en` or `fa`.
    pub language: String,
    /// Launcher accent colour, `#rrggbb`.
    pub accent: String,
    /// `compact` or `large`.
    pub card_size: String,
    pub reduce_motion: bool,
    pub minimize_on_launch: bool,
    /// Global shortcut that hides or shows the overlay.
    pub hotkey: Hotkey,
    /// How often the overlay refreshes.
    pub refresh_ms: u32,
    /// Look for a new release when Tabesh starts.
    pub check_updates: bool,
    /// Live system readings under the games.
    pub show_dashboard: bool,
    /// Who draws the in-game overlay.
    pub renderer: Renderer,
    /// The name of a colour theme in `ui/app.js`, or `custom`.
    pub theme: String,
    /// `sharp`, `soft` or `round`.
    pub corners: String,
    /// Size of the whole interface, in percent.
    pub zoom: u16,
    /// The `custom` theme's window and panel colours, `#rrggbb`.
    pub custom_background: String,
    pub custom_panel: String,
    /// Decoration of the window background: `glow`, `aurora`, `grid` or `none`.
    pub backdrop: String,
    /// Whether the user's own picture is behind the launcher.
    pub wallpaper: bool,
    /// How much that picture is covered by the theme colour, in percent.
    pub wallpaper_dim: u8,
    /// Translucent cards and panels.
    pub glass: bool,
    /// Switch games with an overlay or cheats from exclusive full screen to
    /// borderless without being asked.
    pub auto_borderless: bool,
    /// Install RivaTuner without being asked, for games with an overlay.
    pub auto_rtss: bool,
    /// When Windows starts Tabesh, go straight to the taskbar.
    pub start_minimized: bool,
    /// Show Tabesh again when a game it minimised for has closed.
    pub restore_after_game: bool,
    /// Library order: `default`, `name`, `played` or `recent`.
    pub library_sort: String,
    /// Library filter chip: `all`, `favorites`, `ready`, `running`, `cheats` or `missing`.
    pub library_filter: String,
    /// Free memory by itself: `off`, `game` (as one starts) or `always`.
    pub ram_auto: String,
    /// Ask for administrator rights as Tabesh starts, so nothing asks later.
    pub run_as_admin: bool,
    /// Show every game the stores have installed, not only the known ones.
    pub all_games: bool,
    /// Closing the window keeps Tabesh beside the clock, counting play time.
    pub close_to_tray: bool,
    /// Degrees Celsius that bring a warning; zero for none.
    pub temp_alert: u32,
}

impl Preferences {
    /// Keeps values coming from the UI or a file in range.
    pub fn sanitize(&mut self) {
        self.wallpaper_dim = self.wallpaper_dim.min(95);
        self.zoom = self.zoom.clamp(80, 150);
        self.refresh_ms = self.refresh_ms.clamp(250, 2000);
        self.temp_alert = self.temp_alert.min(110);
        if !matches!(
            self.library_filter.as_str(),
            "all" | "favorites" | "ready" | "running" | "cheats" | "missing"
        ) {
            self.library_filter = "all".into();
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: "en".into(),
            accent: "#7c8cff".into(),
            card_size: "large".into(),
            reduce_motion: false,
            minimize_on_launch: false,
            hotkey: Hotkey::CtrlShiftO,
            refresh_ms: 500,
            check_updates: true,
            show_dashboard: true,
            renderer: Renderer::Auto,
            theme: "night".into(),
            corners: "round".into(),
            zoom: 100,
            custom_background: "#101418".into(),
            custom_panel: "#1a2129".into(),
            backdrop: "glow".into(),
            wallpaper: false,
            wallpaper_dim: 65,
            glass: false,
            auto_borderless: true,
            auto_rtss: true,
            start_minimized: false,
            restore_after_game: true,
            library_sort: "default".into(),
            library_filter: "all".into(),
            ram_auto: "off".into(),
            run_as_admin: true,
            all_games: true,
            close_to_tray: true,
            temp_alert: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Renderer {
    /// Tabesh's window, or RivaTuner while a game is in exclusive fullscreen.
    Auto,
    /// Only Tabesh's window.
    Window,
    /// Always through RivaTuner Statistics Server.
    Rtss,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// One reading per row.
    #[default]
    Panel,
    /// Readings side by side in a slim strip.
    Bar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hotkey {
    Off,
    CtrlShiftO,
    CtrlAltO,
    CtrlShiftF10,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub enabled: bool,
    #[serde(with = "AnchorDef")]
    pub corner: Anchor,
    /// Distance from the game window's edges, in unscaled pixels.
    pub margin_x: u16,
    pub margin_y: u16,
    /// Size in percent.
    pub scale: u16,
    /// Percent.
    pub opacity: u8,
    /// `#rrggbb`; `None` uses the game's colour.
    pub accent: Option<String>,
    pub background: String,
    pub show_title: bool,
    pub show_bars: bool,
    pub layout: Layout,
    /// Visible widget ids, top to bottom.
    pub widgets: Vec<String>,
    /// A spot chosen by dragging, in thousandths across and down; replaces the
    /// corner and margins.
    pub free: Option<[u16; 2]>,
    /// Width of the panel layout, in unscaled pixels.
    pub width: u16,
    /// Corner rounding, in unscaled pixels.
    pub radius: u8,
    /// Space between readings.
    pub spacing: u8,
    /// One of [`FONTS`].
    pub font: String,
    /// `#rrggbb`.
    pub text_color: String,
    pub label_color: String,
    /// Off leaves only the text over the game.
    pub show_background: bool,
    /// The accent line down the left side.
    pub show_stripe: bool,
    pub border: bool,
    /// Shown instead of "TABESH · game".
    pub title: Option<String>,
}

/// Fonts that come with Windows.
pub const FONTS: [&str; 7] = [
    "Segoe UI",
    "Bahnschrift",
    "Consolas",
    "Arial",
    "Tahoma",
    "Verdana",
    "Impact",
];

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            corner: Anchor::default(),
            margin_x: 16,
            margin_y: 16,
            scale: 100,
            opacity: 85,
            accent: None,
            background: "#0c0e16".into(),
            show_title: true,
            show_bars: true,
            layout: Layout::Panel,
            widgets: ["fps", "cpu", "gpu", "ram"].map(String::from).to_vec(),
            free: None,
            width: 250,
            radius: 8,
            spacing: 6,
            font: FONTS[0].into(),
            text_color: "#f0f3fc".into(),
            label_color: "#969eb4".into(),
            show_background: true,
            show_stripe: true,
            border: false,
            title: None,
        }
    }
}

impl OverlaySettings {
    /// Keeps values coming from the UI or a hand-edited file in range.
    pub fn sanitize(&mut self) {
        self.margin_x = self.margin_x.min(400);
        self.margin_y = self.margin_y.min(400);
        self.scale = self.scale.clamp(50, 300);
        self.opacity = self.opacity.clamp(10, 100);
        self.free = self.free.map(|spot| spot.map(|part| part.min(1000)));
        self.width = self.width.clamp(180, 460);
        self.radius = self.radius.min(24);
        self.spacing = self.spacing.min(20);
        if !FONTS.contains(&self.font.as_str()) {
            self.font = FONTS[0].into();
        }
        self.title = self
            .title
            .take()
            .map(|title| title.trim().chars().take(40).collect::<String>())
            .filter(|title| !title.is_empty());
        let mut seen = Vec::new();
        self.widgets.retain(|id| {
            let keep = find_widget(id).is_some() && !seen.contains(id);
            seen.push(id.clone());
            keep
        });
    }
}

/// The height of the picture at the top of a game's page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Banner {
    Small,
    Medium,
    #[default]
    Large,
}

/// Where the Play button sits under the picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// The blocks of a game page's overview, in the default order.
pub const BLOCKS: [&str; 4] = ["overlay", "system", "tools", "location"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PageSettings {
    /// Shown instead of the game's title.
    pub name: Option<String>,
    /// `#rrggbb`; `None` uses the game's colour.
    pub accent: Option<String>,
    pub banner: Banner,
    /// How much the picture is darkened, in percent.
    pub dim: u8,
    /// Blur of the picture, in pixels.
    pub blur: u8,
    pub show_title: bool,
    pub align: Align,
    /// Visible blocks, top to bottom.
    pub blocks: Vec<String>,
    /// Whether the user's own picture replaces the built-in one.
    pub art: bool,
}

impl Default for PageSettings {
    fn default() -> Self {
        Self {
            name: None,
            accent: None,
            banner: Banner::Large,
            dim: 20,
            blur: 0,
            show_title: true,
            align: Align::Start,
            blocks: BLOCKS.map(String::from).to_vec(),
            art: false,
        }
    }
}

impl PageSettings {
    pub fn sanitize(&mut self) {
        self.name = self
            .name
            .take()
            .map(|name| name.trim().chars().take(60).collect::<String>())
            .filter(|name| !name.is_empty());
        self.dim = self.dim.min(90);
        self.blur = self.blur.min(20);
        let mut seen = Vec::new();
        self.blocks.retain(|id| {
            let keep = BLOCKS.contains(&id.as_str()) && !seen.contains(id);
            seen.push(id.clone());
            keep
        });
    }
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Anchor", rename_all = "kebab-case")]
enum AnchorDef {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Settings {
    /// A missing or unreadable file just means defaults. A file that exists but
    /// cannot be understood is kept aside, so the next save does not destroy it.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        // PowerShell and Notepad may prepend a byte order mark.
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_else(|_| {
            let _ = fs::rename(path, path.with_extension("json.bad"));
            Self::default()
        })
    }

    /// Takes the choices from a backup file. What describes the state of this
    /// PC (pictures, changed game files, switched-on cheats) stays as it is.
    /// `false` if the text is not a Tabesh backup.
    pub fn import(&mut self, text: &str) -> bool {
        let text = text.trim_start_matches('\u{feff}');
        // Every field has a default, so any JSON object would otherwise pass.
        let is_backup = serde_json::from_str::<serde_json::Value>(text)
            .is_ok_and(|value| value["preferences"].is_object());
        let Ok(mut backup) = serde_json::from_str::<Settings>(text) else {
            return false;
        };
        if !is_backup {
            return false;
        }
        backup.preferences.sanitize();
        backup.preferences.wallpaper = self.preferences.wallpaper;
        for (id, page) in &mut backup.pages {
            page.art = self.pages.get(id).is_some_and(|current| current.art);
        }
        for (id, current) in &self.pages {
            if current.art {
                backup.pages.entry(id.clone()).or_insert_with(|| current.clone());
            }
        }
        self.preferences = backup.preferences;
        self.overlays = backup.overlays;
        self.pages = backup.pages;
        self.game_paths = backup.game_paths;
        self.favorites = backup.favorites;
        self.custom_games = backup.custom_games;
        self.hidden_games = backup.hidden_games;
        self.lighting = backup.lighting;
        self.game_lighting = backup.game_lighting;
        true
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // Write then rename so a crash cannot leave a truncated file behind.
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }
}
