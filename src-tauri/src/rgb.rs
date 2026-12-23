//! The Control page: the lights of the PC's parts, through OpenRGB (GPL-2.0,
//! <https://openrgb.org>) running as a server on this PC. Tabesh ships none of
//! it: when the user asks, Windows' package manager installs it, together with
//! the PawnIO driver it needs to reach memory and some motherboards.

use crate::state::Shared;
use crate::windows;
use serde::{Deserialize, Serialize};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::effects;
use tabesh_core::rgb::{kind_name, Client, Color, Device, Mode, PORT};

#[derive(Serialize)]
pub struct View {
    /// `ready` (the server answers), `stopped` or `missing`.
    state: &'static str,
    devices: Vec<DeviceView>,
    /// The server is older than OpenRGB 1.0.
    outdated: bool,
    /// Other lighting programs that are running and may fight over the lights.
    others: Vec<&'static str>,
}

#[derive(Serialize)]
struct DeviceView {
    index: u32,
    name: String,
    vendor: String,
    kind: &'static str,
    color: String,
    /// One colour for the whole board, its headers included.
    steady: bool,
    active: usize,
    modes: Vec<ModeView>,
    zones: Vec<ZoneView>,
}

#[derive(Serialize)]
struct ModeView {
    name: String,
    takes_color: bool,
    brightness: Option<u8>,
    speed: Option<u8>,
}

#[derive(Serialize)]
struct ZoneView {
    name: String,
    leds: u32,
    min: u32,
    max: u32,
    /// Of its first light, if it has any.
    color: Option<String>,
}

fn hex([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn view(index: u32, device: Device) -> DeviceView {
    let mode_color = device
        .modes
        .get(device.active)
        .filter(|mode| mode.color_mode == 2)
        .and_then(|mode| mode.colors.first());
    let color = hex(mode_color
        .or_else(|| device.colors.first())
        .copied()
        .unwrap_or_default());
    // In a mode with a colour of its own, the lights' list is out of date.
    let shared = mode_color.copied().map(hex);
    // The lights are listed zone after zone.
    let mut first = 0;
    let zones = device
        .zones
        .iter()
        .map(|zone| {
            let color = (zone.leds > 0)
                .then(|| shared.clone().or_else(|| device.colors.get(first).copied().map(hex)))
                .flatten();
            first += zone.leds as usize;
            ZoneView {
                name: zone.name.clone(),
                leds: zone.leds,
                min: zone.min,
                max: zone.max,
                color,
            }
        })
        .collect();
    let mode = |mode: &Mode| ModeView {
        name: mode.name.clone(),
        takes_color: mode.takes_color(),
        brightness: mode.brightness_percent(),
        speed: mode.speed_percent(),
    };
    DeviceView {
        index,
        kind: kind_name(device.kind),
        color,
        steady: device.steady().is_some(),
        active: device.active,
        modes: device.modes.iter().map(mode).collect(),
        zones,
        name: device.name,
        vendor: device.vendor,
    }
}

fn connect() -> io::Result<Client<TcpStream>> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let stream = TcpStream::connect_timeout(&address, Duration::from_millis(300))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    Client::new(stream)
}

fn executable() -> Option<PathBuf> {
    let folder = std::env::var_os("ProgramFiles")?;
    Some(PathBuf::from(folder).join(r"OpenRGB\OpenRGB.exe")).filter(|path| path.is_file())
}

/// The makers' own programs, by process name. Each takes the lights back.
const LIGHTING_PROGRAMS: [(&str, &str); 8] = [
    ("GCC.exe", "Gigabyte Control Center"),
    ("RGBFusion.exe", "RGB Fusion"),
    ("LightingService.exe", "Armoury Crate / Aura"),
    ("LEDKeeper2.exe", "MSI Mystic Light"),
    ("iCUE.exe", "Corsair iCUE"),
    ("SignalRgb.exe", "SignalRGB"),
    ("L-Connect 3.exe", "L-Connect"),
    ("NZXT CAM.exe", "NZXT CAM"),
];

fn others() -> Vec<&'static str> {
    let Ok(mut system) = sysinfo::System::new() else {
        return Vec::new();
    };
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );
    LIGHTING_PROGRAMS
        .iter()
        .filter(|(process, _)| system.processes().values().any(|p| p.name() == *process))
        .map(|&(_, name)| name)
        .collect()
}

