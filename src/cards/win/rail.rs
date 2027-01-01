//! The widgets on a dock at the side: the same five looks as along the bottom (see `chips` and
//! `soft`), stacked downwards and filling their glass from edge to edge. All measures are for
//! glass `ACROSS` wide; the widgets grow and shrink with it.

use super::chips::{self, Chip, Shown, Turn, board_battery, icon_seed, limit_hot, limit_track, load_bar, low_ink, quote_ink, short, tile_battery};
use super::*;
use crate::config::Edge;
use crate::widgets::paint::{Paint, paint};
use crate::widgets::{Ctx, Drawn};
use windows::UI::Composition::CompositionDrawingSurface;

pub const ACROSS: f32 = 64.0;
const X: f32 = ACROSS / 2.0;
/// The room for words: clear of the glass's round corners.
const ROOM: f32 = 54.0;
/// Words too long for that get smaller, down to this; then they end in dots.
const SMALLEST: f32 = 10.0;
/// Between two tiles.
const GAP: f32 = 2.0;
/// How tall a battery, a reading and a stock is, and each hour of weather to come.
const CELL: f32 = 62.0;
const RING_CELL: f32 = 72.0;
const QUOTE: f32 = 66.0;
const HOUR: f32 = 41.0;
/// How many of its kind a widget shows at most.
const MOST: usize = 3;

/// How many steps of detail there are to show (see `Ctx::preferred_form`).
fn most(chips: &[Chip]) -> usize {
    match chips {
        [Chip::Weather { hours, .. }] => 1 + hours.len().min(MOST - 1),
        // (How fast it comes, too.)
        [Chip::Load { .. }] => 2,
        _ => chips.len().clamp(1, MOST),
    }
}

/// Room above the first part and under the last, where nothing fills the glass to its edge.
fn air(look: Look, chips: &[Chip]) -> f32 {
    let bare = look == Look::Flyouts || chips::soft(look);
    match chips.first() {
        Some(Chip::Battery { .. } | Chip::Reading { .. } | Chip::Quote { .. }) if bare => 4.0,
        Some(Chip::Load { .. }) if bare => 2.0,
        Some(Chip::Limit { .. }) if chips::soft(look) => 2.0,
        _ => 0.0,
    }
}

/// How tall one part is.
fn cell(look: Look, chip: &Chip) -> f32 {
    match chip {
        Chip::Battery { .. } if chips::soft(look) => RING_CELL,
        Chip::Quote { .. } => QUOTE,
        _ => CELL,
    }
}

/// How tall `chips` stand with `n` steps of detail.
fn height(look: Look, chips: &[Chip], n: usize) -> f32 {
    let more = n.saturating_sub(1) as f32;
    let tiles = look == Look::Tiles;
    let tall = match chips.first() {
        Some(Chip::Weather { .. }) if n < 2 => 74.0,
        Some(Chip::Weather { .. }) => 76.0 + HOUR * more + 6.0,
        Some(Chip::Limit { .. }) if chips::soft(look) => 89.0 + 33.0 * more,
        Some(Chip::Limit { .. }) if tiles => 78.0 + (54.0 + GAP) * more,
        Some(Chip::Limit { .. }) => 78.0 + 42.0 * more,
        Some(Chip::Load { .. }) => 78.0 + 16.0 * more,
        Some(c) => cell(look, c) * n as f32 + if tiles { GAP * more } else { 0.0 },
        None => CELL,
    };
    tall + 2.0 * air(look, chips)
}

/// Words and signs in the look's ink.
struct Rail<'a> {
    s: &'a Sheet<'a>,
    pen: &'a Pen<'a>,
    look: Look,
    ink: Rgb,
    /// How strong the quieter words are.
    dim: f32,
}

