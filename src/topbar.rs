//! The bar along the top of the screen that goes with liquid glass: menus for the dock, for the
//! app in front and for the open windows on the left; the weather, network, search, Quick
//! Settings and the clock on the right. It has no background of its own over the wallpaper, and
//! frosts over while a window reaches under it.
//!
//! Every display with a dock gets one. Windows keeps other windows below it (it reserves its
//! strip, like a taskbar), and it goes away while something is full screen.

use crate::config::{BarConfig, Config, WidgetsConfig};
use crate::gfx::{Engine, Gfx, color, v2, v3};
use crate::menu::{Entry, Event, Place, Reply};
use crate::power::Action;
use crate::symbols::Symbol;
use crate::widgets::{Brief, NEXT, OPEN, PLAY_PAUSE, PREVIOUS, Widget, WidgetId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// Sizes in DIPs.
const HEIGHT: f32 = 30.0;
const PILL: f32 = 24.0;
const SIDE: f32 = 8.0;
const FONT: f32 = 13.0;
/// The longest an app's name gets before it's cut short.
const NAME_MOST: f32 = 260.0;
/// The same for a widget's text (a song and its artist).
const WIDGET_MOST: f32 = 210.0;
const WIDGET_MOST_LARGE: f32 = 340.0;
/// Progressive blur: how many strips, each fainter than the one above.
const STEPS: usize = 10;
/// How big the symbols are.
const MARK: f32 = 17.0;

/// Open the menu in wparam (posted, so one that's still up can finish first).
const WM_APP_MENU: u32 = WM_APP + 70;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_TICK: usize = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Dock,
    App,
    Windows,
    Widget(WidgetId),
    /// One of the tray icons Windows shows next to the clock (its place among them).
    Tray(usize),
    /// The arrow for the other tray icons.
    Hidden,
    Network,
    Search,
    Controls,
    /// There are notifications.
    Bell,
    Clock,
}

impl Part {
    /// The ones with a menu: with one open, pointing at another opens that instead.
    const MENUS: [Part; 4] = [Part::Dock, Part::App, Part::Windows, Part::Network];

    fn has_menu(self) -> bool {
        Self::MENUS.contains(&self) || matches!(self, Part::Widget(_))
    }

    /// As a number, to send in a message, and back.
    fn code(self) -> usize {
        match self {
            Part::Widget(id) => 10 + WidgetId::ALL.iter().position(|w| *w == id).unwrap_or(0),
            _ => Self::MENUS.iter().position(|p| *p == self).unwrap_or(0),
        }
    }

    fn from_code(code: usize) -> Option<Part> {
        match code {
            10.. => WidgetId::ALL.get(code - 10).map(|id| Part::Widget(*id)),
            _ => Self::MENUS.get(code).copied(),
        }
    }
}

/// What the bar says.
#[derive(Clone, PartialEq, Default)]
struct Words {
    app: String,
    widgets: Vec<(WidgetId, Brief)>,
    tray: Vec<TrayIcon>,
    /// Some tray icons are behind the arrow.
    hidden: bool,
    network: Option<Symbol>,
    battery: Option<(u8, bool)>,
    /// How many notifications there are.
    notes: usize,
    clock: String,
    look: BarConfig,
    /// What's being dragged: how far from its place it's drawn, and whether it's pulled out.
    pulled: Option<(i32, bool)>,
    /// Dark letters (for a light wallpaper) instead of white.
    ink: bool,
}

#[derive(Clone)]
struct TrayIcon {
    key: String,
    image: Option<Rc<(Vec<u8>, u32, u32)>>,
}

impl PartialEq for TrayIcon {
    fn eq(&self, o: &TrayIcon) -> bool {
        self.key == o.key && self.image.as_ref().map(Rc::as_ptr) == o.image.as_ref().map(Rc::as_ptr)
    }
}

/// A tray icon or a widget pressed: once the pointer moves it's dragged to another place, and let
/// go without moving it's a click.
#[derive(Clone)]
struct Held {
    part: Part,
    /// The tray icon's (its place among them changes as it's dragged).
    key: String,
    from: POINT,
    /// Where on it the pointer is.
    grip: f32,
    x: f32,
    moving: bool,
    /// Pulled down out of the bar: let go there, a tray icon goes behind the arrow.
    out: bool,
    /// Its place among its kind.
    at: usize,
}

impl Held {
    /// Its middle, in the bar's pixels. (A widget's is near enough where it's held.)
    fn centre(&self) -> i32 {
        self.x as i32
    }
}

struct Bar {
    hwnd: HWND,
    hmon: HMONITOR,
    monitor: RECT,
    gfx: Gfx,
    reservation: crate::taskbar::Reservation,
    s: f32,
    /// Size in pixels.
    size: (i32, i32),
    surface: CompositionDrawingSurface,
    drawn_size: (i32, i32),
    /// Behind the text: the pill under the mouse or an open menu, and the frost.
    pill: SpriteVisual,
    pill_brush: CompositionColorBrush,
    glide: ImplicitAnimationCollection,
    /// Windows' blur in strips from the top down, and the tint over it.
    frost: Vec<SpriteVisual>,
    veil: SpriteVisual,
    held: Option<Held>,
    frost_tint: CompositionColorBrush,
    shown: Words,
    parts: Vec<(Part, D2D_RECT_F)>,
    hover: Option<Part>,
    /// Its menu or panel is open: it stays lit.
    open: Option<Part>,
    tracking: bool,
    /// A window reaches under the bar.
    covered: bool,
    /// The full-screen window the bar is away for.
    away: HWND,
    wallpaper: std::sync::Arc<std::sync::OnceLock<crate::mica::Picture>>,
}

thread_local! {
    static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
    /// The widgets the bars show (every bar the same), and how they looked when last asked.
    static WIDGETS: RefCell<Vec<Box<dyn Widget>>> = const { RefCell::new(Vec::new()) };
    static BRIEFS: RefCell<Vec<(WidgetId, Brief)>> = const { RefCell::new(Vec::new()) };
    static WIDGET_CFG: RefCell<WidgetsConfig> = RefCell::default();
    static BAR_CFG: RefCell<BarConfig> = RefCell::default();
    /// The app window last in front (not one of the dock's own menus or panels), if any.
    static FRONT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Bar) -> R) -> Option<R> {
    BARS.with(|b| b.try_borrow_mut().ok()?.iter_mut().find(|b| b.hwnd == hwnd).map(f))
}

fn each(f: impl FnMut(&mut Bar)) {
    BARS.with(|b| {
        if let Ok(mut bars) = b.try_borrow_mut() {
            bars.iter_mut().for_each(f);
        }
    });
}

/// `r`, on screen, is a spot on one of the bars.
pub fn holds(r: RECT) -> bool {
    let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let on = |b: &Bar| {
        let mut at = RECT::default();
        unsafe { GetWindowRect(b.hwnd, &mut at) }.is_ok() && x >= at.left && x < at.right && y >= at.top && y < at.bottom
    };
    BARS.with(|b| b.try_borrow().is_ok_and(|b| b.iter().any(on)))
}

/// Makes, moves and removes bars so the displays in `docks` have one while liquid glass is on.
pub fn sync(engine: &Rc<Engine>, cfg: &Config, docks: &[HMONITOR]) {
    let wanted: &[HMONITOR] = if cfg.glass().liquid && cfg.appearance.top_bar { docks } else { &[] };
    BARS.with(|b| {
        let Ok(mut bars) = b.try_borrow_mut() else { return };
        bars.retain_mut(|bar| {
            let keep = wanted.contains(&bar.hmon);
            if !keep {
                bar.close();
            }
            keep
        });
        for mon in wanted {
            if !bars.iter().any(|b| b.hmon == *mon) {
                match create(engine, *mon) {
                    Ok(bar) => bars.push(bar),
                    Err(e) => {
                        crate::health::log(&format!("top bar couldn't be made: {}", e.message()));
                        // The display went just now (asleep, unplugged): look again which there are.
                        if !has_info(*mon) {
                            crate::sync_soon();
                        }
                    }
                }
            }
        }
        BAR_CFG.with(|c| *c.borrow_mut() = cfg.top_bar.clone());
        bars.iter_mut().for_each(Bar::place);
    });
    bring_widgets(cfg);
    look();
}

