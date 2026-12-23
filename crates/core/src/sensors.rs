//! What the Stats page reads: the sensor reader's report (`mods/sensors`) and
//! the memory modules listed in the firmware's SMBIOS tables.

/// One device and its readings.
#[derive(Debug, PartialEq)]
pub struct Hardware {
    /// LibreHardwareMonitor's kind, e.g. `Cpu` or `GpuNvidia`.
    pub kind: String,
    pub name: String,
    pub sensors: Vec<Sensor>,
    /// Fans whose speed can be set.
    pub controls: Vec<Control>,
}

#[derive(Debug, PartialEq)]
pub struct Control {
    pub id: String,
    pub name: String,
    /// `auto`, `manual`, or why a chosen speed is not applied: `hot`, `blind`.
    pub state: String,
}

#[derive(Debug, PartialEq)]
pub struct Sensor {
    /// E.g. `Temperature`, `Power` or `Load`.
    pub kind: String,
    pub name: String,
    pub value: f64,
}

/// Reads lines of `H kind name`, `S kind name value` and `C id name state`,
/// separated by tabs.
/// Anything else is skipped.
pub fn parse_report(text: &str) -> Vec<Hardware> {
    let mut found: Vec<Hardware> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["H", kind, name] => found.push(Hardware {
                kind: kind.to_string(),
                name: name.to_string(),
                sensors: Vec::new(),
                controls: Vec::new(),
            }),
            ["C", id, name, state] => {
                if let Some(hardware) = found.last_mut() {
                    hardware.controls.push(Control {
                        id: id.to_string(),
                        name: name.to_string(),
                        state: state.to_string(),
                    });
                }
            }
            ["S", kind, name, value] => {
                let value = value.parse::<f64>().ok().filter(|value| value.is_finite());
                if let (Some(hardware), Some(value)) = (found.last_mut(), value) {
                    hardware.sensors.push(Sensor {
                        kind: kind.to_string(),
                        name: name.to_string(),
                        value,
                    });
                }
            }
            _ => {}
        }
    }
    found
}

/// The temperature of the processor and of the hottest graphics card.
pub fn temperatures(hardware: &[Hardware]) -> (Option<f64>, Option<f64>) {
    let of = |device: &Hardware, names: &[&str]| {
        let readings = || {
            device
                .sensors
                .iter()
                .filter(|sensor| sensor.kind == "Temperature")
                .map(|sensor| (sensor.name.to_ascii_lowercase(), sensor.value))
                // How far off the limit, not how hot.
                .filter(|(name, _)| !name.contains("distance"))
        };
        names
            .iter()
            .find_map(|wanted| {
                readings()
                    .find(|(name, _)| name.contains(wanted))
                    .map(|(_, value)| value)
            })
            .or_else(|| readings().map(|(_, value)| value).reduce(f64::max))
    };
    let cpu = hardware
        .iter()
        .filter(|device| device.kind == "Cpu")
        .filter_map(|device| of(device, &["tctl", "tdie", "package", "core average"]))
        .reduce(f64::max);
    let gpu = hardware
        .iter()
        .filter(|device| device.kind.starts_with("Gpu"))
        .filter_map(|device| of(device, &["gpu core"]))
        .reduce(f64::max);
    (cpu, gpu)
}

/// Warns once when a temperature stays too high, and again only after it has
/// cooled down.
#[derive(Debug, Default)]
pub struct Alarm {
    hot: u8,
    told: bool,
}

impl Alarm {
    /// Takes one reading; true when it is time to warn.
    pub fn check(&mut self, degrees: Option<f64>, limit: f64) -> bool {
        let Some(degrees) = degrees else {
            return false;
        };
        if degrees >= limit {
            self.hot = self.hot.saturating_add(1);
        } else {
            self.hot = 0;
            self.told &= degrees > limit - 5.0;
        }
        // A short spike is normal.
        let warn = self.hot >= 3 && !self.told;
        self.told |= warn;
        warn
    }
}

/// One installed memory module.
#[derive(Debug, PartialEq)]
pub struct Module {
    pub bytes: u64,
    /// E.g. `DDR5`.
    pub kind: Option<&'static str>,
    /// Millions of transfers per second, as configured.
    pub speed: Option<u16>,
    pub maker: String,
    pub part: String,
}

