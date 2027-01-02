//! The dock itself: items, layout, magnification, labels, clicks and menus.

use crate::apps::{self, APPS_FOLDER, Target, WinInfo, WindowScanner};
use crate::config::{self, Config, PinnedApp, parse_color};
use crate::filedrop::{Allowed, DropAction, Dropped, Slot};
use crate::gfx::{Gfx, IconShape, IconStyle, color, ms, v2, v3};
use crate::preview::{Preview, PreviewClick};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Foundation::Numerics::Vector3;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const TIMER_REFRESH: usize = 1;
pub const TIMER_REGION: usize = 2;
const REGION_AFTER_SWAP_MS: u32 = 150;
/// How often the dock looks for the mouse at the screen edge while it slides away.
const SLIDE_WATCH_MS: u32 = 15;
pub const TIMER_CONFIG: usize = 3;
pub const TIMER_REBUILD: usize = 4;
pub const TIMER_AUTOHIDE: usize = 5;
/// Controller timer: windows moved or resized; docks re-check whether one is in their way.
pub const TIMER_SMART: usize = 6;
/// Controller timer: hide the Windows taskbar again after Windows showed it.
pub const TIMER_TASKBAR: usize = 7;
/// Dock timer: the mouse has rested on an open app long enough to show its window previews.
pub const TIMER_PREVIEW: usize = 8;
/// Dock timer: the mouse left the dock and the previews; close them unless it came back.
pub const TIMER_PREVIEW_HIDE: usize = 9;
/// Controller timer: take a snapshot of the window in front (for minimized-window previews).
pub const TIMER_SNAP: usize = 10;
/// Dock timer: check the clock, network, sound and battery (once a second).
pub const TIMER_STATUS: usize = 11;
/// Controller timer: OLED care (drift and dim), checked twice a second.
pub const TIMER_OLED: usize = 12;
/// The docks were busy (a menu open) when asked to match the displays: try again shortly.
pub const TIMER_SYNC: usize = 13;
/// Dock timer: the dock's return has waited long enough for the glass's first new picture.
pub const TIMER_REVEAL: usize = 14;
/// Dock timer: the slide away has finished (the glass can stop copying the screen).
pub const TIMER_STOW: usize = 15;
/// Dock timer: the mouse has rested on the clock or a tray icon long enough for its label.
pub const TIMER_TIP: usize = 16;
/// Dock timer: "the mouse left" came while the dock was busy (a slow app starting, a menu): check
/// again rather than lose it (the dock would stay as if the mouse were on it).
pub const TIMER_LEAVE: usize = 17;
/// Dock timer: a widget's list is open (several downloads): show it as it is now (once a second).
pub const TIMER_LIST: usize = 18;
/// Dock timer: look whether the Recycle Bin has gone from empty to full or back.
pub const TIMER_BIN: usize = 19;
/// Sent to a dock: files were recycled or the Recycle Bin was emptied (look at it again).
pub const WM_APP_BIN: u32 = WM_APP + 80;
/// Sent to a dock: a drag left it while it was busy (close the gap now).
pub const WM_APP_DROP_LEAVE: u32 = WM_APP + 81;
/// Sent to a dock: a window is on its way into one of its icons, or out of it (see `come_for`).
pub const WM_APP_COME: u32 = WM_APP + 82;
/// Dock timer: send again a widget frame that came while the dock was busy.
pub const TIMER_FRAME_RETRY: usize = 20;
/// Dock timer: try again to close the gap of a drag that left while the dock was busy.
pub const TIMER_DROP_LEAVE: usize = 21;
/// Dock timer: return bounced icons to the dock after their animation settles.
pub const TIMER_BOUNCE: usize = 22;
pub const TIMER_VISIBILITY: usize = 23;
pub const TIMER_DESKTOP_ICONS: usize = 24;
/// The last background has faded out.
pub const TIMER_FADED: usize = 25;
/// The longest the old dock stays up while a new one is waited for.
const SWAP_WAIT: std::time::Duration = std::time::Duration::from_millis(900);
/// What keeps gently moving is drawn again, or looked for again (see `Dock::on_lively`).
pub const TIMER_LIVELY: usize = 26;
/// Dock timer: the icons that left have shrunk or puffed away.
pub const TIMER_GONE: usize = 27;
/// Dock timer: the mouse has waited at the screen edge long enough for the hidden dock.
pub const TIMER_DWELL: usize = 28;
/// Dock timer: a picture that was being waited for is looked at again.
pub const TIMER_ART: usize = 29;
/// How long it waits there, and how long the dock takes to slide, with liquid glass (ms).
const DWELL_MS: u32 = 280;
const SOFT_SLIDE_MS: u32 = 300;
/// The same, coming out for a window: it has to be there before the window is.
const COME_MS: u32 = 200;
/// How long the dock stays out once a window it came out for is in its icon.
const STAY_MS: u32 = 450;
/// How often (ms): about thirty pictures a second.
const LIVELY_MS: u32 = 33;
const AWAY_MS: u32 = 500;
/// The least time between two pictures of bubbles: at most 60 a second, evenly spaced on any
/// screen (every 4th frame at 240 Hz, every 3rd, so 48, at 144).
pub(crate) const LIVELY_GAP: std::time::Duration = std::time::Duration::from_micros(14_500);
/// The Recycle Bin's picture, as an icon "path": BIN_ICON + "full" or "empty".
pub(crate) const BIN_ICON: &str = "::bin-";

fn bin_icon_key(full: bool) -> String {
    format!("{BIN_ICON}{}", if full { "full" } else { "empty" })
}

/// Steady blur's strength and colour boost, matched to Windows' own blur.
const STEADY_BLUR: f32 = 20.0;
const STEADY_VIVID: f32 = 1.25;
/// Acrylic's blur, stronger than glass.
const ACRYLIC_BLUR: f32 = 30.0;
/// The longest a return waits for the glass's first new picture.
const REVEAL_WAIT_MS: u32 = 80;

/// Sent to the controller window: re-check which displays should have a dock.
pub const WM_APP_SYNC_DOCKS: u32 = WM_APP + 2;
/// Sent to the controller window: tray icons changed.
pub const WM_APP_TRAY: u32 = WM_APP + 3;
/// A widget's parts are moving: drawn again each frame the screen shows until they settle.
pub const WM_APP_WIDGET_FRAME: u32 = WM_APP + 70;
/// The hidden controller window (see main.rs).
pub static CONTROLLER_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

thread_local! {
    /// Where each open window's app icon sits on screen, per dock: kept ready so Windows can be
    /// told at any moment (even mid-click, while a dock is busy) where a window minimizes to.
    static ICON_SPOTS: std::cell::RefCell<HashMap<isize, Vec<(isize, RECT)>>> = std::cell::RefCell::new(HashMap::new());
    /// The same icons as they're drawn, by dock (see `live_icon`).
    static LIVE_ICONS: std::cell::RefCell<HashMap<isize, LiveIcons>> = std::cell::RefCell::new(HashMap::new());
}

struct PendingLaunch {
    target: Target,
    monitor: HMONITOR,
    started: std::time::Instant,
}

thread_local! {
    static LAUNCHES: std::cell::RefCell<Vec<PendingLaunch>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn expect_launch(path: &str, monitor: HMONITOR) {
    if unsafe { GetSystemMetrics(SM_CMONITORS) } < 2 { return; }
    let target = apps::resolve_target(path);
    LAUNCHES.with(|queue| {
        let mut queue = queue.borrow_mut();
        queue.retain(|p| p.started.elapsed().as_secs() < 8);
        queue.push(PendingLaunch { target, monitor, started: std::time::Instant::now() });
    });
}

// Explorer can start a different process or activate a single-instance app.
// Consume the request before moving the window, which can trigger more events.
pub(crate) fn route_launch(hwnd: HWND) {
    if !LAUNCHES.with(|queue| {
        let mut queue = queue.borrow_mut();
        queue.retain(|p| p.started.elapsed().as_secs() < 8);
        !queue.is_empty()
    }) { return; }
    if unsafe { IsIconic(hwnd) }.as_bool() || apps::is_explorer_transfer(hwnd) { return; }
    let Some(w) = WindowScanner::default().inspect(hwnd) else { return };
    let monitor = LAUNCHES.with(|queue| {
        let mut queue = queue.borrow_mut();
        let index = matching_pin(queue.iter().map(|p| &p.target), &w)?;
        Some(queue.remove(index).monitor)
    });
    if let Some(monitor) = monitor {
        move_to_display(hwnd, monitor);
    }
}

fn move_to_display(hwnd: HWND, dest: HMONITOR) {
    unsafe {
        let source = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if source == dest || apps::is_admin_window(hwnd) { return; }
        let mut from = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut to = from;
        if !GetMonitorInfoW(source, &mut from).as_bool() || !GetMonitorInfoW(dest, &mut to).as_bool() { return; }
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(hwnd, &mut wp).is_err() { return; }
        // WINDOWPLACEMENT uses workspace coordinates. Move the normal rectangle
        // before restore so Windows never shows it on the previous screen.
        let r = wp.rcNormalPosition;
        let width = (to.rcWork.right - to.rcWork.left).max(1);
        let height = (to.rcWork.bottom - to.rcWork.top).max(1);
        let w = (r.right - r.left).clamp(1, width);
        let h = (r.bottom - r.top).clamp(1, height);
        let left = to.rcMonitor.left + (r.left - from.rcMonitor.left).clamp(0, width - w);
        let top = to.rcMonitor.top + (r.top - from.rcMonitor.top).clamp(0, height - h);
        wp.rcNormalPosition = RECT { left, top, right: left + w, bottom: top + h };
        wp.ptMaxPosition = POINT { x: -1, y: -1 };
        if IsIconic(hwnd).as_bool() {
            wp.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
        }
        if IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            // A maximized window keeps its own position independently of rcNormalPosition.
            let mut bounds = RECT::default();
            if GetWindowRect(hwnd, &mut bounds).is_err() { return; }
            let dx = (from.rcWork.left - bounds.left).max(0);
            let dy = (from.rcWork.top - bounds.top).max(0);
            let _ = SetWindowPos(hwnd, None, to.rcWork.left - dx, to.rcWork.top - dy,
                width + dx + (bounds.right - from.rcWork.right).max(0),
                height + dy + (bounds.bottom - from.rcWork.bottom).max(0),
                SWP_NOACTIVATE | SWP_NOZORDER);
        }
        let _ = SetWindowPlacement(hwnd, &wp);
    }
}

struct LiveIcons {
    root: ContainerVisual,
    scale: f32,
    half: f32,
    slots: Vec<(isize, ContainerVisual)>,
}

/// How far a window's icon is from where the genie aims, at any moment: it moves with the icons
/// next to it as they grow and shrink, and with the whole dock (OLED care). Along the dock, in
/// screen pixels, that's `scale` * (slot.Offset.X + root.Offset.X + `from`).
pub(crate) struct LiveIcon {
    pub(crate) root: ContainerVisual,
    pub(crate) slot: ContainerVisual,
    pub(crate) scale: f32,
    pub(crate) from: f32,
}

/// The icon of `hwnd` as it's drawn, for a genie that aims at the middle of `icon`.
pub(crate) fn live_icon(hwnd: HWND, icon: RECT, side: bool) -> Option<LiveIcon> {
    let middle = POINT { x: (icon.left + icon.right) / 2, y: (icon.top + icon.bottom) / 2 };
    LIVE_ICONS.with(|l| {
        l.borrow().iter().find_map(|(&dock, icons)| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(HWND(dock as *mut _), &mut r).ok()? };
            if !unsafe { PtInRect(&r, middle) }.as_bool() { return None; }
            let (_, slot) = icons.slots.iter().find(|(window, _)| *window == hwnd.0 as isize)?;
            let aim = if side { icon.top + icon.bottom - 2 * r.top } else { icon.left + icon.right - 2 * r.left } as f32 / 2.0;
            Some(LiveIcon { root: icons.root.clone(), slot: slot.clone(), scale: icons.scale, from: icons.half - aim / icons.scale })
        })
    })
}

/// The dock icon a window minimizes into, if any dock shows its app.
pub fn icon_spot(hwnd: HWND) -> Option<RECT> {
    restore_spot(hwnd).map(|(icon, _)| icon)
}

/// The effect of `hwnd` going into its icon or coming out of it starts, and takes `lasts`: its dock
/// has to be there. (As a message: the dock may be what started it.)
pub(crate) fn come_for(hwnd: HWND, lasts: u32) {
    if let Some((_, dock)) = restore_spot(hwnd) {
        unsafe { let _ = PostMessageW(dock, WM_APP_COME, WPARAM(lasts as usize), LPARAM(0)); }
    }
}

fn single_dock() -> bool {
    ICON_SPOTS.with(|spots| spots.borrow().len() == 1)
}

pub(crate) fn restore_spot(hwnd: HWND) -> Option<(RECT, HWND)> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    ICON_SPOTS.with(|spots| {
        let docks = spots.borrow();
        docks.iter().find_map(|(&dock, spots)| {
            let &(_, rect) = spots.iter().find(|(window, _)| *window == hwnd.0 as isize)?;
            (docks.len() == 1 || unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) } == monitor)
                .then_some((rect, HWND(dock as *mut _)))
        })
    })
}

/// A minimize builds its folds after the click, when the dock is free again.
pub(crate) fn hovered_icon(hwnd: HWND, spot: RECT) -> Option<RECT> {
    crate::DOCKS.with(|d| {
        let docks = d.try_borrow().ok()?;
        let dock = docks.iter().find(|d| d.pointer.hovering && d.icon_rect_for(hwnd) == Some(spot))?;
        dock.icon_rect(hwnd, &dock.layout)
    })
}

/// Every dock window (one per display it's on).
pub fn dock_windows() -> Vec<HWND> {
    ICON_SPOTS.with(|s| s.borrow().keys().map(|h| HWND(*h as *mut _)).collect())
}

/// A dock went away: forget its icon spots.
pub fn forget_icon_spots(dock: HWND) {
    ICON_SPOTS.with(|s| s.borrow_mut().remove(&(dock.0 as isize)));
    LIVE_ICONS.with(|l| l.borrow_mut().remove(&(dock.0 as isize)));
    pour::forget(dock);
}

pub struct Display {
    pub hmon: HMONITOR,
    pub rect: RECT,
    pub primary: bool,
}

/// All connected displays, numbered left to right (then top to bottom).
pub fn list_displays() -> Vec<Display> {
    unsafe extern "system" fn cb(hmon: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        let list = unsafe { &mut *(lp.0 as *mut Vec<Display>) };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
            list.push(Display { hmon, rect: mi.rcMonitor, primary: mi.dwFlags & MONITORINFOF_PRIMARY != 0 });
        }
        TRUE
    }
    let mut list: Vec<Display> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(cb), LPARAM(&mut list as *mut _ as isize));
    }
    list.sort_by_key(|d| (d.rect.left, d.rect.top));
    list
}

/// Which displays should have a dock, per the "display" setting.
pub fn wanted_displays(cfg: &Config, displays: &[Display]) -> Vec<HMONITOR> {
    let primary = displays.iter().find(|d| d.primary).or(displays.first()).map(|d| d.hmon);
    let setting = cfg.layout.display.trim().to_lowercase();
    match setting.as_str() {
        "all" => displays.iter().map(|d| d.hmon).collect(),
        n => match n.parse::<usize>() {
            Ok(i) if i >= 1 && i <= displays.len() => vec![displays[i - 1].hmon],
            _ => primary.into_iter().collect(),
        },
    }
}


pub struct Item {
    key: String,
    name: String,
    launch: String,
    args: String,
    pin_index: Option<usize>,
    /// The Recycle Bin (at the dock's end), not an app.
    bin: bool,
    windows: Vec<HWND>,
    slot: ContainerVisual,
    sprite: SpriteVisual,
    sprite_rest: Vector3,
    artwork: Option<CompositionDrawingSurface>,
    bounce_until: Option<std::time::Instant>,
    /// Hopping while its app starts: how many windows it had then.
    hops: Option<usize>,
    bounce_window: Option<BounceWindow>,
    /// The running-app mark: a group of up to three dots or bars (`marks`), one per window.
    dot: ContainerVisual,
    marks: Vec<SpriteVisual>,
    /// How many windows the marks show now.
    mark_count: usize,
    normal_mark: CompositionColorBrush,
    alert: crate::notes::Alert,
    looping: bool,
    fresh: bool,
    /// Live values the compositor reads every frame (see `bind_item`):
    /// R = resting centre x, C = magnified centre x, S = magnified scale,
    /// Y = top of the icon, Lift = extra scale while dragged, A = appear (0..1).
    props: CompositionPropertySet,
    r: f32,
    y: f32,
    lift: f32,
    appear: f32,
}

#[derive(Default, Clone)]
struct Layout {
    centers: Vec<f32>,
    scales: Vec<f32>,
    sep_x: Option<f32>,
    /// The line before the Recycle Bin.
    bin_sep_x: Option<f32>,
    /// Left edge of the status area (its own glass island, right of the apps).
    status_left: f32,
    left: f32,
    /// Right edge of the apps' plate.
    right: f32,
    /// Right edge of everything, the status island included.
    outer_right: f32,
    /// Each widget's left edge, in the order of `Dock::widgets` (NaN: no room for it).
    widget_left: Vec<f32>,
    /// Left edge of everything (the apps' plate's left edge when there are no widgets left of it).
    outer_left: f32,
}

impl Layout {
    /// Everything is where it is in `other`. (A widget that's left out of both counts as the same,
    /// which NaN by itself never does.)
    fn same(&self, other: &Layout) -> bool {
        let Layout { centers, scales, sep_x, bin_sep_x, status_left, left, right, outer_right, widget_left, outer_left } = self;
        *centers == other.centers
            && *scales == other.scales
            && *sep_x == other.sep_x
            && *bin_sep_x == other.bin_sep_x
            && (*status_left, *left, *right) == (other.status_left, other.left, other.right)
            && (*outer_left, *outer_right) == (other.outer_left, other.outer_right)
            && widget_left.len() == other.widget_left.len()
            && widget_left.iter().zip(&other.widget_left).all(|(a, b)| a == b || a.is_nan() && b.is_nan())
    }

    fn plate_edges(&self, joined: bool) -> (f32, f32) {
        if joined { (self.outer_left, self.outer_right) } else { (self.left, self.right) }
    }
}

/// How every part's glass looks, as the settings have it (see `material`).
fn glass_looks(cfg: &Config) -> [crate::lens::Look; crate::material::PARTS] {
    let glass = cfg.glass();
    crate::material::Part::ALL.map(|part| {
        if glass.liquid {
            let m = crate::material::of(part, cfg);
            crate::lens::Look { blur: m.blur, vivid: m.vivid, bend: m.bend, dim: m.dim, mist: m.mist, milk: m.milk, light: glass.light, panels_light: !crate::settings::panel_dark() }
        } else {
            // The other glass that draws its own blur: flat, with no shade of its own.
            let blur = if glass.grain { ACRYLIC_BLUR } else { STEADY_BLUR };
            crate::lens::Look { blur, vivid: STEADY_VIVID, bend: 0.0, dim: 0.0, mist: 0.0, milk: 0.0, light: false, panels_light: false }
        }
    })
}

/// Tells the copy of the screen, and the desktop cards' own glass, how the glass is to look.
fn dress(liquid: &mut crate::liquid::Liquid, cfg: &Config) {
    let looks = glass_looks(cfg);
    liquid.set_look(looks);
    crate::lens::set_look(looks);
}

/// Sizes in physical pixels for the current display scaling.
#[derive(Clone, Copy)]
struct Metrics {
    s: f32,
    base: f32,
    gap: f32,
    pad: f32,
    plate_h: f32,
    mag: f32,
    win_h: f32,
}

#[derive(Clone, Copy)]
struct LiveLayout {
    original: Metrics,
    widget_scale: f32,
    depth: i32,
    radius: f32,
}

/// A lit edge of a piece of the dock's glass (see `Dock::relight`). (Windows gives no weak hold
/// on a visual: they're let go when their piece leaves the dock, or the dock is built again.)
struct Shine {
    on: ContainerVisual,
    plate: ContainerVisual,
    r: f32,
    s: f32,
    follow: bool,
}

/// The body of a piece of the dock's glass, to bend again when the slider moves (see
/// `Dock::rebend`). Let go like [`Shine`].
struct Bent {
    plate: ContainerVisual,
    body: SpriteVisual,
    edge: std::cell::RefCell<Option<std::rc::Rc<crate::bevel::Edge>>>,
    mask: CompositionBrush,
    r: f32,
    s: f32,
}

struct Leaving {
    ghost: ContainerVisual,
    /// The window's height it was laid out in, and when it was set aside.
    h: f32,
    since: std::time::Instant,
    _copy: Option<crate::liquid::Liquid>,
    /// Where the middle of the apps was.
    middle: f32,
    /// The two cross-fade (another background); if not, the new one just takes its place.
    fades: bool,
}

#[derive(Default)]
struct DockVisuals {
    live: Option<LiveLayout>,
    tint: Option<CompositionColorBrush>,
    clips: std::cell::RefCell<Vec<windows::core::Weak<RectangleClip>>>,
    /// The lit edges of the dock's glass, to light again when their sliders move: the layer
    /// they're on, its piece of glass, the corners, the scale, and whether the pointer's light
    /// gathers on it.
    shines: std::cell::RefCell<Vec<Shine>>,
    bent: std::cell::RefCell<Vec<Bent>>,
    /// How high the dock window was when the scene on screen was built.
    built_h: f32,
    mask: Option<CompositionNineGridBrush>,
    assembling: bool,
    /// Being built under the one on screen: nothing in it comes in, it's simply there.
    covered: bool,
    /// The screen edge the scene was built for.
    built_edge: Option<config::Edge>,
    /// While the row moves, pointer changes retarget the glide instead of cutting it short.
    row_until: Option<std::time::Instant>,
    /// Where the pointer was (along the dock) when the row was last laid out under it.
    laid_for: Option<f32>,
    #[cfg(test)]
    region_updates: std::cell::Cell<usize>,
    /// The ends of the dock as last asked, and what's still held of where they were (left,
    /// right, until when): see `region_span`.
    region_last: std::cell::Cell<Option<(f32, f32)>>,
    region_held: std::cell::Cell<Option<(f32, f32, std::time::Instant)>>,
    /// All of the dock (its plate and what's on it).
    whole: Option<ContainerVisual>,
    scene: Option<ContainerVisual>,
    app_layer: Option<ContainerVisual>,
    anims: Option<ImplicitAnimationCollection>,
    /// Shared live values: H = hover amount (0 rest .. 1 magnified), L/R = resting plate
    /// edges, ML/MR = magnified plate edges, SR/SC = divider x at rest / magnified.
    g: Option<CompositionPropertySet>,
    /// Liquid glass's live copy of the screen behind the dock (only while that theme is on).
    liquid: Option<crate::liquid::Liquid>,
    /// Which background was last built, and what's left of the one before while it fades out (with
    /// the copy of the screen it shows).
    kind: String,
    leaving: Option<Leaving>,
    /// Mica's blurred wallpaper, sized and placed like the display behind the dock window.
    mica: Option<ContainerVisual>,
    /// Acrylic's fine grain, as big as the dock window.
    grain: Option<CompositionSurfaceBrush>,
    h: f32,
    pl: f32,
    pr: f32,
    sr: f32,
    sep_visible: bool,
    plate: Option<ContainerVisual>,
    separator: Option<SpriteVisual>,
    /// The line before the Recycle Bin, where its glide has got to, and whether it shows.
    bin_separator: Option<SpriteVisual>,
    sr2: f32,
    sep2_visible: bool,
}

#[derive(Default)]
struct DockTooltip {
    /// Fade-only animations for the label (it jumps straight to the icon under the mouse).
    label_anims: Option<ImplicitAnimationCollection>,
    label: Option<SpriteVisual>,
    label_surface: Option<CompositionDrawingSurface>,
    label_for: Option<String>,
    /// The status-area label the mouse is resting on, and since when (it shows after a wait).
    tip_wait: Option<(String, std::time::Instant)>,
}

#[derive(Default)]
struct IconCache {
    /// Each picture asked for: the answer, whether it's still wanted, and since when.
    sources: HashMap<(String, bool), (crate::artwork::Ticket, bool, std::time::Instant)>,
    // Keep the tickets, so the artwork worker still checks for replacements.
    recent: Vec<(String, Vec<String>)>,
    waiting: HashMap<String, std::time::Instant>,
    /// Pictures an app's place didn't wait any longer for: a blank square stands in until they come.
    late: std::collections::HashSet<String>,
    art_due: Option<std::time::Instant>,
    surfaces: HashMap<String, CompositionDrawingSurface>,
    px: f32,
    /// Icon shape + tile colour the cache was drawn with.
    style: String,
}

const KEPT_APPS: usize = 16;
const SLOT_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

// A failed shell lookup can still have an executable on the way, or vice versa.
fn awaiting_icon(sources: impl IntoIterator<Item = (u64, bool)>) -> bool {
    let mut pending = false;
    for (revision, ready) in sources {
        if ready { return false; }
        pending |= revision == 0;
    }
    pending
}

impl IconCache {
    fn keep_recent(&mut self, mut recent: Vec<(String, Vec<String>)>) {
        // The previous row comes before older closures. A reopened app leaves the spare list.
        let live = recent.len();
        for (key, paths) in self.recent.drain(..) {
            if recent.len() == live + KEPT_APPS { break; }
            if !recent[..live].iter().any(|(k, _)| *k == key) {
                recent.push((key, paths));
            }
        }
        self.sources.retain(|(path, running), (_, wanted, _)| *wanted
            || *running && recent[live..].iter().any(|(_, paths)| paths.contains(path)));
        self.recent = recent;
    }

    fn wait_for_slot(&mut self, key: &str, pending: bool, now: std::time::Instant) -> bool {
        if pending && now < *self.waiting.entry(key.to_owned()).or_insert(now + SLOT_WAIT) {
            return true;
        }
        self.waiting.remove(key);
        false
    }

    fn source(&mut self, path: &str, running: bool) -> (u64, Option<std::sync::Arc<apps::IconPixels>>) {
        use std::collections::hash_map::Entry;
        let (ticket, live, _) = match self.sources.entry((path.to_owned(), running)) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(ticket) = crate::artwork::request(path, running) else { return (0, None) };
                entry.insert((ticket, true, std::time::Instant::now()))
            }
        };
        *live = true;
        ticket.read()
    }

    // SetTimer replaces the previous alarm. Never postpone another picture's deadline.
    fn check_by(&mut self, hwnd: HWND, due: std::time::Instant) {
        if self.art_due.is_some_and(|old| old <= due) { return; }
        let delay = due.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        unsafe { SetTimer(hwnd, TIMER_ART, delay + 1, None); }
        self.art_due = Some(due);
    }

    fn prepare(&mut self, px: f32, style: String) {
        if (px - self.px).abs() > 0.5 || style != self.style {
            self.surfaces.clear();
            self.px = px;
            self.style = style;
        }
    }

    fn insert(&mut self, key: String, surface: CompositionDrawingSurface) {
        // App and folder artwork share a single bounded cache.
        if self.surfaces.len() >= 96 {
            self.surfaces.clear();
        }
        self.surfaces.insert(key, surface);
    }
}

#[test]
fn either_running_picture_can_fill_the_slot() {
    let pending = (0, false);
    let failed = (1, false);
    let ready = (2, true);
    assert!(awaiting_icon([pending, failed]));
    assert!(awaiting_icon([failed, pending]));
    assert!(!awaiting_icon([pending, ready]));
    assert!(!awaiting_icon([ready, pending]));
    assert!(!awaiting_icon([failed, failed]));
    assert!(!awaiting_icon([]));
}

#[test]
fn new_apps_have_independent_deadlines() {
    let mut icons = IconCache::default();
    let start = std::time::Instant::now();
    let later = start + SLOT_WAIT / 2;
    assert!(icons.wait_for_slot("a", true, start));
    assert!(icons.wait_for_slot("a", true, later));
    assert!(icons.wait_for_slot("b", true, later));
    assert!(!icons.wait_for_slot("a", true, start + SLOT_WAIT));
    assert!(icons.wait_for_slot("b", true, start + SLOT_WAIT));
    assert!(!icons.wait_for_slot("b", false, start + SLOT_WAIT));
    assert!(icons.waiting.is_empty());
}

#[test]
fn only_recently_closed_apps_keep_their_tickets() {
    let mut icons = IconCache::default();
    let app = |n: usize| (format!("app{n}"), vec![format!("shell{n}"), format!("exe{n}")]);
    let now = std::time::Instant::now();
    for n in 0..=KEPT_APPS {
        let entry = app(n);
        for path in &entry.1 {
            icons.sources.insert((path.clone(), true), (Default::default(), true, now));
        }
        icons.keep_recent(vec![entry]);
        for (_, wanted, _) in icons.sources.values_mut() { *wanted = false; }
        icons.keep_recent(Vec::new());
    }
    assert_eq!(icons.sources.len(), 2 * KEPT_APPS);
    for n in 1..=KEPT_APPS {
        for path in app(n).1 { assert!(icons.sources.contains_key(&(path, true))); }
    }
    icons.sources.insert(("exe1".into(), false), (Default::default(), false, now));
    for path in app(1).1 { icons.sources.get_mut(&(path, true)).unwrap().1 = true; }
    icons.keep_recent(vec![app(1)]);
    assert!(!icons.sources.contains_key(&("exe1".into(), false)));
    assert_eq!(icons.recent.len(), KEPT_APPS);
    assert_eq!(icons.recent[0], app(1));
    assert_eq!(icons.recent[1], app(KEPT_APPS));
}

#[derive(Default)]
struct DockVisibility {
    hidden: bool,
    fullscreen_owner: HWND,
    /// Auto-hide: the dock has slid off-screen and only a thin strip at the edge listens for the mouse.
    tucked: bool,
    hide_owner: HWND,
    /// Out for a window going into its icon or coming out of it: it stays until then.
    out_until: Option<std::time::Instant>,
    /// Still sliding away, until then: the mouse goes through the dock (see `set_click_through`).
    sliding_until: Option<std::time::Instant>,
    /// Tucked and the slide away has finished: nobody sees the glass any more.
    stowed: bool,
    /// A return (sliding back up, or showing again after full screen) waiting for the glass's
    /// first new picture: see `finish_reveal`.
    reveal_slide: bool,
    reveal_show: bool,
    shrink_delay: u32,
}

// The first sixth of the rise is still below the screen.
fn reveal_delay(slide: u32, smart: bool, tucked: bool, shrinking: bool) -> u32 {
    if smart && tucked && shrinking { slide / 6 } else { 0 }
}

#[test]
fn only_a_smart_hide_close_waits_for_the_rise() {
    assert_eq!(reveal_delay(300, true, true, true), 50);
    assert_eq!(reveal_delay(0, true, true, true), 0);
    assert_eq!(reveal_delay(300, false, true, true), 0);
    assert_eq!(reveal_delay(300, true, false, true), 0);
    assert_eq!(reveal_delay(300, true, true, false), 0);
}

// Use the frontmost local app when another display has focus, even after an edge reveal.
fn smart_hide_target(fg: HWND, windows: &[HWND], local: impl Fn(HWND) -> bool) -> HWND {
    if local(fg) { return fg; }
    windows.iter().copied().find(|&h| local(h)).unwrap_or(fg)
}

#[test]
fn smart_hide_tracks_the_front_app_on_each_display() {
    let (a, b, behind) = (HWND(1 as _), HWND(2 as _), HWND(3 as _));
    let windows = [a, b, behind];
    assert_eq!(smart_hide_target(a, &windows, |h| h != a), b);
    assert_eq!(smart_hide_target(behind, &windows, |h| h != a), behind);
    assert_eq!(smart_hide_target(a, &windows, |h| h == behind), behind);
    assert_eq!(smart_hide_target(a, &windows, |_| false), a);
}

struct OledCare {
    /// OLED care: how far along its slow drift the dock is (one step every couple of minutes),
    /// when it last moved, and whether it's dimmed because you're away.
    step: usize,
    moved: std::time::Instant,
    dim: bool,
}

struct WidgetStrip {
    /// The widgets on the dock (now playing, weather…), in order: left side, then right.
    slots: Vec<crate::widgets::slot::WidgetSlot>,
    /// Numbers for new widget slots' live values.
    slot_seq: u32,
    /// While the dock is built again: its widgets, with what they've gathered.
    kept: Vec<Box<dyn crate::widgets::Widget>>,
    /// A widget held down, and what the mouse is doing with it.
    held: Option<Held>,
    /// The held widget that's out of the dock (it's a card under the mouse), and one that's
    /// only visiting from the desktop (with the card it stands in for).
    out: Option<u32>,
    visitor: Option<(u32, isize)>,
    /// Mouse wheel turned over a widget, short of a notch (touchpads send it in small bits).
    wheel_acc: i32,
    /// Frames in step with the screen while widgets' parts move (see `WM_APP_WIDGET_FRAME`).
    flow_frames: crate::frames::FrameClock,
    /// `TIMER_LIVELY` is running.
    lively_on: bool,
    /// When what keeps gently moving was last drawn.
    lively_at: std::time::Instant,
    /// A widget is held, or gliding back after being let go: the window spans the whole screen
    /// width until then, so it isn't cut off past the dock's ends.
    wide_until: Option<std::time::Instant>,
    /// Widgets on their way off the dock.
    gone: Vec<crate::widgets::slot::WidgetSlot>,
}

#[derive(Default)]
struct DockPointer {
    hovering: bool,
    mouse: (f32, f32),
    drag: Option<Drag>,
    folder_preview: Option<(usize, CompositionBrush)>,
    open_folder: Option<String>,
    /// The app the mouse is resting on, waiting for its previews to appear.
    preview_wait: Option<String>,
    /// The app just clicked: no previews for it until the mouse leaves it (they would pop up
    /// over the window that was just minimized or brought back).
    preview_quiet: Option<String>,
    /// Something being dragged in from Explorer, the desktop or Start.
    file_drop: Option<FileDrop>,
    /// The icon held down, and the shade on it.
    pressed: Option<(SpriteVisual, SpriteVisual)>,
    /// The icon drawn in while it's held down (the Windows looks).
    dip: Option<usize>,
    /// The mouse is at the edge under the hidden dock, not yet long enough.
    dwelling: bool,
    /// The app just dragged off the dock: it puffs away.
    poof: Option<String>,
}

struct AppWindows {
    names: HashMap<String, String>,
    scanner: WindowScanner,
    /// App windows from the last scan, for smart hide's "is a window in the way?" check.
    handles: Vec<HWND>,
}

#[derive(Default)]
struct SearchLayout {
    bar: Option<(i32,i32)>,
    whole: bool,
    /// The side pills were squashed into the dock for this search (not just faded).
    squash: bool,
    /// When the pills are in (or out again) and everything has settled.
    until: Option<std::time::Instant>,
    /// The search field's ends the pills last went to or came from.
    to: Option<(i32,i32)>,
    /// What the side pills follow, kept alive for as long as they do.
    tied: std::cell::RefCell<Option<squash::Tied>>,
}

pub struct Dock {
    pub reservation: crate::taskbar::Reservation,
    pub hwnd: HWND,
    cfg: Config,
    cfg_text: String,
    previewing_layout: bool,
    gfx: Gfx,
    scale: f32,
    win_w: f32,
    rail_scale: f32,
    /// Where the display and its free room were when the dock was placed (see `room`).
    placed_in: Option<(RECT, RECT, u32)>,
    desktop_rail: Option<RECT>,
    /// Quick looks left after an icon was dropped on the desktop.
    desktop_soon: std::cell::Cell<u8>,
    monitor: RECT,
    items: Vec<Item>,
    /// Icons on their way out.
    gone: Vec<Item>,
    /// Windows' colours as the dock was last drawn with them (see `theme_key`).
    built_theme: String,
    layout: Layout,
    rest: Layout,
    /// The last build of its visuals worked (see `usable`).
    built: bool,
    /// The display this dock lives on.
    pub hmon: HMONITOR,
    /// The window-preview popup (made the first time it's needed).
    pub preview: Option<Preview>,
    /// Clock, tray icons and network/sound/battery at the right end (when turned on).
    status: Option<StatusArea>,
    sys: crate::status::State,
    /// The Recycle Bin's picture now: full or empty (None: not looked yet).
    bin_full: Option<bool>,
    visuals: DockVisuals,
    tooltip: DockTooltip,
    icons: IconCache,
    visibility: DockVisibility,
    oled: OledCare,
    strip: WidgetStrip,
    pointer: DockPointer,
    windows: AppWindows,
    search: SearchLayout,
}

/// Something dragged in from outside, over the dock.
#[derive(Clone, Copy, Default)]
struct FileDrop {
    /// The pinned spot it would take (room is made there).
    gap: Option<usize>,
    /// Over the Recycle Bin: it would go there.
    bin: bool,
}

/// A left-button press on an icon. It becomes a drag once the mouse moves a few pixels.
#[derive(Clone, Copy)]
struct Drag {
    item: usize,
    start: (f32, f32),
    pos: (f32, f32),
    active: bool,
    /// Where in the pinned list the icon would land (None = not in the pinned area).
    target: Option<usize>,
    /// The icon under the centre of the drag, to group with on drop.
    group: Option<usize>,
    /// Dragged up and off the dock: dropping it unpins the app.
    remove: bool,
}

/// Does this dock stand over the desktop's icons? A side dock does, unless its space is reserved
/// or it auto-hides: that one is off the screen until the mouse asks for it, so icons may use
/// its column. (With Smart Hide it stays up whenever the desktop shows.)
fn keeps_desktop_clear(cfg: &Config) -> bool {
    cfg.layout.dock_edge.side() && !cfg.layout.reserve_space
        && (!cfg.behavior.auto_hide || cfg.behavior.smart_hide)
}