fn look() -> View {
    let found = connect().and_then(|mut client| Ok((client.devices()?, client.outdated())));
    let (state, devices, outdated) = match found {
        Ok((devices, outdated)) => ("ready", devices, outdated),
        Err(_) if executable().is_some() => ("stopped", Vec::new(), false),
        Err(_) => ("missing", Vec::new(), false),
    };
    View {
        state,
        devices: (0..).zip(devices).map(|(i, d)| view(i, d)).collect(),
        outdated,
        others: others(),
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| "rgb_failed".to_string())?
}

#[tauri::command]
pub async fn rgb_view() -> Result<View, String> {
    blocking(|| Ok(look())).await
}

#[tauri::command]
pub async fn rgb_install() -> Result<(), String> {
    blocking(|| {
        let done = Command::new("winget")
            .args(["install", "--id", "OpenRGB.OpenRGB", "--exact", "--silent"])
            .args(["--accept-package-agreements", "--accept-source-agreements"])
            .status();
        // winget also reports failure when the package is already there.
        match (executable(), done) {
            (Some(_), _) => Ok(()),
            _ => Err("rgb_install".into()),
        }
    })
    .await
}

/// Starts OpenRGB's server without its window. Windows asks first: reaching
/// memory and motherboards needs administrator rights.
#[tauri::command]
pub async fn rgb_start() -> Result<(), String> {
    blocking(start).await
}

fn start() -> Result<(), String> {
    if connect().is_ok() {
        return Ok(());
    }
    let program = executable().ok_or("rgb_missing")?;
    windows::launch_elevated(&program, "--server --server-host 127.0.0.1 --noautoconnect")
        .map_err(|code| format!("launch_failed:{code}"))?;
    // It first looks at all the hardware.
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(500));
        if connect().and_then(|mut client| client.count()).is_ok() {
            // Not worth failing the start over.
            let _ = relight();
            return Ok(());
        }
    }
    Err("rgb_start".into())
}

/// Closes OpenRGB, which only looks for hardware as it starts.
fn close() -> Result<(), String> {
    engine().jobs.clear();
    let root = std::env::var_os("SystemRoot").ok_or("rgb_failed")?;
    let taskkill = PathBuf::from(root).join(r"System32\taskkill.exe");
    windows::launch_elevated(&taskkill, "/IM OpenRGB.exe /F")
        .map_err(|code| format!("launch_failed:{code}"))?;
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(250));
        if connect().is_err() {
            return Ok(());
        }
    }
    Err("rgb_failed".into())
}

/// Looks for the hardware again, updating OpenRGB first if asked: newer ones
/// know more boards and fan controllers.
#[tauri::command]
pub async fn rgb_restart(update: bool) -> Result<(), String> {
    blocking(move || {
        close()?;
        let mut updated = true;
        if update {
            updated = Command::new("winget")
                .args(["upgrade", "--id", "OpenRGB.OpenRGB", "--exact", "--silent"])
                .args(["--accept-package-agreements", "--accept-source-agreements"])
                .status()
                .is_ok_and(|status| status.success());
        }
        // Back on either way, so a failed update leaves the lights working.
        start()?;
        updated.then_some(()).ok_or_else(|| "rgb_install".into())
    })
    .await
}

/// The lines of OpenRGB's newest log that say what it looked for and found.
fn log_lines() -> Vec<String> {
    const WANTED: [&str; 7] = [
        "Gigabyte", "Fusion", "IT5", "PawnIO", "rror", "Registering", "ARGB",
    ];
    let Some(folder) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let newest = std::fs::read_dir(PathBuf::from(folder).join(r"OpenRGB\logs"))
        .into_iter()
        .flatten()
        .flatten()
        .max_by_key(|entry| entry.metadata().and_then(|m| m.modified()).ok());
    let text = newest
        .and_then(|entry| std::fs::read(entry.path()).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| WANTED.iter().any(|word| line.contains(word)))
        .map(str::to_owned)
        .collect();
    lines.split_off(lines.len().saturating_sub(80))
}