impl Rail<'_> {
    /// The size at which `t` fits in `room`.
    fn fitting(&self, t: &str, size: f32, weight: i32, room: f32) -> f32 {
        let mut size = size;
        // (The font's shapes change with its size: measured again once it's smaller.)
        for _ in 0..3 {
            let w = self.pen.width(t, size, weight).unwrap_or(0.0);
            if w <= room {
                break;
            }
            size = (size * room / w * 0.99).max(SMALLEST.min(size));
        }
        size
    }

    /// `t` in the middle at `y`, smaller if it's long.
    fn line(&self, t: &str, y: f32, size: f32, weight: i32, c: Rgb, a: f32) -> Result<()> {
        let size = self.fitting(t, size, weight, ROOM);
        self.s.text(t, rect(X - ROOM / 2.0 - 1.0, y - 20.0, X + ROOM / 2.0 + 1.0, y + 20.0), size, weight, 0, c, a)
    }

    /// Words side by side in the middle at `y`, `gap` apart, all smaller if they're long.
    fn row(&self, y: f32, gap: f32, words: &[(&str, f32, i32, f32)]) -> Result<()> {
        let widths = |k: f32| -> Vec<f32> { words.iter().map(|w| self.pen.width(w.0, w.1 * k, w.2).unwrap_or(0.0)).collect() };
        let all = |w: &[f32]| w.iter().sum::<f32>() + gap * w.len().saturating_sub(1) as f32;
        let mut k = 1.0;
        let mut each = widths(k);
        if all(&each) > ROOM {
            k = (ROOM / all(&each)).max(0.75);
            each = widths(k);
        }
        let mut x = X - all(&each) / 2.0;
        for ((t, size, weight, a), w) in words.iter().zip(each) {
            self.s.text(t, rect(x, y - 20.0, x + w + 1.0, y + 20.0), size * k, *weight, -1, self.ink, *a)?;
            x += w + gap;
        }
        Ok(())
    }

    /// A thin line between two parts.
    fn rule(&self, y: f32) -> Result<()> {
        self.s.fill(rect(18.0, y, 46.0, y + 1.0), 0.5, self.ink, 0.2)
    }

    /// The wall between two parts that share a card.
    fn wall(&self, y: f32, a: f32) -> Result<()> {
        self.s.fill(rect(0.0, y - 0.5, ACROSS, y + 0.5), 0.0, self.ink, a)
    }

    /// A tile from `top`, filled up to `full`.
    fn tile(&self, top: f32, h: f32, c: Rgb, more: Rgb, full: f32) -> Result<()> {
        self.s.fill(rect(0.0, top, ACROSS, top + h), 0.0, c, 1.0)?;
        let full = full.clamp(0.0, 1.0);
        if full > 0.0 { self.s.fill(rect(0.0, top + h * (1.0 - full), ACROSS, top + h), 0.0, more, 1.0) } else { Ok(()) }
    }

    fn sign(&self, code: u32, day: bool, x: f32, y: f32, k: f32) -> Result<()> {
        match self.look {
            Look::Soft => self.pen.sky_picture(code, day, x, y, k, 0.0),
            Look::SoftGlass if self.s.dark() => self.pen.sky_picture(code, day, x, y, k, 0.0),
            Look::Board | Look::Tiles => self.s.sky(code, day, x, y, k, false),
            _ => self.s.sign(code, day, x, y, k),
        }
    }

    fn weather(&self, c: &Chip, n: usize, h: f32) -> Result<()> {
        let Chip::Weather { code, day, temp, ends, hours, old, .. } = c else { return Ok(()) };
        let a = if *old { 0.6 } else { 1.0 };
        let tiles = self.look == Look::Tiles;
        // The hours' tiles are darker than now's.
        let now = if tiles && n > 1 { 73.0 } else { h };
        let hour_at = |i: usize| 76.0 + i as f32 * HOUR;
        if tiles {
            self.tile(0.0, now, BLUE, BLUE, 0.0)?;
            for i in 0..n - 1 {
                let top = hour_at(i) - 1.0;
                let foot = if i + 2 == n { h } else { top + HOUR - 1.0 };
                self.tile(top, foot - top, (0.03, 0.32, 0.58), BLUE, 0.0)?;
            }
        }
        if let Some(t) = crate::cards::motion::now() {
            crate::cards::motion::weather_beside(self.pen, *code, *day, rect(0.0, 0.0, ACROSS, now), t, self.ink != WHITE)?;
        }
        self.sign(*code, *day, X, 22.0, 30.0)?;
        let (size, weight) = match self.look { Look::Flyouts => (18.0, 600), Look::Soft | Look::SoftGlass => (26.0, 400), _ => (20.0, 600) };
        // (The degree sign hangs over: the number itself stands in the middle.)
        let size = self.fitting(temp, size, weight, ROOM);
        let hang = self.pen.width("\u{B0}", size, weight).unwrap_or(0.0) / 2.0;
        self.s.text(temp, rect(hang - 20.0, 26.0, ACROSS + 20.0 + hang, 66.0), size, weight, 0, self.ink, a)?;
        self.row(65.0, 5.0, &[(&ends[0], 11.5, 600, 0.95 * a), (&ends[1], 11.5, 400, if self.look == Look::SoftGlass { self.dim } else { 0.78 } * a)])?;
        for (i, hour) in hours.iter().take(n - 1).enumerate() {
            let y = hour_at(i);
            if !tiles {
                self.rule(y - 1.0)?;
            }
            self.line(&hour.name, y + 11.0, 11.0, 400, self.ink, if self.look == Look::SoftGlass { self.dim } else { 0.87 })?;
            let warm = format!("{:.0}\u{B0}", hour.high);
            let w = self.pen.width(&warm, 13.0, 600).unwrap_or(20.0);
            let left = X - (17.0 + 5.0 + w) / 2.0;
            self.sign(hour.code, hour.day, left + 8.5, y + 27.0, 17.0)?;
            self.s.text(&warm, rect(left + 22.0, y + 7.0, left + 23.0 + w, y + 47.0), 13.0, 600, -1, self.ink, a)?;
        }
        Ok(())
    }

    fn battery(&self, c: &Chip, y: f32, first: bool) -> Result<()> {
        let Chip::Battery { symbol, percent, charging, swing, time, .. } = c else { return Ok(()) };
        let (s, full, low) = (self.s, *percent as f32 / 100.0, *percent <= 20 && !charging);
        let words = format!("{percent}%");
        if chips::soft(self.look) {
            // (The ring is the one along the bottom, a little smaller.)
            self.pen.scaled(0.89, X, y + 30.0, || {
                let place = super::soft::Place { r: rect(X - 27.0, y, X + 27.0, y + 60.0), pill: rect(0.0, y, ACROSS, y + 60.0), alone: false };
                super::soft::chip(s, self.look, c, &place, &mut |_, on| if on { 1.0 } else { 0.0 })
            })?;
            return self.line(&words, y + 62.0, 12.5, 600, self.ink, 0.97);
        }
        let (seed, cut) = (usize::from(icon_seed(*symbol)), rect(0.0, y, ACROSS, y + CELL));
        let (icon_y, number_y, size): (f32, f32, f32) = match self.look {
            Look::Board => {
                board_battery(s, cut, *percent, *charging, *swing, *time, seed)?;
                if !first {
                    self.wall(y, if s.dark() { 0.30 } else { 0.22 })?;
                }
                (y + 22.0, y + 44.0, 14.0)
            }
            Look::Tiles => {
                tile_battery(s, cut, *percent, *charging, *swing, *time, seed)?;
                (y + 22.0, y + 44.0, 18.0)
            }
            _ => {
                if !first {
                    self.rule(y)?;
                }
                (y + 19.0, y + 40.0, 14.0)
            }
        };
        let green = up_down(true, s.dark());
        let ink = if self.look == Look::Flyouts && low { low_ink(s.dark()) } else { self.ink };
        s.icon(icon(*symbol), rect(X - 14.0, icon_y - 14.0, X + 14.0, icon_y + 14.0), 21.0, ink, 1.0)?;
        // Charging: a bolt before the percentage, the two of them in the middle.
        let size = if *percent == 100 && *charging { size.min(15.0) } else { size };
        let w = self.pen.width(&words, size, 600).unwrap_or(0.0);
        let bolt = if *charging { size * 0.85 } else { 0.0 };
        let left = X - (bolt + w) / 2.0;
        if *charging {
            let c = if self.look == Look::Flyouts { crate::widgets::fizz::colour(*percent as u32, green) } else { ink };
            s.icon("\u{E945}", rect(left - 1.0, number_y - 9.0, left + bolt - 1.0, number_y + 9.0), size * 0.8, c, 1.0)?;
        }
        s.text(&words, rect(left + bolt, number_y - 20.0, left + bolt + w + 1.0, number_y + 20.0), size, 600, -1, ink, 0.97)?;
        if self.look != Look::Flyouts {
            return Ok(());
        }
        if *charging {
            let fizz = time.filter(|_| *percent < 100);
            return s.tube(rect(X - 18.0, y + 50.0, X + 18.0, y + 56.0), full, crate::widgets::fizz::colour(*percent as u32, green), fizz, seed);
        }
        s.bar(rect(X - 18.0, y + 52.0, X + 18.0, y + 55.0), full, if low { low_ink(s.dark()) } else { green })
    }

    fn reading(&self, c: &Chip, y: f32, first: bool) -> Result<()> {
        let Chip::Reading { symbol, value, full, points } = c else { return Ok(()) };
        let s = self.s;
        // (How fast: nothing it could be full of.)
        let (number, unit) = value.split_once(' ').unwrap_or((value, short(*symbol)));
        match self.look {
            Look::Soft | Look::SoftGlass => {
                let Some(f) = full else {
                    self.pen.symbol(*symbol, rect(X - 9.0, y + 6.0, X + 9.0, y + 24.0), 16.0, super::soft::colour(*symbol), 1.0)?;
                    self.line(number, y + 34.0, 17.0, 600, self.ink, 0.97)?;
                    return self.line(unit, y + 51.0, 10.5, 600, self.ink, self.dim);
                };
                let c = if *f > 0.9 { super::soft::RED } else { super::soft::colour(*symbol) };
                self.pen.arc(X, y + 32.0, 21.5, 4.6, 0.625, 0.75, self.ink, super::soft::TRACK)?;
                self.pen.arc(X, y + 32.0, 21.5, 4.6, 0.625, 0.75 * f.clamp(0.006, 1.0), c, 1.0)?;
                self.line(value.trim_end_matches('%'), y + 31.0, 17.0, 600, self.ink, 0.97)?;
                self.line(super::soft::short(*symbol), y + 51.0, 10.5, 600, self.ink, self.dim)
            }
            Look::Board => {
                s.minute(*symbol, points, rect(0.0, y + 42.0, ACROSS, y + CELL), reading_colour(*symbol))?;
                if !first {
                    self.wall(y, 0.18)?;
                }
                self.line(short(*symbol), y + 14.0, 12.0, 400, self.ink, self.dim)?;
                self.line(value, y + 31.0, 15.0, 600, self.ink, 0.97)
            }
            Look::Tiles => {
                self.tile(y, CELL, BLUE, BLUE_FULL, full.unwrap_or(0.0))?;
                if full.is_none() {
                    s.minute(*symbol, points, rect(0.0, y + 18.0, ACROSS, y + CELL), (0.12, 0.49, 0.81))?;
                }
                self.line(short(*symbol), y + 21.0, 13.0, 400, self.ink, 1.0)?;
                self.line(value, y + 42.0, 18.0, 600, self.ink, 1.0)
            }
            Look::Flyouts => {
                if !first {
                    self.rule(y)?;
                }
                let down = if full.is_some() { 0.0 } else { 6.0 };
                self.line(short(*symbol), y + 17.0 + down, 12.0, 400, self.ink, self.dim)?;
                self.line(value, y + 36.0 + down, 15.0, 600, self.ink, 0.97)?;
                let Some(f) = full else { return Ok(()) };
                s.bar(rect(X - 18.0, y + 50.0, X + 18.0, y + 53.0), *f, chips::busy(*f).unwrap_or(s.accent()))
            }
        }
    }

    fn quote(&self, c: &Chip, y: f32, first: bool) -> Result<()> {
        let Chip::Quote { symbol, price, change, up, points, old } = c else { return Ok(()) };
        let (s, a) = (self.s, if *old { 0.6 } else { 1.0 });
        let c = if *old { s.ink() } else { quote_ink(*up, s.dark()) };
        match self.look {
            Look::Soft | Look::SoftGlass => {
                let (c, on) = crate::cards::badge(*up, s.dark());
                self.line(symbol, y + 14.0, 12.5, 700, self.ink, 0.97 * a)?;
                self.pen.faded(a, |_| s.chart(points, None, rect(12.0, y + 25.0, 52.0, y + 35.0), y + 39.0, c))?;
                s.fill(rect(7.0, y + 42.0, 57.0, y + 59.0), 6.0, c, a)?;
                let size = self.fitting(change, 11.5, 600, 46.0);
                s.text(change, rect(7.0, y + 30.5, 57.0, y + 70.5), size, 600, 0, on, a)
            }
            Look::Board => {
                s.chart(points, None, rect(0.0, y + 46.0, ACROSS, y + 59.0), y + QUOTE, c)?;
                if !first {
                    self.wall(y, 0.18)?;
                }
                self.line(symbol, y + 14.0, 13.0, 600, self.ink, 0.97 * a)?;
                self.line(change, y + 32.0, 12.0, 600, c, a)
            }
            _ => {
                let tiles = self.look == Look::Tiles;
                if tiles {
                    self.tile(y, QUOTE, if *up { RISE } else { FALL }, BLUE, 0.0)?;
                } else if !first {
                    self.rule(y)?;
                }
                let (name, rise) = if tiles { (13.0, 12.5) } else { (12.0, 12.0) };
                self.line(symbol, y + 15.0, name, 400, self.ink, if tiles { 1.0 } else { self.dim } * a)?;
                self.line(price, y + 33.0, 14.0, 600, self.ink, 0.97 * a)?;
                self.line(change, y + 51.0, rise, 600, if tiles { self.ink } else { c }, a)
            }
        }
    }

    /// A provider's limits, all in one piece.
    fn limits(&self, all: &[&Chip], h: f32) -> Result<()> {
        let Some(Chip::Limit { logo, name, clay, .. }) = all.first() else { return Ok(()) };
        let s = self.s;
        let parts: Vec<_> = all.iter().filter_map(|c| match c { Chip::Limit { label, value, full, gone, .. } => Some((label, value, *full, *gone)), _ => None }).collect();
        // Whose it is: the logo, or its name.
        let whose = |y: f32, side: f32, size: f32| match logo {
            Some(l) => s.picture(Some(l), X - side / 2.0, y - side / 2.0, side, side * 0.2, self.ink),
            None => self.line(name, y, size, 600, self.ink, 0.97),
        };
        if chips::soft(self.look) {
            let c = if *clay { (0.88, 0.48, 0.33) } else { (0.06, 0.66, 0.52) };
            let rings: &[(f32, f32)] = if parts.len() > 1 { &[(22.0, 1.0), (16.0, 0.62)] } else { &[(22.0, 1.0)] };
            for (p, (r, k)) in parts.iter().zip(rings) {
                self.pen.arc(X, 31.0, *r, 4.4, 0.0, 1.0, self.ink, super::soft::TRACK)?;
                if let Some(f) = p.2.filter(|f| *f > 0.0) {
                    self.pen.arc(X, 31.0, *r, 4.4, 0.0, f.max(0.006), if f > 0.9 { super::soft::RED } else { c }, *k)?;
                }
            }
            match logo {
                Some(_) => whose(31.0, if parts.len() > 1 { 18.0 } else { 22.0 }, 12.0)?,
                None => self.s.text(name.get(..2).unwrap_or(name), rect(0.0, 11.0, ACROSS, 51.0), 12.0, 600, 0, self.ink, 0.95)?,
            }
            for (i, (label, value, ..)) in parts.iter().enumerate() {
                let y = 64.0 + 33.0 * i as f32;
                self.line(value, y, 14.0, 600, self.ink, 0.97)?;
                self.line(label, y + 14.0, 11.0, 400, self.ink, self.dim)?;
            }
            return Ok(());
        }
        if self.look == Look::Tiles {
            let (c, more) = if *clay { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
            let mut y = 0.0;
            for (i, (label, value, full, _)) in parts.iter().enumerate() {
                let h = if i == 0 { 78.0 } else { 54.0 };
                self.tile(y, h, c, more, full.unwrap_or(0.0))?;
                self.line(label, y + h - 37.0, 12.5, 400, self.ink, 1.0)?;
                self.line(value, y + h - 18.0, 18.0, 600, self.ink, 1.0)?;
                y += h + GAP;
            }
            return whose(20.0, 21.0, 13.0);
        }
        if self.look == Look::Board {
            s.card(rect(0.0, 0.0, ACROSS, h))?;
        }
        whose(20.0, 21.0, 13.0)?;
        for (i, (label, value, full, gone)) in parts.iter().enumerate() {
            let y = 35.0 + 42.0 * i as f32;
            if i > 0 {
                self.rule(y - 2.0)?;
            }
            self.row(y + 11.0, 4.0, &[(label, 12.0, 400, self.dim), (value, 14.0, 600, 0.97)])?;
            let Some(f) = full else { continue };
            let hot = limit_hot(*full, *gone);
            if self.look == Look::Board {
                limit_track(s, rect(10.0, y + 24.0, 54.0, y + 31.0), *f, *gone, hot, *clay, 1.0)?;
            } else {
                s.bar(rect(X - 20.0, y + 25.0, X + 20.0, y + 28.0), *f, if hot { caution(s.dark()) } else { s.accent() })?;
            }
        }
        Ok(())
    }

    fn load(&self, c: &Chip, n: usize, h: f32) -> Result<()> {
        let Chip::Load { pic, badge, value, detail, full, .. } = c else { return Ok(()) };
        let s = self.s;
        let arrow = |y: f32, size: f32| match self.look {
            Look::Soft | Look::SoftGlass => self.pen.symbol(Symbol::Download, rect(X - size / 2.0, y - size / 2.0, X + size / 2.0, y + size / 2.0), size, self.ink, 1.0),
            _ => s.icon("\u{E896}", rect(X - 17.0, y - 17.0, X + 17.0, y + 17.0), size, self.ink, 0.95),
        };
        let mut foot = h - 11.0;
        match self.look {
            Look::Soft | Look::SoftGlass => {
                self.pen.arc(X, 32.0, 22.0, 4.6, 0.0, 1.0, self.ink, super::soft::TRACK)?;
                if let Some(f) = full.filter(|f| *f > 0.0) {
                    self.pen.arc(X, 32.0, 22.0, 4.6, 0.0, f.max(0.006), super::soft::colour(Symbol::Processor), 1.0)?;
                }
                match pic {
                    Some(_) => s.picture(pic.as_ref(), X - 12.0, 20.0, 24.0, 6.0, self.ink)?,
                    None => arrow(32.0, 21.0)?,
                }
                self.line(value, 66.0, 13.0, 600, self.ink, 0.97)?;
                foot += 4.0;
            }
            look => {
                if look == Look::Tiles {
                    let c = pic.as_ref().map_or(TEAL, |p| darker(tint(p), 0.72));
                    self.tile(0.0, h, c, pic.as_ref().map_or(TEAL_FULL, |p| tint(p)), full.unwrap_or(0.0))?;
                }
                let size = if pic.is_some() { 34.0 } else { 20.0 };
                if pic.is_none() && look != Look::Tiles {
                    s.fill(rect(X - 17.0, 9.0, X + 17.0, 43.0), 7.0, self.ink, 0.13)?;
                }
                match pic {
                    Some(_) => s.picture(pic.as_ref(), X - size / 2.0, 9.0, size, 7.0, self.ink)?,
                    None => arrow(26.0, if look == Look::Tiles { 26.0 } else { 20.0 })?,
                }
                if let Some(b) = badge {
                    s.picture(Some(b), X + 5.0, 30.0, 16.0, 4.0, self.ink)?;
                }
                if look == Look::Tiles {
                    self.line(value, 58.0, 18.0, 600, self.ink, 1.0)?;
                    foot += 1.0;
                } else {
                    self.line(value, 54.0, 14.0, 600, self.ink, 0.97)?;
                    if let Some(f) = full {
                        load_bar(s, rect(X - 20.0, 65.0, X + 20.0, 68.0), *f, self.ink, if look == Look::Flyouts { s.accent() } else { self.ink })?;
                    }
                }
            }
        }
        if n > 1 { self.line(detail, foot, 11.0, 400, self.ink, self.dim) } else { Ok(()) }
    }
}

