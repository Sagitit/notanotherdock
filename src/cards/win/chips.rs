//! The widgets as they stand in the dock, in the three looks (see `win`): each widget says what
//! it has to show (`Chip`s), and they're laid out, turned over and drawn here.

use super::*;
use crate::widgets::paint::{Paint, paint};
use crate::widgets::{Ctx, Drawn, flow::Flow, pages};
use windows::UI::Composition::CompositionDrawingSurface;

#[derive(Clone, Debug)]
pub enum Chip {
    /// `hint`: what's coming ("Rain from 6 PM"). `ends`: the day's high and low.
    Weather { code: u32, day: bool, temp: String, word: String, range: String, hint: Option<String>, brief: String, ends: [String; 2], hours: Vec<Ahead>, old: bool },
    Reading { symbol: Symbol, value: String, full: Option<f32>, points: Vec<f32> },
    Quote { symbol: String, price: String, change: String, up: bool, points: Vec<f32>, old: bool },
    /// `swing`: how its level's surface swings (see `slosh`).
    Battery { symbol: Symbol, percent: u8, charging: bool, swing: [f32; 2], time: Option<f32>, name: String },
    /// `left`: when it starts afresh ("2h 10m left"). `name`: stands in for the logo when there's none. `clay`: the provider's own colour is Claude's.
    Limit { logo: Option<Pic>, name: &'static str, label: String, value: String, full: Option<f32>, gone: Option<f32>, clay: bool },
    /// Both of a provider's limits as one, the shorter first (liquid glass).
    Limits { logo: Option<Pic>, name: &'static str, clay: bool, parts: Vec<Share> },
    Load { pic: Option<Pic>, badge: Option<Pic>, name: String, value: String, detail: String, full: Option<f32>, more: usize },
}

/// How much of a limit is used.
#[derive(Clone, Debug)]
pub struct Share {
    pub label: String,
    pub value: String,
    pub full: f32,
}

/// Liquid glass's own looks (see `soft`).
pub fn soft(look: Look) -> bool {
    super::soft::is(look)
}

/// The colour all of a widget stands on, if its look gives it one.
pub fn base(look: Look, light: bool) -> Option<(Rgb, f32)> {
    match look {
        Look::Soft => Some(super::soft::surface(light)),
        Look::SoftGlass if light => Some(super::soft::FROST),
        _ => None,
    }
}

/// The thin light line round a pill in colour: how strong, and how wide (DIPs).
pub fn rim(look: Look, id: WidgetId, light: bool) -> Option<(f32, f32)> {
    (look == Look::Soft && id != WidgetId::Music).then_some((if light { 0.7 } else { 0.24 }, 0.8))
}

/// How wide (DIPs) a widget's small, medium and large are with liquid glass (never past its own
/// limits: large is often all it has to say).
pub fn three_sizes(id: WidgetId) -> [f32; 3] {
    match id {
        WidgetId::Resources => [70.0, 140.0, 520.0],
        WidgetId::Battery => [70.0, 140.0, 280.0],
        WidgetId::Stocks => [90.0, 180.0, 372.0],
        WidgetId::Weather => [70.0, 170.0, 520.0],
        WidgetId::Music => [70.0, 256.0, 340.0],
        WidgetId::Steam => [70.0, 210.0, 320.0],
        _ => [70.0, 170.0, 520.0],
    }
}

pub(super) fn short(s: Symbol) -> &'static str {
    match s {
        Symbol::Processor => "CPU",
        Symbol::Memory => "RAM",
        Symbol::Graphics => "GPU",
        _ => crate::lang::t("Net"),
    }
}

/// Which chips are on show, kept by the widget.
pub struct Turn<'a> {
    pub first: &'a mut usize,
    pub drawn_first: &'a mut usize,
    pub flow: &'a mut Flow,
}

pub struct Shown {
    pub drawn: Drawn,
    pub items: Vec<usize>,
    /// Everything is on show: there's nothing for the wheel to bring.
    pub all: bool,
}

/// It has a background of its own instead of standing on the dock's glass.
fn block(look: Look) -> bool {
    matches!(look, Look::Board | Look::Tiles)
}

/// Whether each block lights up under the mouse, in its own shape, instead of the glass behind.
pub fn lights_blocks(cfg: &crate::config::Config, id: WidgetId) -> bool {
    id != WidgetId::Music && cfg.dock_look().is_some_and(|l| block(l) || l == Look::Soft)
}

/// Whether they stand in one block together: the board's batteries, whose levels fill the glass.
fn shares_glass(look: Look, chips: &[Chip]) -> bool {
    look == Look::Board && matches!(chips.first(), Some(Chip::Battery { .. }))
}

/// How round (DIPs) a block's own corners are, beside another one.
fn own_corner(look: Look) -> f32 {
    if look == Look::Tiles { 4.0 } else { 8.0 }
}

/// The same, never rounder than the glass they're in.
fn corner(ctx: &Ctx, look: Look) -> f32 {
    own_corner(look).min(frame(ctx).1 / ctx.s)
}

/// The shape (pixels) a widget's picture is cut to: how far in from the glass's edge, and how
/// round. It's the shape that lights up under the mouse, so nothing shows outside it as it scrolls.
pub fn frame(ctx: &Ctx) -> (f32, f32) {
    // (Liquid glass's widgets are as big as their glass, and so are all of them at the side.)
    if ctx.cfg.layout.dock_edge.side() || ctx.cfg.dock_look().is_some_and(soft) {
        return (0.0, ctx.radius);
    }
    let edge = (5.0 * ctx.s).round();
    (edge, (ctx.radius - edge).max(0.0).min(ctx.h / 2.0 - edge))
}

/// How far (pixels) the picture fades out at the top and foot of that shape. Blocks fill it to the
/// edge, and so does a song's cover.
pub fn fade(ctx: &Ctx) -> f32 {
    if ctx.id == WidgetId::Music || ctx.cfg.layout.dock_edge.side() || ctx.cfg.dock_look().is_some_and(|l| block(l) || soft(l)) { 0.0 } else { (7.0 * ctx.s).round() }
}

/// The light on the blocks at `lit` (see `Drawn::lights`).
pub fn light(ctx: &Ctx, surface: &CompositionDrawingSurface, w: f32, lit: &[[f32; 2]]) -> Result<()> {
    let look = ctx.cfg.dock_look().unwrap_or_default();
    let (edge, round) = frame(ctx);
    let (c, a) = if matches!(look, Look::Board | Look::Soft) && ctx.light { ((0.0, 0.0, 0.0), 0.07) } else { (WHITE, if look == Look::Tiles { 0.06 } else { 0.12 }) };
    if ctx.cfg.layout.dock_edge.side() {
        return super::rail::light(ctx, surface, w, c, a);
    }
    paint(ctx, surface, w, |p: &Paint| {
        p.pen(!ctx.light, crate::settings::accent_on(!ctx.light), |pen| {
            let sheet = Sheet { pen: Some(pen), w: w / p.s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true, part: Part::All };
            let px = |l: f32, r: f32| rect(l / p.s, edge / p.s, r / p.s, (p.h - edge) / p.s);
            pen.rounded(px(edge, w - edge), round / p.s, || {
                lit.iter().try_for_each(|b| {
                    let whole = b[0] <= edge + 0.5 && b[1] >= w - edge - 0.5;
                    sheet.fill(px(b[0], b[1]), if whole { 0.0 } else { corner(ctx, look) }, c, a)
                })
            })
        })
    })
}

/// How wide (DIPs) a chip is: at its narrowest, with everything it shows by itself, and with what
/// there's more to say when it's made wider still. (All with the margins inside a block.)
#[derive(Clone, Copy)]
struct Size {
    least: f32,
    whole: f32,
    most: f32,
    /// For one that can give up some of its chart (or name) to let another in: the least it needs
    /// beside another, and as the first of them. None: it joins only whole.
    join: Option<(f32, f32)>,
}

/// Sizes of letters on a tile: what it is, and its number.
const TILE_NAME: f32 = 14.0;
const TILE_VALUE: f32 = 18.0;
/// A battery running low, where orange means charging: red (the tile's ground, and its level).
pub(super) const LOW: Rgb = (0.52, 0.10, 0.09);
pub(super) const LOW_FULL: Rgb = (0.86, 0.22, 0.19);

/// Each kind of device fizzes its own way.
pub(super) fn icon_seed(symbol: Symbol) -> u8 {
    match symbol {
        Symbol::Mouse => 1,
        Symbol::Keyboard => 2,
        Symbol::Headphones => 3,
        _ => 4,
    }
}
/// The narrowest tile: they line up as one row.
const TILE: f32 = 64.0;
/// The logo before a limit's name.
const LOGO: f32 = 20.0;

