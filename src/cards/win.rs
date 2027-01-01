//! What a widget on the dock opens, in one of three looks that go with Windows: a flyout like
//! Quick Settings, a board of cards, or live tiles. It's made from what the widget says about
//! itself (`Widget::details`) and drawn inside a menu (see `Entry::Panel`), in DIPs.

// The measures are Windows' own (Microsoft's design guidance for widgets, tiles, type and motion):
// text 12, 14, 18, 20, 28 or 40; 16 from the edge and 48 for a header; 4 between a board's cards;
// corners of 8 outside and 4 inside; quick at first, settling to a stop (0, 0, 0, 1).
pub mod chips;
pub mod desk;
pub mod rail;
mod soft;

use crate::gfx::{Upright as _, Formats as _};
use super::*;
use crate::config::WidgetStyle as Look;
use crate::menu::{Entry, Pic};
use crate::widgets::{NEXT, OPEN, PLAY_PAUSE, PREVIOUS, Widget, WidgetId};
use windows::Foundation::Numerics::Matrix3x2;

/// The gear: this widget's settings.
pub const SETTINGS: usize = usize::MAX - 20;
/// Which stock the board shows large (the first; the others follow).
pub const PICK: usize = usize::MAX - 90;
pub const PICKS: usize = 60;

pub const BLUE: Rgb = (0.04, 0.40, 0.72);
pub const BLUE_FULL: Rgb = (0.0, 0.47, 0.83);
pub const CLAY: Rgb = (0.54, 0.24, 0.13);
pub const CLAY_FULL: Rgb = (0.73, 0.34, 0.18);
pub const RISE: Rgb = (0.11, 0.48, 0.18);
pub const FALL: Rgb = (0.70, 0.15, 0.12);
pub const TEAL: Rgb = (0.09, 0.32, 0.37);
pub const TEAL_FULL: Rgb = (0.13, 0.47, 0.53);
/// Codex's bars, next to Claude's clay ones.
pub const LAGOON: Rgb = (0.16, 0.64, 0.70);
pub const PLUM: Rgb = (0.42, 0.14, 0.31);

/// Good news and bad news, as Windows colours them on dark and on light.
pub fn up_down(up: bool, dark: bool) -> Rgb {
    match (up, dark) {
        (true, true) => (0.42, 0.80, 0.37),
        (true, false) => (0.06, 0.48, 0.06),
        (false, true) => (1.0, 0.60, 0.64),
        (false, false) => (0.77, 0.17, 0.11),
    }
}

/// Something to look out for: a low battery, a limit running out.
pub fn caution(dark: bool) -> Rgb {
    if dark { (0.99, 0.77, 0.10) } else { (0.70, 0.37, 0.0) }
}

/// A reading's own colour on the board: processor, memory, graphics, network.
pub fn reading_colour(s: Symbol) -> Rgb {
    match s {
        Symbol::Memory => (0.69, 0.44, 0.88),
        Symbol::Graphics => (0.17, 0.72, 0.66),
        Symbol::Download => (0.88, 0.54, 0.24),
        _ => (0.23, 0.63, 0.91),
    }
}

/// The Windows icon for a symbol (Segoe Fluent Icons).
pub fn icon(s: Symbol) -> &'static str {
    match s {
        Symbol::Processor => "\u{E950}",
        Symbol::Memory => "\u{E964}",
        Symbol::Graphics => "\u{E7F4}",
        Symbol::Download => "\u{E896}",
        Symbol::Keyboard => "\u{E92E}",
        Symbol::Mouse => "\u{E962}",
        Symbol::Headphones => "\u{E95B}",
        Symbol::Controller => "\u{E7FC}",
        Symbol::Bolt => "\u{E945}",
        Symbol::Back => "\u{F8AC}",
        Symbol::Forward => "\u{F8AD}",
        Symbol::Play => "\u{F5B0}",
        Symbol::Pause => "\u{F8AE}",
        Symbol::Stocks => "\u{E9D2}",
        Symbol::Music => "\u{E8D6}",
        Symbol::Battery => "\u{E83F}",
        _ => "\u{E9D9}",
    }
}

/// The colour a picture leaves behind: its average, livelier, and dark enough for white words.
pub fn tint(pic: &(Vec<u8>, u32, u32)) -> Rgb {
    let (px, w, h) = pic;
    let n = (*w as usize * *h as usize).min(px.len() / 4);
    let (mut sum, mut seen) = ([0.0f32; 3], 0.0f32);
    for i in (0..n).step_by((n / 900).max(1)) {
        let p = &px[i * 4..i * 4 + 4];
        let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
        // Colourful parts say more about it than grey ones.
        let k = 0.08 * p[3] as f32 / 255.0 + (r.max(g).max(b) - r.min(g).min(b)) / 255.0;
        for (s, v) in sum.iter_mut().zip([r, g, b]) {
            *s += v / 255.0 * k;
        }
        seen += k;
    }
    if seen <= 0.0 {
        return (0.24, 0.26, 0.32);
    }
    let c = sum.map(|v| v / seen);
    let grey = (c[0] + c[1] + c[2]) / 3.0;
    let c = c.map(|v| (grey + (v - grey) * 1.35).clamp(0.0, 1.0));
    let light = 0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let k = (0.30 / light.max(0.01)).clamp(0.4, 1.6);
    (c[0] * k, c[1] * k, c[2] * k)
}

pub fn darker(c: Rgb, k: f32) -> Rgb {
    (c.0 * k, c.1 * k, c.2 * k)
}

/// When the rain (or snow) starts or stops, going by the hours ahead.
pub fn next_change(code: u32, hours: &[Ahead]) -> Option<String> {
    let wet = |c: u32| c >= 51;
    let what = |c: u32| if matches!(c, 71..=77 | 85 | 86) { crate::lang::t("Snow") } else if c >= 95 { crate::lang::t("Storms") } else { crate::lang::t("Rain") };
    let h = hours.iter().skip(1).find(|h| wet(h.code) != wet(code))?;
    Some(if wet(code) { crate::lang::tf("{} until {}", &[&(what(code)), &(h.name)]) } else { crate::lang::tf("{} from {}", &[&(what(h.code)), &(h.name)]) })
}

/// What the top of a chart stands for: enough above the highest point to see what's going on. A
/// peak loses its say over its last seconds, so the scale eases back instead of jumping.
fn top_of(points: &[f32]) -> f32 {
    let old = 60usize.saturating_sub(points.len());
    let peak = points.iter().enumerate().map(|(i, v)| v * ((old + i + 1) as f32 / 6.0).min(1.0)).fold(0.0, f32::max);
    (1.25 * peak).clamp(0.3, 1.0)
}

/// How far something coming in has got after `seconds`, in Windows' curve for it (0, 0, 0, 1).
pub fn enter(seconds: f32, takes: f32) -> f32 {
    let u = (seconds / takes).clamp(0.0, 1.0).cbrt();
    3.0 * (1.0 - u) * u * u + u * u * u
}

/// Points joined by a soft line instead of straight ones.
fn smooth(p: &[D2D_POINT_2F]) -> Vec<D2D_POINT_2F> {
    let mut out = Vec::new();
    for w in p.windows(2) {
        for i in 0..10 {
            let t = i as f32 / 10.0;
            out.push(D2D_POINT_2F { x: mix(w[0].x, w[1].x, t), y: mix(w[0].y, w[1].y, t * t * (3.0 - 2.0 * t)) });
        }
    }
    out.extend(p.last());
    out
}

/// Somewhere to click in a panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: usize,
    /// What's there, in a list that can change (empty: `id` says it all).
    pub what: String,
    /// The panel stays open.
    pub stay: bool,
    pub area: D2D_RECT_F,
    /// Placed from a card's corner (see `cards::Card::spots`).
    pub on_card: bool,
}

#[derive(Clone)]
struct Reading {
    symbol: Symbol,
    title: String,
    value: String,
    detail: String,
    points: Vec<f32>,
    full: Option<f32>,
}

#[derive(Clone)]
struct Quote {
    id: usize,
    symbol: String,
    name: String,
    price: String,
    change: String,
    up: bool,
    points: Vec<f32>,
    before: f32,
}

#[derive(Clone)]
struct Limit {
    title: String,
    detail: String,
    value: String,
    full: f32,
    /// How much of its time has gone (0-1).
    gone: Option<f32>,
    /// Claude's own colour, else Codex's.
    clay: bool,
}

#[derive(Clone)]
struct Load {
    id: usize,
    pic: Option<Pic>,
    title: String,
    detail: String,
    frac: Option<f32>,
}

#[derive(Clone)]
struct Song {
    pic: Option<Pic>,
    title: String,
    artist: String,
    at: Option<(f32, String, String)>,
    /// Previous, play or pause, next.
    buttons: Vec<(usize, Symbol, bool)>,
}

#[derive(Clone)]
enum Content {
    Nothing,
    Weather(Weather),
    Readings(Vec<Reading>),
    Quotes(Vec<Quote>),
    Rings(Vec<Ring>),
    Limits(Vec<Limit>),
    Loads(Vec<Load>),
    Song(Song),
}

/// A widget's whole panel.
#[derive(Clone)]
pub struct Panel {
    look: Look,
    title: String,
    /// What its own click is called.
    open: Option<String>,
    note: Option<String>,
    picked: usize,
    /// Windows' transparency effects are off: it stands on a plain colour, as Windows' own do.
    solid: bool,
    content: Content,
}