/// The colours the dock lays under all of it, from the top down. (They stay as its edge is pulled,
/// and as another comes in.)
fn ground(look: Look, chips: &[Chip]) -> Option<(Rgb, Rgb)> {
    match (look, chips.first()?) {
        (Look::Board, Chip::Weather { code, day, .. }) => Some(sky(*code, *day)),
        (Look::Soft, Chip::Weather { code, day, .. }) => Some(super::soft::sky_ground(*code, *day)),
        (Look::Board, Chip::Load { pic, .. }) => {
            let c = pic.as_ref().map_or(TEAL, |p| tint(p));
            Some((c, darker(c, 0.5)))
        }
        _ => None,
    }
}

/// What a widget is drawn with. `own`: it stands on colours of its own, under white words.
fn drawing<'a>(s: &'a Sheet<'a>, pen: &'a Pen<'a>, look: Look, own: bool) -> Rail<'a> {
    let (ink, dim) = if own || look == Look::Tiles {
        (WHITE, 0.9)
    } else if look == Look::SoftGlass && !pen.dark {
        // (On light glass small words are as dark as they get: a dark wallpaper shows through.)
        ((0.0, 0.0, 0.0), 0.94)
    } else if chips::soft(look) {
        (s.ink(), if pen.dark { 0.74 } else { 0.66 })
    } else {
        (s.ink(), if pen.dark { 0.9 } else { 0.76 })
    };
    Rail { s, pen, look, ink, dim }
}

