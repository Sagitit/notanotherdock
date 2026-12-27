//! The gallery of widgets that comes up while the notification center is being edited: every
//! widget in every size, by kind or searched for, to be dragged or clicked into place.

use super::shelf::{At, extent, fade, nearer, picture, spring};
use super::*;
use crate::cards::Pen;
use crate::cards::tile::{self, Facts, Kind, SHADOW, Size};
use crate::gfx::Shard;
use crate::symbols::Symbol;

/// How large the widgets are in it.
pub(super) const SMALL: f32 = 0.68;
// DIPs.
const SIDEBAR: f32 = 212.0;
const BOTTOM: f32 = 52.0;
const EDGE: f32 = 22.0;
pub(super) const MARGIN: f32 = 16.0;
const ROUND: f32 = 28.0;
const FIND: [f32; 4] = [10.0, 14.0, 192.0, 30.0];
const GROUP_Y: f32 = 54.0;
const GROUP_H: f32 = 32.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Spot {
    Search,
    /// Everything, or one kind.
    Group(Option<Kind>),
    Show(Kind, Size),
    Done,
    /// On the sheet, but on nothing in it.
    Nothing,
}

struct Show {
    kind: Kind,
    size: Size,
    /// Its top left corner among the widgets (DIPs).
    at: (f32, f32),
    layer: SpriteVisual,
}

pub(super) struct Sheet {
    pub panel: ContainerVisual,
    /// (Kept for as long as it shows.)
    _glass: crate::gfx::Shards,
    /// The list of kinds, the search and the foot.
    frame: SpriteVisual,
    /// The widgets, cut to their part of the sheet; `body` is what scrolls.
    view: ContainerVisual,
    body: ContainerVisual,
    words: SpriteVisual,
    plus: SpriteVisual,
    shows: Vec<Show>,
    kinds: Vec<Kind>,
    /// Where it is in the window (pixels), and its size (DIPs).
    place: (f32, f32),
    size: (f32, f32),
    high: f32,
    scroll: f32,
    scroll_to: f32,
    pub group: Option<Kind>,
    pub query: String,
    lit: Option<Spot>,
    /// Said under it, after how to use it.
    pub note: Option<&'static str>,
}

/// The kinds a search or a choice of kind leaves.
fn found(kinds: &[Kind], group: Option<Kind>, query: &str) -> Vec<Kind> {
    let q = query.trim().to_lowercase();
    kinds.iter().copied().filter(|k| if q.is_empty() { group.is_none_or(|g| g == *k) } else { format!("{} {}", k.name(), k.about()).to_lowercase().contains(&q) }).collect()
}

/// Where each kind's heading and each widget goes in a gallery `wide` DIPs wide, and how tall it is.
fn arrange(kinds: &[Kind], wide: f32) -> (Vec<(Kind, f32)>, Vec<(Kind, Size, f32, f32)>, f32) {
    let (mut heads, mut shows, mut y) = (Vec::new(), Vec::new(), 4.0f32);
    for &kind in kinds {
        y += 16.0;
        heads.push((kind, y));
        y += 48.0;
        let (mut x, mut tall) = (EDGE, 0.0f32);
        for &size in kind.sizes() {
            let (w, h) = (size.dips().0 * SMALL, size.dips().1 * SMALL + 22.0);
            if x > EDGE && x + w > wide - EDGE {
                y += tall + 18.0;
                (x, tall) = (EDGE, 0.0);
            }
            shows.push((kind, size, x, y));
            x += w + 20.0;
            tall = tall.max(h);
        }
        y += tall;
    }
    (heads, shows, y + 18.0)
}

