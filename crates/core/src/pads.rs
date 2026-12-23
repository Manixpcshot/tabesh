//! Game controllers: what a report from one says, whether a Sony one is what
//! it claims to be, and the reports of the virtual controller that stands in
//! for one that games do not know.

pub const SONY: u16 = 0x054C;
pub const MICROSOFT: u16 = 0x045E;

/// Button bits of [`Input::buttons`], in this order.
pub mod button {
    pub const CROSS: u32 = 1 << 0;
    pub const CIRCLE: u32 = 1 << 1;
    pub const SQUARE: u32 = 1 << 2;
    pub const TRIANGLE: u32 = 1 << 3;
    pub const L1: u32 = 1 << 4;
    pub const R1: u32 = 1 << 5;
    pub const L2: u32 = 1 << 6;
    pub const R2: u32 = 1 << 7;
    pub const SHARE: u32 = 1 << 8;
    pub const OPTIONS: u32 = 1 << 9;
    pub const L3: u32 = 1 << 10;
    pub const R3: u32 = 1 << 11;
    pub const PS: u32 = 1 << 12;
    pub const TOUCH: u32 = 1 << 13;
    pub const UP: u32 = 1 << 14;
    pub const DOWN: u32 = 1 << 15;
    pub const LEFT: u32 = 1 << 16;
    pub const RIGHT: u32 = 1 << 17;
}

/// How many of the bits come from buttons; the last four are the D-pad.
pub const MAPPED_BUTTONS: usize = 14;

/// What is pressed, in the same terms for every controller.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    /// Sticks from -1 to 1; down and right are positive.
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    /// Triggers from 0 to 1.
    pub lt: f32,
    pub rt: f32,
    pub buttons: u32,
    /// Percent left, where the controller says.
    pub battery: Option<u8>,
}

fn stick(value: u8) -> f32 {
    ((f32::from(value) - 127.5) / 127.5).clamp(-1.0, 1.0)
}

/// The D-pad as an eighth of a turn clockwise from up.
fn dpad(direction: u8) -> u32 {
    use button::{DOWN, LEFT, RIGHT, UP};
    [
        UP,
        UP | RIGHT,
        RIGHT,
        DOWN | RIGHT,
        DOWN,
        DOWN | LEFT,
        LEFT,
        UP | LEFT,
    ]
    .get(usize::from(direction))
    .copied()
    .unwrap_or(0)
}

/// The three button bytes Sony's controllers share.
fn sony_buttons(face: u8, shoulders: u8, extra: u8) -> u32 {
    use button::*;
    let mut buttons = dpad(face & 0x0F);
    for (set, bit) in [
        (face & 0x10, SQUARE),
        (face & 0x20, CROSS),
        (face & 0x40, CIRCLE),
        (face & 0x80, TRIANGLE),
        (shoulders & 0x01, L1),
        (shoulders & 0x02, R1),
        (shoulders & 0x04, L2),
        (shoulders & 0x08, R2),
        (shoulders & 0x10, SHARE),
        (shoulders & 0x20, OPTIONS),
        (shoulders & 0x40, L3),
        (shoulders & 0x80, R3),
        (extra & 0x01, PS),
        (extra & 0x02, TOUCH),
    ] {
        if set != 0 {
            buttons |= bit;
        }
    }
    buttons
}

/// The DualSense and DualSense Edge.
pub fn is_dualsense(vid: u16, pid: u16) -> bool {
    vid == SONY && matches!(pid, 0x0CE6 | 0x0DF2)
}

/// The DualShock 4, both versions.
pub fn is_dualshock4(vid: u16, pid: u16) -> bool {
    vid == SONY && matches!(pid, 0x05C4 | 0x09CC)
}

