//! The widgets in the notification center: a calendar, a clock, the weather, stocks and batteries,
//! each a card in up to three sizes. This is how they're laid out and drawn; `calendar/shelf.rs`
//! shows and moves them.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Calendar,
    Clock,
    Weather,
    Stocks,
    Batteries,
    Music,
    /// Processor, memory and the rest.
    Usage,
    Downloads,
    Codex,
    Claude,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Size {
    Small,
    Medium,
    Large,
}

/// One card in the notification center.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tile {
    pub id: u32,
    pub kind: Kind,
    pub size: Size,
}

/// DIPs: a small card's side, between two, and how round they are.
const SIDE: f32 = 164.0;
pub const GAP: f32 = 16.0;
pub const WIDE: f32 = 2.0 * SIDE + GAP;
pub const ROUND: f32 = 27.0;
/// Room round a card's picture, for its shadow.
pub const SHADOW: f32 = 14.0;
const EDGE: f32 = 18.0;

impl Kind {
    pub const ALL: [Kind; 10] = [Kind::Calendar, Kind::Clock, Kind::Weather, Kind::Stocks, Kind::Batteries, Kind::Music, Kind::Usage, Kind::Downloads, Kind::Codex, Kind::Claude];

    fn key(self) -> &'static str {
        match self {
            Kind::Calendar => "calendar",
            Kind::Clock => "clock",
            Kind::Weather => "weather",
            Kind::Stocks => "stocks",
            Kind::Batteries => "batteries",
            Kind::Music => "music",
            Kind::Usage => "usage",
            Kind::Downloads => "downloads",
            Kind::Codex => "codex",
            Kind::Claude => "claude",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Calendar => crate::lang::t("Calendar"),
            Kind::Clock => crate::lang::t("Clock"),
            Kind::Weather => crate::lang::t("Weather"),
            Kind::Stocks => crate::lang::t("Stocks"),
            Kind::Batteries => crate::lang::t("Batteries"),
            Kind::Music => crate::lang::t("Now Playing"),
            Kind::Usage => crate::lang::t("Computer Usage"),
            Kind::Downloads => crate::lang::t("Downloads"),
            Kind::Codex => crate::lang::t("Codex Usage"),
            Kind::Claude => crate::lang::t("Claude Usage"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Kind::Calendar => crate::lang::t("Your day and what comes next."),
            Kind::Clock => crate::lang::t("The time here, or in four cities."),
            Kind::Weather => crate::lang::t("Now, the next hours and the days ahead."),
            Kind::Stocks => crate::lang::t("One price, or your whole list."),
            Kind::Batteries if crate::widgets::battery::hub() != crate::widgets::battery::Hub::Running => crate::lang::t("USB dongles need BatteryHub."),
            Kind::Batteries => crate::lang::t("How full your devices are."),
            Kind::Music => crate::lang::t("The song, with its buttons."),
            Kind::Usage => crate::lang::t("Processor, memory and graphics."),
            Kind::Downloads => crate::lang::t("What is downloading now."),
            Kind::Codex | Kind::Claude => crate::lang::t("How much of your limit is used."),
        }
    }

    pub fn symbol(self) -> (Symbol, Rgb) {
        match self {
            Kind::Calendar => (Symbol::Calendar, RED),
            Kind::Clock => (Symbol::Clock, (0.11, 0.11, 0.12)),
            Kind::Weather => (Symbol::Cloud, (0.18, 0.53, 0.87)),
            Kind::Stocks => (Symbol::Stocks, (0.15, 0.15, 0.17)),
            Kind::Batteries => (Symbol::Battery, (0.15, 0.65, 0.27)),
            Kind::Music => (Symbol::Music, (0.91, 0.27, 0.49)),
            Kind::Usage => (Symbol::Processor, (0.23, 0.44, 0.85)),
            Kind::Downloads => (Symbol::Download, (0.16, 0.28, 0.37)),
            Kind::Codex => (Symbol::Gauge, CODEX),
            Kind::Claude => (Symbol::Gauge, CLAUDE),
        }
    }

    pub fn sizes(self) -> &'static [Size] {
        match self {
            Kind::Clock | Kind::Music | Kind::Codex | Kind::Claude => &[Size::Small, Size::Medium],
            _ => &[Size::Small, Size::Medium, Size::Large],
        }
    }

    /// The widget of the bar and the dock that shows the same.
    pub fn widget(self) -> Option<crate::widgets::WidgetId> {
        use crate::widgets::WidgetId;
        match self {
            Kind::Weather => Some(WidgetId::Weather),
            Kind::Stocks => Some(WidgetId::Stocks),
            Kind::Batteries => Some(WidgetId::Battery),
            Kind::Music => Some(WidgetId::Music),
            Kind::Usage => Some(WidgetId::Resources),
            Kind::Downloads => Some(WidgetId::Steam),
            Kind::Codex => Some(WidgetId::CodexUsage),
            Kind::Claude => Some(WidgetId::ClaudeUsage),
            Kind::Calendar | Kind::Clock => None,
        }
    }
}

impl Size {
    /// What it's called in the settings file: the same in every language.
    fn key(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Large => "large",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Size::Small => crate::lang::t("Small"),
            Size::Medium => crate::lang::t("Medium"),
            Size::Large => crate::lang::t("Large"),
        }
    }

    /// Width and height, in DIPs.
    pub fn dips(self) -> (f32, f32) {
        match self {
            Size::Small => (SIDE, SIDE),
            Size::Medium => (WIDE, SIDE),
            Size::Large => (WIDE, WIDE),
        }
    }
}

impl Tile {
    /// As the settings file has it: "weather-medium".
    pub fn words(&self) -> String {
        format!("{}-{}", self.kind.key(), self.size.key())
    }

    pub fn read(words: &str, id: u32) -> Option<Tile> {
        let (kind, size) = words.trim().split_once('-')?;
        let kind = Kind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(kind))?;
        let size = kind.sizes().iter().copied().find(|s| s.key().eq_ignore_ascii_case(size))?;
        Some(Tile { id, kind, size })
    }
}

/// Where each card goes (its top left corner), and how tall they are together. Small ones sit two
/// to a row when they follow each other.
pub fn pack(sizes: impl Iterator<Item = Size>) -> (Vec<(f32, f32)>, f32) {
    let (mut at, mut y, mut half) = (Vec::new(), 0.0f32, false);
    for size in sizes {
        let small = size == Size::Small;
        if small && half {
            at.push((SIDE + GAP, y));
            y += SIDE + GAP;
            half = false;
            continue;
        }
        if half {
            y += SIDE + GAP;
        }
        at.push((0.0, y));
        half = small;
        if !small {
            y += size.dips().1 + GAP;
        }
    }
    if half {
        y += SIDE + GAP;
    }
    (at, (y - GAP).max(0.0))
}

/// The list with `id` moved to where a card with its middle at (x, y) belongs.
pub fn moved(list: &[Tile], id: u32, x: f32, y: f32) -> Vec<Tile> {
    let Some(from) = list.iter().position(|t| t.id == id) else { return list.to_vec() };
    let mut rest = list.to_vec();
    let one = rest.remove(from);
    let (w, h) = one.size.dips();
    let mut best = (f32::MAX, from);
    for i in 0..=rest.len() {
        let order = rest[..i].iter().chain([&one]).chain(&rest[i..]).map(|t| t.size);
        let (l, t) = pack(order).0[i];
        // (It stays where it is unless another place is clearly nearer.)
        let far = (l + w / 2.0 - x).hypot(t + h / 2.0 - y) - if i == from { 14.0 } else { 0.0 };
        if far < best.0 {
            best = (far, i);
        }
    }
    rest.insert(best.1, one);
    rest
}

