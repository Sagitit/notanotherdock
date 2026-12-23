//! How Quick Settings looks while the dock is liquid glass: a grid of round glass buttons, the
//! first two as wide ones with their name and state beside what's playing, thick sliders on
//! cards of their own, and a small row of buttons at the bottom. (The other glass types keep the
//! Windows 11 look, drawn in `quick.rs`.)

use super::*;
use crate::power::Mode;
use crate::symbols::{self, Symbol};

/// Layout, in DIPs: a grid of round cells, four across.
pub(super) const W: f32 = 324.0;
pub(super) const CELL: f32 = 64.0;
const GAP: f32 = 12.0;
pub(super) const STEP: f32 = CELL + GAP;
/// The first cells are wide: two cells and the gap between them.
const WIDE: usize = 2;
const WIDE_W: f32 = CELL * 2.0 + GAP;
/// While choosing, the buttons you can add have their names below them.
const NAME_H: f32 = 18.0;
pub(super) const CARD_H: f32 = 66.0;
pub(super) const CARD_STEP: f32 = CARD_H + GAP;
pub(super) const FOOT_H: f32 = 48.0;
const CARD_ROUND: f32 = 24.0;
const BAR_H: f32 = 26.0;

/// How many rows of the grid `n` buttons take. What's playing always has the first two.
pub(super) fn rows(n: usize) -> f32 {
    (WIDE + n.saturating_sub(WIDE).div_ceil(4)) as f32
}

/// How tall the buttons you can add are, all together.
pub(super) fn spare_rows(n: usize) -> f32 {
    n.div_ceil(4) as f32 * (STEP + NAME_H)
}

