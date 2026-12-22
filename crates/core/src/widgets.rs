//! Overlay widgets. To add one: implement [`Widget`], add any reading it needs to
//! [`Metrics`], list it in [`widgets`] and name it in `ui/i18n.js`.

use std::time::Duration;

/// Readings sampled once per overlay refresh.
#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub ram_used: u64,
    pub ram_total: u64,
    /// Whole-system CPU load, 0..=1. `None` until two samples exist.
    pub cpu: Option<f32>,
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

pub trait Widget: Sync {
    fn id(&self) -> &'static str;
    /// `None` hides the widget while it has nothing to show.
    fn read(&self, metrics: &Metrics) -> Option<Reading>;
}

struct Ram;

impl Widget for Ram {
    fn id(&self) -> &'static str {
        "ram"
    }

    fn read(&self, m: &Metrics) -> Option<Reading> {
        if m.ram_total == 0 {
            return None;
        }
        const GIB: f64 = (1u64 << 30) as f64;
        let ratio = m.ram_used as f64 / m.ram_total as f64;
        Some(Reading {
            label: "RAM",
            value: format!(
                "{:.1} / {:.1} GB  ·  {:.0}%",
                m.ram_used as f64 / GIB,
                m.ram_total as f64 / GIB,
                ratio * 100.0
            ),
            ratio: Some(ratio.clamp(0.0, 1.0) as f32),
        })
    }
}

struct Cpu;

impl Widget for Cpu {
    fn id(&self) -> &'static str {
        "cpu"
    }

    fn read(&self, m: &Metrics) -> Option<Reading> {
        let load = m.cpu?.clamp(0.0, 1.0);
        Some(Reading {
            label: "CPU",
            value: format!("{:.0}%", load * 100.0),
            ratio: Some(load),
        })
    }
}

struct Session;

impl Widget for Session {
    fn id(&self) -> &'static str {
        "session"
    }

    fn read(&self, m: &Metrics) -> Option<Reading> {
        let seconds = m.session?.as_secs();
        Some(Reading {
            label: "SESSION",
            value: format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            ),
            ratio: None,
        })
    }
}

struct Clock;

impl Widget for Clock {
    fn id(&self) -> &'static str {
        "clock"
    }

    fn read(&self, m: &Metrics) -> Option<Reading> {
        let (hour, minute) = m.time?;
        Some(Reading {
            label: "TIME",
            value: format!("{hour:02}:{minute:02}"),
            ratio: None,
        })
    }
}

pub fn widgets() -> &'static [&'static dyn Widget] {
    &[&Ram, &Cpu, &Session, &Clock]
}

pub fn find_widget(id: &str) -> Option<&'static dyn Widget> {
    widgets().iter().copied().find(|w| w.id() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_readings() {
        let metrics = Metrics {
            ram_used: 8 << 30,
            ram_total: 16 << 30,
            cpu: Some(0.254),
            time: Some((7, 5)),
            session: Some(Duration::from_secs(3725)),
        };
        let value = |id| find_widget(id).unwrap().read(&metrics).unwrap().value;
        assert_eq!(value("ram"), "8.0 / 16.0 GB  ·  50%");
        assert_eq!(value("cpu"), "25%");
        assert_eq!(value("session"), "1:02:05");
        assert_eq!(value("clock"), "07:05");
    }

    #[test]
    fn hides_widgets_without_data() {
        assert!(widgets()
            .iter()
            .all(|w| w.read(&Metrics::default()).is_none()));
    }
}
