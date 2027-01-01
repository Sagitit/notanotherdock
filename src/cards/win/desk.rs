//! The desktop's cards in the Windows looks: each is that look's dock widget made bigger, drawn
//! with what the dock draws it with (`chips`: the liquid and its bubbles, the graphs, the logos, the
//! colours), so the two can't drift apart. The surface they stand on is the desktop's (see
//! `calendar/desktop.rs`).

use super::super::tile::{Facts, Kind, Plan, Size, WIDE, cities_now, small_city, time_now};
use super::chips::{busy, board_ground, board_liquid, icon_seed, limit_hot, limit_track, load_bar, low_ink, quote_ink, short, tile_ground, tile_liquid};
use super::*;
use windows::Win32::Foundation::SYSTEMTIME;

/// How round a card is, as Windows' own panels are.
pub const CORNER: f32 = 8.0;
const PAD: f32 = 14.0;
/// The logo beside an assistant's name.
const LOGO: f32 = 20.0;

/// How what moves on a card stands now: the liquid's swing, and the seconds its swell and bubbles go
/// by. None of either where it keeps still.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Moving {
    pub swing: [f32; 2],
    pub time: Option<f32>,
}

/// Something on this card never keeps still, so long as animations are on: what the dock's own
/// battery widget goes by. (The board's levels are never quite still; elsewhere only what's charging
/// bubbles.)
pub fn lively(look: Look, kind: Kind, facts: &Facts) -> bool {
    kind == Kind::Batteries && facts.rings.as_ref().is_ok_and(|r| {
        r.iter().any(|g| (g.charging && g.full < 1.0) || (look == Look::Board && g.full > 0.0 && g.full < 1.0))
    })
}

/// A card with liquid moving on it is drawn in three: what's under the liquid, the liquid that
/// moves, and what's over it, so that only the second is drawn again and again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    All,
    Under,
    Moving,
    Over,
}

/// The type size that lets `t` stand in `room`: `size`, or smaller for a long name or number.
fn fit(s: &Sheet, t: &str, size: f32, weight: i32, room: f32) -> f32 {
    let wide = s.pen.and_then(|p| p.width(t, size, weight).ok()).unwrap_or(0.0);
    if wide > room { (size * room / wide * 0.98).max(9.0) } else { size }
}

/// Text on one line with its middle at `y`, from `l` to `r`, made smaller where it's too long.
#[allow(clippy::too_many_arguments)]
fn line(s: &Sheet, t: &str, l: f32, r: f32, y: f32, size: f32, weight: i32, align: i32, c: Rgb, a: f32) -> Result<()> {
    let size = fit(s, t, size, weight, r - l);
    let half = size * 0.8;
    s.text(t, rect(l, y - half, r + 1.0, y + half), size, weight, align, c, a)
}

/// `draw`, cut to `r`'s rounded corners (liquid and fills have square ones).
fn cut(s: &Sheet, r: D2D_RECT_F, round: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    match s.pen {
        Some(p) => p.rounded(s.down(r), round, draw),
        None => Ok(()),
    }
}

/// `n` places from `top` to `foot`, in `cols` columns.
fn places(w: f32, top: f32, foot: f32, side: f32, gap: f32, cols: usize, rows: usize, n: usize) -> Vec<D2D_RECT_F> {
    let cw = (w - 2.0 * side - gap * (cols - 1) as f32) / cols as f32;
    let ch = (foot - top - gap * (rows - 1) as f32) / rows as f32;
    (0..n)
        .map(|k| {
            // The last one alone in its row takes the whole of it.
            let alone = k + 1 == n && k % cols == 0;
            let (x, y) = (side + (k % cols) as f32 * (cw + gap), top + (k / cols) as f32 * (ch + gap));
            rect(x, y, if alone { w - side } else { x + cw }, y + ch)
        })
        .collect()
}

/// The words of a percentage, with a bolt before it while charging, in the middle at (`x`, `y`).
#[allow(clippy::too_many_arguments)]
fn percent(s: &Sheet, words: &str, x: f32, y: f32, size: f32, charging: bool, ink: Rgb, bolt: Rgb) -> Result<()> {
    let weight = 600;
    let aside = if charging { size } else { 0.0 };
    let wide = s.pen.and_then(|p| p.width(words, size, weight).ok()).unwrap_or(0.0);
    let left = x - (aside + wide) / 2.0;
    if charging {
        s.icon("\u{E945}", rect(left - 1.0, y - size * 0.6, left + aside - 1.0, y + size * 0.6), size * 0.8, bolt, 1.0)?;
    }
    line(s, words, left + aside, left + aside + wide + 1.0, y, size, weight, -1, ink, 0.97)
}

