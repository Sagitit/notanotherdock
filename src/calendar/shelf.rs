//! The widgets in the notification center (with liquid glass): each a card of its own that can be
//! moved, resized, added and removed. Every card is its own layer, so moving them is the
//! compositor's work and nothing is drawn again. What's on them is drawn in `cards/tile.rs`.

use super::sheet::{Sheet, Spot};
use super::*;
use crate::cards::Pen;
use crate::cards::tile::{self, Agenda, Face, Facts, Kind, Month, Plan, SHADOW, Size, Tile};
use crate::config::Config;
use crate::widgets::{Widget, WidgetId};
use std::collections::HashMap;
use std::time::Instant;
use windows::Foundation::Numerics::Vector3;

/// What the notification center starts with.
pub(crate) const START: [&str; 5] = ["calendar-medium", "clock-small", "batteries-small", "weather-medium", "stocks-medium"];
/// How tall the words are that stand in for no widgets at all.
const NONE_H: f32 = 90.0;
/// A picked-up card is this much larger.
const LIFTED: f32 = 1.04;
/// How long a card or the gallery takes to go.
pub(super) const LEAVE_MS: u32 = 240;

/// What it's drawn with, and where the panel is in its window (pixels).
pub(super) struct At<'a> {
    pub gfx: &'a Gfx,
    pub dwrite: &'a IDWriteFactory,
    pub s: f32,
    pub dark: bool,
    pub base: (f32, f32),
    /// The window's size, and where the panel's lower end is (pixels).
    pub win: (f32, f32),
    pub foot: f32,
    /// How far above the window's lower edge the gallery ends (DIPs).
    pub under: f32,
    /// The widgets are glass, not colours of their own.
    pub glass: bool,
    /// What their glass is made of.
    pub shards: &'a std::cell::RefCell<crate::gfx::Shards>,
}

/// A number on its way to another.
#[derive(Clone, Copy)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    start: Instant,
}

impl Glide {
    pub fn still(at: f32) -> Glide {
        Glide { from: at, to: at, start: Instant::now() }
    }

    fn part(&self) -> f32 {
        let lasts = if crate::motion::reduced() { 1.0 } else { crate::motion::msf(320.0, crate::motion::Kind::Popup) };
        (self.start.elapsed().as_secs_f32() * 1000.0 / lasts.max(1.0)).min(1.0)
    }

    pub fn now(&self) -> f32 {
        lerp(self.from, self.to, ease_out(self.part()))
    }

    pub fn goal(&self) -> f32 {
        self.to
    }

    pub fn moving(&self) -> bool {
        self.from != self.to && self.part() < 1.0
    }

    pub fn send(&mut self, to: f32) {
        if to != self.to {
            *self = Glide { from: self.now(), to, start: Instant::now() };
        }
    }
}

/// A card on screen.
///
/// Everything on it follows one number, `size`: the card's own picture stretches to it (its corners
/// don't), what's on it is scaled evenly and stays in the middle, and the grip keeps to the corner.
struct Piece {
    holder: ContainerVisual,
    /// "Size", in pixels.
    size: CompositionPropertySet,
    /// The card, and what's on it with the clocks' hands.
    ground: Option<ContainerVisual>,
    /// The bent edge of a card of glass (see `bevel`).
    edge: Option<std::rc::Rc<crate::bevel::Edge>>,
    body: Option<ContainerVisual>,
    /// Those before them, fading out.
    last: Vec<Visual>,
    /// The mouse had its size: it's to go to its own again.
    loose: bool,
    /// Each clock's three hands.
    hands: Vec<SpriteVisual>,
    /// What's on it, to draw again while the weather's sky moves (see `cards::motion`).
    words: Option<SpriteVisual>,
    grip: SpriteVisual,
    badge: SpriteVisual,
    /// (The two flags: dark, and of glass.)
    shown: (Kind, Size, (bool, bool), u32),
    facts: Facts,
    clock: String,
}

/// What the mouse holds.
enum Held {
    /// A card, pressed but not moved yet.
    Card { id: u32, x: f32, y: f32 },
    Badge(u32),
    /// A card on its way somewhere: where on it it's held (DIPs), and where it came from in the
    /// window if that's the gallery.
    Drag { tile: Tile, grab: (f32, f32), from: Option<(f32, f32)>, x: f32, y: f32 },
    /// `now` and `goal`: where the card is and how large, and where it's following the mouse to
    /// (left, top, width, height in DIPs).
    Size { id: u32, x: f32, y: f32, was: Size, now: [f32; 4], goal: [f32; 4] },
    Sheet { spot: Spot, x: f32, y: f32 },
}

/// What a click asks for, done once the panel is let go of.
#[derive(Debug, PartialEq)]
pub(super) enum Ask {
    Nothing,
    /// Closes the panel and opens this.
    Open(&'static str),
    /// Closes the panel and does what a click on the widget does, or opens one of its rows.
    Click(WidgetId),
    Row(WidgetId, usize),
    /// A part of the widget was clicked (play, skip): the panel stays.
    Part(WidgetId, usize),
    /// Closes the panel and opens the widget's settings (None: the calendar's).
    Setup(Option<WidgetId>),
}

pub(super) struct Shelf {
    list: ContainerVisual,
    /// Above everything, for a card being dragged.
    over: ContainerVisual,
    /// Where a dragged card would go.
    slot: ContainerVisual,
    /// The gallery's place, under everything.
    under: ContainerVisual,
    pub tiles: Vec<Tile>,
    pieces: HashMap<u32, Piece>,
    next: u32,
    pub facts: Facts,
    readers: Vec<(WidgetId, Box<dyn Widget>)>,
    /// How tall the cards are together, and how far below their place they still are.
    pub high: Glide,
    pub lag: Glide,
    /// Where they start on the panel (DIPs, scrolled).
    pub top: f32,
    pub scroll: f32,
    pub scroll_to: f32,
    pub editing: bool,
    past: Vec<Vec<Tile>>,
    held: Option<Held>,
    gone: Vec<(VisualCollection, ContainerVisual, Instant)>,
    pub sheet: Option<Sheet>,
    /// The marks of edit mode (remove, add, resize), at one scale.
    /// A card being dragged is off the panel (on its way somewhere else).
    pub away: bool,
    /// The widgets were last laid out as glass.
    glass: bool,
    marks: Option<(u32, [CompositionSurfaceBrush; 3])>,
    /// The month a large calendar shows, away from this one.
    pub months: i32,
    turning: bool,
    ticked: Instant,
    /// The mark the mouse is on: whose, and whether it's the grip.
    hot: Option<(u32, bool)>,
}

/// How large (pixels) a picture `w` by `h` DIPs is, and how far in it starts: whole pixels, so what's
/// drawn stays sharp.
pub(super) fn extent(s: f32, [w, h, room]: [f32; 3]) -> (f32, f32, f32) {
    let r = (room * s).round();
    ((w * s).ceil() + 2.0 * r, (h * s).ceil() + 2.0 * r, r)
}

/// A picture `w` by `h` DIPs, drawn at `s` with `room` DIPs around it.
pub(super) fn picture(at: &At, s: f32, size: [f32; 3], draw: impl FnOnce(&Pen) -> Result<()>) -> Result<CompositionSurfaceBrush> {
    let (wide, high, room) = extent(s, size);
    let surface = at.gfx.new_surface(wide, high)?;
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        ctx.SetDpi(96.0, 96.0);
        ctx.SetTransform(&Matrix3x2::translation(off.x as f32 + room, off.y as f32 + room));
        ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        let pen = Pen { ctx: &ctx, dwrite: at.dwrite, s, dark: at.dark, accent: crate::settings::soft_accent(at.dark) };
        let done = draw(&pen);
        drawing.end()?;
        done?;
    }
    let brush = at.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    Ok(brush)
}

/// The size a card is at while pressed.
const PRESSED: f32 = 0.97;

/// How much of what's left to scroll goes in `dt` ms.
pub(super) fn nearer(dt: f32) -> f32 {
    1.0 - (-dt / 65.0).exp()
}

/// Sends a layer's place or size on a spring that carries on from wherever it is.
pub(super) fn spring(c: &Compositor, v: &Visual, prop: &str, to: Vector3) {
    let run = || -> Result<()> {
        let name = HSTRING::from(prop);
        if crate::motion::reduced() {
            v.StopAnimation(&name)?;
            return if prop == "Offset" { v.SetOffset(to) } else { v.SetScale(to) };
        }
        let a = c.CreateSpringVector3Animation()?;
        a.SetDampingRatio(0.84)?;
        a.SetPeriod(crate::gfx::ms(crate::motion::ms(62, crate::motion::Kind::Popup)))?;
        a.SetFinalValue(&crate::boxed::vector3(to))?;
        v.StartAnimation(&name, &a)
    };
    if run().is_err() {
        let _ = if prop == "Offset" { v.SetOffset(to) } else { v.SetScale(to) };
    }
}