#[test]
fn only_a_dock_that_stays_up_moves_desktop_icons() {
    let mut cfg = Config::default();
    cfg.layout.reserve_space = false;
    cfg.behavior.auto_hide = false;
    cfg.layout.dock_edge = config::Edge::Bottom;
    assert!(!keeps_desktop_clear(&cfg));
    for edge in [config::Edge::Left, config::Edge::Right] {
        cfg.layout.dock_edge = edge;
        for (auto_hide, smart_hide, clear) in [(false, false, true), (false, true, true), (true, false, false), (true, true, true)] {
            (cfg.behavior.auto_hide, cfg.behavior.smart_hide) = (auto_hide, smart_hide);
            assert_eq!(keeps_desktop_clear(&cfg), clear, "auto-hide {auto_hide}, smart hide {smart_hide}");
        }
        (cfg.behavior.auto_hide, cfg.layout.reserve_space) = (false, true);
        assert!(!keeps_desktop_clear(&cfg));
        cfg.layout.reserve_space = false;
    }
}

/// Waits between the quick looks after an icon is dropped on the desktop (ms).
const DESKTOP_SOON: [u32; 3] = [60, 150, 400];

impl Dock {
    pub fn new(hwnd: HWND, gfx: Gfx, hmon: HMONITOR) -> Dock {
        let (cfg, cfg_text) = Config::load();
        #[cfg(test)]
        let cfg = Config { layout: crate::config::LayoutConfig { reserve_space:false, ..cfg.layout }, ..cfg };
        let mut dock = Dock {
            reservation: Default::default(),
            hwnd,
            cfg,
            cfg_text,
            previewing_layout: false,
            gfx,
            scale: 1.0,
            win_w: 0.0,
            rail_scale: 1.,
            placed_in: None,
            desktop_rail: None,
            desktop_soon: std::cell::Cell::new(0),
            monitor: RECT::default(),
            items: Vec::new(),
            gone: Vec::new(),
            built_theme: String::new(),
            layout: Layout::default(),
            rest: Layout::default(),
            built: false,
            hmon,
            preview: None,
            status: None,
            sys: Default::default(),
            bin_full: None,
            visuals: DockVisuals::default(),
            tooltip: DockTooltip::default(),
            icons: IconCache::default(),
            visibility: DockVisibility::default(),
            oled: OledCare {
                step: 0,
                moved: std::time::Instant::now(),
                dim: false,
            },
            strip: WidgetStrip {
                slots: Vec::new(),
                slot_seq: 0,
                kept: Vec::new(),
                held: None,
                wheel_acc: 0,
                flow_frames: crate::frames::FrameClock::new(),
                lively_on: false,
                lively_at: std::time::Instant::now(),
                wide_until: None,
                gone: Vec::new(),
                out: None,
                visitor: None,
            },
            pointer: DockPointer::default(),
            windows: AppWindows {
                names: HashMap::new(),
                scanner: WindowScanner::default(),
                handles: Vec::new(),
            },
            search: SearchLayout::default(),
        };
        config::write_help_file();
        dock.rebuild();
        let _ = dock.animate_open();
        dock
    }

    fn metrics(&self) -> Metrics {
        let s = self.scale;
        // Keep subpixel motion while dragging. Resting artwork uses pixel-aligned sizes.
        let px = |v: f32| if self.visuals.live.is_some() { v * s } else { (v * s).round() };
        let base = px(self.cfg.layout.icon_size);
        let pad = px(self.cfg.layout.padding);
        let mag = self.cfg.layout.magnification;
        let icon_px = (base * mag).ceil();
        // Reserve the largest icon shadow so restyling never changes window geometry.
        let bounce_room = if self.cfg.bounces() {
            icon_px * crate::motion::BOUNCE_HEIGHT + crate::gfx::tile_spill(icon_px, IconStyle::Soft) + 2.0 * s
        } else {
            0.0
        };
        Metrics {
            s,
            base,
            gap: px(self.cfg.layout.spacing),
            pad,
            plate_h: base + pad * 2.0,
            mag,
            win_h: self.visuals.live.map_or_else(
                || (pad + base * mag + (if crate::motion::soft() { 84.0 * s } else { 52.0 * s }).max(bounce_room)).ceil(),
                |live| live.depth as f32 - self.margin_px()),
        }
    }

    // ---------------------------------------------------------------- setup

    /// Re-reads screen geometry and rebuilds every visual. Used at start-up and after
    /// settings, resolution or scaling changes.
    pub fn rebuild(&mut self) {
        self.visuals.live = None;
        crate::status::SECONDS.store(self.cfg.status.clock_seconds, std::sync::atomic::Ordering::Relaxed);
        crate::preview::set_title_style(self.cfg.previews.preview_title_size, self.cfg.previews.preview_title_bold);
        // The window-preview panel keeps the glass it was made with: a closed one is made
        // again on the next hover, so a new glass type (or theme) reaches it too.
        if self.preview.as_ref().is_some_and(|p| !p.visible()) {
            self.preview = None;
        }
        if !self.place_window() {
            self.reservation.release();
            self.built = false;
            crate::health::log("Display or work area unavailable during dock placement");
            return;
        }
        self.visuals.assembling = true;
        self.built = match self.build_scene() {
            Ok(()) => true,
            Err(e) => {
                crate::health::log(&format!("the dock couldn't be drawn: {}", e.message()));
                false
            }
        };
        self.refresh();
        self.visuals.assembling = false;
        if std::mem::take(&mut self.visuals.covered) {
            self.animate_from_now_on();
        }
        if self.visuals.leaving.as_ref().is_some_and(|l| !l.fades) {
            self.swap();
        } else {
            // (The new one's glass has its pictures before it starts to show.)
            crate::liquid::on_message(self.hwnd);
            if let Err(e) = self.fade_over() {
                crate::health::log(&format!("one background couldn't fade into the other: {}", e.message()));
                self.faded();
            }
        }
        self.publish_tray_spots();
        if self.previewing_layout { return; }
        unsafe {
            // The Recycle Bin's picture follows it filling and emptying (it's looked at now and then).
            if self.cfg.behavior.recycle_bin {
                crate::filedrop::probe_bin(self.hwnd);
                SetTimer(self.hwnd, TIMER_BIN, 2000, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_BIN);
            }
        }
        if self.cfg.behavior.auto_hide {
            // Show briefly after start-up or a settings change, then slide away.
            unsafe {
                SetTimer(self.hwnd, TIMER_AUTOHIDE, 1500, None);
            }
        }
    }

    /// What the dock's drawing takes from Windows' colours: light or dark mode, and the accent
    /// colour only where something drawn uses it (Mono and Material icons, folders).
    fn theme_key(&self) -> String {
        let (dark, accent) = crate::settings::icon_theme();
        let uses_accent = matches!(self.cfg.effective_icon_style(), IconStyle::Mono | IconStyle::Material)
            || self.cfg.pinned.iter().any(crate::folders::is_folder);
        let accent = if uses_accent { [accent.r, accent.g, accent.b] } else { [0.0; 3] };
        format!("{}|{dark}|{accent:?}|{:?}", crate::tiles::dark_mode(), self.cfg.glass().tint)
    }

    /// Windows' colours changed: the dock is drawn again only if its look uses what changed
    /// (a slideshow changes the accent colour with every picture, and that is often the only
    /// message it sends). Widgets read the colours each time they're drawn, so they're simply
    /// drawn again, and Mica's picture follows the wallpaper.
    pub fn theme_changed(&mut self) {
        if let Some(preview) = &self.preview { preview.theme_changed(); }
        if self.theme_key() != self.built_theme {
            self.rebuild();
        } else {
            self.widgets_changed();
            self.wallpaper_changed();
        }
    }

    /// The wallpaper changed: only Mica's blurred picture follows it (the other looks see the
    /// screen behind them as it is). The new picture takes the old one's place.
    pub fn wallpaper_changed(&mut self) {
        if let Some(l) = &self.visuals.liquid {
            l.wallpaper_changed();
        }
        let Some(holder) = self.visuals.mica.clone() else { return };
        let swap = || -> Result<()> {
            let fresh = self.make_mica()?;
            let picture = fresh.Children()?.First()?.Current()?;
            fresh.Children()?.RemoveAll()?;
            holder.Children()?.RemoveAll()?;
            holder.Children()?.InsertAtTop(&picture)
        };
        if let Err(e) = swap() {
            crate::health::log(&format!("mica couldn't follow the wallpaper: {}", e.message()));
        }
    }

    fn depth(&self) -> i32 { (self.metrics().win_h + self.margin_px()) as i32 }

    fn physical(&self, rect: RECT) -> RECT {
        let mut area = physical_bounds(self.cfg.layout.dock_edge, self.depth(), rect);
        if self.rail_scale < 1. {
            let edge = if self.cfg.layout.dock_edge==config::Edge::Right { self.depth() } else {0};
            let scale = |n:i32, origin:i32| origin + ((n-origin) as f32*self.rail_scale).round() as i32;
            area.left = scale(area.left,edge);
            area.right = scale(area.right,edge);
            area.top = scale(area.top,0);
            area.bottom = scale(area.bottom,0);
        }
        area
    }

    fn screen_rect(&self, wr: RECT, rect: RECT) -> RECT {
        let p = self.physical(rect);
        let (a, b) = (crate::gfx::screen_x(self.hwnd, &wr, p.left), crate::gfx::screen_x(self.hwnd, &wr, p.right));
        RECT { left: a.min(b), top: wr.top+p.top, right: a.max(b), bottom: wr.top+p.bottom }
    }

    fn local(&self, x:f32,y:f32) -> (f32,f32) {
        use config::Edge;
        match self.cfg.layout.dock_edge {
            Edge::Bottom => (x,y), Edge::Left => (y/self.rail_scale,self.depth() as f32-x/self.rail_scale),
            Edge::Right => (y/self.rail_scale,self.depth() as f32-(self.depth() as f32-x)/self.rail_scale)
        }
    }

