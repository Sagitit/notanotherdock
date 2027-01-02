//! The dock's own Quick Settings: a glass panel that rises out of the dock above the network,
//! sound and battery icons, with Wi-Fi, Bluetooth and mute switches, brightness and volume
//! sliders, and the battery.
//!
//! Wi-Fi and Bluetooth are switched with Windows' radio controls, brightness is set on the
//! monitor itself (DDC/CI; the slider only shows when the monitor answers). Those can take a
//! moment, so they run on a helper thread and the panel redraws when they're done.

mod a11y;
mod fx;
mod room;
mod soft;
mod profiles;
mod sources;
mod sub;
mod win_sub;
mod windows_grid;
pub(crate) use soft::Carry;

use crate::gfx::{Upright as _, Formats as _};
use crate::diagnostics::{self, BrightnessError, BrightnessEvent, BrightnessScope, Operation, Outcome};
use crate::gfx::{Engine, Gfx, v2};
use crate::power::ConfiguredMode;
use crate::symbols::Symbol;
use crate::tiles::{Item, Size, Tile};
use fx::Move;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// Layout, in DIPs.
const W: f32 = 360.0;
// (Windows' own Quick Settings' sizes.)
const SIDE: f32 = 24.0;
const TILE_Y: f32 = 24.0;
const TILE_H: f32 = 48.0;
const TILE_GAP: f32 = 12.0;
const LABEL_H: f32 = 24.0;
/// One row of tiles with their names.
const PITCH: f32 = TILE_H + LABEL_H + 24.0;
/// The "Add" title over the tiles you can add, while editing.
const ADD_H: f32 = 28.0;
const SLIDER_H: f32 = 48.0;
/// Above the sliders, and below them.
const SLIDER_PAD: f32 = 12.0;
const FOOT_H: f32 = 48.0;
const RADIUS: f32 = 8.0;

fn panel_scale(dpi: f32, width: i32, height: i32, content_width: f32, content_height: f32) -> f32 {
    dpi.min(width as f32 / content_width).min(height as f32 / content_height)
}

const TIMER_HIDE: usize = 1;
const TIMER_POLL: usize = 2;
/// Each step of the change into (or out of) choosing tiles.
const TIMER_EDIT: usize = 3;
/// A carried control has stayed over a place that's taken.
const TIMER_AIM: usize = 4;
const DWELL: u32 = 120;
/// The carry window goes, a moment after what was on it.
const TIMER_CARRY: usize = 5;
/// How long that change takes (ms).
fn edit_ms() -> f32 {
    crate::motion::msf(420.0, crate::motion::Kind::Popup)
}

/// How a movement gets from 0 to 1: like a spring that doesn't bounce. It starts gently (or it
/// looks like a jump) and settles softly.
fn spring(t: f32) -> f32 {
    let at = |t: f32| 1.0 - (1.0 + 8.0 * t) * (-8.0 * t).exp();
    at(t.clamp(0.0, 1.0)) / at(1.0)
}
const WM_MOUSELEAVE: u32 = 0x02A3;
/// The helper thread finished something: redraw.
const WM_APP_LIVE: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Slider {
    /// The brightness of a display (which one: its handle, so a drag stays on that display
    /// even if the list of displays changes meanwhile).
    Brightness(isize),
    Volume,
    Mic,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    /// One of your tiles (index into the ones shown).
    Tile(usize),
    /// While editing: a tile you could add.
    Spare(usize),
    /// The pencil: edit the tiles (or finish editing).
    Edit,
    Icon(Slider),
    Track(Slider),
    /// The arrow by the volume (or microphone) slider: choose the speakers (or microphone).
    Devices(Slider),
    Battery,
    Settings,
    /// The power button: Lock, Sleep, Sign out, Restart, Shut down.
    Power,
    /// The soft look's card for what's playing, and its buttons: previous, play or pause, next.
    Playing,
    /// Who used the camera or the microphone just now.
    Recent,
    Media(usize),
    /// While editing: the corner that resizes a control.
    Grip(Item),
    /// The part of a control (its name, or the arrow beside it) that opens its submenu.
    Open(Item),
    /// The name over a slider, which opens its submenu.
    More(Slider),
}

/// What in the panel moves when it's clicked or changes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Item(Item),
    /// The symbol at the start of a slider.
    Level(Slider),
    Media(usize),
    Hit(Hit),
}

/// A control being resized by its corner: which, and where it was.
#[derive(Clone, Copy)]
struct Resize {
    item: Item,
    col: usize,
    row: usize,
    /// Where the corner was taken (DIPs, as laid out then), and that on the screen (pixels):
    /// the pull starts at the pointer even if it missed the centre of the grip.
    grab: (f32, f32),
    at: (f32, f32),
    /// How far the mouse has pulled (DIPs): the corner goes with it.
    pull: (f32, f32),
    /// Keep the starting rectangle and row count until release.
    start: D2D_RECT_F,
    rows: f32,
}

/// Everything as it was when a control was taken in hand (the soft look): the others make room
/// from there at every move, so they're back in their places once it's out of their way.
struct Before {
    items: Vec<(Item, soft::Spot)>,
    rows: f32,
}

/// Where the controls end, `rows` tall.
fn grid_end(soft: bool, rows: f32) -> f32 {
    if soft { soft::TOP + rows * soft::STEP - 4.0 } else { TILE_Y + rows * PITCH }
}

// Fade the whole control before its words meet the one above it.
fn uncovered(held: Option<(Item, D2D_RECT_F)>, item: Option<Item>, r: D2D_RECT_F) -> f32 {
    let Some((_, over)) = held.filter(|h| Some(h.0) != item) else { return 1.0 };
    let across = (r.right.min(over.right) - r.left.max(over.left)).max(0.0);
    let down = (r.bottom.min(over.bottom) - r.top.max(over.top)).max(0.0);
    let area = ((r.right - r.left) * (r.bottom - r.top)).max(1.0);
    1.0 - (across * down / area / 0.2).clamp(0.0, 1.0)
}

#[derive(Clone, Copy)]
struct Plate {
    from: RECT,
    to: RECT,
    old_scale: f32,
    scale: f32,
    progress: f32,
}

impl Plate {
    fn at(self, t: f32) -> (RECT, f32) {
        let mix = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
        let (a, b) = (self.from, self.to);
        let r = RECT {
            left: mix(a.left, b.left), right: mix(a.right, b.right),
            top: mix(a.top, b.top), bottom: mix(a.bottom, b.bottom),
        };
        (r, self.old_scale + (self.scale - self.old_scale) * t)
    }
}

fn above_dock(left: i32, bottom: i32, width: i32, height: i32) -> RECT {
    RECT { left, top: bottom - height, right: left + width, bottom }
}

fn envelope(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), right: a.right.max(b.right), top: a.top.min(b.top), bottom: a.bottom.max(b.bottom) }
}

/// What the helper thread found out.
#[derive(Clone, Default)]
struct Live {
    /// Radio on/off; None when there's no such radio (or Windows won't say).
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    /// How you're online.
    network: Network,
    /// The Bluetooth devices connected now (their names).
    paired: Vec<String>,
    /// The displays whose brightness can be set (left to right): which, and how bright 0..1.
    brightness: Vec<(isize, f32)>,
    internal: Vec<isize>,
}

/// How the PC is online. (A kind, not the word shown for it: that changes with the language.)
#[derive(Clone, Default, PartialEq, Debug)]
enum Network {
    #[default]
    None,
    Cable,
    /// The Wi-Fi network's name (empty if it has none).
    Wifi(String),
}

impl Network {
    /// What it's called on screen, if it has anything to be called.
    fn name(&self) -> Option<String> {
        match self {
            Network::Cable => Some(crate::lang::t("Ethernet").into()),
            Network::Wifi(name) if !name.is_empty() => Some(name.clone()),
            _ => None,
        }
    }
}

impl Live {
    fn update_displays(&mut self, displays: &[isize], brightness: Vec<(isize, f32)>, internal: Vec<isize>) {
        self.internal.retain(|h| !displays.contains(h));
        self.internal.extend(internal);
        self.brightness.retain(|(h, _)| !displays.contains(h));
        self.brightness.extend(brightness);
    }
}

#[test]
fn opening_on_another_display_keeps_the_first_slider_ready() {
    let mut live = Live::default();
    live.update_displays(&[1], vec![(1, 0.75)], vec![1]);
    live.update_displays(&[2], vec![(2, 0.5)], vec![]);
    assert_eq!(live.brightness, [(1, 0.75), (2, 0.5)]);
    assert_eq!(live.internal, [1]);
    live.update_displays(&[2], vec![], vec![]);
    assert_eq!(live.brightness, [(1, 0.75)]);
}

static LIVE: Mutex<Live> = Mutex::new(Live { wifi: None, bluetooth: None, network: Network::None, paired: Vec::new(), brightness: Vec::new(), internal: Vec::new() });
static PANEL: AtomicIsize = AtomicIsize::new(0);
/// Brightness waiting to be sent to the displays: which display, how bright.
static BRIGHT_WANT: Mutex<Vec<(isize, f32, bool, usize)>> = Mutex::new(Vec::new());
static BRIGHT_BUSY: AtomicBool = AtomicBool::new(false);
/// Counts the openings of Quick Settings: a slow reading from an earlier one is thrown away.
static RADIO_SERIAL: Mutex<()> = Mutex::new(());
static RADIO_REQUEST: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static BRIGHTNESS_REV: AtomicUsize = AtomicUsize::new(0);
static BRIGHTNESS_WRITES: Mutex<Vec<(isize,usize)>> = Mutex::new(Vec::new());
static OPENING: AtomicUsize = AtomicUsize::new(0);

fn live() -> Live {
    LIVE.lock().map(|l| l.clone()).unwrap_or_default()
}

fn tell_panel() {
    let h = PANEL.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), WM_APP_LIVE, WPARAM(0), LPARAM(0));
        }
    }
}

/// On the helper thread: Windows' radios, as (Wi-Fi, Bluetooth).
fn read_radios() -> (Option<bool>, Option<bool>) {
    use windows::Devices::Radios::*;
    let mut out = (None, None);
    let Ok(list) = Radio::GetRadiosAsync().and_then(|a| a.get()) else { return out };
    for r in list {
        let on = r.State().map(|s| s == RadioState::On).ok();
        match r.Kind() {
            Ok(k) if k == RadioKind::WiFi => out.0 = out.0.or(on),
            Ok(k) if k == RadioKind::Bluetooth => out.1 = out.1.or(on),
            _ => {}
        }
    }
    out
}

fn wifi_name(profile: Option<String>, network: impl FnOnce() -> Option<String>) -> Network {
    let usable = |s: &String| !s.trim().is_empty();
    Network::Wifi(profile.filter(usable).or_else(|| network().filter(usable)).unwrap_or_default())
}

#[test]
fn wifi_uses_only_a_name_from_the_current_profile() {
    assert_eq!(wifi_name(Some("Home".into()), || unreachable!()), Network::Wifi("Home".into()));
    for missing in [None, Some(String::new()), Some("  ".into())] {
        assert_eq!(wifi_name(missing, || Some("Office".into())), Network::Wifi("Office".into()));
    }
    assert_eq!(wifi_name(None, || Some(" ".into())).name(), None);
    assert_eq!(wifi_name(None, || None).name(), None);
}

fn read_network() -> Network {
    use windows::Networking::Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation};
    let connected = |p: &ConnectionProfile| {
        p.IsWlanConnectionProfile() == Ok(true)
            && p.GetNetworkConnectivityLevel().is_ok_and(|level| level != NetworkConnectivityLevel::None)
    };
    let wifi = |p: &ConnectionProfile| wifi_name(p.ProfileName().ok().map(|n| n.to_string()), || {
        // Stay on this profile. Don't guess between names or reuse one after a roam.
        let names = p.GetNetworkNames().ok()?;
        if names.Size().ok()? != 1 { return None; }
        names.GetAt(0).ok().map(|n| n.to_string())
    });
    let internet = NetworkInformation::GetInternetConnectionProfile().ok();
    if let Some(p) = internet.as_ref().filter(|p| connected(p)) {
        return wifi(p);
    }
    // A VPN or cable can own the route, and local Wi-Fi needs no internet route at all.
    if let Ok(profiles) = NetworkInformation::GetConnectionProfiles() {
        let mut active = profiles.into_iter().filter(connected);
        if let Some(p) = active.next() {
            return if active.next().is_none() { wifi(&p) } else { Network::Wifi(String::new()) };
        }
    }
    let Some(p) = internet else { return Network::None };
    // Online through a cable (IANA type 6 is Ethernet).
    match p.NetworkAdapter().and_then(|a| a.IanaInterfaceType()) {
        Ok(6) => Network::Cable,
        _ => Network::None,
    }
}

/// Wi-Fi on or off (None: the PC has none) and the Wi-Fi network's name ("" if not on one), as
/// last read.
pub fn network_state() -> (Option<bool>, String) {
    let l = live();
    (l.wifi, match l.network { Network::Wifi(name) => name, _ => String::new() })
}

/// Turns Wi-Fi on or off.
pub fn set_wifi(on: bool) {
    switch_radio(true, on);
}

/// Reads [`network_state`] afresh on a helper thread, then sends `owner` its timer `timer`.
pub fn read_network_for(owner: HWND, timer: usize) {
    let owner = owner.0 as isize;
    let revision = RADIO_REQUEST[0].load(Ordering::Acquire);
    std::thread::spawn(move || {
        use windows::Win32::System::Com::*;
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let (wifi, network) = (read_radios().0, read_network());
        if let Ok(mut l) = LIVE.lock() && revision & 1 == 0 && revision == RADIO_REQUEST[0].load(Ordering::Acquire) {
            l.wifi = wifi;
            l.network = network;
        }
        unsafe {
            let _ = PostMessageW(HWND(owner as *mut _), WM_TIMER, WPARAM(timer), LPARAM(0));
            if init { CoUninitialize(); }
        }
    });
}

/// The names of the Bluetooth devices connected now (classic and low-energy).
fn read_paired() -> Vec<String> {
    use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
    use windows::Devices::Enumeration::DeviceInformation;
    let mut names: Vec<String> = Vec::new();
    let selectors = [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
    ];
    for sel in selectors.into_iter().flatten() {
        if let Ok(list) = DeviceInformation::FindAllAsyncAqsFilter(&sel).and_then(|a| a.get()) {
            for d in list {
                if let Ok(n) = d.Name() {
                    let n = n.to_string();
                    if !n.is_empty() && !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
        }
    }
    names
}

/// A tile's name, kept short enough to fit under it.
fn short(name: &str) -> String {
    const MAX: usize = 15;
    if name.chars().count() <= MAX { name.into() } else { format!("{}…", name.chars().take(MAX - 1).collect::<String>().trim_end()) }
}

/// Runs `f` with the monitor's DDC/CI handles.
fn with_monitor<R>(hmon: isize, f: impl FnOnce(HANDLE) -> R) -> std::result::Result<R, BrightnessError> {
    use windows::Win32::Devices::Display::*;
    unsafe {
        let hmon = HMONITOR(hmon as *mut _);
        let mut n = 0u32;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut n).map_err(|e| BrightnessError::MonitorCount(e.code().0 as u32))?;
        if n == 0 {
            return Err(BrightnessError::NoPhysicalMonitor);
        }
        let mut mons = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).map_err(|e| BrightnessError::MonitorHandles(e.code().0 as u32))?;
        let r = f(mons[0].hPhysicalMonitor);
        let _ = DestroyPhysicalMonitors(&mons);
        Ok(r)
    }
}

/// A monitor's brightness channel (DDC/CI) now and then garbles or misses a message.
fn passing_fault(error: BrightnessError) -> bool {
    // ERROR_GRAPHICS_I2C_* and ERROR_GRAPHICS_DDCCI_INVALID_*.
    matches!(error, BrightnessError::Read(0xC026_2582..=0xC026_258B))
}

/// Reads a monitor's brightness, asking once more if the first answer got lost.
fn read_brightness(hmon: isize) -> std::result::Result<f32, BrightnessError> {
    read_once(hmon).or_else(|error| {
        if !passing_fault(error) { return Err(error); }
        std::thread::sleep(std::time::Duration::from_millis(60));
        read_once(hmon)
    })
}

#[test]
fn only_a_garbled_answer_is_asked_again() {
    assert!(passing_fault(BrightnessError::Read(0xC026_2589)));
    // "A device attached to the system is not functioning": a laptop's own screen.
    assert!(!passing_fault(BrightnessError::Read(0x1F)));
    assert!(!passing_fault(BrightnessError::InvalidRange));
}

fn read_once(hmon: isize) -> std::result::Result<f32, BrightnessError> {
    use windows::Win32::Devices::Display::*;
    with_monitor(hmon, |h| unsafe {
        let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
        if GetMonitorBrightness(h, &mut lo, &mut cur, &mut hi) == 0 {
            return Err(BrightnessError::Read(GetLastError().0));
        }
        if hi <= lo || !(lo..=hi).contains(&cur) {
            return Err(BrightnessError::InvalidRange);
        }
        Ok((cur - lo) as f32 / (hi - lo) as f32)
    })?
}

/// The displays, left to right.
fn all_displays() -> Vec<isize> {
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC};
    unsafe extern "system" fn each(h: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<(i32, isize)>) };
        list.push((unsafe { (*r).left }, h.0 as isize));
        TRUE
    }
    let mut list: Vec<(i32, isize)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|d| d.0);
    list.into_iter().map(|d| d.1).collect()
}

/// Reads everything again on the helper thread, then redraws the panel. `displays`: the
/// ones whose brightness to read.
// A reading collected before a slider write must not undo that write.
// Keep monitor order and the correct internal/external control method.
fn merge_levels(previous: &Live, levels: &mut Vec<(isize,f32)>, internal: &mut Vec<isize>,
    writes: &[(isize,usize)], revision: usize, shown: &[isize]) {
    for &(screen,stamp) in writes {
        if stamp <= revision || !shown.contains(&screen) { continue; }
        levels.retain(|v| v.0 != screen);
        internal.retain(|&v| v != screen);
        if let Some(&value) = previous.brightness.iter().find(|v| v.0 == screen) {
            levels.push(value);
            if previous.internal.contains(&screen) { internal.push(screen); }
        }
    }
    levels.sort_by_key(|v| shown.iter().position(|h| *h == v.0));
}

#[test]
fn late_monitor_read_cannot_undo_slider_or_reorder_displays() {
    let previous = Live { brightness: vec![(1,0.9),(2,0.6)], internal: vec![1], ..Default::default() };
    let mut levels = vec![(1,0.1),(2,0.5)];
    let mut internal = vec![];
    merge_levels(&previous,&mut levels,&mut internal,&[(1,2),(2,1)],1,&[1,2]);
    assert_eq!(levels,[(1,0.9),(2,0.5)]);
    assert_eq!(internal,[1]);
}

fn refresh_async(displays: Vec<isize>, scope: BrightnessScope) {
    let opening = OPENING.load(Ordering::Acquire);
    let radios = RADIO_REQUEST.each_ref().map(|r| r.load(Ordering::Acquire));
    refresh_brightness(displays, scope, opening);
    std::thread::spawn(move || {
        use windows::Win32::System::Com::*;
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let (wifi, bluetooth) = read_radios();
        let network = read_network();
        let paired = read_paired();
        if let Ok(mut l) = LIVE.lock() && OPENING.load(Ordering::Acquire) == opening {
            if radios[0] & 1 == 0 && radios[0] == RADIO_REQUEST[0].load(Ordering::Acquire) {
                l.wifi = wifi;
                l.network = network;
            }
            if radios[1] & 1 == 0 && radios[1] == RADIO_REQUEST[1].load(Ordering::Acquire) {
                l.bluetooth = bluetooth;
                l.paired = paired;
            }
        }
        tell_panel();
        if init { unsafe { CoUninitialize(); } }
    });
}