/// Fades a layer from what it is to `to`.
pub(super) fn fade(c: &Compositor, v: &Visual, to: f32, ms: u32) {
    let run = || -> Result<()> {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(crate::gfx::ms(ms.max(1)))?;
        v.StartAnimation(h!("Opacity"), &a)
    };
    if run().is_err() {
        let _ = v.SetOpacity(to);
    }
}

/// This widget may be in the notification center: it isn't on the dock or in the top bar.
fn free(cfg: &Config, kind: Kind) -> bool {
    kind.widget().is_none_or(|w| !crate::widgets::enabled(cfg, w)) && !crate::widgets::on_desktop(cfg, kind)
}

/// The kinds there are to choose from.
pub(super) fn kinds(cfg: &Config) -> Vec<Kind> {
    Kind::ALL.into_iter().filter(|k| free(cfg, *k)).collect()
}

fn words(tiles: &[Tile]) -> Vec<String> {
    tiles.iter().map(Tile::words).collect()
}

pub(super) fn month(year: i32, m: u32) -> Month {
    let (t, one) = (today(), Date { y: year, m, d: 1 });
    let next = if m == 12 { Date { y: year + 1, m: 1, d: 1 } } else { Date { y: year, m: m + 1, d: 1 } };
    let (names, first) = (day_names(), first_weekday());
    Month {
        weekday: format(t, "dddd"),
        day: t.d,
        name: format(one, "MMMM"),
        title: format(one, "MMMM yyyy"),
        letters: (0..7).map(|i| names.get((first + i) % 7).cloned().unwrap_or_default()).collect(),
        starts: (weekday(one) + 7 - first) % 7,
        long: (days(next) - days(one)) as u32,
        today: ((t.y, t.m) == (year, m)).then_some(t.d),
    }
}

/// Whether times are written by a 24-hour clock here.
fn whole_day_clock() -> bool {
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(PCWSTR::null(), 0x23, Some(&mut buf)) };
    n > 1 && buf[0] == b'1' as u16
}

/// Today's events that aren't over, and tomorrow's.
fn agenda() -> Option<Agenda> {
    const COLORS: [crate::cards::Rgb; 5] = [(0.18, 0.48, 0.96), (0.88, 0.21, 0.17), (0.65, 0.25, 0.84), (0.15, 0.65, 0.27), (0.95, 0.55, 0.10)];
    let got = links::events()?;
    let t = unsafe { GetLocalTime() };
    let first = days(today()) * 1440;
    let now = first + t.wHour as i64 * 60 + t.wMinute as i64;
    let next = from_days(days(today()) + 1);
    let mut a = Agenda { next: (format(next, "dddd"), next.d), ..Default::default() };
    let events = match got {
        Ok(e) => e,
        Err(why) => return Some(Agenda { why: Some(why.into()), ..a }),
    };
    let whole = whole_day_clock();
    let on = |from: i64, now: i64| -> Vec<Plan> {
        let on_it = events.iter().filter(|e| e.start < from + 1440 && (e.end > from.max(now) || (e.start == e.end && e.start >= from.max(now))));
        on_it.map(|e| Plan {
            color: COLORS[e.link % COLORS.len()],
            title: if e.title.is_empty() { crate::lang::t("Busy").into() } else { e.title.clone() },
            // (One that goes on all through the day says no more than that.)
            time: if e.all_day || (e.start <= from && e.end >= from + 1440) { String::new() } else { events::span(e.start, e.end, whole) },
            place: e.place.clone(),
        }).collect()
    };
    (a.today, a.tomorrow) = (on(first, now), on(first + 1440, 0));
    // Whole days first, as they come.
    for list in [&mut a.today, &mut a.tomorrow] {
        list.sort_by_key(|p| !p.time.is_empty());
    }
    // (The other calendars' events are there: this never takes the place of one.)
    let failed = links::failed().len();
    if failed > 0 {
        a.failed = Some(crate::lang::plural(failed, "1 calendar failed|{n} calendars failed"));
    }
    Some(a)
}

pub(super) fn no_facts() -> Facts {
    Facts { shown: Month::default(), month: Month::default(), agenda: None, weather: Err(String::new()), quotes: Err(String::new()), rings: Err(String::new()), cities: Default::default(), other: Vec::new() }
}

pub(super) type Readers = Vec<(WidgetId, Box<dyn Widget>)>;