/// Draws a widget `tall` (pixels) with a pen that measures its glass `ACROSS`.
fn on_rail(ctx: &Ctx, surface: &CompositionDrawingSurface, tall: f32, f: impl FnOnce(&Sheet, &Pen) -> Result<()>) -> Result<()> {
    paint(ctx, surface, tall, |p: &Paint| {
        p.sized(ctx.h / ACROSS).pen(!ctx.light, crate::settings::accent_on(!ctx.light), |pen| {
            f(&Sheet { pen: Some(pen), w: ACROSS, top: 0.0, spots: vec![], seconds: 0.0, grown: 1.0, dock: true, part: Part::All }, pen)
        })
    })
}

/// Draws `chips` as a widget on a side dock: as many as it's made tall enough for, one under another.
pub fn draw(ctx: &Ctx, surface: &CompositionDrawingSurface, look: Look, chips: &[Chip], turn: Turn) -> Result<Shown> {
    turn.flow.reset();
    let k = ctx.h / ACROSS;
    let tall = |n: usize| (height(look, chips, n) * k).round();
    let most = most(chips);
    let n = (ctx.preferred_form.unwrap_or(1).max(1) as usize).min(most);
    let one = matches!(chips, [Chip::Weather { .. } | Chip::Load { .. }]);
    let first = *turn.first % chips.len().max(1);
    (*turn.first, *turn.drawn_first) = (first, first);
    let items: Vec<usize> = if one { vec![0] } else { (0..n.min(chips.len())).map(|i| (first + i) % chips.len()).collect() };
    let w = tall(n);
    let under = ground(look, chips);
    on_rail(ctx, surface, w, |s, pen| {
        let r = drawing(s, pen, look, under.is_some());
        let (h, air) = (w / k, air(look, chips));
        pen.moved(0.0, air, || {
            let h = h - 2.0 * air;
            match chips.first() {
                Some(c @ Chip::Weather { .. }) => return r.weather(c, n, h),
                Some(c @ Chip::Load { .. }) => return r.load(c, n, h),
                Some(Chip::Limit { .. }) => return r.limits(&items.iter().map(|&i| &chips[i]).collect::<Vec<_>>(), h),
                Some(Chip::Reading { .. } | Chip::Quote { .. }) if look == Look::Board => s.card(rect(0.0, 0.0, ACROSS, h))?,
                _ => {}
            }
            for (i, &item) in items.iter().enumerate() {
                let c = &chips[item];
                let y = i as f32 * (cell(look, c) + if look == Look::Tiles { GAP } else { 0.0 });
                match c {
                    Chip::Battery { .. } => r.battery(c, y, i == 0)?,
                    Chip::Reading { .. } => r.reading(c, y, i == 0)?,
                    Chip::Quote { .. } => r.quote(c, y, i == 0)?,
                    _ => {}
                }
            }
            Ok(())
        })
    })?;
    let all = one || items.len() == chips.len();
    Ok(Shown { drawn: Drawn { w, zones: vec![[0.0, w]], min: tall(1), max: tall(most), form: n as u8, page: first as u32, ground: under, ..Default::default() }, items, all })
}

