//! A small client for OpenRGB's SDK server, which drives the lights of
//! motherboards (and the fans on their ARGB headers), memory, graphics cards
//! and coolers. Protocol version 4, which every OpenRGB since 0.9 speaks:
//! devices are addressed by their index and nothing is acknowledged.
//! See <https://gitlab.com/CalcProgrammer1/OpenRGB>, `Documentation/OpenRGBSDK.md`.

use std::io::{self, Read, Write};

pub const PORT: u16 = 6742;
const VERSION: u32 = 4;
/// OpenRGB's device type of a motherboard.
const MOTHERBOARD: i32 = 0;
/// The types whose uncounted zones are chains of lights to be woken: boards,
/// coolers, strips, lights, cases and controller boxes (the fan hubs).
const CHAINED: [i32; 6] = [MOTHERBOARD, 3, 4, 11, 15, 17];
/// What OpenRGB 1.0 speaks. Anything less is an older one, which knows fewer
/// boards and fan controllers.
const CURRENT_SERVER: u32 = 6;
/// Lights assumed on an addressable header nobody has counted. Data past the
/// end of a shorter chain is simply ignored by it.
const HEADER_LEDS: u32 = 120;
/// Far above any real answer; guards against something else on the port.
const LIMIT: usize = 4 << 20;

const CONTROLLER_COUNT: u32 = 0;
const CONTROLLER_DATA: u32 = 1;
const PROTOCOL_VERSION: u32 = 40;
const CLIENT_NAME: u32 = 50;
const RESIZE_ZONE: u32 = 1000;
const UPDATE_LEDS: u32 = 1050;
const UPDATE_ZONE_LEDS: u32 = 1051;
const UPDATE_MODE: u32 = 1101;

const HAS_SPEED: u32 = 1 << 0;
const HAS_BRIGHTNESS: u32 = 1 << 4;
const PER_LED: u32 = 1 << 5;
const MODE_COLOR: u32 = 1 << 6;

const COLORS_PER_LED: u32 = 1;
const COLORS_MODE: u32 = 2;

/// Red, green, blue.
pub type Color = [u8; 3];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mode {
    pub name: String,
    pub value: i32,
    pub flags: u32,
    pub speed_min: u32,
    pub speed_max: u32,
    pub brightness_min: u32,
    pub brightness_max: u32,
    pub colors_min: u32,
    pub colors_max: u32,
    pub speed: u32,
    pub brightness: u32,
    pub direction: u32,
    pub color_mode: u32,
    pub colors: Vec<Color>,
}

impl Mode {
    /// Takes a colour of the user's choosing.
    pub fn takes_color(&self) -> bool {
        self.flags & (PER_LED | MODE_COLOR) != 0
    }

    /// Percent of the way from the slowest to the fastest, if adjustable.
    pub fn speed_percent(&self) -> Option<u8> {
        (self.flags & HAS_SPEED != 0)
            .then(|| percent(self.speed, self.speed_min, self.speed_max))
            .flatten()
    }

    pub fn brightness_percent(&self) -> Option<u8> {
        (self.flags & HAS_BRIGHTNESS != 0)
            .then(|| percent(self.brightness, self.brightness_min, self.brightness_max))
            .flatten()
    }
}

/// `min` may be above `max`: some devices count speed as a delay.
fn percent(value: u32, min: u32, max: u32) -> Option<u8> {
    let span = i64::from(max) - i64::from(min);
    (span != 0).then(|| ((i64::from(value) - i64::from(min)) * 100 / span).clamp(0, 100) as u8)
}