/// `spots` is given where something moves.
#[allow(clippy::too_many_arguments)]
fn batteries(s: &Sheet, look: Look, rings: &[crate::cards::Ring], size: Size, h: f32, moving: Moving, layer: Layer, spots: &mut Vec<D2D_RECT_F>) -> Result<()> {
    let under = matches!(layer, Layer::All | Layer::Under);
    let moves = matches!(layer, Layer::All | Layer::Moving);
    let over = matches!(layer, Layer::All | Layer::Over);
    let n = rings.len().min(if size == Size::Large { 6 } else { 4 });
    let (cols, rows) = match size {
        Size::Medium => (n, 1),
        _ if n <= 2 => (n, 1),
        _ => (2, n.div_ceil(2)),
    };
    let top = if size != Size::Large { 8.0 } else if over { heading(s, look, Kind::Batteries)? } else if look == Look::Tiles { 8.0 } else { 36.0 };
    // (The flyouts' large card is a list.)
    let flyout_list = look == Look::Flyouts && size == Size::Large;
    let places_of = match look {
        _ if flyout_list => places(s.w, top, h - 10.0, PAD, 6.0, 1, n, n),
        Look::Flyouts => places(s.w, top, h - 8.0, 8.0, 4.0, cols, rows, n),
        _ => places(s.w, top, h - 8.0, 8.0, 4.0, cols, rows, n),
    };
    for (g, r) in rings.iter().zip(places_of) {
        let value = (g.full * 100.0).round().clamp(0.0, 100.0) as u8;
        let (words, low) = (format!("{value}%"), value <= 20 && !g.charging);
        let (x, w, tall) = ((r.left + r.right) / 2.0, r.right - r.left, r.bottom - r.top);
        let seed = usize::from(icon_seed(g.symbol));
        let fizz = g.charging && value < 100;
        if look == Look::Flyouts {
            let ink = if low { low_ink(s.dark()) } else { s.ink() };
            let green = up_down(true, s.dark());
            let bolt = if g.charging { crate::widgets::fizz::colour(u32::from(value), green) } else { green };
            let level = if low { low_ink(s.dark()) } else { bolt };
            let time = moving.time.filter(|_| fizz);
            // (Only a charging one's bubbles ever move.)
            let tube = |spots: &mut Vec<D2D_RECT_F>, r: D2D_RECT_F| -> Result<()> {
                if time.is_some() {
                    spots.push(r);
                }
                if if time.is_some() { moves } else { under } { s.tube(r, g.full, level, time, seed) } else { Ok(()) }
            };
            if flyout_list {
                let mid = (r.top + r.bottom) / 2.0;
                let (l, rt) = (r.left + 36.0, r.right);
                if over {
                    s.icon(icon(g.symbol), rect(r.left, mid - 14.0, r.left + 28.0, mid + 14.0), 19.0, ink, 0.95)?;
                    line(s, &g.name, l, rt - 64.0, mid - 8.0, 12.0, 600, -1, s.ink(), 0.96)?;
                    percent(s, &words, rt - 24.0, mid - 8.0, 14.0, g.charging, ink, bolt)?;
                }
                tube(spots, rect(l, mid + 6.0, rt, mid + 14.0))?;
                continue;
            }
            let named = size == Size::Medium;
            let group = if named { 90.0 } else { 52.0 };
            let t = r.top + ((tall - group) / 2.0).max(0.0);
            if over {
                s.icon(icon(g.symbol), rect(x - 14.0, t, x + 14.0, t + 24.0), 19.0, ink, 0.95)?;
                percent(s, &words, x, t + 34.0, if named { 18.0 } else { 13.0 }, g.charging, ink, bolt)?;
            }
            let half = (w / 2.0 - 8.0).min(28.0);
            let y = t + if named { 50.0 } else { 46.0 };
            tube(spots, rect(x - half, y, x + half, y + 6.0))?;
            if named && over {
                line(s, &g.name, r.left + 4.0, r.right - 4.0, t + 72.0, 11.0, 400, 0, s.ink(), 0.8)?;
            }
            continue;
        }
        let tiles = look == Look::Tiles;
        // The board's levels swell, a tile's only while it charges; knocked, both swing.
        let live = value > 0 && (moving.swing != [0.0; 2] || (moving.time.is_some() && (fizz || (!tiles && value < 100))));
        let liquid = || if tiles {
            tile_liquid(s, r, value, g.charging, moving.swing, moving.time, seed)
        } else {
            board_liquid(s, r, value, g.charging, moving.swing, moving.time, seed)
        };
        if under {
            cut(s, r, 4.0, || {
                if tiles { tile_ground(s, r, value, g.charging) } else { board_ground(s, r) }?;
                if live { Ok(()) } else { liquid() }
            })?;
        }
        if live {
            spots.push(r);
            if moves {
                cut(s, r, 4.0, liquid)?;
            }
        }
        if !over {
            continue;
        }
        let ink = if tiles { WHITE } else { s.ink() };
        if tall >= 110.0 {
            s.icon(icon(g.symbol), rect(x - 22.0, r.top + tall * 0.13, x + 22.0, r.top + tall * 0.13 + 34.0), 28.0, ink, 1.0)?;
            let big = fit(s, &words, 26.0, 600, w - if g.charging { 36.0 } else { 8.0 });
            percent(s, &words, x, r.top + tall * 0.58, big, g.charging, ink, ink)?;
            line(s, &g.name, r.left + 5.0, r.right - 5.0, r.top + tall * 0.58 + 24.0, 11.0, 400, 0, ink, 0.85)?;
        } else {
            s.icon(icon(g.symbol), rect(x - 14.0, r.top + tall / 2.0 - 26.0, x + 14.0, r.top + tall / 2.0 - 2.0), 19.0, ink, 1.0)?;
            percent(s, &words, x, r.top + tall / 2.0 + 14.0, 13.0, g.charging, ink, ink)?;
        }
    }
    Ok(())
}

/// One of an assistant's allowances.
struct Limit<'a> {
    title: &'a str,
    detail: &'a str,
    value: &'a str,
    full: f32,
    pic: Option<&'a Pic>,
    gone: Option<f32>,
}

/// The logo and the name, from `x` with their middle at `y`.
fn owner(s: &Sheet, pic: Option<&Pic>, name: &str, x: f32, y: f32, r: f32, ink: Rgb) -> Result<()> {
    let mut x = x;
    if pic.is_some() {
        s.picture(pic, x, y - LOGO / 2.0, LOGO, 0.0, ink)?;
        x += LOGO + 7.0;
    }
    line(s, name, x, r, y, 13.0, 600, -1, ink, 0.96)
}

