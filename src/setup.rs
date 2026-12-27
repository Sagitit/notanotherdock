//! The setup screen: a short first-run guide in the style of Windows 11's own setup pages
//! (WinUI 3): a Mica window with one step per page, a picture of the dock, choice tiles, setting
//! cards with toggle switches, page dots and an accent "Next" button. It shows the first time
//! Not Another Dock starts, and again from Settings. Every choice applies to the dock at once.

use crate::gfx::{Upright as _, Formats as _};
use crate::config::Config;
use crate::gfx::{Engine, Gfx, v2};
use crate::settings::{BACKGROUNDS, Pal, apply_window_theme, inside, palette, rect, rgba, theme, wide};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Posted once per frame of the display while something moves.
mod a11y;

const WM_APP_FRAME: u32 = WM_APP + 44;
const WM_MOUSELEAVE: u32 = 0x02A3;
const PAGES: usize = 5;
/// The looks offered on the "Pick a look" page (ids from the settings' backgrounds).
const LOOKS: [(&str, &str); 5] = [
    ("system", crate::lang::nt!("Match Windows")),
    ("liquid", crate::lang::nt!("Liquid glass")),
    ("dark", crate::lang::nt!("Dark glass")),
    ("light", crate::lang::nt!("Light glass")),
    ("black", crate::lang::nt!("Solid black")),
];

/// Something on the page that can be clicked.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Next,
    Back,
    Skip,
    Look(usize),
    Position(crate::config::Edge),
    Toggle(&'static str),
    Dot(usize),
    /// A way of starting with Windows (its place in `startup::MODES`).
    Mode(usize),
}

/// A setting card with a toggle switch: key, icon, title, description.
type Card = (&'static str, &'static str, &'static str, &'static str);

const TASKBAR_CARDS: [Card; 4] = [
    ("hide_taskbar", "\u{E7C4}", crate::lang::nt!("Hide the Windows taskbar"), crate::lang::nt!("Not Another Dock takes its place. The taskbar comes back when you quit.")),
    ("status_area", "\u{E823}", crate::lang::nt!("Clock and tray in the dock"), crate::lang::nt!("Time, notifications, tray icons, network, sound and battery at the dock's right end")),
    ("auto_hide", "\u{E8A0}", crate::lang::nt!("Hide the dock until you need it"), crate::lang::nt!("It slides away and comes back when you move the mouse to the dock’s screen edge")),
    ("window_previews", "\u{E8A9}", crate::lang::nt!("Window previews"), crate::lang::nt!("Pictures of an app's windows when you point at its icon")),
];

const FINAL_CARDS: [Card; 3] = [
    ("magic_lamp", "\u{E945}", crate::lang::nt!("Magic-lamp minimize"), crate::lang::nt!("Windows pour into their dock icon when minimized, and back out when restored")),
    ("bounce_on_launch", "\u{E768}", crate::lang::nt!("Bounce when opening an app"), crate::lang::nt!("The app's icon hops while the app starts")),
    ("startup", "\u{E7E8}", crate::lang::nt!("Start with Windows"), crate::lang::nt!("Not Another Dock is there every time you sign in")),
];

const PLACE_CARDS: [Card; 2] = [
    ("hover_glide", "\u{E7C9}", crate::lang::nt!("Animate highlights"), crate::lang::nt!("Slide the highlight between nearby controls")),
    ("reserve_space", "\u{E8A7}", crate::lang::nt!("Keep windows above the dock"), crate::lang::nt!("Reserves space along the dock edge and turns off auto-hide.")),
];

/// A page's title and what it's about.
fn page_words(page: usize) -> (&'static str, &'static str) {
    match page {
        0 => (crate::lang::t("Welcome to Not Another Dock"), crate::lang::t("Choose a look, place your dock and decide how it works with Windows. Changes apply as you go.")),
        1 => (crate::lang::t("Pick a look"), crate::lang::t("How the dock's glass looks. You can change it any time in Settings.")),
        2 => (crate::lang::t("Make it your taskbar"), crate::lang::t("Not Another Dock can stand in for the Windows taskbar.")),
        3 => (crate::lang::t("Place your dock"), crate::lang::t("Choose the bottom, left or right edge for your apps, widgets, clock and tray.")),
        _ => (crate::lang::t("Ready to go"), crate::lang::t("Drag a shortcut onto the dock to pin it. Right-click the dock to open Settings.")),
    }
}

pub(crate) struct Fonts {
    pub(crate) scale: f32,
    pub(crate) body: IDWriteTextFormat,
    pub(crate) caption: IDWriteTextFormat,
    pub(crate) title: IDWriteTextFormat,
    pub(crate) step: IDWriteTextFormat,
    pub(crate) card_icon: IDWriteTextFormat,
    pub(crate) badge: IDWriteTextFormat,
}

/// The text styles of the setup screen (also the installer's), at scale `s`.
pub(crate) fn make_fonts(dwrite: &IDWriteFactory, s: f32) -> Result<Fonts> {
    let mk = |family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32| unsafe {
        dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, crate::lang::locale())
    };
    let text = w!("Segoe UI Variable Text");
    let icons = w!("Segoe Fluent Icons");
    Ok(Fonts {
        scale: s,
        body: mk(text, DWRITE_FONT_WEIGHT_NORMAL, 14.0)?,
        caption: mk(text, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
        title: mk(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 28.0)?,
        step: mk(text, DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.0)?,
        card_icon: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 20.0)?,
        badge: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 10.0)?,
    })
}

