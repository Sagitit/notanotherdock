//! How the calendar panel looks while the dock is liquid glass: nothing behind it, only separate
//! pieces of glass floating over the screen. A heading, a card for each notification, the month on
//! a card of its own, and two small buttons at the bottom. (The other glass types keep the look
//! drawn in `calendar.rs`.)

use super::*;
use crate::gfx::{Shard, faded};
use crate::symbols::{self, Symbol};

/// Layout, in DIPs.
const CARD_W: f32 = 344.0;
pub(super) const W: f32 = CARD_W + 2.0 * SIDE;
/// Between cards of different apps, and of one app.
pub(super) const GAP: f32 = 10.0;
pub(super) const SAME_APP_GAP: f32 = 8.0;
pub(super) const EMPTY_H: f32 = 44.0;
const ROUND: f32 = 20.0;
/// The middle of the heading's line, and of the small round button at its end.
const HEAD_Y: f32 = 25.0;
const SMALL: f32 = 20.0;
/// On a notification's card: the app's icon, and the words beside it.
const ICON: f32 = 34.0;
const ICON_X: f32 = 13.0;
const TEXT_X: f32 = 57.0;
const PAD: (f32, f32) = (11.0, 12.0);
const TITLE_H: f32 = 17.0;
const LINE_H: f32 = 16.0;
const MOST_LINES: usize = 2;
/// The month's card and the buttons under it, placed from where the notifications end.
const MONTH_CARD_Y: f32 = 4.0;
const DATE_Y: f32 = MONTH_CARD_Y + 10.0;
const MONTH_Y: f32 = MONTH_CARD_Y + 40.0;
const DAYS_Y: f32 = MONTH_CARD_Y + 72.0;
pub(super) const GRID_Y: f32 = MONTH_CARD_Y + 94.0;
pub(super) const CELL_W: f32 = 44.0;
pub(super) const CELL_H: f32 = 36.0;
pub(super) const GRID_X: f32 = (W - 7.0 * CELL_W) / 2.0;
const MONTH_CARD_H: f32 = GRID_Y - MONTH_CARD_Y + 6.0 * CELL_H + 8.0;
const FOOT_Y: f32 = MONTH_CARD_Y + MONTH_CARD_H + 16.0;
const FOOT_H: f32 = 24.0;
const FOOT_W: f32 = 100.0;
pub(super) const MONTH_H: f32 = FOOT_Y + FOOT_H + 14.0;

/// How tall a notification's card is with `lines` lines under its title.
pub(super) fn card_h(lines: usize) -> f32 {
    (PAD.0 + TITLE_H + lines as f32 * LINE_H + PAD.1).max(56.0)
}

fn hex(c: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

struct Pen<'a> {
    ctx: &'a ID2D1DeviceContext,
    s: f32,
    dark: bool,
    /// The glass asked for so far: it's not drawn here but laid behind the picture.
    pieces: RefCell<Vec<Shard>>,
}

impl Pen<'_> {
    fn brush(&self, c: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.ctx.CreateSolidColorBrush(&c, None) }
    }

    /// The colour of words and symbols on the glass.
    fn ink(&self, a: f32) -> D2D1_COLOR_F {
        if self.dark { hex(0xFFFFFF, a) } else { hex(0x000000, a) }
    }

    fn fill(&self, r: D2D_RECT_F, round: f32, c: D2D1_COLOR_F) -> Result<()> {
        let round = (round * self.s).min((r.bottom - r.top) / 2.0).min((r.right - r.left) / 2.0);
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c)?) };
        Ok(())
    }

    /// A card of glass, frosted enough to read on.
    fn card(&self, r: D2D_RECT_F, round: f32, hovered: bool, alpha: f32) -> Result<()> {
        let tint = if self.dark { Color { A: 150, R: 38, G: 38, B: 42 } } else { Color { A: 166, R: 255, G: 255, B: 255 } };
        self.pieces.borrow_mut().push(Shard { alpha, ..Shard::new(r, round * self.s, tint) });
        if hovered { self.fill(r, round, hex(0xFFFFFF, if self.dark { 0.06 } else { 0.25 } * alpha)) } else { Ok(()) }
    }

    /// A small button of clearer glass.
    fn button(&self, r: D2D_RECT_F, hovered: bool) -> Result<()> {
        let tint = if self.dark { Color { A: 96, R: 60, G: 60, B: 64 } } else { Color { A: 96, R: 255, G: 255, B: 255 } };
        self.pieces.borrow_mut().push(Shard::new(r, 99.0 * self.s, tint));
        if hovered { self.fill(r, 99.0, hex(0xFFFFFF, if self.dark { 0.14 } else { 0.35 })) } else { Ok(()) }
    }

    fn symbol(&self, symbol: Symbol, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F) -> Result<()> {
        symbols::draw(self.ctx, symbol, r, size * self.s, &self.brush(c)?.cast()?)
    }
}

