//! Batteries: your wireless devices (keyboard, mouse, headset, controller). Every 30 s this reads
//! the connected Bluetooth devices from Windows, and what the BatteryHub app last read: its live
//! snapshot (status.json, rewritten after each of its checks), and its history file for what the
//! snapshot leaves out (devices hidden in BatteryHub, or everything while it isn't running).
//! BatteryHub is needed for devices with their own USB receiver.

use super::paint::{Face, measure, paint};
use super::{Ctx, Drawn, Widget, WidgetId};
use crate::config::WidgetsConfig;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use windows::UI::Composition::CompositionDrawingSurface;
use windows::core::*;

/// Devices not heard from in this long are left out (switched off or put away).
const FRESH_SECS: u64 = 3 * 3600;
/// BatteryHub saves a history line for each connected device every 30 minutes: a "charging"
/// reading older than this missed one, so the device has gone (unplugged and switched off).
const CHARGING_FRESH_SECS: u64 = 40 * 60;
/// BatteryHub rewrites its snapshot every minute or so (30 s at the quickest): one older than this
/// was left behind (BatteryHub stopped without deleting it).
const SNAPSHOT_FRESH_SECS: u64 = 3 * 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Keyboard,
    Mouse,
    Headset,
    Controller,
}

/// One device's last reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub percent: u32,
    pub charging: bool,
    pub kind: Kind,
    /// Hidden in BatteryHub (shown here only if you ask).
    pub hidden: bool,
}

/// What kind of device it is, as a picture.
fn symbol(kind: Kind) -> crate::symbols::Symbol {
    use crate::symbols::Symbol;
    match kind {
        Kind::Keyboard => Symbol::Keyboard,
        Kind::Mouse => Symbol::Mouse,
        Kind::Headset => Symbol::Headphones,
        Kind::Controller => Symbol::Controller,
    }
}

/// BatteryHub writes device ids as UTF-32, each character as 8 hex digits.
pub fn decode_id(hex: &str) -> Option<String> {
    if hex.is_empty() || hex.len() % 8 != 0 {
        return None;
    }
    let mut s = String::new();
    for i in (0..hex.len()).step_by(8) {
        let v = u32::from_str_radix(hex.get(i..i + 8)?, 16).ok()?;
        s.push(char::from_u32(v)?);
    }
    Some(s)
}

/// A guess at what a device is, from its name or id: controller, keyboard, headset, else a mouse.
pub fn kind(name: &str) -> Kind {
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    // BatteryHub's id for a PlayStation controller is "ps:<product>:<serial>".
    let maker = n.split(':').next().unwrap_or("");
    if maker == "ps" || maker == "xbox" || has(&["controller", "gamepad", "dualsense", "dualshock", "xbox", "joy-con", "8bitdo"]) {
        Kind::Controller
    } else if has(&["headset", "headphone", "arctis", "cloud", "buds", "earbud", "nova", "audio"]) {
        Kind::Headset
    } else if has(&["keyboard", "ajazz", "keychron", "semico", "kbd", "akko", "epomaker", "nuphy"]) {
        Kind::Keyboard
    } else {
        Kind::Mouse
    }
}