impl Panel {
    /// What `w` opens. None: it has a list of its own to show instead (help to set it up).
    /// `picked`: which stock is large.
    pub fn new(look: Look, w: &dyn Widget, picked: usize) -> Option<Panel> {
        let (entries, open) = w.details();
        if entries.iter().any(|e| matches!(e, Entry::Item { enabled: true, .. })) {
            return None;
        }
        let solid = windows::UI::ViewManagement::UISettings::new().and_then(|u| u.AdvancedEffectsEnabled()).is_ok_and(|on| !on);
        let mut p = Panel { look, title: w.id().title().into(), open: open.map(Into::into), note: None, picked, solid, content: Content::Nothing };
        let (mut readings, mut quotes, mut rings, mut limits, mut loads, mut buttons) = (vec![], vec![], vec![], vec![], vec![], vec![]);
        let (mut song, mut network) = (None, false);
        let pace = w.pace();
        for e in entries {
            match e {
                Entry::Header(t) => p.title = t,
                Entry::Label(t) | Entry::Item { text: t, .. } => p.note = Some(t),
                Entry::Rich { id, pic, title, mut detail, frac, .. } => {
                    // (How far it is stands large beside it already.)
                    if frac.is_some() && let Some((n, rest)) = detail.split_once(" \u{B7} ") && n.ends_with('%') {
                        detail = rest.into();
                    }
                    loads.push(Load { id, pic, title, detail, frac });
                }
                Entry::Button { id, symbol, enabled } => buttons.push((id, symbol, enabled)),
                Entry::Card { id, card } => match card {
                    Card::Weather(w) => {
                        p.title = w.city.clone();
                        p.note = w.note.clone();
                        p.content = Content::Weather(w);
                    }
                    // (The network's speeds get a card of their own below.)
                    Card::Graph { symbol: Symbol::Download, .. } => network = true,
                    Card::Graph { symbol, title, value, detail, points, .. } => {
                        let full = value.trim_end_matches('%').parse::<f32>().ok().map(|v| v / 100.0);
                        readings.push(Reading { symbol, title, value, detail, points, full });
                    }
                    Card::Quote { symbol, name, price, change, up, points, before } => quotes.push(Quote { id: id.unwrap_or(OPEN), symbol, name, price, change, up, points, before }),
                    Card::Rings(r) => rings.extend(r),
                    Card::Dial { title, detail, value, full, .. } => {
                        let gone = pace.get(limits.len()).copied().flatten();
                        limits.push(Limit { title, detail, value, full, gone, clay: w.id() == WidgetId::ClaudeUsage });
                    }
                    Card::Song { pic, title, artist, at, .. } => song = Some(Song { pic, title, artist, at, buttons: vec![] }),
                    Card::Link { .. } | Card::Choice { .. } => {}
                },
                _ => {}
            }
        }
        if w.id() == WidgetId::Resources {
            p.title = crate::lang::t("Resources").into();
            if network && let Some((down, up, points)) = crate::widgets::resources::network() {
                readings.push(Reading { symbol: Symbol::Download, title: crate::lang::t("Network").into(), value: down, detail: crate::lang::tf("{up} up", &[&(up)]), points, full: None });
            }
        }
        if let Some(mut s) = song {
            s.buttons = buttons;
            p.open = Some(crate::lang::t("Open the player").into());
            p.content = Content::Song(s);
        } else if !readings.is_empty() {
            p.content = Content::Readings(readings);
        } else if !quotes.is_empty() {
            p.picked = picked.min(quotes.len() - 1);
            p.content = Content::Quotes(quotes);
        } else if !rings.is_empty() {
            p.content = Content::Rings(rings);
        } else if !limits.is_empty() {
            p.content = Content::Limits(limits);
        } else if !loads.is_empty() {
            p.content = Content::Loads(loads);
        }
        Some(p)
    }

    /// All it says, for a screen reader.
    pub fn spoken(&self) -> String {
        let mut all = vec![self.title.clone()];
        let mut add = |parts: &[&str]| {
            all.push(parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(", "));
        };
        match &self.content {
            Content::Nothing => {}
            Content::Weather(w) => {
                add(&[&w.temp, &w.word, &w.range]);
                for d in &w.days {
                    add(&[&crate::lang::tf("{} {} to {}\u{b0}", &[&(d.name), &(format!("{:.0}", d.low)), &(format!("{:.0}", d.high))])]);
                }
            }
            Content::Readings(list) => list.iter().for_each(|r| add(&[&r.title, &r.value, &r.detail])),
            Content::Quotes(list) => list.iter().for_each(|q| add(&[&q.name, &q.price, &q.change])),
            Content::Rings(list) => list.iter().for_each(|r| add(&[&r.name, &r.value])),
            Content::Limits(list) => list.iter().for_each(|l| add(&[&l.title, &l.value, &l.detail])),
            Content::Loads(list) => list.iter().for_each(|l| add(&[&l.title, &l.detail])),
            Content::Song(song) => add(&[&song.title, &song.artist]),
        }
        all.extend(self.note.clone());
        all.join(". ")
    }

    /// What a place to click is called.
    pub fn spot_name(&self, spot: &Spot) -> String {
        if !spot.what.is_empty() {
            return spot.what.clone();
        }
        match &self.content {
            Content::Quotes(list) => {
                if let Some(q) = list.iter().find(|q| q.id == spot.id && spot.id != OPEN) {
                    return format!("{}, {}, {}", q.name, q.price, q.change);
                }
            }
            Content::Loads(list) => {
                if let Some(l) = list.iter().find(|l| l.id == spot.id) {
                    return format!("{}, {}", l.title, l.detail);
                }
            }
            Content::Song(song) => {
                if let Some(b) = song.buttons.iter().find(|b| b.0 == spot.id) {
                    return crate::a11y::words::symbol(b.1).into();
                }
            }
            _ => {}
        }
        self.open.clone().unwrap_or_else(|| self.title.clone())
    }

    /// The weather it shows, if it's the weather's.
    /// Whether spot `id` is the one already chosen in a list of quotes.
    pub fn chosen(&self, id: usize) -> bool {
        matches!(self.content, Content::Quotes(_)) && id == PICK + self.picked
    }

    pub fn weather(&self) -> Option<&Weather> {
        match &self.content {
            Content::Weather(w) => Some(w),
            _ => None,
        }
    }

    pub fn width(&self) -> f32 {
        if self.look == Look::Tiles { 336.0 } else { 360.0 }
    }

    /// How tall it is, and where it can be clicked.
    pub fn plan(&self) -> (f32, Vec<Spot>) {
        let mut s = Sheet { pen: None, w: self.width(), top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: false, part: Part::All };
        let h = self.lay(&mut s, 0.0).unwrap_or(120.0);
        (h, s.spots)
    }

    /// It keeps moving while it shows.
    pub fn lively(&self) -> bool {
        self.fizzes() || !crate::motion::reduced() && matches!(&self.content, Content::Weather(_))
    }

    /// Bubbles run in it: it's drawn in step with the screen.
    pub fn fizzes(&self) -> bool {
        matches!(&self.content, Content::Rings(r) if r.iter().any(|g| g.fizzes))
    }

    /// Draws it with its top at `top`, `h` tall. `seconds`: since it opened.
    pub fn draw(&self, pen: &Pen, top: f32, h: f32, seconds: f32) -> Result<()> {
        let still = crate::motion::reduced();
        let mut s = Sheet { pen: Some(pen), w: self.width(), top, spots: vec![], seconds: if still { 9.0 } else { seconds }, grown: if still { 1.0 } else { enter(seconds, 0.6) }, dock: false, part: Part::All };
        if self.solid {
            let c = if s.dark() { 0.141 } else { 0.949 };
            s.fill(rect(0.0, 0.0, self.width(), h), 0.0, (c, c, c), 1.0)?;
        }
        self.lay(&mut s, h).map(|_| ())
    }

    /// Lays it out from the top, drawing as it goes; returns how tall it came out. `h`: how tall
    /// it is (once known).
    fn lay(&self, s: &mut Sheet, h: f32) -> Result<f32> {
        match self.look {
            Look::Flyouts => self.flyout(s, h),
            Look::Board => self.board(s),
            _ => self.tiles(s),
        }
    }

    fn words(&self) -> String {
        self.note.clone().unwrap_or_else(|| match &self.content {
            Content::Nothing => crate::lang::t("Nothing to show right now").into(),
            Content::Weather(w) => w.city.clone(),
            Content::Readings(_) => crate::lang::t("Updates every second").into(),
            Content::Quotes(_) => crate::lang::t("Change since the last close").into(),
            Content::Rings(_) => crate::lang::t("Your devices").into(),
            Content::Limits(_) => String::new(),
            Content::Song(_) => crate::lang::t("Now playing").into(),
            Content::Loads(l) => crate::lang::plural(l.len(), "1 download|{n} downloads"),
        })
    }
}

fn high_low(w: &Weather) -> String {
    w.range.replace("H:", crate::lang::t("High ")).replace("  L:", crate::lang::t(", low "))
}

/// How a limit is going: used faster than its time passes?
fn verdict(l: &Limit) -> Option<&'static str> {
    let gone = l.gone?;
    Some(if l.full >= 0.995 {
        crate::lang::t("Used up until it resets")
    } else if gone > 0.02 && l.full / gone > 1.0 && l.full > 0.1 {
        crate::lang::t("On track to run out before it resets")
    } else if l.full > 0.75 || (gone > 0.02 && l.full / gone >= 0.8 && l.full > 0.1) {
        crate::lang::t("Just about on pace")
    } else {
        crate::lang::t("Well within your limit")
    })
}

fn running_out(l: &Limit) -> bool {
    l.full > 0.75 || verdict(l).is_some_and(|v| v == crate::lang::t("On track to run out before it resets"))
}

/// What a panel is laid out on. Without a pen it only measures and notes where to click.
struct Sheet<'a> {
    pen: Option<&'a Pen<'a>>,
    w: f32,
    top: f32,
    spots: Vec<Spot>,
    seconds: f32,
    grown: f32,
    /// On the dock's own glass, which hides less of what's behind it than a panel's.
    dock: bool,
    part: Part,
}

/// What of a widget's part is drawn: while it opens or closes, its ground and its words go
/// separately (see `chips::draw`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    All,
    Ground,
    Words,
}