/// Has the widgets that are switched on, in their order on the dock, while there's a bar.
fn bring_widgets(cfg: &Config) {
    WIDGET_CFG.with(|c| *c.borrow_mut() = cfg.widgets.clone());
    let on = BARS.with(|b| b.try_borrow().is_ok_and(|b| !b.is_empty()));
    WIDGETS.with(|w| {
        let Ok(mut w) = w.try_borrow_mut() else { return };
        let mut old = std::mem::take(&mut *w);
        if on {
            for (_, id) in crate::widgets::order(cfg) {
                let kept = old.iter().position(|o| o.id() == id).map(|i| old.remove(i));
                w.extend(kept.or_else(|| crate::widgets::make(id)));
            }
        }
    });
    freshen();
}

/// What a widget shows changed (another song, say).
pub fn widgets_changed() {
    freshen();
    each(Bar::refresh);
}

/// Asks the widgets what they show now (those with nothing to show are left out).
fn freshen() {
    let now = WIDGETS.with(|w| {
        let mut w = w.try_borrow_mut().ok()?;
        WIDGET_CFG.with(|c| Some(w.iter_mut().filter_map(|w| w.update(&c.borrow()).then(|| (w.id(), w.brief()))).collect()))
    });
    if let Some(now) = now {
        BRIEFS.with(|b| *b.borrow_mut() = now);
    }
}

fn widget<R>(id: WidgetId, f: impl FnOnce(&mut dyn Widget) -> R) -> Option<R> {
    WIDGETS.with(|w| w.try_borrow_mut().ok()?.iter_mut().find(|w| w.id() == id).map(|w| f(w.as_mut())))
}

/// On the way out: gives the strip back.
pub fn clear() {
    BARS.with(|b| {
        if let Ok(mut bars) = b.try_borrow_mut() {
            bars.drain(..).for_each(|mut bar| bar.close());
        }
    });
}

/// Windows changed the wallpaper: the letters may need the other colour.
pub fn wallpaper_changed() {
    each(|b| b.wallpaper = crate::mica::preload(b.monitor));
}

pub fn theme_changed() {
    each(|b| {
        b.tint();
        b.refresh();
    });
}

/// Windows came, went or moved: which app is in front, and whether something is under the bar or
/// full screen over it.
pub fn look() {
    if BARS.with(|b| b.try_borrow().map_or(true, |b| b.is_empty())) {
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    let own = std::process::id();
    let front = FRONT.with(|f| f.get());
    let gone = |w: HWND| unsafe { !IsWindow(w).as_bool() || IsIconic(w).as_bool() || !IsWindowVisible(w).as_bool() };
    let now = if crate::apps::is_app_window(fg, own) {
        fg
    } else if (pid != own && crate::apps::is_desktop(fg)) || gone(front) {
        HWND::default()
    } else {
        // A menu, a tool window or one of the dock's own panels: the app under it is still the one.
        front
    };
    FRONT.with(|f| f.set(now));
    let windows: Vec<RECT> = crate::apps::open_windows().into_iter().filter_map(crate::apps::visible_bounds).collect();
    each(|b| {
        b.make_way(fg);
        b.cover(windows.iter().any(|w| reaches(w, &b.area())));
        b.refresh();
    });
}

/// Whether window `w` reaches under the bar at `bar` (more than the pixel or two a snapped
/// window may stick out).
fn reaches(w: &RECT, bar: &RECT) -> bool {
    w.left < bar.right && w.right > bar.left && w.bottom > bar.top && w.top < bar.bottom - 2
}

fn has_info(mon: HMONITOR) -> bool {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool()
}

fn create(engine: &Rc<Engine>, mon: HMONITOR) -> Result<Bar> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = w!("HarborDockTopBar");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut mi).ok()?;
        let m = mi.rcMonitor;
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, class, w!("Top bar"), WS_POPUP, m.left, m.top, 100, 30, None, None, instance, None)?;
        build(engine, hwnd, mon, m).inspect_err(|_| {
            let _ = DestroyWindow(hwnd);
        })
    }
}

fn build(engine: &Rc<Engine>, hwnd: HWND, hmon: HMONITOR, monitor: RECT) -> Result<Bar> {
    unsafe {
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let square = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &square as *const _ as *const _, 4);
    }
    let gfx = Gfx::new(engine, hwnd)?;
    let c = gfx.compositor.clone();
    let glide = gfx.implicit_animations(if crate::motion::reduced() { 0 } else { 180 })?;

    let frost_tint = c.CreateColorBrush()?;
    // Windows' blur, and the tint over it (strong enough to read on where Windows has no blur).
    let frost_layer = |brush: &CompositionBrush| -> Result<SpriteVisual> {
        let layer = c.CreateSpriteVisual()?;
        layer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        layer.SetBrush(brush)?;
        layer.SetOpacity(0.0)?;
        layer.SetImplicitAnimations(&glide)?;
        Ok(layer)
    };
    let behind = c.CreateHostBackdropBrush()?;
    let mut frost = Vec::new();
    for i in 0..STEPS {
        let strip = frost_layer(&behind.cast()?)?;
        let (top, side) = (i as f32 / STEPS as f32, 1.0 / STEPS as f32);
        strip.SetRelativeOffsetAdjustment(v3(0.0, top, 0.0))?;
        strip.SetRelativeSizeAdjustment(v2(1.0, side))?;
        frost.push(strip);
    }
    let veil = frost_layer(&frost_tint.cast()?)?;

    let pill = c.CreateSpriteVisual()?;
    pill.SetOpacity(0.0)?;
    let pill_brush = c.CreateColorBrush()?;

    let surface = gfx.new_surface(1.0, 1.0)?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    let text = c.CreateSpriteVisual()?;
    text.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    text.SetBrush(&brush)?;
    let layers = gfx.root.Children()?;
    for layer in frost.iter().chain([&veil]) {
        layers.InsertAtTop(layer)?;
    }
    layers.InsertAtTop(&pill)?;
    layers.InsertAtTop(&text)?;

    let bar = Bar {
        hwnd,
        hmon,
        monitor,
        gfx,
        reservation: Default::default(),
        s: 0.0,
        size: (0, 0),
        surface,
        drawn_size: (0, 0),
        pill,
        pill_brush,
        glide,
        frost,
        veil,
        held: None,
        frost_tint,
        shown: Words::default(),
        parts: Vec::new(),
        hover: None,
        open: None,
        tracking: false,
        covered: false,
        away: HWND::default(),
        wallpaper: crate::mica::preload(monitor),
    };
    bar.tint();
    Ok(bar)
}