fn limits(s: &Sheet, look: Look, kind: Kind, all: &[Limit], size: Size, h: f32) -> Result<()> {
    let clay = kind == Kind::Claude;
    let name = kind.name();
    let pic = all.first().and_then(|l| l.pic);
    let n = all.len().min(match size { Size::Small => 1, Size::Medium => 2, Size::Large => 3 });
    let small = size == Size::Small;
    let medium = size == Size::Medium;
    let hot = |l: &Limit| limit_hot(Some(l.full), l.gone);
    match look {
        Look::Flyouts => {
            let bar = |l: &Limit, r: D2D_RECT_F| s.bar(r, l.full, if hot(l) { caution(s.dark()) } else { s.accent() });
            if small {
                let l = &all[0];
                let x = s.w / 2.0;
                match pic {
                    Some(_) => s.picture(pic, x - 20.0, 14.0, 40.0, 0.0, s.ink())?,
                    None => line(s, name, 8.0, s.w - 8.0, 30.0, 14.0, 600, 0, s.ink(), 0.96)?,
                }
                line(s, l.value, 10.0, s.w - 10.0, 78.0, 30.0, 350, 0, s.ink(), 1.0)?;
                line(s, l.title, 10.0, s.w - 10.0, 104.0, 12.0, 400, 0, s.ink(), 0.8)?;
                bar(l, rect(PAD, 120.0, s.w - PAD, 123.0))?;
                return line(s, l.detail, 10.0, s.w - 10.0, 142.0, 11.0, 400, 0, s.ink(), 0.7);
            }
            owner(s, pic, name, PAD, 20.0, s.w - PAD, s.ink())?;
            let each = (h - 38.0 - 8.0) / n as f32;
            for (i, l) in all.iter().take(n).enumerate() {
                let t = 38.0 + i as f32 * each + ((each - 46.0) / 2.0).max(0.0);
                line(s, l.title, PAD, s.w - PAD - 64.0, t + 9.0, 12.0, 600, -1, s.ink(), 0.96)?;
                line(s, l.value, s.w - PAD - 60.0, s.w - PAD, t + 9.0, 14.0, 600, 1, s.ink(), 1.0)?;
                bar(l, rect(PAD, t + 22.0, s.w - PAD, t + 25.0))?;
                line(s, l.detail, PAD, s.w - PAD, t + 37.0, 11.0, 400, -1, s.ink(), 0.7)?;
            }
            Ok(())
        }
        Look::Board => {
            let top = if small { 8.0 } else { owner(s, pic, name, PAD, 20.0, s.w - PAD, s.ink()).map(|()| 36.0)? };
            let spots = places(s.w, top, h - 8.0, 8.0, 4.0, if medium { n } else { 1 }, if medium { 1 } else { n }, n);
            for (l, r) in all.iter().zip(spots) {
                s.card(r)?;
                let (x, rt) = (r.left + 10.0, r.right - 10.0);
                let tall = r.bottom - r.top;
                let mut t = r.top;
                if small {
                    owner(s, pic, name, x, t + 18.0, rt, s.ink())?;
                    t += 30.0;
                } else {
                    t += ((tall - 112.0) / 2.0).max(0.0);
                }
                // (Three of them, stacked, have less height each.)
                let short_of = tall < 100.0;
                let (value_y, title_y, bar_y, detail_y) = if short_of { (18.0, 40.0, 54.0, 76.0) } else { (26.0, 52.0, 70.0, 95.0) };
                line(s, l.value, x, rt, t + value_y, if short_of { 22.0 } else { 30.0 }, 600, -1, s.ink(), 1.0)?;
                line(s, l.title, x, rt, t + title_y, 12.0, 400, -1, s.ink(), 0.9)?;
                limit_track(s, rect(x, t + bar_y, rt, t + bar_y + 10.0), l.full, l.gone, hot(l), clay, 1.0)?;
                line(s, l.detail, x, rt, t + detail_y, 11.0, 400, -1, s.ink(), 0.75)?;
            }
            Ok(())
        }
        _ => {
            let (c, more) = if clay { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
            let spots = places(s.w, 8.0, h - 8.0, 8.0, 4.0, if medium { n } else { 1 }, if medium { 1 } else { n }, n);
            for (i, (l, r)) in all.iter().zip(spots).enumerate() {
                s.tile(r, c, more, l.full)?;
                let (x, rt, t) = (r.left + 10.0, r.right - 10.0, r.top);
                let tall = r.bottom - r.top;
                // (As the dock's tiles: only the first says whose they are.)
                if i == 0 {
                    owner(s, pic, if small { name } else { l.title }, x, t + 18.0, rt, WHITE)?;
                } else {
                    line(s, l.title, x, rt, t + 18.0, 13.0, 600, -1, WHITE, 1.0)?;
                }
                let mid = t + tall / 2.0 + if small { 0.0 } else { 6.0 };
                line(s, l.value, x, rt, mid, if tall < 100.0 { 22.0 } else { 32.0 }, 600, 0, WHITE, 1.0)?;
                if small {
                    line(s, l.title, x, rt, mid + 28.0, 12.0, 400, 0, WHITE, 0.95)?;
                }
                line(s, l.detail, x, rt, r.bottom - 14.0, 11.0, 400, 0, WHITE, 0.95)?;
            }
            Ok(())
        }
    }
}

/// One of the computer's readings and its last minute.
struct Reading<'a> {
    symbol: Symbol,
    detail: &'a str,
    value: &'a str,
    /// 0-1, ready for `Sheet::minute`.
    points: Vec<f32>,
}

impl Reading<'_> {
    fn name(&self) -> &'static str {
        match self.symbol {
            Symbol::Download => crate::lang::t("Network"),
            s => short(s),
        }
    }

    /// How full, where the reading is a share of something.
    fn full(&self) -> Option<f32> {
        value_of(self.value)
    }
}

/// "42%" as 0.42.
fn value_of(value: &str) -> Option<f32> {
    value.trim_end_matches('%').parse::<f32>().ok().map(|v| v / 100.0)
}

fn readings(s: &Sheet, look: Look, all: &[Reading], size: Size, h: f32) -> Result<()> {
    let n = all.len().min(match size { Size::Small => 3, _ => 4 });
    let tiles = look == Look::Tiles;
    let ink = if tiles { WHITE } else { s.ink() };
    if look == Look::Flyouts {
        match size {
            Size::Small => {
                for (i, (x, r)) in all.iter().zip(places(s.w, 10.0, h - 10.0, PAD, 6.0, 1, n, n)).enumerate() {
                    let mid = (r.top + r.bottom) / 2.0;
                    let _ = i;
                    line(s, x.name(), r.left, r.right - 70.0, mid - 7.0, 12.0, 600, -1, ink, 0.96)?;
                    line(s, x.value, r.right - 68.0, r.right, mid - 7.0, 13.0, 600, 1, ink, 1.0)?;
                    match x.full() {
                        Some(f) => s.bar(rect(r.left, mid + 8.0, r.right, mid + 11.0), f, busy(f).unwrap_or(s.accent()))?,
                        None => s.minute(x.symbol, &x.points, rect(r.left, mid + 2.0, r.right, mid + 18.0), s.accent())?,
                    }
                }
            }
            Size::Medium => {
                for (i, (x, r)) in all.iter().zip(places(s.w, 8.0, h - 8.0, 8.0, 0.0, n, 1, n)).enumerate() {
                    if i > 0 {
                        s.fill(rect(r.left, r.top + 8.0, r.left + 1.0, r.bottom - 8.0), 0.0, ink, 0.14)?;
                    }
                    let (l, rt) = (r.left + 7.0, r.right - 7.0);
                    line(s, x.name(), l, rt, r.top + 14.0, 12.0, 400, 0, ink, 0.85)?;
                    line(s, x.value, l, rt, r.top + 40.0, 22.0, 600, 0, ink, 1.0)?;
                    s.minute(x.symbol, &x.points, rect(l, r.top + 66.0, rt, r.bottom - 26.0), s.accent())?;
                    if let Some(f) = x.full() {
                        s.bar(rect(l, r.bottom - 14.0, rt, r.bottom - 11.0), f, busy(f).unwrap_or(s.accent()))?;
                    }
                }
            }
            Size::Large => {
                let top = heading(s, look, Kind::Usage)?;
                for (x, r) in all.iter().zip(places(s.w, top, h - 8.0, PAD, 4.0, 1, n, n)) {
                    let t = r.top + ((r.bottom - r.top - 66.0) / 2.0).max(0.0);
                    line(s, x.name(), r.left, r.left + 110.0, t + 9.0, 12.0, 600, -1, ink, 0.96)?;
                    line(s, x.value, r.left, r.left + 110.0, t + 31.0, 20.0, 600, -1, ink, 1.0)?;
                    line(s, x.detail, r.left, r.left + 120.0, t + 51.0, 11.0, 400, -1, ink, 0.7)?;
                    s.minute(x.symbol, &x.points, rect(r.left + 128.0, t + 6.0, r.right, t + 52.0), s.accent())?;
                    if let Some(f) = x.full() {
                        s.bar(rect(r.left, t + 62.0, r.right, t + 65.0), f, busy(f).unwrap_or(s.accent()))?;
                    }
                }
            }
        }
        return Ok(());
    }
    let (cols, rows) = match size {
        Size::Small => (1, n),
        Size::Medium => (n, 1),
        Size::Large if n > 2 => (2, n.div_ceil(2)),
        Size::Large => (1, n),
    };
    for (x, r) in all.iter().zip(places(s.w, 8.0, h - 8.0, 8.0, 4.0, cols, rows, n)) {
        let (l, rt, tall) = (r.left + 8.0, r.right - 8.0, r.bottom - r.top);
        // Where the last minute goes: under the words.
        let under: f32 = match size { Size::Small => 24.0, Size::Medium => 62.0, Size::Large => 80.0 };
        cut(s, r, 4.0, || {
            let chart = rect(r.left, r.top + under.min(tall - 14.0), r.right, r.bottom);
            if tiles {
                s.tile(r, BLUE, BLUE_FULL, x.full().unwrap_or(0.0))?;
                // (A tile's fill says how full; the minute is for what has no share to fill to.)
                if x.full().is_none() {
                    s.minute(x.symbol, &x.points, chart, (0.12, 0.49, 0.81))?;
                }
                Ok(())
            } else {
                s.card(r)?;
                s.minute(x.symbol, &x.points, chart, reading_colour(x.symbol))
            }
        })?;
        if size == Size::Small {
            line(s, x.name(), l, rt - 70.0, r.top + 13.0, 12.0, 400, -1, ink, 0.9)?;
            line(s, x.value, rt - 70.0, rt, r.top + 13.0, 14.0, 600, 1, ink, 0.97)?;
            continue;
        }
        let big = if size == Size::Large { 32.0 } else { 22.0 };
        line(s, x.name(), l, rt, r.top + 15.0, 12.0, 400, -1, ink, 0.9)?;
        line(s, x.value, l, rt, r.top + if size == Size::Large { 46.0 } else { 40.0 }, big, 600, -1, ink, 1.0)?;
        if size == Size::Large {
            line(s, x.detail, l, rt, r.top + 72.0, 11.0, 400, -1, ink, 0.75)?;
        }
    }
    Ok(())
}