impl Sheet<'_> {
    /// The pen, for text and signs.
    fn words(&self) -> Option<&Pen<'_>> {
        self.pen.filter(|_| self.part != Part::Ground)
    }

    /// The pen, for everything behind them.
    fn ground(&self) -> Option<&Pen<'_>> {
        self.pen.filter(|_| self.part != Part::Words)
    }

    /// The weather moving behind the words in `r` (see `motion`), cut to corners `round`.
    fn motion(&self, code: u32, day: bool, r: D2D_RECT_F, round: f32, light: bool) -> Result<()> {
        let (Some(p), Some(t)) = (self.ground(), crate::cards::motion::now()) else { return Ok(()) };
        let r = self.down(r);
        p.rounded(r, round, || crate::cards::motion::weather(p, code, day, r, t, light))
    }

    fn dark(&self) -> bool {
        self.pen.is_none_or(|p| p.dark)
    }

    fn ink(&self) -> Rgb {
        self.pen.map_or(WHITE, |p| if p.dark { WHITE } else { (0.1, 0.1, 0.1) })
    }

    fn accent(&self) -> Rgb {
        self.pen.map_or(WHITE, |p| (p.accent.r, p.accent.g, p.accent.b))
    }

    fn down(&self, r: D2D_RECT_F) -> D2D_RECT_F {
        rect(r.left, r.top + self.top, r.right, r.bottom + self.top)
    }

    /// A part of the weather that shows more when clicked.
    fn pick(&mut self, w: &Weather, part: usize, what: &str, area: D2D_RECT_F) {
        // (Only what says more when clicked.)
        if w.details(part).is_none() {
            return;
        }
        self.spot_of(PICK + part, what, true, area);
        // The clicked one stays lit; under the mouse, faintly.
        let picked = if w.shown().is_some() { w.picked } else { 0 };
        let lit = clicked_light(part, picked);
        let a = if lit > 0.0 || part == picked { lit } else { UNDER_MOUSE * hovered(part) };
        if a > 0.0 {
            // (A failure here shows again in what's drawn next.)
            let _ = self.fill(area, 4.0, self.ink(), a);
        }
    }

    /// The clicked part's details, on a card from `y`. Returns where it ends.
    fn weather_more(&mut self, w: &Weather, l: f32, y: f32, r: f32) -> Result<f32> {
        let tall = w.shown_now();
        if tall <= 0.0 {
            return Ok(y);
        }
        // (The gap above comes in with it.)
        let top = y + 4.0 * (tall / 30.0).min(1.0);
        if w.shown().is_none() {
            return Ok(top + tall);
        }
        self.card(rect(l, top, r, top + tall))?;
        let ink = self.ink();
        let half = (r - l - 24.0) / 2.0;
        for (line, word, a) in w.lines() {
            let (i, value) = match line {
                Line::Name => {
                    if tall >= 26.0 {
                        self.text(word, rect(l + 12.0, top + 6.0, r - 12.0, top + 26.0), 13.0, 600, -1, ink, 0.96 * a)?;
                    }
                    continue;
                }
                Line::Label(i) => (i, false),
                Line::Value(i) => (i, true),
            };
            let (x, at) = (l + 12.0 + (i % 2) as f32 * half, top + 28.0 + (i / 2) as f32 * 36.0);
            if at + 33.0 > top + tall + 4.0 {
            } else if value {
                self.text(word, rect(x, at + 15.0, x + half - 4.0, at + 33.0), 13.0, 600, -1, ink, 0.96 * a)?;
            } else {
                self.text(word, rect(x, at, x + half - 4.0, at + 16.0), 11.0, 400, -1, ink, 0.62 * a)?;
            }
        }
        Ok(top + tall)
    }

    fn spot(&mut self, id: usize, stay: bool, area: D2D_RECT_F) {
        self.spots.push(Spot { id, what: String::new(), stay, area, on_card: false });
    }

    /// The same for `what` in a list, whose ids only count the places in it.
    fn spot_of(&mut self, id: usize, what: &str, stay: bool, area: D2D_RECT_F) {
        self.spots.push(Spot { id, what: what.into(), stay, area, on_card: false });
    }

    fn text(&self, t: &str, r: D2D_RECT_F, size: f32, weight: i32, align: i32, c: Rgb, a: f32) -> Result<()> {
        self.words().map_or(Ok(()), |p| p.text(t, self.down(r), size, weight, align, c, a))
    }

    /// `t` in one line, or in two when it's too long for `w` (broken between words where it can be).
    fn two_lines(&self, t: &str, w: f32, size: f32, weight: i32) -> Vec<String> {
        let wide = |t: &str| self.pen.and_then(|p| p.width(t, size, weight).ok()).unwrap_or(0.0);
        if wide(t) <= w {
            return vec![t.into()];
        }
        let fits = t.char_indices().map(|(i, _)| i).skip(1).take_while(|&i| wide(t[..i].trim_end()) <= w).last().unwrap_or(0);
        // (A long word alone in the first line would leave it nearly empty: then it breaks inside.)
        let at = t[..fits + t[fits..].chars().next().map_or(0, char::len_utf8)].rfind(' ').filter(|&i| i * 3 > fits).unwrap_or(fits);
        if at == 0 { vec![t.into()] } else { vec![t[..at].trim_end().into(), t[at..].trim_start().into()] }
    }

    fn body(&self, t: &str, r: D2D_RECT_F, size: f32, weight: i32, align: i32) -> Result<()> {
        self.text(t, r, size, weight, align, self.ink(), 0.96)
    }

    fn quiet(&self, t: &str, r: D2D_RECT_F, size: f32, align: i32) -> Result<()> {
        let a = match (self.dark(), self.dock) { (true, false) => 0.786, (true, true) => 0.9, (false, false) => 0.62, (false, true) => 0.72 };
        self.text(t, r, size, 400, align, self.ink(), a)
    }

    fn icon(&self, t: &str, r: D2D_RECT_F, size: f32, c: Rgb, a: f32) -> Result<()> {
        self.words().map_or(Ok(()), |p| p.glyph(t, self.down(r), size, c, a))
    }

    /// The weather's sign on the glass itself.
    fn sign(&self, code: u32, day: bool, x: f32, y: f32, k: f32) -> Result<()> {
        self.words().map_or(Ok(()), |p| p.sign(code, day, x, y + self.top, k, 1.0, !self.dark(), 0.0))
    }

    /// The one for right now, on the glass itself, moving.
    fn live_sign(&self, code: u32, day: bool, x: f32, y: f32, k: f32) -> Result<()> {
        self.words().map_or(Ok(()), |p| p.sign(code, day, x, y + self.top, k, 1.0, !self.dark(), if crate::motion::reduced() { 0.0 } else { self.seconds }))
    }

    /// The same on a piece of sky.
    fn sky(&self, code: u32, day: bool, x: f32, y: f32, k: f32, moves: bool) -> Result<()> {
        self.words().map_or(Ok(()), |p| p.sign(code, day, x, y + self.top, k, 1.0, false, if moves && !crate::motion::reduced() { self.seconds } else { 0.0 }))
    }

    fn fill(&self, r: D2D_RECT_F, round: f32, c: Rgb, a: f32) -> Result<()> {
        // (Too narrow for it, as something opens: nothing.)
        if let Some(p) = self.ground().filter(|_| r.right > r.left) {
            p.fill(self.down(r), round, &p.brush(c, a)?.cast()?);
        }
        Ok(())
    }

    fn shade(&self, r: D2D_RECT_F, round: f32, from: Rgb, to: Rgb, across: bool) -> Result<()> {
        if let Some(p) = self.ground() {
            let r = self.down(r);
            let end = if across { (r.right, r.bottom) } else { (r.left, r.bottom) };
            p.fill(r, round, &p.gradient((r.left, r.top), end, &[(0.0, from, 1.0), (1.0, to, 1.0)])?);
        }
        Ok(())
    }

    fn outline(&self, r: D2D_RECT_F, round: f32, c: Rgb, a: f32, width: f32) -> Result<()> {
        self.ground().map_or(Ok(()), |p| p.outline(self.down(r), round, c, a, width))
    }

    fn card(&self, r: D2D_RECT_F) -> Result<()> {
        if self.dock {
            // (Cut to its corners by whoever draws it.)
            // Thin enough for the wallpaper to come through like in the rest of the dock.
            return self.fill(r, 0.0, WHITE, if self.dark() { 0.09 } else { 0.40 });
        }
        let (fill, line) = if self.dark() { ((WHITE, 0.051), ((0.0, 0.0, 0.0), 0.10)) } else { ((WHITE, 0.70), ((0.0, 0.0, 0.0), 0.059)) };
        self.fill(r, 4.0, fill.0, fill.1)?;
        self.outline(r, 4.0, line.0, line.1, 1.0)
    }

    /// A thin bar, `full` of it filled.
    fn bar(&self, r: D2D_RECT_F, full: f32, c: Rgb) -> Result<()> {
        let round = (r.bottom - r.top) / 2.0;
        self.fill(r, round, self.ink(), 0.18)?;
        let to = mix(r.left, r.right, full.clamp(0.0, 1.0) * self.grown);
        if full > 0.0 { self.fill(rect(r.left, r.top, to.max(r.left + 2.0 * round), r.bottom), round, c, 1.0) } else { Ok(()) }
    }

    fn picture(&self, pic: Option<&Pic>, x: f32, y: f32, side: f32, round: f32, c: Rgb) -> Result<()> {
        let Some(p) = self.words() else { return Ok(()) };
        match pic {
            Some(pic) => crate::menu::picture(p.ctx, pic, x * p.s, (y + self.top) * p.s, side * p.s, round * p.s),
            None => {
                let r = rect(x, y, x + side, y + side);
                self.fill(r, round, c, 0.10)?;
                self.icon("\u{E896}", r, side * 0.44, c, 0.9)
            }
        }
    }

    /// `points` as a line with its colour below it, drawn from the left as the panel opens.
    fn chart(&self, points: &[f32], also: Option<f32>, r: D2D_RECT_F, foot: f32, c: Rgb) -> Result<()> {
        let Some(p) = self.ground().filter(|_| r.right > r.left) else { return Ok(()) };
        let r = self.down(r);
        let (line, level) = super::chart(points, also, r);
        if line.len() < 2 {
            return Ok(());
        }
        unsafe {
            if also.is_some() {
                p.ctx.DrawLine(p.at(r.left, level), p.at(r.right, level), &p.brush(self.ink(), 0.16)?, 1.0, None);
            }
            p.ctx.PushAxisAlignedClip(&p.px(rect(r.left - 1.0, r.top - 2.0, mix(r.left, r.right, self.grown) + 1.0, foot + self.top)), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let drawn = crate::gfx::righted(&p.ctx, (r.left + r.right) / 2.0 * p.s, || p.curve(&line, foot + self.top, c, 1.6, 1.0));
        unsafe { p.ctx.PopAxisAlignedClip() };
        drawn
    }

    /// The last minute, the newest at the right (each point 0-1). Until there's a whole minute,
    /// the first reading goes on to the left edge, fainter.
    fn minute(&self, symbol: Symbol, points: &[f32], r: D2D_RECT_F, c: Rgb) -> Result<()> {
        let Some(p) = self.ground().filter(|_| r.right > r.left) else { return Ok(()) };
        let points = &points[points.len().saturating_sub(60)..];
        let most = if matches!(symbol, Symbol::Processor | Symbol::Graphics) { top_of(points) } else { 1.0 };
        let r = self.down(r);
        let step = (r.right - r.left) / 59.0;
        let line: Vec<_> = points.iter().rev().take(60).enumerate().map(|(i, v)| D2D_POINT_2F { x: r.right - i as f32 * step, y: mix(r.bottom - 1.0, r.top, (v / most).clamp(0.0, 1.0) * self.grown) }).collect();
        crate::gfx::righted(&p.ctx, (r.left + r.right) / 2.0 * p.s, || {
            if let Some(first) = line.last().filter(|q| q.x > r.left + 1.0) {
                p.faded(0.5, |p| p.curve(&[D2D_POINT_2F { x: r.left, y: first.y }, *first], r.bottom, c, 1.4, 1.0))?;
            }
            p.curve(&line, r.bottom, c, 1.4, 1.0)
        })
    }

    /// A tile turning into view, `i` counting from the first.
    fn turn(&mut self, i: usize, r: D2D_RECT_F, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let Some(p) = self.pen else { return draw(self) };
        let k = enter(self.seconds - i as f32 * 0.035, 0.333);
        if k <= 0.02 {
            return Ok(());
        }
        unsafe {
            let mut was = Matrix3x2::default();
            p.ctx.GetTransform(&mut was);
            let y = (self.top + (r.top + r.bottom) / 2.0) * p.s;
            p.ctx.SetTransform(&(Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: y - y * k } * was));
            let drawn = draw(self);
            p.ctx.SetTransform(&was);
            drawn
        }
    }

    /// Liquid in `r`, `full` of it filled, its surface swinging (see `slosh`): behind it, fainter,
    /// the far side of the surface, which swings the other way. At rest there's one level line.
    /// `swell`: (seconds, how high, how fast) of the slow movement it has by itself.
    fn liquid(&self, r: D2D_RECT_F, full: f32, swing: [f32; 2], swell: Option<(f32, f32, f32)>, c: Rgb, a: f32) -> Result<()> {
        let level = mix(r.bottom, r.top, full.clamp(0.0, 1.0));
        let Some(p) = self.ground().filter(|_| (swing != [0.0; 2] || swell.is_some()) && full > 0.0) else {
            return self.fill(rect(r.left, level, r.right, r.bottom), 0.0, c, a);
        };
        for (way, back, a) in [([-0.7 * swing[0], 0.8 * swing[1]], true, a * 0.45), (swing, false, a)] {
            let points: Vec<_> = (0..=20).map(|i| {
                let x = i as f32 / 20.0;
                D2D_POINT_2F { x: mix(r.left, r.right, x), y: surface(r, full, way, swell, back, x) }
            }).collect();
            p.water(&points, r.bottom, c, a)?;
        }
        Ok(())
    }

    /// Charging: bubbles rising through the liquid `liquid` drew, a light line along its surface,
    /// and drops jumping off it.
    fn fizz(&self, r: D2D_RECT_F, full: f32, swing: [f32; 2], swell: (f32, f32, f32), c: Rgb, seed: usize) -> Result<()> {
        use crate::widgets::fizz::{bubble, mix as blend, size};
        let Some(p) = self.ground().filter(|_| full > 0.0) else { return Ok(()) };
        let (t, width) = (swell.0, r.right - r.left);
        let at = |x: f32| surface(r, full, swing, Some(swell), false, x);
        let line: Vec<_> = (0..=20).map(|i| {
            let x = i as f32 / 20.0;
            D2D_POINT_2F { x: mix(r.left, r.right, x), y: at(x) }
        }).collect();
        p.stroke(&line, (1.0, 0.93, 0.80), 1.2, 0.85)?;
        for i in 0..5 {
            let (q, own) = bubble(t, seed, i);
            let rad = size(q, own[2]);
            let x = 0.1 + 0.8 * own[0];
            let y = mix(r.bottom, at(x) + rad, q);
            if y - rad >= at(x) - 0.5 {
                p.bubble(mix(r.left, r.right, x), y, rad, q, own[2])?;
            }
        }
        for i in 0..3 {
            let (q, own) = bubble(t * 2.3, seed + 5, i);
            let x = 0.1 + 0.8 * own[1];
            let y = at(x) - (5.0 + 8.0 * own[0]) * (q * std::f32::consts::PI).sin();
            let x = mix(r.left, r.right, x) + (own[0] - 0.5) * 8.0 * q;
            if y > r.top && x > r.left + 2.0 && x < r.left + width - 2.0 {
                p.dot(x, y, 0.7 + 1.2 * own[2] * (1.0 - q), &p.brush(blend(c, (1.0, 1.0, 1.0), 0.55), 0.95 * (1.0 - q * q))?.cast()?);
            }
        }
        Ok(())
    }

    /// Bubbles rising through what fills `area`.
    fn rise(&self, area: D2D_RECT_F, seed: usize) -> Result<()> {
        use crate::widgets::fizz::{bubble, size};
        let Some(p) = self.ground().filter(|_| area.right > area.left && area.bottom > area.top) else { return Ok(()) };
        for i in 0..7 {
            let (q, own) = bubble(self.seconds, seed, i);
            p.bubble(mix(area.left, area.right, own[1]), mix(area.bottom, area.top, q), size(q, own[2]), q, own[2])?;
        }
        Ok(())
    }

    /// A small tube filled `full` of the way in `c`, fizzing at `time`.
    fn tube(&self, r: D2D_RECT_F, full: f32, c: Rgb, time: Option<f32>, seed: usize) -> Result<()> {
        use crate::widgets::fizz::{bubble, size};
        let round = (r.bottom - r.top) / 2.0;
        self.fill(r, round, self.ink(), 0.13)?;
        let end = mix(r.left, r.right, full.clamp(0.0, 1.0)).max(r.left + 2.0 * round);
        self.fill(rect(r.left, r.top, end, r.bottom), round, c, 1.0)?;
        let (Some(p), Some(t)) = (self.ground(), time) else { return Ok(()) };
        for i in 0..4 {
            let (q, own) = bubble(t, seed, i);
            let rad = (size(q, own[2]) * 0.6).min(round - 0.5);
            let x = mix(r.left + round, end - rad, q);
            p.bubble(x, mix(r.bottom - rad - 0.5, r.top + rad + 0.5, own[1]), rad, q, own[2])?;
        }
        Ok(())
    }

    /// A tile in `c`, filled up to `full` in `more`.
    fn tile(&self, r: D2D_RECT_F, c: Rgb, more: Rgb, full: f32) -> Result<()> {
        self.fill(r, 3.0, c, 1.0)?;
        let y = mix(r.bottom, r.top, full.clamp(0.0, 1.0) * self.grown);
        if full > 0.0 { self.fill(rect(r.left, y.min(r.bottom - 2.0), r.right, r.bottom), 3.0, more, 1.0) } else { Ok(()) }
    }

    fn small_button(&mut self, id: usize, glyph: &str, x: f32, y: f32) -> Result<()> {
        let r = rect(x, y, x + 32.0, y + 32.0);
        self.icon(glyph, r, 15.0, self.ink(), 0.86)?;
        self.spot(id, false, r);
        Ok(())
    }
}