/// The `length` bytes of the input report of a DualShock 4 or DualSense.
/// Over Bluetooth they send a short report until asked for more, and then a
/// long one with the same fields further in.
pub fn parse_sony(dualsense: bool, report: &[u8], bluetooth: bool) -> Option<Input> {
    let id = *report.first()?;
    // Where the left stick is, and whether the long layout follows.
    let (at, full) = match (dualsense, id) {
        (false, 0x01) => (1, !bluetooth),
        (false, 0x11) => (3, true),
        (true, 0x01) => (1, !bluetooth),
        (true, 0x31) => (2, true),
        _ => return None,
    };
    let byte = |offset: usize| report.get(at + offset).copied();
    // A full DualSense report has the triggers before the buttons.
    let (buttons, triggers) = if dualsense && full {
        (7, 4)
    } else {
        (4, 7)
    };
    let mut input = Input {
        lx: stick(byte(0)?),
        ly: stick(byte(1)?),
        rx: stick(byte(2)?),
        ry: stick(byte(3)?),
        lt: f32::from(byte(triggers)?) / 255.0,
        rt: f32::from(byte(triggers + 1)?) / 255.0,
        buttons: sony_buttons(byte(buttons)?, byte(buttons + 1)?, byte(buttons + 2)?),
        battery: None,
    };
    if full {
        input.battery =
            byte(if dualsense { 52 } else { 29 }).and_then(|status| battery(dualsense, status));
    }
    Some(input)
}

/// Percent left from a Sony controller's status byte, `None` while it reports a
/// charging fault. The low half counts tenths, so each step stands for its
/// middle; the meanings follow Linux's `hid-playstation`.
fn battery(dualsense: bool, status: u8) -> Option<u8> {
    let (level, high) = (status & 0x0F, status >> 4);
    let tenths = (level * 10 + 5).min(100);
    if dualsense {
        // Discharging, charging, full; the rest are faults.
        return match high {
            0 | 1 => Some(tenths),
            2 => Some(100),
            _ => None,
        };
    }
    let cable = high & 1 != 0;
    match level {
        0..=9 => Some(tenths),
        10 | 11 => Some(100),
        _ if !cable => Some(100),
        _ => None,
    }
}

/// What Windows' old joystick interface says about a controller.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Raw {
    /// X, Y, Z, R, U and V from -1 to 1.
    pub axes: [f32; 6],
    pub buttons: u32,
    /// The D-pad in hundredths of a degree clockwise from up.
    pub pov: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axis {
    pub axis: u8,
    pub invert: bool,
}

/// Which button and axis of an unknown controller is which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    /// The controller's button number (from 0) for each of the first
    /// [`MAPPED_BUTTONS`] bits, cross to touchpad.
    pub buttons: [Option<u8>; MAPPED_BUTTONS],
    /// Left stick across and down, then the right stick.
    pub sticks: [Axis; 4],
}

impl Mapping {
    pub fn apply(&self, raw: &Raw) -> Input {
        let mut buttons = raw
            .pov
            .filter(|angle| *angle < 36_000)
            .map_or(0, |angle| dpad((((angle + 2_250) / 4_500) % 8) as u8));
        for (bit, from) in (0..).zip(&self.buttons) {
            if from.is_some_and(|n| n < 32 && raw.buttons & (1 << n) != 0) {
                buttons |= 1 << bit;
            }
        }
        let axis = |a: Axis| {
            let value = raw.axes.get(usize::from(a.axis)).copied().unwrap_or(0.0);
            if a.invert {
                -value
            } else {
                value
            }
        };
        let pressed = |bit: u32| if buttons & bit != 0 { 1.0 } else { 0.0 };
        Input {
            lx: axis(self.sticks[0]),
            ly: axis(self.sticks[1]),
            rx: axis(self.sticks[2]),
            ry: axis(self.sticks[3]),
            lt: pressed(button::L2),
            rt: pressed(button::R2),
            buttons,
            battery: None,
        }
    }
}

/// Both sticks with their middle `percent` ignored, and the rest stretched so
/// that the edge is still reached.
pub fn deadzone(mut input: Input, percent: u8) -> Input {
    let dead = f32::from(percent.min(90)) / 100.0;
    for (x, y) in [
        (&mut input.lx, &mut input.ly),
        (&mut input.rx, &mut input.ry),
    ] {
        let reach = x.hypot(*y);
        let scale = if dead == 0.0 {
            1.0
        } else if reach <= dead {
            0.0
        } else {
            (reach - dead) / (1.0 - dead) / reach
        };
        *x = (*x * scale).clamp(-1.0, 1.0);
        *y = (*y * scale).clamp(-1.0, 1.0);
    }
    input
}