/// Probe before the first click, including displays the panel may open on later.
pub fn warm_brightness() {
    let opening = OPENING.fetch_add(1, Ordering::AcqRel) + 1;
    if let Ok(mut live) = LIVE.lock() {
        live.brightness.clear();
        live.internal.clear();
    }
    if Opts::load().brightness {
        refresh_brightness(all_displays(), BrightnessScope::AllDisplays, opening);
    }
}

fn refresh_brightness(displays: Vec<isize>, scope: BrightnessScope, opening: usize) {
    let revision = BRIGHTNESS_REV.load(Ordering::Acquire);
    let probe = diagnostics::begin_brightness(scope, displays.len());
    std::thread::spawn(move || {
        use windows::Win32::System::Com::*;
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let mut internal = Vec::new();
        let brightness: Vec<(isize, f32)> = displays.iter().copied().enumerate().filter_map(|(i, h)| {
            let display = i + 1;
            diagnostics::record_brightness(probe, BrightnessEvent::Reading(display));
            let result = read_brightness(h);
            diagnostics::record_brightness(probe, BrightnessEvent::Result { display, error: result.as_ref().err().copied() });
            result.ok().or_else(|| {
                let level = crate::panel_brightness::access(h, None);
                diagnostics::panel_brightness(false, level.is_some());
                let level = level?;
                internal.push(h);
                Some(level)
            }).map(|level| (h, level))
        }).collect();
        let sliders = brightness.len();
        // Only for the opening that asked (the settings, or the screens, may differ now).
        let applied = if let Ok(mut l) = LIVE.lock() && OPENING.load(Ordering::Relaxed) == opening {
            let mut brightness = brightness;
            if let Ok(writes) = BRIGHTNESS_WRITES.lock() {
                merge_levels(&l,&mut brightness,&mut internal,&writes,revision,&displays);
            }
            l.update_displays(&displays, brightness, internal);
            true
        } else {
            false
        };
        diagnostics::record_brightness(probe, BrightnessEvent::Finished { sliders, applied });
        tell_panel();
        if init { unsafe { CoUninitialize(); } }
    });
}

/// Turns Wi-Fi (`wifi`) or Bluetooth on or off.
fn switch_radio(wifi: bool, on: bool) {
    let index = usize::from(!wifi);
    // Odd revisions are pending. A new click supersedes any pending write.
    let next = |v: usize| v.wrapping_add(2) | 1;
    let request = next(RADIO_REQUEST[index].try_update(Ordering::AcqRel, Ordering::Acquire, |v| Some(next(v))).unwrap());
    let activity = diagnostics::begin_activity(if wifi { Operation::Wifi } else { Operation::Bluetooth });
    if let Ok(mut l) = LIVE.lock() {
        // Show it switched straight away; the real state follows.
        if wifi { l.wifi = Some(on) } else { l.bluetooth = Some(on) }
    }
    std::thread::spawn(move || {
        let Ok(_serial) = RADIO_SERIAL.lock() else { return };
        if RADIO_REQUEST[index].load(Ordering::Acquire) != request { return; }
        use windows::Devices::Radios::*;
        use windows::Win32::System::Com::*;
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let want = if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth };
        let _ = Radio::RequestAccessAsync().and_then(|a| a.get());
        if let Ok(list) = Radio::GetRadiosAsync().and_then(|a| a.get()) {
            for r in list {
                if r.Kind().is_ok_and(|k| k == want) {
                    let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.get());
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        // Read everything first: the panel paints from the same lock, so hold it only to store.
        let (w, b) = read_radios();
        let confirmed = if wifi { w } else { b };
        diagnostics::finish_activity(activity, confirmed.map_or(Outcome::Unavailable, |state| Outcome::result(state == on)));
        let network = wifi.then(read_network);
        let paired = (!wifi).then(read_paired);
        if let Ok(mut l) = LIVE.lock() && RADIO_REQUEST[index].compare_exchange(request, request.wrapping_add(1), Ordering::AcqRel, Ordering::Acquire).is_ok() {
            if let Some(network) = network { l.wifi = w; l.network = network; }
            if let Some(paired) = paired { l.bluetooth = b; l.paired = paired; }
        }
        tell_panel();
        if init { unsafe { CoUninitialize(); } }
    });
}

/// Asks a monitor for a brightness; while they're busy, only the latest wish for each is kept.
fn set_brightness(hmon: isize, level: f32) {
    let (internal,revision) = {
        let Ok(mut live) = LIVE.lock() else { return };
        let Some(b) = live.brightness.iter_mut().find(|b| b.0 == hmon) else { return };
        b.1 = level;
        let revision = BRIGHTNESS_REV.fetch_add(1,Ordering::AcqRel)+1;
        if let Ok(mut writes) = BRIGHTNESS_WRITES.lock() {
            writes.retain(|v| v.0 != hmon);
            writes.push((hmon,revision));
        }
        (live.internal.contains(&hmon),revision)
    };
    if let Ok(mut w) = BRIGHT_WANT.lock() {
        w.retain(|b| b.0 != hmon);
        w.push((hmon, level, internal, revision));
    }
    if BRIGHT_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        use windows::Win32::Devices::Display::*;
        use windows::Win32::System::Com::*;
        let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        loop {
            let next = BRIGHT_WANT.lock().ok().and_then(|mut w| (!w.is_empty()).then(|| w.remove(0)));
            let Some((hmon, level, internal, revision)) = next else { break };
            let ok = if internal {
                crate::panel_brightness::access(hmon, Some(level)).is_some()
            } else {
                with_monitor(hmon, |h| unsafe {
                    let (mut lo,mut cur,mut hi) = (0,0,0);
                    if GetMonitorBrightness(h,&mut lo,&mut cur,&mut hi) == 0 || hi <= lo { return false; }
                    let value = lo + ((hi-lo) as f32 * level.clamp(0.,1.)).round() as u32;
                    SetMonitorBrightness(h,value) != 0
                }).unwrap_or(false)
            };
            let actual = if ok { Some(level) } else {
                diagnostics::panel_brightness(true, false);
                if internal { crate::panel_brightness::access(hmon,None) } else { read_brightness(hmon).ok() }
            };
            if let Ok(mut live) = LIVE.lock() && let Ok(mut writes) = BRIGHTNESS_WRITES.lock()
                && let Some(v) = writes.iter_mut().find(|v| **v == (hmon,revision)) {
                v.1 = BRIGHTNESS_REV.fetch_add(1,Ordering::AcqRel)+1;
                if let Some(level) = actual {
                    if let Some(b) = live.brightness.iter_mut().find(|v| v.0 == hmon) { b.1 = level; }
                } else { live.brightness.retain(|v| v.0 != hmon); }
            }
            if !ok { tell_panel(); }
            // Nothing left: stop, but look once more after saying so (a wish that came just
            // then saw this worker busy and left it to us).
            if BRIGHT_WANT.lock().map_or(true, |w| w.is_empty()) {
                BRIGHT_BUSY.store(false, Ordering::Release);
                if BRIGHT_WANT.lock().map_or(true, |w| w.is_empty()) || BRIGHT_BUSY.swap(true, Ordering::AcqRel) {
                    break;
                }
            }
        }
        if init { unsafe { CoUninitialize(); } }
    });
}

struct Quick {
    hwnd: HWND,
    gfx: Gfx,
    panel: ContainerVisual,
    /// The panel's contents, and their picture.
    content: SpriteVisual,
    brush: CompositionSurfaceBrush,
    surface: CompositionDrawingSurface,
    /// Its smooth rounded corners and outline.
    round: crate::gfx::Rounded,
    /// Where the window and panel are, and the panel growing out of the island.
    stage: crate::morph::Stage,
    /// The icons clicked, as their highlight on screen: the panel grows out of it.
    from: RECT,
    /// How round the shape it grows from is (pixels).
    from_r: f32,
    dwrite: IDWriteFactory,
    hover: Option<Hit>,
    /// What the mouse is held down on (shown in the soft look).
    pressed: Option<Hit>,
    /// Which part of a tile is being drawn (see [`soft`]).
    layer: std::cell::Cell<u8>,
    /// The soft look that goes with liquid glass: round tiles, thick sliders.
    soft: bool,
    /// (Soft look.) The sizes chosen, and where what's playing is.
    arranged: crate::tiles::Layout,
    win_sizes: crate::tiles::WindowsSizes,
    before: Option<Before>,
    // The neighbours make room without changing the saved size.
    preview: Option<Size>,
    pull_pending: Cell<bool>,
    ignore_release: bool,
    resizing: Option<Resize>,
    /// A corner was just let go: it's all drawn until everything has arrived, so that the words
    /// go on moving with the control rather than fade from one form to the other.
    settling: bool,
    /// The control whose size menu was asked for.
    menu_item: Option<Item>,
    /// What's moving after a click or a change, and what each symbol showed last.
    moves_on: RefCell<fx::Moves<Key>>,
    shown: RefCell<Vec<(Key, Option<Symbol>, bool)>>,
    /// The last frame drawn had something moving in it.
    was_moving: bool,
    /// Where it was, if that's all that changed.
    moved_in: Option<RECT>,
    /// The slider being dragged.
    sliding: Option<Slider>,
    /// The soft look's knob that's held or was last, how far it has turned to glass, and since when.
    knob: (Option<Slider>, f32, std::time::Instant),
    tracking: bool,
    zone: RECT,
    dock_top: i32,
    monitor: isize,
    s: f32,
    /// Sliders laid out (brightness only when the monitor answers).
    sliders: Vec<Slider>,
    /// Last sound level drawn (to notice changes made elsewhere).
    volume: Option<(f32, bool)>,
    /// Your tiles, in order.
    tiles: Vec<crate::tiles::Tile>,
    /// Choosing which tiles to show.
    editing: bool,
    /// How far it is drawn into choosing tiles (0: not, 1: fully), which follows `editing`.
    edit_t: f32,
    /// Changing into or out of choosing tiles: since when, and from where.
    edit_anim: Option<(std::time::Instant, f32)>,
    /// How much room is open for the controls to add.
    add_open: f32,
    plate: Option<Plate>,
    open: bool,
    /// The power menu is up over it (it stays open meanwhile).
    menu_up: bool,
    /// Redraws once per frame of the screen while something moves.
    frames: crate::frames::FrameClock,
    /// Tiles gliding to new places (added, taken away or moved): where each started (window
    /// pixels, in the new layout), and since when.
    moves: Vec<(Item, D2D_RECT_F)>,
    move_anim: Option<std::time::Instant>,
    /// Controls that don't glide but go where they were and come where they'll be: added, taken
    /// away, or moved on to another row.
    hops: Vec<soft::Hop>,
    /// Keep the loose glass aligned until its tiles land.
    move_grows: bool,
    /// Where the "Add" heading started from as they glide (window pixels, new layout).
    add_from: Option<f32>,
    /// A tile held down while choosing tiles: dragged, it moves to where it's dropped.
    drag: Option<Drag>,
    /// What it shows (from Settings, read as it opens).
    opts: Opts,
    /// The microphone's level and whether it's muted (None: no microphone).
    mic: Option<(f32, bool)>,
    power_mode: Option<ConfiguredMode>,
    /// None when no active screen supports HDR.
    hdr: Option<bool>,
    /// What's playing (for the soft look's card).
    now: Option<crate::media::Now>,
    /// The soft look's glass: a piece for every button and card.
    shards: RefCell<crate::gfx::Shards>,
    /// Those the last drawing asked for.
    pieces: RefCell<Vec<crate::gfx::Shard>>,
    /// The soft look's held control: what the last drawing left to be drawn over the panel,
    /// what's there now, and the surface, visual and glass it's shown with.
    held_at: std::cell::Cell<Option<(Hit, Item, D2D_RECT_F)>>,
    held_drawn: RefCell<Option<soft::Held>>,
    held_surface: CompositionDrawingSurface,
    /// The window a held control is shown in: it goes wherever the mouse does, past the panel
    /// and on to another screen, so nothing cuts it off.
    carry: soft::Carry,
    /// Let go of, and still gliding home from wherever that was.
    returning: Option<Item>,
    /// Where it was let go of, until the glide home is set up.
    dropped: Option<(Item, D2D_RECT_F)>,
    /// While controls glide: each has a picture of its own, moved instead of drawn again.
    glide: RefCell<soft::Glide>,
    /// It names the app that used the camera or the microphone just now.
    recent: Option<crate::recent::Used>,
    /// While its buttons are chosen or moved: how tall it's kept (0: as tall as it is), and how
    /// far from their place the sliders set out (DIPs).
    hold: f32,
    low_from: f32,
    /// And how far from theirs the empty places do (pixels).
    slid: f32,
    /// It opens down, from the bar along the top.
    down: bool,
    /// The submenu shown, and what was chosen in it that the window still has to do.
    sub: Option<sub::Sub>,
    chosen: Option<sub::Chosen>,
}

/// What Quick Settings shows (from Settings).
#[derive(Clone, Copy, PartialEq)]
struct Opts {
    brightness: bool,
    brightness_all: bool,
    volume: bool,
    mic: bool,
    devices: bool,
    battery: bool,
}

impl Opts {
    fn load() -> Opts {
        let c = crate::config::Config::load().0;
        Opts { brightness: c.status.qs_brightness, brightness_all: c.status.qs_brightness_all, volume: c.status.qs_volume, mic: c.status.qs_mic, devices: c.status.qs_devices, battery: c.status.qs_battery }
    }

    fn brightness_scope(self) -> BrightnessScope {
        match (self.brightness, self.brightness_all) {
            (false, _) => BrightnessScope::Disabled,
            (true, true) => BrightnessScope::AllDisplays,
            (true, false) => BrightnessScope::CurrentDisplay,
        }
    }
}

/// A tile being dragged to a new place.
#[derive(Clone, Copy)]
struct Drag {
    item: Item,
    /// (Soft look.) The place it's over. The others make room there: at once if it's free, else
    /// once it has stayed for [`DWELL`], so that what it only passes over keeps still.
    aim: soft::Place,
    /// Where the mouse went down, and where on the tile.
    down: (f32, f32),
    grab: (f32, f32),
    /// Where the mouse is now.
    at: (f32, f32),
    /// It has moved far enough to be a drag (not a click).
    started: bool,
}

/// A tile gliding to its new place takes this long (ms).
fn tile_ms() -> f32 {
    crate::motion::msf(260.0, crate::motion::Kind::Popup)
}

/// The whole pixels `r` takes up, with `edge` more all round, drawn `lift` lower.
fn pixels_round(r: D2D_RECT_F, edge: f32, lift: f32) -> RECT {
    RECT { left: (r.left - edge).floor() as i32, top: (r.top - edge + lift).floor() as i32, right: (r.right + edge).ceil() as i32, bottom: (r.bottom + edge + lift).ceil() as i32 }
}

fn lerp_rect(a: D2D_RECT_F, b: D2D_RECT_F, t: f32) -> D2D_RECT_F {
    let l = |x: f32, y: f32| x + (y - x) * t;
    D2D_RECT_F { left: l(a.left, b.left), top: l(a.top, b.top), right: l(a.right, b.right), bottom: l(a.bottom, b.bottom) }
}

/// Posted once per frame of the screen while something moves.
const WM_APP_FRAME: u32 = WM_APP + 2;

thread_local! {
    static WIN: RefCell<Option<Quick>> = const { RefCell::new(None) };
    static HOOK: Cell<isize> = const { Cell::new(0) };
}

pub(crate) fn theme_changed() {
    with(|view| {
        view.round.retint();
        if unsafe { IsWindowVisible(view.hwnd) }.as_bool() {
            if view.soft || view.resizing.is_none() {
                view.layout();
            }
            view.draw();
        }
    });
}

fn with<R>(f: impl FnOnce(&mut Quick) -> R) -> Option<R> {
    WIN.with(|w| {
        let mut b = w.try_borrow_mut().ok()?;
        b.as_mut().map(f)
    })
}

/// What's playing changed: the card for it follows.
pub fn media_changed() {
    with(|c| {
        c.now = crate::media::current();
        if c.open && c.soft {
            c.draw();
        }
    });
}

pub fn is_open() -> bool {
    WIN.with(|w| w.try_borrow().ok().is_some_and(|w| w.as_ref().is_some_and(|c| c.open)))
}

/// Where the open panel is on screen (None while closed).
pub fn open_at() -> Option<RECT> {
    WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().filter(|c| c.open).map(|c| c.stage.panel())))
}

/// The network / sound / battery icons were clicked. The panel grows out of `from`, their
/// highlight on screen (corners `from_r` pixels round).
pub fn toggle(engine: &Rc<Engine>, zone: RECT, dock_top: i32, from: RECT, from_r: f32) {
    if is_open() {
        close();
    } else {
        open(engine, zone, dock_top, from, from_r);
    }
}

pub fn close() {
    let hwnd = with(|c| {
        if !c.open {
            return None;
        }
        c.open = false;
        c.sliding = None;
        c.sub = None;
        c.hold = 0.0;
        // A change into or out of choosing tiles stops where it is (its picture stays whole
        // while it fades); opening again puts it right.
        if c.edit_anim.take().is_some() {
            unsafe {
                let _ = KillTimer(c.hwnd, TIMER_EDIT);
            }
        }
        // Tiles on the move stop where they're going; one being dragged is dropped in place.
        if c.let_go() {
            c.keep();
        }
        c.clear_preview();
        c.hide_held();
        c.finish_moves();
        c.moves_on.get_mut().clear();
        c.frames.stop();
        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), false);
        Some(c.hwnd)
    })
    .flatten();
    if let Some(h) = hwnd {
        unsafe {
            // A slider or tile held when it closed (say, by Esc) lets go of the mouse.
            if GetCapture() == h {
                let _ = ReleaseCapture();
            }
            let _ = KillTimer(h, TIMER_POLL);
            SetTimer(h, TIMER_HIDE, crate::morph::close_ms() + 10, None);
        }
    }
    hook(false);
    // The dock's system icons stop being lit.
    crate::tray::changed();
}

/// Makes the panel ahead of its first opening, unseen: its window, its fonts and its tiles. Done at
/// the click, that made the first opening jump.
pub fn warm(engine: &Rc<Engine>, zone: RECT) {
    if WIN.with(|w| w.borrow().is_some()) {
        return;
    }
    let Some(c) = create(engine) else { return };
    PANEL.store(c.hwnd.0 as isize, Ordering::Relaxed);
    WIN.with(|w| *w.borrow_mut() = Some(c));
    with(|c| {
        c.zone = zone;
        c.dock_top = zone.top;
        c.monitor = unsafe { MonitorFromRect(&zone, MONITOR_DEFAULTTONEAREST) }.0 as isize;
        c.volume = crate::status::volume();
        c.power_mode = ConfiguredMode::read();
        c.hdr = crate::tiles::hdr();
        c.opts = Opts::load();
        c.mic = crate::audio::mic();
        c.tiles = crate::tiles::chosen();
        c.arranged = crate::tiles::Layout::load();
        c.win_sizes = crate::tiles::WindowsSizes::load();
        c.layout();
        c.draw();
    });
}