/// One price or one download: a card of its own on the board and in tiles, a row on the flyouts.
struct Item {
    title: String,
    detail: String,
    value: String,
    full: f32,
    points: Vec<f32>,
    up: bool,
    pic: Option<Pic>,
    badge: Option<Pic>,
}

fn items(facts: &Facts, kind: Kind) -> std::result::Result<Vec<Item>, String> {
    let item = |title: &str, value: &str| Item { title: title.into(), detail: String::new(), value: value.into(), full: 0.0, points: Vec::new(), up: true, pic: None, badge: None };
    Ok(match kind {
        Kind::Stocks => facts.quotes.clone()?.into_iter().filter_map(|c| {
            let Card::Quote { symbol, name, price, change, up, points, .. } = c else { return None };
            let mut i = item(&symbol, &price);
            let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            i.points = points.iter().map(|v| (v - low) / (high - low).max(f32::EPSILON)).collect();
            (i.detail, i.up) = (format!("{change}  {name}"), up);
            Some(i)
        }).collect(),
        _ => facts.other_of(kind).cloned().unwrap_or_else(|| Err(crate::lang::t("Loading\u{2026}").into()))?.into_iter().filter_map(|c| {
            let Card::Song { pic, badge, title, artist, at } = c else { return None };
            let full = at.map_or(0.0, |a| a.0);
            let mut i = item(&title, &format!("{:.0}%", (full * 100.0).floor()));
            (i.detail, i.full, i.pic, i.badge) = (artist, full, pic, badge);
            Some(i)
        }).collect(),
    })
}

/// Columns, rows, and how many prices or downloads a card of this size holds.
fn grid(kind: Kind, size: Size, n: usize) -> (usize, usize, usize) {
    let most = match (kind, size) {
        (_, Size::Small) => 1,
        (Kind::Stocks, Size::Medium) => 3,
        (_, Size::Medium) => 2,
        _ => if kind == Kind::Stocks { 6 } else { 5 },
    };
    // (A price and its chart want the card's whole width.)
    let n = n.clamp(1, most);
    (1, n, n)
}

/// A card's name at the top; gives where the rest starts.
fn heading(s: &Sheet, look: Look, kind: Kind) -> Result<f32> {
    let name = match kind {
        Kind::Usage => crate::lang::t("Resources"),
        _ => kind.name(),
    };
    Ok(match look {
        Look::Tiles => 8.0,
        Look::Board => {
            s.icon(icon(kind.symbol().0), rect(PAD - 4.0, 8.0, PAD + 18.0, 30.0), 14.0, s.ink(), 0.92)?;
            s.body(name, rect(PAD + 22.0, 8.0, s.w - 8.0, 30.0), 13.0, 600, -1)?;
            36.0
        }
        _ => {
            s.body(name, rect(PAD, 9.0, s.w - PAD, 31.0), 14.0, 600, -1)?;
            36.0
        }
    })
}

/// The stock a click `v` down the card lands on, of `n`: these rows aren't liquid glass's.
pub fn stock_at(look: Look, size: Size, n: usize, v: f32) -> Option<usize> {
    let (_, rows, n) = grid(Kind::Stocks, size, n);
    let top = if look == Look::Tiles { 8.0 } else { 36.0 };
    let foot = if look == Look::Flyouts { 10.0 } else { 8.0 };
    let row = (size.dips().1 - top - foot) / rows as f32;
    let i = if size == Size::Small { 0 } else { ((v - top) / row).max(0.0) as usize };
    (i < n).then_some(i)
}

