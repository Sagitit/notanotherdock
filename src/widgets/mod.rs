//! Dock widgets: glanceable bits of information on the dock bar (now playing, weather,
//! resources, stocks, batteries, Steam), each in its own glass island beside the apps.

pub mod battery;
pub(crate) mod bluetooth;
pub mod files;
pub mod fizz;
pub mod flow;
pub mod music;
pub mod names;
pub mod paint;
pub mod pages;
pub mod resources;
pub mod slosh;
pub mod slot;
pub mod steam;
pub mod stocks;
pub(crate) mod usage;
mod usage_data;
pub(crate) mod usage_source;
pub mod weather;

use crate::config::{Config, WidgetsConfig};
use crate::gfx::Gfx;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionPropertySet, Compositor, SpriteVisual};
use windows::core::Result;

/// What a widget is drawn with.
pub struct Ctx<'a> {
    pub gfx: &'a Gfx,
    pub c: &'a Compositor,
    pub cfg: &'a Config,
    /// The widget being drawn.
    pub id: WidgetId,
    /// The dock's height and the widget's scale (the display's, sized with the dock).
    pub h: f32,
    pub s: f32,
    /// How round its glass's corners are (pixels), so what sits inside follows them.
    pub radius: f32,
    /// Light glass: draw dark.
    pub light: bool,
    /// The part under the mouse, and the part held down.
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    /// The width it was sized to (screen pixels); None: as wide as its content needs.
    pub width: Option<f32>,
    pub preferred_form: Option<u8>,
}

impl Ctx<'_> {
    /// Whether its parts should move (not with animations off or Windows asking for less motion).
    pub fn animate(&self) -> bool {
        self.cfg.dock_ms() > 0 && !crate::motion::reduced()
    }
}

/// A widget as drawn: its width and its clickable parts' [left, right].
#[derive(Default)]
pub struct Drawn {
    pub w: f32,
    pub zones: Vec<[f32; 2]>,
    /// What lights up under the mouse for each part, as [left, right]s (none: the part itself).
    pub lights: Vec<Vec<[f32; 2]>>,
    /// How narrow and how wide it can be made (resizing), its own pixels.
    pub min: f32,
    pub max: f32,
    /// Which of its layouts it drew (how much fits at this width): a change fades in.
    pub form: u8,
    /// The first of its items on show, when they don't all fit (0 otherwise): a change slides.
    pub page: u32,
    /// What comes and goes as it's made wider or narrower does so by itself, inside its picture.
    pub eases: bool,
    /// With liquid glass, the two shades it stands on instead of its look's own colour.
    pub ground: Option<(crate::cards::Rgb, crate::cards::Rgb)>,
}

/// A widget as it stands in the bar along the top: a small picture and a few letters.
#[derive(Clone, Default)]
pub struct Brief {
    pub symbol: Option<crate::symbols::Symbol>,
    /// A picture instead (the album art).
    pub pic: Option<std::sync::Arc<(Vec<u8>, u32, u32)>>,
    /// A ring filled this far instead (0-1).
    pub ring: Option<f32>,
    pub text: String,
    /// The longest its text gets while it counts: that much room is kept, so nothing beside it
    /// moves.
    pub room: &'static str,
    /// It needs setting up first (no city chosen): a click goes to its settings.
    pub setup: bool,
    /// What it shows as well when it's large: the other batteries, the other numbers.
    pub more: Vec<Brief>,
}

impl Brief {
    /// The same with its `by`th item first, at most `most` of them. What says whose they are (a
    /// logo, or the one symbol they share) stays in front.
    pub fn turned(mut self, by: usize, most: usize) -> Brief {
        let mut rest = std::mem::take(&mut self.more);
        if by > 0 && !rest.is_empty() {
            let (pic, symbol) = (self.pic.take(), self.symbol);
            let shared = rest.iter().all(|b| b.symbol.is_none() && b.ring.is_none());
            if shared {
                self.symbol = None;
            }
            let setup = std::mem::take(&mut self.setup);
            rest.insert(0, self);
            let n = rest.len();
            rest.rotate_left(by % n);
            self = rest.remove(0);
            (self.pic, self.setup) = (pic, setup);
            if shared {
                self.symbol = symbol;
            }
        }
        rest.truncate(most.saturating_sub(1));
        self.more = rest;
        self
    }
}

#[test]
fn a_turned_widget_starts_with_another_item() {
    use crate::symbols::Symbol;
    let b = |t: &str, symbol| Brief { text: t.into(), symbol, ..Default::default() };
    // Stocks share one symbol, which stays in front.
    let stocks = Brief { more: vec![b("B", None), b("C", None), b("D", None)], ..b("A", Some(Symbol::Stocks)) };
    let t = stocks.clone().turned(1, 3);
    assert_eq!((t.text.as_str(), t.symbol), ("B", Some(Symbol::Stocks)));
    assert_eq!(t.more.iter().map(|m| (m.text.as_str(), m.symbol)).collect::<Vec<_>>(), [("C", None), ("D", None)]);
    assert_eq!(stocks.turned(4, 9).text, "A");
    // The others each have their own.
    let parts = Brief { more: vec![b("2", Some(Symbol::Memory))], ..b("1", Some(Symbol::Processor)) };
    let t = parts.turned(3, 4);
    assert_eq!((t.symbol, t.more[0].symbol), (Some(Symbol::Memory), Some(Symbol::Processor)));
}

impl PartialEq for Brief {
    fn eq(&self, o: &Brief) -> bool {
        let pic = |b: &Brief| b.pic.as_ref().map(std::sync::Arc::as_ptr);
        (self.symbol, self.ring, &self.text, self.room, self.setup, pic(self), &self.more) == (o.symbol, o.ring, &o.text, o.room, o.setup, pic(o), &o.more)
    }
}

/// Seen on the bar and in its menu for what's playing.
pub const PREVIOUS: usize = usize::MAX - 10;
pub const PLAY_PAUSE: usize = usize::MAX - 11;
pub const NEXT: usize = usize::MAX - 12;
/// Do what a click on the widget does.
pub const OPEN: usize = usize::MAX - 13;