/// The size of `kind` nearest to `w` by `h` DIPs. It stays `now` unless another is clearly nearer, so
/// a hand that isn't quite still halfway doesn't have it going back and forth.
pub fn nearest(kind: Kind, w: f32, h: f32, now: Size) -> Size {
    let far = |s: &Size| (s.dips().0 - w).hypot(s.dips().1 - h) - if *s == now { 14.0 } else { 0.0 };
    kind.sizes().iter().copied().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(Size::Small)
}

/// `w` by `h` DIPs, kept between the smallest and the largest size of `kind`.
pub fn within(kind: Kind, w: f32, h: f32) -> (f32, f32) {
    let all = kind.sizes().iter().map(|s| s.dips());
    let (small, large) = all.fold(((f32::MAX, f32::MAX), (0.0f32, 0.0f32)), |(a, b), d| ((a.0.min(d.0), a.1.min(d.1)), (b.0.max(d.0), b.1.max(d.1))));
    (w.clamp(small.0, large.0), h.clamp(small.1, large.1))
}

/// How far (pixels, `s` to a DIP) a corner pulled `by` to the right counts as pulled, with `room` for
/// the mouse before the screen ends: near the edge it counts for more, so every size can be reached.
pub fn pull(by: f32, room: f32, s: f32) -> f32 {
    // (Halfway to the next size is 90; it's there a little before the edge.)
    if by > 0.0 { by * (112.0 * s / room.max(4.0)).max(1.0) } else { by }
}

/// A month, and today.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Month {
    /// "Thursday", 24.
    pub weekday: String,
    pub day: u32,
    /// "December", "December 2026".
    pub name: String,
    pub title: String,
    pub letters: Vec<String>,
    /// The weekday it starts on (0: the first of `letters`), how many days it has, and which of
    /// them is today.
    pub starts: usize,
    pub long: u32,
    pub today: Option<u32>,
}

/// An event on the calendar: its colour, name, when ("" for all day) and where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub color: Rgb,
    pub title: String,
    pub time: String,
    pub place: String,
}

/// What's left of today, and tomorrow.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agenda {
    pub today: Vec<Plan>,
    pub tomorrow: Vec<Plan>,
    /// Tomorrow's weekday and day.
    pub next: (String, u32),
    /// Why there may be none.
    pub why: Option<String>,
    /// That some of the calendars couldn't be read.
    pub failed: Option<String>,
}

/// What the cards show. Words in place of something say why it isn't there.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// The month on show in the large calendar, and this month.
    pub shown: Month,
    pub month: Month,
    /// (None: no calendar to read them from.)
    pub agenda: Option<Agenda>,
    pub weather: std::result::Result<Weather, String>,
    /// (`Card::Quote`s.)
    pub quotes: std::result::Result<Vec<Card>, String>,
    pub rings: std::result::Result<Vec<Ring>, String>,
    /// The clocks' cities: the wide one's, and the small one's.
    pub cities: (Vec<crate::calendar::cities::City>, Option<crate::calendar::cities::City>),
    /// What the other kinds show: a song, graphs, downloads or allowances.
    pub other: Vec<(Kind, std::result::Result<Vec<Card>, String>)>,
}

impl Facts {
    pub fn other_of(&self, kind: Kind) -> Option<&std::result::Result<Vec<Card>, String>> {
        self.other.iter().find(|o| o.0 == kind).map(|o| &o.1)
    }
}

/// A clock's face on a card: its middle and half its width (DIPs), and the time it shows, in
/// seconds since midnight.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub half: f32,
    pub seconds: f32,
}

impl Face {
    fn night(&self) -> bool {
        // (The big one is always light.)
        self.half < 50.0 && !(6.0 * 3600.0..18.0 * 3600.0).contains(&self.seconds)
    }

    /// How far round the hour, minute and second hands are, in degrees.
    pub fn turns(&self) -> [f32; 3] {
        [self.seconds / 120.0 % 360.0, self.seconds / 10.0 % 360.0, self.seconds * 6.0 % 360.0]
    }
}

/// The time here.
fn time_here() -> windows::Win32::Foundation::SYSTEMTIME {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }
}

/// The cities and the time there now. One whose zone this Windows doesn't know is left out: its
/// clock would be wrong.
pub(super) fn cities_now() -> Vec<(String, windows::Win32::Foundation::SYSTEMTIME)> {
    cities()
}

pub(super) fn time_now() -> windows::Win32::Foundation::SYSTEMTIME {
    time_here()
}

/// The city the small clock shows instead of here, and the time there.
pub(super) fn small_city() -> Option<(String, windows::Win32::Foundation::SYSTEMTIME)> {
    facts_city().map(|name| (name, small_time()))
}

fn cities() -> Vec<(String, windows::Win32::Foundation::SYSTEMTIME)> {
    crate::calendar::cities::shown().0.into_iter().filter_map(|(name, zone)| Some((name, time_in(&zone)?))).collect()
}

/// The time on the small clock: here, or in the city chosen for it.
fn small_time() -> windows::Win32::Foundation::SYSTEMTIME {
    crate::calendar::cities::shown().1.and_then(|c| time_in(&c.1)).unwrap_or_else(time_here)
}

/// The time now in one of Windows' time zones, if it's there.
fn time_in(zone: &str) -> Option<windows::Win32::Foundation::SYSTEMTIME> {
    use windows::Win32::System::SystemInformation::GetSystemTime;
    use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, EnumDynamicTimeZoneInformation, SystemTimeToTzSpecificLocalTimeEx};
    thread_local! {
        static ZONES: std::cell::RefCell<std::collections::HashMap<String, DYNAMIC_TIME_ZONE_INFORMATION>> = std::cell::RefCell::default();
    }
    unsafe {
        ZONES.with(|z| {
            let mut z = z.borrow_mut();
            if z.is_empty() {
                let mut i = 0;
                loop {
                    let mut one = DYNAMIC_TIME_ZONE_INFORMATION::default();
                    if EnumDynamicTimeZoneInformation(i, &mut one) != 0 {
                        break;
                    }
                    let len = one.TimeZoneKeyName.iter().position(|c| *c == 0).unwrap_or(one.TimeZoneKeyName.len());
                    z.insert(String::from_utf16_lossy(&one.TimeZoneKeyName[..len]), one);
                    i += 1;
                }
            }
            let mut there = Default::default();
            SystemTimeToTzSpecificLocalTimeEx(Some(z.get(zone)?), &GetSystemTime(), &mut there).ok()?;
            Some(there)
        })
    }
}

fn seconds(t: &windows::Win32::Foundation::SYSTEMTIME) -> f32 {
    t.wHour as f32 * 3600.0 + t.wMinute as f32 * 60.0 + t.wSecond as f32 + t.wMilliseconds as f32 / 1000.0
}

/// The clock faces on a card.
pub fn faces(kind: Kind, size: Size) -> Vec<Face> {
    match (kind, size) {
        (Kind::Clock, Size::Small) => vec![Face { x: 82.0, y: 82.0, half: 71.0, seconds: seconds(&small_time()) }],
        (Kind::Clock, _) => {
            let there = cities();
            // Fewer than four share the width evenly.
            let cell = 324.0 / there.len().max(1) as f32;
            there.iter().enumerate().map(|(i, c)| Face { x: 10.0 + (i as f32 + 0.5) * cell, y: 58.0, half: 33.0, seconds: seconds(&c.1) }).collect()
        }
        _ => Vec::new(),
    }
}