fn open(engine: &Rc<Engine>, zone: RECT, dock_top: i32, from: RECT, from_r: f32) {
    if WIN.with(|w| w.borrow().is_none()) {
        let Some(c) = create(engine) else { return };
        PANEL.store(c.hwnd.0 as isize, Ordering::Relaxed);
        WIN.with(|w| *w.borrow_mut() = Some(c));
    }
    let hwnd = with(|c| {
        c.zone = zone;
        c.from = from;
        c.from_r = from_r;
        c.dock_top = dock_top;
        c.monitor = unsafe { MonitorFromRect(&zone, MONITOR_DEFAULTTONEAREST) }.0 as isize;
        c.hover = None;
        c.sliding = None;
        c.open = true;
        c.volume = crate::status::volume();
        c.power_mode = ConfiguredMode::read();
        c.hdr = crate::tiles::hdr();
        c.now = crate::media::current();
        c.recent = if crate::settings::soft_look() { crate::recent::last() } else { None };
        diagnostics::record_operation(Operation::QuickSettings, Outcome::Succeeded);
        diagnostics::record_operation(Operation::PowerMode, Outcome::availability(c.power_mode.is_some()));
        diagnostics::record_operation(Operation::Hdr, match c.hdr {
            Some(true) => Outcome::Enabled,
            Some(false) => Outcome::Disabled,
            None => Outcome::Unavailable,
        });
        diagnostics::record_operation(Operation::AudioOutput, Outcome::availability(c.volume.is_some()));
        OPENING.fetch_add(1, Ordering::Relaxed);
        c.opts = Opts::load();
        c.mic = crate::audio::mic();
        diagnostics::record_operation(Operation::Microphone, Outcome::availability(c.mic.is_some()));
        // Only the displays it shows now (the setting, or the screens, may have changed).
        let shown = c.displays();
        c.tiles = crate::tiles::chosen();
        c.arranged = crate::tiles::Layout::load();
        c.win_sizes = crate::tiles::WindowsSizes::load();
        c.resizing = None;
        c.before = None;
        c.sub = None;
        c.moves_on.get_mut().clear();
        c.shown.get_mut().clear();
        c.editing = false;
        c.drag = None;
        c.finish_moves();
        c.finish_edit();
        c.edit_t = 0.0;
        c.add_open = 0.0;
        c.layout();
        c.draw();
        unsafe {
            let _ = KillTimer(c.hwnd, TIMER_HIDE);
            SetTimer(c.hwnd, TIMER_POLL, 1000, None);
        }
        c.stage.how = crate::morph::How::Bloom;
        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);
        refresh_async(shown, c.opts.brightness_scope());
        c.hwnd
    });
    let Some(hwnd) = hwnd else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    hook(true);
}

fn create(engine: &Rc<Engine>) -> Option<Quick> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockQuickSettings"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
            w!("HarborDockQuickSettings"),
            w!("Quick settings"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
        .ok()?;
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
        let gfx = Gfx::new(engine, hwnd).ok()?;
        let c = gfx.compositor.clone();
        let panel = c.CreateContainerVisual().ok()?;
        let (dark, _) = crate::settings::popup_theme();
        if let Ok(backdrop) = c.CreateHostBackdropBrush() {
            let blur = c.CreateSpriteVisual().ok()?;
            let _ = blur.SetBrush(&backdrop);
            let _ = blur.SetRelativeSizeAdjustment(v2(1.0, 1.0));
            panel.Children().ok()?.InsertAtTop(&blur).ok()?;
        }
        let tint = crate::gfx::panel_tint(crate::material::Part::ControlCenter, dark);
        let fill = c.CreateSpriteVisual().ok()?;
        let _ = fill.SetBrush(&c.CreateColorBrushWithColor(tint).ok()?);
        let _ = fill.SetRelativeSizeAdjustment(v2(1.0, 1.0));
        panel.Children().ok()?.InsertAtTop(&fill).ok()?;
        let surface = gfx.new_surface(1.0, 1.0).ok()?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
        let _ = brush.SetStretch(CompositionStretch::None);
        let _ = brush.SetHorizontalAlignmentRatio(0.0);
        let _ = brush.SetVerticalAlignmentRatio(0.0);
        let sprite = c.CreateSpriteVisual().ok()?;
        let _ = sprite.SetBrush(&brush);
        let _ = sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0));
        panel.Children().ok()?.InsertAtTop(&sprite).ok()?;
        // Over that, the controls while they glide, each on a picture of its own.
        let glide_layer = c.CreateContainerVisual().ok()?;
        let _ = glide_layer.SetIsVisible(false);
        panel.Children().ok()?.InsertAtTop(&glide_layer).ok()?;
        // A control that's been picked up: its picture, in a window of its own over this one.
        let held_surface = gfx.new_surface(1.0, 1.0).ok()?;
        let carry = soft::Carry::new(engine, hwnd, &held_surface).ok()?;
        gfx.root.Children().ok()?.InsertAtTop(&panel).ok()?;
        let stage = crate::morph::Stage::new(&c).ok()?;
        let dwrite = gfx.dwrite();
        let shards = RefCell::new(crate::gfx::Shards::new(&gfx.compositor, &panel).ok()?);
        Some(Quick {
            hwnd,
            gfx,
            round: crate::gfx::Rounded::new(&panel),
            panel,
            content: sprite,
            brush,
            plate: None,
            surface,
            stage,
            from: RECT::default(),
            from_r: 0.0,
            dwrite,
            hover: None,
            pressed: None,
            layer: std::cell::Cell::new(soft::WHOLE),
            soft: false,
            arranged: crate::tiles::Layout::default(),
            win_sizes: Default::default(),
            preview: None,
            pull_pending: Cell::new(false),
            ignore_release: false,
            resizing: None,
            before: None,
            settling: false,
            menu_item: None,
            moves_on: RefCell::default(),
            shown: RefCell::default(),
            was_moving: false,
            moved_in: None,
            sliding: None,
            knob: (None, 0.0, std::time::Instant::now()),
            tracking: false,
            zone: RECT::default(),
            dock_top: 0,
            monitor: 0,
            s: 1.0,
            sliders: Vec::new(),
            volume: None,
            tiles: Vec::new(),
            editing: false,
            edit_t: 0.0,
            edit_anim: None,
            add_open: 0.0,
            open: false,
            menu_up: false,
            frames: crate::frames::FrameClock::new(),
            moves: Vec::new(),
            move_anim: None,
            hops: Vec::new(),
            move_grows: false,
            add_from: None,
            drag: None,
            opts: Opts { brightness: true, brightness_all: true, volume: true, mic: true, devices: true, battery: true },
            mic: None,
            power_mode: None,
            hdr: None,
            now: None,
            shards,
            pieces: RefCell::default(),
            held_at: Default::default(),
            held_drawn: RefCell::default(),
            held_surface,
            carry,
            returning: None,
            dropped: None,
            glide: RefCell::new(soft::Glide::new(glide_layer)),
            recent: None,
            hold: 0.0,
            low_from: 0.0,
            slid: 0.0,
            down: false,
            sub: None,
            chosen: None,
        })
    }
}

impl Quick {
    fn tile_available(&self, tile: Tile) -> bool {
        tile != Tile::Hdr || self.hdr.is_some()
    }

