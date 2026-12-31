//! The Windows looks share a three-column grid. Only the chosen buttons span cells.
use super::*;

const WIDTH: f32 = (W - SIDE * 2.0 - TILE_GAP * 2.0) / 3.0;
const STEP: f32 = WIDTH + TILE_GAP;

fn cell((col, row): (usize, usize), size: Size) -> D2D_RECT_F {
    let (w, h) = size.cells();
    let left = SIDE + col as f32 * STEP;
    let top = TILE_Y + row as f32 * PITCH;
    D2D_RECT_F { left, top, right: left + WIDTH + (w - 1) as f32 * STEP, bottom: top + TILE_H + (h - 1) as f32 * PITCH }
}

pub(super) fn spare(i: usize, top: f32) -> D2D_RECT_F {
    let r = cell((i % 3, i / 3), Size::Small);
    let top = top + (r.top - TILE_Y);
    D2D_RECT_F { top, bottom: top + TILE_H, ..r }
}

fn grid(items: &[(Item, Size)], pin: Option<(usize, usize, usize)>) -> Vec<(Item, D2D_RECT_F, Size)> {
    let sizes: Vec<_> = items.iter().map(|x| x.1).collect();
    soft::pack_columns::<3>(&sizes, &[], pin).into_iter().zip(items).map(|(p, &(item, size))| (item, cell(p, size), size)).collect()
}

/// `items` in the order they read while `pin` is held.
fn as_read(items: &[(Item, Size)], pin: (usize, usize, usize)) -> Vec<(Item, Size)> {
    let mut all = grid(items, Some(pin));
    all.sort_by_key(|x| (position(x.1).1, position(x.1).0));
    all.into_iter().map(|x| (x.0, x.2)).collect()
}

/// Windows mirrors both the surface and mouse messages. Only screen coordinates need turning.
pub(super) fn screen_x(panel: RECT, x: f32, rtl: bool) -> f32 {
    if rtl { panel.right as f32 - x } else { panel.left as f32 + x }
}

pub(super) fn position(r: D2D_RECT_F) -> (usize, usize) {
    (((r.left - SIDE) / STEP).round() as usize, ((r.top - TILE_Y) / PITCH).round() as usize)
}

fn dimensions(r: D2D_RECT_F) -> (f32, f32) {
    (r.right - r.left, r.bottom - r.top)
}

pub(super) fn rows(grid: &[(Item, D2D_RECT_F, Size)]) -> f32 {
    grid.iter().map(|x| position(x.1).1 + x.2.cells().1).max().unwrap_or(0) as f32
}

pub(super) fn carry_size(scale: f32) -> SizeInt32 {
    let (w, h) = dimensions(cell((0, 0), Size::Large));
    let margin = 2.0 * (12.0 * scale).ceil();
    let pixels = |dips: f32| ((dips + soft::GIVE_MOST) * scale + margin).ceil() as i32;
    SizeInt32 { Width: pixels(w), Height: pixels(h + LABEL_H) }
}

impl Resize {
    fn extent(self) -> (f32, f32) {
        let (w, h) = dimensions(self.start);
        (w + self.pull.0, h + self.pull.1)
    }

    pub(super) fn win_rect(self) -> D2D_RECT_F {
        let (w, h) = self.extent();
        let (mw, mh) = dimensions(cell((0, 0), Size::Large));
        let right = self.start.left + soft::give(w, WIDTH, mw, soft::GIVE_MOST);
        let bottom = self.start.top + soft::give(h, TILE_H, mh, soft::GIVE_MOST);
        D2D_RECT_F { right, bottom, ..self.start }
    }

    pub(super) fn win_size(self, preview: Option<Size>) -> Size {
        let (w, h) = self.extent();
        // The next row starts below the label. On release just use the halfway marks.
        let beyond = |length: f32, small: f32, step: f32, was: bool| match preview {
            Some(_) => length > step + (soft::ROOM.0 - soft::STEP) - if was { soft::ROOM.1 } else { 0.0 },
            None => length > small + step / 2.0,
        };
        let sizes = self.item.sizes();
        if beyond(h, TILE_H, PITCH, preview == Some(Size::Large)) {
            sizes[2]
        } else if beyond(w, WIDTH, STEP, preview != Some(Size::Small)) {
            sizes[1]
        } else {
            sizes[0]
        }
    }
}

impl Quick {
    pub(super) fn clear_preview(&mut self) {
        self.preview = None;
        self.pull_pending.set(false);
    }

