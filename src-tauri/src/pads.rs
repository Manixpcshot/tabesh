//! The Controllers page: which game controllers are connected, whether a Sony
//! one answers like a real one, and a virtual controller that stands in for
//! one that games do not know. The virtual one is made by ViGEmBus
//! (<https://github.com/nefarius/ViGEmBus>, BSD-3), a driver that Windows'
//! package manager installs when the user asks; Tabesh ships none of it.
//!
//! The virtual controller lasts only as long as Tabesh holds it open. The real
//! one stays visible to games too.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::mem;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use tabesh_core::pads::{self, Input, Mapping, Output, Raw, XboxReport};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Parent, CM_Locate_DevNodeW,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetPreparsedData, HidD_GetProductString, HidD_SetFeature, HidP_GetCaps, HIDD_ATTRIBUTES,
    HIDP_CAPS, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    SYSTEMTIME,
};
use windows_sys::Win32::Media::Multimedia::{
    joyGetDevCapsW, joyGetNumDevs, joyGetPosEx, JOYCAPSW, JOYINFOEX,
};
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTime;
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::System::IO::{
    CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows_sys::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, XInputGetState, XInputSetState, BATTERY_DEVTYPE_GAMEPAD,
    XINPUT_BATTERY_INFORMATION, XINPUT_STATE, XINPUT_VIBRATION,
};

/// ViGEmBus' device interface.
const BUS: GUID = GUID::from_u128(0x96E42B22_F5E9_42F8_B043_ED0F932F014F);
const PLUGIN: u32 = 0x2AA004;
const CHECK_VERSION: u32 = 0x2AA00C;
const WAIT_READY: u32 = 0x2AA010;
const SUBMIT_XBOX: u32 = 0x2AA808;
const SUBMIT_DS4: u32 = 0x2AA80C;
const GET_USER_INDEX: u32 = 0x2AE81C;
const ERROR_IO_PENDING: u32 = 997;