struct Setup {
    hwnd: HWND,
    gfx: Gfx,
    surface: CompositionDrawingSurface,
    _sprite: SpriteVisual,
    dwrite: IDWriteFactory,
    fonts: Option<Fonts>,
    cfg: Config,
    revision: String,
    startup: bool,
    page: usize,
    /// The page sliding in: 0 (just switched) .. 1 (in place), and from which side.
    enter: f32,
    forward: bool,
    hover: Option<Target>,
    focus: Option<Target>,
    pressed: Option<Target>,
    /// Where each clickable thing was drawn (filled in while painting).
    hits: RefCell<Vec<(D2D_RECT_F, Target)>>,
    /// Toggle knobs mid-slide: key and position 0 (off) .. 1 (on).
    knobs: Vec<(&'static str, f32)>,
    w: f32,
    h: f32,
    s: f32,
    dark: bool,
    accent: D2D1_COLOR_F,
    frames: crate::frames::FrameClock,
    anim_last: Option<Instant>,
    tracking: bool,
}

thread_local! {
    static WIN: RefCell<Option<Setup>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Setup) -> R) -> Option<R> {
    WIN.with(|w| {
        let mut b = w.try_borrow_mut().ok()?;
        b.as_mut().map(f)
    })
}

fn done_marker() -> std::path::PathBuf {
    crate::config::config_dir().join("setup-done")
}

/// The setup screen has been seen (finished, skipped or closed).
pub fn done() -> bool {
    done_marker().exists()
}

fn mark_done() {
    let _ = std::fs::create_dir_all(crate::config::config_dir());
    crate::config::write_if_changed(&done_marker(), "1");
}

/// Opens the setup screen, or brings it to the front if it's already open.
pub fn open(engine: &Rc<Engine>) {
    let found = WIN.with(|w| w.try_borrow().map(|w| w.as_ref().map(|s| s.hwnd)));
    // Busy: a question of its own is open (it holds the window), so that comes to the front.
    let Ok(found) = found else {
        unsafe {
            if let Ok(h) = FindWindowW(w!("HarborDockSetup"), None) {
                let _ = SetForegroundWindow(GetLastActivePopup(h));
            }
        }
        return;
    };
    if let Some(h) = found {
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let Some(s) = create(engine) else { return };
    let hwnd = s.hwnd;
    WIN.with(|w| *w.borrow_mut() = Some(s));
    with(|s| {
        s.resize();
        s.paint_now();
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The config file changed elsewhere (the dock's menu, Settings): show the new values.
pub fn theme_changed() {
    with(|s| {
        (s.dark, s.accent) = theme();
        apply_window_theme(s.hwnd, s.dark);
        s.paint_now();
    });
}

pub fn config_changed() {
    with(|s| {
        (s.cfg, s.revision) = Config::load();
        s.startup = crate::dock::startup_enabled();
        s.paint_now();
    });
}

fn create(engine: &Rc<Engine>) -> Option<Setup> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockSetup"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(HINSTANCE(instance.0), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        let dpi = GetDpiForSystem() as f32 / 96.0;
        let mut wa = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let (w, h) = (((780.0 * dpi) as i32).min(wa.right - wa.left), ((660.0 * dpi) as i32).min(wa.bottom - wa.top));
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            w!("HarborDockSetup"),
            &windows::core::HSTRING::from(crate::lang::t("Set up Not Another Dock")),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            wa.left + (wa.right - wa.left - w) / 2,
            wa.top + (wa.bottom - wa.top - h) / 2,
            w,
            h,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
        .ok()?;
        let (dark, accent) = theme();
        apply_window_theme(hwnd, dark);
        let mica = DWMSBT_MAINWINDOW;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &mica as *const _ as *const _, 4);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 });
        let gfx = Gfx::new(engine, hwnd).ok()?;
        let surface = gfx.new_surface(1.0, 1.0).ok()?;
        let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface).ok()?;
        let _ = brush.SetStretch(CompositionStretch::None);
        let _ = brush.SetHorizontalAlignmentRatio(0.0);
        let _ = brush.SetVerticalAlignmentRatio(0.0);
        let sprite = gfx.compositor.CreateSpriteVisual().ok()?;
        let _ = sprite.SetBrush(&brush);
        let _ = sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0));
        gfx.root.Children().ok()?.InsertAtTop(&sprite).ok()?;
        let dwrite = gfx.dwrite();
        let (cfg, revision) = Config::load();
        Some(Setup {
            hwnd,
            gfx,
            surface,
            _sprite: sprite,
            dwrite,
            fonts: None,
            cfg, revision,
            startup: crate::dock::startup_enabled(),
            page: 0,
            enter: 1.0,
            forward: true,
            hover: None,
            focus: None,
            pressed: None,
            hits: RefCell::new(Vec::new()),
            knobs: Vec::new(),
            w: 0.0,
            h: 0.0,
            s: dpi,
            dark,
            accent,
            frames: crate::frames::FrameClock::new(),
            anim_last: None,
            tracking: false,
        })
    }
}

impl Setup {
    // ------------------------------------------------------------------ values

    fn get_bool(&self, key: &str) -> bool {
        let c = &self.cfg;
        match key {
            "hide_taskbar" => c.behavior.hide_taskbar,
            "status_area" => c.status.status_area,
            "auto_hide" => c.behavior.auto_hide,
            "reserve_space" => c.layout.reserve_space,
            "hover_glide" => c.animation.hover_glide,
            "window_previews" => c.previews.window_previews,
            "magic_lamp" => c.animation.magic_lamp,
            "bounce_on_launch" => c.animation.bounce_on_launch,
            "startup" => self.startup,
            _ => false,
        }
    }

