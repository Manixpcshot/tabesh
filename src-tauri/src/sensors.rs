//! Samples the PC and the running game once a second, for the overlay and the
//! launcher's system panel.

use crate::fps::{self, Tracer};
use crate::helper;
use crate::rtss;
use crate::state::Shared;
use crate::windows::{self, wide, CpuSampler};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tabesh_core::catalog;
use tabesh_core::frames::Frames;
use tabesh_core::widgets::Metrics;
use windows_sys::Win32::System::Performance::*;

/// Points kept for the panel's graphs.
const HISTORY: usize = 60;
const ERROR_ACCESS_DENIED: u32 = 5;

/// What the launcher shows. Loads are 0..=1, sizes and rates are bytes.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Stats {
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub ram_cached: u64,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub net_down: Option<u64>,
    pub net_up: Option<u64>,
    pub fps: Option<f32>,
    pub fps_low: Option<f32>,
    pub game_ram: Option<u64>,
    /// The game being measured.
    pub game: Option<&'static str>,
    pub session: Option<u64>,
    pub cpu_name: Option<String>,
    pub gpu_name: Option<String>,
    /// Why there is no frame rate: `ok`, `idle` (no game), `blocked`,
    /// `failed`, `silent` (the trace hears nothing) or `none` (not this game).
    pub fps_status: &'static str,
    /// Whether Windows lets Tabesh read frame timings.
    pub fps_allowed: bool,
    pub rtss: bool,
    /// The running game has been in exclusive fullscreen.
    pub exclusive: bool,
    /// CPU, GPU, RAM and FPS over the last minute, oldest first.
    pub history: VecDeque<[Option<f32>; 4]>,
}

#[derive(Debug, Default)]
pub struct Sample {
    pub metrics: Metrics,
    pub stats: Stats,
}

/// The running game to measure: the one in front, or else any.
struct Target {
    id: &'static str,
    pids: Vec<u32>,
    session: u64,
    foreground: bool,
}

fn target(shared: &Shared) -> Option<Target> {
    let front = windows::foreground_pid();
    let games = shared.games();
    let running = |foreground: bool| {
        catalog().into_iter().find_map(|game| {
            let state = games.get(game.id())?;
            let wanted = if foreground {
                state.pids.contains(&front)
            } else {
                !state.pids.is_empty()
            };
            wanted.then(|| Target {
                id: game.id(),
                pids: state.drawing.clone(),
                session: state.since.map_or(0, |since| since.elapsed().as_secs()),
                foreground,
            })
        })
    };
    running(true).or_else(|| running(false))
}