/// Prices and downloads, one under the other.
fn list(s: &Sheet, look: Look, kind: Kind, size: Size, all: &[Item], h: f32) -> Result<()> {
    let top = heading(s, look, kind)?;
    let (_, rows, n) = grid(kind, size, all.len());
    let (side, gap, foot) = if look == Look::Flyouts { (PAD, 6.0, 10.0) } else { (8.0, 4.0, 8.0) };
    let stocks = kind == Kind::Stocks;
    for (i, r) in all.iter().zip(places(s.w, top, h - foot, side, gap, 1, rows, n)) {
        let tall = r.bottom - r.top;
        // What it stands on: the dock widget's own ground.
        match look {
            Look::Flyouts => {}
            _ if !stocks => {
                let c = i.pic.as_ref().map_or(TEAL, |p| tint(p));
                s.shade(r, 4.0, c, darker(c, 0.5), true)?;
            }
            Look::Tiles => s.fill(r, 3.0, if i.up { RISE } else { FALL }, 1.0)?,
            _ => s.card(r)?,
        }
        let white = look == Look::Tiles || (look == Look::Board && !stocks);
        let ink = if white { WHITE } else { s.ink() };
        let pad = if look == Look::Flyouts { 0.0 } else { 10.0 };
        let (mut l, rt) = (r.left + pad, r.right - pad);
        if stocks {
            let c = match look {
                Look::Tiles => WHITE,
                Look::Board => quote_ink(i.up, s.dark()),
                _ => up_down(i.up, s.dark()),
            };
            if tall >= 96.0 {
                line(s, &i.title, l, rt, r.top + 16.0, 13.0, 600, -1, ink, 0.96)?;
                line(s, &i.value, l, rt, r.top + 44.0, 30.0, 600, -1, ink, 1.0)?;
                s.chart(&i.points, None, rect(l, r.top + 66.0, rt, r.bottom - 26.0), r.bottom - 24.0, c)?;
                line(s, &i.detail, l, rt, r.bottom - 14.0, 11.0, 400, -1, c, 1.0)?;
            } else {
                let mid = (r.top + r.bottom) / 2.0;
                let price = 78.0;
                let chart = if rt - l >= 250.0 { 80.0 } else { 0.0 };
                let name_end = rt - price - if chart > 0.0 { chart + 10.0 } else { 0.0 };
                line(s, &i.title, l, name_end, mid - 8.0, 13.0, 600, -1, ink, 0.96)?;
                s.text(&i.detail, rect(l, mid, name_end + if chart > 0.0 { 0.0 } else { price }, mid + 18.0), 11.0, 400, -1, c, 1.0)?;
                line(s, &i.value, rt - price, rt, mid - 8.0, 14.0, 600, 1, ink, 1.0)?;
                if chart > 0.0 {
                    s.chart(&i.points, None, rect(name_end + 8.0, mid - 13.0, name_end + 8.0 + chart, mid + 12.0), mid + 14.0, c)?;
                }
            }
            continue;
        }
        let bar = if look == Look::Flyouts { s.accent() } else { WHITE };
        let badge = |s: &Sheet, x: f32, y: f32, side: f32| -> Result<()> {
            match &i.badge {
                Some(b) => s.picture(Some(b), x, y, side, 4.0, ink),
                None => Ok(()),
            }
        };
        // (The picture over the name wants the height for it.)
        if tall >= 112.0 {
            let y = r.top + 10.0;
            s.picture(i.pic.as_ref(), l, y, 44.0, 6.0, ink)?;
            badge(s, l + 28.0, y + 28.0, 20.0)?;
            line(s, &i.value, l + 52.0, rt, y + 22.0, 24.0, 600, 1, ink, 1.0)?;
            line(s, &i.title, l, rt, r.bottom - 48.0, 13.0, 600, -1, ink, 1.0)?;
            line(s, &i.detail, l, rt, r.bottom - 30.0, 11.0, 400, -1, ink, 0.85)?;
            load_bar(s, rect(l, r.bottom - 16.0, rt, r.bottom - 11.0), i.full, ink, bar)?;
            continue;
        }
        let mid = (r.top + r.bottom) / 2.0;
        s.picture(i.pic.as_ref(), l, mid - 16.0, 32.0, 5.0, ink)?;
        badge(s, l + 18.0, mid + 2.0, 17.0)?;
        l += 42.0;
        let two = tall >= 50.0 && !i.detail.is_empty();
        let name_y = mid - if two { 14.0 } else { 6.0 };
        s.text(&i.title, rect(l, name_y - 9.0, rt - 56.0, name_y + 9.0), 13.0, 600, -1, ink, 1.0)?;
        line(s, &i.value, rt - 52.0, rt, name_y, 14.0, 600, 1, ink, 1.0)?;
        if two {
            s.text(&i.detail, rect(l, mid - 4.0, rt, mid + 12.0), 11.0, 400, -1, ink, 0.85)?;
        }
        load_bar(s, rect(l, mid + if two { 15.0 } else { 7.0 }, rt, mid + if two { 19.0 } else { 11.0 }), i.full, ink, bar)?;
    }
    Ok(())
}