    /// Keep the saved index when a capability hides a tile, so an edit targets the right one.
    fn visible_tiles(&self) -> impl Iterator<Item = (usize, Tile)> + '_ {
        self.tiles.iter().copied().enumerate().filter(|&(_, tile)| self.tile_available(tile))
    }

    /// The tiles you could add (while editing).
    fn spares(&self) -> Vec<Tile> {
        crate::tiles::ALL.iter().copied().filter(|&tile| self.tile_available(tile) && !self.tiles.contains(&tile)).collect()
    }

    /// What can be added, as the soft look has it: what's playing too, if it was taken away.
    fn spare_items(&self) -> Vec<Item> {
        let playing = self.arranged.playing_at.is_none().then_some(Item::Playing);
        playing.into_iter().chain(self.spares().into_iter().map(Item::Tile)).collect()
    }

    fn hit_of(&self, item: Item) -> Option<Hit> {
        match item {
            Item::Playing => Some(Hit::Playing),
            Item::Tile(tile) => self.tiles.iter().position(|&t| t == tile).map(Hit::Tile),
        }
    }

    fn item_of(&self, hit: Hit) -> Option<Item> {
        match hit {
            Hit::Playing => Some(Item::Playing),
            Hit::Tile(i) => self.tiles.get(i).map(|&t| Item::Tile(t)),
            _ => None,
        }
    }

    /// Every control in your order, hidden ones too.
    fn order(&self) -> Vec<Item> {
        let mut all: Vec<Item> = self.tiles.iter().map(|&t| Item::Tile(t)).collect();
        if let Some(i) = self.arranged.playing_at {
            all.insert(i.min(all.len()), Item::Playing);
        }
        all
    }

    fn set_order(&mut self, order: Vec<Item>) {
        self.arranged.playing_at = order.iter().position(|&x| x == Item::Playing);
        self.tiles = order.into_iter().filter_map(|x| if let Item::Tile(t) = x { Some(t) } else { None }).collect();
    }

    /// Where everything shown is now.
    fn places(&self) -> Vec<(Item, usize, usize)> {
        let first = soft::cell((0, 0), Size::Small);
        let at = |v: f32, from: f32| ((v - from) / soft::STEP).round().max(0.0) as usize;
        self.placed().into_iter().map(|x| (x.0, at(x.1.left, first.left), at(x.1.top, first.top))).collect()
    }

    /// Keeps everything where it's laid, less the rows left empty, in the order it reads there.
    fn settle(&mut self, laid: Vec<(Item, soft::Spot)>) {
        let mut spots: Vec<_> = laid.iter().map(|x| x.1).collect();
        soft::close_rows(&mut spots);
        let mut places: Vec<_> = laid.iter().zip(spots).map(|(x, ((col, row), _))| (x.0, col, row)).collect();
        places.sort_by_key(|x| (x.2, x.1));
        // (Buttons this PC can't show keep their turn.)
        let mut shown = places.iter().map(|x| x.0);
        let order = self.order().into_iter().map(|item| if places.iter().any(|x| x.0 == item) { shown.next().unwrap_or(item) } else { item }).collect();
        self.set_order(order);
        self.arranged.places = places;
    }

    /// The tiles shown, in this order. (Those this PC can't show keep their turn.)
    fn reorder(&mut self, shown: Vec<Tile>) {
        let mut order = shown.into_iter();
        for i in 0..self.tiles.len() {
            if self.tile_available(self.tiles[i]) {
                self.tiles[i] = order.next().unwrap_or(self.tiles[i]);
            }
        }
    }

    /// Gives every button the size it has now, so that it keeps it whatever moves.
    fn freeze_sizes(&mut self) {
        let now: Vec<(Item, Size)> = self.items();
        for (item, size) in now {
            self.arranged.set(item, size);
        }
        self.arranged.places = self.places();
    }

    /// Saves the buttons you chose, their order and sizes.
    fn keep(&self) {
        crate::tiles::save(&self.tiles);
        if self.soft {
            self.arranged.save();
        } else {
            self.win_sizes.save();
        }
    }

    fn take_away(&mut self, item: Item) {
        let mut laid = if self.soft { self.laid() } else { Vec::new() };
        let mut order = self.order();
        order.retain(|&x| x != item);
        self.set_order(order);
        if let Some(gone) = laid.iter().position(|x| x.0 == item) {
            let mut spots: Vec<_> = laid.iter().map(|x| x.1).collect();
            soft::remove(&mut spots, gone);
            laid.remove(gone);
            self.settle(laid.into_iter().zip(spots).map(|(x, spot)| (x.0, spot)).collect());
        }
    }

    /// (Soft look.) Everything shown, where it is.
    fn laid(&self) -> Vec<(Item, soft::Spot)> {
        let sizes = self.items();
        self.places().into_iter().filter_map(|(item, col, row)| Some((item, ((col, row), sizes.iter().find(|x| x.0 == item)?.1)))).collect()
    }

    /// (Soft look.) Lays the controls out by `change`, which gets where they all were before
    /// `item` was taken in hand, and which of them it is.
    fn relaid(&self, item: Item, change: impl FnOnce(&[soft::Spot], usize) -> Vec<soft::Spot>) -> Vec<(Item, soft::Spot)> {
        let mut laid = self.before.as_ref().map_or_else(|| self.laid(), |b| b.items.clone());
        // (One this PC stopped showing meanwhile is in nobody's way.)
        laid.retain(|x| !matches!(x.0, Item::Tile(tile) if !self.tile_available(tile)));
        let Some(i) = laid.iter().position(|x| x.0 == item) else { return laid };
        let spots: Vec<_> = laid.iter().map(|x| x.1).collect();
        laid.iter().map(|x| x.0).zip(change(&spots, i)).collect()
    }

    /// (Soft look.) A control is taken in hand: the others make room from how it all is now.
    fn take_in_hand(&mut self) {
        let (items, rows) = (self.laid(), self.grid_rows());
        self.show_laid(&items);
        self.before = Some(Before { items, rows });
    }

    /// (Soft look.) Shows that layout, without making it the one you chose yet.
    fn show_laid(&mut self, laid: &[(Item, soft::Spot)]) {
        self.arranged.places = laid.iter().map(|&(item, ((col, row), _))| (item, col, row)).collect();
    }

    /// (Soft look.) `item` is `size` from now on: the others make room or close up.
    fn resize_now(&mut self, item: Item, size: Size) {
        let laid = self.relaid(item, |all, i| soft::resize(all, i, size));
        self.arranged.set(item, size);
        self.before = None;
        self.settle(laid);
    }

    /// (Soft look.) `item` is at `to` from now on.
    fn move_now(&mut self, item: Item, to: soft::Place) {
        let laid = self.relaid(item, |all, i| soft::make_room(all, i, (to, all[i].1)));
        self.before = None;
        self.settle(laid);
    }

    /// Lets go of what's held, which stays as it's shown. Whether there was anything.
    fn let_go(&mut self) -> bool {
        let held = self.drag.take().is_some_and(|d| d.started) | self.resizing.take().is_some();
        if self.before.take().is_some() {
            let laid = self.laid();
            self.settle(laid);
        }
        held
    }

    /// How many rows the panel is kept for while something's held: it stays where it is until
    /// that's let go of.
    fn kept_rows(&self) -> Option<f32> {
        self.resizing.map(|h| h.rows).or_else(|| self.before.as_ref().map(|b| b.rows))
    }

    fn add(&mut self, item: Item) {
        match item {
            Item::Playing => self.arranged.playing_at = Some(1.min(self.tiles.len())),
            Item::Tile(t) => {
                self.tiles.push(t);
                if self.soft {
                    self.arranged.set(item, Size::Small);
                } else {
                    self.win_sizes.set(t, Size::Small);
                }
            }
        }
        if self.soft {
            let laid = self.laid();
            self.settle(laid);
        }
    }

    fn rows(n: usize) -> f32 {
        n.div_ceil(3) as f32
    }

    fn width(&self) -> f32 {
        if self.soft { soft::W } else { W }
    }

    /// One slider's row, or in the soft look its card.
    fn slider_h(&self) -> f32 {
        if self.soft { soft::CARD_STEP } else { SLIDER_H }
    }

    /// The battery's charge and whether it's plugged in, if there is one and it's to be shown.
    fn battery(&self) -> Option<(u8, bool)> {
        crate::status::battery_now().filter(|_| self.opts.battery)
    }

    fn grid_rows(&self) -> f32 {
        if self.soft { self.soft_rows() } else { windows_grid::rows(&self.win_grid()) }
    }

    /// Where the ones to add start: right under the controls, which reach further down while
    /// something held needs another row.
    fn spares_y(&self) -> f32 {
        let rows = self.grid_rows();
        grid_end(self.soft, self.kept_rows().map_or(rows, |kept| kept.max(rows)))
    }

    /// Where they start in the panel as it stands. (What moves down meanwhile takes the room of
    /// the ones to add: the sliders and the panel itself keep still.)
    fn stands_y(&self) -> f32 {
        grid_end(self.soft, self.kept_rows().unwrap_or_else(|| self.grid_rows()))
    }

    /// How much shows of something that ends at `bottom` (window pixels): it's gone before it
    /// would reach the sliders.
    fn above_sliders(&self, bottom: f32) -> f32 {
        if self.sliders.is_empty() || self.edit_anim.is_some() {
            return 1.0;
        }
        let top = (self.sliders_y() + self.head()) * self.s;
        ((top - bottom) / (8.0 * self.s)).clamp(0.0, 1.0)
    }

    fn add_h(&self) -> f32 {
        let n = if self.soft { self.spare_items().len() } else { self.spares().len() };
        ADD_H + if self.soft { soft::spare_rows(n) } else { Self::rows(n) * PITCH }
    }

    fn sliders_y(&self) -> f32 {
        if self.plate.is_some() {
            // Count back from the visible foot so a partial row never pushes a slider out.
            let r = self.stage.panel();
            return (r.bottom - r.top) as f32 / self.s - FOOT_H - SLIDER_PAD - self.slider_h() * self.sliders.len() as f32;
        }
        self.stands_y() + self.add_h() * self.add_open + if self.soft { 4.0 } else { SLIDER_PAD } + self.low_from * (1.0 - self.moved())
    }

    fn height(&self) -> f32 {
        self.foot_y() + if self.soft { soft::FOOT_H + self.head() } else { FOOT_H }
    }

    fn foot_y(&self) -> f32 {
        self.sliders_y() + self.slider_h() * self.sliders.len() as f32 + if self.soft { 0.0 } else { SLIDER_PAD }
    }

    /// Room at the top of the soft look for who used the camera or the microphone.
    fn head(&self) -> f32 {
        if self.soft && self.recent.is_some() { soft::HEAD_H } else { 0.0 }
    }

    /// How far down everything is drawn (pixels) while the panel is kept taller than it is:
    /// above the dock, what's at the bottom stays put.
    fn lift(&self) -> f32 {
        let kept = self.hold.max(self.sub_height());
        if kept == 0.0 || self.down || self.kept_rows().is_some() { 0.0 } else { ((kept.max(if self.sub.is_some() { self.height() } else { 0.0 }) - self.height()) * self.s).round() }
    }

    /// The layers that move as it opens and closes.
    fn glass(&self) -> crate::morph::Glass<'_> {
        crate::morph::Glass { panel: &self.panel, content: &self.content, brush: &self.brush, round: &self.round }
    }

    /// The displays whose brightness it shows: every one, or the one it opens on (none if
    /// brightness is turned off in Settings).
    fn displays(&self) -> Vec<isize> {
        match self.opts.brightness_scope() {
            BrightnessScope::Disabled => Vec::new(),
            BrightnessScope::AllDisplays => all_displays(),
            BrightnessScope::CurrentDisplay => vec![self.monitor],
        }
    }

    /// The sliders it shows: brightness for each display that allows it, volume, microphone.
    fn wanted_sliders(&self) -> Vec<Slider> {
        let shown = self.displays();
        let levels = live().brightness;
        let mut v: Vec<Slider> = shown.into_iter().filter(|h| levels.iter().any(|b| b.0 == *h)).map(Slider::Brightness).collect();
        if self.opts.volume {
            v.push(Slider::Volume);
        }
        if self.opts.mic && self.mic.is_some() {
            v.push(Slider::Mic);
        }
        v
    }

    /// Centred above the icons it belongs to, bottom just above the dock, in a window that also
    /// holds the island it grows from (and room for brightness sliders, which can turn up just
    /// after it opens). Returns true if the window moved.
    fn layout(&mut self) -> bool {
        self.layout_from(None)
    }

    fn layout_from(&mut self, old: Option<RECT>) -> bool {
        let soft = crate::settings::soft_look();
        self.sliders = self.wanted_sliders();
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(MonitorFromRect(&self.zone, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                return false;
            }
            if soft != self.soft {
                // (A submenu is measured for the look it was opened in.)
                self.sub = None;
            }
            self.soft = soft;
            let screen = mi.rcMonitor;
            let dpi = crate::dock::flyout_dpi(self.zone);
            let (width, height) = crate::dock::flyout_space(self.zone, self.dock_top, screen, dpi);
            let margin = (8.0 * dpi).round() as i32;
            let bottom = (self.dock_top.min(screen.bottom) - (10.0 * dpi).round() as i32).max(screen.top + 1);
            let tall = self.height().max(self.hold).max(self.sub_height());
            self.s = panel_scale(dpi, width, height, self.width(), tall);
            let s = self.s;
            let (w, h) = ((self.width() * s).round().max(1.0) as i32, (tall * s).round().max(1.0) as i32);
            let centre = (self.zone.left + self.zone.right) / 2;
            let x = crate::gfx::fit(centre - w / 2, screen.left + margin, screen.right - w - margin);
            let panel = above_dock(x, bottom, w, h);
            // A fitted panel still hangs from the same point on the bar.
            let gap = if self.soft { s } else { dpi };
            let mut panel = crate::dock::flyout_rect(self.zone, self.dock_top, screen, (10. * gap) as i32, panel);
            self.stage.loose = self.soft;
            self.down = crate::dock::opens_down(self.zone, self.dock_top, screen);
            self.stage.lift = self.soft && !self.down;
            // (Open, it's never cut: a held slider reaches past the panel.)
            self.stage.slack = 4000.0;
            let _ = if self.soft { self.panel.SetClip(&self.stage.cover) } else { self.panel.SetClip(None) };
            if self.soft && self.down {
                // From the bar it's at the screen's side, right below the bar.
                let top = self.dock_top + (3.0 * s).round() as i32;
                let left = if crate::lang::rtl() { screen.left } else { screen.right - w };
                panel = RECT { left, top, right: left + w, bottom: top + h };
            }
            // The window is as tall as the screen for as long as it's open, and only what's in it
            // moves: Windows moves a window at once but its picture a frame later, so a panel
            // whose window grew with it showed for one frame far from its place.
            let room = RECT { top: screen.top, bottom: screen.bottom, ..panel };
            // Reserve both ends before drawing. A short final window would cut off the first frame.
            let bounds = old.map_or(panel, |r| envelope(r, panel));
            let room = envelope(room, bounds);
            let was = self.stage.panel();
            let moved = self.stage.place(self.hwnd, self.from, self.from_r, panel, room, s);
            if let Some(d) = &mut self.drag {
                let by = ((was.left - panel.left) as f32, (was.top - panel.top) as f32);
                d.at = (d.at.0 + by.0, d.at.1 + by.1);
                d.down = (d.down.0 + by.0, d.down.1 + by.1);
            }
            let _ = self.surface.Resize(SizeInt32 { Width: bounds.right - bounds.left, Height: bounds.bottom - bounds.top });
            if old.is_some() {
                self.stage.clip_to(self.hwnd, bounds);
            }
            let (dark, _) = crate::settings::popup_theme();
            let edge = if dark { Color { A: 40, R: 255, G: 255, B: 255 } } else { Color { A: 30, R: 0, G: 0, B: 0 } };
            let _ = self.round.fit(&self.gfx, &self.panel, if self.soft { 1.0 } else { RADIUS } * s, s.max(1.0).round(), edge);
            self.round.bare(self.soft);
            // (Not while a control is carried or pulled: it reads the settings off the disk
            // and copies the screen behind, and neither changes mid-drag.)
            if self.soft && (self.drag.is_none() && self.resizing.is_none()) {
                let cfg = crate::config::Config::load().0;
                self.shards.get_mut().dress(&self.gfx, &cfg, s);
                self.carry.shards.get_mut().dress(&self.carry.gfx, &cfg, s);
            } else if !self.soft {
                self.shards.get_mut().clear();
                self.carry.shards.get_mut().clear();
                if self.drag.is_none() && self.returning.is_none() {
                    self.hide_held();
                }
            }
            moved
        }
    }

    /// The panel changed size (a slider came or went, or tiles are being chosen): still
    /// growing, it grows on to the new size from where it is; otherwise it's put there,
    /// keeping its bottom. (A change into or out of choosing tiles is finished first.)
    fn reshape(&mut self) {
        // New sliders can wait until release. Keep the screen origin and scale fixed.
        if !self.soft && self.resizing.is_some() {
            return;
        }
        self.finish_edit();
        self.finish_moves();
        let opening = self.stage.moving();
        self.layout();
        if opening {
            self.stage.grow(self.hwnd, &self.gfx.compositor, &self.glass(), true);
        } else {
            self.stage.rest(&self.glass());
        }
    }

    fn relayout(&mut self) {
        self.reshape();
        self.draw();
    }

    fn skip_glide(&self) -> bool {
        if self.soft { crate::motion::still() } else { crate::motion::reduced() }
    }

    fn start_plate(&mut self, from: RECT, old_scale: f32) {
        let to = self.stage.panel();
        self.stage.rest(&self.glass());
        if from != to || old_scale != self.s {
            self.plate = Some(Plate { from, to, old_scale, scale: self.s, progress: 0.0 });
            self.step_plate(0.0);
        }
    }

    fn step_plate(&mut self, t: f32) {
        let Some(plate) = &mut self.plate else { return };
        plate.progress = t;
        let (r, scale) = plate.at(t);
        self.s = scale;
        if let Some(d) = &mut self.drag {
            let was = self.stage.panel();
            d.at.0 += (was.left - r.left) as f32;
            d.at.1 += (was.top - r.top) as f32;
        }
        self.stage.set_panel(r);
        let (x, y) = self.stage.base();
        // Move the existing rounded border with the drawing, on the same clock.
        let _ = self.panel.SetOffset(crate::gfx::v3(x, y, 0.0));
        let _ = self.panel.SetSize(v2((r.right - r.left) as f32, (r.bottom - r.top) as f32));
        if t >= 1.0 {
            self.plate = None;
            self.stage.clip_to(self.hwnd, r);
        }
    }

    fn toggle_editing(&mut self) {
        // Pressed again while it's still changing, it turns round from where it is.
        let from = self.edit_t;
        self.finish_edit();
        self.edit_t = from;
        if self.let_go() {
            self.keep();
        }
        self.clear_preview();
        self.finish_moves();
        if self.soft && !self.editing {
            self.freeze_sizes();
        }
        let old = self.stage.panel();
        let old_scale = self.s;
        self.editing = !self.editing;
        self.hover = None;
        if self.skip_glide() {
            self.relayout();
            return;
        }
        self.edit_anim = Some((std::time::Instant::now(), self.edit_t));
        // Should no frame come to finish the change, this does: the badges, the handles and
        // "Done" must show (or go) either way. Ending the change takes the timer with it.
        unsafe { SetTimer(self.hwnd, TIMER_EDIT, edit_ms() as u32 + 100, None) };
        // Laid out with the whole "Add" section while it changes: the panel at its tallest.
        if self.soft {
            self.add_open = 1.0;
            // Nothing's behind the pieces of glass: the panel stays that tall, and they move.
            self.hold = self.height();
            self.layout();
            self.add_open = self.edit_t;
            self.stage.rest(&self.glass());
            // Getting ready (the window, the new pieces of glass) takes a while: the movement
            // is timed from when that's on screen, or its start would be skipped.
            self.draw();
            self.edit_anim = Some((std::time::Instant::now(), from));
            self.frames.start(self.hwnd, WM_APP_FRAME);
            return;
        }
        self.add_open = if self.editing { 1.0 } else { 0.0 };
        self.layout_from(Some(old));
        self.start_plate(old, old_scale);
        self.add_open = from;
        self.draw();
        self.edit_anim = Some((std::time::Instant::now(), from));
        self.frames.start(self.hwnd, WM_APP_FRAME);
    }

    /// A frame of the screen while something moves.
    fn on_frame(&mut self) {
        if let Some(held) = self.resizing.filter(|_| !self.soft && self.pull_pending.get()) {
            self.pull_pending.set(false);
            let size = held.win_size(self.preview);
            if self.preview != Some(size) {
                self.move_tiles(|q| q.preview = Some(size));
                return;
            }
            // Coverage changes even when the grid stays put.
            if self.move_anim.is_none() {
                self.render();
            }
        }
        if self.edit_anim.is_some() {
            self.edit_step();
        }
        let coming = self.step_sub();
        let gliding = self.move_anim.is_some();
        if let Some(since) = self.move_anim {
            if since.elapsed().as_secs_f32() * 1000.0 >= tile_ms() {
                self.step_plate(1.0);
                self.finish_moves();
                if self.open {
                    if self.soft {
                        self.layout();
                    }
                    self.stage.rest(&self.glass());
                }
            } else if self.plate.is_some() {
                self.step_plate(self.move_progress());
            }
            self.render();
        }
        let turning = self.turn_knob();
        // (One more frame after the last movement, to draw it at rest.)
        let moving = self.moves_on.borrow().busy();
        if (moving || self.was_moving) && self.edit_anim.is_none() && self.move_anim.is_none() && !turning {
            let done = !gliding && moving && self.draw_moving();
            if !done && self.soft {
                self.draw();
            } else if !done && !gliding {
                self.render();
            }
        } else {
            self.moved_in = None;
        }
        self.was_moving = moving;
        if self.edit_anim.is_none() && self.move_anim.is_none() && !turning && !moving && !coming {
            self.frames.stop();
        }
    }

    /// The knob that's held turns to glass, and back once it's let go. Whether it's still at it.
    fn turn_knob(&mut self) -> bool {
        let to = if self.sliding.is_some() { 1.0 } else { 0.0 };
        if !self.soft || self.knob.1 == to {
            return false;
        }
        let passed = self.knob.2.elapsed().as_secs_f32().min(0.05) * 1000.0;
        self.knob.2 = std::time::Instant::now();
        // (The same pace as the ones in Settings.)
        self.knob.1 += (to - self.knob.1) * (1.0 - 0.72f32.powf(passed / 15.625));
        if (to - self.knob.1).abs() < 0.01 || crate::motion::reduced() {
            self.knob.1 = to;
        }
        if !self.draw_knob() {
            self.draw();
        }
        true
    }

    /// Draws only the slider whose knob is turning. False if something else may have changed as well.
    fn draw_knob(&self) -> bool {
        let still = self.sub.is_none() && self.drag.is_none() && self.resizing.is_none() && self.returning.is_none() && self.plate.is_none()
            && self.edit_anim.is_none() && self.move_anim.is_none() && !self.moves_on.borrow().busy() && !self.was_moving && !self.glide.borrow().stale;
        let Some(i) = self.knob.0.and_then(|sl| self.sliders.iter().position(|&x| x == sl)).filter(|_| still) else { return false };
        let Ok(size) = self.surface.Size() else { return false };
        let card = self.scaled(soft::card(i, self.sliders_y()));
        let r = pixels_round(card, 4.0 * self.s, self.lift());
        let part = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(size.Width as i32), bottom: r.bottom.min(size.Height as i32) };
        part.left < part.right && part.top < part.bottom && self.paint_on(&self.surface, true, None, Some(part)).is_ok()
    }

    fn hold_knob(&mut self, sl: Slider) {
        if self.soft {
            let far = if self.knob.0 == Some(sl) { self.knob.1 } else { 0.0 };
            self.knob = (Some(sl), far, std::time::Instant::now());
            self.frames.start(self.hwnd, WM_APP_FRAME);
        }
    }

    /// How far tiles have glided to their new places (0 to 1, eased: quick to start, a soft landing).
    fn moved(&self) -> f32 {
        self.plate.map_or_else(|| self.move_progress(), |plate| plate.progress)
    }

    fn move_progress(&self) -> f32 {
        if !self.soft && self.move_anim.is_none() && self.add_from.is_some() {
            return 0.0;
        }
        let t = self.move_anim.map_or(1.0, |since| (since.elapsed().as_secs_f32() * 1000.0 / tile_ms()).min(1.0));
        if self.soft || self.settling || self.resizing.is_some() { spring(t) } else { 1.0 - (1.0 - t).powi(3) }
    }

    /// Where the "Add" heading is drawn now (window pixels), gliding with the tiles.
    fn add_y(&self) -> f32 {
        let to = (self.spares_y() + self.head()) * self.s;
        self.add_from.map_or(to, |from| from + (to - from) * self.moved())
    }

    fn tile_rects(&self) -> Vec<(Item, D2D_RECT_F, bool)> {
        let eased = self.moved();
        let placed = if self.soft { self.placed() } else { self.win_grid() };
        let mut all: Vec<_> = placed.into_iter().map(|(item, r, _)| (item, self.scaled(r), false)).collect();
        if self.editing {
            if self.soft {
                all.extend(self.spare_items().into_iter().enumerate().map(|(i, item)| (item, self.rect(Hit::Spare(i)), true)));
            } else {
                let top = self.spares_y() + ADD_H;
                all.extend(self.spares().into_iter().enumerate().map(|(i, t)| (Item::Tile(t), self.scaled(windows_grid::spare(i, top)), true)));
            }
        }
        for (item, r, _) in all.iter_mut() {
            if let Some((_, from)) = self.moves.iter().find(|(m, _)| m == item) {
                *r = lerp_rect(*from, *r, eased);
            }
        }
        all
    }

    /// Keep the old positions so even a second move starts where the first left off.
    fn move_tiles(&mut self, change: impl FnOnce(&mut Quick)) {
        let before = self.tile_rects();
        let add_before = self.add_y();
        let (old_h, old_panel, old_scale) = (self.height(), self.stage.panel(), self.s);
        let old_sliders = self.sliders_y();
        self.finish_moves();
        let was_held = self.kept_rows().is_some();
        change(self);
        crate::liquid::gliding(350);
        let let_go = was_held && self.kept_rows().is_none();
        let previewing = !self.soft && self.resizing.is_some();
        if self.skip_glide() {
            self.dropped = None;
            self.finish_moves();
            if !previewing {
                self.layout();
            }
            self.stage.rest(&self.glass());
            self.render();
            return;
        }
        if self.soft {
            self.hold = old_h.max(self.height());
            self.layout();
            if self.s != old_scale {
                self.hold = 0.0;
                self.layout();
                self.stage.rest(&self.glass());
                self.draw();
                return;
            }
        } else if !previewing {
            self.layout_from(Some(old_panel));
        }
        let panel = self.stage.panel();
        // Windows tiles ride on the plate. Loose glass needs the screen offset itself.
        let dy = if self.soft && let_go { old_panel.top as f32 - (panel.top as f32 + self.lift()) } else { 0.0 };
        let now = self.tile_rects();
        let held = self.drag.is_some() || self.resizing.is_some() || self.dropped.is_some();
        self.hops = soft::hops(&before, &now, dy, !self.soft && !held);
        self.moves = now
            .iter()
            .filter_map(|(tile, to, _)| {
                let (_, from, _) = before.iter().find(|(b, _, _)| b == tile)?;
                let from = D2D_RECT_F { top: from.top + dy, bottom: from.bottom + dy, ..*from };
                (from != *to && !self.hops.iter().any(|h| h.item == *tile)).then_some((*tile, from))
            })
            .collect();
        if let Some(dropped) = self.dropped.take() {
            // (This one glides from where it was dropped, whether or not its place changed.)
            self.moves.retain(|(t, _)| *t != dropped.0);
            let r = dropped.1;
            self.moves.push((dropped.0, D2D_RECT_F { top: r.top + dy, bottom: r.bottom + dy, ..r }));
        }
        self.add_from = Some(add_before + dy);
        self.slid = dy;
        if self.soft {
            self.move_grows = dy != 0.0;
            if self.move_grows {
                let _ = self.brush.SetVerticalAlignmentRatio(1.0);
                self.stage.slide(&self.gfx.compositor, &self.glass(), old_panel, tile_ms() as u32);
            }
            self.low_from = old_sliders - self.sliders_y() + dy / self.s;
            self.stage.rest(&self.glass());
        } else if !previewing {
            self.start_plate(old_panel, old_scale);
        }
        // (Its first picture is the start of the way, not the end.)
        self.move_anim = Some(std::time::Instant::now());
        self.frames.start(self.hwnd, WM_APP_FRAME);
        self.glide.borrow_mut().stale = true;
        self.render();
        // (Making those pictures takes a moment: timed from here, its start isn't skipped.)
        self.move_anim = Some(std::time::Instant::now());
    }

    /// Tiles on the move are put where they're going (the caller draws).
    fn finish_moves(&mut self) {
        self.plate = None;
        self.moves.clear();
        self.hops.clear();
        self.move_anim = None;
        self.settling = false;
        self.returning = None;
        self.hold = 0.0;
        self.low_from = 0.0;
        self.slid = 0.0;
        self.add_from = None;
        if std::mem::take(&mut self.move_grows) {
            let _ = self.brush.SetVerticalAlignmentRatio(0.0);
        }
    }

    /// The dragged tile's rectangle, where the mouse has it.
    fn drag_rect(&self, d: &Drag) -> D2D_RECT_F {
        let r = self.scaled(self.button(d.item).0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (mut grab_x, mut grab_y) = d.grab;
        if self.soft {
            // As big as it is, held where it was taken.
            (grab_x, grab_y) = (grab_x.min(w - h * 0.3), grab_y.min(h));
        }
        let (l, t) = (d.at.0 - grab_x, d.at.1 - grab_y - self.lift());
        D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
    }

    /// The mouse moved while a tile is held: past a few pixels it's a drag, and the tiles
    /// make room where it would land.
    fn drag_to(&mut self, x: f32, y: f32) {
        let Some(mut d) = self.drag else { return };
        d.at = (x, y);
        if !d.started && ((x - d.down.0).powi(2) + (y - d.down.1).powi(2)).sqrt() > 6.0 * self.s {
            d.started = true;
            self.hover = None;
        }
        self.drag = Some(d);
        if !d.started {
            return;
        }
        if self.soft {
            if self.before.is_none() {
                self.take_in_hand();
            }
            self.aim();
            self.place_held();
            return;
        }
        let Item::Tile(dragged) = d.item else { return };
        let mut shown: Vec<_> = self.visible_tiles().map(|(_, t)| t).collect();
        let Some(from) = shown.iter().position(|&t| t == dragged) else { return };
        let to = self.drop_index(&shown, from, self.drag_rect(&d));
        if to != from {
            shown.remove(from);
            shown.insert(to, dragged);
            self.move_tiles(|q| q.reorder(shown));
        } else {
            self.draw();
        }
    }

    /// (Soft look.) Finds the place the carried control is over, and has the others make room.
    fn aim(&mut self) {
        let (Some(d), Some(before)) = (self.drag.filter(|d| d.started), &self.before) else { return };
        let Some(i) = before.items.iter().position(|x| x.0 == d.item) else { return };
        let all: Vec<_> = before.items.iter().map(|x| x.1).collect();
        let (home, size) = all[i];
        let to = soft::aim(self.in_places(self.drag_rect(&d)), size, before.rows as usize, d.aim).unwrap_or(home);
        if to == d.aim {
            return;
        }
        if let Some(d) = &mut self.drag {
            d.aim = to;
        }
        unsafe {
            if soft::is_free(&all, i, (to, size)) {
                let _ = KillTimer(self.hwnd, TIMER_AIM);
                self.carry_over();
            } else {
                SetTimer(self.hwnd, TIMER_AIM, DWELL, None);
            }
        }
    }

    /// The others make room at the place the carried control is over.
    fn carry_over(&mut self) {
        let Some(d) = self.drag.filter(|d| d.started && self.before.is_some()) else { return };
        let laid = self.relaid(d.item, |all, i| soft::make_room(all, i, (d.aim, all[i].1)));
        self.move_tiles(|q| q.show_laid(&laid));
    }

    /// The held tile is let go. Returns true if it was dragged (so it's not a click): it glides
    /// from where it was dropped into its place, and the new order is kept.
    fn drop_tile(&mut self) -> bool {
        let Some(d) = self.drag else { return false };
        if !d.started {
            self.drag = None;
            return false;
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_AIM);
        }
        self.dropped = Some((d.item, self.drag_rect(&d)));
        if self.soft {
            self.carry.set_down(tile_ms() as u32);
        }
        self.move_tiles(|q| {
            q.drag = None;
            q.returning = Some(d.item);
            if q.before.is_some() {
                q.move_now(d.item, d.aim);
            }
        });
        self.keep();
        true
    }

    /// The mouse moved while a control's corner is held: it takes the size pulled to.
    fn resize_to(&mut self, x: f32, y: f32) {
        let Some(held) = self.resizing else { return };
        let panel = self.stage.panel();
        let pull = ((panel.left as f32 + x - held.at.0) / self.s, (panel.top as f32 + y - held.at.1) / self.s);
        let p = (held.grab.0 + pull.0, held.grab.1 + pull.1);
        if let Some(held) = &mut self.resizing {
            held.pull = pull;
        }
        if !self.soft {
            if held.pull != pull && !self.pull_pending.get() {
                self.pull_pending.set(true);
                self.frames.start(self.hwnd, WM_APP_FRAME);
            }
            return;
        }
        let now = self.place_of(held.item).1;
        let from = soft::cell((held.col, held.row), Size::Small);
        let size = soft::pulled(held.item, p, (from.left, from.top), held.col, now, soft::ROOM);
        if size != now {
            // The others make room as it nears the next size, and come back as it leaves.
            let laid = self.relaid(held.item, |all, i| soft::resize(all, i, size));
            self.move_tiles(|q| {
                q.arranged.set(held.item, size);
                q.show_laid(&laid);
            });
        } else if held.pull != pull {
            self.draw();
        }
    }

    /// The corner is let go: the order follows where everything is now.
    fn end_resize(&mut self) -> bool {
        let Some(held) = self.resizing else { return false };
        if !self.soft {
            self.dropped = Some((held.item, self.scaled(held.win_rect())));
            let size = held.win_size(None);
            let order = self.order_around(held, size);
            self.move_tiles(|q| {
                q.resizing = None;
                q.clear_preview();
                q.reorder(order);
                q.hover = None;
                q.pressed = None;
                q.returning = Some(held.item);
                q.set_size(held.item, size);
            });
            self.keep();
            return true;
        }
        let from = soft::cell((held.col, held.row), Size::Small);
        let p = (held.grab.0 + held.pull.0, held.grab.1 + held.pull.1);
        let size = soft::pulled(held.item, p, (from.left, from.top), held.col, self.place_of(held.item).1, soft::NEAREST);
        // It glides to its size from where the corner was let go.
        self.dropped = self.tile_rects().into_iter().find(|x| Some(x.0) == self.resizing.map(|r| r.item)).map(|x| (x.0, self.pulled_rect(x.0, x.1)));
        self.move_tiles(|q| {
            q.resizing = None;
            q.settling = true;
            q.resize_now(held.item, size);
        });
        self.keep();
        true
    }

    /// A step of [`Quick::toggle_editing`]'s change: its small touches, redrawn.
    fn edit_step(&mut self) {
        let Some((since, from)) = self.edit_anim else { return };
        let to = if self.editing { 1.0 } else { 0.0 };
        let t = (since.elapsed().as_secs_f32() * 1000.0 / edit_ms()).min(1.0);
        // Keep the badges in step with the moving edge.
        let eased = if self.soft { spring(t) } else { 1.0 - (1.0 - t).powi(3) };
        self.edit_t = from + (to - from) * eased;
        self.add_open = self.edit_t;
        self.step_plate(eased);
        if t >= 1.0 {
            self.relayout();
        } else {
            self.draw();
        }
    }

    /// Ends a change into or out of choosing tiles (if one is under way): laid out as chosen,
    /// with the picture whole again. The caller lays it out and draws it.
    fn finish_edit(&mut self) {
        if self.edit_anim.take().is_some() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_EDIT);
            }
        }
        self.add_open = if self.editing { 1.0 } else { 0.0 };
        self.edit_t = self.add_open;
        self.hold = 0.0;
        self.plate = None;
    }

    // ---- geometry (window pixels)

    fn rect(&self, hit: Hit) -> D2D_RECT_F {
        let s = self.s;
        let r = |l: f32, t: f32, w: f32, h: f32| D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + h) * s };
        if self.soft {
            let (icon, track) = (|b: D2D_RECT_F| soft::level_icon(b), |b: D2D_RECT_F| soft::track(b));
            let bar = |sl: Slider| soft::bar(soft::card(self.sliders.iter().position(|&x| x == sl).unwrap_or(0), self.sliders_y()), self.devices_for(sl));
            return self.scaled(match hit {
                Hit::Tile(i) => self.tiles.get(i).map_or_else(Default::default, |&t| self.place_of(Item::Tile(t)).0),
                Hit::Grip(item) => soft::grip(self.place_of(item).0),
                Hit::Open(item) => {
                    let (r, size) = self.place_of(item);
                    soft::opener(item, r, size)
                }
                Hit::More(sl) => {
                    let c = soft::card(self.sliders.iter().position(|&x| x == sl).unwrap_or(0), self.sliders_y());
                    D2D_RECT_F { bottom: c.top + 28.0, right: c.left + (c.right - c.left) * 0.6, ..c }
                }
                Hit::Spare(i) => soft::spare(i, self.spares_y() + ADD_H),
                Hit::Icon(sl) => icon(bar(sl).0),
                Hit::Track(sl) => track(bar(sl).0),
                Hit::Devices(sl) => bar(sl).1,
                Hit::Playing => self.place_of(Item::Playing).0,
                Hit::Media(i) => {
                    let (card, size) = self.place_of(Item::Playing);
                    if card.right > card.left { soft::play_button(i, card, size) } else { card }
                }
                Hit::Recent => soft::recent(self.recent.as_ref()),
                foot => soft::foot(foot, self.foot_y(), self.battery().is_some()),
            });
        }
        let row = |sl: Slider| self.sliders_y() + SLIDER_H * self.sliders.iter().position(|&x| x == sl).unwrap_or(0) as f32;
        match hit {
            Hit::Tile(i) => self.tiles.get(i).map_or_else(Default::default, |&t| self.scaled(self.button(Item::Tile(t)).0)),
            Hit::Grip(item) => self.scaled(soft::grip(self.button(item).0)),
            Hit::Open(item) => self.scaled(windows_grid::opener(item, self.button(item).0)),
            Hit::More(_) => r(0.0, 0.0, 0.0, 0.0),
            Hit::Spare(i) => self.scaled(windows_grid::spare(i, self.spares_y() + ADD_H)),
            // (The signs end on the tiles' edges, not the buttons round them.)
            Hit::Edit => r(W - SIDE - 106.0, self.foot_y() + 6.0, 36.0, 36.0),
            Hit::Icon(sl) => r(SIDE - 10.0, row(sl) + 6.0, 36.0, 36.0),
            Hit::Track(sl) => r(SIDE + 30.0, row(sl) + 6.0, W - SIDE * 2.0 - 30.0 - 44.0 - self.arrow_room(), 36.0),
            Hit::Devices(sl) => r(W - SIDE - 20.0, row(sl) + 6.0, 28.0, 36.0),
            Hit::Battery => r(SIDE - 8.0, self.foot_y() + 6.0, 84.0, 36.0),
            Hit::Settings => r(W - SIDE - 66.0, self.foot_y() + 6.0, 36.0, 36.0),
            Hit::Power => r(W - SIDE - 26.0, self.foot_y() + 6.0, 36.0, 36.0),
            // (Only the soft look has these.)
            Hit::Playing | Hit::Media(_) | Hit::Recent => r(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// Whether a slider has the arrow for choosing the device (speakers or microphone).
    fn devices_for(&self, sl: Slider) -> bool {
        // (The Windows look's brightness slider has an arrow to the screens' submenu.)
        match sl {
            Slider::Volume | Slider::Mic => self.opts.devices,
            Slider::Brightness(_) => !self.soft,
        }
    }

    /// Room kept at the right of every slider for the arrows, so the sliders all line up.
    fn arrow_room(&self) -> f32 {
        if self.sliders.iter().any(|&sl| self.devices_for(sl)) { 30.0 } else { 0.0 }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        // Nothing is where it's laid out while the panel changes size for choosing tiles (a
        // third of a second), while tiles glide to new places, or while it closes: no clicking what's
        // hidden or moving (a click on a gliding tile could take away the one under it). "Edit"
        // and "Done" stay put, and can be pressed again at once.
        if self.move_anim.is_some() || !self.open || self.sub.is_some() {
            return None;
        }
        let inside = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if self.edit_anim.is_some() {
            // (In the Windows looks too: the panel is moved on the same clock as its drawing, so
            // the button is where it shows.)
            let r = self.rect(Hit::Edit);
            let lift = self.lift();
            return inside(D2D_RECT_F { top: r.top + lift, bottom: r.bottom + lift, ..r }).then_some(Hit::Edit);
        }
        let mut all: Vec<Hit> = Vec::new();
        if self.soft {
            if self.editing {
                // (The corners first: they reach a little past their controls.)
                all.extend(self.items().into_iter().map(|x| Hit::Grip(x.0)));
            }
            if !self.editing {
                all.extend(self.visible_tiles().map(|(_, t)| Hit::Open(Item::Tile(t))));
            }
            all.extend(self.visible_tiles().map(|(i, _)| Hit::Tile(i)));
        } else {
            // Pack once per mouse message, not once per hit target.
            for (item, r, _) in self.win_grid() {
                if self.editing && inside(self.scaled(soft::grip(r))) {
                    return Some(Hit::Grip(item));
                }
                if inside(self.scaled(r)) {
                    return self.hit_of(item);
                }
            }
        }
        if !self.editing {
            if !self.soft {
                // (The arrows are on the tiles, so they come first.)
                let arrows: Vec<Hit> = self.visible_tiles().map(|(_, t)| Hit::Open(Item::Tile(t))).collect();
                all.splice(0..0, arrows);
            }
            all.extend(self.sliders.iter().filter(|_| self.soft).map(|&sl| Hit::More(sl)));
        }
        if self.editing {
            all.extend((0..if self.soft { self.spare_items().len() } else { self.spares().len() }).map(Hit::Spare));
        }
        all.push(Hit::Edit);
        all.push(Hit::Settings);
        all.push(Hit::Power);
        if self.battery().is_some() {
            all.push(Hit::Battery);
        }
        if self.head() > 0.0 {
            all.push(Hit::Recent);
        }
        if self.soft && self.arranged.playing_at.is_some() {
            if let Some(n) = self.now.as_ref().filter(|_| !self.editing) {
                all.extend([n.can_prev, n.can_toggle, n.can_next].into_iter().enumerate().filter(|b| b.1).map(|b| Hit::Media(b.0)));
            }
            if self.editing || self.now.is_some() {
                all.push(Hit::Playing);
            }
        }
        for &sl in &self.sliders {
            all.push(Hit::Icon(sl));
            all.push(Hit::Track(sl));
            if self.devices_for(sl) {
                all.push(Hit::Devices(sl));
            }
        }
        all.into_iter().find(|&h| inside(self.rect(h)))
    }

    fn value(&self, sl: Slider) -> f32 {
        match sl {
            Slider::Volume => self.volume.map_or(0.0, |(v, _)| v),
            Slider::Brightness(h) => live().brightness.iter().find(|b| b.0 == h).map_or(0.0, |b| b.1),
            Slider::Mic => self.mic.map_or(0.0, |(v, _)| v),
        }
    }

    /// The line of a slider in the soft look (a little shorter than what can be clicked).
    fn line(&self, sl: Slider) -> D2D_RECT_F {
        soft::line_in(self.rect(Hit::Track(sl)), self.s)
    }

    /// The level the mouse at x points to on a slider's track.
    fn level_at(&self, sl: Slider, x: f32) -> f32 {
        if self.soft {
            let r = self.line(sl);
            return ((x - r.left) / (r.right - r.left)).clamp(0.0, 1.0);
        }
        let r = self.rect(Hit::Track(sl));
        let pad = 10.0 * self.s;
        ((x - r.left - pad) / (r.right - r.left - pad * 2.0)).clamp(0.0, 1.0)
    }

    fn set(&mut self, sl: Slider, level: f32) {
        let silent = |q: &Quick| (q.volume.map(|v| v.1), q.mic.map(|m| m.1));
        let was = silent(self);
        match sl {
            Slider::Volume => {
                crate::status::set_volume(level);
                self.volume = crate::status::volume();
            }
            Slider::Brightness(h) => {
                if live().brightness.iter().any(|b| b.0 == h) {
                    set_brightness(h, level);
                }
            }
            Slider::Mic => {
                crate::audio::set_mic(level);
                self.mic = crate::audio::mic();
            }
        }
        // (Pulled along, only its own card changes.)
        let pulled = self.soft && self.sliding == Some(sl) && self.knob.0 == Some(sl) && self.knob.1 > 0.0;
        if !(pulled && silent(self) == was && self.draw_knob()) {
            self.draw();
        }
    }

    /// Starts `key` moving, unless animations are off.
    fn play(&self, key: Key, m: Move) {
        // (The Windows look moves the same way but never past its size, and follows Windows'
        // own switch.)
        let m = if !self.soft && m == Move::Bounce { Move::Press } else { m };
        if !crate::motion::reduced() && (self.soft || crate::motion::windows_animates()) {
            self.moves_on.borrow_mut().start(key, m, crate::motion::msf(m.ms(), crate::motion::Kind::Popup));
            self.frames.start(self.hwnd, WM_APP_FRAME);
        }
    }

    /// What `key` shows as it's drawn: a change from last time is animated. (`known` false:
    /// Windows hasn't said yet.)
    fn note(&self, key: Key, symbol: Option<Symbol>, on: bool, known: bool) {
        if !known {
            return;
        }
        let before = {
            let mut shown = self.shown.borrow_mut();
            match shown.iter_mut().find(|x| x.0 == key) {
                Some(x) => Some(std::mem::replace(x, (key, symbol, on))),
                None => {
                    shown.push((key, symbol, on));
                    None
                }
            }
        };
        let Some((_, was, was_on)) = before else { return };
        if was != symbol && let Some(old) = was {
            // Wi-Fi coming on lights up; any other new symbol takes over from the old one.
            self.play(key, if old == Symbol::WifiOff { Move::Fill } else { Move::Swap(old) });
        }
        if was_on != on {
            self.play(key, Move::Light);
        }
    }

    /// What a click on `hit` sets moving.
    fn clicked(&self, hit: Hit) {
        let (key, m) = match hit {
            Hit::Tile(_) => {
                let Some(Item::Tile(tile)) = self.item_of(hit) else { return };
                let key = Key::Item(Item::Tile(tile));
                // (As it shows now: a click turns it the other way.)
                let on = self.shown.borrow().iter().any(|x| x.0 == key && x.2);
                (key, fx::for_tile(tile, on))
            }
            Hit::Icon(sl @ Slider::Volume) => (Key::Level(sl), Move::Sweep),
            Hit::Icon(sl @ Slider::Mic) => (Key::Level(sl), Move::Bob),
            Hit::Media(0) => (Key::Media(0), Move::Back),
            Hit::Media(2) => (Key::Media(2), Move::Forward),
            Hit::Media(i) => (Key::Media(i), Move::Bounce),
            Hit::Settings => (Key::Hit(hit), Move::Turn),
            Hit::Devices(_) => (Key::Hit(hit), Move::Sway),
            Hit::Power => (Key::Hit(hit), Move::Bounce),
            _ => return,
        };
        self.play(key, m);
    }

    /// Draws it all again: something on it changed.
    fn draw(&self) {
        if !self.soft && self.resizing.is_some() {
            self.pull_pending.set(true);
            self.frames.start(self.hwnd, WM_APP_FRAME);
            return;
        }
        self.glide.borrow_mut().stale = true;
        self.render();
    }

    /// A frame while only symbols move: just where they are is drawn again. False if it has to
    /// be all of it.
    fn draw_moving(&mut self) -> bool {
        let whole = self.sub.is_none() && self.drag.is_none() && self.resizing.is_none() && self.returning.is_none() && self.sliding.is_none() && self.plate.is_none();
        let places: Option<Vec<D2D_RECT_F>> = self.moves_on.borrow().busy_ones().map(|key| self.place_of_key(key)).collect();
        let now = places.filter(|p| whole && !p.is_empty()).map(|p| {
            let (edge, lift) = (4.0 * self.s, self.lift());
            p.into_iter().map(|r| pixels_round(r, edge, lift)).fold(RECT { left: i32::MAX, top: i32::MAX, right: 0, bottom: 0 }, |a, r| RECT { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), bottom: a.bottom.max(r.bottom) })
        });
        // (What has just stopped is still shown as it was on the way: drawn once more, at rest.
        // The first frame is all drawn: a click changes more than its symbol.)
        let before = std::mem::replace(&mut self.moved_in, now);
        let (Some(a), Some(b)) = (now, before) else { return false };
        let Ok(size) = self.surface.Size() else { return false };
        let part = RECT { left: a.left.min(b.left).max(0), top: a.top.min(b.top).max(0), right: a.right.max(b.right).min(size.Width as i32), bottom: a.bottom.max(b.bottom).min(size.Height as i32) };
        part.left < part.right && part.top < part.bottom && self.paint_on(&self.surface, true, None, Some(part)).is_ok()
    }

    /// Where what `key` moves is, with the button it's on (window pixels).
    fn place_of_key(&self, key: Key) -> Option<D2D_RECT_F> {
        let of = |item: Item| self.tile_rects().into_iter().find(|x| x.0 == item).map(|x| x.1);
        match key {
            Key::Item(item) => of(item),
            Key::Media(_) => of(Item::Playing),
            Key::Level(sl) => Some(self.rect(Hit::Icon(sl))),
            Key::Hit(hit) => Some(self.rect(hit)),
        }
    }

    /// Shows it as it is now. While the soft look's controls glide, only where they are has
    /// changed (and the size of one being resized), so the rest of the pictures are kept.
    fn render(&self) {
        // (A control on a held corner changes size at every move: it's all drawn then.)
        if self.soft && self.move_anim.is_some() && self.resizing.is_none() && !self.settling && self.edit_anim.is_none() && !self.moves_on.borrow().busy() {
            let _ = self.paint_gliding();
        } else {
            self.glide.borrow_mut().hide();
            let _ = self.paint(true);
            if self.soft {
                self.shards.borrow_mut().show(&self.gfx, &self.panel, &self.pieces.borrow());
                let _ = self.paint_held();
            } else {
                let _ = self.paint_win_held();
            }
        }
        self.glide.borrow_mut().stale = false;
    }

    /// Draws the panel's own picture; `controls`: the soft look's controls on it.
    fn paint(&self, controls: bool) -> Result<()> {
        if !self.soft {
            self.held_at.set(None);
        }
        self.paint_on(&self.surface, controls, None, None)
    }

    /// The Windows looks' carried tile, on its own surface in its own window: whole wherever
    /// it's taken. (After the panel: only one drawing at a time.)
    fn paint_win_held(&self) -> Result<()> {
        let Some((hit, Item::Tile(tile), r)) = self.held_at.get() else {
            self.hide_held();
            return Ok(());
        };
        let (w, h) = self.win_held_size(r);
        // Reserve the whole return trip before its clock starts.
        if self.returning.is_none() || self.move_anim.is_none() {
            let size = if self.returning.is_some() {
                let scale = self.plate.map_or(self.s, |p| p.old_scale.max(p.scale));
                windows_grid::carry_size(scale)
            } else {
                SizeInt32 { Width: w, Height: h }
            };
            self.held_surface.Resize(size)?;
        }
        self.paint_on(&self.held_surface, true, Some((hit, tile, r)), None)?;
        self.show_win_held(r, (w, h));
        Ok(())
    }

    /// Draws it on `surface` (`part`: only there, the rest stays as it was).
    fn paint_on(&self, surface: &CompositionDrawingSurface, controls: bool, only: Option<(Hit, Tile, D2D_RECT_F)>, part: Option<RECT>) -> Result<()> {
        let s = self.s;
        let (dark, accent) = crate::settings::popup_theme();
        // How round the tiles and buttons are.
        let (tile_r, button_r) = (4.0 * s, 4.0 * s);
        let ink = if dark { (1.0, 1.0, 1.0) } else { (0.0, 0.0, 0.0) };
        let l = live();
        let muted = self.volume.is_some_and(|(_, m)| m);
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw_part(&interop, part.as_ref(), &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96.0, 96.0);
            if let Some(p) = part {
                off = POINT { x: off.x - p.left, y: off.y - p.top };
                ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
                ctx.PushAxisAlignedClip(&D2D_RECT_F { left: p.left as f32, top: p.top as f32, right: p.right as f32, bottom: p.bottom as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
            }
            // (One tile by itself: from its own corner, a margin round it.)
            let shift = only.map_or((0.0, 0.0), |(_, _, r)| {
                let edge = (12.0 * s).ceil();
                (r.left - edge, r.top - edge)
            });
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 - shift.0, off.y as f32 - shift.1));
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let mut main = || -> Result<()> {
                let brush = |a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink.0, g: ink.1, b: ink.2, a }, None);
                let accent_b = ctx.CreateSolidColorBrush(&accent, None)?;
                let on_accent = ctx.CreateSolidColorBrush(&if dark { D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } } else { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }, None)?;
                let text = |txt: &str, r: D2D_RECT_F, size: f32, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush, font: PCWSTR| -> Result<()> {
                    let fmt = self.dwrite.text_format(font, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, crate::lang::locale())?;
                    fmt.SetTextAlignment(align)?;
                    fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                    let _ = fmt.SetTrimming(&trim, None);
                    let wide: Vec<u16> = txt.encode_utf16().collect();
                    ctx.say(&wide, &fmt, &r, b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    Ok(())
                };
                let ui = w!("Segoe UI Variable Text");
                let icons = w!("Segoe Fluent Icons");
                let hover_fill = brush(if dark { 0.08 } else { 0.05 })?;
                // Drawn see-through (`k`: 0 to 1) as a whole: what's fading in or out.
                let faded = |k: f32, draw: &mut dyn FnMut() -> Result<()>| -> Result<()> {
                    if k >= 0.999 {
                        return draw();
                    }
                    let mut layer = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: D2D_RECT_F { left: -1.0e7, top: -1.0e7, right: 1.0e7, bottom: 1.0e7 },
                        geometricMask: std::mem::ManuallyDrop::new(None),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: Matrix3x2::identity(),
                        opacity: k.max(0.0),
                        opacityBrush: std::mem::ManuallyDrop::new(None),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    ctx.PushLayer(&layer, None::<&ID2D1Layer>);
                    std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
                    std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
                    let done = draw();
                    ctx.PopLayer();
                    done
                };
                // How far into choosing tiles, and the badges' pop (a little past full size,
                // then back).
                let et = self.edit_t.clamp(0.0, 1.0);
                let pop = et * (1.0 + 0.6 * (std::f32::consts::PI * et).sin());
                // The "Add" section shows only as far as it has opened (not over the sliders).
                let opened = if only.is_some() {
                    D2D_RECT_F::default()
                } else {
                    let y = self.spares_y();
                    D2D_RECT_F { left: 0.0, top: y * s, right: self.width() * s, bottom: (y + self.add_h() * self.add_open) * s }
                };
                // (Only while it opens or closes: once open, tiles glide in and out of it.)
                let clipped = self.edit_anim.is_some();
                let in_add = |draw: &mut dyn FnMut() -> Result<()>| -> Result<()> {
                    if !clipped || self.soft {
                        // (Loose pieces: the sliders have made room by then.)
                        return faded(if self.soft { ((et - 0.25) / 0.75).clamp(0.0, 1.0) } else { et }, draw);
                    }
                    ctx.PushAxisAlignedClip(&opened, D2D1_ANTIALIAS_MODE_ALIASED);
                    let done = faded(et, draw);
                    ctx.PopAxisAlignedClip();
                    done
                };

                // Draws a symbol in `r` as it is at this moment after a click.
                let posed = |key: Key, r: D2D_RECT_F, draw: &mut dyn FnMut() -> Result<()>| -> Result<()> {
                    let pose = self.moves_on.borrow().pose(key);
                    fx::posed(&ctx, pose, r, 18.0 * s, &mut |_| draw())
                };

                // Your tiles, then (while choosing) the ones you could add, fading in.
                let mut cells: Vec<(Hit, Tile)> = match only {
                    Some((hit, tile, _)) => vec![(hit, tile)],
                    None => self.visible_tiles().map(|(i, tile)| (Hit::Tile(i), tile)).collect(),
                };
                let rects = if only.is_none() { self.tile_rects() } else { Vec::new() };
                // Let covered words return as the released tile clears them.
                let held = self.resizing.map(|h| (h.item, self.scaled(h.win_rect()))).or_else(|| {
                    let item = self.returning.filter(|_| self.settling)?;
                    rects.iter().find(|x| x.0 == item).map(|x| (item, x.1))
                });
                if et > 0.0 && only.is_none() {
                    let spares = self.spares();
                    cells.extend(spares.iter().enumerate().map(|(i, &t)| (Hit::Spare(i), t)));
                    let ay = self.add_y();
                    let shows = uncovered(held, None, D2D_RECT_F { left: SIDE * s, top: ay, right: (SIDE + 130.0) * s, bottom: ay + ADD_H * s }).min(self.above_sliders(ay + ADD_H * s));
                    in_add(&mut || faded(shows, &mut || {
                        ctx.FillRectangle(&D2D_RECT_F { left: SIDE * s, top: ay + 4.0 * s, right: (W - SIDE) * s, bottom: ay + 4.0 * s + 1.0 }, &brush(0.1)?);
                        let title = if spares.is_empty() { crate::lang::t("All tiles are shown") } else { crate::lang::t("Add") };
                        text(title, D2D_RECT_F { left: SIDE * s, top: ay + 6.0 * s, right: (W - SIDE) * s, bottom: ay + ADD_H * s }, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.6)?.cast()?, ui)
                    }))?;
                }
                // Where each tile is now (gliding to a new place, or held by the mouse: that one
                // is drawn last, over the others, lifted a little with a shadow).
                let dragged = self.drag.filter(|d| d.started);
                cells.sort_by_key(|(_, t)| dragged.is_some_and(|d| d.item == Item::Tile(*t)));
                for (hit, tile) in cells {
                    let lifted = dragged.filter(|d| d.item == Item::Tile(tile));
                    let pulling = self.resizing.filter(|h| h.item == Item::Tile(tile));
                    let r = match (only, pulling, lifted) {
                        (Some((_, _, r)), _, _) => r,
                        (_, Some(h), _) => self.scaled(h.win_rect()),
                        (_, _, Some(d)) => {
                            let r = self.drag_rect(&d);
                            let (gx, gy) = ((r.right - r.left) * 0.03, (r.bottom - r.top) * 0.03);
                            D2D_RECT_F { left: r.left - gx, top: r.top - gy, right: r.right + gx, bottom: r.bottom + gy }
                        }
                        _ => rects.iter().find(|x| x.0 == Item::Tile(tile)).map_or_else(|| self.rect(hit), |x| x.1),
                    };
                    let hop = self.hops.iter().find(|h| h.item == Item::Tile(tile)).filter(|_| only.is_none());
                    let soft::Cell { hit, r, scale, alpha, .. } = match hop {
                        Some(hop) => hop.cell(self.hopped(), hit, r, false),
                        None => soft::Cell { hit, item: Item::Tile(tile), r, scale: 1.0, alpha: 1.0 },
                    };
                    let spare = matches!(hit, Hit::Spare(_));
                    // What's carried (or on its way home) is drawn in its own window.
                    let carried = self.returning == Some(Item::Tile(tile)) || lifted.is_some() || pulling.is_some();
                    if carried && only.is_none() {
                        self.held_at.set(Some((hit, Item::Tile(tile), r)));
                        continue;
                    }
                    if only.is_some() {
                        // A little card under it and its name, so both read over anything.
                        let caption = windows_grid::caption(r, s);
                        let card = D2D_RECT_F { left: r.left - 4.0 * s, top: r.top - 4.0 * s, right: r.right + 4.0 * s, bottom: r.bottom + (caption + 2.0) * s };
                        let sh = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: card.left, top: card.top + 4.0 * s, right: card.right, bottom: card.bottom + 4.0 * s }, radiusX: tile_r + 1.0 * s, radiusY: tile_r + 1.0 * s };
                        ctx.FillRoundedRectangle(&sh, &ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.28 }, None)?);
                        // Solid underneath, so the tiles it passes over don't show through.
                        let base = if dark { D2D1_COLOR_F { r: 0.17, g: 0.17, b: 0.18, a: 0.97 } } else { D2D1_COLOR_F { r: 0.95, g: 0.95, b: 0.96, a: 0.97 } };
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: card, radiusX: tile_r + 1.0 * s, radiusY: tile_r + 1.0 * s }, &ctx.CreateSolidColorBrush(&base, None)?);
                    }
                    // (And one pushed down goes before it's over the sliders.)
                    let room = if self.resizing.is_some() || self.returning.is_some() { self.above_sliders(r.bottom + LABEL_H * s) } else { 1.0 };
                    let shows = uncovered(held, Some(Item::Tile(tile)), r).min(if only.is_some() { 1.0 } else { room });
                    // (With its badge, and its name under it.)
                    let reach = D2D_RECT_F { left: r.left - 24.0 * s, top: r.top - 14.0 * s, right: r.right + 24.0 * s, bottom: r.bottom + (LABEL_H + 6.0) * s };
                    let shown = |draw: &mut dyn FnMut() -> Result<()>| {
                        soft::sized(&ctx, r, scale, || crate::gfx::faded_in(&ctx, shows * alpha, &reach, || if spare { in_add(draw) } else { draw() }))
                    };
                    shown(&mut || {
                    let power_mode = if tile == Tile::PowerMode { self.power_mode.map(|p| p.mode) } else { None };
                    let (glyph, label, state): (Option<&str>, String, Option<bool>) = match tile {
                        Tile::Wifi => {
                            let cable = l.network == Network::Cable;
                            let name = match l.network.name() {
                                Some(name) if cable || l.wifi == Some(true) => short(&name),
                                _ => crate::lang::t("Wi-Fi").into(),
                            };
                            // (Windows' sign for a cable.)
                            (if cable { Some("\u{E839}") } else { tile.glyph() }, name, l.wifi)
                        }
                        Tile::Bluetooth => {
                            let name = match (l.bluetooth, l.paired.as_slice()) {
                                (Some(true), [one]) => short(one),
                                (Some(true), [first, rest @ ..]) if !rest.is_empty() => format!("{} +{}", short(first), rest.len()),
                                _ => tile.label().into(),
                            };
                            (tile.glyph(), name, l.bluetooth)
                        }
                        Tile::Mute => (Some(if muted { "\u{E74F}" } else { "\u{E767}" }), if muted { crate::lang::t("Muted").into() } else { crate::lang::t("Mute").into() }, self.volume.map(|(_, m)| m)),
                        Tile::Hdr => (None, tile.label().into(), self.hdr),
                        Tile::PowerMode => (tile.glyph(), tile.label().into(), power_mode.map(|_| true)),
                        Tile::DarkMode => (tile.glyph(), tile.label().into(), Some(crate::tiles::dark_mode())),
                        _ => (tile.glyph(), tile.label().into(), Some(false)),
                    };
                    let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: tile_r, radiusY: tile_r };
                    // A tile that's on loses its colour while you choose tiles.
                    // Switched on or off, its colour fades in or out.
                    let key = Key::Item(Item::Tile(tile));
                    if !spare {
                        self.note(key, None, state == Some(true), state.is_some());
                    }
                    let light = if spare { 1.0 } else { self.moves_on.borrow().light(key) };
                    let lit = if state == Some(true) { light * (1.0 - et) } else if state.is_some() && !spare { (1.0 - light) * (1.0 - et) } else { 0.0 };
                    let on = lit > 0.5;
                    let state = if et > 0.5 { Some(false) } else { state };
                    let hovered = self.hover == Some(hit);
                    if lit < 1.0 {
                        ctx.FillRoundedRectangle(&rr, &brush(if hovered && lit == 0.0 { 0.12 } else { 0.06 })?);
                        let edge = crate::gfx::ring(rr.rect, rr.radiusX, 1.0);
                        ctx.DrawRoundedRectangle(&edge, &brush(0.08)?, 1.0, None);
                    }
                    if lit > 0.0 {
                        let fill = if let Some(mode) = power_mode {
                            let (r, g, b) = mode.color();
                            ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }, None)?
                        } else {
                            accent_b.clone()
                        };
                        fill.SetOpacity(lit);
                        ctx.FillRoundedRectangle(&rr, &fill);
                        fill.SetOpacity(1.0);
                        if hovered {
                            ctx.FillRoundedRectangle(&rr, &brush(0.12)?);
                        }
                    }
                    let gb: ID2D1Brush = if on && power_mode.is_some() {
                        ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?.cast()?
                    } else if on {
                        on_accent.cast()?
                    } else {
                        brush(if state.is_none() || spare { 0.45 } else { 0.9 })?.cast()?
                    };
                    let expanded = windows_grid::caption(r, s) < LABEL_H;
                    let words = expanded.then(|| self.about(tile, &l));
                    let face = windows_grid::face(r, s, words.as_ref().is_some_and(|x| !x.1.is_empty()));
                    let icon = if expanded { face.icon } else { r };
                    let sign = 16.0 + face.across * 2.0 + face.tall * 6.0;
                    posed(key, icon, &mut || match (glyph, power_mode.filter(|_| !self.editing && !spare && !expanded)) {
                        (Some(g), Some(mode)) => {
                            text(g, D2D_RECT_F { bottom: r.top + 27.0 * s, ..r }, 15.0, DWRITE_TEXT_ALIGNMENT_CENTER, &gb, icons)?;
                            text(mode.short_label(), D2D_RECT_F { top: r.top + 24.0 * s, ..r }, 11.0, DWRITE_TEXT_ALIGNMENT_CENTER, &gb, ui)
                        }
                        (Some(g), None) => text(g, icon, sign, DWRITE_TEXT_ALIGNMENT_CENTER, &gb, icons),
                        // HDR has no icon: the word itself, small and bold.
                        (None, _) => {
                            let fmt = self.dwrite.text_format(ui, None, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 12.0 * s, crate::lang::locale())?;
                            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                            let wide: Vec<u16> = "HDR".encode_utf16().collect();
                            ctx.say(&wide, &fmt, &icon, &gb, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                            Ok(())
                        }
                    })?;
                    if pop > 0.05 {
                        // A small badge, popping in: − to take the tile away, + to add it.
                        let c = D2D_POINT_2F { x: r.right - 2.0 * s, y: r.top + 2.0 * s };
                        let rad = 9.0 * s * pop;
                        let dot = D2D1_ELLIPSE { point: c, radiusX: rad, radiusY: rad };
                        ctx.FillEllipse(&dot, &accent_b);
                        let br = D2D_RECT_F { left: c.x - rad, top: c.y - rad, right: c.x + rad, bottom: c.y + rad };
                        text(if spare { "\u{E710}" } else { "\u{E738}" }, br, 9.0 * pop, DWRITE_TEXT_ALIGNMENT_CENTER, &on_accent.cast()?, icons)?;
                    }
                    if !spare && pop > 0.05 {
                        // Two diagonal strokes, mirrored with the panel.
                        let hot = pulling.is_some() || self.hover == Some(Hit::Grip(Item::Tile(tile)));
                        let pen = brush(et * if hot { 1.0 } else { 0.7 })?;
                        let point = |x, y| D2D_POINT_2F { x: r.right - x * s, y: r.bottom - y * s };
                        for length in [9.0, 14.0] {
                            ctx.DrawLine(point(4.0, length), point(length, 4.0), &pen, if hot { 2.5 * s } else { 1.6 * s }, None);
                        }
                    }
                    // A wide switch has a strip at its end that opens its submenu.
                    let strip = if spare || self.editing || et > 0.0 || only.is_some() || !sub::switches(Item::Tile(tile)) || r.right - r.left < 80.0 * s { 0.0 } else { 28.0 * s };
                    if strip > 0.0 {
                        let o = D2D_RECT_F { left: r.right - strip, ..r };
                        if self.hover == Some(Hit::Open(Item::Tile(tile))) {
                            ctx.PushAxisAlignedClip(&o, D2D1_ANTIALIAS_MODE_ALIASED);
                            ctx.FillRoundedRectangle(&rr, &brush(0.1)?);
                            ctx.PopAxisAlignedClip();
                        }
                        ctx.FillRectangle(&D2D_RECT_F { left: o.left, top: o.top + 8.0 * s, right: o.left + 1.0, bottom: o.bottom - 8.0 * s }, &brush(if on { 0.3 } else { 0.15 })?);
                        text(crate::lang::more(), o, 10.0, DWRITE_TEXT_ALIGNMENT_CENTER, &gb, icons)?;
                    }
                    if let Some((name, detail, _)) = words {
                        let align = DWRITE_TEXT_ALIGNMENT_CENTER;
                        let inside = |b: D2D_RECT_F| D2D_RECT_F { right: b.right.min(r.right - strip), ..b };
                        let line = |value: &str, bounds: D2D_RECT_F, size| {
                            ctx.PushAxisAlignedClip(&bounds, D2D1_ANTIALIAS_MODE_ALIASED);
                            let result = text(value, bounds, size, align, &gb, ui);
                            ctx.PopAxisAlignedClip();
                            result
                        };
                        if let Some(bounds) = face.name {
                            line(&name, inside(bounds), 12.0 + 2.0 * face.across.max(face.tall))?;
                        }
                        if let Some(bounds) = face.detail {
                            line(&detail, inside(bounds), 12.0)?;
                        }
                        return Ok(());
                    }
                    let lr = D2D_RECT_F { left: r.left - 4.0 * s, top: r.bottom + 2.0 * s, right: r.right + 4.0 * s, bottom: r.bottom + LABEL_H * s };
                    text(&label, lr, 12.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(if spare { 0.6 } else { 0.9 })?.cast()?, ui)
                    })?;
                }

                if only.is_some() {
                    return Ok(());
                }

                // Sliders, under a line across.
                if !self.sliders.is_empty() {
                    let y = ((self.sliders_y() - SLIDER_PAD) * s).round();
                    ctx.FillRectangle(&D2D_RECT_F { left: 0.0, top: y, right: W * s, bottom: y + 1.0 }, &brush(0.08)?);
                }
                for &sl in &self.sliders {
                    let icon_r = self.rect(Hit::Icon(sl));
                    if self.hover == Some(Hit::Icon(sl)) {
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: icon_r, radiusX: 4.0 * s, radiusY: 4.0 * s }, &hover_fill);
                    }
                    let v = self.value(sl);
                    let glyph = match sl {
                        Slider::Brightness(_) => "\u{E706}",
                        Slider::Mic if self.mic.is_some_and(|(_, m)| m) => "\u{EC54}",
                        Slider::Mic => "\u{E720}",
                        Slider::Volume if muted || v <= 0.001 => "\u{E74F}",
                        Slider::Volume if v < 0.34 => "\u{E993}",
                        Slider::Volume if v < 0.67 => "\u{E994}",
                        Slider::Volume => "\u{E995}",
                    };
                    let dim = (sl == Slider::Volume && muted) || (sl == Slider::Mic && self.mic.is_some_and(|(_, m)| m));
                    let tr = self.rect(Hit::Track(sl));
                    let icon_ink = brush(0.9)?;
                    posed(Key::Level(sl), icon_r, &mut || text(glyph, icon_r, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &icon_ink.cast()?, icons))?;
                    // With more than one display, a small number says which one (left to right).
                    if let Slider::Brightness(_) = sl {
                        let screens: Vec<Slider> = self.sliders.iter().copied().filter(|x| matches!(x, Slider::Brightness(_))).collect();
                        let i = screens.iter().position(|&x| x == sl).unwrap_or(0);
                        if screens.len() > 1 {
                            let br = D2D_RECT_F { left: icon_r.right - 13.0 * s, top: icon_r.bottom - 15.0 * s, right: icon_r.right + 1.0 * s, bottom: icon_r.bottom - 3.0 * s };
                            text(&format!("{}", i + 1), br, 9.0, DWRITE_TEXT_ALIGNMENT_CENTER, &icon_ink.cast()?, ui)?;
                        }
                    }
                    let pad = 10.0 * s;
                    let (x0, x1) = (tr.left + pad, tr.right - pad);
                    let cy = (tr.top + tr.bottom) / 2.0;
                    let xv = x0 + (x1 - x0) * v;
                    let line = |a: f32, b: f32, br: &ID2D1Brush| {
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: a, top: cy - 2.0 * s, right: b, bottom: cy + 2.0 * s }, radiusX: 2.0 * s, radiusY: 2.0 * s }, br);
                    };
                    line(x0, x1, &brush(if dark { 0.35 } else { 0.3 })?.cast()?);
                    if dim {
                        line(x0, xv, &brush(0.55)?.cast()?);
                    } else {
                        line(x0, xv, &accent_b.cast()?);
                    }
                    // The thumb: a ring with an accent dot, bigger while hovered or dragged.
                    let active = self.sliding == Some(sl) || self.hover == Some(Hit::Track(sl));
                    let ring = D2D1_ELLIPSE { point: D2D_POINT_2F { x: xv, y: cy }, radiusX: 10.0 * s, radiusY: 10.0 * s };
                    let ring_b = ctx.CreateSolidColorBrush(&if dark { D2D1_COLOR_F { r: 0.27, g: 0.27, b: 0.27, a: 1.0 } } else { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }, None)?;
                    ctx.FillEllipse(&ring, &ring_b);
                    let dot_r = if active { 7.0 } else { 5.0 } * s;
                    let dot = D2D1_ELLIPSE { point: D2D_POINT_2F { x: xv, y: cy }, radiusX: dot_r, radiusY: dot_r };
                    if dim {
                        ctx.FillEllipse(&dot, &brush(0.55)?);
                    } else {
                        ctx.FillEllipse(&dot, &accent_b);
                    }
                    let end = W - SIDE - self.arrow_room();
                    let pr = D2D_RECT_F { left: tr.right, top: tr.top, right: end * s, bottom: tr.bottom };
                    text(&format!("{}", (v * 100.0).round()), pr, 12.0, DWRITE_TEXT_ALIGNMENT_TRAILING, &brush(0.8)?.cast()?, ui)?;
                    if self.devices_for(sl) {
                        let dr = self.rect(Hit::Devices(sl));
                        if self.hover == Some(Hit::Devices(sl)) {
                            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dr, radiusX: button_r, radiusY: button_r }, &hover_fill);
                        }
                        posed(Key::Hit(Hit::Devices(sl)), dr, &mut || text(crate::lang::more(), dr, 12.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.9)?.cast()?, icons))?;
                    }
                }

                // Footer: battery, editing the tiles, settings and power actions.
                let fy = self.foot_y() * s;
                let footer = D2D_RECT_F { left: 0.0, top: fy, right: W * s, bottom: self.height() * s };
                ctx.FillRectangle(&footer, &ctx.CreateSolidColorBrush(&win_sub::strip_tone(dark), None)?);
                ctx.FillRectangle(&D2D_RECT_F { left: 0.0, top: fy, right: W * s, bottom: fy + 1.0 }, &brush(0.08)?);
                if let Some((pct, plugged)) = self.battery() {
                    let br = self.rect(Hit::Battery);
                    if self.hover == Some(Hit::Battery) {
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: br, radiusX: button_r, radiusY: button_r }, &hover_fill);
                    }
                    let step = ((pct as u32 + 5) / 10).min(10);
                    let glyph = char::from_u32(if plugged { 0xEBAB } else { 0xEBA0 } + step).unwrap_or('\u{EBA0}').to_string();
                    text(&glyph, D2D_RECT_F { right: br.left + 32.0 * s, ..br }, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.9)?.cast()?, icons)?;
                    text(&format!("{pct}%"), D2D_RECT_F { left: br.left + 34.0 * s, ..br }, 12.0, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.9)?.cast()?, ui)?;
                }
                let er = self.rect(Hit::Edit);
                if self.hover == Some(Hit::Edit) {
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: er, radiusX: 4.0 * s, radiusY: 4.0 * s }, &hover_fill);
                }
                // The pencil turns and shrinks away as the tick turns and grows in (and back).
                let (cx, cy) = ((er.left + er.right) / 2.0, (er.top + er.bottom) / 2.0);
                let turned = |k: f32, angle: f32| {
                    let size = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: cx * (1.0 - k), M32: cy * (1.0 - k) };
                    ctx.SetTransform(&(size * Matrix3x2::rotation(angle, cx, cy) * Matrix3x2::translation(off.x as f32, off.y as f32)));
                };
                // They overlap a little in the middle, so the button is never empty.
                let pencil = (1.0 - et * 1.6).max(0.0);
                let tick = ((et - 0.375) * 1.6).clamp(0.0, 1.0);
                if pencil > 0.0 {
                    turned(0.5 + 0.5 * pencil, -90.0 * (1.0 - pencil));
                    faded(pencil, &mut || text("\u{E70F}", er, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.9)?.cast()?, icons))?;
                }
                if tick > 0.0 {
                    turned(0.5 + 0.5 * tick, 90.0 * (1.0 - tick));
                    faded(tick, &mut || text("\u{E73E}", er, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &accent_b.cast()?, icons))?;
                }
                ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
                let gr = self.rect(Hit::Settings);
                if self.hover == Some(Hit::Settings) {
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: gr, radiusX: 4.0 * s, radiusY: 4.0 * s }, &hover_fill);
                }
                posed(Key::Hit(Hit::Settings), gr, &mut || text("\u{E713}", gr, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.9)?.cast()?, icons))?;
                let pr = self.rect(Hit::Power);
                if self.hover == Some(Hit::Power) {
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: pr, radiusX: 4.0 * s, radiusY: 4.0 * s }, &hover_fill);
                }
                posed(Key::Hit(Hit::Power), pr, &mut || text("\u{E7E8}", pr, 16.0, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.9)?.cast()?, icons))?;
                Ok(())
            };
            let coming = self.sub.as_ref().filter(|_| only.is_none());
            let result = match coming {
                None if !self.soft => main(),
                None => {
                    let mut m = Matrix3x2::identity();
                    ctx.GetTransform(&mut m);
                    let et = self.edit_t.clamp(0.0, 1.0);
                    // ("Add a Control" comes in once the sliders have made room.)
                    let done = self.paint_soft(&ctx, et, ((et - 0.25) / 0.75).clamp(0.0, 1.0), controls, part);
                    ctx.SetTransform(&m);
                    done
                }
                Some(sub) => self.paint_coming(&ctx, sub, controls, &mut main),
            };
            if part.is_some() {
                ctx.PopAxisAlignedClip();
            }
            drawing.end()?;
            result
        }
    }

    fn on_move(&mut self, x: f32, y: f32) {
        if self.sub.is_some() {
            self.track_leave();
            self.sub_move(x, y);
            return;
        }
        if let Some(sl) = self.sliding {
            let v = self.level_at(sl, x);
            self.set(sl, v);
            return;
        }
        if self.drag.is_some() {
            self.drag_to(x, y);
            return;
        }
        if self.resizing.is_some() {
            self.resize_to(x, y);
            return;
        }
        self.track_leave();
        let h = self.hit(x, y);
        if h != self.hover {
            self.hover = h;
            // Moved off what it was held down on.
            self.pressed = self.pressed.filter(|&p| h == Some(p));
            self.draw();
        }
    }

    fn track_leave(&mut self) {
        if !self.tracking {
            self.tracking = true;
            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        }
    }

    /// The pointer is on a control's corner, or pulling it.
    fn on_corner(&self) -> bool {
        self.resizing.is_some() || matches!(self.hover, Some(Hit::Grip(_)))
    }

    fn on_down(&mut self, x: f32, y: f32) {
        self.ignore_release = false;
        if self.sub.is_some() {
            if self.sub_down(x, y) {
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            return;
        }
        let hit = self.hit(x, y);
        self.pressed = hit.filter(|h| !matches!(h, Hit::Track(_)));
        if self.soft && self.pressed.is_some() {
            self.draw();
        }
        match hit {
            Some(Hit::Track(sl)) => {
                self.sliding = Some(sl);
                self.hold_knob(sl);
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
                let v = self.level_at(sl, x);
                self.set(sl, v);
            }
            Some(Hit::Grip(item)) => {
                let (r, size) = self.button(item);
                let first = soft::cell((0, 0), Size::Small);
                let place = |v: f32, from: f32| ((v - from) / soft::STEP).round().max(0.0) as usize;
                let panel = self.stage.panel();
                // Measured from the corner itself, wherever on it the mouse took hold: back to
                // where it started is back to the size it was.
                let grab = (r.right - 8.0, r.bottom - 8.0);
                let at = (panel.left as f32 + x, panel.top as f32 + y);
                let rows = self.grid_rows();
                let (col, row) = if self.soft {
                    (place(r.left, first.left), place(r.top, first.top))
                } else {
                    self.preview = Some(size);
                    self.pull_pending.set(false);
                    windows_grid::position(r)
                };
                if self.soft {
                    self.take_in_hand();
                }
                self.resizing = Some(Resize { item, col, row, grab, at, pull: (0.0, 0.0), start: r, rows });
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            // Choosing tiles: a tile held down can be dragged to another place.
            Some(h @ (Hit::Tile(_) | Hit::Playing)) if self.editing => {
                let Some(item) = self.item_of(h) else { return };
                let r = self.rect(h);
                self.drag = Some(Drag { item, aim: self.places().iter().find(|x| x.0 == item).map_or((0, 0), |x| (x.1, x.2)), down: (x, y), grab: (x - r.left, y - r.top), at: (x, y), started: false });
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
            }
            _ => {}
        }
    }

    /// A click; returns a Windows page to open, if any.
    fn on_click(&mut self, x: f32, y: f32, right: bool) -> Option<&'static str> {
        if !self.soft && self.resizing.is_some() {
            return None;
        }
        if self.open_sub().is_some() {
            if !right {
                match self.sub_hit(x, y) {
                    Some(at) => {
                        self.chosen = self.choose_sub(at);
                        return self.chosen.is_some().then_some(CHOSEN);
                    }
                    None if !self.on_sub_card(x, y) => self.hide_sub(),
                    None => {}
                }
            }
            return None;
        }
        let l = live();
        let hit = self.hit(x, y)?;
        // What opens a submenu: a control's name or arrow, a right-click, or a click on one
        // that only has a list to show.
        if !self.editing {
            let opens = match hit {
                Hit::Open(item) => Some((item, Hit::Tile(0))),
                Hit::Tile(i) => self.tiles.get(i).copied().filter(|&t| right || matches!(t, Tile::PowerMode | Tile::Project | Tile::Cast | Tile::NightLight)).map(|t| (Item::Tile(t), hit)),
                Hit::Playing => Some((Item::Playing, hit)),
                _ => None,
            };
            if let Some((item, mut from)) = opens {
                if matches!(hit, Hit::Open(_)) {
                    from = self.hit_of(item)?;
                }
                if let Some(page) = sub::page_of(item) {
                    self.show_sub(page, from);
                    return None;
                }
            }
            let page = match hit {
                Hit::Devices(Slider::Brightness(_)) | Hit::Icon(Slider::Brightness(_)) | Hit::More(Slider::Brightness(_)) => Some(sub::Page::Display),
                Hit::Devices(_) | Hit::More(_) => Some(sub::Page::Sound),
                _ => None,
            };
            if let Some(page) = page {
                self.clicked(hit);
                self.show_sub(page, hit);
                return None;
            }
        }
        if !right && !self.editing {
            self.clicked(hit);
        }
        match hit {
            // Editing: a right-click picks a size.
            Hit::Tile(_) | Hit::Playing if right && self.editing => {
                self.menu_item = self.item_of(hit);
                return Some(SIZES);
            }
            Hit::Grip(item) if right && !self.soft => {
                self.menu_item = Some(item);
                return Some(SIZES);
            }
            Hit::Grip(_) => return None,
            Hit::Edit => {
                self.toggle_editing();
                return None;
            }
            // Editing: a click takes a tile away, or adds one.
            // (The tiles glide to their new places.)
            Hit::Tile(_) | Hit::Playing if self.editing => {
                let item = self.item_of(hit)?;
                self.hover = None;
                self.move_tiles(|q| {
                    q.take_away(item);
                    q.keep();
                });
                return None;
            }
            Hit::Spare(i) => {
                self.hover = None;
                self.move_tiles(|q| {
                    let spares = if q.soft { q.spare_items() } else { q.spares().into_iter().map(Item::Tile).collect() };
                    if let Some(&item) = spares.get(i) {
                        q.add(item);
                        q.keep();
                    }
                });
                return None;
            }
            // Right-click a tile for its settings page.
            Hit::Tile(i) if right => return self.tiles.get(i).map(|t| t.page()),
            Hit::Tile(i) => match self.tiles.get(i).copied()? {
                Tile::Wifi => match l.wifi {
                    Some(on) => switch_radio(true, !on),
                    None => return Some(Tile::Wifi.page()),
                },
                Tile::Bluetooth => match l.bluetooth {
                    Some(on) => switch_radio(false, !on),
                    None => return Some(Tile::Bluetooth.page()),
                },
                Tile::Mute => {
                    let muted = self.volume.is_some_and(|(_, m)| m);
                    crate::status::set_mute(!muted);
                    self.volume = crate::status::volume();
                }
                Tile::Hdr => match self.hdr {
                    Some(on) => {
                        self.hdr = Some(!on);
                        crate::tiles::set_hdr(!on);
                        // The screen blinks while it switches; read back what really happened.
                        refresh_async(self.displays(), self.opts.brightness_scope());
                    }
                    None => return Some(Tile::Hdr.page()),
                },
                Tile::DarkMode => crate::tiles::set_dark_mode(!crate::tiles::dark_mode()),
                other => return Some(other.page()),
            },
            Hit::Icon(Slider::Volume) => {
                let muted = self.volume.is_some_and(|(_, m)| m);
                crate::status::set_mute(!muted);
                self.volume = crate::status::volume();
            }
            Hit::Icon(Slider::Mic) => {
                let muted = self.mic.is_some_and(|(_, m)| m);
                crate::audio::set_mic_mute(!muted);
                self.mic = crate::audio::mic();
            }
            Hit::Battery => return Some("ms-settings:batterysaver"),
            Hit::Recent => return Some(if self.recent.as_ref().is_some_and(|r| r.camera) { "ms-settings:privacy-webcam" } else { "ms-settings:privacy-microphone" }),
            Hit::Settings => return Some("ms-settings:"),
            Hit::Power => return Some(POWER),
            Hit::Media(i) => {
                use crate::media::Button;
                if let Some(n) = &self.now {
                    crate::media::press(n, [Button::Previous, Button::PlayPause, Button::Next][i.min(2)]);
                }
            }
            Hit::Playing | Hit::Devices(_) | Hit::Icon(Slider::Brightness(_)) | Hit::Open(_) | Hit::More(_) => {}
            Hit::Track(_) => {}
        }
        self.draw();
        None
    }

    fn on_wheel(&mut self, x: f32, y: f32, up: bool) {
        // Not while the panel changes size for choosing tiles: what's under the mouse isn't
        // known then, and a guess could change the wrong level. Nor while it closes.
        if self.edit_anim.is_some() || !self.open {
            return;
        }
        if self.sub.is_some() {
            self.sub_wheel(x, y, up);
            return;
        }
        let sl = match self.hit(x, y) {
            Some(Hit::Track(sl) | Hit::Icon(sl)) => sl,
            _ if self.sliders.contains(&Slider::Volume) => Slider::Volume,
            _ => return,
        };
        let v = (self.value(sl) + if up { 0.02 } else { -0.02 }).clamp(0.0, 1.0);
        self.set(sl, v);
    }
}

