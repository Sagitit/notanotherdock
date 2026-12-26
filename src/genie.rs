//! The genie's movement, as plain arithmetic: where every row of a window is at any moment of
//! being poured into its dock icon (or back out of it).
//!
//! First the edge nearest the icon reaches down to it, stretching the window into a funnel; the
//! rest of the window then runs through that funnel, row after row, faster and faster. The two
//! overlap, so nothing ever stops and starts again. Restoring is the same thing backwards.

/// Share of the effect in which the window stretches into its funnel.
const REACH: f32 = 0.42;
/// When the window starts running through the funnel (before it has fully formed).
const POUR_FROM: f32 = 0.12;
/// How much the pouring speeds up (1 = steady).
const GATHER: f32 = 1.9;
/// Restoring: how much quicker than the plain reverse it leaves the icon.
const OUT: f32 = 1.25;
/// Share of the way to the icon before the funnel's sides start curving in.
const NECK_FROM: f32 = 0.18;
/// The least share of the effect a window takes to narrow, however close to the dock it is.
const NARROW: f32 = 0.28;
/// Key frames per piece. The graphics card draws straight lines between them, and every piece has
/// them at the same moments, so neighbours are never out of step with each other.
pub const STEPS: usize = 48;

/// A line across the window at one moment: where it is along the way to the icon, and its middle
/// and width across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub at: f32,
    pub middle: f32,
    pub width: f32,
}

/// How a piece of the picture, `across` by `rows` pixels, is laid between two lines: a rectangle
/// drawn as a slanted piece of the funnel, so that a few of them make smooth sides. These are the
/// moving numbers of a perspective transform. For a point x across and y along the piece, with
/// d = 1 + lean * y: across = (x * wide + y * slant + left) / d, along = (y * long + top) / d.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    pub wide: f32,
    pub slant: f32,
    pub left: f32,
    pub long: f32,
    pub top: f32,
    pub lean: f32,
}

impl Fold {
    pub fn between(first: Line, last: Line, across: f32, rows: f32) -> Fold {
        let narrower = first.width / last.width;
        let left = |l: Line| l.middle - l.width / 2.0;
        // Never quite flat: rows that have arrived lie on top of each other.
        let end = last.at.max(first.at + 0.01);
        Fold {
            wide: first.width / across,
            slant: (left(last) * narrower - left(first)) / rows,
            left: left(first),
            long: (end * narrower - first.at) / rows,
            top: first.at,
            lean: (narrower - 1.0) / rows,
        }
    }
}