/// `m`: how wide a text is at a size and weight.
fn size(m: &dyn Fn(&str, f32, i32) -> f32, look: Look, c: &Chip, first: bool, one: bool) -> Size {
    if soft(look) {
        let (least, whole, most) = super::soft::size(m, c, one);
        let join = super::soft::join(m, c).map(|(beside, ahead)| (beside.min(whole), ahead.min(whole)));
        return Size { least, whole: whole.max(least), most: most.max(whole), join };
    }
    let (least, whole, most) = match c {
        Chip::Weather { hours, .. } => {
            let w = weather(m, look, c);
            let pad = if look == Look::Flyouts { 0.0 } else { 16.0 };
            // (Made wider still, the hours to come.)
            let to_come = if hours.is_empty() { 0.0 } else { BEFORE_HOURS + HOUR * hours.len() as f32 };
            (w[0] + pad, w[2] + pad, w[2] + pad + to_come)
        }
        Chip::Reading { symbol, full, .. } => {
            let widest = if full.is_some() { "100%" } else { "999 KB/s" };
            let w = match look {
                Look::Flyouts => m(widest, 14.0, 600).max(42.0),
                Look::Board => (24.0 + m(short(*symbol), 12.0, 400) + m(widest, 14.0, 600)).max(88.0),
                _ => (16.0 + m(widest, TILE_VALUE, 600)).max(TILE),
            };
            (w, w, w)
        }
        Chip::Quote { symbol, price, change, .. } => {
            let words = m(symbol, 14.0, 600).max(m(change, 12.0, 400));
            let w = match look {
                Look::Flyouts => words,
                Look::Board => words + 12.0 + 62.0 + 8.0,
                _ => (16.0 + m(symbol, TILE_NAME, 400).max(m(change, TILE_VALUE, 600))).max(76.0),
            };
            // (Made wider, the price joins the symbol.)
            let both = priced(symbol, price);
            let most = match look {
                Look::Flyouts => m(&both, 14.0, 600),
                Look::Board => m(&both, 14.0, 600).max(words) + 12.0 + 62.0 + 8.0,
                _ => 16.0 + m(&both, TILE_NAME, 400),
            };
            (w, w, most.max(w))
        }
        Chip::Battery { name, .. } => {
            let w = match look { Look::Flyouts => 34.0, Look::Board => 42.0, _ => TILE };
            // (Made wider, each grows into its name and a big number beside its sign.)
            (w, w, named(m, name).max(w))
        }
        Chip::Limit { label, value, .. } => {
            let whose = whose(m, look, c, first);
            match look {
                Look::Flyouts => {
                    let w = whose + 56.0;
                    (w, w, w.max(whose + m(value, 14.0, 600)))
                }
                Look::Board => {
                    let w = whose + 112.0;
                    (w, w, w.max(whose + 22.0 + m(label, 12.0, 400) + m(value, 14.0, 600)))
                }
                _ => {
                    let w = (12.0 + whose + m(label, TILE_NAME, 400)).max(TILE);
                    (w, w, w)
                }
            }
        }
        Chip::Load { name, detail, value, more, .. } => {
            let count = if *more == 0 { 0.0 } else if look == Look::Tiles { 2.0 * COUNT } else { COUNT };
            let below = m(&format!("{value}, {detail}"), 12.0, 400).min(150.0).max(WORDS);
            // (A long name is cut until it's made wider.)
            let [whole, most] = [170.0, 280.0].map(|to| (m(name, 14.0, 600) + 1.0 + count).min(to).max(below));
            match look {
                Look::Flyouts => (42.0 + 40.0, 42.0 + whole, 42.0 + most),
                Look::Board => (62.0 + 40.0, 62.0 + whole, 62.0 + most),
                _ => (100.0, 14.0 + whole, 14.0 + most),
            }
        }
        Chip::Limits { .. } => (0.0, 0.0, 0.0),
    };
    let join = match c {
        // (The board's chart shrinks, and goes; the other looks have none.)
        Chip::Quote { symbol, change, .. } if look == Look::Board => {
            let words = m(symbol, 14.0, 600).max(m(change, 12.0, 400));
            Some((words + 16.0, words + 12.0 + 28.0 + 8.0))
        }
        // (The bar shrinks to the width of its words.)
        Chip::Limit { label, value, .. } if look == Look::Board => {
            let words = (m(label, 12.0, 400) + 6.0 + m(value, 14.0, 600).max(m("100%", 14.0, 600)) + 16.0).max(72.0);
            Some((words, words + whose(m, look, c, first)))
        }
        Chip::Load { .. } if look != Look::Tiles => Some((least, least - 40.0 + WORDS)),
        _ => None,
    };
    Size { least, whole, most, join }
}

fn priced(symbol: &str, price: &str) -> String {
    format!("{symbol}  {price}")
}

/// A symbol in the middle at `x`; as its price comes (0 to 1) beside it, the two move over evenly
/// to stay in the middle, and the price fades in where it'll stay.
#[allow(clippy::too_many_arguments)]
fn named_price(s: &Sheet, m: &dyn Fn(&str, f32, i32) -> f32, (symbol, price): (&str, &str), x: f32, y: f32, size: f32, weight: i32, c: Rgb, a: f32, come: f32) -> Result<()> {
    let both = priced(symbol, price);
    let (one, all) = (m(symbol, size, weight), m(&both, size, weight));
    let left = x - (one + (all - one) * come) / 2.0;
    s.text(symbol, rect(left, y - 13.0, left + one + 1.0, y + 13.0), size, weight, -1, c, a)?;
    if come > 0.0 {
        s.text(&both[symbol.len()..], rect(left + one, y - 13.0, left + all + 1.0, y + 13.0), size, weight, -1, c, a * come)?;
    }
    Ok(())
}

/// Each hour of weather to come, and the room for the line before the first.
const HOUR: f32 = 43.0;
const BEFORE_HOURS: f32 = 12.0;

/// How wide a battery is with its sign, and its name over a big percentage.
fn named(m: &dyn Fn(&str, f32, i32) -> f32, name: &str) -> f32 {
    (BIG_ICON + 8.0 + m(name, 12.0, 400).clamp(m("100%", BIG_NUMBER, 600) + 14.0, 120.0) + 20.0).ceil()
}
const BIG_ICON: f32 = 30.0;
const BIG_NUMBER: f32 = 20.0;

/// Room beside a download's picture for its name, not only its number.
const WORDS: f32 = 70.0;
/// Room for how many more are being downloaded ("+2").
const COUNT: f32 = 24.0;

/// The weather's group in a look, without margins: the sign and the temperature, with the sky in words
/// too, and with what's to come.
fn weather(m: &dyn Fn(&str, f32, i32) -> f32, look: Look, c: &Chip) -> [f32; 3] {
    let Chip::Weather { temp, word, range, hint, .. } = c else { return [0.0; 3] };
    let hint = hint.as_ref().unwrap_or(range);
    match look {
        Look::Flyouts => {
            let t = m(temp, 14.0, 600);
            let w = 32.0 + t.max(m(word, 12.0, 400));
            // (Wider, the word joins the temperature and what's coming takes its line.)
            [32.0 + t, w, w.max(32.0 + (t + 6.0 + m(word, 12.0, 400)).max(m(hint, 12.0, 400)))]
        }
        Look::Board => {
            let small = 40.0 + m(temp, 20.0, 600);
            let word = small + 10.0 + m(word, 14.0, 600);
            [small, word, word.max(small + 10.0 + m(hint, 12.0, 400))]
        }
        _ => {
            let small = (32.0 + m(temp, 18.0, 600)).max(60.0);
            let word = small.max(m(word, 12.0, 400));
            [small, word, word.max(m(hint, 12.0, 400)).max(m(range, 12.0, 400)).max(80.0)]
        }
    }
}

/// How much of a limit's width goes to whose it is: a logo or a name before the first.
fn whose(m: &dyn Fn(&str, f32, i32) -> f32, look: Look, c: &Chip, first: bool) -> f32 {
    let Chip::Limit { logo, name, .. } = c else { return 0.0 };
    match (first, logo) {
        (false, _) => 0.0,
        (_, Some(_)) => LOGO + if look == Look::Tiles { 5.0 } else { 8.0 },
        (_, None) if look == Look::Tiles => m(name, TILE_NAME, 400) + 5.0,
        (_, None) => m(name, 14.0, 600) + 10.0,
    }
}

/// Which show from `first`, and the width each of those starts from: all of them what they're
/// `wanted` at (or what's enough of one that can give up its chart or name, see `Size::join`),
/// except that with room for only one, the next may join without. None starts from more than
/// there's room for: it would be drawn past the glass, cut at both ends.
fn picked(wanted: &[f32], joins: &[Option<(f32, f32)>], first: usize, room: f32, gap: f32) -> (Vec<usize>, Vec<f32>) {
    let mut need: Vec<f32> = joins.iter().zip(wanted).map(|(j, w)| j.map_or(*w, |j| j.1).min(room)).collect();
    let mut items = pages::shown(&need, first, room, gap);
    if items.len() == 1 && need.len() > 1 {
        let next = (first + 1) % need.len();
        if let Some(j) = joins[next].filter(|j| need[first] + gap + j.0 <= room + 0.5) {
            need[next] = j.0;
            items.push(next);
        }
    }
    (items, need)
}

/// `room` shared between parts that take at least `least` each: all alike, but none under its least.
fn shared(least: &[f32], room: f32) -> Vec<f32> {
    let mut sorted = least.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    // The widest keep their least while that's over an equal share of what's left.
    let (mut left, mut n) = (room, least.len() as f32);
    let mut level = 0.0;
    for v in sorted {
        level = left / n;
        if v <= level {
            break;
        }
        left -= v;
        n -= 1.0;
    }
    least.iter().map(|v| v.max(level)).collect()
}

#[test]
fn parts_share_the_room_alike_at_every_width() {
    assert_eq!(shared(&[100.0, 40.0], 200.0), vec![100.0, 100.0]);
    // Too little for alike: the one with the higher least keeps it, the rest is the other's.
    assert_eq!(shared(&[140.0, 40.0], 200.0), vec![140.0, 60.0]);
    // No step on the way: a pixel more room is never more than a pixel more for either.
    let mut was = shared(&[140.0, 60.0], 200.0);
    for room in 201..400 {
        let now = shared(&[140.0, 60.0], room as f32);
        assert!(now.iter().zip(&was).all(|(n, w)| *n >= *w - 0.01 && *n - *w <= 1.01), "{room}: {was:?} {now:?}");
        was = now;
    }
}

#[test]
fn one_item_never_starts_wider_than_the_room_it_has() {
    // A quote alone in a widget narrower than its price and chart.
    let quotes = [Some((60.0, 140.0)), Some((60.0, 140.0))];
    let (items, need) = picked(&[200.0, 200.0], &quotes, 0, 90.0, 10.0);
    assert_eq!((items, need[0]), (vec![0], 90.0));
    // With room for one of them whole, the next joins without its chart.
    let (items, need) = picked(&[200.0, 200.0], &quotes, 1, 210.0, 10.0);
    assert_eq!((items, need[1], need[0]), (vec![1, 0], 140.0, 60.0));
}