/// The HID functions answer with a byte or a `bool`.
fn yes(answer: impl Into<u8>) -> bool {
    answer.into() != 0
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// A device that is open; closed when dropped.
struct Device {
    handle: HANDLE,
    event: HANDLE,
}

// Handles may be used from any thread; each `Device` has one owner.
unsafe impl Send for Device {}

impl Device {
    fn open(path: &str, access: u32) -> Option<Device> {
        let path = wide(path);
        // SAFETY: the path ends in a zero and outlives the call.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: an unnamed event that resets itself.
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        Some(Device { handle, event })
    }

    fn overlapped(&self) -> OVERLAPPED {
        // SAFETY: all zeros is an OVERLAPPED that has not started.
        let mut overlapped: OVERLAPPED = unsafe { mem::zeroed() };
        overlapped.hEvent = self.event;
        overlapped
    }

    /// Sends a control code and waits. `output` may be the input.
    fn control(&self, code: u32, data: &mut [u8], output: bool) -> bool {
        let mut overlapped = self.overlapped();
        let mut done = 0;
        let out = if output {
            data.as_mut_ptr()
        } else {
            null_mut()
        };
        // SAFETY: the buffer and `overlapped` outlive the wait below.
        unsafe {
            let started = DeviceIoControl(
                self.handle,
                code,
                data.as_ptr().cast(),
                data.len() as u32,
                out.cast(),
                if output { data.len() as u32 } else { 0 },
                &mut done,
                &mut overlapped,
            );
            if started == 0 && GetLastError() != ERROR_IO_PENDING {
                return false;
            }
            GetOverlappedResult(self.handle, &overlapped, &mut done, 1) != 0
        }
    }

    fn write(&self, data: &[u8]) -> bool {
        let mut overlapped = self.overlapped();
        let mut done = 0;
        // SAFETY: the buffer and `overlapped` outlive the request, which is
        // finished or cancelled and reaped before returning.
        unsafe {
            let started = WriteFile(
                self.handle,
                data.as_ptr(),
                data.len() as u32,
                null_mut(),
                &mut overlapped,
            );
            if started == 0 && GetLastError() != ERROR_IO_PENDING {
                return false;
            }
            if GetOverlappedResultEx(self.handle, &overlapped, &mut done, 1000, 0) != 0 {
                return true;
            }
            CancelIoEx(self.handle, &overlapped);
            GetOverlappedResult(self.handle, &overlapped, &mut done, 1) != 0
        }
    }

    /// The next input report, if one comes in time.
    fn read(&self, buffer: &mut [u8], wait: Duration) -> Result<bool, ()> {
        let mut overlapped = self.overlapped();
        let mut done = 0;
        // SAFETY: the buffer and `overlapped` outlive the request, which is
        // finished or cancelled and reaped before returning.
        unsafe {
            let started = ReadFile(
                self.handle,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                null_mut(),
                &mut overlapped,
            );
            if started == 0 && GetLastError() != ERROR_IO_PENDING {
                return Err(());
            }
            let wait = wait.as_millis() as u32;
            if GetOverlappedResultEx(self.handle, &overlapped, &mut done, wait, 0) != 0 {
                return Ok(true);
            }
            CancelIoEx(self.handle, &overlapped);
            // It may have arrived while being cancelled.
            Ok(GetOverlappedResult(self.handle, &overlapped, &mut done, 1) != 0)
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: both were opened by `open` and are closed only here.
        unsafe {
            CloseHandle(self.event);
            CloseHandle(self.handle);
        }
    }
}

/// The present device interfaces of a class.
fn interfaces(class: &GUID) -> Vec<String> {
    let mut length = 0;
    // SAFETY: the list is read into a buffer of the length just asked for.
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut length, class, null(), 0) != 0 {
            return Vec::new();
        }
        let mut list = vec![0u16; length as usize];
        if CM_Get_Device_Interface_ListW(class, null(), list.as_mut_ptr(), length, 0) != 0 {
            return Vec::new();
        }
        list.split(|&c| c == 0)
            .filter(|part| !part.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

/// Whether a device hangs off a software bus, as virtual controllers do.
fn is_virtual(path: &str) -> bool {
    let Some(id) = pads::instance_id(path) else {
        return false;
    };
    let id = wide(&id);
    let mut node = 0;
    // SAFETY: the id ends in a zero; the buffer is as long as it says.
    unsafe {
        if CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != 0 {
            return false;
        }
        for _ in 0..6 {
            let mut parent = 0;
            if CM_Get_Parent(&mut parent, node, 0) != 0 {
                break;
            }
            node = parent;
            let mut name = [0u16; 256];
            if CM_Get_Device_IDW(node, name.as_mut_ptr(), name.len() as u32, 0) != 0 {
                break;
            }
            if from_wide(&name)
                .to_ascii_uppercase()
                .starts_with("ROOT\\SYSTEM")
            {
                return true;
            }
        }
    }
    false
}

/// A game controller as HID lists it.
#[derive(Clone)]
struct Hid {
    path: String,
    vid: u16,
    pid: u16,
    product: String,
    input_length: usize,
    output_length: usize,
    feature_length: usize,
    bluetooth: bool,
    /// Also an XInput controller, so it is listed through XInput.
    xinput: bool,
    virtual_pad: bool,
}

fn describe(path: String) -> Option<Hid> {
    // No access is needed to ask what a device is.
    let device = Device::open(&path, 0)?;
    // SAFETY: the handle is open; the structures are filled by Windows.
    unsafe {
        let mut attributes: HIDD_ATTRIBUTES = mem::zeroed();
        attributes.Size = mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        if !yes(HidD_GetAttributes(device.handle, &mut attributes)) {
            return None;
        }
        let mut data: PHIDP_PREPARSED_DATA = 0;
        if !yes(HidD_GetPreparsedData(device.handle, &mut data)) {
            return None;
        }
        let mut caps: HIDP_CAPS = mem::zeroed();
        let status = HidP_GetCaps(data, &mut caps);
        HidD_FreePreparsedData(data);
        // Joysticks, gamepads and controllers with many axes.
        if status != HIDP_STATUS_SUCCESS || caps.UsagePage != 1 || !matches!(caps.Usage, 4 | 5 | 8)
        {
            return None;
        }
        let mut product = [0u16; 127];
        HidD_GetProductString(
            device.handle,
            product.as_mut_ptr().cast(),
            mem::size_of_val(&product) as u32,
        );
        let lower = path.to_ascii_lowercase();
        Some(Hid {
            vid: attributes.VendorID,
            pid: attributes.ProductID,
            product: from_wide(&product).trim().to_string(),
            input_length: usize::from(caps.InputReportByteLength),
            output_length: usize::from(caps.OutputReportByteLength),
            feature_length: usize::from(caps.FeatureReportByteLength),
            bluetooth: lower.contains("00001124-0000-1000-8000-00805f9b34fb")
                || lower.contains("00001812-0000-1000-8000-00805f9b34fb"),
            xinput: lower.contains("&ig_"),
            virtual_pad: is_virtual(&path),
            path,
        })
    }
}

fn hid_controllers() -> Vec<Hid> {
    let mut class = GUID::from_u128(0);
    // SAFETY: fills the GUID.
    unsafe { HidD_GetHidGuid(&mut class) };
    interfaces(&class)
        .into_iter()
        .filter_map(describe)
        .collect()
}

fn feature(device: &Device, length: usize, id: u8) -> Option<Vec<u8>> {
    let mut report = vec![0u8; length.max(64)];
    report[0] = id;
    // SAFETY: the buffer is as long as it says.
    let done = yes(unsafe {
        HidD_GetFeature(device.handle, report.as_mut_ptr().cast(), length as u32)
    });
    done.then_some(report)
}

/// Asks a Sony controller on USB what only a real one fully answers. Nothing
/// is written to it.
fn ask(hid: &Hid) -> Option<pads::Answers> {
    let device = Device::open(&hid.path, GENERIC_READ | GENERIC_WRITE)?;
    let length = hid.feature_length;
    let dualsense = pads::is_dualsense(hid.vid, hid.pid);
    let firmware = feature(&device, length, if dualsense { 0x20 } else { 0xA3 });
    // A copy that does not know the first question is asked nothing more.
    let deep = firmware.is_some()
        && if dualsense {
            // "Tell me about the left stick module", then the answer.
            let mut query = vec![0u8; length.max(3)];
            query[..3].copy_from_slice(&[0x80, 12, 2]);
            // SAFETY: the buffer is as long as it says.
            let sent = yes(unsafe {
                HidD_SetFeature(device.handle, query.as_ptr().cast(), length as u32)
            });
            thread::sleep(Duration::from_millis(100));
            sent && feature(&device, length, 0x81)
                .is_some_and(|r| r[1] == 12 && matches!(r[2], 2 | 4) && r[3] == 2)
        } else {
            feature(&device, length, 0x81).is_some()
        };
    Some(pads::Answers { firmware, deep })
}

#[derive(Clone, Serialize)]
pub struct VerdictView {
    level: &'static str,
    reason: &'static str,
    built: Option<String>,
}

fn year() -> u32 {
    // SAFETY: fills the structure.
    let now = unsafe {
        let mut now: SYSTEMTIME = mem::zeroed();
        GetSystemTime(&mut now);
        now
    };
    u32::from(now.wYear)
}

/// Judged once for as long as it stays plugged in.
static VERDICTS: Mutex<Option<HashMap<String, VerdictView>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn verdict(hid: &Hid) -> VerdictView {
    let mut verdicts = lock(&VERDICTS);
    let verdicts = verdicts.get_or_insert_with(HashMap::new);
    if let Some(known) = verdicts.get(&hid.path) {
        return known.clone();
    }
    let sony = pads::is_dualsense(hid.vid, hid.pid) || pads::is_dualshock4(hid.vid, hid.pid);
    let answers = (sony && !hid.bluetooth).then(|| ask(hid)).flatten();
    let judged = pads::judge(
        hid.vid,
        hid.pid,
        &hid.product,
        hid.bluetooth,
        answers.as_ref(),
        year(),
    );
    let view = VerdictView {
        level: judged.level,
        reason: judged.reason,
        built: judged.built,
    };
    // One that another program was holding is asked again next time.
    if view.reason != "busy" {
        verdicts.insert(hid.path.clone(), view.clone());
    }
    view
}

/// What the old joystick interface knows about its `id`th controller.
fn joystick(id: u32) -> Option<(JOYCAPSW, Raw)> {
    // SAFETY: the structures are sized as declared and filled by Windows.
    unsafe {
        let mut position: JOYINFOEX = mem::zeroed();
        position.dwSize = mem::size_of::<JOYINFOEX>() as u32;
        // Every axis, the D-pad and the buttons.
        position.dwFlags = 0xFF;
        if joyGetPosEx(id, &mut position) != 0 {
            return None;
        }
        let mut caps: JOYCAPSW = mem::zeroed();
        if joyGetDevCapsW(id as usize, &mut caps, mem::size_of::<JOYCAPSW>() as u32) != 0 {
            return None;
        }
        let part = |value: u32, low: u32, high: u32| {
            if high <= low {
                return 0.0;
            }
            (value.saturating_sub(low) as f32 / (high - low) as f32 * 2.0 - 1.0).clamp(-1.0, 1.0)
        };
        let axes = [
            part(position.dwXpos, caps.wXmin, caps.wXmax),
            part(position.dwYpos, caps.wYmin, caps.wYmax),
            part(position.dwZpos, caps.wZmin, caps.wZmax),
            part(position.dwRpos, caps.wRmin, caps.wRmax),
            part(position.dwUpos, caps.wUmin, caps.wUmax),
            part(position.dwVpos, caps.wVmin, caps.wVmax),
        ];
        let raw = Raw {
            axes,
            buttons: position.dwButtons,
            pov: (position.dwPOV < 36_000).then_some(position.dwPOV),
        };
        Some((caps, raw))
    }
}

/// The joystick number of each HID controller that is not XInput's, matched by
/// vendor and product in the order both list them.
fn joystick_ids(hids: &[Hid]) -> HashMap<String, u32> {
    // SAFETY: takes no arguments.
    let count = unsafe { joyGetNumDevs() }.min(16);
    let mut free: Vec<(u32, u16, u16)> = (0..count)
        .filter_map(|id| joystick(id).map(|(caps, _)| (id, caps.wMid, caps.wPid)))
        .collect();
    let mut ids = HashMap::new();
    for hid in hids.iter().filter(|h| !h.xinput && !h.virtual_pad) {
        if let Some(at) = free
            .iter()
            .position(|&(_, vid, pid)| (vid, pid) == (hid.vid, hid.pid))
        {
            ids.insert(hid.path.clone(), free.remove(at).0);
        }
    }
    ids
}

fn xinput(slot: u32) -> Option<XboxReport> {
    // SAFETY: fills the structure.
    let state = unsafe {
        let mut state: XINPUT_STATE = mem::zeroed();
        if XInputGetState(slot, &mut state) != 0 {
            return None;
        }
        state
    };
    let pad = state.Gamepad;
    Some(XboxReport {
        buttons: pad.wButtons,
        triggers: [pad.bLeftTrigger, pad.bRightTrigger],
        sticks: [pad.sThumbLX, pad.sThumbLY, pad.sThumbRX, pad.sThumbRY],
    })
}

/// Percent left of a wireless XInput controller, and whether it is wireless.
fn xinput_battery(slot: u32) -> (Option<u8>, bool) {
    // SAFETY: fills the structure.
    unsafe {
        let mut battery: XINPUT_BATTERY_INFORMATION = mem::zeroed();
        if XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut battery) != 0 {
            return (None, false);
        }
        // Alkaline or rechargeable; levels are empty, low, medium and full.
        match battery.BatteryType {
            2 | 3 => (
                Some([5, 30, 65, 100][usize::from(battery.BatteryLevel.min(3))]),
                true,
            ),
            _ => (None, false),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Xbox,
    Ds4,
}

/// Where a virtual controller's input comes from.
enum Source {
    Sony {
        device: Device,
        dualsense: bool,
        bluetooth: bool,
        report: Vec<u8>,
    },
    Joystick {
        id: u32,
        mapping: Mapping,
    },
    XInput(u32),
}

impl Source {
    /// The current input; `None` when nothing new came, `Err` when the
    /// controller is gone.
    fn next(&mut self, wait: Duration) -> Result<Option<Input>, ()> {
        match self {
            Source::Sony {
                device,
                dualsense,
                bluetooth,
                report,
            } => {
                if !device.read(report, wait)? {
                    return Ok(None);
                }
                Ok(pads::parse_sony(*dualsense, report, *bluetooth))
            }
            Source::Joystick { id, mapping } => {
                let (_, raw) = joystick(*id).ok_or(())?;
                Ok(Some(mapping.apply(&raw)))
            }
            Source::XInput(slot) => {
                let report = xinput(*slot).ok_or(())?;
                Ok(Some(Input::from_xbox(&report)))
            }
        }
    }

    fn sony(hid: &Hid) -> Option<Source> {
        Some(Source::Sony {
            device: Device::open(&hid.path, GENERIC_READ | GENERIC_WRITE)?,
            dualsense: pads::is_dualsense(hid.vid, hid.pid),
            bluetooth: hid.bluetooth,
            report: vec![0; hid.input_length.max(64)],
        })
    }
}

/// A virtual controller, unplugged when dropped.
struct Virtual {
    bus: Device,
    serial: u32,
    target: Target,
}

fn words<const N: usize>(values: [u32; N]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl Virtual {
    fn plug(target: Target) -> Result<Virtual, String> {
        let bus = interfaces(&BUS)
            .iter()
            .find_map(|path| Device::open(path, GENERIC_READ | GENERIC_WRITE))
            .ok_or("pads_driver")?;
        // The interface version every ViGEmBus 1.x speaks.
        if !bus.control(CHECK_VERSION, &mut words([8, 1]), false) {
            return Err("pads_driver".into());
        }
        let (kind, vid, pid): (u32, u16, u16) = match target {
            Target::Xbox => (0, pads::MICROSOFT, 0x028E),
            Target::Ds4 => (2, pads::SONY, 0x05C4),
        };
        // The first serial number that no other program has taken.
        let serial = (1..=16)
            .find(|&serial| {
                let ids = u32::from(vid) | u32::from(pid) << 16;
                bus.control(PLUGIN, &mut words([16, serial, kind, ids]), false)
            })
            .ok_or("pads_plug")?;
        // Missing in old drivers, where the controller is ready at once.
        bus.control(WAIT_READY, &mut words([8, serial]), false);
        Ok(Virtual {
            bus,
            serial,
            target,
        })
    }

    /// Which XInput slot Windows gave a virtual Xbox controller.
    fn slot(&self) -> Option<u32> {
        if self.target != Target::Xbox {
            return None;
        }
        let mut data = words([12, self.serial, 0]);
        // It can take a moment for Windows to give one.
        for _ in 0..20 {
            if self.bus.control(GET_USER_INDEX, &mut data, true) {
                return data[8..].try_into().ok().map(u32::from_le_bytes);
            }
            thread::sleep(Duration::from_millis(50));
        }
        None
    }

    fn send(&self, input: &Input) -> bool {
        let (code, mut data) = match self.target {
            Target::Xbox => {
                let report = input.xbox();
                // Size, serial, then XUSB_REPORT: 20 bytes.
                let mut data = words([20, self.serial]);
                data.extend(report.buttons.to_le_bytes());
                data.extend(report.triggers);
                data.extend(report.sticks.iter().flat_map(|s| s.to_le_bytes()));
                (SUBMIT_XBOX, data)
            }
            Target::Ds4 => {
                let report = input.ds4();
                // Size, serial, then DS4_REPORT and padding: 20 bytes.
                let mut data = words([20, self.serial]);
                data.extend(report.sticks);
                data.extend(report.buttons.to_le_bytes());
                data.push(report.special);
                data.extend(report.triggers);
                data.resize(20, 0);
                (SUBMIT_DS4, data)
            }
        };
        // The size field is the C structure's, which pads the DS4 one to 20.
        self.bus.control(code, &mut data, false)
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        const UNPLUG: u32 = 0x2AA008;
        self.bus
            .control(UNPLUG, &mut words([8, self.serial]), false);
    }
}

struct Emulation {
    source: String,
    target: Target,
    stop: Arc<AtomicBool>,
    thread: thread::JoinHandle<()>,
    slot: Option<u32>,
}

static EMULATIONS: Mutex<Vec<Emulation>> = Mutex::new(Vec::new());

fn halt(source: &str) {
    let found = {
        let mut running = lock(&EMULATIONS);
        running
            .iter()
            .position(|e| e.source == source)
            .map(|at| running.remove(at))
    };
    if let Some(emulation) = found {
        emulation.stop.store(true, Ordering::Relaxed);
        let _ = emulation.thread.join();
    }
}

fn run(mut source: Source, pad: Virtual, deadzone: u8, stop: &AtomicBool) {
    // SAFETY: paired with `timeEndPeriod` below; lets the sleep be short.
    unsafe { timeBeginPeriod(1) };
    let mut last = None;
    while !stop.load(Ordering::Relaxed) {
        match source.next(Duration::from_millis(100)) {
            Ok(Some(input)) => {
                let input = pads::deadzone(input, deadzone);
                let state = (input.ds4(), input.xbox());
                if last != Some(state) {
                    if !pad.send(&input) {
                        break;
                    }
                    last = Some(state);
                }
            }
            Ok(None) => {}
            Err(()) => break,
        }
        // Sony's own reports set the pace; the others have to be polled.
        if !matches!(source, Source::Sony { .. }) {
            thread::sleep(Duration::from_millis(4));
        }
    }
    // SAFETY: see above.
    unsafe { timeEndPeriod(1) };
}

#[derive(Serialize)]
pub struct PadView {
    id: String,
    name: String,
    maker: Option<&'static str>,
    /// `dualsense`, `dualshock4`, `xbox` or `generic`.
    kind: &'static str,
    vid: Option<u16>,
    pid: Option<u16>,
    /// `usb`, `bluetooth`, `wireless` or `unknown`.
    connection: &'static str,
    verdict: VerdictView,
    battery: Option<u8>,
    /// The virtual controllers it can be turned into.
    targets: &'static [Target],
    emulating: Option<Target>,
    /// Its buttons are numbers that have to be told apart by the user.
    needs_mapping: bool,
}

#[derive(Serialize)]
pub struct View {
    /// ViGEmBus is installed.
    driver: bool,
    pads: Vec<PadView>,
}

fn emulated(id: &str) -> Option<Target> {
    lock(&EMULATIONS)
        .iter()
        .find(|e| e.source == id)
        .map(|e| e.target)
}

fn own_slots() -> Vec<u32> {
    lock(&EMULATIONS).iter().filter_map(|e| e.slot).collect()
}

fn look() -> View {
    lock(&EMULATIONS).retain(|e| !e.thread.is_finished());
    let hids = hid_controllers();
    // Unplugged controllers are judged again when they return.
    if let Some(verdicts) = lock(&VERDICTS).as_mut() {
        verdicts.retain(|path, _| hids.iter().any(|h| h.path == *path));
    }
    let joysticks = joystick_ids(&hids);
    let mut views = Vec::new();
    for hid in hids.iter().filter(|h| !h.xinput && !h.virtual_pad) {
        let dualsense = pads::is_dualsense(hid.vid, hid.pid);
        let dualshock = pads::is_dualshock4(hid.vid, hid.pid);
        let (kind, targets): (_, &[Target]) = if dualsense {
            ("dualsense", &[Target::Xbox, Target::Ds4])
        } else if dualshock {
            ("dualshock4", &[Target::Xbox])
        } else if joysticks.contains_key(&hid.path) {
            ("generic", &[Target::Xbox, Target::Ds4])
        } else {
            ("generic", &[])
        };
        let name = match (dualsense, dualshock, hid.pid) {
            (true, _, 0x0DF2) => "DualSense Edge".into(),
            (true, ..) => "DualSense".into(),
            (_, true, _) => "DualShock 4".into(),
            _ if hid.product.is_empty() => "Game controller".into(),
            _ => hid.product.clone(),
        };
        let battery = (dualsense || dualshock)
            .then(|| Source::sony(hid))
            .flatten()
            .and_then(|mut source| source.next(Duration::from_millis(60)).ok().flatten())
            .and_then(|input| input.battery);
        views.push(PadView {
            id: hid.path.clone(),
            name,
            maker: pads::maker(hid.vid, &hid.product),
            kind,
            vid: Some(hid.vid),
            pid: Some(hid.pid),
            connection: if hid.bluetooth { "bluetooth" } else { "usb" },
            verdict: verdict(hid),
            battery,
            targets,
            emulating: emulated(&hid.path),
            needs_mapping: !dualsense && !dualshock,
        });
    }

    let ours = own_slots();
    let slots: Vec<u32> = (0..4)
        .filter(|slot| !ours.contains(slot) && xinput(*slot).is_some())
        .collect();
    let behind: Vec<&Hid> = hids.iter().filter(|h| h.xinput && !h.virtual_pad).collect();
    for &slot in &slots {
        // Windows does not say which device a slot is; with one of each it
        // can only be that one.
        let hid = (slots.len() == 1 && behind.len() == 1).then(|| behind[0]);
        let (battery, wireless) = xinput_battery(slot);
        let id = format!("xinput:{slot}");
        let verdict = hid.map_or(
            VerdictView {
                level: "unknown",
                reason: "xbox",
                built: None,
            },
            verdict,
        );
        views.push(PadView {
            name: hid
                .map(|h| h.product.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("Xbox / XInput {}", slot + 1)),
            maker: hid.and_then(|h| pads::maker(h.vid, &h.product)),
            kind: "xbox",
            vid: hid.map(|h| h.vid),
            pid: hid.map(|h| h.pid),
            connection: if wireless { "wireless" } else { "unknown" },
            verdict,
            battery,
            targets: &[Target::Ds4],
            emulating: emulated(&id),
            needs_mapping: false,
            id,
        });
    }
    View {
        driver: !interfaces(&BUS).is_empty(),
        pads: views,
    }
}

/// The choice of buttons and axes for a controller that only has numbers.
#[derive(Deserialize)]
pub struct MappingChoice {
    buttons: Vec<Option<u8>>,
    sticks: [AxisChoice; 4],
}

#[derive(Deserialize)]
pub struct AxisChoice {
    axis: u8,
    invert: bool,
}

impl From<MappingChoice> for Mapping {
    fn from(choice: MappingChoice) -> Mapping {
        let mut buttons = [None; pads::MAPPED_BUTTONS];
        for (to, from) in buttons.iter_mut().zip(choice.buttons) {
            *to = from;
        }
        Mapping {
            buttons,
            sticks: choice.sticks.map(|a| pads::Axis {
                axis: a.axis,
                invert: a.invert,
            }),
        }
    }
}

/// The source behind a listed controller's id.
fn source(id: &str, mapping: Option<MappingChoice>) -> Option<Source> {
    if let Some(slot) = id.strip_prefix("xinput:") {
        return slot.parse().ok().map(Source::XInput);
    }
    let hids = hid_controllers();
    let hid = hids.iter().find(|h| h.path == id && !h.virtual_pad)?;
    if pads::is_dualsense(hid.vid, hid.pid) || pads::is_dualshock4(hid.vid, hid.pid) {
        return Source::sony(hid);
    }
    let id = *joystick_ids(&hids).get(&hid.path)?;
    Some(Source::Joystick {
        id,
        mapping: mapping?.into(),
    })
}

#[derive(Serialize)]
pub struct StateView {
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lt: f32,
    rt: f32,
    buttons: u32,
    /// Button numbers held on a controller that needs mapping.
    raw: Option<u32>,
    axes: Option<[f32; 6]>,
}

impl From<Input> for StateView {
    fn from(i: Input) -> StateView {
        StateView {
            lx: i.lx,
            ly: i.ly,
            rx: i.rx,
            ry: i.ry,
            lt: i.lt,
            rt: i.rt,
            buttons: i.buttons,
            raw: None,
            axes: None,
        }
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn pads_view() -> Result<View, String> {
    blocking(|| Ok(look())).await
}

/// What is pressed right now, for the drawing on the page. `None` when the
/// controller has sent nothing new.
#[tauri::command]
pub async fn pads_input(
    id: String,
    mapping: Option<MappingChoice>,
) -> Result<Option<StateView>, String> {
    blocking(move || {
        // Joystick and XInput are asked directly; a HID device is opened.
        let mut source = source(&id, mapping).ok_or("pads_gone")?;
        if let Source::Joystick {
            id: joy,
            ref mapping,
        } = source
        {
            let (_, raw) = joystick(joy).ok_or("pads_gone")?;
            let mut view = StateView::from(mapping.apply(&raw));
            view.raw = Some(raw.buttons);
            view.axes = Some(raw.axes);
            return Ok(Some(view));
        }
        let input = source
            .next(Duration::from_millis(60))
            .map_err(|()| "pads_gone")?;
        Ok(input.map(StateView::from))
    })
    .await
}

#[derive(Serialize)]
pub struct Measurement {
    /// Reports per second, for controllers that send them all the time.
    rate: Option<u32>,
    /// How far each stick rests from the middle, in percent.
    left: f32,
    right: f32,
}

/// Watches a controller nobody is touching for a second.
#[tauri::command]
pub async fn pads_measure(
    id: String,
    mapping: Option<MappingChoice>,
) -> Result<Measurement, String> {
    blocking(move || {
        let mut source = source(&id, mapping).ok_or("pads_gone")?;
        let started = Instant::now();
        let mut reports = 0u32;
        let (mut left, mut right) = (0f32, 0f32);
        while started.elapsed() < Duration::from_secs(1) {
            if let Some(input) = source
                .next(Duration::from_millis(100))
                .map_err(|()| "pads_gone")?
            {
                reports += 1;
                left = left.max(input.lx.hypot(input.ly));
                right = right.max(input.rx.hypot(input.ry));
            }
            if !matches!(source, Source::Sony { .. }) {
                thread::sleep(Duration::from_millis(4));
            }
        }
        if reports == 0 {
            return Err("pads_silent".into());
        }
        let seconds = started.elapsed().as_secs_f32();
        Ok(Measurement {
            rate: matches!(source, Source::Sony { .. })
                .then(|| (reports as f32 / seconds).round() as u32),
            left: (left.min(1.0) * 1000.0).round() / 10.0,
            right: (right.min(1.0) * 1000.0).round() / 10.0,
        })
    })
    .await
}

#[tauri::command]
pub async fn pads_emulate(
    id: String,
    target: Target,
    mapping: Option<MappingChoice>,
    deadzone: u8,
) -> Result<(), String> {
    blocking(move || {
        halt(&id);
        let source = source(&id, mapping).ok_or("pads_gone")?;
        let pad = Virtual::plug(target)?;
        let slot = pad.slot();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = thread::Builder::new()
            .name("virtual-pad".into())
            .spawn(move || run(source, pad, deadzone, &flag))
            .map_err(|e| e.to_string())?;
        lock(&EMULATIONS).push(Emulation {
            source: id,
            target,
            stop,
            thread,
            slot,
        });
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn pads_stop(id: String) -> Result<(), String> {
    blocking(move || {
        halt(&id);
        Ok(())
    })
    .await
}

/// Sends a Sony controller one output report.
fn send_sony(id: &str, output: Output) -> Result<(), String> {
    static SEQUENCE: AtomicU8 = AtomicU8::new(0);
    let hids = hid_controllers();
    let hid = hids
        .iter()
        .find(|h| h.path == id && !h.virtual_pad)
        .ok_or("pads_gone")?;
    let dualsense = pads::is_dualsense(hid.vid, hid.pid);
    if !dualsense && !pads::is_dualshock4(hid.vid, hid.pid) {
        return Err("pads_output".into());
    }
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed) & 0x0F;
    let mut report = pads::output_report(dualsense, hid.bluetooth, output, sequence);
    // Windows wants at least the longest report the device has.
    report.resize(report.len().max(hid.output_length), 0);
    let device = Device::open(&hid.path, GENERIC_READ | GENERIC_WRITE).ok_or("pads_gone")?;
    device
        .write(&report)
        .then_some(())
        .ok_or_else(|| "pads_output".into())
}

fn rumble(id: &str, heavy: u8, light: u8) -> Result<(), String> {
    let Some(slot) = id.strip_prefix("xinput:") else {
        return send_sony(id, Output::Rumble(heavy, light));
    };
    let slot = slot.parse().map_err(|_| "pads_gone")?;
    let vibration = XINPUT_VIBRATION {
        wLeftMotorSpeed: u16::from(heavy) * 257,
        wRightMotorSpeed: u16::from(light) * 257,
    };
    // SAFETY: the structure is filled and outlives the call.
    let done = unsafe { XInputSetState(slot, &vibration) };
    (done == 0).then_some(()).ok_or_else(|| "pads_gone".into())
}

/// Shakes a controller for a moment, one motor after the other.
#[tauri::command]
pub async fn pads_rumble(id: String) -> Result<(), String> {
    blocking(move || {
        for (heavy, light) in [(200, 0), (0, 200)] {
            rumble(&id, heavy, light)?;
            thread::sleep(Duration::from_millis(500));
        }
        rumble(&id, 0, 0)
    })
    .await
}

/// Colours a Sony controller's light bar until it reconnects.
#[tauri::command]
pub async fn pads_light(id: String, color: [u8; 3]) -> Result<(), String> {
    blocking(move || send_sony(&id, Output::Light(color))).await
}

/// Installs ViGEmBus. Its installer asks for administrator rights itself.
#[tauri::command]
pub async fn pads_driver() -> Result<(), String> {
    blocking(|| {
        let done = Command::new("winget")
            .args(["install", "--id", "Nefarius.ViGEmBus", "--exact", "--silent"])
            .args(["--accept-package-agreements", "--accept-source-agreements"])
            .status();
        // winget also reports failure when the package is already there.
        match done {
            Ok(status) if status.success() => Ok(()),
            _ if !interfaces(&BUS).is_empty() => Ok(()),
            _ => Err("pads_install".into()),
        }
    })
    .await
}