/// A widget that has nothing to show yet: what it is, over a word on why.
pub fn notice(ctx: &Ctx, surface: &CompositionDrawingSurface, name: &str, word: &str) -> Result<Drawn> {
    let look = ctx.cfg.dock_look().unwrap_or_default();
    let tall = if matches!(look, Look::Board | Look::Tiles) { CELL } else { CELL + 8.0 };
    let w = (tall * ctx.h / ACROSS).round();
    on_rail(ctx, surface, w, |s, pen| {
        let r = drawing(s, pen, look, false);
        let all = rect(0.0, 0.0, ACROSS, tall);
        match look {
            Look::Board => s.card(all)?,
            Look::Tiles => s.fill(all, 0.0, chips::backdrop(look, ctx.id, None).map_or(BLUE, |c| c.0), 1.0)?,
            _ => {}
        }
        r.line(name, tall / 2.0 - 10.0, 12.0, 400, r.ink, r.dim)?;
        r.line(word, tall / 2.0 + 9.0, 14.0, 600, r.ink, 0.97)
    })?;
    Ok(Drawn { w, zones: vec![[0.0, w]], min: w, max: w, form: 1, ..Default::default() })
}

/// The light over all of a widget that stands on colours of its own.
pub fn light(ctx: &Ctx, surface: &CompositionDrawingSurface, w: f32, c: Rgb, a: f32) -> Result<()> {
    let k = ctx.h / ACROSS;
    on_rail(ctx, surface, w, |s, _| s.fill(rect(0.0, 0.0, ACROSS, w / k), ctx.radius / k, c, a))
}