#[test]
fn a_city_without_its_time_zone_has_no_time() {
    assert_eq!(time_in("Nowhere Standard Time"), None);
    assert!(time_in("GMT Standard Time").is_some());
}

/// "Today", "+4HRS": a city's day and how far its clock is from this one.
pub(super) fn apart(there: &windows::Win32::Foundation::SYSTEMTIME, here: &windows::Win32::Foundation::SYSTEMTIME) -> (&'static str, String) {
    let day = |t: &windows::Win32::Foundation::SYSTEMTIME| (t.wYear, t.wMonth, t.wDay);
    let (word, days) = match day(there).cmp(&day(here)) {
        std::cmp::Ordering::Less => (crate::lang::t("Yesterday"), -1),
        std::cmp::Ordering::Equal => (crate::lang::t("Today"), 0),
        std::cmp::Ordering::Greater => (crate::lang::t("Tomorrow"), 1),
    };
    let minutes = |t: &windows::Win32::Foundation::SYSTEMTIME| t.wHour as i32 * 60 + t.wMinute as i32;
    let off = days * 1440 + minutes(there) - minutes(here);
    let hours = off.abs() as f32 / 60.0;
    (word, crate::lang::tf("{}{}HRS", &[&(if off < 0 { "\u{2212}" } else { "+" }), &((hours * 4.0).round() / 4.0)]))
}

/// Which hand of a clock: half a face wide each way, pointing up. Drawn on its own, so it can turn
/// without the card being drawn again.
pub fn hand(pen: &Pen, which: usize, half: f32, night: bool) -> Result<()> {
    let k = half / 71.0;
    let bold = if half < 50.0 { 1.5 * k } else { k };
    let ink = if night { WHITE } else { (0.11, 0.11, 0.12) };
    let amber = (1.0, 0.62, 0.04);
    let line = pen.round_line()?;
    let stroke = |from: f32, to: f32, width: f32, c: Rgb| -> Result<()> {
        unsafe { pen.ctx.DrawLine(pen.at(half, half - from * k), pen.at(half, half - to * k), &pen.brush(c, 1.0)?, width * bold * pen.s, &line) };
        Ok(())
    };
    match which {
        0 | 1 => {
            stroke(0.0, 10.0, 2.6, ink)?;
            stroke(9.0, if which == 0 { 36.0 } else { 62.0 }, 5.4, ink)?;
            pen.dot(half, half, 3.6 * bold, &pen.brush(ink, 1.0)?.cast()?);
        }
        _ => {
            stroke(-11.0, 66.0, 1.4, amber)?;
            pen.dot(half, half, 3.4 * bold, &pen.brush(amber, 1.0)?.cast()?);
            pen.dot(half, half, 1.9 * bold, &pen.brush(if night { (0.04, 0.04, 0.05) } else { WHITE }, 1.0)?.cast()?);
        }
    }
    Ok(())
}

/// The words and faces of a card's clocks as they are now: it's drawn again when they change.
pub fn clock_words(size: Size) -> String {
    if size == Size::Small {
        return faces(Kind::Clock, size).iter().map(|f| format!("{}{:?}", f.night(), facts_city())).collect();
    }
    let here = time_here();
    faces(Kind::Clock, size).iter().zip(cities()).map(|(f, c)| format!("{:?}{}", apart(&c.1, &here), f.night())).collect()
}

fn facts_city() -> Option<String> {
    crate::calendar::cities::shown().1.map(|c| c.0)
}

pub fn face_is_dark(f: &Face) -> bool {
    f.night()
}

/// Draws a card with its top left corner at (0, 0). `hands`: with the time on its clocks.
/// `glass`: of glass, not a colour of its own.
pub fn draw(pen: &Pen, facts: &Facts, kind: Kind, size: Size, hands: bool, glass: bool) -> Result<()> {
    if glass {
        draw_pane(pen, size)?;
    } else {
        draw_ground(pen, facts, kind, size)?;
    }
    draw_contents(pen, facts, kind, size, hands, glass)
}

/// A card of glass on glass (in the gallery): a faint pane with an edge.
fn draw_pane(pen: &Pen, size: Size) -> Result<()> {
    let (w, h) = size.dips();
    pen.fill(rect(0.0, 0.0, w, h), ROUND, &pen.brush(pen.ink(), 0.08)?.cast()?);
    edge(pen, w, h)
}

pub(crate) fn edge(pen: &Pen, w: f32, h: f32) -> Result<()> {
    let line = 0.5 / pen.s;
    let edge = D2D1_ROUNDED_RECT { rect: pen.px(rect(line, line, w - line, h - line)), radiusX: (ROUND - line) * pen.s, radiusY: (ROUND - line) * pen.s };
    unsafe { pen.ctx.DrawRoundedRectangle(&edge, &pen.brush(WHITE, if pen.dark { 0.16 } else { 0.5 })?, 1.0, None) };
    Ok(())
}

/// The card itself, with its shadow and its edge, and nothing on it.
pub fn draw_ground(pen: &Pen, facts: &Facts, kind: Kind, size: Size) -> Result<()> {
    ground_at(pen, facts, kind, size.dips())
}

pub(crate) fn ground_at(pen: &Pen, facts: &Facts, kind: Kind, (w, h): (f32, f32)) -> Result<()> {
    let r = rect(0.0, 0.0, w, h);
    shadow(pen, w, h)?;
    match (kind, &facts.weather) {
        (Kind::Weather, Ok(now)) => {
            let (top, bottom) = sky(now.code, now.day);
            pen.fill(r, ROUND, &pen.gradient((0.0, 0.0), (0.0, h), &[(0.0, top, 1.0), (1.0, bottom, 1.0)])?);
        }
        (Kind::Clock, _) => pen.fill(r, ROUND, &pen.brush((0.11, 0.11, 0.118), 1.0)?.cast()?),
        _ => pen.fill(r, ROUND, &pen.brush(ground(pen.dark), 1.0)?.cast()?),
    }
    edge(pen, w, h)
}

/// A card's shadow, a little below it.
pub(crate) fn shadow(pen: &Pen, w: f32, h: f32) -> Result<()> {
    for i in 0..8 {
        let far = i as f32 * 1.6;
        pen.fill(rect(-far, 2.0 - far, w + far, h + 2.0 + far), ROUND + far, &pen.brush((0.0, 0.0, 0.0), 0.014)?.cast()?);
    }
    Ok(())
}