/// Everything about the lights in plain text, to send when something is not
/// found. Serial numbers are not part of it.
#[tauri::command]
pub async fn rgb_report() -> Result<String, String> {
    blocking(|| {
        let mut report = format!("Tabesh {}\n", env!("CARGO_PKG_VERSION"));
        match connect() {
            Ok(mut client) => {
                report += &format!("OpenRGB protocol {}\n", client.server_protocol());
                for device in client.devices().map_err(|_| "rgb_failed")? {
                    report += &format!(
                        "\n[{}] {} ({})\n",
                        kind_name(device.kind),
                        device.name,
                        device.vendor
                    );
                    for zone in &device.zones {
                        report += &format!(
                            "  zone {}: {} LEDs ({}-{})\n",
                            zone.name, zone.leds, zone.min, zone.max
                        );
                    }
                    let modes: Vec<&str> = device.modes.iter().map(|m| m.name.as_str()).collect();
                    let active = modes.get(device.active).copied().unwrap_or("?");
                    report += &format!("  modes: {} (now {active})\n", modes.join(", "));
                }
            }
            Err(error) => report += &format!("OpenRGB not answering: {error}\n"),
        }
        report += &format!("\nOther lighting programs: {}\n", others().join(", "));
        report += &format!("\nOpenRGB log:\n{}\n", log_lines().join("\n"));
        Ok(report)
    })
    .await
}

/// Finding a motherboard, OpenRGB takes its ARGB headers over and, not knowing
/// what is on them, leaves them dark. Gives them lights and an effect again.
fn relight() -> io::Result<()> {
    let mut client = connect()?;
    for index in 0..client.count()? {
        let device = client.device(index)?;
        if client.wake(index, &device)? {
            thread::sleep(Duration::from_millis(400));
            let device = client.device(index)?;
            client.revive(index, &device)?;
        }
    }
    client.count().map(drop)
}

fn parse_color(text: &str) -> Result<Color, String> {
    let value = text
        .strip_prefix('#')
        .filter(|hex| hex.len() == 6)
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .ok_or("rgb_failed")?;
    let [_, r, g, b] = value.to_be_bytes();
    Ok([r, g, b])
}

/// Does `change` to one device, or to each of them. The answer is how many
/// could not show it.
fn apply(
    index: Option<u32>,
    change: impl Fn(&mut Client<TcpStream>, u32, &Device) -> io::Result<bool>,
) -> Result<usize, String> {
    let failed = |_| "rgb_failed".to_string();
    let mut client = connect().map_err(failed)?;
    let indices = match index {
        Some(index) => vec![index],
        None => (0..client.count().map_err(failed)?).collect(),
    };
    let mut unable = 0;
    // Whatever Tabesh was animating there gives way.
    stop(&indices);
    for index in indices {
        let mut one = || -> io::Result<bool> {
            let mut device = client.device(index)?;
            if client.wake(index, &device)? {
                // OpenRGB rebuilds the device before it can be read again.
                thread::sleep(Duration::from_millis(400));
                device = client.device(index)?;
            }
            change(&mut client, index, &device)
        };
        match one() {
            Ok(true) => {}
            Ok(false) => unable += 1,
            // The others still get theirs, over a fresh connection.
            Err(_) => {
                unable += 1;
                client = connect().map_err(failed)?;
            }
        }
    }
    // Answered only once the server has read everything before it.
    client.count().map_err(failed)?;
    Ok(unable)
}

#[tauri::command]
pub async fn rgb_color(index: Option<u32>, color: String) -> Result<usize, String> {
    let color = parse_color(&color)?;
    blocking(move || {
        apply(index, |client, index, device| {
            client.set_color(index, device, color)
        })
    })
    .await
}

#[tauri::command]
pub async fn rgb_off(index: Option<u32>) -> Result<usize, String> {
    blocking(move || {
        apply(index, |client, index, device| {
            client.off(index, device).map(|()| true)
        })
    })
    .await
}

/// Switches to one of the devices' own effects. `mode` is its name, so that
/// "all devices" picks it on each that has it.
#[tauri::command]
pub async fn rgb_mode(
    index: Option<u32>,
    mode: String,
    color: Option<String>,
    brightness: Option<u8>,
    speed: Option<u8>,
) -> Result<usize, String> {
    let color = color.as_deref().map(parse_color).transpose()?;
    blocking(move || {
        apply(index, |client, index, device| {
            let Some(at) = device
                .modes
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(&mode))
            else {
                return Ok(false);
            };
            client
                .set_mode(index, device, at, color, brightness, speed)
                .map(|()| true)
        })
    })
    .await
}

