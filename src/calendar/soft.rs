//! How the calendar panel looks while the dock is liquid glass, to go with Quick Settings (see
//! `quick/soft.rs`): your notifications as separate rounded cards, the month on a card of its
//! own, and round glass buttons. (The other glass types keep the look drawn in `calendar.rs`.)

use super::*;
use crate::symbols::{self, Symbol};

/// Layout, in DIPs. As wide as Quick Settings, with the same margins and corners.
pub(super) const W: f32 = 324.0;
pub(super) const CARD_H: f32 = 76.0;
/// Between cards of different apps, and of one app.
pub(super) const GAP: f32 = 12.0;
pub(super) const SAME_APP_GAP: f32 = 6.0;
pub(super) const EMPTY_H: f32 = 88.0;
const NOTE_ROUND: f32 = 16.0;
const CARD_ROUND: f32 = 24.0;
/// The month's card and the buttons under it, placed from where the notifications end.
const DATE_Y: f32 = 10.0;
const MONTH_Y: f32 = 46.0;
const DAYS_Y: f32 = 84.0;
pub(super) const GRID_Y: f32 = 108.0;
pub(super) const GRID_X: f32 = (W - 7.0 * CELL) / 2.0;
const MONTH_CARD_H: f32 = GRID_Y + 6.0 * CELL + 8.0;
const FOOT_Y: f32 = MONTH_CARD_H + GAP;
const FOOT_H: f32 = 34.0;
pub(super) const MONTH_H: f32 = FOOT_Y + FOOT_H + 14.0;