    fn set_bool(&mut self, key: &str, v: bool) {
        let mut next = self.cfg.clone();
        let c = &mut next;
        match key {
            "hide_taskbar" => c.behavior.hide_taskbar = v,
            "status_area" => c.status.status_area = v,
            "auto_hide" => c.set_auto_hide(v),
            "reserve_space" => c.set_reserved(v),
            "hover_glide" => c.animation.hover_glide = v,
            "window_previews" => c.previews.window_previews = v,
            "magic_lamp" => c.animation.magic_lamp = v,
            "bounce_on_launch" => c.animation.bounce_on_launch = v,
            "startup" => {
                crate::dock::set_startup(v);
                // As it is now (unchanged if the last change is still being made).
                self.startup = crate::dock::startup_enabled();
                return;
            }
            _ => return,
        }
        self.save_config(next);
    }

    /// The look (background) chosen now, as an index into LOOKS.
    fn look(&self) -> Option<usize> {
        let id = BACKGROUNDS.iter().find(|b| b.2.eq_ignore_ascii_case(self.cfg.appearance.background_color.trim())).map(|b| b.0)?;
        LOOKS.iter().position(|l| l.0 == id)
    }

    fn set_look(&mut self, i: usize) {
        let Some(b) = BACKGROUNDS.iter().find(|b| b.0 == LOOKS[i].0) else { return };
        let mut next = self.cfg.clone();
        next.appearance.glass_theme.clear();
        next.appearance.background_color = b.2.into();
        next.appearance.background_blur = b.3;
        self.save_config(next);
    }

    fn save_config(&mut self, next: Config) {
        match next.save_checked(&self.revision, true, None) {
            Ok(text) => (self.cfg,self.revision) = (next,text),
            Err(error) => {
                (self.cfg,self.revision) = Config::load();
                crate::config::report_save_error(self.hwnd, &error);
            }
        }
    }

    fn knob(&self, key: &str) -> f32 {
        self.knobs.iter().find(|k| k.0 == key).map_or(self.get_bool(key) as u8 as f32, |k| k.1)
    }

    // ------------------------------------------------------------------ layout