/// One kind of widget: what it shows and what it does. Its place on the dock, glass, hover
/// and dragging are the slot's (see `slot`).
pub trait Widget {
    fn id(&self) -> WidgetId;
    /// Reads what it shows (from data gathered elsewhere). False: it shouldn't show now.
    fn update(&mut self, cfg: &WidgetsConfig) -> bool;
    /// Text that changes when its picture would.
    fn key(&self, ctx: &Ctx) -> String;
    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn>;
    /// Its picture's visual was made: add any live parts to it.
    fn attach(&mut self, _c: &Compositor, _sprite: &SpriteVisual) -> Result<()> {
        Ok(())
    }
    /// After every update (drawn again or not): keep live parts in step.
    fn sync(&mut self, _ctx: &Ctx) {}
    /// Parts of its own that have to move with its picture when another item slides in: `ghost`
    /// shows the picture going, and `fx` says how far along that is (see `dock::bind_takeover`).
    fn attach_takeover(&mut self, _c: &Compositor, _ghost: &SpriteVisual, _fx: &CompositionPropertySet, _side: bool) -> Result<()> {
        Ok(())
    }
    /// The picture showing now is about to become the ghost.
    fn leaving(&mut self) {}
    /// The part at (u, v) from its top-left, where parts also lie side by side across the dock (None
    /// inside: nothing to click there). None: its zones say.
    fn part_at(&self, _u: f32, _v: f32) -> Option<Option<usize>> {
        None
    }
    fn accepts_point(&self, _zone: usize, _v: f32, _h: f32, _s: f32) -> bool { true }
    fn click(&mut self, zone: usize);
    /// How it looks in the bar along the top (see `topbar`).
    fn brief(&self) -> Brief;
    /// What its menu there says, and what the click it offers is called.
    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>);
    /// A list to show instead of the click (several downloads, say): its entries, and what
    /// to do with the one picked. `open`: the list is already showing (it's being kept up to
    /// date), so it stays even if there's just one thing left in it.
    fn list(&self, _open: bool) -> Option<Vec<crate::menu::Entry>> {
        None
    }
    fn picked(&mut self, _id: usize) {}
    /// Which of its items the part `zone` shows.
    fn item(&self, _zone: usize) -> usize {
        0
    }
    /// How much of the time of each allowance it shows has gone (0-1), where it's known.
    fn pace(&self) -> Vec<Option<f32>> {
        Vec::new()
    }
    fn tip(&self, zone: usize) -> String;
    /// Pressed at (u, v) from its top-left: true if it takes the drag itself (a slider).
    fn on_press(&mut self, _u: f32, _v: f32, _s: f32) -> bool {
        false
    }
    fn on_drag(&mut self, _u: f32, _v: f32) {}
    fn on_release(&mut self, _u: f32, _v: f32) {}
    /// The mouse wheel turned over it (`steps` more than zero: on to the next items). True if
    /// it now shows others.
    fn scroll(&mut self, _steps: i32) -> bool {
        false
    }
    /// Its parts are still moving to where they belong (it's drawn again every frame until not).
    fn moving(&self) -> bool {
        false
    }
    /// Those parts are the ones that share its width, so its picture as a whole doesn't slide or
    /// fade as well.
    fn rearranging(&self) -> bool {
        self.moving()
    }
    /// Something in it keeps gently moving (a charging battery's bubbles): it's drawn again a few
    /// dozen times a second while the dock shows.
    fn lively(&self) -> bool {
        false
    }
    /// How long (ms) until what's lively is drawn again, where `usual` is how long it mostly takes.
    fn sway_pace(&self, usual: u32) -> u32 {
        usual
    }
    /// Part of what's lively is quick (bubbles): it's drawn in step with the screen.
    fn quick(&self) -> bool {
        false
    }
    /// The first of its items on show, for one with several (kept for the next start).
    fn first_item(&self) -> Option<usize> {
        None
    }
    /// The mouse came onto it, or left.
    fn hovered(&mut self, _on: bool) {}
    /// It was moved `dx` px to the right or `dy` up (by the mouse, or a turn of the wheel).
    fn knock(&mut self, _dx: f32, _dy: f32) {}
}

/// The docks tucked away (by window): widgets pause only when every dock is.
static HIDDEN: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
static DOCKS_SEEN: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// The top bars on screen.
static BARS_SHOWN: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
/// What else can be seen, by window: a card on the desktop (its widget), or the notification
/// center (None: any widget may be in it).
static CARDS_SEEN: std::sync::Mutex<Vec<(isize, Option<WidgetId>)>> = std::sync::Mutex::new(Vec::new());

/// What a widget's reader sleeps on: until the time it gave, or until there's something to do.
pub(crate) struct Bell {
    rung: std::sync::Mutex<bool>,
    bell: std::sync::Condvar,
}

impl Bell {
    pub const fn new() -> Bell {
        Bell { rung: std::sync::Mutex::new(false), bell: std::sync::Condvar::new() }
    }

    /// Wakes the reader, or keeps it from falling asleep if it's just about to.
    pub fn ring(&self) {
        *self.rung.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.bell.notify_all();
    }

    /// Sleeps until it's rung, `lasts` at most.
    pub fn wait(&self, lasts: std::time::Duration) {
        let mut rung = self.rung.lock().unwrap_or_else(|e| e.into_inner());
        // (`Condvar`s sometimes wake for nothing: then it goes on sleeping.)
        let until = std::time::Instant::now() + lasts;
        while !*rung {
            let left = until.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            rung = self.bell.wait_timeout(rung, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        *rung = false;
    }
}

/// The longest a reader sleeps. It's rung for all that matters; this is for what it isn't told of
/// (the PC back from a sleep Windows doesn't tell programs about, say).
const LONGEST: std::time::Duration = std::time::Duration::from_secs(60);

/// How long a reader sleeps when its next work is in `left` (None: there's none).
pub(crate) fn sleep_for(left: Option<std::time::Duration>) -> std::time::Duration {
    left.map_or(LONGEST, |l| l.min(LONGEST))
}

/// A reader with no widgets left stops (true). One made at that very moment found it still
/// `started` and left the reading to it: then it goes on, unless another has started since.
pub(crate) fn reader_leaves(wanted: &std::sync::atomic::AtomicUsize, started: &std::sync::atomic::AtomicBool) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    started.store(false, SeqCst);
    wanted.load(SeqCst) == 0 || started.swap(true, SeqCst)
}

#[test]
fn a_reader_goes_on_for_a_widget_made_as_it_was_leaving() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    let (wanted, started) = (AtomicUsize::new(0), AtomicBool::new(true));
    assert!(reader_leaves(&wanted, &started) && !started.load(SeqCst));
    // It had seen none; then one was made, and didn't start a reader of its own.
    started.store(true, SeqCst);
    wanted.store(1, SeqCst);
    assert!(!reader_leaves(&wanted, &started), "nobody would read for it");
    assert!(started.load(SeqCst));
}

/// Has the readers that sleep for long look at once: something can be seen again, or the PC was
/// asleep (Windows doesn't count that time in a wait, so it would go on for as long as was left).
pub fn wake_readers() {
    weather::wake();
    stocks::wake();
}

#[test]
fn a_reader_sleeps_until_its_time_or_until_its_rung() {
    use std::time::{Duration, Instant};
    static BELL: Bell = Bell::new();
    // Rung before it sleeps: it doesn't.
    BELL.ring();
    let t = Instant::now();
    BELL.wait(Duration::from_secs(60));
    BELL.wait(Duration::from_millis(40));
    assert!(t.elapsed() >= Duration::from_millis(40) && t.elapsed() < Duration::from_secs(20), "once for each ring");
    let t = Instant::now();
    let ringer = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(30));
        BELL.ring();
    });
    BELL.wait(Duration::from_secs(60));
    assert!(t.elapsed() < Duration::from_secs(20));
    ringer.join().unwrap();
}

