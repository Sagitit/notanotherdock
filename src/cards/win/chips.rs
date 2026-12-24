//! The widgets as they stand in the dock, in the three looks (see `win`): each widget says what
//! it has to show (`Chip`s), and they're laid out, turned over and drawn here.

use super::*;
use crate::widgets::paint::{Face, Paint, measure, paint};
use crate::widgets::{Ctx, Drawn, flow::Flow, pages};
use windows::UI::Composition::CompositionDrawingSurface;

#[derive(Clone, Debug)]
pub enum Chip {
    /// `hint`: what's coming ("Rain from 6 PM").
    Weather { code: u32, day: bool, temp: String, word: String, range: String, hint: Option<String>, old: bool },
    Reading { symbol: Symbol, value: String, full: Option<f32>, points: Vec<f32> },
    Quote { symbol: String, change: String, up: bool, points: Vec<f32>, old: bool },
    /// `swing`: how its level's surface swings (see `slosh`).
    Battery { symbol: Symbol, percent: u8, charging: bool, swing: [f32; 2] },
    /// `name`: stands in for the logo when there's none. `clay`: the provider's own colour is Claude's.
    Limit { logo: Option<Pic>, name: &'static str, label: String, value: String, full: Option<f32>, gone: Option<f32>, clay: bool },
    Load { pic: Option<Pic>, badge: Option<Pic>, name: String, value: String, detail: String, full: Option<f32>, more: usize },
}

fn short(s: Symbol) -> &'static str {
    match s {
        Symbol::Processor => "CPU",
        Symbol::Memory => "RAM",
        Symbol::Graphics => "GPU",
        _ => "Net",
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
    /// They're all on show.
    pub all: bool,
}

/// It has a background of its own instead of standing on the dock's glass.
fn block(look: Look) -> bool {
    look != Look::Flyouts
}

/// Whether each block lights up under the mouse, in its own shape, instead of the glass behind.
pub fn lights_blocks(cfg: &crate::config::Config, id: WidgetId) -> bool {
    id != WidgetId::Music && !cfg.layout.dock_edge.side() && cfg.widget_look().is_some_and(block)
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
/// round. Blocks stand in a frame of the glass, following its corners; the rest fills it.
pub fn frame(ctx: &Ctx) -> (f32, f32) {
    let edge = if ctx.cfg.widget_look().is_some_and(block) { (5.0 * ctx.s).round() } else { 0.0 };
    (edge, (ctx.radius - edge).max(0.0).min(ctx.h / 2.0 - edge))
}

/// The light on the blocks at `lit` (see `Drawn::lights`).
pub fn light(ctx: &Ctx, surface: &CompositionDrawingSurface, w: f32, lit: &[[f32; 2]]) -> Result<()> {
    let look = ctx.cfg.widget_look().unwrap_or_default();
    let (edge, round) = frame(ctx);
    let (c, a) = if look == Look::Board && ctx.light { ((0.0, 0.0, 0.0), 0.07) } else { (WHITE, 0.12) };
    paint(ctx, surface, w, |p: &Paint| {
        p.pen(!ctx.light, crate::settings::theme().1, |pen| {
            let sheet = Sheet { pen: Some(pen), w: w / p.s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true };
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

/// How wide (DIPs) at its narrowest and with everything.
fn widths(ctx: &Ctx, look: Look, c: &Chip, first: bool) -> (f32, f32) {
    let m = |t: &str, face: Face, size: f32| (measure(ctx, t, face, size * ctx.s) / ctx.s).ceil() + 2.0;
    let (bold, text) = (Face::Bold, Face::Text);
    match c {
        Chip::Weather { temp, word, range, hint, .. } => {
            let hint = hint.as_ref().unwrap_or(range);
            match look {
                Look::Flyouts => (30.0 + m(temp, bold, 14.0), 34.0 + m(temp, bold, 14.0).max(m(word, text, 12.0))),
                Look::Board => {
                    let small = 48.0 + m(temp, bold, 20.0);
                    (small + 4.0, small + 20.0 + m(word, bold, 12.0).max(m(hint, text, 12.0)))
                }
                Look::Tiles => (76.0, (18.0 + m(word, text, 12.0).max(m(hint, text, 12.0)).max(m(range, text, 12.0))).max(96.0)),
            }
        }
        Chip::Reading { value, full, .. } => {
            let w = match look {
                Look::Flyouts => m(value, bold, 14.0).max(if full.is_some() { 42.0 } else { m("999 KB/s", bold, 14.0) }),
                Look::Board => 50.0 + if full.is_some() { 38.0 } else { m("999 KB/s", bold, 13.0) },
                Look::Tiles => if full.is_some() { 54.0 } else { 14.0 + m("999 KB/s", bold, 14.0) },
            };
            (w, w)
        }
        Chip::Quote { symbol, change, .. } => {
            let words = m(symbol, bold, 14.0).max(m(change, text, 12.0));
            let w = match look {
                Look::Flyouts => words,
                Look::Board => words + 12.0 + 62.0 + 8.0,
                Look::Tiles => (18.0 + m(symbol, text, 12.0).max(m(change, bold, 16.0))).max(76.0),
            };
            (w, w)
        }
        Chip::Battery { .. } => {
            let w = match look { Look::Flyouts => 34.0, Look::Board => 42.0, Look::Tiles => 52.0 };
            (w, w)
        }
        Chip::Limit { logo, name, label, .. } => {
            let whose = if !first { 0.0 } else if logo.is_some() { 28.0 } else { m(name, bold, 12.0) + 10.0 };
            let w = match look {
                Look::Flyouts => whose + 56.0,
                Look::Board => whose + 112.0,
                Look::Tiles => if first && logo.is_none() { (16.0 + m(&format!("{name} {label}"), text, 12.0)).max(56.0) } else { 56.0 },
            };
            (w, w)
        }
        Chip::Load { name, detail, value, more, .. } => {
            let words = (m(name, bold, 13.0) + if *more > 0 { 26.0 } else { 0.0 }).min(170.0).max(m(&format!("{value}, {detail}"), text, 12.0).min(150.0)).max(70.0);
            match look {
                Look::Flyouts => (42.0 + 40.0, 42.0 + words),
                Look::Board => (56.0 + 40.0, 56.0 + words),
                Look::Tiles => (84.0, 18.0 + words),
            }
        }
    }
}

/// Draws `chips` as a widget: as many as fit, side by side.
pub fn draw(ctx: &Ctx, surface: &CompositionDrawingSurface, look: Look, chips: &[Chip], turn: Turn) -> Result<Shown> {
    let s = ctx.s;
    let blocks = block(look);
    let edge = (5.0 * s).round();
    let one_glass = shares_glass(look, chips);
    let (pad, gap) = if blocks { (edge, if one_glass { 0.0 } else { (4.0 * s).round() }) } else { (14.0 * s, 16.0 * s) };
    let sizes: Vec<(f32, f32)> = chips.iter().enumerate().map(|(i, c)| widths(ctx, look, c, i == *turn.first || i == 0)).map(|(a, b)| ((a * s).ceil(), (b * s).ceil())).collect();
    let mut each: Vec<f32> = sizes.iter().map(|w| w.1).collect();
    let needs = each.clone();
    let whole = (2.0 * pad + each.iter().sum::<f32>() + gap * each.len().saturating_sub(1) as f32).ceil();
    // (Any of them can be the first, so scrolling never changes how wide it is.)
    let widest = chips.iter().map(|c| (widths(ctx, look, c, true).1 * s).ceil()).fold(0.0, f32::max);
    let min = (2.0 * pad + if chips.len() == 1 { sizes[0].0 } else { widest }).ceil();
    let max = whole.min(520.0 * s).max(min);
    let w = if chips.len() == 1 {
        // Sized to show everything: it stays so when its words get longer.
        let full = ctx.preferred_form == Some(2);
        let w = ctx.width.unwrap_or(whole).max(if full { whole } else { 0.0 }).clamp(min, max).round();
        each[0] = w - 2.0 * pad;
        w
    } else {
        let keep = pages::room_for(&each, ctx.preferred_form.unwrap_or(0) as usize, pad, gap);
        ctx.width.unwrap_or(whole).max(keep).clamp(min, max).round()
    };
    let all = pages::shown(&each, 0, w - 2.0 * pad, gap).len() == each.len();
    if all {
        *turn.first = 0;
    }
    let first = (*turn.first).min(chips.len().saturating_sub(1));
    let items = pages::shown(&each, first, w - 2.0 * pad, gap);
    let used = items.iter().map(|&k| each[k]).sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    // Scrolled on to others, they slide in whole; made wider or narrower, one that comes in or goes opens or closes between the others.
    if *turn.drawn_first != first {
        turn.flow.jump();
        *turn.drawn_first = first;
    }
    // Blocks share out the room there is; the rest stands in the middle.
    if blocks && !items.is_empty() {
        let more = ((w - 2.0 * pad - used) / items.len() as f32).max(0.0);
        items.iter().for_each(|&k| each[k] += more);
    }
    let used = items.iter().map(|&k| each[k]).sum::<f32>() + gap * items.len().saturating_sub(1) as f32;
    let mut x = (w - used) / 2.0;
    let (mut target, mut zones) = (vec![], vec![]);
    for (i, &k) in items.iter().enumerate() {
        target.push((k as u32, x / w, (x + each[k]) / w));
        zones.push([if i == 0 { 0.0 } else { x - gap / 2.0 }, if i + 1 == items.len() { w } else { x + each[k] + gap / 2.0 }]);
        x += each[k] + gap;
    }
    // Only stocks tell which one was clicked; the others light up as one.
    let apart = matches!(chips.first(), Some(Chip::Quote { .. }));
    let lights: Vec<Vec<[f32; 2]>> = if blocks {
        let each: Vec<[f32; 2]> = target.iter().map(|t| [t.1 * w, t.2 * w]).collect();
        if apart {
            each.into_iter().map(|b| vec![b]).collect()
        } else if one_glass {
            vec![vec![[pad, w - pad]]]
        } else {
            vec![each]
        }
    } else {
        vec![]
    };
    let parts = turn.flow.side_by_side(&target, std::time::Instant::now(), ctx.animate());
    let (_, accent) = crate::settings::theme();
    let face = face(look);
    paint(ctx, surface, w, |p: &Paint| {
        p.pen(!ctx.light, accent, |pen| {
            let sheet = Sheet { pen: Some(pen), w: w / s, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true };
            // (The dock cuts the widget to its glass's corners: see `frame`.)
            for &(k, l, r) in &parts {
                let k = k as usize;
                let (Some(c), Some(&need)) = (chips.get(k), needs.get(k)) else { continue };
                let (l, r) = (l * w, r * w);
                if r - l < 1.0 {
                    continue;
                }
                let px = |r: f32| rect(l / s, edge / s, r / s, (p.h - edge) / s);
                // One that's still opening or closing is drawn whole and shows as far as it's open.
                let seen = if blocks { px(r) } else { rect(l / s, 0.0, r / s, p.h / s) };
                let opening = chips.len() > 1 && r - l < need - 1.0;
                let whole = px(if opening { l + need } else { r });
                let round = if blocks && parts.len() > 1 && !one_glass { corner(ctx, look) } else { 0.0 };
                pen.cut(seen, round.min((r - l) / s / 2.0), opening, || chip(&sheet, look, c, whole, if one_glass { l <= edge + 1.0 } else { k == 0 || Some(&k) == items.first() }, face))?;
            }
            Ok(())
        })
    })?;
    let form = if chips.len() == 1 { if w + 0.5 >= whole { 2 } else { 1 } } else { items.len() as u8 };
    // A single live tile turns over by itself now and then.
    let page = if all { if matches!(chips, [Chip::Weather { .. }]) { face as u32 } else { 0 } } else { first as u32 };
    Ok(Shown { drawn: Drawn { w, zones: if apart { zones } else { vec![[0.0, w]] }, lights, min, max, form, page }, items, all })
}

/// Which side a live tile shows: they turn over every 8 seconds.
pub fn face(look: Look) -> usize {
    if look != Look::Tiles || crate::motion::reduced() {
        return 0;
    }
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| (t.as_secs() / 8 % 2) as usize)
}

fn chip(s: &Sheet, look: Look, c: &Chip, r: D2D_RECT_F, first: bool, face: usize) -> Result<()> {
    let (l, rt, mid) = (r.left, r.right, (r.top + r.bottom) / 2.0);
    let line = |x: f32, y: f32| rect(x, y - 10.0, rt.max(x + 1.0), y + 10.0);
    match (look, c) {
        (Look::Flyouts, Chip::Weather { code, day, temp, word, old, .. }) => {
            s.emoji(*code, *day, l + 12.0, mid, 22.0)?;
            let a = if *old { 0.55 } else { 0.96 };
            if rt - l < 34.0 + 40.0 {
                return s.text(temp, line(l + 30.0, mid), 14.0, 600, -1, s.ink(), a);
            }
            s.text(temp, line(l + 34.0, mid - 9.0), 14.0, 600, -1, s.ink(), a)?;
            s.quiet(word, line(l + 34.0, mid + 9.0), 12.0, -1)
        }
        (Look::Board, Chip::Weather { code, day, temp, word, range, hint, old }) => {
            let (top, bottom) = sky(*code, *day);
            s.shade(r, 0.0, top, bottom, false)?;
            s.sky(*code, *day, l + 24.0, mid, 36.0, false)?;
            let a = if *old { 0.6 } else { 1.0 };
            s.text(temp, line(l + 46.0, mid), 20.0, 600, -1, WHITE, a)?;
            let x = l + 56.0 + temp.chars().map(|c| if c.is_ascii_digit() { 11.0 } else { 7.5 }).sum::<f32>();
            if rt - x > 40.0 {
                s.text(word, line(x, mid - 9.0), 12.0, 600, -1, WHITE, a)?;
                s.text(hint.as_ref().unwrap_or(range), line(x, mid + 9.0), 12.0, 400, -1, WHITE, 0.92 * a)?;
            }
            Ok(())
        }
        (_, Chip::Weather { code, day, temp, word, range, hint, .. }) => {
            s.fill(r, 0.0, BLUE, 1.0)?;
            if face == 0 {
                s.sky(*code, *day, l + 22.0, mid - 11.0, 28.0, false)?;
                s.text(temp, line(l + 41.0, mid - 11.0), 18.0, 600, -1, WHITE, 1.0)?;
                s.text(word, line(l + 8.0, r.bottom - 14.0), 12.0, 400, -1, WHITE, 0.97)
            } else {
                s.text(hint.as_ref().unwrap_or(word), line(l + 8.0, mid - 9.0), 12.0, 600, -1, WHITE, 1.0)?;
                s.text(range, line(l + 8.0, mid + 10.0), 12.0, 400, -1, WHITE, 0.97)
            }
        }
        (Look::Flyouts, Chip::Reading { symbol, value, full, .. }) => {
            let up = if full.is_some() { 0.0 } else { 3.0 };
            s.quiet(short(*symbol), line(l, mid - 14.0 + up), 12.0, -1)?;
            s.body(value, line(l, mid + 3.0 + up), 14.0, 600, -1)?;
            match full {
                Some(f) => s.bar(rect(l, mid + 16.0, rt, mid + 19.0), *f, busy(*f).unwrap_or(s.accent())),
                None => Ok(()),
            }
        }
        (Look::Board, Chip::Reading { symbol, value, points, .. }) => {
            s.card(r)?;
            s.minute(*symbol, points, rect(l, mid - 2.0, rt, r.bottom), reading_colour(*symbol))?;
            let y = r.top + 15.0;
            s.quiet(short(*symbol), line(l + 8.0, y), 12.0, -1)?;
            s.text(value, rect(l + 30.0, y - 10.0, rt - 8.0, y + 10.0), 13.0, 600, 1, s.ink(), 0.97)
        }
        (_, Chip::Reading { symbol, value, full, points }) => {
            s.tile(r, BLUE, BLUE_FULL, full.unwrap_or(0.0))?;
            if full.is_none() {
                s.minute(*symbol, points, rect(l, r.top + 16.0, rt, r.bottom), (0.12, 0.49, 0.81))?;
            }
            s.text(short(*symbol), line(l + 7.0, r.top + 14.0), 12.0, 400, -1, WHITE, 1.0)?;
            s.text(value, line(l + 7.0, r.bottom - 15.0), 16.0, 600, -1, WHITE, 1.0)
        }
        (Look::Tiles, Chip::Quote { symbol, change, up, .. }) => {
            s.fill(r, 0.0, if *up { RISE } else { FALL }, 1.0)?;
            s.text(symbol, line(l + 8.0, r.top + 14.0), 12.0, 400, -1, WHITE, 1.0)?;
            s.text(change, line(l + 8.0, r.bottom - 15.0), 16.0, 600, -1, WHITE, 1.0)
        }
        (_, Chip::Quote { symbol, change, up, points, old }) => {
            // (Brighter than in a panel, for the dock's thinner glass.)
            let c = match (*old, *up, s.dark()) {
                (true, ..) => s.ink(),
                (_, true, true) => (0.54, 0.89, 0.49),
                (_, false, true) => (1.0, 0.72, 0.75),
                (_, up, dark) => up_down(up, dark),
            };
            let mut l = l;
            if look == Look::Board {
                s.card(r)?;
                l += 8.0;
            }
            s.body(symbol, line(l, mid - 9.0), 14.0, 600, -1)?;
            s.text(change, line(l, mid + 9.0), 12.0, 600, -1, c, if *old { 0.6 } else { 1.0 })?;
            if look == Look::Board { s.chart(points, None, rect(rt - 62.0, mid - 14.0, rt, mid + 14.0), r.bottom, c) } else { Ok(()) }
        }
        (_, Chip::Battery { symbol, percent, charging, swing }) => {
            let (full, low, words) = (*percent as f32 / 100.0, *percent <= 20 && !charging, format!("{percent}%"));
            let x = (l + rt) / 2.0;
            // Charging: a bolt before the percentage, the two of them in the middle.
            let bolt = |c: Rgb, y: f32| if *charging { s.icon("\u{E945}", rect(x - 20.0, y - 6.0, x - 8.0, y + 6.0), 10.0, c, 1.0) } else { Ok(()) };
            let aside = if *charging { 12.0 } else { 0.0 };
            match look {
                Look::Flyouts => {
                    let c = if low { caution(s.dark()) } else { s.ink() };
                    s.icon(icon(*symbol), rect(x - 14.0, mid - 22.0, x + 14.0, mid + 2.0), 18.0, c, 0.95)?;
                    bolt(up_down(true, s.dark()), mid + 13.0)?;
                    s.text(&words, rect(l - 4.0 + aside, mid + 4.0, rt + 4.0, mid + 22.0), 12.0, 400, 0, c, 0.96)
                }
                Look::Board => {
                    s.fill(r, 0.0, s.ink(), 0.09)?;
                    s.liquid(r, full, *swing, if low { (0.85, 0.42, 0.07) } else { (0.16, 0.60, 0.27) }, if s.dark() { 0.92 } else { 0.55 })?;
                    if !first {
                        // Several share one glass, with a thin wall between them.
                        s.fill(rect(l - 0.5, r.top, l + 0.5, r.bottom), 0.0, s.ink(), if s.dark() { 0.30 } else { 0.22 })?;
                    }
                    s.icon(icon(*symbol), rect(x - 14.0, mid - 22.0, x + 14.0, mid + 4.0), 19.0, s.ink(), 1.0)?;
                    bolt(s.ink(), mid + 15.0)?;
                    s.body(&words, rect(l - 4.0 + aside, mid + 6.0, rt + 4.0, mid + 24.0), 12.0, 600, 0)
                }
                Look::Tiles => {
                    s.fill(r, 0.0, if low { AMBER } else { BLUE }, 1.0)?;
                    s.liquid(r, full, *swing, if low { AMBER_FULL } else { BLUE_FULL }, 1.0)?;
                    s.icon(icon(*symbol), rect(l + 5.0, r.top + 5.0, l + 27.0, r.top + 27.0), 17.0, WHITE, 1.0)?;
                    if *charging {
                        s.icon("\u{E945}", rect(rt - 19.0, r.top + 6.0, rt - 3.0, r.top + 22.0), 11.0, WHITE, 1.0)?;
                    }
                    s.text(&words, line(l + 7.0, r.bottom - 15.0), 16.0, 600, -1, WHITE, 1.0)
                }
            }
        }
        (Look::Tiles, Chip::Limit { logo, name, label, value, full, clay, .. }) => {
            let (c, more) = if *clay { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
            s.tile(r, c, more, full.unwrap_or(0.0))?;
            let whose = if first && logo.is_none() { format!("{name} {label}") } else { label.clone() };
            s.text(&whose, line(l + 7.0, r.top + 14.0), 12.0, 400, -1, WHITE, 1.0)?;
            if let (Some(p), true) = (logo, first) {
                s.picture(Some(p), rt - 19.0, r.top + 6.0, 13.0, 0.0, WHITE)?;
            }
            s.text(value, line(l + 7.0, r.bottom - 15.0), 16.0, 600, -1, WHITE, 1.0)
        }
        (_, Chip::Limit { logo, name, label, value, full, gone, clay }) => {
            let (mut l, mut rt) = (l, rt);
            if look == Look::Board {
                s.card(r)?;
                (l, rt) = (l + 8.0, rt - 8.0);
            }
            if first {
                match logo {
                    Some(p) => {
                        s.picture(Some(p), l, mid - 10.0, 20.0, 0.0, s.ink())?;
                        l += 28.0;
                    }
                    None => {
                        s.body(name, line(l, mid), 12.0, 600, -1)?;
                        l += s.pen.map_or(Ok(0.0), |p| p.name_width(name))? + 10.0;
                    }
                }
            }
            let line = |x: f32, y: f32| rect(x, y - 10.0, rt.max(x + 1.0), y + 10.0);
            let (f, hot) = (full.unwrap_or(0.0), full.is_some_and(|f| f > 0.75 || gone.is_some_and(|g| g > 0.02 && f > 0.1 && f / g > 1.0)));
            if look == Look::Flyouts {
                s.quiet(label, line(l, mid - 14.0), 12.0, -1)?;
                s.body(value, line(l, mid + 3.0), 14.0, 600, -1)?;
                return s.bar(rect(l, mid + 16.0, rt, mid + 19.0), f, if hot { caution(s.dark()) } else { s.accent() });
            }
            s.body(value, line(l, mid - 9.0), 14.0, 600, -1)?;
            s.quiet(label, line(l, mid - 9.0), 12.0, 1)?;
            let track = rect(l, mid + 6.0, rt, mid + 14.0);
            s.fill(track, 3.0, s.ink(), 0.18)?;
            if f > 0.0 {
                s.fill(rect(l, track.top, mix(l, rt, f.min(1.0)).max(l + 6.0), track.bottom), 3.0, if hot { caution(s.dark()) } else if *clay { (0.85, 0.47, 0.34) } else { LAGOON }, 1.0)?;
            }
            match gone {
                Some(g) => {
                    let x = mix(l, rt, g.clamp(0.0, 1.0));
                    s.fill(rect(x - 1.0, track.top - 3.0, x + 1.0, track.bottom + 3.0), 1.0, s.ink(), 1.0)
                }
                None => Ok(()),
            }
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
                s.fill(rect(a, y, b, y + h), h / 2.0, ink, 0.24)?;
                if *f > 0.0 { s.fill(rect(a, y, mix(a, b, f.min(1.0)).max(a + h), y + h), h / 2.0, c, 1.0) } else { Ok(()) }
            };
            if look == Look::Tiles {
                s.text(name, rect(l + 8.0, r.top + 4.0, rt - if *more > 0 { 30.0 } else { 6.0 }, r.top + 24.0), 12.0, 600, -1, WHITE, 1.0)?;
                s.text(&count, rect(rt - 30.0, r.top + 4.0, rt - 7.0, r.top + 24.0), 12.0, 400, 1, WHITE, 0.9)?;
                s.text(value, line(l + 8.0, r.bottom - 18.0), 16.0, 600, -1, WHITE, 1.0)?;
                return foot(l, rt, r.bottom - 4.0, 4.0, WHITE);
            }
            let x = if own { l + 10.0 } else { l };
            s.picture(pic.as_ref(), x, mid - 16.0, 32.0, 5.0, ink)?;
            if let Some(b) = badge {
                s.picture(Some(b), x + 18.0, mid + 2.0, 17.0, 4.0, ink)?;
            }
            let (a, b) = (x + 42.0, if own { rt - 10.0 } else { rt });
            let at = |y: f32, b: f32| rect(a, y - 10.0, b, y + 10.0);
            s.text(name, at(mid - 13.0, b - if *more > 0 { 24.0 } else { 0.0 }), 13.0, 600, -1, ink, 0.97)?;
            s.text(&count, at(mid - 13.0, b), 12.0, 400, 1, ink, 0.8)?;
            let words = if detail.is_empty() || b - a < 70.0 { value.clone() } else { format!("{value}, {detail}") };
            s.text(&words, at(mid + 3.0, b), 12.0, 400, -1, ink, 0.86)?;
            foot(a, b, mid + 15.0, 3.0, if own { WHITE } else { s.accent() })
        }
    }
}

/// A picture `size` pixels big (`s` to a DIP) of the look: some widgets in a dock with a panel
/// over them, on whatever is there.
pub fn example(ctx: &ID2D1DeviceContext, dwrite: &IDWriteFactory, look: Look, size: (f32, f32), s: f32, dark: bool, accent: D2D1_COLOR_F) -> Result<()> {
    let (w, h) = (size.0 / s, size.1 / s);
    let wave = |from: f32, by: f32, step: f32| -> Vec<f32> { (0..60).map(|i| from + by * ((i as f32 * step).sin() + (i as f32 * step * 2.7).sin() * 0.6)).collect() };
    let past = [wave(0.32, 0.13, 0.5), wave(0.42, 0.02, 0.2), wave(0.24, 0.10, 0.4), wave(0.5, 0.2, 0.7)];
    let read = |symbol, title: &str, value: &str, detail: &str, i: usize, full| Reading { symbol, title: title.into(), value: value.into(), detail: detail.into(), points: past[i].clone(), full };
    let chip_of = |symbol, value: &str, i: usize, full| Chip::Reading { symbol, value: value.into(), full: Some(full), points: past[i].clone() };
    let sky = Chip::Weather { code: 2, day: true, temp: "14\u{B0}".into(), word: "Partly cloudy".into(), range: "High 15\u{B0}, low 6\u{B0}".into(), hint: Some("Rain from 6 PM".into()), old: false };
    let battery = |symbol, percent| Chip::Battery { symbol, percent, charging: false, swing: [0.0; 2] };
    // Each island with its widths.
    let sizes = match look { Look::Flyouts => [110.0, 42.0, 34.0], Look::Board => [170.0, 88.0, 42.0], Look::Tiles => [96.0, 54.0, 52.0] };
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
        let sheet = |pen, dock| Sheet { pen: Some(pen), w: 0.0, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock };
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
                    small.rounded(r, if block(look) && chips.len() > 1 && gap > 0.0 { own_corner(look) } else { 0.0 }, || chip(&on, look, c, r, n == 0, 0))?;
                    cx += sizes[i] + gap;
                }
                Ok(())
            })?;
            x += wide(i) + 8.0;
        }
        // The panel over it.
        let mut readings = vec![read(Symbol::Processor, "Processor", "29%", "", 0, Some(0.29)), read(Symbol::Memory, "Memory", "42%", "13.4 of 32 GB", 1, Some(0.42))];
        readings.push(read(Symbol::Graphics, "Graphics", "18%", "", 2, Some(0.18)));
        readings.push(read(Symbol::Download, "Network", "17 MB/s", "0.6 MB/s up", 3, None));
        let panel = Panel { look, title: "Resources".into(), open: Some("Open Task Manager".into()), note: None, picked: 0, solid: false, content: Content::Readings(readings) };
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

/// A reading that's close to its most: amber, then red.
fn busy(f: f32) -> Option<Rgb> {
    if f > 0.9 { Some((1.0, 0.35, 0.3)) } else if f > 0.75 { Some((1.0, 0.7, 0.2)) } else { None }
}

impl Pen<'_> {
    /// Draws at `a` of full strength.
    pub(super) fn faded(&self, a: f32, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        if a >= 0.995 {
            return draw(self);
        }
        self.layer(None, a, || draw(self))
    }

    /// How wide a name in `Chip::Limit` is drawn (the same letters `widths` measures).
    fn name_width(&self, name: &str) -> Result<f32> {
        let f = crate::widgets::paint::format(self.dwrite, Face::Bold, 12.0 * self.s)?;
        let wide: Vec<u16> = name.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { self.dwrite.CreateTextLayout(&wide, &f, 10_000.0, 1_000.0)?.GetMetrics(&mut m)? };
        Ok(m.widthIncludingTrailingWhitespace / self.s)
    }

    /// Draws cut to `r` with `round` corners.
    fn rounded(&self, r: D2D_RECT_F, round: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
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

/// What a widget on a side dock, or the song, stands on in its look's own colours. `song`: the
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
    }
}

/// `id` stands on a colour of its own, so its words are white whatever the glass.
pub fn on_colour(cfg: &crate::config::Config, id: WidgetId) -> bool {
    (cfg.layout.dock_edge.side() || id == WidgetId::Music) && cfg.widget_look().is_some_and(|l| l != Look::Flyouts)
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
    assert!(!lights_blocks(&cfg, WidgetId::Stocks));
}
