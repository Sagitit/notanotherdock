//! Pop-ups grow out of what was clicked and shrink back into it.
//!
//! Those of the bar at the top of the screen hang from it instead: they come in whole, just under
//! it, and glide on, changing shape, when another of the bar's menus follows ([`Stage::glide`]).
//!
//! The glass (blur, tint, outline) starts as the clicked shape, its size and its rounded
//! corners, and stretches to the panel on a curve that settles with a slight give. The contents
//! stay still on the screen (the glass uncovers them, never squashes them) and fade in early
//! on. Closing is the opening played backwards: the contents fade out, and the glass shrinks
//! back into the shape on the mirror of the same curve, solid until it lands.
//!
//! The window is made big enough for both shapes and stays still while the glass moves (moving
//! or resizing a window every frame is what makes motion choppy). Off the panel it lets the
//! mouse through to what's below, and once the panel is open only the panel is left in it.

use crate::gfx::{ms, v2, v3};
use std::cell::Cell;
use std::time::Instant;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetMonitorInfoW, HRGN, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// How long opening takes, at the speed set in Animations (a short fade with Reduce motion).
pub fn open_ms() -> u32 {
    if crate::motion::reduced() { 160 } else { (open_spring().1 * pace()).round().max(1.0) as u32 }
}

pub fn fade_search(c:&Compositor, layer:&ContainerVisual, alpha:f32)->Result<()> {
    let a=c.CreateScalarKeyFrameAnimation()?;
    a.InsertExpressionKeyFrame(0.,&HSTRING::from("this.StartingValue"))?;
    a.InsertKeyFrameWithEasingFunction(1.,alpha,&c.CreateCubicBezierEasingFunction(v2(0.4,0.),v2(0.6,1.))?)?;
    a.SetDuration(ms(search_ms()))?;
    layer.StartAnimation(&HSTRING::from("Opacity"),&a)
}

pub fn search_ms()->u32 {
    if crate::motion::reduced(){150}else{crate::motion::ms(310,crate::motion::Kind::Popup)}
}

pub fn close_ms() -> u32 {
    if crate::motion::reduced() { 130 } else { crate::motion::ms(220, crate::motion::Kind::Popup) }
}

/// How much quicker or slower than normal pop-ups are (Animations → Pop-ups).
fn pace() -> f32 {
    crate::motion::msf(1000.0, crate::motion::Kind::Popup) / 1000.0
}

/// The spring a pop-up opens on: a little give past where it lands, then still. Worked out
/// once (points along it, and how long it takes at normal speed).
fn open_spring() -> &'static (Vec<(f32, f32)>, f32) {
    static S: std::sync::OnceLock<(Vec<(f32, f32)>, f32)> = std::sync::OnceLock::new();
    S.get_or_init(|| spring(0.82, 520.0))
}

/// When the glass is fully there, and when the contents start and finish fading in, opening
/// (ms at normal speed).
const GLASS_IN_MS: f32 = 40.0;
const CONTENT_IN_MS: (f32, f32) = (15.0, 115.0);
/// A real spring's way from 0 to 1: how it speeds up, overshoots (if `damping` < 1) and
/// settles. `period_ms` is how long one swing would take with no damping. Returns points along
/// it (time from 0 to 1, how far) and how long it takes to settle, in ms.
pub fn spring(damping: f32, period_ms: f32) -> (Vec<(f32, f32)>, f32) {
    let w = std::f32::consts::TAU / period_ms.max(1.0);
    let z = damping.clamp(0.05, 1.0);
    let at = |t: f32| -> f32 {
        if z >= 0.999 {
            // Critically damped: no overshoot at all.
            1.0 - (-w * t).exp() * (1.0 + w * t)
        } else {
            let wd = w * (1.0 - z * z).sqrt();
            1.0 - (-z * w * t).exp() * ((wd * t).cos() + z * w / wd * (wd * t).sin())
        }
    };
    // Settled: within a hair of the end from then on (checked a little ahead).
    let mut total = 1.0f32;
    while total < 3000.0 && (0..40).any(|k| (1.0 - at(total + k as f32 * 2.0)).abs() > 0.004) {
        total += 1.0;
    }
    const N: usize = 30;
    let mut frames: Vec<(f32, f32)> = (0..N).map(|i| (i as f32 / N as f32, at(total * i as f32 / N as f32))).collect();
    frames.push((1.0, 1.0));
    (frames, total)
}

/// The timer a pop-up gets when its panel has finished opening: it hands it to [`Stage::settle`].
pub const TIMER_SETTLE: usize = 0x4D50;
/// The timer a pop-up gets when it has just been shown, still see-through: its opening starts then
/// (see [`Stage::start`]).
pub const TIMER_START: usize = 0x4D51;
/// About how long that is at most.
pub const START_AFTER_MS: u32 = 25;
/// A frame of a menu's own coming or going (see [`Stage::step`]); wParam: the clock's run.
pub const WM_STEP: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x51;

/// A menu coming or going, moved frame by frame: how see-through and how big, from and to.
#[derive(Clone, Copy)]
struct Step {
    /// None until its first frame: what it took to get the window up doesn't count.
    since: Option<Instant>,
    lasts: f32,
    alpha: (f32, f32),
    scale: (f32, f32),
}

impl Step {
    /// How see-through and how big `passed` ms in, and whether that's the end of it.
    fn at(&self, passed: f32) -> (f32, f32, bool) {
        let t = (passed / self.lasts.max(1.0)).clamp(0.0, 1.0);
        let between = |r: (f32, f32), k: f32| r.0 + (r.1 - r.0) * k;
        // Coming: solid early, so the growing is seen. Going: solid while it starts to shrink.
        let (shown, moved) = if self.alpha.1 > self.alpha.0 { ((t / 0.4).min(1.0), 1.0 - (1.0 - t).powi(2)) } else { (((t - 0.3) / 0.7).max(0.0), t) };
        (between(self.alpha, shown), between(self.scale, moved), t >= 1.0)
    }

    /// Turned round on its way out: from where it is now, back to solid and its full size.
    fn back(&self, lasts: f32) -> Step {
        let (alpha, scale) = self.now();
        Step { since: None, lasts, alpha: (alpha, 1.0), scale: (scale, 1.0) }
    }

    fn now(&self) -> (f32, f32) {
        let (alpha, scale, _) = self.at(self.since.map_or(0.0, |s| s.elapsed().as_secs_f32() * 1000.0));
        (alpha, scale)
    }
}

/// Has [`TIMER_START`] come as soon as the window has been shown. (Posted: a real timer is 10-45 ms
/// late, which is felt at every click. [`Stage::start`] itself waits for the frame.)
fn soon(hwnd: HWND) {
    unsafe {
        if PostMessageW(hwnd, WM_TIMER, WPARAM(TIMER_START), LPARAM(0)).is_err() {
            SetTimer(hwnd, TIMER_START, START_AFTER_MS, None);
        }
    }
}

/// The layers that move: the panel (its blur, tint and outline stretch with it), its contents
/// (which fade), and the contents' picture (shifted so the contents stay put as the panel moves).
pub struct Glass<'a> {
    pub panel: &'a ContainerVisual,
    pub content: &'a SpriteVisual,
    pub brush: &'a CompositionSurfaceBrush,
    /// The panel's rounded corners (they start as the shape's).
    pub round: &'a crate::gfx::Rounded,
}

const SCALE: &str = "Scale";
const SIDES: [&str; 4] = ["LeftInset", "TopInset", "RightInset", "BottomInset"];
/// How far past its edges a panel is uncovered as it opens (pixels).
const EDGE_ROOM: f32 = 24.0;

/// Where an open, lifted panel's cover sets off from when it closes: just around its pieces, but
/// no further out than it was left (`slack`), so it never steps outwards first.
fn at_edges(lead: f32, slack: f32) -> [f32; 4] {
    let room = EDGE_ROOM.min(slack);
    [0.0, lead, 0.0, 0.0].map(|v| v - room)
}

#[test]
fn closing_sets_off_without_a_step_outwards() {
    assert_eq!(at_edges(0.0, 0.0), [0.0; 4]);
    assert_eq!(at_edges(30.0, 4000.0), [0.0, 30.0, 0.0, 0.0].map(|v| v - EDGE_ROOM));
}