impl Bar {
    fn close(&mut self) {
        self.reservation.release();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    /// The bar on screen.
    fn area(&self) -> RECT {
        let m = self.monitor;
        RECT { left: m.left, top: m.top, right: m.left + self.size.0, bottom: m.top + self.size.1 }
    }

    /// Puts it along the top of its display, and keeps other windows below it.
    fn place(&mut self) {
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(self.hmon, &mut mi).as_bool() {
                return;
            }
            let m = mi.rcMonitor;
            // On the display first: the scale is that display's.
            if m != self.monitor || self.size == (0, 0) {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, m.left, m.top, m.right - m.left, 30, SWP_NOACTIVATE);
            }
            let s = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 * BAR_CFG.with(|c| c.borrow().scale());
            let size = (m.right - m.left, (HEIGHT * s).round() as i32);
            if self.reservation.place_top(m, size.1).is_none() {
                crate::health::log("the top bar couldn't keep windows below it");
            }
            if (m, size, s) != (self.monitor, self.size, self.s) {
                if m != self.monitor {
                    self.wallpaper = crate::mica::preload(m);
                }
                (self.monitor, self.size, self.s) = (m, size, s);
                self.shown = Words::default();
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, m.left, m.top, size.0, size.1, SWP_NOACTIVATE);
                let _ = self.round_pill();
            }
            self.frosted();
            self.refresh();
            if self.away.is_invalid() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            SetTimer(self.hwnd, TIMER_TICK, 1000, None);
        }
    }

    fn round_pill(&self) -> Result<()> {
        let brush = self.gfx.compositor.CreateMaskBrush()?;
        brush.SetSource(&self.pill_brush)?;
        brush.SetMask(&self.gfx.rounded_brush((PILL * self.s * 0.5).floor(), None)?)?;
        self.pill.SetBrush(&brush)
    }

    /// Goes away while a window fills its display, and comes back after.
    fn make_way(&mut self, fg: HWND) {
        let here = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) } == self.hmon;
        let filled = |w: HWND| !w.is_invalid() && crate::apps::is_fullscreen(w, self.monitor);
        let away = if filled(fg) {
            fg
        } else if !here && filled(self.away) {
            // The full-screen window is still there: only the focus went to another display.
            self.away
        } else {
            HWND::default()
        };
        if away.is_invalid() != self.away.is_invalid() {
            unsafe {
                let _ = ShowWindow(self.hwnd, if away.is_invalid() { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
        self.away = away;
    }

    fn cover(&mut self, covered: bool) {
        if covered != self.covered {
            self.covered = covered;
            self.frosted();
        }
    }

    /// The background its style asks for. A clear one frosts over while a window reaches under it.
    fn frosted(&self) {
        let style = BAR_CFG.with(|c| c.borrow().style.clone());
        let full = matches!(style.as_str(), "blur") || self.covered;
        for (i, strip) in self.frost.iter().enumerate() {
            let _ = strip.SetOpacity(match style.as_str() {
                "solid" => 0.0,
                "progressive" => fading(i),
                _ if full => 1.0,
                _ => 0.0,
            });
        }
        let _ = self.veil.SetOpacity(if full || style != "clear" { 1.0 } else { 0.0 });
        self.tint();
    }

    fn tint(&self) {
        let (r, g, b) = if crate::settings::panel_dark() { (28, 28, 30) } else { (246, 246, 248) };
        let style = BAR_CFG.with(|c| c.borrow().style.clone());
        let strength = match style.as_str() {
            "solid" => 255,
            "blur" => 120,
            "progressive" => 150,
            _ => 185,
        };
        let _ = self.frost_tint.SetColor(color((r, g, b, strength)));
        let veil = || -> Result<()> {
            if style != "progressive" {
                return self.veil.SetBrush(&self.frost_tint);
            }
            let c = &self.gfx.compositor;
            let fade = c.CreateLinearGradientBrush()?;
            fade.SetStartPoint(v2(0.0, 0.0))?;
            fade.SetEndPoint(v2(0.0, 1.0))?;
            for i in 0..=4 {
                let at = i as f32 / 4.0;
                fade.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color((r, g, b, (strength as f32 * (1.0 - at * at)) as u8)))?)?;
            }
            self.veil.SetBrush(&fade)
        };
        let _ = veil();
    }

    /// Its letters stand on its own background (the theme decides their colour), not on the
    /// wallpaper.
    fn backed(&self) -> bool {
        self.covered || self.shown.look.style != "clear"
    }

    fn words(&self) -> Words {
        let now = crate::status::read();
        let icons = crate::tray::visible();
        let look = BAR_CFG.with(|c| c.borrow().clone());
        let hidden = icons.iter().any(|t| !t.promoted);
        let mut widgets = BRIEFS.with(|b| b.borrow().clone());
        let mut tray: Vec<TrayIcon> = icons.into_iter().filter(|t| t.promoted).map(|t| TrayIcon { key: t.key, image: t.image }).collect();
        // The one being dragged stands where it would land.
        let held = self.held.as_ref().filter(|h| h.moving);
        if let Some(h) = held {
            match h.part {
                Part::Widget(id) => put(&mut widgets, |w| w.0 == id, h.at),
                _ => put(&mut tray, |t| t.key == h.key, h.at),
            }
        }
        let backed = self.covered || look.style != "clear";
        Words {
            app: front_name(),
            widgets,
            hidden,
            tray,
            notes: crate::notes::count(),
            pulled: held.map(|h| (h.x as i32, h.out)),
            network: Some(match now.net {
                crate::status::Net::Wifi => Symbol::Wifi,
                crate::status::Net::Wired => Symbol::Wired,
                crate::status::Net::Offline => Symbol::WifiOff,
            }),
            battery: now.battery,
            clock: if look.date { format!("{}   {}", short_date(), now.time) } else { now.time },
            look,
            // On the frost the theme decides, over the wallpaper what's behind it.
            ink: if backed { !crate::settings::panel_dark() } else { self.wallpaper.get().is_some_and(light_on_top) },
        }
    }

    /// Draws it again if anything it says has changed.
    fn refresh(&mut self) {
        // The panel it opened may have closed.
        let shut = match self.open {
            Some(Part::Controls) => !crate::quick::is_open(),
            Some(Part::Clock | Part::Bell) => !crate::calendar::is_open(),
            Some(Part::Hidden) => !crate::overflow::is_open(),
            _ => false,
        };
        if shut {
            self.open = None;
            self.light();
        }
        let words = self.words();
        if words != self.shown && self.size.1 > 0 {
            self.shown = words;
            match self.draw() {
                Ok(()) => {
                    self.light();
                    self.tell_spots();
                }
                Err(e) => crate::health::log(&format!("top bar couldn't draw: {}", e.message())),
            }
        }
    }

    /// A press on something that can be dragged is held until it's let go.
    fn hold(&mut self, part: Part) -> bool {
        let (key, at) = match part {
            Part::Tray(i) => (self.shown.tray.get(i).map(|t| t.key.clone()).unwrap_or_default(), i),
            Part::Widget(id) => (String::new(), self.shown.widgets.iter().position(|w| w.0 == id).unwrap_or(0)),
            _ => return false,
        };
        let Some(r) = self.parts.iter().find(|p| p.0 == part).map(|p| p.1) else { return false };
        let mut from = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut from);
            SetCapture(self.hwnd);
        }
        let x = (from.x - self.monitor.left) as f32;
        self.held = Some(Held { part, key, from, grip: x - r.left - (9.0 * self.s).round(), x, moving: false, out: false, at });
        true
    }

    /// The pointer moved with something held. True: nothing else to do for it.
    fn drag(&mut self) -> bool {
        let Some(mut h) = self.held.clone() else { return false };
        let mut now = POINT::default();
        let _ = unsafe { GetCursorPos(&mut now) };
        let far = ((now.x - h.from.x) as f32).hypot((now.y - h.from.y) as f32);
        if !h.moving && far < 5.0 * self.s {
            return true;
        }
        h.moving = true;
        h.x = (now.x - self.monitor.left) as f32;
        h.out = matches!(h.part, Part::Tray(_)) && now.y > self.monitor.top + self.size.1 + (22.0 * self.s) as i32;
        // Its place: after the others whose middle it has passed.
        let centre = h.centre() as f32;
        let me = |p: &Part| match (p, h.part) {
            (Part::Tray(i), Part::Tray(_)) => self.shown.tray.get(*i).is_some_and(|t| t.key == h.key),
            (p, part) => *p == part,
        };
        let kin = |p: &Part| matches!((p, h.part), (Part::Tray(_), Part::Tray(_)) | (Part::Widget(_), Part::Widget(_)));
        h.at = self.parts.iter().filter(|(p, r)| kin(p) && !me(p) && (r.left + r.right) * 0.5 <= centre).count();
        self.held = Some(h);
        self.hover = None;
        self.refresh();
        self.light();
        true
    }

    fn part_at(&self, x: f32) -> Option<Part> {
        // The whole height counts: the mouse thrown against the top edge still hits.
        self.parts.iter().find(|(_, r)| x >= r.left && x < r.right).map(|(p, _)| *p)
    }

    /// Tells the tray where its icons are (apps ask, to open their own panels beside them).
    fn tell_spots(&self) {
        let mut spots: Vec<(String, RECT)> = self.shown.tray.iter().enumerate().filter_map(|(i, t)| Some((t.key.clone(), self.rect_of(Part::Tray(i))?))).collect();
        if let Some(arrow) = self.rect_of(Part::Hidden) {
            spots.extend(crate::tray::visible().into_iter().filter(|t| !t.promoted).map(|t| (t.key, arrow)));
        }
        crate::tray::set_spots(spots);
    }

    fn rect_of(&self, part: Part) -> Option<RECT> {
        let r = self.parts.iter().find(|(p, _)| *p == part)?.1;
        let m = self.monitor;
        Some(RECT { left: m.left + r.left as i32, top: m.top + r.top as i32, right: m.left + r.right as i32, bottom: m.top + r.bottom as i32 })
    }

    /// Puts the pill behind what's open or under the mouse. It glides from one to the next, and
    /// fades in and out in place.
    fn light(&self) {
        let lit = self.hover.or(self.open);
        let at = lit.and_then(|p| self.parts.iter().find(|(q, _)| *q == p)).map(|(_, r)| *r);
        let was = self.pill.Opacity().unwrap_or(0.0) > 0.0;
        let _ = self.pill_brush.SetColor(color(if self.shown.ink && self.backed() { (0, 0, 0, 255) } else { (255, 255, 255, 255) }));
        if let Some(r) = at {
            if !was {
                let _ = self.pill.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
            }
            let _ = self.pill.SetOffset(v3(r.left, r.top, 0.0));
            let _ = self.pill.SetSize(v2(r.right - r.left, r.bottom - r.top));
        }
        let _ = self.pill.SetImplicitAnimations(&self.glide);
        let strength = match (at.is_some(), self.open.is_some()) {
            (false, _) => 0.0,
            (true, false) => 0.18,
            (true, true) => 0.32,
        };
        // On the light frost the pill is black: less of it does the same.
        let _ = self.pill.SetOpacity(if self.shown.ink && self.backed() { strength * 0.5 } else { strength });
    }

    fn draw(&mut self) -> Result<()> {
        let (s, (w, h)) = (self.s, self.size);
        let dwrite = self.gfx.dwrite();
        let line = |text: &str, weight: DWRITE_FONT_WEIGHT, most: f32| -> Result<(IDWriteTextLayout, f32)> {
            let layout = |text: &str, most: f32| -> Result<IDWriteTextLayout> {
                unsafe {
                    let f = dwrite.CreateTextFormat(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, FONT * s, w!("en-us"))?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dwrite.CreateEllipsisTrimmingSign(&f)?)?;
                    dwrite.CreateTextLayout(&text.encode_utf16().collect::<Vec<u16>>(), &f, most * s, h as f32)
                }
            };
            let width = |l: &IDWriteTextLayout| -> Result<f32> {
                let mut m = DWRITE_TEXT_METRICS::default();
                unsafe { l.GetMetrics(&mut m)? };
                Ok(m.widthIncludingTrailingWhitespace)
            };
            let l = layout(text, most)?;
            // Every digit takes the room of a 0 (a 1 is narrower in this font): a clock counting
            // seconds would push everything beside it to and fro.
            let digits: Vec<(u32, char)> = text.encode_utf16().enumerate().filter_map(|(i, c)| Some((i as u32, char::from_u32(c as u32)?))).filter(|(_, c)| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let zero = width(&layout("0", most)?)?;
                let spaced: IDWriteTextLayout1 = l.cast()?;
                for (i, c) in digits {
                    let spare = (zero - width(&layout(&c.to_string(), most)?)?) * 0.5;
                    if spare != 0.0 {
                        unsafe { spaced.SetCharacterSpacing(spare, spare, 0.0, DWRITE_TEXT_RANGE { startPosition: i, length: 1 })? };
                    }
                }
            }
            let w = width(&l)?.min(most * s);
            Ok((l, w))
        };
        let top = ((h as f32 - PILL * s) * 0.5).round();
        let pill = |left: f32, width: f32| D2D_RECT_F { left, top, right: left + width, bottom: top + (PILL * s).round() };
        let mut parts = Vec::new();
        let mut lines: Vec<(IDWriteTextLayout, f32)> = Vec::new();

        // From the left: the dock's mark, the app's name and the windows.
        let mut x = (SIDE * s).round();
        let mark = pill(x, (38.0 * s).round());
        parts.push((Part::Dock, mark));
        x = mark.right;
        let pad = (10.0 * s).round();
        for (part, text, weight) in [(Part::App, self.shown.app.as_str(), DWRITE_FONT_WEIGHT_BOLD), (Part::Windows, "Window", DWRITE_FONT_WEIGHT_MEDIUM)] {
            if part == Part::Windows && !self.shown.look.window_menu {
                continue;
            }
            let (layout, width) = line(text, weight, NAME_MOST)?;
            let r = pill(x, width.ceil() + 2.0 * pad);
            lines.push((layout, r.left + pad));
            parts.push((part, r));
            x = r.right;
        }
        let left_end = x;

        // From the right: the clock, then the rest. What doesn't fit on a narrow display is left out.
        let mut x = w as f32 - (SIDE * s).round();
        let pad = (9.0 * s).round();
        let mut from_right = |part: Part, content: f32| -> Option<D2D_RECT_F> {
            let r = pill(x - content.ceil() - 2.0 * pad, content.ceil() + 2.0 * pad);
            if r.left < left_end {
                return None;
            }
            parts.push((part, r));
            x = r.left;
            Some(D2D_RECT_F { left: r.left + pad, right: r.right - pad, ..r })
        };
        let mark_w = (MARK * s).round();
        let mut symbols: Vec<(Symbol, D2D_RECT_F)> = Vec::new();
        let mut pics: Vec<(Vec<u8>, u32, u32, D2D_RECT_F, f32)> = Vec::new();
        let mut rings: Vec<(f32, D2D_RECT_F)> = Vec::new();
        let (clock, width) = line(&self.shown.clock, DWRITE_FONT_WEIGHT_MEDIUM, 400.0)?;
        if let Some(r) = from_right(Part::Clock, width) {
            lines.push((clock, r.left));
        }
        if self.shown.notes > 0 {
            let (text, width) = line(&self.shown.notes.min(99).to_string(), DWRITE_FONT_WEIGHT_SEMI_BOLD, 40.0)?;
            if let Some(r) = from_right(Part::Bell, mark_w * 0.9 + 4.0 * s + width) {
                symbols.push((Symbol::Bell, D2D_RECT_F { right: r.left + mark_w * 0.9, ..r }));
                lines.push((text, r.right - width));
            }
        }
        let controls = from_right(Part::Controls, mark_w);
        if self.shown.look.search && let Some(r) = from_right(Part::Search, mark_w) {
            symbols.push((Symbol::Search, r));
        }
        if let Some((percent, plugged)) = self.shown.battery {
            let (text, width) = line(&format!("{percent}%"), DWRITE_FONT_WEIGHT_MEDIUM, 60.0)?;
            if let Some(r) = from_right(Part::Controls, mark_w + 5.0 * s + width) {
                symbols.push((if plugged { Symbol::Charging } else { Symbol::Battery }, D2D_RECT_F { left: r.right - mark_w, ..r }));
                lines.push((text, r.left));
            }
        }
        if let Some(net) = self.shown.network && let Some(r) = from_right(Part::Network, mark_w) {
            symbols.push((net, r));
        }
        if self.shown.hidden && let Some(r) = from_right(Part::Hidden, (12.0 * s).round()) {
            symbols.push((Symbol::Down, D2D_RECT_F { left: r.left - 1.0, right: r.right + 1.0, ..r }));
        }
        // What's dragged is drawn under the pointer, its place kept open.
        let held = self.held.clone().filter(|h| h.moving);
        let is_held = |part: Part| held.as_ref().is_some_and(|h| match part {
            Part::Tray(i) => self.shown.tray.get(i).is_some_and(|t| t.key == h.key && matches!(h.part, Part::Tray(_))),
            _ => part == h.part,
        });
        let follow = |part: Part, r: D2D_RECT_F| match &held {
            Some(h) if is_held(part) => D2D_RECT_F { left: h.x - h.grip, right: h.x - h.grip + r.right - r.left, ..r },
            _ => r,
        };
        for (i, icon) in self.shown.tray.iter().enumerate().rev() {
            if let Some(image) = &icon.image && let Some(r) = from_right(Part::Tray(i), (16.0 * s).round()) {
                let r = follow(Part::Tray(i), r);
                pics.push((image.0.clone(), image.1, image.2, r, 0.0));
            }
        }
        for (id, b) in self.shown.widgets.iter().rev() {
            // Small: only its picture (or its words, if it has none). Large: all it has.
            let size = self.shown.look.widget(id.key());
            let most = if size == "large" { WIDGET_MOST_LARGE } else { WIDGET_MOST };
            let bare = |b: &Brief| Brief { text: String::new(), room: "", ..b.clone() };
            let small = bare(b);
            let bits: Vec<&Brief> = match size {
                "small" => vec![&small],
                "large" => std::iter::once(b).chain(&b.more).collect(),
                _ => vec![b],
            };
            let gap = (6.0 * s).round();
            let mut laid = Vec::new();
            let mut total = 0.0;
            for bit in bits {
                let icon = if bit.pic.is_some() || bit.ring.is_some() || bit.symbol.is_some() { mark_w } else { 0.0 };
                let (text, mut width) = line(&bit.text, DWRITE_FONT_WEIGHT_MEDIUM, most)?;
                if !bit.room.is_empty() {
                    width = width.max(line(bit.room, DWRITE_FONT_WEIGHT_MEDIUM, most)?.1);
                }
                let between = if icon > 0.0 && !bit.text.is_empty() { gap } else { 0.0 };
                let before = if laid.is_empty() { 0.0 } else if icon > 0.0 { (11.0 * s).round() } else { (8.0 * s).round() };
                laid.push((bit, total + before, icon, between, text));
                total += before + icon + between + width;
            }
            let Some(r) = from_right(Part::Widget(*id), total) else { continue };
            let r = follow(Part::Widget(*id), r);
            for (bit, x, icon_w, between, text) in laid {
                let icon = D2D_RECT_F { left: r.left + x, right: r.left + x + icon_w, ..r };
                match (&bit.pic, bit.ring, bit.symbol) {
                    (Some(p), ..) => pics.push((p.0.clone(), p.1, p.2, icon, 4.5 * s)),
                    (_, Some(full), _) => rings.push((full, icon)),
                    (_, _, Some(symbol)) => symbols.push((symbol, icon)),
                    _ => {}
                }
                lines.push((text, icon.right + between));
            }
        }

        if self.drawn_size != (w, h) {
            self.surface.Resize(SizeInt32 { Width: w, Height: h })?;
            self.drawn_size = (w, h);
        }
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off)?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            crate::gfx::crisp_text(&ctx, &dwrite);
            let result = (|| -> Result<()> {
                let ink = if self.shown.ink { D2D1_COLOR_F { r: 0.05, g: 0.1, b: 0.14, a: 0.95 } } else { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } };
                let brush = ctx.CreateSolidColorBrush(&ink, None)?;
                for (layout, x) in &lines {
                    ctx.DrawTextLayout(D2D_POINT_2F { x: *x, y: 0.0 }, layout, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
                let round = |l: f32, t: f32, w: f32, h: f32, r: f32| D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }, radiusX: r, radiusY: r };
                // The dock's mark: a dock with three icons, the middle one grown.
                let k = 17.0 * s / 24.0;
                let (mx, my) = ((mark.left + mark.right) * 0.5 - 12.0 * k, h as f32 * 0.5 - 12.5 * k);
                for (l, t, w, h, r) in [(2.0, 15.5, 20.0, 4.6, 2.3), (3.4, 9.0, 4.8, 4.8, 1.5), (9.0, 5.0, 6.0, 8.8, 1.8), (15.8, 9.0, 4.8, 4.8, 1.5)] {
                    ctx.FillRoundedRectangle(&round(mx + l * k, my + t * k, w * k, h * k, r * k), &brush);
                }
                let ink: ID2D1Brush = brush.cast()?;
                for (symbol, r) in &symbols {
                    let size = if *symbol == Symbol::Down { 13.0 } else { MARK };
                    crate::symbols::draw(&ctx, *symbol, *r, size * s, &ink)?;
                }
                for (pixels, w, h, r, round) in pics {
                    let side = (r.right - r.left).round();
                    crate::menu::picture(&ctx, &std::sync::Arc::new((pixels, w, h)), r.left, ((r.top + r.bottom - side) * 0.5).round(), side, round)?;
                }
                for (full, r) in &rings {
                    ring(&ctx, *full, r, s, &ink)?;
                }
                // Quick Settings: two switches, one off and one on.
                if let Some(r) = controls {
                    let (w, h_, line) = (17.0 * s, 6.6 * s, 1.4 * s);
                    let (l, mid) = ((r.left + r.right - w) * 0.5, h as f32 * 0.5);
                    // The one that's off is an outline, the one that's on is filled.
                    let (off, on) = (mid - h_ - 1.1 * s, mid + 1.1 * s);
                    ctx.DrawRoundedRectangle(&round(l + line * 0.5, off + line * 0.5, w - line, h_ - line, (h_ - line) * 0.5), &brush, line, None);
                    let knob = |x: f32, t: f32, r: f32| D2D1_ELLIPSE { point: D2D_POINT_2F { x, y: t + h_ * 0.5 }, radiusX: r, radiusY: r };
                    ctx.FillEllipse(&knob(l + h_ * 0.5, off, h_ * 0.5), &brush);
                    ctx.DrawRoundedRectangle(&round(l + line * 0.5, on + line * 0.5, w - line, h_ - line, (h_ - line) * 0.5), &brush, line, None);
                    ctx.FillEllipse(&knob(l + w - h_ * 0.5, on, h_ * 0.5), &brush);
                }
                Ok(())
            })();
            ctx.SetTransform(&Matrix3x2::identity());
            drawing.end()?;
            result?;
        }
        self.parts = parts;
        Ok(())
    }
}