    pub(super) fn win_grid(&self) -> Vec<(Item, D2D_RECT_F, Size)> {
        let mut items: Vec<_> = self.visible_tiles().map(|(_, t)| (Item::Tile(t), self.win_sizes.get(t))).collect();
        let pin = self.resizing.and_then(|held| {
            let i = items.iter().position(|x| x.0 == held.item)?;
            items[i].1 = self.preview?;
            Some((i, held.col, held.row))
        });
        grid(&items, pin)
    }

    /// The tiles as they read with the held one still where it is, now `size`: in that order it
    /// stays there once it's let go of, where it would have hopped to the next row.
    pub(super) fn order_around(&self, held: Resize, size: Size) -> Vec<Tile> {
        let mut items: Vec<_> = self.visible_tiles().map(|(_, t)| (Item::Tile(t), self.win_sizes.get(t))).collect();
        let Some(i) = items.iter().position(|x| x.0 == held.item) else { return self.visible_tiles().map(|x| x.1).collect() };
        items[i].1 = size;
        as_read(&items, (i, held.col, held.row)).into_iter().filter_map(|x| if let Item::Tile(t) = x.0 { Some(t) } else { None }).collect()
    }

    /// A wide button may not fit where a small one was. Compare the places it
    /// can actually land, so reflow never sends it back under a stationary mouse.
    pub(super) fn drop_index(&self, shown: &[Tile], from: usize, r: D2D_RECT_F) -> usize {
        let mut items: Vec<_> = shown.iter().map(|&t| (Item::Tile(t), self.win_sizes.get(t))).collect();
        let uniform = items.iter().all(|x| x.1 == Size::Small);
        let held = items.remove(from);
        let mut distance = |to: usize| {
            let place = if uniform {
                cell((to % 3, to / 3), Size::Small)
            } else {
                items.insert(to, held);
                let place = grid(&items, None)[to].1;
                items.remove(to);
                place
            };
            let q = self.scaled(place);
            (q.left - r.left).powi(2) + (q.top - r.top).powi(2)
        };
        let mut best = (from, distance(from));
        for i in 0..shown.len() {
            if i != from {
                let d = distance(i);
                if d < best.1 {
                    best = (i, d);
                }
            }
        }
        best.0
    }

    pub(super) fn button(&self, item: Item) -> (D2D_RECT_F, Size) {
        if self.soft {
            return self.place_of(item);
        }
        self.win_grid().into_iter().find(|x| x.0 == item).map_or((D2D_RECT_F::default(), Size::Small), |x| (x.1, x.2))
    }

    pub(super) fn set_size(&mut self, item: Item, size: Size) {
        if self.soft {
            self.resize_now(item, size);
        } else if let Item::Tile(tile) = item {
            self.win_sizes.set(tile, size);
            self.settling = true;
        }
    }
}

/// One moving symbol and one column of text. Give the symbol room before bringing
/// the caption up from below, then centre the words under it as the second row opens.
/// The arrow on the side of a tile that both switches and opens a submenu: nothing on one that
/// only does one of them, or is too small for two.
pub(super) fn opener(item: crate::tiles::Item, r: D2D_RECT_F) -> D2D_RECT_F {
    if !super::sub::switches(item) || r.right - r.left < 80.0 {
        return D2D_RECT_F::default();
    }
    D2D_RECT_F { left: r.right - 28.0, ..r }
}

pub(super) struct Face {
    pub icon: D2D_RECT_F,
    pub name: Option<D2D_RECT_F>,
    pub detail: Option<D2D_RECT_F>,
    pub across: f32,
    pub tall: f32,
}

fn progress(r: D2D_RECT_F, s: f32) -> (f32, f32) {
    let (w, h) = dimensions(r);
    let between = |v: f32, small: f32, step: f32| ((v / s - small - 8.0) / (step - 16.0)).clamp(0.0, 1.0);
    (between(w, WIDTH, STEP), between(h, TILE_H, PITCH))
}

pub(super) fn caption(r: D2D_RECT_F, s: f32) -> f32 {
    let (across, tall) = progress(r, s);
    LABEL_H * (1.0 - across.max(tall))
}