/// How far in from its left, top, right and bottom edge `panel` is covered when only `from` shows.
/// (Less than nothing on the sides where `from` is past the panel.)
fn covered(from: RECT, panel: RECT) -> [f32; 4] {
    [from.left - panel.left, from.top - panel.top, panel.right - from.right, panel.bottom - from.bottom].map(|v| v as f32)
}

/// The window, on screen, that holds both `from` and `room`, with `pad` pixels round them for
/// the curve's give.
pub fn frame_for(from: RECT, room: RECT, pad: i32) -> RECT {
    RECT {
        left: from.left.min(room.left) - pad,
        top: from.top.min(room.top) - pad,
        right: from.right.max(room.right) + pad,
        bottom: from.bottom.max(room.bottom) + pad,
    }
}

/// `r`, cut to the display it's on. A window reaching past the screen's edge makes Windows
/// stop blurring behind the dock's glass while it's shown.
fn on_screen(r: RECT) -> RECT {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut mi) }.as_bool() {
        return r;
    }
    let m = mi.rcMonitor;
    RECT { left: r.left.max(m.left), top: r.top.max(m.top), right: r.right.min(m.right), bottom: r.bottom.min(m.bottom) }
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// A panel on its way in its window (left, top, width, height), on a spring that carries on at
/// the speed it had when it's sent somewhere else halfway.
#[derive(Clone, Copy)]
struct Flight {
    from: [f32; 4],
    speed: [f32; 4],
    to: [f32; 4],
    since: Instant,
    /// How much slower than normal.
    pace: f32,
}

impl Flight {
    const DAMPING: f32 = 0.9;
    const PERIOD_MS: f32 = 330.0;

    fn still(at: [f32; 4]) -> Flight {
        Flight { from: at, speed: [0.0; 4], to: at, since: Instant::now(), pace: 1.0 }
    }

    /// Where it is `t` ms on, and how fast it's going (pixels per ms).
    fn at(&self, t: f32) -> ([f32; 4], [f32; 4]) {
        let w = std::f32::consts::TAU / (Self::PERIOD_MS * self.pace.max(0.01));
        let (zw, wd) = (Self::DAMPING * w, w * (1.0 - Self::DAMPING * Self::DAMPING).sqrt());
        let (fade, sin, cos) = ((-zw * t).exp(), (wd * t).sin(), (wd * t).cos());
        let (mut place, mut speed) = ([0.0; 4], [0.0; 4]);
        for i in 0..4 {
            let a = self.from[i] - self.to[i];
            let b = (self.speed[i] + zw * a) / wd;
            place[i] = self.to[i] + fade * (a * cos + b * sin);
            speed[i] = fade * ((b * wd - zw * a) * cos - (a * wd + zw * b) * sin);
        }
        (place, speed)
    }

    /// How long until nobody can see it move any more (ms).
    fn lasts(&self) -> f32 {
        let mut t = 0.0;
        while t < 2000.0 * self.pace {
            let (p, v) = self.at(t);
            if (0..4).all(|i| (p[i] - self.to[i]).abs() < 0.4 && v[i].abs() < 0.02) {
                break;
            }
            t += 8.0;
        }
        t
    }

    fn now(&self) -> ([f32; 4], [f32; 4]) {
        self.at(self.since.elapsed().as_secs_f32() * 1000.0)
    }
}

fn ltwh(r: RECT) -> [f32; 4] {
    [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32]
}

/// The visual everything in the pop-up's window hangs from.
fn window_of(g: &Glass) -> Option<ContainerVisual> {
    let mut v = g.panel.clone();
    while let Ok(parent) = v.Parent() {
        v = parent;
    }
    Some(v)
}

/// Puts the window's picture `x` pixels to the right.
fn slide_window(g: &Glass, x: f32) {
    if let Some(window) = window_of(g) {
        let _ = window.StopAnimation(&HSTRING::from("Offset"));
        let _ = window.SetOffset(v3(x, 0.0, 0.0));
    }
}

/// How a pop-up comes and goes with liquid glass (see [`Stage::soft_move`]).
#[derive(Clone, Copy, Default, PartialEq)]
pub enum How {
    /// Grows out of what was clicked, as with every other glass.
    #[default]
    Grow,
    /// A menu: comes quickly out of the spot that was clicked, and fades away.
    Menu,
    /// A panel of the dock's pill, the hidden icons or a folder: comes out of what was clicked as a
    /// menu does, and goes back into it.
    Rise,
    /// A widget's panel: from a bit over half its size, a touch past it, and settled.
    Pop,
    /// Fades in, almost in place.
    Quick,
    /// The control center: springs out of the icon that was clicked, a touch past its size, and
    /// shrinks back into it.
    Bloom,
    /// The notification center: slides in from the edge of the screen.
    Center,
}

/// Coming and going, in ms at normal speed.
const POP_MS: (u32, u32) = (320, 80);
const QUICK_MS: (u32, u32) = (300, 200);
const CENTER_MS: (u32, u32) = (380, 230);
const BLOOM_AWAY_MS: u32 = 190;
/// How big the control center is as it leaves its icon, and as it's gone back into it.
const BLOOM_FROM: f32 = 0.72;
const BLOOM_TO: f32 = 0.76;
/// It's solid this soon (ms at normal speed), so that it's seen to grow rather than to fade in.
const BLOOM_SOLID_MS: f32 = 95.0;

/// The spring the control center opens on, and how long it takes to settle (ms).
fn bloom_spring() -> &'static (Vec<(f32, f32)>, f32) {
    static S: std::sync::OnceLock<(Vec<(f32, f32)>, f32)> = std::sync::OnceLock::new();
    S.get_or_init(|| spring(0.76, 300.0))
}
const MENU_AWAY_MS: u32 = 120;
const MENU_IN_MS: u32 = 150;
/// A plain menu, drawn step by step: long enough to be seen.
const STEP_IN_MS: u32 = 220;
const STEP_AWAY_MS: u32 = 180;

/// Where a pop-up's window and panel are, and its grow and shrink.
pub struct Stage {
    pub how: How,
    /// The glass is where it sets off from, not yet moving.
    posed: Cell<bool>,
    /// How long the last [`Stage::soft_move`] takes (ms).
    lasts: Cell<u32>,
    frames: crate::frames::FrameClock,
    step: Cell<Option<Step>>,
    pub dock_search: bool,
    pub rise:bool,
    search_return:CubicBezierEasingFunction,
    /// It hangs from the bar at the top of the screen (see [`Stage::aim`]).
    hang: bool,
    /// Its glass is loose pieces, so it comes in whole wherever it opens from.
    pub loose: bool,
    /// Its window, once placed (for Liquid glass's lens).
    window: Cell<isize>,
    /// Loose, but it opens from the dock: all of it is uncovered from the clicked shape on the
    /// same curve the dock's menus grow on (see [`Stage::uncover`]).
    pub lift: bool,
    /// How far down the panel what's on it starts (pixels): it's uncovered up to there.
    pub lead: Cell<f32>,
    /// How far past the panel's edges it may show when it's open (pixels).
    pub slack: f32,
    /// What covers a panel that lifts. (The panel's own clip: whoever owns the panel sets it.)
    pub cover: InsetClip,
    /// Hanging, it slides in from the side of the screen instead.
    pub side: bool,
    /// Where it's sliding to, once it has set off.
    slid: Cell<Option<(f32, f32)>>,
    /// Where the panel is in the window, or on its way to (only kept up when hanging).
    flight: Cell<Flight>,
    /// The window on screen.
    frame: RECT,
    /// The window counts across from its right edge (see [`crate::gfx::lay_out`]).
    flip: bool,
    /// The panel on screen, open.
    panel: RECT,
    /// The shape it grows from, on screen.
    from: RECT,
    /// How round the shape's corners are (pixels; 0: as round as the panel's).
    from_r: f32,
    /// When it last started opening (None while closing or closed).
    opened: Cell<Option<Instant>>,
    /// The window's region now (window pixels; None: the whole window).
    clipped: Cell<Option<RECT>>,
    /// The window moved since the glass last started moving: where the glass is drawn now
    /// is no longer where it was on the screen.
    jumped: Cell<bool>,
    /// Shown, still see-through, waiting a frame before it starts opening.
    waiting: Cell<bool>,
    open_ease: CubicBezierEasingFunction,
    close_ease: CubicBezierEasingFunction,
    slide_ease: CubicBezierEasingFunction,
}

