//! Resources: how busy the PC is (processor, memory, graphics, network), read once a second
//! on a thread of its own while the widget is on the dock and the dock is showing.

use super::paint::{Face, measure, paint};
use super::{Ctx, Drawn, Widget, WidgetId};
use crate::config::WidgetsConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::UI::Composition::CompositionDrawingSurface;
use windows::core::*;

/// How busy the processor was between two readings of (idle, kernel, user) time; kernel
/// time includes idle time. 0 to 100.
pub fn cpu_percent(prev: (u64, u64, u64), now: (u64, u64, u64)) -> f32 {
    let idle = now.0.saturating_sub(prev.0);
    let total = now.1.saturating_sub(prev.1) + now.2.saturating_sub(prev.2);
    if total == 0 {
        return 0.0;
    }
    (total.saturating_sub(idle) as f64 * 100.0 / total as f64).clamp(0.0, 100.0) as f32
}

/// A speed, short: "0 KB/s", "1.5 KB/s", "2.4 MB/s".
pub fn speed(bytes_per_s: f64) -> String {
    let kb = bytes_per_s / 1000.0;
    if kb < 0.05 {
        "0 KB/s".into()
    } else if kb < 1000.0 {
        if kb < 10.0 { format!("{kb:.1} KB/s") } else { format!("{kb:.0} KB/s") }
    } else {
        let mb = kb / 1000.0;
        if mb < 10.0 { format!("{mb:.1} MB/s") } else { format!("{mb:.0} MB/s") }
    }
}

/// The network now (down, up) and the last minute's downloads (0-1, the busiest second 1), while
/// it's shown.
pub fn network() -> Option<(String, String, Vec<f32>)> {
    let u = USAGE.lock().ok()?.clone()?;
    let t: Vec<f32> = HISTORY.lock().ok()?.iter().map(|v| v[3]).collect();
    // (A trickle isn't drawn as if it were a flood.)
    let most = t.iter().copied().fold(0.05, f32::max);
    Some((speed(u.down_bps), speed(u.up_bps), t.iter().map(|v| v / most).collect()))
}

/// The latest reading.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub cpu: f32,
    pub mem: f32,
    pub mem_used_gb: f32,
    pub mem_total_gb: f32,
    /// None: no reading (no graphics counters).
    pub gpu: Option<f32>,
    pub down_bps: f64,
    pub up_bps: f64,
}

static USAGE: Mutex<Option<Usage>> = Mutex::new(None);
/// The last minute's processor, memory and graphics use (0-1) and download (MB a second), newest last.
static HISTORY: Mutex<std::collections::VecDeque<[f32; 4]>> = Mutex::new(std::collections::VecDeque::new());
/// How many readings there have been.
static READINGS: AtomicUsize = AtomicUsize::new(0);
// One sampler serves all monitors. Keep the shutdown decision and the
// running flag under the same lock so a new widget cannot miss a restart.
#[derive(Default)]
struct Demand {
    widgets: usize,
    gpu: usize,
    network: usize,
    running: bool,
}

impl Demand {
    fn change(&mut self, before: Shown, after: Shown) {
        self.gpu = self.gpu - usize::from(before.gpu) + usize::from(after.gpu);
        self.network = self.network - usize::from(before.network) + usize::from(after.network);
    }
}

static WANTED: LazyLock<Mutex<Demand>> = LazyLock::new(Default::default);

/// How many readings the charts show.
const MINUTE: usize = 60;

/// Empties the charts: what they hold is older than the minute they show.
fn forget() {
    if let Ok(mut h) = HISTORY.lock() {
        h.clear();
    }
}

