//! The bar along the top of the screen that goes with liquid glass: menus for the dock, for the
//! app in front and for the open windows on the left; the weather, network, search, Quick
//! Settings and the clock on the right. It has no background of its own over the wallpaper, and
//! frosts over while a window reaches under it.
//!
//! Every display with a dock gets one. Windows keeps other windows below it (it reserves its
//! strip, like a taskbar), and it goes away while something is full screen.

use crate::config::Config;
use crate::gfx::{Engine, Gfx, color, v2, v3};
use crate::menu::{Entry, Event, Place, Reply};
use crate::power::Action;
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
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// Sizes in DIPs.
const HEIGHT: f32 = 30.0;
const PILL: f32 = 24.0;
const SIDE: f32 = 8.0;
const FONT: f32 = 13.0;
/// The longest an app's name gets before it's cut short.
const NAME_MOST: f32 = 260.0;

/// Open the menu in wparam (posted, so one that's still up can finish first).
const WM_APP_MENU: u32 = WM_APP + 70;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_TICK: usize = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Dock,
    App,
    Windows,
    Weather,
    Network,
    Search,
    Controls,
    Clock,
}

impl Part {
    /// The ones with a menu: with one open, pointing at another opens that instead.
    const MENUS: [Part; 3] = [Part::Dock, Part::App, Part::Windows];

    fn has_menu(self) -> bool {
        Self::MENUS.contains(&self)
    }
}