// ------------------------------------------------------------------------------ the song

/// What the now-playing widget shows.
pub struct Song<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    /// More about it, each on a line of its own.
    pub lines: &'a [String],
    pub playing: bool,
    pub art: Option<&'a Pic>,
    pub show_art: bool,
    /// The playing app's logo, on the cover's corner.
    pub badge: Option<&'a Pic>,
    pub controls: bool,
    /// There can be a volume bar (its place is kept while the player's volume isn't known).
    pub has_volume: bool,
    pub volume: Option<f32>,
    /// Which buttons work: previous, play, next.
    pub enabled: [bool; 3],
    pub bar: bool,
    /// The colours it stands on.
    pub ground: Option<(Rgb, Rgb)>,
}

/// Where everything of the song goes, as it's seen on the screen: `[left, top, right, bottom]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SongPlace {
    pub tall: f32,
    pub cover: Option<[f32; 4]>,
    pub words: [f32; 4],
    pub bar: [f32; 4],
    /// The middle of each button and how far round it reaches: previous, play, next.
    pub buttons: Option<[[f32; 3]; 3]>,
    pub volume: Option<[f32; 4]>,
}

/// How much each line more about the song takes.
pub const LINE: f32 = 16.0;

/// The cover reaches the glass's edges in the looks where pictures do.
fn full_cover(look: Look) -> bool {
    matches!(look, Look::Soft | Look::Tiles)
}

/// In the widget's own measures (see `ACROSS`).
fn song_place(look: Look, song: &Song) -> SongPlace {
    let full = full_cover(look);
    let (cover, y) = match song.show_art {
        true if full => (Some([0.0, 0.0, ACROSS, ACROSS]), 66.0),
        true => (Some([8.0, 8.0, 56.0, 56.0]), 62.0),
        false => (None, 8.0),
    };
    let foot = y + 56.0 + LINE * song.lines.len() as f32;
    let play = foot + 20.0;
    SongPlace {
        tall: if !song.controls { foot + 6.0 } else if song.has_volume { play + 66.0 } else { play + 48.0 },
        cover,
        words: [X - ROOM / 2.0, y + 8.0, X + ROOM / 2.0, foot],
        bar: [8.0, y + 2.0, 56.0, y + 5.0],
        buttons: song.controls.then_some([[19.0, play + 29.0, 13.0], [X, play, 15.0], [45.0, play + 29.0, 13.0]]),
        volume: (song.controls && song.has_volume).then_some([23.0, play + 49.5, 51.0, play + 52.5]),
    }
}

impl SongPlace {
    /// The same in pixels.
    fn by(&self, k: f32) -> SongPlace {
        let r = |r: [f32; 4]| r.map(|v| v * k);
        SongPlace {
            tall: self.tall * k, cover: self.cover.map(r), words: r(self.words), bar: r(self.bar),
            buttons: self.buttons.map(|b| b.map(|b| b.map(|v| v * k))), volume: self.volume.map(r),
        }
    }
}

/// A piece of a side dock's widget, `h` across, where the dock has it before it's turned to its
/// edge: along the dock first, then in from the far side of the glass.
pub fn laid(edge: Edge, h: f32, [l, t, r, b]: [f32; 4]) -> [f32; 4] {
    if edge == Edge::Left { [t, h - r, b, h - l] } else { [t, l, b, r] }
}