fn from_percent(percent: u8, min: u32, max: u32) -> u32 {
    let span = i64::from(max) - i64::from(min);
    (i64::from(min) + span * i64::from(percent.min(100)) / 100) as u32
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zone {
    pub name: String,
    pub leds: u32,
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Device {
    pub kind: i32,
    pub name: String,
    pub vendor: String,
    pub modes: Vec<Mode>,
    pub active: usize,
    pub zones: Vec<Zone>,
    /// One per light, as the device last reported.
    pub colors: Vec<Color>,
}

impl Device {
    /// A motherboard's own steady-colour effect, if it has one. Such a board is
    /// only ever coloured this way: on some (Gigabyte's among them) the
    /// light-by-light mode leaves the ARGB headers and board lights dark.
    pub fn steady(&self) -> Option<usize> {
        (self.kind == MOTHERBOARD)
            .then(|| {
                self.modes.iter().position(|m| {
                    m.name.eq_ignore_ascii_case("Static") && m.flags & MODE_COLOR != 0
                })
            })
            .flatten()
    }

    /// The mode that shows one chosen colour on everything.
    fn flat(&self) -> Option<usize> {
        self.steady()
            .or_else(|| self.modes.iter().position(|m| m.flags & MODE_COLOR != 0))
    }

    /// The colour it shows now, or white if that is none.
    fn shown(&self) -> Color {
        self.modes
            .get(self.active)
            .filter(|mode| mode.color_mode == COLORS_MODE)
            .and_then(|mode| mode.colors.first())
            .or_else(|| self.colors.first())
            .copied()
            .filter(|color| *color != [0; 3])
            .unwrap_or([255; 3])
    }
}

/// OpenRGB's device types, as the UI names them.
pub fn kind_name(kind: i32) -> &'static str {
    const NAMES: [&str; 21] = [
        "motherboard",
        "ram",
        "gpu",
        "cooler",
        "strip",
        "keyboard",
        "mouse",
        "mousemat",
        "headset",
        "headset_stand",
        "gamepad",
        "light",
        "speaker",
        "virtual",
        "storage",
        "case",
        "microphone",
        "accessory",
        "keypad",
        "laptop",
        "monitor",
    ];
    usize::try_from(kind)
        .ok()
        .and_then(|kind| NAMES.get(kind))
        .copied()
        .unwrap_or("other")
}

pub struct Client<S> {
    stream: S,
    server: u32,
}

impl<S: Read + Write> Client<S> {
    pub fn new(stream: S) -> io::Result<Self> {
        let mut client = Self { stream, server: 0 };
        client.send(0, PROTOCOL_VERSION, &VERSION.to_le_bytes())?;
        let answer = client.receive(PROTOCOL_VERSION)?;
        client.server = Reader(&answer).u32()?;
        if client.server < VERSION {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this OpenRGB is too old",
            ));
        }
        client.send(0, CLIENT_NAME, b"Tabesh\0")?;
        Ok(client)
    }

    /// The newest protocol the server knows.
    pub fn server_protocol(&self) -> u32 {
        self.server
    }

    /// Older than OpenRGB 1.0.
    pub fn outdated(&self) -> bool {
        self.server < CURRENT_SERVER
    }

    pub fn count(&mut self) -> io::Result<u32> {
        self.send(0, CONTROLLER_COUNT, &[])?;
        let answer = self.receive(CONTROLLER_COUNT)?;
        Ok(Reader(&answer).u32()?.min(256))
    }

    pub fn device(&mut self, index: u32) -> io::Result<Device> {
        self.send(index, CONTROLLER_DATA, &VERSION.to_le_bytes())?;
        parse(&self.receive(CONTROLLER_DATA)?)
    }

    pub fn devices(&mut self) -> io::Result<Vec<Device>> {
        let count = self.count()?;
        (0..count).map(|index| self.device(index)).collect()
    }

    /// Gives every addressable header of a motherboard or fan controller some
    /// lights. OpenRGB starts them at none, and then leaves whatever is plugged in (usually
    /// the case fans) dark. `true` if the device changed and must be read again.
    pub fn wake(&mut self, index: u32, device: &Device) -> io::Result<bool> {
        if !CHAINED.contains(&device.kind) {
            return Ok(false);
        }
        let mut woke = false;
        for (zone, found) in (0..).zip(&device.zones) {
            if found.leds == 0 && found.max > found.min {
                self.resize(index, zone, HEADER_LEDS.clamp(found.min, found.max))?;
                woke = true;
            }
        }
        Ok(woke)
    }

    /// Lights the whole device in one steady colour. `false` if it has no way
    /// to show a chosen colour.
    pub fn set_color(&mut self, index: u32, device: &Device, color: Color) -> io::Result<bool> {
        let fixed = device
            .modes
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case("Static") && m.flags & MODE_COLOR != 0);
        if let Some(at) = device.steady() {
            self.set_mode(index, device, at, Some(color), Some(100), None)?;
            return Ok(true);
        }
        if self.light_by_light(index, device)? {
            self.update_leds(index, &vec![color; device.colors.len()])?;
            return Ok(true);
        }
        let Some(at) = fixed.or_else(|| device.modes.iter().position(|m| m.flags & MODE_COLOR != 0))
        else {
            return Ok(false);
        };
        self.set_mode(index, device, at, Some(color), None, None)?;
        Ok(true)
    }

    /// Lights one zone, such as an addressable header, and leaves the others.
    /// `false` if the device cannot light its lights one by one.
    pub fn set_zone_color(
        &mut self,
        index: u32,
        device: &Device,
        zone: u32,
        color: Color,
    ) -> io::Result<bool> {
        let Some(found) = device.zones.get(zone as usize) else {
            return Ok(false);
        };
        if !self.light_by_light(index, device)? {
            return Ok(false);
        }
        let count = u16::try_from(found.leds).map_err(|_| io::ErrorKind::InvalidInput)?;
        let before = device.modes.get(device.active);
        // Coming from an effect, a steady colour or "off", the other lights
        // have nothing of their own to keep and would go dark.
        if !before.is_some_and(|m| m.color_mode == COLORS_PER_LED) {
            let rest = before
                .filter(|m| m.color_mode == COLORS_MODE)
                .and_then(|m| m.colors.first().copied())
                .filter(|kept| *kept != [0; 3])
                .unwrap_or(color);
            let first: usize = device.zones[..zone as usize]
                .iter()
                .map(|z| z.leds as usize)
                .sum();
            let mut all = vec![rest; device.colors.len()];
            for light in all.iter_mut().skip(first).take(count.into()) {
                *light = color;
            }
            self.update_leds(index, &all)?;
            return Ok(true);
        }
        let mut data = Vec::new();
        data.extend((10 + 4 * u32::from(count)).to_le_bytes());
        data.extend(zone.to_le_bytes());
        put_colors(&mut data, &vec![color; count.into()]);
        self.send(index, UPDATE_ZONE_LEDS, &data)?;
        Ok(true)
    }

    /// Gives each light its own colour again. `false` if the device cannot
    /// light them one by one.
    pub fn set_lights(&mut self, index: u32, device: &Device, colors: &[Color]) -> io::Result<bool> {
        let Some(&last) = colors.last() else {
            return Ok(false);
        };
        if !self.light_by_light(index, device)? {
            return Ok(false);
        }
        let mut colors = colors.to_vec();
        colors.resize(device.colors.len(), last);
        self.update_leds(index, &colors)?;
        Ok(true)
    }

    /// Brings dark lights back: the device's own moving rainbow, which needs
    /// nothing from us afterwards, or else plain white.
    pub fn revive(&mut self, index: u32, device: &Device) -> io::Result<bool> {
        const EFFECTS: [&str; 4] = ["Rainbow Wave", "Rainbow", "Color Cycle", "Spectrum Cycle"];
        let effect = EFFECTS.iter().find_map(|name| {
            device
                .modes
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name))
        });
        match effect {
            Some(at) => self
                .set_mode(index, device, at, None, Some(100), None)
                .map(|()| true),
            None => self.set_color(index, device, [255; 3]),
        }
    }

    /// Readies a device for frame after frame of new colours: `true` if each
    /// light can have its own, `false` if the device takes one for all, and
    /// `None` if it cannot show a chosen colour.
    pub fn prepare(&mut self, index: u32, device: &Device) -> io::Result<Option<bool>> {
        if device.steady().is_none() && self.light_by_light(index, device)? {
            return Ok(Some(true));
        }
        Ok(device.flat().map(|_| false))
    }

    /// One frame, on a device readied by [`Self::prepare`].
    pub fn draw(
        &mut self,
        index: u32,
        device: &Device,
        per_light: bool,
        colors: &[Color],
    ) -> io::Result<()> {
        if per_light {
            return self.update_leds(index, colors);
        }
        let (Some(at), Some(&color)) = (device.flat(), colors.first()) else {
            return Ok(());
        };
        self.set_mode(index, device, at, Some(color), Some(100), None)
    }

    /// Switches to the mode in which each light takes its own colour, if any.
    fn light_by_light(&mut self, index: u32, device: &Device) -> io::Result<bool> {
        let named = |name: &str| {
            device
                .modes
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name) && m.flags & PER_LED != 0)
        };
        let Some(at) = named("Direct")
            .or_else(|| named("Static"))
            .or_else(|| device.modes.iter().position(|m| m.flags & PER_LED != 0))
        else {
            return Ok(false);
        };
        let mut mode = device.modes[at].clone();
        mode.color_mode = COLORS_PER_LED;
        // Left at its lowest, "on" would look like "off".
        if mode.flags & HAS_BRIGHTNESS != 0 && mode.brightness == mode.brightness_min {
            mode.brightness = mode.brightness_max;
        }
        self.update_mode(index, at, &mode)?;
        Ok(true)
    }

    /// Switches to one of the device's own modes, keeping what is not given.
    pub fn set_mode(
        &mut self,
        index: u32,
        device: &Device,
        at: usize,
        color: Option<Color>,
        brightness: Option<u8>,
        speed: Option<u8>,
    ) -> io::Result<()> {
        let Some(mode) = device.modes.get(at) else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut mode = mode.clone();
        if let Some(percent) = brightness.filter(|_| mode.flags & HAS_BRIGHTNESS != 0) {
            mode.brightness = from_percent(percent, mode.brightness_min, mode.brightness_max);
        }
        if let Some(percent) = speed.filter(|_| mode.flags & HAS_SPEED != 0) {
            mode.speed = from_percent(percent, mode.speed_min, mode.speed_max);
        }
        // An effect nobody gave a colour is black, which looks like "off".
        let unset = mode.flags & MODE_COLOR != 0 && mode.colors.iter().all(|c| *c == [0; 3]);
        let filled = color.or_else(|| unset.then(|| device.shown()));
        if let Some(color) = filled {
            if mode.flags & MODE_COLOR != 0 {
                let count = mode
                    .colors
                    .len()
                    .max(mode.colors_min as usize)
                    .min(mode.colors_max as usize);
                mode.colors = vec![color; count.min(256)];
                mode.color_mode = COLORS_MODE;
            } else if mode.flags & PER_LED != 0 {
                mode.color_mode = COLORS_PER_LED;
            }
        }
        self.update_mode(index, at, &mode)?;
        match color {
            Some(color) if mode.color_mode == COLORS_PER_LED => {
                self.update_leds(index, &vec![color; device.colors.len()])
            }
            _ => Ok(()),
        }
    }

    /// Dark: the device's own "Off" mode, or black.
    pub fn off(&mut self, index: u32, device: &Device) -> io::Result<()> {
        match device
            .modes
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case("Off"))
        {
            Some(at) => self.set_mode(index, device, at, None, None, None),
            None => self.set_color(index, device, [0; 3]).map(drop),
        }
    }

    /// Tells OpenRGB how many lights are chained on an addressable header.
    pub fn resize(&mut self, index: u32, zone: u32, leds: u32) -> io::Result<()> {
        let mut data = zone.to_le_bytes().to_vec();
        data.extend(leds.to_le_bytes());
        self.send(index, RESIZE_ZONE, &data)
    }

    fn update_leds(&mut self, index: u32, colors: &[Color]) -> io::Result<()> {
        let count = u16::try_from(colors.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        let mut data = Vec::new();
        data.extend((6 + 4 * u32::from(count)).to_le_bytes());
        put_colors(&mut data, colors);
        self.send(index, UPDATE_LEDS, &data)
    }

    fn update_mode(&mut self, index: u32, at: usize, mode: &Mode) -> io::Result<()> {
        let mut body = (at as u32).to_le_bytes().to_vec();
        let length = mode.name.len() + 1;
        body.extend((length as u16).to_le_bytes());
        body.extend(mode.name.as_bytes());
        body.push(0);
        for field in [
            mode.value as u32,
            mode.flags,
            mode.speed_min,
            mode.speed_max,
            mode.brightness_min,
            mode.brightness_max,
            mode.colors_min,
            mode.colors_max,
            mode.speed,
            mode.brightness,
            mode.direction,
            mode.color_mode,
        ] {
            body.extend(field.to_le_bytes());
        }
        put_colors(&mut body, &mode.colors);
        let mut data = (body.len() as u32 + 4).to_le_bytes().to_vec();
        data.extend(body);
        self.send(index, UPDATE_MODE, &data)
    }

    fn send(&mut self, device: u32, id: u32, data: &[u8]) -> io::Result<()> {
        let mut packet = b"ORGB".to_vec();
        for field in [device, id, data.len() as u32] {
            packet.extend(field.to_le_bytes());
        }
        packet.extend(data);
        self.stream.write_all(&packet)
    }

    /// The next packet of this kind; notices the server sends meanwhile, such
    /// as a changed device list, are passed over.
    fn receive(&mut self, id: u32) -> io::Result<Vec<u8>> {
        for _ in 0..64 {
            let mut header = [0; 16];
            self.stream.read_exact(&mut header)?;
            let mut fields = Reader(&header[4..]);
            let (_, got, size) = (fields.u32()?, fields.u32()?, fields.u32()? as usize);
            if &header[..4] != b"ORGB" || size > LIMIT {
                return Err(invalid());
            }
            let mut data = vec![0; size];
            self.stream.read_exact(&mut data)?;
            if got == id {
                return Ok(data);
            }
        }
        Err(invalid())
    }
}