/// The modules in an SMBIOS structure table.
pub fn memory_modules(table: &[u8]) -> Vec<Module> {
    let mut modules = Vec::new();
    let mut at = 0;
    while at + 4 <= table.len() {
        let (kind, length) = (table[at], usize::from(table[at + 1]));
        if length < 4 || at + length > table.len() {
            break;
        }
        let formatted = &table[at..at + length];
        // The strings follow, and an empty one ends them.
        let start = at + length;
        let Some(end) = table[start..].windows(2).position(|pair| pair == [0, 0]) else {
            break;
        };
        if kind == 17 {
            let strings: Vec<&[u8]> = table[start..start + end].split(|&byte| byte == 0).collect();
            modules.extend(module(formatted, &strings));
        }
        // 127 closes the table.
        if kind == 127 {
            break;
        }
        at = start + end + 2;
    }
    modules
}

fn module(data: &[u8], strings: &[&[u8]]) -> Option<Module> {
    let word = |at: usize| {
        data.get(at..at + 2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
    };
    let text = |at: usize| {
        data.get(at)
            .and_then(|&number| strings.get(usize::from(number).checked_sub(1)?))
            .map(|bytes| String::from_utf8_lossy(bytes).trim().to_string())
            .unwrap_or_default()
    };
    let bytes = match word(0x0C)? {
        // An empty slot, or a size the firmware does not know.
        0 | 0xFFFF => return None,
        0x7FFF => {
            let large = data.get(0x1C..0x20)?;
            u64::from(u32::from_le_bytes(large.try_into().ok()?) & 0x7FFF_FFFF) << 20
        }
        size if size & 0x8000 != 0 => u64::from(size & 0x7FFF) << 10,
        size => u64::from(size) << 20,
    };
    let kind = match data.get(0x12) {
        Some(0x18) => Some("DDR3"),
        Some(0x1A) => Some("DDR4"),
        Some(0x22) => Some("DDR5"),
        Some(0x1E) => Some("LPDDR4"),
        Some(0x23) => Some("LPDDR5"),
        _ => None,
    };
    let known = |speed: &u16| *speed != 0 && *speed != 0xFFFF;
    Some(Module {
        bytes,
        kind,
        speed: word(0x20).filter(known).or_else(|| word(0x15).filter(known)),
        maker: text(0x17),
        part: text(0x1A),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_report() {
        let found = parse_report(
            "S\tLoad\tignored\t1\nH\tCpu\tRyzen\nS\tTemperature\tCore (Tctl/Tdie)\t52.5\nS\tPower\tPackage\tNaN\nC\t/lpc/control/0\tFan #1\tauto\nnoise\n",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Ryzen");
        assert_eq!(found[0].sensors.len(), 1);
        assert_eq!(found[0].sensors[0].value, 52.5);
        assert_eq!(found[0].controls[0].id, "/lpc/control/0");
    }

    #[test]
    fn warns_once_until_it_cools() {
        let mut alarm = Alarm::default();
        let warned: Vec<bool> = [95.0, 95.0, 95.0, 95.0, 88.0, 95.0, 95.0, 95.0, 70.0, 95.0, 95.0, 95.0]
            .into_iter()
            .map(|degrees| alarm.check(Some(degrees), 90.0))
            .collect();
        let at: Vec<usize> = (0..warned.len()).filter(|&i| warned[i]).collect();
        assert_eq!(at, [2, 11]);
        assert!(!alarm.check(None, 90.0));
    }

    #[test]
    fn picks_the_temperature_that_matters() {
        let found = parse_report(
            "H\tCpu\tc\nS\tTemperature\tCore #1 Distance to TjMax\t99\nS\tTemperature\tCPU Package\t61\nH\tGpuNvidia\tg\nS\tTemperature\tGPU Hot Spot\t80\nS\tTemperature\tGPU Core\t66\n",
        );
        assert_eq!(temperatures(&found), (Some(61.0), Some(66.0)));
    }

    fn structure(size: u16) -> Vec<u8> {
        let mut data = vec![0u8; 0x22];
        data[0] = 17;
        data[1] = 0x22;
        data[0x0C..0x0E].copy_from_slice(&size.to_le_bytes());
        data[0x12] = 0x22;
        data[0x17] = 1;
        data[0x1A] = 2;
        data[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        data.extend_from_slice(b"Corsair\0CMH32  \0\0");
        data
    }

    #[test]
    fn reads_memory_modules_and_skips_empty_slots() {
        let table = [structure(16384), structure(0)].concat();
        let modules = memory_modules(&table);
        assert_eq!(
            modules,
            [Module {
                bytes: 16 << 30,
                kind: Some("DDR5"),
                speed: Some(6000),
                maker: "Corsair".into(),
                part: "CMH32".into(),
            }]
        );
    }

    #[test]
    fn survives_a_cut_off_table() {
        let mut table = structure(16384);
        table.truncate(20);
        assert!(memory_modules(&table).is_empty());
    }
}