    fn resize(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
            self.s = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0;
        }
        self.w = (rc.right - rc.left).max(1) as f32;
        self.h = (rc.bottom - rc.top).max(1) as f32;
        let _ = self.surface.Resize(SizeInt32 { Width: self.w as i32, Height: self.h as i32 });
    }

    fn ensure_fonts(&mut self) -> Result<()> {
        if self.fonts.as_ref().is_some_and(|f| f.scale == self.s) {
            return Ok(());
        }
        self.fonts = Some(make_fonts(&self.dwrite, self.s)?);
        Ok(())
    }

    fn hit(&self, x: f32, y: f32) -> Option<Target> {
        self.hits.borrow().iter().rev().find(|(r, _)| inside(r, x, y)).map(|(_, t)| *t)
    }

    // ------------------------------------------------------------------ input

    fn on_move(&mut self, x: f32, y: f32) {
        if !self.tracking {
            self.tracking = true;
            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        }
        let h = self.hit(x, y);
        if h != self.hover {
            self.hover = h;
            self.paint_now();
        }
    }

    fn on_leave(&mut self) {
        self.tracking = false;
        if self.hover.is_some() {
            self.hover = None;
            self.paint_now();
        }
    }

    fn on_down(&mut self, x: f32, y: f32) {
        self.focus = None;
        self.pressed = self.hit(x, y);
        self.paint_now();
    }

    /// Returns true when setup is finished (the window should close).
    fn on_up(&mut self, x: f32, y: f32) -> bool {
        let pressed = self.pressed.take();
        let mut finished = false;
        if pressed.is_some() && pressed == self.hit(x, y) {
            match pressed {
                Some(Target::Next) => {
                    if self.page + 1 < PAGES {
                        self.go(self.page + 1);
                    } else {
                        finished = true;
                    }
                }
                Some(Target::Back) if self.page > 0 => self.go(self.page - 1),
                Some(Target::Dot(i)) if i != self.page => self.go(i),
                Some(Target::Skip) => finished = true,
                Some(Target::Look(i)) => self.set_look(i),
                Some(Target::Position(pos)) => {
                    let mut next = self.cfg.clone();
                    next.layout.dock_edge = pos;
                    self.save_config(next);
                }
                Some(Target::Mode(i)) => crate::startup::set_mode(crate::startup::MODES[i].0),
                Some(Target::Toggle(key)) => {
                    let was = self.get_bool(key);
                    if !self.knobs.iter().any(|k| k.0 == key) {
                        self.knobs.push((key, was as u8 as f32));
                    }
                    self.set_bool(key, !was);
                    self.start_anim();
                }
                _ => {}
            }
        }
        self.paint_now();
        finished
    }

    fn on_key(&mut self, vk: u16) -> bool {
        if vk == VK_TAB.0 {
            let reverse = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let mut targets: Vec<_> = self.hits.borrow().iter().map(|(_, t)| *t)
                .filter(|t| !matches!(t, Target::Dot(_))).collect();
            if reverse { targets.reverse(); }
            self.focus = targets.iter().cycle().take(targets.len() + 1)
                .skip_while(|t| Some(**t) != self.focus).nth(1).copied()
                .or_else(|| targets.first().copied());
            self.paint_now();
            return false;
        }
        if matches!(VIRTUAL_KEY(vk), VK_SPACE | VK_RETURN) && let Some(target) = self.focus {
            let area = self.hits.borrow().iter().find(|(_, t)| *t == target).map(|(r, _)| *r);
            if let Some(r) = area {
                self.pressed = Some(target);
                return self.on_up((r.left + r.right) / 2., (r.top + r.bottom) / 2.);
            }
            return false;
        }
        if vk == VK_RETURN.0 || vk == VK_RIGHT.0 {
            if self.page + 1 < PAGES {
                self.go(self.page + 1);
            } else if vk == VK_RETURN.0 {
                return true;
            }
        } else if (vk == VK_LEFT.0 || vk == VK_BACK.0) && self.page > 0 {
            self.go(self.page - 1);
        }
        false
    }

    fn go(&mut self, page: usize) {
        self.forward = page > self.page;
        self.page = page;
        self.enter = if self.cfg.animation.reduce_motion { 1.0 } else { 0.0 };
        self.focus = None;
        self.pressed = None;
        self.hover = None;
        self.start_anim();
    }

    fn start_anim(&self) {
        self.frames.start(self.hwnd, WM_APP_FRAME);
    }

    /// One animation frame: the page slides in, knobs slide.
    fn tick(&mut self) {
        let now = Instant::now();
        let dt = self.anim_last.map_or(1000.0 / 240.0, |t| now.duration_since(t).as_secs_f32() * 1000.0);
        self.anim_last = Some(now);
        let k = if self.cfg.animation.reduce_motion { 1.0 } else { 1.0 - (1.0f32 - 0.22).powf(dt / 15.625) };
        let mut busy = false;
        let mut ease = |v: &mut f32, target: f32, snap: f32| {
            let d = target - *v;
            if d.abs() < snap {
                *v = target;
            } else {
                *v += d * k;
                busy = true;
            }
        };
        ease(&mut self.enter, 1.0, 0.004);
        let targets: Vec<f32> = self.knobs.iter().map(|k| self.get_bool(k.0) as u8 as f32).collect();
        for (kn, t) in self.knobs.iter_mut().zip(targets) {
            ease(&mut kn.1, t, 0.01);
        }
        self.knobs.retain(|k| k.1 != 0.0 && k.1 != 1.0);
        self.paint_now();
        if !busy {
            self.frames.stop();
            self.anim_last = None;
        }
    }

    // ------------------------------------------------------------------ drawing

    fn paint_now(&mut self) {
        if self.ensure_fonts().is_ok() {
            let _ = self.paint();
        }
    }

    fn paint(&self) -> Result<()> {
        let s = self.s;
        let pal = palette(self.dark, self.accent);
        let Some(f) = self.fonts.as_ref() else { return Ok(()) };
        let mut hits = Vec::new();
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96.0, 96.0);
            let base = Matrix3x2::translation(off.x as f32, off.y as f32);
            ctx.SetTransform(&base);
            ctx.Clear(Some(&rgba(0.0, 0.0, 0.0, 0.0)));
            let result = (|| -> Result<()> {
                let p = Painter { ctx: &ctx, s, pal: &pal, f, dwrite: &self.dwrite };
                let (w, h) = (self.w, self.h);
                let foot_h = 80.0 * s;
                let (left, right) = (48.0 * s, w - 48.0 * s);

                // The page, sliding in from the side it's coming from.
                let t = self.enter;
                let ease = 1.0 - (1.0 - t) * (1.0 - t);
                let shift = (1.0 - ease) * 36.0 * s * if self.forward { 1.0 } else { -1.0 };
                let a = ease.clamp(0.0, 1.0);
                ctx.SetTransform(&(Matrix3x2::translation(shift, 0.0) * base));
                let mut add = |r: D2D_RECT_F, t: Target| hits.push((rect(r.left + shift, r.top, r.right + shift, r.bottom), t));

                // Step caption and title.
                let step = if self.page == 0 { "WELCOME".to_string() } else { crate::lang::tf("STEP {} OF {}", &[&(self.page), &(PAGES - 1)]) };
                p.text(&step, &f.step, rect(left, 36.0 * s, right, 54.0 * s), pal.accent, a, false)?;
                let (title, sub) = page_words(self.page);
                p.text(title, &f.title, rect(left, 56.0 * s, right, 100.0 * s), pal.text, a, false)?;
                let sub_h = p.measure(sub, &f.body, right - left);
                p.text(sub, &f.body, rect(left, 104.0 * s, right, 104.0 * s + sub_h + 4.0), pal.text2, a, false)?;
                let top = (104.0 * s + sub_h + 24.0 * s).round();
                let bottom = h - foot_h - 20.0 * s;

                match self.page {
                    0 => {
                        // A picture of the dock on a wallpaper.
                        let hero = rect(left, top, right, bottom.min(top + 300.0 * s));
                        p.scene(hero, self.look().map_or("system", |i| LOOKS[i].0), self.dark, 1.6, a)?;
                    }
                    1 => {
                        // The looks, three to a row.
                        let gap = 12.0 * s;
                        let tile_w = ((right - left) - 2.0 * gap) / 3.0;
                        let tile_h = ((bottom - top - gap) / 2.0).min(tile_w * 0.82);
                        let chosen = self.look();
                        for (i, (id, name)) in LOOKS.iter().enumerate() {
                            // (The second row, not full, in the middle.)
                            let short = (i >= LOOKS.len() / 3 * 3) as u8 as f32 * (3 - LOOKS.len() % 3) as f32 / 2.0;
                            let (col, row) = ((i % 3) as f32 + short, (i / 3) as f32);
                            let r = rect(left + col * (tile_w + gap), top + row * (tile_h + gap), left + col * (tile_w + gap) + tile_w, top + row * (tile_h + gap) + tile_h);
                            let hovered = self.hover == Some(Target::Look(i));
                            let pressed = self.pressed == Some(Target::Look(i));
                            p.fill_rr(r, 6.0 * s, if hovered { pal.ctl_hover } else { pal.card }, a)?;
                            let pic = rect(r.left + 6.0 * s, r.top + 6.0 * s, r.right - 6.0 * s, r.bottom - 36.0 * s);
                            p.scene(pic, id, self.dark, 0.8, a * if pressed { 0.85 } else { 1.0 })?;
                            p.text(crate::lang::t(name), &f.body, rect(r.left + 12.0 * s, r.bottom - 34.0 * s, r.right - 12.0 * s, r.bottom - 4.0 * s), pal.text, a, true)?;
                            if chosen == Some(i) {
                                p.stroke_rr(r, 6.0 * s, pal.accent, a, 2.0 * s)?;
                                let (cx, cy) = (pic.right - 12.0 * s, pic.top + 12.0 * s);
                                p.circle(cx, cy, 9.0 * s, pal.accent, a)?;
                                p.text_c("\u{E73E}", &f.badge, rect(cx - 9.0 * s, cy - 9.0 * s, cx + 9.0 * s, cy + 9.0 * s), on_accent(self.dark), a)?;
                            } else {
                                p.stroke_rr(r, 6.0 * s, pal.card_stroke, a, s.max(1.0).round())?;
                            }
                            add(r, Target::Look(i));
                        }
                    }
                    _ => {
                        let cards: &[Card] = if self.page == 2 {
                            &TASKBAR_CARDS
                        } else if self.page == 3 {
                            &PLACE_CARDS
                        } else if cfg!(feature = "store") {
                            &FINAL_CARDS[..2]
                        } else {
                            &FINAL_CARDS
                        };
                        let mut y = top;
                        if self.page == 3 {
                            let width = (right - left + 8. * s) / 3.;
                            for (i, (pos, name)) in [(crate::config::Edge::Left, crate::lang::t("Left")), (crate::config::Edge::Bottom, crate::lang::t("Bottom")), (crate::config::Edge::Right, crate::lang::t("Right"))].into_iter().enumerate() {
                                let x = left + width * i as f32;
                                let b = rect(x, y, x + width - 8.*s, y + 44.*s);
                                let target = Target::Position(pos);
                                let selected = self.cfg.layout.dock_edge == pos;
                                let fill = if selected { pal.accent } else if self.hover == Some(target) { pal.ctl_hover } else { pal.ctl };
                                p.fill_rr(b, 6.*s, fill, a)?;
                                p.text_c(name, &f.body, b, if selected { on_accent(self.dark) } else { pal.text }, a)?;
                                add(b, target);
                            }
                            y += 64.*s;
                        }
                        for (key, icon, title, desc) in cards {
                            let card = rect(left, y, right, y + 68.0 * s);
                            let hovered = self.hover == Some(Target::Toggle(key));
                            let pressed = self.pressed == Some(Target::Toggle(key));
                            p.fill_rr(card, 4.0 * s, if hovered { pal.ctl_hover } else { pal.card }, a)?;
                            p.stroke_rr(card, 4.0 * s, pal.card_stroke, a, s.max(1.0).round())?;
                            p.text_c(icon, &f.card_icon, rect(card.left + 14.0 * s, card.top, card.left + 44.0 * s, card.bottom), pal.text, a)?;
                            let tr = card.right - 150.0 * s;
                            p.text(crate::lang::t(title), &f.body, rect(card.left + 58.0 * s, card.top + 14.0 * s, tr, card.top + 34.0 * s), pal.text, a, false)?;
                            p.text(crate::lang::t(desc), &f.caption, rect(card.left + 58.0 * s, card.top + 34.0 * s, tr, card.bottom - 6.0 * s), pal.text2, a, false)?;
                            p.toggle(card, self.get_bool(key), self.knob(key), hovered, pressed, a)?;
                            add(card, Target::Toggle(key));
                            y += 72.0 * s;
                        }
                        if self.page + 1 == PAGES && !cfg!(feature = "store") {
                            // How it starts with Windows: three buttons, the chosen one lit.
                            let on = self.startup;
                            let ca = a * if on { 1.0 } else { 0.45 };
                            let card = rect(left, y, right, y + 68.0 * s);
                            p.fill_rr(card, 4.0 * s, pal.card, a)?;
                            p.stroke_rr(card, 4.0 * s, pal.card_stroke, a, s.max(1.0).round())?;
                            p.text_c("\u{E945}", &f.card_icon, rect(card.left + 14.0 * s, card.top, card.left + 44.0 * s, card.bottom), pal.text, ca)?;
                            let modes = &crate::startup::MODES;
                            let chosen = crate::startup::mode();
                            let (bw, gap) = (92.0 * s, 6.0 * s);
                            let bx = card.right - 16.0 * s - 3.0 * bw - 2.0 * gap;
                            let tr = bx - 12.0 * s;
                            let desc = modes.iter().find(|m| m.0 == chosen).map_or("", |m| crate::lang::t(m.3));
                            p.text(crate::lang::t("How it starts"), &f.body, rect(card.left + 58.0 * s, card.top + 14.0 * s, tr, card.top + 34.0 * s), pal.text, ca, false)?;
                            p.text(desc, &f.caption, rect(card.left + 58.0 * s, card.top + 34.0 * s, tr, card.bottom - 4.0 * s), pal.text2, ca, false)?;
                            let cy = (card.top + card.bottom) / 2.0;
                            for (i, m) in modes.iter().enumerate() {
                                let b = rect(bx + i as f32 * (bw + gap), cy - 16.0 * s, bx + i as f32 * (bw + gap) + bw, cy + 16.0 * s);
                                let hovered = on && self.hover == Some(Target::Mode(i));
                                let pressed = on && self.pressed == Some(Target::Mode(i));
                                if m.0 == chosen {
                                    p.fill_rr(b, 4.0 * s, pal.accent, ca * if pressed { 0.8 } else if hovered { 0.9 } else { 1.0 })?;
                                    p.text_c(crate::lang::t(m.2), &f.body, b, on_accent(self.dark), ca)?;
                                } else {
                                    p.fill_rr(b, 4.0 * s, if pressed { pal.ctl_press } else if hovered { pal.ctl_hover } else { pal.ctl }, ca)?;
                                    p.stroke_rr(b, 4.0 * s, pal.ctl_stroke, ca, s.max(1.0).round())?;
                                    p.text_c(crate::lang::t(m.2), &f.body, b, pal.text, ca)?;
                                }
                                if on {
                                    add(b, Target::Mode(i));
                                }
                            }
                        }
                    }
                }
                ctx.SetTransform(&base);

                // The footer: page dots on the left, the buttons on the right.
                let foot = rect(0.0, h - foot_h, w, h + 8.0 * s);
                p.fill_rr(foot, 0.0, pal.layer, 1.0)?;
                p.fill_rr(rect(0.0, foot.top, w, foot.top + s.max(1.0).round()), 0.0, pal.layer_stroke, 1.0)?;
                let cy = foot.top + foot_h / 2.0;
                let mut x = left;
                for i in 0..PAGES {
                    let on = i == self.page;
                    let dw = if on { 18.0 } else { 6.0 } * s;
                    let r = rect(x, cy - 3.0 * s, x + dw, cy + 3.0 * s);
                    let hovered = self.hover == Some(Target::Dot(i));
                    p.fill_rr(r, 3.0 * s, if on { pal.accent } else { pal.strong }, if on || hovered { 1.0 } else { 0.7 })?;
                    hits.push((rect(r.left - 4.0 * s, cy - 10.0 * s, r.right + 4.0 * s, cy + 10.0 * s), Target::Dot(i)));
                    x += dw + 8.0 * s;
                }
                let bh = 32.0 * s;
                let next = rect(right - 130.0 * s, cy - bh / 2.0, right, cy + bh / 2.0);
                let label = match self.page {
                    0 => crate::lang::t("Get started"),
                    p if p + 1 == PAGES => crate::lang::t("Finish"),
                    _ => crate::lang::t("Next"),
                };
                p.accent_button(next, label, self.hover == Some(Target::Next), self.pressed == Some(Target::Next), self.dark)?;
                hits.push((next, Target::Next));
                if self.page == 0 {
                    let skip = rect(next.left - 8.0 * s - 120.0 * s, next.top, next.left - 8.0 * s, next.bottom);
                    p.button(skip, crate::lang::t("Skip for now"), self.hover == Some(Target::Skip), self.pressed == Some(Target::Skip), true)?;
                    hits.push((skip, Target::Skip));
                } else {
                    let back = rect(next.left - 8.0 * s - 110.0 * s, next.top, next.left - 8.0 * s, next.bottom);
                    p.button(back, crate::lang::t("Back"), self.hover == Some(Target::Back), self.pressed == Some(Target::Back), false)?;
                    hits.push((back, Target::Back));
                }
                if let Some((area, _)) = hits.iter().find(|(_, t)| Some(*t) == self.focus) {
                    let r = rect(area.left-3.*s, area.top-3.*s, area.right+3.*s, area.bottom+3.*s);
                    p.stroke_rr(r, 8.*s, pal.accent, 1., 2.*s)?;
                }
                Ok(())
            })();
            drawing.end()?;
            *self.hits.borrow_mut() = hits;
            result
        }
    }
}

