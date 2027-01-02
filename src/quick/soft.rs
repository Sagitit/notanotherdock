//! How Quick Settings looks while the dock is liquid glass: nothing behind it, only separate
//! pieces of glass floating over the screen. Round buttons and wide ones with their name and
//! state, what's playing, a slider on a card each, and a small row of buttons at the bottom. (The
//! other glass types keep the Windows 11 look, drawn in `quick.rs`.)

use crate::gfx::{Upright as _, Formats as _};
use super::*;
pub(super) use super::room::{Place, Spot, aim, close_rows, is_free, make_room, remove, resize};
use crate::gfx::Engine;
use super::fx::{self, Move};
use crate::gfx::Shard;
use crate::power::Mode;
use crate::symbols::{self, Symbol};
use crate::tiles::{Item, Size};

/// Layout, in DIPs: a grid of round cells, four across. (Beside the screen's edge the right
/// margin is a little narrower.)
const SIDE: f32 = 16.0;
const GRID: f32 = 292.0;
pub(super) const W: f32 = SIDE + GRID + 12.0;
pub(super) const TOP: f32 = 8.0;
pub(super) const CELL: f32 = 64.0;
const GAP: f32 = 12.0;
pub(super) const STEP: f32 = CELL + GAP;
/// Wide buttons take two cells and the gap between them.
const WIDE_W: f32 = CELL * 2.0 + GAP;
/// While choosing, the buttons you can add have their names below them.
const NAME_H: f32 = 18.0;
pub(super) const CARD_H: f32 = 64.0;
pub(super) const CARD_STEP: f32 = CARD_H + GAP;
pub(super) const FOOT_H: f32 = 36.0;
const PILL_H: f32 = 24.0;
/// Who used the camera or the microphone, above everything.
pub(super) const HEAD_H: f32 = PILL_H + 6.0;
const PLAY_ROUND: f32 = 31.0;
/// The corners of anything two places tall.
const TALL_ROUND: f32 = 31.0;
const CARD_ROUND: f32 = 26.0;
/// A slider's line: how thick, how far down its card, and how far beyond its ends still counts.
const LINE: f32 = 4.0;
const LINE_Y: f32 = 41.5;
const LINE_MORE: f32 = 8.0;

/// How tall the buttons you can add are, all together.
pub(super) fn spare_rows(n: usize) -> f32 {
    n.div_ceil(4) as f32 * (STEP + NAME_H)
}

fn at(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

/// The size button `i` of `n` has until you give it one: what's beside and under what's playing
/// is wide, then round ones, and a last one alone in its row is wide.
pub(super) fn default_size(i: usize, n: usize) -> Size {
    let alone = i + 1 == n && (i == 5 || (i >= 8 && i % 4 == 0));
    if i <= 2 || i == 7 || alone { Size::Medium } else { Size::Small }
}

/// Where each control goes, as (column, row), taking them in order: each in the first free place
/// that holds it. `pin`: the one being resized (its index and where it was), which stays put while
/// the others make room.
#[cfg(test)]
pub(super) fn pack(sizes: &[Size], pin: Option<(usize, usize, usize)>) -> Vec<(usize, usize)> {
    pack_kept(sizes, &[], pin)
}

/// Like [`pack`], but each control stays where it was (`wanted`) if that's still free: only
/// those in the way of another move, to the next free place down. Rows left empty close up.
pub(super) fn pack_kept(sizes: &[Size], wanted: &[Option<(usize, usize)>], pin: Option<(usize, usize, usize)>) -> Vec<(usize, usize)> {
    pack_columns::<4>(sizes, wanted, pin)
}

pub(super) fn pack_columns<const N: usize>(sizes: &[Size], wanted: &[Option<(usize, usize)>], pin: Option<(usize, usize, usize)>) -> Vec<(usize, usize)> {
    let mut used: Vec<[bool; N]> = Vec::new();
    let mut out = vec![(0, 0); sizes.len()];
    let free = |used: &[[bool; N]], (c, r): (usize, usize), (w, h): (usize, usize)| (r..r + h).all(|y| used.get(y).is_none_or(|row| !row[c..c + w].contains(&true)));
    let take = |used: &mut Vec<[bool; N]>, (c, r): (usize, usize), (w, h): (usize, usize)| {
        used.resize(used.len().max(r + h), [false; N]);
        for row in &mut used[r..r + h] {
            row[c..c + w].fill(true);
        }
    };
    let pin = pin.filter(|p| p.0 < sizes.len());
    if let Some((i, c, r)) = pin {
        let cells = sizes[i].cells();
        out[i] = (c.min(N - cells.0), r);
        take(&mut used, out[i], cells);
    }
    let pinned = |i: usize| pin.is_some_and(|p| p.0 == i);
    // First those whose own place is free, then the rest.
    let mut placed = vec![false; sizes.len()];
    for (i, size) in sizes.iter().enumerate() {
        let cells = size.cells();
        if let Some(&Some((c, r))) = wanted.get(i)
            && !pinned(i) && c + cells.0 <= N && free(&used, (c, r), cells)
        {
            out[i] = (c, r);
            placed[i] = true;
            take(&mut used, out[i], cells);
        }
    }
    for (i, size) in sizes.iter().enumerate() {
        if pinned(i) || placed[i] {
            continue;
        }
        let cells = size.cells();
        let from = wanted.get(i).copied().flatten().map_or(0, |p| p.1);
        let place = (from..).flat_map(|r| (0..=N - cells.0).map(move |c| (c, r))).find(|&p| free(&used, p, cells)).unwrap_or_default();
        out[i] = place;
        take(&mut used, place, cells);
    }
    // (A row nothing is in would only be a gap.)
    for row in (0..used.len()).rev() {
        if !used[row].contains(&true) {
            out.iter_mut().filter(|p| p.1 > row).for_each(|p| p.1 -= 1);
        }
    }
    out
}

/// A control of `size` at (column, row).
pub(super) fn cell((col, row): (usize, usize), size: Size) -> D2D_RECT_F {
    let (w, h) = size.cells();
    at(SIDE + col as f32 * STEP, TOP + row as f32 * STEP, w as f32 * STEP - GAP, h as f32 * STEP - GAP)
}

/// How far past a line (DIPs) a corner is pulled before the size changes.
const EASE: f32 = 12.0;

/// The height or width a corner passes for the next size, and how far back it goes to undo that:
/// the others make room as soon as the control reaches them, and on release it takes whichever
/// size is nearest.
pub(super) const ROOM: (f32, f32) = (CELL + GAP + 2.0, 6.0);
pub(super) const NEAREST: (f32, f32) = (CELL + STEP / 2.0 - 2.0, 0.0);

/// The size a control is pulled to: the pointer is at `p` (DIPs, in the panel), the control's
/// left and top are at `from`, in column `col`, and it's `now` big. Down is for two places tall,
/// right for two across; one in the last column, or what's playing at the side, is pulled past the
/// panel's edge.
pub(super) fn pulled(item: Item, p: (f32, f32), from: (f32, f32), col: usize, now: Size, line: (f32, f32)) -> Size {
    // A little further to change than to stay, or a hand resting on the line makes it flicker.
    let (half, ease) = line;
    let beyond = |d: f32, line: f32, was: bool, ease: f32| d > line + if was { -ease } else { ease };
    let tall = beyond(p.1 - from.1, half, matches!(now, Size::Large | Size::Wide) && !(item == Item::Playing && now == Size::Wide), ease);
    let past = |held: bool| p.0 > SIDE + GRID + if held { -6.0 } else { 4.0 };
    match item {
        Item::Tile(_) => {
            let across = if col == 3 { past(now != Size::Small) } else { beyond(p.0 - from.0, half, now != Size::Small, ease) };
            match (tall, across) {
                (true, _) => Size::Large,
                (false, true) => Size::Medium,
                (false, false) => Size::Small,
            }
        }
        Item::Playing => {
            let full = if col == 0 { beyond(p.0 - SIDE, WIDE_W + STEP, now == Size::Wide, EASE) } else { past(now == Size::Wide) };
            match (full, tall) {
                (true, _) => Size::Wide,
                (false, true) => Size::Large,
                (false, false) => Size::Medium,
            }
        }
    }
}

/// A length being pulled: free between `min` and `max`, and past them it gives only a little.
pub(super) fn give(v: f32, min: f32, max: f32, most: f32) -> f32 {
    if v < min {
        min - ((min - v) * GIVE).min(most)
    } else if v > max {
        max + ((v - max) * GIVE).min(most)
    } else {
        v
    }
}

/// How much of the pull past the smallest or largest size shows, and the most that does (DIPs).
const GIVE: f32 = 0.3;
pub(super) const GIVE_MOST: f32 = 12.0;

#[test]
fn a_pulled_corner_follows_between_the_sizes_and_resists_past_them() {
    assert_eq!(give(100.0, 64.0, 140.0, 12.0), 100.0);
    assert_eq!(give(150.0, 64.0, 140.0, 12.0), 143.0);
    assert_eq!(give(500.0, 64.0, 140.0, 12.0), 152.0);
    assert_eq!(give(54.0, 64.0, 140.0, 12.0), 61.0);
}

/// The corner you pull to resize the control in `r`.
/// The part of a control that opens its submenu rather than switching it: its name.
pub(super) fn opener(item: crate::tiles::Item, r: D2D_RECT_F, size: Size) -> D2D_RECT_F {
    if !super::sub::switches(item) {
        return D2D_RECT_F::default();
    }
    match size {
        Size::Medium => D2D_RECT_F { left: r.left + (r.bottom - r.top), ..r },
        Size::Large => D2D_RECT_F { top: (r.top + r.bottom) / 2.0, ..r },
        _ => D2D_RECT_F::default(),
    }
}

pub(super) fn grip(r: D2D_RECT_F) -> D2D_RECT_F {
    at(r.right - 22.0, r.bottom - 22.0, 28.0, 28.0)
}

pub(super) fn spare(i: usize, top: f32) -> D2D_RECT_F {
    at(SIDE + (i % 4) as f32 * STEP, top + (i / 4) as f32 * (STEP + NAME_H), CELL, CELL)
}

/// The buttons of what's playing (previous, play or pause, next), on its card `card` of `size`.
/// The smallest card only has play or pause.
pub(super) fn play_button(i: usize, card: D2D_RECT_F, size: Size) -> D2D_RECT_F {
    // (Previous, play, next in that order in a mirrored window too.)
    let i = if crate::lang::rtl() { 2 - i.min(2) } else { i };
    match size {
        Size::Small | Size::Medium => if i == 1 { at(card.right - 45.0, card.top + 14.0, 40.0, 36.0) } else { at(card.right, card.top, 0.0, 0.0) },
        Size::Large => at(card.left + 10.0 + i as f32 * 40.0, card.top + 93.0, 40.0, 36.0),
        Size::Wide => at(card.left + 146.0 + i as f32 * 42.0, card.top + 86.0, 40.0, 36.0),
    }
}

/// Slider `i`'s card, with the first one's top at `top`.
pub(super) fn card(i: usize, top: f32) -> D2D_RECT_F {
    at(SIDE, top + i as f32 * CARD_STEP, GRID, CARD_H)
}

/// The slider's line on `card` (`more`: there's a button beside it), and that button.
pub(super) fn bar(card: D2D_RECT_F, more: bool) -> (D2D_RECT_F, D2D_RECT_F) {
    let to = if more { 213.5 } else { 254.0 };
    let line = D2D_RECT_F { left: card.left + 37.0, right: card.left + to, top: card.top + LINE_Y - LINE / 2.0, bottom: card.top + LINE_Y + LINE / 2.0 };
    (line, at(card.left + 252.0, card.top + LINE_Y - 13.0, 26.0, 26.0))
}

/// The symbol in front of a slider's line.
pub(super) fn level_icon(line: D2D_RECT_F) -> D2D_RECT_F {
    at(line.left - 26.0, line.top + LINE / 2.0 - 12.0, 18.0, 24.0)
}

/// Where a click sets the slider with this line.
pub(super) fn track(line: D2D_RECT_F) -> D2D_RECT_F {
    D2D_RECT_F { left: line.left - LINE_MORE, right: line.right + LINE_MORE, top: line.top - 11.0, bottom: line.bottom + 11.0 }
}

/// The line in what [`track`] gives, both in pixels.
pub(super) fn line_in(track: D2D_RECT_F, s: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: track.left + LINE_MORE * s, right: track.right - LINE_MORE * s, top: track.top + 11.0 * s, bottom: track.bottom - 11.0 * s }
}

/// The bottom row, centred: the battery (if there's one), choosing buttons, settings, power.
pub(super) fn foot(which: Hit, top: f32, battery: bool) -> D2D_RECT_F {
    let b = if battery { 68.0 } else { 0.0 };
    // (Other languages' words are longer: as wide as there's room for.)
    let edit = if crate::lang::t("Edit Controls") == "Edit Controls" { 104.0 } else { (GRID - b - 16.0 - 2.0 * PILL_H).min(176.0) };
    let all = b + edit + 8.0 + PILL_H + 8.0 + PILL_H;
    let x = SIDE + (GRID - all) / 2.0;
    let (l, w) = match which {
        Hit::Battery => (x, 60.0),
        Hit::Edit => (x + b, edit),
        Hit::Settings => (x + b + edit + 8.0, PILL_H),
        _ => (x + b + edit + 8.0 + PILL_H + 8.0, PILL_H),
    };
    at(l, top + 4.0, w, PILL_H)
}