fn hex(c: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

struct Pen<'a> {
    ctx: &'a ID2D1DeviceContext,
    s: f32,
    dark: bool,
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

    /// A piece of glass a little brighter than the panel, with a fine light along its edge (the
    /// same as Quick Settings' cards).
    fn glass(&self, r: D2D_RECT_F, round: f32, hovered: bool) -> Result<()> {
        let (rest, lit) = if self.dark { (0.13, 0.2) } else { (0.46, 0.62) };
        self.fill(r, round, hex(0xFFFFFF, if hovered { lit } else { rest }))?;
        let r = D2D_RECT_F { left: r.left + 0.5, top: r.top + 0.5, right: r.right - 0.5, bottom: r.bottom - 0.5 };
        let round = (round * self.s).min((r.bottom - r.top) / 2.0);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(hex(0xFFFFFF, if self.dark { 0.12 } else { 0.55 }))?, 1.0, None) };
        Ok(())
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
        // Where card `i` starts, and the space under the last one.
        let card_top = |i: usize| self.tops(self.notes.iter().take(MAX_CARDS)).get(i).copied().unwrap_or(NOTE_HEAD);
        match hit {
            Hit::Note(i) => self.card_rect(card_top(i)),
            Hit::Dismiss(i) => r(W - SIDE - 32.0, card_top(i) + 6.0, 24.0, 24.0),
            Hit::Prev => r(W - SIDE - 76.0, top + MONTH_Y + 2.0, 32.0, 32.0),
            Hit::Next => r(W - SIDE - 40.0, top + MONTH_Y + 2.0, 32.0, 32.0),
            Hit::Notifications => r(SIDE, top + FOOT_Y, 150.0, FOOT_H),
            Hit::Settings => r(W - SIDE - FOOT_H, top + FOOT_Y, FOOT_H, FOOT_H),
            Hit::Day(i) => self.cell(i),
            Hit::ClearAll => r(W - SIDE - 76.0, 8.0, 76.0, 28.0),
            Hit::More => {
                let (n, _) = self.cards();
                if self.notes_allowed && n > 0 {
                    r(SIDE, card_top(n - 1) + CARD_H + 4.0, W - 2.0 * SIDE, MORE_H - 4.0)
                } else {
                    r(SIDE, NOTE_HEAD, W - 2.0 * SIDE, EMPTY_H)
                }
            }
        }
    }

    pub(super) fn paint_soft(&self, ctx: &ID2D1DeviceContext, dark: bool, days: &[Date], names: &[String], first: usize) -> Result<()> {
        let s = self.s;
        let pen = Pen { ctx, s, dark };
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
        let inner = W - 2.0 * SIDE;

        text("Notifications", at(SIDE + 4.0, 8.0, inner - 90.0, 28.0), 15.0, bold, leading, pen.ink(0.95))?;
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
        // A bell on a card of glass, with a word or two under it.
        let empty = |title: &str, hint: &str, a: f32, lit: bool| -> Result<()> {
            let r = at(SIDE, NOTE_HEAD, inner, EMPTY_H);
            if a >= 0.999 {
                pen.glass(r, NOTE_ROUND, lit)?;
            }
            let bell_y = if hint.is_empty() { 16.0 } else { 9.0 };
            pen.symbol(Symbol::Bell, at(SIDE, NOTE_HEAD + bell_y, inner, 30.0), 28.0, pen.ink(0.35 * a))?;
            let words = NOTE_HEAD + if hint.is_empty() { 52.0 } else { 44.0 };
            text(title, at(SIDE + 8.0, words, inner - 16.0, 22.0), 13.0, bold, centre, pen.ink(0.65 * a))?;
            text(hint, at(SIDE + 8.0, words + 21.0, inner - 16.0, 18.0), 12.0, normal, centre, pen.ink(0.5 * a))
        };
        if !self.notes_allowed {
            empty("Turned off for apps in Windows", "Click to allow", 1.0, hovered(Hit::More))?;
        } else if n == 0 {
            empty("No new notifications", "", 1.0, false)?;
        } else {
            // When the last ones go, "Clear all" fades out and the empty card in.
            let emptying = fading && left == 0;
            let a = if emptying { 1.0 - q } else { 1.0 };
            let r = self.button(Hit::ClearAll);
            if a >= 0.999 {
                pen.glass(r, 99.0, hovered(Hit::ClearAll))?;
            }
            text("Clear all", r, 12.0, bold, centre, pen.ink(0.85 * a))?;
            // Cards stay inside the notifications part as they move.
            unsafe { ctx.PushAxisAlignedClip(&at(0.0, NOTE_HEAD - 4.0, W, (self.nh - NOTE_HEAD + 2.0).max(0.0)), D2D1_ANTIALIAS_MODE_ALIASED) };
            if emptying && q > 0.0 {
                empty("No new notifications", "", q, false)?;
            }
            for (i, r, fade) in self.card_layout() {
                let Some(note) = self.notes.get(i) else { continue };
                if fade <= 0.001 {
                    continue;
                }
                let hot = !fading && matches!(self.hover, Some(Hit::Note(k)) | Some(Hit::Dismiss(k)) if k == i);
                let card = || -> Result<()> {
                    pen.glass(r, NOTE_ROUND, hot)?;
                    let (l, right) = (r.left + 12.0 * s, r.right - 12.0 * s);
                    let line = |dy: f32, h: f32, from: f32, to: f32| D2D_RECT_F { left: from, top: r.top + dy * s, right: to, bottom: r.top + (dy + h) * s };
                    let icon = line(9.0, 20.0, l, l + 20.0 * s);
                    match &note.icon {
                        Some(pic) => crate::menu::picture(ctx, pic, icon.left, icon.top, icon.right - icon.left, 5.0 * s)?,
                        None => {
                            pen.fill(icon, 99.0, pen.ink(0.1))?;
                            pen.symbol(Symbol::Bell, icon, 13.0, pen.ink(0.6))?;
                        }
                    }
                    let app = if note.app.is_empty() { "Notification" } else { note.app.as_str() };
                    text(app, line(9.0, 20.0, l + 28.0 * s, right - 72.0 * s), 12.0, normal, leading, pen.ink(0.6))?;
                    // The time, which makes room for the button that clears it.
                    if hot {
                        let x = self.button(Hit::Dismiss(i));
                        pen.fill(x, 99.0, pen.ink(if hovered(Hit::Dismiss(i)) { 0.24 } else { 0.12 }))?;
                        pen.symbol(Symbol::Close, x, 11.0, pen.ink(0.9))?;
                    } else {
                        text(&note.when, line(9.0, 20.0, right - 70.0 * s, right), 11.5, normal, trailing, pen.ink(0.5))?;
                    }
                    text(&note.title, line(32.0, 20.0, l, right), 13.5, bold, leading, pen.ink(0.95))?;
                    text(&note.body, line(51.0, 18.0, l, right), 12.5, normal, leading, pen.ink(0.7))
                };
                faded(ctx, fade, card)?;
            }
            if more > 0 {
                // "N more" moves up with the cards, and fades out if none are left over.
                let mut r = self.button(Hit::More);
                let (mut label_n, mut a) = (more, 1.0);
                if fading {
                    let after = left.saturating_sub(MAX_CARDS);
                    let kept = self.fx.as_ref().map(|fx| self.tops(self.notes.iter().filter(|n| !fx.ids.contains(&n.id)).take(MAX_CARDS)));
                    let to_top = (kept.and_then(|k| k.last().copied()).map_or(NOTE_HEAD, |t| t + CARD_H) + 4.0) * s;
                    let dy = (to_top - r.top) * q;
                    r.top += dy;
                    r.bottom += dy;
                    if q > 0.5 {
                        label_n = after;
                    }
                    if after == 0 {
                        a = 1.0 - q;
                    }
                }
                if label_n > 0 && a > 0.001 {
                    let label = if label_n == 1 { "1 more in the notification centre".to_string() } else { format!("{label_n} more in the notification centre") };
                    faded(ctx, a, || {
                        pen.glass(r, 99.0, hovered(Hit::More))?;
                        text(&label, r, 12.0, normal, centre, pen.ink(0.75))
                    })?;
                }
            }
            unsafe { ctx.PopAxisAlignedClip() };
        }

        // The month, on a card of its own.
        let top = self.nh;
        pen.glass(at(SIDE, top, inner, MONTH_CARD_H), CARD_ROUND, false)?;
        let t = today();
        text(&format(t, "dddd, d MMMM"), at(GRID_X + 6.0, top + DATE_Y, inner - 24.0, 30.0), 15.0, bold, leading, pen.ink(0.95))?;
        let shown = Date { y: self.year, m: self.month, d: 1 };
        text(&format(shown, "MMMM yyyy"), at(GRID_X + 6.0, top + MONTH_Y, inner - 90.0, 36.0), 13.0, bold, leading, pen.ink(0.7))?;
        for (hit, sign) in [(Hit::Prev, Symbol::Left), (Hit::Next, Symbol::Right)] {
            let r = self.button(hit);
            if hovered(hit) {
                pen.fill(r, 99.0, pen.ink(0.1))?;
            }
            pen.symbol(sign, r, 14.0, pen.ink(0.8))?;
        }
        for col in 0..7 {
            let name = names.get((first + col) % 7).map_or("", String::as_str);
            text(name, at(GRID_X + col as f32 * CELL, top + DAYS_Y, CELL, 22.0), 11.5, DWRITE_FONT_WEIGHT_LIGHT, centre, pen.ink(0.55))?;
        }
        let accent = crate::settings::soft_accent(dark);
        for (i, d) in days.iter().enumerate() {
            let r = self.cell(i);
            let dot = D2D1_ELLIPSE { point: D2D_POINT_2F { x: (r.left + r.right) / 2.0, y: (r.top + r.bottom) / 2.0 }, radiusX: 17.0 * s, radiusY: 17.0 * s };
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
            text(&d.d.to_string(), r, 14.0, if is_today { bold } else { normal }, centre, ink)?;
        }

        // Windows' notifications, and date & time settings.
        let nb = self.button(Hit::Notifications);
        pen.glass(nb, 99.0, hovered(Hit::Notifications))?;
        pen.symbol(Symbol::Bell, D2D_RECT_F { left: nb.left + 10.0 * s, right: nb.left + 30.0 * s, ..nb }, 16.0, pen.ink(0.85))?;
        text("Notifications", D2D_RECT_F { left: nb.left + 36.0 * s, ..nb }, 12.5, bold, leading, pen.ink(0.9))?;
        let gear = self.button(Hit::Settings);
        pen.glass(gear, 99.0, hovered(Hit::Settings))?;
        pen.symbol(Symbol::Gear, gear, 17.0, pen.ink(0.9))
    }
}

/// Draws see-through (`k`: 0 to 1) as a whole: a card on its way out, icon and all.
fn faded(ctx: &ID2D1DeviceContext, k: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    if k >= 0.999 {
        return draw();
    }
    let mut layer = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F { left: -1.0e7, top: -1.0e7, right: 1.0e7, bottom: 1.0e7 },
        geometricMask: std::mem::ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: k.max(0.0),
        opacityBrush: std::mem::ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        ctx.PushLayer(&layer, None::<&ID2D1Layer>);
        std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    let done = draw();
    unsafe { ctx.PopLayer() };
    done
}

#[test]
fn the_month_fits_its_card_and_the_panel() {
    assert!(GRID_X >= SIDE && GRID_X + 7.0 * CELL <= W - SIDE);
    assert!(GRID_Y + 6.0 * CELL <= MONTH_CARD_H && MONTH_CARD_H < FOOT_Y && FOOT_Y + FOOT_H < MONTH_H);
}