/// Text on an accent-coloured button or badge.
pub(crate) fn on_accent(dark: bool) -> D2D1_COLOR_F {
    if dark { rgba(0.0, 0.0, 0.0, 1.0) } else { rgba(1.0, 1.0, 1.0, 1.0) }
}

/// Drawing helpers for one frame.
pub(crate) struct Painter<'a> {
    pub(crate) ctx: &'a ID2D1DeviceContext,
    pub(crate) s: f32,
    pub(crate) pal: &'a Pal,
    pub(crate) f: &'a Fonts,
    pub(crate) dwrite: &'a IDWriteFactory,
}

impl Painter<'_> {
    pub(crate) fn brush(&self, c: D2D1_COLOR_F, a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: c.a * a, ..c }, None) }
    }

    pub(crate) fn fill_rr(&self, r: D2D_RECT_F, rad: f32, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &self.brush(c, a)?) };
        Ok(())
    }

    pub(crate) fn stroke_rr(&self, r: D2D_RECT_F, rad: f32, c: D2D1_COLOR_F, a: f32, width: f32) -> Result<()> {
        let h = width / 2.0;
        let r = rect(r.left + h, r.top + h, r.right - h, r.bottom - h);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &self.brush(c, a)?, width, None) };
        Ok(())
    }

    pub(crate) fn circle(&self, x: f32, y: f32, r: f32, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        unsafe { self.ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: r, radiusY: r }, &self.brush(c, a)?) };
        Ok(())
    }

    pub(crate) fn draw_text(&self, t: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, a: f32, align: DWRITE_TEXT_ALIGNMENT, centre_v: bool) -> Result<()> {
        unsafe {
            fmt.SetTextAlignment(align)?;
            fmt.SetParagraphAlignment(if centre_v { DWRITE_PARAGRAPH_ALIGNMENT_CENTER } else { DWRITE_PARAGRAPH_ALIGNMENT_NEAR })?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            self.ctx.say(&wide(t), fmt, &r, &self.brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }

    pub(crate) fn text(&self, t: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, a: f32, centre_v: bool) -> Result<()> {
        self.draw_text(t, fmt, r, c, a, DWRITE_TEXT_ALIGNMENT_LEADING, centre_v)
    }

    pub(crate) fn text_c(&self, t: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        self.draw_text(t, fmt, r, c, a, DWRITE_TEXT_ALIGNMENT_CENTER, true)
    }

    pub(crate) fn measure(&self, text: &str, f: &IDWriteTextFormat, width: f32) -> f32 {
        unsafe {
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let Ok(layout) = self.dwrite.text_layout(&wide(text), f, width.max(1.0), 10_000.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            m.height
        }
    }

    /// WinUI's accent button.
    pub(crate) fn accent_button(&self, r: D2D_RECT_F, label: &str, hovered: bool, pressed: bool, dark: bool) -> Result<()> {
        let a = if pressed { 0.8 } else if hovered { 0.9 } else { 1.0 };
        self.fill_rr(r, 4.0 * self.s, self.pal.accent, a)?;
        let fg = on_accent(dark);
        self.text_c(label, &self.f.body, r, fg, if pressed { 0.8 } else { 1.0 })
    }

    /// WinUI's standard button (or a subtle one: no fill until pointed at).
    pub(crate) fn button(&self, r: D2D_RECT_F, label: &str, hovered: bool, pressed: bool, subtle: bool) -> Result<()> {
        let p = self.pal;
        let s = self.s;
        if subtle {
            if hovered || pressed {
                self.fill_rr(r, 4.0 * s, if pressed { p.subtle_press } else { p.subtle }, 1.0)?;
            }
        } else {
            self.fill_rr(r, 4.0 * s, if pressed { p.ctl_press } else if hovered { p.ctl_hover } else { p.ctl }, 1.0)?;
            self.stroke_rr(r, 4.0 * s, p.ctl_stroke, 1.0, s.max(1.0).round())?;
        }
        self.text_c(label, &self.f.body, r, p.text, if pressed { 0.8 } else { 1.0 })
    }

    /// WinUI's toggle switch at the right of a card, with "On"/"Off" before it.
    pub(crate) fn toggle(&self, card: D2D_RECT_F, on: bool, t: f32, hovered: bool, pressed: bool, a: f32) -> Result<()> {
        let (p, s) = (self.pal, self.s);
        let cy = (card.top + card.bottom) / 2.0;
        let xr = card.right - 16.0 * s;
        let sw = rect(xr - 40.0 * s, cy - 10.0 * s, xr, cy + 10.0 * s);
        self.draw_text(if on { crate::lang::t("On") } else { crate::lang::t("Off") }, &self.f.body, rect(sw.left - 60.0 * s, card.top, sw.left - 12.0 * s, card.bottom), p.text, a, DWRITE_TEXT_ALIGNMENT_TRAILING, true)?;
        if t > 0.5 {
            self.fill_rr(sw, 10.0 * s, p.accent, a)?;
        } else {
            if hovered {
                self.fill_rr(sw, 10.0 * s, p.subtle, a)?;
            }
            self.stroke_rr(sw, 10.0 * s, p.strong, a, s.max(1.0).round())?;
        }
        let r = if pressed { 7.5 } else if hovered { 7.0 } else { 6.0 } * s;
        self.circle(sw.left + 10.0 * s + t * 20.0 * s, cy, r, if t > 0.5 { p.knob_on } else { p.knob_off }, a)
    }

    /// A little picture of the dock in look `look` on a colourful wallpaper. `size` scales the
    /// dock within it.
    pub(crate) fn scene(&self, r: D2D_RECT_F, look: &str, dark: bool, size: f32, a: f32) -> Result<()> {
        let s = self.s;
        let ctx = self.ctx;
        unsafe {
            // The wallpaper: a soft diagonal sunset, with a glow.
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0.16, 0.36, 0.78, a) },
                D2D1_GRADIENT_STOP { position: 0.55, color: rgba(0.58, 0.36, 0.78, a) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(0.98, 0.60, 0.42, a) },
            ];
            let coll = ID2D1RenderTarget::CreateGradientStopCollection(&ctx, &stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: r.left, y: r.top }, endPoint: D2D_POINT_2F { x: r.right, y: r.bottom } };
            let wall = ctx.CreateLinearGradientBrush(&props, None, &coll)?;
            let rad = 6.0 * s;
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &wall);
            let glow_stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: rgba(1.0, 0.85, 0.55, 0.55 * a) },
                D2D1_GRADIENT_STOP { position: 1.0, color: rgba(1.0, 0.85, 0.55, 0.0) },
            ];
            let gcoll = ID2D1RenderTarget::CreateGradientStopCollection(&ctx, &glow_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let (gw, gh) = (r.right - r.left, r.bottom - r.top);
            let gprops = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: r.left + gw * 0.72, y: r.top + gh * 0.32 },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: gw * 0.45,
                radiusY: gh * 0.6,
            };
            let glow = ctx.CreateRadialGradientBrush(&gprops, None, &gcoll)?;
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &glow);

            // The dock: a glass bar with app icons, and the clock island beside it.
            let icon = (14.0 * size * s).round();
            let gap = (4.0 * size * s).round();
            let pad = (5.0 * size * s).round();
            let colours = [(0.98, 0.78, 0.25), (0.35, 0.40, 0.95), (0.20, 0.20, 0.22), (0.10, 0.55, 0.95), (0.92, 0.42, 0.30), (0.40, 0.80, 0.45)];
            let n = colours.len() as f32;
            let bar_w = n * icon + (n - 1.0) * gap + 2.0 * pad;
            let island_w = (40.0 * size * s).round();
            let bar_h = icon + 2.0 * pad;
            let total = bar_w + gap * 1.5 + island_w;
            let x0 = ((r.left + r.right) / 2.0 - total / 2.0).round();
            let y0 = (r.bottom - bar_h - (8.0 * size * s).max(6.0 * s)).round();
            let bar = rect(x0, y0, x0 + bar_w, y0 + bar_h);
            let island = rect(bar.right + gap * 1.5, y0, bar.right + gap * 1.5 + island_w, y0 + bar_h);
            let (fill, stroke, rim) = match look {
                "liquid" => (rgba(1.0, 1.0, 1.0, 0.10), rgba(1.0, 1.0, 1.0, 0.70), true),
                "dark" => (rgba(0.11, 0.11, 0.12, 0.62), rgba(1.0, 1.0, 1.0, 0.14), false),
                "light" => (rgba(0.95, 0.95, 0.97, 0.72), rgba(0.0, 0.0, 0.0, 0.10), false),
                "black" => (rgba(0.0, 0.0, 0.0, 1.0), rgba(1.0, 1.0, 1.0, 0.10), false),
                _ if dark => (rgba(0.11, 0.11, 0.12, 0.62), rgba(1.0, 1.0, 1.0, 0.14), false),
                _ => (rgba(0.95, 0.95, 0.97, 0.72), rgba(0.0, 0.0, 0.0, 0.10), false),
            };
            let br = (bar_h * 0.32).round();
            for g in [bar, island] {
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: g, radiusX: br, radiusY: br }, &self.brush(fill, a)?);
                if rim {
                    // Liquid glass: light along the top-left edge.
                    let lstops = [
                        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(1.0, 1.0, 1.0, 0.95 * a) },
                        D2D1_GRADIENT_STOP { position: 0.5, color: rgba(1.0, 1.0, 1.0, 0.15 * a) },
                        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(1.0, 1.0, 1.0, 0.70 * a) },
                    ];
                    let lc = ID2D1RenderTarget::CreateGradientStopCollection(&ctx, &lstops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                    let lp = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: g.left, y: g.top }, endPoint: D2D_POINT_2F { x: g.right, y: g.bottom } };
                    let lb = ctx.CreateLinearGradientBrush(&lp, None, &lc)?;
                    let h = 0.75 * s;
                    ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(g.left + h, g.top + h, g.right - h, g.bottom - h), radiusX: br, radiusY: br }, &lb, 1.5 * s, None);
                } else {
                    let h = 0.5 * s.max(1.0).round();
                    ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(g.left + h, g.top + h, g.right - h, g.bottom - h), radiusX: br, radiusY: br }, &self.brush(stroke, a)?, s.max(1.0).round(), None);
                }
            }
            for (i, (cr, cg, cb)) in colours.iter().enumerate() {
                let x = bar.left + pad + i as f32 * (icon + gap);
                let ir = (icon * 0.26).round();
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, bar.top + pad, x + icon, bar.top + pad + icon), radiusX: ir, radiusY: ir }, &self.brush(rgba(*cr, *cg, *cb, 1.0), a)?);
            }
            // The clock: two short lines in the island.
            let light_text = !matches!(look, "light") && (dark || look != "system");
            let tc = if light_text { rgba(1.0, 1.0, 1.0, 0.85) } else { rgba(0.0, 0.0, 0.0, 0.7) };
            let lx = island.left + island_w * 0.22;
            let lw = island_w * 0.56;
            let mid = (island.top + island.bottom) / 2.0;
            let lh = (2.0 * size * s).max(1.5 * s);
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(lx, mid - lh * 2.2, lx + lw, mid - lh * 0.9), radiusX: lh, radiusY: lh }, &self.brush(tc, a)?);
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(lx + lw * 0.15, mid + lh * 0.6, lx + lw * 0.85, mid + lh * 1.9), radiusX: lh, radiusY: lh }, &self.brush(tc, 0.7 * a)?);
        }
        Ok(())
    }
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32)
}