/// "redragon_evision:226F" → "Redragon Evision"; "ps:0CE6:…" → "PS5 controller".
fn tidy(id: &str) -> String {
    let mut parts = id.split(':');
    let base = parts.next().unwrap_or(id);
    if base.eq_ignore_ascii_case("ps") {
        // The USB product ids Sony uses for each pad.
        return match parts.next().unwrap_or("").to_ascii_uppercase().as_str() {
            "0CE6" | "0DF2" => "PS5 controller",
            "05C4" | "09CC" => "PS4 controller",
            _ => "PlayStation controller",
        }
        .into();
    }
    base.split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The newest reading of each device in the history file (time, id, %, charging), oldest
/// device first; devices not heard from in 3 hours are left out.
pub fn latest(tsv: &str, now: u64) -> Vec<Device> {
    let mut out: Vec<(u64, Device)> = Vec::new();
    for line in tsv.lines() {
        let f: Vec<&str> = line.trim().split('\t').collect();
        if f.len() < 4 {
            continue;
        }
        let (Ok(t), Some(id), Ok(p)) = (f[0].parse::<u64>(), decode_id(f[1]), f[2].parse::<u32>()) else { continue };
        let charging = f[3].trim() == "1" && now.saturating_sub(t) <= CHARGING_FRESH_SECS;
        let d = Device { name: tidy(&id), kind: kind(&id), id, percent: p.min(100), charging, hidden: false };
        match out.iter_mut().find(|(_, x)| x.id == d.id) {
            Some(slot) if t >= slot.0 => *slot = (t, d),
            Some(_) => {}
            None => out.push((t, d)),
        }
    }
    out.into_iter().filter(|(t, _)| now.saturating_sub(*t) <= FRESH_SECS).map(|(_, d)| d).collect()
}

/// BatteryHub's own settings: its names for devices (id, name pairs) and the ones it hides.
fn names_and_hidden() -> (Vec<(String, String)>, Vec<String>) {
    use windows::Win32::System::Registry::*;
    let read = |value: PCWSTR| -> Vec<String> {
        unsafe {
            let mut size = 0u32;
            if RegGetValueW(HKEY_CURRENT_USER, w!("Software\\WirelessBattery"), value, RRF_RT_REG_MULTI_SZ, None, None, Some(&mut size)).is_err() || size < 2 {
                return Vec::new();
            }
            let mut buf = vec![0u16; size as usize / 2 + 1];
            if RegGetValueW(HKEY_CURRENT_USER, w!("Software\\WirelessBattery"), value, RRF_RT_REG_MULTI_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).is_err() {
                return Vec::new();
            }
            buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    };
    let aliases = read(w!("DeviceAliases"));
    let pairs = aliases.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), c[1].clone())).collect();
    (pairs, read(w!("HiddenDevices")))
}

/// The devices in BatteryHub's live snapshot (status.json), in its order: the ones its own
/// widget shows, with what it last read. None if it isn't a snapshot this understands.
pub fn snapshot(json: &str) -> Option<Vec<Device>> {
    let doc: serde_json::Value = serde_json::from_str(json).ok()?;
    if doc["version"].as_u64() != Some(1) {
        return None;
    }
    let devices = doc["devices"].as_array()?.iter().filter_map(|d| {
        let id = d["key"].as_str().filter(|k| !k.is_empty())?.to_string();
        // -1: never read yet.
        let percent = u32::try_from(d["percent"].as_i64()?).ok()?.min(100);
        let name = d["name"].as_str().filter(|n| !n.trim().is_empty()).map_or_else(|| tidy(&id), str::to_string);
        let kind = match d["kind"].as_str() {
            Some("keyboard") => Kind::Keyboard,
            Some("mouse") => Kind::Mouse,
            Some("headset") => Kind::Headset,
            Some("gamepad") => Kind::Controller,
            _ => match kind(&name) {
                Kind::Mouse => kind(&id),
                k => k,
            },
        };
        // Charging only while it's still there to charge (BatteryHub keeps the last reading).
        let charging = d["charging"].as_bool() == Some(true) && d["connected"].as_bool() != Some(false);
        Some(Device { id, name, percent, charging, kind, hidden: false })
    });
    Some(devices.collect())
}

/// The live snapshot, if BatteryHub is running and wrote it lately.
fn read_snapshot(dir: &str) -> Option<Vec<Device>> {
    let path = format!("{dir}\\WirelessBattery\\status.json");
    let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    if age.as_secs() > SNAPSHOT_FRESH_SECS {
        return None;
    }
    snapshot(&std::fs::read_to_string(&path).ok()?)
}

/// The snapshot's devices, then the history's ones it leaves out because they're hidden in
/// BatteryHub (shown here only if you ask, see `on_show`).
pub fn merged(live: Vec<Device>, history: Vec<Device>) -> Vec<Device> {
    let mut out = live;
    for d in history {
        if d.hidden && !out.iter().any(|x| x.id.eq_ignore_ascii_case(&d.id)) {
            out.push(d);
        }
    }
    out
}

fn read_devices() -> Option<Vec<Device>> {
    let dir = std::env::var("LOCALAPPDATA").ok()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let (names, hidden) = names_and_hidden();
    let tsv = std::fs::read_to_string(format!("{dir}\\WirelessBattery\\battery_history.tsv")).ok();
    let mut history = tsv.as_deref().map(|t| latest(t, now)).unwrap_or_default();
    for d in &mut history {
        d.hidden = hidden.iter().any(|h| h.eq_ignore_ascii_case(&d.id));
        if let Some((_, n)) = names.iter().find(|(id, _)| id.eq_ignore_ascii_case(&d.id)) {
            d.name = n.clone();
            let k = kind(n);
            if k != Kind::Mouse {
                d.kind = k;
            }
        }
    }
    let mut live = read_snapshot(&dir);
    // (The snapshot has each device's own name: the ones given in BatteryHub are its settings'.)
    for d in live.iter_mut().flatten() {
        if let Some((_, n)) = names.iter().find(|(id, _)| id.eq_ignore_ascii_case(&d.id)) {
            d.name = n.clone();
        }
    }
    match live {
        Some(live) => Some(merged(live, history)),
        None => tsv.map(|_| history),
    }
}