/// When a widget was last being resized (widgets that take turns wait while one is).
static RESIZED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// A widget's edge is held (resizing), from the press to letting go.
static RESIZE_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_resize_held(held: bool) {
    RESIZE_HELD.store(held, std::sync::atomic::Ordering::Relaxed);
    if !held {
        mark_resizing();
    }
}

/// A widget is being resized right now.
pub fn mark_resizing() {
    if let Ok(mut r) = RESIZED.lock() {
        *r = Some(std::time::Instant::now());
    }
}

/// Whether a widget's edge is held right now (resizing).
pub fn resize_held() -> bool {
    RESIZE_HELD.load(std::sync::atomic::Ordering::Relaxed)
}

/// When a widget was last being resized (now, if one is).
pub fn resized_at() -> Option<std::time::Instant> {
    if resize_held() {
        return Some(std::time::Instant::now());
    }
    RESIZED.lock().ok().and_then(|r| *r)
}

/// Whether a dock or a top bar is showing.
pub fn dock_shown() -> bool {
    let count = |of: &std::sync::Mutex<Vec<isize>>| of.lock().map(|l| l.len()).unwrap_or(0);
    any_shown(count(&HIDDEN), count(&DOCKS_SEEN), count(&BARS_SHOWN))
}

/// Whether this widget can be seen: with a dock or a top bar, or as a card on the desktop or in the
/// notification center. (Widgets that read things in the background pause while they can't be.)
pub fn seen(id: WidgetId) -> bool {
    dock_shown() || CARDS_SEEN.lock().is_ok_and(|c| card_of(&c, id))
}

fn card_of(cards: &[(isize, Option<WidgetId>)], id: WidgetId) -> bool {
    cards.iter().any(|c| c.1.is_none_or(|of| of == id))
}

/// A card on the desktop (`of`: its widget), or the notification center (None), can be seen, or no
/// longer: another window is over it, or it's gone.
pub fn set_card_seen(window: isize, of: Option<WidgetId>, seen: bool) {
    let Ok(mut cards) = CARDS_SEEN.lock() else { return };
    let was = cards.iter().position(|c| c.0 == window);
    match was {
        Some(i) if !seen => drop(cards.swap_remove(i)),
        None if seen => {
            cards.push((window, of));
            drop(cards);
            wake_readers();
        }
        _ => {}
    }
}

/// How long to wait after the `misses`th failed try in a row: soon at first (the network is
/// often not up yet just after starting or waking), then every 2 minutes.
pub(crate) fn retry_after(misses: u32) -> std::time::Duration {
    std::time::Duration::from_secs(match misses { 0 | 1 => 10, 2 => 30, 3 => 60, _ => 120 })
}

fn any_shown(hidden: usize, docks: usize, bars: usize) -> bool {
    bars > 0 || hidden == 0 || hidden < docks
}

#[test]
fn widgets_read_while_a_dock_or_a_bar_shows() {
    assert!(any_shown(0, 1, 0) && any_shown(1, 2, 0) && !any_shown(2, 2, 0));
    // The dock tucked away, the top bar still there.
    assert!(any_shown(1, 1, 1));
}

#[test]
fn a_card_on_the_desktop_keeps_its_own_widget_read() {
    // The dock tucked away and no top bar: what's on the desktop still counts.
    assert!(!any_shown(1, 1, 0));
    assert!(!card_of(&[], WidgetId::Weather));
    let desktop = [(1, Some(WidgetId::Weather)), (2, Some(WidgetId::Resources))];
    assert!(card_of(&desktop, WidgetId::Weather) && card_of(&desktop, WidgetId::Resources));
    assert!(!card_of(&desktop, WidgetId::Stocks), "one nobody sees needn't be read");
    // The notification center may have any of them.
    assert!(WidgetId::ALL.into_iter().all(|id| card_of(&[(3, None)], id)));
}

/// Does `change`, and wakes the readers if a dock or a bar shows that didn't.
fn changing(change: impl FnOnce()) {
    let was = dock_shown();
    change();
    if !was && dock_shown() {
        wake_readers();
    }
}

/// A top bar shows, or went away (for a full-screen window, or for good).
pub fn set_bar_shown(bar: isize, shown: bool) {
    changing(|| bar_shown(bar, shown));
}

fn bar_shown(bar: isize, shown: bool) {
    if let Ok(mut b) = BARS_SHOWN.lock() {
        b.retain(|&b| b != bar);
        if shown {
            b.push(bar);
        }
    }
}

pub fn set_dock_shown(dock: isize, shown: bool) {
    changing(|| dock_shows(dock, shown));
}

fn dock_shows(dock: isize, shown: bool) {
    if let Ok(mut s) = DOCKS_SEEN.lock() {
        if !s.contains(&dock) {
            s.push(dock);
        }
    }
    if let Ok(mut h) = HIDDEN.lock() {
        h.retain(|&d| d != dock);
        if !shown {
            h.push(dock);
        }
    }
}

/// A dock went away (its display was unplugged).
pub fn forget_dock(dock: isize) {
    if let Ok(mut s) = DOCKS_SEEN.lock() {
        s.retain(|&d| d != dock);
    }
    if let Ok(mut h) = HIDDEN.lock() {
        h.retain(|&d| d != dock);
    }
}

/// A new widget of this kind.
pub fn make(id: WidgetId) -> Option<Box<dyn Widget>> {
    match id {
        WidgetId::Music => Some(Box::new(music::MusicWidget::default())),
        WidgetId::Resources => Some(Box::new(resources::ResourcesWidget::default())),
        WidgetId::Weather => Some(Box::new(weather::WeatherWidget::default())),
        WidgetId::Stocks => Some(Box::new(stocks::StocksWidget::default())),
        WidgetId::Battery => Some(Box::new(battery::BatteryWidget::default())),
        WidgetId::Steam => Some(Box::new(steam::SteamWidget::default())),
        WidgetId::CodexUsage => Some(Box::new(usage::UsageWidget::new(usage_source::Provider::Codex))),
        WidgetId::ClaudeUsage => Some(Box::new(usage::UsageWidget::new(usage_source::Provider::Claude))),
    }
}

/// The widgets there are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum WidgetId {
    Music,
    Weather,
    Resources,
    Stocks,
    Battery,
    Steam,
    CodexUsage,
    ClaudeUsage,
}

impl WidgetId {
    pub const ALL: [WidgetId; 8] = [WidgetId::Music, WidgetId::Weather, WidgetId::Resources, WidgetId::Stocks, WidgetId::Battery, WidgetId::Steam, WidgetId::CodexUsage, WidgetId::ClaudeUsage];