/// Lights everything up again after something went dark.
#[tauri::command]
pub async fn rgb_revive(index: Option<u32>) -> Result<usize, String> {
    blocking(move || {
        apply(index, |client, index, device| {
            client.revive(index, device)
        })
    })
    .await
}

/// One zone of a device, leaving its other lights as they are.
#[tauri::command]
pub async fn rgb_zone(index: u32, zone: u32, color: String) -> Result<usize, String> {
    let color = parse_color(&color)?;
    blocking(move || {
        apply(Some(index), |client, index, device| {
            client.set_zone_color(index, device, zone, color)
        })
    })
    .await
}

/// Shows again what `before` was showing.
fn restore(client: &mut Client<TcpStream>, index: u32, before: &Device) -> io::Result<()> {
    let now = client.device(index)?;
    // 1: each light has a colour of its own, as `view` reads it.
    if before.modes.get(before.active).map(|m| m.color_mode) != Some(1) {
        return client.set_mode(index, &now, before.active, None, None, None);
    }
    let mut first = 0;
    for (zone, found) in (0..).zip(&before.zones) {
        // A header that had no lights until now gets white ones.
        let color = if found.leds > 0 {
            before.colors.get(first).copied().unwrap_or_default()
        } else {
            [255; 3]
        };
        first += found.leds as usize;
        client.set_zone_color(index, &now, zone, color)?;
    }
    Ok(())
}

/// The number of lights chained on an addressable header.
#[tauri::command]
pub async fn rgb_resize(index: u32, zone: u32, leds: u32) -> Result<usize, String> {
    blocking(move || {
        let failed = |_| "rgb_failed".to_string();
        let mut client = connect().map_err(failed)?;
        let device = client.device(index).map_err(failed)?;
        let found = device.zones.get(zone as usize).ok_or("rgb_failed")?;
        stop(&[index]);
        client
            .resize(index, zone, leds.clamp(found.min, found.max))
            .map_err(failed)?;
        thread::sleep(Duration::from_millis(400));
        // Resizing leaves the board's headers dark until they are told again.
        restore(&mut client, index, &device).map_err(failed)?;
        client.count().map_err(failed)?;
        Ok(0)
    })
    .await
}

/// An effect Tabesh is drawing on one device.
struct Job {
    index: u32,
    device: Device,
    per_light: bool,
    style: String,
    palette: Vec<Color>,
    brightness: u8,
}

struct Engine {
    jobs: Vec<Job>,
    running: bool,
}

static ENGINE: Mutex<Engine> = Mutex::new(Engine {
    jobs: Vec::new(),
    running: false,
});

fn engine() -> MutexGuard<'static, Engine> {
    ENGINE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stop(indices: &[u32]) {
    engine().jobs.retain(|job| !indices.contains(&job.index));
}

fn start(job: Job) {
    let mut engine = engine();
    engine.jobs.push(job);
    if !engine.running {
        engine.running = true;
        thread::spawn(animate);
    }
}

/// One frame of one effect.
fn paint(client: &mut Client<TcpStream>, job: &Job, seconds: f32) -> bool {
    let count = if job.per_light {
        job.device.colors.len()
    } else {
        1
    };
    effects::frame(&job.style, &job.palette, count, seconds, job.brightness).is_some_and(|colors| {
        client
            .draw(job.index, &job.device, job.per_light, &colors)
            .is_ok()
    })
}

/// Draws the effects until none is left. They last only while Tabesh runs.
fn animate() {
    let began = Instant::now();
    let mut client = connect();
    loop {
        {
            // Held while drawing, so a stopped effect cannot paint once more.
            let mut engine = engine();
            let seconds = began.elapsed().as_secs_f32();
            engine.jobs.retain(|job| {
                if client.as_mut().is_ok_and(|c| paint(c, job, seconds)) {
                    return true;
                }
                // Only the device that still fails on a fresh connection is
                // given up; the others carry on.
                client = connect();
                client.as_mut().is_ok_and(|c| paint(c, job, seconds))
            });
            if !client.as_mut().is_ok_and(|c| c.count().is_ok()) {
                engine.jobs.clear();
            }
            if engine.jobs.is_empty() {
                engine.running = false;
                return;
            }
        }
        thread::sleep(Duration::from_millis(80));
    }
}