/// Draws `chips` as a widget: as many as fit, side by side (on a dock at the side: see `rail`).
pub fn draw(ctx: &Ctx, surface: &CompositionDrawingSurface, look: Look, chips: &[Chip], turn: Turn) -> Result<Shown> {
    if ctx.cfg.layout.dock_edge.side() {
        return super::rail::draw(ctx, surface, look, chips, turn);
    }
    let s = ctx.s;
    let blocks = block(look);
    let soft = soft(look);
    let edge = if soft { 0.0 } else { (5.0 * s).round() };
    let one_glass = shares_glass(look, chips);
    let (pad, gap) = if soft { (super::soft::PAD * s, super::soft::gap(chips.first()) * s) } else if blocks { (edge, if one_glass { 0.0 } else { (4.0 * s).round() }) } else { (14.0 * s, 16.0 * s) };
    let dwrite = ctx.gfx.dwrite();
    let m = |t: &str, size: f32, weight: i32| crate::cards::text_width(&dwrite, t, size * s, weight, size > 19.0).unwrap_or(0.0) / s;
    let px = |v: f32| (v * s).ceil() + 1.0;
    let sizes: Vec<Size> = chips.iter().enumerate().map(|(i, c)| size(&m, look, c, i == (*turn.first).min(chips.len() - 1), chips.len() == 1)).collect();
    let mut sizes = sizes;
    // (Batteries share the room alike: each can be given what the longest name takes, or that one
    // would never show its own.)
    if chips.len() > 1 && matches!(chips.first(), Some(Chip::Battery { .. })) {
        let most = sizes.iter().map(|z| z.most).fold(0.0, f32::max);
        sizes.iter_mut().for_each(|z| z.most = most);
    }
    if look == Look::Tiles && matches!(chips.first(), Some(Chip::Limit { .. })) {
        // (Tiles of one kind are as wide as each other, whatever name the first carries.)
        let widest = sizes.iter().map(|w| w.whole).fold(0.0, f32::max);
        sizes.iter_mut().for_each(|w| (w.least, w.whole, w.most, w.join) = (widest, widest, widest, None));
    }
    let mut each: Vec<f32> = sizes.iter().map(|w| px(w.whole)).collect();
    // (What one can't do without: the soft ones say less when there's less room.)
    let needs: Vec<f32> = sizes.iter().map(|w| px(if soft { w.least } else { w.join.map_or(w.whole, |j| j.0) })).collect();
    let whole = (2.0 * pad + each.iter().sum::<f32>() + gap * each.len().saturating_sub(1) as f32).ceil();
    // (Any of them can be the first, so scrolling never changes how wide it is.)
    let widest = if soft { needs.iter().copied().fold(0.0, f32::max) } else { chips.iter().map(|c| { let z = size(&m, look, c, true, false); px(z.join.map_or(z.whole, |j| j.1)) }).fold(0.0, f32::max) };
    let min = (2.0 * pad + if chips.len() == 1 { px(sizes[0].least) } else { widest }).ceil();
    // Made wider than for everything, each has the same room for more.
    let more = sizes.iter().map(|w| px(w.most) - px(w.whole)).fold(0.0, f32::max);
    let max = (whole + more * chips.len() as f32).max(min);
    // (By itself it leaves room for others; it can be made wide enough for all it has.)
    let natural = if soft { super::soft::natural(chips, &each, pad, gap) } else { whole }.min(520.0 * s);
    let w = if chips.len() == 1 {
        // Sized to show everything: it stays so when its words get longer.
        let full = ctx.preferred_form == Some(2);
        let w = ctx.width.unwrap_or(natural).max(if full { whole } else { 0.0 }).clamp(min, max).round();
        each[0] = w - 2.0 * pad;
        w
    } else {
        let keep = pages::room_for(&needs, ctx.preferred_form.unwrap_or(0) as usize, pad, gap);
        ctx.width.unwrap_or(natural).max(keep).clamp(min, max).round()
    };
    if soft {
        each.iter_mut().for_each(|e| *e = e.min(w - 2.0 * pad));
    }
    // Which show from `first`, and what each of those needs: all of them its whole self (or enough
    // of its chart or name), except that with room for only one, the next may join without.
    // (Taken now: one by itself, or a soft one, has had its width cut to the room.)
    let wanted: Vec<f32> = each.clone();
    let joins: Vec<Option<(f32, f32)>> = sizes.iter().map(|z| z.join.map(|j| (px(j.0), px(j.1)))).collect();
    let pick = |first: usize, room: f32| picked(&wanted, &joins, first, room, gap);
    let first = (*turn.first).min(chips.len().saturating_sub(1));
    let (items, lead) = pick(first, w - 2.0 * pad);
    // Scrolled on to others, they slide in whole; made wider or narrower, one that comes in or goes opens or closes between the others.
    if *turn.drawn_first != first {
        if !crate::widgets::resize_held() {
            turn.flow.jump();
        }
        *turn.drawn_first = first;
    }
    // They share out the room there is alike, at every width.
    // (One that joins without its chart or name has it back as soon as its share allows.)
    if !items.is_empty() {
        let short = items.iter().any(|&k| lead[k] < wanted[k].min(w - 2.0 * pad));
        let least: Vec<f32> = items.iter().map(|&k| if short { needs[k].min(lead[k]) } else { lead[k] }).collect();
        let room = w - 2.0 * pad - gap * items.len().saturating_sub(1) as f32;
        items.iter().zip(shared(&least, room)).for_each(|(&k, v)| each[k] = v);
    }
    let used = items.iter().map(|&k| each[k]).sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut x = (w - used) / 2.0;
    let mut target = vec![];
    for &k in &items {
        target.push((k as u32, x / w, (x + each[k]) / w));
        x += each[k] + gap;
    }
    // (They light up as one: a click anywhere opens the one panel they share.)
    let lights: Vec<Vec<[f32; 2]>> = if blocks {
        let each: Vec<[f32; 2]> = target.iter().map(|t| [t.1 * w, t.2 * w]).collect();
        if one_glass {
            vec![vec![[pad, w - pad]]]
        } else {
            vec![each]
        }
    } else {
        vec![]
    };
    let (now, animate) = (std::time::Instant::now(), ctx.animate());
    let flow = turn.flow;
    let parts = flow.side_by_side(&target, now, animate);
    let accent = crate::settings::accent_on(!ctx.light);
    // (A tile too narrow for what's to come doesn't turn over, nor one that's being resized.)
    let face = if w + 0.5 >= whole && !crate::widgets::resize_held() { face(look) } else { 0 };
    // (What fills a soft pill reaches past its ends, for when its glass is pulled past its widest.)
    let past = if soft { (super::soft::PAST * s).round() } else { 0.0 };
    paint(ctx, surface, w + 2.0 * past, |p: &Paint| {
        p.aside(past).pen(!ctx.light, accent, |pen| {
            let sheet = Sheet { pen: Some(pen), w: w / s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true, part: Part::All };
            let glass = rect(0.0, 0.0, w / s, p.h / s);
            if soft {
                let mut row: Vec<_> = parts.iter().filter(|p| p.2 > p.1).collect();
                row.sort_by(|a, b| a.1.total_cmp(&b.1));
                let between: Vec<f32> = row.windows(2).map(|p| (p[0].2 + p[1].1) / 2.0 * w / s).collect();
                super::soft::under(&sheet, look, chips, glass, &between)?;
            }
            // (The dock cuts the widget to its glass's corners: see `frame`.)
            for &(k, l, r) in &parts {
                let k = k as usize;
                let (Some(c), Some(&need)) = (chips.get(k), needs.get(k)) else { continue };
                let (l, r) = (l * w, r * w);
                if r - l < 1.0 {
                    continue;
                }
                let px = |l: f32, r: f32| rect(l / s, edge / s, r / s, (p.h - edge) / s);
                let seen = if blocks { px(l, r) } else { rect(l / s, 0.0, r / s, p.h / s) };
                let round = if blocks && parts.len() > 1 && !one_glass { corner(ctx, look) } else { 0.0 };
                let begins = if one_glass { l <= edge + 1.0 } else { Some(&k) == items.first() };
                if chips.len() == 1 || r - l >= need - 1.0 {
                    let mut ease = |i: u32, on: bool| flow.ease(k as u32 * 8 + i, on, now, animate);
                    if soft {
                        super::soft::chip(&sheet, look, c, &super::soft::Place { r: px(l, r), pill: glass, alone: chips.len() == 1 }, &mut ease)?;
                        continue;
                    }
                    pen.cut(seen, round.min((r - l) / s / 2.0), false, || chip(&sheet, look, c, px(l, r), begins, face, &mut ease))?;
                    continue;
                }
                // Opening or closing between the others: its ground is as wide as it's open, so there's
                // never a hole, and its words fade, drawing in only a little: never a sliver of them.
                let open = (r - l) / need;
                let mut ease = |i: u32, _: bool| flow.ease(k as u32 * 8 + i, false, now, animate);
                if soft {
                    let shown = ((open - 0.6) / 0.4).clamp(0.0, 1.0);
                    let mid = (l + r) / 2.0;
                    let place = super::soft::Place { r: px(mid - need / 2.0, mid + need / 2.0), pill: glass, alone: false };
                    pen.faded(shown, |pen| pen.scaled(open.max(0.85), mid / s, p.h / s / 2.0, || {
                        super::soft::chip(&Sheet { pen: Some(pen), w: w / s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true, part: Part::All }, look, c, &place, &mut ease)
                    }))?;
                    continue;
                }
                let part = |part| Sheet { pen: Some(pen), w: w / s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true, part };
                pen.cut(seen, round.min((r - l) / s / 2.0), true, || chip(&part(Part::Ground), look, c, px(l, r), begins, face, &mut ease))?;
                let shown = ((open - 0.6) / 0.4).clamp(0.0, 1.0);
                if shown > 0.0 {
                    let mid = (l + r) / 2.0;
                    pen.faded(shown, |pen| pen.scaled(open.max(0.85), mid / s, p.h / s / 2.0, || {
                        chip(&part(Part::Words), look, c, px(mid - need / 2.0, mid + need / 2.0), begins, face, &mut ease)
                    }))?;
                }
            }
            Ok(())
        })
    })?;
    flow.keep_eased(|id| parts.iter().any(|p| p.0 == id / 8));
    let form = if chips.len() == 1 { if w + 0.5 >= whole { 2 } else { 1 } } else { items.len() as u8 };
    // A single live tile turns over by itself now and then.
    let page = if matches!(chips, [Chip::Weather { .. }]) { face as u32 } else { first as u32 };
    // (Liquid glass's usage is one chip: its second period can be what doesn't fit.)
    let cut = matches!(chips, [Chip::Limits { parts, .. }] if soft && parts.len() > 1 && each[0] / s + 1.0 < sizes[0].most);
    let all = items.len() == chips.len() && !cut;
    Ok(Shown { drawn: Drawn { w, zones: vec![[0.0, w]], lights, min, max, form, page, eases: true, ground: None }, items, all })
}