/// How strong strip `i` of the progressive blur is: whole at the top, nearly gone at the bottom.
fn fading(i: usize) -> f32 {
    let t = i as f32 / STEPS as f32;
    1.0 - t * t
}

/// Moves the one `is` picks out to place `at` among the others.
fn put<T>(list: &mut Vec<T>, is: impl Fn(&T) -> bool, at: usize) {
    if let Some(i) = list.iter().position(is) {
        let one = list.remove(i);
        list.insert(at.min(list.len()), one);
    }
}

/// A ring in the middle of `r`, `full` of it (0-1) solid and the rest faint.
fn ring(ctx: &ID2D1DeviceContext, full: f32, r: &D2D_RECT_F, s: f32, ink: &ID2D1Brush) -> Result<()> {
    let (x, y, radius, line) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5, 6.4 * s, 2.6 * s);
    unsafe {
        ink.SetOpacity(0.32);
        ctx.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius }, ink, line, None);
        ink.SetOpacity(1.0);
        if full >= 0.995 {
            ctx.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius }, ink, line, None);
        } else if full > 0.005 {
            let shape = ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            let (sin, cos) = (full * std::f32::consts::TAU).sin_cos();
            sink.BeginFigure(D2D_POINT_2F { x, y: y - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + radius * sin, y: y - radius * cos },
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if full > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            ctx.DrawGeometry(&shape, ink, line, None);
        }
    }
    Ok(())
}