/// Starts one of Tabesh's own effects (see `tabesh_core::effects`) on these
/// devices. The answer is how many could not show it.
#[tauri::command]
pub async fn rgb_effect(
    indices: Vec<u32>,
    style: String,
    palette: Vec<String>,
    brightness: u8,
) -> Result<usize, String> {
    let palette = palette
        .iter()
        .take(8)
        .map(|color| parse_color(color))
        .collect::<Result<Vec<_>, _>>()?;
    effects::frame(&style, &palette, 1, 0.0, brightness).ok_or("rgb_failed")?;
    blocking(move || {
        let failed = |_| "rgb_failed".to_string();
        let mut client = connect().map_err(failed)?;
        stop(&indices);
        let mut unable = 0;
        for index in indices {
            let mut ready = || -> io::Result<Option<(Device, bool)>> {
                let mut device = client.device(index)?;
                if client.wake(index, &device)? {
                    thread::sleep(Duration::from_millis(400));
                    device = client.device(index)?;
                }
                let per_light = client.prepare(index, &device)?;
                Ok(per_light.map(|per_light| (device, per_light)))
            };
            let found = ready();
            if found.is_err() {
                client = connect().map_err(failed)?;
            }
            let Ok(Some((device, per_light))) = found else {
                unable += 1;
                continue;
            };
            start(Job {
                index,
                device,
                per_light,
                style: style.clone(),
                palette: palette.clone(),
                brightness,
            });
        }
        client.count().map_err(failed)?;
        Ok(unable)
    })
    .await
}

// ---------- saved looks ----------

/// How one device looked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Saved {
    device: String,
    /// One of Tabesh's own effects: its style, palette and brightness.
    effect: Option<(String, Vec<Color>, u8)>,
    mode: String,
    color: Option<Color>,
    brightness: Option<u8>,
    speed: Option<u8>,
    /// Each light's own colour, in the mode that has them.
    lights: Vec<Color>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub devices: Vec<Saved>,
}

fn capture() -> io::Result<Vec<Saved>> {
    let mut client = connect()?;
    let devices = client.devices()?;
    let engine = engine();
    Ok((0..)
        .zip(devices)
        .map(|(index, device)| {
            let mode = device.modes.get(device.active);
            let own = |kind: u32| mode.filter(|mode| mode.color_mode == kind);
            Saved {
                effect: engine
                    .jobs
                    .iter()
                    .find(|job| job.index == index)
                    .map(|job| (job.style.clone(), job.palette.clone(), job.brightness)),
                mode: mode.map(|mode| mode.name.clone()).unwrap_or_default(),
                color: own(2).and_then(|mode| mode.colors.first().copied()),
                brightness: mode.and_then(Mode::brightness_percent),
                speed: mode.and_then(Mode::speed_percent),
                lights: own(1).map(|_| device.colors.clone()).unwrap_or_default(),
                device: device.name,
            }
        })
        .collect())
}

/// Shows a saved look on the devices that are still there.
fn show_saved(saved: &[Saved]) -> io::Result<()> {
    let mut client = connect()?;
    let mut left: Vec<&Saved> = saved.iter().collect();
    for index in 0..client.count()? {
        let mut device = client.device(index)?;
        // Two devices of one name keep their order.
        let Some(at) = left.iter().position(|saved| saved.device == device.name) else {
            continue;
        };
        let wanted = left.remove(at);
        stop(&[index]);
        if client.wake(index, &device)? {
            thread::sleep(Duration::from_millis(400));
            device = client.device(index)?;
        }
        if let Some((style, palette, brightness)) = &wanted.effect {
            if let Some(per_light) = client.prepare(index, &device)? {
                start(Job {
                    index,
                    device,
                    per_light,
                    style: style.clone(),
                    palette: palette.clone(),
                    brightness: *brightness,
                });
            }
        } else if wanted.lights.is_empty()
            || !client.set_lights(index, &device, &wanted.lights)?
        {
            let mode = device.modes.iter().position(|m| m.name == wanted.mode);
            if let Some(at) = mode {
                let (color, brightness, speed) = (wanted.color, wanted.brightness, wanted.speed);
                client.set_mode(index, &device, at, color, brightness, speed)?;
            }
        }
    }
    client.count().map(drop)
}