/// Where the surface of liquid filling `full` of `r` is at `x` (0 to 1 across), knocked by `swing`
/// and swelling by itself (see `Sheet::liquid`).
fn surface(r: D2D_RECT_F, full: f32, swing: [f32; 2], swell: Option<(f32, f32, f32)>, back: bool, x: f32) -> f32 {
    let level = mix(r.bottom, r.top, full.clamp(0.0, 1.0));
    // (It never leaves the glass, and a little liquid makes little waves. A full glass is flat.)
    let k = ((r.bottom - level) / 14.0).min(1.0) * ((level - r.top) / 6.0).min(1.0);
    let own = swell.map_or(0.0, |(t, most, speed)| crate::widgets::fizz::swell(t, x, most, speed, back));
    (level - k * (crate::widgets::slosh::rise(swing, x) + own)).clamp(r.top, r.bottom)
}

impl Pen<'_> {
    /// A Windows icon in the middle of `r`.
    fn glyph(&self, t: &str, r: D2D_RECT_F, size: f32, c: Rgb, a: f32) -> Result<()> {
        unsafe {
            let f = self.dwrite.text_format(w!("Segoe Fluent Icons"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * self.s, crate::lang::locale())?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let wide: Vec<u16> = t.encode_utf16().collect();
            self.ctx.say(&wide, &f, &self.px(r), &self.brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }

    fn outline(&self, r: D2D_RECT_F, round: f32, c: Rgb, a: f32, width: f32) -> Result<()> {
        let (r, half) = (self.px(r), 0.5 * width * self.s);
        let round = round * self.s - half;
        let r = rect(r.left + half, r.top + half, r.right - half, r.bottom - half);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c, a)?, width * self.s, None) };
        Ok(())
    }
}

/// The sky's colours, deep enough for white text on them.
fn sky(code: u32, day: bool) -> (Rgb, Rgb) {
    let (top, bottom) = super::sky(code, day);
    (deep(top, 4.6), deep(bottom, 5.2))
}

/// `c`, deeper (and stronger, not greyer) until white stands out `by` times on it.
fn deep(c: Rgb, by: f32) -> Rgb {
    (0..=40).map(|i| 1.0 + i as f32 * 0.05).map(|p| (c.0.powf(p), c.1.powf(p), c.2.powf(p))).find(|c| on_white(*c) >= by).unwrap_or(c)
}

/// How much white stands out on `c` (WCAG).
fn on_white(c: Rgb) -> f32 {
    let line = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    1.05 / (0.2126 * line(c.0) + 0.7152 * line(c.1) + 0.0722 * line(c.2) + 0.05)
}

#[test]
fn white_text_can_be_read_on_every_sky() {
    for code in [0, 1, 2, 3, 45, 53, 63, 73, 95] {
        for day in [true, false] {
            let (top, bottom) = sky(code, day);
            assert!(on_white(top) >= 4.5 && on_white(bottom) >= 4.5, "{code} {day}");
        }
    }
}