/// Whether the top of the wallpaper is so light that white letters would be hard to read.
fn light_on_top(p: &crate::mica::Picture) -> bool {
    let rows = (p.h as usize / 24).max(1);
    let px = &p.pixels[..(p.w as usize * rows * 4).min(p.pixels.len())];
    let sum: f32 = px.chunks_exact(4).map(|c| 0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32).sum();
    sum / (px.len() / 4).max(1) as f32 > 158.0
}

/// "Wed 23 Dec", in Windows' own language and order.
fn short_date() -> String {
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetDateFormatEx(PCWSTR::null(), windows::Win32::Globalization::ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd d MMM"), Some(&mut buf), PCWSTR::null());
        if n > 1 {
            return String::from_utf16_lossy(&buf[..n as usize - 1]);
        }
        let n = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut buf), PCWSTR::null());
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }
}

/// The name of the app in front; the desktop belongs to File Explorer.
fn front_name() -> String {
    let front = FRONT.with(|f| f.get());
    if front.is_invalid() {
        return "File Explorer".into();
    }
    app_name(front)
}

fn app_name(w: HWND) -> String {
    if crate::apps::is_dock_settings(w) {
        return "Not Another Dock".into();
    }
    if let Some(name) = crate::app_on_dock(w).map(|a| a.0) {
        return name;
    }
    name_of(&crate::apps::window_exe(w), || title(w), crate::apps::friendly_name)
}