fn weather(s: &Sheet, look: Look, w: &Weather, size: Size, h: f32) -> Result<()> {
    let (top, bottom) = sky(w.code, w.day);
    let degrees = crate::widgets::weather::degrees;
    let pad = if look == Look::Flyouts { PAD } else { 8.0 };
    let (l, r) = (pad, s.w - pad);
    // The part that's now: on the sky, but for Flyouts.
    let head = if size == Size::Small { h - 2.0 * pad } else if look == Look::Tiles { 76.0 } else { 80.0 };
    let ink = if look == Look::Flyouts { s.ink() } else { WHITE };
    let hero_foot = match (look, size) {
        (Look::Board, Size::Medium) => h - 8.0,
        (Look::Board, Size::Large) => 8.0 + 160.0,
        _ => pad + head,
    };
    // The dock widget's own ground: the sky on the board (by day or by night), blue as a tile.
    match look {
        Look::Board => s.shade(rect(l, pad, r, h - pad), 4.0, top, bottom, false)?,
        Look::Tiles => s.fill(rect(l, pad, r, hero_foot), 3.0, BLUE, 1.0)?,
        _ => {}
    }
    match look {
        Look::Board => s.motion(w.code, w.day, rect(l, pad, r, h - pad), 4.0, false)?,
        Look::Tiles => s.motion(w.code, w.day, rect(l, pad, r, hero_foot), 3.0, false)?,
        _ => s.motion(w.code, w.day, rect(0.0, 0.0, s.w, h), 8.0, !s.dark())?,
    }
    let art = |code: u32, day: bool, x: f32, y: f32, k: f32| if look == Look::Flyouts { s.sign(code, day, x, y, k) } else { s.sky(code, day, x, y, k, false) };
    let x = l + 8.0;
    if size == Size::Small {
        line(s, &w.city, x, r - 4.0, pad + 15.0, 12.0, 600, -1, ink, 1.0)?;
        s.text(&w.temp, rect(x, pad + 24.0, r, pad + 72.0), 36.0, if look == Look::Tiles { 350 } else { 600 }, -1, ink, 1.0)?;
        art(w.code, w.day, r - 26.0, pad + 48.0, 34.0)?;
        line(s, &w.word, x, r - 4.0, h - pad - 33.0, 12.0, 600, -1, ink, 1.0)?;
        return s.text(&high_low(w), rect(x, h - pad - 24.0, r - 4.0, h - pad - 6.0), 11.0, 400, -1, ink, 0.85);
    }
    art(w.code, w.day, x + 24.0, pad + 36.0, 46.0)?;
    s.text(&w.temp, rect(x + 56.0, pad + 10.0, x + 150.0, pad + 62.0), 36.0, if look == Look::Tiles { 350 } else { 600 }, -1, ink, 1.0)?;
    line(s, &w.city, x + 140.0, r - 8.0, pad + 25.0, 13.0, 600, 1, ink, 1.0)?;
    line(s, &format!("{}  \u{B7}  {}", w.word, high_low(w)), x + 150.0, r - 8.0, pad + 45.0, 11.0, 400, 1, ink, 0.85)?;
    let hours: Vec<_> = w.hours.iter().take(5).collect();
    let y = match look { Look::Flyouts => pad + 70.0, Look::Board => pad + 76.0, _ => pad + head + 4.0 };
    let hours_h = match (size, look) { (Size::Medium, _) => h - y - pad, (_, Look::Board) => 72.0, _ => 76.0 };
    if !hours.is_empty() {
        if look == Look::Flyouts {
            s.card(rect(l, y, r, y + hours_h))?;
        }
        let gap = if look == Look::Tiles { 4.0 } else { 0.0 };
        let cw = (r - l - gap * (hours.len() - 1) as f32) / hours.len() as f32;
        for (i, hour) in hours.iter().enumerate() {
            let a = l + i as f32 * (cw + gap);
            if look == Look::Tiles {
                s.tile(rect(a, y, a + cw, y + hours_h), darker(BLUE, 0.8), BLUE, 0.0)?;
            }
            s.text(&hour.name, rect(a, y + 4.0, a + cw, y + 20.0), 11.0, 400, 0, ink, 0.9)?;
            art(hour.code, hour.day, a + cw / 2.0, y + hours_h / 2.0 + 1.0, 24.0)?;
            s.text(&degrees(hour.high), rect(a + 3.0, y + hours_h - 20.0, a + cw, y + hours_h - 3.0), 12.0, 600, 0, ink, 1.0)?;
        }
    }
    if size != Size::Large {
        return Ok(());
    }
    let y = match look { Look::Flyouts => y + hours_h + 8.0, Look::Board => hero_foot + 4.0, _ => y + hours_h + 4.0 };
    let days: Vec<_> = w.days.iter().take(5).collect();
    let n = days.len().max(1) as f32;
    // (On the board the days stand on the sky too.)
    let ink = if look == Look::Flyouts { s.ink() } else { WHITE };
    let gap = match look { Look::Tiles => 3.0, Look::Board => 2.0, _ => 0.0 };
    let each = (h - pad - y - gap * (n - 1.0)) / n;
    let (low, high) = w.days.iter().fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d.low), b.max(d.high)));
    let span = (high - low).max(1.0);
    for (i, d) in days.iter().enumerate() {
        let t = y + i as f32 * (each + gap);
        let mid = t + each / 2.0;
        match look {
            Look::Tiles => s.fill(rect(l, t, r, t + each), 3.0, BLUE, 1.0)?,
            Look::Board => s.fill(rect(l + 4.0, t, r - 4.0, t + each), 4.0, (0.0, 0.0, 0.0), 0.16)?,
            _ => {}
        }
        let row = |a: f32, b: f32| rect(a, mid - 9.0, b, mid + 9.0);
        s.text(&d.name, row(l + 9.0, l + 80.0), 12.0, 600, -1, ink, 0.96)?;
        art(d.code, true, l + 92.0, mid, 20.0)?;
        s.text(&degrees(d.low), row(l + 106.0, l + 142.0), 12.0, 400, 1, ink, 0.75)?;
        s.text(&degrees(d.high), row(r - 44.0, r - 9.0), 12.0, 600, 1, ink, 0.96)?;
        let (x0, x1) = (l + 152.0, r - 52.0);
        s.fill(rect(x0, mid - 2.0, x1, mid + 2.0), 2.0, ink, 0.18)?;
        let (from, to) = ((d.low - low) / span, (d.high - low) / span);
        let b = mix(x0, x1, to).max(x0 + 5.0);
        let a = mix(x0, x1, from).min(b - 5.0);
        s.shade(rect(a, mid - 2.0, b, mid + 2.0), 2.0, warmth(from), warmth(to), true)?;
    }
    Ok(())
}

fn music(s: &mut Sheet, look: Look, song: &Card, size: Size, h: f32) -> Result<()> {
    let Card::Song { pic, title, artist, at, .. } = song else { return Ok(()) };
    let c = pic.as_ref().map_or(PLUM, |p| tint(p));
    let coloured = look != Look::Flyouts;
    let ink = if coloured { WHITE } else { s.ink() };
    match look {
        Look::Board => s.shade(rect(6.0, 6.0, s.w - 6.0, h - 6.0), 4.0, c, darker(c, 0.45), true)?,
        Look::Tiles => s.fill(rect(6.0, 6.0, s.w - 6.0, h - 6.0), 3.0, c, 1.0)?,
        _ => {}
    }
    // (The buttons stand where a click looks for them: see `tile::music_part`.)
    let button = |s: &mut Sheet, x: f32, y: f32, symbol: Symbol, main: bool| -> Result<()> {
        let r = rect(x - 20.0, y - 20.0, x + 20.0, y + 20.0);
        let on = if s.dark() { (0.0, 0.0, 0.0) } else { WHITE };
        match look {
            Look::Tiles => s.fill(rect(x - 24.0, y - 20.0, x + 24.0, y + 20.0), 3.0, darker(c, if main { 1.25 } else { 0.55 }), 1.0)?,
            _ if main => s.fill(r, 20.0, if coloured { WHITE } else { s.accent() }, 1.0)?,
            _ => {}
        }
        let glyph = match (main, look) { (true, Look::Board) => c, (true, Look::Flyouts) => on, _ => ink };
        s.icon(icon(symbol), r, 16.0, glyph, 1.0)
    };
    let cover = |s: &Sheet, x: f32, y: f32, side: f32| -> Result<()> {
        if pic.is_some() {
            return s.picture(pic.as_ref(), x, y, side, 4.0, ink);
        }
        let r = rect(x, y, x + side, y + side);
        s.fill(r, 4.0, ink, 0.10)?;
        s.icon(icon(Symbol::Music), r, side * 0.44, ink, 0.9)
    };
    if size == Size::Small {
        cover(s, PAD, PAD, 62.0)?;
        button(s, 132.0, 36.0, Symbol::Play, true)?;
        s.text(title, rect(PAD, 100.0, s.w - PAD, 120.0), 13.0, 600, -1, ink, 1.0)?;
        return s.text(artist, rect(PAD, 120.0, s.w - PAD, 138.0), 12.0, 400, -1, ink, 0.8);
    }
    cover(s, 18.0, 18.0, 128.0)?;
    let (l, r) = (162.0, WIDE - 18.0);
    s.text(title, rect(l, 22.0, r, 42.0), 14.0, 600, -1, ink, 1.0)?;
    s.text(artist, rect(l, 42.0, r, 60.0), 12.0, 400, -1, ink, 0.8)?;
    if let Some((full, done, left)) = at {
        s.bar(rect(l, 72.0, r, 76.0), *full, if coloured { WHITE } else { s.accent() })?;
        s.text(done, rect(l, 80.0, l + 60.0, 96.0), 11.0, 400, -1, ink, 0.8)?;
        s.text(left, rect(r - 60.0, 80.0, r, 96.0), 11.0, 400, 1, ink, 0.8)?;
    }
    let (first, last) = if crate::lang::rtl() { (300.0, 192.0) } else { (192.0, 300.0) };
    button(s, first, 124.0, Symbol::Back, false)?;
    button(s, 246.0, 124.0, Symbol::Play, true)?;
    button(s, last, 124.0, Symbol::Forward, false)
}

