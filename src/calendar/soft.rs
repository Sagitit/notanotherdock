//! How the calendar panel looks while the dock is liquid glass: nothing behind it, only separate
//! pieces of glass floating over the screen. A heading, a card for each notification, the widgets
//! (see `shelf.rs`), and two small buttons at the bottom. (The other glass types keep the look
//! drawn in `calendar.rs`.)

use super::shelf::{Ask, At, Shelf};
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
/// Above the widgets when there are no notifications, and between those and the widgets.
pub(super) const TOP: f32 = 10.0;
const BETWEEN: f32 = 4.0;
/// The buttons under the widgets.
const FOOT_GAP: f32 = 16.0;
const FOOT_H: f32 = 24.0;
const FOOT_END: f32 = 14.0;
/// (Other languages' words are longer.)
fn edit_w() -> f32 {
    if crate::lang::t("Edit Widgets") == "Edit Widgets" { 96.0 } else { 172.0 }
}

/// How tall a notification's card is with `lines` lines under its title.
pub(super) fn card_h(lines: usize) -> f32 {
    (PAD.0 + TITLE_H + lines as f32 * LINE_H + PAD.1).max(56.0)
}

fn hex(c: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

/// The tint of a card of glass that's read on.
pub(super) fn card_tint(dark: bool) -> Color {
    if dark { Color { A: 150, R: 38, G: 38, B: 42 } } else { Color { A: 166, R: 255, G: 255, B: 255 } }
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
        let tint = card_tint(self.dark);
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
        let foot = self.content(self.shelf.high.now()) - FOOT_END - FOOT_H;
        // Where card `i` starts, and how tall it is.
        let card = |i: usize| (self.tops(self.notes.iter().take(MAX_CARDS)).get(i).copied().unwrap_or(NOTE_HEAD), self.notes.get(i).map_or(0.0, |n| self.card_h(n)));
        match hit {
            Hit::Note(i) => self.card_rect(card(i).0, card(i).1),
            // (On the card's corner, a little outside it.)
            Hit::Dismiss(i) => r(SIDE - 6.0, card(i).0 - 6.0, SMALL, SMALL),
            // (Only the other look has these.)
            Hit::Settings | Hit::Prev | Hit::Next | Hit::Day(_) => r(0.0, 0.0, 0.0, 0.0),
            Hit::ClearAll => r(W - SIDE - SMALL, HEAD_Y - SMALL / 2.0, SMALL, SMALL),
            Hit::Edit => r((W - edit_w() - 9.0 - FOOT_H) / 2.0, foot, edit_w(), FOOT_H),
            Hit::Close => r((W + edit_w() + 9.0 - FOOT_H) / 2.0, foot, FOOT_H, FOOT_H),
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
                let l = self.dwrite.text_layout(&wide, &fmt, width, height)?;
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

    /// One notification's card at `r`, as `fade` as it is.
    fn soft_note(&self, pen: &Pen, i: usize, note: &Note, r: D2D_RECT_F, fade: f32, hot: bool) -> Result<()> {
        let (ctx, s, dark) = (pen.ctx, pen.s, pen.dark);
        let (normal, bold) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let (leading, trailing) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING);
        let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, c: D2D1_COLOR_F| self.soft_words(pen, txt, r, size, weight, align, c);
        let hovered = |hit: Hit| self.hover == Some(hit);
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
                ctx.say_layout(at, &self.body(note)?, &pen.brush(pen.ink(0.88))?, D2D1_DRAW_TEXT_OPTIONS_NONE);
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
        Ok(())
    }

    /// One line, cut off with "…" when it doesn't fit.
    #[allow(clippy::too_many_arguments)]
    fn soft_words(&self, pen: &Pen, txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, c: D2D1_COLOR_F) -> Result<()> {
        let fmt = self.format(w!("Segoe UI Variable Text"), weight, align, size * pen.s, true)?;
        let wide: Vec<u16> = txt.encode_utf16().collect();
        pen.ctx.say(&wide, &fmt, &r, &pen.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        Ok(())
    }

    /// A card for a window of its own (see `flight.rs`), with the glass it asks for.
    pub(super) fn soft_flying(&self, ctx: &ID2D1DeviceContext, i: usize, note: &Note, r: D2D_RECT_F, dark: bool) -> Result<Vec<Shard>> {
        let pen = Pen { ctx, s: self.s, dark, pieces: RefCell::default() };
        self.soft_note(&pen, i, note, r, 1.0, false)?;
        Ok(pen.pieces.into_inner())
    }

    pub(super) fn paint_soft(&self, ctx: &ID2D1DeviceContext, dark: bool) -> Result<()> {
        let s = self.s;
        let pen = Pen { ctx, s, dark, pieces: RefCell::default() };
        let (normal, bold) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let (leading, centre) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER);
        // One line, cut off with "…" when it doesn't fit.
        let text = |txt: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, c: D2D1_COLOR_F| self.soft_words(&pen, txt, r, size, weight, align, c);
        let at = |l: f32, t: f32, w: f32, h: f32| D2D_RECT_F { left: l * s, top: t * s, right: (l + w) * s, bottom: (t + h) * s };
        let hovered = |hit: Hit| self.hover == Some(hit);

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
        let p = self.stage.panel();
        // Words that stand on the desktop itself: light with a soft shadow, or the other way round
        // where that's light, in every theme.
        let bare = |words: &str, r: D2D_RECT_F, size: f32, weight: DWRITE_FONT_WEIGHT, align: DWRITE_TEXT_ALIGNMENT, a: f32| -> Result<()> {
            let y = p.top as f32 + self.shift();
            let behind = RECT { top: (y + r.top) as i32, bottom: (y + r.bottom) as i32, ..p };
            let (shade, ink) = if crate::topbar::dark_words(behind) { (0xFFFFFF, hex(0x000000, 0.8 * a)) } else { (0x000000, hex(0xFFFFFF, 0.92 * a)) };
            for (dy, c) in [(1.5, hex(shade, 0.10 * a)), (0.8, hex(shade, 0.22 * a)), (0.0, ink)] {
                text(words, D2D_RECT_F { top: r.top + dy * s, bottom: r.bottom + dy * s, ..r }, size, weight, align, c)?;
            }
            Ok(())
        };
        let round_button = |hit: Hit, sign: Symbol, size: f32| -> Result<()> {
            let r = self.button(hit);
            pen.button(r, hovered(hit))?;
            pen.symbol(sign, r, size, pen.ink(0.75))
        };
        let heading = at(SIDE + 1.0, HEAD_Y - 13.0, CARD_W - 40.0, 26.0);
        if !self.notes_allowed {
            bare(crate::lang::t("Notification Center"), heading, 17.0, bold, leading, 1.0)?;
            let r = at(SIDE, NOTE_HEAD, CARD_W, EMPTY_H);
            pen.card(r, ROUND, hovered(Hit::More), 1.0)?;
            text(crate::lang::t("Notifications are turned off in Windows. Click to allow."), r, 13.0, normal, centre, pen.ink(0.7))?;
        } else if n > 0 {
            // (With the last of them, the heading goes too: only the widgets are left.)
            let emptying = fading && left == 0;
            bare(crate::lang::t("Notification Center"), heading, 17.0, bold, leading, if emptying { 1.0 - q } else { 1.0 })?;
            if !emptying {
                round_button(Hit::ClearAll, Symbol::Close, 10.0)?;
            }
            for (i, r, fade) in self.card_layout() {
                let Some(note) = self.notes.get(i) else { continue };
                if fade <= 0.001 {
                    continue;
                }
                let hot = !fading && matches!(self.hover, Some(Hit::Note(k)) | Some(Hit::Dismiss(k)) if k == i);
                // (One being swiped is in a window of its own.)
                if !self.flies(note.id) {
                    self.soft_note(&pen, i, note, r, fade, hot)?;
                }
            }
            // "N more" is there once the cards are where they stay.
            if more > 0 && !fading {
                let r = self.button(Hit::More);
                pen.button(r, hovered(Hit::More))?;
                text(&crate::lang::tf("{more} more", &[&(more)]), r, 12.0, normal, centre, pen.ink(0.8))?;
            }
        }

        if self.shelf.tiles.is_empty() {
            let r = at(SIDE, self.nh + BETWEEN + 26.0, CARD_W, 20.0);
            bare(if self.shelf.editing { crate::lang::t("No widgets yet. Drag one here.") } else { crate::lang::t("No widgets yet. Choose Edit Widgets to add some.") }, r, 13.0, normal, centre, 1.0)?;
        }
        if !self.shelf.editing {
            let r = self.button(Hit::Edit);
            pen.button(r, hovered(Hit::Edit))?;
            text(crate::lang::t("Edit Widgets"), r, 12.0, normal, centre, pen.ink(0.85))?;
            round_button(Hit::Close, Symbol::Close, 11.0)?;
        }
        // (Laid down once this drawing is done: glass is drawn as well, and only one goes on at a time.)
        let shift = self.shift();
        *self.pieces.borrow_mut() = pen.pieces.into_inner().into_iter().map(|p| Shard { rect: D2D_RECT_F { top: p.rect.top + shift, bottom: p.rect.bottom + shift, ..p.rect }, ..p }).collect();
        Ok(())
    }
}

/// What a mouse message says of where it is, on screen.
pub(super) fn screen_point(lp: LPARAM) -> POINT {
    POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 }
}