/// Brings `facts` up to date for cards of the `wanted` kinds. `months`: how far from this month a
/// large calendar is turned.
pub(super) fn read_facts(facts: &mut Facts, readers: &mut Readers, cfg: &Config, wanted: &[Kind], months: i32, seen: bool) {
    use crate::cards::Card;
    use crate::menu::Entry;
    readers.retain(|(id, _)| wanted.iter().any(|k| k.widget() == Some(*id)));
    for id in wanted.iter().filter_map(|k| k.widget()) {
        if !readers.iter().any(|r| r.0 == id) {
            readers.extend(crate::widgets::make(id).map(|w| (id, w)));
        }
    }
    if wanted.contains(&Kind::Clock) {
        facts.cities = super::cities::set(&cfg.widgets);
    }
    if wanted.contains(&Kind::Calendar) {
        let t = today();
        let m = t.y * 12 + t.m as i32 - 1 + months;
        facts.month = month(t.y, t.m);
        facts.shown = month(m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
        links::keep(&cfg.widgets.calendar_links, seen);
        facts.agenda = agenda();
    }
    for (id, w) in readers {
        w.update(&cfg.widgets);
        let setup = w.brief().setup;
        let (entries, _) = w.details();
        let why = entries.iter().rev().find_map(|e| match e {
            Entry::Label(l) => Some(l.clone()),
            _ => None,
        });
        // (The downloads are a list of rows: each is made a card of its own.)
        let cards: Vec<Card> = entries.into_iter().filter_map(|e| match e {
            Entry::Card { card, .. } => Some(card),
            Entry::Rich { pic, badge, title, detail, frac, .. } => Some(Card::Song { pic, badge, title, artist: detail, at: frac.map(|f| (f, String::new(), String::new())) }),
            _ => None,
        }).collect();
        let why = |setting: &str| if setup { setting.to_string() } else { why.clone().unwrap_or_else(|| crate::lang::t("Loading\u{2026}").into()) };
        match id {
            WidgetId::Weather => facts.weather = cards.into_iter().find_map(|c| if let Card::Weather(w) = c { Some(w) } else { None }).ok_or_else(|| why(crate::lang::t("Choose a city in Settings"))),
            WidgetId::Stocks => facts.quotes = if cards.is_empty() { Err(why(crate::lang::t("Add stocks in Settings"))) } else { Ok(cards) },
            WidgetId::Battery => {
                let mut rings: Vec<_> = cards.into_iter().flat_map(|c| if let Card::Rings(r) = c { r } else { Vec::new() }).collect();
                // (A card shows levels: a device that shares none is only named in the panel.)
                let all = rings.len();
                rings.retain(|r| r.value != crate::lang::t(crate::widgets::battery::NO_LEVEL));
                facts.rings = if !rings.is_empty() { Ok(rings) } else if all > 0 { Err(crate::lang::t("No battery levels yet").into()) } else { Err(why("")) };
            }
            _ => {
                let Some(kind) = Kind::ALL.into_iter().find(|k| k.widget() == Some(*id)) else { continue };
                // (With nothing on, the music widget still hands over a song without a name.)
                let idle = *id == WidgetId::Music && matches!(cards.first(), Some(Card::Song { title, .. }) if title.is_empty());
                let got = if !cards.is_empty() && !idle {
                    Ok(cards)
                } else {
                    Err(match id {
                        WidgetId::Music => crate::lang::t("Nothing playing").to_string(),
                        WidgetId::Steam => crate::lang::t("Nothing downloading").to_string(),
                        _ => why(crate::lang::t("Set it up in Settings")),
                    })
                };
                facts.other.retain(|o| o.0 != kind);
                facts.other.push((kind, got));
            }
        }
    }
}

/// Whether a card of this kind looks the same with either.
fn same(kind: Kind, a: &Facts, b: &Facts) -> bool {
    match kind {
        Kind::Calendar => (&a.shown, &a.month, &a.agenda) == (&b.shown, &b.month, &b.agenda),
        Kind::Clock => a.cities == b.cities,
        Kind::Weather => a.weather == b.weather,
        Kind::Stocks => a.quotes == b.quotes,
        Kind::Batteries => a.rings == b.rings,
        _ => a.other_of(kind) == b.other_of(kind),
    }
}

impl Shelf {
    pub fn new(gfx: &Gfx, panel: &ContainerVisual) -> Result<Shelf> {
        let c = &gfx.compositor;
        let (list, over, slot, under) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        panel.Children()?.InsertAtTop(&list)?;
        gfx.root.Children()?.InsertAtTop(&over)?;
        gfx.root.Children()?.InsertAtBottom(&under)?;
        list.Children()?.InsertAtBottom(&slot)?;
        slot.SetIsVisible(false)?;
        Ok(Shelf {
            list, over, slot, under,
            tiles: Vec::new(), pieces: HashMap::new(), next: 0,
            facts: no_facts(), readers: Vec::new(),
            high: Glide::still(NONE_H), lag: Glide::still(0.0), top: 0.0, scroll: 0.0, scroll_to: 0.0,
            editing: false, past: Vec::new(), held: None, gone: Vec::new(), sheet: None, marks: None, away: false, glass: false, months: 0, turning: false, ticked: Instant::now(), hot: None,
        })
    }

    pub fn show(&self, on: bool) {
        for v in [&self.list, &self.over, &self.under] {
            let _ = v.SetIsVisible(on);
        }
    }

    /// Takes the list from the settings (unless it's being changed here), reads what the cards
    /// show, and lays them out. `seen`: it's open. True if this is the first time there is a list to keep.
    pub fn ready(&mut self, at: &At, cfg: &Config, now: bool, seen: bool) -> bool {
        let first = cfg.widgets.center_widgets.is_none();
        if !self.editing && self.held.is_none() {
            let saved = cfg.widgets.center_widgets.clone().unwrap_or_else(|| START.iter().map(|w| w.to_string()).collect());
            let list: Vec<Tile> = saved.iter().filter_map(|w| Tile::read(w, 0)).filter(|t| free(cfg, t.kind)).collect();
            if words(&list) != words(&self.tiles) {
                self.tiles = list.into_iter().map(|t| Tile { id: self.id(), ..t }).collect();
                self.past.clear();
            }
        }
        self.read(cfg, seen);
        self.lay(at, now);
        // (Colour or glass was just chosen: the gallery too.)
        if std::mem::replace(&mut self.glass, at.glass) != at.glass {
            self.fill_sheet(at, cfg);
        }
        first
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    /// Reads what the cards show from the same places as the dock's own widgets.
    fn read(&mut self, cfg: &Config, seen: bool) {
        let wanted: Vec<Kind> = if self.sheet.is_some() { kinds(cfg) } else { self.tiles.iter().map(|t| t.kind).collect() };
        read_facts(&mut self.facts, &mut self.readers, cfg, &wanted, self.months, seen);
    }

    /// The cards' top left corner in the window (pixels).
    fn origin(&self, at: &At) -> (f32, f32) {
        (at.base.0 + SIDE * at.s, at.base.1 + self.top * at.s)
    }

    /// Puts the layer the cards are on where the panel has room for it.
    pub fn stand(&self, s: f32, top: f32) {
        let _ = self.list.SetOffset(v3(SIDE * s, (top * s).round(), 0.0));
    }

    /// The notifications above got `by` DIPs shorter (or taller): the cards follow.
    pub fn pushed(&mut self, by: f32) {
        self.lag = Glide { from: self.lag.now() + by, to: 0.0, start: Instant::now() };
    }

    /// The dock doesn't look like this now: nothing is read for it.
    pub fn rest(&mut self) {
        self.readers.clear();
    }

    fn dragged(&self) -> Option<Tile> {
        match &self.held {
            Some(Held::Drag { tile, .. }) => Some(*tile),
            _ => None,
        }
    }

    pub(super) fn carried_id(&self) -> Option<u32> {
        self.dragged().map(|t| t.id)
    }

    /// The card being dragged: its kind and size.
    pub(super) fn carried(&self) -> Option<(Kind, Size)> {
        self.dragged().map(|t| (t.kind, t.size))
    }

    /// Whether the dragged card is all inside a window `wide` by `high`: past an edge of the
    /// panel's window it would be cut off there.
    pub(super) fn carried_within(&self, s: f32, wide: f32, high: f32) -> bool {
        let Some(Held::Drag { tile, grab, x, y, .. }) = &self.held else { return true };
        let (w, h) = tile.size.dips();
        let (l, t) = (x - grab.0 * s, y - grab.1 * s);
        l >= 0.0 && t >= 0.0 && l + w * s <= wide && t + h * s <= high
    }

    /// Hides the panel's own dragged card while a window of its own shows it, or shows it again.
    pub(super) fn show_carried(&self, on: bool) {
        if let Some(p) = self.dragged().and_then(|t| self.pieces.get(&t.id)) {
            let _ = p.holder.SetOpacity(if on { 1.0 } else { 0.0 });
        }
    }

    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// The card whose corner is held.
    fn sizing(&self) -> Option<u32> {
        match self.held {
            Some(Held::Size { id, .. }) => Some(id),
            _ => None,
        }
    }

    /// The pointer for what the mouse is on, if it isn't the usual arrow.
    pub fn pointer(&self) -> Option<PCWSTR> {
        let id = self.sizing().or(self.hot.filter(|h| h.1).map(|h| h.0))?;
        let kind = self.tiles.iter().find(|t| t.id == id)?.kind;
        // (Some only get wider.)
        Some(if kind.sizes().iter().all(|s| s.dips().1 == Size::Small.dips().1) { IDC_SIZEWE } else { IDC_SIZENWSE })
    }

    /// Whether a spot on a card (DIPs) is on its remove mark or its grip.
    fn mark_at(&self, t: &Tile, u: f32, v: f32) -> Option<bool> {
        let (w, h) = t.size.dips();
        if !self.editing {
            None
        } else if (u - 5.0).hypot(v - 5.0) < 17.0 {
            Some(false)
        } else {
            (t.kind.sizes().len() > 1 && u > w - 32.0 && v > h - 32.0).then_some(true)
        }
    }

    /// The marks answer the mouse: the one it's on grows, a held grip more, a pressed remove mark
    /// gives way. While a card is resized the other cards' marks step back.
    fn feel(&self, c: &Compositor) {
        if !self.editing {
            return;
        }
        let sizing = self.sizing();
        let pressed = if let Some(Held::Badge(id)) = self.held { Some(id) } else { None };
        for (id, p) in &self.pieces {
            let faint = sizing.is_some_and(|s| s != *id);
            for (v, grip) in [(&p.badge, false), (&p.grip, true)] {
                if grip && p.shown.0.sizes().len() < 2 {
                    continue;
                }
                let k = if grip && sizing == Some(*id) { 1.35 } else if !grip && pressed == Some(*id) { 0.85 } else if sizing.is_none() && self.hot == Some((*id, grip)) { 1.2 } else { 1.0 };
                if let Ok(v) = v.cast::<Visual>() {
                    spring(c, &v, "Scale", v3(k, k, 1.0));
                    fade(c, &v, if faint { 0.2 } else { 1.0 }, 140);
                }
            }
        }
    }

    /// The mouse is on this mark now (None: on none).
    pub fn point(&mut self, c: &Compositor, hot: Option<(u32, bool)>) {
        if self.hot != hot {
            self.hot = hot;
            self.feel(c);
        }
    }

    fn marks(&mut self, at: &At) -> Option<[CompositionSurfaceBrush; 3]> {
        let key = at.s.to_bits();
        if self.marks.as_ref().is_none_or(|m| m.0 != key) {
            let round = |add: bool, fill: crate::cards::Rgb, ink: crate::cards::Rgb| {
                picture(at, at.s, [24.0, 24.0, 4.0], |pen| {
                    for i in 0..4 {
                        pen.dot(12.0, 13.0, 12.0 + i as f32 * 0.9, &pen.brush((0.0, 0.0, 0.0), 0.09)?.cast()?);
                    }
                    pen.dot(12.0, 12.0, 12.0, &pen.brush(fill, 1.0)?.cast()?);
                    let ink = pen.brush(ink, 1.0)?.cast()?;
                    pen.fill(D2D_RECT_F { left: 6.6, top: 10.9, right: 17.4, bottom: 13.1 }, 1.1, &ink);
                    if add {
                        pen.fill(D2D_RECT_F { left: 10.9, top: 6.6, right: 13.1, bottom: 17.4 }, 1.1, &ink);
                    }
                    Ok(())
                })
            };
            let grip = picture(at, at.s, [40.0, 40.0, 0.0], |pen| {
                // An arc that follows the card's corner.
                unsafe {
                    let line = pen.ctx.GetFactory()?.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, miterLimit: 1.0, ..Default::default() }, None)?;
                    let shape = pen.ctx.GetFactory()?.CreatePathGeometry()?;
                    let sink = shape.Open()?;
                    let p = |x: f32, y: f32| D2D_POINT_2F { x: x * pen.s, y: y * pen.s };
                    sink.BeginFigure(p(34.0, 13.0), D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&D2D1_ARC_SEGMENT { point: p(13.0, 34.0), size: D2D_SIZE_F { width: 22.0 * pen.s, height: 22.0 * pen.s }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    sink.Close()?;
                    pen.ctx.DrawGeometry(&shape, &pen.brush((0.0, 0.0, 0.0), 0.4)?, 6.5 * pen.s, &line);
                    pen.ctx.DrawGeometry(&shape, &pen.brush((1.0, 1.0, 1.0), 1.0)?, 4.5 * pen.s, &line);
                }
                Ok(())
            });
            self.marks = Some((key, [round(false, (0.91, 0.905, 0.9), (0.2, 0.2, 0.2)).ok()?, round(true, (0.15, 0.65, 0.27), (1.0, 1.0, 1.0)).ok()?, grip.ok()?]));
        }
        self.marks.as_ref().map(|m| m.1.clone())
    }

    /// The gallery's mark for adding a widget.
    pub fn plus(&mut self, at: &At) -> Option<CompositionSurfaceBrush> {
        self.marks(at).map(|m| m[1].clone())
    }

    fn make(&mut self, at: &At, t: &Tile) -> Result<Piece> {
        let c = &at.gfx.compositor;
        let s = at.s;
        let holder = c.CreateContainerVisual()?;
        let marks = self.marks(at);
        let mark = |k: usize, side: f32| -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            if let Some(m) = &marks {
                v.SetBrush(&m[k])?;
            }
            v.SetSize(v2(side * s, side * s))?;
            v.SetCenterPoint(v3(side * s / 2.0, side * s / 2.0, 0.0))?;
            v.SetOpacity(0.0)?;
            Ok(v)
        };
        let (size, grip, badge) = (c.CreatePropertySet()?, mark(2, 40.0)?, mark(0, 32.0)?);
        size.InsertVector3(h!("Size"), extent_of(t.size, s))?;
        // 1 while it's carried, off the layer the others are on.
        size.InsertScalar(h!("Loose"), 0.0)?;
        follow(c, &grip.cast()?, "Offset", &format!("Vector3(z.Size.X - {0}, z.Size.Y - {0}, 0)", 35.0 * s), &size)?;
        badge.SetOffset(v3(-11.0 * s, -11.0 * s, 0.0))?;
        let kids = holder.Children()?;
        for v in [&grip, &badge] {
            kids.InsertAtTop(v)?;
        }
        let mut piece = Piece { holder, size, ground: None, edge: None, body: None, last: Vec::new(), loose: false, hands: Vec::new(), words: None, grip, badge, shown: (t.kind, t.size, (at.dark, at.glass), 0), facts: no_facts(), clock: String::new() };
        self.dress(at, &mut piece, t)?;
        if self.editing {
            mark_piece(c, &piece, t.kind, true);
        }
        Ok(piece)
    }

    /// How long (ms) until the next picture of the sky, where `usual` is how long it mostly takes.
    pub fn sky_pace(&self, usual: u32) -> u32 {
        self.facts.weather.as_ref().map_or(usual, |w| crate::cards::motion::pace(w.code, usual))
    }

    /// The next picture of the sky on a weather card.
    pub fn sky(&mut self, at: &At) {
        if self.facts.weather.is_err() || crate::cards::motion::now().is_none() {
            return;
        }
        for t in self.tiles.iter().filter(|t| t.kind == Kind::Weather) {
            let Some(words) = self.pieces.get(&t.id).and_then(|p| p.words.as_ref()) else { continue };
            let (w, h) = t.size.dips();
            let drawn = picture(at, at.s, [w, h, 0.0], |pen| tile::draw_contents(pen, &self.facts, t.kind, t.size, false, at.glass));
            let _ = drawn.and_then(|brush| words.SetBrush(&brush));
        }
    }

    /// Draws a card again if it would look different: the old picture gives way to the new.
    fn dress(&self, at: &At, p: &mut Piece, t: &Tile) -> Result<()> {
        let (c, s) = (&at.gfx.compositor, at.s);
        let look = (t.kind, t.size, (at.dark, at.glass), s.to_bits());
        let clock = if t.kind == Kind::Clock { tile::clock_words(t.size) } else { String::new() };
        if p.shown == look && same(t.kind, &p.facts, &self.facts) && p.clock == clock {
            return Ok(());
        }
        let fresh = p.shown.3 == 0;
        let (w, h) = t.size.dips();
        let kids = p.holder.Children()?;
        let ground: ContainerVisual = if at.glass {
            self.pane(at, p)?
        } else {
            // The card: its corners as they are, its middle stretched to the size it is now.
            let picture_of = picture(at, s, [w, h, SHADOW], |pen| tile::draw_ground(pen, &self.facts, t.kind, t.size))?;
            let (_, _, room) = extent(s, [w, h, SHADOW]);
            let nine = c.CreateNineGridBrush()?;
            nine.SetSource(&picture_of)?;
            nine.SetInsets(room + (tile::ROUND * s).ceil() + 2.0)?;
            let ground = c.CreateSpriteVisual()?;
            ground.SetBrush(&nine)?;
            ground.SetOffset(v3(-room, -room, 0.0))?;
            follow(c, &ground.cast()?, "Size", &format!("Vector2(z.Size.X + {0}, z.Size.Y + {0})", 2.0 * room), &p.size)?;
            ground.cast()?
        };
        // What's on it: as large as fits, in the middle, and never out of shape.
        let body = c.CreateContainerVisual()?;
        let words = c.CreateSpriteVisual()?;
        words.SetBrush(&picture(at, s, [w, h, 0.0], |pen| tile::draw_contents(pen, &self.facts, t.kind, t.size, false, at.glass))?)?;
        let (wide, high, _) = extent(s, [w, h, 0.0]);
        words.SetSize(v2(wide, high))?;
        body.Children()?.InsertAtTop(&words)?;
        let full = extent_of(t.size, s);
        let fits = format!("Min(z.Size.X / {}, z.Size.Y / {})", full.X, full.Y);
        follow(c, &body.cast()?, "Scale", &format!("Vector3({fits}, {fits}, 1)"), &p.size)?;
        follow(c, &body.cast()?, "Offset", &format!("Vector3((z.Size.X - {} * {fits}) / 2, (z.Size.Y - {} * {fits}) / 2, 0)", full.X, full.Y), &p.size)?;
        p.hands.clear();
        for f in tile::faces(t.kind, t.size) {
            for which in 0..3 {
                let hand = c.CreateSpriteVisual()?;
                let side = (2.0 * f.half * s).ceil();
                hand.SetBrush(&picture(at, s, [2.0 * f.half, 2.0 * f.half, 0.0], |pen| tile::hand(pen, which, f.half, tile::face_is_dark(&f)))?)?;
                hand.SetSize(v2(side, side))?;
                hand.SetOffset(v3((f.x - f.half) * s, (f.y - f.half) * s, 0.0))?;
                hand.SetCenterPoint(v3(f.half * s, f.half * s, 0.0))?;
                body.Children()?.InsertAtTop(&hand)?;
                p.hands.push(hand);
            }
        }
        turn(c, p, &tile::faces(t.kind, t.size), self.turning);
        // The old ones give way to them. (Those before are covered by now.)
        for v in p.last.drain(..) {
            // (One that won't go stays behind the new ones: no reason to leave the card half drawn.)
            let _ = kids.Remove(&v);
        }
        p.words = Some(words);
        kids.InsertBelow(&body, &p.grip)?;
        match p.body.replace(body.clone()) {
            Some(old) => {
                kids.InsertAbove(&ground, &old)?;
                kids.Remove(&old)?;
                kids.InsertAbove(&old, &ground)?;
                at.gfx.cross_fade(&old.cast()?, &[&body.cast()?])?;
                p.last.push(old.cast()?);
            }
            None => kids.InsertAtBottom(&ground)?,
        }
        if let Some(old) = p.ground.replace(ground.clone()) {
            at.gfx.cross_fade(&old.cast()?, &[&ground.cast()?])?;
            p.last.push(old.cast()?);
        }
        if fresh || p.shown.3 != look.3 {
            p.size.StopAnimation(h!("Size"))?;
            p.size.InsertVector3(h!("Size"), full)?;
        } else if p.shown.1 != t.size && self.sizing() != Some(t.id) {
            to_size(c, p, full);
        }
        (p.shown, p.facts, p.clock) = (look, self.facts.clone(), clock);
        Ok(())
    }

    /// A card's own piece of glass, which goes and stretches with it. Frosted as much as the
    /// notifications above, so it reads over anything.
    fn pane(&self, at: &At, p: &mut Piece) -> Result<ContainerVisual> {
        let panel: CompositionObject = self.list.Parent()?.cast()?;
        let (list, holder, size): (CompositionObject, CompositionObject, CompositionObject) = (self.list.cast()?, p.holder.cast()?, p.size.cast()?);
        let on = |axis: &str| format!("(1.0 - z.Loose) * (p.Offset.{axis} + l.Offset.{axis}) + h.Offset.{axis}");
        let (glass, edge) = at.shards.borrow().follower(at.gfx, tile::ROUND * at.s, super::soft::card_tint(at.dark), [&on("X"), &on("Y")], &[("p", &panel), ("l", &list), ("h", &holder), ("z", &size)])?;
        follow(&at.gfx.compositor, &glass.cast()?, "Size", "Vector2(z.Size.X, z.Size.Y)", &p.size)?;
        p.edge = edge;
        Ok(glass)
    }

    /// The clocks go, or stand still while nobody sees them.
    pub fn run(&mut self, c: &Compositor, on: bool) {
        self.turning = on;
        for p in self.pieces.values() {
            turn(c, p, &tile::faces(p.shown.0, p.shown.1), on);
        }
    }

    /// Every card to its place (`now`: straight there), new ones in and old ones out.
    pub fn lay(&mut self, at: &At, now: bool) {
        let c = &at.gfx.compositor;
        let s = at.s;
        let dragged = self.dragged();
        let (spots, high) = tile::pack(self.tiles.iter().map(|t| t.size));
        let kept: Vec<u32> = self.tiles.iter().chain(&dragged).map(|t| t.id).collect();
        let out: Vec<u32> = self.pieces.keys().copied().filter(|id| !kept.contains(id)).collect();
        for id in out {
            if let Some(p) = self.pieces.remove(&id) {
                if now { let _ = self.list.Children().and_then(|k| k.Remove(&p.holder)); } else { self.leave(c, p.holder, true); }
            }
        }
        let mut hole = None;
        for (t, (x, y)) in self.tiles.clone().into_iter().zip(spots) {
            let made = self.pieces.remove(&t.id);
            let new = made.is_none();
            let Ok(mut p) = made.map_or_else(|| self.make(at, &t), Ok) else { continue };
            if let Err(e) = self.dress(at, &mut p, &t) {
                crate::health::log(&format!("a widget couldn't be drawn: {}", e.message()));
            }
            let to = v3((x * s).round(), (y * s).round(), 0.0);
            let sized = self.sizing() == Some(t.id);
            if !sized && std::mem::take(&mut p.loose) {
                to_size(c, &p, extent_of(t.size, s));
            }
            if sized && !now {
                // It follows the mouse; this is where it'll be once let go of.
                hole = Some((to, t.size));
            } else if dragged.is_some_and(|d| d.id == t.id) {
                hole = Some((to, t.size));
            } else if new || now {
                let _ = p.holder.StopAnimation(h!("Offset"));
                let _ = p.holder.SetOffset(to);
                if new {
                    let _ = self.list.Children().and_then(|k| k.InsertAtTop(&p.holder));
                    if !now {
                        let (w, h) = t.size.dips();
                        let _ = p.holder.SetCenterPoint(v3(w * s / 2.0, h * s / 2.0, 0.0));
                        let _ = p.holder.SetScale(v3(0.6, 0.6, 1.0));
                        let _ = p.holder.SetOpacity(0.0);
                        if let Ok(v) = p.holder.cast() {
                            spring(c, &v, "Scale", v3(1.0, 1.0, 1.0));
                            fade(c, &v, 1.0, 180);
                        }
                    }
                }
            } else if let Ok(v) = p.holder.cast() {
                spring(c, &v, "Offset", to);
            }
            self.pieces.insert(t.id, p);
        }
        self.show_slot(at, hole);
        let high = if self.tiles.is_empty() { NONE_H } else { high };
        if now { self.high = Glide::still(high) } else { self.high.send(high) }
    }

    /// The place a dragged card would take, faint.
    fn show_slot(&self, at: &At, hole: Option<(Vector3, Size)>) {
        let run = || -> Result<()> {
            let Some((to, size)) = hole else { return self.slot.SetIsVisible(false) };
            let (c, s) = (&at.gfx.compositor, at.s);
            let kids = self.slot.Children()?;
            if kids.Count()? == 0 {
                for (line, a) in [(None, 0.15), (Some((s.max(1.0), Color { A: 255, R: 255, G: 255, B: 255 })), 0.25)] {
                    let v = c.CreateSpriteVisual()?;
                    v.SetBrush(&at.gfx.rounded_brush(tile::ROUND * s, line)?)?;
                    v.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                    v.SetOpacity(a)?;
                    kids.InsertAtTop(&v)?;
                }
            }
            let (w, h) = size.dips();
            self.slot.SetSize(v2(w * s, h * s))?;
            if self.slot.IsVisible()? {
                spring(c, &self.slot.cast()?, "Offset", to);
            } else {
                self.slot.StopAnimation(h!("Offset"))?;
                self.slot.SetOffset(to)?;
                self.slot.SetIsVisible(true)?;
            }
            Ok(())
        };
        let _ = run();
    }

    /// A layer shrinks away (or just fades), and is let go once it's out of sight.
    fn leave(&mut self, c: &Compositor, v: ContainerVisual, small: bool) {
        if let Ok(v) = v.cast::<Visual>() {
            if small {
                spring(c, &v, "Scale", v3(0.6, 0.6, 1.0));
            }
            fade(c, &v, 0.0, LEAVE_MS - 60);
        }
        if let Some(on) = v.Parent().ok().and_then(|p| p.Children().ok()) {
            self.gone.push((on, v, Instant::now()));
        }
    }

    fn save(&self, hwnd: HWND) {
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_KEEP, WPARAM(0), LPARAM(0));
        }
    }

    pub fn words(&self) -> Vec<String> {
        words(&self.tiles)
    }

    /// Changes the list, in a way that can be taken back.
    fn change(&mut self, at: &At, edit: impl FnOnce(&mut Self)) {
        self.past.push(self.tiles.clone());
        edit(self);
        self.lay(at, false);
        self.save(at.gfx.hwnd);
    }

    pub fn undo(&mut self, at: &At) {
        if self.held.is_none() {
            if let Some(was) = self.past.pop() {
                self.tiles = was;
                self.lay(at, false);
                self.save(at.gfx.hwnd);
            }
        }
    }

    pub fn remove(&mut self, at: &At, id: u32) {
        self.change(at, |b| b.tiles.retain(|t| t.id != id));
    }

    /// A card moved to the dock or the top bar: it goes, and can't be taken back from here.
    pub fn moved_away(&mut self, at: &At, id: u32) {
        self.remove(at, id);
        self.past.clear();
    }

    pub fn resize(&mut self, at: &At, id: u32, size: Size) {
        if self.tiles.iter().any(|t| t.id == id && t.size != size) {
            self.change(at, |b| b.set_size(id, size));
            self.reveal(at, id);
        }
    }

    fn set_size(&mut self, id: u32, size: Size) {
        for t in self.tiles.iter_mut().filter(|t| t.id == id) {
            t.size = size;
        }
    }

    pub fn add(&mut self, at: &At, kind: Kind, size: Size) {
        let id = self.id();
        self.change(at, |b| b.tiles.push(Tile { id, kind, size }));
        self.reveal(at, id);
    }

    /// Scrolls to where this card is whole.
    fn reveal(&mut self, at: &At, id: u32) {
        let Some(i) = self.tiles.iter().position(|t| t.id == id) else { return };
        let (_, y) = tile::pack(self.tiles.iter().map(|t| t.size)).0[i];
        let top = self.top + self.scroll + y;
        let bottom = top + self.tiles[i].size.dips().1 + 14.0;
        let view = (at.foot - at.base.1) / at.s;
        self.scroll_to = self.scroll_to.max(bottom - view).min(top - 10.0).max(0.0);
    }

    pub fn edit(&mut self, at: &At, cfg: &Config, on: bool) {
        if self.editing == on {
            return;
        }
        self.editing = on;
        self.hot = None;
        let c = &at.gfx.compositor;
        for p in self.pieces.values() {
            mark_piece(c, p, p.shown.0, on);
        }
        if on {
            self.sheet = Sheet::new(at, &self.under).map_err(|e| crate::health::log(&format!("the widget gallery couldn't open: {}", e.message()))).ok();
            self.read(cfg, true);
            self.fill_sheet(at, cfg);
        } else if let Some(sheet) = self.sheet.take() {
            sheet.slide(at, false);
            if let Ok(on) = self.under.Children() {
                self.gone.push((on, sheet.panel, Instant::now()));
            }
        }
    }

    pub fn fill_sheet(&mut self, at: &At, cfg: &Config) {
        let plus = self.plus(at);
        if let Some(sheet) = &mut self.sheet {
            let kinds = kinds(cfg);
            // (Says why some aren't offered.)
            sheet.note = (kinds.len() < Kind::ALL.len()).then(|| if cfg.bar() { crate::lang::t("Widgets in the top bar aren't listed here.") } else { crate::lang::t("Widgets in the dock aren't listed here.") });
            if let Err(e) = sheet.fill(at, &self.facts, &kinds, plus) {
                crate::health::log(&format!("the widget gallery couldn't be drawn: {}", e.message()));
            }
        }
    }

    /// The panel closed: nothing is held or edited any more.
    pub fn close(&mut self, at: &At, cfg: &Config) {
        self.cancel(at);
        self.edit(at, cfg, false);
        self.months = 0;
        self.run(&at.gfx.compositor, false);
    }

    /// One frame. True while something is still on its way.
    pub fn tick(&mut self, at: &At, most: f32) -> bool {
        // (Equally fast on every display.)
        let dt = (std::mem::replace(&mut self.ticked, Instant::now()).elapsed().as_secs_f32() * 1000.0).clamp(1.0, 34.0);
        self.gone.retain(|(on, v, since)| {
            let there = since.elapsed().as_millis() < LEAVE_MS as u128 + 60;
            if !there {
                let _ = on.Remove(v);
            }
            there
        });
        if let Some(Held::Drag { x, y, .. }) = self.held {
            // Near an end of the panel, what's beyond it comes closer.
            let near = 46.0 * at.s;
            let step = if y > at.foot - near { 0.55 * dt } else if y < at.base.1 + near * 0.6 { -0.55 * dt } else { 0.0 };
            if step != 0.0 && x > at.base.0 && most > 0.0 {
                self.scroll_to += step;
                self.drag_to(at, x, y);
            }
        }
        if let Some(Held::Size { id, now, goal, .. }) = &mut self.held {
            // Close behind the mouse, and smoothly to another row.
            let k = if crate::motion::reduced() { 1.0 } else { 1.0 - (-dt / 28.0).exp() };
            for (n, g) in now.iter_mut().zip(*goal) {
                *n = if (g - *n).abs() < 0.05 { g } else { *n + (g - *n) * k };
            }
            if let Some(p) = self.pieces.get_mut(id) {
                let [x, y, w, h] = now.map(|v| v * at.s);
                p.loose = true;
                for (on, name) in [(p.holder.cast::<CompositionObject>(), h!("Offset")), (p.size.cast(), h!("Size"))] {
                    let _ = on.and_then(|o| o.StopAnimation(name));
                }
                let _ = p.holder.SetOffset(v3(x, y, 0.0));
                let _ = p.size.InsertVector3(h!("Size"), v3(w, h, 0.0));
            }
        }
        self.scroll_to = self.scroll_to.clamp(0.0, most);
        let left = self.scroll_to - self.scroll;
        self.scroll = if left.abs() < 0.3 || crate::motion::reduced() { self.scroll_to } else { self.scroll + left * nearer(dt) };
        let sheet = self.sheet.as_mut().is_some_and(|s| s.tick(at, dt));
        sheet || self.scroll != self.scroll_to || self.high.moving() || self.lag.moving() || !self.gone.is_empty() || self.dragged().is_some() || self.sizing().is_some()
    }

    /// The card at a spot in the window, and where on it (DIPs).
    fn card_at(&self, at: &At, x: f32, y: f32) -> Option<(Tile, f32, f32)> {
        let (ox, oy) = self.origin(at);
        let (x, y) = ((x - ox) / at.s, (y - oy) / at.s);
        let spots = tile::pack(self.tiles.iter().map(|t| t.size)).0;
        let out = if self.editing { 7.0 } else { 0.0 };
        // (Of two that nearly touch, the one it's really on.)
        let found = |out: f32| self.tiles.iter().zip(&spots).find_map(|(t, (l, u))| {
            let (w, h) = t.size.dips();
            (x >= l - out && x < l + w + out && y >= u - out && y < u + h + out).then_some((*t, x - l, y - u))
        });
        found(0.0).or_else(|| found(out))
    }

    /// Every card, where it is in the window (pixels), in reading order.
    pub(super) fn places(&self, at: &At) -> Vec<(Tile, D2D_RECT_F)> {
        let (ox, oy) = self.origin(at);
        let spots = tile::pack(self.tiles.iter().map(|t| t.size)).0;
        let mut all: Vec<(Tile, D2D_RECT_F)> = self.tiles.iter().zip(spots).map(|(t, (l, u))| {
            let (w, h) = t.size.dips();
            let (left, top) = (ox + l * at.s, oy + u * at.s);
            (*t, D2D_RECT_F { left, top, right: left + w * at.s, bottom: top + h * at.s })
        }).collect();
        all.sort_by_key(|x| (x.1.top as i32, x.1.left as i32));
        all
    }

    /// What Enter on card `id` asks for: a click on it (a player: play or pause).
    pub(super) fn pressed(&mut self, at: &At, cfg: &Config, id: u32) -> Ask {
        let Some(t) = self.tiles.iter().copied().find(|t| t.id == id) else { return Ask::Nothing };
        if t.kind == Kind::Music {
            return Ask::Part(WidgetId::Music, 2);
        }
        let (w, _) = t.size.dips();
        self.click(at, cfg, t, w / 2.0, 24.0)
    }

    /// Moves card `id` one place on or back.
    pub(super) fn shift_card(&mut self, at: &At, id: u32, by: i32) {
        let Some(i) = self.tiles.iter().position(|t| t.id == id) else { return };
        let j = (i as i32 + by).clamp(0, self.tiles.len() as i32 - 1) as usize;
        if i != j {
            self.past.push(self.tiles.clone());
            self.tiles.swap(i, j);
            self.save(at.gfx.hwnd);
            self.lay(at, false);
        }
    }

    /// The mouse is on something of the widgets' here.
    pub fn holds(&self, at: &At, x: f32, y: f32) -> bool {
        self.held.is_some() || self.editing || self.card_at(at, x, y).is_some()
    }

    /// The button went down. True if it was on something of the widgets'.
    pub fn press(&mut self, at: &At, x: f32, y: f32) -> bool {
        if let Some(spot) = self.sheet.as_ref().and_then(|s| s.spot(at, x, y)) {
            self.held = Some(Held::Sheet { spot, x, y });
            return true;
        }
        let Some((t, u, v)) = self.card_at(at, x, y) else { return false };
        self.held = Some(match self.mark_at(&t, u, v) {
            Some(false) => Held::Badge(t.id),
            Some(true) => {
                self.past.push(self.tiles.clone());
                let (w, h) = t.size.dips();
                let (l, top) = self.spot_of(t.id).unwrap_or_default();
                // Over the others, which it may grow across before they make way.
                if let (Some(p), Ok(kids)) = (self.pieces.get(&t.id), self.list.Children()) {
                    let _ = kids.Remove(&p.holder).and_then(|_| kids.InsertAtTop(&p.holder));
                }
                Held::Size { id: t.id, x, y, was: t.size, now: [l, top, w, h], goal: [l, top, w, h] }
            }
            None => Held::Card { id: t.id, x, y },
        });
        if let Some(Held::Card { id, .. }) = self.held {
            self.give(&at.gfx.compositor, at.s, id, true);
        }
        self.feel(&at.gfx.compositor);
        if self.sizing().is_some() {
            self.lay(at, false);
        }
        true
    }

    /// A card pressed gives a little, and comes back when let go.
    fn give(&self, c: &Compositor, s: f32, id: u32, down: bool) {
        let (Some(p), Some(t)) = (self.pieces.get(&id), self.tiles.iter().find(|t| t.id == id)) else { return };
        let (w, h) = t.size.dips();
        let _ = p.holder.SetCenterPoint(v3(w * s / 2.0, h * s / 2.0, 0.0));
        let k = if down { PRESSED } else { 1.0 };
        if let Ok(v) = p.holder.cast() {
            spring(c, &v, "Scale", v3(k, k, 1.0));
        }
    }

    /// Where a card's place is among the others (DIPs).
    fn spot_of(&self, id: u32) -> Option<(f32, f32)> {
        let i = self.tiles.iter().position(|t| t.id == id)?;
        tile::pack(self.tiles.iter().map(|t| t.size)).0.get(i).copied()
    }

    /// The mouse moved. True if something here is held.
    pub fn moved(&mut self, at: &At, x: f32, y: f32) -> bool {
        let far = |x0: f32, y0: f32| (x - x0).hypot(y - y0) > 5.0 * at.s;
        match self.held {
            None => {
                let mut on_sheet = false;
                if let Some(sheet) = &mut self.sheet {
                    let spot = sheet.spot(at, x, y);
                    on_sheet = spot.is_some();
                    sheet.light(at, spot);
                }
                let on = if on_sheet || !self.editing { None } else { self.card_at(at, x, y) };
                self.point(&at.gfx.compositor, on.and_then(|(t, u, v)| Some((t.id, self.mark_at(&t, u, v)?))));
                return false;
            }
            Some(Held::Card { id, x: x0, y: y0 }) if far(x0, y0) => {
                let (ox, oy) = self.origin(at);
                let Some(i) = self.tiles.iter().position(|t| t.id == id) else { return true };
                let spot = tile::pack(self.tiles.iter().map(|t| t.size)).0[i];
                self.lift(at, self.tiles[i], (ox + spot.0 * at.s, oy + spot.1 * at.s), 1.0, (x0, y0), false);
                self.drag_to(at, x, y);
            }
            Some(Held::Sheet { spot: Spot::Show(kind, size), x: x0, y: y0 }) if far(x0, y0) => {
                let Some(from) = self.sheet.as_ref().and_then(|s| s.place(at, kind, size)) else { return true };
                let t = Tile { id: self.id(), kind, size };
                self.lift(at, t, from, super::sheet::SMALL, (x0, y0), true);
                self.drag_to(at, x, y);
            }
            Some(Held::Drag { .. }) => self.drag_to(at, x, y),
            Some(Held::Size { id, x: x0, y: y0, was, .. }) => {
                let Some(t) = self.tiles.iter().find(|t| t.id == id).copied() else { return true };
                let (w, h) = was.dips();
                let (w, h) = (w + tile::pull(x - x0, room_right(at.gfx.hwnd, x0), at.s) / at.s, h + (y - y0) / at.s);
                let size = tile::nearest(t.kind, w, h, t.size);
                if size != t.size {
                    self.set_size(id, size);
                    self.lay(at, false);
                }
                let (w, h) = tile::within(t.kind, w, h);
                let spot = self.spot_of(id).unwrap_or_default();
                if let Some(Held::Size { goal, .. }) = &mut self.held {
                    // (One in the right column has room only to its left.)
                    *goal = [spot.0.min(tile::WIDE - w), spot.1, w, h];
                }
            }
            _ => {}
        }
        true
    }

    /// Picks a card up from where it is in the window (`k`: how large it is there).
    fn lift(&mut self, at: &At, t: Tile, from: (f32, f32), k: f32, press: (f32, f32), new: bool) {
        let c = &at.gfx.compositor;
        let s = at.s;
        let grab = ((press.0 - from.0) / k / s, (press.1 - from.1) / k / s);
        self.past.push(self.tiles.clone());
        let made = self.pieces.remove(&t.id);
        let Ok(p) = made.map_or_else(|| self.make(at, &t), Ok) else {
            self.held = None;
            return;
        };
        let run = || -> Result<()> {
            if let Ok(on) = p.holder.Parent() {
                on.Children()?.Remove(&p.holder)?;
            }
            p.holder.StopAnimation(h!("Offset"))?;
            p.size.InsertScalar(h!("Loose"), 1.0)?;
            p.holder.SetCenterPoint(v3(grab.0 * s, grab.1 * s, 0.0))?;
            p.holder.SetScale(v3(k, k, 1.0))?;
            self.over.Children()?.InsertAtTop(&p.holder)?;
            spring(c, &p.holder.cast()?, "Scale", v3(LIFTED, LIFTED, 1.0));
            Ok(())
        };
        let _ = run();
        self.pieces.insert(t.id, p);
        self.held = Some(Held::Drag { tile: t, grab, from: new.then_some(from), x: press.0, y: press.1 });
    }

    fn drag_to(&mut self, at: &At, px: f32, py: f32) {
        let Some(Held::Drag { tile, grab, from, x, y }) = &mut self.held else { return };
        (*x, *y) = (px, py);
        let (t, grab, new) = (*tile, *grab, from.is_some());
        let s = at.s;
        let (gx, gy) = (px - grab.0 * s, py - grab.1 * s);
        if let Some(p) = self.pieces.get(&t.id) {
            let _ = p.holder.SetOffset(v3(gx, gy, 0.0));
        }
        let (w, h) = t.size.dips();
        let (ox, oy) = self.origin(at);
        let middle = ((gx - ox) / s + w / 2.0, (gy - oy) / s + h / 2.0);
        let there = self.tiles.iter().any(|x| x.id == t.id);
        let before = words(&self.tiles).len();
        let ids = |l: &[Tile]| l.iter().map(|t| t.id).collect::<Vec<_>>();
        let was = ids(&self.tiles);
        if self.away && !new {
            // Carried off the panel: the others stay as they were, its place kept for it.
            if let Some(as_they_were) = self.past.last() {
                self.tiles = as_they_were.clone();
            }
        } else if !self.away && (!new || middle.0 > -20.0) {
            if !there {
                self.tiles.push(t);
            }
            self.tiles = tile::moved(&self.tiles, t.id, middle.0, middle.1);
        } else if there {
            self.tiles.retain(|x| x.id != t.id);
        }
        if was != ids(&self.tiles) || before != self.tiles.len() {
            self.lay(at, false);
        }
    }

    /// Lets a dragged card go: to its place, or away.
    fn drop_card(&mut self, at: &At, cancel: bool) {
        let Some(Held::Drag { tile: t, from, x, y, grab }) = self.held.take() else { return };
        let before = self.past.pop().unwrap_or_default();
        if cancel {
            self.tiles = before;
        } else if words(&before) != words(&self.tiles) || before.iter().map(|t| t.id).ne(self.tiles.iter().map(|t| t.id)) {
            self.past.push(before);
            self.save(at.gfx.hwnd);
        }
        let (c, s) = (&at.gfx.compositor, at.s);
        if self.tiles.iter().any(|x| x.id == t.id) {
            let (ox, oy) = self.origin(at);
            if let Some(p) = self.pieces.get(&t.id) {
                let run = || -> Result<()> {
                    self.over.Children()?.Remove(&p.holder)?;
                    p.holder.SetOffset(v3(x - grab.0 * s - ox, y - grab.1 * s - oy, 0.0))?;
                    self.list.Children()?.InsertAtTop(&p.holder)?;
                    p.size.InsertScalar(h!("Loose"), 0.0)?;
                    spring(c, &p.holder.cast()?, "Scale", v3(1.0, 1.0, 1.0));
                    Ok(())
                };
                let _ = run();
            }
        } else if let Some(p) = self.pieces.remove(&t.id) {
            // Back to the gallery it came from.
            if let (Some((l, u)), Ok(v)) = (from, p.holder.cast::<Visual>()) {
                let k = super::sheet::SMALL;
                spring(c, &v, "Offset", v3(l - grab.0 * s * (1.0 - k), u - grab.1 * s * (1.0 - k), 0.0));
                spring(c, &v, "Scale", v3(k, k, 1.0));
            }
            self.leave(c, p.holder, false);
        }
        self.lay(at, false);
    }

    /// Puts back what's held. True if something was.
    pub fn cancel(&mut self, at: &At) -> bool {
        match self.held {
            Some(Held::Drag { .. }) => self.drop_card(at, true),
            Some(Held::Size { .. }) => {
                self.held = None;
                self.tiles = self.past.pop().unwrap_or_default();
                self.lay(at, false);
                self.feel(&at.gfx.compositor);
            }
            Some(Held::Card { id, .. }) => {
                self.held = None;
                self.give(&at.gfx.compositor, at.s, id, false);
            }
            Some(_) => self.held = None,
            None => return false,
        }
        true
    }

    /// The button came up: what that asks for (None: nothing here was held).
    pub fn release(&mut self, at: &At, cfg: &Config, x: f32, y: f32) -> Option<Ask> {
        match &self.held {
            None => return None,
            Some(Held::Drag { .. }) => self.drop_card(at, false),
            Some(Held::Size { id, was, .. }) => {
                let (id, was) = (*id, *was);
                self.held = None;
                if self.tiles.iter().any(|t| t.id == id && t.size == was) {
                    self.past.pop();
                } else {
                    self.save(at.gfx.hwnd);
                    self.reveal(at, id);
                }
                // From wherever it is to its place and its size.
                self.lay(at, false);
                self.feel(&at.gfx.compositor);
            }
            Some(Held::Badge(id)) => {
                let id = *id;
                self.held = None;
                self.feel(&at.gfx.compositor);
                if self.card_at(at, x, y).is_some_and(|(t, u, v)| t.id == id && (u - 5.0).hypot(v - 5.0) < 17.0) {
                    self.remove(at, id);
                }
            }
            Some(Held::Sheet { spot, .. }) => {
                let spot = *spot;
                self.held = None;
                if self.sheet.as_ref().and_then(|s| s.spot(at, x, y)) != Some(spot) {
                    return Some(Ask::Nothing);
                }
                match spot {
                    Spot::Show(kind, size) => self.add(at, kind, size),
                    Spot::Done => self.edit(at, cfg, false),
                    Spot::Group(group) => {
                        if let Some(sheet) = &mut self.sheet {
                            (sheet.group, sheet.query) = (group, String::new());
                        }
                        self.fill_sheet(at, cfg);
                    }
                    Spot::Search | Spot::Nothing => {}
                }
            }
            Some(Held::Card { id, .. }) => {
                self.give(&at.gfx.compositor, at.s, *id, false);
                let id = *id;
                self.held = None;
                let card = self.card_at(at, x, y).filter(|(t, ..)| t.id == id && !self.editing);
                return Some(card.map_or(Ask::Nothing, |(t, u, v)| self.click(at, cfg, t, u, v)));
            }
        }
        Some(Ask::Nothing)
    }

    fn click(&mut self, at: &At, cfg: &Config, t: Tile, u: f32, v: f32) -> Ask {
        let row = |size: Size, n: usize| {
            let (rows, high) = tile::stock_rows(size);
            let i = if size == Size::Small { 0 } else { ((v - 17.0) / high).max(0.0) as usize };
            (i < rows.min(n)).then_some(i)
        };
        match t.kind {
            Kind::Calendar if self.facts.agenda.is_none() && t.size == Size::Large => {
                let on = tile::arrows().iter().position(|r| u >= r.left && u < r.right && v >= r.top && v < r.bottom);
                match on {
                    Some(i) => {
                        self.months += if i == 0 { -1 } else { 1 };
                        self.read(cfg, true);
                        self.lay(at, false);
                        Ask::Nothing
                    }
                    None => Ask::Setup(None),
                }
            }
            Kind::Calendar if self.facts.agenda.is_none() => Ask::Setup(None),
            Kind::Calendar => Ask::Open("outlookcal:"),
            Kind::Clock => Ask::Open("ms-clock:"),
            Kind::Weather if self.facts.weather.is_err() => Ask::Setup(t.kind.widget()),
            Kind::Weather => Ask::Click(WidgetId::Weather),
            Kind::Stocks => match &self.facts.quotes {
                Ok(q) => row(t.size, q.len()).map_or(Ask::Nothing, |i| Ask::Row(WidgetId::Stocks, i)),
                Err(_) => Ask::Setup(t.kind.widget()),
            },
            Kind::Batteries => Ask::Click(WidgetId::Battery),
            Kind::Music => Ask::Part(WidgetId::Music, tile::music_part(t.size, u, v)),
            Kind::Usage => Ask::Click(WidgetId::Resources),
            Kind::Downloads => Ask::Click(WidgetId::Steam),
            Kind::Codex => Ask::Click(WidgetId::CodexUsage),
            Kind::Claude => Ask::Click(WidgetId::ClaudeUsage),
        }
    }

    pub fn act(&mut self, ask: &Ask) {
        for (id, w) in &mut self.readers {
            match ask {
                Ask::Click(k) if k == id => w.click(0),
                Ask::Row(k, i) if k == id => w.picked(100 + i),
                Ask::Part(k, part) if k == id => w.click(*part),
                _ => {}
            }
        }
    }

    /// The card a right-click is on.
    pub fn tile_at(&self, at: &At, x: f32, y: f32) -> Option<Tile> {
        if self.sheet.as_ref().is_some_and(|s| s.spot(at, x, y).is_some()) {
            return None;
        }
        self.card_at(at, x, y).map(|c| c.0)
    }
}