/// What's on the card.
pub fn draw_contents(pen: &Pen, facts: &Facts, kind: Kind, size: Size, hands: bool, glass: bool) -> Result<()> {
    let (w, h) = size.dips();
    // What's white on a coloured card is the glass's own ink on glass.
    let light = if glass { pen.ink() } else { WHITE };
    match kind {
        Kind::Calendar => calendar(pen, facts, size),
        Kind::Clock => {
            let there = cities();
            for (i, f) in faces(kind, size).iter().enumerate() {
                crate::gfx::righted(&pen.ctx, f.x * pen.s, || -> Result<()> {
                    clock_face(pen, f)?;
                    if hands {
                        for (which, turn) in f.turns().into_iter().enumerate() {
                            turned(pen, f, turn, |p| hand(p, which, f.half, f.night()))?;
                        }
                    }
                    Ok(())
                })?;
                if size == Size::Small && let Some(city) = facts_city() {
                    // Its name, on the face under the middle.
                    let ink = if f.night() { WHITE } else { (0.1, 0.1, 0.11) };
                    pen.text(&city, rect(f.x - 48.0, f.y + 20.0, f.x + 48.0, f.y + 36.0), 12.0, 600, 0, ink, 0.7)?;
                }
                if size != Size::Small && let Some((city, time)) = there.get(i) {
                    let (l, rt) = (f.x - 40.0, f.x + 40.0);
                    let (day, off) = apart(time, &time_here());
                    pen.text(city, rect(l, 99.0, rt, 115.0), 12.0, 600, 0, light, 1.0)?;
                    pen.text(day, rect(l, 114.0, rt, 128.0), 11.0, 400, 0, light, 0.6)?;
                    pen.text(&off, rect(l, 128.0, rt, 142.0), 11.0, 400, 0, light, 0.6)?;
                }
            }
            Ok(())
        }
        Kind::Weather => match &facts.weather {
            Ok(now) => weather(pen, now, size, light),
            Err(why) => missing(pen, kind, why, w, h),
        },
        Kind::Stocks => match &facts.quotes {
            Ok(q) if !q.is_empty() => stocks(pen, q, size),
            Ok(_) => missing(pen, kind, crate::lang::t("Waiting for prices\u{2026}"), w, h),
            Err(why) => missing(pen, kind, why, w, h),
        },
        Kind::Batteries => match &facts.rings {
            Ok(rings) if !rings.is_empty() => batteries(pen, rings, size),
            Ok(_) => missing(pen, kind, crate::lang::t("No wireless devices lately"), w, h),
            Err(why) => missing(pen, kind, why, w, h),
        },
        Kind::Music | Kind::Usage | Kind::Downloads | Kind::Codex | Kind::Claude => match facts.other_of(kind) {
            Some(Ok(cards)) => match kind {
                Kind::Music => music(pen, cards, size),
                Kind::Usage => graphs(pen, cards, size),
                Kind::Downloads => downloads(pen, cards, size),
                _ => allowances(pen, kind, cards, size),
            },
            Some(Err(why)) => missing(pen, kind, why, w, h),
            None => missing(pen, kind, crate::lang::t("Loading\u{2026}"), w, h),
        },
    }
}

const CODEX: Rgb = (0.10, 0.70, 0.56);
const CLAUDE: Rgb = (0.91, 0.51, 0.35);

/// Which of the player's parts a click at (u, v) is on: 1 back, 2 play or pause, 3 on, 0 the rest.
pub fn music_part(size: Size, u: f32, v: f32) -> usize {
    match size {
        Size::Small if (u - 132.0).hypot(v - 36.0) < 24.0 => 2,
        Size::Medium if (100.0..148.0).contains(&v) => [192.0, 246.0, 300.0].iter().position(|x| (u - x).abs() < 26.0).map_or(0, |i| i + 1),
        _ => 0,
    }
}