/// Who used the camera or the microphone just now. (It's above the rest, which starts at [`TOP`]
/// below it.)
pub(super) fn recent(used: Option<&crate::recent::Used>) -> D2D_RECT_F {
    let w = used.map_or(0.0, |u| (recent_words(u).chars().count() as f32 * 7.0 + 44.0).min(GRID));
    at(SIDE + (GRID - w) / 2.0, TOP - HEAD_H, w, PILL_H)
}

fn recent_words(used: &crate::recent::Used) -> String {
    if used.now { crate::lang::tf("{} now", &[&used.app]) } else { crate::lang::tf("{} recently", &[&used.app]) }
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

fn moved_by(r: D2D_RECT_F, x: f32, y: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

/// How round a control in `r` is (pixels): a circle or a pill, less so when two places tall.
pub(super) fn corner(r: D2D_RECT_F, s: f32) -> f32 {
    ((r.bottom - r.top) / 2.0).min(if r.bottom - r.top > (CELL + 8.0) * s { TALL_ROUND * s } else { f32::MAX })
}

fn grown(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// How much bigger a control is while it's carried.
const LIFTED: f32 = 1.05;

/// A control as it's drawn now (window pixels).
pub(super) struct Cell {
    pub(super) hit: Hit,
    pub(super) item: Item,
    pub(super) r: D2D_RECT_F,
    /// How big it is, about its middle, and how much of it shows.
    pub(super) scale: f32,
    pub(super) alpha: f32,
}

/// Draws `scale` as big, about the middle of `r`.
pub(super) fn sized(ctx: &ID2D1DeviceContext, r: D2D_RECT_F, scale: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    if scale == 1.0 {
        return draw();
    }
    let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
    let mut was = Matrix3x2::default();
    unsafe {
        ctx.GetTransform(&mut was);
        ctx.SetTransform(&(Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: cx * (1.0 - scale), M32: cy * (1.0 - scale) } * was));
    }
    let drawn = draw();
    unsafe { ctx.SetTransform(&was) };
    drawn
}

/// A control that doesn't glide to its new place: it shrinks away where it was, and comes up where
/// it goes. (Across the panel, it would pass over the others, its name over theirs.)
pub(super) struct Hop {
    pub(super) item: Item,
    from: D2D_RECT_F,
    /// It was one to add.
    spare: bool,
}

/// How much of a hop is the going.
const GOING: f32 = 0.35;
/// How big a control is as it has gone, or as it starts to come: with liquid glass, and in the
/// Windows looks, which never go past their size.
const GONE: (f32, f32) = (0.6, 0.88);

/// Who hops between two layouts (`down`: how much further down the old one was; `all`: your own
/// controls do too on to another row, not only those to add).
pub(super) fn hops(before: &[(Item, D2D_RECT_F, bool)], now: &[(Item, D2D_RECT_F, bool)], down: f32, all: bool) -> Vec<Hop> {
    // (A row counts from the first one of its kind: they may all go up or down together.)
    let first = |of: &[(Item, D2D_RECT_F, bool)], spare: bool| of.iter().filter(|x| x.2 == spare).map(|x| x.1.top).fold(f32::MAX, f32::min);
    now.iter()
        .filter_map(|&(item, to, spare)| {
            let &(_, from, was_spare) = before.iter().find(|x| x.0 == item)?;
            let down_by = (from.top - first(before, spare)) - (to.top - first(now, spare));
            let wraps = (spare || all) && down_by.abs() > 1.0 && (from.left - to.left).abs() > 1.0;
            (spare != was_spare || wraps).then_some(Hop { item, from: moved_by(from, 0.0, down), spare: was_spare })
        })
        .collect()
}

impl Hop {
    /// How it looks `t` (0 to 1) of the way: `hit` and `to` are what it is and where it ends.
    pub(super) fn cell(&self, t: f32, hit: Hit, to: D2D_RECT_F, soft: bool) -> Cell {
        let gone = if soft { GONE.0 } else { GONE.1 };
        if t < GOING {
            let k = t / GOING;
            // (Still what it was. It can't be clicked on the way.)
            let was = if self.spare { Hit::Spare(usize::MAX) } else { Hit::Tile(usize::MAX) };
            return Cell { hit: was, item: self.item, r: self.from, scale: 1.0 - (1.0 - gone) * k, alpha: (1.0 - k).powi(2) };
        }
        let k = between(t, GOING, 1.0);
        // A touch past its size, and back.
        let grown = if soft { 1.0 + 2.7 * (k - 1.0).powi(3) + 1.7 * (k - 1.0).powi(2) } else { 1.0 - (1.0 - k).powi(3) };
        Cell { hit, item: self.item, r: to, scale: gone + (1.0 - gone) * grown, alpha: (k * 2.0).min(1.0) }
    }
}

#[test]
fn a_control_taken_away_goes_where_it_was_and_comes_where_it_is_to_be() {
    let (a, b, c) = (at(0.0, 0.0, 64.0, 64.0), at(76.0, 0.0, 64.0, 64.0), at(0.0, 94.0, 64.0, 64.0));
    let (wifi, mute, snip, cast) = (Item::Tile(Tile::Wifi), Item::Tile(Tile::Mute), Item::Tile(Tile::Snip), Item::Tile(Tile::Cast));
    // Taken away; closing up on its row; along the row of those to add; on to the next row.
    let before = [(wifi, a, false), (mute, b, false), (snip, a, true), (cast, b, true)];
    let now = [(wifi, c, true), (mute, a, false), (snip, b, true), (cast, c, true)];
    let all = hops(&before, &now, 5.0, false);
    // (All the rows going down together is no hop.)
    let lower = |x: &(Item, D2D_RECT_F, bool)| (x.0, moved_by(x.1, 9.0, 76.0), x.2);
    assert!(hops(&before, &before.iter().map(lower).collect::<Vec<_>>(), 0.0, true).is_empty());
    assert_eq!(all.iter().map(|h| (h.item, h.spare, h.from.top)).collect::<Vec<_>>(), [(wifi, false, 5.0), (cast, true, 5.0)]);
    let (start, gone, end) = (all[0].cell(0.0, Hit::Spare(0), c, true), all[0].cell(GOING, Hit::Spare(0), c, true), all[0].cell(1.0, Hit::Spare(0), c, true));
    assert!(start.hit == Hit::Tile(usize::MAX) && start.r.left == a.left && (start.scale, start.alpha) == (1.0, 1.0));
    assert!(gone.hit == Hit::Spare(0) && gone.r == c && gone.alpha == 0.0);
    assert!((end.scale - 1.0).abs() < 1e-4 && end.alpha == 1.0);
}

/// How far button `i` of those to add has come in, `et` into choosing: one just after the other.
fn appeared(i: usize, et: f32) -> f32 {
    let from = 0.2 + 0.04 * i.min(8) as f32;
    let t = between(et, from, from + 0.46);
    t * t * (3.0 - 2.0 * t)
}

/// The held control as drawn: how big (pixels).
pub(super) struct Held {
    size: (f32, f32),
}

/// The window a held control is shown in, click-through and over the panel.
pub(crate) struct Carry {
    hwnd: HWND,
    pub(crate) gfx: Gfx,
    pub(crate) root: ContainerVisual,
    pub(crate) shards: RefCell<crate::gfx::Shards>,
    sprite: SpriteVisual,
}

impl Carry {
    pub(crate) fn new(engine: &std::rc::Rc<Engine>, over: HWND, picture: &CompositionDrawingSurface) -> Result<Carry> {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"), PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, over, None, None, None,
            )?;
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
            let no_round = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
            let gfx = Gfx::new(engine, hwnd)?;
            let c = gfx.compositor.clone();
            let root = c.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            gfx.root.Children()?.InsertAtTop(&root)?;
            // Its glass, then what's on it.
            let shards = RefCell::new(crate::gfx::Shards::over(&c, &root)?);
            let brush = c.CreateSurfaceBrushWithSurface(picture)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            root.Children()?.InsertAtTop(&sprite)?;
            Ok(Carry { hwnd, gfx, root, shards, sprite })
        }
    }

    /// Shows it (or moves it) with its top left at `at` on the screen, `size` big.
    pub(crate) fn place(&self, at: (i32, i32), size: (i32, i32)) {
        // (Already on screen, it keeps its place over the others: less to do at every move.)
        let keep = if unsafe { IsWindowVisible(self.hwnd) }.as_bool() { SWP_NOZORDER } else { SWP_SHOWWINDOW };
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, at.0, at.1, size.0, size.1, SWP_NOACTIVATE | keep);
        }
        // (The liquid glass copies what's behind it: there's something else there now.)
        crate::liquid::moved(self.hwnd);
    }

    /// Picked up, it comes a little nearer: Windows does it, nothing is drawn again.
    fn pick_up(&self) {
        self.lie_flat();
        let (steps, lasts) = crate::morph::spring(0.68, 240.0);
        let steps: Vec<_> = steps.into_iter().map(|(t, x)| (t, 1.0 + (LIFTED - 1.0) * x)).collect();
        self.sized(&steps, crate::motion::msf(lasts, crate::motion::Kind::Popup) as u32);
    }

    /// Let go of, it's back on the panel by the time it gets home.
    pub(super) fn set_down(&self, lasts: u32) {
        self.sized(&[(1.0, 1.0)], lasts);
    }

    /// As big as it is on the panel, at once.
    fn lie_flat(&self) {
        let _ = self.root.StopAnimation(&HSTRING::from("Scale"));
        let _ = self.root.SetScale(windows::Foundation::Numerics::Vector3 { X: 1.0, Y: 1.0, Z: 1.0 });
    }

    /// From how big it is now through `steps` (when, from 0 to 1, and how big).
    fn sized(&self, steps: &[(f32, f32)], lasts: u32) {
        if crate::motion::still() {
            return;
        }
        let run = || -> Result<()> {
            let c = &self.gfx.compositor;
            let a = c.CreateVector3KeyFrameAnimation()?;
            let even = c.CreateLinearEasingFunction()?;
            a.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
            for &(t, k) in steps.iter().filter(|x| x.0 > 0.0) {
                a.InsertKeyFrameWithEasingFunction(t, windows::Foundation::Numerics::Vector3 { X: k, Y: k, Z: 1.0 }, &even)?;
            }
            a.SetDuration(crate::gfx::ms(lasts.max(1)))?;
            self.root.StartAnimation(&HSTRING::from("Scale"), &a)
        };
        let _ = run();
    }

    pub(crate) fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

/// One control's own pictures, for while it glides. A control being resized keeps one of the
/// form it had and one of the form it takes, and is never drawn again on the way.
struct CellPic {
    item: Item,
    group: ContainerVisual,
    scale: f32,
    forms: Vec<FormPic>,
    /// While a tile changes form, its icon and the circle behind it: they stay and glide, so
    /// that only the words fade.
    disc: Option<FormPic>,
    sign: Option<FormPic>,
    badge: Option<FormPic>,
    arc: Option<FormPic>,
}

/// A picture drawn once, then only moved, faded and cut to the glass.
struct FormPic {
    /// What it was drawn for (quarter pixels).
    key: (i32, i32),
    surface: CompositionDrawingSurface,
    sprite: SpriteVisual,
    clip: InsetClip,
    size: (i32, i32),
    drawn: bool,
}

impl CellPic {
    /// Something on the control changed: its pictures are drawn again when next shown.
    fn redraw(&mut self) {
        self.forms.iter_mut().chain(&mut self.disc).chain(&mut self.sign).chain(&mut self.badge).chain(&mut self.arc).for_each(|p| p.drawn = false);
    }
}

/// The dark glass behind a control: only a breath of it, the backdrop's colour is the point (what's
/// bright behind is turned down where the lens draws it).
const PLATE: Color = Color { A: 66, R: 36, G: 35, B: 36 };
/// Over a pale backdrop or in the light theme: milky glass, under dark words.
const LIGHT_PLATE: Color = Color { A: 96, R: 255, G: 255, B: 255 };

/// The tint of one piece of the panel's glass, resting or moving.
fn plate(light: bool) -> Color {
    if light { LIGHT_PLATE } else { PLATE }
}

/// A part of the panel that moves as one while controls glide, on its own picture.
struct PartPic {
    surface: CompositionDrawingSurface,
    sprite: SpriteVisual,
    size: (i32, i32),
    /// What it showed when drawn; none: draw it again.
    drawn: Option<u64>,
    /// Its glass, from the part's own left and top.
    pieces: Vec<Shard>,
}

/// The faint empty places, "Add a Control", and the sliders with the buttons under them.
const PLACES: usize = 0;
const HEADING: usize = 1;
const BELOW: usize = 2;

/// The controls on their own pictures while they glide, and what of the panel stays as drawn.
pub(super) struct Glide {
    layer: ContainerVisual,
    cells: Vec<CellPic>,
    parts: [Option<PartPic>; 3],
    /// The panel's own picture, as last drawn with nothing that moves: where it was, and its
    /// glass.
    main: Option<i32>,
    rest: Vec<Shard>,
    shown: bool,
    /// Something changed: everything is drawn again.
    pub(super) stale: bool,
}