/// What a click on the power button hands back (not a Windows page).
const POWER: &str = "harbor:power";
/// Something chosen in a submenu (see `Quick::chosen`).
const CHOSEN: &str = "harbor:chosen";
/// A right-click while editing: the control's sizes.
const SIZES: &str = "harbor:sizes";

#[cfg(test)]
mod tile_tests {
    #[test]
    fn spring_starts_gently_and_lands() {
        assert_eq!(super::spring(0.0), 0.0);
        assert!((super::spring(1.0) - 1.0).abs() < 1e-6);
        // Gently at first, most of the way by half time, and never past the end.
        assert!(super::spring(0.05) < 0.1);
        assert!(super::spring(0.5) > 0.85);
        assert!((0..100).all(|i| super::spring(i as f32 / 100.0) <= super::spring((i + 1) as f32 / 100.0)));
    }

    use super::*;
    use crate::power::{Mode, Supply};
    use crate::tiles::Tile;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn plate_keeps_its_anchor_in_both_directions() {
        let small = above_dock(60, 800, 360, 550);
        for down in [false, true] {
            let big = if down { RECT { bottom: 896, ..small } } else { RECT { top: 154, ..small } };
            for (from, to) in [(small, big), (big, small)] {
                let plate = Plate { from, to, old_scale: 1.0, scale: 1.0, progress: 0.0 };
                assert_eq!(plate.at(0.0).0, from);
                assert_eq!(plate.at(1.0).0, to);
                let mid = plate.at(0.5).0;
                assert_eq!(mid.bottom - mid.top, 598);
                for frame in 0..=60 {
                    let r = plate.at(spring(frame as f32 / 60.0)).0;
                    assert_eq!(envelope(big, r), big);
                    if down {
                        assert_eq!(r.top, small.top);
                    } else {
                        assert_eq!(r.bottom, small.bottom);
                    }
                }
            }
        }
    }