fn r(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

fn on(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn blue(dark: bool) -> crate::cards::Rgb {
    if dark { (0.04, 0.52, 1.0) } else { (0.0, 0.48, 1.0) }
}

/// Where the gallery's left side is on a screen `screen` wide, `width` wide itself, with `room`
/// left of the panel (all DIPs): in the middle, moved left only as far as the panel needs.
fn left_edge(screen: f32, room: f32, width: f32) -> f32 {
    ((screen - width) / 2.0).min(MARGIN + room - width).max(MARGIN)
}

#[test]
fn the_gallery_is_in_the_middle_unless_the_panel_is_there() {
    // A wide screen: in the middle, clear of the panel.
    assert_eq!(left_edge(2024.0, 1600.0, 1080.0), 472.0);
    // A narrower one: left only as far as it has to.
    assert_eq!(left_edge(1536.0, 1112.0, 1080.0), 48.0);
    // A portrait one, where it's as wide as the room there is.
    assert_eq!(left_edge(1080.0, 656.0, 656.0), MARGIN);
}

impl Sheet {
    /// Comes up at the bottom, in the middle of the screen, or as near it as the panel lets it.
    pub fn new(at: &At, on: &ContainerVisual) -> Result<Sheet> {
        let c = &at.gfx.compositor;
        let s = at.s;
        let room = (at.base.0 + 8.0 * s) / s - 2.0 * MARGIN;
        let size = (room.min(1080.0).max(420.0), (at.win.1 / s * 0.56).clamp(260.0, 500.0));
        let place = ((left_edge(at.win.0 / s, room, size.0) * s).round(), (at.foot.min(at.win.1 - at.under * s) - size.1 * s).round());
        let panel = c.CreateContainerVisual()?;
        let px = |w: f32, h: f32| v2((w * s).round(), (h * s).round());
        panel.SetSize(px(size.0, size.1))?;
        on.Children()?.InsertAtTop(&panel)?;
        let mut shards = crate::gfx::Shards::new(c, &panel)?;
        shards.dress(at.gfx, &crate::config::Config::load().0, s);
        let tint = if at.dark { Color { A: 168, R: 34, G: 34, B: 38 } } else { Color { A: 184, R: 246, G: 246, B: 248 } };
        // (Where it rests once it has come up: see `slide`.)
        shards.on = Some(place);
        shards.show(at.gfx, &panel, &[Shard::new(D2D_RECT_F { left: 0.0, top: 0.0, right: (size.0 * s).round(), bottom: (size.1 * s).round() }, ROUND * s, tint)]);
        let frame = c.CreateSpriteVisual()?;
        frame.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let (view, body, words, plus) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        view.SetOffset(v3(SIDEBAR * s, 0.0, 0.0))?;
        view.SetSize(px(size.0 - SIDEBAR, size.1 - BOTTOM))?;
        view.SetClip(&c.CreateInsetClip()?)?;
        view.Children()?.InsertAtTop(&body)?;
        body.Children()?.InsertAtTop(&words)?;
        plus.SetSize(v2(32.0 * s, 32.0 * s))?;
        plus.SetCenterPoint(v3(16.0 * s, 16.0 * s, 0.0))?;
        plus.SetOpacity(0.0)?;
        let kids = panel.Children()?;
        kids.InsertAtTop(&frame)?;
        kids.InsertAtTop(&view)?;
        let sheet = Sheet { panel, _glass: shards, frame, view, body, words, plus, shows: Vec::new(), kinds: Vec::new(), place, size, high: 0.0, scroll: 0.0, scroll_to: 0.0, group: None, query: String::new(), lit: None, note: None };
        let _ = sheet.panel.SetOffset(v3(place.0, at.win.1 + 30.0 * s, 0.0));
        sheet.slide(at, true);
        Ok(sheet)
    }

    /// In from below the screen, or back out.
    pub fn slide(&self, at: &At, up: bool) {
        let c = &at.gfx.compositor;
        let Ok(v) = self.panel.cast::<Visual>() else { return };
        let y = if up { self.place.1 } else { self.place.1 + 60.0 * at.s };
        if up && !crate::motion::reduced() {
            let _ = self.panel.SetOffset(v3(self.place.0, self.place.1 + self.size.1 * at.s * 0.5, 0.0));
        }
        if up {
            let _ = v.SetOpacity(0.0);
        }
        spring(c, &v, "Offset", v3(self.place.0, y, 0.0));
        fade(c, &v, if up { 1.0 } else { 0.0 }, if up { 160 } else { super::shelf::LEAVE_MS - 60 });
    }

    /// Draws what there is to choose from: all of it anew.
    pub fn fill(&mut self, at: &At, facts: &Facts, kinds: &[Kind], plus: Option<CompositionSurfaceBrush>) -> Result<()> {
        let (c, s) = (&at.gfx.compositor, at.s);
        self.kinds = kinds.to_vec();
        let wide = self.size.0 - SIDEBAR;
        let showing = found(kinds, self.group, &self.query);
        let (heads, places, high) = arrange(&showing, wide);
        let high = high.max(self.size.1 - BOTTOM);
        let words = picture(at, s, [wide, high, 0.0], |pen| {
            for (kind, y) in &heads {
                pen.text(kind.name(), r(EDGE, *y, wide - 2.0 * EDGE, 20.0), 15.0, 650, -1, pen.ink(), 0.95)?;
                pen.text(kind.about(), r(EDGE, y + 19.0, wide - 2.0 * EDGE, 18.0), 13.0, 400, -1, pen.ink(), 0.6)?;
            }
            for (_, size, x, y) in &places {
                let (w, h) = size.dips();
                pen.text(size.name(), r(*x, y + h * SMALL + 6.0, w * SMALL, 16.0), 12.0, 400, 0, pen.ink(), 0.7)?;
            }
            if heads.is_empty() {
                pen.text(crate::lang::t("No widgets found"), r(EDGE, 20.0, wide - 2.0 * EDGE, 20.0), 15.0, 650, -1, pen.ink(), 0.95)?;
                pen.text(crate::lang::t("Try calendar, clock, weather, stocks or batteries."), r(EDGE, 39.0, wide - 2.0 * EDGE, 18.0), 13.0, 400, -1, pen.ink(), 0.6)?;
            }
            Ok(())
        })?;
        self.words.SetBrush(&words)?;
        self.words.SetSize(v2((wide * s).ceil(), (high * s).ceil()))?;
        let kids = self.body.Children()?;
        kids.RemoveAll()?;
        kids.InsertAtTop(&self.words)?;
        self.shows.clear();
        for (kind, size, x, y) in places {
            let (w, h) = size.dips();
            let layer = c.CreateSpriteVisual()?;
            layer.SetBrush(&picture(at, s * SMALL, [w, h, SHADOW], |pen| tile::draw(pen, facts, kind, size, true, at.glass))?)?;
            let k = SMALL * s;
            let (wide, high, room) = extent(k, [w, h, SHADOW]);
            layer.SetSize(v2(wide, high))?;
            layer.SetOffset(v3((x * s).round() - room, (y * s).round() - room, 0.0))?;
            layer.SetCenterPoint(v3(wide / 2.0, high / 2.0, 0.0))?;
            kids.InsertAtTop(&layer)?;
            self.shows.push(Show { kind, size, at: (x, y), layer });
        }
        if let Some(b) = plus {
            self.plus.SetBrush(&b)?;
        }
        self.plus.SetOpacity(0.0)?;
        kids.InsertAtTop(&self.plus)?;
        self.high = high;
        (self.scroll, self.scroll_to, self.lit) = (0.0, 0.0, None);
        self.body.SetOffset(v3(0.0, 0.0, 0.0))?;
        fade(c, &self.view.cast()?, 1.0, 1);
        self.draw_frame(at)
    }

    fn draw_frame(&self, at: &At) -> Result<()> {
        let (w, h) = self.size;
        let brush = picture(at, at.s, [w, h, 0.0], |pen: &Pen| {
            let ink = pen.ink();
            let b = |a: f32| -> Result<ID2D1Brush> { pen.brush(ink, a)?.cast() };
            let line = 1.0 / pen.s;
            pen.fill(r(SIDEBAR, 0.0, line, h - BOTTOM), 0.0, &b(0.12)?);
            pen.fill(r(0.0, h - BOTTOM, w, line), 0.0, &b(0.12)?);
            // The search.
            pen.fill(r(FIND[0], FIND[1], FIND[2], FIND[3]), 15.0, &b(0.08)?);
            pen.symbol(Symbol::Search, r(18.0, FIND[1], 18.0, FIND[3]), 14.0, ink, 0.55)?;
            let field = r(40.0, FIND[1], FIND[2] - 40.0, FIND[3]);
            if self.query.is_empty() {
                pen.text(crate::lang::t("Search widgets"), field, 13.0, 400, -1, ink, 0.45)?;
            } else {
                pen.text(&self.query, field, 13.0, 400, -1, ink, 0.95)?;
            }
            let caret = 40.0 + if self.query.is_empty() { -1.0 } else { (pen.width(&self.query, 13.0, 400)? + 1.0).min(FIND[2] - 40.0) };
            pen.fill(r(caret, FIND[1] + 7.5, 1.2, 15.0), 0.0, &pen.brush(blue(pen.dark), 1.0)?.cast()?);
            // The kinds.
            for (i, group) in std::iter::once(None).chain(self.kinds.iter().copied().map(Some)).enumerate() {
                let y = GROUP_Y + i as f32 * GROUP_H;
                let chosen = self.query.is_empty() && self.group == group;
                if chosen {
                    pen.fill(r(10.0, y, 192.0, GROUP_H), 9.0, &pen.brush(blue(pen.dark), 1.0)?.cast()?);
                } else if self.lit == Some(Spot::Group(group)) {
                    pen.fill(r(10.0, y, 192.0, GROUP_H), 9.0, &b(0.07)?);
                }
                let (name, (sign, color)) = group.map_or((crate::lang::t("All Widgets"), (Symbol::Plus, (0.54, 0.52, 0.5))), |k| (k.name(), k.symbol()));
                pen.fill(r(18.0, y + 6.0, 20.0, 20.0), 5.5, &pen.brush(color, 1.0)?.cast()?);
                let white = (1.0, 1.0, 1.0);
                if group.is_none() {
                    // Four widgets together.
                    for (l, t, w) in [(4.0, 4.0, 5.3), (10.7, 4.0, 5.3), (4.0, 10.7, 12.0)] {
                        pen.fill(r(18.0 + l, y + 6.0 + t, w, 5.3), 1.6, &pen.brush(white, 1.0)?.cast()?);
                    }
                } else {
                    pen.symbol(sign, r(18.0, y + 6.0, 20.0, 20.0), 14.0, white, 1.0)?;
                }
                pen.text(name, r(47.0, y, 150.0, GROUP_H), 13.0, 500, -1, if chosen { white } else { ink }, 0.95)?;
            }
            // The foot.
            let how = crate::lang::t("Drag a widget to where you want it, or click it to add it at the end.");
            let foot = self.note.map_or_else(|| how.to_string(), |note| format!("{how} {note}"));
            pen.text(&foot, r(20.0, h - BOTTOM, w - 130.0, BOTTOM), 13.0, 400, -1, ink, 0.6)?;
            let d = self.done();
            pen.fill(r(d[0], d[1], d[2], d[3]), 15.0, &pen.brush(blue(pen.dark), if self.lit == Some(Spot::Done) { 0.85 } else { 1.0 })?.cast()?);
            pen.text(crate::lang::t("Done"), r(d[0], d[1], d[2], d[3]), 13.0, 600, 0, (1.0, 1.0, 1.0), 1.0)
        })?;
        self.frame.SetBrush(&brush)
    }

    fn done(&self) -> [f32; 4] {
        [self.size.0 - 14.0 - 70.0, self.size.1 - BOTTOM + 11.0, 70.0, 30.0]
    }

    /// What's at a spot in the window (None: not on the sheet).
    pub fn spot(&self, at: &At, x: f32, y: f32) -> Option<Spot> {
        let (x, y) = ((x - self.place.0) / at.s, (y - self.place.1) / at.s);
        if !on([0.0, 0.0, self.size.0, self.size.1], x, y) {
            return None;
        }
        if on(self.done(), x, y) {
            return Some(Spot::Done);
        }
        if x < SIDEBAR {
            if on(FIND, x, y) {
                return Some(Spot::Search);
            }
            let i = ((y - GROUP_Y) / GROUP_H).floor();
            let groups = self.kinds.len() + 1;
            return Some(if (0.0..groups as f32).contains(&i) { Spot::Group((i as usize).checked_sub(1).map(|k| self.kinds[k])) } else { Spot::Nothing });
        }
        if y >= self.size.1 - BOTTOM {
            return Some(Spot::Nothing);
        }
        let (u, v) = (x - SIDEBAR, y + self.scroll);
        Some(self.shows.iter().find(|w| {
            let (sw, sh) = w.size.dips();
            on([w.at.0 - 6.0, w.at.1 - 6.0, sw * SMALL + 6.0, sh * SMALL + 28.0], u, v)
        }).map_or(Spot::Nothing, |w| Spot::Show(w.kind, w.size)))
    }

    /// Everything in it that can be pressed, where it is in the window (pixels) and what it's
    /// called, in reading order. (Widgets scrolled out of sight are there too.)
    pub fn spots(&self, at: &At) -> Vec<(Spot, D2D_RECT_F, String)> {
        let px = |b: [f32; 4]| r(self.place.0 + b[0] * at.s, self.place.1 + b[1] * at.s, b[2] * at.s, b[3] * at.s);
        let search = if self.query.is_empty() { crate::lang::t(crate::a11y::words::SEARCH).into() } else { self.query.clone() };
        let mut all = vec![(Spot::Search, px(FIND), search)];
        for i in 0..=self.kinds.len() {
            let kind = i.checked_sub(1).map(|k| self.kinds[k]);
            let name = kind.map_or(crate::lang::t(crate::a11y::words::ALL_WIDGETS), |k| k.name());
            all.push((Spot::Group(kind), px([10.0, GROUP_Y + i as f32 * GROUP_H, SIDEBAR - 20.0, GROUP_H]), name.into()));
        }
        all.extend(self.shows.iter().map(|w| {
            let (wide, high) = w.size.dips();
            let place = [SIDEBAR + w.at.0, w.at.1 - self.scroll, wide * SMALL, high * SMALL];
            (Spot::Show(w.kind, w.size), px(place), crate::a11y::words::add(&format!("{}, {}", w.kind.name(), w.size.name())))
        }));
        all.push((Spot::Done, px(self.done()), crate::lang::t(crate::a11y::words::DONE).into()));
        all
    }

    /// Scrolls so that the widget for `kind` in `size` can be seen.
    pub fn reveal_show(&mut self, kind: Kind, size: Size) {
        if let Some(w) = self.shows.iter().find(|w| (w.kind, w.size) == (kind, size)) {
            let (top, bottom) = (w.at.1 - 8.0, w.at.1 + w.size.dips().1 * SMALL + 30.0);
            let room = self.size.1 - BOTTOM;
            self.scroll_to = self.scroll_to.max(bottom - room).min(top).max(0.0);
        }
    }

    /// Where a widget in it is in the window (pixels).
    pub fn place(&self, at: &At, kind: Kind, size: Size) -> Option<(f32, f32)> {
        let w = self.shows.iter().find(|w| (w.kind, w.size) == (kind, size))?;
        Some((self.place.0 + (SIDEBAR + w.at.0) * at.s, self.place.1 + (w.at.1 - self.scroll) * at.s))
    }

    /// The mouse is on `spot` now.
    pub fn light(&mut self, at: &At, spot: Option<Spot>) {
        if spot == self.lit {
            return;
        }
        let was = std::mem::replace(&mut self.lit, spot);
        let c = &at.gfx.compositor;
        for w in &self.shows {
            let me = Some(Spot::Show(w.kind, w.size));
            if let (true, Ok(v)) = (was == me || spot == me, w.layer.cast::<Visual>()) {
                let k = if spot == me { 1.025 } else { 1.0 };
                spring(c, &v, "Scale", v3(k, k, 1.0));
            }
            if spot == me {
                let _ = self.plus.SetOffset(v3((w.at.0 - 11.0) * at.s, (w.at.1 - 11.0) * at.s, 0.0));
            }
        }
        if let Ok(v) = self.plus.cast::<Visual>() {
            fade(c, &v, if matches!(spot, Some(Spot::Show(..))) { 1.0 } else { 0.0 }, 130);
        }
        let marked = |s: Option<Spot>| matches!(s, Some(Spot::Group(_) | Spot::Done));
        if marked(was) || marked(spot) {
            let _ = self.draw_frame(at);
        }
    }

    pub fn wheel(&mut self, by: f32) {
        self.scroll_to = (self.scroll_to + by).clamp(0.0, (self.high - (self.size.1 - BOTTOM)).max(0.0));
    }

    /// One frame of its scrolling. True while it's on its way.
    pub fn tick(&mut self, at: &At, dt: f32) -> bool {
        let left = self.scroll_to - self.scroll;
        if left == 0.0 {
            return false;
        }
        self.scroll = if left.abs() < 0.3 || crate::motion::reduced() { self.scroll_to } else { self.scroll + left * nearer(dt) };
        let _ = self.body.SetOffset(v3(0.0, -self.scroll * at.s, 0.0));
        true
    }

    /// A character typed: it's searched for. True if that changed anything.
    pub fn typed(&mut self, c: char) -> bool {
        match c {
            '\u{8}' => self.query.pop().is_some(),
            c if !c.is_control() && self.query.chars().count() < 40 => {
                self.query.push(c);
                true
            }
            _ => false,
        }
    }
}

#[test]
fn the_gallery_wraps_and_never_overlaps() {
    for wide in [420.0, 700.0, 868.0] {
        let (heads, shows, high) = arrange(&Kind::ALL, wide);
        assert_eq!((heads.len(), shows.len()), (Kind::ALL.len(), Kind::ALL.iter().map(|k| k.sizes().len()).sum()));
        let boxes: Vec<_> = shows.iter().map(|(_, s, x, y)| [*x, *y, s.dips().0 * SMALL, s.dips().1 * SMALL + 22.0]).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] >= EDGE && a[0] + a[2] <= wide - EDGE + 0.1 && a[1] + a[3] <= high, "{wide} {a:?}");
            assert!(boxes[..i].iter().all(|b| a[0] >= b[0] + b[2] || b[0] >= a[0] + a[2] || a[1] >= b[1] + b[3] || b[1] >= a[1] + a[3]));
        }
    }
}

#[test]
fn searching_looks_at_names_and_what_they_do() {
    assert_eq!(found(&Kind::ALL, None, ""), Kind::ALL);
    assert_eq!(found(&Kind::ALL, Some(Kind::Clock), " "), [Kind::Clock]);
    assert_eq!(found(&Kind::ALL, Some(Kind::Clock), "STOCK"), [Kind::Stocks]);
    assert_eq!(found(&Kind::ALL, None, "cities"), [Kind::Clock]);
    assert!(found(&[Kind::Clock], None, "weather").is_empty());
}