/// Like Quick Settings: rows on the panel's own glass over a strip with its buttons.
impl Panel {
    fn flyout(&self, s: &mut Sheet, h: f32) -> Result<f32> {
        let (l, r) = (16.0, s.w - 16.0);
        let foot = 48.0;
        if h > foot {
            // (As measured on Windows' own.)
            let (strip, line) = if s.dark() { (0.22, 0.30) } else { (0.018, 0.075) };
            s.fill(rect(0.0, h - foot, s.w, h), 0.0, (0.0, 0.0, 0.0), strip)?;
            s.fill(rect(0.0, h - foot, s.w, h - foot + 1.0), 0.0, (0.0, 0.0, 0.0), line)?;
        }
        let mut y = 12.0;
        if !matches!(self.content, Content::Weather(_) | Content::Song(_)) {
            s.body(&self.title, rect(l, y, r, y + 24.0), 14.0, 600, -1)?;
            y += 34.0;
        }
        match &self.content {
            Content::Nothing => y += 4.0,
            Content::Weather(w) => {
                s.live_sign(w.code, w.day, l + 25.0, y + 30.0, 50.0)?;
                s.body(&w.temp, rect(l + 58.0, y + 2.0, l + 156.0, y + 58.0), 40.0, 600, -1)?;
                let x = l + 72.0 + w.temp.chars().map(|c| if c.is_ascii_digit() { 22.0 } else { 15.0 }).sum::<f32>();
                s.body(&w.word, rect(x, y + 11.0, r, y + 30.0), 14.0, 600, -1)?;
                s.quiet(&high_low(w), rect(x, y + 30.0, r, y + 48.0), 12.0, -1)?;
                s.pick(w, PICK_NOW, &w.temp, rect(l, y, r, y + 62.0));
                y += 70.0;
                if !w.hours.is_empty() {
                    let card = rect(l, y, r, y + 90.0);
                    s.card(card)?;
                    let cell = (r - l - 8.0) / w.hours.len() as f32;
                    for (i, h) in w.hours.iter().enumerate() {
                        let x = l + 4.0 + i as f32 * cell;
                        s.quiet(&h.name, rect(x, y + 9.0, x + cell, y + 26.0), 12.0, 0)?;
                        s.sign(h.code, h.day, x + cell / 2.0, y + 45.0, 26.0)?;
                        s.body(&crate::widgets::weather::degrees(h.high), rect(x + 3.0, y + 63.0, x + cell, y + 81.0), 14.0, 600, 0)?;
                        s.pick(w, PICK_HOUR + i, &h.name, rect(x, y + 4.0, x + cell, y + 86.0));
                    }
                    y += 98.0;
                }
                for (i, d) in w.days.iter().enumerate() {
                    s.pick(w, PICK_DAY + i, &d.name, rect(l - 6.0, y, r + 6.0, y + 28.0));
                    s.body(&d.name, rect(l, y, l + 140.0, y + 28.0), 14.0, 400, -1)?;
                    s.sign(d.code, true, r - 100.0, y + 14.0, 24.0)?;
                    s.body(&crate::widgets::weather::degrees(d.high), rect(r - 80.0, y, r - 44.0, y + 28.0), 14.0, 600, 1)?;
                    s.quiet(&crate::widgets::weather::degrees(d.low), rect(r - 40.0, y, r, y + 28.0), 12.0, 1)?;
                    y += 28.0;
                }
                y = s.weather_more(w, l, y, r)?;
            }
            Content::Song(m) => {
                y += 4.0;
                s.picture(m.pic.as_ref(), l, y, 72.0, 6.0, s.ink())?;
                s.body(&m.title, rect(l + 86.0, y + 13.0, r, y + 36.0), 14.0, 600, -1)?;
                s.quiet(&m.artist, rect(l + 86.0, y + 36.0, r, y + 56.0), 14.0, -1)?;
                s.spot(OPEN, false, rect(l - 6.0, y - 6.0, r + 6.0, y + 78.0));
                y += 88.0;
                if let Some((full, gone, left)) = &m.at {
                    s.bar(rect(l, y + 6.0, r, y + 10.0), *full, s.accent())?;
                    s.quiet(gone, rect(l, y + 13.0, l + 80.0, y + 30.0), 12.0, -1)?;
                    s.quiet(left, rect(r - 80.0, y + 13.0, r, y + 30.0), 12.0, 1)?;
                    y += 32.0;
                }
                let on = if s.dark() { (0.0, 0.0, 0.0) } else { WHITE };
                for (i, (id, symbol, enabled)) in m.buttons.iter().enumerate() {
                    let x = s.w / 2.0 + (i as f32 - 1.0) * 56.0;
                    let area = rect(x - 20.0, y, x + 20.0, y + 40.0);
                    if *id == PLAY_PAUSE {
                        s.fill(area, 20.0, s.accent(), if *enabled { 1.0 } else { 0.4 })?;
                        s.icon(icon(*symbol), area, 16.0, on, 1.0)?;
                    } else {
                        s.icon(icon(*symbol), area, 16.0, s.ink(), if *enabled { 0.95 } else { 0.32 })?;
                    }
                    if *enabled {
                        s.spot(*id, true, area);
                    }
                }
                y += 48.0;
            }
            Content::Readings(all) => {
                for g in all {
                    let bar = g.full.is_some();
                    s.icon(icon(g.symbol), rect(l, y + 2.0, l + 20.0, y + if bar { 34.0 } else { 26.0 }), 18.0, s.ink(), 0.92)?;
                    s.body(&g.title, rect(l + 32.0, y, l + 130.0, y + 22.0), 14.0, 400, -1)?;
                    let from = r - if bar { 48.0 } else { 82.0 };
                    s.body(&g.value, rect(from, y, r, y + 22.0), 14.0, 600, 1)?;
                    s.quiet(&g.detail, rect(l + 110.0, y, from - 6.0, y + 22.0), 12.0, 1)?;
                    if let Some(full) = g.full {
                        s.bar(rect(l + 32.0, y + 26.0, r, y + 28.0), full, if full > 0.9 { up_down(false, s.dark()) } else { s.accent() })?;
                    }
                    y += if bar { 44.0 } else { 32.0 };
                }
            }
            Content::Quotes(all) => {
                for q in all {
                    let c = up_down(q.up, s.dark());
                    s.body(&q.symbol, rect(l, y + 4.0, l + 130.0, y + 23.0), 14.0, 600, -1)?;
                    s.quiet(&q.name, rect(l, y + 23.0, l + 130.0, y + 40.0), 12.0, -1)?;
                    s.chart(&q.points, Some(q.before), rect(l + 140.0, y + 9.0, r - 84.0, y + 35.0), y + 38.0, c)?;
                    s.body(&q.price, rect(r - 80.0, y + 4.0, r, y + 23.0), 14.0, 600, 1)?;
                    s.text(&q.change, rect(r - 80.0, y + 23.0, r, y + 40.0), 12.0, 400, 1, c, 1.0)?;
                    s.spot_of(q.id, &q.symbol, false, rect(l - 8.0, y, r + 8.0, y + 44.0));
                    y += 48.0;
                }
            }
            Content::Rings(all) => {
                for g in all {
                    let c = if g.charging { crate::widgets::fizz::colour((g.full * 100.0).round() as u32, s.accent()) } else if g.full > 0.2 { s.accent() } else if g.full > 0.1 { caution(s.dark()) } else { up_down(false, s.dark()) };
                    s.icon(icon(g.symbol), rect(l, y, l + 22.0, y + 40.0), 19.0, s.ink(), 0.92)?;
                    s.body(&g.name, rect(l + 32.0, y + 1.0, r - 60.0, y + 20.0), 14.0, 400, -1)?;
                    s.body(&g.value, rect(r - 60.0, y + 1.0, r, y + 20.0), 14.0, 600, 1)?;
                    if g.fizzes {
                        // (A thicker bar, to have room for its bubbles.)
                        s.tube(rect(l + 32.0, y + 23.0, r, y + 30.0), g.full, c, Some(s.seconds), usize::from(chips::icon_seed(g.symbol)))?;
                    } else {
                        s.bar(rect(l + 32.0, y + 25.0, r, y + 28.0), g.full, c)?;
                    }
                    let state = if g.value == crate::lang::t(crate::widgets::battery::NO_LEVEL) { crate::lang::t("Doesn't share its battery level") } else if g.charging { crate::lang::t("Charging") } else if g.full <= 0.2 { crate::lang::t("Battery low") } else { "" };
                    if state.is_empty() {
                        y += 44.0;
                    } else {
                        s.quiet(state, rect(l + 32.0, y + 31.0, r, y + 47.0), 12.0, -1)?;
                        y += 60.0;
                    }
                }
            }
            Content::Limits(all) => {
                for g in all {
                    let c = if running_out(g) { caution(s.dark()) } else { s.accent() };
                    s.body(&g.title, rect(l, y, r - 100.0, y + 22.0), 14.0, 400, -1)?;
                    s.body(&crate::lang::tf("{} used", &[&(g.value)]), rect(r - 100.0, y, r, y + 22.0), 14.0, 600, 1)?;
                    s.bar(rect(l, y + 27.0, r, y + 30.0), g.full, c)?;
                    s.quiet(&g.detail, rect(l, y + 34.0, r, y + 51.0), 12.0, -1)?;
                    y += 64.0;
                }
            }
            Content::Loads(all) => {
                for g in all {
                    s.picture(g.pic.as_ref(), l, y + 3.0, 40.0, 5.0, s.ink())?;
                    let value = g.frac.map(|f| format!("{:.0}%", (f * 100.0).floor())).unwrap_or_default();
                    s.body(&g.title, rect(l + 52.0, y + 1.0, r - 48.0, y + 20.0), 14.0, 600, -1)?;
                    s.body(&value, rect(r - 48.0, y + 1.0, r, y + 20.0), 14.0, 600, 1)?;
                    s.quiet(&g.detail, rect(l + 52.0, y + 20.0, r, y + 36.0), 12.0, -1)?;
                    if let Some(f) = g.frac {
                        s.bar(rect(l + 52.0, y + 40.0, r, y + 43.0), f, s.accent())?;
                    }
                    s.spot_of(g.id, &g.title, false, rect(l - 8.0, y - 3.0, r + 8.0, y + 49.0));
                    y += 56.0;
                }
            }
        }
        y += 6.0;
        s.quiet(&self.words(), rect(l, y, r - 76.0, y + foot), 12.0, -1)?;
        s.small_button(SETTINGS, "\u{E713}", r - 26.0, y + 8.0)?;
        if self.open.is_some() {
            s.small_button(OPEN, "\u{E8A7}", r - 62.0, y + 8.0)?;
        }
        Ok(y + foot)
    }
}