    /// Its name in the settings file.
    /// Its name, as menus show it.
    pub fn title(self) -> &'static str {
        match self {
            WidgetId::Music => crate::lang::t("Now playing"),
            WidgetId::Weather => crate::lang::t("Weather"),
            WidgetId::Resources => crate::lang::t("Resources"),
            WidgetId::Stocks => crate::lang::t("Stocks"),
            WidgetId::Battery => crate::lang::t("Batteries"),
            WidgetId::Steam => crate::lang::t("Downloads"),
            WidgetId::CodexUsage => crate::lang::t("Codex Usage"),
            WidgetId::ClaudeUsage => crate::lang::t("Claude Usage"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            WidgetId::Music => "music",
            WidgetId::Weather => "weather",
            WidgetId::Resources => "resources",
            WidgetId::Stocks => "stocks",
            WidgetId::Battery => "battery",
            WidgetId::Steam => "steam",
            WidgetId::CodexUsage => "codex_usage",
            WidgetId::ClaudeUsage => "claude_usage",
        }
    }

    pub fn from_key(key: &str) -> Option<WidgetId> {
        Self::ALL.into_iter().find(|w| w.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// Which side of the apps a widget sits on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Strip {
    Left,
    Right,
}

/// This widget is in the notification center (with liquid glass): it's shown in one place only, so
/// the dock and the top bar don't offer it.
pub fn in_center(cfg: &Config, id: WidgetId) -> bool {
    use crate::cards::tile::Tile;
    let list = cfg.widgets.center_widgets.iter().flatten();
    cfg.glass().liquid && !enabled(cfg, id) && list.filter_map(|w| Tile::read(w, 0)).any(|t| t.kind.widget() == Some(id))
}

/// A card on the desktop, as the settings file has it ("weather-medium@1200,80"): what it is, and
/// where its top left corner is on the screens (pixels).
pub fn desktop_entry(words: &str) -> Option<(crate::cards::tile::Tile, i32, i32)> {
    let (tile, at) = words.split_once('@')?;
    let (x, y) = at.split_once(',')?;
    Some((crate::cards::tile::Tile::read(tile, 0)?, x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// The cards on the desktop. (One whose widget was switched back on for the dock isn't.)
pub fn desktop_cards(cfg: &Config) -> Vec<(crate::cards::tile::Tile, i32, i32)> {
    let mut cards: Vec<(crate::cards::tile::Tile, i32, i32)> = Vec::new();
    for (tile, x, y) in cfg.widgets.desktop_widgets.iter().filter_map(|w| desktop_entry(w)) {
        if tile.kind.widget().is_none_or(|w| !enabled(cfg, w)) && !cards.iter().any(|c| c.0.kind == tile.kind) {
            cards.push((tile, x, y));
        }
    }
    cards
}

pub fn on_desktop(cfg: &Config, kind: crate::cards::tile::Kind) -> bool {
    desktop_cards(cfg).iter().any(|c| c.0.kind == kind)
}

/// Shown somewhere other than the dock and the top bar, so those don't offer it.
pub fn elsewhere(cfg: &Config, id: WidgetId) -> bool {
    in_center(cfg, id) || center_kind(id).is_some_and(|k| on_desktop(cfg, k))
}

/// The card for this widget, in the notification center and on the desktop.
pub fn center_kind(id: WidgetId) -> Option<crate::cards::tile::Kind> {
    crate::cards::tile::Kind::ALL.into_iter().find(|k| k.widget() == Some(id))
}

/// Where a widget can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The dock, or the top bar.
    Dock,
    Center,
    /// The desktop, its top left corner there.
    Desktop(i32, i32),
}

/// Puts a kind of widget in one place and takes it out of every other (None: removes it).
pub fn put(cfg: &mut Config, kind: crate::cards::tile::Kind, to: Option<Place>, size: Option<crate::cards::tile::Size>) {
    use crate::cards::tile::Tile;
    let there = |w: &str| Tile::read(w.split('@').next().unwrap_or(w), 0).filter(|t| t.kind == kind);
    let had = cfg.widgets.center_widgets.iter().flatten().chain(&cfg.widgets.desktop_widgets).find_map(|w| there(w));
    let size = size.filter(|s| kind.sizes().contains(s)).or_else(|| had.map(|t| t.size)).unwrap_or(kind.sizes()[0]);
    let tile = Tile { id: 0, kind, size };
    cfg.widgets.desktop_widgets.retain(|w| there(w).is_none());
    // (The center's list is only written down once it has to be: it starts with a few.)
    let starts = crate::calendar::START.iter().any(|w| there(w).is_some());
    if cfg.widgets.center_widgets.is_some() || to == Some(Place::Center) || starts {
        let mut list = cfg.widgets.center_widgets.take().unwrap_or_else(|| crate::calendar::START.iter().map(|w| w.to_string()).collect());
        if to != Some(Place::Center) {
            list.retain(|w| there(w).is_none());
        } else if !list.iter().any(|w| there(w).is_some()) {
            list.push(tile.words());
        }
        cfg.widgets.center_widgets = Some(list);
    }
    if let Some(Place::Desktop(x, y)) = to {
        cfg.widgets.desktop_widgets.push(format!("{}@{x},{y}", tile.words()));
    }
    if let Some(id) = kind.widget() {
        set_enabled(cfg, id, to == Some(Place::Dock));
    }
}

/// Takes a widget off the dock or the top bar and into the notification center (`into`), or out
/// of there and back. It is never left in both.
pub fn move_widget(cfg: &mut Config, id: WidgetId, into: bool) {
    let Some(kind) = center_kind(id) else { return };
    put(cfg, kind, Some(if into { Place::Center } else { Place::Dock }), None);
}

#[test]
fn a_widget_on_the_desktop_is_nowhere_else() {
    use crate::cards::tile::{Kind, Size};
    let mut cfg = Config::default();
    cfg.widgets.weather = true;
    put(&mut cfg, Kind::Weather, Some(Place::Desktop(40, -8)), Some(Size::Medium));
    assert!(!enabled(&cfg, WidgetId::Weather) && on_desktop(&cfg, Kind::Weather) && elsewhere(&cfg, WidgetId::Weather));
    assert_eq!(cfg.widgets.desktop_widgets, ["weather-medium@40,-8"]);
    assert!(!cfg.widgets.center_widgets.iter().flatten().any(|w| w.starts_with("weather")));
    // Its size goes with it.
    put(&mut cfg, Kind::Weather, Some(Place::Center), None);
    assert!(cfg.widgets.desktop_widgets.is_empty() && cfg.widgets.center_widgets.iter().flatten().any(|w| w == "weather-medium"));
    put(&mut cfg, Kind::Clock, Some(Place::Desktop(0, 0)), None);
    assert!(!cfg.widgets.center_widgets.iter().flatten().any(|w| w.starts_with("clock")));
    // Switched on for the dock in Settings, it's no longer on the desktop.
    put(&mut cfg, Kind::Stocks, Some(Place::Desktop(0, 0)), None);
    set_enabled(&mut cfg, WidgetId::Stocks, true);
    assert!(!on_desktop(&cfg, Kind::Stocks));
}

#[test]
fn a_moved_widget_is_in_the_other_place_only() {
    let mut cfg = Config::default();
    cfg.appearance.background_color = "liquid".into();
    cfg.widgets.weather = true;
    move_widget(&mut cfg, WidgetId::Weather, true);
    assert!(!enabled(&cfg, WidgetId::Weather) && in_center(&cfg, WidgetId::Weather));
    move_widget(&mut cfg, WidgetId::Weather, false);
    assert!(enabled(&cfg, WidgetId::Weather) && !in_center(&cfg, WidgetId::Weather));
    assert!(!cfg.widgets.center_widgets.unwrap().iter().any(|w| w.starts_with("weather")));
    assert!(WidgetId::ALL.into_iter().all(|w| center_kind(w).is_some()));
}

#[test]
fn a_widget_is_in_one_place_only() {
    let mut cfg = Config::default();
    cfg.widgets.center_widgets = Some(vec!["weather-medium".into(), "clock-small".into(), "stocks-small".into()]);
    cfg.widgets.stocks = true;
    // Only liquid glass has a notification center with widgets.
    assert!(!in_center(&cfg, WidgetId::Weather));
    cfg.appearance.background_color = "liquid".into();
    assert!(in_center(&cfg, WidgetId::Weather) && !in_center(&cfg, WidgetId::Battery));
    // One that's on the dock already stays there.
    assert!(!in_center(&cfg, WidgetId::Stocks));
}

/// Switches a widget on or off (its setting).
pub fn set_enabled(cfg: &mut Config, id: WidgetId, on: bool) {
    match id {
        WidgetId::Music => cfg.widgets.now_playing = on,
        WidgetId::Weather => cfg.widgets.weather = on,
        WidgetId::Resources => cfg.widgets.resources = on,
        WidgetId::Stocks => cfg.widgets.stocks = on,
        WidgetId::Battery => cfg.widgets.battery_hub = on,
        WidgetId::Steam => cfg.widgets.steam_downloads = on,
        WidgetId::CodexUsage => cfg.widgets.codex_usage = on,
        WidgetId::ClaudeUsage => cfg.widgets.claude_usage = on,
    }
}

pub fn enabled(cfg: &Config, id: WidgetId) -> bool {
    match id {
        WidgetId::Music => cfg.widgets.now_playing,
        WidgetId::Weather => cfg.widgets.weather,
        WidgetId::Resources => cfg.widgets.resources,
        WidgetId::Stocks => cfg.widgets.stocks,
        WidgetId::Battery => cfg.widgets.battery_hub,
        WidgetId::Steam => cfg.widgets.steam_downloads,
        WidgetId::CodexUsage => cfg.widgets.codex_usage,
        WidgetId::ClaudeUsage => cfg.widgets.claude_usage,
    }
}

/// One of a widget's settings, as its right-click menu shows it.
#[derive(Clone, Copy, Debug)]
pub enum Opt {
    /// On or off.
    Switch { key: &'static str, label: &'static str },
    /// One of two answers for a setting that's on or off (°C or °F): ticked when it is `value`.
    Choice { key: &'static str, label: &'static str, value: bool },
    /// Typed in (a city, stock symbols): `hint` shows while it's empty.
    Text { key: &'static str, hint: &'static str, glyph: char },
}

#[cfg(test)]
impl Opt {
    pub fn key(&self) -> &'static str {
        match self {
            Opt::Switch { key, .. } | Opt::Choice { key, .. } | Opt::Text { key, .. } => key,
        }
    }
}

/// A widget's own settings, the same as on the Widgets page of Settings (its width aside:
/// that's dragged on the dock).
pub fn options(id: WidgetId) -> &'static [Opt] {
    use Opt::*;
    match id {
        WidgetId::Music => &[
            Switch { key: "now_playing_art", label: crate::lang::nt!("Album art") },
            Switch { key: "now_playing_app_icon", label: crate::lang::nt!("App logo") },
            Switch { key: "now_playing_controls", label: crate::lang::nt!("Play buttons") },
            Switch { key: "now_playing_volume", label: crate::lang::nt!("Volume bar") },
            Switch { key: "now_playing_bar", label: crate::lang::nt!("Progress bar") },
            Switch { key: "now_playing_paused", label: crate::lang::nt!("Keep it when paused") },
        ],
        WidgetId::Weather => &[
            Text { key: "weather_city", hint: crate::lang::nt!("Type a city, like London"), glyph: '\u{E707}' },
            Choice { key: "weather_fahrenheit", label: crate::lang::nt!("Celsius (\u{B0}C)"), value: false },
            Choice { key: "weather_fahrenheit", label: crate::lang::nt!("Fahrenheit (\u{B0}F)"), value: true },
        ],
        WidgetId::Resources => &[
            Switch { key: "resources_cpu", label: crate::lang::nt!("Processor") },
            Switch { key: "resources_memory", label: crate::lang::nt!("Memory") },
            Switch { key: "resources_gpu", label: crate::lang::nt!("Graphics") },
            Switch { key: "resources_network", label: crate::lang::nt!("Network") },
        ],
        WidgetId::Stocks => &[Text { key: "stocks_symbols", hint: crate::lang::nt!("Symbols, like AAPL, MSFT"), glyph: '\u{E8EC}' }],
        WidgetId::Steam => &[Switch { key: "downloads_browsers", label: crate::lang::nt!("Browser downloads") }],
        WidgetId::ClaudeUsage => &[Switch { key: "claude_usage_signin", label: crate::lang::nt!("Ask Claude with your sign-in") }],
        WidgetId::Battery | WidgetId::CodexUsage => &[],
    }
}

/// An on/off setting a widget's menu shows, by its name in config.json.
pub fn flag(cfg: &Config, key: &str) -> Option<bool> {
    Some(match key {
        "now_playing_art" => cfg.widgets.now_playing_art,
        "now_playing_app_icon" => cfg.widgets.now_playing_app_icon,
        "now_playing_controls" => cfg.widgets.now_playing_controls,
        "now_playing_volume" => cfg.widgets.now_playing_volume,
        "now_playing_bar" => cfg.widgets.now_playing_bar,
        "now_playing_paused" => cfg.widgets.now_playing_paused,
        "weather_fahrenheit" => cfg.widgets.weather_fahrenheit,
        "resources_cpu" => cfg.widgets.resources_cpu,
        "resources_memory" => cfg.widgets.resources_memory,
        "resources_gpu" => cfg.widgets.resources_gpu,
        "resources_network" => cfg.widgets.resources_network,
        "downloads_browsers" => cfg.widgets.downloads_browsers,
        "claude_usage_signin" => cfg.widgets.claude_usage_signin,
        _ => return None,
    })
}

pub fn set_flag(cfg: &mut Config, key: &str, v: bool) {
    match key {
        "now_playing_art" => cfg.widgets.now_playing_art = v,
        "now_playing_app_icon" => cfg.widgets.now_playing_app_icon = v,
        "now_playing_controls" => cfg.widgets.now_playing_controls = v,
        "now_playing_volume" => cfg.widgets.now_playing_volume = v,
        "now_playing_bar" => cfg.widgets.now_playing_bar = v,
        "now_playing_paused" => cfg.widgets.now_playing_paused = v,
        "weather_fahrenheit" => cfg.widgets.weather_fahrenheit = v,
        "resources_cpu" => cfg.widgets.resources_cpu = v,
        "resources_memory" => cfg.widgets.resources_memory = v,
        "resources_gpu" => cfg.widgets.resources_gpu = v,
        "resources_network" => cfg.widgets.resources_network = v,
        "downloads_browsers" => cfg.widgets.downloads_browsers = v,
        "claude_usage_signin" => cfg.widgets.claude_usage_signin = v,
        _ => {}
    }
}

/// A typed-in setting a widget's menu shows.
pub fn text(cfg: &Config, key: &str) -> Option<String> {
    match key {
        "weather_city" => Some(cfg.widgets.weather_city.clone()),
        "stocks_symbols" => Some(cfg.widgets.stocks_symbols.clone()),
        _ => None,
    }
}

pub fn set_text(cfg: &mut Config, key: &str, v: &str) {
    match key {
        "weather_city" => cfg.widgets.weather_city = v.trim().to_string(),
        "stocks_symbols" => cfg.widgets.stocks_symbols = v.trim().to_string(),
        _ => {}
    }
}

/// The switched-on widgets in the order and side they sit: as saved, skipping names it doesn't
/// know and repeats; a widget switched on but not placed yet goes at the end of the left side.
pub fn order(cfg: &Config) -> Vec<(Strip, WidgetId)> {
    let mut out: Vec<(Strip, WidgetId)> = Vec::new();
    for entry in &cfg.widgets.widget_order {
        let (side, name) = entry.split_once(':').unwrap_or(("left", entry.as_str()));
        let strip = if side.trim().eq_ignore_ascii_case("right") { Strip::Right } else { Strip::Left };
        let Some(id) = WidgetId::from_key(name) else { continue };
        if enabled(cfg, id) && !out.iter().any(|(_, w)| *w == id) {
            out.push((strip, id));
        }
    }
    for id in WidgetId::ALL {
        if enabled(cfg, id) && !out.iter().any(|(_, w)| *w == id) {
            out.push((Strip::Left, id));
        }
    }
    out
}

/// The order as it's saved (`widget_order`): "left:music", "right:weather"…
pub fn order_entries(order: &[(Strip, WidgetId)]) -> Vec<String> {
    order.iter().map(|(strip, id)| format!("{}:{}", if *strip == Strip::Right { "right" } else { "left" }, id.key())).collect()
}

/// The saved order after the shown widgets were rearranged: switched-off ones keep their
/// places in the list, the shown ones fill the other places in their new order (any left over
/// go at the end).
pub fn merge_order(saved: &[String], shown: &[(Strip, WidgetId)]) -> Vec<String> {
    let new = order_entries(shown);
    let mut next = new.iter();
    let name_of = |e: &String| e.split_once(':').map_or(e.as_str(), |p| p.1).trim().to_ascii_lowercase();
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for e in saved {
        // The same widget written twice (in two spellings) keeps only its first place.
        let name = name_of(e);
        if seen.contains(&name) {
            continue;
        }
        seen.push(name.clone());
        if shown.iter().any(|(_, id)| id.key() == name) {
            if let Some(n) = next.next() {
                out.push(n.clone());
            }
        } else {
            out.push(e.clone());
        }
    }
    out.extend(next.cloned());
    out
}

/// A widget to lay out: the width it wants and the narrowest it can be drawn (screen pixels).
#[derive(Clone, Copy, Debug)]
pub struct StripItem {
    pub id: WidgetId,
    pub want: f32,
    pub min: f32,
}

/// A widget laid out: `x` is how far its apps-side edge is from the apps (growing outward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub id: WidgetId,
    pub x: f32,
    pub w: f32,
}

/// The narrowest and widest each widget can be on the dock now (100%-scale pixels), for the
/// Width slider in Settings.
static RANGES: std::sync::Mutex<Vec<(&str, f32, f32)>> = std::sync::Mutex::new(Vec::new());

pub fn set_width_range(key: &'static str, narrowest: f32, widest: f32) {
    if let Ok(mut all) = RANGES.lock() {
        all.retain(|r| r.0 != key);
        all.push((key, narrowest.ceil(), widest.max(narrowest).floor().max(narrowest.ceil())));
    }
}

pub fn width_range(key: &str) -> Option<(f32, f32)> {
    RANGES.lock().ok()?.iter().find(|r| r.0 == key).map(|r| (r.1, r.2))
}

/// A saved width (100%-scale pixels) on a display at scale `s`.
pub fn px(saved: f32, s: f32) -> f32 {
    (saved * s).round()
}

/// `key` was just given a width: it goes before those sized earlier (see `widget_priority`).
pub fn size_first(priority: &mut Vec<String>, key: &str) {
    priority.retain(|k| k != key);
    priority.insert(0, key.into());
}

/// Of the widgets on one side (`there`), the one sized last: the last to give way.
pub fn sized_last(priority: &[String], there: &[WidgetId]) -> Option<WidgetId> {
    priority.iter().find_map(|k| there.iter().copied().find(|w| w.key() == k))
}

#[test]
fn a_resize_stays_once_the_widget_is_let_go() {
    let items = [
        StripItem { id: WidgetId::Resources, want: 400.0, min: 90.0 },
        StripItem { id: WidgetId::Weather, want: 300.0, min: 60.0 },
    ];
    // While it's held, Resources keeps what it's pulled to and Weather gives way.
    let held = share(&items, Some(WidgetId::Resources), 10.0, 500.0);
    assert_eq!(held, [400.0, 80.0]);
    // Let go, the same: not Weather springing back and Resources giving way.
    let mut priority = vec!["weather".into()];
    size_first(&mut priority, "resources");
    let there = [WidgetId::Resources, WidgetId::Weather];
    assert_eq!(share(&items, sized_last(&priority, &there), 10.0, 500.0), held);
    // Made smaller again, or with more room, Weather grows back.
    assert_eq!(share(&items, sized_last(&priority, &there), 10.0, 800.0), [400.0, 300.0]);
    assert_eq!(sized_last(&priority, &[WidgetId::Weather]), Some(WidgetId::Weather));
    assert_eq!(sized_last(&[], &there), None);
}

/// How wide each widget on one side of the apps gets in `room` pixels (gaps included): as wide as
/// it was made if they all fit, so the apps stay in the middle. Otherwise the widest give way, down
/// to their narrowest, and the one being made wider (`first`) last of all.
pub fn share(items: &[StripItem], first: Option<WidgetId>, gap: f32, room: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = items.iter().map(|i| i.want.max(i.min)).collect();
    let mut excess = widths.iter().map(|w| w + gap).sum::<f32>() - room;
    for turn in [false, true] {
        while excess > 0.5 {
            let open: Vec<usize> = (0..items.len()).filter(|&k| (Some(items[k].id) == first) == turn && widths[k] > items[k].min).collect();
            let Some(&widest) = open.iter().max_by(|&&a, &&b| widths[a].total_cmp(&widths[b])) else { break };
            // Down to the next widest, if that's enough.
            let next = open.iter().map(|&k| widths[k]).filter(|&w| w < widths[widest]).fold(0.0, f32::max);
            let alike = open.iter().filter(|&&k| widths[k] > widths[widest] - 1.0).count() as f32;
            let step = (widths[widest] - next.max(items[widest].min)).min(excess / alike).max(1.0).ceil();
            let to = (widths[widest] - step).max(items[widest].min);
            excess -= widths[widest] - to;
            widths[widest] = to;
        }
    }
    widths
}

thread_local!(static LEFT_OUT: std::cell::RefCell<Vec<(isize, Vec<WidgetId>)>> = const { std::cell::RefCell::new(Vec::new()) });

/// The dock or bar `place` says which of its widgets it's too full to show (None: it has none).
pub fn left_out(place: isize, ids: Option<Vec<WidgetId>>) {
    LEFT_OUT.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|p| p.0 != place);
        if let Some(ids) = ids {
            l.push((place, ids));
        }
    });
}

