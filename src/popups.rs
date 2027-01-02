//! The dock's own notification pop-ups (off unless chosen in Settings): a small card for each new
//! notification, in the dock's look. With liquid glass they come in at the top, otherwise above the
//! dock; the newest is nearest the edge. Each card is a window of its own, so the desktop between
//! them stays the desktop's. What's on a card is drawn once; after that it only moves and fades.
//!
//! Windows shows its own pop-ups as well unless "Do not disturb" is on. The dock never changes that.

use crate::a11y::{self, Act, Node, Role, Surface};
use crate::frames::FrameClock;
use crate::gfx::{Engine, Formats as _, Gfx, Rounded, Shard, Shards, Upright as _, v2, v3};
use crate::notes::Note;
use crate::symbols::{self, Symbol};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Layout, in DIPs.
const W: f32 = 344.0;
/// From the edges of the screen, the bar and the dock; and between two cards.
const MARGIN: f32 = 12.0;
const GAP: f32 = 8.0;
/// Room round a card in its window, for the glass's edge and shadow.
const ROOM: f32 = 12.0;
const ICON: f32 = 34.0;
const ICON_X: f32 = 13.0;
const TEXT_X: f32 = 58.0;
const PAD: (f32, f32, f32) = (11.0, 14.0, 12.0);
const TITLE_H: f32 = 18.0;
const LINE_H: f32 = 17.0;
/// The words under the title take this many lines at the most (the app's name comes after them).
const MOST_LINES: usize = 2;
const CLOSE: f32 = 24.0;
const MOST: usize = 3;
/// How long one stays, and how long once the mouse has left it.
const STAYS: f32 = 6.0;
const LINGERS: f32 = 1.5;
/// Pulled this far aside (DIPs) it goes; less than this was a click.
const AWAY: f32 = 90.0;
const CLICK: f32 = 4.0;
/// Older than this (seconds), a notification is no news: it came while the PC slept, say.
const NEWS: i64 = 120;

const WM_APP_LIST: u32 = WM_APP;
const WM_APP_FRAME: u32 = WM_APP + 1;
/// Looks whether there's something new.
const TIMER_ASK: usize = 1;
const ASK_MS: u32 = 400;
/// Where the mouse is, and whose time is up; only while there are cards.
const TIMER_LOOK: usize = 2;
const LOOK_MS: u32 = 50;

fn lasts(base: f32) -> f32 {
    if crate::motion::reduced() { 1.0 } else { crate::motion::msf(base, crate::motion::Kind::Popup).max(1.0) }
}

fn part(since: Instant, ms: f32) -> f32 {
    (since.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0)
}

/// Quick at first, then settling (Windows' own curve for what comes in).
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Where a display has room for cards.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Corner {
    /// The card's outer side: its right edge (the left one where the language runs the other way).
    x: i32,
    /// The top of the first card, or its bottom when they stack upwards.
    y: i32,
    up: bool,
    left: bool,
    s: f32,
}

impl Corner {
    fn of(monitor: RECT, work: RECT, bar: Option<i32>, dock: Option<RECT>, (soft, rtl, s): (bool, bool, f32)) -> Corner {
        let gap = (MARGIN * s).round() as i32;
        let (mut left, mut right, mut bottom) = (work.left, work.right, work.bottom);
        if let Some(d) = dock {
            if d.right - d.left >= d.bottom - d.top {
                bottom = bottom.min(d.top);
            } else if d.left + d.right > monitor.left + monitor.right {
                right = right.min(d.left);
            } else {
                left = left.max(d.right);
            }
        }
        let top = work.top.max(bar.unwrap_or(work.top));
        Corner { x: if rtl { left + gap } else { right - gap }, y: if soft { top + gap } else { bottom - gap }, up: !soft, left: rtl, s }
    }

    /// Where a card is that has `before` pixels of others between it and the edge.
    fn place(&self, before: i32, w: i32, h: i32) -> (i32, i32) {
        (if self.left { self.x } else { self.x - w }, if self.up { self.y - before - h } else { self.y + before })
    }
}

enum Phase {
    Here,
    /// Pulled aside by the mouse, which went down at this x.
    Held { from: i32, far: bool },
    /// Springing back from there.
    Back { from: f32, since: Instant },
    Going { from: f32, since: Instant },
}

