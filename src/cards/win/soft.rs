//! The widgets as they stand in the dock with liquid glass: open gauges, rings, levels that fill the
//! whole pill, a line for a stock's day and a piece of sky. In colour each pill has a surface of its
//! own; the other way they stand on the glass. (`chips` lays them out and moves them.)

use super::chips::{Chip, Share};
use super::*;

/// Across a gauge or a ring, and from a pill's edge to what's in it (a small one is as wide as high).
const RING: f32 = 54.0;
pub const PAD: f32 = 8.0;
/// How far past a pill's ends its sky or its level goes on (the glass can be pulled that much wider).
pub const PAST: f32 = 12.0;
/// Between a pill's edge and words.
const SIDE: f32 = 9.0;

pub(super) const TRACK: f32 = 0.17;
const GREEN: Rgb = (0.20, 0.72, 0.36);
pub(super) const RED: Rgb = (1.0, 0.27, 0.23);

pub fn is(look: Look) -> bool {
    matches!(look, Look::Soft | Look::SoftGlass)
}

/// A pill's own surface, light or dark.
pub fn surface(light: bool) -> (Rgb, f32) {
    if light { (WHITE, 0.95) } else { ((0.118, 0.114, 0.133), 0.95) }
}

/// What light glass has under a widget, so its words can be read over a dark wallpaper.
pub const FROST: (Rgb, f32) = (WHITE, 0.26);

pub fn gap(c: Option<&Chip>) -> f32 {
    if matches!(c, Some(Chip::Quote { .. })) { 22.0 } else { 12.0 }
}

/// How wide a widget is that nobody made wider or narrower.
pub fn natural(chips: &[Chip], whole: &[f32], pad: f32, gap: f32) -> f32 {
    let n = if matches!(chips.first(), Some(Chip::Quote { .. })) { 1 } else { whole.len().min(4) };
    2.0 * pad + whole[..n].iter().sum::<f32>() + gap * n.saturating_sub(1) as f32
}

pub(super) fn short(s: Symbol) -> &'static str {
    match s {
        Symbol::Processor => "CPU",
        Symbol::Memory => "MEM",
        Symbol::Graphics => "GPU",
        _ => crate::lang::t("Down"),
    }
}

pub(super) fn colour(s: Symbol) -> Rgb {
    match s {
        Symbol::Memory => (0.20, 0.78, 0.35),
        Symbol::Graphics => (0.75, 0.35, 0.95),
        Symbol::Download => (0.98, 0.55, 0.12),
        _ => (0.04, 0.52, 1.0),
    }
}

/// The weather's temperature with its words, and then with the hours to come (without `PAD`).
fn weather(m: &dyn Fn(&str, f32, i32) -> f32, c: &Chip) -> [f32; 2] {
    let Chip::Weather { temp, word, brief, hint, hours, .. } = c else { return [0.0; 2] };
    // (What's coming, when something is, in place of the day's high and low.)
    let below = hint.as_ref().unwrap_or(brief);
    let words = SIDE + m(temp, 36.0, 400) + 10.0 + m(word, 14.0, 600).max(m(below, 12.0, 500)) + SIDE;
    [words, if hours.is_empty() { words } else { words + 12.0 + HOUR * hours.len() as f32 }]
}
/// How wide a battery's words are: its percentage over its name.
fn battery_words(m: &dyn Fn(&str, f32, i32) -> f32, name: &str) -> f32 {
    m(name, 12.0, 400).min(120.0).max(m("100%", 22.0, 650)).ceil()
}

/// One of several batteries with those words beside its ring.
fn beside_ring(m: &dyn Fn(&str, f32, i32) -> f32, name: &str) -> f32 {
    RING + 11.0 + battery_words(m, name) + SIDE
}

/// The only battery, filling its pill, with its name under its percentage (and room for a mark).
fn own_name(m: &dyn Fn(&str, f32, i32) -> f32, name: &str) -> f32 {
    26.0 + 9.0 + battery_words(m, name) + 21.0 + 2.0 * SIDE
}

/// Each hour to come.
const HOUR: f32 = 43.0;

/// The words beside a usage ring: how much, over what of. (When it starts afresh is in its panel.)
fn told(m: &dyn Fn(&str, f32, i32) -> f32, p: &Share) -> f32 {
    m(&p.value, 22.0, 650).max(m(&p.label, 12.0, 400))
}

