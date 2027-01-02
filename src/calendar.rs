//! The dock's own calendar: a glass panel that rises out of the dock above the clock, with your
//! notifications on top, then the month with today marked, and buttons for Windows'
//! notification centre and date & time settings.
//!
//! Windows' own calendar lives inside its notification centre, which slides in from the right
//! and can't be animated from outside smoothly, so the dock draws this one itself.

use crate::gfx::{Upright as _, Formats as _};
use crate::gfx::{Engine, Gfx, v2, v3};
use crate::notes::Note;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// How it's drawn and laid out while the dock is liquid glass.
mod flight;
mod a11y;
mod soft;
/// Its widgets there, their gallery, and the events they show.
mod events;
pub mod links;
mod sheet;
mod shelf;
pub(crate) mod cities;
pub(crate) mod desktop;
pub(crate) use shelf::START;
use soft::{answer, screen_point, widget_menu};

// Layout, in DIPs.
const W: f32 = 312.0;
/// The calendar part; the notifications above it add their own height.
const H: f32 = 426.0;
const SIDE: f32 = 16.0;
const CELL: f32 = 40.0;
const TITLE_Y: f32 = 12.0;
const MONTH_Y: f32 = 52.0;
const DAYS_Y: f32 = 96.0;
const GRID_Y: f32 = 124.0;
const FOOT_Y: f32 = 380.0;
const RADIUS: f32 = 8.0;
// The notifications part.
const NOTE_HEAD: f32 = 44.0;
const CARD_H: f32 = 68.0;
const CARD_GAP: f32 = 8.0;
/// From a card's edge to its words.
const CARD_PAD: f32 = 12.0;
const MAX_CARDS: usize = 3;
const MORE_H: f32 = 30.0;
const EMPTY_H: f32 = 34.0;
const NOTE_PAD: f32 = 12.0;
/// Posted to the panel when the notifications have been read.
const WM_APP_NOTES: u32 = WM_APP + 41;

/// Posted when the widgets were changed: the list is saved.
const WM_APP_KEEP: u32 = WM_APP + 43;

const TIMER_HIDE: usize = 1;
/// While it's open its widgets are brought up to date this often (and when something new comes in).
const TIMER_FACTS: usize = 2;
/// Looks where the mouse is, in case Windows let the mouse hook go (it does when the app was once
/// too busy to answer).
const TIMER_MOUSE: usize = 5;
/// The next picture of the sky on a weather card, while the panel is open (see `cards::motion`).
const TIMER_SKY: usize = 6;
const SKY_MS: u32 = 90;
const FACTS_EVERY_MS: u32 = 15_000;
/// Posted once per frame of the display while cards move (see [`crate::frames`]).
const WM_APP_FRAME: u32 = WM_APP + 42;
/// A dismissed card slides off and fades for out_ms() (with "Clear all" each card starts
/// stagger_ms() after the one above it), then the rest close up over close_ms().
fn out_ms() -> f32 {
    crate::motion::msf(220.0, crate::motion::Kind::Popup)
}
fn stagger_ms() -> f32 {
    crate::motion::msf(50.0, crate::motion::Kind::Popup)
}
fn close_ms() -> f32 {
    crate::motion::msf(240.0, crate::motion::Kind::Popup)
}

/// Notification cards on their way out.
struct Fx {
    start: std::time::Instant,
    /// The notes leaving (still in `notes` until it ends).
    ids: Vec<u32>,
    /// Height of the notifications part before and after.
    from_nh: f32,
    to_nh: f32,
    /// How far (px) and how faded a swiped card already was when it was let go.
    from_dx: f32,
}

/// A card held with the mouse: it follows the pointer sideways.
struct Drag {
    id: u32,
    /// Where the button went down, and how far the card has moved (px).
    x0: f32,
    dx: f32,
    /// Moved far enough to be a swipe rather than a click.
    moved: bool,
    /// Recent pointer positions, for the speed it's let go at.
    trail: Vec<(std::time::Instant, f32)>,
}

/// A card let go before it was far enough: it springs back.
struct Back {
    id: u32,
    from_dx: f32,
    start: std::time::Instant,
}

fn back_ms() -> f32 {
    crate::motion::msf(220.0, crate::motion::Kind::Popup)
}

/// What an app's notes are grouped by.
fn app_key(note: &Note) -> &str {
    if note.aumid.is_empty() { &note.app } else { &note.aumid }
}

/// Each app's notes together: the app with the newest first, newest first within it.
fn by_app(notes: Vec<Note>) -> Vec<Note> {
    let mut order = std::collections::HashMap::new();
    for note in &notes {
        let next = order.len();
        order.entry(app_key(note).to_string()).or_insert(next);
    }
    let mut notes = notes;
    // (A stable sort keeps each app's own order.)
    notes.sort_by_key(|n| order[app_key(n)]);
    notes
}

/// Where cards (each its app, and how tall) start when stacked under the heading, `same` apart
/// when from one app and `other` apart otherwise (DIPs).
fn stack<'a>(cards: impl Iterator<Item = (&'a str, f32)>, same: f32, other: f32) -> Vec<f32> {
    let mut top = NOTE_HEAD;
    let mut last = None;
    cards
        .map(|(app, high)| {
            if let Some((last, tall)) = last.replace((app, high)) {
                top += tall + if last == app { same } else { other };
            }
            top
        })
        .collect()
}

#[cfg(test)]
mod stacking_tests {
    use super::*;

    fn note(id: u32, app: &str) -> Note {
        Note { id, app: app.into(), ..Default::default() }
    }

    #[test]
    fn each_apps_notes_come_together_newest_app_first() {
        let list = vec![note(1, "mail"), note(2, "chat"), note(3, "mail"), note(4, "game"), note(5, "chat")];
        assert_eq!(by_app(list).iter().map(|n| n.id).collect::<Vec<_>>(), [1, 3, 2, 5, 4]);
    }

    #[test]
    fn one_apps_cards_sit_closer_than_two_apps_cards() {
        assert_eq!(stack([("a", 70.0), ("a", 50.0), ("b", 70.0)].into_iter(), 6.0, 12.0), [NOTE_HEAD, NOTE_HEAD + 76.0, NOTE_HEAD + 138.0]);
        assert!(stack(std::iter::empty(), 6.0, 12.0).is_empty());
    }
}

/// A card fades as it's swiped further: its opacity at `dx` px.
fn swipe_fade(dx: f32, card_w: f32) -> f32 {
    (1.0 - dx.abs() / card_w * 0.8).clamp(0.0, 1.0)
}


fn ease_out(p: f32) -> f32 {
    1.0 - (1.0 - p.clamp(0.0, 1.0)).powi(3)
}

fn ease_in_out(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (-2.0 * p + 2.0).powi(3) / 2.0 }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Prev,
    Next,
    Notifications,
    Settings,
    Day(usize),
    ClearAll,
    Note(usize),
    Dismiss(usize),
    /// "N more" (opens Windows' notification centre), or the note that reading is turned off.
    More,
    /// The soft look's buttons at the bottom: change the widgets, and close the panel.
    Edit,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
struct Date {
    y: i32,
    m: u32,
    d: u32,
}