/// "15:30", or as Windows has it here, without the seconds.
fn time_of(t: &SYSTEMTIME) -> String {
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    let mut out = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(windows::core::PCWSTR::null(), TIME_NOSECONDS, Some(t), windows::core::PCWSTR::null(), Some(&mut out)) };
    String::from_utf16_lossy(&out[..(n.max(1) - 1) as usize])
}

fn clock(s: &Sheet, look: Look, size: Size, h: f32) -> Result<()> {
    let block = |s: &Sheet, r: D2D_RECT_F| match look {
        Look::Tiles => s.tile(r, BLUE, BLUE, 0.0),
        Look::Board => s.card(r),
        _ => Ok(()),
    };
    let ink = if look == Look::Tiles { WHITE } else { s.ink() };
    let weight = if look == Look::Board { 600 } else { 350 };
    let here = time_now();
    if size == Size::Small {
        let (city, t) = match small_city() { Some((name, t)) => (name, t), None => (crate::lang::t("Local time").into(), here) };
        block(s, rect(8.0, 8.0, s.w - 8.0, h - 8.0))?;
        s.text(&time_of(&t), rect(4.0, 44.0, s.w - 4.0, 96.0), 34.0, weight, 0, ink, 1.0)?;
        return s.text(&city, rect(10.0, 100.0, s.w - 10.0, 120.0), 13.0, 600, 0, ink, 0.85);
    }
    let there = cities_now();
    let n = there.len().max(1) as f32;
    let gap = if look == Look::Flyouts { 0.0 } else { 4.0 };
    let cw = (s.w - 16.0 - gap * (n - 1.0)) / n;
    for (i, (name, t)) in there.iter().enumerate() {
        let x = 8.0 + i as f32 * (cw + gap);
        block(s, rect(x, 8.0, x + cw, h - 8.0))?;
        if look == Look::Flyouts && i > 0 {
            s.fill(rect(x, 34.0, x + 1.0, h - 34.0), 0.0, s.ink(), 0.14)?;
        }
        let (day, off) = super::super::tile::apart(t, &here);
        s.text(name, rect(x + 2.0, 36.0, x + cw - 2.0, 54.0), 12.0, 600, 0, ink, 0.96)?;
        s.text(&time_of(t), rect(x, 60.0, x + cw, 96.0), if n > 3.0 { 17.0 } else { 22.0 }, weight, 0, ink, 1.0)?;
        s.text(day, rect(x, 104.0, x + cw, 118.0), 11.0, 400, 0, ink, 0.75)?;
        s.text(&off, rect(x, 118.0, x + cw, 132.0), 11.0, 400, 0, ink, 0.75)?;
    }
    Ok(())
}

fn calendar(s: &Sheet, look: Look, facts: &Facts, size: Size, h: f32) -> Result<()> {
    let tiles = look == Look::Tiles;
    let ink = if tiles { WHITE } else { s.ink() };
    let block = |s: &Sheet, r: D2D_RECT_F| match look {
        Look::Tiles => s.tile(r, BLUE, BLUE, 0.0),
        Look::Board => s.card(r),
        _ => Ok(()),
    };
    let accent = if tiles { WHITE } else { s.accent() };
    let on_accent = if tiles { BLUE } else if s.dark() { (0.0, 0.0, 0.0) } else { WHITE };
    let month = |s: &Sheet, m: &super::super::tile::Month, l: f32, t: f32, cw: f32, ch: f32, size: f32| -> Result<()> {
        for (i, name) in m.letters.iter().enumerate() {
            s.text(name, rect(l + i as f32 * cw, t, l + (i + 1) as f32 * cw, t + ch), size, 600, 0, ink, 0.6)?;
        }
        for day in 1..=m.long {
            let i = m.starts + day as usize - 1;
            let (x, y) = (l + (i % 7) as f32 * cw, t + (i / 7 + 1) as f32 * ch);
            let today = m.today == Some(day);
            if today {
                let side = ch.min(cw);
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                s.fill(rect(cx - side / 2.0, cy - side / 2.0, cx + side / 2.0, cy + side / 2.0), if tiles { 3.0 } else { side / 2.0 }, accent, 1.0)?;
            }
            s.text(&day.to_string(), rect(x, y, x + cw, y + ch), size, if today { 700 } else { 400 }, 0, if today { on_accent } else { ink }, 0.96)?;
        }
        Ok(())
    };
    let day = |s: &Sheet, weekday: &str, number: u32, l: f32| -> Result<()> {
        s.text(weekday, rect(l, 14.0, l + 140.0, 32.0), 13.0, 600, -1, ink, 0.85)?;
        s.text(&number.to_string(), rect(l - 1.0, 32.0, l + 140.0, 72.0), 32.0, if look == Look::Board { 600 } else { 350 }, -1, ink, 1.0)
    };
    let m = &facts.month;
    if let Some(a) = &facts.agenda {
        let plans = |s: &Sheet, list: &[Plan], x: f32, mut y: f32, wide: f32, none: &str| -> Result<()> {
            if list.is_empty() {
                return s.text(none, rect(x, y, x + wide, y + 16.0), 12.0, 400, -1, ink, 0.6);
            }
            for p in list {
                if y + 32.0 > h - 12.0 {
                    break;
                }
                s.fill(rect(x, y + 2.0, x + 3.0, y + 30.0), 1.5, p.color, 1.0)?;
                s.text(&p.title, rect(x + 9.0, y, x + wide, y + 16.0), 12.0, 600, -1, ink, 0.96)?;
                s.text(&p.time, rect(x + 9.0, y + 15.0, x + wide, y + 31.0), 11.0, 400, -1, ink, 0.7)?;
                y += 36.0;
            }
            Ok(())
        };
        let why = a.why.as_deref().unwrap_or(crate::lang::t("No more events today"));
        let left = if size == Size::Small { s.w - 8.0 } else { s.w / 2.0 - 2.0 };
        block(s, rect(8.0, 8.0, left, h - 8.0))?;
        day(s, &m.weekday, m.day, 17.0)?;
        plans(s, &a.today, 17.0, 78.0, left - 25.0, why)?;
        if size != Size::Small {
            let x = s.w / 2.0 + 2.0;
            block(s, rect(x, 8.0, s.w - 8.0, h - 8.0))?;
            day(s, &a.next.0, a.next.1, x + 9.0)?;
            plans(s, &a.tomorrow, x + 9.0, 78.0, s.w - x - 25.0, crate::lang::t("Nothing planned"))?;
        }
        return Ok(());
    }
    match size {
        Size::Small => {
            block(s, rect(6.0, 6.0, s.w - 6.0, h - 6.0))?;
            s.text(&m.name, rect(14.0, 12.0, s.w - 10.0, 30.0), 12.0, 600, -1, ink, 1.0)?;
            month(s, m, 12.0, 30.0, 20.0, 17.6, 10.5)
        }
        Size::Medium => {
            block(s, rect(8.0, 8.0, 164.0, h - 8.0))?;
            day(s, &m.weekday, m.day, 18.0)?;
            s.text(&m.title, rect(18.0, 128.0, 160.0, 146.0), 12.0, 400, -1, ink, 0.75)?;
            // (Its white words want a tile under them.)
            if tiles {
                block(s, rect(168.0, 8.0, s.w - 8.0, h - 8.0))?;
            }
            month(s, m, 180.0, 16.0, 21.0, 18.8, 11.0)
        }
        Size::Large => {
            block(s, rect(8.0, 8.0, s.w - 8.0, h - 8.0))?;
            s.text(&facts.shown.title, rect(20.0, 16.0, 260.0, 42.0), 16.0, 600, -1, ink, 1.0)?;
            month(s, &facts.shown, 14.0, 50.0, 45.2, 39.6, 14.0)
        }
    }
}