/// Reads the numbers once a second while wanted and the dock shows; tells the dock when they
/// change.
fn start(before: Shown, after: Shown) {
    let mut demand = WANTED.lock().unwrap();
    demand.change(before, after);
    if demand.running { return; }
    demand.running = true;
    drop(demand);
    std::thread::spawn(|| {
        let mut sampler = Sampler::default();
        // (Left from an earlier time the widget was there.)
        forget();
        let mut away = 0;
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let (gpu, network) = {
                let mut demand = WANTED.lock().unwrap();
                if demand.widgets == 0 {
                    if let Ok(mut u) = USAGE.lock() { *u = None; }
                    demand.running = false;
                    return;
                }
                (demand.gpu != 0, demand.network != 0)
            };
            if !gpu { sampler.gpu = None; }
            if !network { sampler.net = None; }
            if !super::seen(WidgetId::Resources) {
                sampler.pause();
                away += 1;
                if away == MINUTE {
                    forget();
                }
                continue;
            }
            away = 0;
            let Some(next) = sampler.read(gpu, network) else { continue };
            if let Ok(mut h) = HISTORY.lock() {
                // (A graphics reading that didn't come is no drop to nothing.)
                let gpu = next.gpu.map(|g| g / 100.0).or(h.back().map(|v| v[2])).unwrap_or(0.0);
                h.push_back([next.cpu / 100.0, next.mem / 100.0, gpu, (next.down_bps / 1e6) as f32]);
                if h.len() > MINUTE {
                    h.pop_front();
                }
            }
            READINGS.fetch_add(1, Ordering::Relaxed);
            let changed = USAGE.lock().map(|mut u| {
                let changed = u.as_ref() != Some(&next);
                *u = Some(next);
                changed
            });
            if changed.unwrap_or(false) {
                crate::media::poke();
            }
        }
    });
}

/// Keeps the previous readings to work out rates.
#[derive(Default)]
struct Sampler {
    cpu: Option<(u64, u64, u64)>,
    net: Option<(u64, u64, Instant)>,
    // Remember a failed open until toggled off, avoiding a retry every second.
    gpu: Option<Option<Gpu>>,
}

impl Sampler {
    /// The dock is hidden: the next reading starts afresh.
    fn pause(&mut self) {
        self.cpu = None;
        self.net = None;
    }

    fn read(&mut self, want_gpu: bool, want_network: bool) -> Option<Usage> {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        use windows::Win32::System::Threading::GetSystemTimes;
        let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.ok()?;
        let now_cpu = (ticks(i), ticks(k), ticks(u));
        let cpu = self.cpu.map(|p| cpu_percent(p, now_cpu));
        self.cpu = Some(now_cpu);
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        let gb = |b: u64| (b as f64 / 1_073_741_824.0) as f32;
        let total = gb(m.ullTotalPhys);
        let used = gb(m.ullTotalPhys.saturating_sub(m.ullAvailPhys));
        let counters = if want_network { network_bytes() } else { None };
        let (down, up) = match (counters, self.net) {
            (Some((rx, tx)), Some((prx, ptx, t))) => {
                let dt = t.elapsed().as_secs_f64().max(0.1);
                self.net = Some((rx, tx, Instant::now()));
                (rx.saturating_sub(prx) as f64 / dt, tx.saturating_sub(ptx) as f64 / dt)
            }
            (Some((rx, tx)), None) => {
                self.net = Some((rx, tx, Instant::now()));
                (0.0, 0.0)
            }
            _ => (0.0, 0.0),
        };
        let gpu = if want_gpu {
            self.gpu.get_or_insert_with(Gpu::open).as_mut().and_then(Gpu::read)
        } else { None };
        Some(Usage { cpu: cpu?, mem: m.dwMemoryLoad as f32, mem_used_gb: used, mem_total_gb: total, gpu, down_bps: down, up_bps: up })
    }
}

/// Bytes received and sent so far by the PC's real network adapters.
pub fn network_bytes() -> Option<(u64, u64)> {
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let (mut rx, mut tx) = (0u64, 0u64);
        for r in rows {
            // Real adapters only (each also shows up through filter layers), not loopback.
            if r.InterfaceAndOperStatusFlags._bitfield & 1 == 0 || r.Type == 24 {
                continue;
            }
            rx += r.InOctets;
            tx += r.OutOctets;
        }
        FreeMibTable(table as *const _);
        Some((rx, tx))
    }
}

/// The graphics card's 3D engines' use, from Windows' performance counters.
struct Gpu {
    query: isize,
    counter: isize,
}

impl Gpu {
    fn open() -> Option<Gpu> {
        use windows::Win32::System::Performance::*;
        unsafe {
            let mut query = 0isize;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut counter = 0isize;
            if PdhAddEnglishCounterW(query, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut counter) != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            let _ = PdhCollectQueryData(query);
            Some(Gpu { query, counter })
        }
    }

    fn read(&mut self) -> Option<f32> {
        use windows::Win32::System::Performance::*;
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            let _ = PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return Some(0.0);
            }
            // u64s, so the items inside are aligned.
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return None;
            }
            let total: f64 = std::slice::from_raw_parts(items, count as usize).iter().filter(|i| i.FmtValue.CStatus == 0).map(|i| i.FmtValue.Anonymous.doubleValue).sum();
            Some(total.clamp(0.0, 100.0) as f32)
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::System::Performance::PdhCloseQuery(self.query);
        }
    }
}