    /// The display, the part of it free for windows and its scale, as far as they place the dock.
    fn room(&self) -> Option<(RECT, RECT, u32)> {
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(self.hmon, &mut mi).as_bool() {
                return None;
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(self.hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let mut work = mi.rcWork;
            if self.cfg.layout.dock_edge == config::Edge::Bottom {
                // What's taken at the top doesn't move a dock at the bottom.
                work.top = mi.rcMonitor.top;
            }
            Some((mi.rcMonitor, work, dx))
        }
    }

    /// Whether the dock still sits right for the room its display has.
    pub fn fits(&self) -> bool {
        self.built && self.placed_in.is_some() && self.placed_in == self.room()
    }

    fn place_window(&mut self) -> bool {
        unsafe {
            let mut mon = self.hmon;
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                // Display went away; fall back to the main one until the docks are re-synced.
                mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
                if !GetMonitorInfoW(mon, &mut mi).as_bool() { return false; }
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_err() || dx == 0 { dx = 96; }
            self.scale = dx as f32 / 96.0;
            self.monitor = mi.rcMonitor;
            let m = self.metrics();
            let edge = self.cfg.layout.dock_edge;
            if self.reservation.edge_changed(edge) {
                self.reservation.release();
                if !GetMonitorInfoW(mon, &mut mi).as_bool() { return false; }
            }
            let mut work = mi.rcWork;
            if self.cfg.layout.reserve_space && !self.cfg.behavior.auto_hide {
                let height = (m.plate_h + self.margin_px() + 4. * m.s).ceil() as i32;
                // Don't resize maximized windows for every frame of a slider drag.
                let area = if self.previewing_layout { self.reservation.current_area() }
                    else { self.reservation.place(self.monitor, height, edge) };
                if let Some(area) = area {
                    work = area;
                }
            } else {
                self.reservation.release();
                if !GetMonitorInfoW(mon, &mut mi).as_bool() { return false; }
                work = mi.rcWork;
            }
            let depth = self.depth();
            let (x,y,w,h) = match edge {
                config::Edge::Bottom => (work.left,work.bottom-depth,work.right-work.left,depth),
                config::Edge::Left => (work.left,work.top,depth,work.bottom-work.top),
                config::Edge::Right => (work.right-depth,work.top,depth,work.bottom-work.top),
            };
            self.rail_scale = 1.;
            self.win_w = if edge.side() {h} else {w} as f32;
            self.placed_in = self.room();
            // With search open in the dock, the dock stays below it: its glass would cover the field.
            let order = if self.search.bar.is_some() { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) };
            let mut was = RECT::default();
            if self.built && self.visuals.built_edge == Some(edge) && GetWindowRect(self.hwnd, &mut was).is_ok()
                && was != (RECT { left: x, top: y, right: x + w, bottom: y + h })
            {
                self.let_go_of_region();
            }
            let placed = w > 0 && h > 0 && SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | order).is_ok();
            crate::calendar::keep_front();
            placed
        }
    }

    // Animate the completed layout as one unit. All three islands stay inside
    // the final window region and share one scale, even on a rotated rail.
    fn animate_open(&self) -> Result<()> {
        let duration = self.cfg.dock_ms();
        if !self.built || duration == 0 || self.visibility.hidden { return Ok(()); }
        let root = &self.gfx.root;
        let c = &self.gfx.compositor;
        let ease = c.CreateCubicBezierEasingFunction(v2(0.19, 0.78), v2(0.26, 1.0))?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, 0.0)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease)?;
        fade.SetDuration(ms(duration.min(200)))?;
        root.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        if !self.cfg.animation.reduce_motion {
            let m = self.metrics();
            root.SetCenterPoint(v3((self.rest.outer_left + self.rest.outer_right) * 0.5, m.win_h, 0.0))?;
            let scale = c.CreateVector3KeyFrameAnimation()?;
            scale.InsertKeyFrame(0.0, v3(0.72, 0.72, 1.0))?;
            scale.InsertKeyFrameWithEasingFunction(1.0, v3(1.0, 1.0, 1.0), &ease)?;
            scale.SetDuration(ms(duration.saturating_mul(2)))?;
            root.StartAnimation(&HSTRING::from("Scale"), &scale)?;
        }
        Ok(())
    }

    fn prepare_icons(&mut self) {
        let m = self.metrics();
        let icon_px = if self.previewing_layout && self.icons.px > 0.0 {
            self.icons.px
        } else { (m.base * m.mag).ceil() };
        // Icons are drawn again when their look changes (the styles follow light or dark mode too).
        let (dark, accent) = crate::settings::icon_theme();
        let accent_key = if matches!(self.cfg.effective_icon_style(), IconStyle::Mono | IconStyle::Material) {
            [accent.r.to_bits(), accent.g.to_bits(), accent.b.to_bits()]
        } else {
            [0; 3]
        };
        let icon_style = format!("{}|{}|{}|{dark}|{accent_key:?}", self.cfg.appearance.icon_shape.trim().to_lowercase(), self.cfg.appearance.icon_style.trim().to_lowercase(), self.cfg.appearance.icon_tint.trim().to_lowercase());
        self.icons.prepare(icon_px, icon_style);
        self.built_theme = self.theme_key();
    }

    fn build_scene(&mut self) -> Result<()> {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let root = self.gfx.root.clone();
        // Another kind of background: the dock as it was stays on top, and fades out.
        // (Light or dark glass for what's behind counts as another one.)
        let mut kind = self.cfg.background_kind();
        if self.cfg.glass().liquid && crate::lens::pale() {
            kind.push_str(" pale");
        }
        let fades = self.built && !self.visuals.kind.is_empty() && self.visuals.kind != kind
            && self.search.bar.is_none() && self.cfg.dock_ms() > 0 && !crate::motion::reduced();
        self.visuals.kind = kind;
        // Built again before the last one showed: what's on screen is still the one before it.
        let mut held = None;
        let before = match self.visuals.leaving.take() {
            Some(l) if !l.fades => {
                held = Some((l.ghost, l.h));
                l._copy
            }
            // (Changed again before it was gone: its copy of the screen may be of use.)
            Some(l) => { let _ = root.Children()?.Remove(&l.ghost); l._copy }
            None => None,
        };
        // The dock as it was stays on screen until the new one is whole: Windows may show what
        // there is at any moment of the build, and half a dock must never be it.
        // (On another edge of the screen, the old one has no place to stay in.)
        let edge = self.cfg.layout.dock_edge;
        let was = self.visuals.built_edge.replace(edge);
        let covers = self.built && self.search.bar.is_none() && was == Some(edge);
        let ghost = if covers {
            let (ghost, h) = match held {
                Some(held) => held,
                None => {
                    if let Some(whole) = &self.visuals.whole {
                        let _ = whole.StopAnimation(h!("Opacity"));
                        let _ = whole.StopAnimation(h!("Offset"));
                        whole.SetOpacity(1.0)?;
                        whole.SetOffset(v3(0.0, 0.0, 0.0))?;
                    }
                    let was: Vec<Visual> = root.Children()?.into_iter().collect();
                    let ghost = c.CreateContainerVisual()?;
                    ghost.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                    root.Children()?.RemoveAll()?;
                    for v in &was {
                        ghost.Children()?.InsertAtTop(v)?;
                    }
                    (ghost, self.visuals.built_h)
                }
            };
            // The screen's edge stays where it is: a deeper or shallower window moves its far side.
            // (A side dock is drawn the same way up, then turned: see `axis_matrix`.)
            if h > 0.0 {
                ghost.SetOffset(v3(0.0, m.win_h - h, 0.0))?;
            }
            Some((ghost, h))
        } else { None };
        self.visuals.covered = ghost.is_some();
        self.visuals.built_h = m.win_h;
        let mut gone = None;
        let middle = (self.rest.left + self.rest.right) / 2.0;
        root.Children()?.RemoveAll()?;
        if let Some((ghost, h)) = &ghost {
            root.Children()?.InsertAtTop(ghost)?;
            self.visuals.leaving = Some(Leaving { ghost: ghost.clone(), h: *h, since: std::time::Instant::now(), _copy: None, middle, fades });
        }
        // (A side dock runs up and down: nothing in it changes places.)
        self.gfx.set_mirrored(crate::lang::rtl() && !self.cfg.layout.dock_edge.side())?;
        self.gfx.orient_dock(axis_matrix(self.cfg.layout.dock_edge,self.depth() as f32,false))?;
        self.hold_to_edge(self.depth())?;
        // Liquid glass and steady blur capture the screen behind the dock; the other looks
        // use Windows' blur.
        if self.self_blur() {
            if self.visuals.liquid.as_ref().is_some_and(|l| l.visible != self.cfg.behavior.show_in_recordings) {
                // "Show in recordings" changed: the old copy goes first (it shares the window).
                self.visuals.liquid = None;
            }
            crate::bevel::set_on(self.cfg.appearance.liquid_shader);
            if self.visuals.liquid.is_none() {
                self.visuals.liquid = before.filter(|l| l.visible == self.cfg.behavior.show_in_recordings);
            }
            if self.visuals.liquid.is_none() {
                self.visuals.liquid = crate::liquid::Liquid::new(&c, self.hwnd, m.s, self.cfg.behavior.show_in_recordings)
                    .inspect_err(|e| crate::health::log(&format!("liquid glass couldn't start: {}", e.message())))
                    .ok();
            }
            if let Some(l) = self.visuals.liquid.as_mut() {
                dress(l, &self.cfg);
                l.turn(self.cfg.layout.dock_edge);
                l.redraw();
            }
        } else {
            gone = self.visuals.liquid.take().or(before).filter(|_| ghost.is_some());
        }
        if let Some(leaving) = &mut self.visuals.leaving {
            leaving._copy = gone;
        }
        self.visuals.mica = if !self.cfg.layout.dock_edge.side() && self.cfg.glass().mica { self.make_mica().inspect_err(|e| crate::health::log(&format!("mica couldn't start: {}", e.message()))).ok() } else { None };
        self.visuals.grain = if self.cfg.glass().grain { self.make_grain().ok() } else { None };
        self.items.clear();
        self.gone.clear();
        self.strip.gone.clear();
        self.tooltip.label_for = None;
        self.pointer.hovering = false;
        self.prepare_icons();
        let anims = self.gfx.implicit_animations(self.cfg.dock_ms())?;
        let label_anims = self.gfx.implicit_animations(self.cfg.dock_ms())?;
        for k in ["Offset", "Scale", "Size"] {
            let _ = label_anims.Remove(&HSTRING::from(k));
        }

        // Shared live values. Magnification is evaluated by the compositor every frame from
        // these, so it tracks the mouse exactly instead of restarting an animation per move.
        let g = c.CreatePropertySet()?;
        let mid = self.win_w / 2.0;
        self.status = None;
        // Their widgets are kept, with what they've gathered (a usage limit, a price, a graph):
        // the new places show it at once instead of asking again.
        self.strip.kept = self.strip.slots.drain(..).map(|slot| slot.widget).collect();
        self.strip.held = None;
        crate::widgets::set_resize_held(false);
        for (k, v) in [("H", 0.0), ("L", mid), ("R", mid), ("ML", 0.0), ("MR", 0.0), ("SR", 0.0), ("SC", 0.0), ("SR2", 0.0), ("SC2", 0.0), ("TL", mid), ("TM", 0.0), ("PX", mid), ("PY", 0.0)] {
            g.InsertScalar(&HSTRING::from(k), v)?;
        }
        self.visuals.h = 0.0;
        self.visuals.pl = mid;
        self.visuals.pr = mid;
        self.visuals.sr = 0.0;
        self.visuals.sep_visible = false;
        self.visuals.sr2 = 0.0;
        self.visuals.sep2_visible = false;

        // Dock background ("plate"): blurred backdrop + tint, rounded.
        let radius = self.corner_px(&m);
        self.visuals.clips.get_mut().clear();
        self.visuals.shines.get_mut().clear();
        self.visuals.bent.get_mut().clear();
        self.visuals.mask = Some(self.gfx.rounded_brush(radius, None)?);
        self.visuals.tint = Some(c.CreateColorBrushWithColor(color(self.cfg.glass().tint))?);
        self.visuals.g = Some(g.clone());
        let (_, dot_d, dot_y) = self.rows();
        for (key, value) in [("Top", m.win_h - m.plate_h), ("Height", m.plate_h),
            ("Zoom", 1.), ("SideScale", 1.), ("SideHeight", 1.),
            ("DotY", dot_y + (dot_d / 2.).round()), ("SepY", (m.win_h - m.plate_h / 2. - (m.base * 0.62).round() / 2.).round())] {
            g.InsertScalar(&HSTRING::from(key), value)?;
        }
        self.rail_for_glass();
        // Search with the side pills hidden: how far they have gone into the dock, and the
        // plate's give as they land (see `dock/squash.rs`).
        squash::reset(&g, self.search.bar.is_some() && self.search.squash)?;
        let plate = self.glass()?;
        plate.SetOffset(v3(mid, m.win_h - m.plate_h, 0.0))?;
        plate.SetSize(v2(0.0, m.plate_h))?;
        let [left, right, top, height] = squash::plate_exprs();
        bind(&c, &plate, "Offset", &format!("Vector3({left}, {top}, 0)"), &[("g", &g)])?;
        bind(&c, &plate, "Size", &format!("Vector2(Max({right} - {left}, 0), {height})"), &[("g", &g)])?;
        squash::cut_plate(&c, &plate.cast()?, &g)?;
        let border_col = self.cfg.glass().border;
        // The whole dock slides down/up as one piece for auto-hide.
        self.visibility.tucked = false;
        self.end_slide();
        crate::widgets::set_dock_shown(self.hwnd.0 as isize, !self.visibility.hidden);
        if self.visibility.stowed {
            self.visibility.stowed = false;
            self.sync_liquid();
        }
        root.SetOffset(v3(0.0, 0.0, 0.0))?;
        root.SetImplicitAnimations(&anims)?;
        let whole = c.CreateContainerVisual()?;
        whole.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        if ghost.is_some() {
            whole.SetOpacity(0.0)?;
        }
        // (Under the old one, while that still covers it.)
        root.Children()?.InsertAtBottom(&whole)?;
        self.visuals.whole = Some(whole.clone());
        whole.Children()?.InsertAtTop(&plate)?;
        // Between the glass and the icons: windows on their way to and from their icon.
        if let Ok(pour) = pour::layer(self.hwnd, &root, &plate, radius, &axis_matrix(self.cfg.layout.dock_edge, self.depth() as f32, false)) {
            whole.Children()?.InsertAtTop(&pour)?;
        }
        let scene=c.CreateContainerVisual()?;
        let apps=c.CreateContainerVisual()?;
        whole.Children()?.InsertAtTop(&scene)?;
        scene.Children()?.InsertAtTop(&apps)?;
        if self.search.bar.is_some(){
            if self.search.whole && !self.search.squash{scene.SetOpacity(0.)?}else{apps.SetOpacity(0.)?}
        }
        self.visuals.scene=Some(scene.clone());
        self.visuals.app_layer=Some(apps.clone());

        let sep = c.CreateSpriteVisual()?;
        let sep_col = if self.cfg.glass().light { (0, 0, 0, 56) } else { (border_col.0, border_col.1, border_col.2, border_col.3.max(60)) };
        sep.SetBrush(&c.CreateColorBrushWithColor(color(sep_col))?)?;
        let sep_size = v2(m.s.max(1.0).round(), (m.base * 0.62).round());
        sep.SetSize(sep_size)?;
        sep.SetOpacity(0.0)?;
        bind(&c, &sep, "Offset", &format!("Vector3(g.SR + g.H * g.SC - {}, g.SepY, 0)", sep_size.X / 2.0), &[("g", &g)])?;
        if !self.visuals.covered {
            sep.SetImplicitAnimations(&anims)?;
        }
        apps.Children()?.InsertAtTop(&sep)?;
        // The same line before the Recycle Bin.
        let sep2 = c.CreateSpriteVisual()?;
        sep2.SetBrush(&c.CreateColorBrushWithColor(color(sep_col))?)?;
        sep2.SetSize(sep_size)?;
        sep2.SetOpacity(0.0)?;
        bind(&c, &sep2, "Offset", &format!("Vector3(g.SR2 + g.H * g.SC2 - {}, g.SepY, 0)", sep_size.X / 2.0), &[("g", &g)])?;
        if !self.visuals.covered {
            sep2.SetImplicitAnimations(&anims)?;
        }
        apps.Children()?.InsertAtTop(&sep2)?;
        self.visuals.bin_separator = Some(sep2);

        let label_surface = self.gfx.new_surface(1.0, 1.0)?;
        let label = c.CreateSpriteVisual()?;
        label.SetBrush(&c.CreateSurfaceBrushWithSurface(&label_surface)?)?;
        label.SetOpacity(0.0)?;
        label.SetImplicitAnimations(&label_anims)?;
        if self.cfg.glass().liquid {
            // In liquid glass the name label is a drop of the same glass: it follows the label
            // as it moves and fades, and the label draws only its text on top.
            let drop = self.glass_r((13.0 * m.s).floor(), false)?;
            for (prop, expr) in [("Offset", "l.Offset"), ("Size", "l.Size"), ("Opacity", "l.Opacity")] {
                let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                ex.SetReferenceParameter(&HSTRING::from("l"), &label)?;
                drop.StartAnimation(&HSTRING::from(prop), &ex)?;
            }
            scene.Children()?.InsertAtTop(&drop)?;
        }
        scene.Children()?.InsertAtTop(&label)?;

        self.visuals.plate = Some(plate);
        self.visuals.separator = Some(sep);
        self.tooltip.label = Some(label);
        self.tooltip.label_surface = Some(label_surface);
        self.visuals.anims = Some(anims);
        self.tooltip.label_anims = Some(label_anims);
        if self.cfg.status.status_area && !self.cfg.bar() {
            let _ = self.make_status();
        }
        self.widgets_changed();
        self.strip.kept.clear();
        Ok(())
    }

    /// Vertical positions: (top of a resting icon, running-dot diameter, running-dot top).
    fn rows(&self) -> (f32, f32, f32) {
        let m = self.metrics();
        let dot_d = (4.0 * m.s).round();
        let dot_y = (m.win_h - m.pad / 2.0 - dot_d / 2.0).round().min(m.win_h - dot_d);
        (m.win_h - m.pad - m.base, dot_d, dot_y)
    }

    /// Running apps are marked with a short bar instead of a dot.
    fn indicator_line(&self) -> bool {
        matches!(self.cfg.appearance.indicator_style.trim().to_lowercase().as_str(), "line" | "bar")
    }

    /// Running apps aren't marked at all.
    fn indicator_hidden(&self) -> bool {
        matches!(self.cfg.appearance.indicator_style.trim().to_lowercase().as_str(), "none" | "off" | "hidden")
    }

    fn icon_surface(&mut self, paths: &[String], running: bool) -> Option<CompositionDrawingSurface> {
        let px = self.icons.px;
        let mut pending = false;
        let mut due = None;
        for p in paths {
            let (revision, image) = self.icons.source(p, running);
            pending |= revision == 0;
            // (Not one that has already held its app's place back: that gets the square now.)
            if revision == 0 && !(running && self.icons.late.contains(p))
                && let Some((_, _, since)) = self.icons.sources.get(&(p.clone(), running))
                && since.elapsed() < ART_WAIT {
                due = Some(due.unwrap_or(*since + ART_WAIT).min(*since + ART_WAIT));
            }
            let Some(image) = image else { continue };
            let key = format!("icon:{revision}");
            if let Some(s) = self.icons.surfaces.get(&key) { return Some(s.clone()); }
            let appearance = crate::gfx::IconAppearance::from_config(&self.cfg);
            if let Ok(s) = appearance.surface(&self.gfx, &image, px) {
                self.icons.insert(key, s.clone());
                return Some(s);
            }
            crate::diagnostics::fault(crate::diagnostics::Fault::IconRender);
        }
        if let Some(due) = due {
            self.icons.check_by(self.hwnd, due);
            return None;
        }
        if let Some(s) = self.icons.surfaces.get("placeholder") { return Some(s.clone()); }
        if !pending { crate::diagnostics::fault(crate::diagnostics::Fault::DockPlaceholder); }
        let surface = self.gfx.placeholder_surface(px).ok()?;
        self.icons.insert("placeholder".into(), surface.clone());
        Some(surface)
    }

    /// An icon that's only just been read comes in gently.
    fn fade_art_in(&self, sprite: &SpriteVisual) {
        if self.cfg.dock_ms() == 0 || crate::motion::still() {
            return;
        }
        let run = || -> Result<()> {
            let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            a.InsertKeyFrame(1.0, 1.0)?;
            a.SetDuration(ms(crate::motion::ms_dock(ART_IN_MS).max(1)))?;
            sprite.StartAnimation(h!("Opacity"), &a)
        };
        let _ = run();
    }

    fn folder_surface(&mut self, paths: &[String]) -> Option<CompositionDrawingSurface> {
        let (dark, accent) = crate::settings::icon_theme();
        let images: Vec<_> = paths.iter().map(|p| self.icons.source(p, false)).collect();
        let revisions: Vec<_> = images.iter().map(|(v, _)| *v).collect();
        let key = format!("folder:{dark}:{}:{}:{}:{revisions:?}", accent.r.to_bits(), accent.g.to_bits(), accent.b.to_bits());
        if let Some(surface) = self.icons.surfaces.get(&key) { return Some(surface.clone()); }
        let pictures: Vec<_> = images.iter().map(|(_, image)| image.as_deref().cloned()).collect();
        let appearance = crate::gfx::IconAppearance::from_config(&self.cfg);
        if images.iter().any(|(v, image)| *v != 0 && image.is_none()) { crate::diagnostics::fault(crate::diagnostics::Fault::FolderIcon); }
        let surface = self.gfx.folder_surface(self.icons.px, &pictures, appearance)
            .inspect_err(|_| { crate::diagnostics::fault(crate::diagnostics::Fault::FolderIcon); }).ok()?;
        self.icons.insert(key, surface.clone());
        Some(surface)
    }

    fn restore_folder_preview(&mut self) {
        if let Some((index, brush)) = self.pointer.folder_preview.take() {
            if let Some(item) = self.items.get(index) { let _ = item.sprite.SetBrush(&brush); }
        }
    }

    fn update_folder_preview(&mut self, drag: Drag) {
        if self.pointer.folder_preview.as_ref().map(|(i, _)| *i) == drag.group { return; }
        self.restore_folder_preview();
        let Some(target) = drag.group else { return };
        let Some(paths) = self.items.get(target).and_then(|item| item.pin_index)
            .and_then(|i| self.cfg.pinned.get(i))
            .zip(self.items.get(drag.item).and_then(|item| item.pin_index).and_then(|i| self.cfg.pinned.get(i)))
            .map(|(dest, source)| crate::folders::thumbnail_paths(dest, Some(source))) else { return };
        let Some(surface) = self.folder_surface(&paths) else { return };
        let Some(item) = self.items.get(target) else { return };
        if let (Ok(original), Ok(brush)) = (item.sprite.Brush(), self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)) {
            if item.sprite.SetBrush(&brush).is_ok() { self.pointer.folder_preview = Some((target, original)); }
        }
    }

    fn item_art(&mut self, spec: &ItemSpec) -> Option<CompositionDrawingSurface> {
        let folder_paths = spec.pin_index.and_then(|i| self.cfg.pinned.get(i))
            .filter(|p| crate::folders::is_folder(p))
            .map(|p| if self.pointer.open_folder.as_ref() == Some(&spec.key) { Vec::new() } else { crate::folders::thumbnail_paths(p, None) });
        match folder_paths {
            Some(paths) => self.folder_surface(&paths),
            None => self.icon_surface(&spec.icon_paths, spec.pin_index.is_none() && !spec.bin),
        }
    }

    fn paint_icon(&self, sprite: &SpriteVisual, surface: Option<&CompositionDrawingSurface>) -> Result<Vector3> {
        let m = self.metrics();
        let c = &self.gfx.compositor;
        sprite.SetSize(v2(m.base, m.base))?;
        let mut sprite_rest = v3(0.0, 0.0, 0.0);
        if let Some(surface) = surface {
            sprite.SetBrush(&c.CreateSurfaceBrushWithSurface(surface)?)?;
            // A picture with a margin for its shadows (soft 3D) overhangs the icon's spot by it.
            let px = self.icons.px;
            let size = surface.Size().map(|s| s.Width).unwrap_or(px);
            if px > 0.0 && size > px + 0.5 {
                let k = size / px;
                let over = m.base * (k - 1.0) / 2.0;
                sprite.SetSize(v2(m.base * k, m.base * k))?;
                sprite_rest = v3(-over, -over, 0.0);
            }
        }
        if self.cfg.layout.dock_edge.side() {
            sprite.SetTransformMatrix(axis_matrix(self.cfg.layout.dock_edge,sprite.Size()?.X,true))?;
        }
        sprite.SetOffset(sprite_rest)?;
        Ok(sprite_rest)
    }

    fn make_item(&mut self, spec: ItemSpec) -> Result<Item> {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let slot = c.CreateContainerVisual()?;
        slot.SetSize(v2(m.base, m.base))?;
        slot.SetCenterPoint(v3(m.base / 2.0, m.base, 0.0))?;
        let sprite = c.CreateSpriteVisual()?;
        let artwork = self.item_art(&spec);
        let sprite_rest = self.paint_icon(&sprite, artwork.as_ref())?;
        slot.Children()?.InsertAtTop(&sprite)?;
        // The running-app mark: up to three dots (or bars), one per open window, centred under
        // the icon (see `layout_marks`). The group sits at the icon's centre line.
        let dot = c.CreateContainerVisual()?;
        // The usual white dot would vanish on light glass: dark there.
        let mut dot_col = parse_color(&self.cfg.appearance.indicator_color, (255, 255, 255, 224));
        if self.cfg.glass().light && dot_col.0 > 200 && dot_col.1 > 200 && dot_col.2 > 200 {
            dot_col = (0, 0, 0, 190);
        }
        let brush = c.CreateColorBrushWithColor(color(dot_col))?;
        let mut marks = Vec::with_capacity(3);
        for _ in 0..3 {
            let mark = c.CreateSpriteVisual()?;
            mark.SetBrush(&brush)?;
            mark.SetOpacity(0.0)?;
            // A second window's mark comes in and the first makes room, rather than jumping.
            if let Some(a) = self.visuals.anims.as_ref().filter(|_| !self.visuals.covered) {
                mark.SetImplicitAnimations(a)?;
            }
            dot.Children()?.InsertAtTop(&mark)?;
            marks.push(mark);
        }
        dot.SetOpacity(0.0)?;
        let children=self.visuals.app_layer.as_ref().ok_or_else(||Error::from(E_FAIL))?.Children()?;
        children.InsertAtTop(&slot)?;
        children.InsertAtTop(&dot)?;

        // Position and size are formulas the compositor evaluates each frame.
        let (icon_y, _, _) = self.rows();
        let g = self.visuals.g.clone().ok_or_else(|| Error::from(E_FAIL))?;
        let props = c.CreatePropertySet()?;
        for (k, v) in [("R", self.win_w / 2.0), ("C", 0.0), ("S", 1.0), ("Y", icon_y), ("Lift", 0.0), ("A", 0.0)] {
            props.InsertScalar(&HSTRING::from(k), v)?;
        }
        // C: how far magnifying moves it from its resting centre R (so a change of layout glides, hovered or not).
        let x = "(p.R + g.H * p.C)";
        let k = "(g.Zoom * p.A * (1 + g.H * (p.S - 1) + p.Lift))";
        let refs: [(&str, &CompositionPropertySet); 2] = [("p", &props), ("g", &g)];
        bind(&c, &slot, "Offset", &format!("Vector3({x} - {}, p.Y, 0)", m.base / 2.0), &refs)?;
        bind(&c, &slot, "Scale", &format!("Vector3({k}, {k}, 1)"), &refs)?;
        bind(&c, &dot, "Offset", &format!("Vector3({x}, g.DotY, 0)"), &refs)?;
        Ok(Item {
            props,
            r: f32::NAN,
            y: icon_y,
            lift: 0.0,
            appear: 0.0,
            key: spec.key,
            name: spec.name,
            launch: spec.launch,
            args: spec.args,
            pin_index: spec.pin_index,
            bin: spec.bin,
            windows: Vec::new(),
            slot,
            sprite,
            sprite_rest,
            artwork,
            bounce_until: None,
            hops: None,
            bounce_window: None,
            dot,
            marks,
            mark_count: 0,
            normal_mark: brush,
            alert: crate::notes::Alert::Quiet,
            looping: false,
            fresh: true,
        })
    }

    /// Shows `n` open windows under an item: one dot (or bar) per window up to three; with
    /// more, the third one stretches into a dash ("• • ━"), for "and more".
    fn layout_marks(&self, item: &mut Item, n: usize) {
        let n = if self.indicator_hidden() { 0 } else { n };
        if n == item.mark_count {
            return;
        }
        item.mark_count = n;
        let s = self.metrics().s;
        let line = self.indicator_line();
        let d = (4.0 * s).round();
        let shown = n.min(3);
        // Each mark's size: dots are round; bars share a fixed overall length.
        let (h, gap) = if line { ((3.0 * s).round().max(2.0), (3.0 * s).round()) } else { (d, (3.0 * s).round()) };
        let unit = if line {
            match shown {
                1 => (16.0 * s).round(),
                2 => (9.0 * s).round(),
                _ => (7.0 * s).round(),
            }
        } else {
            d
        };
        let widths: Vec<f32> = (0..shown).map(|i| if n > 3 && i == 2 { unit * 2.5 } else { unit }).collect();
        let total = widths.iter().sum::<f32>() + gap * shown.saturating_sub(1) as f32;
        let mut x = -(total / 2.0).round();
        let c = &self.gfx.compositor;
        for (i, mark) in item.marks.iter().enumerate() {
            if i >= shown {
                let _ = mark.SetOpacity(0.0);
                continue;
            }
            let w = widths[i];
            let r = v2(h / 2.0, h / 2.0);
            let _ = mark.SetSize(v2(w, h));
            let _ = mark.SetOffset(v3(x, -(h / 2.0).round(), 0.0));
            if let Ok(clip) = c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r) {
                let _ = mark.SetClip(&clip);
            }
            let _ = mark.SetOpacity(1.0);
            x += w + gap;
        }
    }

    // ---------------------------------------------------------------- app tracking

    pub fn prepare_settings_minimize(&mut self, hwnd: HWND) {
        if self.icon_rect_for(hwnd).is_none() {
            self.refresh_windows(true);
        }
    }

    /// A window is going into one of the dock's icons, or coming out of it, which takes `lasts`:
    /// a dock that's hidden comes out for it, and hides again after. (Without it, the window would
    /// end somewhere above the edge of the screen, at nothing.)
    pub fn come_for(&mut self, lasts: u32) {
        if !self.cfg.behavior.auto_hide || self.visibility.hidden { return; }
        let stay = lasts + STAY_MS;
        self.visibility.out_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(stay as u64));
        self.untuck();
        unsafe { SetTimer(self.hwnd, TIMER_AUTOHIDE, stay, None); }
    }

    /// How long the dock still has to stay out for a window.
    fn still_out(&mut self) -> Option<u32> {
        let left = self.visibility.out_until?.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        if left == 0 { self.visibility.out_until = None; }
        (left > 0).then_some(left)
    }

    /// Re-scans open windows and updates which apps are shown and which are running.
    pub fn refresh(&mut self) {
        self.refresh_windows(false);
    }

    fn refresh_windows(&mut self, force: bool) {
        if self.visuals.live.is_some() { return; }
        if self.pointer.drag.is_some() {
            // Don't reshuffle icons under the user's mouse; try again shortly.
            unsafe {
                SetTimer(self.hwnd, TIMER_REFRESH, 300, None);
            }
            return;
        }
        // A window may have gone away while its picture was being read.
        let mut wins = if force || !self.icons.waiting.is_empty() { self.windows.scanner.scan_now() } else { self.windows.scanner.scan() };
        // Resolve focus before display filtering so every dock acknowledges the same app.
        let fg = unsafe { GetForegroundWindow() };
        let active = wins.iter().find(|w| w.hwnd == fg && !unsafe { IsIconic(fg) }.as_bool()).cloned();
        self.windows.handles = wins.iter().map(|w| w.hwnd).collect();
        crate::snapshot::keep_only(&self.windows.handles);
        crate::minanim::forget_gone();
        if self.cfg.layout.only_this_display_apps && self.cfg.layout.display.trim().eq_ignore_ascii_case("all") {
            let me = self.hmon;
            wins.retain(|w| unsafe { MonitorFromWindow(w.hwnd, MONITOR_DEFAULTTONEAREST) } == me);
        }
        let mut specs: Vec<ItemSpec> = self
            .cfg
            .pinned
            .iter()
            .enumerate()
            .map(|(i, p)| ItemSpec::pinned(i, p))
            .collect();
        // The same app pinned twice still needs two distinct icons.
        let mut seen: HashMap<String, usize> = HashMap::new();
        for s in &mut specs {
            let n = seen.entry(s.key.clone()).or_insert(0);
            if *n > 0 {
                s.key = format!("{}#{n}", s.key);
            }
            *n += 1;
        }
        let mut win_lists: Vec<Vec<HWND>> = vec![Vec::new(); specs.len()];
        let mut extra: Vec<(String, WinInfo)> = Vec::new();
        let mut extra_windows: HashMap<String, Vec<HWND>> = HashMap::new();
        for w in &wins {
            if let Some(i) = matching_pin(specs.iter().map(|s| &s.target), w) {
                win_lists[i].push(w.hwnd);
                continue;
            }
            if !self.cfg.behavior.show_running_apps && !apps::is_dock_settings(w.hwnd) {
                continue;
            }
            let key = running_key(w);
            if !extra_windows.contains_key(&key) {
                extra.push((key.clone(), w.clone()));
            }
            extra_windows.entry(key).or_default().push(w.hwnd);
        }
        self.windows.names.retain(|key, _| extra_windows.contains_key(key));
        // Keep the existing order of running apps; newcomers go to the end.
        let prev_order: Vec<String> = self.items.iter().filter(|i| i.pin_index.is_none()).map(|i| i.key.clone()).collect();
        extra.sort_by_key(|(k, _)| prev_order.iter().position(|p| p == k).unwrap_or(usize::MAX));
        for (_, live, _) in self.icons.sources.values_mut() { *live = false; }
        self.icons.waiting.retain(|key, _| extra_windows.contains_key(key));
        let mut recent = Vec::with_capacity(extra.len() + KEPT_APPS);
        for (key, w) in extra {
            let (spec, pending) = self.running_spec(key, &w);
            recent.push((spec.key.clone(), spec.icon_paths.clone()));
            // A rebuild lays out the whole row together. Keep any wait already in progress.
            let new = !prev_order.contains(&spec.key)
                && (!self.visuals.assembling || self.icons.waiting.contains_key(&spec.key))
                && !(force && apps::is_dock_settings(w.hwnd));
            if self.icons.wait_for_slot(&spec.key, new && pending, std::time::Instant::now()) {
                continue;
            }
            if new && pending { self.icons.late.extend(spec.icon_paths.iter().cloned()); }
            win_lists.push(extra_windows.remove(&spec.key).unwrap_or_default());
            specs.push(spec);
        }
        let wanted: std::collections::HashSet<_> = recent.iter().flat_map(|(_, paths)| paths).collect();
        self.icons.late.retain(|path| wanted.contains(path));
        self.icons.art_due = None;
        if let Some(&deadline) = self.icons.waiting.values().min() {
            // The reader requests a debounced refresh. Look sooner while an app has no slot.
            let soon = std::time::Instant::now() + std::time::Duration::from_millis(65);
            self.icons.check_by(self.hwnd, deadline.min(soon));
        }
        let bin_now = self.cfg.behavior.recycle_bin.then(|| crate::filedrop::bin_full().unwrap_or(false));
        if let Some(full) = bin_now {
            specs.push(ItemSpec {
                key: "bin".into(),
                name: crate::lang::t("Recycle Bin").into(),
                launch: crate::filedrop::BIN_PATH.into(),
                args: String::new(),
                icon_paths: vec![bin_icon_key(full)],
                target: Target::default(),
                pin_index: None,
                bin: true,
            });
        }
        win_lists.resize(specs.len(), Vec::new());

        let mut focused = Vec::new();
        if let Some(w) = &active {
            focused.extend(w.aumid.as_deref());
            // Match the same single pinned slot used for the foreground window.
            if let Some(spec) = matching_pin(specs.iter().map(|s| &s.target), w).and_then(|i| specs.get(i)) {
                focused.extend(spec.target.aumid.as_deref());
            }
        }
        let alerts = crate::notes::alerts(&focused);
        let mut old: HashMap<String, Item> = self.items.drain(..).map(|i| (i.key.clone(), i)).collect();
        let mut items = Vec::with_capacity(specs.len());
        let mut hop_ends = false;
        for (spec, windows) in specs.into_iter().zip(win_lists) {
            let ids: Vec<_> = spec.target.aumid.as_deref().into_iter()
                .chain(wins.iter().filter(|w| windows.contains(&w.hwnd)).filter_map(|w| w.aumid.as_deref()))
                .collect();
            let alert = alerts.indicator(&ids);
            let pending = alert != crate::notes::Alert::Quiet;
            let item = match old.remove(&spec.key) {
                Some(mut it) => {
                    let art = self.item_art(&spec);
                    if art != it.artwork && let Ok(rest) = self.paint_icon(&it.sprite, art.as_ref()) {
                        if it.artwork.is_none() {
                            self.fade_art_in(&it.sprite);
                        }
                        it.sprite_rest = rest;
                        it.artwork = art;
                    }
                    it.launch = spec.launch;
                    it.args = spec.args;
                    it.pin_index = spec.pin_index;
                    it.name = spec.name;
                    it
                }
                None => match self.make_item(spec) {
                    Ok(it) => it,
                    Err(_) => continue,
                },
            };
            let mut item = item;
            item.windows = windows;
            if pending != (item.alert != crate::notes::Alert::Quiet) {
                let ink = if pending {
                    self.gfx.compositor.CreateColorBrushWithColor(color((255,146,37,255))).ok()
                } else {
                    Some(item.normal_mark.clone())
                };
                if let Some(brush) = ink {
                    for mark in &item.marks { let _ = mark.SetBrush(&brush); }
                }
            }
            item.alert = alert;
            if item.hops.is_some_and(|had| item.windows.len() > had) && let Some(end) = item.bounce_until {
                let hop = std::time::Duration::from_millis(u64::from(crate::motion::ms_dock(crate::motion::HOP_MS)));
                let started = end - hop * crate::motion::HOPS_MOST as u32;
                let done = (started.elapsed().as_secs_f32() / hop.as_secs_f32()).ceil().max(1.0) as u32;
                // (The settle timer adds two frames: take them off, so no new hop shows.)
                item.bounce_until = Some(end.min(started + hop * done - std::time::Duration::from_millis(34)));
                item.hops = None;
                hop_ends = true;
            }
            let open = item.windows.len().max(usize::from(pending));
            self.layout_marks(&mut item, open);
            let _ = item.dot.SetOpacity(if open == 0 || self.indicator_hidden() { 0.0 } else { 1.0 });
            items.push(item);
        }
        // An icon that leaves shrinks away where it was (with liquid glass it puffs, if it was
        // dragged off).
        let lingers = !crate::motion::reduced() && self.cfg.dock_ms() > 0 && self.built
            && !self.visibility.hidden && !self.visibility.tucked;
        let poof = self.pointer.poof.take();
        let mut going = Vec::new();
        if let Ok(children) = self.visuals.app_layer.as_ref().unwrap_or(&self.gfx.root).Children() {
            for (_, mut gone) in old {
                if lingers {
                    gone.end_bounce();
                    // Between the icons that were on either side of it.
                    let beside = |left: bool| items.iter().enumerate()
                        .filter(|(_, it): &(usize, &Item)| it.r.is_finite() && (it.r < gone.r) == left)
                        .min_by(|a, b| (a.1.r - gone.r).abs().total_cmp(&(b.1.r - gone.r).abs()))
                        .map(|(i, _)| i);
                    let sides = (beside(true), beside(false));
                    going.push((gone, sides));
                } else {
                    let _ = children.Remove(&gone.slot);
                    let _ = children.Remove(&gone.dot);
                }
            }
        }
        self.items = items;
        self.icons.keep_recent(recent);
        match bin_now {
            Some(full) => self.show_bin_state(full),
            None => self.bin_full = None,
        }
        self.fit_rail();
        let was = (self.rest.outer_left, self.rest.outer_right);
        self.rest = self.compute(None);
        let mouse = self.pointer.hovering.then_some(self.pointer.mouse.0);
        let delay = reveal_delay(self.slide_ms(), self.cfg.behavior.auto_hide && self.cfg.behavior.smart_hide,
            self.visibility.tucked || self.visibility.reveal_slide, self.items.len() < self.layout.centers.len());
        if delay > 0 && !self.visuals.assembling && mouse.is_none() {
            // Keep the old positions until Smart Hide knows whether to rise.
            self.visibility.shrink_delay = delay;
        } else {
            self.apply(mouse);
        }
        self.let_go_of(going, poof);
        if hop_ends {
            self.on_bounce_timer();
        }
        if self.pointer.hovering {
            self.update_label();
            self.set_hover_region();
        } else if was.0 < self.rest.outer_left - 0.5 || was.1 > self.rest.outer_right + 0.5 {
            // An app left and the glass shrinks: cut the window down only once it has, or the
            // ends of the dock are clipped while they glide in.
            self.set_rest_region_over(Some(was));
            unsafe { SetTimer(self.hwnd, TIMER_REGION, return_ms(self.cfg.dock_ms()), None); }
        } else {
            self.set_rest_region();
        }
        self.update_fullscreen();
        self.update_smart_hide();
        if !self.visibility.reveal_slide {
            self.apply_shrink();
        }
        self.sync_preview();
        self.publish_icon_spots();
        self.schedule_desktop_icons();
        self.sync_alert_bounces();
        self.sharpen_status();
    }

    /// Sends off the icons that left (see [`Dock::refresh`]).
    fn let_go_of(&mut self, going: Vec<(Item, (Option<usize>, Option<usize>))>, poof: Option<String>) {
        if going.is_empty() {
            return;
        }
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let dur = self.cfg.dock_ms();
        // The Windows looks leave the way Windows' own things do: quicker, gathering speed.
        let soft = crate::motion::soft();
        for (mut it, sides) in going {
            let dragged_off = poof.as_ref() == Some(&it.key);
            let puffs = dragged_off && soft;
            let lasts = if !soft { EXIT_MS } else if puffs { 220 } else { 300 };
            let fade = || -> Result<()> {
                for v in [&it.slot.cast::<Visual>()?, &it.dot.cast::<Visual>()?] {
                    let a = c.CreateScalarKeyFrameAnimation()?;
                    if soft {
                        a.InsertKeyFrame(1.0, 0.0)?;
                    } else {
                        a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &c.CreateCubicBezierEasingFunction(v2(EXIT_CURVE.0.0, EXIT_CURVE.0.1), v2(EXIT_CURVE.1.0, EXIT_CURVE.1.1))?)?;
                    }
                    a.SetDuration(ms(crate::motion::ms_dock(lasts).max(1)))?;
                    v.StartAnimation(h!("Opacity"), &a)?;
                }
                Ok(())
            };
            let _ = fade();
            if puffs {
                glide_firm(&c, &it.props, "Lift", &mut it.lift, 0.5, dur);
            } else if !soft {
                // (One dragged off shrinks where it was let go of; the others close up.)
                let lasts = crate::motion::ms_dock(lasts);
                glide_eased(&c, &it.props, "A", &mut it.appear, LEFT_SIZE, lasts, EXIT_CURVE);
            } else {
                let at = |i: usize| self.rest.centers[i];
                let to = match sides {
                    (Some(a), Some(b)) => (at(a) + at(b)) / 2.0,
                    (Some(a), None) => at(a) + (m.base + m.gap) / 2.0,
                    (None, Some(b)) => at(b) - (m.base + m.gap) / 2.0,
                    (None, None) => it.r,
                };
                glide_firm(&c, &it.props, "R", &mut it.r, to, dur);
                glide_firm(&c, &it.props, "A", &mut it.appear, 0.0, dur);
            }
            self.gone.push(it);
        }
        unsafe { SetTimer(self.hwnd, TIMER_GONE, return_ms(dur), None); }
    }

    pub fn on_gone_timer(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_GONE);
        }
        if let Ok(children) = self.visuals.app_layer.as_ref().unwrap_or(&self.gfx.root).Children() {
            for it in self.gone.drain(..) {
                let _ = children.Remove(&it.slot);
                let _ = children.Remove(&it.dot);
            }
        }
        self.gone.clear();
        for slot in std::mem::take(&mut self.strip.gone) {
            self.drop_slot(&slot);
        }
    }

    /// Shows the icon held down: shaded in liquid glass, drawn in a little in the Windows looks
    /// (as on the taskbar; it springs back when let go).
    fn press(&mut self, i: usize) {
        self.unpress();
        if !crate::motion::soft() {
            if self.cfg.dock_ms() > 0 && !crate::motion::reduced() {
                self.dip(i);
            }
            return;
        }
        let it = &self.items[i];
        let c = &self.gfx.compositor;
        let shade = || -> Result<SpriteVisual> {
            let mask = c.CreateMaskBrush()?;
            mask.SetSource(&c.CreateColorBrushWithColor(color((0, 0, 0, 102)))?)?;
            mask.SetMask(&it.sprite.Brush()?)?;
            let shade = c.CreateSpriteVisual()?;
            shade.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            shade.SetBrush(&mask)?;
            it.sprite.Children()?.InsertAtTop(&shade)?;
            Ok(shade)
        };
        self.pointer.pressed = shade().ok().map(|s| (it.sprite.clone(), s));
    }

    fn dip(&mut self, i: usize) {
        self.pointer.dip = Some(i);
        let c = self.gfx.compositor.clone();
        let (icon_y, _, _) = self.rows();
        let down = icon_y - self.metrics().base * DIP / 2.0;
        let lasts = crate::motion::ms_dock(PRESS_MS);
        if let Some(it) = self.items.get_mut(i) {
            // Quicker down than the spring back up.
            let curve = ((0.0, 0.0), (0.0, 1.0));
            glide_eased(&c, &it.props, "Lift", &mut it.lift, -DIP, lasts, curve);
            glide_eased(&c, &it.props, "Y", &mut it.y, down, lasts, curve);
        }
    }

    fn unpress(&mut self) {
        if let Some((sprite, shade)) = self.pointer.pressed.take() {
            let _ = sprite.Children().and_then(|c| c.Remove(&shade));
        }
        if self.pointer.dip.take().is_some() {
            let mouse = self.pointer.hovering.then_some(self.pointer.mouse.0);
            self.apply(mouse);
        }
    }

    /// "Remove" over an icon dragged off the dock (liquid glass).
    fn remove_tag(&mut self, d: Drag) {
        if !crate::motion::soft() {
            return;
        }
        let m = self.metrics();
        let Some(label) = self.tooltip.label.clone() else { return };
        if !d.remove {
            if self.tooltip.label_for.take().is_some() {
                let _ = label.SetOpacity(0.0);
            }
            return;
        }
        if self.tooltip.label_for.is_none() {
            if let Some(surface) = &self.tooltip.label_surface
                && let Ok((w, h)) = self.gfx.draw_label(surface, crate::lang::t("Remove"), m.s * crate::access::text_scale(), self.cfg.glass().liquid, self.cfg.glass().light)
            {
                let _ = label.SetSize(v2(w, h));
            }
            self.tooltip.label_for = Some("remove".into());
        }
        let _ = label.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
        let size = label.Size().unwrap_or_default();
        let top = (d.pos.1 - m.base / 2.0).clamp(remove_room(m.s), self.rows().0);
        let x = (d.pos.0 - size.X / 2.0).clamp(0.0, (self.win_w - size.X).max(0.0)).round();
        let _ = label.SetOffset(v3(x, (top - 6.0 * m.s - size.Y).max(0.0).round(), 0.0));
        if let Some(a) = &self.tooltip.label_anims {
            let _ = label.SetImplicitAnimations(a);
        }
        let _ = label.SetOpacity(1.0);
    }

    /// Records where each open window's icon sits (see icon_spot).
    fn publish_icon_spots(&self) {
        let spots: Vec<(isize, RECT)> = self
            .items
            .iter()
            .flat_map(|it| it.windows.iter())
            .filter_map(|&w| self.icon_rect_for(w).map(|r| (w.0 as isize, r)))
            .collect();
        ICON_SPOTS.with(|s| s.borrow_mut().insert(self.hwnd.0 as isize, spots));
        let slots = self.items.iter().flat_map(|it| it.windows.iter().map(|w| (w.0 as isize, it.slot.clone()))).collect();
        let icons = LiveIcons { root: self.gfx.root.clone(), scale: self.rail_scale, half: self.metrics().base / 2.0, slots };
        LIVE_ICONS.with(|l| l.borrow_mut().insert(self.hwnd.0 as isize, icons));
    }

    fn schedule_desktop_icons(&mut self) {
        if cfg!(test) || self.previewing_layout || self.visuals.live.is_some() { return; }
        let rail = (self.built && keeps_desktop_clear(&self.cfg)).then(|| self.glass_rect());
        if rail == self.desktop_rail { return; }
        self.desktop_rail = rail;
        // Hears icons being dropped on the desktop (the minimize button watcher's mouse hook).
        if rail.is_some() { crate::premin::start(); }
        unsafe { SetTimer(self.hwnd, TIMER_DESKTOP_ICONS, 750, None); }
    }

    /// Right after an icon may have been dropped on the desktop (Explorer needs a moment to put
    /// it down first).
    pub fn make_room_soon(&self) {
        if self.desktop_rail.is_some() {
            // Explorer puts the icon down at its own pace: look straight away, then a few
            // more times, so one dropped behind the dock is barely seen there.
            self.desktop_soon.set(DESKTOP_SOON.len() as u8);
            unsafe { SetTimer(self.hwnd, TIMER_DESKTOP_ICONS, 30, None); }
        }
    }

    /// Keeps desktop icons out from behind a side dock: when it moves, and every few seconds
    /// after (a file saved to the desktop, an icon dragged under the dock).
    pub fn make_room_on_desktop(&self) {
        let Some(rail) = self.desktop_rail else { return };
        // Slid away (Smart Hide) or behind a full-screen app, it covers nothing.
        let away = self.visibility.tucked || self.visibility.hidden;
        if !away && !self.previewing_layout && self.visuals.live.is_none() {
            crate::desktop_icons::make_room(rail);
        }
        let left = self.desktop_soon.get();
        let next = match left {
            0 => 3000,
            n => { self.desktop_soon.set(n - 1); DESKTOP_SOON[DESKTOP_SOON.len() - n as usize] }
        };
        unsafe { SetTimer(self.hwnd, TIMER_DESKTOP_ICONS, next, None); }
    }

    fn running_spec(&mut self, key: String, w: &WinInfo) -> (ItemSpec, bool) {
        let shell_path = w.aumid_raw.as_ref().map(|a| format!("{APPS_FOLDER}{a}"));
        // A Store app's window can be seen before the app itself is in it (while it loads): all
        // that shows then is the Windows program that frames it, which isn't the app's name and
        // wouldn't open it.
        let by_shell = w.packaged || (shell_path.is_some() && apps::frames_store_apps(&w.exe_raw));
        let launch = if by_shell { shell_path.clone().unwrap_or_default() } else { w.exe_raw.clone() };
        let mut icon_paths = Vec::new();
        // Browser apps can share one executable but register distinct shell icons.
        icon_paths.extend(shell_path.iter().cloned());
        if !w.exe_raw.is_empty() { icon_paths.push(w.exe_raw.clone()); }
        // Let the reader work while the shell looks up the name.
        let pending = awaiting_icon(icon_paths.iter().map(|path| {
            let (revision, image) = self.icons.source(path, true);
            (revision, image.is_some())
        }));
        let name = self
            .windows.names
            .entry(key.clone())
            .or_insert_with(|| {
                if by_shell {
                    shell_path.as_deref().and_then(apps::shell_display_name).unwrap_or_else(|| apps::friendly_name(&w.exe_raw))
                } else {
                    apps::friendly_name(&w.exe_raw)
                }
            })
            .clone();
        let spec = ItemSpec {
            key,
            name,
            launch,
            args: String::new(),
            icon_paths,
            target: Target { exe: Some(w.exe.clone()), aumid: w.aumid.clone(), exe_name: Some(apps::file_name(&w.exe)) },
            pin_index: None,
            bin: false,
        };
        (spec, pending)
    }

    /// Meant to be on screen, but Windows is hiding ("cloaking") the window: it counts as shown,
    /// yet nothing of it appears.
    pub fn cloaked(&self) -> bool {
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
        let mut cloaked = 0u32;
        unsafe {
            !self.visibility.hidden
                && IsWindowVisible(self.hwnd).as_bool()
                && DwmGetWindowAttribute(self.hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok()
                && cloaked != 0
        }
    }

    /// Its visuals were built (it isn't a blank window that Windows wouldn't let it draw in).
    pub fn usable(&self) -> bool {
        self.built
    }

    fn update_fullscreen(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        let previous = self.visibility.fullscreen_owner;
        self.visibility.fullscreen_owner = if !self.cfg.behavior.hide_in_fullscreen {
            HWND::default()
        } else if apps::is_fullscreen(fg, self.monitor) {
            fg
        } else if !previous.is_invalid()
            && unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) } != self.hmon
            && apps::is_fullscreen(previous, self.monitor) {
            previous
        } else {
            HWND::default()
        };
        let hide = !self.visibility.fullscreen_owner.is_invalid();
        if hide != self.visibility.hidden {
            self.visibility.hidden = hide;
            if hide { unsafe { SetTimer(self.hwnd, TIMER_VISIBILITY, 600, None); } }
            // Widgets reading things in the background pause when no dock is showing.
            crate::widgets::set_dock_shown(self.hwnd.0 as isize, !hide && !self.visibility.tucked);
            // Liquid glass starts copying the screen again before the dock shows, and the dock
            // waits for its first new picture (see `finish_reveal`).
            self.sync_liquid();
            if hide {
                self.visibility.reveal_show = false;
                for item in &mut self.items {
                    item.end_bounce();
                }
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            } else if self.visuals.liquid.as_ref().is_some_and(|l| l.stale()) {
                self.visibility.reveal_show = true;
                unsafe {
                    SetTimer(self.hwnd, TIMER_REVEAL, REVEAL_WAIT_MS, None);
                }
            } else {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.sync_alert_bounces();
        }
    }

    // ---------------------------------------------------------------- layout

    /// The on-screen order: item indices, with `None` for the divider between pinned and
    /// running apps. While dragging, the dragged icon is moved to where it would land.
    fn display_order(&self) -> Vec<Slot> {
        let drag = self.pointer.drag.filter(|d| d.active && d.item < self.items.len());
        let mut pinned: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].pin_index.is_some()).collect();
        let mut running: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].pin_index.is_none() && !self.items[i].bin).collect();
        let bin = self.items.iter().position(|it| it.bin);
        if let Some(d) = drag {
            let was_pinned = self.items[d.item].pin_index.is_some();
            match d.target {
                Some(k) if !d.remove => {
                    pinned.retain(|&i| i != d.item);
                    running.retain(|&i| i != d.item);
                    pinned.insert(k.min(pinned.len()), d.item);
                }
                _ if was_pinned && d.group.is_none() => pinned.retain(|&i| i != d.item),
                _ => {}
            }
        }
        let gap = self.pointer.file_drop.and_then(|f| f.gap);
        crate::filedrop::arrange(pinned, running, bin, gap)
    }

    /// The dock corners' radius in pixels: at most half the dock's height (a pill).
    fn corner_px(&self, m: &Metrics) -> f32 {
        (self.cfg.layout.corner_radius * m.s).min(m.plate_h / 2.0)
    }

    /// Room at each end of the apps: the padding, or more when the corners are so round that
    /// the first and last icons would poke out of them.
    fn side_pad(&self, m: &Metrics) -> f32 {
        let r = self.corner_px(m);
        // How round the icons' own corners are, as a share of their size.
        let own = match IconShape::from_setting(&self.cfg.appearance.icon_shape) {
            IconShape::Circle => 0.5,
            IconShape::Squircle | IconShape::Rounded => 0.225,
            IconShape::Hexagon => 0.25,
            _ => 0.1,
        };
        let ri = own * m.base;
        // The icon's corner circle must sit inside the dock's, with a little air between.
        let dy = r - m.pad - ri;
        if dy <= 0.0 {
            return m.pad;
        }
        let room = (r - ri - 2.0 * m.s).max(0.0);
        let px = r - ri - (room * room - dy * dy).max(0.0).sqrt();
        m.pad.max(px.ceil())
    }

    /// Positions every icon. Icons near the cursor grow and the row widens so the icon under it stays put.
    // Keep all islands on a short screen and invert the same scale for input.
    fn fit_rail(&mut self) {
        if !self.cfg.layout.dock_edge.side() {
            self.share_room();
            return;
        }
        let m = self.metrics();
        let physical = self.win_w * self.rail_scale;
        let apps = self.display_order().iter().map(|k| match k {
            Slot::Item(_) | Slot::Gap => m.base + m.gap,
            _ => 2.*m.s + m.gap,
        }).sum::<f32>().max(m.base);
        let gap = crate::widgets::px(self.cfg.layout.pill_spacing,m.s);
        let needed = apps + 2.*(self.side_pad(&m)+m.pad) + self.status_width()+gap
            + self.strip.slots.iter().map(|w|w.state.w+gap).sum::<f32>() + 4.*m.s;
        let scale = (physical/needed.max(1.)).clamp(0.01,1.);
        if (scale-self.rail_scale).abs()<0.0001 { return; }
        let depth = self.depth() as f32;
        let mut matrix = axis_matrix(self.cfg.layout.dock_edge,depth,false);
        matrix.M12 *= scale;
        matrix.M21 *= scale;
        matrix.M41 = if self.cfg.layout.dock_edge==config::Edge::Left {depth*scale} else {depth*(1.-scale)};
        if self.gfx.orient_dock(matrix).is_ok() {
            pour::turn(self.hwnd, &matrix);
            self.rail_scale = scale;
            self.win_w = physical/scale;
            self.rail_for_glass();
        }
    }

    /// How much room the widgets have left and right of the apps with the apps in the middle of
    /// the screen, and the gap between them.
    pub(super) fn widget_room(&self) -> ([f32; 2], f32) {
        let m = self.metrics();
        let order = self.display_order();
        let icons: f32 = order.iter().map(|k| if matches!(k, Slot::Item(_) | Slot::Gap) { m.base } else { (m.s * 2.0).round() }).sum();
        let apps = (icons + m.gap * order.len().saturating_sub(1) as f32).max(m.base) + 2.0 * self.side_pad(&m);
        let gap = crate::widgets::px(self.cfg.layout.pill_spacing, m.s);
        let tray = self.status_width();
        // (With room for the icons to grow under the mouse, so nothing's pushed off the screen then.)
        let mut x = 0.0;
        let centers: Vec<f32> = order.iter().filter_map(|k| {
            let icon = matches!(k, Slot::Item(_) | Slot::Gap);
            let w = if icon { m.base } else { (m.s * 2.0).round() };
            x += w + m.gap;
            icon.then_some(x - m.gap - w / 2.0)
        }).collect();
        let grows = room_to_grow(most_growth(&centers, m.base, self.cfg.layout.magnify_range * (m.base + m.gap), m.mag), self.win_w);
        let beside = (self.win_w - 2.0 * m.pad - apps - grows) / 2.0;
        ([beside, beside - if tray > 0.0 { tray + gap } else { 0.0 }], gap)
    }

    fn compute(&self, mouse: Option<f32>) -> Layout {
        let m = self.metrics();
        let sep_w = (m.s * 2.0).round();
        let kinds = self.display_order();
        let n = kinds.len();
        let rest_w: Vec<f32> = kinds.iter().map(|k| if matches!(k, Slot::Item(_) | Slot::Gap) { m.base } else { sep_w }).collect();
        let total_rest = rest_w.iter().sum::<f32>() + m.gap * (n.saturating_sub(1)) as f32;
        // The status area (clock, tray) follows the apps at the right end.
        // The apps stay centred on the screen; the status island sits to their right
        // (shifted left only if it wouldn't fit).
        let ratio = self.visuals.live.map_or(1., |live| widget_scale(&self.cfg, &m) / live.widget_scale);
        let extra = self.status_width() * ratio;
        let pill_gap = crate::widgets::px(self.cfg.layout.pill_spacing, m.s);
        let status_gap = if extra > 0.0 { pill_gap } else { 0.0 };
        let side = self.side_pad(&m);
        // The widgets, on their own glass each side of the apps. Everything stays centred;
        // what doesn't fit slides along, then gets narrower, then is left out (`widgets::fit`).
        let strip_items = |strip: crate::widgets::Strip| -> Vec<crate::widgets::StripItem> {
            self.strip.slots
                .iter()
                .filter(|w| w.strip == strip && self.strip.out != Some(w.n))
                .map(|w| crate::widgets::StripItem { id: w.widget.id(), want: w.state.w * ratio, min: w.state.w * ratio })
                .collect()
        };
        let (placed_l, placed_r, shift) = crate::widgets::fit(
            &strip_items(crate::widgets::Strip::Left),
            &strip_items(crate::widgets::Strip::Right),
            total_rest.max(m.base) + 2.0 * side,
            extra,
            pill_gap,
            self.win_w - 2.0 * m.pad,
        );
        let center = (self.win_w - total_rest.max(m.base)) / 2.0 + shift;
        let center = if self.visuals.live.is_some() { center } else { center.round() };
        let left_w: f32 = placed_l.iter().map(|p| p.w + pill_gap).sum();
        let right_w: f32 = placed_r.iter().map(|p| p.w + pill_gap).sum();
        let start = side + left_w + m.pad;
        let end = self.win_w - m.pad - side - right_w - status_gap - extra - total_rest.max(m.base);
        // Hold the opposite edge in screen pixels, including when dragging an
        // inner grip or when the rail scales to fit a short display.
        let mut center = center;
        if self.cfg.layout.dock_edge.side()
            && let Some(Held::Resize { i, left, anchor, .. }) = self.strip.held
            && let Some(slot) = self.strip.slots.get(i)
        {
            let id = slot.widget.id();
            let offset = match slot.strip {
                crate::widgets::Strip::Left => placed_l.iter().find(|p| p.id == id).map(|p| -side - p.x - p.w),
                crate::widgets::Strip::Right => placed_r.iter().find(|p| p.id == id).map(|p| total_rest.max(m.base) + side + p.x),
            };
            if let Some(offset) = offset {
                center = anchor / self.rail_scale - offset - if left { slot.state.w } else { 0. };
            }
        }
        let x0 = if start <= end {center.clamp(start,end)} else {center};
        let mut rest_start = Vec::with_capacity(n);
        let mut x = 0.0;
        for w in &rest_w {
            rest_start.push(x);
            x += w + m.gap;
        }
        let range = self.cfg.layout.magnify_range * (m.base + m.gap);
        // Past the last app (over the clock and tray) the magnification dies away quickly,
        // so the last icon doesn't grow while you're using the tray.
        let apps_end = x0 + total_rest;
        // (Likewise before the first app, over the widgets there.)
        let mouse_mag = mouse.map(|mx| {
            if (extra > 0.0 || right_w > 0.0) && mx > apps_end {
                mx + 4.0 * (mx - apps_end)
            } else if left_w > 0.0 && mx < x0 {
                mx - 4.0 * (x0 - mx)
            } else {
                mx
            }
        });
        // On a dock so full that there's no room for it, the icons grow less.
        let mag = if self.cfg.layout.dock_edge.side() { m.mag } else {
            let centers: Vec<f32> = kinds.iter().zip(&rest_start).filter(|(k, _)| matches!(k, Slot::Item(_) | Slot::Gap)).map(|(_, x)| x + m.base / 2.0).collect();
            fitting_mag(m.mag, most_growth(&centers, m.base, range, m.mag), end - start)
        };
        let scales: Vec<f32> = kinds
            .iter()
            .enumerate()
            .map(|(i, k)| match (k, mouse_mag) {
                (Slot::Item(_) | Slot::Gap, Some(mx)) => {
                    grown(mx - (x0 + rest_start[i] + m.base / 2.0), range, mag)
                }
                _ => 1.0,
            })
            .collect();
        let mag_w: Vec<f32> = rest_w.iter().zip(&scales).map(|(w, s)| w * s).collect();
        let mut mag_start = Vec::with_capacity(n);
        let mut x = 0.0;
        for w in &mag_w {
            mag_start.push(x);
            x += w + m.gap;
        }
        let total_mag = mag_w.iter().sum::<f32>() + m.gap * (n.saturating_sub(1)) as f32;
        let x0m = match mouse {
            None => x0,
            Some(mx) => {
                let u = mx - x0;
                let mapped = if n == 0 || u <= 0.0 {
                    u
                } else if u >= total_rest {
                    total_mag + (u - total_rest)
                } else {
                    let i = (0..n).rev().find(|&i| rest_start[i] <= u).unwrap_or(0);
                    mag_start[i] + (u - rest_start[i]) * (mag_w[i] + m.gap) / (rest_w[i] + m.gap)
                };
                mx - mapped
            }
        };
        let max_left = end - (total_mag - total_rest);
        let x0m = if max_left >= start { x0m.clamp(start, max_left) } else { x0m };
        let plate_right = x0m + total_mag.max(m.base) + side;
        // Left widgets grow leftward from the plate, right ones rightward; a widget left out
        // (no room) has no place (NaN).
        let widget_left = self
            .strip.slots
            .iter()
            .map(|w| {
                let id = w.widget.id();
                match w.strip {
                    crate::widgets::Strip::Left => placed_l.iter().find(|p| p.id == id).map(|p| x0m - side - p.x - p.w),
                    crate::widgets::Strip::Right => placed_r.iter().find(|p| p.id == id).map(|p| plate_right + p.x),
                }
                .unwrap_or(f32::NAN)
            })
            .collect();
        let mut layout = Layout {
            left: x0m - side,
            right: plate_right,
            outer_right: plate_right + right_w + status_gap + extra,
            centers: vec![self.pointer.drag.map_or(0.0, |d| d.pos.0); self.items.len()],
            scales: vec![1.0; self.items.len()],
            sep_x: None,
            bin_sep_x: None,
            status_left: plate_right + right_w + status_gap,
            widget_left,
            outer_left: x0m - side - left_w,
        };
        for (i, k) in kinds.iter().enumerate() {
            let center = x0m + mag_start[i] + mag_w[i] / 2.0;
            match k {
                Slot::Item(item) => {
                    layout.centers[*item] = center;
                    layout.scales[*item] = scales[i];
                }
                Slot::Divider => layout.sep_x = Some(center),
                Slot::BinDivider => layout.bin_sep_x = Some(center),
                Slot::Gap => {}
            }
        }
        layout
    }

    /// Feeds the layout to the compositor. Resting positions glide when they change (apps
    /// opening, reordering); magnified positions are written directly on every mouse move and
    /// blended in by the hover amount H, which itself glides once on enter and once on leave.
    fn apply(&mut self, mouse: Option<f32>) {
        self.apply_after(mouse, 0);
    }

    fn apply_shrink(&mut self) {
        let delay = self.visibility.shrink_delay;
        if delay > 0 {
            self.apply_after(None, if self.visibility.tucked { 0 } else { delay });
        }
    }

    fn apply_after(&mut self, mouse: Option<f32>, delay: u32) {
        self.visibility.shrink_delay = 0;
        self.visuals.laid_for = mouse;
        if delay > 0 {
            // The row may have grown while only the edge strip was showing.
            self.visuals.region_last.set(Some((self.layout.outer_left, self.layout.outer_right)));
            self.set_rest_region();
        }
        let l = self.compute(mouse);
        let rest = if mouse.is_some() { self.compute(None) } else { l.clone() };
        let slots = &self.strip.slots;
        let along = !self.cfg.layout.dock_edge.side() && self.visuals.live.is_none();
        let mut window = RECT::default();
        let glass = (along && unsafe { GetWindowRect(self.hwnd, &mut window) }.is_ok()).then(|| {
            let m = self.metrics();
            let (a, b) = (crate::gfx::screen_x(self.hwnd, &window, rest.outer_left as i32), crate::gfx::screen_x(self.hwnd, &window, rest.outer_right as i32));
            RECT { left: a.min(b), top: window.top + (m.win_h - m.plate_h) as i32, right: a.max(b), bottom: window.top + m.win_h as i32 }
        });
        crate::calendar::desktop::dock_shows(self.hwnd, glass);
        crate::widgets::left_out(self.hwnd.0 as isize, (!slots.is_empty()).then(|| slots.iter().zip(&rest.widget_left).filter(|(w, x)| x.is_nan() && self.strip.out != Some(w.n)).map(|(w, _)| w.widget.id()).collect()));
        let m = self.metrics();
        let (mut icon_y, _, _) = self.rows();
        // The sprite scales around the bottom center of its original slot.
        if let Some(live) = self.visuals.live { icon_y += m.base - live.original.base; }
        let Some(g) = self.visuals.g.clone() else { return };
        let c = self.gfx.compositor.clone();
        // Resizing a widget: everything follows the mouse exactly (see `glide`).
        // A replacement scene has no previous positions to animate from.
        let dur = if self.visuals.assembling || self.visuals.live.is_some() { 0 } else { self.cfg.dock_ms() };
        // Changing the row also changes the magnification offsets under a stationary mouse.
        // Glide both parts of the position then. Ordinary pointer moves still track directly.
        let row_changed = self.layout.centers.len() != l.centers.len();
        let now = std::time::Instant::now();
        if dur == 0 || crate::widgets::resize_held() || self.pointer.drag.is_some() {
            self.visuals.row_until = None;
        } else if row_changed {
            self.visuals.row_until = mouse.map(|_| now + std::time::Duration::from_millis(return_ms(dur).into()));
        }
        let tracking = self.visuals.row_until.filter(|until| now < *until && mouse.is_some());
        let retarget = tracking.is_some() && !self.layout.same(&l);
        let firm = |p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32| {
            glide_on(&c, p, name, last, v, dur, firm_spring(), delay);
        };
        let magnify = |p: &CompositionPropertySet, name: &str, v: f32| {
            if let Some(until) = tracking {
                let mut last = f32::NAN;
                if row_changed {
                    glide_firm(&c, p, name, &mut last, v, dur);
                } else if retarget {
                    // Start at the visible offset. Finish by the same deadline, even on a long sweep.
                    let left = (until - now).as_millis().clamp(1, 100) as u32;
                    glide_eased(&c, p, name, &mut last, v, left, ((0.2, 0.8), (0.25, 1.0)));
                }
            } else {
                set(p, name, v);
            }
        };
        let anims = self.visuals.anims.clone();
        let drag = self.pointer.drag.filter(|d| d.active);
        let previewing_folder = self.pointer.folder_preview.is_some();
        let bin_target = self.pointer.file_drop.is_some_and(|f| f.bin);

        // The magnification swells in and out gently (an even ease, a bit longer than the other
        // animations): coming onto the dock from above or below, straight onto an icon, it
        // would otherwise jump to full size at once.
        if dur > 0 && (self.visuals.h - if mouse.is_some() { 1.0 } else { 0.0 }).abs() >= 0.01 {
            let on = mouse.is_some();
            let swell = swell_ms(self.cfg.animation.animation_ms as f32, self.cfg.animation.anim_speed, on);
            let curve = if on { ((0.3, 0.0), (0.2, 1.0)) } else { ((0.4, 0.0), (0.3, 1.0)) };
            glide_eased(&c, &g, "H", &mut self.visuals.h, if on { 1.0 } else { 0.0 }, swell, curve);
        } else {
            glide(&c, &g, "H", &mut self.visuals.h, if mouse.is_some() { 1.0 } else { 0.0 }, dur);
        }

        for (i, it) in self.items.iter_mut().enumerate() {
            let p = &it.props;
            if let Some(d) = drag.filter(|d| d.item == i) {
                // The folder preview already contains the dragged icon. Hide the separate
                // ghost so it doesn't obscure the folder artwork under the pointer.
                snap(p, "R", &mut it.r, d.pos.0);
                set(p, "C", 0.0);
                let room = if d.remove && crate::motion::soft() { remove_room(m.s) } else { 0.0 };
                snap(p, "Y", &mut it.y, (d.pos.1 - m.base / 2.0).clamp(room, icon_y));
                snap(p, "Lift", &mut it.lift, 0.08);
                let _ = it.slot.SetOpacity(if previewing_folder { 0.0 } else if d.remove && !crate::motion::soft() { 0.4 } else { 1.0 });
                continue;
            }
            if it.fresh {
                // Grow from inside the previous plate and follow its edges without overshoot.
                it.fresh = false;
                let inset = (m.base * 0.5).min(((self.visuals.pr - self.visuals.pl) * 0.5).max(0.0));
                let lo = self.visuals.pl + inset;
                let start = rest.centers[i].clamp(lo, (self.visuals.pr - inset).max(lo));
                snap(p, "R", &mut it.r, start);
                set(p, "C", l.centers[i] - rest.centers[i]);
                glide_firm(&c, p, "A", &mut it.appear, 1.0, dur);
                if let Some(a) = anims.as_ref().filter(|_| !self.visuals.covered) {
                    let _ = it.slot.SetImplicitAnimations(a);
                    let _ = it.dot.SetImplicitAnimations(a);
                }
            }
            firm(p, "R", &mut it.r, rest.centers[i]);
            if mouse.is_some() {
                magnify(p, "C", l.centers[i] - rest.centers[i]);
                magnify(p, "S", l.scales[i]);
            }
            let down = if self.pointer.dip == Some(i) { DIP } else { 0.0 };
            glide(&c, p, "Y", &mut it.y, icon_y - m.base * down / 2.0, dur);
            // Files held over the Recycle Bin: it rises a little to take them.
            let lift = if it.bin && bin_target || drag.is_some_and(|d| d.group == Some(i)) { 0.12 } else { -down };
            glide(&c, p, "Lift", &mut it.lift, lift, dur);
        }

        let lines = [
            (self.visuals.separator.clone(), l.sep_x, rest.sep_x, "SR", "SC", &mut self.visuals.sr, &mut self.visuals.sep_visible),
            (self.visuals.bin_separator.clone(), l.bin_sep_x, rest.bin_sep_x, "SR2", "SC2", &mut self.visuals.sr2, &mut self.visuals.sep2_visible),
        ];
        for (sep, at, rest_at, r_name, c_name, sr, visible) in lines {
            let Some(sep) = sep else { continue };
            match (at, rest_at) {
                (Some(x), Some(rx)) => {
                    if *visible {
                        firm(&g, r_name, sr, rx);
                    } else {
                        snap(&g, r_name, sr, rx);
                    }
                    if mouse.is_some() || !*visible {
                        magnify(&g, c_name, x - rx);
                    }
                    *visible = true;
                    let _ = sep.SetOpacity(1.0);
                }
                _ => {
                    *visible = false;
                    let _ = sep.SetOpacity(0.0);
                }
            }
        }

        let joined = self.cfg.layout.pill_spacing == 0.0;
        // In the joined layout, the section edges and the shared plate settle on the same curve.
        // So do they when an app comes or goes: a springier edge would run into the apps' glass.
        let glide_section = |name: &str, last: &mut f32, v: f32| {
            if joined || row_changed { firm(&g, name, last, v); } else { glide(&c, &g, name, last, v, dur); }
        };
        let live = self.visuals.live.is_some();
        let align = |x: f32| if live { x } else { x.round() };
        let mut regained = false;
        for (i, w) in self.strip.slots.iter_mut().enumerate() {
            let (Some(&rest_l), Some(&mag_l)) = (rest.widget_left.get(i), l.widget_left.get(i)) else { continue };
            // No room for it on the screen: hidden until there is.
            let room = !rest_l.is_nan();
            let moving = matches!(self.strip.held, Some(Held::Move { n, .. }) if n == w.n);
            regained |= room && !w.room && w.widget.lively();
            w.room = room;
            let _ = w.island.SetIsVisible(room && !(joined && moving));
            for v in w.content() {
                let _ = v.SetIsVisible(room);
            }
            if !room {
                continue;
            }
            if joined {
                let inner_right = w.strip == crate::widgets::Strip::Left;
                set(&g, &format!("W{}J", w.n), if inner_right { 1.0 } else { 0.0 });
            }
            if w.rest_l.is_nan() {
                snap(&g, &w.left_name(), &mut w.rest_l, align(rest_l));
            } else {
                glide_section(&w.left_name(), &mut w.rest_l, align(rest_l));
            }
            if mouse.is_some() {
                magnify(&g, &w.mag_name(), mag_l - align(rest_l));
            }
        }
        self.pin_moving();
        // The clock and tray are small and crisp: on whole screen pixels, also on a shrunken rail.
        let density = self.status_density();
        let sharp = |x: f32| if live { x } else { crate::gfx::whole_pixel(x, density) };
        if let Some(st) = self.status.as_mut() {
            if st.tl.is_nan() {
                snap(&g, "TL", &mut st.tl, sharp(rest.status_left));
            } else {
                glide_section("TL", &mut st.tl, sharp(rest.status_left));
            }
            if mouse.is_some() {
                magnify(&g, "TM", sharp(l.status_left) - sharp(rest.status_left));
            }
        }
        let (left,right)=self.search.bar.filter(|_|self.search.whole && !self.search.squash).map(|(l,r)|(l as f32,r as f32)).unwrap_or_else(||rest.plate_edges(joined));
        firm(&g, "L", &mut self.visuals.pl, align(left));
        firm(&g, "R", &mut self.visuals.pr, align(right));
        if mouse.is_some() {
            let (mag_left, mag_right) = l.plate_edges(joined);
            magnify(&g, "ML", mag_left - left.round());
            magnify(&g, "MR", mag_right - right.round());
        }
        self.layout = l;
        if regained {
            // It stood still while there was no room for it: it goes on from now.
            self.look_again(1);
        }
        // Pills that came, moved or resized while search is open stay inside the dock.
        if self.search.bar.is_some() { self.follow_squash(); }
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let m = self.metrics();
        let l = &self.layout;
        (0..self.items.len()).find(|&i| {
            let (c, s) = (l.centers[i], l.scales[i]);
            (x - c).abs() <= m.base * s / 2.0 + m.gap / 2.0 && y >= m.win_h - m.pad - m.base * s - m.gap
        })
    }

    fn update_label(&mut self) {
        if self.cfg.layout.dock_edge.side() { return; }
        // (Dragging an icon off, "Remove" has the label: see `remove_tag`.)
        if crate::motion::soft() && self.pointer.drag.is_some_and(|d| d.active) { return; }
        let Some(label) = self.tooltip.label.clone() else { return };
        // The previews show the app's windows with their titles, so the name label steps aside.
        let m = self.metrics();
        // A panel or menu opened from the dock (calendar, hidden icons, a tray icon's menu…) is what you're
        // looking at now: no labels behind it.
        let panel_open = crate::calendar::is_open() || crate::overflow::is_open() || crate::quick::is_open() || crate::menu::is_open();
        let busy = matches!(self.strip.held, Some(Held::Move { .. } | Held::Resize { .. }));
        let active = self.pointer.hovering && !self.preview_visible() && !panel_open && !busy;
        // (identity, text, centre x, top of what it labels)
        let target = if !active {
            None
        } else if let Some(i) = self.hit(self.pointer.mouse.0, self.pointer.mouse.1).filter(|_| self.cfg.labels.show_labels) {
            let it = &self.items[i];
            // On one line with the widgets' and clock's labels, unless the icon is magnified above it.
            let icon_top = m.win_h - m.pad - m.base * self.layout.scales[i];
            Some((format!("app:{}",it.key), it.name.clone(), self.layout.centers[i], icon_top.min(m.win_h - m.plate_h + 4.0 * m.s)))
        } else if let Some((i, Some(z))) = self.widget_at(self.pointer.mouse.0, self.pointer.mouse.1).filter(|_|self.cfg.labels.show_widget_labels) {
            self.widget_tip(i, z).map(|(key, tip, cx)| (key, tip, cx, m.win_h - m.plate_h + 4.0 * m.s))
        } else if let Some(z) = self.status_zone(self.pointer.mouse.0, self.pointer.mouse.1).filter(|_|self.cfg.labels.show_status_labels) {
            let tip = self.zone_tip(z);
            (!tip.is_empty()).then(|| (format!("status:{z}:{tip}"), tip, self.zone_center(z), m.win_h - m.plate_h + 4.0 * m.s))
        } else {
            None
        };
        let Some((key, text, cx, top)) = target else {
            self.tooltip.tip_wait = None;
            let _ = label.SetOpacity(0.0);
            return;
        };
        // After the first label, the others in the same group appear immediately.
        let (kind,delay)=if key.starts_with("widget:"){("widget:",self.cfg.labels.widget_label_delay_ms)}
            else if key.starts_with("app:"){("app:",self.cfg.labels.app_label_delay_ms)}
            else{("status:",self.cfg.labels.tip_delay_ms)};
        if delay>0 {
            let showing=self.tooltip.label_for.as_ref().is_some_and(|k|k.starts_with(kind)) && label.Opacity().unwrap_or(0.)>0.01;
            if !showing {
                // Waiting on the icon, not its text (a volume change mustn't restart the wait).
                let zone = if kind=="app:"{key.clone()}else{key.splitn(3, ':').take(2).collect::<Vec<_>>().join(":")};
                let waited = self.tooltip.tip_wait.as_ref().filter(|(k, _)| *k == zone).map(|(_, t)| t.elapsed().as_millis() as u32);
                match waited {
                    Some(ms) if ms + 10 >= delay => {}
                    Some(ms) => {
                        unsafe {
                            SetTimer(self.hwnd, TIMER_TIP, delay - ms, None);
                        }
                        return;
                    }
                    None => {
                        self.tooltip.tip_wait = Some((zone, std::time::Instant::now()));
                        let _ = label.SetOpacity(0.0);
                        unsafe {
                            SetTimer(self.hwnd, TIMER_TIP, delay, None);
                        }
                        return;
                    }
                }
            }
        } else {
            self.tooltip.tip_wait = None;
        }
        if self.tooltip.label_for.as_ref() != Some(&key) {
            let first_show = self.tooltip.label_for.is_none() || label.Opacity().unwrap_or(0.0) < 0.01;
            if let Some(surface) = &self.tooltip.label_surface {
                if let Ok((w, h)) = self.gfx.draw_label(surface, &text, m.s * crate::access::text_scale(), self.cfg.glass().liquid, self.cfg.glass().light) {
                    let _ = label.SetSize(v2(w, h));
                }
            }
            self.tooltip.label_for = Some(key);
            if first_show {
                // Appear in place rather than sliding in from the previous position.
                let _ = label.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
                self.position_label(cx, top);
                if let Some(a) = &self.tooltip.label_anims {
                    let _ = label.SetImplicitAnimations(a);
                }
                let _ = label.SetOpacity(1.0);
                return;
            }
        }
        self.position_label(cx, top);
        let _ = label.SetOpacity(1.0);
    }

    /// The wait for a status-area label is over.
    pub fn on_tip_timer(&mut self) {
        self.update_label();
    }

    /// Puts the label centred above `cx`, ending a little above `top`.
    fn position_label(&self, cx: f32, top: f32) {
        let Some(label) = &self.tooltip.label else { return };
        let m = self.metrics();
        let sz = label.Size().unwrap_or_default();
        let x = (cx - sz.X / 2.0).clamp(0.0, (self.win_w - sz.X).max(0.0)).round();
        let y = (top - 8.0 * m.s - sz.Y).max(0.0).round();
        let _ = label.SetOffset(v3(x, y, 0.0));
        // Labels show only while the mouse is on the dock: make room for this one.
        if !self.visibility.tucked {
            self.set_hover_region_with(Some((x - 2.0, x + sz.X + 2.0)));
        }
    }

    // ---------------------------------------------------------------- input regions

    fn margin_px(&self) -> f32 {
        (self.cfg.layout.bottom_margin * self.scale).round()
    }

    fn hold_to_edge(&self, depth: i32) -> Result<()> {
        let along = match self.cfg.layout.dock_edge {
            config::Edge::Bottom => (0.0, 1.0),
            config::Edge::Right => (1.0, 0.0),
            config::Edge::Left => (0.0, 0.0),
        };
        self.gfx.anchor(along, depth as f32)
    }

    /// The window is about to be resized. Its region is measured from the window's own corner
    /// and would cut what's on screen until the new one is set.
    fn let_go_of_region(&self) {
        unsafe { SetWindowRgn(self.hwnd, HRGN::default(), false) };
    }

    /// At rest only the dock background takes mouse clicks; everything around it is click-through.
    /// With auto-hide, the gap below the dock is included; when hidden, only a thin strip
    /// along the bottom edge remains, to catch the mouse.
    /// The region is a plain rectangle: Windows cuts a window's region with hard, stepped edges,
    /// so a rounded one would chop the glass's smooth corners. (Only the few clear pixels in each
    /// corner take clicks they otherwise wouldn't.)
    fn install_region(&self, region: HRGN) {
        #[cfg(test)]
        self.visuals.region_updates.set(self.visuals.region_updates.get() + 1);
        unsafe {
            let old = CreateRectRgn(0,0,0,0);
            let same = GetWindowRgn(self.hwnd, old).0 > 0 && EqualRgn(old, region).as_bool();
            let _ = DeleteObject(HGDIOBJ(old.0));
            if same || SetWindowRgn(self.hwnd, region, false) == 0 {
                let _ = DeleteObject(HGDIOBJ(region.0));
            } else if let Some(liquid) = &self.visuals.liquid {
                // The glass copies only what the region shows.
                liquid.cover();
            }
        }
    }

    // Keep the plate in place. Fade just the foreground. The side pills, if search hides them,
    // are squashed into the plate, and come back out of it.
    pub(crate) fn search_visible(&mut self, bar: Option<RECT>) {
        let opening=bar.is_some();
        // A wider field needs the plate to grow and the neighbouring pills to move away.
        let whole=if let Some(r)=bar{
            self.cfg.search.whole_dock || r.right-r.left > (self.rest.right-self.rest.left).round() as i32 + 1
        }else{self.search.whole};
        let squash=if opening{
            whole && self.cfg.dock_ms()>0 && !crate::motion::reduced() && !self.cfg.layout.dock_edge.side()
        }else{self.search.squash};
        let last=self.search.bar;
        self.search.whole=opening && whole;
        self.search.squash=squash;
        self.search.bar=bar.map(|r|{
            let mut wr=RECT::default();
            unsafe{let _=GetWindowRect(self.hwnd,&mut wr);}
            let shift=self.rest_offset().X.round() as i32;
            let (a,b)=(crate::gfx::local_x(self.hwnd,&wr,r.left),crate::gfx::local_x(self.hwnd,&wr,r.right));
            (a.min(b)-shift,a.max(b)-shift)
        });
        if opening{self.hide_preview();self.on_mouse_leave();self.untuck();}
        self.apply(None);
        if squash && let Some(bar)=self.search.bar.or(last){self.squash_pills(bar,opening);}
        let layer=if whole && !squash{&self.visuals.scene}else{&self.visuals.app_layer};
        if let Some(layer)=layer{
            let alpha=if opening{0.}else{1.};
            if crate::morph::fade_search(&self.gfx.compositor,layer,alpha).is_err(){let _=layer.SetOpacity(alpha);}
        }
        if !opening{self.search.squash=false;}
        self.sync_alert_bounces();
        if !opening{self.schedule_tuck();}
        self.set_rest_region();
    }

    fn set_rest_region(&self) {
        self.set_rest_region_over(None);
    }

    /// The ends of the dock the window has to show: where the glass is going, and until it gets
    /// there, where it was. The window's region cuts what's drawn with a hard edge, so it only
    /// ever shrinks once everything stands still, whatever made the dock narrower.
    fn region_span(&self) -> (f32, f32) {
        let now = (self.rest.outer_left, self.rest.outer_right);
        let time = std::time::Instant::now();
        let mut held = self.visuals.region_held.get().filter(|h| time < h.2);
        if let Some(was) = self.visuals.region_last.replace(Some(now))
            && self.cfg.dock_ms() > 0
            && (was.0 < now.0 - 0.5 || was.1 > now.1 + 0.5)
        {
            let (a, b) = held.map_or(was, |h| (h.0.min(was.0), h.1.max(was.1)));
            held = Some((a, b, time + std::time::Duration::from_millis(return_ms(self.cfg.dock_ms()).into())));
        }
        self.visuals.region_held.set(held);
        let Some((a, b, until)) = held else { return now };
        unsafe { SetTimer(self.hwnd, TIMER_REGION, until.saturating_duration_since(time).as_millis() as u32 + 20, None); }
        (now.0.min(a), now.1.max(b))
    }

    /// Like `set_rest_region`, also keeping `span` (outer left and right edges, dock pixels)
    /// inside, so glass still gliding in from there isn't cut off.
    fn set_rest_region_over(&self, span: Option<(f32, f32)>) {
        let m = self.metrics();
        let mut l = self.rest.clone();
        if !self.visibility.tucked {
            (l.outer_left, l.outer_right) = self.region_span();
        }
        if let Some((a, b)) = span {
            l.outer_left = l.outer_left.min(a);
            l.outer_right = l.outer_right.max(b);
        }
        let l = &l;
        let bottom = (m.win_h + self.margin_px()) as i32;
        // A few pixels of room around the glass: its outline sits on its very edge, and a region
        // cut exactly there shaves the line off (only the rounded corners would be left). The
        // room follows the dock's small burn-in drift (OLED care), which moves the glass.
        let pad = (2.0 * m.s).ceil();
        let drift = self.rest_offset();
        let top = (m.win_h - m.plate_h - pad + drift.Y).max(0.0) as i32;
        let (left, right) = if self.widget_wide() { (0, self.win_w as i32) } else { ((l.outer_left - pad + drift.X).floor() as i32, (l.outer_right + pad + drift.X).ceil() as i32) };
        let (left,right)=if let Some((x,y))=self.search.bar{
            (left.min(x-pad as i32),right.max(y+pad as i32))
        }else{(left,right)};
        // On their way into the dock or out of it, the pills and the dock's ends go a little past
        // all this.
        let (left, top, right, below) = match self.squash_left() {
            Some(ms) if !self.visibility.tucked => {
                unsafe { SetTimer(self.hwnd, TIMER_REGION, ms + 20, None); }
                let room = (16.0 * m.s).ceil() as i32;
                (left - room, (top - room).max(0), right + room, (room / 2).min(self.margin_px() as i32))
            }
            _ => (left, top, right, 0),
        };
        let area = if self.visibility.tucked {
            self.edge_strip(l)
        } else if self.visuals.leaving.is_some() {
            // The dock as it was is still up over the new one, and may be the larger of the
            // two: nothing is cut while it is. (`faded` asks for the region once it's gone.)
            RECT { left: 0, top: 0, right: self.win_w as i32, bottom }
        } else {
            RECT { left, top, right, bottom: if self.cfg.behavior.auto_hide { bottom } else { m.win_h as i32 + below } }
        };
        unsafe {
            let area = self.physical(area);
            let rgn = CreateRectRgn(area.left, area.top, area.right, area.bottom);
            self.install_region(rgn);
        }
    }

    /// The strip along the screen edge that brings the hidden dock back, for a dock laid out as `l`.
    fn edge_strip(&self, l: &Layout) -> RECT {
        let m = self.metrics();
        let bottom = (m.win_h + self.margin_px()) as i32;
        let strip = (3.0 * m.s).round().max(2.0) as i32 + self.margin_px() as i32;
        RECT { left: l.outer_left.round() as i32, top: bottom - strip, right: l.outer_right.round() as i32, bottom }
    }

    // ---------------------------------------------------------------- auto-hide

    /// Whether the mouse goes through the whole dock to the windows below. The window's region
    /// can't do this during the slide away: it also cuts what is drawn, and the dock is still in view.
    fn set_click_through(&self, on: bool) {
        let through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let new = if on { ex | through } else { ex & !through };
            if new != ex {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new);
            }
        }
    }

    /// The slide away is over, or the dock is coming back: it takes the mouse again.
    fn end_slide(&mut self) {
        if self.visibility.sliding_until.take().is_some() {
            self.set_click_through(false);
        }
    }

    /// The mouse is on the strip at the screen edge that brings the hidden dock back.
    fn mouse_at_edge(&self) -> bool {
        let (mut wr, mut pt) = (RECT::default(), POINT::default());
        if unsafe { GetWindowRect(self.hwnd, &mut wr).is_err() || GetCursorPos(&mut pt).is_err() } {
            return false;
        }
        let r = self.screen_rect(wr, self.edge_strip(&self.rest));
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    }

    /// While the dock slides away the mouse goes through it, so nothing tells the dock where the
    /// mouse is: look for it at the screen edge. True until the slide is over.
    fn watch_slide(&mut self) -> bool {
        let Some(until) = self.visibility.sliding_until else { return false };
        if !self.visibility.hidden && self.mouse_at_edge() {
            self.untuck();
            return false;
        }
        if std::time::Instant::now() < until {
            unsafe { SetTimer(self.hwnd, TIMER_REGION, SLIDE_WATCH_MS, None); }
            return true;
        }
        // Cut down to the strip first: in between, the whole dock area would catch a click.
        self.set_rest_region();
        self.end_slide();
        false
    }

    /// Slide the dock off the bottom of the screen.
    pub fn tuck(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_AUTOHIDE);
        }
        if self.search.bar.is_some() || !self.cfg.behavior.auto_hide || self.visibility.tucked || self.pointer.hovering || self.pointer.drag.is_some() || self.preview_visible() || crate::menu::is_open() || crate::a11y::holding(self.hwnd) {
            return;
        }
        if let Some(left) = self.still_out() {
            unsafe { SetTimer(self.hwnd, TIMER_AUTOHIDE, left + 1, None); }
            return;
        }
        if self.cfg.behavior.smart_hide {
            let Some(owner) = self.smart_hide_owner(unsafe { GetForegroundWindow() }) else { return };
            self.visibility.hide_owner = owner;
        }
        if let Some(delay) = self.items.iter().filter_map(|item| item.bounce_until).max()
            .and_then(|end| bounce_settle_delay(end, std::time::Instant::now())) {
            unsafe { SetTimer(self.hwnd, TIMER_AUTOHIDE, delay, None); }
            return;
        }
        let m = self.metrics();
        self.visibility.tucked = true;
        self.sync_alert_bounces();
        if self.cfg.behavior.smart_hide {
            unsafe { SetTimer(self.hwnd, TIMER_VISIBILITY, 600, None); }
        }
        crate::widgets::set_dock_shown(self.hwnd.0 as isize, false);
        self.visibility.reveal_slide = false;
        self.apply_shrink();
        let rest = self.rest_offset();
        self.slide_root(v3(rest.X, m.plate_h + self.margin_px() + 4.0 * m.s, 0.0));
        unsafe {
            // Shrink the input area to the edge strip once the slide has finished; until then the
            // mouse goes through (see `watch_slide`).
            self.visibility.sliding_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(return_ms(self.cfg.dock_ms()).max(self.slide_ms() + 64) as u64));
            self.set_click_through(true);
            SetTimer(self.hwnd, TIMER_REGION, SLIDE_WATCH_MS, None);
            // The glass keeps following the screen while it slides away, however slow the
            // animation is set; it stops once out of sight (see `on_stow_timer`).
            SetTimer(self.hwnd, TIMER_STOW, ((self.cfg.dock_ms() as f32 * 1.6) as u32 + 120).max(self.slide_ms() + 60), None);
        }
    }

    /// The slide away has finished: the glass stops copying the screen.
    pub fn on_stow_timer(&mut self) {
        if self.visibility.tucked && !self.visibility.stowed {
            self.visibility.stowed = true;
            self.sync_liquid();
        }
    }

    fn untuck(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_AUTOHIDE);
            let _ = KillTimer(self.hwnd, TIMER_STOW);
        }
        if !self.visibility.tucked {
            return;
        }
        self.visibility.tucked = false;
        self.end_slide();
        crate::widgets::set_dock_shown(self.hwnd.0 as isize, !self.visibility.hidden);
        self.visibility.stowed = false;
        self.sync_liquid();
        self.sync_alert_bounces();
        self.set_rest_region();
        // Back from a pause, the glass still shows the screen as it was: rise once it has a
        // current picture (a frame or two; at most a moment).
        if self.visuals.liquid.as_ref().is_some_and(|l| l.stale()) {
            self.visibility.reveal_slide = true;
            if unsafe { SetTimer(self.hwnd, TIMER_REVEAL, REVEAL_WAIT_MS, None) } == 0 {
                self.finish_reveal();
            }
        } else {
            self.go_to_rest(true);
        }
    }

    /// How long the liquid glass dock takes to slide away or back (0: it doesn't slide this way).
    fn slide_ms(&self) -> u32 {
        if !crate::motion::soft() || crate::motion::reduced() || self.cfg.dock_ms() == 0 {
            return 0;
        }
        crate::motion::ms_dock(if self.visibility.out_until.is_some() { COME_MS } else { SOFT_SLIDE_MS })
    }

    /// Moves the whole dock: with liquid glass, on a slower, even slide.
    fn slide_root(&self, to: windows::Foundation::Numerics::Vector3) {
        let lasts = self.slide_ms();
        let run = || -> Result<()> {
            let c = &self.gfx.compositor;
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.3, 1.0))?)?;
            a.SetDuration(ms(lasts))?;
            self.gfx.root.StartAnimation(h!("Offset"), &a)
        };
        if lasts == 0 || run().is_err() {
            let _ = self.gfx.root.SetOffset(to);
        }
    }

    /// The mouse reached the edge under the hidden dock: it comes up, with liquid glass once the
    /// mouse has stayed a moment.
    fn call_up(&mut self) -> bool {
        if self.slide_ms() == 0 || cfg!(test) {
            self.untuck();
            return true;
        }
        if !self.pointer.dwelling {
            self.pointer.dwelling = true;
            unsafe { SetTimer(self.hwnd, TIMER_DWELL, DWELL_MS, None); }
        }
        false
    }

    pub fn on_dwell_timer(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DWELL);
        }
        self.pointer.dwelling = false;
        if !self.visibility.tucked || !self.mouse_at_edge() {
            return;
        }
        self.untuck();
        // As though the mouse had moved there once more.
        let mut at = POINT::default();
        unsafe {
            if GetCursorPos(&mut at).is_ok() && windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut at).as_bool() {
                let _ = PostMessageW(self.hwnd, WM_MOUSEMOVE, WPARAM(0), LPARAM((at.x as u16 as u32 | ((at.y as u16 as u32) << 16)) as isize));
            }
        }
    }

    /// Finishes a return held back for the glass's first new picture (or its wait ran out).
    pub fn finish_reveal(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_REVEAL);
        }
        if std::mem::take(&mut self.visibility.reveal_slide) && !self.visibility.tucked {
            self.go_to_rest(true);
        }
        self.apply_shrink();
        if std::mem::take(&mut self.visibility.reveal_show) && !self.visibility.hidden {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        self.sync_alert_bounces();
    }

    // ---------------------------------------------------------------- OLED care

    /// Where the dock rests: in place, or a few pixels off it while OLED care drifts it.
    fn rest_offset(&self) -> windows::Foundation::Numerics::Vector3 {
        if !self.cfg.behavior.oled_care {
            return v3(0.0, 0.0, 0.0);
        }
        // A slow loop of small steps, never below where it normally sits (the dock is at the
        // bottom edge), in pixels at 100% scaling.
        const PATH: [(f32, f32); 8] = [(0.0, 0.0), (2.0, -1.0), (3.0, -2.0), (2.0, -3.0), (0.0, -3.0), (-2.0, -3.0), (-3.0, -2.0), (-2.0, -1.0)];
        let (x, y) = PATH[self.oled.step % PATH.len()];
        v3((x * self.scale).round(), (y * self.scale).round(), 0.0)
    }

    /// Twice a second: drift a step every couple of minutes, and dim while nobody has
    /// touched the mouse or keyboard for a while (`idle_ms`).
    pub fn oled_tick(&mut self, idle_ms: u32) {
        const STEP_EVERY_S: u64 = 120;
        const DIM_AFTER_MS: u32 = 120_000;
        let on = self.cfg.behavior.oled_care;
        let dim = on && idle_ms >= DIM_AFTER_MS && !self.pointer.hovering && self.pointer.drag.is_none();
        if dim != self.oled.dim {
            self.oled.dim = dim;
            // Fade down slowly, come back quickly.
            let _ = self.fade_root(if dim { 0.3 } else { 1.0 }, if dim { 1500 } else { 250 });
        }
        if !on {
            if self.oled.step != 0 {
                self.oled.step = 0;
                self.move_to_rest();
            }
            return;
        }
        if self.oled.moved.elapsed().as_secs() >= STEP_EVERY_S {
            self.oled.moved = std::time::Instant::now();
            self.oled.step = self.oled.step.wrapping_add(1);
            self.move_to_rest();
        }
    }

    pub fn oled_care(&self) -> bool {
        self.cfg.behavior.oled_care
    }

    /// OLED care is on here, or still has something to put back (dimmed, drifted).
    pub fn oled_active(&self) -> bool {
        self.cfg.behavior.oled_care || self.oled.dim || self.oled.step != 0
    }

    /// Sends the dock to where it rests.
    fn go_to_rest(&self, sliding: bool) {
        let rest = self.rest_offset();
        if sliding {
            self.slide_root(rest);
        } else {
            let _ = self.gfx.root.SetOffset(rest);
        }
    }

    fn move_to_rest(&self) {
        if !self.visibility.tucked {
            self.go_to_rest(false);
            // The visible area moves with it (while the mouse is away; hovering lifts it).
            if !self.pointer.hovering && self.pointer.drag.is_none() {
                self.set_rest_region();
            }
        }
    }

    fn fade_root(&self, to: f32, duration_ms: u32) -> Result<()> {
        let c = &self.gfx.compositor;
        let anim = c.CreateScalarKeyFrameAnimation()?;
        anim.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        anim.InsertKeyFrame(1.0, to)?;
        anim.SetDuration(ms(duration_ms))?;
        self.gfx.root.StartAnimation(&HSTRING::from("Opacity"), &anim)
    }

    fn smart_hide_owner(&self, fg: HWND) -> Option<HWND> {
        if fg.is_invalid() || apps::is_desktop(fg) || apps::is_transient(fg, true) {
            return None;
        }
        // handles keeps EnumWindows order. Skip minimized windows and other virtual desktops.
        let owner = smart_hide_target(fg, &self.windows.handles, |h| unsafe {
            MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == self.hmon
                && (h == fg || (!IsIconic(h).as_bool() && !apps::is_transient(h, true)))
        });
        self.window_in_the_way(owner).then_some(owner)
    }

    /// Only the active app on this display counts, not maximized apps behind it.
    fn window_in_the_way(&self, fg: HWND) -> bool {
        let m = self.metrics();
        let mut wr = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_err() {
            return false;
        }
        // The dock's footprint on screen: the resting background plus the gap below it.
        let dock = self.screen_rect(wr,RECT{left:self.rest.outer_left.round() as i32,top:(m.win_h-m.plate_h) as i32,right:self.rest.outer_right.round() as i32,bottom:self.depth()});
        let pid_of = |h: HWND| {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            pid
        };
        let active_pid = pid_of(fg);
        if active_pid == std::process::id() {
            return false;
        }
        std::iter::once(fg)
            .chain(self.windows.handles.iter().copied().filter(|&h| h != fg && pid_of(h) == active_pid))
            .filter_map(apps::visible_bounds)
            .any(|r| r.left < dock.right && r.right > dock.left && r.top < dock.bottom && r.bottom > dock.top)
    }

    // Foreground changes can race destruction or be swallowed by a nested menu.
    // Retry only while a window is hiding the dock, independent of the clock.
    pub fn recheck_visibility(&mut self) {
        self.update_fullscreen();
        self.update_smart_hide();
        if self.visibility.hidden || (self.visibility.tucked && self.cfg.behavior.auto_hide && self.cfg.behavior.smart_hide) {
            unsafe { SetTimer(self.hwnd, TIMER_VISIBILITY, 600, None); }
        }
    }

    /// Smart hide: slide away when a window moves into the dock's spot, come back when it leaves.
    pub fn update_smart_hide(&mut self) {
        self.smart_hide_for(unsafe { GetForegroundWindow() });
    }

    fn smart_hide_for(&mut self, fg: HWND) {
        if !self.cfg.behavior.auto_hide || !self.cfg.behavior.smart_hide || self.pointer.hovering || self.pointer.drag.is_some() {
            return;
        }
        // The desktop and a null foreground also look transient. After close,
        // preserve a popup's old state only while its owner is still visible.
        if !fg.is_invalid() && !apps::is_desktop(fg) && apps::is_transient(fg, true)
            && (!self.visibility.tucked || apps::visible_bounds(self.visibility.hide_owner).is_some()) {
            return;
        }
        if let Some(owner) = self.smart_hide_owner(fg) {
            self.visibility.hide_owner = owner;
            if !self.visibility.tucked {
                self.tuck();
            }
        } else if self.visibility.tucked {
            self.untuck();
        }
    }

    fn schedule_tuck(&self) {
        if self.cfg.behavior.auto_hide {
            unsafe {
                SetTimer(self.hwnd, TIMER_AUTOHIDE, self.cfg.behavior.auto_hide_delay_ms.max(1), None);
            }
        }
    }

    fn set_auto_hide(&mut self, on: bool) {
        let reserved = self.cfg.layout.reserve_space;
        if !self.edit_config(|cfg| cfg.set_auto_hide(on)) {
            return;
        }
        if reserved || self.cfg.layout.reserve_space {
            self.rebuild();
        }
        if on {
            self.set_rest_region();
            self.schedule_tuck();
        } else {
            self.untuck();
            self.set_rest_region();
        }
        self.schedule_desktop_icons();
    }

    /// While magnified, the input/drawing area grows to fit the enlarged icons.
    fn set_hover_region(&self) {
        // Keep room for a label that's showing.
        let extra = self.tooltip.label.as_ref().filter(|l| l.Opacity().unwrap_or(0.0) > 0.01).and_then(|l| {
            let (o, sz) = (l.Offset().ok()?, l.Size().ok()?);
            Some((o.X - 2.0, o.X + sz.X + 2.0))
        });
        self.set_hover_region_with(extra);
    }

    /// The hover area, plus `extra` (a label reaching past the dock's ends: the region also
    /// clips what's drawn, so without it a long label is cut off at an invisible edge).
    fn set_hover_region_with(&self, extra: Option<(f32, f32)>) {
        let m = self.metrics();
        let grow = (m.mag - 1.0) * m.base * (2.0 * self.cfg.layout.magnify_range + 1.0) + m.pad;
        let (from, to) = self.region_span();
        let (mut left, mut right) = ((from - grow).max(0.0), (to + grow).min(self.win_w));
        if let Some((l, r)) = extra {
            left = left.min(l.floor().max(0.0));
            right = right.max(r.ceil().min(self.win_w));
        }
        if self.widget_wide() || self.visuals.leaving.is_some() {
            (left, right) = (0.0, self.win_w);
        }
        unsafe {
            let area = self.physical(RECT{left:left as i32,top:0,right:right as i32,bottom:(m.win_h+self.margin_px()) as i32});
            let rgn = CreateRectRgn(area.left,area.top,area.right,area.bottom);
            self.install_region(rgn);
        }
    }

    // ---------------------------------------------------------------- mouse

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        let (x,y) = self.local(x,y);
        if self.widget_drag_move(x, y) {
            return;
        }
        if self.tray_drag_move(x, y) {
            return;
        }
        let m = self.metrics();
        if let Some(mut d) = self.pointer.drag {
            if !d.active {
                let moved = (x - d.start.0).hypot(y - d.start.1);
                // The Recycle Bin stays at the end: it isn't dragged.
                let fixed = self.items.get(d.item).is_some_and(|it| it.bin);
                if moved >= 6.0 * m.s && !fixed {
                    d.active = true;
                    self.pointer.drag = Some(d);
                    self.start_drag(d.item);
                }
            }
            if self.pointer.drag.is_some_and(|d| d.active) {
                self.update_drag(x, y);
                return;
            }
        }
        if self.visibility.sliding_until.is_some() && !self.mouse_at_edge() {
            // On its way to something behind the dock, which is sliding out of the way.
            return;
        }
        if self.visibility.tucked {
            // Mouse reached the screen edge under the hidden dock: slide it back up.
            if !self.call_up() {
                return;
            }
        }
        if !self.pointer.hovering {
            let in_plate = x >= self.rest.outer_left && x <= self.rest.outer_right && y >= m.win_h - m.plate_h;
            if !in_plate && self.on_grip(x, y).is_none() {
                return;
            }
            self.pointer.hovering = true;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_REGION);
                let _ = KillTimer(self.hwnd, TIMER_AUTOHIDE);
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
            }
            self.set_hover_region();
        } else if self.pointer.drag.is_none() && self.on_grip(x, y).is_none() && (x < self.layout.outer_left || x > self.layout.outer_right || y < self.hover_top()) {
            // Moved off the side, or up past the top of the magnified icons.
            self.on_mouse_leave();
            return;
        }
        if self.light_follows() && let Some(g) = &self.visuals.g {
            // The light on the glass's edge follows the pointer (see `liquid_shine`).
            set(g, "PX", x);
            set(g, "PY", y);
        }
        crate::liquid::expect(self.monitor);
        self.pointer.mouse = (x, y);
        // (Straight up or down, nothing in the row moves. Whatever else changes it lays it out
        // itself.)
        if self.visuals.laid_for != Some(x) {
            self.apply(Some(x));
        }
        self.update_status_hover(x, y);
        self.update_widget_hover(x, y);
        self.update_label();
        self.update_preview();
    }

    /// The mouse counts as "on the dock" up to the top of the tallest magnified icon,
    /// plus a small allowance so a slight overshoot doesn't collapse it.
    fn hover_top(&self) -> f32 {
        let m = self.metrics();
        let tallest = self.layout.scales.iter().cloned().fold(1.0f32, f32::max);
        (m.win_h - m.pad - m.base * tallest - 6.0 * m.s).min(m.win_h-m.plate_h-2.*m.s)
    }

    /// A "mouse left" that came while the dock was busy: if the mouse really is off the dock,
    /// it left; if it came back meanwhile, keep listening for it to leave.
    pub fn on_leave_timer(&mut self) {
        if !self.pointer.hovering {
            return;
        }
        let mut pt = POINT::default();
        let over = unsafe { GetCursorPos(&mut pt).is_ok() && WindowFromPoint(pt) == self.hwnd };
        if over {
            unsafe {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
            }
        } else {
            self.on_mouse_leave();
        }
    }

    pub fn on_mouse_leave(&mut self) {
        if !self.pointer.hovering {
            return;
        }
        self.pointer.hovering = false;
        GRIP.with(|g| g.set(false));
        self.apply(None);
        self.update_status_hover(-1.0, -1.0);
        self.update_widget_hover(-1.0, -1.0);
        self.update_label();
        self.pointer.preview_wait = None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW);
        }
        self.schedule_preview_hide();
        unsafe {
            SetTimer(self.hwnd, TIMER_REGION, return_ms(self.cfg.dock_ms()), None);
        }
        self.schedule_tuck();
    }

    pub fn on_region_timer(&mut self) {
        if self.search.bar.is_some() && !crate::search::replaced(self.hwnd) {
            self.search_visible(None);
        }
        if self.watch_slide() {
            return;
        }
        // (Let go elsewhere and still here: it couldn't go there, so it's shown again.)
        if !matches!(self.strip.held, Some(Held::Move { .. })) && self.strip.out.take().is_some() {
            self.relayout_islands();
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_REGION);
        }
        self.settle_squash();
        if !self.pointer.hovering {
            self.set_rest_region();
        } else {
            self.set_hover_region();
        }
        // A widget still landing (this timer came early, set for something else): the window fits
        // the dock again once it's there.
        if let Some(t) = self.strip.wide_until {
            let left = t.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
            if left > 0 {
                unsafe {
                    SetTimer(self.hwnd, TIMER_REGION, left + 20, None);
                }
            } else {
                self.strip.wide_until = None;
            }
        }
    }

    /// Where on screen the icon of the app that owns `hwnd` sits, so minimizing that window
    /// shrinks it into its own icon, and restoring grows it back out of it.
    fn icon_rect_for(&self, hwnd: HWND) -> Option<RECT> {
        self.icon_rect(hwnd, &self.rest)
    }

    // Keep published spots stable for waiting covers. At playback follow the hovered
    // centre across the dock, keeping the base size about the fixed bottom pivot.
    fn icon_rect(&self, hwnd: HWND, layout: &Layout) -> Option<RECT> {
        let i = self.items.iter().position(|it| it.windows.contains(&hwnd))?;
        let m = self.metrics();
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr) }.ok()?;
        let c = *layout.centers.get(i)?;
        let bottom = m.win_h - m.pad;
        let half = m.base / 2.0;
        Some(self.screen_rect(wr, RECT {
            left: (c - half).round() as i32,
            top: (bottom - m.base).round() as i32,
            right: (c + half).round() as i32,
            bottom: bottom.round() as i32,
        }))
    }

    // ---------------------------------------------------------------- window previews

    fn preview_visible(&self) -> bool {
        self.preview.as_ref().is_some_and(|p| p.visible())
    }

    /// The open app under the mouse, if any (index and key).
    fn hovered_open_app(&self) -> Option<(usize, String)> {
        if !self.pointer.hovering || self.pointer.drag.is_some() {
            return None;
        }
        let i = self.hit(self.pointer.mouse.0, self.pointer.mouse.1)?;
        let it = &self.items[i];
        (!it.windows.is_empty()).then(|| (i, it.key.clone()))
    }

    /// Called as the mouse moves over the dock: after a short rest on an open app, show its
    /// windows; once previews are up, moving to another open app switches straight away.
    fn update_preview(&mut self) {
        if !self.cfg.previews.window_previews {
            return;
        }
        let hovered = self.hovered_open_app();
        if hovered.as_ref().map(|(_, k)| k) != self.pointer.preview_quiet.as_ref() {
            self.pointer.preview_quiet = None;
        }
        match hovered.filter(|(_, k)| self.pointer.preview_quiet.as_ref() != Some(k)) {
            Some((i, key)) => {
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW_HIDE);
                }
                if self.preview_visible() {
                    if self.preview.as_ref().and_then(|p| p.key.as_ref()) != Some(&key) {
                        self.show_preview(i);
                    }
                } else if self.pointer.preview_wait.as_ref() != Some(&key) {
                    self.pointer.preview_wait = Some(key);
                    unsafe {
                        SetTimer(self.hwnd, TIMER_PREVIEW, 450, None);
                    }
                }
            }
            None => {
                self.pointer.preview_wait = None;
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_PREVIEW);
                }
                if self.preview_visible() {
                    if self.hit(self.pointer.mouse.0, self.pointer.mouse.1).is_some() {
                        // On an app with no windows: its previews make no sense.
                        self.hide_preview();
                        self.update_label();
                    } else {
                        // In a gap between icons: give the mouse a moment.
                        self.schedule_preview_hide();
                    }
                }
            }
        }
    }

    /// TIMER_PREVIEW: the mouse rested on an app long enough.
    pub fn on_preview_timer(&mut self) {
        let wait = self.pointer.preview_wait.take();
        if let Some((i, key)) = self.hovered_open_app() {
            if wait.as_ref() == Some(&key) {
                self.show_preview(i);
            }
        }
    }

    fn show_preview(&mut self, i: usize) {
        if self.preview.is_none() {
            self.preview = Preview::new(&self.gfx);
        }
        let m = self.metrics();
        let mut wr = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_err() {
            return;
        }
        let it = &self.items[i];
        let anchor = crate::gfx::screen_x(self.hwnd, &wr, self.layout.centers.get(i).copied().unwrap_or(0.0) as i32) as f32;
        // Just above the top of the magnified icons.
        let bottom = wr.top as f32 + (m.win_h - m.pad - m.base * m.mag - 4.0 * m.s).max(0.0);
        // A side dock's window is wider than its glass (room for magnified icons): measure from
        // the glass, or the preview opens far from the dock. Stay clear of the magnified icon
        // under the pointer though: a preview over it takes the hover away and closes again.
        let glass = self.glass_rect();
        let reach = (m.base * (m.mag - 1.0)).max(0.0).ceil() as i32 + (4.0 * m.s) as i32;
        let (anchor,bottom) = if self.cfg.layout.dock_edge.side() {
            let x = if self.cfg.layout.dock_edge == config::Edge::Left {(glass.right + reach).min(wr.right)} else {(glass.left - reach).max(wr.left)};
            (x as f32, (wr.top as f32+self.layout.centers[i]*self.rail_scale+80.*m.s).clamp(self.monitor.top as f32+160.*m.s,self.monitor.bottom as f32))
        } else { (anchor,bottom) };
        let icon = it.sprite.Brush().ok();
        let (key, windows) = (it.key.clone(), it.windows.clone());
        if let Some(p) = self.preview.as_mut() {
            let mut screen = self.monitor;
            match self.cfg.layout.dock_edge {
                config::Edge::Left => screen.left = anchor as i32,
                config::Edge::Right => screen.right = anchor as i32,
                _ => {}
            }
            // A side dock's preview grows out of the icon's side, not from below it.
            let from_y = self.cfg.layout.dock_edge.side()
                .then(|| wr.top as f32 + self.layout.centers.get(i).copied().unwrap_or(0.0) * self.rail_scale);
            p.show(&key, &windows, icon, anchor, bottom, from_y, screen, m.s);
        }
        self.update_label();
    }

    pub fn hide_preview(&mut self) {
        self.pointer.preview_wait = None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW);
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW_HIDE);
        }
        if let Some(p) = self.preview.as_mut() {
            p.hide();
        }
    }

    fn schedule_preview_hide(&self) {
        if self.preview_visible() {
            unsafe {
                SetTimer(self.hwnd, TIMER_PREVIEW_HIDE, 350, None);
            }
        }
    }

    /// TIMER_PREVIEW_HIDE: close the previews unless the mouse is on them or back on that app.
    pub fn on_preview_hide_timer(&mut self) {
        if self.preview.as_ref().is_some_and(|p| p.under_mouse()) {
            return;
        }
        let shown = self.preview.as_ref().and_then(|p| p.key.clone());
        if shown.is_some() && self.hovered_open_app().map(|(_, k)| k) == shown {
            return;
        }
        self.hide_preview();
        self.update_label();
        if !self.pointer.hovering {
            self.schedule_tuck();
        }
    }

    /// Windows opened or closed: keep the open previews up to date.
    fn sync_preview(&mut self) {
        let Some(key) = self.preview.as_ref().and_then(|p| p.key.clone()) else { return };
        match self.items.iter().position(|it| it.key == key) {
            Some(i) if !self.items[i].windows.is_empty() => {
                if self.preview.as_ref().is_some_and(|p| p.windows != self.items[i].windows) {
                    self.show_preview(i);
                }
            }
            _ => {
                self.hide_preview();
                if !self.pointer.hovering {
                    self.schedule_tuck();
                }
            }
        }
    }

    /// Mouse events on the preview popup (popup pixels).
    pub fn on_preview_mouse_move(&mut self, x: f32, y: f32) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_PREVIEW_HIDE);
        }
        if let Some(p) = self.preview.as_mut() {
            p.on_mouse_move(x, y);
        }
    }

    pub fn on_preview_frame(&mut self, generation: usize) {
        if let Some(p) = self.preview.as_mut() {
            p.on_frame(generation);
        }
    }

    pub fn on_preview_window_timer(&mut self, id: usize) {
        if let Some(p) = self.preview.as_mut() {
            p.on_timer(id);
        }
    }

    pub fn on_preview_mouse_leave(&mut self) {
        if let Some(p) = self.preview.as_mut() {
            p.on_mouse_leave();
        }
        self.schedule_preview_hide();
    }

    pub fn on_preview_click(&mut self, x: f32, y: f32) {
        let Some(click) = self.preview.as_ref().map(|p| p.click(x, y)) else { return };
        match click {
            PreviewClick::Open(hwnd) => {
                self.hide_preview();
                self.bring_back(hwnd);
                if !self.pointer.hovering {
                    self.schedule_tuck();
                }
            }
            // The window list refreshes by itself once the window has closed.
            PreviewClick::Close(hwnd) => apps::close(hwnd),
            PreviewClick::Nothing => {}
        }
    }

    // ---------------------------------------------------------------- drag to reorder

    pub fn on_left_down(&mut self, x: f32, y: f32) {
        let (x,y) = self.local(x,y);
        self.hide_preview();
        if self.on_grip(x, y).is_some() && self.widget_press(x, y) { return; }
        if let Some(i) = self.hit(x, y) {
            self.pointer.drag = Some(Drag { item: i, start: (x, y), pos: (x, y), active: false, target: None, group: None, remove: false });
            self.press(i);
            unsafe {
                SetCapture(self.hwnd);
            }
            // Letting go minimizes the window in front: its picture is ready by then.
            let front = unsafe { GetForegroundWindow() };
            if self.items[i].windows.contains(&front) && !unsafe { IsIconic(front) }.as_bool() && !apps::is_admin_window(front) {
                crate::snapshot_before_click(front);
            }
        } else {
            if !self.widget_press(x, y) {
                self.status_press(x, y);
            }
        }
    }

    pub fn on_left_up(&mut self, x: f32, y: f32) {
        let (x,y) = self.local(x,y);
        // A fast release can land beyond the last delivered mouse move.
        if self.cfg.layout.dock_edge.side() && matches!(self.strip.held, Some(Held::Resize { .. })) {
            self.widget_drag_move(x, y);
        }
        if self.tray_drag_drop(x, y) {
            return;
        }
        if self.pointer.drag.is_none() && (self.widget_release(x, y) || self.status_release(x, y)) {
            return;
        }
        if self.pointer.drag.is_some_and(|d| d.active && d.pos != (x, y)) {
            self.update_drag(x, y);
        }
        self.unpress();
        let Some(d) = self.pointer.drag.take() else { return };
        unsafe {
            let _ = ReleaseCapture();
        }
        if d.active {
            if d.remove {
                self.pointer.poof = self.items.get(d.item).map(|it| it.key.clone());
                if let Some(label) = self.tooltip.label.as_ref().filter(|_| crate::motion::soft()) {
                    let _ = label.SetOpacity(0.0);
                    self.tooltip.label_for = None;
                }
            }
            self.finish_drag(d);
            self.after_drag(x, y);
            self.pointer.poof = None;
            if !self.gone.is_empty() && d.remove {
                // Room for the puff above the dock.
                self.set_whole_region();
            }
        } else if self.hit(x, y) == Some(d.item) {
            self.pointer.preview_quiet = self.items.get(d.item).map(|it| it.key.clone());
            self.activate_or_launch(d.item);
        }
    }

    /// Capture lost mid-drag (e.g. Alt+Tab): put everything back.
    pub fn cancel_drag(&mut self) {
        self.unpress();
        self.widget_lost_mouse();
        if let Some((_, _, true)) = self.status.as_mut().and_then(|s| s.tray_drag.take()) {
            if let Some(st) = self.status.as_mut() {
                st.tray_gap = None;
            }
            crate::ghost::drop(false);
            self.redraw_status();
        }
        if let Some(d) = self.pointer.drag.take() {
            if d.active {
                self.restore_folder_preview();
                self.end_drag_visuals(d.item);
                self.apply(None);
                self.on_mouse_leave();
            }
        }
    }

    fn start_drag(&mut self, item: usize) {
        self.unpress();
        // Follow the mouse directly (no easing lag) and allow drawing anywhere in the window.
        let slot = self.items[item].slot.clone();
        let _ = slot.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
        if let Some(label) = &self.tooltip.label {
            let _ = label.SetOpacity(0.0);
            // Draw the dragged icon above its neighbours.
            if let Ok(children) = self.visuals.app_layer.as_ref().unwrap_or(&self.gfx.root).Children() {
                let _ = children.Remove(&slot);
                let _ = children.InsertAtTop(&slot);
            }
        }
        self.tooltip.label_for = None;
        self.set_whole_region();
    }

    /// The whole window shows and takes the mouse.
    fn set_whole_region(&self) {
        let m = self.metrics();
        unsafe {
            let area = self.physical(RECT{left:0,top:0,right:self.win_w as i32,bottom:(m.win_h+self.margin_px()) as i32});
            let rgn = CreateRectRgn(area.left,area.top,area.right,area.bottom);
            self.install_region(rgn);
        }
    }

    fn update_drag(&mut self, x: f32, y: f32) {
        let Some(mut d) = self.pointer.drag else { return };
        let m = self.metrics();
        d.pos = (x, y);
        let pinned = self.items[d.item].pin_index.is_some();
        // Pulled well above the dock: drop to unpin (only for pinned apps).
        d.remove = pinned && y < m.win_h - m.plate_h - m.base * 1.1;
        d.group = self.items[d.item].pin_index
            .filter(|&p| !d.remove && self.cfg.pinned.get(p).is_some_and(|pin| !crate::folders::is_folder(pin)))
            .and_then(|_| {
                let mid_y = self.rows().0 + m.base / 2.0;
                self.items.iter().enumerate().find_map(|(i, item)| {
                    (i != d.item && item.pin_index.is_some()
                        && crate::folders::group_hit(x - self.layout.centers[i], y - mid_y, m.base)).then_some(i)
                })
            });
        // The pinned area ends at the divider (or the end of the dock if there are no running apps).
        let pinned_end = self.layout.sep_x.unwrap_or(f32::INFINITY);
        d.target = if d.group.is_some() {
            d.target.or(self.items[d.item].pin_index)
        } else if d.remove || (!pinned && x > pinned_end) {
            None
        } else {
            let k = (0..self.items.len())
                .filter(|&i| i != d.item && self.items[i].pin_index.is_some())
                .filter(|&i| self.layout.centers[i] < x)
                .count();
            Some(k)
        };
        self.update_folder_preview(d);
        self.pointer.drag = Some(d);
        self.apply(None);
        self.remove_tag(d);
    }

    fn end_drag_visuals(&mut self, item: usize) {
        if let Some(it) = self.items.get(item) {
            if let Some(a) = &self.visuals.anims {
                let _ = it.slot.SetImplicitAnimations(a);
            }
            let _ = it.slot.SetOpacity(1.0);
        }
    }

    fn finish_drag(&mut self, d: Drag) {
        self.restore_folder_preview();
        self.end_drag_visuals(d.item);
        let it = &self.items[d.item];
        let mut pinned = self.cfg.pinned.clone();
        let group = d.group.and_then(|i| self.items.get(i)?.pin_index);
        let changed = match (it.pin_index, d.target, d.remove, group) {
            (Some(p), _, false, Some(onto)) => crate::folders::group(&mut pinned, p, onto),
            (Some(p), _, true, _) if p < pinned.len() => {
                if crate::folders::is_folder(&pinned[p]) {
                    crate::folders::dissolve(&mut pinned, p);
                } else {
                    pinned.remove(p);
                }
                true
            }
            (Some(p), Some(k), false, _) if p < pinned.len() && k != p => {
                let entry = pinned.remove(p);
                let k = k.min(pinned.len());
                pinned.insert(k, entry);
                true
            }
            (None, Some(k), false, _) => {
                let entry = PinnedApp { name: it.name.clone(), path: it.launch.clone(), args: it.args.clone(), ..PinnedApp::default() };
                let k = k.min(pinned.len());
                pinned.insert(k, entry);
                true
            }
            _ => false,
        };
        if changed && self.edit_config(|cfg| cfg.pinned = pinned) {
            self.refresh();
        } else {
            self.apply(None);
        }
    }

    // ---------------------------------------------------------------- dragged in from outside

    /// Something from Explorer, the desktop or Start is dragged over the dock at (x, y): room
    /// opens among the pinned apps where it would land, or the Recycle Bin rises to take it.
    pub fn drop_over(&mut self, x: f32, y: f32, items: &[Dropped], may: Allowed) -> DropAction {
        let (x,y) = self.local(x,y);
        if self.pointer.drag.is_some() || self.strip.held.is_some() {
            return DropAction::Nothing;
        }
        if self.visibility.tucked {
            self.untuck();
        }
        if !self.pointer.hovering {
            self.pointer.hovering = true;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_REGION);
                let _ = KillTimer(self.hwnd, TIMER_AUTOHIDE);
            }
            self.set_hover_region();
        }
        self.hide_preview();
        let pinnable = may.pin && self.cfg.behavior.drag_to_pin && items.iter().any(|d| crate::filedrop::pin_for(d).is_some());
        // Where everything would be without the gap: what's under the mouse mustn't change
        // because the gap opened (the bin sliding under it would turn a pin into recycling).
        let held = self.pointer.file_drop.take();
        let steady = self.compute(Some(x));
        self.pointer.file_drop = held;
        let m = self.metrics();
        let bin = self.items.iter().position(|it| it.bin);
        let over_bin = may.recycle
            && bin.is_some_and(|b| (x - steady.centers[b]).abs() <= m.base * steady.scales[b] / 2.0 + m.gap / 2.0);
        // Anywhere over the apps (not the widgets or the clock) pins it.
        let over_apps = x >= steady.left && x <= steady.right;
        let gap = (pinnable && !over_bin && over_apps).then(|| drop_gap(&self.items, &steady, x));
        self.pointer.file_drop = Some(FileDrop { gap, bin: over_bin });
        self.pointer.mouse = (x, y);
        self.apply(Some(x));
        // The dock is wider by the gap: the window's shape must take it in (or the ends are cut).
        self.set_hover_region_with(Some((self.layout.outer_left, self.layout.outer_right)));
        self.update_label();
        if over_bin {
            DropAction::Recycle
        } else if gap.is_some() {
            DropAction::Pin
        } else {
            DropAction::Nothing
        }
    }

    /// The drag left the dock, or was called off.
    pub fn drop_leave(&mut self) {
        if self.pointer.file_drop.take().is_some() {
            self.on_mouse_leave();
        }
    }

    /// Let go over the dock: does what it showed while the drag hovered (Windows always says
    /// where the mouse is just before a drop): pinned where the gap was, or recycled on the bin.
    pub fn drop_here(&mut self, items: &[Dropped], may: Allowed) -> DropAction {
        let shown = self.pointer.file_drop.take().unwrap_or_default();
        let action = if shown.bin && may.recycle {
            crate::filedrop::recycle(items.iter().map(|d| d.parsing.clone()).collect(), self.hwnd);
            DropAction::Recycle
        } else if let Some(spot) = shown.gap.filter(|_| may.pin && self.cfg.behavior.drag_to_pin) {
            let new: Vec<PinnedApp> = items.iter().filter_map(crate::filedrop::pin_for).collect();
            if new.is_empty() {
                DropAction::Nothing
            } else {
                let pinned = crate::filedrop::insert_pins(&self.cfg.pinned, new, spot);
                if self.edit_config(|cfg| cfg.pinned = pinned) {
                    self.refresh();
                }
                DropAction::Pin
            }
        } else {
            DropAction::Nothing
        };
        // The mouse may stay on the dock: it collapses now and grows again when it moves.
        self.on_mouse_leave();
        action
    }

    /// Looks whether the Recycle Bin is empty or full, and shows it.
    pub fn check_bin(&mut self) {
        if !self.cfg.behavior.recycle_bin {
            return;
        }
        crate::filedrop::probe_bin(self.hwnd);
        self.bin_updated();
    }

    pub fn bin_updated(&mut self) {
        if !self.cfg.behavior.recycle_bin { return; }
        if let Some(full) = crate::filedrop::bin_full() {
            self.show_bin_state(full);
        }
        unsafe {
            SetTimer(self.hwnd, TIMER_BIN, 2000, None);
        }
    }

    fn show_bin_state(&mut self, full: bool) {
        if self.bin_full == Some(full) {
            return;
        }
        self.bin_full = Some(full);
        let Some(i) = self.items.iter().position(|it| it.bin) else { return };
        if let Some(surface) = self.icon_surface(&[bin_icon_key(full)], false) {
            if let Ok(brush) = self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface) {
                if self.items[i].sprite.SetBrush(&brush).is_ok() { self.items[i].artwork = Some(surface); }
            }
        }
    }

    /// After a drop, carry on magnifying if the mouse is still over the dock.
    fn after_drag(&mut self, x: f32, y: f32) {
        let m = self.metrics();
        let over = x >= self.rest.outer_left && x <= self.rest.outer_right && y >= m.win_h - m.plate_h - m.base * (m.mag - 1.0);
        if over && self.pointer.hovering {
            self.set_hover_region();
            self.pointer.mouse = (x, y);
            self.apply(Some(x));
            self.update_label();
        } else {
            self.pointer.hovering = true;
            self.on_mouse_leave();
        }
    }

    pub fn on_click(&mut self, x: f32, y: f32, button: u32) {
        let (x,y) = self.local(x,y);
        // Another button while an icon or widget is held: the drag is called off (everything
        // goes back), and no menu opens. A menu over a drag would hold back the left button's
        // release and could rebuild the icons the drag points into.
        if self.dragging() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.cancel_drag();
            return;
        }
        let hit = self.hit(x, y);
        if hit.is_none() && button == WM_RBUTTONUP && self.widget_menu(x, y) {
            return;
        }
        if hit.is_none() && button == WM_RBUTTONUP && self.status_click(x, y, true) {
            return;
        }
        match (button, hit) {
            (WM_MBUTTONUP, Some(i)) => self.launch(i),
            (WM_RBUTTONUP, _) => self.show_menu(hit),
            _ => {}
        }
    }

    fn launch(&mut self, i: usize) {
        if let Some(folder) = self.folder_at(i) {
            self.show_folder(i, folder);
            return;
        }
        let it = &self.items[i];
        expect_launch(&it.launch, self.hmon);
        apps::launch(&it.launch, &it.args);
        if self.cfg.bounces() { self.animate_bounce(i, false); }
    }

    /// Click behaviour for app icons:
    /// not running: launch; in front: minimize (or cycle its windows); otherwise bring to front.
    fn activate_or_launch(&mut self, i: usize) {
        if let Some(folder) = self.folder_at(i) {
            self.show_folder(i, folder);
            return;
        }
        // Transfers can be opened from a preview. The main click switches to or opens a folder.
        let item = &self.items[i];
        let mut windows: Vec<_> = item.windows.iter().copied().filter(|&hwnd| {
            unsafe { IsWindowVisible(hwnd) }.as_bool() && !apps::is_explorer_transfer(hwnd)
        }).collect();
        if windows.is_empty() && item.pin_index.is_some() {
            // The window list can lag a minimize or show event. Check before starting a copy.
            let targets: Vec<_> = self.cfg.pinned.iter().map(|pin| apps::resolve_target(&pin.path)).collect();
            windows.extend(WindowScanner::default().scan_now().into_iter().filter(|w| {
                matching_pin(targets.iter(), w) == item.pin_index && !apps::is_explorer_transfer(w.hwnd)
            }).map(|w| w.hwnd));
        }
        if windows.is_empty() {
            // Running with only a tray icon (its window closed to the tray): open it from
            // there, instead of starting a second copy.
            let exe = self.items[i].launch.clone();
            if apps::can_restore_from_tray(&exe) && apps::is_running(&exe) {
                expect_launch(&exe, self.hmon);
                if apps::restore_minimized(&exe) {
                    return;
                }
                let mut at = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut at);
                }
                let opened_from_tray = crate::tray::open_from_tray(&exe, at);
                if apps::requires_tray_activation(&exe) {
                    if !opened_from_tray {
                        unsafe {
                            MessageBoxW(self.hwnd, &windows::core::HSTRING::from(crate::lang::t("BitChord is running, but its tray icon is unavailable. Open it from the Windows notification area or enable Clock and tray in dock settings.")), &windows::core::HSTRING::from(crate::lang::t("Couldn’t reopen BitChord")), MB_OK | MB_ICONINFORMATION);
                        }
                    }
                    return;
                }
                if opened_from_tray {
                    // Some apps ignore tray activation. Give them time before showing a hidden window.
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(700));
                        if apps::main_windows(&exe, true).is_empty() {
                            apps::show_hidden(&exe);
                        }
                    });
                    return;
                }
                if !apps::show_hidden(&exe) {
                    apps::launch(&exe, &self.items[i].args);
                }
                return;
            }
            self.launch(i);
            return;
        }
        // A single dock controls windows on every display without relocating them.
        let shared = single_dock();
        let local = |h: HWND| shared || unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) } == self.hmon;
        if !windows.iter().copied().any(local) {
            self.bring_back(windows[0]);
            return;
        }
        windows.retain(|&h| local(h));
        let fg = unsafe { GetForegroundWindow() };
        // A minimized window can still be the one "in front": that one comes back.
        if windows.contains(&fg) && !unsafe { IsIconic(fg) }.as_bool() {
            if windows.len() > 1 {
                self.bring_back(*windows.last().unwrap());
            } else if apps::is_admin_window(fg) {
                // An elevated window handles its own system command. A lower integrity
                // dock cannot reliably capture or minimize it with ShowWindow.
                unsafe { let _ = PostMessageW(fg, WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0)); }
            } else {
                // Keep its last look for the previews while it's minimized.
                crate::snapshot_before_minimize(fg);
                apps::minimize(&self.gfx.engine(), fg);
            }
        } else {
            self.bring_back(windows[0]);
        }
    }

    /// Where the dock's glass is on the screen (at rest).
    fn glass_rect(&self) -> RECT {
        let m = self.metrics();
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        self.screen_rect(wr,RECT {left:self.rest.outer_left.floor() as i32,top:(m.win_h-m.plate_h) as i32,right:self.rest.outer_right.ceil() as i32+1,bottom:m.win_h as i32})
    }

    /// Switches to a window; a minimized one pours back out of its icon (magic lamp).
    fn bring_back(&self, hwnd: HWND) {
        if apps::is_admin_window(hwnd) {
            // Ask Windows to switch to this exact window. Launching again can open
            // a second instance and lose the user's current session.
            unsafe { SwitchToThisWindow(hwnd, true); }
            return;
        }
        if !single_dock() { move_to_display(hwnd, self.hmon); }
        if unsafe { IsIconic(hwnd) }.as_bool() {
            let local = || {
                (unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } == self.hmon)
                    .then(|| self.icon_rect(hwnd, if crate::minanim::genie() { &self.layout } else { &self.rest }).map(|r| (r, self.hwnd))).flatten()
            };
            if let Some((r, dock)) = local().or_else(|| restore_spot(hwnd)) {
                if crate::minanim::restore(&self.gfx.engine(), hwnd, r, dock) {
                    return;
                }
            } else {
                crate::minanim::log("bring back: no icon for the window");
            }
        }
        crate::minanim::log(&format!("bring back {:x}: plain (minimized {})", hwnd.0 as isize, unsafe { IsIconic(hwnd) }.as_bool()));
        apps::activate(hwnd);
    }

    // Keep the compositor loop separate from the launch timer. A pending alert
    // must never hold the dock open or replay after the app gains focus.
    fn sync_alert_bounces(&mut self) {
        let visible = !self.cfg.animation.reduce_motion && !self.indicator_hidden()
            && !self.visibility.hidden && !self.visibility.tucked
            && !self.visibility.reveal_show && self.search.bar.is_none();
        for i in 0..self.items.len() {
            let item = &mut self.items[i];
            let repeat = visible && item.alert == crate::notes::Alert::Pending;
            if repeat != item.looping {
                item.end_bounce();
                if repeat {
                    self.animate_bounce(i, true);
                }
            }
        }
    }

    fn animate_bounce(&mut self, i: usize, repeat: bool) {
        if self.cfg.animation.reduce_motion || self.visibility.hidden || self.visibility.tucked {
            return;
        }
        let base = self.metrics().base;
        let it = &mut self.items[i];
        let now = std::time::Instant::now();
        if it.looping || it.bounce_until.is_some_and(|end| now < end) {
            return;
        }
        let started = (|| -> Result<()> {
            if self.cfg.layout.dock_edge.side() {
                return bounce_axis(&self.gfx.compositor,&it.sprite,base,it.sprite_rest,&mut it.bounce_until,now,true,repeat);
            }
            let overlay = BounceWindow::new(&self.gfx, &it.slot, &it.sprite)?;
            overlay.sprite.SetOffset(it.sprite_rest)?;
            bounce_axis(&self.gfx.compositor, &overlay.sprite, base, it.sprite_rest, &mut it.bounce_until, now, false, repeat)?;
            it.sprite.SetIsVisible(false)?;
            unsafe { let _ = ShowWindow(overlay.hwnd, SW_SHOWNOACTIVATE); }
            it.bounce_window = Some(overlay);
            Ok(())
        })();
        if started.is_err() {
            // A compositor/window setup failure still allows the normal dock animation.
            it.end_bounce();
            if bounce_axis(&self.gfx.compositor, &it.sprite, base, it.sprite_rest, &mut it.bounce_until, now, self.cfg.layout.dock_edge.side(), repeat).is_err() {
                it.end_bounce();
                return;
            }
        }
        it.looping = repeat;
        it.hops = (!repeat && crate::motion::soft()).then_some(it.windows.len());
        if !repeat { self.on_bounce_timer(); }
    }

    pub fn on_bounce_timer(&mut self) {
        let now = std::time::Instant::now();
        let mut next = None;
        for item in &mut self.items {
            let Some(end) = item.bounce_until else { continue };
            if let Some(delay) = bounce_settle_delay(end, now) {
                next = Some(next.map_or(delay, |next: u32| next.min(delay)));
            } else {
                item.end_bounce();
            }
        }
        if let Some(delay) = next {
            unsafe { SetTimer(self.hwnd, TIMER_BOUNCE, delay, None); }
        }
    }

    // ---------------------------------------------------------------- menu & settings

    fn folder_at(&self, item: usize) -> Option<usize> {
        self.items.get(item)?.pin_index.filter(|&i| self.cfg.pinned.get(i).is_some_and(crate::folders::is_folder))
    }

    fn show_folder(&mut self, icon: usize, index: usize) {
        use crate::menu::Entry;
        const RENAME: usize = 1;
        const DISSOLVE: usize = 2;
        const MEMBER: usize = 10;
        let folder = self.cfg.pinned[index].clone();
        let name = if folder.name.is_empty() { crate::lang::t("Folder") } else { &folder.name };
        let mut entries = vec![Entry::FolderTitle(name.to_string())];
        let mut move_items = Vec::new();
        let appearance = crate::gfx::IconAppearance::from_config(&self.cfg);
        let drop_area = self.glass_rect();
        for (i, pin) in folder.folder.iter().enumerate() {
            let label = if pin.name.is_empty() { &pin.path } else { &pin.name };
            let id = MEMBER + i * 2;
            entries.push(Entry::Tile { id, drag_id: id + 1, name: label.clone(), path: pin.path.clone(), appearance, drop_area });
            move_items.push(Entry::item(id + 1, label, Some('\u{E8B7}')));
        }
        if move_items.is_empty() {
            entries.push(Entry::Label(crate::lang::t("This folder is empty").into()));
        }
        entries.push(Entry::Separator);
        entries.push(Entry::field(RENAME, name, crate::lang::t("Folder name"), Some('\u{E8AC}')));
        if !move_items.is_empty() {
            entries.push(Entry::group(crate::lang::t("Move to dock"), Some('\u{E8A7}'), move_items));
        }
        entries.push(Entry::item(DISSOLVE, crate::lang::t("Ungroup folder"), Some('\u{E8A9}')));
        let mut wr = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut wr) };
        let centre = self.rest.centers.get(icon).map(|x| crate::gfx::screen_x(self.hwnd, &wr, *x as i32));
        // The flyout already shows the members. Keep the glass tile in place, but avoid
        // showing a second copy of its thumbnails while the menu is open.
        let key = self.items.get(icon).map(|item| item.key.clone());
        let original = self.items.get(icon).and_then(|item| item.sprite.Brush().ok());
        self.pointer.open_folder = key.clone();
        if let Some(surface) = self.folder_surface(&[]) {
            if let Ok(brush) = self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface) {
                if let Some(item) = self.items.get(icon) { let _ = item.sprite.SetBrush(&brush); }
            }
        }
        let picked = self.run_menu(entries, centre, None);
        self.pointer.open_folder = None;
        if let (Some(key), Some(brush)) = (key, original) {
            if let Some(item) = self.items.iter().find(|item| item.key == key) {
                let _ = item.sprite.SetBrush(&brush);
            }
        }
        let drop = crate::menu::take_tile_drop();
        let mut pinned = self.cfg.pinned.clone();
        let mut moved = None;
        let changed = match picked {
            Some(RENAME) => {
                let name: String = crate::menu::take_typed().unwrap_or_default().chars().take(64).collect();
                if name.is_empty() || name == folder.name {
                    false
                } else {
                    pinned[index].name = name;
                    true
                }
            }
            Some(DISSOLVE) => {
                crate::folders::dissolve(&mut pinned, index);
                true
            }
            Some(action) if action >= MEMBER => {
                let member = (action - MEMBER) / 2;
                if (action - MEMBER) % 2 == 0 {
                    if let Some(pin) = folder.folder.get(member).filter(|pin| !crate::folders::is_folder(pin)) {
                        expect_launch(&pin.path, self.hmon);
                        apps::launch(&pin.path, &pin.args);
                    }
                    false
                } else {
                    let gap = if let Some(at) = drop {
                        let x = self.local(crate::gfx::local_x(self.hwnd, &wr, at.x) as f32, (at.y - wr.top) as f32).0 - self.rest_offset().X;
                        let plate = self.glass_rect();
                        let across = if self.cfg.layout.dock_edge.side() { at.x >= plate.left && at.x < plate.right } else { at.y >= plate.top && at.y < plate.bottom };
                        if !across || x < self.rest.outer_left || x > self.rest.outer_right {
                            None
                        } else {
                            Some(drop_gap(&self.items, &self.rest, x))
                        }
                    } else { Some(index + 1) };
                    gap.is_some_and(|gap| {
                        let changed = crate::folders::move_out(&mut pinned, index, member, gap);
                        if changed {
                            let dest = (gap - usize::from(folder.folder.len() == 1 && gap > index)).min(pinned.len() - 1);
                            let remaining = (folder.folder.len() == 2).then_some(index + usize::from(dest <= index));
                            moved = Some((dest, remaining));
                        }
                        changed
                    })
                }
            }
            _ => false,
        };
        if changed && self.edit_config(|cfg| cfg.pinned = pinned) {
            self.refresh();
            if let Some((dest, remaining)) = moved {
                if !self.cfg.animation.reduce_motion && !crate::motion::reduced() && self.cfg.dock_ms() > 0 {
                    let (icon_y, _, _) = self.rows();
                    let base = self.metrics().base;
                    let folder_x = centre.map_or(self.win_w / 2.0, |x| crate::gfx::local_x(self.hwnd, &wr, x) as f32);
                    let offset = self.rest_offset();
                    let (origin_x, origin_y) = drop.map_or((folder_x, icon_y - base * 0.24), |p| {
                        let (x, y) = self.local(crate::gfx::local_x(self.hwnd, &wr, p.x) as f32, (p.y - wr.top) as f32);
                        (x - offset.X, y - offset.Y - base / 2.0)
                    });
                    let c = self.gfx.compositor.clone();
                    let duration = self.cfg.dock_ms();
                    for (pin, x, y) in std::iter::once((dest, origin_x, origin_y)).chain(remaining.map(|pin| (pin, folder_x, icon_y))) {
                        if let Some((i, item)) = self.items.iter_mut().enumerate().find(|(_, item)| item.pin_index == Some(pin)) {
                            let (rest_x, rest_y) = (self.rest.centers[i], item.y);
                            // Start at an explicit key frame so a layout animation queued by refresh
                            // cannot supply the starting position for this drop.
                            let x = x - (self.layout.centers[i] - rest_x);
                            snap(&item.props, "A", &mut item.appear, 1.0);
                            animate_layout_value(&c, &item.props, "R", x, rest_x, duration);
                            animate_layout_value(&c, &item.props, "Y", y, rest_y, duration);
                        }
                    }
                }
            }
        }
        if !self.pointer.hovering {
            self.schedule_tuck();
        }
    }

    /// Shows one of the dock's glass menus above the dock, centred over `centre_x` (screen
    /// pixels; the mouse when None), and returns what was picked.
    /// `toggle` applies a switch or tick clicked while the menu is open and returns the menu's
    /// new entries (the menu then stays open), or None to close the menu and return it.
    fn run_menu(&mut self, entries: Vec<crate::menu::Entry>, centre_x: Option<i32>, toggle: Option<fn(&mut Dock, usize) -> Option<Vec<crate::menu::Entry>>>) -> Option<usize> {
        use crate::menu::{Event, Place, Reply};
        let m = self.metrics();
        let mut wr = RECT::default();
        let mut pt = POINT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
            let _ = GetCursorPos(&mut pt);
        }
        let dock_top = wr.top + (m.win_h - m.plate_h) as i32;
        if let Some(label) = &self.tooltip.label {
            let _ = label.StopAnimation(&HSTRING::from("Opacity"));
            let _ = label.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
            let _ = label.SetOpacity(0.);
            if let Some(a) = &self.tooltip.label_anims { let _ = label.SetImplicitAnimations(a); }
        }
        // Asked for from the hidden icons (the dock's own icon is one of them): above their panel,
        // which would otherwise be covered.
        let button = crate::tray::own_button();
        let over = crate::overflow::panel().filter(|(r, _)| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom);
        let place = if let Some((panel, hangs)) = over {
            let gap = (10.0 * m.s) as i32;
            if hangs {
                let half = (20.0 * m.s) as i32;
                crate::menu::grow_from(RECT { left: pt.x - half, top: pt.y - half, right: pt.x + half, bottom: pt.y + half });
                Place::Below { centre_x: pt.x, top: panel.bottom + gap }
            } else {
                Place::Above { centre_x: pt.x, bottom: panel.top - gap }
            }
        } else if let Some(r) = button.filter(|r| crate::topbar::holds(*r)) {
            // From the dock's icon in the bar at the top, or from the hidden icons there.
            crate::menu::grow_from(r);
            Place::Below { centre_x: (r.left + r.right) / 2, top: r.bottom + (r.bottom - r.top) / 3 }
        } else if self.cfg.layout.dock_edge.side() {
            let left = self.cfg.layout.dock_edge == config::Edge::Left;
            let mut anchor = self.glass_rect();
            anchor.top = pt.y - 10;
            anchor.bottom = pt.y + 10;
            Place::Side {anchor,left}
        } else { Place::Above { centre_x: centre_x.unwrap_or(pt.x), bottom: dock_top - (10.0 * m.s) as i32 } };
        let (engine, hwnd) = (self.gfx.engine(), self.hwnd);
        let hidden = over.and_then(|_| crate::overflow::button());
        let picked = crate::menu::run_with(&engine, hwnd, entries, place, &mut |ev| match ev {
            // The clock keeps ticking while the menu is open.
            Event::Timer(id) if id == TIMER_STATUS => {
                unsafe {
                    let _ = KillTimer(hwnd, id);
                }
                self.on_status_timer();
                Reply::Handled
            }
            Event::Timer(id) if id == TIMER_BOUNCE => {
                unsafe { let _ = KillTimer(hwnd, id); }
                self.on_bounce_timer();
                Reply::Handled
            }
            // So does the glass (and a return waiting for its first new picture finishes).
            Event::Frame(generation) => {
                self.on_flow_frame(generation);
                Reply::Handled
            }
            Event::Timer(id) if id == TIMER_LIVELY => {
                unsafe { let _ = KillTimer(hwnd, id); }
                self.on_lively();
                Reply::Handled
            }
            Event::Glass => {
                self.on_liquid_frame();
                Reply::Handled
            }
            Event::Timer(id) if id == TIMER_REVEAL || id == TIMER_STOW => {
                unsafe {
                    let _ = KillTimer(hwnd, id);
                }
                if id == TIMER_REVEAL {
                    self.finish_reveal();
                } else {
                    self.on_stow_timer();
                }
                Reply::Handled
            }
            // A widget's list is open: show it as it is now.
            Event::Timer(id) if id == TIMER_LIST => {
                let Some(i) = LIST_WIDGET.with(|l| l.get()) else { return Reply::Handled };
                let cfg = self.cfg.clone();
                let Some(w) = self.strip.slots.get_mut(i) else { return Reply::Handled };
                w.widget.update(&cfg.widgets);
                let entries = match PANEL_PICK.get() {
                    Some(_) => self.panel_entries(i),
                    None => self.strip.slots[i].widget.list(true),
                };
                // The widget under the list too.
                if self.redraw_widget(i) {
                    self.relayout_islands();
                }
                entries.map_or(Reply::Handled, Reply::Keep)
            }
            Event::Toggled(id) => match toggle.and_then(|f| f(self, id)) {
                Some(entries) => Reply::Keep(entries),
                None => Reply::Pass,
            },
            _ => Reply::Pass,
        });
        // (Opened from this menu, the settings go back to the button of the hidden icons.)
        if let Some(button) = hidden.filter(|_| picked.is_some()) {
            crate::settings::belongs_to(button);
        }
        picked
    }

    /// Not Another Dock's tray icon was clicked: the dock comes up (if hidden) with its own menu
    /// over the mouse, then hides again once the menu closes.
    pub fn tray_menu(&mut self) {
        self.untuck();
        self.show_menu(None);
        if !self.pointer.hovering {
            self.schedule_tuck();
        }
    }

    /// Its display, and where its glass is there (None while it's away).
    pub fn spot(&self) -> (RECT, Option<RECT>) {
        let v = &self.visibility;
        (self.monitor, (!v.hidden && !v.tucked).then(|| self.glass_rect()))
    }

    /// Whether `pt` (screen pixels) is on this dock's display.
    pub fn on_display(&self, pt: POINT) -> bool {
        let r = self.monitor;
        pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    }

    fn show_menu(&mut self, item: Option<usize>) {
        if let Some(i) = item {
            if let Some(folder) = self.folder_at(i) {
                self.show_folder(i, folder);
                return;
            }
        }
        const OPEN: usize = 1;
        const PIN: usize = 2;
        const UNPIN: usize = 3;
        const CLOSE: usize = 4;
        const END_TASK: usize = 5;
        const CUSTOMIZE: usize = 10;
        const STARTUP: usize = 12;
        const QUIT: usize = 13;
        const RESTART: usize = 23;
        const AUTOHIDE: usize = 14;
        const SMART: usize = 15;
        const HIDE_TASKBAR: usize = 16;
        const PREVIEWS: usize = 17;
        const LAMP: usize = 18;
        const STATUS: usize = 19;
        const TASK0: usize = 1000;
        const BIN_EMPTY: usize = 24;
        const BIN_HIDE: usize = 25;
        const RESTORE_PINS: usize = 26;
        const KEYBOARD: usize = 27;

        /// The dock's own menu (right-click on empty space), showing the current settings.
        fn dock_entries(d: &Dock) -> Vec<crate::menu::Entry> {
            use crate::menu::Entry;
            let mut e = Vec::new();
            e.push(Entry::item(CUSTOMIZE, crate::lang::t("Settings"), Some('\u{E713}')));
            e.push(Entry::item(KEYBOARD, crate::lang::t(crate::a11y::words::USE_WITH_KEYBOARD), Some('\u{E765}')));
            e.push(Entry::Separator);
            if !d.cfg.recovered_pins.is_empty() {
                e.push(Entry::item(RESTORE_PINS, crate::lang::t("Restore missing pins"), None));
            }
            e.push(Entry::switch(AUTOHIDE, crate::lang::t("Auto-hide dock"), d.cfg.behavior.auto_hide));
            e.push(Entry::switch(SMART, crate::lang::t("Only when a window is in the way"), d.cfg.behavior.smart_hide).enabled(d.cfg.behavior.auto_hide).indented());
            e.push(Entry::switch(HIDE_TASKBAR, crate::lang::t("Hide Windows taskbar"), d.cfg.behavior.hide_taskbar));
            e.push(Entry::switch(PREVIEWS, crate::lang::t("Window previews"), d.cfg.previews.window_previews));
            e.push(Entry::switch(LAMP, crate::lang::t("Magic-lamp minimize"), d.cfg.animation.magic_lamp));
            if !d.cfg.bar() {
                e.push(Entry::switch(STATUS, crate::lang::t("Clock and tray"), d.cfg.status.status_area));
            }
            if cfg!(feature = "store") {
                e.push(Entry::item(STARTUP, crate::lang::t("Windows startup settings"), Some('\u{E7E8}')));
            } else {
                e.push(Entry::switch(STARTUP, crate::lang::t("Start with Windows"), startup_enabled()));
            }
            e.push(Entry::Separator);
            e.push(Entry::item(RESTART, crate::lang::t("Restart Not Another Dock"), Some('\u{E72C}')));
            e.push(Entry::item(QUIT, crate::lang::t("Quit Not Another Dock"), Some('\u{E7E8}')));
            e
        }

        /// Applies one of the dock menu's switches or choices that can change while the menu
        /// stays open. False if `k` isn't one (the display choices move the dock, so they close it).
        fn toggle(d: &mut Dock, k: usize) -> bool {
            d.reload_config();
            match k {
                STARTUP if cfg!(feature = "store") => crate::apps::launch("ms-settings:startupapps", ""),
                STARTUP => set_startup(!startup_enabled()),
                AUTOHIDE => {
                    let on = !d.cfg.behavior.auto_hide;
                    d.set_auto_hide(on);
                }
                SMART => {
                    if !d.edit_config(|cfg| cfg.behavior.smart_hide = !cfg.behavior.smart_hide) {
                        return true;
                    }
                    if d.cfg.behavior.smart_hide {
                        d.update_smart_hide();
                    } else if !d.pointer.hovering {
                        d.schedule_tuck();
                    }
                    d.schedule_desktop_icons();
                }
                HIDE_TASKBAR => {
                    if d.edit_config(|cfg| cfg.behavior.hide_taskbar = !cfg.behavior.hide_taskbar) {
                        crate::taskbar::apply(d.cfg.behavior.hide_taskbar);
                    }
                }
                PREVIEWS => {
                    d.edit_config(|cfg| cfg.previews.window_previews = !cfg.previews.window_previews);
                }
                STATUS => {
                    if !d.edit_config(|cfg| cfg.status.status_area = !cfg.status.status_area) {
                        return true;
                    }
                    if d.cfg.status.status_area {
                        crate::tray::start(HWND(CONTROLLER_HWND.load(std::sync::atomic::Ordering::Relaxed) as *mut _), WM_APP_TRAY);
                    }
                    d.rebuild();
                }
                LAMP => {
                    if d.edit_config(|cfg| cfg.animation.magic_lamp = !cfg.animation.magic_lamp) {
                        crate::minanim::set_enabled(d.cfg.lamp());
                    }
                }
                _ => return false,
            }
            true
        }

        let mut tasks: Vec<crate::jumplist::Task> = Vec::new();
        if item.is_none() {
            self.reload_config();
        }
        self.hide_preview();
        self.on_mouse_leave();
        let cmd = {
            use crate::menu::Entry;
            let mut e = Vec::new();
            let mut centre = None;
            if let Some(i) = item.filter(|&i| self.items[i].bin) {
                // The Recycle Bin's own menu.
                let full = crate::filedrop::bin_full().unwrap_or(true);
                e.push(Entry::Header(crate::lang::t("Recycle Bin").into()));
                e.push(Entry::item(OPEN, crate::lang::t("Open"), Some('\u{E8A7}')));
                e.push(Entry::Item { id: BIN_EMPTY, text: crate::lang::t("Empty Recycle Bin").into(), glyph: Some('\u{E74D}'), mark: crate::menu::Mark::None, enabled: full, indent: false });
                e.push(Entry::Separator);
                e.push(Entry::item(BIN_HIDE, crate::lang::t("Remove from dock"), Some('\u{E77A}')));
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                centre = self.rest.centers.get(i).map(|c| crate::gfx::screen_x(self.hwnd, &wr, *c as i32));
            } else if let Some(i) = item {
                let it = &self.items[i];
                let n = it.windows.len();
                // "Steam (2)" is just a second copy of a shortcut: show "Steam".
                let name = match it.name.rsplit_once(" (") {
                    Some((base, tail)) if tail.ends_with(')') && tail[..tail.len() - 1].chars().all(|c| c.is_ascii_digit()) => base.to_string(),
                    _ => it.name.clone(),
                };
                e.push(Entry::Header(name.clone()));
                // The app's own jump list (Library, Store, recent items…), in the dock's style.
                let mut target = apps::resolve_target(&it.launch);
                let id = crate::jumplist::identity(&target, &name, &it.windows);
                if target.aumid.is_none() { target.aumid = id.clone(); }
                if target.exe.is_none() {
                    if let Some(exe) = it.windows.first().map(|&w| apps::window_exe(w)).filter(|s|!s.is_empty()) {
                        target.exe_name = Some(apps::file_name(&exe));
                        target.exe = Some(exe.to_lowercase());
                    }
                }
                let lines = crate::jumplist::for_program(&target);
                if !lines.is_empty() {
                    for line in lines {
                        match line {
                            crate::jumplist::Line::Group(g) => e.push(Entry::Label(g)),
                            crate::jumplist::Line::Separator => e.push(Entry::Separator),
                            crate::jumplist::Line::Task(t) => {
                                e.push(Entry::item(TASK0 + tasks.len(), &t.title, None));
                                tasks.push(t);
                            }
                        }
                    }
                    e.push(Entry::Separator);
                }
                if let Some(id) = id {
                    let mut links = Vec::new();
                    for t in crate::jumplist::destinations(&id) {
                        if tasks.iter().any(|existing|existing.path.eq_ignore_ascii_case(&t.path) && existing.args==t.args) {continue;}
                        links.push(Entry::item(TASK0 + tasks.len(), &t.title, None));
                        tasks.push(t);
                    }
                    if !links.is_empty() {
                        e.push(Entry::group(crate::lang::t("Frequent and recent"), Some('\u{E81C}'), links));
                    }
                }
                e.push(Entry::item(OPEN, if n > 0 { crate::lang::t("New window") } else { crate::lang::t("Open") }, Some(if n > 0 { '\u{E78B}' } else { '\u{E8A7}' })));
                if it.pin_index.is_some() {
                    e.push(Entry::item(UNPIN, crate::lang::t("Unpin from dock"), Some('\u{E77A}')));
                } else {
                    e.push(Entry::item(PIN, crate::lang::t("Keep in dock"), Some('\u{E718}')));
                }
                if n > 0 {
                    let text = if n == 1 { crate::lang::t("Close window").to_string() } else { crate::lang::tf("Close all {n} windows", &[&(n)]) };
                    e.push(Entry::Separator);
                    e.push(Entry::item(CLOSE, &text, Some('\u{E8BB}')));
                    if self.cfg.previews.end_task {
                        e.push(Entry::item(END_TASK, crate::lang::t("End task"), Some('\u{E733}')));
                    }
                }
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                centre = self.rest.centers.get(i).map(|c| crate::gfx::screen_x(self.hwnd, &wr, *c as i32));
            } else {
                e = dock_entries(self);
            }
            // The dock's own menu stays open while its switches and choices are flipped.
            let keep: Option<fn(&mut Dock, usize) -> Option<Vec<Entry>>> = if item.is_none() { Some(|d, k| {
                toggle(d, k).then(|| if d.cfg.glass().liquid { crate::menu::titled(dock_entries(d), |_| true) } else { dock_entries(d) })
            }) } else { None };
            if self.cfg.glass().liquid {
                // (Tasks are named by their app.)
                e = crate::menu::titled(e, |id| id < TASK0);
            }
            let picked = self.run_menu(e, centre, keep);
            if !self.pointer.hovering {
                self.schedule_tuck();
            }
            picked.unwrap_or(0)
        };
        match (cmd, item) {
            (k, Some(_)) if k >= TASK0 && k - TASK0 < tasks.len() => crate::jumplist::run(&tasks[k - TASK0]),
            (RESTORE_PINS, None) => {
                if self.edit_config(crate::pin_cleanup::restore_all) { self.refresh(); }
            }
            (OPEN, Some(i)) => self.launch(i),
            (BIN_EMPTY, Some(_)) => crate::filedrop::empty_bin(self.hwnd),
            (BIN_HIDE, Some(_)) => {
                if self.edit_config(|cfg| cfg.behavior.recycle_bin = false) {
                    self.rebuild();
                }
            }
            (PIN, Some(i)) => self.pin(i),
            (UNPIN, Some(i)) => self.unpin(i),
            (CLOSE, Some(i)) => self.items[i].windows.iter().for_each(|w| apps::close(*w)),
            (END_TASK, Some(i)) => {
                apps::end_task(&self.items[i].windows);
            }
            (CUSTOMIZE, _) => crate::settings::open(&self.gfx.engine()),
            // (Once the menu has gone.)
            (KEYBOARD, _) => unsafe {
                let _ = PostMessageW(crate::controller(), crate::a11y::WM_APP_TO_DOCK, WPARAM(0), LPARAM(0));
            },
            (k, None) if toggle(self, k) => {}
            (QUIT, _) => unsafe { PostQuitMessage(0) },
            (RESTART, _) => unsafe {
                crate::RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
                PostQuitMessage(0)
            },
            _ => {}
        }
    }

    fn pin(&mut self, i: usize) {
        let it = &self.items[i];
        let entry = PinnedApp { name: it.name.clone(), path: it.launch.clone(), args: it.args.clone(), ..PinnedApp::default() };
        if self.edit_config(|cfg| cfg.pinned.push(entry)) {
            self.refresh();
        }
    }

    fn unpin(&mut self, i: usize) {
        if let Some(p) = self.items[i].pin_index {
            if p < self.cfg.pinned.len() && self.edit_config(|cfg| { cfg.pinned.remove(p); }) {
                self.refresh();
            }
        }
    }

    // For the top bar's menus.

    fn item_of(&self, w: HWND) -> Option<usize> {
        self.items.iter().position(|i| i.windows.contains(&w))
    }

    pub fn app_of(&self, w: HWND) -> Option<(String, bool, Vec<HWND>)> {
        self.item_of(w).map(|i| &self.items[i]).map(|i| (i.name.clone(), i.pin_index.is_some(), i.windows.clone()))
    }

    pub fn open_app_of(&mut self, w: HWND) -> bool {
        self.item_of(w).map(|i| self.launch(i)).is_some()
    }

    pub fn keep_app_of(&mut self, w: HWND, keep: bool) -> bool {
        self.item_of(w).map(|i| if keep { self.pin(i) } else { self.unpin(i) }).is_some()
    }

    pub fn toggle_auto_hide(&mut self) {
        self.reload_config();
        self.set_auto_hide(!self.cfg.behavior.auto_hide);
    }

    /// Applies an edit only after it has reached disk.
    pub(crate) fn edit_config(&mut self, edit: impl FnOnce(&mut Config)) -> bool {
        // Settings (or another dock) saved since this dock last read the file (a menu or a drag
        // holds reloads back): this change was worked out from the older copy (which app is
        // where, which side a widget is on), so it isn't saved over theirs. It's dropped, and
        // the reload waiting to run shows their file. A file with a mistake in it (edited by
        // hand) isn't saved over either: that would throw the person's edits away. They're told.
        let on_disk = std::fs::read_to_string(config::config_path()).ok();
        match config::may_save(on_disk.as_deref(), &self.cfg_text) {
            config::SaveCheck::Ok => {}
            config::SaveCheck::ChangedElsewhere => {
                crate::diagnostics::fault(crate::diagnostics::Fault::SettingsConflict);
                return false;
            }
            config::SaveCheck::Broken => {
                crate::diagnostics::fault(crate::diagnostics::Fault::SettingsInvalid);
                let error = std::io::Error::other(crate::lang::t("config.json has a mistake in it, so the change wasn't saved over it. Fix the mistake (or undo your edit) and try again."));
                config::report_save_error(self.hwnd, &error);
                return false;
            }
        }
        let mut next = self.cfg.clone();
        edit(&mut next);
        match next.save_checked(&self.cfg_text, true, None) {
            Ok(text) => {
                self.cfg = next;
                self.cfg_text = text;
                true
            }
            Err(error) => {
                config::report_save_error(self.hwnd, &error);
                false
            }
        }
    }

    /// An app icon, a widget or a tray icon is being dragged (a reload waits for the drop).
    pub fn dragging(&self) -> bool {
        self.pointer.drag.is_some() || self.strip.held.is_some() || self.status.as_ref().is_some_and(|s| s.tray_drag.is_some())
    }

    /// Called (debounced) when config.json changes on disk.
    pub fn reload_config(&mut self) {
        let (cfg, text) = Config::load();
        self.apply_config(&cfg, &text);
    }

    // Keep the existing composition tree and its artwork through the drag.
    // Only resize the host once if it needs room for the largest slider value.
    fn preview_layout(&mut self, cfg: &Config) -> Result<()> {
        let g = self.visuals.g.clone().ok_or_else(|| Error::from(E_FAIL))?;
        let old = self.metrics();
        let mut live = self.visuals.live.unwrap_or(LiveLayout {
            original: old, widget_scale: widget_scale(&self.cfg, &old),
            depth: self.depth(), radius: self.corner_px(&old),
        });
        if self.visuals.live.is_none() {
            // Maximum icon (96), two 30px pads, 60px edge gap and drift.
            let depth = live.depth.max((220. * old.s).ceil() as i32);
            if depth > live.depth {
                unsafe {
                    let mut rect = RECT::default();
                    GetWindowRect(self.hwnd, &mut rect)?;
                    self.let_go_of_region();
                    SetWindowPos(self.hwnd, HWND::default(), rect.left, rect.bottom - depth,
                        rect.right - rect.left, depth, SWP_NOACTIVATE | SWP_NOZORDER)?;
                }
                self.hold_to_edge(depth)?;
                live.depth = depth;
            }
        }
        self.visuals.live = Some(live);
        self.cfg.clone_from(cfg);
        let m = self.metrics();
        let ratio = widget_scale(cfg, &m) / live.widget_scale;
        let height = m.plate_h / live.original.plate_h;
        let radius = self.corner_px(&m);
        let (_, dot_d, dot_y) = self.rows();
        for (key, value) in [("Top", m.win_h - m.plate_h), ("Height", m.plate_h),
            ("Zoom", m.base / live.original.base), ("SideScale", ratio), ("SideHeight", height),
            ("DotY", dot_y + (dot_d / 2.).round()),
            ("SepY", m.win_h - m.plate_h / 2. - (live.original.base * 0.62).round() / 2.)] {
            g.InsertScalar(&HSTRING::from(key), value)?;
        }
        if radius != live.radius && let Some(mask) = &self.visuals.mask {
            let next = self.gfx.rounded_brush(radius, None)?;
            mask.SetSource(&next.Source()?)?;
            mask.SetInsets(radius.ceil().max(1.) + 1.)?;
            for clip in self.visuals.clips.borrow().iter().filter_map(|c| c.upgrade()) {
                let r = v2(radius, radius);
                clip.SetTopLeftRadius(r)?;
                clip.SetTopRightRadius(r)?;
                clip.SetBottomLeftRadius(r)?;
                clip.SetBottomRightRadius(r)?;
            }
            live.radius = radius;
            self.visuals.live = Some(live);
        }
        if let Some(tint) = &self.visuals.tint { tint.SetColor(color(cfg.glass().tint))?; }
        let scale = v3(ratio, height, 1.);
        for w in &self.strip.slots {
            for v in w.content() { v.SetScale(scale)?; }
        }
        if let Some(st) = &self.status {
            st.sprite.SetScale(scale)?;
            st.tail.SetScale(scale)?;
            for p in st.icons.values() { p.visual.SetScale(scale)?; }
        }
        self.rest = self.compute(None);
        self.apply(None);
        self.set_rest_region();
        // (What a rebuild lines the old dock up by.)
        self.visuals.built_h = m.win_h;
        Ok(())
    }

    pub fn preview_settings(&mut self, cfg: &Config, key: &str) {
        if self.cfg == *cfg || self.dragging() { return; }
        // (A glass slider set for one part of the dock does what the slider for all of it does.)
        let key = match key.split_once(':') {
            Some((setting, _)) if setting.starts_with("liquid_") => setting,
            _ => key,
        };
        self.previewing_layout |= self.cfg.needs_rebuild(cfg);
        if self.visuals.live.is_none() && self.built {
            match key {
                // These affect the next interaction, not the resting layout.
                "magnification" | "animation_ms" | "anim_speed" => {
                    crate::motion::apply(&cfg.animation);
                    crate::motion::set_soft(cfg.glass().liquid);
                    return;
                }
                "background_opacity" | "liquid_dark" => {
                    if let Some(tint) = &self.visuals.tint
                        && tint.SetColor(color(cfg.glass().tint)).is_ok() {
                        self.cfg.clone_from(cfg);
                        return;
                    }
                }
                "liquid_blur" | "liquid_vivid" => {
                    if let Some(liquid) = self.visuals.liquid.as_mut() {
                        dress(liquid, cfg);
                        liquid.redraw();
                        self.cfg.clone_from(cfg);
                        return;
                    }
                }
                _ => {}
            }
        }
        let geometry = matches!(key, "icon_size" | "padding" | "spacing" | "pill_spacing"
            | "bottom_margin" | "corner_radius" | "background_opacity" | "liquid_dark");
        if geometry && self.built && !cfg.layout.dock_edge.side()
            && (cfg.layout.pill_spacing == 0.) == (self.cfg.layout.pill_spacing == 0.) {
            if self.preview_layout(cfg).is_ok() { return; }
            self.rebuild();
            return;
        }
        let finish = self.visuals.live.take().is_some();
        // A widget's width slider: its picture is drawn at the new width at once, so its glass,
        // the apps and the clock have to be there at once too, as when its edge is dragged.
        // Gliding after each step of the slider, they'd trail behind and cut it off.
        let sizing = key.starts_with("width:");
        if sizing {
            crate::widgets::set_resize_held(true);
        }
        self.apply_values(cfg, finish);
        if sizing {
            crate::widgets::set_resize_held(false);
        }
    }

    /// What a new scene's parts do from here on: move and fade, rather than jump.
    fn animate_from_now_on(&self) {
        let Some(anims) = &self.visuals.anims else { return };
        for sep in [&self.visuals.separator, &self.visuals.bin_separator].into_iter().flatten() {
            let _ = sep.SetImplicitAnimations(anims);
        }
        for item in &self.items {
            let _ = item.slot.SetImplicitAnimations(anims);
            let _ = item.dot.SetImplicitAnimations(anims);
            for mark in &item.marks {
                let _ = mark.SetImplicitAnimations(anims);
            }
        }
    }

    /// The new dock takes the old one's place, in one picture, once nothing of it is still to
    /// come: its glass has to have the screen behind it first.
    fn swap(&mut self) {
        crate::liquid::on_message(self.hwnd);
        if let Some(l) = self.visuals.liquid.as_mut()
            && !l.drawn_yet()
        {
            l.redraw();
        }
        let unseen = self.visibility.hidden || self.visibility.stowed;
        let glass = self.visuals.liquid.as_ref().is_none_or(|l| l.drawn_yet());
        let due = self.visuals.leaving.as_ref().is_none_or(|l| l.since.elapsed() >= SWAP_WAIT);
        if unseen || glass || due {
            self.faded();
        } else {
            unsafe { SetTimer(self.hwnd, TIMER_FADED, 30, None) };
        }
    }

    /// `TIMER_FADED`: a fade has ended, or a new dock is being waited for.
    pub fn on_faded(&mut self) {
        if self.visuals.leaving.as_ref().is_some_and(|l| !l.fades) {
            self.swap();
        } else {
            self.faded();
        }
    }

    /// The background before this one has faded out.
    pub fn faded(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_FADED);
        }
        if let Some(l) = self.visuals.leaving.take() {
            let _ = self.gfx.root.Children().and_then(|c| c.Remove(&l.ghost));
            // The region shrinks only once Windows has shown the picture without it: a region
            // takes hold at once, what we draw a moment later.
            unsafe { SetTimer(self.hwnd, TIMER_REGION, REGION_AFTER_SWAP_MS, None) };
        }
        if let Some(whole) = &self.visuals.whole {
            let _ = whole.StopAnimation(h!("Opacity"));
            let _ = whole.StopAnimation(h!("Offset"));
            let _ = whole.SetOpacity(1.0);
            let _ = whole.SetOffset(v3(0.0, 0.0, 0.0));
        }
    }

    /// The dock as it was fades into the new one. With another width (widgets that moved up to the
    /// bar) both glide along, so the apps' icons stay on top of each other all the way.
    fn fade_over(&self) -> Result<()> {
        let (Some(l), Some(whole)) = (&self.visuals.leaving, &self.visuals.whole) else { return Ok(()) };
        self.gfx.cross_fade(&l.ghost.cast()?, &[&whole.cast()?])?;
        let by = (self.rest.left + self.rest.right) / 2.0 - l.middle;
        if by.abs() >= 1.0 {
            let c = &self.gfx.compositor;
            let ease = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.2, 1.0))?;
            let glide = |v: &ContainerVisual, from: f32, to: f32| -> Result<()> {
                let a = c.CreateVector3KeyFrameAnimation()?;
                a.InsertKeyFrame(0.0, v3(from, 0.0, 0.0))?;
                a.InsertKeyFrameWithEasingFunction(1.0, v3(to, 0.0, 0.0), &ease)?;
                a.SetDuration(ms(crate::gfx::CROSS_FADE_MS))?;
                v.StartAnimation(h!("Offset"), &a)
            };
            glide(whole, -by, 0.0)?;
            glide(&l.ghost, 0.0, by)?;
        }
        unsafe { SetTimer(self.hwnd, TIMER_FADED, crate::gfx::CROSS_FADE_MS + 60, None) };
        Ok(())
    }

    /// The glass's own sliders moved: the pieces that are there take the new look. Nothing is
    /// made again, so nothing leaves the screen.
    fn restyle_glass(&mut self) {
        if let Some(tint) = &self.visuals.tint {
            let _ = tint.SetColor(color(self.cfg.glass().tint));
        }
        if let Some(liquid) = self.visuals.liquid.as_mut() {
            dress(liquid, &self.cfg);
            liquid.redraw();
            crate::liquid::refresh();
            self.rebend();
        }
        self.relight();
        // (Made again on the next hover, with the new glass.)
        if self.preview.as_ref().is_some_and(|p| !p.visible()) {
            self.preview = None;
        }
        self.built_theme = self.theme_key();
    }

    pub fn apply_config(&mut self, cfg: &Config, text: &str) {
        // Reconcile even when the slider returned to the original file value.
        self.visuals.live = None;
        let finish_layout = std::mem::take(&mut self.previewing_layout);
        if !finish_layout && text == self.cfg_text && self.cfg == *cfg { return; }
        self.cfg_text = text.to_owned();
        self.apply_values(cfg, finish_layout);
    }

    fn apply_values(&mut self, cfg: &Config, finish_layout: bool) {
        let mut before = std::mem::replace(&mut self.cfg, cfg.clone());
        let cfg = &self.cfg;
        crate::motion::apply(&cfg.animation);
        crate::motion::set_soft(cfg.glass().liquid);
        crate::minanim::set_enabled(cfg.lamp());
        crate::minanim::set_style(&cfg.animation.lamp_style, cfg.layout.dock_edge);
        crate::preview::set_title_style(cfg.previews.preview_title_size, cfg.previews.preview_title_bold);
        // Repaint existing sprites without tearing down widgets, plate or hover state.
        // (Not for the glass's sliders: the icons would all pop at each step of them.)
        let icons_changed = before.icons_differ(cfg);
        if icons_changed {
            before.appearance.icon_shape.clone_from(&cfg.appearance.icon_shape);
            before.appearance.icon_style.clone_from(&cfg.appearance.icon_style);
            before.appearance.icon_tint.clone_from(&cfg.appearance.icon_tint);
            before.appearance.icon_theme.clone_from(&cfg.appearance.icon_theme);
        }
        if finish_layout || before.needs_rebuild(cfg) || !self.built {
            self.rebuild();
            if !self.built { crate::diagnostics::fault(crate::diagnostics::Fault::SettingsApply); }
            return;
        }
        if before.glass_differs(cfg) {
            self.restyle_glass();
        }
        let cfg = &self.cfg;
        let bin_changed = before.behavior.recycle_bin != cfg.behavior.recycle_bin;
        if bin_changed {
            unsafe {
                if cfg.behavior.recycle_bin {
                    crate::filedrop::probe_bin(self.hwnd);
                    SetTimer(self.hwnd, TIMER_BIN, 2000, None);
                } else {
                    let _ = KillTimer(self.hwnd, TIMER_BIN);
                }
            }
        }
        let position = before.layout.magnify_range != cfg.layout.magnify_range;
        let apps = bin_changed || before.pinned != cfg.pinned || before.behavior.show_running_apps != cfg.behavior.show_running_apps
            || before.layout.only_this_display_apps != cfg.layout.only_this_display_apps;
        let widgets = before.widgets_differ(cfg);
        let clock = before.status.clock_seconds != cfg.status.clock_seconds
            || before.status.keyboard_language != cfg.status.keyboard_language
            || before.status.stack_status_icons != cfg.status.stack_status_icons;
        let visibility = before.behavior.smart_hide != cfg.behavior.smart_hide || before.behavior.auto_hide_delay_ms != cfg.behavior.auto_hide_delay_ms
            || before.behavior.hide_in_fullscreen != cfg.behavior.hide_in_fullscreen;
        if clock {
            crate::status::SECONDS.store(cfg.status.clock_seconds, std::sync::atomic::Ordering::Relaxed);
            crate::status::forget();
            self.redraw_status();
        }
        if widgets { self.widgets_changed(); }
        self.update_label();
        if icons_changed { self.prepare_icons(); }
        if apps || icons_changed { self.refresh(); } else if position { self.relayout_islands(); }
        if icons_changed && !apps && !self.cfg.animation.reduce_motion && self.cfg.dock_ms() > 0 {
            // A style refresh changes the artwork in its slot. Keep the plate,
            // running dots and neighboring panels at their settled positions.
            for item in &self.items {
                animate_layout_value(&self.gfx.compositor, &item.props, "A", 0.82, 1.0, self.cfg.dock_ms());
            }
        }
        if visibility { self.update_fullscreen(); self.update_smart_hide(); self.schedule_desktop_icons(); }
    }

}