/// The name of the program at `exe`, or its window's title now for Store apps (they share one
/// program). A program's name is looked up once: the bar asks every second. A title can change
/// and Windows gives a closed window's handle to a new one, so neither is kept.
fn name_of(exe: &str, title: impl FnOnce() -> String, look_up: impl FnOnce(&str) -> String) -> String {
    thread_local! {
        static NAMES: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }
    if exe.is_empty() || exe.to_ascii_lowercase().ends_with("applicationframehost.exe") {
        return title();
    }
    if let Some(name) = NAMES.with(|n| n.borrow().iter().find(|(e, _)| e == exe).map(|(_, n)| n.clone())) {
        return name;
    }
    let name = look_up(exe);
    NAMES.with(|n| {
        let mut n = n.borrow_mut();
        n.truncate(15);
        n.insert(0, (exe.to_string(), name.clone()));
    });
    name
}

#[test]
fn what_is_dragged_lands_between_the_others() {
    let moved = |c: char, at: usize| {
        let mut l: Vec<char> = "abcd".chars().collect();
        put(&mut l, |x| *x == c, at);
        l.into_iter().collect::<String>()
    };
    assert_eq!(moved('a', 0), "abcd");
    assert_eq!(moved('a', 2), "bcad");
    assert_eq!(moved('d', 0), "dabc");
    assert_eq!(moved('b', 9), "acdb");
}

#[test]
fn a_store_apps_name_follows_its_title() {
    let store = r"C:\Windows\System32\ApplicationFrameHost.exe";
    let named = |exe: &str, title: &str| name_of(exe, || title.into(), |e| format!("name of {e}"));
    assert_eq!(named(store, "Calculator"), "Calculator");
    assert_eq!(named(store, "Photos"), "Photos");
    assert_eq!(named("a.exe", "One - A"), "name of a.exe");
    // Kept from the first time, and per program.
    assert_eq!(name_of("a.exe", String::new, |_| unreachable!()), "name of a.exe");
    assert_eq!(named("b.exe", "One - A"), "name of b.exe");
}