impl Glide {
    pub(super) fn new(layer: ContainerVisual) -> Glide {
        Glide { layer, cells: Vec::new(), parts: [None, None, None], main: None, rest: Vec::new(), shown: false, stale: true }
    }

    pub(super) fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            let _ = self.layer.SetIsVisible(false);
            self.main = None;
            self.cells.iter_mut().for_each(CellPic::redraw);
            self.parts.iter_mut().flatten().for_each(|p| p.drawn = None);
        }
    }
}

pub(super) struct Pen<'a> {
    pub(super) ctx: &'a ID2D1DeviceContext,
    write: &'a IDWriteFactory,
    s: f32,
    /// How far down it all goes (pixels).
    lift: f32,
    /// How strong the glass asked for next is.
    pub(super) alpha: std::cell::Cell<f32>,
    /// Words on the desktop itself are dark (it's light there).
    dark_words: bool,
    /// The controls are of light glass, with dark words.
    light: bool,
    /// The glass asked for so far: it's not drawn here but laid behind the picture.
    pub(super) pieces: RefCell<Vec<Shard>>,
    /// Only what shows here is being painted again (none: all of it).
    within: Option<D2D_RECT_F>,
}

/// Whether anything drawn in `r`, or up to `edge` outside it, shows where it's being painted.
fn seen(within: Option<D2D_RECT_F>, r: &D2D_RECT_F, edge: f32) -> bool {
    within.is_none_or(|w| r.left - edge < w.right && r.right + edge > w.left && r.top - edge < w.bottom && r.bottom + edge > w.top)
}

#[derive(Clone, Copy)]
pub(super) struct Type {
    pub(super) size: f32,
    pub(super) bold: bool,
    pub(super) centred: bool,
}