struct BounceWindow {
    hwnd: HWND,
    _gfx: Gfx,
    sprite: SpriteVisual,
}

impl BounceWindow {
    fn new(dock: &Gfx, slot: &ContainerVisual, sprite: &SpriteVisual) -> Result<Self> {
        let mut rect = RECT::default();
        let hwnd = unsafe {
            GetWindowRect(dock.hwnd, &mut rect)?;
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("STATIC"), PCWSTR::null(), WS_POPUP,
                rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top,
                dock.hwnd, None, None, None,
            )?
        };
        let result = (|| {
            // A layered, transparent window lets input reach windows in other processes.
            // The compositor supplies the artwork and the ordinary dock keeps its input region.
            unsafe {
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
                let mut affinity = 0;
                if GetWindowDisplayAffinity(dock.hwnd, &mut affinity).is_ok() && affinity == WDA_EXCLUDEFROMCAPTURE.0 {
                    let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                }
            }
            let gfx = Gfx::new(&dock.engine(), hwnd)?;
            let c = &gfx.compositor;
            let proxy = c.CreateContainerVisual()?;
            proxy.SetSize(slot.Size()?)?;
            proxy.SetCenterPoint(slot.CenterPoint()?)?;
            for (dst, src, properties) in [
                (&gfx.root, &dock.root, &["Offset", "Opacity"][..]),
                (&proxy, slot, &["Offset", "Scale", "Opacity"][..]),
            ] {
                for property in properties {
                    let animation = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("source.{property}")))?;
                    animation.SetReferenceParameter(&HSTRING::from("source"), src)?;
                    dst.StartAnimation(&HSTRING::from(*property), &animation)?;
                }
            }
            let icon = c.CreateSpriteVisual()?;
            icon.SetSize(sprite.Size()?)?;
            icon.SetBrush(&sprite.Brush()?)?;
            proxy.Children()?.InsertAtTop(&icon)?;
            gfx.root.Children()?.InsertAtTop(&proxy)?;
            Ok(Self { hwnd, _gfx: gfx, sprite: icon })
        })();
        if result.is_err() {
            unsafe { let _ = DestroyWindow(hwnd); }
        }
        result
    }
}