    #[test]
    fn panel_fits_the_high_dpi_edit_layout_above_the_dock() {
        let scale = panel_scale(1.5, 1200, 923, W, 648.0);
        assert!((648.0 * scale).round() <= 923.0);
        assert!(scale < 1.5);
        assert_eq!(panel_scale(1.5, 1200, 923, W, 568.0), 1.5);
    }

    #[test]
    #[ignore = "requires a Windows desktop compositor"]
    fn compact_edit_mode_keeps_the_last_spare_tile_reachable() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let engine = Engine::new().unwrap();
        let mut panel = create(&engine).unwrap();
        let screen = place_test_panel(&mut panel, 365);
        panel.tiles = vec![Tile::Wifi, Tile::Bluetooth, Tile::Mute, Tile::Hdr, Tile::DarkMode, Tile::Snip, Tile::PowerMode];
        panel.hdr = Some(false);
        panel.layout();
        let normal_scale = panel.s;

        panel.toggle_editing();
        panel.relayout();
        assert!(panel.s < normal_scale);
        assert!(panel.stage.panel().top >= screen.top);
        let r = panel.rect(Hit::Spare(panel.spares().len() - 1));
        assert_eq!(panel.hit((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0), Some(Hit::Spare(panel.spares().len() - 1)));
        assert!(r.bottom <= (panel.stage.panel().bottom - panel.stage.panel().top) as f32);
        panel.paint(true).unwrap();

        panel.toggle_editing();
        panel.relayout();
        assert_eq!(panel.s, normal_scale);
        let _ = unsafe { DestroyWindow(panel.hwnd) };
    }

