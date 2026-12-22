//! The genie's movement, as plain arithmetic: where each strip of a window is at any moment of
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
/// Key frames per strip. The graphics card draws straight lines between them, and every strip has
/// them at the same moments, so neighbours are never out of step with each other.
pub const STEPS: usize = 32;

/// A strip at one moment: where it starts and how long it is along the way to the icon, and its
/// middle and width across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub start: f32,
    pub length: f32,
    pub middle: f32,
    pub width: f32,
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
    minimizing: bool,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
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
            minimizing,
        }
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
        if y > arrived { y + (arrived - y) * formed } else { y }
    }

    /// Where the strip is that lies from `a` to `b` in the window, at time `t`. `from` and `to`:
    /// its middle and width across the way, in the window and in the icon.
    pub fn place(&self, a: f32, b: f32, from: (f32, f32), to: (f32, f32), t: f32) -> Place {
        let p = self.progress(t);
        let (a, b) = (self.along((a - self.far) * self.toward, p), self.along((b - self.far) * self.toward, p));
        let neck = (((a + b) / 2.0 / self.reach - NECK_FROM) / (1.0 - NECK_FROM)).clamp(0.0, 1.0);
        let k = smooth(p / REACH) * neck * neck * neck * (neck * (neck * 6.0 - 15.0) + 10.0);
        Place {
            start: self.far + self.toward * a,
            length: (b - a).abs().max(0.01),
            middle: from.0 + (to.0 - from.0) * k,
            width: from.1 + (to.1 - from.1) * k,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACROSS: ((f32, f32), (f32, f32)) = ((800.0, 1200.0), (1000.0, 46.0));

    fn rows(g: &Genie, window: (f32, f32), t: f32) -> Vec<Place> {
        let n = 300;
        let at = |i: usize| window.0 + (window.1 - window.0) * i as f32 / n as f32;
        (0..n).map(|i| g.place(at(i), at(i + 1), ACROSS.0, ACROSS.1, t)).collect()
    }

    /// Below, above/left, far away, maximized, and lying over the icon.
    const CASES: [((f32, f32), (f32, f32)); 5] =
        [((110.0, 670.0), (837.0, 883.0)), ((420.0, 1320.0), (17.0, 63.0)), ((40.0, 420.0), (837.0, 883.0)), ((0.0, 828.0), (837.0, 883.0)), ((0.0, 900.0), (837.0, 883.0))];

    #[test]
    fn starts_as_the_window_and_ends_in_the_icon() {
        for (window, icon) in CASES {
            for minimizing in [true, false] {
                let g = Genie::new(minimizing, window, icon);
                for (t, area, width) in [(0.0, window, 1200.0), (1.0, icon, 46.0)] {
                    let rows = rows(&g, window, if minimizing { t } else { 1.0 - t });
                    let (first, last) = (rows[0], rows[299]);
                    assert!((first.start - area.0).abs() < 0.05 && (last.start + last.length - area.1).abs() < 0.05, "{window:?} {area:?} {first:?} {last:?}");
                    // The far edge arrives last, as wide as the funnel's mouth.
                    assert!(rows.iter().all(|r| (r.width - width).abs() < 1.0));
                }
            }
        }
    }

    #[test]
    fn strips_stay_together_and_in_order_all_the_way() {
        for (window, icon) in CASES {
            let g = Genie::new(true, window, icon);
            for t in 0..=200 {
                for pair in rows(&g, window, t as f32 / 200.0).windows(2) {
                    let gap = pair[1].start - pair[0].start - pair[0].length;
                    assert!(gap.abs() < 0.06, "{window:?} at {t}: {gap}");
                }
            }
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

    /// Between key frames the graphics card moves everything in a straight line: that mustn't open
    /// gaps between strips, or stray visibly from the path.
    #[test]
    fn straight_lines_between_key_frames_are_close_enough() {
        for (window, icon) in CASES {
            for minimizing in [true, false] {
                let g = Genie::new(minimizing, window, icon);
                let (mut gap, mut off) = (0.0f32, 0.0f32);
                for s in 0..STEPS {
                    let (a, b) = (s as f32 / STEPS as f32, (s + 1) as f32 / STEPS as f32);
                    let (now, next, real) = (rows(&g, window, a), rows(&g, window, b), rows(&g, window, (a + b) / 2.0));
                    let half = |i: usize| ((now[i].start + next[i].start) / 2.0, (now[i].length + next[i].length) / 2.0);
                    for i in 0..299 {
                        gap = gap.max(half(i + 1).0 - half(i).0 - half(i).1);
                        // (A row stops dead inside the icon, behind the dock: not looked at.)
                        if (half(i).0 - (icon.0 + icon.1) / 2.0).abs() > 100.0 {
                            off = off.max((half(i).0 - real[i].start).abs());
                        }
                    }
                }
                println!("{window:?} {minimizing}: gap {gap:.2}, off {off:.2}");
                assert!(gap < 0.5 && off < 2.0, "{window:?}: gap {gap}, off {off}");
            }
        }
    }
}