/// A card's size in whole pixels.
fn extent_of(size: Size, s: f32) -> Vector3 {
    let (w, h) = size.dips();
    v3((w * s).round(), (h * s).round(), 0.0)
}

/// `prop` of a layer is always what `expr` makes of a card's size (`z.Size`).
fn follow(c: &Compositor, v: &Visual, prop: &str, expr: &str, size: &CompositionPropertySet) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    ex.SetReferenceParameter(h!("z"), size)?;
    v.StartAnimation(&HSTRING::from(prop), &ex)
}

/// A card goes to another size on a spring, from whatever it is now.
fn to_size(c: &Compositor, p: &Piece, to: Vector3) {
    let run = || -> Result<()> {
        if crate::motion::reduced() {
            p.size.StopAnimation(h!("Size"))?;
            return p.size.InsertVector3(h!("Size"), to);
        }
        let a = c.CreateSpringVector3Animation()?;
        a.SetDampingRatio(0.84)?;
        a.SetPeriod(crate::gfx::ms(crate::motion::ms(62, crate::motion::Kind::Popup)))?;
        a.SetFinalValue(&crate::boxed::vector3(to))?;
        p.size.StartAnimation(h!("Size"), &a)
    };
    if run().is_err() {
        let _ = p.size.InsertVector3(h!("Size"), to);
    }
}