/// A name with only its letters and digits, to tell whether two are the same device's.
fn bare(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// BatteryHub and Windows name the same device a little differently ("Wireless Controller",
/// "DualSense Wireless Controller"): one name holding the other is the same device.
fn same_device(a: &str, b: &str) -> bool {
    let (a, b) = (bare(a), bare(b));
    a == b || a.len().min(b.len()) >= 6 && (a.contains(&b) || b.contains(&a))
}

/// BatteryHub's devices, then the connected Bluetooth ones it doesn't list; and the names of
/// those that share no level.
fn with_bluetooth(mut hub: Vec<Device>, found: Vec<super::bluetooth::Found>) -> (Vec<Device>, Vec<String>) {
    let listed = hub.len();
    let mut silent = Vec::new();
    for f in found {
        if hub[..listed].iter().any(|d| same_device(&d.name, &f.name)) {
            continue;
        }
        match f.percent {
            Some(percent) => hub.push(Device { id: format!("bluetooth:{:012X}", f.address), name: f.name, percent, charging: false, kind: f.kind, hidden: false }),
            None => silent.push(f.name),
        }
    }
    (hub, silent)
}

/// Where BatteryHub is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hub {
    Running,
    Installed,
    Missing,
}

fn hub_window() -> Option<windows::Win32::Foundation::HWND> {
    unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(w!("WirelessBatteryWnd"), None) }.ok().filter(|w| !w.is_invalid())
}

fn hub_exe() -> Option<String> {
    [("LOCALAPPDATA", "Programs\\BatteryHub"), ("ProgramFiles", "BatteryHub")].iter()
        .filter_map(|(var, dir)| Some(format!("{}\\{dir}\\BatteryHub.exe", std::env::var(var).ok()?)))
        .find(|p| std::path::Path::new(p).exists())
}

pub fn hub() -> Hub {
    if hub_window().is_some() {
        Hub::Running
    } else if hub_exe().is_some() {
        Hub::Installed
    } else {
        Hub::Missing
    }
}

/// What to say while BatteryHub isn't running (short: the panels give it one line).
pub const HUB_NOTE: &str = crate::lang::nt!("Dongles need BatteryHub");

/// What a connected device that shares no battery level shows in place of one.
pub const NO_LEVEL: &str = crate::lang::nt!("No level");

const HUB_DOWNLOAD: &str = "https://github.com/krisgfx9/Wireless-Device-Battery-Monitor/releases/latest";

/// Opens BatteryHub: its menu when it's running (a second copy of it just quits), starts it when
/// it's only installed, and otherwise the page to get it from.
pub fn open_hub() {
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_APP, WM_CONTEXTMENU};
    if let Some(window) = hub_window() {
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            // (The message its tray icon sends it on a right click.)
            let _ = PostMessageW(window, WM_APP + 1, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(WM_CONTEXTMENU as isize));
        }
    } else {
        crate::status::open(&hub_exe().unwrap_or_else(|| HUB_DOWNLOAD.into()));
    }
}

/// Whether a device is shown: as chosen for it, or else unless it's hidden in BatteryHub and
/// hidden ones aren't included.
pub fn shown(d: &Device, cfg: &WidgetsConfig) -> bool {
    cfg.battery_shown.get(&d.id).copied().unwrap_or(cfg.battery_hub_hidden || !d.hidden)
}

/// The devices to show, under the names given to them here.
pub fn on_show(devices: &[Device], cfg: &WidgetsConfig) -> Vec<Device> {
    devices.iter().filter(|d| shown(d, cfg)).map(|d| Device { name: cfg.battery_names.get(&d.id).cloned().unwrap_or_else(|| d.name.clone()), ..d.clone() }).collect()
}

/// Every device last read (none while the widget is off).
pub fn seen() -> Vec<Device> {
    DEVICES.lock().ok().and_then(|d| d.clone()).unwrap_or_default()
}