struct Pop {
    hwnd: HWND,
    gfx: Gfx,
    root: ContainerVisual,
    panel: ContainerVisual,
    round: Rounded,
    shards: Shards,
    surface: CompositionDrawingSurface,
    note: Note,
    /// The card's size in pixels, and the scale it was drawn for.
    size: (i32, i32),
    s: f32,
    soft: bool,
    came: Instant,
    /// Until when it stays (put off while the mouse is on it).
    until: Instant,
    phase: Phase,
    /// How far it's pulled aside (pixels), outwards.
    dx: f32,
    /// Its place on the screen's height: on its way from one to another.
    y: (f32, f32, Instant),
    hot: bool,
    on_close: bool,
    /// The mouse goes through its window.
    through: Option<bool>,
    at: Option<(i32, i32)>,
}

struct Popups {
    hwnd: HWND,
    engine: Rc<Engine>,
    frames: FrameClock,
    seen: usize,
    written: Option<std::time::SystemTime>,
    /// Every notification there was at the last look. None: not looked yet, all there are are old.
    known: Option<HashSet<(u32, i64)>>,
    corner: Option<Corner>,
    /// The newest first; those on their way out too.
    pops: Vec<Pop>,
}

thread_local! {
    static ALL: RefCell<Option<Popups>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Popups) -> R) -> Option<R> {
    ALL.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Turns the dock's pop-ups on or off, as the settings say.
pub fn configure(engine: &Rc<Engine>, on: bool) {
    if on == ALL.with(|a| a.borrow().is_some()) {
        return;
    }
    if !on {
        crate::notes::tell_popups(None);
        let gone = ALL.with(|a| a.borrow_mut().take());
        if let Some(gone) = gone {
            gone.frames.stop();
            let hwnd = gone.hwnd;
            drop(gone);
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        return;
    }
    match keeper() {
        Ok(hwnd) => {
            ALL.with(|a| *a.borrow_mut() = Some(Popups { hwnd, engine: engine.clone(), frames: FrameClock::new(), seen: 0, written: None, known: None, corner: None, pops: Vec::new() }));
            crate::notes::tell_popups(Some((hwnd, WM_APP_LIST)));
            // (The list may have been read before: that's what there was already.)
            with(Popups::look_at_list);
            unsafe { SetTimer(hwnd, TIMER_ASK, ASK_MS, None) };
        }
        Err(e) => crate::health::log(&format!("no notification pop-ups: {}", e.message())),
    }
}

/// The theme, the glass or the language changed: what's up is put away rather than drawn again.
pub fn theme_changed() {
    with(|p| p.pops.clear());
}

/// The unseen window that gets the timers, the frames and the news.
fn keeper() -> Result<HWND> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        for (class, proc) in [(w!("HarborDockPopups"), keeper_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (w!("HarborDockPopup"), card_proc)] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        }
        CreateWindowExW(WS_EX_TOOLWINDOW, w!("HarborDockPopups"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, instance, None)
    }
}

unsafe extern "system" fn keeper_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APP_LIST => {
            with(Popups::look_at_list);
        }
        WM_APP_FRAME => {
            with(|p| {
                if p.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                    p.step();
                }
            });
        }
        WM_TIMER if wp.0 == TIMER_ASK => {
            with(|p| crate::notes::look_for_new(&mut p.written));
        }
        WM_TIMER if wp.0 == TIMER_LOOK => {
            with(Popups::look_at_mouse);
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = a11y::message(hwnd, &SURFACE, msg, wp, lp) {
        return done;
    }
    match msg {
        WM_LBUTTONDOWN => {
            with(|p| p.press(hwnd));
        }
        WM_MOUSEMOVE => {
            with(|p| p.pull(hwnd));
        }
        WM_LBUTTONUP => {
            if let Some(Some(note)) = with(|p| p.let_go(hwnd, true)) {
                crate::notes::open(&note);
            }
        }
        // Lost hold of the mouse: it springs back.
        WM_CAPTURECHANGED => {
            with(|p| p.let_go(hwnd, false));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Whether pop-ups would be in the way: a game or film fills the screen, something's being
/// presented, or the PC is locked.
fn unwelcome(monitor: RECT) -> bool {
    let state = unsafe { SHQueryUserNotificationState() };
    state.is_ok_and(|s| [QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&s)) || crate::apps::foreground_is_fullscreen(monitor)
}

/// How long one stays: as long as Windows is set to show its own, if that's longer than usual.
fn stays() -> f32 {
    let mut secs = 5u32;
    let asked = unsafe { SystemParametersInfoW(SPI_GETMESSAGEDURATION, 0, Some(&mut secs as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    if asked.is_ok() && secs > 5 { secs as f32 } else { STAYS }
}

/// Those of `list` that have only just come (the newest first, as they are in it), and remembers them all.
fn arrivals(known: &mut Option<HashSet<(u32, i64)>>, list: &[Note], now: i64) -> Vec<Note> {
    let all: HashSet<(u32, i64)> = list.iter().map(|n| (n.id, n.time)).collect();
    let Some(before) = known.replace(all) else { return Vec::new() };
    let fresh = |n: &&Note| !before.contains(&(n.id, n.time)) && (n.time == 0 || now - n.time < NEWS * 10_000_000);
    list.iter().filter(fresh).take(MOST).cloned().collect()
}

impl Popups {
    /// The list of notifications changed.
    fn look_at_list(&mut self) {
        let Some((seen, Some(list))) = crate::notes::newer(self.seen) else { return };
        self.seen = seen;
        // One that was opened, dismissed or taken back elsewhere goes; one that got its icon shows it.
        for p in self.pops.iter_mut().filter(|p| !p.going()) {
            match list.iter().find(|n| (n.id, n.time) == (p.note.id, p.note.time)) {
                Some(n) if n.icon.is_some() && p.note.icon.is_none() => {
                    p.note.icon = n.icon.clone();
                    p.draw();
                }
                Some(_) => {}
                None => p.go(),
            }
        }
        let new = arrivals(&mut self.known, &list, crate::notes::now());
        if !new.is_empty() {
            self.show(new);
        } else if !self.pops.is_empty() {
            self.wake();
        }
    }

    fn show(&mut self, new: Vec<Note>) {
        // (The open notification center has them already.)
        let Some((monitor, work, dock)) = crate::popup_room().filter(|_| !crate::calendar::is_open()) else { return };
        if unwelcome(monitor) {
            return;
        }
        let soft = crate::settings::soft_look();
        let corner = Corner::of(monitor, work, crate::topbar::foot(monitor), dock, (soft, crate::lang::rtl(), crate::dock::flyout_dpi(monitor)));
        self.corner = Some(corner);
        // The oldest first, so the newest ends up nearest the edge.
        for note in new.into_iter().rev() {
            let said = [&note.app, &note.title, &note.body].into_iter().map(String::as_str).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
            match Pop::new(&self.engine, note, soft, corner) {
                Ok(p) => {
                    a11y::announce(p.hwnd, &said);
                    self.pops.insert(0, p);
                }
                Err(e) => crate::health::log(&format!("a notification couldn't pop up: {}", e.message())),
            }
        }
        for p in self.pops.iter_mut().filter(|p| !p.going()).skip(MOST) {
            p.go();
        }
        unsafe { SetTimer(self.hwnd, TIMER_LOOK, LOOK_MS, None) };
        self.wake();
    }

    /// Sends every card to its place, and has frames come until they're there.
    fn wake(&mut self) {
        let Some(corner) = self.corner else { return };
        let mut before = 0;
        for p in self.pops.iter_mut() {
            let goal = corner.place(before, p.size.0, p.size.1).1 as f32;
            if p.at.is_none() {
                p.y = (goal, goal, Instant::now());
            } else if p.y.1 != goal && !p.going() {
                p.y = (p.now_y(), goal, Instant::now());
            }
            if !p.going() {
                before += p.size.1 + (GAP * corner.s).round() as i32;
            }
        }
        self.step();
        self.frames.start(self.hwnd, WM_APP_FRAME);
    }

    /// One frame: everything where it is by now.
    fn step(&mut self) {
        let Some(corner) = self.corner else { return };
        self.pops.retain(|p| !matches!(p.phase, Phase::Going { since, .. } if part(since, lasts(200.0)) >= 1.0));
        let mut moving = false;
        for p in self.pops.iter_mut() {
            moving |= p.put(&corner);
        }
        if !moving {
            self.frames.stop();
        }
        if self.pops.is_empty() {
            let _ = unsafe { KillTimer(self.hwnd, TIMER_LOOK) };
        }
    }

    fn look_at_mouse(&mut self) {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return;
        }
        let now = Instant::now();
        let mut left = false;
        for p in self.pops.iter_mut().filter(|p| !p.going()) {
            let (hot, on_close) = p.under(pt);
            if hot || matches!(p.phase, Phase::Held { .. }) {
                p.until = p.until.max(now + Duration::from_secs_f32(LINGERS));
            } else if now >= p.until {
                p.go();
                left = true;
                continue;
            }
            p.let_through(!hot);
            if (hot, on_close) != (p.hot, p.on_close) {
                (p.hot, p.on_close) = (hot, on_close);
                p.draw();
            }
        }
        if left {
            self.wake();
        }
    }

    fn of(&mut self, hwnd: HWND) -> Option<&mut Pop> {
        self.pops.iter_mut().find(|p| p.hwnd == hwnd && !p.going())
    }

    fn press(&mut self, hwnd: HWND) {
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        if let Some(p) = self.of(hwnd) {
            p.phase = Phase::Held { from: pt.x, far: false };
            unsafe { SetCapture(hwnd) };
        }
    }

    fn pull(&mut self, hwnd: HWND) {
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let Some(corner) = self.corner else { return };
        let Some(p) = self.of(hwnd) else { return };
        let Phase::Held { from, far } = &mut p.phase else { return };
        let dx = ((pt.x - *from) * if corner.left { -1 } else { 1 }) as f32;
        *far |= dx.abs() >= CLICK * p.s;
        // (It only goes outwards, off the screen.)
        p.dx = if *far { dx.max(0.0) } else { 0.0 };
        p.put(&corner);
    }

    /// The mouse button came up (`done`), or was lost. The note to open, if it was clicked.
    fn let_go(&mut self, hwnd: HWND, done: bool) -> Option<Note> {
        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        let p = self.of(hwnd)?;
        let Phase::Held { far, .. } = p.phase else { return None };
        let mut open = None;
        if done && !far && p.under(pt).0 {
            // (× only puts the card away: the notification stays in the list.)
            open = (!p.under(pt).1).then(|| p.note.clone());
            p.go();
        } else if done && p.dx > AWAY * p.s {
            p.go();
        } else {
            p.phase = Phase::Back { from: p.dx, since: Instant::now() };
        }
        let _ = unsafe { ReleaseCapture() };
        self.wake();
        open
    }
}

impl Pop {
    fn new(engine: &Rc<Engine>, note: Note, soft: bool, corner: Corner) -> Result<Pop> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None)?.0);
            // (On its display from the start: its glass is made for that display's scale.)
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("HarborDockPopup"), w!("Notification"), WS_POPUP, if corner.left { corner.x } else { corner.x - 8 }, corner.y - 8, 1, 1, None, None, instance, None,
            )?;
            Pop::build(engine, hwnd, note, soft, corner.s).inspect_err(|_| {
                let _ = DestroyWindow(hwnd);
            })
        }
    }

    fn build(engine: &Rc<Engine>, hwnd: HWND, note: Note, soft: bool, s: f32) -> Result<Pop> {
        unsafe {
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
            let no_round = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
        }
        let gfx = Gfx::new(engine, hwnd)?;
        let c = gfx.compositor.clone();
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        root.SetOpacity(0.0)?;
        gfx.root.Children()?.InsertAtTop(&root)?;
        // The glass: a sheet like the dock's other panels, or a piece of liquid glass.
        let panel = c.CreateContainerVisual()?;
        for brush in [c.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?, c.CreateColorBrush()?.cast()?].into_iter().filter(|_| !soft) {
            let sheet = c.CreateSpriteVisual()?;
            sheet.SetBrush(&brush)?;
            sheet.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            panel.Children()?.InsertAtTop(&sheet)?;
        }
        root.Children()?.InsertAtTop(&panel)?;
        let (round, shards) = (Rounded::new(&panel), Shards::over(&c, &root)?);
        let surface = gfx.new_surface(1.0, 1.0)?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let words = c.CreateSpriteVisual()?;
        words.SetBrush(&brush)?;
        words.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        root.Children()?.InsertAtTop(&words)?;
        let now = Instant::now();
        let mut pop = Pop {
            hwnd, gfx, root, panel, round, shards, surface, note, size: (0, 0), s, soft,
            came: now, until: now + Duration::from_secs_f32(stays()), phase: Phase::Here, dx: 0.0, y: (0.0, 0.0, now), hot: false, on_close: false, through: None, at: None,
        };
        pop.fit()?;
        pop.let_through(true);
        pop.paint()?;
        Ok(pop)
    }

    fn going(&self) -> bool {
        matches!(self.phase, Phase::Going { .. })
    }

    fn go(&mut self) {
        if !self.going() {
            self.phase = Phase::Going { from: self.dx, since: Instant::now() };
            self.let_through(true);
        }
    }

    fn now_y(&self) -> f32 {
        lerp(self.y.0, self.y.1, ease(part(self.y.2, lasts(240.0))))
    }

    fn room(&self) -> i32 {
        (ROOM * self.s).ceil() as i32
    }

    /// Where the card is on screen.
    fn rect(&self) -> RECT {
        let (x, y) = self.at.unwrap_or_default();
        RECT { left: x, top: y, right: x + self.size.0, bottom: y + self.size.1 }
    }

    /// Whether this spot on screen is on the card, and on its ×.
    fn under(&self, pt: POINT) -> (bool, bool) {
        let (r, s) = (self.rect(), self.s);
        let on = self.at.is_some() && pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom;
        let (x, y) = (crate::gfx::local_x(self.hwnd, &r, pt.x) as f32, (pt.y - r.top) as f32);
        let c = self.close_rect();
        (on, on && x >= c.left - 4.0 * s && y <= c.bottom + 4.0 * s)
    }

    /// The × on the card (pixels from the card's corner).
    fn close_rect(&self) -> D2D_RECT_F {
        let (s, w) = (self.s, self.size.0 as f32);
        D2D_RECT_F { left: w - (8.0 + CLOSE) * s, top: 8.0 * s, right: w - 8.0 * s, bottom: (8.0 + CLOSE) * s }
    }

    /// Moves the card to where it is by now. True while it's on its way somewhere.
    fn put(&mut self, corner: &Corner) -> bool {
        let s = self.s;
        let coming = part(self.came, lasts(320.0));
        let (mut alpha, mut moving) = (ease(coming), coming < 1.0 || part(self.y.2, lasts(240.0)) < 1.0);
        let (mut dx, mut dy) = (0.0, 0.0);
        // Liquid glass comes in from the side, the Windows looks' up from the dock.
        if self.soft { dx = 60.0 * s * (1.0 - ease(coming)) } else { dy = 40.0 * s * (1.0 - ease(coming)) }
        match self.phase {
            Phase::Back { from, since } => {
                let t = part(since, lasts(220.0));
                self.dx = lerp(from, 0.0, ease(t));
                if t >= 1.0 { self.phase = Phase::Here } else { moving = true }
            }
            Phase::Going { from, since } => {
                let t = part(since, lasts(200.0));
                self.dx = lerp(from, from + 120.0 * s, ease(t));
                alpha = alpha.min(1.0 - t);
                moving = true;
            }
            _ => {}
        }
        dx += self.dx;
        let (x, _) = corner.place(0, self.size.0, self.size.1);
        let at = (x + (if corner.left { -dx } else { dx }).round() as i32, (self.now_y() + dy).round() as i32);
        let _ = self.root.SetOpacity(alpha);
        if self.at != Some(at) {
            let first = self.at.replace(at).is_none();
            let room = self.room();
            unsafe {
                let how = if first { SWP_SHOWWINDOW } else { SWP_NOZORDER };
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, at.0 - room, at.1 - room, self.size.0 + 2 * room, self.size.1 + 2 * room, SWP_NOACTIVATE | how);
            }
            if self.soft {
                crate::liquid::moved(self.hwnd);
            }
        }
        moving
    }

    fn let_through(&mut self, on: bool) {
        if self.through.replace(on) == Some(on) {
            return;
        }
        unsafe {
            let was = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let (layered, through) = (WS_EX_LAYERED.0 as isize, WS_EX_TRANSPARENT.0 as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { was | layered | through } else { was & !through });
            if was & layered == 0 {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
        }
    }

    fn format(&self, font: PCWSTR, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, size: f32, cut: bool) -> Result<IDWriteTextFormat> {
        let dwrite = self.gfx.dwrite();
        unsafe {
            let f = dwrite.text_format(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * self.s, crate::lang::locale())?;
            f.SetTextAlignment(align)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if cut {
                let sign = dwrite.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
            }
            Ok(f)
        }
    }

    /// The words under the title, line by line: what it says and whose it is, on one line if they
    /// fit there.
    fn lines(&self) -> Result<Vec<String>> {
        let (body, app) = (self.note.body.trim(), if self.note.app != self.note.title { self.note.app.trim() } else { "" });
        let format = self.format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, 12.5, false)?;
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)? };
        let dwrite = self.gfx.dwrite();
        let split = |text: &str| -> Result<Vec<String>> {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = unsafe { dwrite.text_layout(&wide, &format, (W - TEXT_X - PAD.1) * self.s, 10_000.0)? };
            let (mut metrics, mut count) = (vec![DWRITE_LINE_METRICS::default(); 64], 0);
            // (More lines than that: the first ones are all that's shown, and the call fails.)
            if unsafe { layout.GetLineMetrics(Some(&mut metrics), &mut count) }.is_err() {
                return Ok(vec![text.into(); MOST_LINES + 1]);
            }
            let mut at = 0;
            Ok(metrics[..count as usize].iter().map(|m| {
                let line = String::from_utf16_lossy(&wide[at..(at + m.length as usize).min(wide.len())]);
                at += m.length as usize;
                line.trim_end().to_string()
            }).collect())
        };
        words_under(body, app, split)
    }

    /// Sizes the card for its words and makes its glass.
    fn fit(&mut self) -> Result<()> {
        let s = self.s;
        let high = PAD.0 + TITLE_H + self.lines()?.len() as f32 * LINE_H + PAD.2;
        self.size = ((W * s).round() as i32, (high.max(58.0) * s).round() as i32);
        let room = self.room();
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        self.surface.Resize(SizeInt32 { Width: self.size.0 + 2 * room, Height: self.size.1 + 2 * room })?;
        let (dark, cfg) = (crate::settings::popup_dark(), crate::config::Config::load().0);
        if self.soft {
            self.shards.dress(&self.gfx, &cfg, s);
            let at = room as f32;
            let card = Shard::new(D2D_RECT_F { left: at, top: at, right: at + w, bottom: at + h }, 20.0 * s, crate::calendar::card_tint(dark));
            self.shards.show(&self.gfx, &self.root, &[card]);
        } else {
            self.panel.SetOffset(v3(room as f32, room as f32, 0.0))?;
            self.panel.SetSize(v2(w, h))?;
            let edge = if dark { Color { A: 40, R: 255, G: 255, B: 255 } } else { Color { A: 30, R: 0, G: 0, B: 0 } };
            self.round.fit_with_config(&cfg, &self.gfx, &self.panel, 8.0 * s, s.max(1.0).round(), edge)?;
        }
        Ok(())
    }

    fn draw(&self) {
        if let Err(e) = self.paint() {
            crate::health::log(&format!("a notification's pop-up couldn't be drawn: {}", e.message()));
        }
    }

    fn paint(&self) -> Result<()> {
        let (s, room, lines) = (self.s, self.room() as f32, self.lines()?);
        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 + room, off.y as f32 + room));
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        let done = self.paint_card(&ctx, s, &lines);
        drawing.end()?;
        done
    }

    fn paint_card(&self, ctx: &ID2D1DeviceContext, s: f32, lines: &[String]) -> Result<()> {
        let v = if crate::settings::popup_dark() { 1.0 } else { 0.0 };
        let ink = |a: f32| unsafe { ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a }, None) };
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let ui = w!("Segoe UI Variable Text");
        let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, a: f32| -> Result<()> {
            let wide: Vec<u16> = txt.encode_utf16().collect();
            ctx.say(&wide, &self.format(ui, weight, align, size, true)?, &r, &ink(a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            Ok(())
        };
        let (normal, leading) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING);
        let top = ((h - ICON * s) / 2.0).round();
        let icon = D2D_RECT_F { left: ICON_X * s, top, right: (ICON_X + ICON) * s, bottom: top + ICON * s };
        match &self.note.icon {
            Some(pic) => crate::menu::picture(ctx, pic, icon.left, icon.top, ICON * s, 8.0 * s)?,
            None => {
                unsafe { ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: icon, radiusX: 8.0 * s, radiusY: 8.0 * s }, &ink(0.1)?) };
                symbols::draw(ctx, Symbol::Bell, icon, 19.0 * s, &ink(0.55)?.cast()?)?;
            }
        }
        let right = w - PAD.1 * s;
        let row = |y: f32, high: f32, right: f32| D2D_RECT_F { left: TEXT_X * s, top: y * s, right, bottom: (y + high) * s };
        // (In the middle of a card with room to spare.)
        let y = ((h / s - TITLE_H - lines.len() as f32 * LINE_H) / 2.0).max(PAD.0);
        text(&self.note.title, row(y, TITLE_H, right - 44.0 * s), 13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, leading, 0.95)?;
        for (i, line) in lines.iter().enumerate() {
            text(line, row(y + TITLE_H + i as f32 * LINE_H, LINE_H, right), 12.5, normal, leading, 0.8)?;
        }
        if !self.hot {
            return text(crate::lang::t("Now"), row(y, TITLE_H, right), 12.0, normal, DWRITE_TEXT_ALIGNMENT_TRAILING, 0.65);
        }
        let x = self.close_rect();
        let round = if self.soft { CLOSE / 2.0 } else { 4.0 } * s;
        if self.soft || self.on_close {
            unsafe { ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: x, radiusX: round, radiusY: round }, &ink(if self.on_close { 0.2 } else { 0.12 })?) };
        }
        symbols::draw(ctx, Symbol::Close, x, 10.0 * s, &ink(0.85)?.cast()?)
    }
}