fn at(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

/// Button `i`, counted from the first one shown.
pub(super) fn tile(i: usize) -> D2D_RECT_F {
    if i < WIDE {
        return at(SIDE, TILE_Y + i as f32 * STEP, WIDE_W, CELL);
    }
    let k = i - WIDE;
    at(SIDE + (k % 4) as f32 * STEP, TILE_Y + (WIDE + k / 4) as f32 * STEP, CELL, CELL)
}

pub(super) fn spare(i: usize, top: f32) -> D2D_RECT_F {
    at(SIDE + (i % 4) as f32 * STEP, top + (i / 4) as f32 * (STEP + NAME_H), CELL, CELL)
}

/// What's playing: beside the wide buttons.
pub(super) fn playing() -> D2D_RECT_F {
    at(SIDE + 2.0 * STEP, TILE_Y, WIDE_W, CELL + STEP)
}

/// Its buttons: previous, play or pause, next.
pub(super) fn play_button(i: usize) -> D2D_RECT_F {
    let card = playing();
    let w = (WIDE_W - 16.0) / 3.0;
    at(card.left + 8.0 + i as f32 * w, card.bottom - 46.0, w, 38.0)
}

/// Slider `i`'s card, with the first one's top at `top`.
pub(super) fn card(i: usize, top: f32) -> D2D_RECT_F {
    at(SIDE, top + i as f32 * CARD_STEP, W - SIDE * 2.0, CARD_H)
}

/// The slider on `card` (`more`: there's a button beside it), and that button.
pub(super) fn bar(card: D2D_RECT_F, more: bool) -> (D2D_RECT_F, D2D_RECT_F) {
    let (l, r, t) = (card.left + 14.0, card.right - 14.0, card.top + 29.0);
    let right = if more { r - BAR_H - 10.0 } else { r };
    (at(l, t, right - l, BAR_H), at(r - BAR_H, t, BAR_H, BAR_H))
}

/// The bottom row, centred: the battery (if there's one), choosing buttons, settings, power.
pub(super) fn foot(which: Hit, top: f32, battery: bool) -> D2D_RECT_F {
    const H: f32 = 30.0;
    let b = if battery { 72.0 } else { 0.0 };
    let all = b + 108.0 + 8.0 + H + 8.0 + H;
    let x = (W - all) / 2.0;
    let (l, w) = match which {
        Hit::Battery => (x, 64.0),
        Hit::Edit => (x + b, 108.0),
        Hit::Settings => (x + b + 116.0, H),
        _ => (x + b + 116.0 + H + 8.0, H),
    };
    at(l, top + 2.0, w, H)
}

fn symbol(tile: Tile) -> Option<Symbol> {
    Some(match tile {
        Tile::Wifi => Symbol::Wifi,
        Tile::Bluetooth => Symbol::Bluetooth,
        Tile::Mute => Symbol::Muted,
        Tile::Hdr => return None,
        Tile::PowerMode => Symbol::Bolt,
        Tile::DarkMode => Symbol::Contrast,
        Tile::NightLight => Symbol::Night,
        Tile::Snip => Symbol::Snip,
        Tile::Project => Symbol::Display,
        Tile::Cast => Symbol::Cast,
        Tile::Accessibility => Symbol::Person,
        Tile::LiveCaptions => Symbol::Captions,
    })
}

/// A button's own colour while it's on.
fn color(tile: Tile) -> u32 {
    match tile {
        Tile::Wifi | Tile::Bluetooth | Tile::Project | Tile::Cast | Tile::Accessibility | Tile::LiveCaptions => 0x0A7AFF,
        Tile::Mute => 0xFF3B30,
        Tile::PowerMode | Tile::NightLight => 0xFF9500,
        Tile::DarkMode | Tile::Snip | Tile::Hdr => 0x1C1C1E,
    }
}

/// Each power mode has its own symbol and colour: the round button has no name line, so these
/// are how it shows which one is chosen.
fn mode_look(mode: Mode) -> (Symbol, u32) {
    match mode {
        Mode::Efficiency => (Symbol::Leaf, 0x34C759),
        Mode::Balanced => (Symbol::Gauge, 0x0A7AFF),
        Mode::Performance => (Symbol::Bolt, 0xFF9500),
    }
}

fn hex(c: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

fn grown(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

struct Pen<'a> {
    ctx: &'a ID2D1DeviceContext,
    write: &'a IDWriteFactory,
    s: f32,
    dark: bool,
}

#[derive(Clone, Copy)]
struct Type {
    size: f32,
    bold: bool,
    centred: bool,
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
        let round = round.min((r.bottom - r.top) / 2.0).min((r.right - r.left) / 2.0);
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c)?) };
        Ok(())
    }

    /// A piece of glass a little brighter than the panel, with a fine light along its edge.
    fn glass(&self, r: D2D_RECT_F, round: f32, hovered: bool, held: bool) -> Result<()> {
        // (In the light theme thin too, or the cards turn the panel into a white sheet.)
        let (rest, lit, down) = if self.dark { (0.13, 0.2, 0.08) } else { (0.26, 0.4, 0.18) };
        self.fill(r, round, hex(0xFFFFFF, if held { down } else if hovered { lit } else { rest }))?;
        let r = grown(r, -0.5);
        let round = round.min((r.bottom - r.top) / 2.0);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(hex(0xFFFFFF, if self.dark { 0.12 } else { 0.55 }))?, 1.0, None) };
        Ok(())
    }

    fn symbol(&self, symbol: Symbol, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F) -> Result<()> {
        symbols::draw(self.ctx, symbol, r, size * self.s, &self.brush(c)?.cast()?)
    }

    fn text(&self, t: &str, r: D2D_RECT_F, look: Type, c: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let weight = if look.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let fmt = self.write.CreateTextFormat(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, look.size * self.s, w!("en-us"))?;
            fmt.SetTextAlignment(if look.centred { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let sign = self.write.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(&cut, &sign)?;
            let wide: Vec<u16> = t.encode_utf16().collect();
            self.ctx.DrawText(&wide, &fmt, &r, &self.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }
}

const NAME: Type = Type { size: 13.0, bold: true, centred: false };
const DETAIL: Type = Type { size: 12.0, bold: false, centred: false };
const SMALL: Type = Type { size: 11.0, bold: false, centred: true };

impl Quick {
    /// A button's name, what it says about itself, and whether it's on (None: there's no such
    /// thing here).
    fn about(&self, tile: Tile, l: &Live) -> (String, String, Option<bool>) {
        let name = tile.label().to_string();
        let say = |on: Option<bool>| match on {
            Some(true) => "On".to_string(),
            Some(false) => "Off".to_string(),
            None => "Not found".to_string(),
        };
        match tile {
            // On a cable, that's how you're online, whatever Wi-Fi does.
            Tile::Wifi if l.network == "Ethernet" && l.wifi != Some(true) => (l.network.clone(), "Connected".into(), Some(true)),
            Tile::Wifi => (name, if l.wifi == Some(true) && !l.network.is_empty() { l.network.clone() } else { say(l.wifi) }, l.wifi),
            Tile::Bluetooth => {
                let detail = match (l.bluetooth, l.paired.as_slice()) {
                    (Some(true), [one]) => one.clone(),
                    (Some(true), [_, _, ..]) => format!("{} devices", l.paired.len()),
                    (on, _) => say(on),
                };
                (name, detail, l.bluetooth)
            }
            Tile::Mute => {
                let on = self.volume.map(|(_, m)| m);
                (name, say(on), on)
            }
            Tile::Hdr => (name, say(self.hdr), self.hdr),
            Tile::PowerMode => match self.power_mode {
                Some(p) => (name, p.mode.short_label().into(), Some(true)),
                None => (name, say(None), None),
            },
            Tile::DarkMode => {
                let on = Some(crate::tiles::dark_mode());
                (name, say(on), on)
            }
            _ => (name, "Open".into(), Some(false)),
        }
    }

    /// Draws one button in `r`. `t`: how far into choosing buttons (they lose their colour).
    #[allow(clippy::too_many_arguments)]
    fn soft_tile(&self, pen: &Pen, tile: Tile, r: D2D_RECT_F, hit: Hit, l: &Live, t: f32, spare: bool) -> Result<()> {
        let s = self.s;
        let (name, detail, state) = self.about(tile, l);
        let (hovered, held) = (self.hover == Some(hit), self.pressed == Some(hit));
        let on = state == Some(true) && t < 0.5 && !spare;
        let dim = if spare { 0.75 } else if state.is_none() { 0.4 } else { 0.9 };
        let mode = self.power_mode.filter(|_| tile == Tile::PowerMode).map(|p| p.mode);
        let (shape, hue) = match mode.map(mode_look) {
            Some((shape, hue)) => (Some(shape), hue),
            None => (symbol(tile), color(tile)),
        };
        let sign = |r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F| match shape {
            Some(_) if tile == Tile::Wifi && l.network == "Ethernet" && l.wifi != Some(true) => pen.symbol(Symbol::Wired, r, size, c),
            Some(_) if tile == Tile::Wifi && l.wifi == Some(false) => pen.symbol(Symbol::WifiOff, r, size, c),
            Some(symbol) => pen.symbol(symbol, r, size, c),
            // HDR has no symbol: the word itself.
            None => pen.text("HDR", r, Type { size: size * 0.6, bold: true, centred: true }, c),
        };
        let h = r.bottom - r.top;
        // Gliding between a wide place and a round one, it's drawn as what it's nearer to.
        if r.right - r.left > h * 1.55 {
            pen.glass(r, h, hovered, held)?;
            let dot = D2D_RECT_F { left: r.left + 11.0 * s, top: r.top + 11.0 * s, right: r.left + h - 11.0 * s, bottom: r.bottom - 11.0 * s };
            pen.fill(dot, h, if on { hex(if hue == 0x1C1C1E { 0x0A7AFF } else { hue }, 1.0) } else { pen.ink(0.12) })?;
            sign(dot, 23.0, if on { hex(0xFFFFFF, 1.0) } else { pen.ink(dim) })?;
            let (x, cy) = (dot.right + 9.0 * s, (r.top + r.bottom) / 2.0);
            let right = r.right - 12.0 * s;
            pen.text(&name, D2D_RECT_F { left: x, top: cy - 17.0 * s, right, bottom: cy }, NAME, pen.ink(0.92))?;
            pen.text(&detail, D2D_RECT_F { left: x, top: cy, right, bottom: cy + 16.0 * s }, DETAIL, pen.ink(0.6))
        } else {
            if on {
                pen.fill(r, h, hex(0xFFFFFF, if held { 0.78 } else if hovered { 1.0 } else { 0.95 }))?;
            } else {
                pen.glass(r, h, hovered, held)?;
            }
            let c = if on { hex(hue, 1.0) } else { pen.ink(dim) };
            match mode.filter(|_| !spare && t < 0.5) {
                // The mode's name too, small, under its symbol.
                Some(mode) => {
                    sign(D2D_RECT_F { top: r.top + 4.0 * s, bottom: r.top + 40.0 * s, ..r }, 22.0, c)?;
                    let word = D2D_RECT_F { left: r.left + 2.0 * s, right: r.right - 2.0 * s, top: r.top + 37.0 * s, bottom: r.top + 51.0 * s };
                    pen.text(mode.short_label(), word, Type { size: 9.0, bold: true, centred: true }, c)
                }
                None => sign(r, 27.0, c),
            }
        }
    }

    fn soft_playing(&self, pen: &Pen) -> Result<()> {
        let s = self.s;
        let card = self.scaled(playing());
        pen.glass(card, CARD_ROUND * s, self.hover == Some(Hit::Playing), self.pressed == Some(Hit::Playing))?;
        let now = self.now.as_ref();
        let art = D2D_RECT_F { left: card.left + 14.0 * s, top: card.top + 13.0 * s, right: card.left + 54.0 * s, bottom: card.top + 53.0 * s };
        match now.and_then(|n| n.art.as_ref().or(n.app_icon.as_ref())) {
            Some(pic) => crate::menu::picture(pen.ctx, pic, art.left, art.top, art.right - art.left, 9.0 * s)?,
            None => {
                pen.fill(art, 9.0 * s, pen.ink(0.1))?;
                pen.symbol(Symbol::Music, art, 22.0, pen.ink(0.45))?;
            }
        }
        let line = |top: f32, h: f32| D2D_RECT_F { left: card.left + 14.0 * s, top: card.top + top * s, right: card.right - 12.0 * s, bottom: card.top + (top + h) * s };
        match now {
            Some(n) => {
                pen.text(&n.title, line(58.0, 17.0), NAME, pen.ink(0.92))?;
                pen.text(&n.artist, line(74.0, 16.0), DETAIL, pen.ink(0.6))?;
            }
            None => pen.text("Not playing", line(62.0, 20.0), NAME, pen.ink(0.6))?,
        }
        let playing = now.is_some_and(|n| n.playing);
        let can = now.map_or([false; 3], |n| [n.can_prev, n.can_toggle, n.can_next]);
        for (i, sign) in [Symbol::Back, if playing { Symbol::Pause } else { Symbol::Play }, Symbol::Forward].into_iter().enumerate() {
            let r = self.scaled(play_button(i));
            let hit = Hit::Media(i);
            if can[i] && self.hover == Some(hit) {
                pen.fill(grown(r, -2.0 * s), 99.0 * s, pen.ink(if self.pressed == Some(hit) { 0.16 } else { 0.08 }))?;
            }
            pen.symbol(sign, r, if i == 1 { 25.0 } else { 22.0 }, pen.ink(if can[i] { 0.9 } else { 0.28 }))?;
        }
        Ok(())
    }

    fn soft_slider(&self, pen: &Pen, i: usize, sl: Slider) -> Result<()> {
        let s = self.s;
        let card = self.scaled(card(i, self.sliders_y()));
        pen.glass(card, CARD_ROUND * s, false, false)?;
        let v = self.value(sl);
        let muted = match sl {
            Slider::Volume => self.volume.is_some_and(|(_, m)| m),
            Slider::Mic => self.mic.is_some_and(|(_, m)| m),
            Slider::Brightness(_) => false,
        };
        let title = match sl {
            // With more than one display, a number says which one (left to right).
            Slider::Brightness(_) => display_title(&self.sliders, sl),
            Slider::Volume => "Sound".into(),
            Slider::Mic => "Microphone".into(),
        };
        let head = D2D_RECT_F { left: card.left + 15.0 * s, top: card.top + 7.0 * s, right: card.right - 15.0 * s, bottom: card.top + 26.0 * s };
        pen.text(&title, head, NAME, pen.ink(0.92))?;
        let bar = self.capsule(sl);
        let h = bar.bottom - bar.top;
        if self.sliding == Some(sl) || self.hover == Some(Hit::Track(sl)) {
            // How much, while you're at it.
            pen.text(&format!("{} %", (v * 100.0).round()), D2D_RECT_F { left: bar.right - 44.0 * s, right: bar.right, ..head }, Type { centred: true, ..DETAIL }, pen.ink(0.6))?;
        }
        pen.fill(bar, h, hex(0x000000, if pen.dark { 0.3 } else { 0.16 }))?;
        let end = bar.left + h + (bar.right - bar.left - h) * v;
        for (grow, a) in [(1.6, 0.05), (0.8, 0.08)] {
            pen.fill(D2D_RECT_F { right: (end + grow * s).min(bar.right), ..bar }, h, hex(0x000000, a))?;
        }
        pen.fill(D2D_RECT_F { right: end, ..bar }, h, if muted { hex(0xC7C9D1, 1.0) } else { hex(0xFFFFFF, 1.0) })?;
        let sign = match sl {
            Slider::Brightness(_) => Symbol::Sun,
            Slider::Mic if muted => Symbol::MicOff,
            Slider::Mic => Symbol::Mic,
            Slider::Volume if muted || v <= 0.001 => Symbol::Muted,
            Slider::Volume if v < 0.5 => Symbol::Quiet,
            Slider::Volume => Symbol::Loud,
        };
        let icon = D2D_RECT_F { left: bar.left + 2.0 * s, right: bar.left + 2.0 * s + h, ..bar };
        let a = if self.pressed == Some(Hit::Icon(sl)) { 0.45 } else if self.hover == Some(Hit::Icon(sl)) { 0.95 } else { 0.68 };
        pen.symbol(sign, icon, 17.0, hex(0x1C1C1E, a))?;
        if self.devices_for(sl) {
            let hit = Hit::Devices(sl);
            let r = self.rect(hit);
            pen.glass(r, h, self.hover == Some(hit), self.pressed == Some(hit))?;
            pen.symbol(if sl == Slider::Mic { Symbol::Mic } else { Symbol::Headphones }, r, 16.0, pen.ink(0.85))?;
        }
        Ok(())
    }

    fn soft_foot(&self, pen: &Pen, t: f32) -> Result<()> {
        let s = self.s;
        let button = |hit: Hit| -> Result<D2D_RECT_F> {
            let r = self.rect(hit);
            pen.glass(r, 99.0 * s, self.hover == Some(hit), self.pressed == Some(hit))?;
            Ok(r)
        };
        if let Some((pct, plugged)) = self.battery() {
            let r = button(Hit::Battery)?;
            pen.symbol(if plugged { Symbol::Charging } else { Symbol::Battery }, D2D_RECT_F { right: r.left + 28.0 * s, left: r.left + 4.0 * s, ..r }, 18.0, pen.ink(0.85))?;
            pen.text(&format!("{pct}%"), D2D_RECT_F { left: r.left + 29.0 * s, right: r.right - 4.0 * s, ..r }, DETAIL, pen.ink(0.9))?;
        }
        let r = button(Hit::Edit)?;
        let look = Type { size: 12.5, bold: true, centred: true };
        let words = |t: &str, a: f32| if a > 0.0 { pen.text(t, r, look, pen.ink(0.9 * a)) } else { Ok(()) };
        words("Edit Controls", (1.0 - t * 2.0).max(0.0))?;
        words("Done", (t * 2.0 - 1.0).max(0.0))?;
        pen.symbol(Symbol::Gear, button(Hit::Settings)?, 17.0, pen.ink(0.9))?;
        pen.symbol(Symbol::Power, button(Hit::Power)?, 17.0, pen.ink(0.9))
    }

    /// Draws the whole panel. `et`: how far into choosing buttons; `in_add` draws what belongs to
    /// the "Add" part, as far as that has opened.
    pub(super) fn paint_soft(&self, ctx: &ID2D1DeviceContext, dark: bool, et: f32, in_add: &dyn Fn(&mut dyn FnMut() -> Result<()>) -> Result<()>) -> Result<()> {
        let s = self.s;
        let l = live();
        let pen = Pen { ctx, write: &self.dwrite, s, dark };
        self.soft_playing(&pen)?;
        let mut cells: Vec<(Hit, Tile)> = self.visible_tiles().map(|(i, tile)| (Hit::Tile(i), tile)).collect();
        if et > 0.0 {
            let spares = self.spares();
            cells.extend(spares.iter().enumerate().map(|(i, &t)| (Hit::Spare(i), t)));
            let top = self.add_y();
            in_add(&mut || {
                let title = if spares.is_empty() { "Every control is shown" } else { "Add a control" };
                pen.text(title, D2D_RECT_F { left: (SIDE + 2.0) * s, top: top + 2.0 * s, right: (W - SIDE) * s, bottom: top + (ADD_H - 4.0) * s }, NAME, pen.ink(0.6))
            })?;
        }
        let rects = self.tile_rects();
        let dragged = self.drag.filter(|d| d.started);
        cells.sort_by_key(|(_, t)| dragged.is_some_and(|d| d.tile == *t));
        // (A little past full size, then back.)
        let pop = et * (1.0 + 0.6 * (std::f32::consts::PI * et).sin());
        for (hit, tile) in cells {
            let spare = matches!(hit, Hit::Spare(_));
            let lifted = dragged.filter(|d| d.tile == tile);
            let r = match lifted {
                Some(d) => grown(self.drag_rect(&d), 2.0 * s),
                None => rects.iter().find(|x| x.0 == tile).map_or_else(|| self.rect(hit), |x| x.1),
            };
            let mut draw = || -> Result<()> {
                if lifted.is_some() {
                    let down = D2D_RECT_F { top: r.top + 4.0 * s, bottom: r.bottom + 4.0 * s, ..r };
                    pen.fill(grown(down, s), 99.0 * s, hex(0x000000, 0.25))?;
                    // Solid underneath, so what it passes over doesn't show through.
                    pen.fill(r, 99.0 * s, hex(if dark { 0x3A3B40 } else { 0xE9EDF3 }, 0.97))?;
                }
                self.soft_tile(&pen, tile, r, hit, &l, et, spare)?;
                if spare {
                    let name = D2D_RECT_F { left: r.left - 6.0 * s, top: r.bottom + 1.0 * s, right: r.right + 6.0 * s, bottom: r.bottom + (NAME_H + 1.0) * s };
                    pen.text(tile.label(), name, SMALL, pen.ink(0.75))?;
                }
                if pop > 0.05 {
                    // A small badge: − takes the button away, + adds it.
                    let (x, y, k) = (r.left + 8.0 * s, r.top + 8.0 * s, 9.5 * s * pop);
                    let badge = D2D_RECT_F { left: x - k, top: y - k, right: x + k, bottom: y + k };
                    pen.fill(badge, k, if spare { hex(0x34C759, 1.0) } else { hex(0x8E8E93, 1.0) })?;
                    pen.symbol(if spare { Symbol::Plus } else { Symbol::Minus }, badge, 12.0 * pop, hex(0xFFFFFF, 1.0))?;
                }
                Ok(())
            };
            if spare { in_add(&mut draw)? } else { draw()? }
        }
        for (i, &sl) in self.sliders.iter().enumerate() {
            self.soft_slider(&pen, i, sl)?;
        }
        self.soft_foot(&pen, et)
    }

    pub(super) fn scaled(&self, r: D2D_RECT_F) -> D2D_RECT_F {
        let s = self.s;
        D2D_RECT_F { left: r.left * s, top: r.top * s, right: r.right * s, bottom: r.bottom * s }
    }
}

/// A brightness slider's name: with more than one display, a number says which one (left to
/// right, counted among the brightness sliders).
fn display_title(sliders: &[Slider], sl: Slider) -> String {
    let screens = || sliders.iter().filter(|x| matches!(x, Slider::Brightness(_)));
    match screens().position(|&x| x == sl) {
        Some(i) if screens().count() > 1 => format!("Display {}", i + 1),
        _ => "Display".into(),
    }
}

#[test]
fn displays_are_numbered_among_themselves() {
    let two = [Slider::Volume, Slider::Brightness(7), Slider::Brightness(9)];
    assert_eq!(display_title(&two, Slider::Brightness(7)), "Display 1");
    assert_eq!(display_title(&two, Slider::Brightness(9)), "Display 2");
    assert_eq!(display_title(&two[..2], Slider::Brightness(7)), "Display");
}

#[test]
fn every_power_mode_looks_different() {
    let looks = Mode::ALL.map(mode_look);
    assert!(looks[0].0 != looks[1].0 && looks[1].0 != looks[2].0 && looks[0].0 != looks[2].0);
    assert!(looks[0].1 != looks[1].1 && looks[1].1 != looks[2].1 && looks[0].1 != looks[2].1);
}

#[test]
fn the_grid_keeps_everything_apart_and_inside() {
    let apart = |a: &D2D_RECT_F, b: &D2D_RECT_F| a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
    for n in 0..=crate::tiles::ALL.len() {
        let mut all: Vec<D2D_RECT_F> = (0..n).map(tile).collect();
        all.push(playing());
        let bottom = TILE_Y + rows(n) * STEP;
        all.push(card(0, bottom));
        for (i, a) in all.iter().enumerate() {
            assert!(a.left >= SIDE - 0.1 && a.right <= W - SIDE + 0.1);
            assert!(all[i + 1..].iter().all(|b| apart(a, b)), "{n} buttons");
        }
    }
    let buttons = [0, 1, 2].map(play_button);
    assert!(buttons.iter().all(|b| b.left >= playing().left && b.right <= playing().right && b.bottom <= playing().bottom));
    for battery in [false, true] {
        let mut row = vec![foot(Hit::Edit, 0.0, battery), foot(Hit::Settings, 0.0, battery), foot(Hit::Power, 0.0, battery)];
        if battery {
            row.insert(0, foot(Hit::Battery, 0.0, battery));
        }
        assert!(row.windows(2).all(|w| w[0].right <= w[1].left) && row[0].left >= SIDE && row[row.len() - 1].right <= W - SIDE);
    }
}