/// Something to make a Sony controller do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// The strengths of the heavy and the light motor.
    Rumble(u8, u8),
    Light([u8; 3]),
}

/// CRC-32 as zlib computes it, which Sony's Bluetooth reports end with.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    })
}

/// The output report that does it, following Linux's `hid-playstation`.
/// `sequence` counts the reports sent to a DualSense over Bluetooth.
pub fn output_report(dualsense: bool, bluetooth: bool, output: Output, sequence: u8) -> Vec<u8> {
    // Where the part both connections share begins, and the report's length.
    let (mut report, at) = match (dualsense, bluetooth) {
        (false, false) => (vec![0; 32], 1),
        (false, true) => (vec![0; 78], 3),
        (true, false) => (vec![0; 48], 1),
        (true, true) => (vec![0; 78], 3),
    };
    report[0] = match (dualsense, bluetooth) {
        (false, false) => 0x05,
        (false, true) => 0x11,
        (true, false) => 0x02,
        (true, true) => 0x31,
    };
    if bluetooth {
        if dualsense {
            report[1] = sequence << 4;
            report[2] = 0x10;
        } else {
            report[1] = 0xC0;
        }
    }
    let common = &mut report[at..];
    match (dualsense, output) {
        (false, Output::Rumble(heavy, light)) => {
            common[0] = 0x01;
            (common[3], common[4]) = (light, heavy);
        }
        (false, Output::Light(color)) => {
            common[0] = 0x02;
            common[5..8].copy_from_slice(&color);
        }
        (true, Output::Rumble(heavy, light)) => {
            common[0] = 0x03;
            (common[2], common[3]) = (light, heavy);
        }
        (true, Output::Light(color)) => {
            common[1] = 0x04;
            // Ends the start-up animation, which would hide the colour.
            (common[38], common[41]) = (0x02, 0x02);
            common[44..47].copy_from_slice(&color);
        }
    }
    if bluetooth {
        let mut checked = vec![0xA2];
        checked.extend_from_slice(&report[..74]);
        let crc = crc32(&checked).to_le_bytes();
        report[74..].copy_from_slice(&crc);
    }
    report
}

/// The input report of a virtual DualShock 4, as ViGEmBus takes it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ds4Report {
    pub sticks: [u8; 4],
    pub buttons: u16,
    pub special: u8,
    pub triggers: [u8; 2],
}

/// The state of a virtual Xbox 360 controller, as XInput has it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XboxReport {
    pub buttons: u16,
    pub triggers: [u8; 2],
    /// Up and right are positive.
    pub sticks: [i16; 4],
}

fn byte_of(value: f32) -> u8 {
    (value.clamp(-1.0, 1.0) * 127.5 + 127.5).round() as u8
}

fn word_of(value: f32) -> i16 {
    (value.clamp(-1.0, 1.0) * 32_767.0).round() as i16
}