/// Which side a live tile shows: they turn over every 8 seconds.
pub fn face(look: Look) -> usize {
    if look != Look::Tiles || crate::motion::reduced() {
        return 0;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| (t.as_secs() / 8 % 2) as usize)
}

/// Text with its middle at (`x`, `y`).
fn middle(s: &Sheet, t: &str, x: f32, y: f32, size: f32, weight: i32, c: Rgb, a: f32) -> Result<()> {
    s.text(t, rect(x - 200.0, y - 13.0, x + 200.0, y + 13.0), size, weight, 0, c, a)
}

/// Draws one in `r`: everything in the middle, except words beside a sign when there's room for both.
/// `ease`: how far (0 to 1) something that shows only when there's room for it has come in.
#[allow(clippy::too_many_arguments)]
fn chip(s: &Sheet, look: Look, c: &Chip, r: D2D_RECT_F, first: bool, face: usize, ease: &mut dyn FnMut(u32, bool) -> f32) -> Result<()> {
    let Some(pen) = s.pen else { return Ok(()) };
    let (l, rt, mid, x) = (r.left, r.right, (r.top + r.bottom) / 2.0, (r.left + r.right) / 2.0);
    let m = |t: &str, size: f32, weight: i32| pen.width(t, size, weight).unwrap_or(0.0);
    // Text from `x`, as far as it goes.
    let from = |t: &str, x: f32, y: f32, size: f32, weight: i32, c: Rgb, a: f32| s.text(t, rect(x, y - 13.0, x + m(t, size, weight) + 1.0, y + 13.0), size, weight, -1, c, a);
    // What no longer has room fades as the room goes, so it never lies over what's beside it.
    let fits = |room: f32, need: f32| (1.0 + (room - need) / 10.0).clamp(0.0, 1.0);
    // First what's there moves aside, then the new comes in (and the other way round as it goes).
    let steps = |v: f32| ((v * 2.0).min(1.0), (v * 2.0 - 1.0).max(0.0));
    let quiet = if s.dark() { 0.9 } else { 0.76 };
    let (name_y, value_y) = (r.top + 17.0, r.bottom - 17.0);
    match (look, c) {
        // (See `soft`.)
        (_, Chip::Limits { .. }) => Ok(()),
        (_, Chip::Weather { code, day, temp, word, range, hint, old, hours, .. }) => {
            let hint = hint.as_ref().unwrap_or(range);
            let sizes = weather(&m, look, c);
            let room = rt - l - if look == Look::Flyouts { 0.0 } else { 16.0 } + 0.5;
            let (worded, word_a) = steps(ease(0, room >= sizes[1]));
            let word_a = word_a * fits(room, sizes[1]);
            // Until there's room for the word, the sign and the temperature grow into it.
            let k = 1.0 + (0.2 * ((room - sizes[0]) / (sizes[1] - sizes[0]).max(1.0)).clamp(0.0, 1.0)).min(room / sizes[0] - 1.0).max(0.0) * (1.0 - worded);
            let a = if *old { 0.6 } else { 1.0 };
            // As many hours to come as fit whole after that, each coming in by itself; what was
            // there moves along to make room for them.
            let base = sizes[2];
            let fit = ((room - base - BEFORE_HOURS) / HOUR).floor().max(0.0) as usize;
            let mut come = [0.0; 5];
            for (i, c) in come.iter_mut().enumerate().take(hours.len()) {
                *c = ease(2 + i as u32, fit > i);
            }
            let (more, count) = (come[0], come.iter().sum::<f32>());
            let all = base + BEFORE_HOURS * more + HOUR * count;
            let middle_of_all = x;
            let x = mix(x, middle_of_all - all / 2.0 + base / 2.0, more);
            // (A tile with hours beside it doesn't turn over.)
            let face = if fit > 0 && !hours.is_empty() { 0 } else { face };
            match look {
                Look::Flyouts => {
                    s.motion(*code, *day, r, 0.0, !s.dark())?;
                    let (more, hint_a) = steps(ease(1, room >= sizes[2]));
                    let (moved, beside_a) = (more, if sizes[2] > sizes[1] { hint_a * fits(room, sizes[2]) } else { 0.0 });
                    let left = x - mix(sizes[0] * k, mix(sizes[1], sizes[2], moved).min(room), worded) / 2.0;
                    s.sign(*code, *day, left + 13.0 * k, mid, 26.0 * k)?;
                    from(temp, left + 32.0 * k, mid - 9.0 * worded, 14.0 * k, 600, s.ink(), 0.96 * a)?;
                    let under = if sizes[2] > sizes[1] { 1.0 - more } else { 1.0 };
                    from(word, left + 32.0, mid + 9.0, 12.0, 400, s.ink(), quiet * a * word_a * under)?;
                    if beside_a > 0.0 {
                        from(word, left + 32.0 + m(temp, 14.0, 600) + 6.0, mid - 9.0, 12.0, 400, s.ink(), quiet * a * beside_a)?;
                        from(hint, left + 32.0, mid + 9.0, 12.0, 400, s.ink(), quiet * a * beside_a)?;
                    }
                    Ok(())
                }
                Look::Board => {
                    let (more, hint_a) = steps(ease(1, room >= sizes[2]));
                    let (top, bottom) = sky(*code, *day);
                    s.shade(r, 0.0, top, bottom, false)?;
                    s.motion(*code, *day, r, 0.0, false)?;
                    let left = x - mix(sizes[0] * k, mix(sizes[1], sizes[2], more).min(room), worded) / 2.0;
                    s.sky(*code, *day, left + 18.0 * k, mid, 36.0 * k, false)?;
                    from(temp, left + 40.0 * k, mid, 20.0 * k, 600, WHITE, a)?;
                    let words = left + sizes[0] + 10.0;
                    from(word, words, mid - 9.0 * more, 14.0, 600, WHITE, a * word_a)?;
                    from(hint, words, mid + 9.0, 12.0, 400, WHITE, 0.92 * a * hint_a * fits(room, sizes[2]))
                }
                _ => {
                    s.fill(r, 0.0, BLUE, 1.0)?;
                    s.motion(*code, *day, r, 0.0, false)?;
                    if face == 0 {
                        let y = mid - 11.0 * worded;
                        let left = x - (32.0 + m(temp, 18.0, 600)) / 2.0;
                        s.sky(*code, *day, left + 14.0, y, 28.0, false)?;
                        from(temp, left + 32.0, y, 18.0, 600, WHITE, a)?;
                        middle(s, word, x, mid + 14.0, 12.0, 400, WHITE, 0.97 * a * word_a)
                    } else {
                        middle(s, hint, x, mid - 9.0, 12.0, 400, WHITE, 1.0)?;
                        middle(s, if hint == range { word } else { range }, x, mid + 10.0, 12.0, 400, WHITE, 0.97)
                    }
                }
            }?;
            if more <= 0.0 {
                return Ok(());
            }
            let (ink, faint) = if look == Look::Flyouts { (s.ink(), quiet) } else { (WHITE, 0.92) };
            let from_x = x + base / 2.0 + BEFORE_HOURS;
            s.fill(rect(from_x - BEFORE_HOURS / 2.0, mid - 20.0, from_x - BEFORE_HOURS / 2.0 + 1.0, mid + 20.0), 0.0, ink, 0.25 * more)?;
            for (i, h) in hours.iter().enumerate().take(5) {
                // (Only once it's whole inside.)
                let x = from_x + (i as f32 + 0.5) * HOUR;
                let shown = (come[i] * 2.0 - 1.0).max(0.0) * fits(r.right - x, HOUR / 2.0 - 4.0);
                if shown <= 0.0 {
                    continue;
                }
                middle(s, &h.name, x, mid - 19.0, 11.0, 400, ink, faint * shown)?;
                match look {
                    Look::Flyouts => s.sign(h.code, h.day, x, mid, 20.0 * come[i])?,
                    _ => s.sky(h.code, h.day, x, mid, 22.0 * come[i], false)?,
                }
                middle(s, &format!("{:.0}\u{B0}", h.high), x + 1.0, mid + 19.0, 13.0, 600, ink, a * shown)?;
            }
            Ok(())
        }
        (Look::Flyouts, Chip::Reading { symbol, value, full, .. }) => {
            // (On the same lines with a bar or without.)
            middle(s, short(*symbol), x, mid - 14.0, 12.0, 400, s.ink(), quiet)?;
            middle(s, value, x, mid + 3.0, 14.0, 600, s.ink(), 0.96)?;
            match full {
                Some(f) => s.bar(rect(l, mid + 16.0, rt, mid + 19.0), *f, busy(*f).unwrap_or(s.accent())),
                None => Ok(()),
            }
        }
        (Look::Board, Chip::Reading { symbol, value, points, .. }) => {
            s.card(r)?;
            s.minute(*symbol, points, rect(l, mid - 2.0, rt, r.bottom), reading_colour(*symbol))?;
            let (y, name) = (r.top + 15.0, m(short(*symbol), 12.0, 400));
            let left = x - (name + 6.0 + m(value, 14.0, 600)) / 2.0;
            from(short(*symbol), left, y, 12.0, 400, s.ink(), quiet)?;
            from(value, left + name + 6.0, y, 14.0, 600, s.ink(), 0.97)
        }
        (_, Chip::Reading { symbol, value, full, points }) => {
            s.tile(r, BLUE, BLUE_FULL, full.unwrap_or(0.0))?;
            if full.is_none() {
                s.minute(*symbol, points, rect(l, r.top + 16.0, rt, r.bottom), (0.12, 0.49, 0.81))?;
            }
            middle(s, short(*symbol), x, name_y, TILE_NAME, 400, WHITE, 1.0)?;
            middle(s, value, x, value_y, TILE_VALUE, 600, WHITE, 1.0)
        }
        (Look::Tiles, Chip::Quote { symbol, price, change, up, .. }) => {
            s.fill(r, 0.0, if *up { RISE } else { FALL }, 1.0)?;
            let both = priced(symbol, price);
            let come = ease(1, rt - l + 0.5 >= 16.0 + m(&both, TILE_NAME, 400));
            named_price(s, &m, (symbol, price), x, name_y, TILE_NAME, 400, WHITE, 1.0, come)?;
            middle(s, change, x, value_y, TILE_VALUE, 600, WHITE, 1.0)
        }
        (_, Chip::Quote { symbol, price, change, up, points, old }) => {
            let c = if *old { s.ink() } else { quote_ink(*up, s.dark()) };
            let mut x = x;
            let both = priced(symbol, price);
            // (The board keeps its chart's room beside it.)
            let beside = if look == Look::Board { 12.0 + 62.0 + 8.0 } else { 0.0 };
            let come = ease(1, rt - l + 0.5 >= m(&both, 14.0, 600) + beside);
            if look == Look::Board {
                s.card(r)?;
                let words = m(symbol, 14.0, 600).max(m(change, 12.0, 400));
                // The words stay at the left once there's room beside them (the middle before),
                // and the chart makes way for the price as it comes.
                x = x.min(l + 8.0 + words / 2.0);
                let priced_to = x + m(symbol, 14.0, 600) / 2.0 + m(&both, 14.0, 600) - m(symbol, 14.0, 600);
                let from_x = (x + words / 2.0).max(x + words / 2.0 + (priced_to - x - words / 2.0).max(0.0) * come) + 12.0;
                let chart = ((rt - from_x - 14.0) / 10.0).clamp(0.0, 1.0);
                if chart > 0.0 {
                    pen.faded(chart, |_| s.chart(points, None, rect(from_x, mid - 14.0, rt, mid + 14.0), r.bottom, c))?;
                }
                middle(s, symbol, x, mid - 9.0, 14.0, 600, s.ink(), 0.96)?;
                if come > 0.0 {
                    let at = x + m(symbol, 14.0, 600) / 2.0;
                    from(&both[symbol.len()..], at, mid - 9.0, 14.0, 600, s.ink(), 0.96 * come)?;
                }
            } else {
                named_price(s, &m, (symbol, price), x, mid - 9.0, 14.0, 600, s.ink(), 0.96, come)?;
            }
            middle(s, change, x, mid + 9.0, 12.0, 400, c, if *old { 0.6 } else { 1.0 })
        }
        (_, Chip::Battery { symbol, percent, charging, swing, time, name }) => {
            let (full, low, words) = (*percent as f32 / 100.0, *percent <= 20 && !charging, format!("{percent}%"));
            // Charging: a bolt before the percentage, the two of them in the middle.
            // Still on its way up: bubbles.
            let fizz = *charging && *percent < 100;
            // Made wider, a bigger sign with its name over a big percentage beside it. The sign
            // and the percentage are on show at every width and move from one place to the other.
            let room = rt - l + 0.5;
            let want = named(&m, name);
            let wide = ease(0, room >= want);
            // How it stands without its name: the sign over the percentage. Its ink, and for
            // charging, the bolt's.
            let (icon_y, icon_size, number_y, size, weight, ink, bolt, lift) = match look {
                Look::Flyouts => {
                    // (Deeper than the bars' on light glass: it's small text.)
                    let c = if low { low_ink(s.dark()) } else { s.ink() };
                    let lift = if *charging { 3.0 } else { 0.0 };
                    let bolt = if *charging { crate::widgets::fizz::colour(*percent as u32, up_down(true, s.dark())) } else { up_down(true, s.dark()) };
                    if *charging {
                        // No liquid to fizz in this style: a small tube of it under the number.
                        s.tube(rect(x - 14.0, mid + 17.0, x + 14.0, mid + 23.0), full, crate::widgets::fizz::colour(*percent as u32, up_down(true, s.dark())), fizz.then_some(*time).flatten(), usize::from(icon_seed(*symbol)))?;
                    }
                    (mid - 10.0 - lift, 18.0, mid + 13.0 - 1.5 * lift, 12.0, 400, c, bolt, lift)
                }
                Look::Board => {
                    board_battery(s, r, *percent, *charging, *swing, *time, usize::from(icon_seed(*symbol)))?;
                    if !first {
                        // Several share one glass, with a thin wall between them.
                        s.fill(rect(l - 0.5, r.top, l + 0.5, r.bottom), 0.0, s.ink(), if s.dark() { 0.30 } else { 0.22 })?;
                    }
                    (mid - 9.0, 19.0, mid + 15.0, 12.0, 400, s.ink(), s.ink(), 0.0)
                }
                _ => {
                    tile_battery(s, r, *percent, *charging, *swing, *time, usize::from(icon_seed(*symbol)))?;
                    (name_y, 19.0, value_y, if *charging && *percent == 100 { 14.0 } else { TILE_VALUE }, 600, WHITE, WHITE, 0.0)
                }
            };
            let text_w = m(name, 12.0, 400).min(120.0).max(m("100%", BIG_NUMBER, 600) + 14.0);
            let left = x - (BIG_ICON + 8.0 + text_w) / 2.0;
            let at = left + BIG_ICON + 8.0;
            let mid = mid - lift;
            // The sign.
            let (cx, cy) = (mix(x, left + BIG_ICON / 2.0, wide), mix(icon_y, mid, wide));
            let (hw, hh) = (mix(14.0, BIG_ICON / 2.0, wide), mix(13.0, 15.0, wide));
            s.icon(icon(*symbol), rect(cx - hw, cy - hh, cx + hw, cy + hh), mix(icon_size, 28.0, wide), ink, if look == Look::Flyouts { mix(0.95, 1.0, wide) } else { 1.0 })?;
            // The percentage, with its bolt.
            let size_now = mix(size, BIG_NUMBER, wide);
            let weight_now = if wide > 0.5 { 600 } else { weight };
            let aside = if *charging { mix(size, 14.0, wide) } else { 0.0 };
            let y = mix(number_y, mid + 10.0, wide);
            let words_at = mix(x - (aside + m(&words, size_now, weight_now)) / 2.0 + aside, at + aside, wide);
            if *charging {
                s.icon("\u{E945}", rect(words_at - aside - 1.0, y - 8.0, words_at - 1.0, y + 8.0), mix(size * 0.8, 13.0, wide), bolt, 1.0)?;
            }
            from(&words, words_at, y, size_now, weight_now, ink, 0.97)?;
            // Its name joins once there's room.
            let come = ((wide - 0.6) / 0.4).clamp(0.0, 1.0) * fits(room, want);
            if come > 0.0 {
                s.text(name, rect(at, mid - 19.0, at + text_w + 1.0, mid - 3.0), 12.0, 400, -1, ink, 0.9 * come)?;
            }
            Ok(())
        }
        (_, Chip::Limit { logo, name, label, value, full, gone, clay }) => {
            let (mut l, mut rt) = (l, rt);
            let whose = whose(&m, look, c, first);
            // The logo (or the name), as wide as `whose` says.
            let owner = |x: f32, y: f32, size: f32, weight: i32, ink: Rgb| match logo {
                _ if !first => Ok(()),
                Some(p) => s.picture(Some(p), x, y - LOGO / 2.0, LOGO, 0.0, ink),
                None => from(name, x, y, size, weight, ink, 0.96),
            };
            if look == Look::Tiles {
                let (c, more) = if *clay { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
                s.tile(r, c, more, full.unwrap_or(0.0))?;
                let left = x - (whose + m(label, TILE_NAME, 400)) / 2.0;
                owner(left, name_y, TILE_NAME, 400, WHITE)?;
                from(label, left + whose, name_y, TILE_NAME, 400, WHITE, 1.0)?;
                return middle(s, value, x, value_y, TILE_VALUE, 600, WHITE, 1.0);
            }
            if look == Look::Board {
                s.card(r)?;
                (l, rt) = (l + 8.0, rt - 8.0);
            }
            owner(l, mid, 14.0, 600, s.ink())?;
            l += whose;
            let x = (l + rt) / 2.0;
            let (f, hot) = (full.unwrap_or(0.0), limit_hot(*full, *gone));
            let named = if look == Look::Board { m(label, 12.0, 400) + 6.0 } else { 0.0 };
            let at = x - (named + m(value, 14.0, 600)) / 2.0;
            let y = if look == Look::Board { mid - 9.0 } else { mid + 3.0 };
            from(value, at + named, y, 14.0, 600, s.ink(), 0.96)?;
            if look == Look::Flyouts {
                middle(s, label, x, mid - 14.0, 12.0, 400, s.ink(), quiet)?;
                return s.bar(rect(l, mid + 16.0, rt, mid + 19.0), f, if hot { caution(s.dark()) } else { s.accent() });
            }
            from(label, at, y, 12.0, 400, s.ink(), quiet)?;
            // (As it opens the bar comes in with its words, once there's something to see of it.)
            let bar_a = if s.part == Part::Ground { ((rt - l - 30.0) / 40.0).clamp(0.0, 1.0) } else { 1.0 };
            limit_track(s, rect(l, mid + 6.0, rt, mid + 14.0), f, *gone, hot, *clay, bar_a)
        }
        (_, Chip::Load { pic, badge, name, value, detail, full, more }) => {
            let own = look != Look::Flyouts;
            let ink = if own { WHITE } else { s.ink() };
            if own {
                let c = pic.as_ref().map_or(TEAL, |p| tint(p));
                s.shade(r, 0.0, c, darker(c, 0.5), true)?;
            }
            let count = if *more > 0 { format!("+{more}") } else { String::new() };
            let foot = |a: f32, b: f32, y: f32, h: f32, c: Rgb| -> Result<()> {
                let Some(f) = full else { return Ok(()) };
                load_bar(s, rect(a, y, b, y + h), *f, ink, c)
            };
            if look == Look::Tiles {
                // (Its name first; how many more once there's room beside it.)
                let (counted, count_a) = steps(ease(1, *more > 0 && rt - l + 0.5 >= 14.0 + 2.0 * COUNT + m(name, 14.0, 600).min(120.0)));
                let side = 7.0 + COUNT * counted;
                s.text(name, rect(l + side, name_y - 10.0, rt - side, name_y + 10.0), 14.0, 600, 0, WHITE, 1.0)?;
                s.text(&count, rect(rt - 7.0 - COUNT, name_y - 10.0, rt - 7.0, name_y + 10.0), 12.0, 400, 1, WHITE, 0.9 * count_a)?;
                middle(s, value, x, value_y - 2.0, TILE_VALUE, 600, WHITE, 1.0)?;
                return foot(l, rt, r.bottom - 4.0, 4.0, WHITE);
            }
            let x = if own { l + 10.0 } else { l };
            s.picture(pic.as_ref(), x, mid - 16.0, 32.0, 5.0, ink)?;
            if let Some(b) = badge {
                s.picture(Some(b), x + 18.0, mid + 2.0, 17.0, 4.0, ink)?;
            }
            let (a, b) = (x + 42.0, if own { rt - 10.0 } else { rt });
            let named = ease(0, b - a + 0.5 >= WORDS);
            let name_a = ((named - 0.4) / 0.6).clamp(0.0, 1.0);
            // How many more there are, once the name has its room.
            let (counted, count_a) = steps(ease(1, *more > 0 && b - a + 0.5 >= (m(name, 14.0, 600) + 1.0 + COUNT).min(170.0)));
            let at = |y: f32, b: f32| rect(a, y - 10.0, b, y + 10.0);
            // Beside its picture only the number, in the middle over its bar; with room it moves
            // down to the left, under the name that joins it.
            let size = mix(14.0, 12.0, named);
            let weight = if named > 0.5 { 400 } else { 600 };
            let value_at = mix((a + b - m(value, size, weight)) / 2.0, a, named);
            from(value, value_at, mix(mid + if full.is_some() { -3.0 } else { 0.0 }, mid + 3.0, named), size, weight, ink, mix(0.97, 0.86, named))?;
            if name_a > 0.0 {
                s.text(name, at(mid - 13.0, b - COUNT * counted), 14.0, 600, -1, ink, 0.97 * name_a)?;
                s.text(&count, at(mid - 13.0, b), 12.0, 400, 1, ink, 0.8 * name_a * count_a)?;
                if !detail.is_empty() {
                    let after = rect(a + m(value, 12.0, 400), mid - 7.0, b, mid + 13.0);
                    s.text(&format!(", {detail}"), after, 12.0, 400, -1, ink, 0.86 * name_a)?;
                }
            }
            foot(a, b, mid + mix(9.0, 15.0, named), 3.0, if own { WHITE } else { s.accent() })
        }
    }
}

/// A picture `size` pixels big (`s` to a DIP) of the look: some widgets in a dock with a panel
/// over them, on whatever is there.
pub fn example(ctx: &ID2D1DeviceContext, dwrite: &IDWriteFactory, look: Look, size: (f32, f32), s: f32, dark: bool, accent: D2D1_COLOR_F, bar: bool) -> Result<()> {
    if soft(look) {
        return soft_example(ctx, dwrite, look, size, s, dark, accent, bar);
    }
    let (w, h) = (size.0 / s, size.1 / s);
    let wave = |from: f32, by: f32, step: f32| -> Vec<f32> { (0..60).map(|i| from + by * ((i as f32 * step).sin() + (i as f32 * step * 2.7).sin() * 0.6)).collect() };
    let past = [wave(0.32, 0.13, 0.5), wave(0.42, 0.02, 0.2), wave(0.24, 0.10, 0.4), wave(0.5, 0.2, 0.7)];
    let read = |symbol, title: &str, value: &str, detail: &str, i: usize, full| Reading { symbol, title: title.into(), value: value.into(), detail: detail.into(), points: past[i].clone(), full };
    let chip_of = |symbol, value: &str, i: usize, full| Chip::Reading { symbol, value: value.into(), full: Some(full), points: past[i].clone() };
    let sky = Chip::Weather { code: 2, day: true, temp: "14\u{B0}".into(), word: crate::lang::t("Partly cloudy").into(), range: crate::lang::t("High 15\u{B0}, low 6\u{B0}").into(), hint: Some(crate::lang::t("Rain from 6 PM").into()), brief: String::new(), ends: Default::default(), hours: vec![], old: false };
    let battery = |symbol, percent| Chip::Battery { symbol, percent, charging: false, swing: [0.0; 2], time: None, name: String::new() };
    // Each island with its widths.
    let sizes = match look { Look::Flyouts => [116.0, 42.0, 34.0], Look::Board => [188.0, 92.0, 42.0], _ => [104.0, 64.0, 64.0] };
    let islands: [Vec<Chip>; 3] = [
        vec![sky],
        vec![chip_of(Symbol::Processor, "29%", 0, 0.29), chip_of(Symbol::Memory, "42%", 1, 0.42)],
        vec![battery(Symbol::Mouse, 78), battery(Symbol::Headphones, 12)],
    ];
    let (pad, gap) = if look == Look::Flyouts { (14.0, 16.0) } else { (5.0, 4.0) };
    let gaps = |i: usize| if shares_glass(look, &islands[i]) { 0.0 } else { gap };
    let wide = |i: usize| sizes[i] * islands[i].len() as f32 + gaps(i) * (islands[i].len() - 1) as f32 + 2.0 * pad;
    let total: f32 = (0..3).map(wide).sum::<f32>() + 16.0;
    let k = ((w - 20.0) / total).min(h * 0.27 / 70.0);
    let glass = if dark { ((0.15, 0.15, 0.18), 0.86) } else { ((0.95, 0.95, 0.97), 0.86) };
    unsafe {
        let small = Pen { ctx, dwrite, s: s * k, dark, accent };
        let sheet = |pen, dock| Sheet { pen: Some(pen), w: 0.0, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock, part: Part::All };
        let on = sheet(&small, true);
        let mut x = (w / k - total) / 2.0;
        let y = (h - 8.0) / k - 70.0;
        for (i, chips) in islands.iter().enumerate() {
            let glass_r = rect(x, y, x + wide(i), y + 70.0);
            on.fill(glass_r, 16.0, glass.0, glass.1)?;
            let gap = gaps(i);
            small.rounded(rect(x + pad, y + 5.0, x + wide(i) - pad, y + 65.0), if block(look) { 11.0 } else { 0.0 }, || {
                let mut cx = x + pad;
                for (n, c) in chips.iter().enumerate() {
                    let r = rect(cx, y + 5.0, cx + sizes[i], y + 65.0);
                    small.rounded(r, if block(look) && chips.len() > 1 && gap > 0.0 { own_corner(look) } else { 0.0 }, || chip(&on, look, c, r, n == 0, 0, &mut |_, on| if on { 1.0 } else { 0.0 }))?;
                    cx += sizes[i] + gap;
                }
                Ok(())
            })?;
            x += wide(i) + 8.0;
        }
        // The panel over it.
        let mut readings = vec![read(Symbol::Processor, crate::lang::t("Processor"), "29%", "", 0, Some(0.29)), read(Symbol::Memory, crate::lang::t("Memory"), "42%", crate::lang::t("13.4 of 32 GB"), 1, Some(0.42))];
        readings.push(read(Symbol::Graphics, crate::lang::t("Graphics"), "18%", "", 2, Some(0.18)));
        readings.push(read(Symbol::Download, crate::lang::t("Network"), crate::lang::t("17 MB/s"), crate::lang::t("0.6 MB/s up"), 3, None));
        let panel = Panel { look, title: crate::lang::t("Resources").into(), open: Some(crate::lang::t("Open Task Manager").into()), note: None, picked: 0, solid: false, content: Content::Readings(readings) };
        let (ph, _) = panel.plan();
        let pk = ((h - 8.0 - 70.0 * k - 16.0) / ph).min((w - 20.0) / panel.width());
        let big = Pen { ctx, dwrite, s: s * pk, dark, accent };
        let (px, py) = ((w - panel.width() * pk) / 2.0, 8.0);
        let mut was = Matrix3x2::default();
        ctx.GetTransform(&mut was);
        ctx.SetTransform(&(Matrix3x2::translation(px * s, py * s) * was));
        let all = rect(0.0, 0.0, panel.width(), ph);
        let drawn = big.rounded(all, 8.0, || {
            sheet(&big, false).fill(all, 0.0, glass.0, 0.95)?;
            panel.draw(&big, 0.0, ph, 9.0)
        });
        ctx.SetTransform(&was);
        drawn
    }
}

/// `example` for liquid glass's two looks: its own widgets, and a panel of the kind they open.
fn soft_example(ctx: &ID2D1DeviceContext, dwrite: &IDWriteFactory, look: Look, size: (f32, f32), s: f32, dark: bool, accent: D2D1_COLOR_F, bar: bool) -> Result<()> {
    use crate::cards::Card;
    let (w, h) = (size.0 / s, size.1 / s);
    let wave = |from: f32, by: f32, step: f32| -> Vec<f32> { (0..60).map(|i| from + by * ((i as f32 * step).sin() + (i as f32 * step * 2.7).sin() * 0.6)).collect() };
    let chip_of = |symbol, value: &str, full| Chip::Reading { symbol, value: value.into(), full: Some(full), points: vec![] };
    let battery = |symbol, percent, charging| Chip::Battery { symbol, percent, charging, swing: [0.0; 2], time: None, name: String::new() };
    let sky = Chip::Weather { code: 2, day: true, temp: "14\u{B0}".into(), word: crate::lang::t("Partly cloudy").into(), range: crate::lang::t("High 15\u{B0}, low 6\u{B0}").into(), hint: None, brief: "H:15\u{B0} L:6\u{B0}".into(), ends: Default::default(), hours: vec![], old: false };
    // Each island's widgets, and how wide each is.
    let islands: [(Vec<Chip>, f32); 3] = [
        (vec![sky], 140.0),
        (vec![chip_of(Symbol::Processor, "29", 0.29), chip_of(Symbol::Memory, "42", 0.42)], 64.0),
        (vec![battery(Symbol::Mouse, 46, true), battery(Symbol::Headphones, 78, false)], 64.0),
    ];
    let (pad, between, high) = (6.0, 8.0, 64.0);
    let wide = |i: usize| islands[i].1 * islands[i].0.len() as f32 + 2.0 * pad;
    let total: f32 = (0..3).map(wide).sum::<f32>() + 2.0 * between;
    let k = ((w - 20.0) / total).min(h * 0.28 / high);
    // What a pill stands on: its colour, or (see-through) just enough to be seen by.
    let (ground, alpha) = base(look, !dark).unwrap_or(((0.10, 0.10, 0.14), 0.30));
    let edge = if look == Look::Soft { if dark { 0.20 } else { 0.7 } } else { 0.40 };
    unsafe {
        let small = Pen { ctx, dwrite, s: s * k, dark, accent };
        let sheet = |pen| Sheet { pen: Some(pen), w: 0.0, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock: true, part: Part::All };
        let on = sheet(&small);
        let pill = |pen: &Pen, on: &Sheet, r: D2D_RECT_F, round: f32, a: f32| -> Result<()> {
            on.fill(rect(r.left - 0.8, r.top - 0.8, r.right + 0.8, r.bottom + 0.8), round + 0.8, (1.0, 1.0, 1.0), edge * 0.5)?;
            pen.fill(r, round, &pen.brush(ground, a)?.cast()?);
            Ok(())
        };
        // The widgets: in the dock along the bottom, or in the bar along the top. The room they
        // leave for the panel is between `from` and `to`.
        let (from, to) = if bar {
            (example_bar(ctx, &small, look, w, h, s, dark)?, h - 8.0)
        } else {
            let mut x = (w / k - total) / 2.0;
            let y = (h - 8.0) / k - high;
            for (i, (chips, each)) in islands.iter().enumerate() {
                let glass = rect(x, y, x + wide(i), y + high);
                pill(&small, &on, glass, 20.0, alpha)?;
                small.rounded(glass, 20.0, || {
                    super::soft::under(&on, look, chips, glass, &[])?;
                    let mut cx = x + pad;
                    for c in chips {
                        let place = super::soft::Place { r: rect(cx, y, cx + each, y + high), pill: glass, alone: chips.len() == 1 };
                        super::soft::chip(&on, look, c, &place, &mut |_, on| if on { 1.0 } else { 0.0 })?;
                        cx += each;
                    }
                    Ok(())
                })?;
                x += wide(i) + between;
            }
            (8.0, h - 8.0 - high * k - 16.0)
        };
        // The panel over it.
        let cards = [
            Card::Graph { symbol: Symbol::Processor, title: crate::lang::t("Processor").into(), value: "29%".into(), room: "100%", detail: String::new(), points: wave(0.32, 0.13, 0.5), top: 1.0, shown: 1.0, color: super::soft::colour(Symbol::Processor) },
            Card::Graph { symbol: Symbol::Memory, title: crate::lang::t("Memory").into(), value: "42%".into(), room: "100%", detail: crate::lang::t("13.4 of 32 GB").into(), points: wave(0.42, 0.02, 0.2), top: 1.0, shown: 1.0, color: super::soft::colour(Symbol::Memory) },
        ];
        let (pw, ph) = (302.0, 36.0 + cards.iter().map(|c| c.height() + 6.0).sum::<f32>());
        let pk = ((to - from) / ph).min((w - 20.0) / pw);
        let big = Pen { ctx, dwrite, s: s * pk, dark, accent };
        let (px, py) = ((w - pw * pk) / 2.0, from);
        let mut was = Matrix3x2::default();
        ctx.GetTransform(&mut was);
        ctx.SetTransform(&(Matrix3x2::translation(px * s, py * s) * was));
        let all = rect(0.0, 0.0, pw, ph);
        let draw = || -> Result<()> {
            // (A panel is more solid than the dock, see-through or not.)
            let see = if look == Look::Soft { 0.96 } else if dark { 0.55 } else { 0.60 };
            pill(&big, &sheet(&big), all, 16.0, see)?;
            big.text(crate::lang::t("Resources"), rect(14.0, 8.0, pw - 14.0, 32.0), 14.0, 600, -1, big.ink(), 0.96)?;
            let mut y = 34.0;
            for c in &cards {
                c.draw(&big, rect(6.0, y, pw - 6.0, y + c.height()), 9.0)?;
                y += c.height() + 6.0;
            }
            Ok(())
        };
        let drawn = draw();
        ctx.SetTransform(&was);
        drawn
    }
}

/// The top of `soft_example` with the bar on: a piece of the bar, with widgets in their capsules,
/// coloured or see-through, as `topbar` draws them. Says how far down the panel can start.
fn example_bar(ctx: &ID2D1DeviceContext, pen: &Pen, look: Look, w: f32, h: f32, s: f32, dark: bool) -> Result<f32> {
    use crate::topbar::{capsule, CAPSULE_PAD, HEIGHT, PILL};
    use crate::widgets::WidgetId;
    // Each capsule: whose it is, and what it says.
    let capsules: [(WidgetId, &[(Symbol, &str)]); 3] = [
        (WidgetId::Weather, &[(Symbol::CloudSun, "14\u{B0}")]),
        (WidgetId::Resources, &[(Symbol::Processor, "29%"), (Symbol::Memory, "42%")]),
        (WidgetId::Battery, &[(Symbol::Mouse, "46%"), (Symbol::Headphones, "78%")]),
    ];
    let (each, between) = (52.0, 6.0);
    let wide = |n: usize| each * n as f32 + 2.0 * CAPSULE_PAD;
    let total: f32 = capsules.iter().map(|c| wide(c.1.len())).sum::<f32>() + between * (capsules.len() - 1) as f32;
    let k = (w / (total + 16.0)).min(h * 0.17 / HEIGHT);
    let pen = Pen { s: s * k, ..*pen };
    let across = w / k;
    let ground = if dark { (0.10, 0.10, 0.14) } else { (0.95, 0.95, 0.97) };
    pen.fill(rect(0.0, 0.0, across, HEIGHT), 0.0, &pen.brush(ground, 0.45)?.cast()?);
    let dark_words = !dark;
    let coloured = look == Look::Soft;
    let mut x = (across - total) / 2.0;
    let top = (HEIGHT - PILL) / 2.0;
    for (id, items) in capsules {
        let pill = rect(x, top, x + wide(items.len()), top + PILL);
        let (fill, rim) = capsule(id, coloured, dark_words);
        let brush = |c: D2D1_COLOR_F| pen.brush((c.r, c.g, c.b), c.a);
        pen.fill(rect(pill.left - 0.5, pill.top - 0.5, pill.right + 0.5, pill.bottom + 0.5), PILL / 2.0 + 0.5, &brush(rim)?.cast()?);
        pen.fill(pill, PILL / 2.0, &brush(fill)?.cast()?);
        // White on a colour of its own.
        let ink = if coloured || !dark_words { (1.0, 1.0, 1.0) } else { (0.05, 0.1, 0.14) };
        let mut cx = x + CAPSULE_PAD;
        for (symbol, value) in items {
            let sign = rect(cx, top, cx + 18.0, top + PILL);
            crate::symbols::draw(ctx, *symbol, pen.px(sign), 14.0 * pen.s, &pen.brush(ink, 0.96)?.cast()?)?;
            pen.text(value, rect(cx + 21.0, top, cx + each, top + PILL), 12.0, 600, -1, ink, 0.96)?;
            cx += each;
        }
        x += wide(items.len()) + between;
    }
    Ok(HEIGHT * k + 6.0)
}

/// A reading that's close to its most: amber, then red.
pub(super) fn busy(f: f32) -> Option<Rgb> {
    if f > 0.9 { Some((1.0, 0.35, 0.3)) } else if f > 0.75 { Some((1.0, 0.7, 0.2)) } else { None }
}

impl Pen<'_> {
    /// Draws at `a` of full strength.
    pub(in crate::cards) fn faded(&self, a: f32, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        if a >= 0.995 {
            return draw(self);
        }
        self.layer(None, a, || draw(self))
    }

    /// Draws `k` times as big around (x, y).
    pub(super) fn scaled(&self, k: f32, x: f32, y: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        unsafe {
            let mut was = Matrix3x2::default();
            self.ctx.GetTransform(&mut was);
            let (x, y) = (x * self.s, y * self.s);
            self.ctx.SetTransform(&(Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x - x * k, M32: y - y * k } * was));
            let drawn = draw();
            self.ctx.SetTransform(&was);
            drawn
        }
    }

    /// Draws cut to `r` with `round` corners.
    pub(crate) fn rounded(&self, r: D2D_RECT_F, round: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        if round <= 0.0 {
            return draw();
        }
        let shape = unsafe { self.ctx.GetFactory()?.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: self.px(r), radiusX: round * self.s, radiusY: round * self.s })? };
        self.layer(Some(shape.cast()?), 1.0, draw)
    }

    /// `rounded`, and cut to `r` even when it's square if `always`.
    fn cut(&self, r: D2D_RECT_F, round: f32, always: bool, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        if round > 0.0 || !always {
            return self.rounded(r, round, draw);
        }
        unsafe {
            self.ctx.PushAxisAlignedClip(&self.px(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let drawn = draw();
            self.ctx.PopAxisAlignedClip();
            drawn
        }
    }

    fn layer(&self, shape: Option<ID2D1Geometry>, a: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        use std::mem::ManuallyDrop;
        unsafe {
            let mut p = D2D1_LAYER_PARAMETERS1 {
                contentBounds: D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 },
                geometricMask: ManuallyDrop::new(shape),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: a,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&p, None);
            ManuallyDrop::drop(&mut p.geometricMask);
            let drawn = draw();
            self.ctx.PopLayer();
            drawn
        }
    }
}