/// At its narrowest, with what it's for, and with all there is to say. `one`: there are no others.
pub(super) fn size(m: &dyn Fn(&str, f32, i32) -> f32, c: &Chip, one: bool) -> (f32, f32, f32) {
    match c {
        Chip::Weather { .. } => {
            let [words, all] = weather(m, c);
            (RING, words, all)
        }
        Chip::Reading { .. } => (RING, RING, RING),
        // (The only battery fills its pill once there's room. Made wider still, a battery says
        // whose it is.)
        Chip::Battery { name, .. } if one => (RING, 118.0, own_name(m, name).max(180.0)),
        Chip::Battery { name, .. } => (RING, RING, beside_ring(m, name)),
        Chip::Quote { symbol, price, change, .. } => {
            let small = m(symbol, 15.0, 650).max(m(change, 12.0, 650) + 14.0).max(RING);
            (small, (m(symbol, 15.0, 650).max(m(price, 17.0, 600)) + 18.0 + 64.0 + 2.0 * SIDE).max(small), 260.0)
        }
        Chip::Limits { parts, name, .. } => match parts.as_slice() {
            [] => {
                let w = RING + 11.0 + m(&none(name), 14.0, 650).max(m(crate::lang::t(SIGN_IN), 12.0, 400)) + SIDE;
                (RING, w, w)
            }
            [p, rest @ ..] => {
                let whole = RING + 11.0 + told(m, p) + SIDE;
                let all = whole + rest.iter().map(|p| 16.0 + told(m, p)).sum::<f32>();
                (RING, whole, all.max(whole))
            }
        },
        Chip::Load { name, value, detail, .. } => {
            let below = m(&below(value, detail), 12.0, 400);
            let [whole, most] = [150.0, 260.0].map(|to| 2.0 * SIDE + 34.0 + m(name, 14.0, 650).min(to).max(below).ceil() + 1.0);
            (RING, whole, most)
        }
        _ => (RING, RING, RING),
    }
}

/// The least a quote or a download needs beside another, and as the first of them: the chart
/// and the name give up room before an item is left out.
pub(super) fn join(m: &dyn Fn(&str, f32, i32) -> f32, c: &Chip) -> Option<(f32, f32)> {
    match c {
        Chip::Quote { symbol, price, change, .. } => Some((size(m, c, false).0, quote_need(m, symbol, price, change))),
        Chip::Load { name, value, detail, .. } => Some((RING, (2.0 * SIDE + 34.0 + m(name, 14.0, 650).min(150.0).max(m(&below(value, detail), 12.0, 400))).min(140.0))),
        _ => None,
    }
}

/// How wide a quote is with its price and chart: the badge stands beside the price, under the chart.
fn quote_need(m: &dyn Fn(&str, f32, i32) -> f32, symbol: &str, price: &str, change: &str) -> f32 {
    m(symbol, 15.0, 650).max(m(price, 17.0, 600)) + 6.0 + m(change, 12.0, 650) + 10.0 + 2.0 * SIDE
}

fn none(name: &str) -> String {
    crate::lang::tf("No {name} reading", &[&(name)])
}
const SIGN_IN: &str = crate::lang::nt!("Click to see why");

fn below(value: &str, detail: &str) -> String {
    if detail.is_empty() { value.into() } else { format!("{value}, {detail}") }
}

/// How far one way of saying it has gone and the next has come in, half way through each: the two
/// never lie over each other.
fn steps(v: f32) -> (f32, f32) {
    ((v * 2.0).min(1.0), (v * 2.0 - 1.0).max(0.0))
}