/// A window and its icon, seen along the way from one to the other. Every pair is (from, to) in
/// pixels, `window` and `icon` along the way, the other two across it.
pub struct Genie {
    /// The window's edge furthest from the icon.
    far: f32,
    /// Which way the icon is: 1 or -1.
    toward: f32,
    /// The window's length along the way.
    long: f32,
    /// From the window's far edge to the icon's near one.
    reach: f32,
    /// The icon's size along the way.
    deep: f32,
    /// From the window's far edge to the dock, if the window has to narrow before it gets there.
    dock: Option<f32>,
    /// When the funnel's end is as narrow as the icon.
    narrow: f32,
    minimizing: bool,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// When the effect is `p` into the icon (see `Genie::progress`).
pub fn time(minimizing: bool, p: f32) -> f32 {
    if minimizing { p } else { 1.0 - p.powf(1.0 / OUT) }
}

/// Aim inside the painted tile. Hover grows the slot inward from its outer edge,
/// so this part of the resting slot stays covered even as the icon grows or settles.
/// Keep a little depth for the last rows. Across it's a little narrower than the tile (which is
/// 0.92 of its slot), so it stays behind it; much narrower, and it looks cut off at the tile's edge.
pub fn landing(side: bool, (x, y, w, h): (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (dx, dy) = if side { (0.4, 0.1) } else { (0.1, 0.4) };
    (x + dx * w, y + dy * h, (1.0 - 2.0 * dx) * w, (1.0 - 2.0 * dy) * h)
}

impl Genie {
    pub fn new(minimizing: bool, window: (f32, f32), icon: (f32, f32)) -> Genie {
        let back = icon.0 + icon.1 < window.0 + window.1;
        let (far, reach) = if back { (window.1, window.1 - icon.1) } else { (window.0, icon.0 - window.0) };
        Genie {
            far,
            toward: if back { -1.0 } else { 1.0 },
            long: (window.1 - window.0).max(1.0),
            reach: reach.max(1.0),
            deep: icon.1 - icon.0,
            dock: None,
            narrow: REACH,
            minimizing,
        }
    }

    /// The dock begins `before` pixels ahead of the icon's near edge: the window is as narrow as
    /// the icon by the time it gets there, so it never lies across the icons next to it. (One that
    /// lies behind the dock already can't be: see `ON_GLASS_BEHIND`.)
    pub fn into_dock(mut self, before: f32) -> Genie {
        let dock = self.reach - before;
        if dock >= self.long {
            let there = (0..=100).map(|i| REACH * i as f32 / 100.0).find(|&p| self.along(self.long, p) >= dock);
            self.narrow = there.unwrap_or(REACH).max(NARROW);
            self.dock = Some(dock);
        }
        self
    }

    /// The outermost row at arrival, in effect-window coordinates. Before the
    /// funnel forms even a whole window can extend past it, as can overlapping folds.
    pub fn clip(&self, side: bool, w: f32, h: f32) -> (f32, f32, f32, f32) {
        let end = self.far + self.toward * (self.reach + self.deep);
        match (side, self.toward < 0.0) {
            (false, false) => (0.0, 0.0, w, end),
            (false, true) => (0.0, end, w, h),
            (true, false) => (0.0, 0.0, end, h),
            (true, true) => (end, 0.0, w, h),
        }
    }

    /// How much of the icon's own movement the funnel's end follows at time `t`: none as the
    /// window, all of it once it's as narrow as the icon.
    pub fn follow(&self, t: f32) -> f32 {
        smooth(self.progress(t) / self.narrow)
    }

    /// The line that stays put while the end follows the icon, and how much of the icon's movement
    /// each pixel from there on adds.
    pub fn hinge(&self) -> (f32, f32) {
        (self.far, self.toward / self.reach)
    }

    /// How far into the icon the effect is at time `t`: 0 = the window, 1 = the icon.
    fn progress(&self, t: f32) -> f32 {
        if self.minimizing { t } else { (1.0 - t).max(0.0).powf(OUT) }
    }

    /// How far from the window's far edge a row is that's `rest` away from it in the window.
    /// (Below 0 or beyond the window: its shadow.)
    fn along(&self, rest: f32, p: f32) -> f32 {
        let u = rest / self.long;
        let formed = smooth(p / REACH);
        let poured = ((p - POUR_FROM) / (1.0 - POUR_FROM)).clamp(0.0, 1.0).powf(GATHER);
        // The shadow behind the far edge shrinks to the icon's size as it goes.
        let rest = if u < 0.0 { u * (self.long + (self.deep - self.long) * poured) } else { rest };
        let y = rest + (self.reach - self.long).max(0.0) * formed * u.max(0.0).powf(2.5) + self.reach * poured;
        // A row that has arrived stays at its place in the icon.
        let arrived = self.reach + u * self.deep;
        let y = if y > arrived { y + (arrived - y) * formed } else { y };
        match self.dock {
            // Too close to narrow on the way: its end waits at the dock until it has.
            Some(dock) if y > dock => dock + (y - dock) * smooth((p / self.narrow - 0.85) / 0.15),
            _ => y,
        }
    }

    /// Where the line at `row` in the window is at time `t`. `from` and `to`: its middle and width
    /// across the way, in the window and in the icon.
    pub fn line(&self, row: f32, from: (f32, f32), to: (f32, f32), t: f32) -> Line {
        let p = self.progress(t);
        let along = self.along((row - self.far) * self.toward, p);
        let neck = ((along / self.reach - NECK_FROM) / (1.0 - NECK_FROM)).clamp(0.0, 1.0);
        let k = smooth(p / self.narrow) * neck * neck * neck * (neck * (neck * 6.0 - 15.0) + 10.0);
        Line { at: self.far + self.toward * along, middle: from.0 + (to.0 - from.0) * k, width: from.1 + (to.1 - from.1) * k }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACROSS: ((f32, f32), (f32, f32)) = ((800.0, 1200.0), (1000.0, 46.0));

    /// Below, to the left, far away, maximized, and lying over the icon.
    const CASES: [((f32, f32), (f32, f32)); 5] =
        [((110.0, 670.0), (837.0, 883.0)), ((420.0, 1320.0), (17.0, 63.0)), ((40.0, 420.0), (837.0, 883.0)), ((0.0, 828.0), (837.0, 883.0)), ((0.0, 900.0), (837.0, 883.0))];

    fn lines(g: &Genie, window: (f32, f32), n: usize, t: f32) -> Vec<Line> {
        (0..=n).map(|i| g.line(window.0 + (window.1 - window.0) * i as f32 / n as f32, ACROSS.0, ACROSS.1, t)).collect()
    }

    /// Where a fold puts the row `y`: along, left and right.
    fn put(f: &Fold, across: f32, y: f32) -> [f32; 3] {
        let d = 1.0 + f.lean * y;
        [(y * f.long + f.top) / d, (y * f.slant + f.left) / d, (across * f.wide + y * f.slant + f.left) / d]
    }

    #[test]
    fn time_is_progress_backwards() {
        for minimizing in [true, false] {
            let g = Genie::new(minimizing, CASES[0].0, CASES[0].1);
            for p in [0.02, 0.18, 0.44, 0.9] {
                assert!((g.progress(time(minimizing, p)) - p).abs() < 0.001);
            }
        }
    }

    #[test]
    fn starts_as_the_window_and_ends_in_the_icon() {
        for (window, icon) in CASES {
            for minimizing in [true, false] {
                let g = Genie::new(minimizing, window, icon);
                for (t, area, width) in [(0.0, window, 1200.0), (1.0, icon, 46.0)] {
                    let lines = lines(&g, window, 64, if minimizing { t } else { 1.0 - t });
                    assert!((lines[0].at - area.0).abs() < 0.05 && (lines[64].at - area.1).abs() < 0.05, "{window:?} {area:?} {lines:?}");
                    assert!(lines.iter().all(|l| (l.width - width).abs() < 1.0));
                    assert!(lines.windows(2).all(|l| l[1].at >= l[0].at));
                }
            }
        }
    }

    #[test]
    fn the_funnel_and_its_clip_end_inside_the_tile_on_every_edge() {
        // A 48 DIP slot at 125%. The open window extends all the way behind the dock.
        for side in [false, true] {
            for back in [false, true] {
                let start = if back { 12.0 } else { 928.0 };
                let slot = if side { (start, 470.0, 60.0, 60.0) } else { (470.0, start, 60.0, 60.0) };
                let (x, y, w, h) = landing(side, slot);
                let (near, depth, width) = if side { (x, w, h) } else { (y, h, w) };
                for minimizing in [false, true] {
                    let g = Genie::new(minimizing, (0.0, 1000.0), (near, near + depth));
                    let (l, t, r, b) = g.clip(side, 1000.0, 1000.0);
                    let (low, high) = if side { (l, r) } else { (t, b) };
                    let end = if back { low } else { high };
                    assert_eq!(if back { high } else { low }, if back { 1000.0 } else { 0.0 });
                    let row = if back { 0.0 } else { 1000.0 };
                    let at = |time| g.line(row, (500.0, 1000.0), (500.0, width), time).at;
                    let finish = if minimizing { 1.0 } else { 0.0 };
                    assert!((at(finish) - end).abs() < 0.01);
                    assert!(at(1.0 - finish) < low || at(1.0 - finish) > high);
                    // Even a circular tile, inset by 4%, covers the last line from its left end to its right.
                    for zoom in [1.0, 1.6, 2.5, 4.0] {
                        let centre = if back { start + 30.0 * zoom } else { start + 60.0 - 30.0 * zoom };
                        assert!((end - centre).hypot(width / 2.0) < 0.46 * 60.0 * zoom);
                    }
                }
            }
        }
    }

    #[test]
    fn a_window_is_narrow_before_it_is_over_the_dock() {
        // A 60 pixel slot, with the dock's edge 24 pixels before it: far, near and touching.
        for (from, end, wide) in [(20.0, 300.0, 900.0), (80.0, 1054.0, 1400.0), (0.0, 1250.0, 1500.0), (0.0, 1355.0, 2500.0)] {
            for minimizing in [true, false] {
                let g = Genie::new(minimizing, (from, end), (1404.0, 1416.0)).into_dock(48.0);
                for i in 0..=200 {
                    let t = i as f32 / 200.0;
                    let rows: Vec<Line> = (0..=64).map(|r| g.line(from + (end - from) * r as f32 / 64.0, (1000.0, wide), (1000.0, 52.8), t)).collect();
                    assert!(rows.windows(2).all(|l| l[1].at >= l[0].at));
                    for l in rows.iter().filter(|l| l.at > 1380.0) {
                        assert!(l.width < 110.0, "{end} {minimizing} {t}: {l:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_fold_runs_from_one_line_to_the_other() {
        let (a, b) = (Line { at: 300.0, middle: 500.0, width: 400.0 }, Line { at: 330.0, middle: 540.0, width: 250.0 });
        let f = Fold::between(a, b, 1200.0, 20.0);
        for (got, want) in put(&f, 1200.0, 0.0).into_iter().chain(put(&f, 1200.0, 20.0)).zip([300.0, 300.0, 700.0, 330.0, 415.0, 665.0]) {
            assert!((got - want).abs() < 0.01, "{got} {want}");
        }
    }

    #[test]
    fn nothing_stands_still_on_the_way() {
        // The window's far edge sets off early and only speeds up.
        for (window, icon) in CASES {
            let g = Genie::new(true, window, icon);
            let edge = |t: f32| g.along(0.0, t);
            let steps: Vec<f32> = (3..20).map(|i| edge(i as f32 / 20.0 + 0.05) - edge(i as f32 / 20.0)).collect();
            assert!(steps[0] > 0.0 && steps.windows(2).all(|s| s[1] >= s[0] - 0.01), "{steps:?}");
        }
    }

    /// Between key frames the graphics card moves a fold's numbers in straight lines: neighbours
    /// mustn't come apart, or stray visibly from the path.
    #[test]
    fn folds_stay_together_between_key_frames() {
        for (window, icon) in CASES {
            for minimizing in [true, false] {
                for n in [24, 32, 64] {
                    let g = Genie::new(minimizing, window, icon).into_dock(24.0);
                    let rows = (window.1 - window.0) / n as f32;
                    let folds = |t: f32| lines(&g, window, n, t).windows(2).map(|l| Fold::between(l[0], l[1], 1200.0, rows)).collect::<Vec<_>>();
                    let (mut gap, mut side, mut off) = (0.0f32, 0.0f32, 0.0f32);
                    for s in 0..STEPS {
                        let (a, b) = (s as f32 / STEPS as f32, (s + 1) as f32 / STEPS as f32);
                        let half: Vec<Fold> = folds(a).into_iter().zip(folds(b)).map(|(a, b)| Fold {
                            wide: (a.wide + b.wide) / 2.0, slant: (a.slant + b.slant) / 2.0, left: (a.left + b.left) / 2.0,
                            long: (a.long + b.long) / 2.0, top: (a.top + b.top) / 2.0, lean: (a.lean + b.lean) / 2.0,
                        }).collect();
                        let real = lines(&g, window, n, (a + b) / 2.0);
                        for i in 0..n - 1 {
                            // (Rows stop dead inside the icon, behind the dock: not looked at.)
                            if (real[i].at - (icon.0 + icon.1) / 2.0).abs() < 100.0 { continue; }
                            let (end, start) = (put(&half[i], 1200.0, rows), put(&half[i + 1], 1200.0, 0.0));
                            gap = gap.max(start[0] - end[0]);
                            side = side.max((start[1] - end[1]).abs()).max((start[2] - end[2]).abs());
                            off = off.max((start[0] - real[i + 1].at).abs());
                        }
                    }
                    println!("{window:?} {minimizing} {n}: gap {gap:.2}, sides {side:.2}, off {off:.2}");
                    assert!(gap < 2.5 && side < 2.0 && off < 1.0, "{window:?} {n}: gap {gap}, sides {side}, off {off}");
                }
            }
        }
    }
}