/// The widgets, and everything the mouse and the keys do in the soft look.
impl Calendar {
    /// How tall everything is with `high` DIPs of widgets.
    fn content(&self, high: f32) -> f32 {
        self.nh + self.shelf.lag.now() + BETWEEN + high + FOOT_GAP + FOOT_H + FOOT_END
    }

    /// How far (pixels) what's on the panel is from where it's laid out: scrolled up, or down by
    /// the dock when it opened from there and isn't as tall as the panel.
    pub(super) fn shift(&self) -> f32 {
        if !self.soft {
            return 0.0;
        }
        let lead = if self.down { 0.0 } else { (self.win_h / self.s - self.content(self.shelf.high.now())).max(0.0) };
        ((lead - self.shelf.scroll) * self.s).round()
    }

    /// Where the widgets start on the panel (DIPs).
    pub(super) fn shelf_top(&self) -> f32 {
        self.shift() / self.s + self.nh + self.shelf.lag.now() + BETWEEN
    }

    /// All the widgets are drawn with, to ask them where things are.
    pub(super) fn at(&self) -> At<'_> {
        at(&self.gfx, &self.dwrite, &self.stage, self.s, self.win_h, self.under, (self.glass_widgets, &self.shards))
    }

    /// Lets the widgets do something, with all they're drawn with.
    pub(super) fn shelf_do<R>(&mut self, f: impl FnOnce(&mut Shelf, &At) -> R) -> R {
        self.shelf.top = self.shelf_top();
        let at = at(&self.gfx, &self.dwrite, &self.stage, self.s, self.win_h, self.under, (self.glass_widgets, &self.shards));
        f(&mut self.shelf, &at)
    }

    /// Frames until everything is where it belongs.
    pub(super) fn wake(&self) {
        self.frames.start(self.hwnd, WM_APP_FRAME);
    }

    /// Brings the widgets up to date (`now`: without anything moving).
    pub(super) fn stock(&mut self, now: bool) {
        if !self.soft {
            return;
        }
        let cfg = crate::config::Config::load().0;
        self.glass_widgets = !cfg.liquid_colour();
        let seen = self.open;
        if self.shelf_do(|b, at| b.ready(at, &cfg, now, seen)) {
            // From now on they're there, so the dock and the bar don't offer them as well.
            unsafe {
                let _ = PostMessageW(self.hwnd, WM_APP_KEEP, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub(super) fn refresh(&mut self) {
        if self.soft {
            self.stock(false);
            self.wake();
        }
    }

    pub(super) fn tick_shelf(&mut self) -> bool {
        let most = (self.content(self.shelf.high.goal()) - self.win_h / self.s).max(0.0);
        self.shelf_do(|b, at| b.tick(at, most))
    }

    pub(super) fn edit(&mut self, on: bool) {
        let cfg = crate::config::Config::load().0;
        // Over the dock it ends level with the dock's own lower edge, so no rim of it shows.
        self.under = if self.down { cfg.layout.bottom_margin.clamp(0.0, super::sheet::MARGIN) } else { super::sheet::MARGIN };
        self.shelf_do(|b, at| b.edit(at, &cfg, on));
        self.hover = None;
        if on {
            // The gallery covers the dock, also if that came to the front since this opened.
            self.raise();
        }
        self.wake();
    }

    pub(super) fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// This point on screen is on something of the panel's.
    pub(super) fn holds(&self, pt: POINT) -> bool {
        if !self.soft {
            return self.stage.on_panel(pt);
        }
        if self.drag.is_some() {
            return true;
        }
        let (f, (bx, by)) = (self.stage.frame(), self.stage.base());
        let (x, y) = (crate::gfx::local_x(self.gfx.hwnd, &f, pt.x) as f32, (pt.y - f.top) as f32);
        let inside = pt.x >= f.left && pt.x < f.right && pt.y >= f.top && pt.y < f.bottom;
        let at = at(&self.gfx, &self.dwrite, &self.stage, self.s, self.win_h, self.under, (self.glass_widgets, &self.shards));
        self.shelf.holding() || inside && (self.shelf.holds(&at, x, y) || self.stage.on_panel(pt) && (self.shards.borrow().hold(x - bx, y - by) || self.hit(x - bx, y - by).is_some()))
    }

    /// Whether the mouse goes through the window to what's below it.
    pub(super) fn let_through(&self, on: bool) {
        if self.through.replace(on) == on {
            return;
        }
        unsafe {
            let was = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let (layered, through) = (WS_EX_LAYERED.0 as isize, WS_EX_TRANSPARENT.0 as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { was | layered | through } else if self.soft { was & !through } else { was & !(through | layered) });
            if self.soft && was & layered == 0 {
                // (Without this, Windows doesn't say who gets a click on a layered window: some went
                // to the desktop.)
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
        }
    }

    /// A mouse message's place in the window.
    fn spot(&self, lp: LPARAM) -> (f32, f32) {
        let p = screen_point(lp);
        (p.x as f32, p.y as f32)
    }

    /// Whether the mouse is off the panel. (`holds` won't do here: while something is held it
    /// counts everywhere as the panel's.)
    fn off_panel(&self) -> bool {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        !self.stage.on_panel(p)
    }

    /// Whether the mouse is where the panel's window can draw.
    fn in_window(&self) -> bool {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        let f = self.stage.frame();
        p.x >= f.left && p.x < f.right && p.y >= f.top && p.y < f.bottom
    }

    pub(super) fn soft_press(&mut self, lp: LPARAM) -> bool {
        let (x, y) = self.spot(lp);
        if !self.soft || !self.shelf_do(|b, at| b.press(at, x, y)) {
            return false;
        }
        unsafe { SetCapture(self.hwnd) };
        true
    }

    pub(super) fn soft_move(&mut self, lp: LPARAM) -> bool {
        let (x, y) = self.spot(lp);
        self.shelf.away = self.soft && self.off_panel();
        if !self.soft || self.drag.is_some() || !self.shelf_do(|b, at| b.moved(at, x, y)) {
            return false;
        }
        let f = self.stage.frame();
        let whole = self.in_window() && self.shelf.carried_within(self.s, (f.right - f.left) as f32, (f.bottom - f.top) as f32);
        match self.shelf.carried().filter(|_| self.shelf.away) {
            // (The panel's own card goes with the mouse while its window holds all of it; past
            // that, a window of its own shows it and the panel's is hidden, or it'd show double.)
            Some((kind, size)) => {
                desktop::carry_card(kind, size, Some(self.hwnd).filter(|_| whole));
                self.shelf.show_carried(whole);
            }
            None => {
                desktop::uncarry();
                self.shelf.show_carried(true);
            }
        }
        self.wake();
        true
    }

    /// (None: the button wasn't pressed on a widget.)
    pub(super) fn soft_release(&mut self, lp: LPARAM) -> Option<Ask> {
        if !self.soft || !self.shelf.holding() {
            return None;
        }
        let (x, y) = self.spot(lp);
        let cfg = crate::config::Config::load().0;
        self.shelf.show_carried(true);
        // A card let go outside the panel goes to the desktop.
        let carried = self.shelf.carried().filter(|_| self.off_panel());
        let ask = match carried {
            Some((kind, size)) => {
                let id = self.shelf.carried_id();
                self.shelf_do(|b, at| b.cancel(at));
                // Gone from here, unless it's only been let go beside the panel.
                if desktop::drop_later(kind, size) && let Some(id) = id {
                    self.shelf_do(|b, at| b.moved_away(at, id));
                }
                Some(Ask::Nothing)
            }
            None => self.shelf_do(|b, at| b.release(at, &cfg, x, y)),
        };
        desktop::uncarry();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.wake();
        ask
    }

    pub(super) fn soft_wheel(&mut self, lp: LPARAM, delta: i16) {
        // (A wheel message says where on the screen it is.)
        let (p, f) = (screen_point(lp), self.stage.frame());
        let (x, y) = (crate::gfx::local_x(self.gfx.hwnd, &f, p.x) as f32, (p.y - f.top) as f32);
        let by = -(delta as f32) / 120.0 * 96.0;
        self.shelf_do(|b, at| match &mut b.sheet {
            Some(sheet) if sheet.spot(at, x, y).is_some() => sheet.wheel(by),
            _ => b.scroll_to += by,
        });
        self.wake();
    }

    /// True if the key was for the soft look.
    pub(super) fn soft_key(&mut self, key: VIRTUAL_KEY) -> bool {
        if !self.soft {
            return false;
        }
        match key {
            VK_ESCAPE => {
                if self.shelf_do(|b, at| b.cancel(at)) {
                    desktop::uncarry();
                    self.wake();
                } else if self.shelf.editing {
                    self.edit(false);
                } else {
                    return false;
                }
            }
            VK_Z if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => {
                self.shelf_do(|b, at| b.undo(at));
                self.wake();
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT => {
                let by = if matches!(key, VK_UP | VK_DOWN) { 60.0 } else { 360.0 };
                self.shelf.scroll_to += if matches!(key, VK_UP | VK_PRIOR) { -by } else { by };
                self.wake();
            }
            _ => {}
        }
        true
    }

    /// What's typed while the widgets are edited is searched for.
    pub(super) fn soft_char(&mut self, c: char) {
        if self.soft && self.shelf.sheet.as_mut().is_some_and(|s| s.typed(c)) {
            let cfg = crate::config::Config::load().0;
            self.shelf_do(|b, at| b.fill_sheet(at, &cfg));
        }
    }
}

fn at<'a>(gfx: &'a Gfx, dwrite: &'a IDWriteFactory, stage: &crate::morph::Stage, s: f32, high: f32, under: f32, (glass, shards): (bool, &'a RefCell<crate::gfx::Shards>)) -> At<'a> {
    let (f, base) = (stage.frame(), stage.base());
    At { gfx, dwrite, s, dark: crate::settings::popup_dark(), base, win: ((f.right - f.left) as f32, (f.bottom - f.top) as f32), foot: base.1 + high, under, glass, shards }
}

/// Does what a click on a widget asked for.
pub(super) fn answer(ask: Ask) {
    if ask == Ask::Nothing {
        return;
    }
    // (Play and skip leave the panel as it is.)
    if matches!(ask, Ask::Part(_, part) if part > 0) {
        with(|c| c.shelf.act(&ask));
        return;
    }
    let Some((engine, button)) = with(|c| (c.gfx.engine(), c.stage.from())) else { return };
    close();
    if matches!(ask, Ask::Setup(_)) {
        crate::settings::belongs_to(button);
    }
    match ask {
        Ask::Open(uri) => crate::status::open(uri),
        Ask::Setup(Some(id)) => crate::settings::open_widget(&engine, id),
        Ask::Setup(None) => crate::settings::open_calendar(&engine),
        ask => {
            with(|c| c.shelf.act(&ask));
        }
    }
}

/// A right-click on a widget: its sizes, removing it, and changing them all.
pub(super) fn widget_menu(lp: LPARAM) {
    let Some((x, y)) = with(|c| c.spot(lp)) else { return };
    widget_menu_at(x, y);
}

/// The menu of the widget at (x, y) in the window.
pub(super) fn widget_menu_at(x: f32, y: f32) {
    use crate::menu::Entry;
    const REMOVE: usize = 10;
    const EDIT: usize = 11;
    const MOVE: usize = 12;
    const DESK: usize = 13;
    const CITIES: usize = 14;
    let Some(Some((engine, hwnd, tile, p))) = with(|c| {
        if !c.soft || c.shelf.holding() {
            return None;
        }
        let tile = c.shelf_do(|b, at| b.tile_at(at, x, y))?;
        c.menu_up = true;
        let f = c.stage.frame();
        Some((c.gfx.engine(), c.hwnd, tile, POINT { x: crate::gfx::screen_x(c.hwnd, &f, x as i32), y: f.top + y as i32 }))
    }) else {
        return;
    };
    let sizes = tile.kind.sizes();
    let mut entries: Vec<Entry> = sizes.iter().enumerate().map(|(i, s)| Entry::tick(i + 1, s.name(), *s == tile.size)).collect();
    entries.push(Entry::Separator);
    let widget = tile.kind.widget();
    if widget.is_some() {
        let to = if crate::config::Config::load().0.bar() { crate::lang::t("Move to Top Bar") } else { crate::lang::t("Move to Dock") };
        entries.push(Entry::item(MOVE, to, None));
    }
    entries.push(Entry::item(DESK, crate::lang::t("Move to Desktop"), None));
    entries.push(Entry::item(REMOVE, crate::lang::t("Remove Widget"), None));
    if tile.kind == crate::cards::tile::Kind::Clock {
        entries.extend([Entry::Separator, Entry::item(CITIES, crate::lang::t("Edit Cities\u{2026}"), None)]);
    }
    if with(|c| c.shelf.editing) == Some(false) {
        entries.extend([Entry::Separator, Entry::item(EDIT, crate::lang::t("Edit Widgets\u{2026}"), None)]);
    }
    let anchor = RECT { left: p.x, top: p.y, right: p.x + 1, bottom: p.y + 1 };
    crate::menu::grow_from(anchor);
    let picked = crate::menu::drop_down(&engine, hwnd, entries, anchor, 190.0);
    let outside = with(|c| {
        c.menu_up = false;
        match picked {
            Some(REMOVE) => c.shelf_do(|b, at| b.remove(at, tile.id)),
            // (Off the list first; it's put on the desktop with the panel let go of.)
            Some(DESK) => c.shelf_do(|b, at| b.moved_away(at, tile.id)),
            Some(EDIT) => c.edit(true),
            Some(CITIES) => {}
            Some(MOVE) => c.shelf_do(|b, at| b.moved_away(at, tile.id)),
            Some(i) => if let Some(size) = sizes.get(i - 1) { c.shelf_do(|b, at| b.resize(at, tile.id, *size)) },
            None => {}
        }
        c.wake();
        picked.is_none() && crate::menu::last_press_outside().is_some_and(|p| !c.holds(p))
    });
    // (The settings are written with the panel let go of.)
    let refill = || {
        with(|c| {
            if c.shelf.editing {
                let cfg = crate::config::Config::load().0;
                c.shelf_do(|b, at| b.fill_sheet(at, &cfg));
            }
        });
    };
    if let (Some(MOVE), Some(id)) = (picked, widget) {
        let mut sent = None;
        crate::edit_config(|c| {
            sent = crate::widgets::center_kind(id).map(|k| (k, super::desktop::place_of(c, k)));
            crate::widgets::move_widget(c, id, false);
        });
        super::desktop::watch_room(sent);
        // (The dock that saved it takes the file as already seen: it's told to show the widget.)
        crate::show_widgets();
        refill();
    }
    if picked == Some(CITIES) {
        // (The panel goes, and Settings come.)
        close();
        crate::settings::open_clock(&engine);
        return;
    }
    if picked == Some(DESK) {
        desktop::send_card(tile.kind, tile.size);
        refill();
    }
    if outside == Some(true) {
        close();
    } else {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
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
fn a_card_grows_with_its_words() {
    assert_eq!([0, 1, 2].map(card_h), [56.0, 56.0, 72.0]);
}
