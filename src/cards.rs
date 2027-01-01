//! What a widget's panel under the bar along the top shows: the weather on a piece of sky, small
//! price charts, rings for batteries. Drawn inside a menu (see `Entry::Card`), in DIPs. They grow
//! into place as the panel opens, and the weather keeps moving a little.

/// The larger cards in the notification center.
pub mod tile;
pub mod signs;
pub mod motion;
pub mod win;

use crate::gfx::{Upright as _, Formats as _};
use crate::symbols::Symbol;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::*;

pub type Rgb = (f32, f32, f32);
const WHITE: Rgb = (1.0, 1.0, 1.0);
const SUN: Rgb = (1.0, 0.80, 0.20);
const DROP: Rgb = (0.45, 0.82, 1.0);
const RED: Rgb = (0.96, 0.26, 0.23);
const ORANGE: Rgb = (0.98, 0.57, 0.12);

pub fn green(dark: bool) -> Rgb {
    if dark { (0.19, 0.82, 0.35) } else { (0.13, 0.66, 0.28) }
}

/// The badge a stock's change stands on, and its letters: they stand out 4.5 times or more.
pub fn badge(up: bool, dark: bool) -> (Rgb, Rgb) {
    match (up, dark) {
        (true, true) => ((0.19, 0.82, 0.35), (0.02, 0.17, 0.06)),
        (true, false) => ((0.09, 0.50, 0.19), WHITE),
        (false, true) => ((1.0, 0.41, 0.38), (0.22, 0.02, 0.02)),
        (false, false) => ((0.78, 0.13, 0.11), WHITE),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Card {
    Weather(Weather),
    Quote { symbol: String, name: String, price: String, change: String, up: bool, points: Vec<f32>, before: f32 },
    /// Up to four beside each other.
    Rings(Vec<Ring>),
    /// How the PC is connected: lit while it is.
    Link { symbol: Symbol, title: String, detail: String, on: bool },
    /// One of a few things to pick, or to do: a round symbol and its name, lit if it's the one in use.
    Choice { symbol: Symbol, title: String, on: bool },
    /// A number over time (each point 0-1). `room` is the longest `value` to keep room for; `top` is
    /// what the top of the chart stands for, and `shown` the same as it's drawn, on its way there.
    Graph { symbol: Symbol, title: String, value: String, room: &'static str, detail: String, points: Vec<f32>, top: f32, shown: f32, color: Rgb },
    /// How much of an allowance is used.
    /// `pic`: whose it is. `gone`: how much of its time has gone by.
    Dial { title: String, detail: String, value: String, full: f32, pic: Option<crate::menu::Pic>, gone: Option<f32> },
    /// `badge`: a small logo on the picture's corner (where a download comes from).
    Song { pic: Option<crate::menu::Pic>, badge: Option<crate::menu::Pic>, title: String, artist: String, at: Option<(f32, String, String)> },
}

/// One hour or day ahead: its name, the weather code, by day, and the low and high (or the hour's
/// temperature, twice).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    pub name: String,
    pub code: u32,
    pub day: bool,
    pub low: f32,
    pub high: f32,
    /// What more it says when clicked: label and value.
    pub more: Vec<(String, String)>,
}

thread_local! {
    /// The part of the open weather panel that was clicked (0: none; 1: now; then the hours, then
    /// the days).
    static WEATHER_PICK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How round a clicked part's light is.
pub const PART_ROUND: f32 = 8.0;

/// How bright the light under the mouse is, and the clicked part's: faint and clear, as Windows'
/// own lists tell the two apart.
pub const UNDER_MOUSE: f32 = 0.05;
pub const CLICKED: f32 = 0.17;

/// One more than the last part.
pub const PARTS: usize = 24;

thread_local! {
    /// How far each part is under the mouse, while the panel they're on is drawn.
    static HOVERED: std::cell::Cell<[f32; PARTS]> = const { std::cell::Cell::new([0.0; PARTS]) };
}

/// Tells the panel about to be drawn which parts are under the mouse. It draws their light itself,
/// behind their words.
pub fn hover_weather(parts: [f32; PARTS]) {
    HOVERED.set(parts);
}

pub fn hovered(k: usize) -> f32 {
    HOVERED.get().get(k).copied().unwrap_or(0.0)
}

pub const PICK_NOW: usize = 1;
pub const PICK_HOUR: usize = 2;
pub const PICK_DAY: usize = 8;

/// Shows more about part `k`, or puts it away if it's showing. 0 puts it away.
pub fn pick_weather(k: usize) {
    WEATHER_PICK.set(if WEATHER_PICK.get() == k { 0 } else { k });
}

pub fn weather_picked() -> usize {
    WEATHER_PICK.get()
}

/// The tallest a clicked part's details are (a day's six lines), with the gap above.
pub const MOST_DETAILS: f32 = 30.0 + 3.0 * 36.0 + 4.0;

/// How long the details take to move to another part.
const TWEEN_MS: f32 = 240.0;

#[derive(Clone, Copy)]
struct Tween {
    /// The height they set off from.
    tall: f32,
    /// The part whose words are on their way out (0: none were showing), and how visible it was.
    was: usize,
    was_a: f32,
    at: std::time::Instant,
}

thread_local! {
    static TWEEN: std::cell::Cell<Option<Tween>> = const { std::cell::Cell::new(None) };
}

/// The details change from part `was`, `tall` DIPs tall, to what's clicked now.
pub fn tween_details(was: usize, tall: f32) {
    // Clicked again before the last change was through: it carries on with what can be seen.
    let (was, was_a) = match tween() {
        Some(t) if t.u < 0.3 && t.was != 0 => (t.was, t.old_a()),
        Some(t) => (was, t.new_a()),
        None => (was, 1.0),
    };
    let moves = crate::motion::windows_animates() && !crate::motion::reduced();
    TWEEN.set(moves.then(|| Tween { tall, was, was_a, at: std::time::Instant::now() }));
}

/// Where that movement is.
#[derive(Clone, Copy)]
struct Moved {
    tall: f32,
    was: usize,
    was_a: f32,
    /// 0..1 of the time, and of the way (quick at first, settling gently).
    u: f32,
    p: f32,
}

impl Moved {
    fn old_a(&self) -> f32 {
        self.was_a * (1.0 - self.u / 0.4).max(0.0)
    }

    fn new_a(&self) -> f32 {
        ((self.u - 0.2) / 0.8).clamp(0.0, 1.0)
    }
}

fn tween() -> Option<Moved> {
    let t = TWEEN.get()?;
    let u = t.at.elapsed().as_secs_f32() * 1000.0 / TWEEN_MS;
    if u >= 1.0 {
        TWEEN.set(None);
        return None;
    }
    Some(Moved { tall: t.tall, was: t.was, was_a: t.was_a, u, p: 1.0 - (1.0 - u).powi(3) })
}

/// The details are still moving.
pub fn details_moving() -> bool {
    tween().is_some()
}

/// How bright part `k`'s own light is while `picked` is the clicked one: it fades in there and out
/// of the one before, each in its place.
pub fn clicked_light(k: usize, picked: usize) -> f32 {
    let change = tween().filter(|t| t.was != picked).map(|t| (t.was, t.p));
    CLICKED * match change {
        Some((_, p)) if k == picked => p,
        Some((was, p)) if k == was => 1.0 - p,
        None if k == picked => 1.0,
        _ => 0.0,
    }
}

/// One of the details' words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    Name,
    Label(usize),
    Value(usize),
}

/// The words to draw as details go from `old` to `new`, each with how visible it is: what's the
/// same in both doesn't move, the rest gives way softly.
fn changing<'a>(old: (&'a str, &'a [(String, String)]), new: (&'a str, &'a [(String, String)]), old_a: f32, new_a: f32) -> Vec<(Line, &'a str, f32)> {
    let word = |d: (&'a str, &'a [(String, String)]), line: Line| match line {
        Line::Name => Some(d.0),
        Line::Label(i) => d.1.get(i).map(|m| m.0.as_str()),
        Line::Value(i) => d.1.get(i).map(|m| m.1.as_str()),
    };
    let lines = (0..old.1.len().max(new.1.len())).flat_map(|i| [Line::Label(i), Line::Value(i)]);
    let mut out = vec![];
    for line in std::iter::once(Line::Name).chain(lines) {
        let (a, b) = (word(old, line), word(new, line));
        if a == b {
            out.extend(b.map(|t| (line, t, 1.0)));
        } else {
            out.extend(a.filter(|_| old_a > 0.0).map(|t| (line, t, old_a)));
            out.extend(b.filter(|_| new_a > 0.0).map(|t| (line, t, new_a)));
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    pub city: String,
    pub temp: String,
    pub word: String,
    pub range: String,
    pub code: u32,
    pub day: bool,
    pub hours: Vec<Ahead>,
    pub days: Vec<Ahead>,
    /// Something to say below (it couldn't update).
    pub note: Option<String>,
    /// All of the panel it's on is the sky: it needs none of its own.
    pub bare: bool,
    /// What more the current reading says when clicked.
    pub more: Vec<(String, String)>,
    /// What's been clicked (see `pick_weather`).
    pub picked: usize,
}

impl Weather {
    /// The clicked part: its name and what more it says.
    pub fn shown(&self) -> Option<(&str, &[(String, String)])> {
        self.details(self.picked)
    }

    pub(crate) fn details(&self, k: usize) -> Option<(&str, &[(String, String)])> {
        let (name, more) = match k {
            PICK_NOW => (crate::lang::t("Now"), &self.more),
            k if (PICK_HOUR..PICK_DAY).contains(&k) => self.hours.get(k - PICK_HOUR).map(|a| (a.name.as_str(), &a.more))?,
            k if k >= PICK_DAY => self.days.get(k - PICK_DAY).map(|a| (a.name.as_str(), &a.more))?,
            _ => return None,
        };
        (!more.is_empty()).then_some((name, more.as_slice()))
    }

    /// The details' words this frame, each with how visible it is.
    pub fn lines(&self) -> Vec<(Line, &str, f32)> {
        let Some(new) = self.shown() else { return vec![] };
        match tween() {
            // From one part to another.
            Some(t) if let Some(old) = self.details(t.was) => changing(old, new, t.old_a(), t.new_a()),
            // Opening, they fade in; at rest they're simply there.
            t => changing(new, new, 0.0, 0.0).into_iter().map(|(l, w, _)| (l, w, t.map_or(1.0, |t| t.p))).collect(),
        }
    }

    /// Where part `k` is on a card `width` wide, from its top left: what's lit when it's been
    /// clicked and what's lit under the mouse, so the two are one shape.
    fn part(&self, k: usize, width: f32) -> D2D_RECT_F {
        if k == PICK_NOW {
            rect(6.0, 6.0, width - 6.0, NOW_H - 5.0)
        } else if k < PICK_DAY {
            let cell = (width - 16.0) / self.hours.len().max(1) as f32;
            let x = 8.0 + (k - PICK_HOUR) as f32 * cell;
            rect(x + 1.0, NOW_H + 4.0, x + cell - 1.0, NOW_H + 71.0)
        } else {
            let days = NOW_H + if self.hours.is_empty() { 0.0 } else { HOURS_H } + 7.0;
            let y = days + (k - PICK_DAY) as f32 * DAY_H;
            rect(8.0, y + 1.0, width - 8.0, y + DAY_H - 1.0)
        }
    }

    /// How tall they are this frame.
    pub fn shown_now(&self) -> f32 {
        match tween() {
            Some(t) => t.tall + (self.shown_height() - t.tall) * t.p,
            None => self.shown_height(),
        }
    }

    /// How tall the clicked part's details are.
    pub fn shown_height(&self) -> f32 {
        self.shown().map_or(0.0, |(_, more)| 30.0 + more.len().div_ceil(2) as f32 * 36.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub symbol: Symbol,
    pub name: String,
    pub value: String,
    pub full: f32,
    pub charging: bool,
    /// Bubbles run in it (still on its way up, and battery animations are on).
    pub fizzes: bool,
}

const NOW_H: f32 = 92.0;
const HOURS_H: f32 = 74.0;
const DAY_H: f32 = 27.0;
const NOTE_H: f32 = 22.0;

impl Card {
    /// What can be clicked on it, from its top left corner.
    pub fn spots(&self) -> Vec<crate::cards::win::Spot> {
        let Card::Weather(w) = self else { return vec![] };
        let width = self.width();
        let hours = (0..w.hours.len()).map(|i| (PICK_HOUR + i, w.hours[i].name.as_str()));
        let days = (0..w.days.len()).map(|i| (PICK_DAY + i, w.days[i].name.as_str()));
        std::iter::once((PICK_NOW, w.temp.as_str())).chain(hours).chain(days)
            // (Only what says more when clicked.)
            .filter(|p| w.details(p.0).is_some())
            .map(|(k, what)| crate::cards::win::Spot { id: crate::cards::win::PICK + k, what: what.into(), stay: true, area: w.part(k, width), on_card: true })
            .collect()
    }

    pub fn height(&self) -> f32 {
        match self {
            Card::Weather(w) => {
                let hours = if w.hours.is_empty() { 0.0 } else { HOURS_H };
                let days = if w.days.is_empty() { 0.0 } else { w.days.len() as f32 * DAY_H + 14.0 };
                NOW_H + hours + days + w.shown_now() + if w.note.is_some() { NOTE_H } else { 0.0 }
            }
            Card::Quote { .. } => 48.0,
            Card::Rings(_) => 104.0,
            Card::Link { .. } => 58.0,
            Card::Choice { .. } => 40.0,
            Card::Graph { .. } => 68.0,
            Card::Dial { .. } => 62.0,
            Card::Song { at, .. } => if at.is_some() { 112.0 } else { 82.0 },
        }
    }

    pub fn width(&self) -> f32 {
        match self {
            Card::Weather(_) => 316.0,
            Card::Song { .. } => 300.0,
            Card::Choice { .. } => 196.0,
            Card::Rings(r) => (r.len() as f32 * 78.0).max(236.0),
            _ => 290.0,
        }
    }

    /// It keeps moving while it shows.
    pub fn lively(&self) -> bool {
        self.fizzes() || matches!(self, Card::Weather(_) if !crate::motion::reduced())
    }

    /// Bubbles run in it: it's drawn in step with the screen.
    pub fn fizzes(&self) -> bool {
        matches!(self, Card::Rings(r) if r.iter().any(|g| g.fizzes))
    }

    /// Draws it in `r` (DIPs). `seconds`: since the panel opened.
    pub fn draw(&self, pen: &Pen, r: D2D_RECT_F, seconds: f32) -> Result<()> {
        let grown = if crate::motion::reduced() { 1.0 } else { settle(seconds / 0.7) };
        match self {
            Card::Weather(w) => pen.weather(w, r, grown, if crate::motion::reduced() { 0.0 } else { seconds }),
            Card::Quote { symbol, name, price, change, up, points, before } => pen.quote(r, [symbol, name, price, change], *up, points, *before, grown),
            Card::Rings(rings) => pen.rings(rings, r, grown, seconds),
            Card::Link { symbol, title, detail, on } => pen.link(r, *symbol, title, detail, *on, grown),
            Card::Choice { symbol, title, on } => pen.choice(r, *symbol, title, *on, grown),
            Card::Graph { symbol, title, value, room, detail, points, shown, color, .. } => pen.graph(r, *symbol, [title, value, detail], room, points, *shown, *color, grown),
            Card::Dial { title, detail, value, full, .. } => pen.dial(r, [title, detail, value], *full, grown),
            Card::Song { pic, title, artist, at, .. } => pen.song(r, pic.as_ref(), title, artist, at.as_ref()),
        }
    }
}

/// 0 to 1, quick at first and settling gently.
fn settle(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

// Every sky has something that moves: clouds drift, the sun turns, the moon floats, fog
// shifts, rain and snow fall.

/// How far to the side a cloud or a bank of fog is, `t` seconds on, `k` across: far enough to
/// see, and slow enough not to be busy. (Nothing at 0, where it stands still.)
pub(crate) fn drift(t: f32, k: f32) -> f32 {
    (t * 1.4).sin() * 0.07 * k
}

/// How far up or down the moon has floated.
pub(crate) fn afloat(t: f32, k: f32) -> f32 {
    (t * 1.1).sin() * 0.045 * k
}

/// The colours of the sky, top and bottom.
pub fn sky(code: u32, day: bool) -> (Rgb, Rgb) {
    match (code, day) {
        (0 | 1, true) => ((0.16, 0.47, 0.86), (0.42, 0.70, 0.95)),
        (0 | 1, false) => ((0.05, 0.08, 0.22), (0.18, 0.24, 0.46)),
        (2, true) => ((0.24, 0.49, 0.78), (0.50, 0.70, 0.88)),
        (2, false) => ((0.08, 0.11, 0.23), (0.23, 0.28, 0.44)),
        (71..=77 | 85 | 86, true) => ((0.42, 0.56, 0.72), (0.62, 0.73, 0.84)),
        (51..=99, true) => ((0.22, 0.32, 0.43), (0.38, 0.49, 0.60)),
        (51..=99, false) => ((0.09, 0.12, 0.18), (0.21, 0.27, 0.36)),
        (_, true) => ((0.33, 0.45, 0.58), (0.52, 0.63, 0.73)),
        (_, false) => ((0.11, 0.14, 0.20), (0.25, 0.30, 0.39)),
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (mix(a.0, b.0, t), mix(a.1, b.1, t), mix(a.2, b.2, t))
}

/// The colour of a temperature `t` of the way from the week's lowest to its highest.
fn warmth(t: f32) -> Rgb {
    let (cool, mild, warm) = ((0.42, 0.80, 0.98), (0.98, 0.85, 0.35), (0.99, 0.58, 0.20));
    if t < 0.5 { blend(cool, mild, t * 2.0) } else { blend(mild, warm, t * 2.0 - 1.0) }
}

/// What the top of a chart of a share (0-1) that's mostly small stands for, so the line uses its
/// height: a little above the highest shown, and never less than 30%.
pub fn top_of(points: &[f32]) -> f32 {
    points.iter().rev().take(60).fold(0.0f32, |a, p| a.max(*p)).mul_add(1.25, 0.0).clamp(0.3, 1.0)
}

#[test]
fn a_quiet_chart_is_drawn_larger() {
    assert_eq!([top_of(&[]), top_of(&[0.02, 0.1]), top_of(&[0.4, 0.1]), top_of(&[0.95])], [0.3, 0.3, 0.5, 1.0]);
}

/// Where a chart's `points` are drawn in `r`, with `also` (the line it's compared to) in reach.
fn chart(points: &[f32], also: Option<f32>, r: D2D_RECT_F) -> (Vec<D2D_POINT_2F>, f32) {
    let all = points.iter().copied().chain(also);
    let (low, high) = all.fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p), h.max(p)));
    let span = (high - low).max(f32::EPSILON);
    let y = |p: f32| if high - low <= f32::EPSILON { (r.top + r.bottom) / 2.0 } else { mix(r.bottom, r.top, (p - low) / span) };
    let step = (r.right - r.left) / (points.len().max(2) - 1) as f32;
    (points.iter().enumerate().map(|(i, p)| D2D_POINT_2F { x: r.left + i as f32 * step, y: y(*p) }).collect(), also.map_or(r.bottom, y))
}

thread_local! {
    static SHADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While this is held, white words get a soft shadow under them: on clear dark glass over a
/// light wallpaper they couldn't be read.
pub struct Shade(bool);

impl Shade {
    pub fn under_words(cfg: &crate::config::Config, light: bool) -> Shade {
        Shade(SHADED.replace(cfg.glass().liquid && !light))
    }
}

impl Drop for Shade {
    fn drop(&mut self) {
        SHADED.set(self.0);
    }
}

/// How far down (DIPs) and how strong each layer of that shadow is; nothing unless asked for.
pub fn shade(c: Rgb) -> &'static [(f32, f32)] {
    if SHADED.get() && c.0.min(c.1).min(c.2) > 0.8 { &[(1.6, 0.22), (0.8, 0.38)] } else { &[] }
}

pub struct Pen<'a> {
    pub ctx: &'a ID2D1DeviceContext,
    pub dwrite: &'a IDWriteFactory,
    pub s: f32,
    pub dark: bool,
    pub accent: D2D1_COLOR_F,
}

fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

/// How wide `t` is at `size` pixels (`large`: in the letters for headings), as [`Pen::text`] writes it.
fn text_width(dwrite: &IDWriteFactory, t: &str, size: f32, weight: i32, large: bool) -> Result<f32> {
    unsafe {
        let family = if large { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
        let f = dwrite.text_format(family, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
        let layout = dwrite.text_layout(&t.encode_utf16().collect::<Vec<u16>>(), &f, 9999.0, 99.0)?;
        let mut m = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut m)?;
        Ok(m.widthIncludingTrailingWhitespace)
    }
}

impl Pen<'_> {
    pub(crate) fn ink(&self) -> Rgb {
        if self.dark { WHITE } else { (0.0, 0.0, 0.0) }
    }

    pub(crate) fn brush(&self, c: Rgb, a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a }, None) }
    }

    pub(crate) fn px(&self, r: D2D_RECT_F) -> D2D_RECT_F {
        let s = self.s;
        rect(r.left * s, r.top * s, r.right * s, r.bottom * s)
    }

    fn at(&self, x: f32, y: f32) -> D2D_POINT_2F {
        D2D_POINT_2F { x: x * self.s, y: y * self.s }
    }

    pub(crate) fn fill(&self, r: D2D_RECT_F, round: f32, b: &ID2D1Brush) {
        let round = round * self.s;
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: self.px(r), radiusX: round, radiusY: round }, b) };
    }

    pub(crate) fn dot(&self, x: f32, y: f32, r: f32, b: &ID2D1Brush) {
        unsafe { self.ctx.FillEllipse(&D2D1_ELLIPSE { point: self.at(x, y), radiusX: r * self.s, radiusY: r * self.s }, b) };
    }

    /// Text in `r`; `align` -1 left, 0 centred, 1 right. Cut short with dots if it doesn't fit.
    pub(crate) fn text(&self, t: &str, r: D2D_RECT_F, size: f32, weight: i32, align: i32, c: Rgb, a: f32) -> Result<()> {
        unsafe {
            let family = if size > 19.0 { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
            let f = self.dwrite.text_format(family, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * self.s, crate::lang::locale())?;
            f.SetTextAlignment(match align {
                -1 => DWRITE_TEXT_ALIGNMENT_LEADING,
                0 => DWRITE_TEXT_ALIGNMENT_CENTER,
                _ => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &self.dwrite.CreateEllipsisTrimmingSign(&f)?)?;
            let wide: Vec<u16> = t.encode_utf16().collect();
            for &(down, strength) in shade(c) {
                let under = rect(r.left, r.top + down, r.right, r.bottom + down);
                self.ctx.say(&wide, &f, &self.px(under), &self.brush((0.0, 0.0, 0.0), strength * a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            }
            self.ctx.say(&wide, &f, &self.px(r), &self.brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }

    /// How wide `t` is (as [`Self::text`] writes it).
    pub(crate) fn width(&self, t: &str, size: f32, weight: i32) -> Result<f32> {
        Ok(text_width(self.dwrite, t, size * self.s, weight, size > 19.0)? / self.s)
    }

    pub(crate) fn symbol(&self, symbol: Symbol, r: D2D_RECT_F, size: f32, c: Rgb, a: f32) -> Result<()> {
        crate::symbols::draw(self.ctx, symbol, self.px(r), size * self.s, &self.brush(c, a)?.cast()?)
    }

    fn gradient(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Rgb, f32)]) -> Result<ID2D1Brush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops.iter().map(|(position, c, a)| D2D1_GRADIENT_STOP { position: *position, color: D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: *a } }).collect();
        unsafe {
            let plain: ID2D1RenderTarget = self.ctx.cast()?;
            let stops = plain.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: self.at(from.0, from.1), endPoint: self.at(to.0, to.1) };
            self.ctx.CreateLinearGradientBrush(&line, None, &stops)?.cast()
        }
    }

    fn round_line(&self) -> Result<ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, ..Default::default() };
        unsafe { self.ctx.GetFactory()?.CreateStrokeStyle(&props, None) }
    }

    /// A ring around (x, y), `full` of it (0-1) in `c`, from the top clockwise.
    fn ring(&self, x: f32, y: f32, radius: f32, width: f32, full: f32, c: Rgb) -> Result<()> {
        unsafe {
            let whole = D2D1_ELLIPSE { point: self.at(x, y), radiusX: radius * self.s, radiusY: radius * self.s };
            self.ctx.DrawEllipse(&whole, &self.brush(self.ink(), 0.12)?, width * self.s, None);
            if full >= 0.995 {
                self.ctx.DrawEllipse(&whole, &self.brush(c, 1.0)?, width * self.s, None);
            } else if full > 0.0 {
                let (sin, cos) = (full.max(0.01) * std::f32::consts::TAU).sin_cos();
                let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
                let sink = shape.Open()?;
                sink.BeginFigure(self.at(x, y - radius), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: self.at(x + radius * sin, y - radius * cos),
                    size: D2D_SIZE_F { width: radius * self.s, height: radius * self.s },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if full > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.ctx.DrawGeometry(&shape, &self.brush(c, 1.0)?, width * self.s, &self.round_line()?);
            }
        }
        Ok(())
    }

    /// A line through `points` in `c`, with its colour fading out below it down to `foot`.
    fn curve(&self, points: &[D2D_POINT_2F], foot: f32, c: Rgb, width: f32, a: f32) -> Result<()> {
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return Ok(()) };
        if points.len() < 2 {
            return Ok(());
        }
        let top = points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        unsafe {
            let shape = |closed: bool| -> Result<ID2D1PathGeometry> {
                let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
                let sink = shape.Open()?;
                sink.BeginFigure(self.at(first.x, first.y), if closed { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                for p in &points[1..] {
                    sink.AddLine(self.at(p.x, p.y));
                }
                if closed {
                    sink.AddLine(self.at(last.x, foot));
                    sink.AddLine(self.at(first.x, foot));
                }
                sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
                sink.Close()?;
                Ok(shape)
            };
            self.ctx.FillGeometry(&shape(true)?, &self.gradient((0.0, top), (0.0, foot), &[(0.0, c, 0.34 * a), (1.0, c, 0.0)])?, None);
            self.ctx.DrawGeometry(&shape(false)?, &self.brush(c, a)?, width * self.s, &self.round_line()?);
        }
        Ok(())
    }

    /// Filled with `c` from the smooth line through `points` down to `foot`.
    fn water(&self, points: &[D2D_POINT_2F], foot: f32, c: Rgb, a: f32) -> Result<()> {
        let (Some(first), Some(last)) = (points.first(), points.last()) else { return Ok(()) };
        unsafe {
            let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.BeginFigure(self.at(first.x, foot), D2D1_FIGURE_BEGIN_FILLED);
            points.iter().for_each(|p| sink.AddLine(self.at(p.x, p.y)));
            sink.AddLine(self.at(last.x, foot));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            self.ctx.FillGeometry(&shape, &self.brush(c, a)?, None);
        }
        Ok(())
    }

    fn stroke(&self, points: &[D2D_POINT_2F], c: Rgb, width: f32, a: f32) -> Result<()> {
        let b = self.brush(c, a)?;
        for pair in points.windows(2) {
            unsafe { self.ctx.DrawLine(self.at(pair[0].x, pair[0].y), self.at(pair[1].x, pair[1].y), &b, width * self.s, None) };
        }
        Ok(())
    }

    /// A bubble in liquid: clear, with a bright rim.
    fn bubble(&self, x: f32, y: f32, r: f32, q: f32, own: f32) -> Result<()> {
        self.dot(x, y, r, &self.brush((1.0, 0.91, 0.75), 0.24 + 0.2 * own)?.cast()?);
        let rim = self.brush((1.0, 0.98, 0.92), 0.55 + 0.35 * q)?;
        unsafe { self.ctx.DrawEllipse(&D2D1_ELLIPSE { point: self.at(x, y), radiusX: r * self.s, radiusY: r * self.s }, &rim, 0.8 * self.s, None) };
        Ok(())
    }

    fn cloud(&self, x: f32, y: f32, k: f32, c: Rgb) -> Result<()> {
        let b: ID2D1Brush = self.brush(c, 1.0)?.cast()?;
        self.dot(x - 0.22 * k, y + 0.10 * k, 0.17 * k, &b);
        self.dot(x - 0.02 * k, y - 0.03 * k, 0.24 * k, &b);
        self.dot(x + 0.23 * k, y + 0.08 * k, 0.19 * k, &b);
        self.fill(rect(x - 0.24 * k, y + 0.05 * k, x + 0.25 * k, y + 0.27 * k), 0.10 * k, &b);
        Ok(())
    }

    /// The weather `code` as a small coloured picture around (x, y), `k` across. `t`: seconds, for
    /// the sun's turning and the falling drops.
    fn sky_picture(&self, code: u32, day: bool, x: f32, y: f32, k: f32, t: f32) -> Result<()> {
        self.sky_beside(code, day, x, y, k, t, WHITE)
    }

    /// The same beside words in `ink`. Where that's dark it stands on light glass, and its white
    /// clouds are greyed to be seen.
    #[allow(clippy::too_many_arguments)]
    fn sky_beside(&self, code: u32, day: bool, x: f32, y: f32, k: f32, t: f32, ink: Rgb) -> Result<()> {
        let sun = |x: f32, y: f32, k: f32| -> Result<()> {
            let b: ID2D1Brush = self.brush(SUN, 1.0)?.cast()?;
            self.dot(x, y, 0.21 * k, &b);
            let line = self.round_line()?;
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4 + t * 0.4).sin_cos();
                unsafe { self.ctx.DrawLine(self.at(x + 0.31 * k * cos, y + 0.31 * k * sin), self.at(x + 0.41 * k * cos, y + 0.41 * k * sin), &b, 0.07 * k * self.s, &line) };
            }
            Ok(())
        };
        let moon = |x: f32, y: f32, k: f32| {
            let y = y + afloat(t, k);
            self.symbol(Symbol::Moon, rect(x - k / 2.0, y - k / 2.0, x + k / 2.0, y + k / 2.0), 0.8 * k, (0.98, 0.92, 0.70), 1.0)
        };
        let dim = (ink != WHITE).then_some((0.60, 0.66, 0.75));
        let (white, grey) = (dim.unwrap_or(WHITE), dim.unwrap_or((0.90, 0.93, 0.97)));
        match code {
            0 => if day { sun(x, y, k) } else { moon(x, y, k) },
            1 | 2 => {
                let (dx, dy, small) = (0.17 * k, -0.15 * k, 0.72 * k);
                if day { sun(x + dx, y + dy, small)? } else { moon(x + dx, y + dy, small)? }
                self.cloud(x - 0.08 * k + drift(t, k), y + 0.10 * k, k * 0.92, white)
            }
            45 | 48 => {
                self.cloud(x, y - 0.10 * k, k * 0.9, grey)?;
                let b: ID2D1Brush = self.brush(white, 0.75)?.cast()?;
                for (i, half) in [0.32, 0.22].into_iter().enumerate() {
                    let top = y + (0.24 + i as f32 * 0.13) * k;
                    // (The two banks pass each other.)
                    let x = x + if i == 0 { drift(t, k) } else { -drift(t, k) };
                    self.fill(rect(x - half * k, top, x + half * k, top + 0.06 * k), 0.03 * k, &b);
                }
                Ok(())
            }
            51.. => {
                let snow = matches!(code, 71..=77 | 85 | 86);
                let b: ID2D1Brush = self.brush(if snow { white } else { DROP }, 0.95)?.cast()?;
                let line = self.round_line()?;
                for i in 0..3 {
                    // Each falls in its own time, and is hidden by the cloud as it starts again.
                    let way = (t * if snow { 0.35 } else { 0.9 } + i as f32 * 0.37 + 0.45).fract();
                    let (px, py) = (x + (i as f32 - 1.0) * 0.20 * k, y + (0.10 + 0.34 * way) * k);
                    if snow {
                        self.dot(px, py, 0.045 * k, &b);
                    } else {
                        unsafe { self.ctx.DrawLine(self.at(px, py), self.at(px - 0.03 * k, py + 0.10 * k), &b, 0.055 * k * self.s, &line) };
                    }
                }
                self.cloud(x + 0.5 * drift(t, k), y - 0.12 * k, k * 0.95, grey)?;
                if code >= 95 {
                    self.symbol(Symbol::Bolt, rect(x - 0.2 * k, y + 0.02 * k, x + 0.2 * k, y + 0.42 * k), 0.42 * k, SUN, if (t * 0.7).fract() < 0.06 && t > 0.0 { 0.35 } else { 1.0 })?;
                }
                Ok(())
            }
            _ => self.cloud(x + drift(t, k), y - 0.03 * k, k * 1.05, grey),
        }
    }

    fn weather(&self, w: &Weather, r: D2D_RECT_F, grown: f32, t: f32) -> Result<()> {
        // Without its sky it stands on the glass, in the glass's ink.
        let fg = if w.bare { self.ink() } else { WHITE };
        if !w.bare {
            let (top, bottom) = sky(w.code, w.day);
            self.fill(r, 9.0, &self.gradient((r.left, r.top), (r.left, r.bottom), &[(0.0, top, 0.94), (1.0, bottom, 0.94)])?);
        }
        let (l, rt) = (r.left + 14.0, r.right - 14.0);
        self.text(&w.city, rect(l, r.top + 10.0, rt - 70.0, r.top + 28.0), 13.5, 600, -1, fg, 1.0)?;
        self.text(&w.temp, rect(l - 1.0, r.top + 25.0, rt - 70.0, r.top + 67.0), 38.0, 300, -1, fg, 1.0)?;
        self.text(&format!("{}   {}", w.word, w.range), rect(l, r.top + 66.0, rt, r.top + 84.0), 12.0, 500, -1, fg, 0.9)?;
        self.sky_beside(w.code, w.day, rt - 28.0, r.top + 40.0, 58.0, t, fg)?;
        let mut y = r.top + NOW_H;
        let tall = w.shown_now();
        // The clicked part's light and the faint one under the mouse, behind everything on them.
        let picked = if w.shown().is_some() { w.picked } else { 0 };
        for k in PICK_NOW..PARTS {
            let lit = clicked_light(k, picked);
            let a = if lit > 0.0 || k == picked { lit } else { UNDER_MOUSE * hovered(k) };
            if a > 0.0 && w.details(k).is_some() {
                let p = w.part(k, r.right - r.left);
                self.fill(rect(r.left + p.left, r.top + p.top, r.left + p.right, r.top + p.bottom), PART_ROUND, &self.brush(fg, a)?.cast()?);
            }
        }
        let rule = |y: f32| -> Result<()> {
            self.fill(rect(l, y, rt, y + 1.0 / self.s), 0.0, &self.brush(fg, 0.22)?.cast()?);
            Ok(())
        };
        if !w.hours.is_empty() {
            rule(y)?;
            let cell = (rt - l + 12.0) / w.hours.len() as f32;
            for (i, h) in w.hours.iter().enumerate() {
                // One after another.
                let a = ((grown * 1.6) - i as f32 * 0.1).clamp(0.0, 1.0);
                let x = l - 6.0 + i as f32 * cell;
                self.text(&h.name, rect(x, y + 8.0, x + cell, y + 23.0), 11.0, 500, 0, fg, 0.8 * a)?;
                self.sky_beside(h.code, h.day, x + cell / 2.0, y + 37.0, 22.0, 0.0, fg)?;
                self.text(&format!("{:.0}\u{B0}", h.high), rect(x + 3.0, y + 51.0, x + cell, y + 67.0), 12.5, 600, 0, fg, a)?;
            }
            y += HOURS_H;
        }
        if !w.days.is_empty() {
            rule(y)?;
            y += 7.0;
            let (low, high) = w.days.iter().fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d.low), h.max(d.high)));
            let span = (high - low).max(1.0);
            for d in &w.days {
                let row = |a: f32, b: f32| rect(a, y, b, y + DAY_H);
                self.text(&d.name, row(l, l + 54.0), 12.5, 600, -1, fg, 1.0)?;
                self.sky_beside(d.code, true, l + 72.0, y + DAY_H / 2.0, 21.0, 0.0, fg)?;
                self.text(&format!("{:.0}\u{B0}", d.low), row(l + 88.0, l + 122.0), 12.5, 500, 1, fg, 0.72)?;
                self.text(&format!("{:.0}\u{B0}", d.high), row(rt - 34.0, rt), 12.5, 600, 1, fg, 1.0)?;
                let (x0, x1, mid) = (l + 132.0, rt - 40.0, y + DAY_H / 2.0);
                self.fill(rect(x0, mid - 2.0, x1, mid + 2.0), 2.0, &self.brush((0.0, 0.0, 0.0), 0.2)?.cast()?);
                let (from, to) = ((d.low - low) / span, (d.high - low) / span);
                let (a, b) = (mix(x0, x1, from), mix(x0, x1, mix(from, to, grown)).max(mix(x0, x1, from) + 5.0).min(x1));
                self.fill(rect(a.min(b - 5.0), mid - 2.0, b, mid + 2.0), 2.0, &self.gradient((a, mid), (b + 0.01, mid), &[(0.0, warmth(from), 1.0), (1.0, warmth(to), 1.0)])?);
                y += DAY_H;
            }
            y += 7.0;
        }
        if w.shown().is_some() {
            rule(y)?;
            let half = (rt - l) / 2.0;
            for (line, word, a) in w.lines() {
                // (Each line once there's room for it.)
                let (i, value) = match line {
                    Line::Name => {
                        if tall >= 26.0 {
                            self.text(word, rect(l, y + 7.0, rt, y + 25.0), 12.5, 700, -1, fg, a)?;
                        }
                        continue;
                    }
                    Line::Label(i) => (i, false),
                    Line::Value(i) => (i, true),
                };
                let (x, top) = (l + (i % 2) as f32 * half, y + 28.0 + (i / 2) as f32 * 36.0);
                if top + 33.0 > y + tall + 4.0 {
                } else if value {
                    self.text(word, rect(x, top + 15.0, x + half - 4.0, top + 33.0), 13.0, 600, -1, fg, a)?;
                } else {
                    self.text(word, rect(x, top, x + half - 4.0, top + 15.0), 11.0, 500, -1, fg, 0.72 * a)?;
                }
            }
        }
        y += tall;
        if let Some(note) = &w.note {
            self.text(note, rect(l, y - 4.0, rt, y + NOTE_H - 6.0), 11.0, 500, -1, fg, 0.8)?;
        }
        Ok(())
    }

    fn quote(&self, r: D2D_RECT_F, [symbol, name, price, change]: [&String; 4], up: bool, points: &[f32], before: f32, grown: f32) -> Result<()> {
        let c = if up { green(self.dark) } else { RED };
        let (l, rt, ink) = (r.left + 12.0, r.right - 12.0, self.ink());
        self.text(symbol, rect(l, r.top + 6.0, l + 118.0, r.top + 25.0), 13.5, 700, -1, ink, 0.95)?;
        self.text(name, rect(l, r.top + 24.0, l + 118.0, r.top + 41.0), 11.0, 400, -1, ink, 0.62)?;
        let area = rect(l + 127.0, r.top + 10.0, rt - 80.0, r.bottom - 10.0);
        let (line, level) = chart(points, Some(before), area);
        if line.len() > 1 {
            unsafe {
                // Where the day started from.
                self.ctx.DrawLine(self.at(area.left, level), self.at(area.right, level), &self.brush(ink, 0.18)?, 1.0, None);
                // It's drawn from left to right as the panel opens.
                self.ctx.PushAxisAlignedClip(&self.px(rect(area.left - 2.0, r.top, mix(area.left, area.right, grown) + 2.0, r.bottom)), D2D1_ANTIALIAS_MODE_ALIASED);
            }
            let drawn = self.curve(&line, r.bottom - 6.0, c, 1.6, 1.0);
            unsafe { self.ctx.PopAxisAlignedClip() };
            drawn?;
        }
        self.text(price, rect(rt - 76.0, r.top + 5.0, rt, r.top + 23.0), 13.0, 600, 1, ink, 0.95)?;
        let pill = rect(rt - 60.0, r.top + 25.0, rt, r.top + 41.0);
        let (c, on) = badge(up, self.dark);
        self.fill(pill, 5.0, &self.brush(c, 1.0)?.cast()?);
        self.text(change, pill, 11.0, 650, 0, on, 1.0)
    }

    fn rings(&self, rings: &[Ring], r: D2D_RECT_F, grown: f32, seconds: f32) -> Result<()> {
        let cell = (r.right - r.left) / rings.len().max(1) as f32;
        for (i, g) in rings.iter().enumerate() {
            let x = r.left + (i as f32 + 0.5) * cell;
            let c = if g.charging { crate::widgets::fizz::colour((g.full * 100.0).round() as u32, green(self.dark)) } else if g.full > 0.2 { green(self.dark) } else { RED };
            self.ring(x, r.top + 34.0, 24.0, 5.5, g.full * grown, c)?;
            if g.fizzes {
                // Bubbles running up the ring.
                for k in 0..6 {
                    let (q, own) = crate::widgets::fizz::bubble(seconds * 0.6, i * 11 + 3, k);
                    let (sin, cos) = (g.full * grown * q * std::f32::consts::TAU).sin_cos();
                    let out = 24.0 + (own[2] - 0.5) * 3.0;
                    self.dot(x + out * sin, r.top + 34.0 - out * cos, 0.7 + 1.1 * own[1], &self.brush((1.0, 0.97, 0.89), 0.92)?.cast()?);
                }
            }
            self.symbol(g.symbol, rect(x - 12.0, r.top + 22.0, x + 12.0, r.top + 46.0), 21.0, self.ink(), 0.9)?;
            if g.charging {
                // A bolt at the top, in a gap in the ring.
                self.symbol(Symbol::Bolt, rect(x - 8.0, r.top + 2.0, x + 8.0, r.top + 18.0), 15.0, self.ink(), 1.0)?;
            }
            self.text(&g.value, rect(x - cell / 2.0, r.top + 63.0, x + cell / 2.0, r.top + 82.0), 14.0, 600, 0, self.ink(), 0.95)?;
            self.text(&g.name, rect(x - cell / 2.0 + 3.0, r.top + 81.0, x + cell / 2.0 - 3.0, r.top + 97.0), 11.0, 400, 0, self.ink(), 0.62)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn graph(&self, r: D2D_RECT_F, symbol: Symbol, [title, value, detail]: [&String; 3], room: &str, points: &[f32], top: f32, c: Rgb, grown: f32) -> Result<()> {
        let (l, rt, ink) = (r.left + 12.0, r.right - 12.0, self.ink());
        let tile = rect(l, r.top + 8.0, l + 22.0, r.top + 30.0);
        self.fill(tile, 6.5, &self.brush(c, 1.0)?.cast()?);
        self.symbol(symbol, tile, 14.0, WHITE, 1.0)?;
        self.text(title, rect(l + 30.0, r.top + 8.0, l + 120.0, r.top + 30.0), 13.0, 600, -1, ink, 0.95)?;
        // (The chart starts after the longest number, so it stays where it is.)
        let wide = self.width(room, 21.0, 600)?.max(self.width(value, 21.0, 600)?).ceil() + 2.0;
        self.text(value, rect(l, r.top + 32.0, l + wide, r.top + 58.0), 21.0, 600, -1, ink, 0.95)?;
        self.text(detail, rect(l + 120.0, r.top + 8.0, rt, r.top + 26.0), 11.0, 400, 1, ink, 0.62)?;
        let area = rect(l + wide.max(54.0) + 12.0, r.top + 32.0, rt, r.bottom - 8.0);
        // Always the last minute, the newest at the right: a new one fills up from there.
        let step = (area.right - area.left) / 59.0;
        let line: Vec<_> = points.iter().rev().take(60).enumerate().map(|(i, p)| D2D_POINT_2F { x: area.right - i as f32 * step, y: mix(area.bottom, area.top, (p / top.max(0.001)).clamp(0.0, 1.0) * grown) }).collect();
        self.fill(rect(area.left, area.bottom - 1.0 / self.s, area.right, area.bottom), 0.0, &self.brush(ink, 0.16)?.cast()?);
        crate::gfx::righted(&self.ctx, (area.left + area.right) / 2.0 * self.s, || {
            // Before the first number there's no telling: that one is carried back, faintly.
            if let Some(first) = line.last().filter(|p| p.x > area.left + 0.5) {
                self.curve(&[D2D_POINT_2F { x: area.left, y: first.y }, *first], area.bottom, c, 1.6, 0.5)?;
            }
            self.curve(&line, area.bottom, c, 1.6, 1.0)
        })
    }

    fn link(&self, r: D2D_RECT_F, symbol: Symbol, title: &str, detail: &str, on: bool, grown: f32) -> Result<()> {
        let (x, y) = (r.left + 31.0, (r.top + r.bottom) / 2.0);
        let half = 19.0 * mix(0.8, 1.0, grown);
        let dot = rect(x - half, y - half, x + half, y + half);
        let c = if on { (self.accent.r, self.accent.g, self.accent.b) } else { self.ink() };
        self.fill(dot, half, &self.brush(c, if on { 1.0 } else { 0.14 })?.cast()?);
        self.symbol(symbol, dot, 20.0, if on { WHITE } else { self.ink() }, if on { 1.0 } else { 0.75 })?;
        let l = x + 30.0;
        self.text(title, rect(l, y - 19.0, r.right - 12.0, y), 13.5, 600, -1, self.ink(), 0.95)?;
        self.text(detail, rect(l, y + 1.0, r.right - 12.0, y + 18.0), 11.5, 400, -1, self.ink(), 0.62)
    }

    fn choice(&self, r: D2D_RECT_F, symbol: Symbol, title: &str, on: bool, grown: f32) -> Result<()> {
        let (x, y) = (r.left + 25.0, (r.top + r.bottom) / 2.0);
        let half = 14.0 * mix(0.8, 1.0, grown);
        let dot = rect(x - half, y - half, x + half, y + half);
        let c = if on { (self.accent.r, self.accent.g, self.accent.b) } else { self.ink() };
        self.fill(dot, half, &self.brush(c, if on { 1.0 } else { 0.14 })?.cast()?);
        self.symbol(symbol, dot, 15.0, if on { WHITE } else { self.ink() }, if on { 1.0 } else { 0.85 })?;
        self.text(title, rect(x + 24.0, y - 10.0, r.right - 12.0, y + 10.0), 13.5, 500, -1, self.ink(), 0.95)
    }

    fn dial(&self, r: D2D_RECT_F, [title, detail, value]: [&String; 3], full: f32, grown: f32) -> Result<()> {
        let c = if full >= 0.9 { RED } else if full >= 0.7 { ORANGE } else { (self.accent.r, self.accent.g, self.accent.b) };
        let (x, y) = (r.left + 36.0, (r.top + r.bottom) / 2.0);
        self.ring(x, y, 21.0, 5.5, full * grown, c)?;
        self.text(value, rect(x - 21.0, y - 10.0, x + 21.0, y + 10.0), 11.5, 700, 0, self.ink(), 0.95)?;
        let l = x + 36.0;
        self.text(title, rect(l, y - 19.0, r.right - 12.0, y), 13.5, 600, -1, self.ink(), 0.95)?;
        self.text(detail, rect(l, y + 1.0, r.right - 12.0, y + 18.0), 11.5, 400, -1, self.ink(), 0.62)
    }

    fn song(&self, r: D2D_RECT_F, pic: Option<&crate::menu::Pic>, title: &str, artist: &str, at: Option<&(f32, String, String)>) -> Result<()> {
        let (s, l, rt, ink) = (self.s, r.left + 12.0, r.right - 12.0, self.ink());
        let art = rect(l, r.top + 9.0, l + 64.0, r.top + 73.0);
        match pic {
            Some(p) => crate::menu::picture(self.ctx, p, art.left * s, art.top * s, 64.0 * s, 9.0 * s)?,
            None => {
                self.fill(art, 9.0, &self.brush(ink, 0.12)?.cast()?);
                self.symbol(Symbol::Music, art, 28.0, ink, 0.6)?;
            }
        }
        self.text(title, rect(l + 77.0, r.top + 19.0, rt, r.top + 40.0), 14.5, 700, -1, ink, 0.95)?;
        self.text(artist, rect(l + 77.0, r.top + 40.0, rt, r.top + 59.0), 12.5, 400, -1, ink, 0.66)?;
        if let Some((full, gone, left)) = at {
            let y = r.top + 86.0;
            self.fill(rect(l, y - 2.5, rt, y + 2.5), 2.5, &self.brush(ink, 0.16)?.cast()?);
            self.fill(rect(l, y - 2.5, mix(l, rt, *full).max(l + 5.0), y + 2.5), 2.5, &self.brush(ink, 0.72)?.cast()?);
            self.text(gone, rect(l, y + 5.0, l + 60.0, y + 21.0), 11.0, 500, -1, ink, 0.72)?;
            self.text(left, rect(rt - 60.0, y + 5.0, rt, y + 21.0), 11.0, 500, 1, ink, 0.72)?;
        }
        Ok(())
    }
}

#[test]
fn a_chart_reaches_from_its_lowest_to_its_highest() {
    let r = rect(0.0, 0.0, 100.0, 50.0);
    let (p, level) = chart(&[1.0, 3.0, 2.0], Some(1.0), r);
    assert_eq!((p[0].x, p[1].x, p[2].x), (0.0, 50.0, 100.0));
    assert_eq!((p[0].y, p[1].y, p[2].y, level), (50.0, 0.0, 25.0, 50.0));
    // One that never moved is a line in the middle.
    let (p, _) = chart(&[5.0, 5.0], Some(5.0), r);
    assert_eq!((p[0].y, p[1].y), (25.0, 25.0));
}

impl Card {
    /// What a card says, for someone who can't see it.
    pub fn spoken(&self) -> String {
        let join = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(", ");
        match self {
            Card::Weather(w) => {
                let mut parts = vec![join(&[&w.city, &w.temp, &w.word, &w.range])];
                parts.extend(w.days.iter().map(|d| crate::lang::tf("{} {} to {}\u{b0}", &[&(d.name), &(format!("{:.0}", d.low)), &(format!("{:.0}", d.high))])));
                parts.extend(w.note.clone());
                parts.join(". ")
            }
            Card::Quote { symbol, name, price, change, .. } => join(&[name, symbol, price, change]),
            Card::Rings(rings) => rings.iter().map(|r| join(&[&r.name, &r.value])).collect::<Vec<_>>().join(". "),
            Card::Link { title, detail, .. } => join(&[title, detail]),
            Card::Choice { title, .. } => title.clone(),
            Card::Graph { title, value, detail, .. } => join(&[title, value, detail]),
            Card::Dial { title, value, detail, .. } => join(&[title, value, detail]),
            Card::Song { title, artist, at, .. } => {
                let at = at.as_ref().map(|a| crate::lang::tf("{} of {}", &[&(a.1), &(a.2)])).unwrap_or_default();
                join(&[title, artist, &at])
            }
        }
    }
}

#[test]
fn a_clicked_part_of_the_weather_shows_and_goes_away() {
    let more = vec![("Wind".to_string(), "9 km/h".to_string())];
    let hour = Ahead { name: "7 PM".into(), code: 0, day: false, low: 1.0, high: 1.0, more: more.clone() };
    let mut w = Weather { city: "A".into(), temp: "1".into(), word: "Clear".into(), range: String::new(), code: 0, day: true, hours: vec![hour], days: vec![], note: None, bare: false, more, picked: 0 };
    assert!(w.shown().is_none());
    pick_weather(PICK_HOUR);
    w.picked = weather_picked();
    assert_eq!(w.shown().unwrap().0, "7 PM");
    pick_weather(PICK_HOUR);
    assert_eq!(weather_picked(), 0);
    w.picked = PICK_DAY;
    assert!(w.shown().is_none() && w.shown_height() == 0.0);
}

#[test]
fn every_clickable_part_of_the_weather_is_lit_in_its_own_shape() {
    let ahead = |n: &str| Ahead { name: n.into(), code: 0, day: true, low: 1.0, high: 2.0, more: vec![("a".into(), "b".into())] };
    let w = Weather { city: "A".into(), temp: "1".into(), word: "Clear".into(), range: String::new(), code: 0, day: true, hours: vec![ahead("1"), ahead("2")], days: vec![ahead("Mon")], note: None, bare: false, more: vec![("a".into(), "b".into())], picked: 0 };
    let card = Card::Weather(w.clone());
    let spots = card.spots();
    assert_eq!(spots.len(), 4);
    for s in spots {
        let p = w.part(s.id - crate::cards::win::PICK, card.width());
        assert_eq!((s.area.left, s.area.top, s.area.right, s.area.bottom), (p.left, p.top, p.right, p.bottom));
    }
}

#[test]
fn what_stays_the_same_doesnt_fade_as_the_details_change() {
    let row = |a: &str, b: &str| (a.to_string(), b.to_string());
    let old = [row("Wind", "7 km/h"), row("Humidity", "81%")];
    let new = [row("Wind", "8 km/h"), row("Humidity", "81%")];
    let out = changing(("8 PM", &old), ("7 PM", &new), 0.5, 0.25);
    assert!(out.contains(&(Line::Label(0), "Wind", 1.0)) && out.contains(&(Line::Value(1), "81%", 1.0)));
    assert!(out.contains(&(Line::Value(0), "7 km/h", 0.5)) && out.contains(&(Line::Value(0), "8 km/h", 0.25)));
    assert_eq!(out.iter().filter(|o| o.0 == Line::Name).count(), 2);
}