// What the dock's widgets and the desktop's cards (`desk`) both draw, so the two can't drift.

/// Liquid in a battery's block on the board: green (charging: on its way from orange, fizzing), red
/// when low. `time`: when it moves, the seconds its swell goes by.
pub(super) fn board_battery(s: &Sheet, r: D2D_RECT_F, percent: u8, charging: bool, swing: [f32; 2], time: Option<f32>, seed: usize) -> Result<()> {
    board_ground(s, r)?;
    board_liquid(s, r, percent, charging, swing, time, seed)
}

/// The block that liquid stands in.
pub(super) fn board_ground(s: &Sheet, r: D2D_RECT_F) -> Result<()> {
    s.fill(r, 0.0, s.ink(), 0.09)
}

pub(super) fn board_liquid(s: &Sheet, r: D2D_RECT_F, percent: u8, charging: bool, swing: [f32; 2], time: Option<f32>, seed: usize) -> Result<()> {
    let (full, fizz, low) = (percent as f32 / 100.0, charging && percent < 100, percent <= 20 && !charging);
    let green = (0.16, 0.60, 0.27);
    let c = if charging { crate::widgets::fizz::colour(percent as u32, green) } else if low { LOW_FULL } else { green };
    let a = if s.dark() { 0.92 } else if charging { 0.75 } else { 0.55 };
    // (The board's levels are never quite still.)
    let swell = time.map(|t| if fizz { (t, 2.1, 4.2) } else { (t, 0.9, 1.5) });
    s.liquid(r, full, swing, swell, c, a)?;
    if let (true, Some(t)) = (fizz, time) {
        s.fizz(r, full, swing, (t, 2.1, 4.2), c, seed)?;
    }
    Ok(())
}