impl Pen<'_> {
    fn brush(&self, c: D2D1_COLOR_F) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.ctx.CreateSolidColorBrush(&c, None) }
    }

    /// The colour of words and symbols on the glass.
    pub(super) fn ink(&self, a: f32) -> D2D1_COLOR_F {
        if self.light { hex(0x000000, a * 0.85) } else { hex(0xFFFFFF, a) }
    }

    /// A wash of `a` over the glass that stands out from it: light on dark glass, dark on light.
    pub(super) fn wash(&self, a: f32) -> D2D1_COLOR_F {
        if self.light { hex(0x000000, a * 0.55) } else { hex(0xFFFFFF, a) }
    }

    pub(super) fn fill(&self, r: D2D_RECT_F, round: f32, c: D2D1_COLOR_F) -> Result<()> {
        if !seen(self.within, &r, 2.0) {
            return Ok(());
        }
        let round = round.min((r.bottom - r.top) / 2.0).min((r.right - r.left) / 2.0);
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c)?) };
        Ok(())
    }

    /// A piece of clear glass, a little dark so that white words stand out on it.
    pub(super) fn glass(&self, r: D2D_RECT_F, round: f32, hovered: bool, held: bool) -> Result<()> {
        let moved = D2D_RECT_F { top: r.top + self.lift, bottom: r.bottom + self.lift, ..r };
        self.pieces.borrow_mut().push(Shard { alpha: self.alpha.get(), ..Shard::new(moved, round, plate(self.light)) });
        match (hovered, held) {
            (_, true) => self.fill(r, round, self.wash(0.18)),
            (true, _) => self.fill(r, round, self.wash(0.08)),
            _ => Ok(()),
        }
    }

    /// Words on the desktop itself, with a soft shadow.
    fn loose(&self, t: &str, r: D2D_RECT_F, look: Type, a: f32) -> Result<()> {
        let (shade, ink) = if self.dark_words { (0xFFFFFF, hex(0x000000, a * 0.85)) } else { (0x000000, hex(0xFFFFFF, a)) };
        for (dy, c) in [(1.4, hex(shade, 0.14)), (0.7, hex(shade, 0.28)), (0.0, ink)] {
            self.text(t, D2D_RECT_F { top: r.top + dy * self.s, bottom: r.bottom + dy * self.s, ..r }, look, c)?;
        }
        Ok(())
    }

    /// A thick curve with round ends: part of the circle round `at`, clockwise between two
    /// angles (degrees from the right).
    fn arc(&self, at: (f32, f32), radius: f32, (from, to): (f32, f32), thick: f32, c: D2D1_COLOR_F) -> Result<()> {
        let point = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            D2D_POINT_2F { x: at.0 + radius * cos, y: at.1 + radius * sin }
        };
        unsafe {
            let factory = self.ctx.GetFactory()?;
            let shape = factory.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.BeginFigure(point(from), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT { point: point(to), size: D2D_SIZE_F { width: radius, height: radius }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let ends = D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, miterLimit: 1.0, ..Default::default() };
            let ends = factory.CreateStrokeStyle(&ends, None)?;
            self.ctx.DrawGeometry(&shape, &self.brush(c)?, thick, &ends);
        }
        Ok(())
    }

    pub(super) fn symbol(&self, symbol: Symbol, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F) -> Result<()> {
        // (A moving one may reach past its place.)
        if !seen(self.within, &r, (size + 8.0) * self.s) {
            return Ok(());
        }
        symbols::draw(self.ctx, symbol, r, size * self.s, &self.brush(c)?.cast()?)
    }

    /// One of Windows' own signs, in the middle of `r`.
    pub(super) fn glyph(&self, sign: &str, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F) -> Result<()> {
        self.set(sign, r, w!("Segoe Fluent Icons"), Type { size, bold: false, centred: true }, DWRITE_TEXT_ALIGNMENT_CENTER, false, c)
    }

    /// Words that end at the right of `r`.
    pub(super) fn ending(&self, t: &str, r: D2D_RECT_F, look: Type, c: D2D1_COLOR_F) -> Result<()> {
        self.set(t, r, w!("Segoe UI Variable Text"), look, DWRITE_TEXT_ALIGNMENT_TRAILING, false, c)
    }

    /// Words from the top of `r` on, on as many lines as they need.
    pub(super) fn passage(&self, t: &str, r: D2D_RECT_F, look: Type, c: D2D1_COLOR_F) -> Result<()> {
        self.set(t, r, w!("Segoe UI Variable Text"), look, DWRITE_TEXT_ALIGNMENT_LEADING, true, c)
    }

    #[allow(clippy::too_many_arguments)]
    fn set(&self, t: &str, r: D2D_RECT_F, font: PCWSTR, look: Type, align: DWRITE_TEXT_ALIGNMENT, lines: bool, c: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let fmt = self.write.text_format(font, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, look.size * self.s, crate::lang::locale())?;
            fmt.SetTextAlignment(align)?;
            fmt.SetParagraphAlignment(if lines { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            fmt.SetWordWrapping(if lines { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            let wide: Vec<u16> = t.encode_utf16().collect();
            self.ctx.say(&wide, &fmt, &r, &self.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }

    /// An app's icon, over all of `r`.
    pub(super) fn picture(&self, icon: &(Vec<u8>, u32, u32), r: D2D_RECT_F) -> Result<()> {
        let (px, w, h) = icon;
        if px.len() != *w as usize * *h as usize * 4 || px.is_empty() {
            return Ok(());
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let bitmap = unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: *w, height: *h }, Some(px.as_ptr().cast()), w * 4, &props)? };
        self.ctx.show_bitmap(&bitmap, Some(&r), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None);
        Ok(())
    }

    /// How wide `t` is set in `look`, in pixels.
    pub(super) fn width(&self, t: &str, look: Type) -> f32 {
        text_width(self.write, t, look, self.s)
    }

    pub(super) fn text(&self, t: &str, r: D2D_RECT_F, look: Type, c: D2D1_COLOR_F) -> Result<()> {
        if !seen(self.within, &r, 2.0) {
            return Ok(());
        }
        unsafe {
            let weight = if look.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let fmt = self.write.text_format(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, look.size * self.s, crate::lang::locale())?;
            fmt.SetTextAlignment(if look.centred { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let sign = self.write.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(&cut, &sign)?;
            let wide: Vec<u16> = t.encode_utf16().collect();
            self.ctx.say(&wide, &fmt, &r, &self.brush(c)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }
}

fn text_width(write: &IDWriteFactory, t: &str, look: Type, s: f32) -> f32 {
    unsafe {
        let weight = if look.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let wide: Vec<u16> = t.encode_utf16().collect();
        let mut said = Default::default();
        write.text_format(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, look.size * s, crate::lang::locale())
            .and_then(|fmt| write.CreateTextLayout(&wide, &fmt, 4000.0, 100.0))
            .and_then(|l| l.GetMetrics(&mut said))
            .map_or(0.0, |()| said.width)
    }
}

fn mix(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let m = |x: f32, y: f32| x + (y - x) * t;
    D2D1_COLOR_F { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}

/// 0 at `from`, 1 at `to`.
fn between(v: f32, from: f32, to: f32) -> f32 {
    ((v - from) / (to - from)).clamp(0.0, 1.0)
}

/// Which part of a tile [`Quick::soft_tile`] draws: all of it; all but the icon and its circle;
/// the icon alone, filling `r`; or the circle alone.
pub(super) const WHOLE: u8 = 0;
const BARE: u8 = 1;
const SIGN: u8 = 2;
const DISC: u8 = 3;
/// The size the gliding icon is drawn at (the biggest a form has), and the picture it's on.
const SIGN_SIZE: f32 = 28.0;
const SIGN_BOX: f32 = 48.0;

/// Where a form of `dims` (pixels, at scale `s`) has its icon, from its top left corner (a round
/// button's is in the middle of `now`, what's shown of it), how big the icon and its circle
/// are, and whether there's a circle.
fn icon_place(dims: (f32, f32), now: (f32, f32), s: f32) -> [f32; 5] {
    let across = between(dims.0 / s, CELL + 8.0, WIDE_W - 8.0);
    let tall = between(dims.1 / s, CELL + 8.0, CELL + STEP - 8.0);
    if across < 0.5 {
        [now.0 / 2.0, now.1 / 2.0, 26.0 * s, 36.0 * s, 0.0]
    } else if tall < 0.5 {
        [32.0 * s, 32.0 * s, 21.0 * s, 36.0 * s, 1.0]
    } else {
        [40.0 * s, 40.0 * s, 28.0 * s, 48.0 * s, 1.0]
    }
}

pub(super) const NAME: Type = Type { size: 13.0, bold: true, centred: false };
const DETAIL: Type = Type { size: 12.0, bold: false, centred: false };
const SMALL: Type = Type { size: 11.0, bold: false, centred: true };

impl Quick {
    /// Your buttons and what's playing, in order, each with its size.
    pub(super) fn items(&self) -> Vec<(Item, Size)> {
        let n = self.visible_tiles().count();
        let mut all: Vec<(Item, Size)> = self.visible_tiles().enumerate().map(|(i, (_, t))| (Item::Tile(t), self.arranged.size(t).unwrap_or_else(|| default_size(i, n)))).collect();
        if let Some(saved) = self.arranged.playing_at {
            let before = self.visible_tiles().filter(|&(i, _)| i < saved).count();
            all.insert(before, (Item::Playing, self.arranged.playing));
        }
        all
    }

    /// Where each of them is (DIPs), with its size.
    pub(super) fn placed(&self) -> Vec<(Item, D2D_RECT_F, Size)> {
        let items = self.items();
        let sizes: Vec<Size> = items.iter().map(|x| x.1).collect();
        let wanted: Vec<_> = items.iter().map(|x| self.arranged.place(x.0)).collect();
        // (While something's held it's all laid out already, empty rows and all.)
        let held = self.before.is_some().then(|| wanted.iter().copied().collect::<Option<Vec<_>>>()).flatten();
        held.unwrap_or_else(|| pack_kept(&sizes, &wanted, None)).into_iter().zip(items).map(|(p, (item, size))| (item, cell(p, size), size)).collect()
    }

    /// Where `item` is (DIPs) and how big; nowhere if it isn't shown.
    pub(super) fn place_of(&self, item: Item) -> (D2D_RECT_F, Size) {
        self.placed().into_iter().find(|x| x.0 == item).map_or((D2D_RECT_F::default(), Size::Small), |x| (x.1, x.2))
    }

    /// A control on a held corner, as the mouse has it (window pixels): `r` is its place, the
    /// corner goes where it's pulled. Any other control: `r`.
    pub(super) fn pulled_rect(&self, item: Item, r: D2D_RECT_F) -> D2D_RECT_F {
        let Some(held) = self.resizing.filter(|h| h.item == item) else { return r };
        let s = self.s;
        let start = self.scaled(held.start);
        let size = |size: Size| {
            let c = cell((0, 0), size);
            ((c.right - c.left) * s, (c.bottom - c.top) * s)
        };
        let (min, max) = match item {
            Item::Tile(_) => (size(Size::Small), size(Size::Large)),
            Item::Playing => (size(Size::Medium), size(Size::Wide)),
        };
        let w = give(start.right + held.pull.0 * s - r.left, min.0, max.0, GIVE_MOST * s);
        let h = give(start.bottom + held.pull.1 * s - r.top, min.1, max.1, GIVE_MOST * s);
        // (Past the panel's side it grows back over the others, as it will lie once it's let go.)
        let over = (r.left + w - (SIDE + GRID + GIVE_MOST) * s).max(0.0);
        D2D_RECT_F { left: r.left - over, right: r.left - over + w, bottom: r.top + h, ..r }
    }

    /// A rectangle's top left corner (window pixels), in places from the first one.
    pub(super) fn in_places(&self, r: D2D_RECT_F) -> (f32, f32) {
        ((r.left / self.s - SIDE) / STEP, (r.top / self.s - self.head() - TOP) / STEP)
    }

    /// The rows of places shown: also those that only something held left empty.
    fn shown_rows(&self) -> usize {
        self.soft_rows().max(self.kept_rows().unwrap_or(0.0)) as usize
    }

    /// Where a carried control will land (window pixels).
    fn landing(&self) -> Option<D2D_RECT_F> {
        let d = self.drag.filter(|d| d.started && self.before.is_some())?;
        Some(self.scaled(self.place_of(d.item).0))
    }

    /// How far down the controls reach, in rows.
    pub(super) fn soft_rows(&self) -> f32 {
        self.placed().iter().map(|x| ((x.1.bottom - TOP + GAP) / STEP).round()).fold(0.0, f32::max)
    }

    /// Draws `symbol` as it is at this moment: moving, or taking over from the one before it.
    fn moving(&self, pen: &Pen, key: Key, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F, draw: &dyn Fn(Option<Symbol>, D2D_RECT_F, f32, D2D1_COLOR_F) -> Result<()>) -> Result<()> {
        let s = self.s;
        let moves = self.moves_on.borrow();
        let pose = moves.pose(key);
        let one = |symbol: Option<Symbol>, scale: f32, strength: f32| -> Result<()> {
            let pose = fx::Pose { scale: pose.scale * scale, ..pose };
            fx::posed(pen.ctx, pose, r, size * s, &mut |k| draw(symbol, r, size, D2D1_COLOR_F { a: c.a * strength * k, ..c }))
        };
        match moves.change(key) {
            Some((Move::Swap(old), t)) => {
                let ((old_size, old_strength), (new_size, new_strength)) = fx::swap(t);
                one(Some(old), old_size, old_strength)?;
                one(None, new_size, new_strength)
            }
            _ => one(None, 1.0, 1.0),
        }
    }

    /// A symbol that only moves (no words drawn in its place).
    fn moving_symbol(&self, pen: &Pen, key: Key, symbol: Symbol, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F) -> Result<()> {
        self.moving(pen, key, r, size, c, &|old, r, size, c| pen.symbol(old.unwrap_or(symbol), r, size, c))
    }

    /// A button's name, what it says about itself, and whether it's on (None: there's no such
    /// thing here).
    pub(super) fn about(&self, tile: Tile, l: &Live) -> (String, String, Option<bool>) {
        let name = crate::menu::title_case(tile.label());
        let say = |on: Option<bool>| match on {
            Some(true) => crate::lang::t("On").to_string(),
            Some(false) => crate::lang::t("Off").to_string(),
            None => crate::lang::t("Not found").to_string(),
        };
        match tile {
            // On a cable, that's how you're online, whatever Wi-Fi does.
            Tile::Wifi if l.network == super::Network::Cable && l.wifi != Some(true) => (crate::lang::t("Ethernet").into(), crate::lang::t("Connected").into(), Some(true)),
            Tile::Wifi => (name, l.network.name().filter(|_| l.wifi == Some(true)).unwrap_or_else(|| say(l.wifi)), l.wifi),
            Tile::Bluetooth => {
                let detail = match (l.bluetooth, l.paired.as_slice()) {
                    (Some(true), [one]) => one.clone(),
                    (Some(true), [_, _, ..]) => crate::lang::plural(l.paired.len(), "1 device|{n} devices"),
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
                Some(p) => (name, p.mode.short_label().into(), Some(p.mode != crate::power::Mode::Balanced)),
                None => (name, say(None), None),
            },
            Tile::DarkMode => {
                let on = Some(crate::tiles::dark_mode());
                (name, say(on), on)
            }
            _ => (name, String::new(), Some(false)),
        }
    }

    /// Draws one button in `r`. (While choosing buttons they have no colour: it starts to go, or
    /// to come back, at once.)
    fn soft_tile(&self, pen: &Pen, tile: Tile, r: D2D_RECT_F, hit: Hit, l: &Live, spare: bool) -> Result<()> {
        let s = self.s;
        let (name, detail, state) = self.about(tile, l);
        let (hovered, held) = (self.hover == Some(hit), self.pressed == Some(hit));
        let on = state == Some(true) && !self.editing && !spare;
        let dim = if spare { 0.75 } else if state.is_none() { 0.4 } else { 0.9 };
        let mode = self.power_mode.filter(|_| tile == Tile::PowerMode).map(|p| p.mode);
        let (mut shape, hue) = match mode.map(mode_look) {
            Some((shape, hue)) => (Some(shape), hue),
            None => (symbol(tile), color(tile)),
        };
        if tile == Tile::Wifi && l.network == super::Network::Cable && l.wifi != Some(true) {
            shape = Some(Symbol::Wired);
        } else if tile == Tile::Wifi && l.wifi == Some(false) {
            shape = Some(Symbol::WifiOff);
        }
        let key = Key::Item(Item::Tile(tile));
        if !spare {
            // (What isn't known yet doesn't count as a change once it is.)
            self.note(key, shape, on, state.is_some());
        }
        let light = self.moves_on.borrow().light(key);
        let lit = if on { light } else { 1.0 - light };
        let (w, h) = ((r.right - r.left) / s, (r.bottom - r.top) / s);
        // Between two sizes, it's drawn as both, one fading into the other.
        let across = between(w, CELL + 8.0, WIDE_W - 8.0);
        let tall = between(h, CELL + 8.0, CELL + STEP - 8.0);
        let round = ((r.bottom - r.top) / 2.0).min(if tall > 0.0 { TALL_ROUND * s } else { f32::MAX });
        // (The theme is always one or the other: as a round button, neither is "on".)
        let round_lit = if tile == Tile::DarkMode { 0.0 } else { lit };
        // The icon turns to its colour once the circle behind it is light enough to show it,
        // rather than pass through a shade that can't be seen on it.
        let coloured = |k: f32| if k > 0.25 { hex(hue, 1.0) } else { pen.ink(dim) };
        // The circle behind the icon, on dark or light glass.
        let circle = if pen.light { mix(pen.wash(0.16), hex(0xFFFFFF, 1.0), lit) } else { hex(0xFFFFFF, 0.2 + 0.8 * lit) };
        let layer = self.layer.get();
        let sign = |r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F| {
            self.moving(pen, key, r, size, c, &|old, r, size, c| match old.or(shape) {
                Some(symbol) => pen.symbol(symbol, r, size, c),
                // HDR has no symbol: the word itself.
                None => pen.text("HDR", r, Type { size: size * 0.6, bold: true, centred: true }, c),
            })
        };
        if layer == SIGN {
            return sign(r, SIGN_SIZE, coloured(lit));
        }
        if layer == DISC {
            return pen.fill(r, r.bottom - r.top, circle);
        }
        let solid = across < 0.5 && on && tile != Tile::DarkMode;
        pen.glass(r, round, hovered && !solid, held && !solid)?;
        if across < 1.0 && round_lit > 0.0 {
            pen.fill(r, round, hex(0xFFFFFF, round_lit * (1.0 - across) * if held { 0.78 } else if hovered { 1.0 } else { 0.95 }))?;
        }
        // One icon and one set of words, which move from one form's place to the next one's as
        // the control changes. (Down before across: the words pass under the icon, not over it.)
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let (down, over) = (between(tall, 0.0, 0.6), between(tall, 0.5, 1.0));
        let side = lerp(36.0, 48.0, tall) * s;
        let mid = lerp(14.0, 16.0, tall) * s + side / 2.0;
        let c = (lerp((r.left + r.right) / 2.0, r.left + mid, across), lerp((r.top + r.bottom) / 2.0, r.top + mid, across));
        if layer != BARE {
            let square = |side: f32| D2D_RECT_F { left: c.0 - side / 2.0, top: c.1 - side / 2.0, right: c.0 + side / 2.0, bottom: c.1 + side / 2.0 };
            if across > 0.01 {
                pen.fill(square(side), side, D2D1_COLOR_F { a: circle.a * across, ..circle })?;
            }
            let size = lerp(26.0, lerp(21.0, 28.0, tall), across);
            sign(square(side), size, coloured(if across < 0.5 { round_lit } else { lit }))?;
        }
        // (What only opens something has no state to tell.)
        // (The words come once there's room for them, not cut short on the way. What's too long
        // even for two across is cut there as always.)
        let right = r.right - 5.0 * s;
        let x = r.left + lerp(57.0, 18.0, over) * s;
        let need = pen.width(&name, NAME).max(pen.width(&detail, DETAIL)).min((WIDE_W - 62.0) * s);
        let cy = (r.top + r.bottom) / 2.0;
        let under = if detail.is_empty() { 0.0 } else { 17.0 };
        let beside = cy - if detail.is_empty() { 8.5 } else { 16.0 } * s;
        let top = lerp(beside, r.bottom - (under + 34.0) * s, down);
        // (Nor over the icon: not until it's out of their way, to their left or above them.)
        let clear = between(x - (c.0 + side / 2.0), -2.0 * s, 4.0 * s).max(between(top - (c.1 + side / 2.0), -2.0 * s, 4.0 * s));
        let words = between(across, 0.3, 0.6) * between(right - x - need, -5.0 * s, 0.0) * clear;
        // (On the way there's a little less room than they need: they aren't cut for that.)
        let right = right.max(x + need.ceil() + 1.0);
        if words > 0.01 {
            let title = Type { size: lerp(13.0, 14.0, tall), ..NAME };
            pen.text(&name, D2D_RECT_F { left: x, top, right, bottom: top + lerp(17.0, 19.0, tall) * s }, title, pen.ink(0.95 * words))?;
            if !detail.is_empty() {
                let top = lerp(cy + 1.0 * s, r.bottom - 32.0 * s, down);
                pen.text(&detail, D2D_RECT_F { left: x, top, right, bottom: top + lerp(16.0, 17.0, tall) * s }, DETAIL, pen.ink(0.85 * words))?;
            }
        }
        Ok(())
    }

    /// The card for what's playing, in `card`.
    fn soft_playing(&self, pen: &Pen, card: D2D_RECT_F, hit: Hit) -> Result<()> {
        let s = self.s;
        let (w, h) = ((card.right - card.left) / s, (card.bottom - card.top) / s);
        let tall = between(h, CELL + 8.0, CELL + STEP - 8.0);
        let full = between(w, WIDE_W + 16.0, GRID - 16.0);
        let round = ((card.bottom - card.top) / 2.0).min(PLAY_ROUND * s);
        pen.glass(card, round, self.hover == Some(hit), self.pressed == Some(hit))?;
        let now = self.now.as_ref();
        let playing = now.is_some_and(|n| n.playing);
        let can = now.map_or([false; 3], |n| [n.can_prev, n.can_toggle, n.can_next]);
        let toggle = if playing { Symbol::Pause } else { Symbol::Play };
        self.note(Key::Media(1), Some(toggle), false, now.is_some());
        // One picture, song and set of buttons, which travel from one size's places to the next's.
        // Each keeps clear of the others on the way: the picture grows out above the song, the
        // song goes aside before the picture grows, and the buttons leave the right once the
        // song has gone down past them.
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let side_to = between(h, CELL + STEP - 22.0, CELL + STEP - 2.0);
        let (over, up) = (between(full, 0.0, 0.7), between(full, 0.6, 1.0));
        let shown = between(tall, 0.2, 0.8);
        if shown > 0.01 {
            let (left, top, side) = (lerp(15.0, 16.0, up), lerp(14.0, 16.0, up), lerp(40.0 * tall, 108.0, up));
            let corner = lerp(9.0, 18.0, up);
            let r = D2D_RECT_F { left: card.left + left * s, top: card.top + top * s, right: card.left + (left + side) * s, bottom: card.top + (top + side) * s };
            crate::gfx::faded_in(pen.ctx, shown, &r, || match now.and_then(|n| n.art.as_ref().or(n.app_icon.as_ref())) {
                Some(pic) => crate::menu::picture(pen.ctx, pic, r.left, r.top, r.right - r.left, corner * s),
                None => {
                    pen.fill(r, corner * s, pen.ink(0.1))?;
                    pen.symbol(Symbol::Music, r, side * 0.55, pen.ink(0.45))
                }
            })?;
        }
        let left = lerp(lerp(16.0, 15.0, tall), 142.0, over);
        let top = lerp(lerp(15.0, 62.0, tall), 30.0, up);
        let right = lerp(lerp(45.0, 13.0, side_to), 14.0, over);
        let line = |top: f32, h: f32| D2D_RECT_F { left: card.left + left * s, top: card.top + top * s, right: card.right - right * s, bottom: card.top + (top + h) * s };
        match now {
            Some(n) => {
                pen.text(&n.title, line(top, 17.0), NAME, pen.ink(0.95))?;
                pen.text(&n.artist, line(top + 16.0, 16.0), DETAIL, pen.ink(0.8))?;
            }
            None => pen.text(crate::lang::t("Not Playing"), line(top + 8.0, 20.0), NAME, pen.ink(0.95))?,
        }
        let dips = D2D_RECT_F { left: card.left / s, top: card.top / s, right: card.right / s, bottom: card.bottom / s };
        for (i, sign) in [Symbol::Back, toggle, Symbol::Forward].into_iter().enumerate() {
            // (Only play is there while it's one place tall.)
            // (Gone before play passes where they were.)
            let there = if i == 1 { 1.0 } else { between(side_to.max(over), 0.6, 1.0) };
            if there <= 0.01 {
                continue;
            }
            let (wide, large) = (play_button(i, dips, Size::Wide), play_button(i, dips, Size::Large));
            let small = if i == 1 { play_button(i, dips, Size::Medium) } else { large };
            let left = lerp(lerp(small.left, large.left, side_to), wide.left, over);
            // (It rides the bottom edge down.)
            let low = dips.bottom - (CELL + STEP - 93.0);
            let top = lerp(lerp(if i == 1 { small.top } else { low }, low, tall), wide.top, up);
            let r = D2D_RECT_F { left: left * s, top: top * s, right: (left + large.right - large.left) * s, bottom: (top + large.bottom - large.top) * s };
            let hit = Hit::Media(i);
            if can[i] && self.hover == Some(hit) {
                pen.fill(grown(r, -2.0 * s), 99.0 * s, pen.ink(if self.pressed == Some(hit) { 0.22 } else { 0.12 }))?;
            }
            self.moving_symbol(pen, Key::Media(i), sign, r, if i == 1 { 25.0 } else { 22.0 }, pen.ink(there * if can[i] { 0.95 } else if i == 1 { 0.75 } else { 0.42 }))?;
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
            Slider::Volume => crate::lang::t("Sound").into(),
            Slider::Mic => crate::lang::t("Microphone").into(),
        };
        pen.text(&title, D2D_RECT_F { left: card.left + 16.0 * s, top: card.top + 9.0 * s, right: card.right - 16.0 * s, bottom: card.top + 27.0 * s }, NAME, pen.ink(0.95))?;
        // (The arrow after the name: it opens the submenu.)
        let arrow = 1.0 - between(self.edit_t, 0.0, 0.4);
        if arrow > 0.0 {
            let after = card.left + 16.0 * s + pen.width(&title, NAME) + 5.0 * s;
            let at = D2D_RECT_F { left: after, right: after + 12.0 * s, top: card.top + 12.0 * s, bottom: card.top + 24.0 * s };
            pen.symbol(Symbol::Right, at, 10.0, pen.ink(0.55 * arrow))?;
        }
        let line = self.line(sl);
        let h = line.bottom - line.top;
        let end = line.left + (line.right - line.left) * v;
        let done = D2D_RECT_F { right: end.max(line.left + h * 0.5), ..line };
        let strong = if muted { 0.5 } else { 1.0 };
        let draw_line = || -> Result<()> {
            pen.fill(line, h, pen.wash(0.24))?;
            pen.fill(done, h, hex(0xFFFFFF, strong))
        };
        let glass = if self.knob.0 == Some(sl) { self.knob.1 } else { 0.0 };
        if glass > 0.0 {
            // Held, the knob is a drop of clear glass, as in Settings. What's under it is drawn
            // in it, so the line itself stops at its rim.
            use crate::settings::soft::{lay, lens, lift};
            let t = lift(glass);
            let half = ((10.0 + 8.5 * t) * s, (7.0 + 5.2 * t) * s);
            let at = (end.clamp(line.left + 4.0 * s, line.right - 4.0 * s), (line.top + line.bottom) / 2.0);
            for (l, r) in [(line.left - s, at.0 - half.0 + s), (at.0 + half.0 - s, line.right + s)] {
                if r > l {
                    unsafe { pen.ctx.PushAxisAlignedClip(&D2D_RECT_F { left: l, right: r, top: line.top - s, bottom: line.bottom + s }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
                    let drawn = draw_line();
                    unsafe { pen.ctx.PopAxisAlignedClip() };
                    drawn?;
                }
            }
            let round = h / 2.0;
            let under = |p: (f32, f32), _: (f32, f32)| {
                let base = 0.24 * lens::covers((line.left, line.top, line.right, line.bottom), round, p);
                let a = base + (1.0 - base) * strong * lens::covers((done.left, done.top, done.right, done.bottom), round, p);
                [a; 4]
            };
            let drop = lens::Lens { half, s, dark: true, k: 0.62, glass, body: [1.0; 4], milk: 0.10 };
            lay(pen.ctx, &drop.draw(at, &under), 1.0)?;
        } else {
            draw_line()?;
        }
        // The knob is only there for the pointer.
        if glass > 0.0 {
        } else if self.sliding == Some(sl) || self.hover == Some(Hit::Track(sl)) {
            let (w, tall, cy) = if self.sliding == Some(sl) { (24.0, 18.0, (line.top + line.bottom) / 2.0) } else { (20.0, 14.0, (line.top + line.bottom) / 2.0) };
            let x = end.clamp(line.left + 4.0 * s, line.right - 4.0 * s);
            let knob = D2D_RECT_F { left: x - w * 0.5 * s, right: x + w * 0.5 * s, top: cy - tall * 0.5 * s, bottom: cy + tall * 0.5 * s };
            pen.fill(grown(D2D_RECT_F { top: knob.top + s, bottom: knob.bottom + s, ..knob }, 0.8 * s), 99.0 * s, hex(0x000000, 0.18))?;
            pen.fill(knob, 99.0 * s, hex(0xFFFFFF, 1.0))?;
        }
        // Less at one end, more at the other.
        let (less, more) = match sl {
            Slider::Brightness(_) => (Symbol::Sun, Symbol::Sun),
            Slider::Mic => (if muted { Symbol::MicOff } else { Symbol::Mic }, Symbol::Mic),
            Slider::Volume => (if muted || v <= 0.001 { Symbol::Muted } else { Symbol::Quiet }, Symbol::Loud),
        };
        let a = if self.pressed == Some(Hit::Icon(sl)) { 0.6 } else { 1.0 };
        if !matches!(sl, Slider::Brightness(_)) {
            self.note(Key::Level(sl), Some(less), false, true);
        }
        self.moving_symbol(pen, Key::Level(sl), less, self.rect(Hit::Icon(sl)), 14.0, pen.ink(a))?;
        let far = line.right + if self.devices_for(sl) { 17.5 } else { 13.6 } * s;
        pen.symbol(more, D2D_RECT_F { left: far - 10.0 * s, right: far + 10.0 * s, ..self.rect(Hit::Icon(sl)) }, 18.0, pen.ink(1.0))?;
        if self.devices_for(sl) {
            let hit = Hit::Devices(sl);
            let r = self.rect(hit);
            pen.fill(r, 99.0 * s, pen.wash(if self.pressed == Some(hit) { 0.36 } else if self.hover == Some(hit) { 0.28 } else { 0.18 }))?;
            self.moving_symbol(pen, Key::Hit(hit), if sl == Slider::Mic { Symbol::Mic } else { Symbol::Headphones }, r, 15.0, pen.ink(0.95))?;
        }
        Ok(())
    }

    /// Who used the camera or the microphone just now.
    fn soft_recent(&self, pen: &Pen) -> Result<()> {
        let Some(used) = &self.recent else { return Ok(()) };
        let s = self.s;
        let hit = Hit::Recent;
        let r = self.rect(hit);
        pen.glass(r, 99.0 * s, self.hover == Some(hit), self.pressed == Some(hit))?;
        let dot = D2D_RECT_F { left: r.left + 10.0 * s, top: r.top + 4.0 * s, right: r.left + 26.0 * s, bottom: r.top + 20.0 * s };
        let (colour, sign) = if used.camera { (0x34C759, Symbol::Camera) } else { (0xFF9500, Symbol::Mic) };
        pen.fill(dot, 99.0 * s, hex(colour, 1.0))?;
        pen.symbol(sign, dot, 10.0, pen.ink(1.0))?;
        pen.text(&recent_words(used), D2D_RECT_F { left: dot.right + 4.0 * s, right: r.right - 6.0 * s, ..r }, NAME, pen.ink(0.95))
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
            pen.symbol(if plugged { Symbol::Charging } else { Symbol::Battery }, D2D_RECT_F { right: r.left + 26.0 * s, left: r.left + 6.0 * s, ..r }, 16.0, pen.ink(0.85))?;
            pen.text(&format!("{pct}%"), D2D_RECT_F { left: r.left + 28.0 * s, right: r.right - 4.0 * s, ..r }, DETAIL, pen.ink(0.9))?;
        }
        let r = button(Hit::Edit)?;
        let look = Type { size: 13.0, bold: false, centred: true };
        let words = |t: &str, a: f32| if a > 0.0 { pen.text(t, r, look, pen.ink(0.9 * a)) } else { Ok(()) };
        // (One is gone before the other comes: over each other they can't be read.)
        words(crate::lang::t("Edit Controls"), 1.0 - between(t, 0.0, 0.34))?;
        words(crate::lang::t("Done"), between(t, 0.3, 0.7))?;
        self.moving_symbol(pen, Key::Hit(Hit::Settings), Symbol::Gear, button(Hit::Settings)?, 14.0, pen.ink(0.9))?;
        self.moving_symbol(pen, Key::Hit(Hit::Power), Symbol::Power, button(Hit::Power)?, 14.0, pen.ink(0.9))
    }

    /// Draws the whole panel. `et`: how far into choosing buttons; `added`: how far
    /// what belongs to the "Add" part has come in.
    pub(super) fn paint_soft(&self, ctx: &ID2D1DeviceContext, et: f32, added: f32, controls: bool, part: Option<RECT>) -> Result<()> {
        let s = self.s;
        let lift = self.lift();
        // (The words elsewhere aren't even set: that's most of the work of a picture.)
        let within = part.map(|p| D2D_RECT_F { left: p.left as f32, top: p.top as f32 - lift, right: p.right as f32, bottom: p.bottom as f32 - lift });
        let pen = Pen { within, ..self.pen(ctx, lift) };
        unsafe {
            let mut m = Matrix3x2::identity();
            ctx.GetTransform(&mut m);
            m.M32 += lift;
            ctx.SetTransform(&m);
        }
        self.soft_recent(&pen)?;
        // (Gliding, everything else has its own picture, which Windows moves.)
        if !controls {
            self.held_at.set(None);
            *self.pieces.borrow_mut() = pen.pieces.into_inner();
            return Ok(());
        }
        // (While it changes, from the very first frame: their glass is made before anything moves.)
        let adding = et > 0.0 || self.edit_anim.is_some();
        // A held corner reaches over the others: what it covers gives way, so that no words are
        // ever on top of each other.
        let held = self.resizing.and_then(|h| self.tile_rects().into_iter().find(|x| x.0 == h.item).map(|x| (h.item, self.pulled_rect(h.item, x.1))));
        let clear = |item, r| uncovered(held, item, r);
        if adding {
            let spares = self.spare_items();
            let top = self.add_y();
            let shows = clear(None, D2D_RECT_F { left: (SIDE + 2.0) * s, top: top + 2.0 * s, right: (SIDE + 130.0) * s, bottom: top + (ADD_H - 4.0) * s });
            let line = D2D_RECT_F { left: 0.0, top: top - 4.0 * s, right: W * s, bottom: top + (ADD_H + 4.0) * s };
            crate::gfx::faded_in(ctx, added, &line, || {
                let title = if spares.is_empty() { crate::lang::t("Every Control Is Shown") } else { crate::lang::t("Add a Control") };
                pen.loose(title, D2D_RECT_F { left: (SIDE + 2.0) * s, top: top + 2.0 * s, right: (W - SIDE) * s, bottom: top + (ADD_H - 4.0) * s }, NAME, 0.92 * shows.min(self.above_sliders(top + (ADD_H - 4.0) * s)))
            })?;
            // Faint circles in the places that are empty.
            let taken = self.placed();
            if let Some(r) = self.landing() {
                pen.fill(r, corner(r, s), pen.wash(0.16 * et))?;
            }
            let slid = self.slid * (1.0 - self.moved());
            for row in 0..self.shown_rows() {
                for col in 0..4 {
                    let c = cell((col, row), Size::Small);
                    let mid = ((c.left + c.right) / 2.0, (c.top + c.bottom) / 2.0);
                    if !taken.iter().any(|(_, r, _)| mid.0 > r.left && mid.0 < r.right && mid.1 > r.top && mid.1 < r.bottom) {
                        pen.fill(moved_by(self.scaled(c), 0.0, slid), 99.0 * s, pen.wash(0.07 * et))?;
                    }
                }
            }
        }
        self.held_at.set(None);
        // The glass of the buttons to add is laid last, so that everything else keeps the piece
        // it has (making one takes long enough to drop frames).
        let mut later = Vec::new();
        // A control with its marks and its name.
        let reach = |r: D2D_RECT_F| D2D_RECT_F { bottom: r.bottom + (NAME_H + 14.0) * s, ..grown(r, 14.0 * s) };
        for Cell { hit, item, r, scale, alpha } in self.soft_cells(et) {
            let spare = matches!(hit, Hit::Spare(_));
            let pieces = pen.pieces.borrow().len();
            // What's held is drawn on its own, over the panel, so it's whole past its edges.
            if self.carried(item) {
                self.held_at.set(Some((hit, item, r)));
                continue;
            }
            let room = self.room_for(&r);
            let shows = clear(Some(item), r).min(if spare { 1.0 } else { self.held_room(item, &r) });
            let strength = shows * alpha * if spare { room } else { 1.0 };
            let mut draw = || -> Result<()> {
                pen.alpha.set(strength);
                let drawn = sized(ctx, r, scale, || self.soft_cell(&pen, hit, item, r, et, true));
                pen.pieces.borrow_mut().iter_mut().skip(pieces).for_each(|p| p.scale = scale);
                drawn
            };
            if spare {
                crate::gfx::faded_in(ctx, strength, &reach(r), &mut draw)?;
                later.extend(pen.pieces.borrow_mut().drain(pieces..));
            } else if strength < 1.0 {
                // (Even unseen it's drawn, so that its glass keeps its place in the list.)
                crate::gfx::faded_in(ctx, strength, &reach(r), &mut draw)?
            } else {
                draw()?
            }
        }
        pen.alpha.set(1.0);
        for (i, &sl) in self.sliders.iter().enumerate() {
            // (With nothing to add, there's no room but over these.)
            let r = self.scaled(card(i, self.sliders_y()));
            let shows = clear(None, r);
            pen.alpha.set(shows);
            crate::gfx::faded_in(ctx, shows, &reach(r), || self.soft_slider(&pen, i, sl))?;
        }
        pen.alpha.set(1.0);
        self.soft_foot(&pen, et)?;
        pen.pieces.borrow_mut().append(&mut later);
        // (Laid down once this drawing is done: glass is drawn as well, and only one goes on at a time.)
        *self.pieces.borrow_mut() = pen.pieces.into_inner();
        Ok(())
    }

    /// How wide `t` is set in `look`, in pixels.
    pub(super) fn measured(&self, t: &str, look: Type) -> f32 {
        text_width(&self.dwrite, t, look, self.s)
    }

    pub(super) fn pen<'a>(&'a self, ctx: &'a ID2D1DeviceContext, lift: f32) -> Pen<'a> {
        Pen { ctx, write: &self.dwrite, s: self.s, lift, alpha: std::cell::Cell::new(1.0), dark_words: crate::topbar::dark_words(self.stage.panel()), light: !crate::settings::popup_dark(), pieces: RefCell::default(), within: None }
    }

    /// The controls as they are now (window pixels): yours, then while editing the ones to add;
    /// the held one last.
    fn soft_cells(&self, et: f32) -> Vec<Cell> {
        let mut cells: Vec<(Hit, Item)> = self.placed().into_iter().filter_map(|x| self.hit_of(x.0).map(|h| (h, x.0))).collect();
        // (While it changes, from the very first frame: their glass is made before anything moves.)
        if et > 0.0 || self.edit_anim.is_some() {
            cells.extend(self.spare_items().into_iter().enumerate().map(|(i, t)| (Hit::Spare(i), t)));
        }
        let rects = self.tile_rects();
        let dragged = self.drag.filter(|d| d.started);
        // (The held one is over the others.)
        cells.sort_by_key(|(_, t)| dragged.is_some_and(|d| d.item == *t) || self.resizing.is_some_and(|h| h.item == *t));
        cells
            .into_iter()
            .map(|(hit, item)| {
                let r = match dragged.filter(|d| d.item == item) {
                    Some(d) => self.drag_rect(&d),
                    None => self.pulled_rect(item, rects.iter().find(|x| x.0 == item).map_or_else(|| self.rect(hit), |x| x.1)),
                };
                if let Some(hop) = self.hops.iter().find(|h| h.item == item) {
                    return hop.cell(self.hopped(), hit, r, true);
                }
                let there = if let Hit::Spare(i) = hit { appeared(i, et) } else { 1.0 };
                Cell { hit, item, r, scale: 0.7 + 0.3 * there, alpha: there }
            })
            .collect()
    }

    /// How far along the controls that hop are.
    pub(super) fn hopped(&self) -> f32 {
        self.move_anim.map_or(1.0, |since| (since.elapsed().as_secs_f32() * 1000.0 / tile_ms()).min(1.0))
    }

    /// Open and at rest: makes the glass of the buttons to add, unseen. Made at the click on "Edit
    /// Controls", it held up the movement.
    pub(super) fn ready_to_edit(&self) {
        if !self.soft || !self.open || self.editing || self.sub.is_some() || self.edit_anim.is_some() || self.move_anim.is_some() {
            return;
        }
        let light = !crate::settings::popup_dark();
        let mut all = self.pieces.borrow().clone();
        let top = self.spares_y() + super::ADD_H;
        all.extend((0..self.spare_items().len()).map(|i| {
            let r = self.scaled(spare(i, top));
            Shard { alpha: 0.0, ..Shard::new(r, corner(r, self.s), plate(light)) }
        }));
        self.shards.borrow_mut().show(&self.gfx, &self.panel, &all);
    }

    /// A button to add waits until the sliders are out of its way (its name's too): how much
    /// of it shows.
    fn room_for(&self, r: &D2D_RECT_F) -> f32 {
        let s = self.s;
        let below = if self.sliders.is_empty() { f32::MAX } else { self.scaled(card(0, self.sliders_y())).top };
        ((below - r.bottom - (NAME_H - 2.0) * s) / (16.0 * s)).clamp(0.0, 1.0)
    }

    /// The same for one of yours, pushed down by what's held.
    fn held_room(&self, item: Item, r: &D2D_RECT_F) -> f32 {
        let held = self.carried(item) || self.resizing.is_some_and(|h| h.item == item);
        if held { 1.0 } else { self.above_sliders(r.bottom) }
    }

    /// One control in `r`, with what belongs to it: its name if it's one to add, and the marks
    /// for editing.
    fn soft_cell(&self, pen: &Pen, hit: Hit, item: Item, r: D2D_RECT_F, et: f32, marks: bool) -> Result<()> {
        let s = self.s;
        let spare = matches!(hit, Hit::Spare(_));
        let round = corner(r, s);
        let label = match item {
            Item::Tile(tile) => {
                self.soft_tile(pen, tile, r, hit, &live(), spare)?;
                crate::menu::title_case(tile.label())
            }
            Item::Playing if spare => {
                pen.glass(r, round, self.hover == Some(hit), self.pressed == Some(hit))?;
                pen.symbol(Symbol::Music, r, 26.0, pen.ink(0.75))?;
                crate::lang::t("Now Playing").into()
            }
            Item::Playing => {
                self.soft_playing(pen, r, hit)?;
                String::new()
            }
        };
        if spare {
            let name = D2D_RECT_F { left: r.left - 6.0 * s, top: r.bottom + 1.0 * s, right: r.right + 6.0 * s, bottom: r.bottom + (NAME_H + 1.0) * s };
            pen.loose(&label, name, SMALL, 0.9)?;
        }
        if marks {
            self.soft_badge(pen, r, spare, et)?;
            self.soft_arc(pen, r, round, spare, self.on_grip(item), et)?;
        }
        Ok(())
    }

    /// The pointer is on this control's corner, or is pulling it.
    fn on_grip(&self, item: Item) -> bool {
        self.resizing.map_or(self.hover == Some(Hit::Grip(item)), |held| held.item == item)
    }

    /// A frame while controls glide: each is on a picture of its own that Windows moves. Only
    /// what's new or changed size is drawn (all of it, the first time).
    pub(super) fn paint_gliding(&self) -> Result<()> {
        let (s, lift) = (self.s, self.lift());
        let et = self.edit_t.clamp(0.0, 1.0);
        let stale = self.glide.borrow().stale;
        // The panel's own picture now holds only who used the camera or microphone, if anyone.
        let main = if self.recent.is_some() { lift as i32 } else { 0 };
        if stale || self.glide.borrow().main != Some(main) {
            self.paint(false)?;
            let mut glide = self.glide.borrow_mut();
            glide.rest = self.pieces.borrow().clone();
            glide.main = Some(main);
        }
        // Room round a control for its badge, and the name under one to add.
        let edge = ((NAME_H + 4.0) * s).ceil();
        let (mut under, mut over) = (Vec::new(), Vec::new());
        let mut held = None;
        let below;
        {
            let glide = &mut *self.glide.borrow_mut();
            if stale {
                glide.cells.iter_mut().for_each(CellPic::redraw);
                glide.parts.iter_mut().flatten().for_each(|p| p.drawn = None);
            }
            below = self.glide_parts(glide, et, lift)?;
            let mut there = Vec::new();
            for Cell { hit, item, r, scale, alpha } in self.soft_cells(et) {
                if self.carried(item) {
                    held = Some((hit, item, r));
                    continue;
                }
                let i = match glide.cells.iter().position(|c| c.item == item) {
                    Some(i) => i,
                    None => {
                        let group = self.gfx.compositor.CreateContainerVisual()?;
                        glide.layer.Children()?.InsertAtTop(&group)?;
                        glide.cells.push(CellPic { item, group, scale: 1.0, forms: Vec::new(), disc: None, sign: None, badge: None, arc: None });
                        glide.cells.len() - 1
                    }
                };
                there.push(item);
                let pic = &mut glide.cells[i];
                let spare = matches!(hit, Hit::Spare(_));
                let shows = alpha * if spare { self.room_for(&r) } else { self.held_room(item, &r) };
                pic.group.SetOpacity(shows)?;
                if (scale, pic.scale) != (1.0, 1.0) {
                    pic.scale = scale;
                    pic.group.SetCenterPoint(windows::Foundation::Numerics::Vector3 { X: (r.left + r.right) / 2.0, Y: (r.top + r.bottom) / 2.0 + lift, Z: 0.0 })?;
                    pic.group.SetScale(windows::Foundation::Numerics::Vector3 { X: scale, Y: scale, Z: 1.0 })?;
                }
                let shard = self.glide_cell(pic, hit, item, r, et, edge)?;
                let to = if spare { &mut over } else { &mut under };
                to.push(Shard { alpha: shows, scale, ..shard });
            }
            for pic in &glide.cells {
                if !there.contains(&pic.item) {
                    pic.group.SetOpacity(0.0)?;
                }
            }
            under.append(&mut glide.rest.clone());
            under.extend(below);
            under.append(&mut over);
            if !std::mem::replace(&mut glide.shown, true) {
                glide.layer.SetIsVisible(true)?;
            }
        }
        *self.pieces.borrow_mut() = under;
        self.shards.borrow_mut().show(&self.gfx, &self.panel, &self.pieces.borrow());
        // The held one has its own picture already: moved, unless something changed.
        self.held_at.set(held);
        if held.is_none() {
            self.hide_held();
        } else if stale || self.held_drawn.borrow().is_none() {
            self.paint_held()?;
        } else {
            self.place_held();
        }
        Ok(())
    }

    /// Puts one gliding control where `r` says. Returns its glass, which changes size by itself;
    /// what's on it is the picture of the form it had, fading into the one of the form it takes.
    fn glide_cell(&self, pic: &mut CellPic, hit: Hit, item: Item, r: D2D_RECT_F, et: f32, edge: f32) -> Result<Shard> {
        let (s, lift) = (self.s, self.lift());
        let spare = matches!(hit, Hit::Spare(_));
        let of = |r: D2D_RECT_F| (r.right - r.left, r.bottom - r.top);
        let now = of(r);
        // (Where it ends up, not where it's got to.)
        let to = if spare { now } else { self.placed().into_iter().find(|x| x.0 == item).map_or(now, |x| of(self.scaled(x.1))) };
        let from = if spare { to } else { self.moves.iter().find(|x| x.0 == item).map_or(to, |x| of(x.1)) };
        let differ = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() + (a.1 - b.1).abs();
        // How far into the new form it is.
        let t = if differ(from, to) < 1.0 { 1.0 } else { (differ(now, from) / differ(to, from)).clamp(0.0, 1.0) };
        // A tile changing form keeps its icon: drawn by itself, it glides to its new place.
        let icon = match item {
            Item::Tile(tile) if !spare && differ(from, to) >= 1.0 => Some(tile),
            _ => None,
        };
        // (A form without its icon is another picture: a negative width tells them apart.)
        // (So is one to add, with its name below: a negative height.)
        let key = |v: (f32, f32)| ((v.0 * 4.0).round() as i32 * if icon.is_some() { -1 } else { 1 }, (v.1 * 4.0).round() as i32 * if spare { -1 } else { 1 });
        // One look is gone before the other comes: two sets of words over each other read as a
        // glitch. Both wait out the middle, where a gliding icon is still on its way.
        let mut shown = vec![(to, between(t, 0.6, 1.0))];
        if key(from) != key(to) {
            shown.push((from, between(1.0 - t, 0.6, 1.0)));
        }
        for &(dims, opacity) in &shown {
            let at = match pic.forms.iter().position(|f| f.key == key(dims)) {
                Some(at) => at,
                None => {
                    let form = self.form_pic(&pic.group, 0, key(dims))?;
                    pic.forms.push(form);
                    pic.forms.len() - 1
                }
            };
            let size = ((dims.0 + edge * 2.0).ceil() as i32, (dims.1 + edge * 2.0).ceil() as i32);
            let form = &mut pic.forms[at];
            let inside = D2D_RECT_F { left: edge, top: edge, right: edge + dims.0, bottom: edge + dims.1 };
            self.layer.set(if icon.is_some() { BARE } else { WHOLE });
            let drawn = self.draw_form(form, size, &|pen| self.soft_cell(pen, hit, item, inside, et, false));
            self.layer.set(WHOLE);
            drawn?;
            // A round button's sign keeps to the middle; words and the rest keep to the corner.
            let round = (dims.0 - dims.1).abs() < 1.0 && dims.0 < (CELL + 8.0) * s;
            let (x, y) = if round { ((r.left + r.right - dims.0) / 2.0, (r.top + r.bottom - dims.1) / 2.0) } else { (r.left, r.top) };
            let (x, y) = (x - edge, y - edge);
            form.sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: x, Y: y + lift, Z: 0.0 })?;
            form.sprite.SetOpacity(opacity)?;
            // (On the way, nothing shows past the glass.)
            let cut = |over: f32| if t < 1.0 { over.max(0.0) } else { 0.0 };
            form.clip.SetLeftInset(cut(r.left - x))?;
            form.clip.SetTopInset(cut(r.top - y))?;
            form.clip.SetRightInset(cut(x + size.0 as f32 - r.right))?;
            form.clip.SetBottomInset(cut(y + size.1 as f32 - r.bottom))?;
        }
        for form in &pic.forms {
            if !shown.iter().any(|&(dims, _)| key(dims) == form.key) {
                form.sprite.SetOpacity(0.0)?;
            }
        }
        if let Some(tile) = icon {
            let (a, b) = (icon_place(from, now, s), icon_place(to, now, s));
            let [cx, cy, sign, disc, circle] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            let side = (SIGN_BOX * s).ceil();
            for (slot, layer, shown, opacity) in [(&mut pic.disc, DISC, disc / (SIGN_BOX * s), circle), (&mut pic.sign, SIGN, sign / (SIGN_SIZE * s), 1.0)] {
                if slot.is_none() {
                    *slot = Some(self.form_pic(&pic.group, 1, (0, 0))?);
                }
                let Some(part) = slot else { continue };
                self.layer.set(layer);
                let inside = D2D_RECT_F { left: 0.0, top: 0.0, right: side, bottom: side };
                let drawn = self.draw_form(part, (side as i32, side as i32), &|pen| self.soft_tile(pen, tile, inside, hit, &live(), false));
                self.layer.set(WHOLE);
                drawn?;
                part.sprite.SetScale(windows::Foundation::Numerics::Vector3 { X: shown, Y: shown, Z: 1.0 })?;
                part.sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: r.left + cx - side * shown / 2.0, Y: r.top + lift + cy - side * shown / 2.0, Z: 0.0 })?;
                part.sprite.SetOpacity(opacity)?;
            }
        } else {
            for part in pic.disc.iter().chain(&pic.sign) {
                part.sprite.SetOpacity(0.0)?;
            }
        }
        // The marks follow their corners.
        let marked = if et > 0.05 { 1.0 } else { 0.0 };
        if let Some(mark) = &pic.badge {
            mark.sprite.SetOpacity(marked)?;
        }
        // (One to add has no corner to pull.)
        if let Some(mark) = &pic.arc {
            mark.sprite.SetOpacity(if spare { 0.0 } else { marked })?;
        }
        if et > 0.05 {
            let round = corner(D2D_RECT_F { left: 0.0, top: 0.0, right: to.0, bottom: to.1 }, s);
            let m = edge.max((round + 8.0 * s).ceil());
            let side = ((m * 2.0) as i32, (m * 2.0) as i32);
            if pic.badge.is_none() {
                pic.badge = Some(self.form_pic(&pic.group, 1, (0, 0))?);
            }
            if let Some(badge) = &mut pic.badge {
                // (Plus or minus.)
                let sign = (spare as i32, 0);
                if badge.key != sign {
                    (badge.key, badge.drawn) = (sign, false);
                }
                self.draw_form(badge, side, &|pen| self.soft_badge(pen, D2D_RECT_F { left: m, top: m, right: m * 2.0, bottom: m * 2.0 }, spare, et))?;
                badge.sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: r.left - m, Y: r.top + lift - m, Z: 0.0 })?;
            }
            if !spare {
                if pic.arc.is_none() {
                    pic.arc = Some(self.form_pic(&pic.group, 1, (0, 0))?);
                }
                if let Some(arc) = &mut pic.arc {
                    // (Its corner is one radius whatever the form, once that's drawn.)
                    let hot = self.on_grip(item);
                    let rounded = ((round * 4.0).round() as i32, hot as i32);
                    if arc.key != rounded {
                        (arc.key, arc.drawn) = (rounded, false);
                    }
                    self.draw_form(arc, side, &|pen| self.soft_arc(pen, D2D_RECT_F { left: m - (round * 2.0).max(m), top: m - (round * 2.0).max(m), right: m, bottom: m }, round, spare, hot, et))?;
                    arc.sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: r.right - m, Y: r.bottom + lift - m, Z: 0.0 })?;
                }
            }
        }
        let glass = D2D_RECT_F { top: r.top + lift, bottom: r.bottom + lift, ..r };
        Ok(Shard::new(glass, corner(r, s), plate(!crate::settings::popup_dark())))
    }

    /// A new, empty picture in `group`: at the bottom (0) or on top of what's there.
    fn form_pic(&self, group: &ContainerVisual, on_top: i32, key: (i32, i32)) -> Result<FormPic> {
        let (surface, sprite) = self.picture()?;
        let clip = self.gfx.compositor.CreateInsetClip()?;
        sprite.SetClip(&clip)?;
        if on_top == 0 { group.Children()?.InsertAtBottom(&sprite)? } else { group.Children()?.InsertAtTop(&sprite)? }
        Ok(FormPic { key, surface, sprite, clip, size: (0, 0), drawn: false })
    }

    /// Draws a picture of `size`, if it isn't drawn.
    fn draw_form(&self, form: &mut FormPic, size: (i32, i32), draw: &dyn Fn(&Pen) -> Result<()>) -> Result<()> {
        if form.size != size {
            form.surface.Resize(windows::Graphics::SizeInt32 { Width: size.0, Height: size.1 })?;
            form.sprite.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            form.size = size;
            form.drawn = false;
        }
        if form.drawn {
            return Ok(());
        }
        let interop: ICompositionDrawingSurfaceInterop = form.surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        let pen = self.pen(&ctx, 0.0);
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        let result = draw(&pen);
        drawing.end()?;
        result?;
        form.drawn = true;
        Ok(())
    }

    /// The parts round the controls, each drawn only when what it shows changes and moved
    /// otherwise. Returns their glass, where it is now.
    fn glide_parts(&self, glide: &mut Glide, et: f32, lift: f32) -> Result<Vec<Shard>> {
        let s = self.s;
        let adding = et > 0.0;
        let wide = |top: f32, bottom: f32| D2D_RECT_F { left: 0.0, top, right: (W * s).ceil(), bottom };
        // The faint circles in the places that are empty: they stay put.
        let rows = self.shown_rows();
        let mut empty = 0u64;
        if adding {
            let taken = self.placed();
            for i in 0..(rows * 4).min(64) {
                let c = cell((i % 4, i / 4), Size::Small);
                let mid = ((c.left + c.right) / 2.0, (c.top + c.bottom) / 2.0);
                if !taken.iter().any(|(_, r, _)| mid.0 > r.left && mid.0 < r.right && mid.1 > r.top && mid.1 < r.bottom) {
                    empty |= 1 << i;
                }
            }
        }
        let landing = self.landing();
        // (Which places are empty, and where the carried one lands.)
        let shows = landing.map_or(empty, |r| empty ^ ((r.left as u64) << 48) ^ ((r.top as u64) << 32) ^ (1 << 63));
        let slid = (self.slid * (1.0 - self.moved())).round();
        let places = (shows != 0).then(|| wide(slid + self.scaled(cell((0, 0), Size::Small)).top.floor(), slid + self.scaled(cell((3, rows - 1), Size::Small)).bottom.ceil()));
        self.glide_part(glide, PLACES, places, lift, 1.0, shows, &|pen| {
            if let Some(r) = landing {
                pen.fill(moved_by(r, 0.0, slid), corner(r, s), pen.wash(0.16 * et))?;
            }
            for i in (0..64).filter(|i| empty & (1 << i) != 0) {
                pen.fill(moved_by(self.scaled(cell((i % 4, i / 4), Size::Small)), 0.0, slid), 99.0 * s, pen.wash(0.07 * et))?;
            }
            Ok(())
        })?;
        let none = adding && self.spare_items().is_empty();
        let add_y = self.add_y();
        let heading = adding.then(|| wide(add_y, add_y + ADD_H * s));
        self.glide_part(glide, HEADING, heading, lift, between(et, 0.25, 1.0) * self.above_sliders(add_y + (ADD_H - 4.0) * s), none as u64, &|pen| {
            let title = if none { crate::lang::t("Every Control Is Shown") } else { crate::lang::t("Add a Control") };
            pen.loose(title, D2D_RECT_F { left: (SIDE + 2.0) * s, top: add_y + 2.0 * s, right: (W - SIDE) * s, bottom: add_y + (ADD_H - 4.0) * s }, NAME, 0.92)
        })?;
        // The sliders and the buttons under them move together.
        let edit = self.rect(Hit::Edit);
        let top = if self.sliders.is_empty() { edit.top } else { self.scaled(card(0, self.sliders_y())).top };
        let under = wide(top - 8.0 * s, edit.bottom + 8.0 * s);
        self.glide_part(glide, BELOW, Some(under), lift, 1.0, self.sliders.len() as u64, &|pen| {
            for (i, &sl) in self.sliders.iter().enumerate() {
                self.soft_slider(pen, i, sl)?;
            }
            self.soft_foot(pen, et)
        })
    }

    /// Shows a part in `r` (before the lift), or hides it (none).
    #[allow(clippy::too_many_arguments)]
    fn glide_part(&self, glide: &mut Glide, at: usize, r: Option<D2D_RECT_F>, lift: f32, opacity: f32, shows: u64, draw: &dyn Fn(&Pen) -> Result<()>) -> Result<Vec<Shard>> {
        let Some(r) = r else {
            if let Some(part) = &glide.parts[at] {
                part.sprite.SetOpacity(0.0)?;
            }
            return Ok(Vec::new());
        };
        if glide.parts[at].is_none() {
            let (surface, sprite) = self.picture()?;
            // (Under the controls: one being added passes over the sliders.)
            glide.layer.Children()?.InsertAtBottom(&sprite)?;
            glide.parts[at] = Some(PartPic { surface, sprite, size: (0, 0), drawn: None, pieces: Vec::new() });
        }
        let Some(part) = glide.parts[at].as_mut() else { return Ok(Vec::new()) };
        let room = |v: f32| (v / 64.0).ceil().max(1.0) as i32 * 64;
        let size = (room(r.right - r.left).max(part.size.0), room(r.bottom - r.top).max(part.size.1));
        if part.size != size {
            part.surface.Resize(windows::Graphics::SizeInt32 { Width: size.0, Height: size.1 })?;
            part.sprite.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            part.size = size;
            part.drawn = None;
        }
        if part.drawn != Some(shows) {
            let interop: ICompositionDrawingSurfaceInterop = part.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            let pen = self.pen(&ctx, lift);
            unsafe {
                ctx.SetDpi(96.0, 96.0);
                ctx.SetTransform(&Matrix3x2::translation(off.x as f32 - r.left, off.y as f32 - r.top));
                ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            }
            let result = draw(&pen);
            drawing.end()?;
            result?;
            part.pieces = pen.pieces.into_inner();
            for p in &mut part.pieces {
                p.rect = moved_by(p.rect, -r.left, -(r.top + lift));
            }
            part.drawn = Some(shows);
        }
        part.sprite.SetOffset(windows::Foundation::Numerics::Vector3 { X: r.left, Y: r.top + lift, Z: 0.0 })?;
        part.sprite.SetOpacity(opacity)?;
        Ok(part.pieces.iter().map(|p| Shard { rect: moved_by(p.rect, r.left, r.top + lift), ..*p }).collect())
    }

    /// An empty picture, shown from its own top left corner.
    fn picture(&self) -> Result<(CompositionDrawingSurface, SpriteVisual)> {
        let compositor = &self.gfx.compositor;
        let surface = self.gfx.new_surface(1.0, 1.0)?;
        let brush = compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        let sprite = compositor.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        Ok((surface, sprite))
    }

    /// While editing: the badge that takes a control away (or adds it), at its top left corner.
    fn soft_badge(&self, pen: &Pen, r: D2D_RECT_F, spare: bool, et: f32) -> Result<()> {
        let s = self.s;
        // (A little past full size, then back. Going, they're away before the rest has settled.)
        let et = between(et, 0.12, 0.8);
        let pop = et * (1.0 + 0.6 * (std::f32::consts::PI * et).sin());
        if pop > 0.05 {
            // A small badge: − takes the control away, + adds it.
            let (x, y, k) = (r.left + 8.0 * s, r.top + 8.0 * s, 9.5 * s * pop);
            let badge = D2D_RECT_F { left: x - k, top: y - k, right: x + k, bottom: y + k };
            pen.fill(badge, k, if spare { hex(0x34C759, 1.0) } else { hex(0xD6D4D6, 1.0) })?;
            pen.symbol(if spare { Symbol::Plus } else { Symbol::Minus }, badge, 12.0 * pop, if spare { hex(0xFFFFFF, 1.0) } else { hex(0x3A3638, 1.0) })?;
        }
        Ok(())
    }

    /// The thick curve on a control's corner: pull it to resize.
    fn soft_arc(&self, pen: &Pen, r: D2D_RECT_F, round: f32, spare: bool, hot: bool, et: f32) -> Result<()> {
        let s = self.s;
        let et = between(et, 0.12, 0.8);
        if !spare && et > 0.0 {
            let (cx, cy, out) = (r.right - round, r.bottom - round, round - s);
            // Under the pointer it's thicker, longer and brighter: it can be pulled.
            let (sweep, thick, alpha) = if hot { ((8.0, 82.0), 10.0, 1.0) } else { ((18.0, 72.0), 7.0, 0.82) };
            pen.arc((cx, cy), out, sweep, thick * s, pen.wash(et * alpha))?;
        }
        Ok(())
    }

    /// This one is shown in the carry window: held, or on its way home.
    fn carried(&self, item: Item) -> bool {
        self.returning == Some(item) || self.drag.is_some_and(|d| d.started && d.item == item)
    }

    /// Where the carry window goes for a control in `r`, its margin included.
    fn carry_at(&self, r: D2D_RECT_F) -> (i32, i32) {
        let (panel, edge) = (self.stage.panel(), (12.0 * self.s).ceil());
        // (In a mirrored panel `r` counts from the right, and the carry window reaches that far too.)
        let left = if crate::gfx::is_mirrored(self.hwnd) { panel.right - (r.right + edge).round() as i32 } else { panel.left + (r.left - edge).round() as i32 };
        (left, panel.top + (r.top + self.lift() - edge).round() as i32)
    }

    /// How big the Windows looks' carried tile's window is: a margin, and its name under it.
    pub(super) fn win_held_size(&self, r: D2D_RECT_F) -> (i32, i32) {
        let edge = (12.0 * self.s).ceil();
        ((r.right - r.left + edge * 2.0).ceil() as i32, (r.bottom - r.top + edge * 2.0 + super::LABEL_H * self.s).ceil() as i32)
    }

    pub(super) fn show_win_held(&self, r: D2D_RECT_F, size: (i32, i32)) {
        self.carry.shards.borrow_mut().show(&self.carry.gfx, &self.carry.root, &[]);
        let _ = self.carry.sprite.SetOpacity(1.0);
        let _ = self.carry.root.SetIsVisible(true);
        self.carry.place(self.carry_at(r), size);
        *self.held_drawn.borrow_mut() = Some(Held { size: (r.right - r.left, r.bottom - r.top) });
    }

    /// Draws the held control on its own surface, with its own piece of glass under it, in its
    /// own window. (After the panel: only one drawing at a time.)
    pub(super) fn paint_held(&self) -> Result<()> {
        let Some((hit, item, r)) = self.held_at.get() else {
            self.hide_held();
            return Ok(());
        };
        let (s, lift) = (self.s, self.lift());
        let edge = (12.0 * s).ceil();
        let (w, h) = ((r.right - r.left + edge * 2.0).ceil(), (r.bottom - r.top + edge * 2.0).ceil());
        self.held_surface.Resize(windows::Graphics::SizeInt32 { Width: w as i32, Height: h as i32 })?;
        let l = live();
        let interop: ICompositionDrawingSurfaceInterop = self.held_surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        let pen = Pen { ctx: &ctx, write: &self.dwrite, s, lift, alpha: std::cell::Cell::new(1.0), dark_words: false, light: !crate::settings::popup_dark(), pieces: RefCell::default(), within: None };
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 - (r.left - edge), off.y as f32 - (r.top - edge)));
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        let round = corner(r, s);
        let result = (|| -> Result<()> {
            match item {
                Item::Tile(tile) => self.soft_tile(&pen, tile, r, hit, &l, false)?,
                Item::Playing => self.soft_playing(&pen, r, hit)?,
            }
            self.soft_badge(&pen, r, false, 1.0)?;
            self.soft_arc(&pen, r, round, false, self.on_grip(item), 1.0)
        })();
        drawing.end()?;
        result?;
        // (The glass, from the carry window's own corner.)
        let mut pieces = pen.pieces.into_inner();
        for p in &mut pieces {
            p.rect = moved_by(p.rect, edge - r.left, edge - (r.top + lift));
        }
        self.carry.root.SetOffset(windows::Foundation::Numerics::Vector3 { X: 0.0, Y: 0.0, Z: 0.0 })?;
        self.carry.shards.borrow_mut().show(&self.carry.gfx, &self.carry.root, &pieces);
        self.carry.sprite.SetOpacity(1.0)?;
        self.carry.root.SetIsVisible(true)?;
        self.carry.place(self.carry_at(r), (w as i32, h as i32));
        self.carry.root.SetCenterPoint(windows::Foundation::Numerics::Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
        if self.held_drawn.borrow().is_none() && self.drag.is_some() {
            self.carry.pick_up();
        }
        *self.held_drawn.borrow_mut() = Some(Held { size: (r.right - r.left, r.bottom - r.top) });
        Ok(())
    }

    /// The held control follows the mouse: its window moves, nothing is drawn again.
    pub(super) fn place_held(&self) {
        let r = match self.drag.filter(|d| d.started) {
            Some(d) => self.drag_rect(&d),
            None => {
                let Some((_, _, r)) = self.held_at.get() else { return };
                r
            }
        };
        let size = (r.right - r.left, r.bottom - r.top);
        let same = self.held_drawn.borrow().as_ref().is_some_and(|h| (h.size.0 - size.0).abs() < 0.5 && (h.size.1 - size.1).abs() < 0.5);
        if !same {
            self.draw();
            return;
        }
        let edge = (12.0 * self.s).ceil();
        self.carry.place(self.carry_at(r), ((size.0 + edge * 2.0).ceil() as i32, (size.1 + edge * 2.0).ceil() as i32));
    }

    pub(super) fn hide_held(&self) {
        if self.held_drawn.borrow_mut().take().is_some() {
            // Off the screen together with the panel's own picture of it coming on: a window
            // hides at once, and the control would be nowhere until that picture shows.
            let _ = self.carry.root.SetIsVisible(false);
            self.carry.lie_flat();
            unsafe { SetTimer(self.hwnd, super::TIMER_CARRY, 150, None) };
        }
    }

    pub(super) fn scaled(&self, r: D2D_RECT_F) -> D2D_RECT_F {
        let (s, down) = (self.s, self.head());
        D2D_RECT_F { left: r.left * s, top: (r.top + down) * s, right: r.right * s, bottom: (r.bottom + down) * s }
    }
}