/// One thing shown: its icon, its number, and how full its bar is (None: no bar).
struct Item {
    icon: char,
    value: String,
    frac: Option<f32>,
    /// The widest its number gets (so the widget doesn't jump about as numbers change).
    widest: &'static str,
}

/// Which readings are switched on in Settings.
#[derive(Clone, Copy, Default)]
pub struct Shown {
    pub cpu: bool,
    pub memory: bool,
    pub gpu: bool,
    pub network: bool,
}

/// The hover label: the readings that are switched on (the processor if none are).
pub fn tip_text(u: &Usage, show: Shown) -> String {
    let mut parts = Vec::new();
    if show.memory {
        parts.push(crate::lang::tf("Memory {}% ({} of {} GB)", &[&(format!("{:.0}", u.mem)), &(format!("{:.1}", u.mem_used_gb)), &(format!("{:.0}", u.mem_total_gb))]));
    }
    if show.gpu {
        if let Some(g) = u.gpu {
            parts.push(crate::lang::tf("GPU {g}%", &[&(format!("{:.0}", g))]));
        }
    }
    if show.network {
        parts.push(format!("\u{2193} {}  \u{2191} {}", speed(u.down_bps), speed(u.up_bps)));
    }
    if show.cpu || parts.is_empty() {
        parts.insert(0, crate::lang::tf("CPU {}%", &[&(format!("{:.0}", u.cpu))]));
    }
    parts.join(" \u{B7} ")
}

pub struct ResourcesWidget {
    usage: Option<Usage>,
    items: Vec<Item>,
    shown: Shown,
    /// Too narrow for them all: the first on show (the mouse wheel moves them on), and whether
    /// there are others to move on to.
    first: usize,
    scrolls: bool,
    restored: bool,
    /// Drawn in one of the widget styles.
    together: bool,
    /// Its readings gliding to their places as it's made wider or narrower, and the first it last drew.
    flow: super::flow::Flow,
    drawn_first: usize,
}

impl Default for ResourcesWidget {
    fn default() -> Self {
        WANTED.lock().unwrap().widgets += 1;
        ResourcesWidget { usage: None, items: Vec::new(), shown: Shown::default(), first: 0, scrolls: false, restored: false, together: false, flow: Default::default(), drawn_first: 0 }
    }
}

impl Drop for ResourcesWidget {
    fn drop(&mut self) {
        let mut demand = WANTED.lock().unwrap();
        demand.change(self.shown, Shown::default());
        demand.widgets -= 1;
    }
}

impl ResourcesWidget {
    /// What it shows in the dock, the network as one (its download speed).
    fn chips(&self) -> Vec<crate::cards::win::chips::Chip> {
        use crate::cards::win::chips::Chip;
        use crate::symbols::Symbol;
        let past: Vec<[f32; 4]> = HISTORY.lock().map(|h| h.iter().copied().collect()).unwrap_or_default();
        self.items.iter().filter_map(|i| {
            let (symbol, points) = match i.icon {
                '\u{E950}' => (Symbol::Processor, past.iter().map(|p| p[0]).collect()),
                '\u{E964}' => (Symbol::Memory, past.iter().map(|p| p[1]).collect()),
                '\u{E7F4}' => (Symbol::Graphics, past.iter().map(|p| p[2]).collect()),
                '\u{E896}' => (Symbol::Download, network().map(|n| n.2).unwrap_or_default()),
                _ => return None,
            };
            Some(Chip::Reading { symbol, value: i.value.clone(), full: i.frac, points })
        }).collect()
    }
}