impl Pen<'_> {
    /// Part of a circle, from `from` on clockwise for `sweep` (both in turns, 0 at the top).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn arc(&self, x: f32, y: f32, radius: f32, width: f32, from: f32, sweep: f32, c: Rgb, a: f32) -> Result<()> {
        let sweep = sweep.clamp(0.0, 1.0);
        if sweep >= 0.999 {
            unsafe { self.ctx.DrawEllipse(&D2D1_ELLIPSE { point: self.at(x, y), radiusX: radius * self.s, radiusY: radius * self.s }, &self.brush(c, a)?, width * self.s, None) };
            return Ok(());
        }
        let at = |turn: f32| {
            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
            self.at(x + radius * sin, y - radius * cos)
        };
        unsafe {
            let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: at(from + sweep.max(0.004)),
                size: D2D_SIZE_F { width: radius * self.s, height: radius * self.s },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            self.ctx.DrawGeometry(&shape, &self.brush(c, a)?, width * self.s, &self.round_line()?);
        }
        Ok(())
    }

    /// `full` of `r` filled from the left, with a wave at its edge that swings with `swing`.
    fn level(&self, r: D2D_RECT_F, full: f32, swing: [f32; 2], time: Option<f32>, c: Rgb, a: f32) -> Result<()> {
        let x = mix(r.left, r.right, full.clamp(0.0, 1.0));
        // (An empty or a full one has no edge to wave.)
        let k = ((x - r.left) / 8.0).min((r.right - x) / 8.0).clamp(0.0, 1.0);
        let start = if full > 0.0 { r.left - PAST } else { r.left };
        let more = if full >= 1.0 { PAST } else { 0.0 };
        // Charging, its edge runs by itself, and it's deeper at the far end.
        let run = time.map_or(0.0, |t| t * 0.55);
        let high = if time.is_some() { 2.9 } else { 2.4 };
        let deep: Option<ID2D1Brush> = match time {
            Some(_) => Some(self.gradient((r.left, 0.0), (x.max(r.left + 1.0), 0.0), &[(0.0, crate::widgets::fizz::mix(c, (0.55, 0.05, 0.0), 0.18), a), (1.0, c, a)])?),
            None => None,
        };
        for (turn, by, a, front) in [(0.55 - run, -0.6, a * 0.42, false), (run, 1.0, a, true)] {
            unsafe {
                let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
                let sink = shape.Open()?;
                sink.BeginFigure(self.at(start, r.top), D2D1_FIGURE_BEGIN_FILLED);
                for i in 0..=24 {
                    let t = i as f32 / 24.0;
                    let wave = high * ((t * 1.15 + turn) * std::f32::consts::TAU).sin() + by * crate::widgets::slosh::rise(swing, t);
                    sink.AddLine(self.at((x + k * wave).clamp(r.left, r.right) + more, mix(r.top, r.bottom, t)));
                }
                sink.AddLine(self.at(start, r.bottom));
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                match &deep {
                    Some(deep) if front => self.ctx.FillGeometry(&shape, deep, None),
                    _ => self.ctx.FillGeometry(&shape, &self.brush(c, a)?, None),
                }
            }
        }
        Ok(())
    }

    /// Charging: bubbles streaming to the edge of the level `level` drew, and drops jumping past it.
    fn stream(&self, r: D2D_RECT_F, full: f32, t: f32, c: Rgb, seed: usize) -> Result<()> {
        use crate::widgets::fizz::{bubble, mix as blend, size};
        let x = mix(r.left, r.right, full.clamp(0.0, 1.0));
        let (w, h) = (x - r.left, r.bottom - r.top);
        if w < 10.0 {
            return Ok(());
        }
        for i in 0..(w / 9.0).clamp(5.0, 14.0) as usize {
            let (q, own) = bubble(t, seed, i);
            let rad = size(q, own[2]);
            let bx = r.left + w * (own[2] * 0.55 + q * (0.5 + 0.45 * own[0]));
            let by = r.top + h * (1.0 - q * (0.5 + 0.6 * own[1])) + (t * 5.8 + i as f32).sin() * 1.4;
            if bx > r.left + 8.0 && bx < x - rad - 1.0 && by > r.top + rad + 1.0 && by < r.bottom - rad - 1.0 {
                self.bubble(bx, by, rad, q, own[2])?;
            }
        }
        for i in 0..4 {
            let (q, own) = bubble(t * 2.3, seed + 5, i);
            let bx = x + 2.0 + (5.0 + 9.0 * own[0]) * q;
            let by = r.top + h * (0.12 + 0.76 * own[1]) - (q * std::f32::consts::PI).sin() * 3.0;
            if bx < r.right - 3.0 {
                self.dot(bx, by, 0.7 + 1.2 * own[2] * (1.0 - q), &self.brush(blend(c, (1.0, 1.0, 1.0), 0.3), 0.95 * (1.0 - q * q))?.cast()?);
            }
        }
        Ok(())
    }
}

/// Where one is drawn: its own place, the whole pill, and whether it has the pill to itself.
pub(super) struct Place {
    pub r: D2D_RECT_F,
    pub pill: D2D_RECT_F,
    pub alone: bool,
}