/// No dock or bar has room for this widget.
pub fn no_room(id: WidgetId) -> bool {
    LEFT_OUT.with(|l| {
        let l = l.borrow();
        !l.is_empty() && l.iter().all(|p| p.1.contains(&id))
    })
}

/// Lays out both sides of widgets around the apps (centred on a `screen_w` wide screen) with
/// the clock and tray (`tray_w`, 0 for none) after the right side. When it doesn't all fit:
/// first the whole row slides along, then the widest widgets get narrower (down to their
/// narrowest), then widgets at the outer end of the longer side are left out. Returns both
/// sides and how far the apps move from the centre (negative: left).
pub fn fit(left: &[StripItem], right: &[StripItem], apps_w: f32, tray_w: f32, gap: f32, screen_w: f32) -> (Vec<Placed>, Vec<Placed>, f32) {
    let tray = if tray_w > 0.0 { gap + tray_w } else { 0.0 };
    let side = |items: &[StripItem], w: &dyn Fn(&StripItem) -> f32| items.iter().map(|i| w(i) + gap).sum::<f32>();
    let (mut left, mut right) = (left.to_vec(), right.to_vec());
    // Leave widgets out until even their narrowest fits.
    loop {
        let narrowest = side(&left, &|i| i.min) + apps_w + side(&right, &|i| i.min) + tray;
        if narrowest <= screen_w || (left.is_empty() && right.is_empty()) {
            break;
        }
        if side(&left, &|i| i.min) >= side(&right, &|i| i.min) && !left.is_empty() {
            left.pop();
        } else {
            right.pop();
        }
    }
    // Narrow the widest ones together, a level at a time, until the row fits.
    let mut widths: Vec<f32> = left.iter().chain(&right).map(|i| i.want.max(i.min)).collect();
    let mins: Vec<f32> = left.iter().chain(&right).map(|i| i.min).collect();
    let total = |w: &[f32]| w.iter().map(|w| w + gap).sum::<f32>() + apps_w + tray;
    let mut excess = total(&widths) - screen_w;
    while excess > 0.01 {
        let open: Vec<usize> = (0..widths.len()).filter(|&k| widths[k] > mins[k] + 0.01).collect();
        let Some(top) = open.iter().map(|&k| widths[k]).reduce(f32::max) else { break };
        let group: Vec<usize> = open.iter().copied().filter(|&k| widths[k] >= top - 0.01).collect();
        let next = open.iter().map(|&k| widths[k]).filter(|&w| w < top - 0.01).reduce(f32::max).unwrap_or(f32::NEG_INFINITY);
        let floor = group.iter().map(|&k| mins[k]).reduce(f32::max).unwrap_or(top);
        let step = (top - next).min(top - floor).min(excess / group.len() as f32);
        for &k in &group {
            widths[k] -= step;
        }
        excess -= step * group.len() as f32;
    }
    let place = |items: &[StripItem], widths: &[f32]| {
        let mut x = gap;
        items
            .iter()
            .zip(widths)
            .map(|(i, &w)| {
                let p = Placed { id: i.id, x, w };
                x += w + gap;
                p
            })
            .collect::<Vec<_>>()
    };
    let placed_l = place(&left, &widths[..left.len()]);
    let placed_r = place(&right, &widths[left.len()..]);
    // Slide the row back onto the screen.
    let l_w: f32 = placed_l.iter().map(|p| p.w + gap).sum();
    let r_w: f32 = placed_r.iter().map(|p| p.w + gap).sum::<f32>() + tray;
    let (left_edge, right_edge) = (screen_w / 2.0 - apps_w / 2.0 - l_w, screen_w / 2.0 + apps_w / 2.0 + r_w);
    let shift = if left_edge < 0.0 {
        -left_edge
    } else if right_edge > screen_w {
        screen_w - right_edge
    } else {
        0.0
    };
    (placed_l, placed_r, shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_beside_the_apps_share_the_room_there_is() {
        use WidgetId::{ClaudeUsage, CodexUsage, Music};
        let item = |id, want, min| StripItem { id, want, min };
        let two = [item(ClaudeUsage, 300.0, 130.0), item(CodexUsage, 280.0, 130.0)];
        // Room for both as they were made.
        assert_eq!(share(&two, None, 10.0, 600.0), [300.0, 280.0]);
        // The one being made wider keeps its width as long as the other can give way.
        assert_eq!(share(&two, Some(ClaudeUsage), 10.0, 500.0), [300.0, 180.0]);
        assert_eq!(share(&two, Some(ClaudeUsage), 10.0, 400.0), [250.0, 130.0]);
        // Otherwise the widest gives way first, and nobody goes under their narrowest.
        let v = share(&[two[0], two[1], item(Music, 100.0, 60.0)], None, 10.0, 500.0);
        assert!(v[2] == 100.0 && (v[0] - v[1]).abs() <= 1.0 && v.iter().sum::<f32>() <= 470.5, "{v:?}");
        assert_eq!(share(&two, None, 10.0, 100.0), [130.0, 130.0]);
    }

    #[test]
    fn a_widget_being_resized_counts_as_lately_resized() {
        mark_resizing();
        assert!(resized_at().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1)));
    }

    #[test]
    fn order_entries_round_trip() {
        let mut c = Config::default();
        c.widgets.weather = true;
        c.widgets.stocks = true;
        let want = vec![(Strip::Right, WidgetId::Weather), (Strip::Left, WidgetId::Music), (Strip::Right, WidgetId::Stocks)];
        c.widgets.widget_order = order_entries(&want);
        assert_eq!(c.widgets.widget_order[0], "right:weather");
        assert_eq!(order(&c), want);
    }

    #[test]
    fn order_default_is_music_left() {
        assert_eq!(order(&Config::default()), vec![(Strip::Left, WidgetId::Music)]);
    }

    #[test]
    fn order_skips_unknown_and_duplicates() {
        let mut c = Config::default();
        c.widgets.weather = true;
        c.widgets.widget_order = vec!["left:music".into(), "right:bogus".into(), "right:weather".into(), "left:weather".into()];
        assert_eq!(order(&c), vec![(Strip::Left, WidgetId::Music), (Strip::Right, WidgetId::Weather)]);
    }

    #[test]
    fn order_appends_newly_enabled_left() {
        let mut c = Config::default();
        c.widgets.stocks = true;
        assert_eq!(order(&c), vec![(Strip::Left, WidgetId::Music), (Strip::Left, WidgetId::Stocks)]);
    }

    fn item(id: WidgetId, want: f32, min: f32) -> StripItem {
        StripItem { id, want, min }
    }

    #[test]
    fn fit_everything_fits_centred() {
        let (l, r, shift) = fit(&[item(WidgetId::Music, 100.0, 50.0)], &[item(WidgetId::Weather, 80.0, 50.0)], 400.0, 150.0, 10.0, 2000.0);
        assert_eq!(shift, 0.0);
        assert_eq!((l[0].x, l[0].w, r[0].w), (10.0, 100.0, 80.0));
    }

    #[test]
    fn fit_shifts_before_shrinking() {
        let (l, _, shift) = fit(&[item(WidgetId::Music, 600.0, 100.0)], &[], 400.0, 0.0, 10.0, 1400.0);
        assert_eq!(shift, 110.0);
        assert_eq!(l[0].w, 600.0);
    }

    #[test]
    fn fit_shrinks_to_min() {
        let left = [item(WidgetId::Music, 500.0, 100.0), item(WidgetId::Weather, 300.0, 100.0)];
        let (l, _, _) = fit(&left, &[], 400.0, 0.0, 10.0, 1000.0);
        assert_eq!((l[0].w, l[1].w), (290.0, 290.0));
    }

    #[test]
    fn fit_hides_outer_last() {
        let left = [item(WidgetId::Music, 200.0, 150.0), item(WidgetId::Weather, 200.0, 150.0)];
        let (l, r, _) = fit(&left, &[item(WidgetId::Stocks, 200.0, 150.0)], 400.0, 0.0, 10.0, 750.0);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].id, WidgetId::Music);
        assert_eq!((l[0].w, r[0].w), (165.0, 165.0));
    }

    #[test]
    fn widths_scale_with_dpi() {
        assert_eq!(px(100.0, 1.25), 125.0);
    }

    #[test]
    fn order_drops_disabled() {
        let mut c = Config::default();
        c.widgets.now_playing = false;
        assert!(order(&c).is_empty());
    }

    #[test]
    fn moving_keeps_switched_off_widgets_in_their_places() {
        let saved: Vec<String> = ["left:music", "left:weather", "right:stocks", "right:steam"].iter().map(|s| s.to_string()).collect();
        // Weather and Steam are off; Stocks was moved before Music, on the left.
        let shown = vec![(Strip::Left, WidgetId::Stocks), (Strip::Left, WidgetId::Music)];
        assert_eq!(merge_order(&saved, &shown), vec!["left:stocks", "left:weather", "left:music", "right:steam"]);
        // A shown widget the saved list lacks goes at the end.
        let shown = vec![(Strip::Left, WidgetId::Music), (Strip::Right, WidgetId::Battery)];
        assert_eq!(merge_order(&saved[..2], &shown), vec!["left:music", "left:weather", "right:battery"]);
        // Hand-written spellings count as the same widget.
        let saved = vec!["left: MUSIC ".to_string(), "left:weather".to_string()];
        let shown = vec![(Strip::Right, WidgetId::Music)];
        assert_eq!(merge_order(&saved, &shown), vec!["right:music", "left:weather"]);
        // The same widget written twice keeps one place.
        let two = vec![(Strip::Left, WidgetId::Music), (Strip::Left, WidgetId::Stocks)];
        let dup = vec!["left: MUSIC ".to_string(), "left:music".to_string(), "left:weather".to_string(), "left:stocks".to_string()];
        assert_eq!(merge_order(&dup, &two), vec!["left:music", "left:weather", "left:stocks"]);
        let saved = vec!["left: MUSIC ".to_string(), "left:music".to_string(), "left:weather".to_string()];
        assert_eq!(merge_order(&saved, &shown), vec!["right:music", "left:weather"]);
    }

    #[test]
    fn every_widget_can_be_switched_on_and_off() {
        let mut c = Config::default();
        for id in WidgetId::ALL {
            set_enabled(&mut c, id, true);
            assert!(enabled(&c, id), "{} on", id.key());
            assert!(!id.title().is_empty());
            set_enabled(&mut c, id, false);
            assert!(!enabled(&c, id), "{} off", id.key());
        }
    }

    #[test]
    fn every_menu_option_reads_back_what_it_sets() {
        let mut c = Config::default();
        for id in WidgetId::ALL {
            for o in options(id).iter().copied() {
                match o {
                    Opt::Switch { key, .. } => {
                        for v in [true, false] {
                            set_flag(&mut c, key, v);
                            assert_eq!(flag(&c, key), Some(v), "{key}");
                        }
                    }
                    Opt::Choice { key, value, .. } => {
                        set_flag(&mut c, key, value);
                        assert_eq!(flag(&c, key), Some(value), "{key}");
                    }
                    Opt::Text { key, .. } => {
                        set_text(&mut c, key, "Tokyo");
                        assert_eq!(text(&c, key).as_deref(), Some("Tokyo"), "{key}");
                    }
                }
            }
        }
        // The weather's units and city, and what the resources widget shows, are there.
        let keys: Vec<&str> = options(WidgetId::Weather).iter().chain(options(WidgetId::Resources).iter()).map(Opt::key).collect();
        for k in ["weather_city", "weather_fahrenheit", "resources_cpu", "resources_memory", "resources_gpu", "resources_network"] {
            assert!(keys.contains(&k), "{k}");
        }
    }
}