/// The same as a tile: blue (orange charging, red low), filled to its level.
pub(super) fn tile_battery(s: &Sheet, r: D2D_RECT_F, percent: u8, charging: bool, swing: [f32; 2], time: Option<f32>, seed: usize) -> Result<()> {
    tile_ground(s, r, percent, charging)?;
    tile_liquid(s, r, percent, charging, swing, time, seed)
}

/// A battery tile's colour, and its liquid's.
fn tile_colours(percent: u8, charging: bool) -> (Rgb, Rgb) {
    let orange = crate::widgets::fizz::colour(percent as u32, (0.16, 0.60, 0.27));
    if charging {
        (crate::widgets::fizz::mix(orange, (0.0, 0.0, 0.0), 0.45), crate::widgets::fizz::mix(orange, (0.0, 0.0, 0.0), 0.10))
    } else if percent <= 20 { (LOW, LOW_FULL) } else { (BLUE, BLUE_FULL) }
}

pub(super) fn tile_ground(s: &Sheet, r: D2D_RECT_F, percent: u8, charging: bool) -> Result<()> {
    s.fill(r, 0.0, tile_colours(percent, charging).0, 1.0)
}

pub(super) fn tile_liquid(s: &Sheet, r: D2D_RECT_F, percent: u8, charging: bool, swing: [f32; 2], time: Option<f32>, seed: usize) -> Result<()> {
    let (full, fizz, c) = (percent as f32 / 100.0, charging && percent < 100, tile_colours(percent, charging).1);
    let swell = time.filter(|_| fizz).map(|t| (t, 2.1, 4.2));
    s.liquid(r, full, swing, swell, c, 1.0)?;
    if let Some(swell) = swell {
        s.fizz(r, full, swing, swell, c, seed)?;
    }
    Ok(())
}