fn trigger_of(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

impl Input {
    pub fn ds4(&self) -> Ds4Report {
        use button::*;
        let held = |bit: u32| self.buttons & bit != 0;
        let direction = (0..8)
            .find(|&d| dpad(d) == self.buttons & (UP | DOWN | LEFT | RIGHT))
            .map_or(8, u16::from);
        let mut buttons = direction;
        for (bit, to) in [
            SQUARE, CROSS, CIRCLE, TRIANGLE, L1, R1, L2, R2, SHARE, OPTIONS, L3, R3,
        ]
        .into_iter()
        .zip(4..)
        {
            if held(bit) {
                buttons |= 1 << to;
            }
        }
        Ds4Report {
            sticks: [self.lx, self.ly, self.rx, self.ry].map(byte_of),
            buttons,
            special: u8::from(held(PS)) | u8::from(held(TOUCH)) << 1,
            triggers: [self.lt, self.rt].map(trigger_of),
        }
    }

    pub fn xbox(&self) -> XboxReport {
        use button::*;
        let mut buttons = 0;
        for (bit, to) in [
            (UP, 0x0001),
            (DOWN, 0x0002),
            (LEFT, 0x0004),
            (RIGHT, 0x0008),
            (OPTIONS, 0x0010),
            (SHARE, 0x0020),
            (L3, 0x0040),
            (R3, 0x0080),
            (L1, 0x0100),
            (R1, 0x0200),
            (PS, 0x0400),
            (CROSS, 0x1000),
            (CIRCLE, 0x2000),
            (SQUARE, 0x4000),
            (TRIANGLE, 0x8000),
        ] {
            if self.buttons & bit != 0 {
                buttons |= to;
            }
        }
        XboxReport {
            buttons,
            triggers: [self.lt, self.rt].map(trigger_of),
            sticks: [self.lx, -self.ly, self.rx, -self.ry].map(word_of),
        }
    }

    /// From an XInput controller, whose report this is the reverse of.
    pub fn from_xbox(report: &XboxReport) -> Self {
        use button::*;
        let mut buttons = 0;
        for (from, bit) in [
            (0x0001, UP),
            (0x0002, DOWN),
            (0x0004, LEFT),
            (0x0008, RIGHT),
            (0x0010, OPTIONS),
            (0x0020, SHARE),
            (0x0040, L3),
            (0x0080, R3),
            (0x0100, L1),
            (0x0200, R1),
            (0x0400, PS),
            (0x1000, CROSS),
            (0x2000, CIRCLE),
            (0x4000, SQUARE),
            (0x8000, TRIANGLE),
        ] {
            if report.buttons & from != 0 {
                buttons |= bit;
            }
        }
        // XInput has no buttons for the triggers.
        for (value, bit) in report.triggers.into_iter().zip([L2, R2]) {
            if value > 30 {
                buttons |= bit;
            }
        }
        let part = |value: i16| (f32::from(value) / 32_767.0).max(-1.0);
        let [lx, ly, rx, ry] = report.sticks.map(part);
        Input {
            lx,
            ly: -ly,
            rx,
            ry: -ry,
            lt: f32::from(report.triggers[0]) / 255.0,
            rt: f32::from(report.triggers[1]) / 255.0,
            buttons,
            battery: None,
        }
    }
}

/// The device instance behind a device interface path such as
/// `\\?\HID#VID_054C&PID_09CC#7&1&0&0000#{4d1e55b2-...}`.
pub fn instance_id(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\")?;
    let (device, _class) = path.rsplit_once("#{")?;
    Some(device.replace('#', "\\"))
}

/// Whose controller a vendor id is.
pub fn maker(vid: u16, product: &str) -> Option<&'static str> {
    if product.to_ascii_uppercase().contains("TSCO") {
        return Some("TSCO");
    }
    Some(match vid {
        SONY => "Sony",
        MICROSOFT => "Microsoft",
        0x057E => "Nintendo",
        0x2DC8 => "8BitDo",
        0x046D => "Logitech",
        0x0F0D => "HORI",
        0x1532 => "Razer",
        0x044F => "Thrustmaster",
        0x0E6F => "PDP",
        0x20D6 => "PowerA",
        0x3537 => "GameSir",
        0x10F5 => "Turtle Beach",
        0x0738 => "Mad Catz",
        0x146B => "Nacon",
        0x2E24 => "Hyperkin",
        _ => return None,
    })
}

/// Chips sold to whoever wants to put a name on a cheap controller.
pub fn is_generic_chip(vid: u16) -> bool {
    matches!(
        vid,
        0x0079 | 0x0810 | 0x2563 | 0x0583 | 0x11C0 | 0x11FF | 0x12BD | 0x1A34 | 0x20BC | 0x0E8F
    )
}

/// What a Sony controller answered to the questions only a real one knows all
/// the answers to. The checks follow dualshock-tools (MIT).
#[derive(Debug, Default)]
pub struct Answers {
    /// Feature report 0xA3 (DualShock 4) or 0x20 (DualSense): the firmware.
    pub firmware: Option<Vec<u8>>,
    /// DualShock 4: feature report 0x81 was answered.
    /// DualSense: the stick module data could be read.
    pub deep: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    /// `genuine`, `clone`, `brand`, `generic` or `unknown`.
    pub level: &'static str,
    /// Why, as a key of the interface's translations.
    pub reason: &'static str,
    /// When the firmware was built.
    pub built: Option<String>,
}

fn text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|&&b| b != 0)
        .filter(|b| b.is_ascii_graphic() || **b == b' ')
        .map(|&b| char::from(b))
        .collect()
}

