//! The Control page: the lights of the PC's parts, through OpenRGB (GPL-2.0,
//! <https://openrgb.org>) running as a server on this PC. Tabesh ships none of
//! it: when the user asks, Windows' package manager installs it, together with
//! the PawnIO driver it needs to reach memory and some motherboards.

use crate::windows;
use serde::Serialize;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::effects;
use tabesh_core::rgb::{kind_name, Client, Color, Device, Mode, PORT};

#[derive(Serialize)]
pub struct View {
    /// `ready` (the server answers), `stopped` or `missing`.
    state: &'static str,
    devices: Vec<DeviceView>,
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

fn look() -> View {
    let devices = connect().and_then(|mut client| client.devices());
    match devices {
        Ok(devices) => View {
            state: "ready",
            devices: (0..).zip(devices).map(|(i, d)| view(i, d)).collect(),
        },
        Err(_) => View {
            state: if executable().is_some() {
                "stopped"
            } else {
                "missing"
            },
            devices: Vec::new(),
        },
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
    blocking(|| {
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
        let mut device = client.device(index).map_err(failed)?;
        if client.wake(index, &device).map_err(failed)? {
            // OpenRGB rebuilds the device before it can be read again.
            thread::sleep(Duration::from_millis(400));
            device = client.device(index).map_err(failed)?;
        }
        if !change(&mut client, index, &device).map_err(failed)? {
            unable += 1;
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

/// Draws the effects until none is left. They last only while Tabesh runs.
fn animate() {
    let began = Instant::now();
    let mut client = connect();
    loop {
        {
            // Held while drawing, so a stopped effect cannot paint once more.
            let mut engine = engine();
            let seconds = began.elapsed().as_secs_f32();
            let drawn = client.as_mut().is_ok_and(|client| {
                engine.jobs.iter().all(|job| {
                    let count = if job.per_light {
                        job.device.colors.len()
                    } else {
                        1
                    };
                    effects::frame(&job.style, &job.palette, count, seconds, job.brightness)
                        .is_some_and(|colors| {
                            client
                                .draw(job.index, &job.device, job.per_light, &colors)
                                .is_ok()
                        })
                }) && client.count().is_ok()
            });
            if !drawn {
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
            let mut device = client.device(index).map_err(failed)?;
            if client.wake(index, &device).map_err(failed)? {
                thread::sleep(Duration::from_millis(400));
                device = client.device(index).map_err(failed)?;
            }
            let Some(per_light) = client.prepare(index, &device).map_err(failed)? else {
                unable += 1;
                continue;
            };
            engine().jobs.push(Job {
                index,
                device,
                per_light,
                style: style.clone(),
                palette: palette.clone(),
                brightness,
            });
        }
        client.count().map_err(failed)?;
        let mut engine = engine();
        if !engine.running && !engine.jobs.is_empty() {
            engine.running = true;
            thread::spawn(animate);
        }
        Ok(unable)
    })
    .await
}