    #[test]
    #[ignore = "requires a Windows desktop compositor"]
    fn the_window_stays_where_it_is_while_the_panel_grows_and_shrinks() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let engine = Engine::new().unwrap();
        let mut panel = create(&engine).unwrap();
        place_test_panel(&mut panel, 900);
        panel.tiles = vec![Tile::Wifi, Tile::Mute];
        panel.layout();
        let window = |p: &Quick| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(p.hwnd, &mut r) }.unwrap();
            (r.left, r.top, r.right, r.bottom)
        };
        let at = window(&panel);
        for _ in 0..2 {
            panel.toggle_editing();
            panel.relayout();
            assert_eq!(window(&panel), at);
        }
        // More rows of controls make it taller, fewer shorter.
        let tall = panel.stage.panel();
        panel.tiles = vec![Tile::Wifi, Tile::Mute, Tile::PowerMode, Tile::Wifi, Tile::Mute, Tile::PowerMode, Tile::Wifi, Tile::Mute, Tile::PowerMode];
        panel.relayout();
        assert!(panel.stage.panel().top < tall.top);
        assert_eq!(window(&panel), at);
        let _ = unsafe { DestroyWindow(panel.hwnd) };
    }

    fn place_test_panel(panel: &mut Quick, height: i32) -> RECT {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let monitor = unsafe { MonitorFromRect(&RECT::default(), MONITOR_DEFAULTTONEAREST) };
        assert!(unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool());
        let screen = mi.rcMonitor;
        let x = (screen.left + screen.right) / 2;
        panel.dock_top = (screen.top + height).min(screen.bottom);
        panel.zone = RECT { left: x - 10, top: panel.dock_top, right: x + 10, bottom: panel.dock_top + 20 };
        panel.from = panel.zone;
        panel.open = true;
        screen
    }

    #[test]
    #[ignore = "requires a Windows desktop compositor"]
    fn the_power_mode_tile_draws_and_opens_its_submenu() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let engine = Engine::new().unwrap();
        let mut panel = create(&engine).unwrap();
        place_test_panel(&mut panel, 800);
        panel.tiles = vec![Tile::Wifi, Tile::PowerMode, Tile::Mute];
        panel.layout();
        for mode in Mode::ALL {
            panel.power_mode = Some(ConfiguredMode { supply: Supply::PluggedIn, mode });
            panel.paint(true).unwrap();
        }
        let r = panel.rect(Hit::Tile(1));
        let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        for right in [false, true] {
            assert_eq!(panel.on_click(x, y, right), None);
            assert!(panel.open_sub().is_some_and(|s| s.page == sub::Page::Power));
            panel.paint(true).unwrap();
            panel.sub = None;
            panel.layout();
        }
        assert!(!panel.spares().contains(&Tile::PowerMode));
        panel.tiles.remove(1);
        assert!(panel.spares().contains(&Tile::PowerMode));
        let _ = unsafe { DestroyWindow(panel.hwnd) };
    }

    #[test]
    #[ignore = "requires a Windows desktop compositor"]
    fn hdr_support_controls_the_grid_without_forgetting_the_saved_tile() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let engine = Engine::new().unwrap();
        let mut panel = create(&engine).unwrap();
        panel.open = true;
        panel.tiles = vec![Tile::Wifi, Tile::Hdr, Tile::PowerMode];
        panel.hdr = None;
        assert_eq!(panel.visible_tiles().collect::<Vec<_>>(), [(0, Tile::Wifi), (2, Tile::PowerMode)]);
        let r = panel.rect(Hit::Tile(2));
        assert_eq!(panel.hit((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0), Some(Hit::Tile(2)));
        panel.hdr = Some(false);
        assert!(panel.visible_tiles().any(|(_, tile)| tile == Tile::Hdr));
        panel.tiles.remove(1);
        assert!(panel.spares().contains(&Tile::Hdr));
        panel.hdr = None;
        assert!(!panel.spares().contains(&Tile::Hdr));
        let _ = unsafe { DestroyWindow(panel.hwnd) };
    }
}