impl Calendar {
    /// Where each thing that can be clicked is, in the soft look.
    pub(super) fn soft_button(&self, hit: Hit) -> D2D_RECT_F {
        let s = self.s;
        let r = |l: f32, t: f32, w: f32, h: f32| D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + h) * s };
        let top = self.nh;
        // Where card `i` starts, and how tall it is.
        let card = |i: usize| (self.tops(self.notes.iter().take(MAX_CARDS)).get(i).copied().unwrap_or(NOTE_HEAD), self.notes.get(i).map_or(0.0, |n| self.card_h(n)));
        let foot = (W - FOOT_W - 8.0 - FOOT_H) / 2.0;
        match hit {
            Hit::Note(i) => self.card_rect(card(i).0, card(i).1),
            // (On the card's corner, a little outside it.)
            Hit::Dismiss(i) => r(SIDE - 6.0, card(i).0 - 6.0, SMALL, SMALL),
            Hit::Settings => r(W - SIDE - 42.0, top + DATE_Y, 28.0, 28.0),
            Hit::Prev => r(W - SIDE - 72.0, top + MONTH_Y, 28.0, 28.0),
            Hit::Next => r(W - SIDE - 42.0, top + MONTH_Y, 28.0, 28.0),
            Hit::Day(i) => self.cell(i),
            Hit::ClearAll => r(W - SIDE - SMALL, HEAD_Y - SMALL / 2.0, SMALL, SMALL),
            Hit::Widgets => r(foot, top + FOOT_Y, FOOT_W, FOOT_H),
            Hit::Close => r(foot + FOOT_W + 8.0, top + FOOT_Y, FOOT_H, FOOT_H),
            Hit::More | Hit::Notifications => {
                let (n, _) = self.cards();
                if self.notes_allowed && n > 0 {
                    let (t, h) = card(n - 1);
                    r((W - 130.0) / 2.0, t + h + 8.0, 130.0, FOOT_H)
                } else {
                    r(SIDE, NOTE_HEAD, CARD_W, EMPTY_H)
                }
            }
        }
    }

    /// The words under a notification's title.
    fn body(&self, note: &Note) -> Result<IDWriteTextLayout> {
        let s = self.s;
        let (width, height) = ((CARD_W - TEXT_X - 14.0) * s, MOST_LINES as f32 * LINE_H * s);
        let make = |t: &str| -> Result<IDWriteTextLayout> {
            unsafe {
                let fmt = self.format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, 13.0 * s, false)?;
                let wide: Vec<u16> = t.encode_utf16().collect();
                let l = self.dwrite.CreateTextLayout(&wide, &fmt, width, height)?;
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
                l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, LINE_H * s, LINE_H * 0.79 * s)?;
                Ok(l)
            }
        };
        let whole = make(&note.body)?;
        let lines = line_lengths(&whole);
        if lines.len() <= MOST_LINES {
            return Ok(whole);
        }
        // What doesn't fit ends in "…".
        let mut fits = lines[..MOST_LINES].iter().sum::<usize>().saturating_sub(1);
        let wide: Vec<u16> = note.body.encode_utf16().collect();
        loop {
            let cut = make(&format!("{}…", String::from_utf16_lossy(&wide[..fits]).trim_end()))?;
            if fits == 0 || line_lengths(&cut).len() <= MOST_LINES {
                return Ok(cut);
            }
            fits -= 1;
        }
    }

    pub(super) fn lines_of(&self, note: &Note) -> usize {
        if note.body.is_empty() {
            return 0;
        }
        let key = (note.id, note.body.clone());
        if let Some(n) = self.lines.borrow().get(&key) {
            return *n;
        }
        let n = self.body(note).map_or(1, |l| line_lengths(&l).len());
        let mut lines = self.lines.borrow_mut();
        if lines.len() > 64 {
            lines.clear();
        }
        lines.insert(key, n);
        n
    }

    pub(super) fn paint_soft(&self, ctx: &ID2D1DeviceContext, dark: bool, days: &[Date], names: &[String], first: usize) -> Result<()> {
        let s = self.s;
        let pen = Pen { ctx, s, dark, pieces: RefCell::default() };
        let ui = w!("Segoe UI Variable Text");
        let (normal, bold) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let (leading, centre, trailing) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_TRAILING);
        // One line, cut off with "…" when it doesn't fit.
        let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, c: D2D1_COLOR_F| -> Result<()> {
            let fmt = self.format(ui, weight, align, size * s, true)?;
            let wide: Vec<u16> = txt.encode_utf16().collect();
            unsafe { ctx.DrawText(&wide, &fmt, &r, &pen.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) };
            Ok(())
        };
        let at = |l: f32, t: f32, w: f32, h: f32| D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + h) * s };
        let hovered = |hit: Hit| self.hover == Some(hit);

        // The heading stands on the desktop itself: light with a soft shadow, or the other way
        // round where that's light, in every theme.
        let p = self.stage.panel();
        let behind = RECT { bottom: p.top + ((HEAD_Y + 13.0) * s) as i32, ..p };
        let (shade, ink) = if crate::topbar::dark_words(behind) { (0xFFFFFF, hex(0x000000, 0.8)) } else { (0x000000, hex(0xFFFFFF, 0.92)) };
        for (dy, c) in [(1.5, hex(shade, 0.10)), (0.8, hex(shade, 0.22)), (0.0, ink)] {
            text("Notification Center", at(SIDE + 1.0, HEAD_Y - 13.0 + dy, CARD_W - 40.0, 26.0), 17.0, bold, leading, c)?;
        }
        let (n, more) = self.cards();
        // While cards leave: how far the rest have closed up (0..1), and how many stay.
        let fading = self.fx.is_some();
        let (q, left) = match &self.fx {
            Some(fx) => {
                let (t, out_end) = self.fx_times(fx);
                (ease_in_out((t - out_end) / close_ms()), self.notes.iter().filter(|n| !fx.ids.contains(&n.id)).count())
            }
            None => (1.0, self.notes.len()),
        };
        let empty = |words: &str, a: f32, lit: bool| -> Result<()> {
            let r = at(SIDE, NOTE_HEAD, CARD_W, EMPTY_H);
            pen.card(r, ROUND, lit, a)?;
            text(words, r, 13.0, normal, centre, pen.ink(0.7 * a))
        };
        let round_button = |hit: Hit, sign: Symbol, size: f32| -> Result<()> {
            let r = self.button(hit);
            pen.button(r, hovered(hit))?;
            pen.symbol(sign, r, size, pen.ink(0.75))
        };
        if !self.notes_allowed {
            empty("Notifications are turned off in Windows. Click to allow.", 1.0, hovered(Hit::More))?;
        } else if n == 0 {
            empty("No new notifications", 1.0, false)?;
        } else {
            let emptying = fading && left == 0;
            if !emptying {
                round_button(Hit::ClearAll, Symbol::Close, 10.0)?;
            } else if q > 0.0 {
                empty("No new notifications", q, false)?;
            }
            for (i, r, fade) in self.card_layout() {
                let Some(note) = self.notes.get(i) else { continue };
                if fade <= 0.001 {
                    continue;
                }
                let hot = !fading && matches!(self.hover, Some(Hit::Note(k)) | Some(Hit::Dismiss(k)) if k == i);
                pen.card(r, ROUND, hot, fade)?;
                let card = || -> Result<()> {
                    let (x, right) = (r.left + TEXT_X * s, r.right - 14.0 * s);
                    let line = |dy: f32, h: f32, from: f32, to: f32| D2D_RECT_F { left: from, top: r.top + dy * s, right: to, bottom: r.top + (dy + h) * s };
                    let high = (r.bottom - r.top) / s;
                    let icon = line((high - ICON) / 2.0, ICON, r.left + ICON_X * s, r.left + (ICON_X + ICON) * s);
                    let mut title = note.title.clone();
                    match &note.icon {
                        Some(pic) => crate::menu::picture(ctx, pic, icon.left, icon.top, icon.right - icon.left, 8.0 * s)?,
                        None => {
                            pen.fill(icon, 8.0, pen.ink(0.1))?;
                            pen.symbol(Symbol::Bell, icon, 19.0, pen.ink(0.55))?;
                            // Without its icon, the app's name says whose it is.
                            if !note.app.is_empty() && note.app != note.title {
                                title = format!("{} · {}", note.app, note.title);
                            }
                        }
                    }
                    // Title and words together, in the middle of a card with room to spare.
                    let words = TITLE_H + self.lines_of(note) as f32 * LINE_H;
                    let top = ((high - words) / 2.0).min(PAD.0).max(PAD.0.min((high - words) / 2.0));
                    let ago = crate::notes::ago(note);
                    text(&ago, line(top, TITLE_H, right - 76.0 * s, right), 12.0, normal, trailing, pen.ink(0.55))?;
                    text(&title, line(top, TITLE_H, x, right - (ago.chars().count() as f32 * 6.6 + 8.0) * s), 13.0, bold, leading, pen.ink(0.95))?;
                    if !note.body.is_empty() {
                        let at = D2D_POINT_2F { x, y: r.top + (top + TITLE_H) * s };
                        unsafe { ctx.DrawTextLayout(at, &self.body(note)?, &pen.brush(pen.ink(0.88))?, D2D1_DRAW_TEXT_OPTIONS_NONE) };
                    }
                    if hot {
                        let x = self.button(Hit::Dismiss(i));
                        pen.fill(x, 99.0, if dark { hex(0x5A5A5E, 1.0) } else { hex(0xF2F2F4, 1.0) })?;
                        if hovered(Hit::Dismiss(i)) {
                            pen.fill(x, 99.0, pen.ink(0.14))?;
                        }
                        pen.symbol(Symbol::Close, x, 10.0, pen.ink(0.85))?;
                    }
                    Ok(())
                };
                faded(ctx, fade, card)?;
            }
            // "N more" is there once the cards are where they stay.
            if more > 0 && !fading {
                let r = self.button(Hit::More);
                pen.button(r, hovered(Hit::More))?;
                text(&format!("{more} more"), r, 12.0, normal, centre, pen.ink(0.8))?;
            }
        }

        // The month, on a card of its own.
        let top = self.nh;
        pen.card(at(SIDE, top + MONTH_CARD_Y, CARD_W, MONTH_CARD_H), ROUND, false, 1.0)?;
        let t = today();
        text(&format(t, "dddd, d MMMM"), at(GRID_X + 8.0, top + DATE_Y, CARD_W - 80.0, 28.0), 15.0, bold, leading, pen.ink(0.95))?;
        let shown = Date { y: self.year, m: self.month, d: 1 };
        text(&format(shown, "MMMM yyyy"), at(GRID_X + 8.0, top + MONTH_Y, CARD_W - 110.0, 28.0), 13.0, normal, leading, pen.ink(0.7))?;
        for (hit, sign, size) in [(Hit::Settings, Symbol::Gear, 16.0), (Hit::Prev, Symbol::Left, 13.0), (Hit::Next, Symbol::Right, 13.0)] {
            let r = self.button(hit);
            if hovered(hit) {
                pen.fill(r, 99.0, pen.ink(0.1))?;
            }
            pen.symbol(sign, r, size, pen.ink(0.7))?;
        }
        for col in 0..7 {
            let name = names.get((first + col) % 7).map_or("", String::as_str);
            text(name, at(GRID_X + col as f32 * CELL_W, top + DAYS_Y, CELL_W, 20.0), 11.0, bold, centre, pen.ink(0.45))?;
        }
        let accent = crate::settings::soft_accent(dark);
        for (i, d) in days.iter().enumerate() {
            let r = self.cell(i);
            let dot = D2D1_ELLIPSE { point: D2D_POINT_2F { x: (r.left + r.right) / 2.0, y: (r.top + r.bottom) / 2.0 }, radiusX: 15.0 * s, radiusY: 15.0 * s };
            let is_today = *d == t;
            if is_today {
                unsafe { ctx.FillEllipse(&dot, &pen.brush(accent)?) };
            } else if hovered(Hit::Day(i)) {
                unsafe { ctx.FillEllipse(&dot, &pen.brush(pen.ink(0.1))?) };
            }
            if self.selected == Some(*d) && !is_today {
                unsafe { ctx.DrawEllipse(&dot, &pen.brush(accent)?, 1.5 * s, None) };
            }
            let ink = if is_today { hex(0xFFFFFF, 1.0) } else { pen.ink(if d.m == self.month { 0.92 } else { 0.3 }) };
            text(&d.d.to_string(), r, 13.0, if is_today { bold } else { normal }, centre, ink)?;
        }

        let r = self.button(Hit::Widgets);
        pen.button(r, hovered(Hit::Widgets))?;
        text("Edit Widgets", r, 13.0, normal, centre, pen.ink(0.75))?;
        round_button(Hit::Close, Symbol::Close, 11.0)?;
        // (Laid down once this drawing is done: glass is drawn as well, and only one goes on at a time.)
        *self.pieces.borrow_mut() = pen.pieces.into_inner();
        Ok(())
    }
}

/// How many characters each line of `layout` has.
fn line_lengths(layout: &IDWriteTextLayout) -> Vec<usize> {
    unsafe {
        let mut count = 0;
        let _ = layout.GetLineMetrics(None, &mut count);
        let mut lines = vec![DWRITE_LINE_METRICS::default(); count as usize];
        if layout.GetLineMetrics(Some(&mut lines), &mut count).is_err() {
            return vec![];
        }
        lines.iter().map(|l| l.length as usize).collect()
    }
}

#[test]
fn the_month_fits_its_card_and_the_panel() {
    assert!(GRID_X >= SIDE && GRID_X + 7.0 * CELL_W <= W - SIDE);
    assert!(GRID_Y + 6.0 * CELL_H <= MONTH_CARD_Y + MONTH_CARD_H && MONTH_CARD_Y + MONTH_CARD_H < FOOT_Y && FOOT_Y + FOOT_H < MONTH_H);
}

#[test]
fn a_card_grows_with_its_words() {
    assert_eq!([0, 1, 2].map(card_h), [56.0, 56.0, 72.0]);
}