/// `ease`: how far (0 to 1) something that shows only when there's room for it has come in.
pub(super) fn chip(s: &Sheet, look: Look, c: &Chip, at: &Place, ease: &mut dyn FnMut(u32, bool) -> f32) -> Result<()> {
    let Some(pen) = s.pen else { return Ok(()) };
    let r = at.r;
    let (mid, x, room) = ((r.top + r.bottom) / 2.0, (r.left + r.right) / 2.0, r.right - r.left);
    // (On light glass small words are as dark as they get: a dark wallpaper shows through.)
    let on_glass = look == Look::SoftGlass;
    let (ink, dim) = if on_glass && !s.dark() { ((0.0, 0.0, 0.0), 0.94) } else { (s.ink(), if s.dark() { 0.74 } else { 0.66 }) };
    let m = |t: &str, size: f32, weight: i32| pen.width(t, size, weight).unwrap_or(0.0);
    let from = |t: &str, x: f32, y: f32, size: f32, weight: i32, c: Rgb, a: f32| {
        if a <= 0.0 { return Ok(()) }
        s.text(t, rect(x, y - 24.0, x + m(t, size, weight) + 1.0, y + 24.0), size, weight, -1, c, a)
    };
    let middle = |t: &str, x: f32, y: f32, size: f32, weight: i32, c: Rgb, a: f32| s.text(t, rect(x - 150.0, y - 24.0, x + 150.0, y + 24.0), size, weight, 0, c, a);
    // What no longer has room fades as the room goes, so it never lies over what's beside it.
    let fits = |need: f32| (1.0 + (room - need) / 14.0).clamp(0.0, 1.0);
    // How much of something `w` wide at `x` shows: none of it before it lies whole inside.
    let inside = |x: f32, w: f32| (1.0 + (r.right - x - w) / 5.0).clamp(0.0, 1.0);
    match c {
        Chip::Reading { symbol, value, full: Some(full), .. } => {
            let c = if *full > 0.9 { RED } else { colour(*symbol) };
            pen.arc(x, mid, 23.6, 5.0, 0.625, 0.75, ink, TRACK)?;
            pen.arc(x, mid, 23.6, 5.0, 0.625, 0.75 * full.clamp(0.006, 1.0), c, 1.0)?;
            middle(value.trim_end_matches('%'), x, mid - 1.0, 17.0, 650, ink, 0.97)?;
            middle(short(*symbol), x, mid + 20.0, 11.0, 650, ink, dim)
        }
        Chip::Reading { symbol, value, .. } => {
            // How fast, as wide as a gauge: its sign, the number and what it counts.
            let (number, unit) = value.split_once(' ').unwrap_or((value, short(*symbol)));
            pen.symbol(*symbol, rect(x - 9.0, mid - 26.0, x + 9.0, mid - 8.0), 16.0, colour(*symbol), 1.0)?;
            middle(number, x, mid + 2.0, 17.0, 650, ink, 0.97)?;
            middle(unit, x, mid + 20.0, 11.0, 650, ink, dim)
        }
        Chip::Battery { symbol, percent, charging, swing, time, name } => {
            use crate::widgets::fizz::{bubble, mix as blend};
            let low = *percent <= 20 && !charging;
            let (full, c) = (*percent as f32 / 100.0, if *charging { crate::widgets::fizz::colour(*percent as u32, GREEN) } else if low { RED } else { GREEN });
            // Still on its way up: bubbles.
            let fizz = time.filter(|_| *charging && *percent < 100);
            let seed = *symbol as usize;
            // By itself with room to spare its level fills the pill; otherwise it's a ring.
            let wide = ease(0, at.alone && room >= 92.0);
            let badge = |x: f32, y: f32, a: f32| -> Result<()> {
                if !low && !charging || a <= 0.0 {
                    return Ok(());
                }
                // (On its own level the sign is white with the colour in it, so it stands out.)
                let (dot, sign) = if wide > 0.5 && *charging { (WHITE, c) } else if low { (RED, WHITE) } else { (c, WHITE) };
                pen.dot(x, y, 7.5, &pen.brush(dot, a)?.cast()?);
                if low { middle("!", x, y - 0.5, 12.0, 700, WHITE, a) } else { pen.symbol(Symbol::Bolt, rect(x - 6.0, y - 6.0, x + 6.0, y + 6.0), 11.0, sign, a) }
            };
            // (The ring goes as the level comes, and the sign moves over from one to the other,
            // so something is always there.)
            let (gone, come) = (wide, wide);
            let words_now = format!("{percent}%");
            let text = battery_words(&m, name);
            // Made wide enough, its name joins: beside its ring, or under its percentage.
            let need = if at.alone { own_name(&m, name) } else { beside_ring(&m, name) };
            let named = ease(1, room + 0.5 >= need);
            let named_a = steps(named).1;
            if come > 0.0 {
                pen.faded(come, |pen| {
                    pen.level(at.pill, full, *swing, fizz, c, if look == Look::SoftGlass { 0.66 } else { 0.92 })?;
                    if let Some(t) = fizz {
                        pen.stream(at.pill, full, t, c, seed)?;
                    }
                    let words = format!("{percent}%");
                    let marked = if low || *charging { 21.0 } else { 0.0 };
                    let number = m(&words, 22.0, 650);
                    let across = mix(number + marked, text.max(number + marked), named);
                    let left = x - (26.0 + 9.0 + across) / 2.0;
                    let y = mid - 8.0 * named;
                    from(&words, left + 35.0, y, 22.0, 650, ink, 1.0)?;
                    if named_a > 0.0 {
                        s.text(name, rect(left + 35.0, mid + 4.0, left + 36.0 + text, mid + 22.0), 12.0, 400, -1, ink, 0.9 * named_a)?;
                    }
                    if marked > 0.0 { badge(left + 35.0 + number + 13.0, y, 1.0) } else { Ok(()) }
                })?;
            }
            // (Alone it keeps the middle; among several it steps aside for its words.)
            let beside = if at.alone { 0.0 } else { named };
            let middle_x = x;
            let x = mix(middle_x, middle_x - need / 2.0 + RING / 2.0, beside);
            if beside > 0.0 && gone < 1.0 {
                let l = x - RING / 2.0 + RING + 11.0;
                let a = named_a * (1.0 - gone);
                from(&words_now, l, mid - 8.0, 22.0, 650, ink, 0.97 * a)?;
                s.text(name, rect(l, mid + 4.0, l + text + 1.0, mid + 22.0), 12.0, 400, -1, ink, dim * a)?;
            }
            if gone < 1.0 {
                pen.faded(1.0 - gone, |pen| {
                    pen.arc(x, mid, 23.6, 5.0, 0.0, 1.0, ink, TRACK)?;
                    if *percent > 0 {
                        if let Some(t) = fizz {
                            // A glow that breathes.
                            pen.arc(x, mid, 23.6, 9.0, 0.0, full, c, 0.22 + 0.10 * (t * 3.2).sin())?;
                        }
                        pen.arc(x, mid, 23.6, 5.0, 0.0, full, c, 1.0)?;
                    }
                    if let Some(t) = fizz {
                        let on = |turn: f32, out: f32| {
                            let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
                            (x + (23.6 + out) * sin, mid - (23.6 + out) * cos)
                        };
                        // Bubbles running up the ring, and a little spray at its head.
                        for i in 0..6 {
                            let (q, own) = bubble(t * 0.6, seed, i);
                            let (bx, by) = on(full * q, (own[2] - 0.5) * 3.0);
                            pen.dot(bx, by, 0.7 + 1.1 * own[1], &pen.brush((1.0, 0.97, 0.89), 0.92)?.cast()?);
                        }
                        for i in 0..4 {
                            let (q, own) = bubble(t * 2.0, seed + 9, i);
                            let (bx, by) = on(full + (own[0] - 0.3) * 0.055 + q * 0.025, q * if own[2] > 0.5 { 8.0 } else { -7.0 });
                            pen.dot(bx, by, 0.6 + 1.2 * own[1] * (1.0 - q), &pen.brush(blend(c, WHITE, 0.3), 1.0 - q)?.cast()?);
                        }
                    }
                    badge(x + 15.0, mid + 15.0, 1.0)
                })?;
            }
            // Its sign, wherever it has got to.
            let words = format!("{percent}%");
            let number = m(&words, 22.0, 650) + if low || *charging { 21.0 } else { 0.0 };
            let left = middle_x - (26.0 + 9.0 + mix(number, text.max(number), named)) / 2.0 + 13.0;
            let (at, size) = (mix(x, left, wide), mix(24.0, 26.0, wide));
            pen.symbol(*symbol, rect(at - size / 2.0, mid - size / 2.0, at + size / 2.0, mid + size / 2.0), size, ink, mix(0.96, 1.0, wide))?;
            Ok(())
        }
        Chip::Quote { symbol, price, change, up, points, old } => {
            let (c, on) = crate::cards::badge(*up, s.dark());
            let a = if *old { 0.6 } else { 1.0 };
            let names = m(symbol, 15.0, 650).max(m(price, 17.0, 600));
            let need = quote_need(&m, symbol, price, change);
            // The name and the change are on show however wide it is: they move from the middle
            // to the sides. Only the price and the chart come and go.
            let wide = ease(0, room + 0.5 >= need);
            let (l, rt) = (r.left + SIDE, r.right - SIDE);
            let cw = m(change, 12.0, 650);
            let name_w = m(symbol, 15.0, 650);
            let name_x = mix(x - name_w / 2.0, l, wide);
            from(symbol, name_x, mix(mid - 11.0, mid - 10.5, wide), 15.0, 650, ink, 0.97 * a)?;
            // (The price arrives once the badge is out of its way.)
            let more = a * ((wide - 0.6) / 0.4).clamp(0.0, 1.0) * fits(need);
            if more > 0.0 {
                from(price, name_x, mid + 10.5, 17.0, 600, ink, 0.97 * more)?;
                let chart = rect(l + names + 16.0, mid - 20.0, rt, mid + 3.0);
                if chart.right - chart.left > 20.0 && more > 0.02 {
                    pen.faded(more, |_| s.chart(points, None, chart, chart.bottom + 3.0, c))?;
                }
            }
            // The change: a badge in the middle; beside the price it keeps it only on glass.
            let at_x = mix(x, rt - cw / 2.0 - if on_glass { 5.0 } else { 0.0 }, wide);
            let half = mix(cw / 2.0 + 7.0, cw / 2.0 + 5.0, wide);
            let (top, bottom) = (mix(mid + 1.0, mid + if on_glass { 4.5 } else { 3.5 }, wide), mix(mid + 21.0, mid + if on_glass { 22.0 } else { 21.5 }, wide));
            let badge = if on_glass { 1.0 } else { 1.0 - wide };
            s.fill(rect(at_x - half, top, at_x + half, bottom), mix(7.0, 6.0, wide), c, a * badge)?;
            let words = if on_glass { on } else { crate::widgets::fizz::mix(on, c, wide) };
            middle(change, at_x, (top + bottom) / 2.0, 12.0, 650, words, a)
        }
        Chip::Weather { code, day, temp, word, brief, hint, hours, old, .. } => {
            let brief = hint.as_ref().unwrap_or(brief);
            let a = if *old { 0.65 } else { 1.0 };
            let own = look == Look::Soft;
            let ink = if own { WHITE } else { ink };
            // (The panel's own signs; white ones don't show on light glass.)
            let sign = |code: u32, day: bool, x: f32, y: f32, k: f32| if own || s.dark() { pen.sky_picture(code, day, x, y, k, 0.0) } else { s.sign(code, day, x, y, k) };
            let [words, _] = weather(&m, c);
            let big = m(temp, 32.0, 400);
            // The sign over the temperature, then beside it, then the words too.
            let aside = ease(6, room + 0.5 >= 36.0 + 8.0 + big + 14.0);
            let wide = ease(0, room + 0.5 >= words);
            // As many hours as there's room for, each coming in by itself.
            let fit = ((room + 0.5 - words - 12.0) / HOUR).floor().max(0.0) as usize;
            let mut come = [0.0; 5];
            for (i, c) in come.iter_mut().enumerate().take(hours.len()) {
                *c = ease(1 + i as u32, fit > i);
            }
            let (more, count) = (come[0], come.iter().sum::<f32>());
            // The sign and the temperature are on show at every width: they move to where the
            // words leave them, never out and in again.
            let narrow = {
                let k = mix(1.0, ((room - 14.0) / (44.0 + big)).clamp(1.0, 1.15), aside);
                let between = mix(0.0, 8.0 + ((room - (44.0 + big) * k) / 3.0).clamp(0.0, 14.0), aside);
                let all = 36.0 * k + between + big * k;
                let sign = (mix(x, x - all / 2.0 + 18.0 * k, aside), mid - 11.0 * (1.0 - aside), mix(30.0, 36.0 * k, aside));
                (sign, (mix(x + 2.0, x + all / 2.0 - big * k / 2.0 + 2.0, aside), mid + mix(15.0, -1.0, aside), mix(18.0, 32.0 * k, aside)))
            };
            // Room to spare goes to bigger words first, then between the parts and around them.
            let k = mix((room / words).clamp(1.0, 1.1), 1.0, more);
            let spare = (room - words * k - 12.0 * more - HOUR * count).max(0.0) / (3.0 + count);
            let (apart, hour) = (spare.min(16.0), HOUR + spare.min(12.0));
            let all = words * k + apart * (1.0 + more) + 12.0 * more + hour * count;
            let left = x - all / 2.0 + SIDE * k;
            let t = m(temp, 36.0 * k, 400);
            let after = left + t + 10.0 * k + apart;
            let ((sx, sy, sk), (tx, ty, ts)) = narrow;
            // (Sign after temperature when wide: they pass each other apart, the sign above.)
            sign(*code, *day, mix(sx, after + 9.0 * k, wide), mix(sy, mid - 17.0 * k, wide), mix(sk, 22.0 * k, wide))?;
            middle(temp, mix(tx, left + t / 2.0, wide), mix(ty, mid - 1.0, wide), mix(ts, 36.0 * k, wide), 400, ink, a)?;
            let come_in = ((wide - 0.4) / 0.6).clamp(0.0, 1.0);
            if wide > 0.0 {
                let seen = come_in * fits(words);
                let l = after;
                from(word, l, mid + 1.0, 14.0 * k, 600, ink, a * seen)?;
                from(brief, l, mid + 17.5 * k, 12.0 * k, 500, ink, a * seen * 0.95)?;
                let shown = more * wide;
                if shown > 0.0 {
                    let l = x - all / 2.0 + words * k + apart * 1.5;
                    s.fill(rect(l, mid - 20.0, l + 1.0, mid + 20.0), 0.0, ink, 0.3 * shown)?;
                    let l = l + 8.0 + apart * 0.5;
                    hours.iter().enumerate().filter(|(i, _)| come.get(*i).is_some_and(|c| *c > 0.5)).try_for_each(|(i, h)| pen.faded((come[i] * 2.0 - 1.0) * (1.0 + (r.right - l - (i + 1) as f32 * hour + 6.0) / 14.0).clamp(0.0, 1.0), |_| {
                        let x = l + (i as f32 + 0.5) * hour;
                        middle(&h.name, x, mid - 21.0, 11.0, 600, ink, 0.92)?;
                        sign(h.code, h.day, x, mid, 24.0)?;
                        middle(&format!("{:.0}\u{B0}", h.high), x + 2.0, mid + 21.0, 13.0, 600, ink, a)
                    }))?;
                }
            }
            Ok(())
        }
        Chip::Limits { logo, name, clay, parts } => {
            let c = if *clay { (0.88, 0.48, 0.33) } else { (0.06, 0.66, 0.52) };
            let hot = |f: f32| if f > 0.9 { RED } else { c };
            let words_w = match parts.as_slice() {
                [] => m(&none(name), 14.0, 650).max(m(crate::lang::t(SIGN_IN), 12.0, 400)),
                [p, ..] => told(&m, p),
            };
            // The first of them, then the other beside it.
            let whole = RING + 11.0 + words_w + SIDE;
            let others = parts.iter().skip(1).map(|p| 16.0 + told(&m, p)).sum::<f32>();
            let wide = ease(0, room + 0.5 >= whole);
            // (How much stands beside the ring before there's room for what it's of.)
            let big = parts.first().map_or(0.0, |p| m(&p.value, 22.0, 650));
            let brief = parts.first().map_or(f32::MAX, |p| RING + 8.0 + m(&p.value, 17.0, 650) + 6.0);
            let aside = ease(3, room + 0.5 >= brief.min(whole));
            let both = ease(1, others > 0.0 && room + 0.5 >= whole + others);
            let size = mix(17.0, 22.0, ((room - brief) / (whole - brief).max(1.0)).clamp(0.0, 1.0).max(wide));
            let full = mix(RING + (whole - RING - words_w + big * size / 22.0) * aside, whole + others * both, wide);
            // Room to spare goes between them and around them.
            let apart = ((room - full) / (2.0 + aside + both)).clamp(0.0, 18.0) * aside;
            let left = (x - (full + apart * (1.0 + both)) / 2.0).max(r.left);
            let ring = left + RING / 2.0;
            match parts.as_slice() {
                [] => {
                    for i in 0..18 {
                        let (sin, cos) = (i as f32 / 18.0 * std::f32::consts::TAU).sin_cos();
                        pen.dot(ring + 23.4 * sin, mid - 23.4 * cos, 1.6, &pen.brush(ink, 0.4)?.cast()?);
                    }
                }
                [p] => {
                    pen.arc(ring, mid, 23.6, 5.0, 0.0, 1.0, ink, TRACK)?;
                    pen.arc(ring, mid, 23.6, 5.0, 0.0, p.full.max(0.006), hot(p.full), 1.0)?;
                }
                [a, b, ..] => {
                    for (p, r, k) in [(a, 24.2, 1.0), (b, 18.2, 0.62)] {
                        pen.arc(ring, mid, r, 4.4, 0.0, 1.0, ink, TRACK)?;
                        pen.arc(ring, mid, r, 4.4, 0.0, p.full.max(0.006), hot(p.full), k)?;
                    }
                }
            }
            let side = if parts.len() > 1 { 21.0 } else { 26.0 };
            match logo {
                Some(l) => s.picture(Some(l), ring - side / 2.0, mid - side / 2.0, side, side * 0.28, ink)?,
                None => middle(&name[..name.len().min(2)], ring, mid, 13.0, 650, ink, 0.95)?,
            }
            let shown = wide * fits(whole);
            let l = left + RING + mix(8.0, 11.0, wide) + apart;
            let Some(p) = parts.first() else {
                from(&none(name), l, mid - 9.0, 14.0, 650, ink, 0.97 * shown)?;
                return from(crate::lang::t(SIGN_IN), l, mid + 9.5, 12.0, 400, ink, dim * shown);
            };
            from(&p.value, l, mid - 8.0 * wide, size, 650, ink, 0.97 * steps(aside).1 * inside(l, m(&p.value, size, 650)))?;
            let label = m(&p.label, 12.0, 400);
            from(&p.label, l, mid + 13.0, 12.0, 400, ink, dim * shown * inside(l, label))?;
            let a = (both * 2.0 - 1.0).max(0.0) * shown * fits(whole + others);
            let mut l = l + told(&m, p) + 16.0 + apart;
            for p in &parts[1..] {
                let wide = told(&m, p);
                let a = a * inside(l, wide);
                from(&p.value, l, mid - 8.0, 22.0, 650, ink, 0.97 * a)?;
                from(&p.label, l, mid + 13.0, 12.0, 400, ink, dim * a)?;
                l += wide + 16.0;
            }
            Ok(())
        }
        Chip::Load { name, value, detail, full, .. } => {
            let blue = (0.16, 0.55, 1.0);
            // (Deep enough for white words.)
            let under = if s.dark() { (0.09, 0.45, 0.92) } else { blue };
            let words = below(value, detail);
            let need = 2.0 * SIDE + 34.0 + m(name, 14.0, 650).min(150.0).max(m(&words, 12.0, 400));
            let wide = ease(0, room + 0.5 >= need.min(140.0));
            // (The words cross over one after the other; the sign stays all along.)
            let (gone, come) = steps(wide);
            if come > 0.0 {
                pen.faded(come * fits(need.min(140.0)), |pen| {
                    if let Some(f) = full {
                        pen.level(at.pill, *f, [0.0; 2], None, under, if on_glass { if s.dark() { 0.78 } else { 0.6 } } else if s.dark() { 0.85 } else { 0.62 })?;
                    }
                    let l = r.left + SIDE;
                    s.text(name, rect(l + 34.0, mid - 20.0, r.right - SIDE, mid + 1.0), 14.0, 650, -1, ink, 0.98)?;
                    s.text(&words, rect(l + 34.0, mid, r.right - SIDE, mid + 19.0), 12.0, 400, -1, ink, 0.9)
                })?;
            }
            if gone < 1.0 {
                // How much stands beside the ring as soon as there's room.
                let much = full.map(|f| format!("{:.0}%", f * 100.0)).unwrap_or_default();
                let brief = RING + 8.0 + m(&much, 17.0, 650) + 6.0;
                let aside = ease(1, !much.is_empty() && room + 0.5 >= brief);
                let size = 17.0 + ((room - brief) / 20.0).clamp(0.0, 1.0) * 4.0;
                let apart = ((room - brief) / 3.0).clamp(0.0, 16.0);
                let x = (x - (8.0 + apart + m(&much, size, 650)) / 2.0 * aside).max(r.left + RING / 2.0);
                let beside = x + RING / 2.0 + 8.0 + apart;
                pen.faded(1.0 - gone, |pen| {
                    from(&much, beside, mid, size, 650, ink, 0.97 * steps(aside).1 * inside(beside, m(&much, size, 650)))?;
                    pen.arc(x, mid, 23.6, 5.0, 0.0, 1.0, ink, TRACK)?;
                    if let Some(f) = full.filter(|f| *f > 0.0) {
                        pen.arc(x, mid, 23.6, 5.0, 0.0, f, blue, 1.0)?;
                    }
                    Ok(())
                })?;
            }
            // Its sign, wherever it has got to.
            let ring = {
                let much = full.map(|f| format!("{:.0}%", f * 100.0)).unwrap_or_default();
                let brief = RING + 8.0 + m(&much, 17.0, 650) + 6.0;
                let aside = ease(1, !much.is_empty() && room + 0.5 >= brief);
                let size = 17.0 + ((room - brief) / 20.0).clamp(0.0, 1.0) * 4.0;
                let apart = ((room - brief) / 3.0).clamp(0.0, 16.0);
                (x - (8.0 + apart + m(&much, size, 650)) / 2.0 * aside).max(r.left + RING / 2.0)
            };
            let (at, half) = (mix(ring, r.left + SIDE + 12.0, wide), mix(12.0, 13.0, wide));
            pen.symbol(Symbol::Download, rect(at - half, mid - half, at + half, mid + half), mix(22.0, 24.0, wide), ink, 1.0)?;
            Ok(())
        }
        Chip::Limit { .. } => Ok(()),
    }
}

