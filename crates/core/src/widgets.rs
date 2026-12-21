//! Overlay widgets. To add one: implement [`Widget`], add any reading it needs to
//! [`Metrics`], and list it in [`widgets`]. Visibility settings pick it up
//! automatically.

/// Readings sampled once per overlay refresh.
#[derive(Debug, Clone, Copy, Default)]
pub struct Metrics {
    pub ram_used: u64,
    pub ram_total: u64,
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
    /// Name shown in the settings panel.
    fn name(&self) -> &'static str;
    /// `None` hides the widget while it has nothing to show.
    fn read(&self, metrics: &Metrics) -> Option<Reading>;
}

struct Ram;

impl Widget for Ram {
    fn id(&self) -> &'static str {
        "ram"
    }

    fn name(&self) -> &'static str {
        "مصرف RAM"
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

pub fn widgets() -> &'static [&'static dyn Widget] {
    &[&Ram]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ram_usage() {
        let reading = Ram
            .read(&Metrics {
                ram_used: 8 << 30,
                ram_total: 16 << 30,
            })
            .unwrap();
        assert_eq!(reading.value, "8.0 / 16.0 GB  ·  50%");
        assert_eq!(reading.ratio, Some(0.5));
        assert_eq!(Ram.read(&Metrics::default()), None);
    }
}