/// What can be said about a controller. `answers` is `None` where it could not
/// be asked; `year` is the current one.
pub fn judge(
    vid: u16,
    pid: u16,
    product: &str,
    bluetooth: bool,
    answers: Option<&Answers>,
    year: u32,
) -> Verdict {
    let verdict = |level, reason, built| Verdict {
        level,
        reason,
        built,
    };
    let sony = is_dualshock4(vid, pid) || is_dualsense(vid, pid);
    if sony {
        if bluetooth {
            return verdict("unknown", "bluetooth", None);
        }
        let Some(answers) = answers else {
            return verdict("unknown", "busy", None);
        };
        let dualsense = is_dualsense(vid, pid);
        let report = answers.firmware.as_deref().filter(|report| {
            if dualsense {
                report.len() >= 20 && report[0] == 0x20
            } else {
                report.len() >= 49 && report[0] == 0xA3
            }
        });
        let Some(report) = report else {
            return verdict("clone", "noFirmware", None);
        };
        let built = if dualsense {
            format!("{} {}", text(&report[1..12]), text(&report[12..20]))
        } else {
            format!("{} {}", text(&report[1..16]), text(&report[16..32]))
        };
        let built = Some(built.trim().to_string()).filter(|b| !b.is_empty());
        let future = dualsense
            && text(report.get(1..12).unwrap_or_default())
                .get(7..)
                .and_then(|y| y.trim().parse::<u32>().ok())
                .is_some_and(|y| y > year);
        return match (future, answers.deep) {
            (true, _) => verdict("clone", "date", built),
            (false, false) => verdict("clone", "noAnswer", built),
            (false, true) => verdict("genuine", "answers", built),
        };
    }
    if vid == SONY {
        return verdict("unknown", "otherSony", None);
    }
    // Sony's names under someone else's number.
    let upper = product.to_ascii_uppercase();
    if upper.contains("DUALSHOCK") || upper.contains("DUALSENSE") {
        return verdict("clone", "name", None);
    }
    if vid == MICROSOFT {
        return verdict("unknown", "xbox", None);
    }
    if is_generic_chip(vid) {
        return verdict("generic", "generic", None);
    }
    if maker(vid, product).is_some() {
        return verdict("brand", "brand", None);
    }
    verdict("unknown", "unlisted", None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_instance_of_an_interface() {
        let path = r"\\?\HID#VID_054C&PID_09CC#7&1&0&0000#{4d1e55b2-f16f}";
        assert_eq!(
            instance_id(path).unwrap(),
            r"HID\VID_054C&PID_09CC\7&1&0&0000"
        );
        assert_eq!(instance_id("COM1"), None);
    }

    #[test]
    fn reads_sony_reports() {
        let mut usb = [0u8; 64];
        usb[..10].copy_from_slice(&[0x01, 255, 0, 128, 128, 0x20 | 0x02, 0x01, 0x01, 255, 0]);
        usb[30] = 0x18;
        let input = parse_sony(false, &usb, false).unwrap();
        assert_eq!((input.lx, input.ly), (1.0, -1.0));
        assert_eq!(input.lt, 1.0);
        assert_eq!(
            input.buttons,
            button::CROSS | button::RIGHT | button::L1 | button::PS
        );
        assert_eq!(input.battery, Some(85));
        // Full on the cable, and a charging fault.
        assert_eq!(battery(false, 0x1B), Some(100));
        assert_eq!(battery(false, 0x1E), None);
        assert_eq!(battery(true, 0x20), Some(100));
        assert_eq!(battery(true, 0x0A), Some(100));
        assert_eq!(battery(true, 0xA5), None);

        let mut sense = [0u8; 78];
        sense[..11].copy_from_slice(&[0x31, 0, 128, 128, 128, 128, 0, 255, 9, 0x88, 0x02]);
        let input = parse_sony(true, &sense, true).unwrap();
        assert_eq!(input.rt, 1.0);
        assert_eq!(input.buttons, button::TRIANGLE | button::R1);

        // The short Bluetooth report has the buttons first and no battery.
        let short = [0x01, 128, 128, 128, 128, 0x08, 0, 0, 255, 0];
        let input = parse_sony(true, &short, true).unwrap();
        assert_eq!((input.lt, input.buttons, input.battery), (1.0, 0, None));
        assert!(parse_sony(true, &[0x02; 64], false).is_none());
        assert!(parse_sony(true, &[0x01, 1], false).is_none());
    }

    #[test]
    fn maps_an_unknown_controller_onto_virtual_ones() {
        let mut buttons = [None; MAPPED_BUTTONS];
        buttons[0] = Some(2); // Cross.
        buttons[6] = Some(4); // L2.
        let straight = |axis| Axis {
            axis,
            invert: false,
        };
        let mapping = Mapping {
            buttons,
            sticks: [straight(0), straight(1), straight(3), straight(2)],
        };
        let raw = Raw {
            axes: [1.0, 1.0, -1.0, 0.0, 0.0, 0.0],
            buttons: 1 << 2 | 1 << 4,
            pov: Some(31_500),
        };
        let input = mapping.apply(&raw);
        assert_eq!(input.ry, -1.0);
        let ds4 = input.ds4();
        assert_eq!(ds4.buttons, 7 | 1 << 5 | 1 << 10);
        assert_eq!(ds4.sticks, [255, 255, 128, 0]);
        assert_eq!(ds4.triggers, [255, 0]);
        let xbox = input.xbox();
        assert_eq!(xbox.buttons, 0x1000 | 0x0001 | 0x0004);
        assert_eq!(xbox.sticks, [32_767, -32_767, 0, 32_767]);
        let back = Input::from_xbox(&xbox);
        assert_eq!(back.buttons, input.buttons);
        assert_eq!(Input::default().ds4().buttons, 8);
    }

    #[test]
    fn tells_a_copy_from_a_sony_controller() {
        let mut a3 = vec![0u8; 49];
        a3[0] = 0xA3;
        a3[1..12].copy_from_slice(b"Aug  3 2013");
        let mut answers = Answers {
            firmware: Some(a3),
            deep: true,
        };
        let ds4 = |answers: Option<&Answers>, bluetooth| {
            judge(SONY, 0x09CC, "Wireless Controller", bluetooth, answers, 2026)
        };
        assert_eq!(ds4(Some(&answers), false).level, "genuine");
        assert_eq!(ds4(Some(&answers), false).built.unwrap(), "Aug  3 2013");
        assert_eq!(ds4(Some(&answers), true).level, "unknown");
        assert_eq!(ds4(None, false).level, "unknown");
        answers.deep = false;
        assert_eq!(ds4(Some(&answers), false).level, "clone");
        answers.firmware = None;
        assert_eq!(ds4(Some(&answers), false).reason, "noFirmware");

        let mut info = vec![0u8; 64];
        info[0] = 0x20;
        info[1..12].copy_from_slice(b"Jan 29 2034");
        let answers = Answers {
            firmware: Some(info),
            deep: true,
        };
        let sense = judge(SONY, 0x0CE6, "", false, Some(&answers), 2026);
        assert_eq!((sense.level, sense.reason), ("clone", "date"));

        let other = |vid, product| judge(vid, 1, product, false, None, 2026).level;
        assert_eq!(other(0x1234, "DUALSHOCK 4"), "clone");
        assert_eq!(other(MICROSOFT, "Controller"), "unknown");
        assert_eq!(other(0x0079, "USB Gamepad"), "generic");
        assert_eq!(other(0x2DC8, "Pro 2"), "brand");
        assert_eq!(other(0x1234, "TSCO TG 170"), "brand");
    }

    #[test]
    fn ignores_the_middle_of_a_stick() {
        let at = |lx| deadzone(Input { lx, ..Input::default() }, 20).lx;
        assert_eq!((at(0.1), at(1.0), at(-1.0)), (0.0, 1.0, -1.0));
        assert!((at(0.6) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn builds_output_reports() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let usb = output_report(true, false, Output::Light([1, 2, 3]), 0);
        assert_eq!((usb.len(), usb[0], usb[2], &usb[45..48]), (48, 2, 4, &[1, 2, 3][..]));
        let wireless = output_report(false, true, Output::Rumble(200, 100), 0);
        assert_eq!(wireless.len(), 78);
        assert_eq!((wireless[3], wireless[6], wireless[7]), (1, 100, 200));
        assert_ne!(wireless[74..], [0; 4]);
    }
}