pub fn spawn(shared: Arc<Shared>) {
    thread::spawn(move || {
        let mut cpu = CpuSampler::default();
        let counters = Counters::new();
        let (gpu_name, vram_total) = windows::graphics_adapter();
        let cpu_name = windows::cpu_name();
        // Learn up front whether tracing is allowed, to say so in settings.
        let fps_allowed = !matches!(Tracer::start(fps::SESSION), Err(ERROR_ACCESS_DENIED));
        let mut tracer: Option<Tracer> = None;
        let mut history = VecDeque::with_capacity(HISTORY);
        let mut exclusive = false;
        // Seconds a game has run without a frame rate, and the events then.
        let mut quiet = (0u32, 0u64);

        loop {
            let target = target(&shared);
            let pids = target.as_ref().map_or(&[][..], |t| &t.pids);
            fps::watch(pids);
            let helped = helper::sync(pids);
            if tracer.as_ref().is_some_and(Tracer::ended) {
                tracer = None;
            }
            match &target {
                Some(_) if fps_allowed && tracer.is_none() => {
                    tracer = Tracer::start(fps::SESSION).ok()
                }
                None => tracer = None,
                _ => {}
            }

            let mut metrics = windows::metrics();
            metrics.cpu = cpu.sample();
            metrics.vram_total = vram_total;
            if let Some(counters) = &counters {
                counters.read(&mut metrics);
            }
            // RTSS's figure needs no permission; prefer it when it has one.
            metrics.frames = pids
                .iter()
                .filter_map(|&pid| {
                    let traced = fps::stats(pid).or_else(|| helper::frames(pid));
                    match rtss::fps(pid) {
                        Some(fps) => Some(Frames {
                            fps,
                            low: traced.map_or(fps, |t| t.low.min(fps)),
                        }),
                        None => traced,
                    }
                })
                .max_by(|a, b| a.fps.total_cmp(&b.fps));
            metrics.game_ram = pids.iter().filter_map(|&p| windows::working_set(p)).max();

            exclusive = match &target {
                Some(t) => exclusive || (t.foreground && windows::exclusive_fullscreen()),
                None => false,
            };

            if history.len() == HISTORY {
                history.pop_front();
            }
            history.push_back([
                metrics.cpu,
                metrics.gpu,
                (metrics.ram_total > 0)
                    .then_some(metrics.ram_used as f32 / metrics.ram_total as f32),
                metrics.frames.map(|f| f.fps),
            ]);

            quiet = match (&target, metrics.frames) {
                (Some(_), None) if quiet.0 > 0 => (quiet.0.saturating_add(1), quiet.1),
                (Some(_), None) => (1, fps::events()),
                _ => (0, 0),
            };
            let fps_status = if metrics.frames.is_some() {
                "ok"
            } else if target.is_none() {
                "idle"
            } else if !fps_allowed && !helped && !rtss::available() {
                "blocked"
            } else if quiet.0 < 8 {
                // A game takes a moment to draw.
                "ok"
            } else if helped {
                "none"
            } else if tracer.is_none() {
                "failed"
            } else if fps::events() == quiet.1 {
                "silent"
            } else {
                "none"
            };

            let stats = Stats {
                fps_status,
                cpu: metrics.cpu,
                gpu: metrics.gpu,
                ram_used: metrics.ram_used,
                ram_total: metrics.ram_total,
                ram_cached: metrics.ram_cached,
                vram_used: metrics.vram_used,
                vram_total,
                net_down: metrics.network.map(|n| n.0),
                net_up: metrics.network.map(|n| n.1),
                fps: metrics.frames.map(|f| f.fps),
                fps_low: metrics.frames.map(|f| f.low),
                game_ram: metrics.game_ram,
                game: target.as_ref().map(|t| t.id),
                session: target.as_ref().map(|t| t.session),
                cpu_name: cpu_name.clone(),
                gpu_name: gpu_name.clone(),
                fps_allowed: fps_allowed || helped,
                rtss: rtss::available(),
                exclusive,
                history: history.clone(),
            };
            shared.set_sample(Sample { metrics, stats });
            thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Windows performance counters for what has no simpler API. Counter names are
/// given in English, which works on every display language.
struct Counters {
    query: PDH_HQUERY,
    gpu: PDH_HCOUNTER,
    vram: PDH_HCOUNTER,
    received: PDH_HCOUNTER,
    sent: PDH_HCOUNTER,
}

impl Counters {
    fn new() -> Option<Self> {
        let mut query = null_mut();
        // SAFETY: valid out-pointer.
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let path = wide(path);
            let mut counter = null_mut();
            // SAFETY: a live query and a NUL-terminated path. A counter the PC
            // lacks stays null and reads as nothing.
            unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
            counter
        };
        let counters = Self {
            query,
            gpu: add(r"\GPU Engine(*)\Utilization Percentage"),
            vram: add(r"\GPU Adapter Memory(*)\Dedicated Usage"),
            received: add(r"\Network Interface(*)\Bytes Received/sec"),
            sent: add(r"\Network Interface(*)\Bytes Sent/sec"),
        };
        // Rates need an earlier sample to compare with.
        // SAFETY: a live query.
        unsafe { PdhCollectQueryData(query) };
        Some(counters)
    }

    fn read(&self, metrics: &mut Metrics) {
        // SAFETY: a live query, open for the life of the process.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        // Like Task Manager: add up each engine over all processes and report
        // the busiest engine. Names are `pid_1_luid_…_phys_0_eng_0_engtype_3D`.
        let engines = values(self.gpu);
        if !engines.is_empty() {
            let mut load: HashMap<&str, f64> = HashMap::new();
            for (name, value) in &engines {
                let engine = name.find("luid_").map_or(name.as_str(), |at| &name[at..]);
                *load.entry(engine).or_default() += value;
            }
            let busiest = load.values().copied().fold(0.0, f64::max);
            metrics.gpu = Some((busiest / 100.0).min(1.0) as f32);
        }
        // One entry per adapter; the busiest is the one games run on.
        metrics.vram_used = values(self.vram)
            .iter()
            .map(|(_, bytes)| *bytes as u64)
            .max();
        let total = |counter| {
            let adapters = values(counter);
            (!adapters.is_empty()).then(|| adapters.iter().map(|(_, v)| v).sum::<f64>() as u64)
        };
        metrics.network = total(self.received).zip(total(self.sent));
    }
}

/// Every instance of a wildcard counter with its value.
fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut bytes, mut count) = (0u32, 0u32);
    // SAFETY: a null buffer asks for the size.
    unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut())
    };
    if bytes == 0 {
        return Vec::new();
    }
    // u64s keep the items aligned.
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
    let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    // SAFETY: the buffer has the size just asked for.
    if unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items)
    } != 0
    {
        return Vec::new();
    }
    (0..count as usize)
        .filter_map(|index| {
            // SAFETY: PDH wrote `count` items, with names inside the buffer.
            unsafe {
                let item = &*items.add(index);
                // 0 and 1 are "valid data" and "new data".
                if item.FmtValue.CStatus > 1 {
                    return None;
                }
                let mut length = 0;
                while *item.szName.add(length) != 0 {
                    length += 1;
                }
                let name = std::slice::from_raw_parts(item.szName, length);
                Some((
                    String::from_utf16_lossy(name),
                    item.FmtValue.Anonymous.doubleValue,
                ))
            }
        })
        .collect()
}