fn charging_ids(devices: &[Device]) -> Vec<String> {
    devices.iter().filter(|d| d.charging).map(|d| d.id.clone()).collect()
}

static DEVICES: Mutex<Option<Vec<Device>>> = Mutex::new(None);
/// The connected Bluetooth devices that share no level.
static SILENT: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WANTED: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);

fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| loop {
        if WANTED.load(Ordering::Relaxed) == 0 {
            STARTED.store(false, Ordering::Relaxed);
            return;
        }
        if super::seen(WidgetId::Battery) {
            let (now, silent) = with_bluetooth(read_devices().unwrap_or_default(), super::bluetooth::connected());
            let quieter = SILENT.lock().is_ok_and(|mut s| std::mem::replace(&mut *s, silent.clone()) != silent);
            let changed = DEVICES.lock().map(|mut d| {
                if d.as_ref() == Some(&now) {
                    return false;
                }
                *d = Some(now);
                true
            });
            if changed.unwrap_or(false) || quieter {
                crate::media::poke();
            }
        }
        std::thread::sleep(Duration::from_secs(30));
    });
}

pub struct BatteryWidget {
    devices: Option<Vec<Device>>,
    shown: usize,
    /// Too narrow for them all: the first on show (the mouse wheel moves them on), and whether
    /// there are others to move on to.
    first: usize,
    scrolls: bool,
    restored: bool,
    /// Its devices gliding to their places as it's made wider or narrower, and the first it last drew.
    flow: super::flow::Flow,
    drawn_first: usize,
    /// How the liquid that shows the levels swings, and whether the look it last drew has any.
    slosh: super::slosh::Slosh,
    liquid: bool,
    /// Its bubbles and swell: whether they may move (the setting, and Windows'), whether the look it
    /// last drew has any moving now, and the clock they go by.
    motion: bool,
    lively: bool,
    quick: bool,
    born: std::time::Instant,
    /// The devices charging when it last looked: one plugged in splashes.
    charging: Vec<String>,
}

impl Default for BatteryWidget {
    fn default() -> Self {
        WANTED.fetch_add(1, Ordering::Relaxed);
        BatteryWidget { devices: None, shown: 0, first: 0, scrolls: false, restored: false, flow: Default::default(), drawn_first: 0, slosh: Default::default(), liquid: false, motion: false, lively: false, quick: false, born: std::time::Instant::now(), charging: Vec::new() }
    }
}

impl Drop for BatteryWidget {
    fn drop(&mut self) {
        WANTED.fetch_sub(1, Ordering::Relaxed);
    }
}

fn glyph(k: Kind) -> &'static str {
    match k {
        Kind::Keyboard => "\u{E92E}",
        Kind::Mouse => "\u{E962}",
        Kind::Headset => "\u{E95B}",
        Kind::Controller => "\u{E7FC}",
    }
}