impl Drop for BounceWindow {
    fn drop(&mut self) {
        unsafe { let _ = DestroyWindow(self.hwnd); }
    }
}

impl Item {
    fn end_bounce(&mut self) {
        if self.bounce_window.is_none() && (self.looping || self.bounce_until.is_some()) {
            let _ = self.sprite.StopAnimation(&HSTRING::from("Offset"));
            let _ = self.sprite.StopAnimation(&HSTRING::from("Scale"));
            let _ = self.sprite.SetOffset(self.sprite_rest);
            let _ = self.sprite.SetScale(v3(1., 1., 1.));
        }
        self.looping = false;
        self.bounce_until = None;
        self.hops = None;
        if let Some(overlay) = self.bounce_window.take() {
            let _ = self.sprite.SetIsVisible(true);
            drop(overlay);
        }
    }
}

fn bounce_settle_delay(end: std::time::Instant, now: std::time::Instant) -> Option<u32> {
    // Give the compositor two frames at 60 Hz to present the final resting position.
    let end = end + std::time::Duration::from_millis(34);
    (end > now).then(|| end.duration_since(now).as_millis() as u32 + 1)
}

#[cfg(test)]
fn start_bounce(c: &Compositor, sprite: &SpriteVisual, base: f32, rest: Vector3, until: &mut Option<std::time::Instant>, now: std::time::Instant) -> Result<()> {
    bounce_axis(c,sprite,base,rest,until,now,false,false)
}