fn finish(hwnd: HWND) {
    mark_done();
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp) {
        return done;
    }
    unsafe {
        match msg {
            WM_SIZE => {
                with(|s| {
                    s.resize();
                    s.paint_now();
                });
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy(lp);
                with(|s| s.on_move(x, y));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with(|s| s.on_leave());
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(lp);
                with(|s| s.on_down(x, y));
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = xy(lp);
                if with(|s| s.on_up(x, y)) == Some(true) {
                    finish(hwnd);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if lp.0 & (1 << 30) != 0 && matches!(VIRTUAL_KEY(wp.0 as u16), VK_RETURN | VK_SPACE) {
                    return LRESULT(0);
                }
                if wp.0 as u16 == VK_ESCAPE.0 {
                    finish(hwnd);
                } else if with(|s| s.on_key(wp.0 as u16)) == Some(true) {
                    finish(hwnd);
                }
                LRESULT(0)
            }
            WM_APP_FRAME => {
                with(|s| {
                    if s.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                        s.tick();
                    }
                });
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
                with(|s| {
                    let (dark, accent) = theme();
                    s.dark = dark;
                    s.accent = accent;
                    apply_window_theme(hwnd, dark);
                    s.paint_now();
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                LRESULT(0)
            }
            WM_CLOSE => {
                // Closed with the X: seen, so it doesn't come back on its own.
                finish(hwnd);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_DESTROY => {
                let old = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.take()));
                drop(old);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// For tests: the setup window's handle, if open.
#[allow(dead_code)]
pub fn window() -> Option<HWND> {
    WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().map(|s| s.hwnd)))
}

impl Drop for Setup {
    fn drop(&mut self) {
        self.frames.stop();
        let _ = &self.gfx;
    }
}

#[test]
#[ignore = "Needs Windows composition"]
fn hidden_setup() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = Engine::new().unwrap();
        let mut w = create(&engine).unwrap();
        w.resize();
        w.ensure_fonts().unwrap();
        for page in 0..PAGES {
            w.page = page;
            w.paint().unwrap();
            assert!(w.hits.borrow().iter().any(|(_, t)| *t == Target::Next));
            w.focus = None;
            assert!(!w.on_key(VK_TAB.0));
            assert!(w.focus.is_some());
            w.paint().unwrap();
            if page == 3 { assert_eq!(w.hits.borrow().iter().filter(|(_,t)| matches!(t, Target::Position(_))).count(), 3); }
        }
        let _ = DestroyWindow(w.hwnd);
    }
}
