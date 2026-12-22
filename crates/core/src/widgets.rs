//! Overlay widgets. To add one: add any reading it needs to [`Metrics`], add an
//! entry to `WIDGETS` and name it in `ui/i18n.js`.

use crate::frames::Frames;
use std::time::Duration;

/// Readings sampled once per refresh. Anything the PC cannot report is left
/// empty.
#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub ram_used: u64,
    pub ram_total: u64,
    /// Memory Windows is using as file cache.
    pub ram_cached: u64,
    /// Whole-system CPU load, 0..=1. `None` until two samples exist.
    pub cpu: Option<f32>,
    /// Load of the busiest graphics engine, 0..=1.
    pub gpu: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    /// Working set of the game's process.
    pub game_ram: Option<u64>,
    /// Network traffic as (download, upload) bytes per second.
    pub network: Option<(u64, u64)>,
    /// Frame rate of the running game.
    pub frames: Option<Frames>,
    /// Local wall-clock time as (hour, minute).
    pub time: Option<(u8, u8)>,
    /// How long the game on screen has been running.
    pub session: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub label: &'static str,
    pub value: String,
    /// Fill level of the bar under the value, 0..=1.
    pub ratio: Option<f32>,
}

impl Reading {
    fn text(label: &'static str, value: impl Into<String>) -> Self {
        Self {
            label,
            value: value.into(),
            ratio: None,
        }
    }

    fn level(label: &'static str, value: String, ratio: f32) -> Self {
        Self {
            label,
            value,
            ratio: Some(ratio.clamp(0.0, 1.0)),
        }
    }
}

pub struct Widget {
    pub id: &'static str,
    read: fn(&Metrics) -> Option<Reading>,
}

impl Widget {
    /// `None` hides the widget while it has nothing to show.
    pub fn read(&self, metrics: &Metrics) -> Option<Reading> {
        (self.read)(metrics)
    }
}

const GIB: f64 = (1u64 << 30) as f64;

fn gib(bytes: u64) -> f64 {
    bytes as f64 / GIB
}

/// `used / total GB  ·  percent`
fn usage(label: &'static str, used: u64, total: u64) -> Reading {
    let ratio = used as f64 / total as f64;
    Reading::level(
        label,
        format!(
            "{:.1} / {:.1} GB  ·  {:.0}%",
            gib(used),
            gib(total),
            ratio * 100.0
        ),
        ratio as f32,
    )
}

fn percent(label: &'static str, load: f32) -> Reading {
    let load = load.clamp(0.0, 1.0);
    Reading::level(label, format!("{:.0}%", load * 100.0), load)
}

/// Bytes per second in the unit that reads best.
fn rate(bytes: u64) -> String {
    let kib = bytes as f64 / 1024.0;
    if kib < 1000.0 {
        format!("{kib:.0} KB/s")
    } else {
        format!("{:.1} MB/s", kib / 1024.0)
    }
}

// The frame widgets stay visible with a dash, so a user who switched them on can
// tell that the frame rate is not available rather than think it was ignored.
const WIDGETS: &[Widget] = &[
    Widget {
        id: "fps",
        read: |m| {
            let value = m.frames.map(|f| format!("{:.0}", f.fps));
            Some(Reading::text("FPS", value.unwrap_or_else(|| "—".into())))
        },
    },
    Widget {
        id: "low",
        read: |m| {
            let value = m.frames.map(|f| format!("{:.0} FPS", f.low));
            Some(Reading::text("1% LOW", value.unwrap_or_else(|| "—".into())))
        },
    },
    Widget {
        id: "frametime",
        read: |m| {
            let value = m.frames.map(|f| format!("{:.1} ms", 1000.0 / f.fps));
            Some(Reading::text("FRAME", value.unwrap_or_else(|| "—".into())))
        },
    },
    Widget {
        id: "cpu",
        read: |m| m.cpu.map(|load| percent("CPU", load)),
    },
    Widget {
        id: "gpu",
        read: |m| m.gpu.map(|load| percent("GPU", load)),
    },
    Widget {
        id: "vram",
        read: |m| match (m.vram_used?, m.vram_total) {
            (used, Some(total)) if total > 0 => Some(usage("VRAM", used, total)),
            (used, _) => Some(Reading::text("VRAM", format!("{:.1} GB", gib(used)))),
        },
    },
    Widget {
        id: "ram",
        read: |m| (m.ram_total > 0).then(|| usage("RAM", m.ram_used, m.ram_total)),
    },
    Widget {
        id: "cache",
        read: |m| {
            (m.ram_total > 0)
                .then(|| Reading::text("CACHE", format!("{:.1} GB", gib(m.ram_cached))))
        },
    },
    Widget {
        id: "game",
        read: |m| {
            m.game_ram
                .map(|bytes| Reading::text("GAME RAM", format!("{:.1} GB", gib(bytes))))
        },
    },
    Widget {
        id: "network",
        read: |m| {
            m.network.map(|(down, up)| {
                Reading::text("NET", format!("↓ {}  ↑ {}", rate(down), rate(up)))
            })
        },
    },
    Widget {
        id: "session",
        read: |m| {
            let seconds = m.session?.as_secs();
            let value = format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            );
            Some(Reading::text("SESSION", value))
        },
    },
    Widget {
        id: "clock",
        read: |m| {
            m.time
                .map(|(hour, minute)| Reading::text("TIME", format!("{hour:02}:{minute:02}")))
        },
    },
];

pub fn widgets() -> &'static [Widget] {
    WIDGETS
}

pub fn find_widget(id: &str) -> Option<&'static Widget> {
    widgets().iter().find(|w| w.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_readings() {
        let metrics = Metrics {
            ram_used: 8 << 30,
            ram_total: 16 << 30,
            ram_cached: 3 << 30,
            cpu: Some(0.254),
            gpu: Some(1.4),
            vram_used: Some(2 << 30),
            vram_total: None,
            game_ram: Some(1 << 29),
            network: Some((3 << 20, 2048)),
            frames: Some(Frames {
                fps: 125.0,
                low: 90.4,
            }),
            time: Some((7, 5)),
            session: Some(Duration::from_secs(3725)),
        };
        let value = |id| find_widget(id).unwrap().read(&metrics).unwrap().value;
        assert_eq!(value("fps"), "125");
        assert_eq!(value("low"), "90 FPS");
        assert_eq!(value("frametime"), "8.0 ms");
        assert_eq!(value("cpu"), "25%");
        assert_eq!(value("gpu"), "100%");
        assert_eq!(value("vram"), "2.0 GB");
        assert_eq!(value("ram"), "8.0 / 16.0 GB  ·  50%");
        assert_eq!(value("cache"), "3.0 GB");
        assert_eq!(value("game"), "0.5 GB");
        assert_eq!(value("network"), "↓ 3.0 MB/s  ↑ 2 KB/s");
        assert_eq!(value("session"), "1:02:05");
        assert_eq!(value("clock"), "07:05");
    }

    #[test]
    fn without_data_only_the_frame_widgets_remain() {
        let shown: Vec<_> = widgets()
            .iter()
            .filter(|w| w.read(&Metrics::default()).is_some())
            .map(|w| w.id)
            .collect();
        assert_eq!(shown, ["fps", "low", "frametime"]);
    }
}