impl Widget for ResourcesWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Resources
    }

    fn update(&mut self, cfg: &WidgetsConfig) -> bool {
        let shown = Shown { cpu: cfg.resources_cpu, memory: cfg.resources_memory, gpu: cfg.resources_gpu, network: cfg.resources_network };
        start(self.shown, shown);
        self.shown = shown;
        self.usage = USAGE.lock().ok().and_then(|u| u.clone());
        // What was scrolled to last time is first again.
        if !std::mem::replace(&mut self.restored, true) {
            self.first = cfg.widget_first.get(WidgetId::Resources.key()).copied().unwrap_or(self.first);
        }
        let u = self.usage.clone().unwrap_or_default();
        let ready = self.usage.is_some();
        let pct = |v: f32| if ready { format!("{v:.0}%") } else { "\u{2013}".into() };
        let cpu = Item { icon: '\u{E950}', value: pct(u.cpu), frac: Some(u.cpu / 100.0), widest: "100%" };
        let mut items = Vec::new();
        if cfg.resources_memory {
            items.push(Item { icon: '\u{E964}', value: pct(u.mem), frac: Some(u.mem / 100.0), widest: "100%" });
        }
        if cfg.resources_gpu && (u.gpu.is_some() || !ready) {
            let g = u.gpu.unwrap_or(0.0);
            items.push(Item { icon: '\u{E7F4}', value: pct(g), frac: Some(g / 100.0), widest: "100%" });
        }
        if cfg.resources_network {
            items.push(Item { icon: '\u{E896}', value: speed(u.down_bps), frac: None, widest: "999 KB/s" });
            items.push(Item { icon: '\u{E898}', value: speed(u.up_bps), frac: None, widest: "999 KB/s" });
        }
        // The processor first; and if everything is switched off, at least the processor.
        if cfg.resources_cpu || items.is_empty() {
            items.insert(0, cpu);
        }
        self.items = items;
        true
    }

    fn key(&self, _ctx: &Ctx) -> String {
        // The board's charts move on with every reading.
        let moves = if _ctx.cfg.dock_look() == Some(crate::config::WidgetStyle::Board) || self.shown.network && _ctx.cfg.dock_look().is_some() { READINGS.load(Ordering::Relaxed) } else { 0 };
        format!("{moves}|{}#{}", self.first, self.items.iter().map(|i| format!("{}{}{:.2}", i.icon, i.value, i.frac.unwrap_or(-1.0))).collect::<Vec<_>>().join("|"))
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        let s = ctx.s;
        self.together = !ctx.cfg.layout.dock_edge.side() && ctx.cfg.dock_look().is_some();
        let (pad, gap, icon_w, size) = (14.0 * s, 16.0 * s, 18.0 * s, 13.0 * s);
        if ctx.cfg.layout.dock_edge.side() {
            self.flow.reset();
            self.scrolls = self.items.len() > 1 + super::paint::rail_extra(ctx);
            self.first %= self.items.len().max(1);
            if let Some(it) = self.items.get(self.first) {
                let colour = if ctx.light { (0.08, 0.31, 0.70) } else { (0.55, 0.84, 1.) };
                let detail = it.frac.map_or(super::paint::Detail::Plain, |f| super::paint::Detail::Meter(f, colour));
                let label = |item: &Item| match item.icon {
                    '\u{E950}' => "CPU", '\u{E964}' => "RAM", '\u{E7F4}' => "GPU",
                    '\u{E896}' => crate::lang::t("Down"), _ => crate::lang::t("Up"),
                };
                let available = it.frac.map(|v| format!("{:.0}%", 100. * (1. - v))).unwrap_or_default();
                let mut rows = Vec::new();
                for offset in 1..self.items.len().min(3) {
                    let other = &self.items[(self.first + offset) % self.items.len()];
                    rows.push((label(other), other.value.as_str()));
                }
                if rows.is_empty() { rows.push(("Counter", label(it))); }
                if rows.len() < 2 && it.frac.is_some() { rows.push((crate::lang::t("Free"), available.as_str())); }
                return super::paint::rail_details(ctx, surface, &it.icon.to_string(), Face::Icon, &it.value, self.first, detail, &rows);
            }
            return super::paint::rail_tile(ctx, surface, crate::lang::t("System"), Face::Text, "—", 0);
        }
        if let Some(look) = ctx.cfg.dock_look() {
            use crate::cards::win::chips;
            let chips = self.chips();
            let turn = chips::Turn { first: &mut self.first, drawn_first: &mut self.drawn_first, flow: &mut self.flow };
            let shown = chips::draw(ctx, surface, look, &chips, turn)?;
            self.scrolls = !shown.all;
            return Ok(shown.drawn);
        }
        let item_w: Vec<f32> = self.items.iter().map(|i| icon_w + 6.0 * s + measure(ctx, i.widest, Face::Bold, size).ceil()).collect();
        let full = 2.0 * pad + item_w.iter().sum::<f32>() + gap * (item_w.len().saturating_sub(1)) as f32;
        let min = (2.0 * pad + item_w[0]).ceil();
        let max = (full).ceil().min(520.0 * s).max(min);
        let keep = super::pages::room_for(&item_w, ctx.preferred_form.unwrap_or(0) as usize, pad, gap);
        let w = ctx.width.unwrap_or(full).max(keep).clamp(min, max).round();
        // As many as fit, in order (from wherever the mouse wheel moved them on to).
        let n = item_w.len();
        let all = super::pages::shown(&item_w, 0, w - 2.0 * pad, gap).len() == n;
        let on_show = super::pages::shown(&item_w, self.first, w - 2.0 * pad, gap);
        let shown = on_show.len();
        let used = 2.0 * pad + on_show.iter().map(|&k| item_w[k]).sum::<f32>() + gap * shown.saturating_sub(1) as f32;
        self.scrolls = !all;
        // What's shown sits in the middle of the glass; made wider or narrower, each glides to its
        // place (scrolled on to others, they slide in whole instead).
        let x0 = ((w - used) / 2.0 + pad).round();
        if self.first != self.drawn_first {
            self.flow.jump();
            self.drawn_first = self.first;
        }
        let mut target = Vec::new();
        let mut tx = x0;
        for &k in &on_show {
            target.push((k as u32, tx - w / 2.0, 0.0));
            tx += item_w[k] + gap;
        }
        let parts = self.flow.at(&target, std::time::Instant::now(), ctx.animate(), s);
        let items = &self.items;
        paint(ctx, surface, w, |p| {
            let mid = (p.h / 2.0).round();
            for part in &parts {
                let k = part.id as usize;
                let (Some(it), Some(&iw)) = (items.get(k), item_w.get(k)) else { continue };
                let (x, a) = (part.x + w / 2.0, part.a);
                let tmid = if it.frac.is_some() { mid - 3.0 * s } else { mid };
                p.text(&it.icon.to_string(), x, tmid, x + icon_w, Face::Icon, 15.0 * s, p.ink(), 0.85 * a)?;
                let tx = x + icon_w + 6.0 * s;
                let tw = iw - icon_w - 6.0 * s;
                let face = if it.frac.is_some() { Face::Bold } else { Face::Text };
                p.text(&it.value, tx, tmid, tx + tw + 2.0 * s, face, size, p.ink(), 0.96 * a)?;
                if let Some(f) = it.frac {
                    // Busy: the bar turns amber, then red.
                    let colour = if f > 0.9 { (1.0, 0.35, 0.3) } else if f > 0.75 { (1.0, 0.7, 0.2) } else { p.ink() };
                    p.bar_faded(x, mid + 9.0 * s, iw, f, colour, a)?;
                }
            }
            Ok(())
        })?;
        Ok(Drawn { w, zones: vec![[0.0, w]], min, max, form: shown as u8, page: if all { 0 } else { self.first as u32 }, eases: true, ..Default::default() })
    }

    fn moving(&self) -> bool {
        self.flow.moving(std::time::Instant::now())
    }

    fn first_item(&self) -> Option<usize> {
        Some(self.first)
    }

    fn scroll(&mut self, steps: i32) -> bool {
        if !self.scrolls {
            return false;
        }
        // (Side docks and liquid glass show the upload speed as one of its own.)
        self.first = super::pages::scrolled(self.first, if self.together { self.chips().len() } else { self.items.len() }, steps);
        true
    }

    fn brief(&self) -> super::Brief {
        use crate::symbols::Symbol;
        let one = |symbol: Symbol, value: Option<f32>| super::Brief { symbol: Some(symbol), text: value.map_or("\u{2013}".into(), |v| format!("{v:.0}%")), room: "88%", ..Default::default() };
        let (u, s) = (self.usage.as_ref(), self.shown);
        let mut all = Vec::new();
        if s.cpu || !(s.memory || s.gpu || s.network) {
            all.push(one(Symbol::Processor, u.map(|u| u.cpu)));
        }
        if s.memory {
            all.push(one(Symbol::Memory, u.map(|u| u.mem)));
        }
        if s.gpu {
            all.push(one(Symbol::Graphics, u.and_then(|u| u.gpu)));
        }
        if s.network {
            all.push(super::Brief { symbol: Some(Symbol::Download), text: u.map_or("\u{2013}".into(), |u| speed(u.down_bps)), room: "999 KB/s", ..Default::default() });
        }
        let mut first = all.remove(0);
        first.more = all;
        first
    }

    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>) {
        use crate::menu::Entry;
        let mut e = Vec::new();
        if let Some(u) = &self.usage {
            use crate::symbols::Symbol;
            let past: Vec<[f32; 4]> = HISTORY.lock().map(|h| h.iter().copied().collect()).unwrap_or_default();
            let mut add = |i: usize, symbol: Symbol, title: &str, detail: String, percent: f32| {
                let color = [(0.20, 0.52, 0.98), (0.16, 0.70, 0.36), (0.66, 0.36, 0.92)][i];
                let points: Vec<f32> = past.iter().map(|p| p[i]).collect();
                // (Memory hardly moves, and how full it is says more.)
                let top = if i == 1 { 1.0 } else { crate::cards::top_of(&points) };
                e.push(Entry::Card { id: None, card: crate::cards::Card::Graph { symbol, title: title.into(), value: format!("{percent:.0}%"), room: "100%", detail, points, top, shown: top, color } });
            };
            if self.shown.cpu {
                add(0, Symbol::Processor, crate::lang::t("Processor"), String::new(), u.cpu);
            }
            if self.shown.memory {
                add(1, Symbol::Memory, crate::lang::t("Memory"), crate::lang::tf("{} of {} GB", &[&(format!("{:.1}", u.mem_used_gb)), &(format!("{:.0}", u.mem_total_gb))]), u.mem);
            }
            if self.shown.gpu && let Some(g) = u.gpu {
                add(2, Symbol::Graphics, crate::lang::t("Graphics"), String::new(), g);
            }
            if self.shown.network {
                // (Nothing read yet is drawn as nothing: the first number says little about before.)
                let points: Vec<f32> = (past.len()..60).map(|_| 0.0).chain(past.iter().map(|p| p[3])).collect();
                // (Never so tall that a trickle looks like a flood.)
                let top = (points.iter().copied().fold(0.0, f32::max) * 1.25).max(0.1);
                e.push(Entry::Card { id: None, card: crate::cards::Card::Graph {
                    symbol: Symbol::Download, title: crate::lang::t("Download").into(), value: speed(u.down_bps), room: crate::lang::t("999 KB/s"),
                    detail: crate::lang::tf("Upload {}", &[&(speed(u.up_bps))]), points, top, shown: top, color: (0.98, 0.55, 0.12),
                } });
            }
        }
        (e, Some(crate::lang::t("Open Task Manager")))
    }

    fn click(&mut self, _zone: usize) {
        crate::apps::launch(&crate::apps::system_program("taskmgr.exe"), "");
    }

    fn tip(&self, _zone: usize) -> String {
        let Some(u) = &self.usage else { return crate::lang::t("Resources").into() };
        tip_text(u, self.shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sampler_counts_only_requested_counters_across_displays() {
        let mut demand = Demand::default();
        let off = Shown::default();
        let both = Shown { gpu: true, network: true, ..off };
        let net = Shown { network: true, ..off };
        demand.change(off, both);
        demand.change(off, net);
        demand.change(both, both);
        assert_eq!((demand.gpu, demand.network), (1, 2));
        demand.change(both, off);
        assert_eq!((demand.gpu, demand.network), (0, 1));
        demand.change(net, off);
        assert_eq!((demand.gpu, demand.network), (0, 0));
    }

    #[test]
    fn tip_lists_only_what_is_switched_on() {
        let u = Usage { cpu: 12.0, mem: 40.0, mem_used_gb: 12.8, mem_total_gb: 32.0, gpu: Some(5.0), down_bps: 0.0, up_bps: 0.0 };
        let t = tip_text(&u, Shown { cpu: true, memory: true, gpu: false, network: false });
        assert!(t.contains("CPU 12%") && t.contains("Memory 40%"), "{t}");
        assert!(!t.contains("GPU") && !t.contains('\u{2193}'), "{t}");
        let t = tip_text(&u, Shown { cpu: false, memory: false, gpu: true, network: true });
        assert!(!t.contains("CPU") && t.contains("GPU 5%") && t.contains('\u{2193}'), "{t}");
    }

    #[test]
    fn cpu_percent_half_busy() {
        assert_eq!(cpu_percent((0, 0, 0), (50, 100, 0)), 50.0);
    }

    #[test]
    fn cpu_percent_no_time_is_zero() {
        assert_eq!(cpu_percent((10, 20, 30), (10, 20, 30)), 0.0);
    }

    #[test]
    fn speeds_read_short() {
        assert_eq!(speed(0.0), "0 KB/s");
        assert_eq!(speed(1_500.0), "1.5 KB/s");
        assert_eq!(speed(2_400_000.0), "2.4 MB/s");
    }
}
