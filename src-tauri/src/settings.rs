//! User preferences, stored as JSON in the app's config directory.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{fs, io, path::Path};
use tabesh_core::overlay::Corner;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Per-game overlay preferences, keyed by game id.
    pub overlays: BTreeMap<String, OverlaySettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub enabled: bool,
    #[serde(with = "CornerDef")]
    pub corner: Corner,
    /// Percent, kept within [`OPACITY_RANGE`].
    pub opacity: u8,
    /// Widget ids the user switched off; new widgets are visible by default.
    pub hidden_widgets: Vec<String>,
}

pub const OPACITY_RANGE: std::ops::RangeInclusive<u8> = 30..=100;

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            corner: Corner::default(),
            opacity: 85,
            hidden_widgets: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Corner", rename_all = "kebab-case")]
enum CornerDef {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Settings {
    /// A missing or unreadable file just means defaults.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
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