/// One layer of the batteries' card, as `draw` draws it whole; `spots` is given where it moves.
pub fn draw_layer(pen: &Pen, look: Look, facts: &Facts, size: Size, moving: Moving, layer: Layer, spots: &mut Vec<D2D_RECT_F>) -> Result<()> {
    let (w, h) = size.dips();
    let s = Sheet { pen: Some(pen), w, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock: false, part: Part::All };
    match &facts.rings {
        Ok(all) => batteries(&s, look, all, size, h, moving, layer, spots),
        Err(_) => Ok(()),
    }
}

/// What's on a card of this look, drawn with its top left corner at (0, 0) on the card's surface.
pub fn draw(pen: &Pen, look: Look, facts: &Facts, kind: Kind, size: Size, moving: Moving) -> Result<()> {
    let (w, h) = size.dips();
    let mut s = Sheet { pen: Some(pen), w, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock: false, part: Part::All };
    // With nothing to show: what it is, and why.
    let missing = |s: &Sheet, why: &str| -> Result<()> {
        let ink = if look == Look::Tiles {
            s.tile(rect(8.0, 8.0, w - 8.0, h - 8.0), BLUE, BLUE, 0.0)?;
            WHITE
        } else {
            s.ink()
        };
        s.icon(icon(kind.symbol().0), rect(w / 2.0 - 16.0, h / 2.0 - 38.0, w / 2.0 + 16.0, h / 2.0 - 6.0), 24.0, ink, 0.7)?;
        for (i, line) in s.two_lines(why, w - 24.0, 12.0, 400).iter().take(2).enumerate() {
            let y = h / 2.0 + 2.0 + i as f32 * 17.0;
            s.text(line, rect(8.0, y, w - 8.0, y + 17.0), 12.0, 400, 0, ink, 0.85)?;
        }
        Ok(())
    };
    let nothing = crate::lang::t("Nothing to show right now");
    let cards = || facts.other_of(kind).cloned().unwrap_or_else(|| Err(crate::lang::t("Loading\u{2026}").into()));
    match kind {
        Kind::Calendar => calendar(&s, look, facts, size, h),
        Kind::Clock => clock(&s, look, size, h),
        Kind::Weather => match &facts.weather {
            Ok(now) => weather(&s, look, now, size, h),
            Err(why) => missing(&s, why),
        },
        Kind::Music => match facts.other_of(kind) {
            Some(Ok(cards)) => cards.first().map_or(Ok(()), |c| music(&mut s, look, c, size, h)),
            Some(Err(why)) => missing(&s, why),
            None => missing(&s, crate::lang::t("Loading\u{2026}")),
        },
        Kind::Batteries => match &facts.rings {
            Ok(all) if !all.is_empty() => batteries(&s, look, all, size, h, moving, Layer::All, &mut Vec::new()),
            Ok(_) => missing(&s, nothing),
            Err(why) => missing(&s, why),
        },
        Kind::Usage => match cards() {
            Ok(cards) => {
                let all: Vec<_> = cards.iter().filter_map(|c| {
                    let Card::Graph { symbol, value, detail, points, top, .. } = c else { return None };
                    // (The network has no whole to be a share of: its busiest moment stands for it.)
                    let k = if *symbol == Symbol::Download { top.max(0.01) } else { 1.0 };
                    Some(Reading { symbol: *symbol, detail, value, points: points.iter().map(|v| (v / k).clamp(0.0, 1.0)).collect() })
                }).collect();
                if all.is_empty() { missing(&s, nothing) } else { readings(&s, look, &all, size, h) }
            }
            Err(why) => missing(&s, &why),
        },
        Kind::Codex | Kind::Claude => match cards() {
            Ok(cards) => {
                let all: Vec<_> = cards.iter().filter_map(|c| {
                    let Card::Dial { title, detail, value, full, pic, gone } = c else { return None };
                    Some(Limit { title, detail, value, full: *full, pic: pic.as_ref(), gone: *gone })
                }).collect();
                if all.is_empty() { missing(&s, nothing) } else { limits(&s, look, kind, &all, size, h) }
            }
            Err(why) => missing(&s, &why),
        },
        _ => match items(facts, kind) {
            Ok(all) if !all.is_empty() => list(&s, look, kind, size, &all, h),
            Ok(_) => missing(&s, nothing),
            Err(why) => missing(&s, &why),
        },
    }
}