impl Widget for BatteryWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Battery
    }

    fn update(&mut self, cfg: &WidgetsConfig) -> bool {
        start();
        if let Some(d) = DEVICES.lock().ok().and_then(|d| d.clone()) {
            // (Hidden ones count too: showing them isn't plugging them in.)
            let charging = charging_ids(&d);
            if self.devices.is_some() && self.liquid && charging.iter().any(|id| !self.charging.contains(id)) {
                self.slosh.knock(0.0, 6.0, std::time::Instant::now());
            }
            self.charging = charging;
            self.devices = Some(on_show(&d, cfg));
        }
        self.motion = cfg.battery_motion && crate::motion::windows_animates();
        // What was scrolled to last time is first again.
        if !std::mem::replace(&mut self.restored, true) {
            self.first = cfg.widget_first.get(WidgetId::Battery.key()).copied().unwrap_or(self.first);
        }
        true
    }

    fn key(&self, _ctx: &Ctx) -> String {
        match &self.devices {
            None => "loading".into(),
            Some(d) => format!("{}{}#{}", self.first, self.motion, d.iter().map(|x| format!("{}={}{}{}", x.id, x.percent, x.charging, x.name)).collect::<Vec<_>>().join(",")),
        }
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        let s = ctx.s;
        (self.liquid, self.lively, self.quick) = (false, false, false);
        let (pad, gap, size, icon) = (14.0 * s, 14.0 * s, 13.0 * s, 20.0 * s);
        let devices = self.devices.clone().unwrap_or_default();
        let message = match &self.devices {
            None => Some(crate::lang::t("Loading\u{2026}")),
            Some(d) if d.is_empty() => Some(crate::lang::t("No devices")),
            _ => None,
        };
        if ctx.cfg.layout.dock_edge.side() {
            self.flow.reset();
            // (The next one shows too once there's a second row.)
            self.scrolls = devices.len() > 1 + usize::from(super::paint::rail_extra(ctx) >= 2);
            self.first %= devices.len().max(1);
            self.shown = devices.len().min(1);
            if let Some(d) = devices.get(self.first) {
                let value = format!("{}{}%", if d.charging { "+" } else { "" }, d.percent);
                let colour = if d.charging { super::fizz::colour(d.percent, (0.24, 0.80, 0.45)) } else if d.percent <= 20 {
                    (1., 0.35, 0.28)
                } else if ctx.light { (0.08, 0.31, 0.70) } else { (0.55, 0.84, 1.) };
                let state = if d.charging { crate::lang::t("Charging") } else if d.percent <= 20 { crate::lang::t("Low") } else { crate::lang::t("In use") };
                let next = &devices[(self.first + 1) % devices.len()];
                let pct = format!("{}%", next.percent);
                let second = if devices.len() > 1 { (next.name.as_str(), pct.as_str()) } else { (crate::lang::t("Power"), state) };
                return super::paint::rail_details(ctx, surface, glyph(d.kind), Face::Icon, &value, self.first,
                    super::paint::Detail::Meter(d.percent as f32 / 100., colour), &[(crate::lang::t("Device"), &d.name), second]);
            }
            return super::paint::rail_tile(ctx, surface, crate::lang::t("Battery"), Face::Text, if self.devices.is_none() { "…" } else { crate::lang::t("None") }, 0);
        }
        if let (Some(look), None) = (ctx.cfg.dock_look(), message) {
            use crate::cards::win::chips;
            let moves = self.motion && ctx.animate();
            self.liquid = look != crate::config::WidgetStyle::Flyouts && moves;
            if !self.liquid {
                self.slosh = Default::default();
            }
            let swing = self.slosh.at(std::time::Instant::now());
            // (An hour round and round: the clock stays fine enough to draw by.)
            let time = moves.then(|| (self.born.elapsed().as_secs_f64() % 3600.0) as f32);
            // Bubbles where one is charging; the board's levels swell gently all the time.
            self.quick = moves && devices.iter().any(|d| d.charging && d.percent < 100);
            self.lively = self.quick || moves && look == crate::config::WidgetStyle::Board && devices.iter().any(|d| (1..100).contains(&d.percent));
            let chips: Vec<_> = devices.iter().map(|d| chips::Chip::Battery { symbol: symbol(d.kind), percent: d.percent.min(100) as u8, charging: d.charging, swing, time, name: d.name.clone() }).collect();
            let turn = chips::Turn { first: &mut self.first, drawn_first: &mut self.drawn_first, flow: &mut self.flow };
            let shown = chips::draw(ctx, surface, look, &chips, turn)?;
            (self.shown, self.scrolls) = (shown.items.len(), !shown.all);
            return Ok(shown.drawn);
        }
        // Each device: its icon, (a bolt), its %.
        let bolt = 12.0 * s;
        let widths: Vec<f32> = devices
            .iter()
            .map(|d| icon + 4.0 * s + if d.charging { bolt } else { 0.0 } + measure(ctx, &format!("{}%", d.percent), Face::Bold, size).ceil())
            .collect();
        let msg_w = message.map_or(0.0, |m| measure(ctx, m, Face::Text, size).ceil());
        let natural = if message.is_some() { 2.0 * pad + msg_w } else { 2.0 * pad + widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32 };
        let min = if message.is_some() { natural.ceil() } else { (2.0 * pad + widths.iter().cloned().fold(0.0, f32::max)).ceil() };
        let max = (natural).ceil().min(520.0 * s).max(min);
        let keep = super::pages::room_for(&widths, ctx.preferred_form.unwrap_or(0) as usize, pad, gap);
        let w = ctx.width.unwrap_or(natural).max(keep).clamp(min, max).round();
        // As many devices as fit (from wherever the mouse wheel moved them on to).
        let all = super::pages::shown(&widths, 0, w - 2.0 * pad, gap).len() == widths.len();
        let on_show = super::pages::shown(&widths, self.first, w - 2.0 * pad, gap);
        let shown = on_show.len();
        let used = 2.0 * pad + on_show.iter().map(|&k| widths[k]).sum::<f32>() + gap * shown.saturating_sub(1) as f32;
        self.shown = shown;
        self.scrolls = !all;
        // Made wider or narrower, each device glides to its place (scrolled on, they slide in whole).
        if self.first != self.drawn_first {
            self.flow.jump();
            self.drawn_first = self.first;
        }
        let mut target = Vec::new();
        let mut tx = ((w - used) / 2.0 + pad).round();
        if message.is_none() {
            for &k in &on_show {
                target.push((k as u32, tx - w / 2.0, 0.0));
                tx += widths[k] + gap;
            }
        }
        let parts = self.flow.at(&target, std::time::Instant::now(), ctx.animate(), s);
        paint(ctx, surface, w, |p| {
            let mid = (p.h / 2.0).round();
            if let Some(m) = message {
                let x = ((w - msg_w) / 2.0).round();
                p.text(m, x, mid, x + msg_w + 2.0, Face::Text, size, p.ink(), 0.6)?;
                return Ok(());
            }
            for part in &parts {
                let Some(d) = devices.get(part.id as usize) else { continue };
                let (mut x, a) = (part.x + w / 2.0, part.a);
                let low = d.percent <= 20 && !d.charging;
                let colour = if low { (1.0, 0.33, 0.30) } else { p.ink() };
                p.text(glyph(d.kind), x, mid, x + icon + 2.0, Face::Icon, 16.0 * s, p.ink(), 0.9 * a)?;
                x += icon + 4.0 * s;
                if d.charging {
                    p.text("\u{E945}", x, mid, x + bolt + 2.0, Face::Icon, 11.0 * s, super::fizz::colour(d.percent, (0.35, 0.85, 0.45)), a)?;
                    x += bolt;
                }
                let t = format!("{}%", d.percent);
                let tw = measure(ctx, &t, Face::Bold, size).ceil();
                p.text(&t, x, mid, x + tw + 2.0, Face::Bold, size, colour, 0.96 * a)?;
            }
            Ok(())
        })?;
        Ok(Drawn { w, zones: vec![[0.0, w]], min, max, form: shown as u8, page: if all { 0 } else { self.first as u32 }, eases: true, ..Default::default() })
    }

    fn moving(&self) -> bool {
        self.rearranging() || (self.liquid && self.slosh.moving())
    }

    fn rearranging(&self) -> bool {
        self.flow.moving(std::time::Instant::now())
    }

    fn lively(&self) -> bool {
        self.lively
    }

    fn quick(&self) -> bool {
        self.quick
    }

    fn first_item(&self) -> Option<usize> {
        Some(self.first)
    }

    fn knock(&mut self, dx: f32, dy: f32) {
        if self.liquid {
            self.slosh.knock(dx, dy, std::time::Instant::now());
        }
    }

    fn scroll(&mut self, steps: i32) -> bool {
        let n = self.devices.as_ref().map_or(0, Vec::len);
        if !self.scrolls || n < 2 {
            return false;
        }
        self.first = super::pages::scrolled(self.first, n, steps);
        true
    }

    fn brief(&self) -> super::Brief {
        use crate::symbols::Symbol;
        // The one that runs out first, then the others.
        let mut all: Vec<&Device> = self.devices.iter().flatten().collect();
        all.sort_by_key(|d| d.percent);
        let one = |d: &&Device| super::Brief { symbol: Some(symbol(d.kind)), text: format!("{}%", d.percent), ..Default::default() };
        match all.first() {
            Some(d) => super::Brief { more: all.iter().skip(1).map(one).collect(), ..one(d) },
            None => super::Brief { symbol: Some(Symbol::Battery), ..Default::default() },
        }
    }

    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>) {
        use crate::menu::Entry;
        let rings: Vec<_> = self.devices.iter().flatten().map(|d| crate::cards::Ring { symbol: symbol(d.kind), name: d.name.clone(), value: format!("{}%", d.percent), full: d.percent as f32 / 100.0, charging: d.charging, fizzes: self.motion && d.charging && d.percent < 100 }).collect();
        let mut rings = rings;
        for name in SILENT.lock().map(|s| s.clone()).unwrap_or_default() {
            rings.push(crate::cards::Ring { symbol: symbol(kind(&name)), name, value: crate::lang::t(NO_LEVEL).into(), full: 0.0, charging: false, fizzes: false });
        }
        let mut e = vec![Entry::Header(crate::lang::t("Batteries").into())];
        e.extend(rings.chunks(4).map(|row| Entry::Card { id: None, card: crate::cards::Card::Rings(row.to_vec()) }));
        let hub = hub();
        if self.devices.is_none() {
            e.push(Entry::Label(crate::lang::t("Loading\u{2026}").into()));
        } else if hub != Hub::Running {
            e.push(Entry::Label(crate::lang::t(HUB_NOTE).into()));
        } else if rings.is_empty() {
            e.push(Entry::Label(crate::lang::t("No wireless devices lately").into()));
        }
        (e, Some(if hub == Hub::Missing { crate::lang::t("Get BatteryHub") } else { crate::lang::t("Open BatteryHub") }))
    }

    fn click(&mut self, _zone: usize) {
        open_hub();
    }

    fn tip(&self, _zone: usize) -> String {
        match &self.devices {
            None => crate::lang::t("Batteries").into(),
            Some(d) if d.is_empty() && hub() != Hub::Running => crate::lang::tf("No devices. {HUB_NOTE}", &[&(crate::lang::t(HUB_NOTE))]),
            Some(d) if d.is_empty() => crate::lang::t("No wireless devices lately").into(),
            Some(d) => d
                .iter()
                .map(|x| format!("{} {}%{}", x.name, x.percent, if x.charging { crate::lang::t(" (charging)") } else { "" }))
                .collect::<Vec<_>>()
                .join(" \u{B7} "),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> Device {
        Device { id: id.into(), name: name.into(), percent: 50, charging: false, kind: Kind::Mouse, hidden: false }
    }

    #[test]
    fn a_bluetooth_device_batteryhub_lists_shows_once() {
        let found = |name: &str, percent| crate::widgets::bluetooth::Found { address: 1, name: name.into(), kind: Kind::Mouse, percent };
        let (all, silent) = with_bluetooth(vec![device("ps:0CE6:1", "DualSense Wireless Controller")], vec![found("Wireless Controller", Some(10)), found("MX Master 3", Some(70)), found("Buds", None)]);
        assert_eq!(all.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["DualSense Wireless Controller", "MX Master 3"]);
        assert_eq!(silent, ["Buds"]);
    }

    #[test]
    fn names_and_choices_made_here_apply() {
        let mut cfg = WidgetsConfig::default();
        cfg.battery_names.insert("a".into(), "Desk mouse".into());
        cfg.battery_shown.insert("b".into(), false);
        let shown = on_show(&[device("a", "A"), device("b", "B")], &cfg);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name, "Desk mouse");
    }

    const SEMICO: &str = "00000073000000650000006D00000069000000630000006F0000003A00000031000000410000003200000043";
    const REDRAGON: &str = "0000007200000065000000640000007200000061000000670000006F0000006E0000005F00000065000000760000006900000073000000690000006F0000006E0000003A00000032000000320000003600000046";

    #[test]
    fn decode_id_reads_utf32_hex() {
        assert_eq!(decode_id(SEMICO).as_deref(), Some("semico:1A2C"));
        assert_eq!(decode_id(REDRAGON).as_deref(), Some("redragon_evision:226F"));
        assert_eq!(decode_id("zz"), None);
    }

    #[test]
    fn latest_per_device() {
        let tsv = format!("100\t{SEMICO}\t80\t0\n100\t{REDRAGON}\t50\t0\n9000\t{SEMICO}\t77\t1\n");
        let d = latest(&tsv, 9000 + 60);
        assert_eq!(d.len(), 2);
        assert_eq!(d.iter().find(|x| x.id == "semico:1A2C").map(|x| (x.percent, x.charging)), Some((77, true)));
        // Three hours later the Redragon reading (from time 100) is too old to show.
        let d = latest(&tsv, 100 + 3 * 3600 + 1);
        assert_eq!(d.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["semico:1A2C"]);
    }

    #[test]
    fn devices_hidden_in_batteryhub_show_only_when_asked() {
        let dev = |id: &str, hidden| Device { id: id.into(), name: id.into(), percent: 50, charging: false, kind: Kind::Mouse, hidden };
        let all = vec![dev("a", false), dev("b", true)];
        assert_eq!(on_show(&all, &WidgetsConfig { battery_hub_hidden: false, ..Default::default() }), vec![dev("a", false)]);
        assert_eq!(on_show(&all, &WidgetsConfig { battery_hub_hidden: true, ..Default::default() }), all);
    }

    #[test]
    fn icon_from_name() {
        assert_eq!(kind("AJAZZ 820 Max Plus Keyboard"), Kind::Keyboard);
        assert_eq!(kind("SteelSeries Arctis headset"), Kind::Headset);
        assert_eq!(kind("redragon_evision:226F"), Kind::Mouse);
        assert_eq!(kind("ps:0CE6:3699378947"), Kind::Controller);
        assert_eq!(kind("Xbox Wireless Controller"), Kind::Controller);
        // "ps" only counts as the maker, not inside another name.
        assert_eq!(kind("upsilon:1234"), Kind::Mouse);
    }

    #[test]
    fn a_charging_reading_that_missed_its_next_check_no_longer_charges() {
        let tsv = format!("1000\t{SEMICO}\t35\t1\n");
        assert!(latest(&tsv, 1000 + 30 * 60)[0].charging);
        // Unplugged and switched off: BatteryHub has nothing newer to write.
        let d = latest(&tsv, 1000 + 41 * 60);
        assert_eq!((d[0].percent, d[0].charging), (35, false));
    }

    #[test]
    fn reads_batteryhubs_live_snapshot() {
        let json = r#"{
  "version": 1,
  "updated": "2026-12-12T23:19:40Z",
  "source": "snapshot",
  "devices": [
    {"key": "ps:0CE6:3699378947", "name": "DualSense", "kind": "gamepad", "via": "USB", "percent": 35, "live": true, "charging": true, "asleep": false, "connected": true, "low": false, "levelText": "", "detail": "", "millivolts": 0},
    {"key": "semico:1A2C", "name": "AJAZZ 820 Max Plus", "kind": "keyboard", "via": "2.4G", "percent": 52, "live": false, "charging": true, "asleep": false, "connected": false, "low": false, "levelText": "", "detail": "", "millivolts": 0},
    {"key": "new:1", "name": "", "kind": "other", "via": "", "percent": -1, "live": false, "charging": false, "asleep": false, "connected": true, "low": false, "levelText": "", "detail": "", "millivolts": 0}
  ]
}"#;
        let d = snapshot(json).unwrap();
        assert_eq!(d.len(), 2, "a device never read yet is left out");
        assert_eq!((d[0].id.as_str(), d[0].name.as_str(), d[0].kind, d[0].percent, d[0].charging), ("ps:0CE6:3699378947", "DualSense", Kind::Controller, 35, true));
        // Its last reading said charging, but it's gone now.
        assert_eq!((d[1].kind, d[1].percent, d[1].charging), (Kind::Keyboard, 52, false));
        assert_eq!(snapshot(r#"{"version": 1, "devices": []}"#), Some(vec![]));
        assert_eq!(snapshot(r#"{"version": 2, "devices": []}"#), None);
        assert_eq!(snapshot("not json"), None);
    }

    #[test]
    fn devices_hidden_in_batteryhub_come_from_its_history() {
        let dev = |id: &str, percent, hidden| Device { id: id.into(), name: id.into(), percent, charging: false, kind: Kind::Mouse, hidden };
        let live = vec![dev("ps:0CE6:1", 40, false)];
        let history = vec![dev("ps:0CE6:1", 35, false), dev("semico:1A2C", 52, true), dev("old:1", 10, false)];
        let all = merged(live, history);
        // The live reading wins; the hidden keyboard is added; a shown device the live snapshot
        // doesn't list any more (BatteryHub took it off its widget) stays off.
        assert_eq!(all.iter().map(|d| (d.id.as_str(), d.percent)).collect::<Vec<_>>(), vec![("ps:0CE6:1", 40), ("semico:1A2C", 52)]);
    }

    #[test]
    fn playstation_pads_get_a_readable_name() {
        assert_eq!(tidy("ps:0CE6:3699378947"), "PS5 controller");
        assert_eq!(tidy("ps:09cc:1"), "PS4 controller");
        assert_eq!(tidy("ps:1234:1"), "PlayStation controller");
        assert_eq!(tidy("redragon_evision:226F"), "Redragon Evision");
    }

    #[test]
    fn the_wheel_moves_them_on_only_when_some_dont_fit() {
        let dev = |id: &str| Device { id: id.into(), name: id.into(), percent: 50, charging: false, kind: Kind::Mouse, hidden: false };
        let mut widget = BatteryWidget::default();
        widget.devices = Some(vec![dev("a"), dev("b")]);
        assert!(!widget.scroll(1));
        assert_eq!(widget.first, 0);
        widget.scrolls = true;
        assert!(widget.scroll(1));
        assert_eq!(widget.first, 1);
    }
}