/// A triangle `side` wide pointing right (`back`: left), with its middle at (x, y).
fn triangle(pen: &Pen, x: f32, y: f32, side: f32, back: bool, c: Rgb) -> Result<()> {
    let d = if back { -1.0 } else { 1.0 };
    unsafe {
        let shape = pen.ctx.GetFactory()?.CreatePathGeometry()?;
        let sink = shape.Open()?;
        sink.BeginFigure(pen.at(x - d * side * 0.4, y - side * 0.5), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(pen.at(x + d * side * 0.5, y));
        sink.AddLine(pen.at(x - d * side * 0.4, y + side * 0.5));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        pen.ctx.FillGeometry(&shape, &pen.brush(c, 1.0)?, None);
    }
    Ok(())
}

fn cover(pen: &Pen, pic: Option<&crate::menu::Pic>, x: f32, y: f32, side: f32, round: f32) -> Result<()> {
    match pic {
        Some(pic) => crate::menu::picture(pen.ctx, pic, x * pen.s, y * pen.s, side * pen.s, round * pen.s),
        None => {
            pen.fill(rect(x, y, x + side, y + side), round, &pen.brush(pen.ink(), 0.10)?.cast()?);
            pen.symbol(Symbol::Music, rect(x, y, x + side, y + side), side * 0.44, pen.ink(), 0.6)
        }
    }
}

/// A level: a track, filled up to `full`.
fn level(pen: &Pen, l: f32, t: f32, r: f32, full: f32, c: Rgb) -> Result<()> {
    pen.fill(rect(l, t, r, t + 5.0), 2.5, &pen.brush(pen.ink(), 0.14)?.cast()?);
    if full > 0.005 {
        pen.fill(rect(l, t, l + (r - l) * full.clamp(0.02, 1.0), t + 5.0), 2.5, &pen.brush(c, 1.0)?.cast()?);
    }
    Ok(())
}

fn music(pen: &Pen, cards: &[Card], size: Size) -> Result<()> {
    let Some(Card::Song { pic, title, artist, at, .. }) = cards.iter().find(|c| matches!(c, Card::Song { .. })) else { return Ok(()) };
    let ink = pen.ink();
    if size == Size::Small {
        cover(pen, pic.as_ref(), EDGE, EDGE, 62.0, 12.0)?;
        triangle(pen, 132.0, 36.0, 18.0, false, ink)?;
        pen.text(title, rect(EDGE, 98.0, SIDE - 12.0, 118.0), 14.0, 650, -1, ink, 1.0)?;
        return pen.text(artist, rect(EDGE, 118.0, SIDE - 12.0, 136.0), 12.0, 400, -1, ink, 0.6);
    }
    cover(pen, pic.as_ref(), EDGE, EDGE, 128.0, 14.0)?;
    let (l, r) = (162.0, WIDE - EDGE);
    pen.text(title, rect(l, 22.0, r, 42.0), 14.0, 650, -1, ink, 1.0)?;
    pen.text(artist, rect(l, 42.0, r, 60.0), 12.0, 400, -1, ink, 0.6)?;
    if let Some((full, done, left)) = at {
        level(pen, l, 72.0, r, *full, ink)?;
        pen.text(done, rect(l, 80.0, l + 60.0, 96.0), 11.0, 400, -1, ink, 0.6)?;
        pen.text(left, rect(r - 60.0, 80.0, r, 96.0), 11.0, 400, 1, ink, 0.6)?;
    }
    triangle(pen, 186.0, 124.0, 13.0, true, ink)?;
    triangle(pen, 198.0, 124.0, 13.0, true, ink)?;
    // (Play or pause: it doesn't say which it's doing.)
    triangle(pen, 240.0, 124.0, 18.0, false, ink)?;
    pen.fill(rect(250.0, 115.0, 254.0, 133.0), 1.5, &pen.brush(ink, 1.0)?.cast()?);
    pen.fill(rect(257.0, 115.0, 261.0, 133.0), 1.5, &pen.brush(ink, 1.0)?.cast()?);
    triangle(pen, 296.0, 124.0, 13.0, false, ink)?;
    triangle(pen, 308.0, 124.0, 13.0, false, ink)
}

fn graphs(pen: &Pen, cards: &[Card], size: Size) -> Result<()> {
    let ink = pen.ink();
    let all: Vec<_> = cards.iter().filter_map(|c| match c {
        Card::Graph { title, value, points, top, color, .. } => Some((title, value, points, *top, *color)),
        _ => None,
    }).collect();
    // One box: its name, its value, and the last while as a line.
    let boxed = |g: &(&String, &String, &Vec<f32>, f32, Rgb), l: f32, t: f32, r: f32, b: f32| -> Result<()> {
        pen.text(g.0, rect(l, t, r - 44.0, t + 16.0), 12.0, 650, -1, ink, 1.0)?;
        pen.text(g.1, rect(r - 60.0, t, r, t + 16.0), 12.0, 650, 1, g.4, 1.0)?;
        let points = &g.2[g.2.len().saturating_sub(60)..];
        if points.len() < 2 {
            return Ok(());
        }
        let step = (r - l) / (points.len() - 1) as f32;
        let high = |v: f32| b - (b - t - 20.0).max(4.0) * (v / g.3.max(0.01)).clamp(0.0, 1.0);
        let brush = pen.brush(g.4, 1.0)?;
        crate::gfx::righted(&pen.ctx, (l + r) / 2.0 * pen.s, || {
            for (i, pair) in points.windows(2).enumerate() {
                unsafe { pen.ctx.DrawLine(pen.at(l + i as f32 * step, high(pair[0])), pen.at(l + (i + 1) as f32 * step, high(pair[1])), &brush, 1.6 * pen.s, None) };
            }
        });
        Ok(())
    };
    match size {
        Size::Small => {
            for (i, g) in all.iter().take(3).enumerate() {
                let y = 22.0 + i as f32 * 44.0;
                pen.text(g.0, rect(EDGE, y, 100.0, y + 16.0), 12.0, 600, -1, ink, 1.0)?;
                pen.text(g.1, rect(80.0, y, SIDE - EDGE, y + 16.0), 12.0, 650, 1, ink, 0.7)?;
                level(pen, EDGE, y + 22.0, SIDE - EDGE, g.2.last().copied().unwrap_or(0.0), g.4)?;
            }
        }
        Size::Medium => {
            for (i, g) in all.iter().take(2).enumerate() {
                let l = EDGE + i as f32 * 162.0;
                boxed(g, l, 20.0, l + 146.0, SIDE - 20.0)?;
            }
        }
        Size::Large => {
            let n = all.len().clamp(1, 4) as f32;
            let each = (WIDE - 36.0) / n;
            for (i, g) in all.iter().take(4).enumerate() {
                let t = 18.0 + i as f32 * each;
                boxed(g, EDGE, t, WIDE - EDGE, t + each - 14.0)?;
            }
        }
    }
    Ok(())
}

fn downloads(pen: &Pen, cards: &[Card], size: Size) -> Result<()> {
    let ink = pen.ink();
    let all: Vec<_> = cards.iter().filter_map(|c| match c {
        Card::Song { pic, title, artist, at, .. } => Some((pic, title, artist, at.as_ref().map_or(0.0, |a| a.0))),
        _ => None,
    }).collect();
    let blue = (0.23, 0.55, 1.0);
    if size == Size::Small {
        let Some((_, title, _, full)) = all.first() else { return Ok(()) };
        pen.ring(SIDE / 2.0, 66.0, 40.0, 7.0, *full, blue)?;
        pen.text(&format!("{:.0}%", full * 100.0), rect(40.0, 56.0, SIDE - 40.0, 76.0), 16.0, 650, 0, ink, 1.0)?;
        return pen.text(title, rect(12.0, 126.0, SIDE - 12.0, 144.0), 12.0, 600, 0, ink, 1.0);
    }
    let rows = if size == Size::Medium { 2 } else { 6 };
    pen.text(crate::lang::t("Downloads"), rect(EDGE, 14.0, WIDE - EDGE, 32.0), 13.0, 650, -1, ink, 0.65)?;
    for (i, (pic, title, detail, full)) in all.iter().take(rows).enumerate() {
        let y = 40.0 + i as f32 * 49.0;
        cover(pen, pic.as_ref(), EDGE, y + 2.0, 36.0, 8.0)?;
        let l = EDGE + 48.0;
        pen.text(title, rect(l, y, WIDE - EDGE, y + 16.0), 12.0, 650, -1, ink, 1.0)?;
        level(pen, l, y + 20.0, WIDE - EDGE, *full, blue)?;
        pen.text(detail, rect(l, y + 27.0, WIDE - EDGE, y + 42.0), 11.0, 400, -1, ink, 0.6)?;
    }
    Ok(())
}

fn allowances(pen: &Pen, kind: Kind, cards: &[Card], size: Size) -> Result<()> {
    let ink = pen.ink();
    let colour = kind.symbol().1;
    let name = if kind == Kind::Codex { crate::lang::t("Codex") } else { crate::lang::t("Claude") };
    let all: Vec<_> = cards.iter().filter_map(|c| match c {
        Card::Dial { title, detail, value, full, .. } => Some((title, detail, value, *full)),
        _ => None,
    }).collect();
    if size == Size::Small {
        let Some((_, detail, value, full)) = all.first() else { return Ok(()) };
        pen.ring(SIDE / 2.0, 62.0, 40.0, 7.0, *full, colour)?;
        pen.text(value, rect(40.0, 52.0, SIDE - 40.0, 72.0), 16.0, 650, 0, ink, 1.0)?;
        pen.text(name, rect(12.0, 114.0, SIDE - 12.0, 130.0), 13.0, 650, 0, ink, 1.0)?;
        return pen.text(detail, rect(8.0, 132.0, SIDE - 8.0, 148.0), 11.0, 400, 0, ink, 0.6);
    }
    pen.text(name, rect(EDGE, 14.0, WIDE - EDGE, 34.0), 14.0, 650, -1, colour, 1.0)?;
    for (i, (title, detail, value, full)) in all.iter().take(2).enumerate() {
        let y = 42.0 + i as f32 * 56.0;
        pen.text(title, rect(EDGE, y, 260.0, y + 16.0), 12.0, 650, -1, ink, 1.0)?;
        pen.text(value, rect(260.0, y, WIDE - EDGE, y + 16.0), 12.0, 650, 1, ink, 1.0)?;
        level(pen, EDGE, y + 22.0, WIDE - EDGE, *full, colour)?;
        pen.text(detail, rect(EDGE, y + 30.0, WIDE - EDGE, y + 45.0), 11.0, 400, -1, ink, 0.6)?;
    }
    Ok(())
}

fn ground(dark: bool) -> Rgb {
    if dark { (0.118, 0.118, 0.126) } else { WHITE }
}

/// Draws as if the middle of `f` were turned by `degrees`.
fn turned(pen: &Pen, f: &Face, degrees: f32, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
    use windows::Foundation::Numerics::Matrix3x2;
    let mut before = Matrix3x2::default();
    let (cx, cy) = (f.half * pen.s, f.half * pen.s);
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turn = Matrix3x2 { M11: cos, M12: sin, M21: -sin, M22: cos, M31: cx - cx * cos + cy * sin, M32: cy - cx * sin - cy * cos };
    unsafe {
        pen.ctx.GetTransform(&mut before);
        pen.ctx.SetTransform(&(turn * Matrix3x2::translation((f.x - f.half) * pen.s, (f.y - f.half) * pen.s) * before));
        let done = draw(pen);
        pen.ctx.SetTransform(&before);
        done
    }
}

fn clock_face(pen: &Pen, f: &Face) -> Result<()> {
    let k = f.half / 71.0;
    let bold = if f.half < 50.0 { 1.5 * k } else { k };
    pen.dot(f.x, f.y, f.half, &pen.brush(if f.night() { (0.04, 0.04, 0.045) } else { WHITE }, 1.0)?.cast()?);
    let (line, ink) = (pen.round_line()?, pen.brush((0.545, 0.545, 0.56), 1.0)?);
    for i in 0..12 {
        let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_6).sin_cos();
        unsafe { pen.ctx.DrawLine(pen.at(f.x + 66.0 * k * sin, f.y - 66.0 * k * cos), pen.at(f.x + 50.0 * k * sin, f.y - 50.0 * k * cos), &ink, 3.4 * bold * pen.s, &line) };
    }
    Ok(())
}