impl Stage {
    pub fn new(c: &Compositor) -> Result<Stage> {
        Ok(Stage {
            dock_search: false,
            frames: crate::frames::FrameClock::new(),
            step: Cell::new(None),
            rise:false,
            search_return:c.CreateCubicBezierEasingFunction(v2(0.7,0.),v2(0.8,0.1))?,
            hang: false,
            loose: false,
            window: Cell::new(0),
            lift: false,
            lead: Cell::new(0.0),
            slack: 0.0,
            cover: c.CreateInsetClip()?,
            side: false,
            slid: Cell::new(None),
            flight: Cell::new(Flight::still([0.0; 4])),
            frame: RECT::default(),
            flip: false,
            panel: RECT::default(),
            from: RECT::default(),
            from_r: 0.0,
            opened: Cell::new(None),
            clipped: Cell::new(None),
            jumped: Cell::new(false),
            waiting: Cell::new(false),
            // Overshoots by about 2% and settles back: a slight give rather than a hard stop.
            open_ease: c.CreateCubicBezierEasingFunction(v2(0.25, 1.0), v2(0.3, 1.08))?,
            // Speeds up as it sinks back into the shape (the contents gone first).
            close_ease: c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.8, 0.45))?,
            how: How::Grow,
            posed: Cell::new(false),
            lasts: Cell::new(0),
            // Quick to start, gentle to land, no overshoot (it must stay inside the window).
            slide_ease: c.CreateCubicBezierEasingFunction(v2(0.2, 0.9), v2(0.3, 1.0))?,
        })
    }

    /// It's about to open from `from`: hanging, if that's in the bar at the top of the screen.
    pub fn aim(&mut self, from: RECT) {
        if self.opened.get().is_none() {
            self.hang = self.loose || crate::topbar::holds(from);
        }
    }

    pub fn hangs(&self) -> bool {
        self.hang
    }

    /// Puts the window where it holds `from` (the shape clicked, its corners `from_r` pixels
    /// round, or 0 for the panel's own) and `room` (all the space the panel may take while
    /// open), with the panel itself at `panel` (screen pixels; `s` is the display scale).
    /// Returns true if the window moved: anything moving in it is then out of place, so call
    /// [`Stage::rest`].
    pub fn place(&mut self, hwnd: HWND, from: RECT, from_r: f32, panel: RECT, room: RECT, s: f32) -> bool {
        // (Opening: Liquid glass looks at how pale it is where it'll be, before anything is drawn.)
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            crate::lens::popup_over(panel);
        }
        // Room round it for the spring's give past the panel's size (about 3% of how far it
        // travels: more for tall menus).
        // Padding belongs to the reserved room. Changing it when notifications
        // arrive moves the host window and restarts the opening from the clock.
        let room = union(room, panel);
        let big = (room.right - room.left).max(room.bottom - room.top) as f32;
        self.aim(from);
        self.flip = crate::gfx::is_mirrored(hwnd);
        let pad = (24.0 * s).max(if self.hang { 0.0 } else { big * 0.06 }).round() as i32;
        // (Hanging, it doesn't grow out of the shape: the window needn't hold it.)
        let frame = on_screen(frame_for(if self.hang { room } else { from }, room, pad));
        // (Hanging, a window that only got taller has nothing in it out of place.)
        let moved = if self.hang { (frame.left, frame.top) != (self.frame.left, self.frame.top) } else { frame != self.frame };
        if frame != self.frame {
            self.clipped.set(Some(RECT { left: -1, top: -1, right: -1, bottom: -1 }));
        }
        let shifted = frame != self.frame;
        self.frame = frame;
        self.panel = panel;
        self.window.set(hwnd.0 as isize);
        self.from = from;
        self.from_r = from_r;
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, SWP_NOACTIVATE);
        }
        // (The window is left out of the capture: nothing else tells the glass it moved.)
        if shifted {
            crate::liquid::nudge();
        }
        if moved {
            self.jumped.set(true);
        }
        if self.opened.get().is_some() && !self.moving() {
            self.clip(hwnd, Some(self.local(self.panel)));
        } else {
            self.clip(hwnd, None);
        }
        moved
    }

    fn local(&self, r: RECT) -> RECT {
        let (left, right) = if self.flip { (self.frame.right - r.right, self.frame.right - r.left) } else { (r.left - self.frame.left, r.right - self.frame.left) };
        RECT { left, top: r.top - self.frame.top, right, bottom: r.bottom - self.frame.top }
    }

    /// The panel's top-left in the window (pixels).
    pub fn base(&self) -> (f32, f32) {
        let at = self.local(self.panel);
        (at.left as f32, at.top as f32)
    }

    /// How far across (window pixels) takes the panel out at its near side of the screen.
    fn out(&self) -> i32 {
        self.frame.right - self.frame.left - self.local(self.panel).left
    }

    /// The shape it opened from, on screen.
    pub fn from(&self) -> RECT {
        self.from
    }

    /// The panel on screen.
    pub fn panel(&self) -> RECT {
        self.panel
    }

    /// The panel as the window counts it, from its left corner on screen: the same as
    /// [`Stage::panel`], unless the window is mirrored. (For what is mirrored again later.)
    pub fn laid(&self) -> RECT {
        let at = self.local(self.panel);
        RECT { left: self.frame.left + at.left, top: self.frame.top + at.top, right: self.frame.left + at.right, bottom: self.frame.top + at.bottom }
    }

    /// The window on screen.
    pub fn frame(&self) -> RECT {
        self.frame
    }

    /// The panel moved or changed size inside the window, which stays put (screen pixels).
    pub fn set_panel(&mut self, panel: RECT) {
        self.panel = panel;
    }

    /// Open, and done growing.
    pub fn settled(&self) -> bool {
        self.opened.get().is_some() && !self.moving()
    }

    /// Only `r` (screen pixels) is left in the window: it alone takes the mouse.
    pub fn clip_to(&self, hwnd: HWND, r: RECT) {
        self.clip(hwnd, Some(self.local(r)));
    }

    /// A point on screen is on the panel.
    pub fn on_panel(&self, pt: POINT) -> bool {
        inside(self.panel, pt.x, pt.y)
    }

    /// Still growing.
    pub fn moving(&self) -> bool {
        let lasts = if self.soft_how() != How::Grow { self.lasts.get() } else if self.hang { (self.flight.get().lasts() as u32).max(open_ms()) } else { open_ms() };
        self.opened.get().is_some_and(|t| t.elapsed().as_millis() < lasts as u128)
    }

    /// A mouse message's position, in the panel's pixels.
    pub fn xy(&self, lp: LPARAM) -> (f32, f32) {
        let (bx, by) = self.base();
        ((lp.0 & 0xFFFF) as i16 as f32 - bx, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 - by)
    }

    /// The answer to WM_NCHITTEST, off the panel: the mouse goes through to what's below (the
    /// dock, while the glass grows over it).
    pub fn hit_test(&self, lp: LPARAM) -> Option<LRESULT> {
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
        (!inside(self.panel, x, y)).then_some(LRESULT(HTTRANSPARENT as isize))
    }

    /// Hanging, the window is never cut to its panel: when the cut goes, Windows draws a window's
    /// contents shifted by it for a moment, and here it goes with every glide. (The mouse still
    /// gets through to the bar and the dock, see [`Stage::hit_test`].)
    fn clip(&self, hwnd: HWND, r: Option<RECT>) {
        // (Its glass follows only that part of the screen, though, hanging or not.)
        crate::liquid::shows(hwnd, r);
        let r = r.filter(|_| !self.hang);
        if self.clipped.get() == r {
            return;
        }
        self.clipped.set(r);
        unsafe {
            let rgn = match r {
                Some(r) => CreateRectRgn(r.left, r.top, r.right, r.bottom),
                None => HRGN::default(),
            };
            let _ = SetWindowRgn(hwnd, rgn, true);
        }
    }

    /// [`TIMER_START`] came: the pop-up, shown see-through a frame ago, starts opening.
    pub fn start(&self, hwnd: HWND, c: &Compositor, g: &Glass) {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
        }
        if self.waiting.replace(false) {
            // Synchronize with a presented frame after idle, before sampling animation time.
            unsafe { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); }
            self.grow(hwnd, c, g, true);
        }
    }

    /// Opened: only the panel is left in the window (the rest would only block the mouse).
    pub fn dock_field(&self,hwnd:HWND,c:&Compositor,g:&Glass,open:bool){
        unsafe{let _=KillTimer(hwnd,TIMER_START);let _=KillTimer(hwnd,TIMER_SETTLE);}
        self.waiting.set(false);
        self.opened.set(open.then(Instant::now));
        if open{
            self.hold(g);
            self.clip_to(hwnd,self.panel);
        }
        let alpha=if open{1.}else{0.};
        if fade_search(c,g.panel,alpha).is_err(){let _=g.panel.SetOpacity(alpha);}
    }

    pub fn settle(&self, hwnd: HWND) {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        if self.opened.get().is_some() {
            self.clip(hwnd, Some(self.local(self.panel)));
            self.insets([-self.slack; 4]);
        }
    }

    /// Covers the panel this far in from its left, top, right and bottom edge, at once.
    fn insets(&self, to: [f32; 4]) {
        for (side, to) in SIDES.into_iter().zip(to) {
            let _ = self.cover.StopAnimation(&HSTRING::from(side));
            let _ = match side {
                "LeftInset" => self.cover.SetLeftInset(to),
                "TopInset" => self.cover.SetTopInset(to),
                "RightInset" => self.cover.SetRightInset(to),
                _ => self.cover.SetBottomInset(to),
            };
        }
    }

    /// Lifts the panel off the dock's edge: like [`Stage::grow`], but it's loose pieces, with no
    /// glass between them to stretch. So they all stay where they are and are uncovered instead,
    /// from the clicked shape outwards, on the same curves. Closing covers them again.
    fn uncover(&self, hwnd: HWND, c: &Compositor, g: &Glass, open: bool, fresh: bool) {
        let shut = covered(self.local(self.from), self.local(self.panel));
        if fresh {
            self.rest(g);
            self.insets(shut);
            let _ = g.panel.SetOpacity(0.0);
        }
        if open && !fresh {
            // (It may have changed size meanwhile.)
            self.lay(g);
            if self.waiting.get() {
                self.insets(shut);
                return;
            }
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        if !open && self.settled() {
            // (Open, it may be uncovered far past its edges: it sets off from them.)
            self.insets(at_edges(self.lead.get(), self.slack));
        }
        self.opened.set(open.then(Instant::now));
        self.waiting.set(open && fresh);
        if open && fresh {
            soon(hwnd);
            return;
        }
        let lasts = if open { open_ms() } else { close_ms() };
        if open {
            unsafe { SetTimer(hwnd, TIMER_SETTLE, lasts + 20, None) };
        }
        let (frames, total) = open_spring();
        let run = || -> Result<()> {
            let start = HSTRING::from("this.StartingValue");
            let linear = c.CreateLinearEasingFunction()?;
            let to = if open { [0.0, self.lead.get(), 0.0, 0.0] } else { shut };
            for (side, to) in SIDES.into_iter().zip(to) {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertExpressionKeyFrame(0.0, &start)?;
                if open {
                    // (A little past the edge, for what's drawn right on it.)
                    let to = to - EDGE_ROOM;
                    for &(t, x) in frames.iter().skip(1) {
                        a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + ({to:.3} - this.StartingValue) * {x:.5}")), &linear)?;
                    }
                } else {
                    a.InsertKeyFrameWithEasingFunction(1.0, to, &self.close_ease)?;
                }
                a.SetDuration(ms(lasts))?;
                self.cover.StartAnimation(&HSTRING::from(side), &a)?;
            }
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if open {
                a.InsertKeyFrame((GLASS_IN_MS / total).min(1.0), 1.0)?;
            } else {
                a.InsertExpressionKeyFrame(0.25, &start)?;
                a.InsertKeyFrame(1.0, 0.0)?;
            }
            a.SetDuration(ms(lasts))?;
            g.panel.StartAnimation(&HSTRING::from("Opacity"), &a)
        };
        if run().is_err() && open {
            self.rest(g);
        }
    }

    /// Puts the panel straight in place, open, with nothing moving.
    pub fn rest(&self, g: &Glass) {
        self.stop_steps();
        self.posed.set(false);
        slide_window(g, 0.0);
        let _ = g.panel.StopAnimation(&HSTRING::from("Opacity"));
        let _ = g.panel.SetOpacity(1.0);
        let _ = g.panel.StopAnimation(&HSTRING::from(SCALE));
        let _ = g.panel.SetScale(v3(1.0, 1.0, 1.0));
        self.hold(g);
    }

    /// Like [`Stage::rest`], but however see-through the panel is now, it stays (and carries on
    /// if it's fading).
    pub fn hold(&self, g: &Glass) {
        self.insets([-self.slack; 4]);
        self.lay(g);
    }

    /// The panel and its contents in place, covered as they are.
    fn lay(&self, g: &Glass) {
        self.jumped.set(false);
        for p in ["Offset", "Size"] {
            let _ = g.panel.StopAnimation(&HSTRING::from(p));
        }
        let _ = g.content.StopAnimation(&HSTRING::from("Opacity"));
        let _ = g.brush.StopAnimation(&HSTRING::from("Offset"));
        if let Some(p) = g.round.corners() {
            let _ = p.StopAnimation(&HSTRING::from(SCALE));
            let _ = p.InsertScalar(&HSTRING::from(SCALE), 1.0);
        }
        self.flight.set(Flight::still(ltwh(self.local(self.panel))));
        let (bx, by) = self.base();
        let _ = g.panel.SetOffset(v3(bx, by, 0.0));
        let _ = g.panel.SetSize(v2((self.panel.right - self.panel.left) as f32, (self.panel.bottom - self.panel.top) as f32));
        let _ = g.content.SetOpacity(1.0);
        let _ = g.brush.SetOffset(v2(0.0, 0.0));
    }

    /// The open panel changes size: the glass slides from `old` (on screen) to where the panel
    /// is now, over `dur` ms, on the compositor. Its contents' picture rides on its top.
    pub fn slide(&self, c: &Compositor, g: &Glass, old: RECT, dur: u32) {
        if !self.dock_search { self.rest(g); }
        crate::liquid::gliding(dur);
        let (from, to) = (self.local(old), self.local(self.panel));
        if !self.dock_search {
        let _ = g.panel.SetOffset(v3(from.left as f32, from.top as f32, 0.0));
        let _ = g.panel.SetSize(v2((from.right - from.left) as f32, (from.bottom - from.top) as f32));
        }
        let run = || -> Result<()> {
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0., &HSTRING::from("this.StartingValue"))?;
            a.InsertKeyFrameWithEasingFunction(1.0, v3(to.left as f32, to.top as f32, 0.0), &self.slide_ease)?;
            a.SetDuration(ms(dur))?;
            g.panel.StartAnimation(&HSTRING::from("Offset"), &a)?;
            let a = c.CreateVector2KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0., &HSTRING::from("this.StartingValue"))?;
            a.InsertKeyFrameWithEasingFunction(1.0, v2((to.right - to.left) as f32, (to.bottom - to.top) as f32), &self.slide_ease)?;
            a.SetDuration(ms(dur))?;
            g.panel.StartAnimation(&HSTRING::from("Size"), &a)?;
            Ok(())
        };
        if run().is_err() {
            self.rest(g);
        }
    }

    fn stop_steps(&self) {
        if self.step.take().is_some() {
            self.frames.stop();
        }
    }

    /// A menu comes and goes frame by frame, on the dock's own time. An animation handed to
    /// Windows counts from the last picture it drew, and over a window where nothing has moved
    /// for a while that can be long ago: the menu was simply there, open.
    #[allow(clippy::too_many_arguments)]
    fn step_menu(&self, hwnd: HWND, g: &Glass, open: bool, fresh: bool, middle: windows::Foundation::Numerics::Vector3, small: f32, lasts: u32) {
        // (Already open, or opening: only its size may have changed.)
        if open && !fresh && self.opened.get().is_some() {
            self.hold(g);
            return;
        }
        crate::liquid::gliding(lasts);
        let from = match self.step.get() {
            Some(step) if !fresh => step.now(),
            _ if open => (0.0, small),
            _ => (1.0, 1.0),
        };
        if fresh {
            self.rest(g);
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        self.posed.set(false);
        self.waiting.set(false);
        self.opened.set(open.then(Instant::now));
        self.lasts.set(if open { lasts } else { 0 });
        self.clip(hwnd, None);
        if open {
            self.hold(g);
            unsafe { SetTimer(hwnd, TIMER_SETTLE, lasts + 60, None) };
        }
        let _ = g.panel.StopAnimation(&HSTRING::from("Opacity"));
        let _ = g.panel.StopAnimation(&HSTRING::from(SCALE));
        let _ = g.panel.SetCenterPoint(middle);
        let _ = g.panel.SetOpacity(from.0);
        let _ = g.panel.SetScale(v3(from.1, from.1, 1.0));
        // Going, it shrinks back into what it came from.
        let to = if open { (1.0, 1.0) } else { (0.0, small) };
        self.step.set(Some(Step { since: None, lasts: lasts as f32, alpha: (from.0, to.0), scale: (from.1, to.1) }));
        self.frames.start(hwnd, WM_STEP);
    }

    /// [`WM_STEP`] came: the menu is drawn a frame further.
    pub fn step(&self, hwnd: HWND, g: &Glass, run: usize) {
        if !self.frames.arrived(hwnd, WM_STEP, run) {
            return;
        }
        let Some(mut step) = self.step.get() else {
            self.frames.stop();
            return;
        };
        let since = *step.since.get_or_insert_with(Instant::now);
        let (alpha, scale, done) = step.at(since.elapsed().as_secs_f32() * 1000.0);
        let _ = g.panel.SetOpacity(alpha);
        let _ = g.panel.SetScale(v3(scale, scale, 1.0));
        self.step.set((!done).then_some(step));
        if done {
            self.frames.stop();
        }
    }

    fn soft_how(&self) -> How {
        if !crate::motion::soft() || self.dock_search { How::Grow } else { self.how }
    }

    /// Liquid glass's own comings and goings. Only the finished glass is moved, scaled or faded:
    /// its bend is never worked out again on the way. (For the slide, the whole window's picture
    /// moves, so each piece of glass keeps the view of where it lands.)
    fn soft_move(&self, hwnd: HWND, c: &Compositor, g: &Glass, how: How, open: bool) {
        let still = crate::motion::reduced();
        let width = (self.panel.right - self.panel.left) as f32;
        let height = (self.panel.bottom - self.panel.top) as f32;
        // Only a panel at the side of the screen slides in from there.
        let screen = unsafe {
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromRect(&self.panel, MONITOR_DEFAULTTONEAREST), &mut info);
            info.rcMonitor
        };
        let gap = if self.flip { self.panel.left - screen.left } else { screen.right - self.panel.right };
        let how = if how == How::Center && gap > width as i32 / 4 { How::Quick } else { how };
        let out = self.out() as f32;
        let (coming, going) = match how {
            How::Pop => POP_MS,
            How::Quick => QUICK_MS,
            How::Center => CENTER_MS,
            How::Bloom => (bloom_spring().1.round() as u32, BLOOM_AWAY_MS),
            How::Grow | How::Menu | How::Rise => (MENU_IN_MS, MENU_AWAY_MS),
        };
        let time = |v: u32| crate::motion::ms(v, crate::motion::Kind::Popup).max(1);
        // Pop-ups grow from the side of what was clicked.
        let above = self.panel.bottom <= self.from.top;
        // (A menu from the very spot: the point of it nearest what was clicked.)
        let middle = if matches!(how, How::Menu | How::Rise | How::Bloom) {
            let near = |a: i32, b: i32, low: i32, size: f32| ((a + b) as f32 / 2.0 - low as f32).clamp(0.0, size);
            let (from, panel) = (self.local(self.from), self.local(self.panel));
            v3(near(from.left, from.right, panel.left, width), near(from.top, from.bottom, panel.top, height), 0.0)
        } else {
            v3(width / 2.0, if above { height } else { 0.0 }, 0.0)
        };
        let small = match how {
            // (By about 50 px, so a small menu is seen to grow and a tall one doesn't lurch.)
            How::Menu if !still => (1.0 - 50.0 / width.max(height).max(1.0)).clamp(0.6, 0.85),
            How::Rise if !still => 0.85,
            How::Pop if !still => 0.6,
            How::Quick if !still => 0.92,
            How::Bloom if !still => if open { BLOOM_FROM } else { BLOOM_TO },
            _ => 1.0,
        };
        let fresh = self.jumped.replace(false) || !unsafe { IsWindowVisible(hwnd) }.as_bool();
        if how == How::Menu && !still {
            let lasts = time(if open { STEP_IN_MS } else { STEP_AWAY_MS });
            return self.step_menu(hwnd, g, open, fresh, middle, small, lasts);
        }
        crate::liquid::gliding(if how == How::Bloom && open { time(coming) } else if open { 320 } else { 200 });
        self.stop_steps();
        if open {
            if fresh {
                self.rest(g);
                self.clip(hwnd, None);
                self.opened.set(Some(Instant::now()));
                let _ = g.panel.SetCenterPoint(middle);
                let _ = g.panel.SetScale(v3(small, small, 1.0));
                let _ = g.panel.SetOpacity(0.0);
                if how == How::Center && !still {
                    slide_window(g, out);
                }
                self.posed.set(true);
                self.waiting.set(true);
                soon(hwnd);
                return;
            }
            // (Not yet started, or already on its way: only its size may have changed.)
            let posed = self.posed.get();
            if self.waiting.get() || (!posed && self.opened.get().is_some()) {
                self.hold(g);
                return;
            }
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        self.posed.set(false);
        self.waiting.set(false);
        self.opened.set(open.then(Instant::now));
        self.clip(hwnd, None);
        if open {
            self.hold(g);
        }
        let lasts = time(if still { 140 } else if open { coming } else { going });
        self.lasts.set(if open { lasts } else { 0 });
        if open {
            unsafe { SetTimer(hwnd, TIMER_SETTLE, lasts + 20, None) };
        }
        let start = HSTRING::from("this.StartingValue");
        let run = || -> Result<()> {
            let ease = |a: f32, b: f32, x: f32, y: f32| c.CreateCubicBezierEasingFunction(v2(a, b), v2(x, y));
            let out_ease = ease(0.2, 0.7, 0.3, 1.0)?;
            let alpha = c.CreateScalarKeyFrameAnimation()?;
            alpha.InsertExpressionKeyFrame(0.0, &start)?;
            if open {
                // Pop: solid by 100 of its 320 ms.
                alpha.InsertKeyFrame(match how { How::Pop if !still => 0.31, How::Center if !still => 0.02, How::Bloom if !still => BLOOM_SOLID_MS / coming as f32, _ => 1.0 }, 1.0)?;
            } else {
                if how == How::Center && !still {
                    alpha.InsertExpressionKeyFrame(0.98, &start)?;
                }
                // (Seen to set off before it goes.)
                if how == How::Bloom && !still {
                    alpha.InsertExpressionKeyFrame(0.2, &start)?;
                }
                alpha.InsertKeyFrame(1.0, 0.0)?;
            }
            alpha.SetDuration(ms(lasts))?;
            if open && how == How::Pop && !still {
                let grow = c.CreateVector3KeyFrameAnimation()?;
                grow.InsertExpressionKeyFrame(0.0, &start)?;
                grow.InsertKeyFrameWithEasingFunction(0.52, v3(1.019, 1.019, 1.0), &out_ease)?;
                grow.InsertKeyFrameWithEasingFunction(1.0, v3(1.0, 1.0, 1.0), &ease(0.4, 0.0, 0.3, 1.0)?)?;
                grow.SetDuration(ms(lasts))?;
                g.panel.StartAnimation(&HSTRING::from(SCALE), &grow)?;
            }
            if open && how == How::Bloom && !still {
                // (From wherever it is: opened again while it goes, it turns round.)
                let grow = c.CreateVector3KeyFrameAnimation()?;
                let linear = c.CreateLinearEasingFunction()?;
                grow.InsertExpressionKeyFrame(0.0, &start)?;
                for &(t, x) in bloom_spring().0.iter().skip(1) {
                    grow.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + (Vector3(1, 1, 1) - this.StartingValue) * {x:.5}")), &linear)?;
                }
                grow.SetDuration(ms(lasts))?;
                g.panel.StartAnimation(&HSTRING::from(SCALE), &grow)?;
            }
            if open && matches!(how, How::Menu | How::Rise | How::Quick) && !still {
                let grow = c.CreateVector3KeyFrameAnimation()?;
                grow.InsertExpressionKeyFrame(0.0, &start)?;
                grow.InsertKeyFrameWithEasingFunction(1.0, v3(1.0, 1.0, 1.0), &out_ease)?;
                grow.SetDuration(ms(if how == How::Quick { time(175) } else { lasts }))?;
                g.panel.StartAnimation(&HSTRING::from(SCALE), &grow)?;
            }
            if !open && how == How::Bloom && !still {
                let back = c.CreateVector3KeyFrameAnimation()?;
                back.InsertExpressionKeyFrame(0.0, &start)?;
                back.InsertKeyFrameWithEasingFunction(1.0, v3(small, small, 1.0), &ease(0.3, 0.1, 0.8, 0.7)?)?;
                back.SetDuration(ms(lasts))?;
                g.panel.StartAnimation(&HSTRING::from(SCALE), &back)?;
            }
            if !open && how == How::Rise && !still {
                let back = c.CreateVector3KeyFrameAnimation()?;
                back.InsertExpressionKeyFrame(0.0, &start)?;
                back.InsertKeyFrame(1.0, v3(small, small, 1.0))?;
                back.SetDuration(ms(lasts))?;
                g.panel.StartAnimation(&HSTRING::from(SCALE), &back)?;
            }
            if how == How::Center && !still {
                if let Some(window) = window_of(g) {
                    let slide = c.CreateVector3KeyFrameAnimation()?;
                    slide.InsertExpressionKeyFrame(0.0, &start)?;
                    let curve = if open { ease(0.2, 0.8, 0.2, 1.0)? } else { ease(0.4, 0.0, 0.8, 0.4)? };
                    slide.InsertKeyFrameWithEasingFunction(1.0, v3(if open { 0.0 } else { out }, 0.0, 0.0), &curve)?;
                    slide.SetDuration(ms(lasts))?;
                    window.StartAnimation(&HSTRING::from("Offset"), &slide)?;
                }
            }
            g.panel.StartAnimation(&HSTRING::from("Opacity"), &alpha)
        };
        if run().is_err() {
            if open {
                self.rest(g);
            } else {
                let _ = g.panel.SetOpacity(0.0);
            }
        }
    }

    /// Comes in just under the bar, whole: a touch smaller at first, its contents with it. Goes
    /// the same way.
    fn drop(&self, hwnd: HWND, c: &Compositor, g: &Glass, open: bool) {
        const SMALL: f32 = 0.93;
        let still = crate::motion::reduced();
        let small = if still { 1.0 } else { SMALL };
        let fresh = self.jumped.replace(false) || !unsafe { IsWindowVisible(hwnd) }.as_bool();
        if self.side && !still {
            return self.sweep(hwnd, c, g, open, fresh);
        }
        if self.lift && !still {
            return self.uncover(hwnd, c, g, open, fresh);
        }
        // (From the side of what it belongs to.)
        let above = self.panel.bottom <= self.from.top;
        let middle = |r: RECT| v3((r.right - r.left) as f32 / 2.0, if above { (r.bottom - r.top) as f32 } else { 0.0 }, 0.0);
        if fresh {
            self.rest(g);
            let _ = g.panel.SetCenterPoint(middle(self.panel));
            let _ = g.panel.SetScale(v3(small, small, 1.0));
            let _ = g.panel.SetOpacity(0.0);
        }
        if open && !fresh && self.waiting.get() {
            self.hold(g);
            let _ = g.panel.SetCenterPoint(middle(self.panel));
            return;
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        self.opened.set(open.then(Instant::now));
        self.clip(hwnd, None);
        self.waiting.set(open && fresh);
        if open && fresh {
            // (A frame later, like `grow`.)
            soon(hwnd);
            return;
        }
        if open {
            self.hold(g);
            unsafe { SetTimer(hwnd, TIMER_SETTLE, open_ms() + 20, None) };
        }
        let _ = g.panel.SetCenterPoint(middle(self.panel));
        if self.appear(c, g, if open { 1.0 } else { small }, if open { 1.0 } else { 0.0 }).is_err() && open {
            self.rest(g);
        }
    }

    /// Comes in from the side of the screen the panel is near, and goes back out there.
    fn sweep(&self, hwnd: HWND, c: &Compositor, g: &Glass, open: bool, fresh: bool) {
        let (bx, by) = self.base();
        let out = bx + self.out() as f32;
        let size = v2((self.panel.right - self.panel.left) as f32, (self.panel.bottom - self.panel.top) as f32);
        if fresh {
            self.rest(g);
            self.slid.set(None);
            let _ = g.panel.SetOffset(v3(out, by, 0.0));
            // (Not to be seen until it sets off.)
            let _ = g.panel.SetOpacity(0.0);
        }
        if open && (self.waiting.get() || self.slid.get() == Some((bx, by))) {
            // On its way there already: at most it got longer.
            let _ = g.panel.SetSize(size);
            return;
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
            let _ = KillTimer(hwnd, TIMER_SETTLE);
        }
        self.opened.set(open.then(Instant::now));
        self.clip(hwnd, None);
        self.waiting.set(open && fresh);
        if open && fresh {
            soon(hwnd);
            return;
        }
        self.slid.set(open.then_some((bx, by)));
        let run = || -> Result<()> {
            let start = HSTRING::from("this.StartingValue");
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if open {
                g.panel.SetSize(size)?;
                g.panel.SetOpacity(1.0)?;
                // A spring with no give: quick to come, soft to land.
                let (steps, lasts) = spring(1.0, 420.0);
                let linear = c.CreateLinearEasingFunction()?;
                for &(t, x) in steps.iter().skip(1) {
                    a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + (Vector3({bx}, {by}, 0) - this.StartingValue) * {x:.5}")), &linear)?;
                }
                a.SetDuration(ms((lasts * pace()) as u32))?;
                unsafe { SetTimer(hwnd, TIMER_SETTLE, (lasts * pace()) as u32 + 20, None) };
            } else {
                a.InsertKeyFrameWithEasingFunction(1.0, v3(out, by, 0.0), &self.close_ease)?;
                a.SetDuration(ms(close_ms()))?;
            }
            g.panel.StartAnimation(&HSTRING::from("Offset"), &a)
        };
        if run().is_err() && open {
            self.rest(g);
        }
    }

    /// The panel's size and how solid it is, from what they are now to `scale` and `alpha`.
    fn appear(&self, c: &Compositor, g: &Glass, scale: f32, alpha: f32) -> Result<()> {
        let coming = alpha > 0.0;
        let start = HSTRING::from("this.StartingValue");
        let soft = c.CreateCubicBezierEasingFunction(v2(0.2, 0.0), v2(0.4, 1.0))?;
        let a = c.CreateVector3KeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, &start)?;
        a.InsertKeyFrameWithEasingFunction(1.0, v3(scale, scale, 1.0), if coming { &self.open_ease } else { &self.close_ease })?;
        a.SetDuration(ms(if coming { open_ms() * 3 / 4 } else { close_ms() }))?;
        g.panel.StartAnimation(&HSTRING::from(SCALE), &a)?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, &start)?;
        a.InsertKeyFrameWithEasingFunction(1.0, alpha, &soft)?;
        a.SetDuration(ms(if coming { open_ms() * 2 / 5 } else { close_ms() * 4 / 5 }))?;
        g.panel.StartAnimation(&HSTRING::from("Opacity"), &a)
    }

    /// Hanging and showing, the glass glides from wherever it is to where the panel is now, and
    /// changes shape on the way. Sent on halfway, it carries on without a stop. False if it
    /// can't (nothing is showing, or the window went elsewhere): then it has to open anew.
    pub fn glide(&self, hwnd: HWND, c: &Compositor, g: &Glass) -> bool {
        if !self.hang || self.jumped.get() || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return false;
        }
        if self.waiting.get() {
            // Not to be seen yet: it opens in the new place.
            self.drop(hwnd, c, g, true);
            return true;
        }
        let going = self.opened.get().is_none();
        if !going && !self.moving() {
            // After a rest: see `start`.
            unsafe { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); }
        }
        let (from, speed) = self.flight.get().now();
        let to = self.local(self.panel);
        let flight = Flight { from, speed, to: ltwh(to), since: Instant::now(), pace: pace() };
        self.opened.set(Some(flight.since));
        self.clip(hwnd, None);
        let lasts = if crate::motion::reduced() { 0.0 } else { flight.lasts() };
        if lasts <= 0.0 {
            self.hold(g);
        } else {
            self.flight.set(flight);
        }
        unsafe { SetTimer(hwnd, TIMER_SETTLE, (lasts as u32).max(open_ms()) + 20, None) };
        let run = || -> Result<()> {
            if going {
                match self.step.get() {
                    // A menu still on its way out is the one that comes back: left to itself, it
                    // would take the next one's contents (shut down?) out of sight with it.
                    Some(step) => self.step.set(Some(step.back(crate::motion::ms(STEP_IN_MS, crate::motion::Kind::Popup).max(1) as f32))),
                    None => self.appear(c, g, 1.0, 1.0)?,
                }
            }
            if lasts <= 0.0 {
                return Ok(());
            }
            // The compositor's own steps along the way: closer than a frame of most displays.
            let (offset, size) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector2KeyFrameAnimation()?);
            let linear = c.CreateLinearEasingFunction()?;
            let start = HSTRING::from("this.StartingValue");
            offset.InsertExpressionKeyFrame(0.0, &start)?;
            size.InsertExpressionKeyFrame(0.0, &start)?;
            let steps = (lasts / 10.0).ceil().clamp(1.0, 90.0) as usize;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let p = if i == steps { flight.to } else { flight.at(lasts * t).0 };
                offset.InsertKeyFrameWithEasingFunction(t, v3(p[0], p[1], 0.0), &linear)?;
                size.InsertKeyFrameWithEasingFunction(t, v2(p[2].max(1.0), p[3].max(1.0)), &linear)?;
            }
            offset.SetDuration(ms(lasts as u32))?;
            size.SetDuration(ms(lasts as u32))?;
            g.panel.StartAnimation(&HSTRING::from("Offset"), &offset)?;
            g.panel.StartAnimation(&HSTRING::from("Size"), &size)
        };
        if run().is_err() {
            self.rest(g);
        }
        true
    }

    /// Grows the glass out of the clicked shape (`open`), or shrinks it back in. A window not
    /// showing yet (or moved since) starts right at the shape; one showing carries on, or turns
    /// round, from where it is.
    pub fn grow(&self, hwnd: HWND, c: &Compositor, g: &Glass, open: bool) {
        let how = self.soft_how();
        if how != How::Grow {
            return self.soft_move(hwnd, c, g, how, open);
        }
        if self.hang {
            return self.drop(hwnd, c, g, open);
        }
        let to = self.local(self.panel);
        // With Reduce motion it doesn't grow at all: it fades in and out where it is.
        let still = crate::motion::reduced();
        let from = if still { to } else { self.local(self.from) };
        let pos =|r: RECT| v3(r.left as f32, r.top as f32, 0.0);
        let size = |r: RECT| v2((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        // The contents' shift that keeps them where they'll be when open.
        let shift = if self.rise && !still {v2(0.,(to.bottom-to.top) as f32*0.10)}
            else {v2((to.left - from.left) as f32, if self.dock_search {0.} else {(to.top - from.top) as f32})};
        // The corners as round as the shape's (or the panel's own, if that's all that fits).
        let (fw, fh) = ((from.right - from.left) as f32, (from.bottom - from.top) as f32);
        let corner_from = if still { 1.0 } else { g.round.corner_scale(self.from_r, fw, fh) };
        let jumped = self.jumped.replace(false);
        let fresh = jumped || !unsafe { IsWindowVisible(hwnd) }.as_bool();
        if fresh {
            self.rest(g);
            let _ = g.panel.SetOffset(pos(from));
            let _ = g.panel.SetSize(size(from));
            let _ = g.brush.SetOffset(shift);
            if let Some(p) = g.round.corners() {
                let _ = p.InsertScalar(&HSTRING::from(SCALE), corner_from);
            }
            let _ = g.panel.SetOpacity(0.0);
            let _ = g.content.SetOpacity(0.0);
        }
        // Opening from nothing: it waits a frame, see-through, before it starts. When nothing on
        // the screen has moved for a while, Windows stops drawing it, and an animation started then
        // counts from the last time it did: it would be over before it was ever seen (the panel
        // just appearing, open). Showing the window makes Windows draw again.
        if open && !fresh && self.waiting.get() {
            // Still waiting for that frame (its size changed meanwhile): it opens to the new size then.
            return;
        }
        unsafe {
            let _ = KillTimer(hwnd, TIMER_START);
        }
        if open && fresh {
            self.waiting.set(true);
            self.opened.set(Some(Instant::now()));
            self.clip(hwnd, None);
            unsafe {
                let _ = KillTimer(hwnd, TIMER_SETTLE);
            }
            soon(hwnd);
            return;
        }
        self.waiting.set(false);
        self.opened.set(open.then(Instant::now));
        self.clip(hwnd, None);
        unsafe {
            if open {
                SetTimer(hwnd, TIMER_SETTLE, open_ms() + 20, None);
            } else {
                let _ = KillTimer(hwnd, TIMER_SETTLE);
            }
        }
        let (target, ease, dur) = if self.dock_search {
            (if open { to } else { from }, if open{&self.slide_ease}else{&self.search_return},search_ms())
        } else if open { (to, &self.open_ease, open_ms()) } else { (from, &self.close_ease, close_ms()) };
        let start = HSTRING::from("this.StartingValue");
        // Opening (moving): on a real spring, from wherever it is now (opened again while
        // closing, it turns round with no jump). `at(t)`: how far along, `t` from 0 to 1.
        let springy = open && !still && !self.dock_search;
        let (frames, total) = open_spring();
        let run = || -> Result<()> {
            let linear = c.CreateLinearEasingFunction()?;
            // From where it is to `to` (an expression's Vector2/Vector3/number), on the spring.
            let spring_to = |a: &KeyFrameAnimation, to: &str, cap: Option<f32>| -> Result<()> {
                for &(t, x) in frames.iter().skip(1) {
                    let x = cap.map_or(x, |m| x.min(m));
                    a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + ({to} - this.StartingValue) * {x:.5}")), &linear)?;
                }
                Ok(())
            };
            let v3s = |v: windows::Foundation::Numerics::Vector3| format!("Vector3({:.3}, {:.3}, {:.3})", v.X, v.Y, v.Z);
            let v2s = |v: windows::Foundation::Numerics::Vector2| format!("Vector2({:.3}, {:.3})", v.X, v.Y);
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if springy {
                spring_to(&a.cast()?, &v3s(pos(target)), None)?;
            } else {
                a.InsertKeyFrameWithEasingFunction(1.0, pos(target), ease)?;
            }
            a.SetDuration(ms(dur))?;
            g.panel.StartAnimation(&HSTRING::from("Offset"), &a)?;
            let a = c.CreateVector2KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if springy {
                spring_to(&a.cast()?, &v2s(size(target)), None)?;
            } else {
                a.InsertKeyFrameWithEasingFunction(1.0, size(target), ease)?;
            }
            a.SetDuration(ms(dur))?;
            g.panel.StartAnimation(&HSTRING::from("Size"), &a)?;
            // Moves exactly against the panel (same curve, same time), so the contents stay put.
            let a = c.CreateVector2KeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if springy {
                spring_to(&a.cast()?, &v2s(v2(0.0, 0.0)), None)?;
            } else {
                a.InsertKeyFrameWithEasingFunction(1.0, if open { v2(0.0, 0.0) } else { shift }, ease)?;
            }
            a.SetDuration(ms(dur))?;
            g.brush.StartAnimation(&HSTRING::from("Offset"), &a)?;
            // The corners go from the shape's to the panel's (and back) with the size (never
            // rounder than the panel's own, even as it gives a little past its size).
            if let Some(p) = g.round.corners() {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertExpressionKeyFrame(0.0, &start)?;
                if springy {
                    spring_to(&a.cast()?, "1.0", Some(1.0))?;
                } else {
                    a.InsertKeyFrameWithEasingFunction(1.0, if open { 1.0 } else { corner_from }, ease)?;
                }
                a.SetDuration(ms(dur))?;
                p.StartAnimation(&HSTRING::from(SCALE), &a)?;
            }
            // The glass comes in at once as it lifts off the shape; going, it fades as it
            // sinks back (after the contents have gone).
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            // (Not moving, it fades the whole time instead.)
            if self.dock_search {
                if open {a.InsertKeyFrame(0.62,1.)?;}
                else {a.InsertExpressionKeyFrame(0.38,&start)?;a.InsertKeyFrame(1.,0.)?;}
            } else if open {
                a.InsertKeyFrame(if still { 1.0 } else { (GLASS_IN_MS / total).min(1.0) }, 1.0)?;
            } else {
                if !still {
                    a.InsertExpressionKeyFrame(0.25, &start)?;
                }
                a.InsertKeyFrame(1.0, 0.0)?;
            }
            a.SetDuration(ms(dur))?;
            g.panel.StartAnimation(&HSTRING::from("Opacity"), &a)?;
            // The contents come in once there's room for them, and go first when closing.
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, &start)?;
            if self.dock_search {
                if open {a.InsertExpressionKeyFrame(0.18,&start)?;a.InsertKeyFrame(0.83,1.)?;}
                else {a.InsertExpressionKeyFrame(0.17,&start)?;a.InsertKeyFrame(0.82,0.)?;}
            } else if springy {
                a.InsertExpressionKeyFrame((CONTENT_IN_MS.0 / total).min(0.9), &start)?;
                a.InsertKeyFrame((CONTENT_IN_MS.1 / total).min(1.0), 1.0)?;
            } else if open {
                a.InsertExpressionKeyFrame(0.15, &start)?;
                a.InsertKeyFrame(0.65, 1.0)?;
            } else {
                a.InsertKeyFrame(0.55, 0.0)?;
                a.InsertKeyFrame(1.0, 0.0)?;
            }
            a.SetDuration(ms(dur))?;
            g.content.StartAnimation(&HSTRING::from("Opacity"), &a)?;
            Ok(())
        };
        if run().is_err() && open {
            self.rest(g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_that_lifts_starts_with_none_of_it_showing() {
        // Over a dock along the bottom, and beside one at the side.
        let panel = RECT { left: 600, top: 100, right: 900, bottom: 790 };
        for from in [RECT { left: 700, top: 794, right: 760, bottom: 800 }, RECT { left: 520, top: 300, right: 590, bottom: 340 }] {
            let [l, t, r, b] = covered(from, panel);
            let shows = RECT { left: panel.left + l as i32, top: panel.top + t as i32, right: panel.right - r as i32, bottom: panel.bottom - b as i32 };
            assert_eq!(shows, from);
            assert!(shows.top >= panel.bottom || shows.right <= panel.left);
        }
    }

    #[test]
    fn a_spring_speeds_up_settles_and_ends_where_it_should() {
        // Some give: past the end a little, then back, and still at the end.
        let (frames, ms) = spring(0.72, 300.0);
        assert!(frames.len() >= 10);
        assert_eq!(frames.first().copied(), Some((0.0, 0.0)));
        assert_eq!(frames.last().copied(), Some((1.0, 1.0)));
        let most = frames.iter().map(|f| f.1).fold(0.0f32, f32::max);
        assert!(most > 1.02 && most < 1.15, "{most}");
        assert!(ms > 200.0 && ms < 600.0, "{ms}");
        // Time only goes forward.
        assert!(frames.windows(2).all(|w| w[1].0 > w[0].0));
        // Firm enough not to wobble: never past the end.
        let (frames, _) = spring(1.0, 300.0);
        assert!(frames.iter().all(|f| f.1 <= 1.0001));
    }

    #[test]
    fn a_menu_followed_on_its_way_out_ends_up_solid() {
        let ago = |ms: u64| Some(Instant::now() - std::time::Duration::from_millis(ms));
        // Just picked from, halfway out, and all but gone.
        for since in [None, ago(100), ago(170)] {
            let leaving = Step { since, lasts: 180.0, alpha: (1.0, 0.0), scale: (1.0, 0.8) };
            let back = leaving.back(220.0);
            let (alpha, scale, _) = back.at(0.0);
            let was = leaving.now();
            assert!((alpha - was.0).abs() < 0.1 && (scale - was.1).abs() < 0.05, "no jump");
            assert_eq!(back.at(220.0), (1.0, 1.0, true));
        }
    }

    #[test]
    fn a_glide_sent_elsewhere_halfway_carries_on_without_a_jump_or_a_stop() {
        let first = Flight { to: [500.0, 0.0, 300.0, 400.0], pace: 1.0, ..Flight::still([100.0, 0.0, 200.0, 100.0]) };
        assert_eq!(first.at(0.0).0, first.from);
        let (place, speed) = first.at(80.0);
        assert!(place[0] > 150.0 && place[0] < 500.0 && speed[0] > 0.5, "{place:?} {speed:?}");
        let on = Flight { from: place, speed, to: [900.0, 0.0, 250.0, 200.0], ..first };
        let (next, _) = on.at(1.0);
        assert!((next[0] - place[0] - speed[0]).abs() < 0.2);
        // It lands, soon, and hardly past the end.
        let lasts = on.lasts();
        assert!(lasts > 150.0 && lasts < 700.0, "{lasts}");
        assert!((0..100).all(|i| on.at(lasts * i as f32 / 99.0).0[0] < 910.0));
        assert!((on.at(lasts).0[0] - 900.0).abs() < 0.5);
        assert_eq!(Flight::still([1.0; 4]).lasts(), 0.0);
    }

    #[test]
    fn the_window_holds_the_shape_clicked_and_the_panel_with_room_to_spare() {
        let island = RECT { left: 1580, top: 1348, right: 1850, bottom: 1430 };
        let panel = RECT { left: 1500, top: 700, right: 1890, bottom: 1336 };
        let f = frame_for(island, panel, 30);
        assert_eq!(f, RECT { left: 1470, top: 670, right: 1920, bottom: 1460 });
    }
}

#[cfg(test)]
mod step_tests {
    use super::Step;

    #[test]
    fn a_menu_is_part_way_in_between_and_whole_at_the_end() {
        let open = Step { since: None, lasts: 150.0, alpha: (0.0, 1.0), scale: (0.85, 1.0) };
        assert_eq!(open.at(0.0), (0.0, 0.85, false));
        let (alpha, scale, done) = open.at(75.0);
        assert!(alpha == 1.0 && scale > 0.85 && scale < 1.0 && !done);
        assert_eq!(open.at(400.0), (1.0, 1.0, true));
        let shut = Step { since: None, lasts: 100.0, alpha: (1.0, 0.0), scale: (1.0, 0.6) };
        let (alpha, scale, _) = shut.at(20.0);
        assert!(alpha == 1.0 && scale < 1.0);
    }
}