struct Calendar {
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
    /// The clock, as its highlight on screen: the panel grows out of it.
    from: RECT,
    /// How round the shape it grows from is (pixels).
    from_r: f32,
    /// The panel's full height in pixels (the glass can be shorter while cards leave).
    win_h: f32,
    /// It hangs below its button (from the top bar) instead of standing on the dock.
    down: bool,
    /// How often (ms) the sky on its weather card is drawn now.
    sky_every: u32,
    /// How far above the window's lower edge the gallery ends (DIPs).
    under: f32,
    /// A card being swiped with the mouse, or springing back.
    drag: Option<Drag>,
    back: Option<Back>,
    frames: crate::frames::FrameClock,
    dwrite: IDWriteFactory,
    /// Text styles already made: (font, weight, alignment, size, scale, cut off with "…").
    formats: RefCell<std::collections::HashMap<(usize, i32, i32, u32, u32, bool), IDWriteTextFormat>>,
    /// The month on show.
    year: i32,
    month: u32,
    selected: Option<Date>,
    hover: Option<Hit>,
    /// The soft look that goes with liquid glass.
    soft: bool,
    /// Its glass: a piece for every card and button.
    shards: RefCell<crate::gfx::Shards>,
    /// The widgets are glass, not colours of their own.
    glass_widgets: bool,
    /// Those the last drawing asked for.
    pieces: RefCell<Vec<crate::gfx::Shard>>,
    /// How many lines of text each notification takes there (by its id and words).
    lines: RefCell<std::collections::HashMap<(u32, String), usize>>,
    /// Cards swiped out of their places, each in a window of its own.
    flights: RefCell<Vec<flight::Flight>>,
    /// Its widgets.
    shelf: shelf::Shelf,
    /// A widget's menu is open: the panel stays behind it.
    menu_up: bool,
    /// The mouse goes through the window to what's below, off the pieces of glass.
    through: Cell<bool>,
    tracking: bool,
    /// The clock on screen: clicks there toggle the panel.
    zone: RECT,
    s: f32,
    /// Shown, and not on its way out.
    open: bool,
    /// Your notifications, newest first (kept from last time while a fresh read runs), and
    /// whether Windows lets the dock read them.
    notes: Vec<crate::notes::Note>,
    /// Which version of the list that is.
    notes_seen: usize,
    notes_allowed: bool,
    /// Height of the notifications part (DIPs), and where the dock's top is.
    nh: f32,
    dock_top: i32,
    fx: Option<Fx>,
}

thread_local! {
    static WIN: RefCell<Option<Calendar>> = const { RefCell::new(None) };
    static HOOK: Cell<isize> = const { Cell::new(0) };
}

pub(crate) fn theme_changed() {
    with(|view| {
        view.round.retint();
        if unsafe { IsWindowVisible(view.hwnd) }.as_bool() {
            view.layout(view.dock_top);
            view.refresh();
            view.draw();
        }
    });
}

pub use soft::card_tint;

/// Something a widget shows changed.
pub fn refresh() {
    with(|c| if c.open { c.refresh() });
}

/// The dock was just put in front again (it is when its settings change): not of the gallery.
pub fn keep_front() {
    with(|c| if c.open && c.soft && c.shelf.editing && !c.menu_up { c.raise() });
}

fn with<R>(f: impl FnOnce(&mut Calendar) -> R) -> Option<R> {
    WIN.with(|w| {
        let mut b = w.try_borrow_mut().ok()?;
        b.as_mut().map(f)
    })
}

pub fn is_open() -> bool {
    WIN.with(|w| w.try_borrow().ok().is_some_and(|w| w.as_ref().is_some_and(|c| c.open)))
}

/// Where the open panel is on screen (None while closed).
pub fn open_at() -> Option<RECT> {
    WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().filter(|c| c.open).map(|c| c.stage.panel())))
}

/// The clock was clicked. The panel grows out of `from`, its highlight on screen (corners
/// `from_r` pixels round).
pub fn toggle(engine: &Rc<Engine>, zone: RECT, dock_top: i32, from: RECT, from_r: f32) {
    if is_open() {
        close();
    } else {
        open(engine, zone, dock_top, from, from_r);
    }
}

fn today() -> Date {
    let t = unsafe { GetLocalTime() };
    Date { y: t.wYear as i32, m: t.wMonth as u32, d: t.wDay as u32 }
}

/// Days since 1970-01-01.
fn days(d: Date) -> i64 {
    let (y, m) = if d.m <= 2 { (d.y as i64 - 1, d.m as i64 + 9) } else { (d.y as i64, d.m as i64 - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d.d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn from_days(z: i64) -> Date {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Date { y: (yoe + era * 400 + (m <= 2) as i64) as i32, m, d }
}

/// 0 = Monday … 6 = Sunday.
fn weekday(d: Date) -> usize {
    (days(d) + 3).rem_euclid(7) as usize
}

/// The first day of the week where you live (0 = Monday).
fn first_weekday() -> usize {
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), 0x100C, Some(&mut buf)) };
    if n > 1 { (buf[0].wrapping_sub(b'0' as u16) as usize).min(6) } else { 0 }
}

/// The shortest names of the days, Monday first ("Mo", "Tu", …).
fn day_names() -> Vec<String> {
    (0..7)
        .map(|i| {
            let mut buf = [0u16; 32];
            let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), 0x60 + i, Some(&mut buf)) };
            String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
        })
        .collect()
}

/// Formats a date with a pattern such as "MMMM yyyy", in your language.
fn format(d: Date, pattern: &str) -> String {
    let st = windows::Win32::Foundation::SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDay: d.d as u16, ..Default::default() };
    let pat: Vec<u16> = pattern.encode_utf16().chain(Some(0)).collect();
    let mut buf = [0u16; 128];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&st), PCWSTR(pat.as_ptr()), Some(&mut buf), PCWSTR::null()) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// The 42 days the month's grid shows, starting on the week's first day.
fn grid(year: i32, month: u32) -> Vec<Date> {
    let first = Date { y: year, m: month, d: 1 };
    let lead = (weekday(first) + 7 - first_weekday()) % 7;
    let start = days(first) - lead as i64;
    (0..42).map(|i| from_days(start + i)).collect()
}

pub fn close() {
    let hwnd = with(|c| {
        if !c.open {
            return None;
        }
        c.open = false;
        crate::widgets::set_card_seen(c.hwnd.0 as isize, None, false);
        c.ground();
        c.finish_fx();
        c.back = None;
        c.drag = None;
        c.frames.stop();
        if c.soft {
            let cfg = crate::config::Config::load().0;
            c.shelf_do(|b, at| b.close(at, &cfg));
            c.wake();
        }
        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), false);
        Some(c.hwnd)
    })
    .flatten();
    if let Some(h) = hwnd {
        unsafe {
            let _ = KillTimer(h, TIMER_FACTS);
            let _ = KillTimer(h, TIMER_MOUSE);
            let _ = KillTimer(h, TIMER_SKY);
            SetTimer(h, TIMER_HIDE, crate::morph::close_ms() + 10, None);
        }
    }
    hook(false);
    // The dock's clock stops being lit.
    crate::tray::changed();
}

/// Makes the panel ahead of its first opening, unseen: its window, its fonts, and the notifications
/// with their apps' icons. Done at the click, all that made the first opening jump.
pub fn warm(engine: &Rc<Engine>, zone: RECT) {
    if WIN.with(|w| w.borrow().is_some()) {
        return;
    }
    let Some(c) = create(engine) else { return };
    WIN.with(|w| *w.borrow_mut() = Some(c));
    with(|c| {
        c.zone = zone;
        c.dock_top = zone.top;
        c.soft = crate::settings::soft_look();
        c.nh = c.notes_height();
        c.layout(zone.top);
        c.stock(true);
        c.draw();
        crate::notes::fetch(c.hwnd, WM_APP_NOTES, c.soft);
    });
}

/// Picks up notifications that came in while a card was being moved, and while it's closed gets
/// its widgets ready.
pub fn keep_ready() {
    with(|c| {
        c.on_notes();
        if !c.open {
            // What its widgets show is kept up to date too.
            if crate::settings::soft_look() && c.soft { c.stock(true) } else { c.shelf.rest() }
        }
    });
}