fn bounce_axis(c: &Compositor, sprite: &SpriteVisual, base: f32, rest: Vector3, until: &mut Option<std::time::Instant>, now: std::time::Instant, side: bool, repeat: bool) -> Result<()> {
    // Rapid clicks leave the current bounce playing. The clock allows a new bounce as soon as
    // the previous sequence is due to finish, regardless of when the compositor retires it.
    if until.is_some_and(|end| now < end) {
        return Ok(());
    }
    // With liquid glass, a starting app hops evenly until its window shows.
    let hops = !repeat && crate::motion::soft();
    let (frames, total) = if hops { (crate::motion::hop_path(base), crate::motion::ms_dock(crate::motion::HOP_MS) as f32) } else { crate::motion::bounce_path(base) };
    let duration = total.round() as u32;
    let linear = c.CreateLinearEasingFunction()?;
    // Keep the original resting position even if a previous animation moved the sprite.
    let size = sprite.Size()?;
    sprite.SetCenterPoint(v3(size.X / 2.0, size.Y, 0.0))?;
    let up = c.CreateVector3KeyFrameAnimation()?;
    let squash = c.CreateVector3KeyFrameAnimation()?;
    for &(t, y, sx, sy) in &frames {
        up.InsertKeyFrameWithEasingFunction(t, if side {v3(rest.X,rest.Y+y*0.58,rest.Z)} else {v3(rest.X, rest.Y + y, rest.Z)}, &linear)?;
        squash.InsertKeyFrameWithEasingFunction(t, v3(sx, sy, 1.0), &linear)?;
    }
    for a in [&up, &squash] {
        a.SetDuration(ms(duration))?;
        if repeat { a.SetIterationBehavior(AnimationIterationBehavior::Forever)?; }
        if hops { a.SetIterationCount(crate::motion::HOPS_MOST)?; }
        a.SetStopBehavior(AnimationStopBehavior::SetToFinalValue)?;
    }
    sprite.StartAnimation(&HSTRING::from("Offset"), &up)?;
    if let Err(error) = sprite.StartAnimation(&HSTRING::from("Scale"), &squash) {
        let _ = sprite.StopAnimation(&HSTRING::from("Offset"));
        return Err(error);
    }
    let times = if hops { crate::motion::HOPS_MOST as u64 } else { 1 };
    *until = (!repeat).then(|| now + std::time::Duration::from_millis(u64::from(duration) * times));
    Ok(())
}