impl Drop for Pop {
    fn drop(&mut self) {
        crate::liquid::leave(self.hwnd);
        // (Not while it's being asked something: its window goes once that's done.)
        let _ = unsafe { PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// What goes under a title, `split` being how a text falls into lines: "Room 2 · Calendar" if that
/// fits on one, else a few lines of what it says and then the app.
fn words_under(body: &str, app: &str, split: impl Fn(&str) -> Result<Vec<String>>) -> Result<Vec<String>> {
    if body.is_empty() || app.is_empty() {
        let only = if body.is_empty() { app } else { body };
        return if only.is_empty() { Ok(Vec::new()) } else { cut(only, split) };
    }
    let both = format!("{body} \u{b7} {app}");
    if split(&both)?.len() == 1 {
        return Ok(vec![both]);
    }
    let mut lines = cut(body, split)?;
    lines.push(app.into());
    Ok(lines)
}

/// At the most [`MOST_LINES`] lines; the last one then holds all the rest, which is drawn cut off.
fn cut(text: &str, split: impl Fn(&str) -> Result<Vec<String>>) -> Result<Vec<String>> {
    let mut lines = split(text)?;
    if lines.len() > MOST_LINES {
        let rest = lines.split_off(MOST_LINES - 1).join(" ");
        lines.push(rest);
    }
    Ok(lines)
}

static SURFACE: Surface = Surface {
    kind: a11y::Kind::Panel,
    name: |_| crate::lang::t("Notification").into(),
    nodes,
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: a11y::visible,
    back: a11y::stays,
};

fn nodes(hwnd: HWND) -> Option<Vec<Node>> {
    with(|p| {
        let Some(p) = p.of(hwnd) else { return Vec::new() };
        let (r, x) = (p.rect(), p.close_rect());
        let (a, b) = (crate::gfx::screen_x(hwnd, &r, x.left as i32), crate::gfx::screen_x(hwnd, &r, x.right as i32));
        let close = RECT { left: a.min(b), right: a.max(b), top: r.top + x.top as i32, bottom: r.top + x.bottom as i32 };
        let said: Vec<&str> = [&p.note.app, &p.note.title, &p.note.body].into_iter().map(String::as_str).filter(|t| !t.is_empty()).collect();
        vec![
            Node::new(a11y::id(1, p.note.id), Role::Button, said.join(". "), r).round(8.0 * p.s),
            Node::new(a11y::id(2, p.note.id), Role::Button, a11y::words::dismiss(&p.note.title), close).round(4.0 * p.s),
        ]
    })
}

fn act(hwnd: HWND, key: u64, act: Act) {
    if !matches!(act, Act::Press) {
        return;
    }
    let open = with(|all| {
        let p = all.of(hwnd)?;
        let note = (key == a11y::id(1, p.note.id)).then(|| p.note.clone());
        p.go();
        all.wake();
        note
    });
    if let Some(Some(note)) = open {
        crate::notes::open(&note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32, time: i64) -> Note {
        Note { id, time, ..Default::default() }
    }

    #[test]
    fn only_what_has_just_come_pops_up() {
        let (mut known, now) = (None, 10_000 * 10_000_000);
        let ids = |v: Vec<Note>| v.into_iter().map(|n| n.id).collect::<Vec<_>>();
        // What's there at the first look is old, and so is an empty list.
        assert!(ids(arrivals(&mut known, &[note(1, now)], now)).is_empty());
        assert_eq!(ids(arrivals(&mut known, &[note(2, now), note(1, now)], now)), [2]);
        assert!(ids(arrivals(&mut known, &[note(2, now), note(1, now)], now)).is_empty());
        // The same one sent again, later, is new; one from before the PC slept isn't.
        assert_eq!(ids(arrivals(&mut known, &[note(2, now + 5), note(3, now - 600 * 10_000_000)], now)), [2]);
        // A whole lot at once: the newest few.
        let many: Vec<Note> = (10..30).rev().map(|i| note(i, now)).collect();
        assert_eq!(ids(arrivals(&mut known, &many, now)), [29, 28, 27]);
    }

    #[test]
    fn cards_keep_clear_of_the_bar_and_the_dock() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let at = |bar, dock, soft, rtl| Corner::of(screen, screen, bar, dock, (soft, rtl, 1.0));
        let below = RECT { left: 800, top: 1370, right: 1700, bottom: 1432 };
        let beside = RECT { left: 2490, top: 300, right: 2552, bottom: 1100 };
        // Liquid glass: under the bar. Two cards, the second below the first.
        let c = at(Some(30), Some(below), true, false);
        assert_eq!((c.place(0, 344, 58), c.place(66, 344, 58)), ((2204, 42), (2204, 108)));
        // The Windows looks: over the dock, going up.
        let c = at(None, Some(below), false, false);
        assert_eq!((c.place(0, 344, 58), c.place(66, 344, 58)), ((2204, 1300), (2204, 1234)));
        // A dock on that side pushes them in; a hidden one doesn't.
        assert_eq!(at(None, Some(beside), false, false).place(0, 344, 58), (2134, 1370));
        assert_eq!(at(None, None, false, false).place(0, 344, 58), (2204, 1370));
        // Arabic: on the left.
        assert_eq!(at(Some(30), Some(below), true, true).place(0, 344, 58), (12, 42));
    }

    #[test]
    fn the_app_stands_beside_short_words_and_under_long_ones() {
        // (Lines of ten letters.)
        let split = |t: &str| Ok(t.as_bytes().chunks(10).map(|c| String::from_utf8_lossy(c).into_owned()).collect());
        let under = |body, app| words_under(body, app, split).unwrap();
        assert_eq!(under("a", "Mail"), ["a \u{b7} Mail"]);
        assert_eq!(under("", "Mail"), ["Mail"]);
        assert!(under("", "").is_empty());
        assert_eq!(under("0123456789", "Mail"), ["0123456789", "Mail"]);
        assert_eq!(under("0123456789abcdefghijklmnopqrstuv", "Mail"), ["0123456789", "abcdefghij klmnopqrst uv", "Mail"]);
    }
}