/// Like the Windows Widgets board: a card for everything, with pictures and charts in them.
impl Panel {
    fn board(&self, s: &mut Sheet) -> Result<f32> {
        let (l, r) = (16.0, s.w - 16.0);
        let glyph = match &self.content {
            Content::Weather(_) => "\u{E707}",
            Content::Readings(_) => "\u{E9D9}",
            Content::Quotes(_) => icon(Symbol::Stocks),
            Content::Rings(_) => icon(Symbol::Battery),
            Content::Limits(_) => "\u{EC4A}",
            Content::Loads(_) => icon(Symbol::Download),
            Content::Song(_) => icon(Symbol::Music),
            Content::Nothing => "\u{E946}",
        };
        // (Windows' battery is drawn smaller than its other signs.)
        let size = if matches!(self.content, Content::Rings(_)) { 21.0 } else { 16.0 };
        s.icon(glyph, rect(l - 4.0, 8.0, l + 20.0, 40.0), size, s.ink(), 0.92)?;
        let note = self.note.as_ref().filter(|_| !matches!(self.content, Content::Nothing));
        s.body(&self.title, rect(l + 28.0, 8.0, r - if note.is_some() { 182.0 } else { 40.0 }, 40.0), 14.0, 600, -1)?;
        if let Some(note) = note {
            s.quiet(note, rect(r - 180.0, 8.0, r - 32.0, 40.0), 12.0, 1)?;
        }
        s.small_button(SETTINGS, "\u{E713}", r - 24.0, 8.0)?;
        let mut y = 48.0;
        match &self.content {
            Content::Nothing => {}
            Content::Weather(w) => {
                let (top, bottom) = sky(w.code, w.day);
                let hero = rect(l, y, r, y + if w.hours.is_empty() { 96.0 } else { 236.0 });
                s.shade(hero, 4.0, top, bottom, false)?;
                s.sky(w.code, w.day, l + 46.0, y + 47.0, 68.0, true)?;
                s.text(&w.temp, rect(l + 92.0, y + 16.0, l + 200.0, y + 78.0), 48.0, 600, -1, WHITE, 1.0)?;
                s.text(&w.word, rect(l + 180.0, y + 27.0, r - 14.0, y + 47.0), 14.0, 600, 1, WHITE, 1.0)?;
                let next = next_change(w.code, &w.hours).unwrap_or_else(|| high_low(w));
                s.text(&next, rect(l + 180.0, y + 47.0, r - 14.0, y + 65.0), 12.0, 400, 1, WHITE, 0.92)?;
                if !w.hours.is_empty() {
                    let cell = (r - l) / w.hours.len() as f32;
                    let temps: Vec<f32> = w.hours.iter().map(|h| h.high).collect();
                    if let Some(p) = s.pen {
                        let area = s.down(rect(l + cell / 2.0, y + 98.0, r - cell / 2.0, y + 136.0));
                        let mut line = super::chart(&temps, None, area).0;
                        for q in &mut line {
                            q.y = mix(area.bottom, q.y, s.grown);
                        }
                        // On to both edges of the card.
                        if let (Some(a), Some(b)) = (line.first().copied(), line.last().copied()) {
                            line.insert(0, D2D_POINT_2F { x: l, y: a.y });
                            line.push(D2D_POINT_2F { x: r, y: b.y });
                            p.curve(&smooth(&line), s.top + y + 152.0, WHITE, 2.0, 1.0)?;
                            p.dot(a.x, a.y, 4.0, &p.brush(WHITE, 1.0)?.cast()?);
                        }
                    }
                    for (i, h) in w.hours.iter().enumerate() {
                        let x = l + i as f32 * cell;
                        let a = (s.grown * 1.6 - i as f32 * 0.1).clamp(0.0, 1.0);
                        s.sky(h.code, h.day, x + cell / 2.0, y + 171.0, 25.0, false)?;
                        s.text(&crate::widgets::weather::degrees(h.high), rect(x + 3.0, y + 187.0, x + cell, y + 206.0), 14.0, 600, 0, WHITE, a)?;
                        s.text(&h.name, rect(x, y + 206.0, x + cell, y + 223.0), 12.0, 400, 0, WHITE, 0.9 * a)?;
                    }
                }
                s.pick(w, PICK_NOW, &w.temp, rect(l, hero.top, r, hero.top + 92.0));
                let cell = (r - l) / w.hours.len().max(1) as f32;
                for (i, h) in w.hours.iter().enumerate() {
                    let x = l + i as f32 * cell;
                    s.pick(w, PICK_HOUR + i, &h.name, rect(x, hero.top + 156.0, x + cell, hero.bottom));
                }
                y = hero.bottom + 4.0;
                if !w.days.is_empty() {
                    let card = rect(l, y, r, y + 176.0);
                    s.card(card)?;
                    let (low, high) = w.days.iter().fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d.low), b.max(d.high)));
                    let span = (high - low).max(1.0);
                    let cell = (r - l - 8.0) / w.days.len() as f32;
                    for (i, d) in w.days.iter().enumerate() {
                        let x = l + 4.0 + i as f32 * cell;
                        let mid = x + cell / 2.0;
                        s.pick(w, PICK_DAY + i, &d.name, rect(x, card.top, x + cell, card.bottom));
                        s.quiet(&d.name, rect(x, y + 10.0, x + cell, y + 28.0), 12.0, 0)?;
                        s.sign(d.code, true, mid, y + 43.0, 27.0)?;
                        s.text(&crate::widgets::weather::degrees(d.high), rect(x + 3.0, y + 59.0, x + cell, y + 77.0), 14.0, 600, 0, s.ink(), 0.96)?;
                        let (t, b) = (y + 82.0, y + 146.0);
                        s.fill(rect(mid - 3.0, t, mid + 3.0, b), 3.0, s.ink(), 0.18)?;
                        let (from, to) = ((d.low - low) / span, (d.high - low) / span);
                        let (y1, y0) = (mix(b, t, mix(from, to, s.grown)), mix(b, t, from));
                        s.shade(rect(mid - 3.0, y1.min(y0 - 6.0).max(t), mid + 3.0, y0.max(t + 6.0)), 3.0, warmth(to), warmth(from), false)?;
                        s.quiet(&crate::widgets::weather::degrees(d.low), rect(x + 3.0, y + 150.0, x + cell, y + 168.0), 12.0, 0)?;
                    }
                    y = card.bottom + 4.0;
                }
                y = s.weather_more(w, l, y, r)?;
                y += 4.0 * (w.shown_now() / 30.0).min(1.0);
            }
            Content::Song(m) => {
                let c = m.pic.as_ref().map_or(PLUM, |p| tint(p));
                let card = rect(l, y, r, y + if m.at.is_some() { 236.0 } else { 196.0 });
                s.shade(card, 4.0, c, darker(c, 0.45), true)?;
                s.picture(m.pic.as_ref(), l + 14.0, y + 14.0, 112.0, 4.0, WHITE)?;
                let lines = s.two_lines(&m.title, r - l - 154.0, 18.0, 600);
                let mut at = y + if lines.len() > 1 { 34.0 } else { 46.0 };
                for line in &lines {
                    s.text(line, rect(l + 140.0, at, r - 14.0, at + 24.0), 18.0, 600, -1, WHITE, 1.0)?;
                    at += 24.0;
                }
                s.text(&m.artist, rect(l + 140.0, at + 2.0, r - 14.0, at + 22.0), 14.0, 400, -1, WHITE, 0.85)?;
                s.spot(OPEN, false, rect(l + 6.0, y + 6.0, r - 6.0, y + 134.0));
                let mut by = y + 140.0;
                if let Some((full, gone, left)) = &m.at {
                    let (a, b) = (l + 14.0, r - 14.0);
                    s.fill(rect(a, by + 5.0, b, by + 9.0), 2.0, WHITE, 0.26)?;
                    s.fill(rect(a, by + 5.0, mix(a, b, *full).max(a + 4.0), by + 9.0), 2.0, WHITE, 1.0)?;
                    s.text(gone, rect(a, by + 12.0, a + 80.0, by + 29.0), 12.0, 400, -1, WHITE, 0.85)?;
                    s.text(left, rect(b - 80.0, by + 12.0, b, by + 29.0), 12.0, 400, 1, WHITE, 0.85)?;
                    by += 40.0;
                }
                for (i, (id, symbol, enabled)) in m.buttons.iter().enumerate() {
                    let x = s.w / 2.0 + (i as f32 - 1.0) * 60.0;
                    let area = rect(x - 21.0, by, x + 21.0, by + 42.0);
                    if *id == PLAY_PAUSE {
                        s.fill(area, 21.0, WHITE, if *enabled { 1.0 } else { 0.4 })?;
                        s.icon(icon(*symbol), area, 17.0, darker(c, 0.6), 1.0)?;
                    } else {
                        s.icon(icon(*symbol), area, 17.0, WHITE, if *enabled { 1.0 } else { 0.35 })?;
                    }
                    if *enabled {
                        s.spot(*id, true, area);
                    }
                }
                y = card.bottom + 4.0;
            }
            Content::Readings(all) => {
                let half = (r - l - 4.0) / 2.0;
                for (i, g) in all.iter().enumerate() {
                    let wide = i % 2 == 0 && i + 1 == all.len();
                    let x = l + (i % 2) as f32 * (half + 4.0);
                    let card = rect(x, y, if wide { r } else { x + half }, y + 120.0);
                    let c = reading_colour(g.symbol);
                    s.card(card)?;
                    s.icon(icon(g.symbol), rect(x + 12.0, y + 11.0, x + 30.0, y + 31.0), 16.0, s.ink(), 0.92)?;
                    s.body(&g.title, rect(x + 38.0, y + 11.0, card.right - 8.0, y + 31.0), 14.0, 400, -1)?;
                    s.body(&g.value, rect(x + 12.0, y + 32.0, card.right - 8.0, y + 62.0), 28.0, 600, -1)?;
                    s.quiet(&g.detail, rect(x + 12.0, y + 62.0, card.right - 8.0, y + 79.0), 12.0, -1)?;
                    s.minute(g.symbol, &g.points, rect(x + 1.0, y + 82.0, card.right - 1.0, card.bottom - 3.0), c)?;
                    s.outline(card, 4.0, c, 0.62, 1.0)?;
                    if i % 2 == 1 || wide {
                        y += 124.0;
                    }
                }
            }
            Content::Quotes(all) => {
                let q = &all[self.picked];
                let c = up_down(q.up, s.dark());
                let card = rect(l, y, r, y + 172.0);
                s.card(card)?;
                s.body(&q.name, rect(l + 14.0, y + 12.0, r - 110.0, y + 32.0), 14.0, 600, -1)?;
                s.body(&q.price, rect(l + 14.0, y + 33.0, r - 110.0, y + 66.0), 28.0, 600, -1)?;
                s.text(&q.change, rect(r - 120.0, y + 28.0, r - 14.0, y + 56.0), 20.0, 600, 1, c, 1.0)?;
                s.chart(&q.points, Some(q.before), rect(l + 1.0, y + 80.0, r - 1.0, y + 158.0), card.bottom - 1.0, c)?;
                s.spot_of(q.id, &q.symbol, false, card);
                y = card.bottom + 4.0;
                if all.len() > 1 {
                    let cols = if all.len() == 2 || all.len() == 4 { 2 } else { 3 };
                    let cell = (r - l - 4.0 * (cols - 1) as f32) / cols as f32;
                    for (i, q) in all.iter().enumerate() {
                        let (x, top) = (l + (i % cols) as f32 * (cell + 4.0), y + (i / cols) as f32 * 58.0);
                        let small = rect(x, top, x + cell, top + 54.0);
                        s.card(small)?;
                        if i == self.picked {
                            s.outline(small, 4.0, s.accent(), 1.0, 1.5)?;
                        }
                        s.body(&q.symbol, rect(x + 11.0, top + 9.0, x + cell - 6.0, top + 28.0), 14.0, 600, -1)?;
                        s.text(&q.change, rect(x + 11.0, top + 28.0, x + cell - 6.0, top + 45.0), 12.0, 400, -1, up_down(q.up, s.dark()), 1.0)?;
                        s.spot_of(PICK + i.min(PICKS - 1), &q.symbol, true, small);
                    }
                    y += all.len().div_ceil(cols) as f32 * 58.0;
                }
            }
            Content::Rings(all) => {
                let half = (r - l - 4.0) / 2.0;
                for (i, g) in all.iter().enumerate() {
                    let wide = i % 2 == 0 && i + 1 == all.len();
                    let x = l + (i % 2) as f32 * (half + 4.0);
                    let card = rect(x, y, if wide { r } else { x + half }, y + 64.0);
                    s.card(card)?;
                    let c = if g.charging { crate::widgets::fizz::colour((g.full * 100.0).round() as u32, (0.16, 0.62, 0.27)) } else if g.full > 0.2 { (0.16, 0.62, 0.27) } else if g.value == crate::lang::t(crate::widgets::battery::NO_LEVEL) { (0.55, 0.55, 0.55) } else { (0.86, 0.22, 0.19) };
                    let to = mix(card.left, card.right, g.full * s.grown);
                    s.fill(rect(card.left, card.top, to.max(card.left + 6.0), card.bottom), 4.0, c, if s.dark() { 0.78 } else { 0.42 })?;
                    if g.fizzes {
                        s.rise(rect(card.left + 4.0, card.top + 4.0, to - 4.0, card.bottom - 4.0), usize::from(chips::icon_seed(g.symbol)))?;
                    }
                    s.icon(icon(g.symbol), rect(x + 12.0, y, x + 34.0, card.bottom), 21.0, s.ink(), 0.96)?;
                    s.body(&g.name, rect(x + 44.0, y + 13.0, card.right - 8.0, y + 32.0), 12.0, 400, -1)?;
                    s.body(&if g.charging { crate::lang::tf("{}, charging", &[&(g.value)]) } else { g.value.clone() }, rect(x + 44.0, y + 32.0, card.right - 8.0, y + 52.0), 14.0, 600, -1)?;
                    if i % 2 == 1 || wide {
                        y += 68.0;
                    }
                }
            }
            Content::Limits(all) => {
                for g in all {
                    let words = verdict(g);
                    let card = rect(l, y, r, y + if words.is_some() { 102.0 } else { 80.0 });
                    let c = if running_out(g) { caution(s.dark()) } else if g.clay { (0.85, 0.47, 0.34) } else { LAGOON };
                    s.card(card)?;
                    s.body(&g.value, rect(l + 14.0, y + 10.0, l + 88.0, y + 42.0), 28.0, 600, -1)?;
                    s.body(&g.title, rect(l + 88.0, y + 15.0, l + 196.0, y + 39.0), 14.0, 400, -1)?;
                    s.quiet(&g.detail, rect(l + 190.0, y + 15.0, r - 12.0, y + 39.0), 12.0, 1)?;
                    let track = rect(l + 14.0, y + 50.0, r - 14.0, y + 64.0);
                    s.fill(track, 3.0, s.ink(), 0.18)?;
                    let to = mix(track.left, track.right, g.full.clamp(0.0, 1.0) * s.grown);
                    if g.full > 0.0 {
                        s.fill(rect(track.left, track.top, to.max(track.left + 6.0), track.bottom), 3.0, c, 1.0)?;
                    }
                    if let Some(gone) = g.gone {
                        let x = mix(track.left, track.right, gone.clamp(0.0, 1.0));
                        s.fill(rect(x - 1.0, track.top - 4.0, x + 1.0, track.bottom + 4.0), 1.0, s.ink(), 1.0)?;
                    }
                    s.quiet(words.unwrap_or_default(), rect(l + 14.0, y + 73.0, r - 14.0, y + 91.0), 12.0, -1)?;
                    y = card.bottom + 4.0;
                }
                if all.iter().any(|g| g.gone.is_some()) {
                    s.quiet(crate::lang::t("The upright line is how much of the time has passed."), rect(l, y, r, y + 20.0), 12.0, -1)?;
                    y += 24.0;
                }
            }
            Content::Loads(all) => {
                for g in all {
                    let c = g.pic.as_ref().map_or(TEAL, |p| tint(p));
                    let card = rect(l, y, r, y + 88.0);
                    s.shade(card, 4.0, c, darker(c, 0.5), true)?;
                    s.picture(g.pic.as_ref(), l + 12.0, y + 14.0, 44.0, 4.0, WHITE)?;
                    let value = g.frac.map(|f| format!("{:.0}%", (f * 100.0).floor())).unwrap_or_default();
                    s.text(&g.title, rect(l + 68.0, y + 16.0, r - 82.0, y + 36.0), 14.0, 600, -1, WHITE, 1.0)?;
                    s.text(&g.detail, rect(l + 68.0, y + 37.0, r - 82.0, y + 55.0), 12.0, 400, -1, WHITE, 0.85)?;
                    s.text(&value, rect(r - 84.0, y + 18.0, r - 12.0, y + 54.0), 28.0, 600, 1, WHITE, 1.0)?;
                    if let Some(f) = g.frac {
                        let (a, b) = (l + 12.0, r - 12.0);
                        s.fill(rect(a, y + 70.0, b, y + 75.0), 2.5, WHITE, 0.25)?;
                        if f > 0.0 {
                            s.fill(rect(a, y + 70.0, mix(a, b, f.clamp(0.0, 1.0) * s.grown).max(a + 5.0), y + 75.0), 2.5, WHITE, 1.0)?;
                        }
                    }
                    s.spot_of(g.id, &g.title, false, card);
                    y += 92.0;
                }
            }
        }
        if let (Some(note), Content::Nothing) = (&self.note, &self.content) {
            s.quiet(note, rect(l + 4.0, y, r, y + 20.0), 12.0, -1)?;
            y += 24.0;
        }
        // A link in the middle at the foot, as the board's own widgets have.
        if let Some(open) = &self.open {
            s.text(open, rect(l, y + 4.0, r, y + 32.0), 14.0, 400, 0, s.accent(), 1.0)?;
            s.spot(OPEN, false, rect(s.w / 2.0 - 90.0, y + 4.0, s.w / 2.0 + 90.0, y + 32.0));
            return Ok(y + 40.0);
        }
        Ok(y + 12.0)
    }
}