/// A card with nothing to show yet: what it is, and why.
fn missing(pen: &Pen, kind: Kind, why: &str, w: f32, h: f32) -> Result<()> {
    let y = h / 2.0;
    pen.symbol(kind.symbol().0, rect(w / 2.0 - 16.0, y - 38.0, w / 2.0 + 16.0, y - 6.0), 28.0, pen.ink(), 0.45)?;
    // (Two lines on a narrow one.)
    let words: Vec<&str> = why.split(' ').collect();
    let cut = if w < 200.0 && words.len() > 2 { words.len().div_ceil(2) } else { words.len() };
    for (i, line) in [words[..cut].join(" "), words[cut..].join(" ")].iter().filter(|l| !l.is_empty()).enumerate() {
        let top = y + 4.0 + i as f32 * 16.0;
        pen.text(line, rect(8.0, top, w - 8.0, top + 16.0), 12.0, 500, 0, pen.ink(), 0.62)?;
    }
    Ok(())
}

/// The large month's two arrows.
pub fn arrows() -> [D2D_RECT_F; 2] {
    [rect(WIDE - 80.0, 14.0, WIDE - 50.0, 44.0), rect(WIDE - 46.0, 14.0, WIDE - 16.0, 44.0)]
}

/// A day's heading: its weekday and its number.
fn day_head(pen: &Pen, weekday: &str, day: u32, l: f32, c: Rgb, a: f32) -> Result<()> {
    pen.text(&weekday.to_uppercase(), rect(l, 16.0, l + 146.0, 30.0), 11.0, 650, -1, c, a)?;
    pen.text(&day.to_string(), rect(l - 1.0, 29.0, l + 146.0, 70.0), 35.0, 400, -1, pen.ink(), 1.0)
}

fn calendar(pen: &Pen, facts: &Facts, size: Size) -> Result<()> {
    let (m, ink) = (&facts.month, pen.ink());
    let red = if pen.dark { (1.0, 0.35, 0.31) } else { (0.88, 0.21, 0.17) };
    if let Some(a) = &facts.agenda {
        return agenda(pen, m, a, size, red);
    }
    // The weekdays' letters and the weeks, from (l, t), a day `cw` by `ch`.
    let grid = |m: &Month, l: f32, t: f32, cw: f32, ch: f32, text: f32| -> Result<()> {
        for (i, name) in m.letters.iter().enumerate() {
            pen.text(name, rect(l + i as f32 * cw, t, l + (i + 1) as f32 * cw, t + ch), text, 600, 0, ink, 0.45)?;
        }
        for day in 1..=m.long {
            let i = m.starts + day as usize - 1;
            let (x, y) = (l + (i % 7) as f32 * cw, t + (i / 7 + 1) as f32 * ch);
            let today = m.today == Some(day);
            if today {
                pen.dot(x + cw / 2.0, y + ch / 2.0, ch.min(cw) / 2.0, &pen.brush(red, 1.0)?.cast()?);
            }
            pen.text(&day.to_string(), rect(x, y, x + cw, y + ch), text, if today { 700 } else { 500 }, 0, if today { WHITE } else { ink }, 0.95)?;
        }
        Ok(())
    };
    match size {
        Size::Small => {
            pen.text(&m.name.to_uppercase(), rect(EDGE, 14.0, 146.0, 30.0), 11.0, 650, -1, red, 1.0)?;
            grid(m, 12.0, 30.0, 20.0, 17.6, 10.5)
        }
        Size::Medium => {
            day_head(pen, &m.weekday, m.day, EDGE, red, 1.0)?;
            pen.text(&m.title, rect(EDGE, 130.0, 164.0, 146.0), 12.0, 500, -1, ink, 0.6)?;
            grid(m, 180.0, 16.0, 21.0, 18.8, 11.0)
        }
        Size::Large => {
            pen.text(&facts.shown.title, rect(EDGE, 16.0, 250.0, 42.0), 17.0, 650, -1, red, 1.0)?;
            for (r, sign) in arrows().into_iter().zip([Symbol::Left, Symbol::Right]) {
                pen.symbol(sign, r, 14.0, ink, 0.6)?;
            }
            grid(&facts.shown, 14.0, 50.0, 45.2, 39.6, 14.0)
        }
    }
}

/// Today with what's left of it, and what comes next beside it.
fn agenda(pen: &Pen, m: &Month, a: &Agenda, size: Size, red: Rgb) -> Result<()> {
    let ink = pen.ink();
    let foot = size.dips().1 - 14.0;
    let (left, right) = (EDGE, EDGE + 146.0 + GAP);
    let wide = if size == Size::Small { 128.0 } else { 146.0 };
    day_head(pen, &m.weekday, m.day, left, red, 1.0)?;
    let nothing = |words: &str, x: f32, y: f32| pen.text(words, rect(x, y, x + wide, y + 16.0), 11.5, 500, -1, ink, 0.5);
    let mut rest = a.today.as_slice();
    if rest.is_empty() {
        nothing(a.why.as_deref().unwrap_or(crate::lang::t("No more events today")), left, 73.3)?;
    }
    let mut end = if rest.is_empty() { 91.0 } else { 73.3 };
    (rest, end) = plans(pen, rest, left, 73.3, wide, foot, size != Size::Small).map(|(r, y)| (r, y.max(end)))?;
    if let Some(failed) = a.failed.as_ref().filter(|_| end + 14.0 <= foot + 4.0) {
        pen.text(failed, rect(left, foot - 11.0, left + wide, foot + 4.0), 11.0, 500, -1, ink, 0.6)?;
    }
    match size {
        Size::Small => Ok(()),
        Size::Medium if !rest.is_empty() => plans(pen, rest, right, 17.0, wide, foot, true).map(|_| ()),
        // Tomorrow, once today is told.
        _ => {
            day_head(pen, &a.next.0, a.next.1, right, ink, 0.55)?;
            if a.tomorrow.is_empty() && a.why.is_none() {
                nothing(crate::lang::t("Nothing planned"), right, 73.3)?;
            }
            plans(pen, &a.tomorrow, right, 73.3, wide, foot, true).map(|_| ())
        }
    }
}