/// How far (0 to 1) across `track` (as `laid`) the mouse at `v` is, from the left of the screen.
pub fn across(edge: Edge, track: [f32; 4], v: f32) -> f32 {
    let t = ((v - track[1]) / (track[3] - track[1]).max(1.0)).clamp(0.0, 1.0);
    if edge == Edge::Left { 1.0 - t } else { t }
}

/// Draws the song. The dock itself draws how far along it is, over the bar's track.
pub fn song(ctx: &Ctx, surface: &CompositionDrawingSurface, look: Look, song: &Song) -> Result<SongPlace> {
    let k = ctx.h / ACROSS;
    let place = song_place(look, song);
    let w = (place.tall * k).round();
    on_rail(ctx, surface, w, |s, pen| {
        let r = drawing(s, pen, look, song.ground.is_some());
        let fluent = !chips::soft(look);
        if let Some([l, t, right, b]) = place.cover {
            let side = right - l;
            let full = full_cover(look);
            let round = if full { 0.0 } else { (ctx.radius / k - l).clamp(4.0, side / 2.0) };
            let area = rect(l, t, right, b);
            let drawn = match song.art {
                // (In colour, it runs out into what's under it.)
                Some(pic) => pen.cover(pic, area, round, if look == Look::Soft { Some(36.0) } else { None })?,
                None => false,
            };
            if !drawn {
                s.fill(area, round, r.ink, 0.12)?;
                s.icon("\u{E8D6}", area, side * 0.42, r.ink, 0.8)?;
            }
            if !full {
                s.outline(area, round, WHITE, 0.14, 1.0 / k.max(0.1))?;
            }
            if let Some(b) = song.badge {
                let (x, y, size) = if full { (right - 24.0, 40.0, 17.0) } else { (right - 20.0, 36.0, 16.0) };
                for (grow, a) in [(2.6, 0.18), (1.2, 0.30)] {
                    s.fill(rect(x - grow, y - grow + 0.8, x + size + grow, y + size + grow + 0.8), size * 0.3 + grow, (0.0, 0.0, 0.0), a)?;
                }
                s.picture(Some(b), x, y, size, 0.0, r.ink)?;
            }
        }
        // The title on as many lines as it takes (two), its artist, and what else there's room for.
        // (A little smaller where that keeps its longest word whole.)
        let word = song.title.split_whitespace().max_by_key(|w| w.chars().count()).unwrap_or("");
        let small = r.fitting(word, 13.0, 600, ROOM);
        let size = if r.pen.width(word, small, 600).unwrap_or(0.0) <= ROOM + 0.5 { small } else { 13.0 };
        let title = s.two_lines(song.title, ROOM, size, 600);
        let lines: Vec<(&str, f32, i32, f32, f32)> = title.iter().map(|t| (t.as_str(), size, 600, 0.97, 15.0))
            .chain((!song.artist.is_empty()).then_some((song.artist, 11.0, 400, r.dim.min(0.85), 17.0)))
            .chain(song.lines.iter().map(|t| (t.as_str(), 11.0, 400, r.dim.min(0.85), LINE)))
            .collect();
        let [_, top, _, foot] = place.words;
        let mut y = (top + foot - lines.iter().map(|l| l.4).sum::<f32>()) / 2.0;
        for (t, size, weight, a, tall) in lines {
            s.text(t, rect(X - ROOM / 2.0 - 1.0, y + tall / 2.0 - 20.0, X + ROOM / 2.0 + 1.0, y + tall / 2.0 + 20.0), size, weight, 0, r.ink, a)?;
            y += tall;
        }
        let pill = |[l, t, right, b]: [f32; 4], a: f32| s.fill(rect(l, t, right, b), (b - t) / 2.0, r.ink, a);
        if song.bar {
            pill(place.bar, 0.24)?;
        }
        for (i, [x, y, round]) in place.buttons.iter().flatten().copied().enumerate() {
            if i == 1 {
                s.fill(rect(x - round, y - round, x + round, y + round), round, r.ink, 0.14)?;
            }
            let (a, size) = (if song.enabled[i] { 0.97 } else { 0.3 }, if i == 1 { 17.0 } else { 15.0 });
            let at = rect(x - round, y - round, x + round, y + round);
            if fluent {
                s.icon(["\u{F8AC}", if song.playing { "\u{F8AE}" } else { "\u{F5B0}" }, "\u{F8AD}"][i], at, size, r.ink, a)?;
            } else {
                pen.symbol([Symbol::Back, if song.playing { Symbol::Pause } else { Symbol::Play }, Symbol::Forward][i], at, size + 1.0, r.ink, a)?;
            }
        }
        if let (Some(track), Some(level)) = (place.volume, song.volume) {
            let (mid, level) = ((track[1] + track[3]) / 2.0, level.clamp(0.0, 1.0));
            let sign = rect(8.0, mid - 7.0, 22.0, mid + 7.0);
            if fluent {
                s.icon(if level > 0.0 { "\u{E767}" } else { "\u{E74F}" }, sign, 13.0, r.ink, 0.9)?;
            } else {
                pen.symbol(if level > 0.0 { Symbol::Loud } else { Symbol::Muted }, sign, 14.0, r.ink, 0.9)?;
            }
            pill(track, 0.25)?;
            let to = mix(track[0], track[2], level);
            pill([track[0], track[1], to.max(track[0] + 0.01), track[3]], 0.95)?;
            pen.dot(to, mid, 3.4, &pen.brush(r.ink, 1.0)?.cast()?);
        }
        Ok(())
    })?;
    Ok(SongPlace { tall: w, ..place.by(k) })
}