/// A brightness slider's name: with more than one display, a number says which one (left to
/// right, counted among the brightness sliders).
pub(super) fn display_title(sliders: &[Slider], sl: Slider) -> String {
    let screens = || sliders.iter().filter(|x| matches!(x, Slider::Brightness(_)));
    match screens().position(|&x| x == sl) {
        Some(i) if screens().count() > 1 => crate::lang::tf("Display {}", &[&(i + 1)]),
        _ => crate::lang::t("Display").into(),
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
fn with_nothing_resized_the_controls_are_where_they_have_always_been() {
    for n in 2..=crate::tiles::ALL.len() {
        let mut sizes: Vec<Size> = (0..n).map(|i| default_size(i, n)).collect();
        sizes.insert(1, Size::Large);
        let mut at = pack(&sizes, None);
        assert_eq!(at.remove(1), (2, 0));
        for (i, p) in at.into_iter().enumerate() {
            let old = match i {
                0 | 1 => (0, i),
                2 => (0, 2),
                3 | 4 => (i - 1, 2),
                5 | 6 => (i - 5, 3),
                7 => (2, 3),
                _ => ((i - 8) % 4, 4 + (i - 8) / 4),
            };
            assert_eq!(p, old, "button {i} of {n}");
        }
    }
}

#[test]
fn any_mix_of_sizes_keeps_everything_apart_and_inside() {
    let apart = |a: &D2D_RECT_F, b: &D2D_RECT_F| a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;
    let mixes = [Size::Small, Size::Medium, Size::Large, Size::Wide];
    for seed in 0..256usize {
        let sizes: Vec<Size> = (0..7).map(|i| mixes[(seed * 7 + i * i * 3 + seed / (i + 1)) % 4]).collect();
        let pin = (seed % 2 == 0).then_some((seed % 7, seed % 4, seed % 3));
        let all: Vec<D2D_RECT_F> = pack(&sizes, pin).into_iter().zip(&sizes).map(|(p, &z)| cell(p, z)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a.left >= SIDE - 0.1 && a.right <= SIDE + GRID + 0.1);
            assert!(all[i + 1..].iter().all(|b| apart(a, b)), "{sizes:?} {pin:?}");
        }
    }
}

#[test]
fn a_corner_is_pulled_to_each_size() {
    let tile = Item::Tile(Tile::Wifi);
    let from = (SIDE, TOP);
    let at = |x: f32, y: f32| (from.0 + x, from.1 + y);
    assert_eq!(pulled(tile, at(60.0, 60.0), from, 0, Size::Medium, ROOM), Size::Small);
    assert_eq!(pulled(tile, at(140.0, 60.0), from, 0, Size::Small, ROOM), Size::Medium);
    assert_eq!(pulled(tile, at(140.0, 140.0), from, 0, Size::Small, ROOM), Size::Large);
    // In the last column: down for large, past the edge for wide.
    let last = (SIDE + 3.0 * STEP, TOP);
    assert_eq!(pulled(tile, (SIDE + GRID, TOP + 60.0), last, 3, Size::Small, ROOM), Size::Small);
    assert_eq!(pulled(tile, (SIDE + GRID + 8.0, TOP + 60.0), last, 3, Size::Small, ROOM), Size::Medium);
    assert_eq!(pulled(tile, (SIDE + GRID, TOP + 140.0), last, 3, Size::Small, ROOM), Size::Large);
    let side = (SIDE + 2.0 * STEP, TOP);
    assert_eq!(pulled(Item::Playing, (SIDE + GRID, TOP + 140.0), side, 2, Size::Large, ROOM), Size::Large);
    assert_eq!(pulled(Item::Playing, (SIDE + GRID + 8.0, TOP + 140.0), side, 2, Size::Large, ROOM), Size::Wide);
    assert_eq!(pulled(Item::Playing, (SIDE + GRID - 40.0, TOP + 60.0), side, 2, Size::Wide, ROOM), Size::Medium);
}

#[test]
fn the_buttons_stay_on_their_cards_and_the_bottom_row_in_order() {
    for size in Size::PLAYING {
        let card = cell((0, 0), size);
        for b in [0, 1, 2].map(|i| play_button(i, card, size)) {
            assert!(b.right - b.left < 1.0 || (b.left >= card.left && b.right <= card.right && b.bottom <= card.bottom), "{size:?}");
        }
    }
    for battery in [false, true] {
        let mut row = vec![foot(Hit::Edit, 0.0, battery), foot(Hit::Settings, 0.0, battery), foot(Hit::Power, 0.0, battery)];
        if battery {
            row.insert(0, foot(Hit::Battery, 0.0, battery));
        }
        assert!(row.windows(2).all(|w| w[0].right <= w[1].left) && row[0].left >= SIDE && row[row.len() - 1].right <= SIDE + GRID);
    }
}

#[test]
fn resizing_one_control_leaves_the_others_where_they_are() {
    use Size::{Large as L, Medium as M, Small as S};
    let before = pack_kept(&[M, M, S, S, M], &[], None);
    let kept: Vec<_> = before.iter().copied().map(Some).collect();
    // Nothing to make room for: nothing moves.
    assert_eq!(pack_kept(&[M, M, S, S, M], &kept, None), before);
    // The second grows: only what it covers moves, further down.
    let pin = Some((1, before[1].0, before[1].1));
    let grown = pack_kept(&[M, L, S, S, M], &kept, pin);
    assert_eq!(grown[..4], before[..4]);
    assert!(grown[4].1 > before[4].1);
    // Back to its size, everything is back where it was.
    assert_eq!(pack_kept(&[M, M, S, S, M], &kept, pin), before);
    // A row left with nothing in it closes up.
    assert_eq!(pack_kept(&[M, M], &[Some((0, 0)), Some((0, 5))], None), [(0, 0), (0, 1)]);
}

#[test]
fn only_what_shows_where_it_is_painted_again_is_drawn() {
    let card = at(10.0, 300.0, 280.0, 60.0);
    // All of it is painted: everything is drawn.
    assert!(seen(None, &at(10.0, 10.0, 60.0, 60.0), 0.0));
    // Only the slider's card: what's in it and what reaches into it, and nothing else.
    assert!(seen(Some(card), &at(20.0, 310.0, 100.0, 18.0), 0.0));
    assert!(seen(Some(card), &at(20.0, 280.0, 20.0, 18.0), 4.0));
    assert!(!seen(Some(card), &at(20.0, 280.0, 20.0, 18.0), 1.0));
    assert!(!seen(Some(card), &at(10.0, 10.0, 60.0, 60.0), 14.0));
}