fn title(w: HWND) -> String {
    let mut buf = [0u16; 300];
    let n = unsafe { GetWindowTextW(w, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// `text` cut to about `most` letters.
fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most - 1).collect::<String>().trim_end().to_string() + "…"
}

const ABOUT: usize = 1;
const SETTINGS: usize = 2;
const AUTO_HIDE: usize = 3;
const RESTART_DOCK: usize = 4;
const QUIT_DOCK: usize = 5;
const NEW_WINDOW: usize = 6;
const PIN: usize = 7;
const UNPIN: usize = 8;
const CLOSE: usize = 9;
const CLOSE_ALL: usize = 10;
const MINIMIZE: usize = 11;
const ZOOM: usize = 12;
const WIFI: usize = 13;
const WIFI_PICK: usize = 14;
const NETWORK_SETTINGS: usize = 15;
const POWER: usize = 100;
const WINDOW: usize = 1000;
const WIDGET_SETTINGS: usize = usize::MAX - 1;
const WIDGET_OFF: usize = usize::MAX - 2;
/// The three sizes of a widget.
const SIZE: usize = usize::MAX - 9;
const SIZES: [(&str, &str); 3] = [("small", "Small"), ("medium", "Medium"), ("large", "Large")];

/// A right-click on a widget: how much of it shows in the bar.
fn size_menu(id: WidgetId) -> Vec<Entry> {
    let now = BAR_CFG.with(|c| c.borrow().widget(id.key()).to_string());
    let mut e = vec![Entry::Header(id.title().into())];
    e.extend(SIZES.iter().enumerate().map(|(i, (key, name))| Entry::tick(SIZE + i, name, *key == now)));
    e.push(Entry::Separator);
    e.push(Entry::item(WIDGET_OFF, "Remove from the bar", None));
    e.push(Entry::item(WIDGET_SETTINGS, &format!("{} settings…", id.title()), None));
    e
}

/// What a widget knows, and what can be done with it.
fn widget_menu(id: WidgetId) -> Vec<Entry> {
    let (mut e, open) = widget(id, |w| w.details()).unwrap_or_default();
    e.push(Entry::Separator);
    if let Some(open) = open {
        e.push(Entry::item(OPEN, open, None));
    }
    e.push(Entry::item(WIDGET_SETTINGS, &format!("{} settings…", id.title()), None));
    e
}

/// What's been downloaded and uploaded while the network's panel is open.
#[derive(Default)]
struct Traffic {
    last: Option<(u64, u64, std::time::Instant)>,
    /// Now, in bytes a second: down, up.
    now: (f64, f64),
    down: Vec<f64>,
}

impl Traffic {
    /// Reads the counters again (at most about twice a second: other things ask too).
    fn read(&mut self) {
        let Some((down, up)) = crate::widgets::resources::network_bytes() else { return };
        if let Some((d, u, at)) = self.last {
            let gone = at.elapsed().as_secs_f64();
            if gone < 0.4 {
                return;
            }
            self.now = (down.saturating_sub(d) as f64 / gone, up.saturating_sub(u) as f64 / gone);
            self.down.push(self.now.0);
            if self.down.len() > 60 {
                self.down.remove(0);
            }
        }
        self.last = Some((down, up, std::time::Instant::now()));
    }
}

/// "1 Gbps", "866 Mbps".
fn link_words(bits: u64) -> String {
    let mbps = bits as f64 / 1e6;
    if mbps < 1000.0 {
        return format!("{mbps:.0} Mbps");
    }
    let gbps = format!("{:.1}", mbps / 1000.0);
    format!("{} Gbps", gbps.strip_suffix(".0").unwrap_or(&gbps))
}

/// The network's panel: how you're online, how busy it is, Wi-Fi if the PC has it.
fn network_menu(traffic: &mut Traffic) -> Vec<Entry> {
    use crate::cards::Card;
    use crate::status::Net;
    use crate::widgets::resources::speed;
    let net = crate::status::read().net;
    let (wifi, name) = crate::quick::network_state();
    let title = match net {
        Net::Wifi if !name.is_empty() && name != "Ethernet" => name,
        Net::Wifi => "Wi-Fi".into(),
        Net::Wired => "Ethernet cable".into(),
        Net::Offline => "No internet".into(),
    };
    let detail = match (net, crate::status::link_speed()) {
        (Net::Offline, _) => "Not connected to a network".into(),
        (_, Some(bits)) => format!("Connected  \u{B7}  {}", link_words(bits)),
        _ => "Connected".into(),
    };
    let symbol = match net {
        Net::Wifi => Symbol::Wifi,
        Net::Wired => Symbol::Wired,
        Net::Offline => Symbol::WifiOff,
    };
    let mut e = vec![Entry::Card { id: None, card: Card::Link { symbol, title, detail, on: net != Net::Offline } }];
    if net != Net::Offline {
        traffic.read();
        // (Never so tall that a trickle looks like a flood.)
        let most = traffic.down.iter().copied().fold(100_000.0, f64::max);
        e.push(Entry::Card {
            id: None,
            card: Card::Graph {
                symbol: Symbol::Download,
                title: "Download".into(),
                value: speed(traffic.now.0),
                detail: format!("Upload {}", speed(traffic.now.1)),
                points: traffic.down.iter().map(|v| (v / most) as f32).collect(),
                color: crate::cards::green(crate::settings::panel_dark()),
            },
        });
    }
    e.push(Entry::Separator);
    if let Some(on) = wifi {
        e.push(Entry::switch(WIFI, "Wi-Fi", on));
        if on {
            e.push(Entry::item(WIFI_PICK, "Choose a Wi-Fi network…", None));
        }
    }
    e.push(Entry::item(NETWORK_SETTINGS, "Network settings…", None));
    e
}

fn dock_menu() -> Vec<Entry> {
    let mut e = vec![
        Entry::item(ABOUT, "About Not Another Dock", None),
        Entry::item(SETTINGS, "Dock settings…", None),
        Entry::Separator,
        Entry::switch(AUTO_HIDE, "Hide the dock automatically", Config::load().0.behavior.auto_hide),
        Entry::Separator,
    ];
    for a in Action::ALL {
        // The ones that ask first say so with the dots.
        let text = match a {
            Action::Restart => "Restart PC…".to_string(),
            _ => format!("{}{}", a.label(), if a.question().is_some() { "…" } else { "" }),
        };
        e.push(Entry::item(POWER + a.id(), &text, None));
    }
    e.push(Entry::Separator);
    e.push(Entry::item(RESTART_DOCK, "Restart Not Another Dock", None));
    e.push(Entry::item(QUIT_DOCK, "Quit Not Another Dock", None));
    e
}

fn app_menu(front: HWND) -> Vec<Entry> {
    if front.is_invalid() {
        return vec![Entry::item(NEW_WINDOW, "New window", None)];
    }
    let name = app_name(front);
    if crate::apps::is_dock_settings(front) {
        return vec![Entry::item(ABOUT, "About Not Another Dock", None), Entry::Separator, Entry::item(CLOSE, "Close window", None)];
    }
    let mut e = vec![Entry::item(NEW_WINDOW, "New window", None)];
    let open = match crate::app_on_dock(front) {
        Some((_, pinned, windows)) => {
            e.push(if pinned { Entry::item(UNPIN, "Remove from the dock", None) } else { Entry::item(PIN, "Keep in the dock", None) });
            windows.len()
        }
        None => 1,
    };
    e.push(Entry::Separator);
    e.push(Entry::item(CLOSE, "Close window", None));
    if open > 1 {
        e.push(Entry::item(CLOSE_ALL, &format!("Close all {open} {} windows", shorten(&name, 24)), None));
    }
    e
}

fn windows_menu(front: HWND) -> (Vec<Entry>, Vec<HWND>) {
    let any = !front.is_invalid();
    let zoomed = any && unsafe { IsZoomed(front) }.as_bool();
    let style = if any { unsafe { GetWindowLongPtrW(front, GWL_STYLE) as u32 } } else { 0 };
    let mut e = vec![
        Entry::item(MINIMIZE, "Minimize", None).enabled(style & WS_MINIMIZEBOX.0 != 0),
        Entry::item(ZOOM, if zoomed { "Restore size" } else { "Maximize" }, None).enabled(style & WS_MAXIMIZEBOX.0 != 0),
    ];
    let list: Vec<HWND> = crate::apps::open_windows().into_iter().take(14).collect();
    if !list.is_empty() {
        e.push(Entry::Separator);
    }
    for (i, w) in list.iter().enumerate() {
        e.push(Entry::tick(WINDOW + i, &shorten(&title(*w), 48), *w == front));
    }
    (e, list)
}

/// Shows `part`'s menu and does what's picked. Waits meanwhile, so nothing here may be borrowed.
fn run_menu(hwnd: HWND, part: Part, second: bool) {
    if crate::menu::is_running() {
        // One is still up: this comes back round once it has let go.
        crate::menu::hand_over();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(second as isize));
        }
        return;
    }
    let Some((engine, anchor)) = with(hwnd, |b| {
        b.open = Some(part);
        b.light();
        b.rect_of(part).map(|r| (b.gfx.engine(), r))
    })
    .flatten() else {
        crate::menu::let_go();
        with(hwnd, |b| {
            b.open = None;
            b.light();
        });
        return;
    };
    let front = FRONT.with(|f| f.get());
    let mut traffic = Traffic::default();
    let (entries, list) = match part {
        Part::Network => {
            crate::quick::read_network_for(hwnd, TIMER_TICK);
            (network_menu(&mut traffic), vec![])
        }
        Part::Dock => (dock_menu(), vec![]),
        Part::App => (app_menu(front), vec![]),
        Part::Widget(id) if second => (size_menu(id), vec![]),
        Part::Widget(id) => (widget_menu(id), vec![]),
        _ => windows_menu(front),
    };
    // A widget's panel hangs centred under it, a menu from its title's left edge.
    let place = match part {
        Part::Widget(_) | Part::Network => Place::Below { centre_x: (anchor.left + anchor.right) / 2, top: anchor.bottom + (anchor.bottom - anchor.top) / 3 },
        _ => Place::Dropdown { anchor, min_w: 210.0 },
    };
    let mut resized = None;
    let picked = crate::menu::run_with(&engine, hwnd, entries, place, &mut |ev| match ev {
        Event::Toggled(AUTO_HIDE) => {
            crate::toggle_auto_hide();
            Reply::Keep(dock_menu())
        }
        Event::Toggled(k @ (PREVIOUS | PLAY_PAUSE | NEXT)) if part == Part::Widget(WidgetId::Music) => {
            let zone = if k == PREVIOUS { 1 } else if k == PLAY_PAUSE { 2 } else { 3 };
            widget(WidgetId::Music, |w| w.click(zone));
            Reply::Keep(widget_menu(WidgetId::Music))
        }
        // The song moves on and the numbers change while their menu is open.
        // (Ticks: the panel stays while the widget changes size beside it.)
        Event::Toggled(k) if second && let Part::Widget(id) = part && let Some((size, _)) = k.checked_sub(SIZE).and_then(|i| SIZES.get(i)) => {
            BAR_CFG.with(|c| c.borrow_mut().widgets.insert(id.key().into(), (*size).into()));
            with(hwnd, Bar::refresh);
            resized = Some(*size);
            Reply::Keep(size_menu(id))
        }
        Event::Toggled(WIFI) if part == Part::Network => {
            crate::quick::set_wifi(!crate::quick::network_state().0.unwrap_or(false));
            Reply::Keep(network_menu(&mut traffic))
        }
        Event::Timer(TIMER_TICK) if part == Part::Network => {
            tick(hwnd);
            Reply::Keep(network_menu(&mut traffic))
        }
        Event::Timer(TIMER_TICK) if let Part::Widget(id) = part => {
            tick(hwnd);
            Reply::Keep(if second { size_menu(id) } else { widget_menu(id) })
        }
        _ => Reply::Pass,
    });
    if let Some(a) = picked.and_then(|k| k.checked_sub(POWER)).filter(|k| *k < WINDOW - POWER).and_then(Action::from_id) {
        // The ones that close your apps ask once more, and only a fresh click answers.
        let sure = a.question().is_none_or(|q| {
            crate::menu::careful();
            let ask = vec![Entry::Header(q.into()), Entry::item(1, a.label(), None), Entry::item(2, "Cancel", None)];
            crate::menu::run_with(&engine, hwnd, ask, place, &mut |_| Reply::Pass) == Some(1)
        });
        if sure {
            a.run();
        }
    }
    // (Handed over, the next one lights its own part in a moment.)
    if !crate::menu::handed_over() {
        with(hwnd, |b| {
            b.open = None;
            b.light();
        });
    }
    if let Part::Widget(id) = part {
        if let Some(size) = resized {
            crate::edit_config(|c| {
                c.top_bar.widgets.insert(id.key().into(), size.into());
            });
        }
        match picked {
            Some(WIDGET_OFF) => crate::edit_config(|c| crate::widgets::set_enabled(c, id, false)),
            Some(OPEN) => {
                widget(id, |w| w.click(0));
            }
            Some(WIDGET_SETTINGS) => crate::settings::open_widget(&engine, id),
            Some(k) => {
                widget(id, |w| w.picked(k));
            }
            None => {}
        }
        return;
    }
    match picked {
        Some(ABOUT) => crate::settings::open_on(&engine, crate::settings::ABOUT_PAGE, None),
        Some(SETTINGS) => crate::settings::open(&engine),
        Some(RESTART_DOCK) => unsafe {
            crate::RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
            PostQuitMessage(0)
        },
        Some(WIFI_PICK) => crate::tiles::open_page("ms-availablenetworks:"),
        Some(NETWORK_SETTINGS) => crate::tiles::open_page("ms-settings:network-status"),
        Some(QUIT_DOCK) => unsafe { PostQuitMessage(0) },
        Some(NEW_WINDOW) if front.is_invalid() => crate::apps::launch("explorer.exe", ""),
        Some(NEW_WINDOW) => {
            if !crate::open_on_dock(front) {
                crate::apps::launch(&crate::apps::window_exe(front), "");
            }
        }
        Some(k @ (PIN | UNPIN)) => crate::keep_on_dock(front, k == PIN),
        Some(CLOSE) => crate::apps::close(front),
        Some(CLOSE_ALL) => {
            if let Some((_, _, windows)) = crate::app_on_dock(front) {
                windows.into_iter().for_each(crate::apps::close);
            }
        }
        Some(MINIMIZE) => crate::apps::minimize(&engine, front),
        Some(ZOOM) => unsafe {
            let what = if IsZoomed(front).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
            let _ = PostMessageW(front, WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
            crate::apps::activate(front);
        },
        Some(k) if k >= WINDOW => {
            if let Some(w) = list.get(k - WINDOW) {
                crate::apps::activate(*w);
            }
        }
        _ => {}
    }
}

