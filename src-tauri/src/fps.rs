//! Frame timing from Event Tracing for Windows: the graphics stack reports every
//! presented frame, so nothing has to be injected into the game. Starting a
//! trace needs an administrator or a member of "Performance Log Users".

use crate::windows::wide;
use std::collections::{HashMap, VecDeque};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tabesh_core::frames::{frame_stats, main_chain, present_call, Frames, PRESENT_TEST};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Diagnostics::Etw::*;

pub const SESSION: &str = "Tabesh frame timing";
/// The elevated helper's own, so that neither copy ends the other's trace.
pub const HELPER_SESSION: &str = "Tabesh frame timing (helper)";
/// Every present seen, from any process: tells a silent trace from one that
/// merely does not hear the game.
static EVENTS: AtomicU64 = AtomicU64::new(0);

/// Direct3D 10, 11 and 12 presents.
const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
/// The kernel sees every present, including Vulkan and OpenGL ones.
const DXG_KERNEL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const KERNEL_PRESENT_KEYWORD: u64 = 0x0800_0000;
/// How much history the "1% low" looks at, in 100 ns units.
const WINDOW: i64 = 100_000_000;

#[derive(Default)]
struct Process {
    /// Direct3D presents, per swapchain.
    runtime: HashMap<u64, VecDeque<i64>>,
    kernel: VecDeque<i64>,
    seen: Option<Instant>,
}

/// Only the watched processes have an entry.
static PROCESSES: LazyLock<Mutex<HashMap<u32, Process>>> = LazyLock::new(Mutex::default);

fn processes() -> MutexGuard<'static, HashMap<u32, Process>> {
    PROCESSES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Frames being kept for a benchmark: the process, and its presents by
/// swapchain.
struct Recording {
    pid: u32,
    chains: HashMap<u64, Vec<i64>>,
    count: usize,
}

static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);
/// The kernel's presents, among the swapchains.
const KERNEL_CHAIN: u64 = u64::MAX;
/// About an hour at 300 FPS.
const MOST: usize = 1_000_000;

fn recording_now() -> MutexGuard<'static, Option<Recording>> {
    RECORDING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn record(pid: u32) {
    *recording_now() = Some(Recording {
        pid,
        chains: HashMap::new(),
        count: 0,
    });
}

/// The process being recorded.
pub fn recording() -> Option<u32> {
    recording_now().as_ref().map(|r| r.pid)
}

/// Ends the recording and hands over the presents of the game's main picture.
pub fn finish() -> Option<Vec<i64>> {
    let mut chains = recording_now().take()?.chains;
    let kernel = chains.remove(&KERNEL_CHAIN);
    chains
        .into_values()
        .max_by_key(Vec::len)
        .filter(|presents| presents.len() > 1)
        .or(kernel)
}

/// Chooses whose frames are counted.
pub fn watch(pids: &[u32]) {
    let mut processes = processes();
    processes.retain(|pid, _| pids.contains(pid));
    for &pid in pids {
        processes.entry(pid).or_default();
    }
}

pub fn stats(pid: u32) -> Option<Frames> {
    let mut processes = processes();
    let process = processes.get_mut(&pid)?;
    // A game that stopped presenting has no frame rate, not its last one.
    if process.seen?.elapsed() > Duration::from_secs(3) {
        return None;
    }
    let chain = main_chain(&process.runtime)
        .filter(|chain| process.runtime.get(chain).is_some_and(|p| p.len() > 1));
    let presents = match chain {
        Some(chain) => process.runtime.get_mut(&chain)?,
        None => &mut process.kernel,
    };
    frame_stats(presents.make_contiguous())
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: ETW passes a valid record for the duration of the callback.
    let header = unsafe { &(*record).EventHeader };
    let kernel = match (header.ProviderId.data1, header.EventDescriptor.Id) {
        // Present and PresentMultiplaneOverlay.
        (p, 42 | 55) if p == DXGI.data1 => false,
        (p, 1) if p == D3D9.data1 => false,
        (p, 184) if p == DXG_KERNEL.data1 => true,
        _ => return,
    };
    EVENTS.fetch_add(1, Ordering::Relaxed);
    let mut processes = processes();
    let Some(process) = processes.get_mut(&header.ProcessId) else {
        return;
    };
    let now = header.TimeStamp;
    let mut key = KERNEL_CHAIN;
    let presents = if kernel {
        &mut process.kernel
    } else {
        // SAFETY: the record's data is that long for the callback's duration.
        let data = unsafe {
            let record = &*record;
            if record.UserData.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(
                    record.UserData.cast::<u8>(),
                    record.UserDataLength.into(),
                )
            }
        };
        let small = u32::from(header.Flags) & EVENT_HEADER_FLAG_32_BIT_HEADER != 0;
        let (chain, flags) = present_call(data, small).unwrap_or_default();
        if header.ProviderId.data1 == DXGI.data1 && flags & PRESENT_TEST != 0 {
            return;
        }
        // Swapchains the game has dropped.
        process
            .runtime
            .retain(|_, presents| presents.back().is_some_and(|&last| now - last <= WINDOW));
        key = chain;
        process.runtime.entry(chain).or_default()
    };
    presents.push_back(now);
    while presents.front().is_some_and(|&first| now - first > WINDOW) {
        presents.pop_front();
    }
    process.seen = Some(Instant::now());
    if let Some(recording) = recording_now().as_mut() {
        if recording.pid == header.ProcessId && recording.count < MOST {
            recording.chains.entry(key).or_default().push(now);
            recording.count += 1;
        }
    }
}