fn put_colors(data: &mut Vec<u8>, colors: &[Color]) {
    data.extend((colors.len() as u16).to_le_bytes());
    for [r, g, b] in colors {
        data.extend([*r, *g, *b, 0]);
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not an OpenRGB answer")
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, count: usize) -> io::Result<&'a [u8]> {
        if count > self.0.len() {
            return Err(invalid());
        }
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(taken)
    }

    fn u16(&mut self) -> io::Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> io::Result<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn string(&mut self) -> io::Result<String> {
        let length = self.u16()?;
        let bytes = self.bytes(length.into())?;
        let text = bytes.split(|&b| b == 0).next().unwrap_or_default();
        Ok(String::from_utf8_lossy(text).into_owned())
    }

    fn colors(&mut self) -> io::Result<Vec<Color>> {
        (0..self.u16()?)
            .map(|_| self.bytes(4).map(|c| [c[0], c[1], c[2]]))
            .collect()
    }
}

/// The answer to a request for a device's data.
fn parse(data: &[u8]) -> io::Result<Device> {
    let mut r = Reader(data);
    r.u32()?; // Size.
    let mut device = Device {
        kind: r.u32()? as i32,
        name: r.string()?,
        vendor: r.string()?,
        ..Device::default()
    };
    // Description, version, serial, location.
    for _ in 0..4 {
        r.string()?;
    }
    let modes = r.u16()?;
    device.active = r.u32()? as usize;
    for _ in 0..modes {
        device.modes.push(Mode {
            name: r.string()?,
            value: r.u32()? as i32,
            flags: r.u32()?,
            speed_min: r.u32()?,
            speed_max: r.u32()?,
            brightness_min: r.u32()?,
            brightness_max: r.u32()?,
            colors_min: r.u32()?,
            colors_max: r.u32()?,
            speed: r.u32()?,
            brightness: r.u32()?,
            direction: r.u32()?,
            color_mode: r.u32()?,
            colors: r.colors()?,
        });
    }
    for _ in 0..r.u16()? {
        let name = r.string()?;
        r.u32()?; // Zone type.
        let (min, max, leds) = (r.u32()?, r.u32()?, r.u32()?);
        let matrix = r.u16()?;
        r.bytes(matrix.into())?;
        for _ in 0..r.u16()? {
            r.string()?;
            r.bytes(12)?; // Type, start, length.
        }
        device.zones.push(Zone {
            name,
            leds,
            min,
            max,
        });
    }
    for _ in 0..r.u16()? {
        r.string()?;
        r.u32()?;
    }
    device.colors = r.colors()?;
    Ok(device)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A motherboard as `scripts/fake-openrgb.py` describes it; the same bytes
    /// are read by the `openrgb-python` library.
    const BOARD: &[u8] = include_bytes!("testdata/openrgb-board.bin");

    struct Server {
        answers: io::Cursor<Vec<u8>>,
        sent: Vec<u8>,
    }

    impl Read for Server {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.answers.read(buffer)
        }
    }

    impl Write for Server {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.sent.extend(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn packet(id: u32, data: &[u8]) -> Vec<u8> {
        let mut bytes = b"ORGB".to_vec();
        for field in [0, id, data.len() as u32] {
            bytes.extend(field.to_le_bytes());
        }
        bytes.extend(data);
        bytes
    }

    fn client(answers: Vec<Vec<u8>>) -> Client<Server> {
        let mut all = vec![packet(PROTOCOL_VERSION, &5u32.to_le_bytes())];
        all.extend(answers);
        Client::new(Server {
            answers: io::Cursor::new(all.concat()),
            sent: Vec::new(),
        })
        .unwrap()
    }

    /// The ids of the packets the client sent after its greeting.
    fn sent(client: &Client<Server>) -> Vec<(u32, Vec<u8>)> {
        let mut r = Reader(&client.stream.sent);
        let mut packets = Vec::new();
        while r.bytes(4).is_ok() {
            let (_, id, size) = (r.u32().unwrap(), r.u32().unwrap(), r.u32().unwrap());
            packets.push((id, r.bytes(size as usize).unwrap().to_vec()));
        }
        packets.split_off(2)
    }

    #[test]
    fn reads_a_device() {
        let device = parse(BOARD).unwrap();
        assert_eq!(device.name, "Test Motherboard");
        assert_eq!(kind_name(device.kind), "motherboard");
        assert_eq!(device.active, 0);
        let names: Vec<&str> = device.modes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Direct", "Rainbow", "Off", "Static"]);
        assert_eq!(device.steady(), Some(3));
        assert_eq!(device.modes[1].speed_percent(), Some(50));
        assert_eq!(device.modes[1].brightness_percent(), Some(100));
        assert!(!device.modes[1].takes_color());
        assert_eq!(device.zones.len(), 2);
        assert_eq!(
            (device.zones[1].min, device.zones[1].max, device.zones[1].leds),
            (0, 120, 18)
        );
        assert_eq!(device.colors.len(), 19);
        assert!(parse(&BOARD[..BOARD.len() - 1]).is_err());
    }

    #[test]
    fn skips_notices_and_refuses_strangers() {
        let mut client = client(vec![
            packet(100, &[]),
            packet(CONTROLLER_COUNT, &1u32.to_le_bytes()),
        ]);
        assert_eq!(client.count().unwrap(), 1);
        assert!(client.count().is_err());
        let stranger = Server {
            answers: io::Cursor::new(b"HTTP/1.1 400 Bad Request\r\n".to_vec()),
            sent: Vec::new(),
        };
        assert!(Client::new(stranger).is_err());
    }

    #[test]
    fn colours_every_light() {
        let mut device = parse(BOARD).unwrap();
        device.kind = 1; // Memory.
        let mut client = client(Vec::new());
        assert!(client.set_color(0, &device, [1, 2, 3]).unwrap());
        let packets = sent(&client);
        assert_eq!(packets[0].0, UPDATE_MODE);
        let (id, data) = &packets[1];
        assert_eq!(*id, UPDATE_LEDS);
        assert_eq!(data.len(), 6 + 19 * 4);
        assert_eq!(data[..10], [82, 0, 0, 0, 19, 0, 1, 2, 3, 0]);
    }

    #[test]
    fn a_motherboard_is_coloured_by_its_steady_effect() {
        let mut device = parse(BOARD).unwrap();
        device.modes[3].colors = vec![[0; 3]];
        let mut client = client(Vec::new());
        assert!(client.set_color(0, &device, [1, 2, 3]).unwrap());
        // Chosen from the list of effects, without a colour: not black.
        client.set_mode(0, &device, 3, None, None, None).unwrap();
        let packets = sent(&client);
        let ids: Vec<u32> = packets.iter().map(|p| p.0).collect();
        assert_eq!(ids, [UPDATE_MODE, UPDATE_MODE]);
        assert!(packets[0].1.ends_with(&[1, 0, 1, 2, 3, 0]));
        assert!(packets[1].1.ends_with(&[1, 0, 255, 0, 0, 0]));
    }

    #[test]
    fn colours_one_zone() {
        let device = parse(BOARD).unwrap();
        let mut client = client(Vec::new());
        assert!(client.set_zone_color(0, &device, 1, [1, 2, 3]).unwrap());
        assert!(!client.set_zone_color(0, &device, 7, [1, 2, 3]).unwrap());
        let packets = sent(&client);
        let ids: Vec<u32> = packets.iter().map(|p| p.0).collect();
        assert_eq!(ids, [UPDATE_MODE, UPDATE_ZONE_LEDS]);
        let data = &packets[1].1;
        assert_eq!(data.len(), 10 + 18 * 4);
        assert_eq!(data[..14], [82, 0, 0, 0, 1, 0, 0, 0, 18, 0, 1, 2, 3, 0]);
    }

    #[test]
    fn wakes_uncounted_headers() {
        let mut device = parse(BOARD).unwrap();
        let mut client = client(Vec::new());
        assert!(!client.wake(0, &device).unwrap());
        device.zones[1].leds = 0;
        assert!(client.wake(0, &device).unwrap());
        assert_eq!(sent(&client), [(RESIZE_ZONE, vec![1, 0, 0, 0, 120, 0, 0, 0])]);
    }

    #[test]
    fn wakes_fan_controllers_and_tells_old_servers() {
        let mut device = parse(BOARD).unwrap();
        device.zones[1].leds = 0;
        let mut client = client(Vec::new());
        device.kind = 1; // Memory.
        assert!(!client.wake(0, &device).unwrap());
        device.kind = 4; // An ARGB controller.
        assert!(client.wake(0, &device).unwrap());
        assert_eq!(client.server_protocol(), 5);
        assert!(client.outdated());
    }

    #[test]
    fn a_header_colour_after_an_effect_darkens_nothing() {
        let mut device = parse(BOARD).unwrap();
        device.active = 1; // Rainbow.
        let mut client = client(Vec::new());
        assert!(client.set_zone_color(0, &device, 1, [1, 2, 3]).unwrap());
        let packets = sent(&client);
        assert_eq!(packets[1].0, UPDATE_LEDS);
        assert_eq!(packets[1].1[..10], [82, 0, 0, 0, 19, 0, 1, 2, 3, 0]);
    }

    #[test]
    fn changes_modes_and_sizes() {
        let device = parse(BOARD).unwrap();
        let mut client = client(Vec::new());
        client
            .set_mode(0, &device, 1, None, Some(50), Some(100))
            .unwrap();
        client.off(0, &device).unwrap();
        client.resize(0, 1, 36).unwrap();
        assert!(client.set_mode(0, &device, 9, None, None, None).is_err());
        let packets = sent(&client);
        let ids: Vec<u32> = packets.iter().map(|p| p.0).collect();
        assert_eq!(ids, [UPDATE_MODE, UPDATE_MODE, RESIZE_ZONE]);
        // Size, index, "Rainbow", then value, flags, ... speed, brightness.
        let mut r = Reader(&packets[0].1);
        assert_eq!(r.u32().unwrap() as usize, packets[0].1.len());
        assert_eq!(r.u32().unwrap(), 1);
        assert_eq!(r.string().unwrap(), "Rainbow");
        let fields: Vec<u32> = (0..10).map(|_| r.u32().unwrap()).collect();
        assert_eq!(fields[8..], [10, 25]);
        assert_eq!(packets[2].1, [1, 0, 0, 0, 36, 0, 0, 0]);
    }

    #[test]
    fn percentages_work_in_both_directions() {
        assert_eq!(percent(75, 100, 50), Some(50));
        assert_eq!(from_percent(100, 100, 50), 50);
        assert_eq!(percent(1, 1, 1), None);
    }
}