/// Writes as many of `list` as fit from (x, y) down to `foot`; the rest are left over. And where they end.
fn plans<'a>(pen: &Pen, list: &'a [Plan], x: f32, mut y: f32, wide: f32, foot: f32, places: bool) -> Result<(&'a [Plan], f32)> {
    const LINE: f32 = 12.3;
    let ink = pen.ink();
    for (i, p) in list.iter().enumerate() {
        let whole = p.time.is_empty();
        let place = places && !whole && !p.place.is_empty();
        let high = 5.0 + LINE * if whole { 1.0 } else if place { 3.0 } else { 2.0 };
        if y + high > foot {
            return Ok((&list[i..], y));
        }
        let (strong, soft) = (blend(ink, p.color, 0.52), blend(ink, p.color, 0.78));
        pen.fill(rect(x, y, x + wide, y + high), if whole { 8.0 } else { 4.0 }, &pen.brush(p.color, if pen.dark { 0.16 } else { 0.08 })?.cast()?);
        let line = |n: usize, l: f32| rect(x + l, y + 2.5 + n as f32 * LINE - 1.0, x + wide - 4.0, y + 2.5 + (n + 1) as f32 * LINE + 1.0);
        if whole {
            pen.dot(x + 8.0, y + high / 2.0, 6.5, &pen.brush(p.color, 1.0)?.cast()?);
            pen.dot(x + 8.0, y + high / 2.0, 2.2, &pen.brush(WHITE, 1.0)?.cast()?);
            pen.text(&p.title, line(0, 18.0), 11.0, 650, -1, strong, 1.0)?;
        } else {
            pen.fill(rect(x + 3.0, y + 2.5, x + 5.7, y + high - 2.5), 1.35, &pen.brush(p.color, 1.0)?.cast()?);
            pen.text(&p.title, line(0, 9.0), 11.0, 650, -1, strong, 1.0)?;
            if place {
                pen.text(&p.place, line(1, 9.0), 11.0, 400, -1, soft, 1.0)?;
            }
            pen.text(&p.time, line(if place { 2 } else { 1 }, 9.0), 11.0, 400, -1, soft, 1.0)?;
        }
        y += high + 4.5;
    }
    Ok((&[], y))
}

fn weather(pen: &Pen, w: &Weather, size: Size, ink: Rgb) -> Result<()> {
    if let Some(t) = crate::cards::motion::now() {
        let (wide, high) = size.dips();
        let all = rect(0.0, 0.0, wide, high);
        pen.rounded(all, ROUND, || crate::cards::motion::weather(pen, w.code, w.day, all, t, ink.0 < 0.5))?;
    }
    pen.text(&w.city, rect(EDGE, 16.0, 146.0 + if size == Size::Small { 0.0 } else { 30.0 }, 36.0), 15.0, 600, -1, ink, 1.0)?;
    pen.text(&w.temp, rect(EDGE - 2.0, 33.0, 200.0, 83.0), 42.0, 300, -1, ink, 1.0)?;
    if size == Size::Small {
        pen.sky_beside(w.code, w.day, EDGE + 11.0, 104.0, 24.0, 0.0, ink)?;
        pen.text(&w.word, rect(EDGE, 117.0, 158.0, 133.0), 12.0, 600, -1, ink, 1.0)?;
        return pen.text(&w.range, rect(EDGE, 132.0, 158.0, 148.0), 12.0, 600, -1, ink, 1.0);
    }
    let rt = WIDE - EDGE;
    pen.sky_beside(w.code, w.day, rt - 13.0, 27.0, 26.0, 0.0, ink)?;
    pen.text(&w.word, rect(150.0, 43.0, rt, 59.0), 12.0, 600, 1, ink, 1.0)?;
    pen.text(&w.range, rect(150.0, 58.0, rt, 74.0), 12.0, 600, 1, ink, 1.0)?;
    let cell = (WIDE - 24.0) / w.hours.len().max(1) as f32;
    for (i, h) in w.hours.iter().enumerate() {
        let l = 12.0 + i as f32 * cell;
        pen.text(&h.name, rect(l, 91.0, l + cell, 106.0), 11.0, 600, 0, ink, 0.75)?;
        pen.sky_beside(h.code, h.day, l + cell / 2.0, 119.0, 23.0, 0.0, ink)?;
        pen.text(&format!("{:.0}\u{B0}", h.high), rect(l + 3.0, 133.0, l + cell, 149.0), 12.0, 600, 0, ink, 1.0)?;
    }
    if size == Size::Large {
        let (low, high) = w.days.iter().fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d.low), h.max(d.high)));
        let span = (high - low).max(1.0);
        for (i, d) in w.days.iter().take(5).enumerate() {
            let y = 164.0 + i as f32 * 33.0;
            let row = |a: f32, b: f32| rect(a, y, b, y + 33.0);
            pen.fill(rect(EDGE, y, rt, y + 1.0 / pen.s), 0.0, &pen.brush(ink, 0.25)?.cast()?);
            pen.text(&d.name, row(EDGE, 74.0), 13.0, 600, -1, ink, 1.0)?;
            pen.sky_beside(d.code, true, 88.0, y + 16.5, 22.0, 0.0, ink)?;
            pen.text(&format!("{:.0}\u{B0}", d.low), row(100.0, 136.0), 13.0, 600, 1, ink, 0.7)?;
            pen.text(&format!("{:.0}\u{B0}", d.high), row(rt - 34.0, rt), 13.0, 600, 1, ink, 1.0)?;
            let (x0, x1, mid) = (148.0, rt - 40.0, y + 16.5);
            pen.fill(rect(x0, mid - 2.0, x1, mid + 2.0), 2.0, &pen.brush((0.0, 0.0, 0.0), 0.2)?.cast()?);
            let (from, to) = ((d.low - low) / span, (d.high - low) / span);
            let b = mix(x0, x1, to).max(x0 + 5.0);
            let a = mix(x0, x1, from).min(b - 5.0);
            pen.fill(rect(a, mid - 2.0, b, mid + 2.0), 2.0, &pen.gradient((a, mid), (b, mid), &[(0.0, warmth(from), 1.0), (1.0, warmth(to), 1.0)])?);
        }
    }
    Ok(())
}

/// How many stocks a card of this size has, and how tall each is there.
pub fn stock_rows(size: Size) -> (usize, f32) {
    match size {
        Size::Small => (1, SIDE),
        Size::Medium => (3, 43.3),
        Size::Large => (6, 51.6),
    }
}

fn stocks(pen: &Pen, quotes: &[Card], size: Size) -> Result<()> {
    let ink = pen.ink();
    let (rows, high) = stock_rows(size);
    for (i, q) in quotes.iter().take(rows).enumerate() {
        let Card::Quote { symbol, name, price, change, up, points, before } = q else { continue };
        let c = if *up { green(pen.dark) } else { RED };
        if size == Size::Small {
            pen.symbol(if *up { Symbol::Up } else { Symbol::Down }, rect(EDGE - 2.0, 17.0, EDGE + 11.0, 33.0), 11.0, c, 1.0)?;
            pen.text(symbol, rect(EDGE + 14.0, 16.0, 150.0, 34.0), 13.0, 650, -1, ink, 1.0)?;
            pen.text(name, rect(EDGE, 33.0, 148.0, 48.0), 11.0, 400, -1, ink, 0.6)?;
            let (line, _) = chart(points, Some(*before), rect(EDGE, 60.0, 146.0, 104.0));
            pen.curve(&line, 107.0, c, 1.5, 1.0)?;
            pen.text(price, rect(EDGE, 111.0, 150.0, 132.0), 17.0, 650, -1, ink, 1.0)?;
            pen.text(change, rect(EDGE, 131.0, 150.0, 147.0), 11.0, 500, -1, c, 1.0)?;
            continue;
        }
        let y = 17.0 + i as f32 * high;
        let mid = y + high / 2.0;
        if i > 0 {
            pen.fill(rect(EDGE, y, WIDE - EDGE, y + 1.0 / pen.s), 0.0, &pen.brush(ink, 0.12)?.cast()?);
        }
        pen.text(symbol, rect(EDGE, mid - 16.0, 170.0, mid), 13.0, 650, -1, ink, 1.0)?;
        pen.text(name, rect(EDGE, mid, 170.0, mid + 15.0), 11.0, 400, -1, ink, 0.6)?;
        let (line, _) = chart(points, Some(*before), rect(178.0, mid - 12.0, 244.0, mid + 11.0));
        pen.curve(&line, mid + 13.0, c, 1.5, 1.0)?;
        pen.text(price, rect(248.0, mid - 16.0, WIDE - EDGE, mid), 13.0, 650, 1, ink, 1.0)?;
        pen.text(change, rect(248.0, mid, WIDE - EDGE, mid + 15.0), 11.0, 500, 1, c, 1.0)?;
    }
    Ok(())
}