/// `EVENT_TRACE_PROPERTIES` followed by room for the session name.
fn properties() -> Vec<u64> {
    let bytes = size_of::<EVENT_TRACE_PROPERTIES>() + 512;
    let mut buffer = vec![0u64; bytes.div_ceil(8)];
    // SAFETY: the buffer is large enough and aligned; zero is a valid value.
    let properties = unsafe { &mut *buffer.as_mut_ptr().cast::<EVENT_TRACE_PROPERTIES>() };
    properties.Wnode.BufferSize = (buffer.len() * 8) as u32;
    properties.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    properties.Wnode.ClientContext = 1;
    properties.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    properties.FlushTimer = 1;
    properties.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    buffer
}

pub fn events() -> u64 {
    EVENTS.load(Ordering::Relaxed)
}

/// Ends a session, also one left behind by a crash. Sessions outlive their
/// process, so this must run on exit.
pub fn stop_session(session: &str) {
    let name = wide(session);
    let mut buffer = properties();
    // SAFETY: a NUL-terminated name and a properties buffer of the stated size.
    unsafe {
        ControlTraceW(
            CONTROLTRACE_HANDLE { Value: 0 },
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            EVENT_TRACE_CONTROL_STOP,
        )
    };
}

/// A running trace; dropping it ends it.
pub struct Tracer {
    session: &'static str,
    consumer: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
}

impl Tracer {
    /// Fails with the Windows error code, 5 meaning "not allowed".
    pub fn start(session_name: &'static str) -> Result<Self, u32> {
        stop_session(session_name);
        let mut name = wide(session_name);
        let mut buffer = properties();
        let mut session = CONTROLTRACE_HANDLE { Value: 0 };
        // SAFETY: valid out-pointer, name and properties buffer.
        let status =
            unsafe { StartTraceW(&mut session, name.as_ptr(), buffer.as_mut_ptr().cast()) };
        if status != 0 {
            return Err(status);
        }
        for (provider, keyword) in [(DXGI, 0), (D3D9, 0), (DXG_KERNEL, KERNEL_PRESENT_KEYWORD)] {
            // SAFETY: a live session and a GUID that outlives the call.
            unsafe {
                EnableTraceEx2(
                    session,
                    &provider,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    5, // verbose
                    keyword,
                    0,
                    0,
                    null(),
                )
            };
        }
        // SAFETY: zero is a valid EVENT_TRACE_LOGFILEW; the name outlives OpenTraceW.
        let consumer = unsafe {
            let mut log: EVENT_TRACE_LOGFILEW = zeroed();
            log.LoggerName = name.as_mut_ptr();
            log.Anonymous1.ProcessTraceMode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            OpenTraceW(&mut log)
        };
        if consumer.Value == u64::MAX {
            stop_session(session_name);
            return Err(1);
        }
        let handle = consumer.Value;
        // Delivers events to the callback until the session stops.
        let thread = thread::spawn(move || {
            let handle = PROCESSTRACE_HANDLE { Value: handle };
            // SAFETY: one open trace handle, closed only after this returns.
            unsafe { ProcessTrace(&handle, 1, null_mut(), null_mut()) };
        });
        Ok(Self {
            session: session_name,
            consumer,
            thread: Some(thread),
        })
    }
}

impl Tracer {
    /// Whether the trace stopped on its own, or something else stopped it.
    pub fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Tracer {
    fn drop(&mut self) {
        // A trace that already ended must not take down a newer one.
        if !self.ended() {
            stop_session(self.session);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // SAFETY: the consumer thread has finished with the handle.
        unsafe { CloseTrace(self.consumer) };
    }
}