fn open(engine: &Rc<Engine>, zone: RECT, dock_top: i32, from: RECT, from_r: f32) {
    if WIN.with(|w| w.borrow().is_none()) {
        let Some(c) = create(engine) else { return };
        WIN.with(|w| *w.borrow_mut() = Some(c));
    }
    let hwnd = with(|c| {
        let t = today();
        c.year = t.y;
        c.month = t.m;
        c.selected = None;
        c.hover = None;
        c.zone = zone;
        c.from = from;
        c.from_r = from_r;
        c.dock_top = dock_top;
        c.soft = crate::settings::soft_look();
        // It opens with the notifications the clock's dot stands for, at their height.
        c.on_notes();
        c.open = true;
        c.nh = c.notes_height();
        c.layout(dock_top);
        if c.soft {
            (c.shelf.scroll, c.shelf.scroll_to) = (0.0, 0.0);
            c.stock(true);
            crate::widgets::set_card_seen(c.hwnd.0 as isize, None, true);
            c.shelf_do(|b, at| b.run(&at.gfx.compositor, true));
            c.let_through(true);
            unsafe {
                SetTimer(c.hwnd, TIMER_FACTS, FACTS_EVERY_MS, None);
                SetTimer(c.hwnd, TIMER_MOUSE, 50, None);
                c.sky_every = c.shelf.sky_pace(SKY_MS);
                SetTimer(c.hwnd, TIMER_SKY, c.sky_every, None);
            }
        }
        crate::notes::fetch(c.hwnd, WM_APP_NOTES, c.soft);
        c.draw();
        unsafe {
            let _ = KillTimer(c.hwnd, TIMER_HIDE);
        }
        // From the bar at the top it slides in at the side; from the dock's pill it rises out of it.
        c.stage.how = if c.down && crate::config::Config::load().0.bar() { crate::morph::How::Center } else { crate::morph::How::Rise };
        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);
        c.hwnd
    });
    let Some(hwnd) = hwnd else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        // With the keyboard it can close on Esc, and when another window comes to the front.
        let _ = SetForegroundWindow(hwnd);
    }
    hook(true);
}

fn create(engine: &Rc<Engine>) -> Option<Calendar> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockCalendar"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
            w!("HarborDockCalendar"),
            w!("Calendar"),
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
        // No frame or shadow from Windows: the panel draws its own glass, which moves as it opens.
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
        let tint = crate::gfx::panel_tint(crate::material::Part::NotificationCenter, dark);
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
        gfx.root.Children().ok()?.InsertAtTop(&panel).ok()?;
        let mut stage = crate::morph::Stage::new(&c).ok()?;
        stage.rise=true;
        let dwrite = gfx.dwrite();
        let shards = RefCell::new(crate::gfx::Shards::new(&c, &panel).ok()?);
        let round = crate::gfx::Rounded::new(&panel);
        let shelf = shelf::Shelf::new(&gfx, &panel).ok()?;
        let t = today();
        Some(Calendar {
            hwnd,
            gfx,
            panel,
            content: sprite,
            brush,
            surface,
            round,
            stage,
            from: RECT::default(),
            from_r: 0.0,
            win_h: 0.0,
            down: false,
            sky_every: SKY_MS,
            under: 16.0,
            drag: None,
            back: None,
            frames: crate::frames::FrameClock::new(),
            dwrite,
            formats: RefCell::new(std::collections::HashMap::new()),
            year: t.y,
            month: t.m,
            selected: None,
            hover: None,
            soft: false,
            shards,
            glass_widgets: false,
            pieces: RefCell::default(),
            flights: RefCell::default(),
            lines: RefCell::default(),
            shelf,
            menu_up: false,
            through: Cell::new(false),
            tracking: false,
            zone: RECT::default(),
            s: 1.0,
            open: false,
            notes: Vec::new(),
            notes_seen: 0,
            notes_allowed: true,
            nh: NOTE_HEAD + EMPTY_H + NOTE_PAD,
            fx: None,
            dock_top: 0,
        })
    }
}

#[test]
#[ignore = "Requires a Windows desktop compositor"]
fn dismissal_keeps_calendar_anchored() {
    use windows::Win32::System::Com::*;
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let engine = Engine::new().unwrap();
    let mut calendar = create(&engine).unwrap();
    calendar.zone = RECT { left: 500, top: 900, right: 600, bottom: 950 };
    calendar.from = calendar.zone;
    calendar.dock_top = 900;
    calendar.open = true;
    calendar.layout(calendar.dock_top);
    let frame = calendar.stage.frame();
    calendar.notes = (1..=4).map(|id| crate::notes::Note { id, ..Default::default() }).collect();
    calendar.refit();
    assert_eq!(calendar.stage.frame(), frame);
    let bottom = calendar.stage.panel().bottom;
    calendar.leave(vec![1, 2, 3, 4]);
    let halfway = (calendar.nh + calendar.height_for(0)) / 2.0;
    calendar.nh = halfway;
    calendar.set_visible_height(halfway);
    calendar.paint().unwrap();
    let offset = calendar.panel.Offset().unwrap().Y - calendar.stage.base().1;
    assert!(offset > 0.0);
    assert!((calendar.panel.Size().unwrap().Y + offset - calendar.win_h).abs() < 1.0);
    assert_eq!(calendar.brush.VerticalAlignmentRatio().unwrap(), 0.0);
    calendar.finish_fx();
    calendar.frames.stop();
    assert!(calendar.notes.is_empty());
    assert_eq!(calendar.stage.panel().bottom, bottom);
    assert_eq!(calendar.brush.Offset().unwrap().Y, 0.0);
    unsafe { DestroyWindow(calendar.hwnd).unwrap(); }
}