#[derive(Serialize)]
pub struct Profiles {
    names: Vec<String>,
    /// The look each game brings with it.
    games: BTreeMap<String, String>,
}

#[tauri::command]
pub fn rgb_profiles(shared: tauri::State<'_, Arc<Shared>>) -> Profiles {
    let (profiles, games) = shared.lighting();
    Profiles {
        names: profiles.into_iter().map(|profile| profile.name).collect(),
        games,
    }
}

/// Remembers how the lights look now, replacing a profile of the same name.
#[tauri::command]
pub async fn rgb_profile_save(
    name: String,
    shared: tauri::State<'_, Arc<Shared>>,
) -> Result<(), String> {
    let name: String = name.trim().chars().take(40).collect();
    if name.is_empty() {
        return Err("rgb_failed".into());
    }
    let devices = blocking(|| capture().map_err(|_| "rgb_failed".to_string())).await?;
    shared
        .update_settings(|s| {
            let profile = Profile { name, devices };
            match s.lighting.iter_mut().find(|p| p.name == profile.name) {
                Some(same) => *same = profile,
                None => s.lighting.push(profile),
            }
        })
        .map_err(|error| format!("save_failed:{error}"))
}

#[tauri::command]
pub async fn rgb_profile_apply(
    name: String,
    shared: tauri::State<'_, Arc<Shared>>,
) -> Result<usize, String> {
    let (profiles, _) = shared.lighting();
    let found = profiles.into_iter().find(|p| p.name == name);
    let profile = found.ok_or("rgb_failed")?;
    blocking(move || {
        show_saved(&profile.devices).map_err(|_| "rgb_failed".to_string())?;
        Ok(0)
    })
    .await
}

#[tauri::command]
pub fn rgb_profile_delete(
    name: String,
    shared: tauri::State<'_, Arc<Shared>>,
) -> Result<(), String> {
    shared
        .update_settings(|s| {
            s.lighting.retain(|p| p.name != name);
            s.game_lighting.retain(|_, used| *used != name);
        })
        .map_err(|error| format!("save_failed:{error}"))
}

#[tauri::command]
pub fn rgb_profile_game(
    id: String,
    name: Option<String>,
    shared: tauri::State<'_, Arc<Shared>>,
) -> Result<(), String> {
    shared
        .update_settings(|s| match name {
            Some(name) => {
                s.game_lighting.insert(id, name);
            }
            None => {
                s.game_lighting.remove(&id);
            }
        })
        .map_err(|error| format!("save_failed:{error}"))
}

/// Changes the lights as games with a look of their own start and stop, and
/// puts back what was there before.
pub fn follow(shared: &Arc<Shared>) {
    /// The game whose look is on, and what to go back to.
    static ON: Mutex<Option<(String, Vec<Saved>)>> = Mutex::new(None);
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;

    let (profiles, games) = shared.lighting();
    let running = {
        let states = shared.games();
        let on = ON.lock().unwrap_or_else(PoisonError::into_inner);
        let runs = |id: &str| states.get(id).is_some_and(|s| !s.pids.is_empty());
        // The one already on stays while it runs.
        on.as_ref()
            .map(|(id, _)| id.clone())
            .filter(|id| runs(id) && games.contains_key(id))
            .or_else(|| games.keys().find(|id| runs(id)).cloned())
    };
    let current = {
        let on = ON.lock().unwrap_or_else(PoisonError::into_inner);
        on.as_ref().map(|(id, _)| id.clone())
    };
    if running == current || BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    let wanted = running.and_then(|id| {
        let name = games.get(&id)?;
        let profile = profiles.into_iter().find(|p| p.name == *name)?;
        Some((id, profile))
    });
    // Talking to OpenRGB must not hold up the monitor.
    thread::spawn(move || {
        let mut on = ON.lock().unwrap_or_else(PoisonError::into_inner).take();
        match wanted {
            Some((id, profile)) => {
                let before = match on.take() {
                    Some((_, before)) => Some(before),
                    None => capture().ok(),
                };
                if let Some(before) = before {
                    let _ = show_saved(&profile.devices);
                    on = Some((id, before));
                }
            }
            None => {
                if let Some((_, before)) = on.take() {
                    let _ = show_saved(&before);
                }
            }
        }
        *ON.lock().unwrap_or_else(PoisonError::into_inner) = on;
        BUSY.store(false, Ordering::Relaxed);
    });
}
