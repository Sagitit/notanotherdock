//! Liquid glass: who goes where when a control changes size or is carried. Everything keeps its
//! place but what's in the way, so that a hand going back and forth finds it all as it was.

use crate::tiles::Size;

/// Places across.
const ACROSS: usize = 4;

/// (Column, row).
pub(super) type Place = (usize, usize);
/// Where a control is, and how big.
pub(super) type Spot = (Place, Size);

fn cells(((col, row), size): Spot) -> impl Iterator<Item = Place> {
    let (w, h) = size.cells();
    (row..row + h).flat_map(move |r| (col..col + w).map(move |c| (c, r)))
}

fn meet(a: Spot, b: Spot) -> bool {
    let ((aw, ah), (bw, bh)) = (a.1.cells(), b.1.cells());
    let ((ac, ar), (bc, br)) = (a.0, b.0);
    ac < bc + bw && bc < ac + aw && ar < br + bh && br < ar + ah
}

fn within(a: Spot, b: Spot) -> bool {
    cells(a).all(|p| cells(b).any(|q| p == q))
}

/// As you read: the higher row first, then from the left.
fn reading(p: Place) -> (usize, usize) {
    (p.1, p.0)
}

/// Every place from row `from` down that a control of `size` can be in, as you read.
fn from_row(from: usize, size: Size) -> impl Iterator<Item = Place> {
    (from..).flat_map(move |r| (0..=ACROSS - size.cells().0).map(move |c| (c, r)))
}

/// Control `held` goes to `to`. Only what's in its way moves: into the places it left, or else
/// the next free one down.
pub(super) fn make_room(all: &[Spot], held: usize, to: Spot) -> Vec<Spot> {
    let to = ((to.0.0.min(ACROSS - to.1.cells().0), to.0.1), to.1);
    let mut out: Vec<Option<Spot>> = all.iter().enumerate().map(|(i, &x)| if i == held { Some(to) } else { (!meet(x, to)).then_some(x) }).collect();
    let mut moved: Vec<usize> = (0..all.len()).filter(|&i| out[i].is_none()).collect();
    moved.sort_by_key(|&i| reading(all[i].0));
    for i in moved {
        let (old, size) = all[i];
        let left = cells(all[held]).filter(|&p| within((p, size), all[held]));
        let place = left.chain(from_row(old.1, size)).find(|&p| !out.iter().flatten().any(|&x| meet(x, (p, size))));
        out[i] = Some((place.unwrap_or(old), size));
    }
    out.into_iter().zip(all).map(|(x, &was)| x.unwrap_or(was)).collect()
}

/// The places in `freed` were just left: the others close up into them, the lowest first (so the
/// fewest move), then along the row. `held` stays. Gaps you left yourself stay too.
pub(super) fn close_up(all: &mut [Spot], held: Option<usize>, mut freed: Vec<Place>) {
    // (Each step takes a control nearer the start, so it ends.)
    loop {
        let mut order: Vec<usize> = (0..all.len()).filter(|&i| Some(i) != held).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(all[i].0.1), all[i].0.0));
        let next = |up: bool, i: usize| {
            let (at, size) = all[i];
            from_row(0, size)
                .take_while(|&p| reading(p) < reading(at))
                .find(|&p| (p.1 < at.1) == up && cells((p, size)).any(|c| freed.contains(&c)) && !all.iter().enumerate().any(|(j, &x)| j != i && meet(x, (p, size))))
                .map(|p| (i, p))
        };
        let step = order.iter().find_map(|&i| next(true, i)).or_else(|| order.iter().find_map(|&i| next(false, i)));
        let Some((i, p)) = step else { return };
        freed.extend(cells(all[i]));
        all[i].0 = p;
    }
}

/// Control `held` becomes `size`: the others make room for it, or close up after it.
pub(super) fn resize(all: &[Spot], held: usize, size: Size) -> Vec<Spot> {
    let mut out = make_room(all, held, (all[held].0, size));
    let now = out[held];
    let freed: Vec<Place> = cells(all[held]).filter(|&p| !cells(now).any(|q| p == q)).collect();
    if !freed.is_empty() {
        close_up(&mut out, Some(held), freed);
    }
    out
}

/// Control `gone` is taken away and the others close up.
pub(super) fn remove(all: &mut Vec<Spot>, gone: usize) {
    let freed = cells(all.remove(gone)).collect();
    close_up(all, None, freed);
}

/// Rows with nothing in them close up.
pub(super) fn close_rows(all: &mut [Spot]) {
    let end = all.iter().map(|x| x.0.1 + x.1.cells().1).max().unwrap_or(0);
    for row in (0..end).rev() {
        if !all.iter().any(|&x| cells(x).any(|c| c.1 == row)) {
            all.iter_mut().filter(|x| x.0.1 > row).for_each(|x| x.0.1 -= 1);
        }
    }
}

/// The place a carried control of `size` is over, its top left corner being at `at` (in places,
/// with fractions): `now` until it's clearly nearer another. One row past the last (`rows`)
/// counts; well off the grid there's none.
pub(super) fn aim(at: (f32, f32), size: Size, rows: usize, now: Place) -> Option<Place> {
    let last = (ACROSS - size.cells().0, rows);
    let near = |v: f32, last: usize| v > -1.2 && v < last as f32 + 1.2;
    let pick = |v: f32, now: usize, last: usize| if (v - now as f32).abs() <= 0.6 { now } else { v.round().clamp(0.0, last as f32) as usize };
    (near(at.0, last.0) && near(at.1, last.1)).then(|| (pick(at.0, now.0, last.0), pick(at.1, now.1, last.1)))
}