impl Calendar {
    /// The layers that move as it opens and closes.
    fn glass(&self) -> crate::morph::Glass<'_> {
        crate::morph::Glass { panel: &self.panel, content: &self.content, brush: &self.brush, round: &self.round }
    }

    /// Puts the panel centred above the clock, its bottom just above the dock, in a window that
    /// also holds the island it grows from and room for the most notifications it can show (so
    /// the window needn't move when they come in), and fits the glass's rounded corners and
    /// outline. Returns true if the window moved.
    fn layout(&mut self, dock_top: i32) -> bool {
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromRect(&self.zone, MONITOR_DEFAULTTONEAREST), &mut mi);
            let screen = mi.rcMonitor;
            self.soft = crate::settings::soft_look();
            let width_dip = self.width();
            // (In the soft look the panel is all the room there is, and what's on it scrolls.)
            let month_h = if self.soft { 0.0 } else { H };
            let dpi = crate::dock::flyout_dpi(self.zone);
            let (width, height) = crate::dock::flyout_space(self.zone, dock_top, screen, dpi);
            self.s = dpi.min(width as f32 / width_dip);
            if !self.soft {
                self.s = self.s.min(height as f32 / (self.nh + month_h));
            }
            let s = self.s;
            let (w, mut h) = ((width_dip * s).round() as i32, if self.soft { height } else { ((self.nh + month_h) * s).round() as i32 });
            let centre = (self.zone.left + self.zone.right) / 2;
            let x = crate::gfx::fit(centre - w / 2, screen.left + (8.0 * s) as i32, screen.right - w - (8.0 * s) as i32);
            let y = dock_top - (10.0 * s) as i32 - h;
            let most = ((self.height_for(MAX_CARDS + 1) + month_h) * s).round() as i32;
            let panel = RECT { left: x, top: y, right: x + w, bottom: y + h };
            let mut panel = crate::dock::flyout_rect(self.zone, dock_top, screen, (10. * s) as i32, panel);
            self.down = crate::dock::opens_down(self.zone, dock_top, screen);
            self.stage.loose = self.soft;
            self.stage.side = self.soft && self.down;
            self.stage.lift = self.soft && !self.down;
            if self.stage.side {
                // From the bar it comes in at the screen's side, and stays by it.
                // What's on it scrolls out over the screen's lower edge.
                let left = if crate::lang::rtl() { screen.left } else { screen.right - w };
                panel = RECT { left, right: left + w, bottom: screen.bottom.max(panel.bottom), ..panel };
                h = panel.bottom - panel.top;
            }
            let room = if self.soft {
                // The gallery of widgets comes up beside it, and widgets are dragged across.
                RECT { left: screen.left, right: screen.right, top: if self.down { panel.top } else { screen.top }, bottom: if self.down { screen.bottom } else { panel.bottom } }
            } else if self.down {
                RECT { bottom: panel.top + most.max(h), ..panel }
            } else {
                RECT { top: panel.bottom - most.max(h), ..panel }
            };
            let moved = self.stage.place(self.hwnd, self.from, self.from_r, panel, room, s);
            let _ = self.surface.Resize(SizeInt32 { Width: w, Height: h });
            self.win_h = h as f32;
            let (dark, _) = crate::settings::popup_theme();
            let edge = if dark { Color { A: 40, R: 255, G: 255, B: 255 } } else { Color { A: 30, R: 0, G: 0, B: 0 } };
            let _ = self.round.fit(&self.gfx, &self.panel, if self.soft { 1.0 } else { RADIUS } * s, s.max(1.0).round(), edge);
            self.round.bare(self.soft);
            if self.soft {
                let cfg = crate::config::Config::load().0;
                self.glass_widgets = !cfg.liquid_colour();
                self.shards.get_mut().dress(&self.gfx, &cfg, s);
                let _ = self.panel.SetClip(&self.stage.cover);
            } else {
                self.shards.get_mut().clear();
                let _ = self.panel.SetClip(None);
                self.let_through(false);
            }
            self.shelf.show(self.soft);
            moved
        }
    }

    /// The panel's height changed while open: still growing (your notifications came in just
    /// after it opened), it grows on to the new size from where it is; otherwise it's put there.
    fn reshape(&mut self) {
        let opening = self.stage.moving();
        let moved = self.layout(self.dock_top);
        if opening && !moved {
            self.stage.grow(self.hwnd, &self.gfx.compositor, &self.glass(), true);
        } else {
            self.stage.rest(&self.glass());
        }
    }

    /// While cards leave, the glass shrinks from the top (or, hanging down, from the bottom) without moving the window (resizing a
    /// window every frame can't keep up with the display): the panel moves down inside it.
    fn set_visible_height(&self, nh: f32) {
        if self.soft {
            return;
        }
        if self.stage.moving() {
            self.stage.rest(&self.glass());
        }
        let s = self.s;
        let (wf, ph) = (self.width() * s, ((nh + H) * s).min(self.win_h));
        let top = if self.down { 0.0 } else { self.win_h - ph };
        let (bx, by) = self.stage.base();
        let _ = self.panel.SetOffset(v3(bx, by + top, 0.0));
        let _ = self.panel.SetSize(v2(wf, ph));
    }

    /// How many notification cards show, and how many more there are.
    fn cards(&self) -> (usize, usize) {
        let n = self.notes.len().min(MAX_CARDS);
        (n, self.notes.len() - n)
    }

    fn width(&self) -> f32 {
        if self.soft { soft::W } else { W }
    }

    /// A notification card's left edge and width, in DIPs.
    fn card_span(&self) -> (f32, f32) {
        if self.soft { (SIDE, soft::W - 2.0 * SIDE) } else { (SIDE, W - 2.0 * SIDE) }
    }

    fn card_h(&self, note: &Note) -> f32 {
        if self.soft { soft::card_h(self.lines_of(note)) } else { CARD_H }
    }

    /// Where each of these notes' cards starts, stacked from the top (DIPs).
    fn tops<'a>(&self, notes: impl Iterator<Item = &'a Note>) -> Vec<f32> {
        if self.soft {
            // Cards from one app sit closer together.
            stack(notes.map(|n| (app_key(n), self.card_h(n))), soft::SAME_APP_GAP, soft::GAP)
        } else {
            stack(notes.map(|n| (app_key(n), CARD_H)), CARD_GAP, CARD_GAP)
        }
    }

    /// Height of the notifications part, in DIPs.
    fn notes_height(&self) -> f32 {
        self.height_of(&self.notes.iter().collect::<Vec<_>>())
    }

    /// The same for this list of notes.
    fn height_of(&self, notes: &[&Note]) -> f32 {
        let tops = self.tops(notes.iter().copied().take(MAX_CARDS));
        match tops.last() {
            Some(last) if self.notes_allowed => last + notes.get(tops.len() - 1).map_or(CARD_H, |n| self.card_h(n)) + if notes.len() > MAX_CARDS { MORE_H } else { 0.0 } + NOTE_PAD,
            _ => self.height_for(0),
        }
    }

    /// Height of the notifications part with `count` notifications, in DIPs (at the most: it
    /// takes each to be from an app of its own).
    fn height_for(&self, count: usize) -> f32 {
        let (n, more) = (count.min(MAX_CARDS), count.saturating_sub(MAX_CARDS));
        if self.soft && self.notes_allowed && n == 0 {
            // Nothing to say: the widgets start at the top.
            return soft::TOP;
        }
        if !self.notes_allowed || n == 0 {
            return NOTE_HEAD + if self.soft { soft::EMPTY_H } else { EMPTY_H } + NOTE_PAD;
        }
        let (gap, high) = if self.soft { (soft::GAP, soft::card_h(2)) } else { (CARD_GAP, CARD_H) };
        NOTE_HEAD + n as f32 * (high + gap) - gap + if more > 0 { MORE_H } else { 0.0 } + NOTE_PAD
    }

    fn cell(&self, i: usize) -> D2D_RECT_F {
        let s = self.s;
        let (col, row) = ((i % 7) as f32, (i / 7) as f32);
        let l = (SIDE + col * CELL) * s;
        let t = (self.nh + GRID_Y + row * CELL) * s;
        D2D_RECT_F { left: l, top: t, right: l + CELL * s, bottom: t + CELL * s }
    }

    fn button(&self, hit: Hit) -> D2D_RECT_F {
        let s = self.s;
        let r = |l: f32, t: f32, w: f32, h: f32| D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + h) * s };
        let top = self.nh;
        if self.soft {
            return self.soft_button(hit);
        }
        // (The signs and words end on the cards' edges, not the buttons round them.)
        let card = |i: usize| (SIDE, NOTE_HEAD + i as f32 * (CARD_H + CARD_GAP), W - 2.0 * SIDE);
        match hit {
            Hit::Note(i) => self.card_rect(NOTE_HEAD + i as f32 * (CARD_H + CARD_GAP), CARD_H),
            Hit::Prev => r(W - SIDE - 58.0, top + MONTH_Y + 4.0, 32.0, 32.0),
            Hit::Next => r(W - SIDE - 22.0, top + MONTH_Y + 4.0, 32.0, 32.0),
            Hit::Notifications => r(SIDE - 11.0, top + FOOT_Y, 140.0, 36.0),
            Hit::Settings => r(W - SIDE - 25.0, top + FOOT_Y, 36.0, 36.0),
            Hit::Day(i) => self.cell(i),
            Hit::ClearAll => r(W - SIDE - 52.0, 8.0, 60.0, 30.0),
            Hit::Dismiss(i) => {
                let (l, t, w) = card(i);
                r(l + w - 32.0, t + 3.0, 30.0, 26.0)
            }
            Hit::More => {
                let (n, _) = self.cards();
                let t = if self.notes_allowed && n > 0 { NOTE_HEAD + n as f32 * (CARD_H + CARD_GAP) - CARD_GAP + 2.0 } else { NOTE_HEAD };
                r(SIDE - 8.0, t, W - 2.0 * SIDE + 16.0, if n > 0 { MORE_H - 4.0 } else { EMPTY_H })
            }
            // (Only the soft look has these.)
            Hit::Edit | Hit::Close => r(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// A card whose top is at `t` DIPs.
    fn card_rect(&self, t: f32, high: f32) -> D2D_RECT_F {
        let s = self.s;
        let (l, w) = self.card_span();
        D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + high) * s }
    }

    /// Where the leaving animation is: how far each part has gone.
    fn fx_times(&self, fx: &Fx) -> (f32, f32) {
        let t = fx.start.elapsed().as_secs_f32() * 1000.0;
        let shown = self.notes.iter().take(MAX_CARDS).filter(|n| fx.ids.contains(&n.id)).count().max(1);
        let out_end = out_ms() + stagger_ms() * (shown - 1) as f32;
        (t, out_end)
    }

    /// Each card to draw now: which note, where, and how opaque.
    fn card_layout(&self) -> Vec<(usize, D2D_RECT_F, f32)> {
        let s = self.s;
        let card_w = self.card_span().1 * s;
        // Where the cards are now.
        let tops = self.tops(self.notes.iter().take(MAX_CARDS + 1));
        let shift = |mut r: D2D_RECT_F, dx: f32| {
            r.left += dx;
            r.right += dx;
            r
        };
        let Some(fx) = &self.fx else {
            return (0..self.cards().0)
                .map(|i| {
                    let dx = self.swipe_dx(self.notes[i].id);
                    (i, shift(self.card_rect(tops[i], self.card_h(&self.notes[i])), dx), swipe_fade(dx, card_w))
                })
                .collect();
        };
        let (t, out_end) = self.fx_times(fx);
        let q = ease_in_out((t - out_end) / close_ms());
        // Where the ones that stay end up.
        let after = self.tops(self.notes.iter().filter(|n| !fx.ids.contains(&n.id)).take(MAX_CARDS));
        let mut v = Vec::new();
        let (mut gone, mut kept) = (0usize, 0usize);
        for (i, note) in self.notes.iter().enumerate() {
            if fx.ids.contains(&note.id) {
                if i < MAX_CARDS {
                    // Slides off to the right and fades (carrying on from where a swipe let go).
                    let p = ((t - gone as f32 * stagger_ms()) / out_ms()).clamp(0.0, 1.0);
                    let dx = lerp(fx.from_dx, card_w + 24.0 * s, ease_out(p));
                    v.push((i, shift(self.card_rect(tops[i], self.card_h(note)), dx), swipe_fade(fx.from_dx, card_w) * (1.0 - p)));
                    gone += 1;
                }
            } else {
                if kept < MAX_CARDS {
                    // Moves up into the gap; one coming up from below fades in.
                    let from = tops[i.min(MAX_CARDS)];
                    let a = if i >= MAX_CARDS { q } else { 1.0 };
                    v.push((i, self.card_rect(lerp(from, after[kept], q), self.card_h(note)), a));
                }
                kept += 1;
            }
        }
        v
    }

    /// How far (px) a card is pulled sideways by a swipe, or springing back from one.
    fn swipe_dx(&self, id: u32) -> f32 {
        if let Some(d) = self.drag.as_ref().filter(|d| d.id == id && d.moved) {
            return d.dx;
        }
        if let Some(b) = self.back.as_ref().filter(|b| b.id == id) {
            let p = b.start.elapsed().as_secs_f32() * 1000.0 / back_ms();
            return lerp(b.from_dx, 0.0, ease_out(p));
        }
        0.0
    }

    /// Takes these notes out of the list with an animation.
    fn leave(&mut self, ids: Vec<u32>) {
        self.leave_from(ids, 0.0);
    }

    /// The same, for a card already swiped `from_dx` px to the right.
    fn leave_from(&mut self, ids: Vec<u32>, from_dx: f32) {
        self.finish_fx();
        self.back = None;
        let to_nh = self.height_of(&self.notes.iter().filter(|n| !ids.contains(&n.id)).collect::<Vec<_>>());
        self.fx = Some(Fx { start: std::time::Instant::now(), ids, from_nh: self.nh, to_nh, from_dx });
        self.hover = None;
        self.frames.start(self.hwnd, WM_APP_FRAME);
        self.draw();
    }

    /// One frame of whatever is moving: cards leaving, the glass closing up, a card springing back.
    fn tick(&mut self) {
        if self.back.as_ref().is_some_and(|b| b.start.elapsed().as_secs_f32() * 1000.0 >= back_ms()) {
            self.back = None;
        }
        if let Some(fx) = &self.fx {
            let (t, out_end) = self.fx_times(fx);
            if t >= out_end + close_ms() {
                self.finish_fx();
            } else {
                let nh = lerp(fx.from_nh, fx.to_nh, ease_in_out((t - out_end) / close_ms()));
                if (nh - self.nh).abs() > 0.001 {
                    self.nh = nh;
                    if self.open {
                        self.set_visible_height(nh);
                    }
                }
            }
        }
        let shelf = self.soft && self.tick_shelf();
        if self.fx.is_none() && self.back.is_none() && !shelf {
            self.frames.stop();
        }
        if self.open {
            self.draw();
        }
    }

    /// Ends the leaving animation: the notes are gone and the window is its new height.
    fn finish_fx(&mut self) {
        let Some(fx) = self.fx.take() else { return };
        self.notes.retain(|n| !fx.ids.contains(&n.id));
        self.nh = self.notes_height();
        self.hover = None;
        if self.open {
            self.reshape();
        }
        self.draw();
    }

    /// The button went down on a card: it may be a click, or the start of a swipe.
    fn on_press(&mut self, x: f32, y: f32) {
        if self.fx.is_some() {
            return;
        }
        if let Some(Hit::Note(i)) = self.hit(x, y) {
            if let Some(note) = self.notes.get(i) {
                self.back = None;
                self.drag = Some(Drag { id: note.id, x0: x, dx: 0.0, moved: false, trail: vec![(std::time::Instant::now(), x)] });
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
        }
    }

    /// The pointer moved while a card is held: the card follows it sideways (only a little
    /// to the left, as if on a rubber band).
    fn on_drag(&mut self, x: f32) -> bool {
        let s = self.s;
        let Some(d) = self.drag.as_mut() else { return false };
        let raw = x - d.x0;
        if !d.moved && raw.abs() > 6.0 * s {
            d.moved = true;
            self.hover = None;
        }
        d.dx = if raw >= 0.0 { raw } else { raw * 0.25 };
        let now = std::time::Instant::now();
        d.trail.push((now, x));
        d.trail.retain(|(t, _)| now.duration_since(*t).as_millis() < 80);
        if d.moved {
            self.draw();
        }
        true
    }

    /// The button came up while a card was held: far or fast enough to the right dismisses
    /// it, otherwise it springs back. Returns whether this was a swipe (not a click).
    fn on_release(&mut self) -> bool {
        let Some(d) = self.drag.take() else { return false };
        unsafe {
            let _ = ReleaseCapture();
        }
        if !d.moved {
            return false;
        }
        let s = self.s;
        let card_w = self.card_span().1 * s;
        // Speed over the last few moments, px per ms.
        let speed = match (d.trail.first(), d.trail.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => (b.1 - a.1) / (b.0.duration_since(a.0).as_secs_f32() * 1000.0),
            _ => 0.0,
        };
        if d.dx > card_w * 0.35 || (d.dx > 12.0 * s && speed > 0.6 * s) {
            crate::notes::dismiss(d.id);
            self.leave_from(vec![d.id], d.dx.max(0.0));
        } else {
            self.back = Some(Back { id: d.id, from_dx: d.dx, start: std::time::Instant::now() });
            self.frames.start(self.hwnd, WM_APP_FRAME);
        }
        true
    }

    /// What's clickable right now.
    fn hits(&self) -> Vec<Hit> {
        let mut v = match (self.soft, self.shelf.editing) {
            (true, true) => Vec::new(),
            (true, false) => vec![Hit::Edit, Hit::Close],
            _ => vec![Hit::Prev, Hit::Next, Hit::Settings, Hit::Notifications],
        };
        let (n, more) = self.cards();
        let n = if self.fx.is_some() { 0 } else { n };
        if self.notes_allowed && n > 0 {
            v.push(Hit::ClearAll);
            v.extend((0..n).map(Hit::Dismiss));
            v.extend((0..n).map(Hit::Note));
        }
        if (!self.notes_allowed || more > 0) && self.fx.is_none() {
            v.push(Hit::More);
        }
        if !self.soft {
            v.extend((0..42).map(Hit::Day));
        }
        v
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let y = y - self.shift();
        let inside = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        self.hits().into_iter().find(|&h| inside(self.button(h)))
    }

    /// Picks up a finished read of your notifications, resizing the panel to fit.
    fn on_notes(&mut self) {
        // (While a card moves they wait: see `keep_ready`.)
        if self.fx.is_some() || self.drag.is_some() { return; }
        let Some((seen, result)) = crate::notes::newer(self.notes_seen) else { return };
        self.notes_seen = seen;
        match result {
            Some(list) => {
                let list = if self.soft { by_app(list) } else { list };
                // The same ones as it opened with: nothing to draw again while it's opening.
                if self.notes_allowed && list.len() == self.notes.len() && list.iter().zip(&self.notes).all(|(a, b)| a.same(b)) && (self.notes_height() - self.nh).abs() <= 0.01 {
                    return;
                }
                self.notes = list;
                self.notes_allowed = true;
            }
            None => {
                self.notes.clear();
                self.notes_allowed = false;
            }
        }
        self.refit();
    }

    /// After the list changed: new height (the bottom stays put above the dock), then redraw.
    fn refit(&mut self) {
        let nh = self.notes_height();
        if (nh - self.nh).abs() > 0.01 {
            let was = std::mem::replace(&mut self.nh, nh);
            self.hover = None;
            if self.soft {
                self.shelf.pushed(if self.open { was - nh } else { 0.0 });
                self.wake();
            } else if self.open {
                self.reshape();
            }
        }
        let led = self.stage.lead.get();
        self.draw();
        if self.open && self.stage.lift && self.stage.moving() && led != self.stage.lead.get() {
            // Still opening, and there's more (or less) to uncover now.
            self.stage.grow(self.hwnd, &self.gfx.compositor, &self.glass(), true);
        }
    }

    /// Whether this card is off to a side of its place: swiped, springing back or leaving.
    fn flies(&self, id: u32) -> bool {
        self.fx.as_ref().is_some_and(|fx| fx.ids.contains(&id)) || self.swipe_dx(id) != 0.0
    }

    fn draw(&self) {
        self.fly();
        let _ = self.paint();
        if self.soft {
            self.stage.lead.set(self.shift().max(0.0));
            self.shards.borrow_mut().show(&self.gfx, &self.panel, &self.pieces.borrow());
            self.shelf.stand(self.s, self.shelf_top());
        }
    }

    /// A text style (made once, then kept): one line, centred up and down; `ellipsis`: cut off
    /// with "…" when it doesn't fit.
    fn format(&self, font: PCWSTR, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, size: f32, ellipsis: bool) -> Result<IDWriteTextFormat> {
        let key = (font.0 as usize, weight.0, align.0, size.to_bits(), self.s.to_bits(), ellipsis);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        unsafe {
            let fmt = self.dwrite.text_format(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
            fmt.SetTextAlignment(align)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            if ellipsis {
                let sign = self.dwrite.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign)?;
            }
            let mut formats = self.formats.borrow_mut();
            // Swipes and scale changes make new sizes: don't let them pile up.
            if formats.len() > 64 {
                formats.clear();
            }
            formats.insert(key, fmt.clone());
            Ok(fmt)
        }
    }

    /// One notification's card in the Windows looks, as `fade` as it is.
    #[allow(clippy::too_many_arguments)]
    fn flat_note(&self, ctx: &ID2D1DeviceContext, i: usize, note: &Note, r: D2D_RECT_F, fade: f32, hot: bool, dark: bool) -> Result<()> {
        let s = self.s;
        let ink = if dark { (1.0, 1.0, 1.0) } else { (0.0, 0.0, 0.0) };
        let brush = |a: f32| unsafe { ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink.0, g: ink.1, b: ink.2, a }, None) };
        let (ui, icons) = (w!("Segoe UI Variable Text"), w!("Segoe Fluent Icons"));
        let words = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush, font: PCWSTR, cut: bool| -> Result<()> {
            let fmt = self.format(font, weight, align, size * s, cut)?;
            let wide: Vec<u16> = txt.encode_utf16().collect();
            ctx.say(&wide, &fmt, &r, b, if cut { D2D1_DRAW_TEXT_OPTIONS_CLIP } else { D2D1_DRAW_TEXT_OPTIONS_NONE }, DWRITE_MEASURING_MODE_NATURAL);
            Ok(())
        };
        let clipped = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush| words(txt, r, size, weight, align, b, ui, true);
        let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush, font: PCWSTR| words(txt, r, size, weight, align, b, font, false);
        unsafe {
        let b = |a: f32| brush(a * fade);
        let card = D2D1_ROUNDED_RECT { rect: r, radiusX: 6.0 * s, radiusY: 6.0 * s };
        ctx.FillRoundedRectangle(&card, &b(if hot { if dark { 0.11 } else { 0.08 } } else if dark { 0.06 } else { 0.04 })?);
        let (l, rr, t) = (r.left + CARD_PAD * s, r.right - CARD_PAD * s, r.top);
        let line_at = |dy: f32, h: f32, right: f32| D2D_RECT_F { left: l, top: t + dy * s, right, bottom: t + (dy + h) * s };
        // App and time (the time makes room for × on hover).
        let app = if note.app.is_empty() { crate::lang::t("Notification") } else { note.app.as_str() };
        clipped(app, line_at(7.0, 18.0, rr - 70.0 * s), 11.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &b(0.65)?.cast()?)?;
        if hot {
            let x = self.button(Hit::Dismiss(i));
            if self.hover == Some(Hit::Dismiss(i)) {
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: x, radiusX: 4.0 * s, radiusY: 4.0 * s }, &brush(if dark { 0.1 } else { 0.07 })?);
            }
            text("\u{E711}", x, 10.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.85)?.cast()?, icons)?;
        } else {
            clipped(&note.when, line_at(7.0, 18.0, rr), 11.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING, &b(0.55)?.cast()?)?;
        }
        clipped(&note.title, line_at(25.0, 20.0, rr), 13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, &b(0.95)?.cast()?)?;
        if !note.body.is_empty() {
            clipped(&note.body, line_at(44.0, 18.0, rr), 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &b(0.75)?.cast()?)?;
        }
        }
        Ok(())
    }

    fn paint(&self) -> Result<()> {
        let s = self.s;
        let (dark, accent) = crate::settings::popup_theme();
        let ink = if dark { (1.0, 1.0, 1.0) } else { (0.0, 0.0, 0.0) };
        let t = today();
        let days = grid(self.year, self.month);
        let names = day_names();
        let first = first_weekday();
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = (|| -> Result<()> {
                if self.soft {
                    ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32 + self.shift()));
                    return self.paint_soft(&ctx, dark);
                }
                let brush = |a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink.0, g: ink.1, b: ink.2, a }, None);
                let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush, font: PCWSTR| -> Result<()> {
                    let fmt = self.format(font, weight, align, size * s, false)?;
                    let wide: Vec<u16> = txt.encode_utf16().collect();
                    ctx.say(&wide, &fmt, &r, b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    Ok(())
                };
                let ui = w!("Segoe UI Variable Text");
                let icons = w!("Segoe Fluent Icons");
                let nrow = |l: f32, top: f32, r: f32, h: f32| D2D_RECT_F { left: l * s, top: top * s, right: r * s, bottom: (top + h) * s };
                // The calendar part sits below the notifications.
                let row = |l: f32, top: f32, r: f32, h: f32| nrow(l, self.nh + top, r, h);
                // Hover highlight.
                if let Some(hv) = self.hover {
                    if !matches!(hv, Hit::Day(_) | Hit::Note(_) | Hit::Dismiss(_)) {
                        let r = self.button(hv);
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: 4.0 * s, radiusY: 4.0 * s }, &brush(if dark { 0.08 } else { 0.05 })?);
                    }
                }
                // Text cut off with "…" when it doesn't fit.
                let clipped = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, b: &ID2D1Brush| -> Result<()> {
                    let fmt = self.format(ui, weight, align, size * s, true)?;
                    let wide: Vec<u16> = txt.encode_utf16().collect();
                    ctx.say(&wide, &fmt, &r, b, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                    Ok(())
                };
                // Notifications, newest first.
                text(crate::lang::t("Notifications"), nrow(SIDE, 8.0, W - SIDE - 80.0, 30.0), 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.95)?.cast()?, ui)?;
                let (n, more) = self.cards();
                // While cards leave: how far the rest have closed up (0..1), and how many stay.
                let fading = self.fx.is_some();
                let (q, left) = match &self.fx {
                    Some(fx) => {
                        let (t, out_end) = self.fx_times(fx);
                        (ease_in_out((t - out_end) / close_ms()), self.notes.iter().filter(|n| !fx.ids.contains(&n.id)).count())
                    }
                    None => (1.0, self.notes.len()),
                };
                if !self.notes_allowed {
                    clipped(crate::lang::t("Turned off for apps in Windows: click to allow"), nrow(SIDE, NOTE_HEAD, W - SIDE, EMPTY_H), 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.6)?.cast()?)?;
                } else if n == 0 {
                    text(crate::lang::t("No new notifications"), nrow(SIDE, NOTE_HEAD, W - SIDE, EMPTY_H), 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.6)?.cast()?, ui)?;
                } else {
                    // When the last ones go, "Clear all" fades out and "No new notifications" in.
                    let emptying = fading && left == 0;
                    text(crate::lang::t("Clear all"), nrow(SIDE, 8.0, W - SIDE, 30.0), 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING, &brush(0.8 * if emptying { 1.0 - q } else { 1.0 })?.cast()?, ui)?;
                    if emptying && q > 0.0 {
                        text(crate::lang::t("No new notifications"), nrow(SIDE, NOTE_HEAD, W - SIDE, EMPTY_H), 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.6 * q)?.cast()?, ui)?;
                    }
                    // Cards stay inside the notifications part as they move.
                    ctx.PushAxisAlignedClip(&nrow(0.0, NOTE_HEAD - 4.0, W, (self.nh - NOTE_HEAD + 2.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED);
                    for (i, r, fade) in self.card_layout() {
                        let Some(note) = self.notes.get(i) else { continue };
                        if fade <= 0.001 {
                            continue;
                        }
                        // (One being swiped is in a window of its own.)
                        if !self.flies(note.id) {
                            self.flat_note(&ctx, i, note, r, fade, !fading && matches!(self.hover, Some(Hit::Note(k)) | Some(Hit::Dismiss(k)) if k == i), dark)?;
                        }
                    }
                    if more > 0 {
                        // "N more" moves up with the cards, and fades out if none are left over.
                        let mut r = self.button(Hit::More);
                        let mut label_n = more;
                        let mut a = 1.0;
                        if fading {
                            let after = left.saturating_sub(MAX_CARDS);
                            let shown = left.min(MAX_CARDS) as f32;
                            let to_top = (NOTE_HEAD + shown * (CARD_H + CARD_GAP) - CARD_GAP + 2.0) * s;
                            let dy = lerp(r.top, to_top, q) - r.top;
                            r.top += dy;
                            r.bottom += dy;
                            if q > 0.5 {
                                label_n = after;
                            }
                            if after == 0 {
                                a = 1.0 - q;
                            }
                        }
                        if label_n > 0 && a > 0.001 {
                            let label = crate::lang::plural(label_n, "1 more in the notification centre|{n} more in the notification centre");
                            text(&label, r, 12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.7 * a)?.cast()?, ui)?;
                        }
                    }
                    ctx.PopAxisAlignedClip();
                }
                ctx.FillRectangle(&nrow(0.0, self.nh - 1.0, W, 1.0 / s), &brush(if dark { 0.09 } else { 0.08 })?);
                // Today's date, in full.
                text(&format(t, "dddd, d MMMM"), row(SIDE, TITLE_Y, W - SIDE, 36.0), 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.95)?.cast()?, ui)?;
                let line = brush(if dark { 0.09 } else { 0.08 })?;
                ctx.FillRectangle(&row(0.0, MONTH_Y - 2.0, W, 1.0 / s), &line);
                // The month on show, and arrows to the previous and next.
                let shown = Date { y: self.year, m: self.month, d: 1 };
                text(&format(shown, "MMMM yyyy"), row(SIDE, MONTH_Y, W - SIDE - 80.0, 40.0), 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.95)?.cast()?, ui)?;
                text("\u{E70E}", self.button(Hit::Prev), 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.8)?.cast()?, icons)?;
                text("\u{E70D}", self.button(Hit::Next), 12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.8)?.cast()?, icons)?;
                // Day names, starting where your week starts.
                for col in 0..7 {
                    let name = names.get((first + col) % 7).cloned().unwrap_or_default();
                    let l = SIDE + col as f32 * CELL;
                    text(&name, row(l, DAYS_Y, l + CELL, 28.0), 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.85)?.cast()?, ui)?;
                }
                // The days.
                let accent_brush = ctx.CreateSolidColorBrush(&accent, None)?;
                let on_accent = ctx.CreateSolidColorBrush(&if dark { D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } } else { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } }, None)?;
                for (i, d) in days.iter().enumerate() {
                    let r = self.cell(i);
                    let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                    let dot = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 17.0 * s, radiusY: 17.0 * s };
                    let is_today = *d == t;
                    if is_today {
                        ctx.FillEllipse(&dot, &accent_brush);
                    } else if self.hover == Some(Hit::Day(i)) {
                        ctx.FillEllipse(&dot, &brush(if dark { 0.08 } else { 0.05 })?);
                    }
                    if self.selected == Some(*d) && !is_today {
                        ctx.DrawEllipse(&dot, &accent_brush, 1.5 * s, None);
                    }
                    let in_month = d.m == self.month;
                    let b: ID2D1Brush = if is_today { on_accent.cast()? } else { brush(if in_month { 0.92 } else { 0.4 })?.cast()? };
                    text(&d.d.to_string(), r, 14.0, if is_today { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL }, DWRITE_TEXT_ALIGNMENT_CENTER, &b, ui)?;
                }
                // Footer: Windows' notifications, and date & time settings.
                ctx.FillRectangle(&row(0.0, FOOT_Y - 8.0, W, 1.0 / s), &line);
                let nb = self.button(Hit::Notifications);
                text("\u{EA8F}", D2D_RECT_F { left: nb.left + 8.0 * s, top: nb.top, right: nb.left + 28.0 * s, bottom: nb.bottom }, 14.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.85)?.cast()?, icons)?;
                text(crate::lang::t("Notifications"), D2D_RECT_F { left: nb.left + 34.0 * s, ..nb }, 13.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, &brush(0.9)?.cast()?, ui)?;
                text("\u{E713}", self.button(Hit::Settings), 14.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, &brush(0.85)?.cast()?, icons)?;
                Ok(())
            })();
            drawing.end()?;
            result
        }
    }

    fn step_month(&mut self, by: i32) {
        let m = self.month as i32 - 1 + by;
        self.year += m.div_euclid(12);
        self.month = m.rem_euclid(12) as u32 + 1;
        self.draw();
    }

    fn on_move(&mut self, x: f32, y: f32) {
        if self.on_drag(x) {
            return;
        }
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
            self.draw();
        }
    }

    /// What a click does (after the panel's own state is updated).
    fn on_click(&mut self, x: f32, y: f32) -> Option<&'static str> {
        match self.hit(x, y)? {
            Hit::Prev => self.step_month(-1),
            Hit::Next => self.step_month(1),
            Hit::Day(i) => {
                let d = grid(self.year, self.month)[i];
                if d.m != self.month {
                    self.year = d.y;
                    self.month = d.m;
                }
                self.selected = Some(d);
                self.draw();
            }
            Hit::Notifications => return Some("ms-actioncenter:"),
            Hit::Settings => return Some("ms-settings:dateandtime"),
            Hit::ClearAll => {
                let ids: Vec<u32> = self.notes.iter().map(|n| n.id).collect();
                crate::notes::clear_all(&ids);
                self.leave(ids);
            }
            Hit::Dismiss(i) => {
                if i < self.notes.len() {
                    let id = self.notes[i].id;
                    crate::notes::dismiss(id);
                    self.leave(vec![id]);
                }
            }
            Hit::Note(i) => {
                if i < self.notes.len() {
                    // (With nothing to open, it stays where it is.)
                    if crate::notes::open(&self.notes[i]) {
                        self.notes.remove(i);
                        // Nothing more to open: just close the panel.
                        return Some("");
                    }
                }
            }
            Hit::Edit => self.edit(true),
            Hit::Close => return Some(""),
            Hit::More => return Some(if self.notes_allowed { "ms-actioncenter:" } else { "ms-settings:privacy-notifications" }),
        }
        None
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // (A space typed into the gallery's search stays a space.)
    let typing = msg == WM_CHAR && wp.0 == 32 && with(|c| c.shelf.sheet.as_ref().is_some_and(|s| !s.query.is_empty())) == Some(true);
    if !typing && let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp) {
        return done;
    }
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                with(|c| {
                    let (x, y) = c.stage.xy(lp);
                    if !c.soft_move(lp) {
                        c.on_move(x, y)
                    }
                    // Windows asked for the pointer before this move was looked at.
                    if let Some(Ok(p)) = c.shelf.pointer().filter(|_| c.soft).map(|p| LoadCursorW(None, p)) {
                        SetCursor(p);
                    }
                });
                LRESULT(0)
            }
            WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
                match with(|c| c.shelf.pointer().filter(|_| c.soft)).flatten().map(|p| LoadCursorW(None, p)) {
                    Some(Ok(p)) => {
                        SetCursor(p);
                        LRESULT(1)
                    }
                    _ => DefWindowProcW(hwnd, msg, wp, lp),
                }
            }
            WM_MOUSELEAVE => {
                with(|c| {
                    c.tracking = false;
                    c.hover = None;
                    if !c.shelf.holding() {
                        c.shelf.point(&c.gfx.compositor, None);
                    }
                    c.draw();
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let off = with(|c| {
                    let (x, y) = c.stage.xy(lp);
                    if c.soft_press(lp) {
                        return false;
                    }
                    c.on_press(x, y);
                    let off = c.soft && c.hit(x, y).is_none() && !c.shards.borrow().hold(x, y);
                    if off && c.shelf.editing {
                        c.edit(false);
                        return false;
                    }
                    off
                });
                // Between the pieces of glass there's only the desktop.
                if off == Some(true) {
                    close();
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                // Lost hold of the mouse mid-swipe: the card springs back.
                with(|c| {
                    if c.drag.is_some() {
                        c.on_release();
                    }
                    if c.soft && c.shelf.holding() {
                        c.shelf_do(|b, at| b.cancel(at));
                        desktop::uncarry();
                        c.wake();
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if let Some(Some(ask)) = with(|c| c.soft_release(lp)) {
                    answer(ask);
                    return LRESULT(0);
                }
                let (x, y) = with(|c| c.stage.xy(lp)).unwrap_or_default();
                // The end of a swipe isn't a click.
                if with(|c| c.on_release()) == Some(true) {
                    return LRESULT(0);
                }
                if let Some(Some(uri)) = with(|c| c.on_click(x, y)) {
                    close();
                    if !uri.is_empty() {
                        crate::status::open(uri);
                    }
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                widget_menu(lp);
                LRESULT(0)
            }
            WM_APP_NOTES => {
                with(|c| c.on_notes());
                LRESULT(0)
            }
            WM_APP_KEEP => {
                if let Some(list) = with(|c| c.shelf.words()) {
                    crate::edit_config(|c| c.widgets.center_widgets = Some(list));
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
                with(|c| if c.soft { c.soft_wheel(lp, delta) } else { c.step_month(if delta > 0 { -1 } else { 1 }) });
                LRESULT(0)
            }
            WM_APP_FRAME => {
                with(|c| {
                    if c.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                        c.tick();
                    }
                });
                LRESULT(0)
            }
            WM_TIMER if wp.0 == crate::morph::TIMER_START => {
                with(|c| c.stage.start(hwnd, &c.gfx.compositor, &c.glass()));
                LRESULT(0)
            }
            WM_TIMER if wp.0 == crate::morph::TIMER_SETTLE => {
                with(|c| c.stage.settle(hwnd));
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_FACTS => {
                refresh();
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_MOUSE => {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() {
                    with(|c| if c.soft && c.open { c.let_through(!c.holds(pt)) });
                }
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_SKY => {
                with(|c| if c.soft && c.open {
                    c.shelf_do(|b, at| b.sky(at));
                    // (Plugged in or unplugged meanwhile, or other weather came.)
                    let every = c.shelf.sky_pace(SKY_MS);
                    if every != std::mem::replace(&mut c.sky_every, every) {
                        SetTimer(c.hwnd, TIMER_SKY, every, None);
                    }
                });
                LRESULT(0)
            }
            WM_NCHITTEST => match with(|c| if c.soft { (!c.holds(screen_point(lp))).then_some(LRESULT(HTTRANSPARENT as isize)) } else { c.stage.hit_test(lp) }) {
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
            WM_ACTIVATE => {
                if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE && with(|c| c.menu_up) != Some(true) {
                    close();
                }
                LRESULT(0)
            }
            WM_KEYDOWN if with(|c| c.soft_key(VIRTUAL_KEY(wp.0 as u16))) == Some(true) => LRESULT(0),
            WM_CHAR => {
                with(|c| c.soft_char(char::from_u32(wp.0 as u32).unwrap_or('\0')));
                LRESULT(0)
            }
            WM_KEYDOWN => {
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => close(),
                    VK_LEFT | VK_UP | VK_PRIOR => {
                        with(|c| c.step_month(-1));
                    }
                    VK_RIGHT | VK_DOWN | VK_NEXT => {
                        with(|c| c.step_month(1));
                    }
                    _ => {}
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

/// In case the panel couldn't take the keyboard: a press outside it (and off the clock) closes it.
/// The soft look's window covers more than its pieces of glass, so off those the mouse goes
/// through it.
unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let press = matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
        let wheel = wp.0 as u32 == WM_MOUSEWHEEL;
        if code >= 0 && (press || wheel || wp.0 as u32 == WM_MOUSEMOVE) {
            let pt = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
            // Between the panel's pieces Windows has already picked the window below for the wheel:
            // the panel gets it from here.
            let between = if wheel { WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().filter(|c| c.soft && c.open && !c.holds(pt) && c.stage.on_panel(pt)).map(|c| c.hwnd))) } else { None };
            if let Some(hwnd) = between {
                let by = (*(lp.0 as *const MSLLHOOKSTRUCT)).mouseData & 0xFFFF_0000;
                let at = (pt.x as u16 as u32 | (pt.y as u16 as u32) << 16) as isize;
                let _ = PostMessageW(hwnd, WM_MOUSEWHEEL, WPARAM(by as usize), LPARAM(at));
                return LRESULT(1);
            }
            let mine = WIN.with(|w| w.try_borrow().ok().and_then(|w| w.as_ref().filter(|c| press || c.soft).map(|c| {
                let on = c.holds(pt);
                if c.soft {
                    c.let_through(!on);
                }
                (c.zone, on || c.menu_up)
            })));
            if let Some((zone, in_panel)) = mine.filter(|_| press) {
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