/// The sky a pill stands on, deep enough for white words down to its foot.
pub(super) fn sky_ground(code: u32, day: bool) -> (Rgb, Rgb) {
    let (top, bottom) = sky(code, day);
    (darker(top, 0.88), darker(bottom, if day { 0.70 } else { 1.0 }))
}

/// What's under them all: the sky, and a line between two stocks.
pub(super) fn under(s: &Sheet, look: Look, chips: &[Chip], pill: D2D_RECT_F, between: &[f32]) -> Result<()> {
    if let (Look::Soft, [Chip::Weather { code, day, .. }]) = (look, chips) {
        let (top, bottom) = sky_ground(*code, *day);
        s.shade(rect(pill.left - PAST, pill.top, pill.right + PAST, pill.bottom), 0.0, top, bottom, false)?;
        s.motion(*code, *day, pill, 0.0, false)?;
    }
    if let (Look::SoftGlass, [Chip::Weather { code, day, .. }]) = (look, chips) {
        s.motion(*code, *day, pill, 0.0, !s.dark())?;
    }
    if matches!(chips.first(), Some(Chip::Quote { .. })) {
        let mid = (pill.top + pill.bottom) / 2.0;
        for x in between {
            s.fill(rect(x - 0.5, mid - 18.0, x + 0.5, mid + 18.0), 0.0, s.ink(), 0.14)?;
        }
    }
    Ok(())
}