fn press(hwnd: HWND, part: Part) {
    let Some((zone, r)) = with(hwnd, |b| b.rect_of(part).map(|z| (z, PILL * b.s * 0.5))).flatten() else { return };
    let Some(engine) = with(hwnd, |b| b.gfx.engine()) else { return };
    match part {
        // Not set up yet (no city chosen): straight to where that's done.
        Part::Widget(id) if BRIEFS.with(|b| b.borrow().iter().any(|(w, b)| *w == id && b.setup)) => crate::settings::open_widget(&engine, id),
        Part::Dock | Part::App | Part::Windows | Part::Network | Part::Widget(_) => {
            let same = with(hwnd, |b| b.open == Some(part)).unwrap_or(false);
            if same && crate::menu::is_open() {
                crate::menu::dismiss();
            } else if !crate::menu::just_closed_by_press_in(zone) {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(0));
                }
            }
        }
        Part::Search => crate::search::toggle(),
        Part::Controls => {
            crate::quick::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::quick::is_open());
        }
        Part::Clock | Part::Bell => {
            crate::calendar::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::calendar::is_open());
        }
        Part::Hidden => {
            crate::overflow::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::overflow::is_open());
        }
        Part::Tray(_) => tray_click(hwnd, part, crate::tray::Click::Left),
    }
}

/// Passes a click on a tray icon to its app.
fn tray_click(hwnd: HWND, part: Part, click: crate::tray::Click) {
    let Part::Tray(i) = part else { return };
    let Some((key, zone, engine)) = with(hwnd, |b| Some((b.shown.tray.get(i)?.key.clone(), b.rect_of(part)?, b.gfx.engine()))).flatten() else { return };
    let at = POINT { x: (zone.left + zone.right) / 2, y: (zone.top + zone.bottom) / 2 };
    if click == crate::tray::Click::Right {
        crate::traymenu::right_click(&engine, hwnd, &key, at, at.x, zone.bottom, true);
    } else {
        crate::tray::click(&key, click, at);
    }
}

/// The wheel over a widget goes to its next item, elsewhere on the right it's the volume.
fn wheel(hwnd: HWND, part: Part, delta: i32) {
    match part {
        Part::Widget(id) => {
            if widget(id, |w| w.scroll(-delta.signum())).unwrap_or(false) {
                widgets_changed();
            }
        }
        Part::Controls | Part::Network => {
            crate::status::change_volume(delta as f32 / 120.0 * 0.02);
            with(hwnd, Bar::refresh);
        }
        _ => {}
    }
}

/// Once a second, just after the clock moves on.
fn tick(hwnd: HWND) {
    unsafe { SetTimer(hwnd, TIMER_TICK, crate::dock::next_second(), None) };
    freshen();
    look();
}

/// A held tray icon or widget was let go: a click if it wasn't moved, otherwise it stays where it is.
fn let_go(hwnd: HWND, held: Held) {
    if !held.moving {
        press(hwnd, held.part);
        return;
    }
    match held.part {
        Part::Widget(_) => {
            let shown: Vec<WidgetId> = with(hwnd, |b| b.shown.widgets.iter().map(|w| w.0).collect()).unwrap_or_default();
            // At once, before the settings are read again.
            WIDGETS.with(|w| {
                if let Ok(mut w) = w.try_borrow_mut() {
                    w.sort_by_key(|w| shown.iter().position(|s| *s == w.id()).unwrap_or(usize::MAX));
                }
            });
            freshen();
            crate::edit_config(|c| {
                let mut order = crate::widgets::order(c);
                // (Those with nothing to show just now come last.)
                order.sort_by_key(|(_, id)| shown.iter().position(|s| s == id).unwrap_or(usize::MAX));
                c.widgets.widget_order = crate::widgets::merge_order(&c.widgets.widget_order, &order);
            });
        }
        _ if held.out => crate::tray::set_promoted(&held.key, false),
        _ => {
            let left = with(hwnd, |b| b.monitor.left).unwrap_or(0);
            crate::tray::move_to(&held.key, left + held.centre(), false);
        }
    }
    with(hwnd, |b| {
        b.refresh();
        b.light();
    });
}

fn lit_while(hwnd: HWND, part: Part, open: bool) {
    with(hwnd, |b| {
        b.open = open.then_some(part);
        b.light();
    });
}

fn hovered(hwnd: HWND, part: Option<Part>) {
    let mut entered = None;
    let switch = with(hwnd, |b| {
        if b.hover == part {
            return false;
        }
        b.hover = part;
        entered = part;
        // With a menu open, pointing at another title opens that one.
        let other = part.is_some_and(|p| p.has_menu() && b.open.is_some_and(|o| o.has_menu() && o != p));
        b.light();
        other
    })
    .unwrap_or(false);
    if let Some(part @ Part::Tray(_)) = entered {
        tray_click(hwnd, part, crate::tray::Click::Hover);
    }
    if switch && crate::menu::is_open() && let Some(p) = part {
        crate::menu::hand_over();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(p.code()), LPARAM(0));
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let at = || with(hwnd, |b| b.part_at((lp.0 & 0xFFFF) as u16 as i16 as f32)).flatten();
    match msg {
        WM_MOUSEMOVE => {
            if with(hwnd, |b| !std::mem::replace(&mut b.tracking, true)).unwrap_or(false) {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
            }
            if !with(hwnd, Bar::drag).unwrap_or(false) {
                hovered(hwnd, at());
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(hwnd, |b| b.tracking = false);
            hovered(hwnd, None);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(part) = at() && !with(hwnd, |b| b.hold(part)).unwrap_or(false) {
                press(hwnd, part);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(held) = with(hwnd, |b| b.held.take()).flatten() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let_go(hwnd, held);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with(hwnd, |b| {
                if b.held.take().is_some_and(|h| h.moving) {
                    b.refresh();
                }
            });
            LRESULT(0)
        }
        WM_APP_MENU => {
            if let Some(part) = Part::from_code(wp.0) {
                run_menu(hwnd, part, lp.0 != 0);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP => {
            match at() {
                Some(part @ Part::Tray(_)) => tray_click(hwnd, part, crate::tray::Click::Right),
                Some(part @ Part::Widget(_)) => unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(1));
                },
                Some(part) if part.has_menu() => press(hwnd, part),
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            // (The wheel's place is on the screen, not in the window.)
            let x = (lp.0 & 0xFFFF) as u16 as i16 as i32;
            if let Some(part) = with(hwnd, |b| b.part_at((x - b.monitor.left) as f32)).flatten() {
                wheel(hwnd, part, ((wp.0 >> 16) & 0xFFFF) as u16 as i16 as i32);
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_TICK => {
            tick(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[test]
fn the_bar_frosts_only_for_windows_reaching_under_it() {
    let bar = RECT { left: 0, top: 0, right: 1920, bottom: 30 };
    let at = |left, top, right, bottom| RECT { left, top, right, bottom };
    assert!(!reaches(&at(0, 30, 1920, 1080), &bar), "a maximized window");
    assert!(!reaches(&at(0, 29, 1920, 1080), &bar));
    assert!(reaches(&at(300, 10, 900, 700), &bar));
    assert!(!reaches(&at(1920, 0, 3840, 1080), &bar), "one on the next display");
}

#[test]
fn letters_are_dark_only_on_a_light_wallpaper() {
    let of = |top: u8, rest: u8| {
        let (w, h) = (160usize, 90usize);
        let pixels = (0..w * h).flat_map(|i| { let v = if i < w * 6 { top } else { rest }; [v, v, v, 255] }).collect();
        crate::mica::Picture { pixels, w: w as u32, h: h as u32 }
    };
    assert!(light_on_top(&of(230, 20)));
    assert!(!light_on_top(&of(40, 250)));
}

#[test]
fn long_window_titles_are_cut_short() {
    assert_eq!(shorten("Notes", 10), "Notes");
    assert_eq!(shorten("A rather long title", 9), "A rather…");
}