#[cfg(test)]
mod bounce_tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn the_overlay_waits_for_the_bounce_and_the_final_compositor_frame() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let end = now + Duration::from_millis(300);
        assert_eq!(bounce_settle_delay(end, now), Some(335));
        assert_eq!(bounce_settle_delay(end, end), Some(35));
        assert_eq!(bounce_settle_delay(end, end + Duration::from_millis(34)), None);
    }

    #[test]
    #[ignore = "requires a Windows desktop compositor"]
    fn the_click_through_layer_keeps_an_existing_bounce_until_it_finishes() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE,
                w!("STATIC"), PCWSTR::null(), WS_POPUP, -30000, -30000, 180, 130,
                None, None, None, None,
            ).unwrap()
        };
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let slot = gfx.compositor.CreateContainerVisual().unwrap();
        let sprite = gfx.compositor.CreateSpriteVisual().unwrap();
        let brush = gfx.compositor.CreateColorBrushWithColor(color((70, 200, 120, 255))).unwrap();
        sprite.SetBrush(&brush).unwrap();
        sprite.SetSize(v2(32.0, 32.0)).unwrap();
        let overlay = BounceWindow::new(&gfx, &slot, &sprite).unwrap();
        unsafe {
            let pass_through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
            assert_eq!(GetWindowLongPtrW(overlay.hwnd, GWL_EXSTYLE) & pass_through, pass_through);
            assert_eq!(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & pass_through, 0);
            let _ = ShowWindow(overlay.hwnd, SW_SHOWNOACTIVATE);
        }

        let c = &gfx.compositor;
        let rest = v3(0.0, 0.0, 0.0);
        let now = std::time::Instant::now();
        let mut until = None;
        start_bounce(c, &overlay.sprite, 32.0, rest, &mut until, now).unwrap();
        let end = until.unwrap();
        for n in 1..=12 {
            let at = now + std::time::Duration::from_millis(n * 30);
            start_bounce(c, &overlay.sprite, 32.0, rest, &mut until, at).unwrap();
            assert_eq!(until, Some(end));
        }
        start_bounce(c, &overlay.sprite, 32.0, rest, &mut until, end).unwrap();
        assert!(until.unwrap() > end);

        drop(overlay);
        drop(gfx);
        unsafe { DestroyWindow(hwnd).unwrap(); }
    }
}

struct ItemSpec {
    key: String,
    name: String,
    launch: String,
    args: String,
    icon_paths: Vec<String>,
    target: Target,
    pin_index: Option<usize>,
    bin: bool,
}

impl ItemSpec {
    fn pinned(i: usize, p: &PinnedApp) -> ItemSpec {
        let target = if crate::folders::is_folder(p) { Target::default() } else { apps::resolve_target(&p.path) };
        let mut icon_paths = vec![p.path.clone()];
        if let Some(exe) = &target.exe && !exe.eq_ignore_ascii_case(&p.path) {
            icon_paths.push(exe.clone());
        }
        ItemSpec {
            // Keyed by path (not position) so a reordered icon keeps its visual and glides.
            key: format!("pin:{}", p.path.to_lowercase()),
            name: if p.name.is_empty() && crate::folders::is_folder(p) { crate::lang::t("Folder").into() } else if p.name.is_empty() { p.path.clone() } else { p.name.clone() },
            launch: p.path.clone(),
            args: p.args.clone(),
            icon_paths,
            target,
            pin_index: Some(i),
            bin: false,
        }
    }
}

/// The pinned spot for a drop at `x`, from `l`, where the icons are without the gap (so the gap
/// opening doesn't move the spot it's for).
fn drop_gap(items: &[Item], l: &Layout, x: f32) -> usize {
    let mut pinned: Vec<(usize, f32)> = items.iter().enumerate().filter_map(|(i, it)| it.pin_index.map(|p| (p, l.centers[i]))).collect();
    pinned.sort_by_key(|(p, _)| *p);
    let centres: Vec<f32> = pinned.into_iter().map(|(_, c)| c).collect();
    crate::filedrop::drop_slot(&centres, x)
}

fn running_key(w: &WinInfo) -> String {
    match w.aumid.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => format!("run:{id}"),
        None if !w.exe.is_empty() => format!("run:{}", w.exe),
        None if w.pid != 0 => format!("unknown:{}", w.pid),
        None => format!("unknown-window:{:?}", w.hwnd),
    }
}

// A weak match must never shadow another pin's exact identity.
fn matching_pin<'a>(targets: impl Iterator<Item=&'a Target>, w: &WinInfo) -> Option<usize> {
    let mut exact = None;
    let mut fallback = None;
    let mut ambiguous = false;
    let name = apps::file_name(&w.exe);
    for (i, target) in targets.enumerate() {
        if let (Some(a), Some(b)) = (&target.aumid, &w.aumid) {
            if !a.is_empty() && a == b { return Some(i); }
            // Distinct explicit app IDs identify separate apps even when they
            // share a host executable (for example browser-installed apps).
            if !a.is_empty() && !b.is_empty() { continue; }
        }
        if !w.exe.is_empty() && target.exe.as_ref() == Some(&w.exe) {
            exact.get_or_insert(i);
        }
        if !name.is_empty() && name != "update.exe" && target.exe_name.as_ref() == Some(&name) {
            ambiguous |= fallback.replace(i).is_some();
        }
    }
    exact.or(if ambiguous { None } else { fallback })
}

// ---------------------------------------------------------------- live values

/// Makes `property` of `target` follow `expr`, evaluated by the compositor every frame.
fn bind<T: Interface>(c: &Compositor, target: &T, property: &str, expr: &str, refs: &[(&str, &CompositionPropertySet)]) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    for (name, set) in refs {
        ex.SetReferenceParameter(&HSTRING::from(*name), *set)?;
    }
    target.cast::<CompositionObject>()?.StartAnimation(&HSTRING::from(property), &ex)
}

/// How big an icon is `away` px from the mouse.
fn grown(away: f32, range: f32, mag: f32) -> f32 {
    let t = (away.abs() / range.max(1.0)).min(1.0);
    1.0 + (mag - 1.0) * (0.5 + 0.5 * (std::f32::consts::PI * t).cos())
}

/// How much wider icons `base` wide with their middles at `centers` get at most, wherever the mouse is.
fn most_growth(centers: &[f32], base: f32, range: f32, mag: f32) -> f32 {
    if mag <= 1.0 {
        return 0.0;
    }
    let at = |mouse: f32| centers.iter().map(|c| (grown(mouse - c, range, mag) - 1.0) * base).sum::<f32>();
    centers.iter().copied().chain(centers.windows(2).map(|p| (p[0] + p[1]) / 2.0)).map(at).fold(0.0, f32::max)
}

/// How much of a dock `width` wide its widgets leave free for icons that grow by `growth` px (no
/// more than a tenth: on a full dock the icons then grow less, instead of the widgets going).
fn room_to_grow(growth: f32, width: f32) -> f32 {
    growth.min(width * 0.1).ceil()
}

/// The most the icons can grow (up to `mag`) when that takes `growth` px and there are `room`.
fn fitting_mag(mag: f32, growth: f32, room: f32) -> f32 {
    if growth <= room || growth <= 0.0 { mag } else { 1.0 + (mag - 1.0) * (room / growth).clamp(0.0, 1.0) }
}

#[test]
fn icons_grow_only_as_far_as_theres_room() {
    let centers: Vec<f32> = (0..9).map(|i| 24.0 + i as f32 * 56.0).collect();
    let growth = most_growth(&centers, 48.0, 140.0, 2.0);
    assert!(growth > 48.0 && growth < 9.0 * 48.0, "{growth}");
    assert_eq!(most_growth(&centers, 48.0, 140.0, 1.0), 0.0);
    assert_eq!(fitting_mag(2.0, growth, growth + 1.0), 2.0);
    let less = fitting_mag(2.0, growth, growth / 3.0);
    assert!((most_growth(&centers, 48.0, 140.0, less) - growth / 3.0).abs() < 0.5);
    assert_eq!(fitting_mag(2.0, growth, -5.0), 1.0);
}

#[test]
fn a_full_dock_on_a_small_screen_stays_on_it() {
    // Widgets on both sides take all but the room to grow, whatever the icons' size and number.
    for (base, icons) in [(36.0, 5), (48.0, 9), (64.0, 12)] {
        let centers: Vec<f32> = (0..icons).map(|i| base / 2.0 + i as f32 * (base + 8.0)).collect();
        for mag in [1.0, 1.25, 1.6, 2.5, 4.0] {
            let range = 2.5 * (base + 8.0);
            let free = room_to_grow(most_growth(&centers, base, range, mag), 1366.0);
            let mag = fitting_mag(mag, most_growth(&centers, base, range, mag), free);
            assert!(most_growth(&centers, base, range, mag) <= free + 0.5, "{base} {icons} {mag}");
        }
    }
}

/// How much a widget's new picture shows as it takes over, and the one before. One fades into the
/// other as `f.P` goes from 0 to 1, unless they slide (`f.T` isn't 0): then both show in full.
const TAKEOVER_IN: &str = "(f.T == 0) ? Clamp(f.P * 1.6, 0, 1) : 1";
const TAKEOVER_OUT: &str = "(f.T == 0) ? (1 - Clamp(f.P * 1.6, 0, 1)) : ((Abs(f.Y) > 0.01) ? 1 : 0)";

/// How much of what it stands on shows (it comes in with the widget, and stays as pictures change).
const GROUND_IN: &str = "f.B";

/// Where a sliding widget's pictures are: the new one `f.Y` px from its place, going to 0, and
/// the one before right behind it, `f.T` px away (above if more than zero), like a list turned by
/// the wheel. They never lie over each other.
pub(crate) const SLIDE_IN: &str = "f.Y";
pub(crate) const SLIDE_OUT: &str = "f.Y - f.T";

fn bind_takeover(c: &Compositor, incoming: &CompositionSurfaceBrush, outgoing: &CompositionSurfaceBrush, fx: &CompositionPropertySet, side: bool) -> Result<()> {
    for (brush, at) in [(incoming, SLIDE_IN), (outgoing, SLIDE_OUT)] {
        bind(c, brush, "Offset", &if side { format!("Vector2({at}, 0)") } else { format!("Vector2(0, {at})") }, &[("f", fx)])?;
    }
    Ok(())
}

/// Writes a live value immediately (shown on the next frame).
fn set(p: &CompositionPropertySet, name: &str, v: f32) {
    let _ = p.InsertScalar(&HSTRING::from(name), v);
}

/// Jumps a live value to `v`, cancelling any glide in progress.
fn snap(p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32) {
    let n = HSTRING::from(name);
    let _ = p.StopAnimation(&n);
    let _ = p.InsertScalar(&n, v);
    *last = v;
}

fn animate_layout_value(c: &Compositor, props: &CompositionPropertySet, name: &str, start: f32, end: f32, duration: u32) {
    let run = || -> Result<()> {
        let animation = c.CreateScalarKeyFrameAnimation()?;
        let ease = c.CreateCubicBezierEasingFunction(v2(0.2, 0.75), v2(0.25, 1.0))?;
        animation.InsertKeyFrame(0.0, start)?;
        animation.InsertKeyFrameWithEasingFunction(1.0, end, &ease)?;
        animation.SetDuration(ms(duration.saturating_mul(2)))?;
        props.StartAnimation(&HSTRING::from(name), &animation)
    };
    let _ = run();
}

/// Glides a live value to `v` (from wherever it is now). Does nothing if already heading there.
/// Like `glide`, with its own easing curve (the cubic Bezier's two control points).
fn glide_eased(c: &Compositor, p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32, duration_ms: u32, curve: ((f32, f32), (f32, f32))) {
    *last = v;
    let run = || -> Result<()> {
        let ease = c.CreateCubicBezierEasingFunction(v2(curve.0.0, curve.0.1), v2(curve.1.0, curve.1.1))?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        a.InsertKeyFrameWithEasingFunction(1.0, v, &ease)?;
        a.SetDuration(ms(duration_ms))?;
        p.StartAnimation(&HSTRING::from(name), &a)
    };
    if run().is_err() {
        snap(p, name, last, v);
    }
}

fn glide(c: &Compositor, p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32, duration_ms: u32) {
    glide_on(c, p, name, last, v, duration_ms, dock_spring(), 0);
}

/// Like `glide`, without the give: for the dock's own edges, which must not pass the area kept
/// for them (see `set_rest_region`).
fn glide_firm(c: &Compositor, p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32, duration_ms: u32) {
    glide_on(c, p, name, last, v, duration_ms, firm_spring(), 0);
}

fn firm_spring() -> &'static (Vec<(f32, f32)>, f32) {
    static S: std::sync::OnceLock<(Vec<(f32, f32)>, f32)> = std::sync::OnceLock::new();
    S.get_or_init(|| crate::morph::spring(1.0, 320.0))
}

fn glide_on(c: &Compositor, p: &CompositionPropertySet, name: &str, last: &mut f32, v: f32, duration_ms: u32, spring: &(Vec<(f32, f32)>, f32), delay: u32) {
    if (*last - v).abs() < 0.01 {
        return;
    }
    // The picture has already been redrawn at the new width. Move its glass and all adjoining
    // edges to the same layout in this frame. The springs resume as soon as the grip is released.
    if duration_ms == 0 || crate::widgets::resize_held() {
        snap(p, name, last, v);
        return;
    }
    crate::liquid::gliding(duration_ms);
    *last = v;
    // On a spring with a little give, from wherever it is now (so a change mid-way turns round
    // smoothly). It takes as long as the spring needs, scaled by the dock's speed setting
    // (140 ms, the default, is the spring's own pace).
    let (frames, total) = spring;
    let run = || -> Result<()> {
        let linear = c.CreateLinearEasingFunction()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        for &(t, x) in frames.iter().skip(1) {
            a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + ({v:.3} - this.StartingValue) * {x:.5}")), &linear)?;
        }
        if delay > 0 { a.SetDelayTime(ms(delay))?; }
        a.SetDuration(ms((total * duration_ms as f32 / 140.0).round().max(1.0) as u32))?;
        p.StartAnimation(&HSTRING::from(name), &a)
    };
    if run().is_err() {
        snap(p, name, last, v);
    }
}

/// How near the top of its window an icon dragged off the dock stops, leaving room for "Remove".
fn remove_room(s: f32) -> f32 {
    34.0 * s
}

/// How long an icon's place waits for its picture, and how long the picture takes to come in.
const ART_WAIT: std::time::Duration = std::time::Duration::from_millis(2000);
const ART_IN_MS: u32 = 120;
/// How much smaller an icon is drawn while held down, and how long it takes to get there.
const DIP: f32 = 0.14;
const PRESS_MS: u32 = 90;
/// How long something takes to leave in the Windows looks, on Windows' own curve for that, and
/// the size it's at when it's gone.
const EXIT_MS: u32 = 167;
const EXIT_CURVE: ((f32, f32), (f32, f32)) = ((0.7, 0.0), (1.0, 0.5));
const LEFT_SIZE: f32 = 0.6;

/// How long the icons take to swell under the pointer (`on`), or to go back: a bit longer than the
/// other animations, within bounds at normal speed, and scaled as a whole by the overall `speed` (%).
fn swell_ms(icons: f32, speed: f32, on: bool) -> u32 {
    let at_normal = if on { (icons * 2.0).clamp(160.0, 900.0) } else { (icons * 1.6).clamp(140.0, 700.0) };
    crate::motion::scaled(at_normal, speed, 100.0).round().max(1.0) as u32
}

/// The spring things on the dock slide on (worked out once).
fn return_ms(dur:u32)->u32 {
    let spring=(dock_spring().1*dur as f32/140.).ceil() as u32;
    spring.max((dur as f32*1.6).clamp(140.,700.) as u32)+64
}

fn dock_spring() -> &'static (Vec<(f32, f32)>, f32) {
    static S: std::sync::OnceLock<(Vec<(f32, f32)>, f32)> = std::sync::OnceLock::new();
    S.get_or_init(|| crate::morph::spring(0.7, 320.0))
}

pub fn startup_enabled() -> bool {
    crate::startup::enabled()
}

/// Turns starting with Windows on or off, the way chosen in Settings (see `startup`).
pub fn set_startup(on: bool) {
    crate::startup::set(on);
}

pub const START_MENU_SHORTCUT: &str = "Not Another Dock.lnk";
pub const LEGACY_START_MENU_SHORTCUT: &str = "Harbor Dock.lnk";

pub fn start_menu_directory() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs")
    })
}

/// Puts Not Another Dock in the Start menu (that's where Windows search finds apps), and keeps the
/// shortcut, and the start-with-Windows entry if it's on, pointing at this copy of the program.
/// COM must be set up on this thread.
pub fn register_app() {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let Ok(exe) = std::env::current_exe() else { return };
    let exe_s = exe.display().to_string();
    crate::startup::refresh();
    let Some(programs) = start_menu_directory() else { return };
    let link_path = programs.join(START_MENU_SHORTCUT);
    let legacy_link = programs.join(LEGACY_START_MENU_SHORTCUT);
    let link_h = HSTRING::from(link_path.display().to_string());
    const DESCRIPTION: PCWSTR = w!("A lightweight dock for Windows");
    unsafe {
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return };
        let Ok(file) = link.cast::<IPersistFile>() else { return };
        // Update the description on existing shortcuts without changing their other properties.
        if link_path.exists() && file.Load(&link_h, STGM_READ).is_ok() {
            let mut buf = [0u16; 1024];
            if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_ok() {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case(&exe_s) {
                    let mut description = [0u16; 128];
                    if link.GetDescription(&mut description).is_ok()
                        && DESCRIPTION.as_wide() != &description[..description.iter().position(|&c| c == 0).unwrap_or(description.len())]
                        && link.SetDescription(DESCRIPTION).is_ok()
                    {
                        let _ = file.Save(&link_h, true);
                    }
                    let _ = std::fs::remove_file(&legacy_link);
                    return;
                }
            }
        }
        let Ok(link) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return };
        let _ = link.SetPath(&HSTRING::from(exe_s.as_str()));
        if let Some(dir) = exe.parent() {
            let _ = link.SetWorkingDirectory(&HSTRING::from(dir.display().to_string()));
        }
        let _ = link.SetDescription(DESCRIPTION);
        let _ = link.SetIconLocation(&HSTRING::from(exe_s.as_str()), 0);
        if let Ok(file) = link.cast::<IPersistFile>() {
            if file.Save(&link_h, true).is_ok() {
                let _ = std::fs::remove_file(&legacy_link);
            }
        }
    }
}

// -------------------------------------------------------------------- now playing

// -------------------------------------------------------------------- widgets

/// A widget held down with the left button.
#[derive(Clone)]
enum Held {
    /// Pressed on part of it; not moved yet (a click, or a move after 6 px).
    Press { i: usize, x0: f32, dx: f32 },
    /// A slider in it has the drag.
    Slider(usize),
    /// Being moved: its slot, the mouse's distance from its left edge, where its left edge
    /// is now, and the order before (to put back).
    Move { n: u32, dx: f32, left: f32, before: Vec<(crate::widgets::Strip, crate::widgets::WidgetId)> },
    /// Being made wider or narrower: which, and the mouse x and its width at the start.
    /// `left`: the left edge was grabbed (dragging it left makes the widget wider).
    Resize { i: usize, x0: f32, w0: f32, left: bool, scale: f32, extent: f32, anchor: f32 },
}

thread_local! {
    /// The widget whose right-click menu is open.
    static MENU_WIDGET: std::cell::Cell<Option<crate::widgets::WidgetId>> = const { std::cell::Cell::new(None) };
    /// The widget whose list is open (by its place), kept up to date by `TIMER_LIST`.
    /// The widget whose list shows (`LIST_WIDGET`) shows as a whole panel, this item large.
    static PANEL_PICK: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static LIST_WIDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// The mouse is on a widget's edge (or resizing one): the left-right arrows.
    static VERTICAL_GRIP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GRIP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the dock's pointer should be the left-right arrows (WM_SETCURSOR).
pub fn vertical_grip() -> bool { VERTICAL_GRIP.with(|g| g.get()) }

pub fn grip_cursor() -> bool {
    GRIP.with(|g| g.get())
}

/// Use the clicked monitor even if the dock is transparent or another app
/// under the pointer is DPI-unaware.
pub fn flyout_dpi(zone: RECT) -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(MonitorFromRect(&zone, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(96) as f32 / 96. * crate::access::text_scale()
}

/// Whether a panel opens below the button at `zone`, from a bar along the top of the screen: that
/// one gives its own bottom edge as the limit.
pub fn opens_down(zone: RECT, limit: i32, screen: RECT) -> bool {
    limit == zone.bottom && limit < (screen.top + screen.bottom) / 2
}

pub fn flyout_space(zone: RECT, limit: i32, screen: RECT, dpi: f32) -> (i32, i32) {
    let gap = (10. * dpi).ceil() as i32;
    if opens_down(zone, limit, screen) {
        return ((screen.right - screen.left - 2 * gap).max(1), (screen.bottom - limit - 2 * gap).max(1));
    }
    let width = if limit == screen.bottom && zone.top != limit {
        (screen.right - zone.right).max(zone.left - screen.left)
    } else { screen.right - screen.left };
    ((width - 2 * gap).max(1), (limit.min(screen.bottom) - screen.top - 2 * gap).max(1))
}

#[test]
fn flyouts_reserve_both_margins_and_side_rail() {
    let screen = RECT { left: -800, right: 0, top: -100, bottom: 500 };
    for left in [-800, -120] {
        let zone = RECT { left, right: left + 120, top: 320, bottom: 400 };
        assert_eq!(flyout_space(zone, 500, screen, 2.), (640, 560));
        assert_eq!(flyout_space(zone, 320, screen, 1.5), (770, 390));
    }
}

/// Side docks pass the monitor bottom as a limit, not an anchor.
/// Center the panel on the clicked zone, sliding only as far as necessary
/// to keep it visible. Bottom docks already supply their preferred bounds.
pub fn flyout_rect(zone: RECT, limit: i32, screen: RECT, margin: i32, normal: RECT) -> RECT {
    let w = normal.right - normal.left;
    let h = normal.bottom - normal.top;
    if opens_down(zone, limit, screen) {
        return RECT { top: limit + margin, bottom: limit + margin + h, ..normal };
    }
    if limit != screen.bottom || zone.top == limit { return normal; }
    let x = if zone.left + zone.right < screen.left + screen.right {
        zone.right + margin
    } else {
        zone.left - w - margin
    };
    let y = zone.top + (zone.bottom - zone.top - h) / 2;
    let left = crate::gfx::fit(x, screen.left + margin, screen.right - w - margin);
    let top = crate::gfx::fit(y, screen.top + margin, screen.bottom - h - margin);
    RECT { left, top, right: left + w, bottom: top + h }
}

#[test]
fn flyouts_from_the_top_bar_open_below_it() {
    let screen = RECT { left: 0, top: -1080, right: 1920, bottom: 0 };
    let zone = RECT { left: 1700, top: -1077, right: 1740, bottom: -1050 };
    assert!(opens_down(zone, zone.bottom, screen));
    assert_eq!(flyout_space(zone, zone.bottom, screen, 1.), (1900, 1030));
    let above = RECT { left: 1540, top: -1560, right: 1900, bottom: -1060 };
    assert_eq!(flyout_rect(zone, zone.bottom, screen, 10, above), RECT { left: 1540, top: -1040, right: 1900, bottom: -540 });
    // A dock's own buttons keep opening upwards, and a side dock's sideways.
    let low = RECT { left: 1700, top: -50, right: 1740, bottom: -10 };
    assert!(!opens_down(low, -60, screen) && !opens_down(low, screen.bottom, screen) && !opens_down(low, low.bottom, screen));
}

#[test]
fn side_flyouts_follow_the_button_on_both_edges() {
    let screen = RECT { left: -1920, top: -200, right: 0, bottom: 1240 };
    let normal = RECT { left: -400, top: 1072, right: -130, bottom: 1230 };
    for (left, expected) in [(-1916, -1826), (-84, -364)] {
        let zone = RECT { left, right: left + 80, top: 880, bottom: 912 };
        let panel = flyout_rect(zone, screen.bottom, screen, 10, normal);
        assert_eq!(panel.left, expected);
        assert_eq!(panel.top + panel.bottom, zone.top + zone.bottom);
        assert_eq!(flyout_rect(zone, zone.top, screen, 10, normal), normal);
        for (top, expected_y) in [(-198, -190), (1204, 1072)] {
            let near_edge = RECT { top, bottom: top + 32, ..zone };
            assert_eq!(flyout_rect(near_edge, screen.bottom, screen, 10, normal).top, expected_y);
        }
    }
}

fn physical_bounds(edge:config::Edge, depth:i32, r:RECT) -> RECT {
    use config::Edge;
    match edge {
        Edge::Left => RECT { left:depth-r.bottom,top:r.left,right:depth-r.top,bottom:r.right },
        Edge::Right => RECT { left:r.top,top:r.left,right:r.bottom,bottom:r.right },
        Edge::Bottom => r,
    }
}

fn axis_matrix(edge:config::Edge, depth:f32, inverse:bool) -> windows::Foundation::Numerics::Matrix4x4 {
    use config::Edge;
    use windows::Foundation::Numerics::Matrix4x4;
    let mut m = Matrix4x4 { M33:1., M44:1., ..Default::default() };
    match edge {
        Edge::Bottom => {m.M11=1.;m.M22=1.;}
        Edge::Left if inverse => {m.M12= -1.;m.M21=1.;m.M42=depth;}
        Edge::Left => {m.M12=1.;m.M21= -1.;m.M41=depth;}
        Edge::Right => {m.M12=1.;m.M21=1.;}
    }
    m
}

#[test]
fn side_rails_keep_their_reveal_strip_at_the_outer_edge() {
    let r=RECT{left:100,top:157,right:300,bottom:160};
    assert_eq!(physical_bounds(config::Edge::Left,160,r),RECT{left:0,top:100,right:3,bottom:300});
    assert_eq!(physical_bounds(config::Edge::Right,160,r),RECT{left:157,top:100,right:160,bottom:300});
}

fn widget_scale(cfg: &Config, m: &Metrics) -> f32 {
    m.s * ((cfg.layout.icon_size + 2. * cfg.layout.padding) / 70.).clamp(0.45, 1.4)
}

fn widget_ctx<'a>(gfx: &'a Gfx, cfg: &'a Config, m: &Metrics, c: &'a Compositor, id: crate::widgets::WidgetId, hover: Option<usize>, pressed: Option<usize>, width: Option<f32>) -> crate::widgets::Ctx<'a> {
    crate::widgets::Ctx { gfx, c, cfg, id, h: m.plate_h, s: widget_scale(cfg, m), radius: (cfg.layout.corner_radius * m.s).min(m.plate_h / 2.0), light: cfg.glass().light && !crate::cards::win::chips::on_colour(cfg, id), hover, pressed, width, preferred_form: None }
}

mod a11y;
pub(crate) mod pour;
pub(crate) use a11y::SURFACE as KEYBOARD;
mod squash;
mod widget_strip;

// -------------------------------------------------------------------- status area