/// A thing to pick in one of the soft look's menus: a round symbol and its name.
fn choice(id: usize, symbol: Symbol, name: &str, on: bool) -> crate::menu::Entry {
    crate::menu::Entry::Card { id: Some(id), card: crate::cards::Card::Choice { symbol, title: crate::menu::title_case(name), on } }
}

/// The sizes a control can be, the one it has ticked, and a way to take it away.
fn size_menu() {
    use crate::menu::Entry;
    let Some((engine, hwnd, item, size, button, panel)) = with(|c| {
        let item = c.menu_item.take()?;
        let (place, size) = c.button(item);
        let r = c.scaled(place);
        let p = c.stage.panel();
        let x = |v| windows_grid::screen_x(p, v, !c.soft && crate::gfx::is_mirrored(c.hwnd)) as i32;
        let (a, b) = (x(r.left), x(r.right));
        let button = RECT { left: a.min(b), top: p.top + r.top as i32, right: a.max(b), bottom: p.top + r.bottom as i32 };
        c.menu_up = true;
        c.hover = None;
        c.draw();
        Some((c.gfx.engine(), c.hwnd, item, size, button, p))
    }).flatten() else { return };
    const REMOVE: usize = 99;
    let name = match item {
        Item::Tile(tile) => crate::menu::title_case(tile.label()),
        Item::Playing => crate::lang::t("Now Playing").into(),
    };
    let mut entries = vec![Entry::Label(name)];
    entries.extend(item.sizes().iter().enumerate().map(|(i, &s)| Entry::tick(i + 1, s.label(), s == size)));
    entries.push(Entry::Separator);
    entries.push(Entry::item(REMOVE, crate::lang::t("Remove"), None));
    let picked = crate::menu::drop_down(&engine, hwnd, entries, button, 180.0);
    with(|c| {
        c.menu_up = false;
        match picked {
            Some(REMOVE) => c.move_tiles(|q| {
                q.take_away(item);
                q.keep();
            }),
            Some(i) => {
                if let Some(s) = i.checked_sub(1).and_then(|i| item.sizes().get(i).copied()) {
                    c.move_tiles(|q| {
                        q.set_size(item, s);
                        q.keep();
                    });
                }
            }
            None => c.draw(),
        }
    });
    let outside = crate::menu::last_press_outside().is_some_and(|p| p.x < panel.left || p.x >= panel.right || p.y < panel.top || p.y >= panel.bottom);
    if picked.is_none() && outside {
        close();
    } else {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        crate::menu::raise_all();
    }
}

/// The power button was clicked: its menu grows out of it, and Sign out, Restart and Shut down
/// ask once more. Quick Settings stays open behind the menu, and goes once something is chosen
/// (or you click away from both).
fn power_menu() {
    use crate::menu::Entry;
    use crate::power::Action;
    let Some((engine, hwnd, button, panel, s)) = with(|c| {
        c.menu_up = true;
        c.hover = None;
        c.draw();
        let r = c.rect(Hit::Power);
        let p = c.stage.panel();
        let button = RECT { left: p.left + r.left as i32, top: p.top + r.top as i32, right: p.left + r.right as i32, bottom: p.top + r.bottom as i32 };
        (c.gfx.engine(), c.hwnd, button, p, c.s)
    }) else {
        return;
    };
    let ask = |entries: Vec<Entry>| {
        crate::menu::grow_from(button);
        // Centred on the button, its bottom just above it (`run` leaves 10 px above `dock_top`).
        crate::menu::run(&engine, hwnd, entries, (button.left + button.right) / 2, button.top + (4.0 * s) as i32)
    };
    // The question comes up where the choice was just clicked: only a fresh click, once it's
    // fully open, answers it (not the second half of a double-click).
    let ask_carefully = |entries: Vec<Entry>| {
        crate::menu::careful();
        ask(entries)
    };
    let soft = crate::settings::soft_look();
    let row = |id: usize, a: Action| if soft { choice(id, a.symbol(), a.label(), false) } else { Entry::item(id, a.label(), Some(a.glyph())) };
    let picked = ask(Action::ALL.iter().map(|&a| row(a.id(), a)).collect()).and_then(Action::from_id);
    let go = picked.filter(|a| match a.question() {
        None => true,
        Some(q) => ask_carefully(vec![Entry::Header(q.to_string()), row(1, *a), if soft { choice(2, Symbol::Close, crate::lang::t("Cancel"), false) } else { Entry::item(2, crate::lang::t("Cancel"), Some('\u{E711}')) }]) == Some(1),
    });
    with(|c| c.menu_up = false);
    if let Some(a) = go {
        close();
        a.run();
        return;
    }
    // Dismissed: by a click away from Quick Settings too, it goes; otherwise it's back in front.
    let inside = |p: POINT| p.x >= panel.left && p.x < panel.right && p.y >= panel.top && p.y < panel.bottom;
    match crate::menu::last_press_outside() {
        Some(p) if !inside(p) => close(),
        _ => unsafe {
            let _ = SetForegroundWindow(hwnd);
            crate::menu::raise_all();
        },
    }
}

/// What was chosen in a submenu and needs more than the panel itself.
fn follow_up() {
    match with(|c| c.chosen.take()).flatten() {
        Some(sub::Chosen::Page(uri)) => {
            close();
            crate::tiles::open_page(uri);
        }
        Some(sub::Chosen::Mode(i)) => {
            if with(|c| {
                let applied = c.choose_mode(i);
                c.refresh_sub();
                applied
            }) == Some(false) {
                let hwnd = with(|c| {
                    c.menu_up = true;
                    c.hwnd
                });
                if let Some(hwnd) = hwnd {
                    unsafe {
                        MessageBoxW(hwnd, &windows::core::HSTRING::from(crate::lang::t("Windows didn't apply that power mode. Check System > Power & battery.")), w!("Not Another Dock"), MB_OK | MB_ICONWARNING);
                    }
                }
                with(|c| c.menu_up = false);
            }
        }
        Some(sub::Chosen::Password(net)) => ask_password(net),
        None => {}
    }
}

/// Asks for a network's password in a small menu over the panel, then joins it.
fn ask_password(net: sources::Net) {
    use crate::menu::{Entry, Event, Place, Reply};
    const BOX: usize = 1;
    let Some((engine, hwnd, panel)) = with(|c| {
        c.menu_up = true;
        (c.gfx.engine(), c.hwnd, c.stage.panel())
    }) else {
        return;
    };
    let entries = vec![
        Entry::Label(net.name.clone()),
        Entry::secret(BOX, "", crate::lang::t("Password"), Some('\u{E72E}')),
        Entry::Label(crate::lang::t("Press Enter to join").to_string()),
    ];
    let mut typed = String::new();
    let anchor = RECT { left: panel.left, right: panel.right, top: panel.top, bottom: panel.bottom };
    crate::menu::run_with(&engine, hwnd, entries, Place::Dropdown { anchor, min_w: 240.0 }, &mut |event| {
        // (Enter in the box: it closes, and joins.)
        if matches!(event, Event::Toggled(BOX)) {
            typed = crate::menu::take_typed().unwrap_or_default();
        }
        Reply::Pass
    });
    with(|c| c.menu_up = false);
    if !typed.is_empty() {
        sources::join(net, Some(typed));
        with(|c| c.refresh_sub());
    }
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    crate::menu::raise_all();
}

/// A click (or Enter): does it, and opens what it asks for.
fn click(x: f32, y: f32, right: bool) {
    match with(|c| c.on_click(x, y, right)) {
        Some(Some(POWER)) => power_menu(),
        Some(Some(CHOSEN)) => follow_up(),
        Some(Some(SIZES)) => size_menu(),
        Some(Some(uri)) => {
            close();
            crate::tiles::open_page(uri);
        }
        _ => {}
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp) {
        return done;
    }
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let corner = with(|c| {
                    let (x, y) = c.stage.xy(lp);
                    let was = c.on_corner();
                    c.on_move(x, y);
                    (was, c.on_corner())
                });
                match corner {
                    Some((_, true)) => corner_cursor(hwnd),
                    Some((true, false)) => {
                        SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with(|c| {
                    c.tracking = false;
                    c.pressed = None;
                    if c.sub.as_ref().is_some_and(|s| s.drag.is_none() && s.hover.is_some()) {
                        if let Some(s) = &mut c.sub {
                            s.hover = None;
                        }
                        c.draw();
                    }
                    if c.sliding.is_none() && (c.soft || c.resizing.is_none()) {
                        c.hover = None;
                        c.draw();
                    }
                });
                LRESULT(0)
            }
            WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT && with(|c| c.on_corner()) == Some(true) => {
                corner_cursor(hwnd);
                LRESULT(1)
            }
            WM_LBUTTONDOWN => {
                let off = with(|c| {
                    let (x, y) = c.stage.xy(lp);
                    c.on_down(x, y);
                    c.soft && c.sub.is_none() && c.resizing.is_none() && c.edit_anim.is_none() && c.move_anim.is_none() && c.hit(x, y).is_none() && !c.shards.borrow().hold(x, y)
                });
                // Between the pieces of glass there's only the desktop.
                if off == Some(true) {
                    close();
                }
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if msg == WM_LBUTTONUP && with(|c| std::mem::take(&mut c.ignore_release)) == Some(true) {
                    return LRESULT(0);
                }
                with(|c| {
                    if c.pressed.take().is_some() && c.soft {
                        c.draw();
                    }
                });
                let (x, y) = with(|c| c.stage.xy(lp)).unwrap_or_default();
                if with(|c| c.sub_let_go()) == Some(true) {
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
                let was_sliding = with(|c| c.sliding.take().map(|sl| c.hold_knob(sl)).is_some()).unwrap_or(false);
                if was_sliding {
                    let _ = ReleaseCapture();
                    with(|c| c.draw());
                    return LRESULT(0);
                }
                if with(|c| {
                    if !c.soft && c.resizing.is_some() {
                        c.resize_to(x, y);
                    }
                    c.end_resize()
                }).unwrap_or(false) {
                    let _ = ReleaseCapture();
                    return LRESULT(0);
                }
                // A tile held down: dropped where it was dragged, or (not moved) a click.
                if with(|c| c.drag.is_some()).unwrap_or(false) {
                    let dragged = with(|c| c.drop_tile()).unwrap_or(false);
                    let _ = ReleaseCapture();
                    if dragged {
                        return LRESULT(0);
                    }
                }
                click(x, y, msg == WM_RBUTTONUP);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
                let mut p = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut p);
                with(|c| {
                    let (bx, by) = c.stage.base();
                    c.on_wheel(p.x as f32 - bx, p.y as f32 - by, delta > 0)
                });
                LRESULT(0)
            }
            WM_APP_LIVE => {
                // Something arrived from the helper thread; the brightness slider may come or go.
                with(|c| {
                    if !c.open {
                        return;
                    }
                    if c.wanted_sliders() != c.sliders {
                        // A slider held whose display went away: let go of it.
                        if c.sliding.is_some_and(|sl| !c.wanted_sliders().contains(&sl)) {
                            c.sliding = None;
                            let _ = ReleaseCapture();
                        }
                        c.reshape();
                    }
                    c.draw();
                    // (A held level keeps its row; TIMER_POLL reads the list again once it's let go.)
                    if c.sub.as_ref().is_some_and(|s| s.drag.is_none()) {
                        c.refresh_sub();
                    }
                });
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_POLL => {
                // The sound may have been changed elsewhere (keyboard keys, the dock's wheel).
                with(|c| {
                    if c.drag.is_none() && c.sliding.is_none() && !c.menu_up {
                        let hdr = crate::tiles::hdr();
                        if hdr != c.hdr {
                            let visibility_changed = hdr.is_some() != c.hdr.is_some();
                            c.hdr = hdr;
                            if visibility_changed {
                                c.hover = None;
                                if !c.soft && hdr.is_none() && c.resizing.is_some_and(|h| h.item == Item::Tile(Tile::Hdr)) {
                                    c.resizing = None;
                                    c.clear_preview();
                                    c.ignore_release = true;
                                    c.pressed = None;
                                    if GetCapture() == hwnd {
                                        let _ = ReleaseCapture();
                                    }
                                }
                                c.reshape();
                            }
                            c.draw();
                        }
                    }
                    let mode = ConfiguredMode::read();
                    if mode != c.power_mode {
                        c.power_mode = mode;
                        c.draw();
                    }
                    let v = crate::status::volume();
                    if v != c.volume && c.sliding.is_none() {
                        c.volume = v;
                        c.draw();
                    }
                    // And the microphone (it can be plugged in or out: then its slider comes or goes).
                    if c.opts.mic {
                        let m = crate::audio::mic();
                        if m != c.mic && c.sliding.is_none() {
                            let reshape = m.is_some() != c.mic.is_some();
                            c.mic = m;
                            if reshape {
                                c.reshape();
                            }
                            c.draw();
                        }
                    }
                    if c.sub.as_ref().is_some_and(|s| s.drag.is_none()) {
                        c.refresh_sub();
                    }
                });
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_CARRY => {
                let _ = KillTimer(hwnd, TIMER_CARRY);
                with(|c| {
                    if c.held_drawn.borrow().is_none() {
                        c.carry.hide();
                    }
                });
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_AIM => {
                let _ = KillTimer(hwnd, TIMER_AIM);
                with(|c| c.carry_over());
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_EDIT => {
                with(|c| c.edit_step());
                LRESULT(0)
            }
            WM_TIMER if wp.0 == crate::morph::TIMER_START => {
                with(|c| c.stage.start(hwnd, &c.gfx.compositor, &c.glass()));
                LRESULT(0)
            }
            WM_TIMER if wp.0 == crate::morph::TIMER_SETTLE => {
                with(|c| {
                    c.stage.settle(hwnd);
                    c.ready_to_edit();
                });
                LRESULT(0)
            }
            WM_NCHITTEST => match with(|c| c.stage.hit_test(lp)) {
                Some(Some(r)) => r,
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            },
            WM_TIMER if wp.0 == TIMER_HIDE => {
                let _ = KillTimer(hwnd, TIMER_HIDE);
                if !is_open() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with(|c| {
                    c.sliding = None;
                    c.sub_let_go();
                    // Something else took the mouse mid-drag: the tile is dropped where it is.
                    c.drop_tile();
                    if c.end_resize() && !c.soft {
                        c.ignore_release = true;
                    }
                });
                LRESULT(0)
            }
            WM_APP_FRAME => {
                with(|c| {
                    if c.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                        c.on_frame();
                    }
                });
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // Another window came to the front (not its own power menu): it goes.
                if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE && !with(|c| c.menu_up).unwrap_or(false) {
                    close();
                }
                LRESULT(0)
            }
            WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 || wp.0 as u16 == VK_BACK.0 => {
                // Back from a submenu first.
                if with(|c| {
                    let open = c.open_sub().is_some();
                    c.hide_sub();
                    open
                }) != Some(true) && wp.0 as u16 == VK_ESCAPE.0
                {
                    close();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                close();
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// The two-headed arrow along the corner that can be pulled (the other way in a mirrored panel).
fn corner_cursor(hwnd: HWND) {
    let shape = if crate::gfx::is_mirrored(hwnd) { IDC_SIZENESW } else { IDC_SIZENWSE };
    if let Ok(cursor) = unsafe { LoadCursorW(None, shape) } {
        unsafe { SetCursor(cursor) };
    }
}

fn hook(on: bool) {
    unsafe {
        let old = HOOK.with(|h| h.get());
        if on && old == 0 {
            let module = GetModuleHandleW(None).unwrap_or_default();
            if let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), HINSTANCE(module.0), 0) {
                HOOK.with(|c| c.set(h.0 as isize));
            }
        } else if !on && old != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(old as *mut _));
            HOOK.with(|c| c.set(0));
        }
    }
}

/// A press outside the panel (and off its icons) closes it.
unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
            let pt = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
            // (Not while its power menu is up: that menu decides.)
            let mine = WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().filter(|c| !c.menu_up).map(|c| (c.zone, c.stage.on_panel(pt)))));
            if let Some((zone, in_panel)) = mine {
                let in_zone = pt.x >= zone.left && pt.x < zone.right && pt.y >= zone.top && pt.y < zone.bottom;
                if !in_zone && !in_panel {
                    SetTimer(None, 0, 1, Some(close_soon));
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

unsafe extern "system" fn close_soon(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    if is_open() {
        close();
    }
}

thread_local! {
    /// Which device menu was open last (true: the microphone's): a press on the *other*
    /// arrow that closed it should still open that one.
    static LAST_DEVICE_MENU: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}