impl Pen<'_> {
    /// Draws everything `x` and `y` further.
    fn moved(&self, x: f32, y: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        unsafe {
            let mut was = Matrix3x2::default();
            self.ctx.GetTransform(&mut was);
            self.ctx.SetTransform(&(Matrix3x2::translation(x * self.s, y * self.s) * was));
            let drawn = draw();
            self.ctx.SetTransform(&was);
            drawn
        }
    }

    /// `pic` filling `r`, cropped from its middle. `fades`: from how far down it thins to nothing
    /// at its foot. False: it can't be drawn.
    fn cover(&self, pic: &Pic, r: D2D_RECT_F, round: f32, fades: Option<f32>) -> Result<bool> {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        let (pixels, iw, ih) = &**pic;
        if !crate::gfx::valid_bgra(pixels, *iw, *ih) {
            return Ok(false);
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let px = self.px(r);
        let (w, h) = (px.right - px.left, px.bottom - px.top);
        let (iw, ih) = (*iw as f32, *ih as f32);
        crate::gfx::righted(self.ctx, (px.left + px.right) / 2.0, || unsafe {
            let Ok(bmp) = self.ctx.CreateBitmap(D2D_SIZE_U { width: iw as u32, height: ih as u32 }, Some(pixels.as_ptr() as *const _), iw as u32 * 4, &props) else { return Ok(false) };
            let k = (w / iw).max(h / ih);
            let b = self.ctx.CreateBitmapBrush(&bmp, None, None)?;
            b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            b.SetTransform(&(Matrix3x2::translation((w / k - iw) / 2.0, (h / k - ih) / 2.0) * Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: px.left, M32: px.top }));
            let round = round * self.s;
            let shape = self.ctx.GetFactory()?.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: px, radiusX: round, radiusY: round })?;
            let thin = fades.map(|from| self.gradient((0.0, from), (0.0, r.bottom), &[(0.0, WHITE, 1.0), (1.0, WHITE, 0.0)])).transpose()?;
            self.ctx.FillGeometry(&shape, &b, thin.as_ref());
            Ok(true)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOKS: [Look; 5] = [Look::Flyouts, Look::Board, Look::Tiles, Look::Soft, Look::SoftGlass];

    fn battery() -> Chip {
        Chip::Battery { symbol: Symbol::Mouse, percent: 75, charging: false, swing: [0.0; 2], time: None, name: String::new() }
    }

    fn limit() -> Chip {
        Chip::Limit { logo: None, name: "Claude", label: "5h".into(), value: "34%".into(), full: Some(0.34), gone: None, clay: true }
    }

    fn weather(hours: usize) -> Chip {
        let hour = |_| Ahead { name: "6 PM".into(), code: 1, day: true, low: 3.0, high: 11.0, more: vec![] };
        Chip::Weather { code: 1, day: true, temp: String::new(), word: String::new(), range: String::new(), hint: None, brief: String::new(), ends: Default::default(), hours: (0..hours).map(hour).collect(), old: false }
    }

    fn song<'a>(lines: &'a [String]) -> Song<'a> {
        Song { title: "", artist: "", lines, playing: true, art: None, show_art: true, badge: None, controls: true, has_volume: true, volume: None, enabled: [true; 3], bar: true, ground: None }
    }

    #[test]
    fn more_detail_is_always_taller() {
        for look in LOOKS {
            for chips in [vec![battery(), battery(), battery()], vec![limit(), limit()], vec![weather(5)]] {
                let tall: Vec<f32> = (1..=most(&chips)).map(|n| height(look, &chips, n)).collect();
                assert!(tall.len() > 1 && tall.windows(2).all(|t| t[1] > t[0] + 20.0), "{look:?}: {tall:?}");
            }
        }
    }

    #[test]
    fn it_shows_no_more_than_there_is() {
        assert_eq!(most(&[battery()]), 1);
        assert_eq!(most(&[battery(), battery(), battery(), battery()]), 3);
        assert_eq!((most(&[weather(0)]), most(&[weather(1)]), most(&[weather(5)])), (1, 2, 3));
    }

    #[test]
    fn nothing_of_the_song_lies_over_anything_else() {
        let more = ["4:47".to_string(), "Spotify".to_string()];
        for look in LOOKS {
            for lines in [&more[..0], &more[..1], &more[..2]] {
                let p = song_place(look, &song(lines));
                let buttons = p.buttons.unwrap();
                let (cover, volume) = (p.cover.unwrap(), p.volume.unwrap());
                assert!(cover[3] <= p.bar[1] && p.bar[3] < p.words[1]);
                assert!(p.words[3] <= buttons[1][1] - buttons[1][2]);
                // Play over the other two, which stand beside each other.
                for k in [0, 2] {
                    assert!(buttons[1][1] + buttons[1][2] <= buttons[k][1] - buttons[k][2] + 0.01);
                    assert!(buttons[k][1] + buttons[k][2] < volume[1]);
                }
                assert!(buttons[0][0] + buttons[0][2] <= buttons[2][0] - buttons[2][2]);
                assert!(volume[3] + 8.0 < p.tall);
            }
            // As tall for every song, whether or not its volume or its length is known.
            let plain = song_place(look, &song(&[])).tall;
            assert_eq!(plain, song_place(look, &Song { volume: Some(0.5), bar: false, title: "A very long title", ..song(&[]) }).tall);
        }
    }

    #[test]
    fn a_bar_across_the_dock_runs_from_the_left_of_the_screen_on_both_sides() {
        let bar = [8.0, 100.0, 56.0, 103.0];
        for (edge, left, right) in [(Edge::Left, 64.0 - 8.0, 64.0 - 56.0), (Edge::Right, 8.0, 56.0)] {
            let track = laid(edge, 64.0, bar);
            assert_eq!((track[0], track[2]), (100.0, 103.0));
            assert!(track[1] < track[3]);
            assert_eq!((across(edge, track, left), across(edge, track, right)), (0.0, 1.0));
        }
    }
}