/// The clock-and-tray island right of the apps: overflow button, tray icons,
/// network/sound/battery and the clock, on its own piece of glass. The back layer (hover
/// highlight, overflow button) is one picture; each tray icon and the system icons with the
/// clock are pieces of their own that slide to their places, like the apps' icons, when tray
/// icons come, go or are dragged around. Each is drawn again only when what it shows changes.
pub struct StatusArea {
    island: ContainerVisual,
    /// Everything on the glass, so search can move, cut and fade it as one.
    pod: ContainerVisual,
    highlight:SpriteVisual,
    /// The corner radius its mask was last drawn with.
    highlight_r: f32,
    sprite: SpriteVisual,
    surface: CompositionDrawingSurface,
    /// The network, sound and battery icons and the clock, and what they were last drawn with.
    tail: SpriteVisual,
    tail_surface: CompositionDrawingSurface,
    tail_drawn: String,
    /// Where the tail piece and the glass's width are heading (as last given to the compositor).
    tx: f32,
    tw: f32,
    /// The tray icons next to the clock, by key.
    icons: HashMap<String, TrayPiece>,
    /// While a tray icon is dragged: the place among the others where it would land (the gap
    /// they open for it).
    tray_gap: Option<usize>,
    width: f32,
    /// The rail scale it was last drawn at (see `sharpen_status`).
    density: f32,
    /// Each zone's [left, right] within the area: the overflow button (if shown), tray icons,
    /// then system icons, then the clock.
    zones: Vec<[f32; 2]>,
    /// The "^" button is shown (some icons are in the overflow).
    overflow: bool,
    /// Tray icon keys and tooltips shown next to the clock, in zone order.
    tray_keys: Vec<String>,
    tray_tips: Vec<String>,
    /// The keyboard language shows between the tray icons and the system icons.
    language: bool,
    hover: Option<usize>,
    pressed: Option<usize>,
    /// Resting left edge, as last given to the compositor.
    tl: f32,
    /// Seconds until Windows' tray-icon settings are read again.
    promo_countdown: u32,
    /// The clock shows the notifications dot.
    dot: bool,
    /// The zone drawn lit (its panel open).
    lit: Option<usize>,
    /// A tray icon held down: its key, where it was pressed, and whether it is being dragged.
    tray_drag: Option<(String, (f32, f32), bool)>,
}

/// The status island's left edge in the dock window, worked out by the compositor: resting,
/// blended into its magnified place by the hover amount.
const STATUS_LEFT: &str = "(g.TL + g.H * g.TM)";

/// One tray icon next to the clock: its picture and where it is heading.
struct TrayPiece {
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    /// Its own live values: X, its left edge in the island, and Y, its top.
    props: CompositionPropertySet,
    x: f32,
    /// The picture it was drawn from, and at what size.
    img: Option<Rc<(Vec<u8>, u32, u32)>>,
    size: f32,
    /// The pixels it was drawn at (smaller than `size` on a shrunken side rail).
    px: f32,
    /// Its size in the dock, which the rail's scale turns into exactly `px`, and the pill height
    /// it was centred in.
    shown: f32,
    plate_h: f32,
    /// Not placed yet: it appears where it belongs instead of sliding in from nowhere.
    fresh: bool,
    /// Hidden while dragged (the ghost under the mouse stands in for it).
    hidden: bool,
}

/// A tray icon's piece on the island, just above its back layer `base`; its place follows its
/// own X (see `Dock::place_tray_icons`) and Y (see `Dock::redraw_status`).
fn new_tray_piece(gfx: &Gfx, c: &Compositor, base: &SpriteVisual, g: Option<&CompositionPropertySet>, size: f32) -> Option<TrayPiece> {
    let g = g?;
    let make = || -> Result<TrayPiece> {
        let surface = gfx.new_surface(size, size)?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetBrush(&c.CreateSurfaceBrushWithSurface(&surface)?)?;
        visual.SetSize(v2(size, size))?;
        let props = c.CreatePropertySet()?;
        props.InsertScalar(&HSTRING::from("X"), 0.0)?;
        props.InsertScalar(&HSTRING::from("Y"), 0.0)?;
        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3({STATUS_LEFT} + p.X * g.SideScale, g.Top + g.TY + p.Y * g.SideHeight, 0)")))?;
        ex.SetReferenceParameter(&HSTRING::from("g"), g)?;
        ex.SetReferenceParameter(&HSTRING::from("p"), &props)?;
        visual.StartAnimation(&HSTRING::from("Offset"), &ex)?;
        // Not shown until it has been placed.
        visual.SetOpacity(0.0)?;
        base.Parent()?.Children()?.InsertAbove(&visual, base)?;
        Ok(TrayPiece { visual, surface, props, x: 0.0, img: None, size: 0.0, px: 0.0, shown: 0.0, plate_h: 0.0, fresh: true, hidden: false })
    };
    make().ok()
}

/// Fades a visual in over `dur` milliseconds (at once if animations are off).
fn fade_in(c: &Compositor, v: &SpriteVisual, dur: u32) {
    let run = || -> Result<()> {
        if dur == 0 {
            return v.SetOpacity(1.0);
        }
        v.SetOpacity(0.0)?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, 1.0)?;
        a.SetDuration(ms(dur))?;
        v.StartAnimation(&HSTRING::from("Opacity"), &a)
    };
    if run().is_err() {
        let _ = v.SetOpacity(1.0);
    }
}

/// What a status-area zone is.
#[derive(Clone, PartialEq)]
enum Zone {
    Overflow,
    Tray(String),
    Language,
    System,
    Clock,
}

mod tray;

/// Win+D: show the desktop (or bring the windows back).
fn show_desktop() {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let inputs = [key(VK_LWIN, false), key(VK_D, false), key(VK_D, true), key(VK_LWIN, true)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Milliseconds until just after the next whole second, so a clock showing seconds ticks on time.
pub fn next_second() -> u32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0);
    1000 - ms + 15
}
#[test]
#[ignore = "Requires two connected displays"]
fn minimize_targets_the_windows_own_display() {
    let displays = list_displays();
    assert!(displays.len() >= 2);
    unsafe {
        for screen in &displays {
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""),
                WS_POPUP, screen.rect.left + 100, screen.rect.top + 100, 80, 80, None, None, None, None).unwrap();
            ICON_SPOTS.with(|spots| {
                let mut spots = spots.borrow_mut();
                for display in &displays {
                    spots.insert(display.hmon.0 as isize, vec![(hwnd.0 as isize, display.rect)]);
                }
            });
            assert_eq!(icon_spot(hwnd), Some(screen.rect));
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
            assert!(IsIconic(hwnd).as_bool());
            assert_eq!(icon_spot(hwnd), Some(screen.rect));
            assert_eq!(restore_spot(hwnd).unwrap().1.0, screen.hmon.0);
            let other = displays.iter().find(|d| d.hmon != screen.hmon).unwrap();
            let icon = RECT { left: other.rect.left + 8, right: other.rect.left + 52,
                top: other.rect.top + 120, bottom: other.rect.top + 164 };
            ICON_SPOTS.with(|spots| {
                let mut docks = spots.borrow_mut();
                docks.clear();
                docks.insert(other.hmon.0 as isize, vec![(hwnd.0 as isize, icon)]);
            });
            assert_eq!(icon_spot(hwnd), Some(icon));
            assert_eq!(restore_spot(hwnd).unwrap().1.0, other.hmon.0);
            assert!(icon_spot(HWND::default()).is_none());
            let _ = ShowWindow(hwnd, SW_RESTORE);
            assert_eq!(icon_spot(hwnd), Some(icon));
            assert_eq!(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), screen.hmon);
            ICON_SPOTS.with(|spots| spots.borrow_mut().clear());
            DestroyWindow(hwnd).unwrap();
        }
    }
}

#[test]
#[ignore = "Needs two interactive displays"]
fn dock_click_moves_window_before_restore() {
    let displays = list_displays();
    assert!(displays.len() >= 2);
    unsafe {
        for (src, dst) in [(&displays[0], &displays[1]), (&displays[1], &displays[0])] {
            for (zoom, minimized) in [(false,false), (false,true), (true,false), (true,true)] {
                let hwnd = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!("Dock placement test"),
                    WS_OVERLAPPEDWINDOW, src.rect.left + 100, src.rect.top + 100, 400, 300, None, None, None, None).unwrap();
                let _ = ShowWindow(hwnd, if zoom { SW_SHOWMAXIMIZED } else { SW_SHOWNOACTIVATE });
                if minimized { let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE); }
                move_to_display(hwnd, dst.hmon);
                let stayed_minimized = IsIconic(hwnd).as_bool();
                let before = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if minimized { let _ = ShowWindow(hwnd, SW_RESTORE); }
                let after = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let maximized = IsZoomed(hwnd).as_bool();
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                let minimized_on = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                DestroyWindow(hwnd).unwrap();
                assert_eq!(minimized_on, dst.hmon);
                assert_eq!((stayed_minimized, before, after, maximized), (minimized, dst.hmon, dst.hmon, zoom),
                    "zoom={zoom} minimized={minimized}");
            }
        }
    }
}

#[test]
#[ignore = "Needs two interactive displays"]
fn launch_routes_only_the_matching_window_once() {
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
    let displays = list_displays();
    assert!(displays.len() >= 2);
    unsafe {
        let class = w!("HarborDockSettings");
        let instance = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap().0);
        assert_ne!(RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc), lpszClassName: class, hInstance: instance, ..Default::default()
        }), 0);
        let src = &displays[0];
        let dst = &displays[1];
        let hwnd = CreateWindowExW(WS_EX_APPWINDOW, class, w!("Dock launch test"), WS_OVERLAPPEDWINDOW,
            src.rect.left + 60, src.rect.top + 60, 360, 260, None, None, instance, None).unwrap();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        expect_launch("unrelated.exe", dst.hmon);
        route_launch(hwnd);
        assert_eq!(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), src.hmon);
        expect_launch(&std::env::current_exe().unwrap().to_string_lossy(), dst.hmon);
        route_launch(hwnd);
        assert_eq!(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), dst.hmon);
        move_to_display(hwnd, src.hmon);
        route_launch(hwnd);
        assert_eq!(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), src.hmon);
        LAUNCHES.with(|queue| queue.borrow_mut().clear());
        DestroyWindow(hwnd).unwrap();
        UnregisterClassW(class, instance).unwrap();
    }
}

#[test]
#[ignore="Needs interactive Windows composition"]
fn hidden_dock_search_layers(){
    unsafe {
        let _=windows::Win32::System::Com::CoInitializeEx(None,windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine=crate::gfx::Engine::new().unwrap();
        let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOREDIRECTIONBITMAP,w!("STATIC"),w!(""),WS_POPUP,0,0,1,1,None,None,None,None).unwrap();
        let gfx=Gfx::new(&engine,hwnd).unwrap();
        let mut d=Dock::new(hwnd,gfx,MonitorFromPoint(POINT::default(),MONITOR_DEFAULTTOPRIMARY));
        assert!(d.built);
        assert!(!d.items.is_empty());
        if d.self_blur() {
            let start = std::time::Instant::now();
            // A full-screen foreground app pauses capture. Simulate its exit
            // without showing or focusing the test window.
            d.visibility.hidden = false;
            d.visibility.stowed = false;
            d.sync_liquid();
            while d.visuals.liquid.as_ref().unwrap().pending_first_frame() && start.elapsed().as_secs() < 4 {
                crate::liquid::on_message(hwnd);
                d.on_liquid_frame();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(!d.visuals.liquid.as_ref().unwrap().pending_first_frame());
            println!("First capture drawn after dock construction in {:?}", start.elapsed());
        }
        d.cfg.layout.reserve_space=false;
        d.cfg.layout.dock_edge=config::Edge::Bottom;
        d.rebuild();
        let old = (d.cfg.behavior.auto_hide, d.cfg.behavior.smart_hide);
        d.cfg.behavior.auto_hide = true;
        d.cfg.behavior.smart_hide = true;
        for fg in [HWND::default(), GetDesktopWindow(), hwnd] {
            d.visibility.tucked = true;
            d.visibility.hide_owner = HWND::default();
            d.smart_hide_for(fg);
            assert!(!d.visibility.tucked, "closing the foreground window must release Smart Hide for {fg:?}, hover={} class={}", d.pointer.hovering, apps::class_name(fg));
        }
        // Hidden, it comes out for a window going into its icon, and stays until it's there.
        d.cfg.behavior.smart_hide = false;
        let (was_hidden, was_hovering) = (d.visibility.hidden, d.pointer.hovering);
        (d.visibility.hidden, d.visibility.tucked, d.pointer.hovering) = (false, true, false);
        d.come_for(5000);
        assert!(!d.visibility.tucked);
        d.tuck();
        assert!(!d.visibility.tucked, "the dock went while the window was still on its way");
        d.visibility.out_until = Some(std::time::Instant::now());
        d.tuck();
        assert!(d.visibility.tucked, "the dock stayed out after the window had gone in");
        // Not over a full-screen app.
        d.visibility.hidden = true;
        d.come_for(5000);
        assert!(d.visibility.tucked);
        d.visibility.hidden = was_hidden;
        d.untuck();
        d.pointer.hovering = was_hovering;
        (d.cfg.behavior.auto_hide, d.cfg.behavior.smart_hide) = old;
        let plate=d.visuals.plate.clone().unwrap();
        for enabled in [true,false,true] {
            d.cfg.behavior.recycle_bin = enabled;
            d.refresh();
            assert_eq!(d.items.iter().filter(|item| item.bin).count(), usize::from(enabled));
            assert_eq!(d.visuals.plate.as_ref(),Some(&plate));
        }
        assert_eq!(Some(plate.Parent().unwrap()),d.visuals.whole);
        assert_eq!(d.items[0].slot.Parent().unwrap(),*d.visuals.app_layer.as_ref().unwrap());
        if d.cfg.status.status_area && !d.cfg.layout.dock_edge.side(){assert!(d.status.is_some());}
        for whole in [false,true]{
            d.cfg.search.whole_dock=whole;
            d.search_visible(Some(d.search_anchor().0));
            assert!(d.search.bar.is_some());
            assert_eq!(Some(plate.Parent().unwrap()),d.visuals.whole);
            d.search_visible(None);
            assert!(d.search.bar.is_none());
            assert_eq!(d.visuals.plate.as_ref(),Some(&plate));
        }
        // Drawn again while search is open, the dock stays below the search window.
        let field=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_TOPMOST,w!("STATIC"),w!(""),WS_POPUP,0,0,1,1,None,None,None,None).unwrap();
        let below=|mut w: HWND| loop {
            match GetWindow(w,GW_HWNDNEXT) { Ok(next) if next==hwnd => break true, Ok(next) => w=next, Err(_) => break false }
        };
        d.search_visible(Some(d.search_anchor().0));
        assert!(below(field));
        d.rebuild();
        assert!(below(field));
        d.search_visible(None);
        d.rebuild();
        assert!(!below(field));
        DestroyWindow(field).unwrap();
        assert!(!IsWindowVisible(hwnd).as_bool());
        d.cfg.layout.reserve_space=false;
        // Leave room on both sides for the full grip travel. The live desktop
        // may already fill the rail and clamp a drag at the monitor boundary.
        d.cfg.pinned.truncate(1);
        d.cfg.behavior.show_running_apps = false;
        d.cfg.status.status_area = false;
        d.cfg.widgets = Default::default();
        d.cfg.widgets.resources = true;
        d.cfg.widgets.resources_cpu = true;
        d.cfg.widgets.resources_memory = true;
        d.cfg.widgets.resources_network = true;
        let original_widths = d.cfg.widgets.widget_widths.clone();
        for edge in [config::Edge::Left,config::Edge::Right,config::Edge::Bottom] {
            d.cfg.widgets.side_widget_forms.clear();
            d.cfg.layout.dock_edge=edge;
            d.rebuild();
            assert!(d.built);
            assert!(!d.items.is_empty());
            assert_eq!(d.status.is_some(),d.cfg.status.status_area);
            let mut bounds=RECT::default();
            GetWindowRect(hwnd,&mut bounds).unwrap();
            assert_eq!(bounds.bottom-bounds.top>bounds.right-bounds.left,edge.side());
            let p=d.physical(RECT{left:31,top:10,right:35,bottom:14});
            let (x,y) = d.local((p.left+p.right) as f32/2.,(p.top+p.bottom) as f32/2.);
            assert!((x-33.).abs()<1./d.rail_scale && (y-12.).abs()<1./d.rail_scale);
            if edge.side() {
                assert!(d.rest.widget_left.iter().all(|x|x.is_finite()));
                d.visibility.tucked = false;
                let i = d.strip.slots.iter().position(|w| w.widget.id() == crate::widgets::WidgetId::Resources).unwrap();
                let m = d.metrics();
                let y = m.win_h - m.plate_h / 2.;
                let w0 = d.strip.slots[i].content_width;
                let more = d.strip.slots[i].state.max - w0;
                for leading in [true, false] {
                    let start = d.layout.widget_left[i] + if leading { 2. } else { w0 - 2. };
                    assert_eq!(d.on_grip(start, y), Some((i, leading)));
                    let scale = d.rail_scale;
                    d.strip.held = Some(Held::Resize { i, x0: start * scale, w0, left: leading, scale, extent: w0, anchor: (d.layout.widget_left[i] + if leading { w0 } else { 0. }) * scale });
                    for (step, form) in [(0.1, 1), (0.2, 1), (1., 2), (2., 3), (0.1, 1), (1.8, 3), (0., 1)] {
                        let delta = more * 0.45 * step * if leading { -1. } else { 1. };
                        assert!(d.widget_drag_move((start + delta) * scale / d.rail_scale, y));
                        let slot = &d.strip.slots[i];
                        let expected = (w0 + delta.abs()).min(slot.state.max);
                        assert!((slot.state.w - expected).abs() < 1., "extent {} expected {expected}", slot.state.w);
                        let grip = d.layout.widget_left[i] + if leading { 2. } else { slot.state.w - 2. };
                        assert!((grip - start - delta).abs() < 2., "grip {grip} start {start} delta {delta}");
                        assert_eq!(d.strip.slots[i].form, Some(form));
                        assert_eq!(d.cfg.widgets.widget_widths, original_widths);
                        assert_eq!(d.strip.slots[i].zones[0][1], d.strip.slots[i].content_width);
                    }
                    d.strip.held = None;
                }
            }
        }
        drop(d);
        let _=DestroyWindow(hwnd);
    }
}

#[test]
#[ignore = "requires a Windows desktop compositor"]
fn offscreen_notification_bounce_and_acknowledgment() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            w!("STATIC"), w!(""), WS_POPUP, -30000, -30000, 1, 1, None, None, None, None).unwrap();
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let mut d = Dock::new(hwnd, gfx, MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
        d.cfg.pinned = vec![PinnedApp {
            name: "Test".into(), path: format!("{APPS_FOLDER}Test.Alert"), ..Default::default()
        }];
        d.cfg.behavior.hide_in_fullscreen = false;
        d.cfg.behavior.auto_hide = false;
        d.cfg.animation.reduce_motion = false;
        d.cfg.animation.bounce_on_launch = false;
        d.cfg.appearance.indicator_style = "dot".into();
        d.visibility.hidden = false;
        d.visibility.tucked = false;
        crate::notes::simulate_alert(None);
        d.refresh();
        assert_eq!(d.items[0].alert, crate::notes::Alert::Quiet);
        assert!(!d.items[0].looping);
        crate::notes::simulate_alert(Some("test.alert"));
        d.refresh();
        assert_eq!(d.items[0].alert, crate::notes::Alert::Pending);
        assert!(d.items[0].looping);
        let overlay = d.items[0].bounce_window.as_ref().map(|w| w.hwnd);
        std::thread::sleep(std::time::Duration::from_millis(1400));
        d.on_bounce_timer();
        d.refresh();
        assert!(d.items[0].looping);
        assert_eq!(d.items[0].bounce_window.as_ref().map(|w| w.hwnd), overlay);
        d.cfg.behavior.auto_hide = true;
        d.cfg.behavior.smart_hide = false;
        d.pointer.hovering = false;
        d.tuck();
        assert!(d.visibility.tucked && !d.items[0].looping);
        // On its way out the mouse goes through it, and moving over it doesn't bring it back.
        let through = || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TRANSPARENT.0 as isize != 0;
        assert!(through());
        d.on_mouse_move(10.0, 10.0);
        assert!(d.visibility.tucked && through());
        d.untuck();
        assert!(!through());
        assert!(d.items[0].looping);
        assert!(d.items[0].bounce_until.is_none());
        crate::notes::alerts(&["test.alert"]);
        d.refresh();
        assert_eq!(d.items[0].alert, crate::notes::Alert::Quiet);
        assert!(!d.items[0].looping);
        assert!(d.items[0].bounce_window.is_none());
        assert_eq!(d.items[0].mark_count, 0);
        crate::notes::simulate_alert(None);
        crate::notes::simulate_alert(Some("test.alert"));
        d.refresh();
        assert!(d.items[0].looping);
        crate::notes::simulate_alert(None);
        d.refresh();
        assert!(!d.items[0].looping);
        assert_eq!(d.items[0].alert, crate::notes::Alert::Quiet);
        d.cfg.animation.reduce_motion = true;
        crate::notes::simulate_alert(Some("test.alert"));
        d.refresh();
        assert_eq!(d.items[0].alert, crate::notes::Alert::Pending);
        assert!(d.items[0].bounce_until.is_none());
        assert!(!d.items[0].looping);
        crate::notes::simulate_alert(None);
        drop(d);
        let _ = DestroyWindow(hwnd);
    }
}

/// A look slider dragged in Settings must never take anything off the dock: the pieces that are
/// there take the new look. (Once, every step built the whole dock again, and only the clock was on
/// screen while the slider moved.)
#[test]
#[ignore = "Needs interactive Windows composition"]
fn glass_sliders_restyle_the_dock_that_is_there() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, -30000, -30000, 1, 1, None, None, None, None).unwrap();
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let mut d = Dock::new(hwnd, gfx, MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
        let mut cfg = d.cfg.clone();
        cfg.layout.dock_edge = config::Edge::Bottom;
        cfg.appearance.background_color = "liquid".into();
        cfg.behavior.show_in_recordings = true;
        cfg.status.status_area = true;
        // (With the top bar, the clock and the widgets live up there instead.)
        cfg.appearance.top_bar = false;
        cfg.pinned = vec![PinnedApp { path: std::env::current_exe().unwrap().to_string_lossy().into_owned(), ..Default::default() }];
        type Set = fn(&mut Config);
        let sliders: [(&str, Set); 7] = [
            ("liquid_rim", |c| c.appearance.liquid_rim = 92.0),
            ("liquid_bend", |c| c.appearance.liquid_bend = 3.0),
            ("liquid_follow", |c| c.appearance.liquid_follow = !c.appearance.liquid_follow),
            ("liquid_blur", |c| c.appearance.liquid_blur = 7.0),
            ("liquid_vivid", |c| c.appearance.liquid_vivid = 2.0),
            ("liquid_dark", |c| c.appearance.liquid_dark = 40.0),
            ("liquid_rim", |c| c.appearance.liquid_rim = 0.0),
        ];
        for recordings in [true, false] {
            cfg.behavior.show_in_recordings = recordings;
            d.apply_config(&cfg, if recordings { "shown" } else { "hidden" });
            assert!(d.built, "the dock couldn't be drawn");
            // (A dock built again takes the old one's place a moment later.)
            swapped(&mut d);
            let (plate, whole) = (d.visuals.plate.clone().unwrap(), d.visuals.whole.clone().unwrap());
            let slot = d.items[0].slot.clone();
            let island = d.status.as_ref().unwrap().island.clone();
            let same = |d: &Dock, key: &str| {
                assert!(d.visuals.plate.as_ref() == Some(&plate) && d.visuals.whole.as_ref() == Some(&whole), "{key}: the dock was built again");
                assert!(d.items[0].slot == slot && d.status.as_ref().unwrap().island == island, "{key}: something on the dock was made again");
                assert_eq!(d.gfx.root.Children().unwrap().Count().unwrap(), 1, "{key}");
            };
            // The edge's light is on layers of its own, lit again in place.
            let lit = |d: &Dock| d.visuals.shines.borrow().iter()
                .map(|p| p.on.Children().unwrap().Count().unwrap()).sum::<i32>();
            assert!(lit(&d) > 0);
            for (key, set) in sliders {
                let mut next = d.cfg.clone();
                set(&mut next);
                d.preview_settings(&next, key);
                same(&d, key);
                assert!(!d.previewing_layout, "{key}: it would be built again when let go");
                d.apply_config(&next, key);
                same(&d, key);
            }
            assert_eq!(lit(&d), 0, "no highlight asked for");
            d.apply_config(&cfg, "back");
            same(&d, "reset");
            assert!(lit(&d) > 0);
        }
        // What does need a new scene swaps it in whole: nothing of the old one is left behind,
        // and the new one shows.
        d.cfg.animation.reduce_motion = true;
        let mut next = d.cfg.clone();
        next.layout.reserve_space = !next.layout.reserve_space;
        let was = d.visuals.whole.clone();
        d.apply_config(&next, "rebuilt");
        assert!(d.visuals.whole != was);
        swapped(&mut d);
        // Every other setting that builds a new scene: the widgets and what they've gathered
        // stay, and nothing is left coming in.
        let held = |d: &Dock| d.strip.slots.iter().map(|s| (s.widget.id(), s.widget.as_ref() as *const dyn crate::widgets::Widget as *const u8 as usize)).collect::<Vec<_>>();
        let mut next = d.cfg.clone();
        next.widgets.resources = true;
        next.widgets.codex_usage = true;
        d.apply_config(&next, "widgets");
        d.rebuild();
        swapped(&mut d);
        let widgets = held(&d);
        assert!(!widgets.is_empty());
        type Change = fn(&mut Config);
        let changes: [(&str, Change); 8] = [
            ("icon_size", |c| c.layout.icon_size += 8.0),
            ("magnification", |c| c.layout.magnification += 0.2),
            ("spacing", |c| c.layout.spacing += 3.0),
            ("pill_spacing", |c| c.layout.pill_spacing += 4.0),
            ("padding", |c| c.layout.padding += 3.0),
            ("corner_radius", |c| c.layout.corner_radius += 4.0),
            ("bottom_margin", |c| c.layout.bottom_margin += 6.0),
            ("animation_ms", |c| c.animation.animation_ms += 40),
        ];
        for (key, change) in changes {
            let mut next = d.cfg.clone();
            change(&mut next);
            d.apply_config(&next, key);
            swapped(&mut d);
            assert_eq!(held(&d), widgets, "{key}: a widget was made again");
            assert!(d.items.iter().all(|i| !i.fresh && i.appear == 1.0), "{key}: apps still coming in");
        }
        drop(d);
        let _ = DestroyWindow(hwnd);
    }
}

/// Waits for a dock built again to take the old one's place, and checks nothing is left over.
#[cfg(test)]
fn swapped(d: &mut Dock) {
    for _ in 0..60 {
        d.on_faded();
        if d.visuals.leaving.is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(d.visuals.leaving.is_none());
    assert_eq!(d.gfx.root.Children().unwrap().Count().unwrap(), 1);
    assert_eq!(d.visuals.whole.as_ref().unwrap().Opacity().unwrap(), 1.0);
}

#[test]
fn review_exact_pin_beats_filename() {
    let mut w = WinInfo { pid: 10, hwnd: HWND::default(), exe:r"c:\b\tool.exe".into(), exe_raw:String::new(), aumid:None, aumid_raw:None, packaged:false };
    let pins = [r"C:\A\tool.exe", r"C:\B\tool.exe"].map(apps::resolve_target);
    assert_eq!(matching_pin(pins.iter(), &w), Some(1));
    w.exe = r"c:\c\tool.exe".into();
    assert_eq!(matching_pin(pins.iter(), &w), None);
    w.exe.clear();
    let first = running_key(&w);
    w.pid += 1;
    assert_ne!(first, running_key(&w));
    w.exe = "resolved.exe".into();
    assert_eq!(running_key(&w), "run:resolved.exe");
}

#[test]
fn matching_pin_respects_distinct_explicit_app_ids() {
    let w = WinInfo { pid: 10, hwnd: HWND::default(), exe: r"c:\browser\browser.exe".into(), exe_raw: String::new(), aumid: Some("app.b".into()), aumid_raw: None, packaged: false };
    let shared = |id: &str| Target { exe: Some(w.exe.clone()), exe_name: Some("browser.exe".into()), aumid: Some(id.into()) };
    assert_eq!(matching_pin([shared("app.a")].iter(), &w), None);
    assert_eq!(matching_pin([shared("app.a"), shared("app.b")].iter(), &w), Some(1));
    let no_id = Target { aumid: None, ..shared("app.a") };
    assert_eq!(matching_pin([no_id].iter(), &w), Some(0));
}

#[test]
#[ignore = "Requires a running elevated pinned window selected by HARBOR_TEST_WINDOW_PID"]
fn pinned_elevated_window_switches_without_launching() {
    let pid: u32 = std::env::var("HARBOR_TEST_WINDOW_PID").unwrap().parse().unwrap();
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""),
            WS_POPUP, -30000, -30000, 1, 1, None, None, None, None).unwrap();
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let mut d = Dock::new(hwnd, gfx, MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
        d.refresh_windows(true);
        let wins = WindowScanner::default().scan_now();
        let target = wins.iter().find(|w| w.pid == pid).expect("No visible target").hwnd;
        let i = d.items.iter().position(|it| it.pin_index.is_some() && it.windows == [target]).expect("Expected a matching pin");
        assert!(apps::is_admin_window(target), "The selected window is not elevated");
        d.items[i].launch.clear();
        let wait = |condition: &dyn Fn() -> bool| {
            for _ in 0..40 {
                if condition() {return;}
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            panic!("Window state did not change");
        };
        if GetForegroundWindow() != target || IsIconic(target).as_bool() {
            d.activate_or_launch(i);
            wait(&|| GetForegroundWindow() == target && !IsIconic(target).as_bool());
        }
        d.activate_or_launch(i);
        wait(&|| IsIconic(target).as_bool());
        std::thread::sleep(std::time::Duration::from_millis(300));
        d.refresh_windows(true);
        assert_eq!(d.items[i].windows, [target]);
        d.items[i].launch.clear();
        d.activate_or_launch(i);
        wait(&|| !IsIconic(target).as_bool() && GetForegroundWindow() == target);
        let _ = DestroyWindow(hwnd);
    }
}

#[test]
#[ignore = "Needs interactive Windows composition"]
fn review_pin_args_follow_edits() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None,windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine=crate::gfx::Engine::new().unwrap();
        let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOREDIRECTIONBITMAP,w!("STATIC"),w!(""),WS_POPUP,-30000,-30000,1,1,None,None,None,None).unwrap();
        let gfx=Gfx::new(&engine,hwnd).unwrap();
        let mut d=Dock::new(hwnd,gfx,MonitorFromPoint(POINT::default(),MONITOR_DEFAULTTOPRIMARY));
        let mut cfg=d.cfg.clone();
        if !cfg.layout.dock_edge.side() && !d.items.is_empty() {
            let start = std::time::Instant::now();
            let plate = d.visuals.plate.clone();
            let count = d.items.len();
            let mut sample = cfg.clone();
            let mut frames = Vec::new();
            for i in 0..120 {
                let t = std::time::Instant::now();
                sample.layout.icon_size = 64. + 32. * (i as f32 * 0.16).sin();
                d.preview_settings(&sample, "icon_size");
                assert!(d.visuals.plate == plate && d.items.len() == count);
                let half = d.metrics().base * 0.5;
                for &center in &d.rest.centers {
                    assert!(center - half >= d.rest.left - 0.01 && center + half <= d.rest.right + 0.01);
                }
                frames.push(t.elapsed());
            }
            frames.sort();
            eprintln!("{count} icons, 120 preview frames {:?}, p95 {:?}", start.elapsed(), frames[113]);
            sample.layout.spacing = 16.5;
            d.preview_settings(&sample, "spacing");
            sample.layout.corner_radius = 3.;
            d.preview_settings(&sample, "corner_radius");
            sample.layout.padding = 3.;
            d.preview_settings(&sample, "padding");
            assert!(d.visuals.plate == plate);
            d.apply_config(&cfg, "reset");
            assert!(d.visuals.live.is_none());
        }
        cfg.layout.dock_edge = config::Edge::Bottom;
        cfg.pinned=vec![PinnedApp {path:std::env::current_exe().unwrap().to_string_lossy().into_owned(),args:"first".into(),..Default::default()}];
        cfg.status.status_area = true;
        d.apply_config(&cfg,"a");
        assert_eq!(d.items[0].args,"first");
        let original = d.metrics().base;
        let px = d.icons.px;
        let mut preview = cfg.clone();
        let slot_before = d.items[0].slot.clone();
        let plate_before = d.visuals.plate.clone();
        let start = std::time::Instant::now();
        for n in 1..=10 {
            preview.layout.icon_size = cfg.layout.icon_size + n as f32;
            d.visuals.region_updates.set(0);
            d.preview_settings(&preview, "icon_size");
            assert_eq!(d.visuals.region_updates.get(), 1, "only expose the complete dock");
            assert_eq!(d.icons.px, px);
            assert!(d.metrics().base > original);
            assert!(d.items[0].slot == slot_before);
            assert!(d.visuals.plate == plate_before);
            assert_eq!(d.items[0].slot.Size().unwrap().X, original);
            assert!(d.rest.left < d.rest.centers[0] && d.rest.centers[0] < d.rest.right);
        }
        eprintln!("10 slider frames {:?}", start.elapsed());
        preview.appearance.background_color = "#1C1C1E44".into();
        d.visuals.region_updates.set(0);
        d.preview_settings(&preview, "background_opacity");
        assert_eq!(d.visuals.region_updates.get(), 1, "opacity must keep both side panels");
        d.apply_config(&cfg, "a");
        assert_eq!(d.metrics().base, original);
        assert!(!d.previewing_layout);
        d.visuals.region_updates.set(0);
        preview = cfg.clone();
        preview.appearance.background_color = "#1C1C1E77".into();
        d.preview_settings(&preview, "background_opacity");
        assert_eq!(d.visuals.region_updates.get(), 0);
        d.apply_config(&cfg, "a");
        let plate = d.visuals.plate.clone().unwrap();
        let slot = d.items[0].slot.clone();
        d.cfg.animation.animation_ms = 140;
        d.cfg.animation.reduce_motion = false;
        d.visibility.hidden = false;
        d.animate_open().unwrap();
        assert_eq!(d.gfx.root.CenterPoint().unwrap().Y, d.metrics().win_h);
        // Made narrower, the window isn't cut down to it until the glass is there.
        // (Nothing still held from the sizes tried above.)
        d.visuals.region_last.set(None);
        d.visuals.region_held.set(None);
        let wide = d.rest.outer_right;
        d.region_span();
        d.rest.outer_right -= 100.0;
        assert_eq!(d.region_span().1, wide, "cut while the glass is still on its way");
        d.visuals.region_held.set(None);
        assert_eq!(d.region_span().1, wide - 100.0);
        d.rest.outer_right = wide;
        cfg.animation = d.cfg.animation.clone();
        let bounds = (d.visuals.pl, d.visuals.pr, d.metrics().win_h);
        for style in ["flat", "glass", "soft", "mono", "material", "clay", "raised", "glass-color"] {
            cfg.appearance.icon_style = style.into();
            d.apply_config(&cfg, style);
            assert!(d.visuals.plate.as_ref() == Some(&plate), "replaced plate for {style}");
            assert!(d.items[0].slot == slot, "replayed entrance for {style}");
            assert_eq!((d.visuals.pl, d.visuals.pr, d.metrics().win_h), bounds);
        }
        cfg.pinned[0].args="second".into();
        d.apply_config(&cfg,"b");
        assert_eq!(d.items[0].args,"second");
        cfg.pinned.push(cfg.pinned[0].clone());
        cfg.pinned[1].args = "third".into();
        d.apply_config(&cfg, "c");
        cfg.pinned.swap(0, 1);
        d.apply_config(&cfg, "d");
        assert_eq!((&*d.items[0].args, &*d.items[1].args), ("third", "second"));

        let dir = std::env::temp_dir().join(format!("hd-art-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("demo.exe");
        let root = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        std::fs::copy(root.join("explorer.exe"), &file).unwrap();
        let path = file.to_string_lossy().into_owned();
        cfg.pinned.truncate(1);
        cfg.pinned[0].path = path.clone();
        d.apply_config(&cfg, "e");
        let ticket = d.icons.sources[&(path.clone(), false)].0.clone();
        let wait = |previous| {
            for _ in 0..150 {
                let (revision, pixels) = ticket.read();
                if revision != previous && pixels.is_some() { return revision; }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            panic!("No new artwork for the replaced executable after revision {previous}");
        };
        let first = wait(0);
        d.refresh();
        let sprite = d.items[0].sprite.clone();
        let brush = sprite.Brush().unwrap();
        std::fs::copy(root.join("System32/cmd.exe"), &file).unwrap();
        wait(first);
        d.refresh();
        assert!(sprite == d.items[0].sprite);
        assert!(sprite.Brush().unwrap() != brush);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}

#[test]
fn a_widget_without_room_does_not_make_every_layout_a_new_one() {
    let row = |left: f32| Layout { centers: vec![10.0, 20.0], scales: vec![1.0, 1.2], widget_left: vec![left, 5.0], ..Default::default() };
    assert!(row(f32::NAN).same(&row(f32::NAN)), "left out of both");
    assert!(row(3.0).same(&row(3.0)));
    // It came back, went, or moved.
    assert!(!row(f32::NAN).same(&row(3.0)) && !row(3.0).same(&row(f32::NAN)) && !row(3.0).same(&row(4.0)));
    let more = Layout { widget_left: vec![f32::NAN, 5.0, f32::NAN], ..row(f32::NAN) };
    assert!(!row(f32::NAN).same(&more));
    // Only a widget may be left out: nowhere else is a missing number the same.
    let odd = || Layout { right: f32::NAN, ..row(1.0) };
    assert!(!odd().same(&odd()));
    assert!(!Layout { scales: vec![1.0, 1.3], ..row(1.0) }.same(&row(1.0)));
}

#[test]
fn twice_the_speed_halves_how_long_the_icons_swell() {
    // At normal speed as ever.
    assert_eq!([(140.0, true), (140.0, false), (60.0, true), (60.0, false), (400.0, true)].map(|(ms, on)| swell_ms(ms, 100.0, on)), [280, 224, 160, 140, 800]);
    for icons in [40.0, 140.0, 400.0] {
        for on in [true, false] {
            assert!(swell_ms(icons, 200.0, on).abs_diff(swell_ms(icons, 100.0, on) / 2) <= 1);
        }
    }
}