/// Nothing but `held` is in the way there.
pub(super) fn is_free(all: &[Spot], held: usize, to: Spot) -> bool {
    !all.iter().enumerate().any(|(i, &x)| i != held && meet(x, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Size::{Large as L, Medium as M, Small as S, Wide as W};

    fn at(all: &[Spot]) -> Vec<Place> {
        all.iter().map(|x| x.0).collect()
    }

    /// Ethernet, Bluetooth, what's playing, then Power Mode, HDR, Mute and Dark Mode in a row.
    fn panel() -> Vec<Spot> {
        vec![((0, 0), M), ((0, 1), M), ((2, 0), L), ((0, 2), S), ((1, 2), S), ((2, 2), S), ((3, 2), S)]
    }

    #[test]
    fn a_growing_control_moves_only_what_it_covers_and_shrinking_brings_it_back() {
        let before = panel();
        let grown = resize(&before, 3, L);
        assert_eq!(at(&grown), [(0, 0), (0, 1), (2, 0), (0, 2), (2, 3), (2, 2), (3, 2)]);
        // Let go of and made small again, in one go or by way of the middle size.
        assert_eq!(resize(&grown, 3, S), before);
        let mut medium = resize(&grown, 3, M);
        close_rows(&mut medium);
        assert_eq!(resize(&medium, 3, S), before);
    }

    #[test]
    fn a_whole_row_pushed_down_comes_back() {
        let mut before = panel();
        before.extend([((0, 3), S), ((1, 3), S), ((2, 3), S), ((3, 3), S)]);
        let grown = resize(&before, 3, L);
        assert_eq!(grown.iter().map(|x| x.0.1).max(), Some(4));
        assert_eq!(resize(&grown, 3, S), before);
    }

    #[test]
    fn with_nothing_below_the_rest_of_the_row_closes_up() {
        let all = [((0, 0), M), ((2, 0), S), ((3, 0), S)];
        assert_eq!(at(&resize(&all, 0, S)), [(0, 0), (1, 0), (2, 0)]);
        let mut all = panel();
        remove(&mut all, 4);
        assert_eq!(at(&all), [(0, 0), (0, 1), (2, 0), (0, 2), (1, 2), (2, 2)]);
    }

    #[test]
    fn a_gap_you_left_stays_when_something_else_shrinks() {
        let all = [((1, 0), S), ((0, 1), M), ((2, 1), S), ((0, 2), S)];
        assert_eq!(at(&resize(&all, 1, S)), [(1, 0), (0, 1), (2, 1), (1, 1)]);
    }

    #[test]
    fn a_carried_control_goes_to_a_free_place_or_changes_places() {
        let grown = resize(&panel(), 3, L);
        let mut small = grown.clone();
        small[3].1 = S;
        // Into the gap beside Power Mode: nothing else moves.
        let filled = make_room(&small, 4, ((1, 2), S));
        assert_eq!(filled, panel());
        // Onto another: they change places. To the end: the others stay.
        assert_eq!(at(&make_room(&panel(), 4, ((3, 2), S)))[3..], [(0, 2), (3, 2), (2, 2), (1, 2)]);
        assert_eq!(at(&make_room(&panel(), 4, ((3, 3), S)))[3..], [(0, 2), (3, 3), (2, 2), (3, 2)]);
        // A big one onto small ones: they take the places it left.
        let swapped = make_room(&[((0, 0), M), ((0, 1), S), ((1, 1), S)], 0, ((0, 1), M));
        assert_eq!(at(&swapped), [(0, 1), (0, 0), (1, 0)]);
    }

    #[test]
    fn a_control_is_aimed_at_the_nearest_place_and_does_not_flicker() {
        assert_eq!(aim((1.1, 1.9), S, 3, (2, 3)), Some((1, 2)));
        assert_eq!(aim((1.55, 2.0), S, 3, (1, 2)), Some((1, 2)));
        assert_eq!(aim((1.65, 2.0), S, 3, (1, 2)), Some((2, 2)));
        assert_eq!(aim((1.45, 2.0), S, 3, (2, 2)), Some((2, 2)));
        assert_eq!(aim((3.4, 9.0), S, 3, (1, 2)), None);
        assert_eq!(aim((3.4, 3.9), M, 3, (1, 2)), None);
        assert_eq!(aim((2.9, 3.9), M, 3, (1, 2)), Some((2, 3)));
    }

    #[test]
    fn whatever_you_do_nothing_overlaps_or_leaves_the_grid() {
        let sizes = [S, M, L, W];
        let mut seed = 7usize;
        let mut random = |n: usize| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345) & 0x7FFF_FFFF;
            (seed >> 8) % n
        };
        let mut all = panel();
        for step in 0..20_000 {
            let i = random(all.len());
            match random(6) {
                0 | 1 => all = resize(&all, i, sizes[random(4)]),
                2 | 3 => all = make_room(&all, i, ((random(5), random(9)), all[i].1)),
                4 if all.len() > 3 => remove(&mut all, i),
                _ if all.len() < 13 => all.push(((0, 40), S)),
                _ => {}
            }
            close_rows(&mut all);
            for (i, &a) in all.iter().enumerate() {
                assert!(a.0.0 + a.1.cells().0 <= ACROSS, "step {step}");
                assert!(all[i + 1..].iter().all(|&b| !meet(a, b)), "step {step}: {all:?}");
            }
        }
    }
}