pub(super) fn face(r: D2D_RECT_F, s: f32, has_detail: bool) -> Face {
    let (w, h) = dimensions(r);
    let (across, tall) = progress(r, s);
    let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
    let side = across * (1.0 - tall);
    let cx = r.left + mix(w / 2.0, 26.0 * s, side);
    let cy = r.top + h / 2.0 - 22.0 * s * tall;
    let icon = D2D_RECT_F { left: cx - 18.0 * s, right: cx + 18.0 * s, top: cy - 15.0 * s, bottom: cy + 15.0 * s };
    let inside = across.max(tall);
    let line = 18.0 * s;
    let centre = mix(r.bottom + 13.0 * s, r.top + h / 2.0 + 17.0 * s * tall, inside);
    let top = centre - line * (0.5 + if has_detail { 0.5 * inside } else { 0.0 });
    let beside = ((icon.bottom + 5.0 * s - top) / (5.0 * s)).clamp(0.0, 1.0);
    let left = mix(r.left + 12.0 * s, icon.right + 4.0 * s, beside);
    let right = r.right - (12.0 + 10.0 * beside) * s;
    let fits = right - left >= 40.0 * s && top >= r.top + 2.0 * s;
    let name = (fits && top + line <= r.bottom + caption(r, s) * s)
        .then_some(D2D_RECT_F { left, right, top, bottom: top + line });
    let detail = (fits && has_detail && top + 2.0 * line <= r.bottom - 2.0 * s)
        .then_some(D2D_RECT_F { left, right, top: top + line, bottom: top + 2.0 * line });
    Face { icon, name, detail, across, tall }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Size::{Small, Medium, Large};

    #[test]
    fn a_held_corner_never_moves_the_panel_or_the_slider() {
        for soft in [false, true] {
            let panel = |kept: Option<f32>, rows| {
                let h = grid_end(soft, kept.unwrap_or(rows)) + ADD_H + PITCH + SLIDER_H + FOOT_H;
                above_dock(10, 900, 360, h as i32)
            };
            let before = panel(None, 2.0);
            for rows in [1.0, 3.0] {
                assert_eq!(panel(Some(2.0), rows), before);
                let after = panel(None, rows);
                assert_ne!(after.top, before.top);
                assert_eq!(after.bottom, before.bottom);
            }
        }
    }

    #[test]
    fn neighbours_make_room_and_what_is_covered_fades() {
        let mut items = [(Item::Tile(Tile::Wifi), Small), (Item::Tile(Tile::Mute), Small), (Item::Tile(Tile::Cast), Small)];
        let mut grip = held((STEP, 0.0));
        grip.col = 0;
        grip.start = cell((0, 0), Small);
        let pin = Some((0, 0, 0));
        items[0].1 = Medium;
        let roomy = grid(&items[..2], pin);
        assert_eq!(position(roomy[1].1), (2, 0));
        // A full row: the last one goes to a new row, and comes back.
        let full = grid(&items, pin);
        assert_eq!((position(full[1].1), position(full[2].1), rows(&full)), ((2, 0), (0, 1), 2.0));
        items[0].1 = Small;
        assert_eq!(rows(&grid(&items, pin)), 1.0);
        let neighbour = cell((1, 0), Small);
        let opacity = |pull| {
            let over = Resize { pull: (pull, 0.0), ..grip };
            uncovered(Some((grip.item, over.win_rect())), Some(items[1].0), neighbour)
        };
        assert_eq!(opacity(0.0), 1.0);
        let partial = opacity(TILE_GAP + 12.0);
        assert!(partial > 0.0 && partial < 1.0);
        assert_eq!(opacity(STEP), 0.0);
        assert_eq!(uncovered(Some((grip.item, grip.win_rect())), Some(grip.item), grip.start), 1.0);
    }

    #[test]
    fn a_resized_button_stays_where_it_was_let_go_of() {
        let items: Vec<_> = crate::tiles::ALL.iter().take(7).map(|&t| (Item::Tile(t), Small)).collect();
        for i in 0..items.len() {
            for size in [Medium, Large] {
                let mut items = items.clone();
                items[i].1 = size;
                let pin = (i, i % 3, i / 3);
                let shown = grid(&items, Some(pin));
                for (item, r, _) in grid(&as_read(&items, pin), None) {
                    assert_eq!(shown.iter().find(|x| x.0 == item).map(|x| x.1), Some(r), "{i} {size:?}");
                }
            }
        }
    }

    #[test]
    fn small_is_the_original_grid() {
        let items: Vec<_> = crate::tiles::ALL.iter().map(|&t| (Item::Tile(t), Small)).collect();
        for (i, (_, r, _)) in grid(&items, None).into_iter().enumerate() {
            let left = 24.0 + (i % 3) as f32 * 108.0;
            let top = 24.0 + (i / 3) as f32 * 96.0;
            assert_eq!(r, D2D_RECT_F { left, top, right: left + 96.0, bottom: top + 48.0 });
        }
    }

    #[test]
    fn mixed_buttons_fill_holes_in_every_order() {
        let tiles = [Tile::Hdr, Tile::Wifi, Tile::Bluetooth, Tile::Mute, Tile::Snip, Tile::Cast];
        // Every size sequence, both with HDR and without it.
        for mut order in 0..3usize.pow(tiles.len() as u32) {
            let items: Vec<_> = tiles.iter().map(|&t| {
                let size = Size::TILE[order % 3];
                order /= 3;
                (Item::Tile(t), size)
            }).collect();
            for shown in [&items[..], &items[1..]] {
                let placed = grid(shown, None);
                assert_eq!(placed.len(), shown.len());
                for pin in std::iter::once(None).chain(placed.iter().enumerate().map(|(i, x)| {
                    let (c, r) = position(x.1);
                    Some((i, c, r))
                })) {
                    let mut used = [[false; 3]; 12];
                    let mut resized = shown.to_vec();
                    if let Some((i, _, _)) = pin {
                        resized[i].1 = Large;
                    }
                    for ((item, r, size), &expected) in grid(&resized, pin).into_iter().zip(&resized) {
                        assert_eq!((item, size), expected);
                        let (x, y) = position(r);
                        let (w, h) = size.cells();
                        for row in &mut used[y..y + h] {
                            for slot in &mut row[x..x + w] {
                                assert!(!std::mem::replace(slot, true));
                            }
                        }
                    }
                }
            }
        }
        let items = [(Item::Tile(Tile::Hdr), Medium), (Item::Tile(Tile::Mute), Large), (Item::Tile(Tile::Wifi), Small)];
        assert_eq!(position(grid(&items, None)[2].1), (2, 0));
    }

    #[test]
    fn grip_is_at_the_outside_bottom_corner_in_both_directions() {
        let panel = RECT { left: 100, right: 460, ..Default::default() };
        for size in Size::TILE {
            let r = cell((1, 1), size);
            let g = soft::grip(r);
            for rtl in [false, true] {
                let x = |v| screen_x(panel, v, rtl);
                assert_eq!(x(g.left) > x(r.left), !rtl);
                assert_eq!(x(g.right) > x(r.right), !rtl);
                assert!(g.top < r.bottom && g.bottom > r.bottom);
            }
        }
    }

    #[test]
    fn words_clear_the_icon_and_stay_on_the_card_throughout_a_pull() {
        for x in (0..=120).step_by(2) {
            for y in (0..=108).step_by(2) {
                let r = held((x as f32, y as f32)).win_rect();
                for detail in [true, false] {
                    let f = face(r, 1.0, detail);
                    for line in [f.name, f.detail].into_iter().flatten() {
                        assert!(line.left >= r.left && line.right <= r.right);
                        assert!(line.top >= r.top && line.bottom <= r.bottom + caption(r, 1.0));
                        assert!(line.top >= f.icon.bottom || line.left >= f.icon.right);
                    }
                }
            }
        }
        for size in [Medium, Large] {
            let r = cell((0, 0), size);
            let f = face(r, 1.0, true);
            assert!(f.name.is_some() && f.detail.is_some());
            assert_eq!(caption(r, 1.0), 0.0);
        }
    }

    fn held(pull: (f32, f32)) -> Resize {
        Resize { item: Item::Tile(Tile::Wifi), col: 2, row: 0, grab: (0.0, 0.0), at: (0.0, 0.0), pull, start: cell((2, 0), Small), rows: 1.0 }
    }

    #[test]
    fn room_has_two_lines_but_release_has_one() {
        let size = |x, y, now| held((x, y)).win_size(Some(now));
        assert_eq!(size(14.0, 0.0, Small), Small);
        assert_eq!(size(15.0, 0.0, Small), Medium);
        assert_eq!(size(9.0, 0.0, Medium), Medium);
        assert_eq!(size(8.0, 0.0, Medium), Small);
        assert_eq!(size(STEP, 51.0, Medium), Large);
        assert_eq!(size(STEP, 45.0, Large), Large);
        assert_eq!(size(STEP, 44.0, Large), Medium);
        assert_eq!(held((53.0, 0.0)).win_size(None), Small);
        assert_eq!(held((55.0, 47.0)).win_size(None), Medium);
        assert_eq!(held((55.0, 49.0)).win_size(None), Large);
        let mut back = held((-60.0, -50.0));
        back.start = cell((1, 0), Large);
        assert_eq!(back.win_size(None), Small);
        assert_eq!(dimensions(held((-10.0, 20.0)).win_rect()), (WIDTH - 3.0, TILE_H + 20.0));
        assert_eq!(dimensions(held((500.0, 500.0)).win_rect()), (WIDTH + STEP + soft::GIVE_MOST, TILE_H + PITCH + soft::GIVE_MOST));
    }
}