/// A low battery's words on the flyouts.
pub(super) fn low_ink(dark: bool) -> Rgb {
    if dark { (1.0, 0.48, 0.44) } else { (0.70, 0.15, 0.12) }
}

/// A price's change: brighter than in a panel, for the dock's thinner glass.
pub(super) fn quote_ink(up: bool, dark: bool) -> Rgb {
    match (up, dark) {
        (true, true) => (0.54, 0.89, 0.49),
        (false, true) => (1.0, 0.72, 0.75),
        _ => up_down(up, dark),
    }
}

/// An allowance is running out: three quarters used, or faster than its time is going by.
pub(super) fn limit_hot(full: Option<f32>, gone: Option<f32>) -> bool {
    full.is_some_and(|f| f > 0.75 || gone.is_some_and(|g| g > 0.02 && f > 0.1 && f / g > 1.0))
}

/// An allowance's thick bar, with a mark for how much of its time has gone.
pub(super) fn limit_track(s: &Sheet, track: D2D_RECT_F, f: f32, gone: Option<f32>, hot: bool, clay: bool, a: f32) -> Result<()> {
    let (l, rt) = (track.left, track.right);
    s.fill(track, 3.0, s.ink(), 0.18 * a)?;
    if f > 0.0 {
        s.fill(rect(l, track.top, mix(l, rt, f.min(1.0)).max(l + 6.0), track.bottom), 3.0, if hot { caution(s.dark()) } else if clay { (0.85, 0.47, 0.34) } else { LAGOON }, a)?;
    }
    match gone {
        Some(g) => {
            let x = mix(l, rt, g.clamp(0.0, 1.0));
            s.fill(rect(x - 1.0, track.top - 3.0, x + 1.0, track.bottom + 3.0), 1.0, s.ink(), a)
        }
        None => Ok(()),
    }
}