/// Shows or hides a card's edit marks.
fn mark_piece(c: &Compositor, p: &Piece, kind: Kind, on: bool) {
    for (v, has) in [(&p.badge, true), (&p.grip, kind.sizes().len() > 1)] {
        if let (true, Ok(v)) = (has, v.cast::<Visual>()) {
            if on {
                let _ = v.SetScale(v3(0.6, 0.6, 1.0));
            }
            spring(c, &v, "Scale", if on { v3(1.0, 1.0, 1.0) } else { v3(0.6, 0.6, 1.0) });
            fade(c, &v, if on { 1.0 } else { 0.0 }, 140);
        }
    }
}

/// Puts the hands at the time, and has the compositor turn them from there.
fn turn(c: &Compositor, p: &Piece, faces: &[Face], on: bool) {
    const TURN: [i64; 3] = [12 * 3600, 3600, 60];
    for (i, hand) in p.hands.iter().enumerate() {
        let Some(from) = faces.get(i / 3).map(|f| f.turns()[i % 3]) else { continue };
        let run = || -> Result<()> {
            let name = h!("RotationAngleInDegrees");
            hand.StopAnimation(name)?;
            hand.SetRotationAngleInDegrees(from)?;
            if !on {
                return Ok(());
            }
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from)?;
            if crate::motion::reduced() && i % 3 == 2 {
                // A tick a second instead of a sweep.
                a.InsertKeyFrameWithEasingFunction(1.0, from + 360.0, &c.CreateStepEasingFunctionWithStepCount(60)?)?;
            } else {
                a.InsertKeyFrameWithEasingFunction(1.0, from + 360.0, &c.CreateLinearEasingFunction()?)?;
            }
            a.SetDuration(windows::Foundation::TimeSpan { Duration: TURN[i % 3] * 10_000_000 })?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            hand.StartAnimation(name, &a)
        };
        let _ = run();
    }
}

#[test]
fn a_kind_thats_on_the_dock_or_in_the_bar_isnt_offered() {
    let mut cfg = Config::default();
    // (Now playing starts out on the dock.)
    cfg.widgets.now_playing = false;
    assert_eq!(kinds(&cfg), Kind::ALL);
    cfg.widgets.weather = true;
    cfg.widgets.battery_hub = true;
    let left: Vec<_> = Kind::ALL.into_iter().filter(|k| !matches!(k, Kind::Weather | Kind::Batteries)).collect();
    assert_eq!(kinds(&cfg), left);
}

#[test]
fn it_starts_with_widgets_that_exist() {
    assert!(START.iter().all(|w| Tile::read(w, 0).is_some_and(|t| t.words() == *w)));
}
/// How far (pixels) the mouse can still go right from `x` in window `hwnd`, to its screen's edge.
fn room_right(hwnd: HWND, x: f32) -> f32 {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    // (A mirrored window counts towards the screen's left.)
    let edge = if crate::gfx::is_mirrored(hwnd) { r.right - m.rcMonitor.left } else { m.rcMonitor.right - r.left };
    edge as f32 - x
}