/// What the bar says.
#[derive(Clone, PartialEq, Default)]
struct Words {
    app: String,
    weather: Option<String>,
    /// Network, and the battery if there is one (Segoe Fluent Icons).
    status: String,
    clock: String,
    /// Dark letters (for a light wallpaper) instead of white.
    ink: bool,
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
    /// Behind the text: the pill under the mouse or an open menu, and the frost.
    pill: SpriteVisual,
    pill_brush: CompositionColorBrush,
    glide: ImplicitAnimationCollection,
    frost: [SpriteVisual; 2],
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
                    Err(e) => crate::health::log(&format!("top bar couldn't be made: {}", e.message())),
                }
            }
        }
        bars.iter_mut().for_each(Bar::place);
    });
    look();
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
    // The blur and the tint fade one by one: put together in a layer that fades, the blur has
    // nothing to blur and comes out black.
    let frost_layer = |brush: &CompositionBrush| -> Result<SpriteVisual> {
        let layer = c.CreateSpriteVisual()?;
        layer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        layer.SetBrush(brush)?;
        layer.SetOpacity(0.0)?;
        layer.SetImplicitAnimations(&glide)?;
        Ok(layer)
    };
    let frost = [frost_layer(&c.CreateHostBackdropBrush()?.cast()?)?, frost_layer(&frost_tint.cast()?)?];
    let try_ = std::env::var("FROST_TEST").unwrap_or_default();
    frost[0].SetImplicitAnimations(None)?;
    frost[0].SetOpacity(1.0)?;
    match try_.as_str() {
        "0" => {
            let clip = c.CreateRectangleClipWithSidesAndRadius(0., 0., 4000., 30., v2(1., 1.), v2(1., 1.), v2(1., 1.), v2(1., 1.))?;
            frost[0].SetClip(&clip)?;
        }
        "1" => {
            let mask: CompositionBrush = gfx.rounded_brush(2.0, None)?.cast()?;
            frost[0].SetBrush(&crate::effects::masked(&c, &c.CreateHostBackdropBrush()?.cast()?, &mask)?)?;
        }
        "2" => {
            frost[0].SetRelativeSizeAdjustment(v2(1.0, 0.8))?;
        }
        _ => {
            frost[0].SetClip(&c.CreateInsetClipWithInsets(1.0, 1.0, 1.0, 1.0)?)?;
        }
    }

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
    for layer in &frost {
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
        pill,
        pill_brush,
        glide,
        frost,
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
            let s = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0;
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
            let try_ = std::env::var("FROST_TEST").unwrap_or_default();
            let _ = self.frost[1].SetOpacity(if covered { 1.0 } else { 0.0 });
            let _ = try_;
        }
    }

    fn tint(&self) {
        let dark = crate::settings::panel_dark();
        let _ = self.frost_tint.SetColor(color(if dark { (28, 28, 30, 150) } else { (246, 246, 248, 165) }));
    }

    fn words(&self) -> Words {
        let now = crate::status::read();
        let glyphs = now.glyphs();
        let mut status = glyphs.first().cloned().unwrap_or_default();
        if now.battery.is_some() && let Some(battery) = glyphs.last() {
            status.push_str(battery);
        }
        Words {
            app: front_name(),
            weather: crate::widgets::weather::short(),
            status,
            clock: format!("{}   {}", short_date(), now.time),
            // On the frost the theme decides, over the wallpaper what's behind it.
            ink: if self.covered { !crate::settings::panel_dark() } else { self.wallpaper.get().is_some_and(light_on_top) },
        }
    }

    /// Draws it again if anything it says has changed.
    fn refresh(&mut self) {
        // The panel it opened may have closed.
        let shut = match self.open {
            Some(Part::Controls | Part::Network) => !crate::quick::is_open(),
            Some(Part::Clock) => !crate::calendar::is_open(),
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
                Ok(()) => self.light(),
                Err(e) => crate::health::log(&format!("top bar couldn't draw: {}", e.message())),
            }
        }
    }

    fn part_at(&self, x: f32) -> Option<Part> {
        // The whole height counts: the mouse thrown against the top edge still hits.
        self.parts.iter().find(|(p, r)| *p != Part::Weather && x >= r.left && x < r.right).map(|(p, _)| *p)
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
        let _ = self.pill_brush.SetColor(color(if self.shown.ink && self.covered { (0, 0, 0, 255) } else { (255, 255, 255, 255) }));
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
        let _ = self.pill.SetOpacity(if self.shown.ink && self.covered { strength * 0.5 } else { strength });
    }

    fn draw(&mut self) -> Result<()> {
        let (s, (w, h)) = (self.s, self.size);
        let dwrite = self.gfx.dwrite();
        let line = |text: &str, family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32, most: f32| -> Result<(IDWriteTextLayout, f32)> {
            unsafe {
                let f = dwrite.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, w!("en-us"))?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dwrite.CreateEllipsisTrimmingSign(&f)?)?;
                let layout = dwrite.CreateTextLayout(&crate::apps::wide(text).split_last().map_or(vec![], |t| t.1.to_vec()), &f, most * s, h as f32)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut m)?;
                Ok((layout, m.widthIncludingTrailingWhitespace.min(most * s)))
            }
        };
        let (words, icons) = (w!("Segoe UI Variable Text"), w!("Segoe Fluent Icons"));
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
            let (layout, width) = line(text, words, weight, FONT, NAME_MOST)?;
            let r = pill(x, width.ceil() + 2.0 * pad);
            lines.push((layout, r.left + pad));
            parts.push((part, r));
            x = r.right;
        }
        let left_end = x;

        // From the right: the clock, then the rest.
        let mut x = w as f32 - (SIDE * s).round();
        let mut from_right = |part: Part, text: &str, family: PCWSTR, size: f32, pad: f32| -> Result<()> {
            let (layout, width) = line(text, family, DWRITE_FONT_WEIGHT_MEDIUM, size, 400.0)?;
            let pad = (pad * s).round();
            let r = pill(x - width.ceil() - 2.0 * pad, width.ceil() + 2.0 * pad);
            // On a very narrow display the left side goes first.
            if r.left < left_end {
                return Ok(());
            }
            lines.push((layout, r.left + pad));
            parts.push((part, r));
            x = r.left;
            Ok(())
        };
        from_right(Part::Clock, &self.shown.clock, words, FONT, 10.0)?;
        // (Its two switches are drawn below; the text is only the room for them.)
        from_right(Part::Controls, "\u{2003}\u{2002}", words, FONT, 9.0)?;
        from_right(Part::Search, "\u{E721}", icons, 14.0, 10.0)?;
        // The icons of the network and the battery stand a little apart.
        let status: String = self.shown.status.chars().flat_map(|c| [c, '\u{2009}']).collect();
        from_right(Part::Network, status.trim_end(), icons, 15.0, 10.0)?;
        if let Some(weather) = &self.shown.weather {
            from_right(Part::Weather, weather, words, FONT, 10.0)?;
        }

        self.surface.Resize(SizeInt32 { Width: w, Height: h })?;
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
                // Quick Settings: two switches, one off and one on.
                if let Some((_, r)) = parts.iter().find(|(p, _)| *p == Part::Controls) {
                    let (w, h_, line) = (16.0 * s, 6.0 * s, 1.3 * s);
                    let (l, mid) = ((r.left + r.right - w) * 0.5, h as f32 * 0.5);
                    for (t, on) in [(mid - h_ - 1.2 * s, false), (mid + 1.2 * s, true)] {
                        ctx.DrawRoundedRectangle(&round(l + line * 0.5, t + line * 0.5, w - line, h_ - line, (h_ - line) * 0.5), &brush, line, None);
                        let x = if on { l + w - h_ * 0.5 } else { l + h_ * 0.5 };
                        let knob = D2D1_ELLIPSE { point: D2D_POINT_2F { x, y: t + h_ * 0.5 }, radiusX: h_ * 0.5, radiusY: h_ * 0.5 };
                        ctx.FillEllipse(&knob, &brush);
                    }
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
    thread_local! {
        /// The last answers: the same window is asked about every second.
        static NAMES: RefCell<Vec<(isize, String)>> = const { RefCell::new(Vec::new()) };
    }
    if crate::apps::is_dock_settings(w) {
        return "Not Another Dock".into();
    }
    if let Some(name) = crate::app_on_dock(w).map(|a| a.0) {
        return name;
    }
    if let Some(name) = NAMES.with(|n| n.borrow().iter().find(|(h, _)| *h == w.0 as isize).map(|(_, n)| n.clone())) {
        return name;
    }
    let exe = crate::apps::window_exe(w);
    // Store apps share one program: their windows have the names.
    let name = if exe.is_empty() || exe.to_ascii_lowercase().ends_with("applicationframehost.exe") { title(w) } else { crate::apps::friendly_name(&exe) };
    NAMES.with(|n| {
        let mut n = n.borrow_mut();
        n.truncate(15);
        n.insert(0, (w.0 as isize, name.clone()));
    });
    name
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
const POWER: usize = 100;
const WINDOW: usize = 1000;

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
fn run_menu(hwnd: HWND, part: Part) {
    if crate::menu::is_open() {
        // One is still finishing: this comes back round once it has.
        crate::menu::dismiss();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part as usize), LPARAM(0));
        }
        return;
    }
    let Some((engine, anchor)) = with(hwnd, |b| {
        b.open = Some(part);
        b.light();
        b.rect_of(part).map(|r| (b.gfx.engine(), r))
    })
    .flatten() else {
        return;
    };
    let front = FRONT.with(|f| f.get());
    let (entries, list) = match part {
        Part::Dock => (dock_menu(), vec![]),
        Part::App => (app_menu(front), vec![]),
        _ => windows_menu(front),
    };
    let place = Place::Dropdown { anchor, min_w: 210.0 };
    let picked = crate::menu::run_with(&engine, hwnd, entries, place, &mut |ev| match ev {
        Event::Toggled(AUTO_HIDE) => {
            crate::toggle_auto_hide();
            Reply::Keep(dock_menu())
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
    with(hwnd, |b| {
        b.open = None;
        b.light();
    });
    match picked {
        Some(ABOUT) => crate::settings::open_on(&engine, crate::settings::ABOUT_PAGE, None),
        Some(SETTINGS) => crate::settings::open(&engine),
        Some(RESTART_DOCK) => unsafe {
            crate::RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
            PostQuitMessage(0)
        },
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
        Part::Dock | Part::App | Part::Windows => {
            let same = with(hwnd, |b| b.open == Some(part)).unwrap_or(false);
            if same && crate::menu::is_open() {
                crate::menu::dismiss();
            } else if !crate::menu::just_closed_by_press_in(zone) {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part as usize), LPARAM(0));
                }
            }
        }
        Part::Search => crate::search::toggle(),
        Part::Network | Part::Controls => {
            crate::quick::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::quick::is_open());
        }
        Part::Clock => {
            crate::calendar::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::calendar::is_open());
        }
        Part::Weather => {}
    }
}

fn lit_while(hwnd: HWND, part: Part, open: bool) {
    with(hwnd, |b| {
        b.open = open.then_some(part);
        b.light();
    });
}

fn hovered(hwnd: HWND, part: Option<Part>) {
    let switch = with(hwnd, |b| {
        if b.hover == part {
            return false;
        }
        b.hover = part;
        // With a menu open, pointing at another title opens that one.
        let other = part.is_some_and(|p| p.has_menu() && b.open.is_some_and(|o| o.has_menu() && o != p));
        b.light();
        other
    })
    .unwrap_or(false);
    if switch && crate::menu::is_open() && let Some(p) = part {
        crate::menu::dismiss();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(p as usize), LPARAM(0));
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
            hovered(hwnd, at());
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(hwnd, |b| b.tracking = false);
            hovered(hwnd, None);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(part) = at() {
                press(hwnd, part);
            }
            LRESULT(0)
        }
        WM_APP_MENU => {
            if let Some(part) = Part::MENUS.into_iter().find(|p| *p as usize == wp.0) {
                run_menu(hwnd, part);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wp.0 == TIMER_TICK => {
            look();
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