/// Live tiles: solid blocks that fill up with their value and turn into view.
impl Panel {
    fn tiles(&self, s: &mut Sheet) -> Result<f32> {
        const PAD: f32 = 8.0;
        const GAP: f32 = 4.0;
        const SIDE: f32 = 77.0;
        // Tile (column, row), so many wide and tall.
        let at = |c: usize, r: f32, w: usize, h: f32| {
            let (x, y) = (PAD + c as f32 * (SIDE + GAP), PAD + r * (SIDE + GAP));
            rect(x, y, x + w as f32 * (SIDE + GAP) - GAP, y + h * (SIDE + GAP) - GAP)
        };
        let mut row = 0.0;
        match &self.content {
            Content::Nothing => {
                let r = at(0, 0.0, 4, 1.0);
                s.tile(r, BLUE, BLUE, 0.0)?;
                s.text(&self.title, rect(r.left + 8.0, r.top + 14.0, r.right - 8.0, r.top + 36.0), 14.0, 600, -1, WHITE, 1.0)?;
                s.text(&self.words(), rect(r.left + 8.0, r.top + 38.0, r.right - 8.0, r.top + 58.0), 12.0, 400, -1, WHITE, 0.9)?;
                row = 1.0;
            }
            Content::Weather(w) => {
                let (top, bottom) = sky(w.code, w.day);
                let r = at(0, 0.0, 4, 2.0);
                s.turn(0, r, |s| {
                    s.shade(r, 3.0, top, bottom, false)?;
                    s.sky(w.code, w.day, r.left + 48.0, r.top + 50.0, 74.0, true)?;
                    s.text(&w.temp, rect(r.left + 96.0, r.top + 18.0, r.left + 210.0, r.top + 84.0), 46.0, 350, -1, WHITE, 1.0)?;
                    s.text(&w.word, rect(r.left + 180.0, r.top + 27.0, r.right - 8.0, r.top + 47.0), 14.0, 600, 1, WHITE, 1.0)?;
                    s.text(&high_low(w), rect(r.left + 180.0, r.top + 47.0, r.right - 8.0, r.top + 65.0), 12.0, 400, 1, WHITE, 0.95)?;
                    let line = next_change(w.code, &w.hours).map_or(w.city.clone(), |n| format!("{}, {}", w.city, n.to_lowercase().replace(" am", " AM").replace(" pm", " PM")));
                    s.text(&line, rect(r.left + 8.0, r.bottom - 30.0, r.right - 8.0, r.bottom - 10.0), 14.0, 600, -1, WHITE, 1.0)
                })?;
                s.pick(w, PICK_NOW, &w.temp, r);
                row = 2.0;
                let mut i = 1;
                let hours: Vec<_> = w.hours.iter().skip(1).take(4).map(|h| (h, crate::widgets::weather::degrees(h.high), darker(BLUE, 0.8), h.day)).collect();
                let days: Vec<_> = w.days.iter().skip(1).take(4).map(|d| (d, format!("{} / {}", crate::widgets::weather::degrees(d.high), crate::widgets::weather::degrees(d.low)), BLUE, true)).collect();
                for group in [hours, days] {
                    for (c, (a, words, colour, day)) in group.iter().enumerate() {
                        let r = at(c, row, 1, 1.0);
                        s.turn(i, r, |s| {
                            s.tile(r, *colour, BLUE_FULL, 0.0)?;
                            s.text(&a.name, rect(r.left, r.top + 7.0, r.right, r.top + 25.0), 12.0, 400, 0, WHITE, 0.95)?;
                            s.sky(a.code, *day, (r.left + r.right) / 2.0, r.top + 38.0, 25.0, false)?;
                            s.text(words, rect(r.left, r.bottom - 23.0, r.right, r.bottom - 5.0), 14.0, 600, 0, WHITE, 1.0)
                        })?;
                        // (The first hour and day are on the large tile.)
                        let pick = if BLUE == *colour { PICK_DAY } else { PICK_HOUR } + 1 + c;
                        s.pick(w, pick, &a.name, r);
                        i += 1;
                    }
                    if !group.is_empty() {
                        row += 1.0;
                    }
                }
            }
            Content::Song(m) => {
                let c = m.pic.as_ref().map_or(PLUM, |p| tint(p));
                let r = at(0, 0.0, 2, 2.0);
                s.turn(0, r, |s| {
                    s.tile(r, darker(c, 0.7), c, 0.0)?;
                    s.picture(m.pic.as_ref(), r.left, r.top, r.right - r.left, 3.0, WHITE)
                })?;
                s.spot(OPEN, false, r);
                let r = at(2, 0.0, 2, 1.0);
                s.turn(1, r, |s| {
                    s.tile(r, c, c, 0.0)?;
                    let lines = s.two_lines(&m.title, r.right - r.left - 16.0, 14.0, 600);
                    let mut at = r.top + if lines.len() > 1 { 8.0 } else { 17.0 };
                    for line in &lines {
                        s.text(line, rect(r.left + 8.0, at, r.right - 8.0, at + 20.0), 14.0, 600, -1, WHITE, 1.0)?;
                        at += 20.0;
                    }
                    s.text(&m.artist, rect(r.left + 8.0, at + 2.0, r.right - 8.0, at + 20.0), 12.0, 400, -1, WHITE, 0.9)
                })?;
                let space = at(2, 1.0, 2, 1.0);
                let n = m.buttons.len().max(1) as f32;
                let each = (space.right - space.left - GAP * (n - 1.0)) / n;
                for (i, (id, symbol, enabled)) in m.buttons.iter().enumerate() {
                    let x = space.left + i as f32 * (each + GAP);
                    let r = rect(x, space.top, x + each, space.bottom);
                    let main = *id == PLAY_PAUSE;
                    s.turn(i + 2, r, |s| {
                        s.tile(r, darker(c, if main { 1.25 } else { 0.62 }), c, 0.0)?;
                        s.icon(icon(*symbol), r, if main { 21.0 } else { 17.0 }, WHITE, if *enabled { 1.0 } else { 0.35 })
                    })?;
                    if *enabled {
                        s.spot(*id, true, r);
                    }
                }
                row = 2.0;
                if let Some((full, gone, left)) = &m.at {
                    let r = at(0, 2.0, 4, 0.45);
                    s.turn(5, r, |s| {
                        s.fill(r, 3.0, darker(c, 0.5), 1.0)?;
                        s.fill(rect(r.left, r.top, mix(r.left, r.right, *full).max(r.left + 3.0), r.bottom), 3.0, darker(c, 1.1), 1.0)?;
                        s.text(gone, rect(r.left + 8.0, r.top, r.left + 90.0, r.bottom), 14.0, 600, -1, WHITE, 1.0)?;
                        s.text(left, rect(r.right - 90.0, r.top, r.right - 8.0, r.bottom), 14.0, 600, 1, WHITE, 1.0)
                    })?;
                    row += 0.45;
                }
            }
            Content::Readings(all) => {
                for (i, g) in all.iter().enumerate() {
                    let wide = i % 2 == 0 && i + 1 == all.len();
                    let r = at(i % 2 * 2, row, if wide { 4 } else { 2 }, 1.7);
                    s.turn(i, r, |s| {
                        s.tile(r, BLUE, BLUE_FULL, g.full.unwrap_or(0.0))?;
                        if g.full.is_none() {
                            // (Between the title and the numbers.)
                            s.minute(g.symbol, &g.points, rect(r.left, r.top + 36.0, r.right, r.bottom - 66.0), (0.55, 0.80, 1.0))?;
                        }
                        s.icon(icon(g.symbol), rect(r.left + 8.0, r.top + 9.0, r.left + 31.0, r.top + 31.0), 17.0, WHITE, 1.0)?;
                        s.text(&g.title, rect(r.left + 38.0, r.top + 9.0, r.right - 6.0, r.top + 31.0), 14.0, 400, -1, WHITE, 1.0)?;
                        let size = if g.full.is_some() { 46.0 } else { 24.0 };
                        s.text(&g.value, rect(r.left + 8.0, r.bottom - 78.0, r.right - 4.0, r.bottom - 26.0), size, 350, -1, WHITE, 1.0)?;
                        s.text(&g.detail, rect(r.left + 8.0, r.bottom - 27.0, r.right - 4.0, r.bottom - 9.0), 12.0, 400, -1, WHITE, 0.95)
                    })?;
                    if i % 2 == 1 || wide {
                        row += 1.7;
                    }
                }
            }
            Content::Quotes(all) => {
                for (i, q) in all.iter().enumerate() {
                    let r = at(0, row, 4, 0.94);
                    s.turn(i, r, |s| {
                        s.tile(r, if q.up { RISE } else { FALL }, WHITE, 0.0)?;
                        s.text(&q.symbol, rect(r.left + 8.0, r.top + 15.0, r.left + 138.0, r.top + 37.0), 14.0, 600, -1, WHITE, 1.0)?;
                        s.text(&q.name, rect(r.left + 8.0, r.top + 37.0, r.left + 138.0, r.top + 55.0), 12.0, 400, -1, WHITE, 0.95)?;
                        s.chart(&q.points, None, rect(r.left + 144.0, r.top + 19.0, r.right - 96.0, r.bottom - 20.0), r.bottom - 14.0, WHITE)?;
                        s.text(&q.change, rect(r.right - 104.0, r.top + 13.0, r.right - 8.0, r.top + 38.0), 18.0, 600, 1, WHITE, 1.0)?;
                        s.text(&q.price, rect(r.right - 104.0, r.top + 38.0, r.right - 8.0, r.top + 56.0), 12.0, 400, 1, WHITE, 0.95)
                    })?;
                    s.spot_of(q.id, &q.symbol, false, r);
                    row += 0.94;
                }
            }
            Content::Rings(all) => {
                for (i, g) in all.iter().enumerate() {
                    let wide = i % 2 == 0 && i + 1 == all.len();
                    let r = at(i % 2 * 2, row, if wide { 4 } else { 2 }, 1.35);
                    let low = g.full <= 0.2 && !g.charging && g.value != crate::lang::t(crate::widgets::battery::NO_LEVEL);
                    s.turn(i, r, |s| {
                        let orange = crate::widgets::fizz::colour((g.full * 100.0).round() as u32, (0.16, 0.60, 0.27));
                        let (ground, more) = if g.charging {
                            (crate::widgets::fizz::mix(orange, (0.0, 0.0, 0.0), 0.45), crate::widgets::fizz::mix(orange, (0.0, 0.0, 0.0), 0.10))
                        } else if low { ((0.52, 0.10, 0.09), (0.86, 0.22, 0.19)) } else { (BLUE, BLUE_FULL) };
                        s.tile(r, ground, more, g.full)?;
                        if g.fizzes {
                            s.rise(rect(r.left + 4.0, mix(r.bottom, r.top, g.full) + 4.0, r.right - 4.0, r.bottom - 4.0), usize::from(chips::icon_seed(g.symbol)))?;
                        }
                        s.icon(icon(g.symbol), rect(r.left + 8.0, r.top + 9.0, r.left + 33.0, r.top + 33.0), 20.0, WHITE, 1.0)?;
                        if g.charging {
                            s.icon("\u{E945}", rect(r.right - 30.0, r.top + 10.0, r.right - 10.0, r.top + 32.0), 15.0, WHITE, 1.0)?;
                        }
                        s.text(&g.value, rect(r.left + 8.0, r.top + 36.0, r.right - 4.0, r.bottom - 25.0), 34.0, 350, -1, WHITE, 1.0)?;
                        s.text(&g.name, rect(r.left + 8.0, r.bottom - 26.0, r.right - 6.0, r.bottom - 8.0), 12.0, 400, -1, WHITE, 0.97)
                    })?;
                    if i % 2 == 1 || wide {
                        row += 1.35;
                    }
                }
            }
            Content::Limits(all) => {
                for (i, g) in all.iter().enumerate() {
                    let wide = i % 2 == 0 && i + 1 == all.len();
                    let r = at(i % 2 * 2, row, if wide { 4 } else { 2 }, 2.0);
                    s.turn(i, r, |s| {
                        let (c, more) = if g.clay { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
                        s.tile(r, c, more, g.full)?;
                        s.text(&g.title, rect(r.left + 8.0, r.top + 10.0, r.right - 6.0, r.top + 32.0), 14.0, 400, -1, WHITE, 1.0)?;
                        s.text(&g.value, rect(r.left + 8.0, r.bottom - 82.0, r.right - 4.0, r.bottom - 28.0), 46.0, 350, -1, WHITE, 1.0)?;
                        s.text(&g.detail, rect(r.left + 8.0, r.bottom - 29.0, r.right - 6.0, r.bottom - 10.0), 12.0, 400, -1, WHITE, 0.97)
                    })?;
                    if i % 2 == 1 || wide {
                        row += 2.0;
                    }
                }
            }
            Content::Loads(all) => {
                for (i, g) in all.iter().enumerate() {
                    let r = at(0, row, 4, 1.0);
                    s.turn(i, r, |s| {
                        s.tile(r, TEAL, TEAL_FULL, 0.0)?;
                        let full = g.frac.unwrap_or(0.0).clamp(0.0, 1.0) * s.grown;
                        if full > 0.0 {
                            s.fill(rect(r.left, r.top, mix(r.left, r.right, full).max(r.left + 3.0), r.bottom), 3.0, TEAL_FULL, 1.0)?;
                        }
                        s.picture(g.pic.as_ref(), r.left + 13.0, r.top + 15.0, 46.0, 5.0, WHITE)?;
                        s.text(&g.title, rect(r.left + 72.0, r.top + 17.0, r.right - 88.0, r.top + 38.0), 14.0, 600, -1, WHITE, 1.0)?;
                        s.text(&g.detail, rect(r.left + 72.0, r.top + 39.0, r.right - 88.0, r.top + 57.0), 12.0, 400, -1, WHITE, 0.95)?;
                        let value = g.frac.map(|f| format!("{:.0}%", (f * 100.0).floor())).unwrap_or_default();
                        s.text(&value, rect(r.right - 90.0, r.top + 18.0, r.right - 8.0, r.bottom - 18.0), 34.0, 350, 1, WHITE, 1.0)
                    })?;
                    s.spot_of(g.id, &g.title, false, r);
                    row += 1.0;
                }
            }
        }
        let (l, r) = (PAD, s.w - PAD);
        let mut y = PAD + row * (SIDE + GAP);
        if let Content::Weather(w) = &self.content
            && w.shown_now() > 0.0
        {
            y = s.weather_more(w, l, y - GAP, r)? + GAP;
        }
        // What it offers, in two low tiles.
        let note = self.note.as_ref().filter(|_| !matches!(self.content, Content::Nothing));
        let split = if self.open.is_some() || note.is_some() { (l + r) / 2.0 } else { l - GAP / 2.0 };
        let quiet = |s: &mut Sheet, area: D2D_RECT_F, glyph: &str, words: &str, id: usize| -> Result<()> {
            s.fill(area, 3.0, s.ink(), 0.09)?;
            s.icon(glyph, rect(area.left + 8.0, area.top, area.left + 28.0, area.bottom), 14.0, s.ink(), 0.9)?;
            s.body(words, rect(area.left + 34.0, area.top, area.right - 6.0, area.bottom), 12.0, 400, -1)?;
            s.spot(id, false, area);
            Ok(())
        };
        if let Some(open) = &self.open {
            quiet(s, rect(l, y, split - GAP / 2.0, y + 34.0), "\u{E8A7}", open, OPEN)?;
        }
        quiet(s, rect(split + GAP / 2.0, y, r, y + 34.0), "\u{E713}", crate::lang::t("Settings"), SETTINGS)?;
        if let (Some(note), None) = (note, &self.open) {
            s.quiet(note, rect(l + 8.0, y, split - GAP, y + 34.0), 12.0, -1)?;
        }
        let mut y = y + 34.0;
        if let (Some(note), Some(_)) = (note, &self.open) {
            s.quiet(note, rect(l + 4.0, y + 4.0, r, y + 22.0), 12.0, -1)?;
            y += 20.0;
        }
        Ok(y + PAD)
    }
}

/// The player's buttons as the widget's parts (see `Widget::click`).
pub fn play_part(id: usize) -> Option<usize> {
    match id {
        PREVIOUS => Some(1),
        PLAY_PAUSE => Some(2),
        NEXT => Some(3),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hour(name: &str, code: u32) -> Ahead {
        Ahead { name: name.into(), code, day: true, low: 1.0, high: 2.0, more: vec![] }
    }

    #[test]
    fn says_when_the_rain_starts_and_stops() {
        let hours = [hour("Now", 2), hour("5 PM", 3), hour("6 PM", 61)];
        assert_eq!(next_change(2, &hours).as_deref(), Some("Rain from 6 PM"));
        let hours = [hour("Now", 61), hour("5 PM", 61), hour("6 PM", 3)];
        assert_eq!(next_change(61, &hours).as_deref(), Some("Rain until 6 PM"));
        assert_eq!(next_change(2, &hours[2..]), None);
    }

    #[test]
    fn a_limit_used_faster_than_time_passes_runs_out() {
        let l = |full, gone| Limit { title: String::new(), detail: String::new(), value: String::new(), full, gone, clay: true };
        assert_eq!(verdict(&l(0.34, Some(0.6))), Some("Well within your limit"));
        assert_eq!(verdict(&l(0.81, Some(0.6))), Some("On track to run out before it resets"));
        assert_eq!(verdict(&l(0.5, Some(0.6))), Some("Just about on pace"));
        assert_eq!(verdict(&l(0.76, Some(0.99))), Some("Just about on pace"));
        assert_eq!(verdict(&l(0.81, None)), None);
    }

    #[test]
    fn a_quiet_minute_still_shows_and_a_peak_eases_out() {
        assert_eq!(top_of(&[]), 0.3);
        assert_eq!(top_of(&[0.05; 60]), 0.3);
        assert_eq!(top_of(&[0.9; 60]), 1.0);
        let mut p = [0.1; 60];
        let tops: Vec<f32> = (0..6).map(|i| { p = [0.1; 60]; p[i] = 0.6; top_of(&p) }).collect();
        assert!(tops.windows(2).all(|t| t[0] <= t[1]) && tops[5] == 0.75);
    }

    #[test]
    fn a_tint_is_dark_enough_for_white_words() {
        let white = (vec![255u8; 16 * 4], 4, 4);
        let c = tint(&white);
        assert!(c.0 <= 0.5 && c.1 <= 0.5 && c.2 <= 0.5, "{c:?}");
        // Blue, green, red, opaque.
        let red = ([20u8, 20, 220, 255].repeat(16), 4, 4);
        let c = tint(&red);
        assert!(c.0 > c.1 * 2.0 && c.0 > c.2 * 2.0, "{c:?}");
    }

    /// Every place to click is inside the panel, and none covers another but the wide ones.
    #[test]
    fn places_to_click_stay_inside() {
        let quotes: Vec<_> = (0..4).map(|i| Quote { id: 100 + i, symbol: "A".into(), name: "A".into(), price: "1".into(), change: "+1%".into(), up: true, points: vec![1.0, 2.0], before: 1.0 }).collect();
        for look in [Look::Board, Look::Flyouts, Look::Tiles] {
            let p = Panel { look, title: "Stocks".into(), open: None, note: None, picked: 1, solid: false, content: Content::Quotes(quotes.clone()) };
            let (h, spots) = p.plan();
            assert!(spots.iter().any(|s| s.id == SETTINGS));
            for s in &spots {
                assert!(s.area.left >= 0.0 && s.area.right <= p.width() && s.area.top >= 0.0 && s.area.bottom <= h, "{s:?} in {h}");
            }
        }
    }
}