/// How far a download has come.
pub(super) fn load_bar(s: &Sheet, r: D2D_RECT_F, f: f32, ink: Rgb, c: Rgb) -> Result<()> {
    let h = r.bottom - r.top;
    s.fill(r, h / 2.0, ink, 0.24)?;
    if f > 0.0 { s.fill(rect(r.left, r.top, mix(r.left, r.right, f.min(1.0)).max(r.left + h), r.bottom), h / 2.0, c, 1.0) } else { Ok(()) }
}

/// What a widget on a side dock with nothing to show yet, or the song, stands on in its look's own colours. `song`: the
/// cover's colour.
pub fn backdrop(look: Look, id: WidgetId, song: Option<Rgb>) -> Option<(Rgb, Rgb)> {
    let c = match id {
        WidgetId::Music => song.unwrap_or(PLUM),
        WidgetId::ClaudeUsage => CLAY,
        WidgetId::CodexUsage | WidgetId::Steam => TEAL,
        _ => BLUE,
    };
    match look {
        Look::Flyouts => None,
        Look::Board => Some((c, darker(c, 0.5))),
        Look::Tiles => Some((c, c)),
        // (Only a song has a colour of its own there.)
        Look::Soft if id == WidgetId::Music => Some((c, darker(c, 0.5))),
        Look::Soft | Look::SoftGlass => None,
    }
}

/// `id` stands on a colour of its own, so its words are white whatever the glass.
pub fn on_colour(cfg: &crate::config::Config, id: WidgetId) -> bool {
    id == WidgetId::Music && cfg.dock_look().is_some_and(|l| !matches!(l, Look::Flyouts | Look::SoftGlass))
}

#[test]
fn only_blocks_light_up_by_themselves() {
    let mut cfg = crate::config::Config::default();
    cfg.appearance.background_color = "system".into();
    for (style, own) in [("board", true), ("tiles", true), ("flyouts", false)] {
        cfg.widgets.widget_style = style.into();
        assert_eq!(lights_blocks(&cfg, WidgetId::ClaudeUsage), own, "{style}");
        assert!(!lights_blocks(&cfg, WidgetId::Music));
    }
    cfg.widgets.widget_style = "board".into();
    cfg.appearance.background_color = "liquid".into();
    // Liquid glass's own: in colour the light goes over it, on the glass it's the glass's.
    assert!(lights_blocks(&cfg, WidgetId::Stocks));
    cfg.widgets.liquid_widgets = "glass".into();
    assert!(!lights_blocks(&cfg, WidgetId::Stocks));
}

#[test]
fn a_dock_has_the_same_looks_on_every_edge() {
    let mut cfg = crate::config::Config::default();
    cfg.appearance.background_color = "liquid".into();
    assert_eq!((cfg.widget_look(), cfg.dock_look()), (None, Some(Look::Soft)));
    cfg.widgets.liquid_widgets = "glass".into();
    assert_eq!(cfg.dock_look(), Some(Look::SoftGlass));
    for edge in [crate::config::Edge::Left, crate::config::Edge::Right] {
        cfg.layout.dock_edge = edge;
        assert_eq!(cfg.dock_look(), Some(Look::SoftGlass));
    }
    cfg.appearance.background_color = "system".into();
    assert_eq!((cfg.widget_look(), cfg.dock_look()), (Some(Look::Board), Some(Look::Board)));
}

#[test]
fn another_background_can_choose_liquid_glass_widgets() {
    let mut cfg = crate::config::Config::default();
    cfg.appearance.background_color = "system".into();
    cfg.widgets.widget_style = "soft".into();
    // Always in colour, whatever was chosen under liquid glass.
    cfg.widgets.liquid_widgets = "glass".into();
    assert_eq!((cfg.widget_look(), cfg.dock_look()), (None, Some(Look::Soft)));
    cfg.layout.dock_edge = crate::config::Edge::Left;
    assert_eq!(cfg.dock_look(), Some(Look::Soft));
    // Liquid glass keeps its own colour or glass choice.
    cfg.layout.dock_edge = crate::config::Edge::Bottom;
    cfg.appearance.background_color = "liquid".into();
    assert_eq!(cfg.dock_look(), Some(Look::SoftGlass));
}

#[test]
fn a_soft_widget_never_needs_more_room_to_say_less() {
    let m = |t: &str, size: f32, _: i32| t.chars().count() as f32 * size * 0.55;
    let share = |label: &str| Share { label: label.into(), value: "34%".into(), full: 0.34 };
    let limits = |parts| Chip::Limits { logo: None, name: "Claude", clay: true, parts };
    let quote = Chip::Quote { symbol: "AAPL".into(), price: "296.42".into(), change: "+0.51%".into(), up: true, points: vec![], old: false };
    let load = Chip::Load { pic: None, badge: None, name: "Something with a rather long name.iso".into(), value: "64%".into(), detail: "12 MB/s".into(), full: Some(0.64), more: 0 };
    for c in [limits(vec![]), limits(vec![share(crate::lang::t("5 hours"))]), limits(vec![share(crate::lang::t("5 hours")), share(crate::lang::t("This week"))]), quote, load] {
        for one in [true, false] {
            let s = size(&m, Look::Soft, &c, true, one);
            assert!(0.0 < s.least && s.least <= s.whole && s.whole <= s.most, "{c:?}: {} {} {}", s.least, s.whole, s.most);
        }
    }
}