fn batteries(pen: &Pen, rings: &[Ring], size: Size) -> Result<()> {
    let ink = pen.ink();
    let colour = |g: &Ring| if g.charging { crate::widgets::fizz::colour((g.full * 100.0).round() as u32, green(pen.dark)) } else if g.full > 0.2 { green(pen.dark) } else { RED };
    let one = |g: &Ring, x: f32, y: f32| -> Result<()> {
        pen.ring(x, y, 27.0, 5.5, g.full, colour(g))?;
        pen.symbol(g.symbol, rect(x - 13.0, y - 13.0, x + 13.0, y + 13.0), 24.0, ink, 0.9)?;
        if g.charging {
            pen.dot(x, y - 27.0, 8.0, &pen.brush(ground(pen.dark), 1.0)?.cast()?);
            pen.symbol(Symbol::Bolt, rect(x - 7.0, y - 34.0, x + 7.0, y - 20.0), 13.0, colour(g), 1.0)?;
        }
        Ok(())
    };
    match size {
        Size::Small => {
            for (i, g) in rings.iter().take(4).enumerate() {
                one(g, 45.0 + (i % 2) as f32 * 74.0, 45.0 + (i / 2) as f32 * 74.0)?;
            }
        }
        Size::Medium => {
            for (i, g) in rings.iter().take(4).enumerate() {
                let x = 14.0 + (i as f32 + 0.5) * 79.0;
                one(g, x, 63.0)?;
                pen.text(&g.value, rect(x - 38.0, 101.0, x + 40.0, 129.0), 20.0, 400, 0, ink, 1.0)?;
            }
        }
        Size::Large => {
            for (i, g) in rings.iter().take(5).enumerate() {
                let y = 17.0 + i as f32 * 62.0;
                let mid = y + 31.0;
                if i > 0 {
                    pen.fill(rect(EDGE, y, WIDE - EDGE, y + 1.0 / pen.s), 0.0, &pen.brush(ink, 0.12)?.cast()?);
                }
                pen.symbol(g.symbol, rect(EDGE, mid - 14.0, EDGE + 28.0, mid + 14.0), 25.0, ink, 0.9)?;
                pen.text(&g.name, rect(EDGE + 40.0, y, 236.0, y + 62.0), 14.0, 500, -1, ink, 1.0)?;
                pen.text(&g.value, rect(236.0, y, 286.0, y + 62.0), 14.0, 500, 1, ink, 0.6)?;
                let l = WIDE - EDGE - 31.0;
                let shell = D2D1_ROUNDED_RECT { rect: pen.px(rect(l, mid - 6.5, l + 27.0, mid + 6.5)), radiusX: 4.0 * pen.s, radiusY: 4.0 * pen.s };
                unsafe { pen.ctx.DrawRoundedRectangle(&shell, &pen.brush(ink, 0.5)?, pen.s, None) };
                pen.fill(rect(l + 28.5, mid - 2.5, l + 30.5, mid + 2.5), 1.0, &pen.brush(ink, 0.5)?.cast()?);
                pen.fill(rect(l + 2.0, mid - 4.5, l + 2.0 + 23.0 * g.full.clamp(0.08, 1.0), mid + 4.5), 2.0, &pen.brush(colour(g), 1.0)?.cast()?);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(sizes: &[Size]) -> Vec<Tile> {
        sizes.iter().enumerate().map(|(i, s)| Tile { id: i as u32, kind: Kind::Weather, size: *s }).collect()
    }

    fn ids(t: &[Tile]) -> Vec<u32> {
        t.iter().map(|t| t.id).collect()
    }

    #[test]
    fn small_ones_share_a_row_only_when_they_follow_each_other() {
        use Size::*;
        assert_eq!(pack([Medium, Small, Small, Large].into_iter()), (vec![(0.0, 0.0), (0.0, 180.0), (180.0, 180.0), (0.0, 360.0)], 704.0));
        assert_eq!(pack([Small, Medium, Small].into_iter()), (vec![(0.0, 0.0), (0.0, 180.0), (0.0, 360.0)], 524.0));
        assert_eq!(pack([].into_iter()), (vec![], 0.0));
    }

    #[test]
    fn one_goes_where_its_let_go() {
        use Size::*;
        let list = tiles(&[Medium, Small, Small, Medium]);
        // The last one, up over the first, and the right small one to the left.
        assert_eq!(ids(&moved(&list, 3, 172.0, 60.0)), [3, 0, 1, 2]);
        assert_eq!(ids(&moved(&list, 2, 80.0, 262.0)), [0, 2, 1, 3]);
        assert_eq!(ids(&moved(&list, 1, 85.0, 266.0)), [0, 1, 2, 3]);
        assert_eq!(ids(&moved(&list, 9, 0.0, 0.0)), [0, 1, 2, 3]);
    }

    #[test]
    fn every_card_reads_back_from_the_settings_and_nonsense_doesnt() {
        for kind in Kind::ALL {
            for &size in kind.sizes() {
                let t = Tile { id: 7, kind, size };
                assert_eq!(Tile::read(&t.words(), 7), Some(t));
            }
        }
        for bad in ["", "weather", "clock-large", "toaster-small"] {
            assert_eq!(Tile::read(bad, 1), None);
        }
    }

    #[test]
    fn near_the_screens_edge_a_short_pull_reaches_the_next_size() {
        let at = |by: f32, room: f32| nearest(Kind::Weather, Size::Small.dips().0 + pull(by, room, 1.0), 164.0, Size::Small);
        assert_eq!(at(17.0, 18.0), Size::Medium);
        assert_eq!(at(3.0, 18.0), Size::Small);
        assert_eq!(at(17.0, 600.0), Size::Small);
        assert_eq!(pull(-40.0, 18.0, 1.0), -40.0);
    }

    #[test]
    fn pulling_the_corner_picks_the_nearest_size() {
        assert_eq!(nearest(Kind::Weather, 200.0, 170.0, Size::Medium), Size::Small);
        assert_eq!(nearest(Kind::Weather, 330.0, 200.0, Size::Small), Size::Medium);
        assert_eq!(nearest(Kind::Weather, 330.0, 300.0, Size::Small), Size::Large);
        assert_eq!(nearest(Kind::Clock, 330.0, 300.0, Size::Small), Size::Medium);
        // Halfway it stays what it is, from either side.
        for now in [Size::Small, Size::Medium] {
            assert_eq!(nearest(Kind::Clock, 252.0, 164.0, now), now);
            assert_eq!(nearest(Kind::Clock, 256.0, 164.0, now), now);
        }
        assert_eq!(within(Kind::Clock, 400.0, 300.0), (WIDE, SIDE));
        assert_eq!(within(Kind::Weather, 100.0, 300.0), (SIDE, 300.0));
    }

    #[test]
    fn hands_point_at_the_time() {
        let f = Face { x: 0.0, y: 0.0, half: 71.0, seconds: 15.0 * 3600.0 + 30.0 * 60.0 + 15.0 };
        let [h, m, s] = f.turns();
        assert!((h - 105.125).abs() < 0.01 && (m - 181.5).abs() < 0.01 && (s - 90.0).abs() < 0.1);
    }
}
