//! The parts inside a widget moving as it changes size: those staying glide to their new places,
//! new ones fade in (coming in from a little to the side), ones that no longer fit fade out
//! where they were. Widgets ask where each part is now and draw it there, frame by frame. Places
//! are measured from the widget's middle (its picture sits in the middle of its glass), so a
//! part that stays put on screen as the widget changes width doesn't move.

use std::time::{Duration, Instant};

/// How long a change takes.
const DUR: Duration = Duration::from_millis(300);
/// How far (px, before scaling) a new part comes in from.
const ENTER: f32 = 10.0;

/// One part drawn now: which, where (x, y offset), and how opaque.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub a: f32,
}

#[derive(Default)]
pub struct Flow {
    /// Where the parts are heading (id, x, y).
    target: Vec<(u32, f32, f32)>,
    /// Where they were when this change began.
    from: Vec<Part>,
    start: Option<Instant>,
    /// The next change goes straight there (scrolled on to other items: they slide instead).
    jump: bool,
    /// The same for parts side by side that share a width (see `side_by_side`).
    spans: Vec<Span>,
    spans_from: Vec<Span>,
    /// When that change is over.
    spans_end: Option<Instant>,
    /// What shows only when there's room for it (see `ease`).
    eased: Vec<Eased>,
}

struct Eased {
    id: u32,
    on: bool,
    /// How far in it was when that changed, and since when it's been on its way.
    from: f32,
    start: Option<Instant>,
}

/// How long one of several side by side takes to open or close.
const OPEN: Duration = Duration::from_millis(250);

/// CSS-style cubic-bezier easing at time `t` (0 to 1).
fn bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let at = |u: f32, a: f32, b: f32| 3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        if at(mid, x1, x2) < t { lo = mid } else { hi = mid }
    }
    at((lo + hi) / 2.0, y1, y2)
}

/// How long something takes to come in or go once there is, or isn't, room for it.
const EASE: Duration = Duration::from_millis(300);
/// (Going is quicker: what stays is what's looked at.)
const EASE_OUT: Duration = Duration::from_millis(200);

/// One of several parts side by side: which, and its left and right edges (0 to 1 of the width).
pub type Span = (u32, f32, f32);

/// `parts` with those only in `with` added, each with no width where it would come in or went
/// out: at the left edge of the next one that stays.
fn joined(parts: &[Span], with: &[Span]) -> Vec<Span> {
    let mut v = parts.to_vec();
    for (i, w) in with.iter().enumerate() {
        if !parts.iter().any(|p| p.0 == w.0) {
            let at = with[i + 1..].iter().find_map(|n| parts.iter().find(|p| p.0 == n.0)).map_or(1.0, |p| p.1);
            v.push((w.0, at, at));
        }
    }
    v
}

impl Flow {
    /// The next change shows at once.
    pub fn jump(&mut self) {
        self.jump = true;
    }

    /// Where parts side by side are now, for parts that belong at `target`. While the same ones are
    /// on show they're just there, however wide the widget is dragged. One that comes in opens up
    /// between the others and one that goes closes, so they never lie over each other.
    pub fn side_by_side(&mut self, target: &[Span], now: Instant, animate: bool) -> Vec<Span> {
        let same = target.len() == self.spans.len() && target.iter().zip(&self.spans).all(|(a, b)| a.0 == b.0);
        if !animate || self.jump || self.spans.is_empty() {
            self.start = None;
            self.jump = false;
        } else if !same {
            self.spans_from = self.spans_at(now);
            self.start = Some(now);
            self.spans_end = Some(now + OPEN);
        } else if self.start.is_some() && target != self.spans {
            // Dragged on while one opens or closes: on from where they are, done by the same time.
            self.spans_from = self.spans_at(now);
            self.start = Some(now);
        }
        self.spans = target.to_vec();
        let v = self.spans_at(now);
        if self.spans_end.is_none_or(|end| now >= end) {
            self.start = None;
        }
        v
    }

    fn spans_at(&self, now: Instant) -> Vec<Span> {
        let (Some(start), Some(end)) = (self.start, self.spans_end) else { return self.spans.clone() };
        if now >= end {
            return self.spans.clone();
        }
        let t = now.saturating_duration_since(start).as_secs_f32() / end.saturating_duration_since(start).as_secs_f32();
        let p = bezier(t, 0.55, 0.55, 0.0, 1.0);
        let from = joined(&self.spans_from, &self.spans);
        joined(&self.spans, &self.spans_from).into_iter()
            .map(|(id, l, r)| match from.iter().find(|f| f.0 == id) {
                Some(f) => (id, f.1 + (l - f.1) * p, f.2 + (r - f.2) * p),
                None => (id, l, r),
            })
            .collect()
    }

    /// How far in (0 to 1) `id` is now, that shows only when there's room for it (`on`). It comes in and
    /// goes from wherever it is, so a drag back and forth over the limit never makes it jump.
    pub fn ease(&mut self, id: u32, on: bool, now: Instant, animate: bool) -> f32 {
        let end = |on: bool| if on { 1.0 } else { 0.0 };
        let i = self.eased.iter().position(|e| e.id == id).unwrap_or_else(|| {
            self.eased.push(Eased { id, on, from: end(on), start: None });
            self.eased.len() - 1
        });
        let e = &mut self.eased[i];
        let at = |e: &Eased| e.start.map_or(end(e.on), |s| {
            let t = now.saturating_duration_since(s).as_secs_f32() / (if e.on { EASE } else { EASE_OUT }).as_secs_f32();
            if t >= 1.0 { end(e.on) } else { e.from + (end(e.on) - e.from) * t * t * (3.0 - 2.0 * t) }
        });
        if e.on != on {
            (e.from, e.on, e.start) = (at(e), on, Some(now));
        }
        if !animate || e.start.is_some_and(|s| now.saturating_duration_since(s) >= if e.on { EASE } else { EASE_OUT }) {
            e.start = None;
        }
        at(e)
    }

    /// Forgets those not of `shown`: one that comes back is just there.
    pub fn keep_eased(&mut self, shown: impl Fn(u32) -> bool) {
        self.eased.retain(|e| shown(e.id));
    }

    /// Whether parts are still moving (until drawn where they belong, settled).
    pub fn moving(&self, _now: Instant) -> bool {
        self.start.is_some() || self.eased.iter().any(|e| e.start.is_some())
    }

    /// Where to draw each part now, for parts that belong at `target` (id, x, y). `animate`:
    /// false shows them there at once. `s`: the dock's scale.
    pub fn at(&mut self, target: &[(u32, f32, f32)], now: Instant, animate: bool, s: f32) -> Vec<Part> {
        let same = target.len() == self.target.len()
            && target.iter().zip(&self.target).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.5 && (a.2 - b.2).abs() < 0.5);
        if !same {
            let first = self.target.is_empty() && self.from.is_empty();
            if first || self.jump || !animate {
                self.settle(target);
            } else {
                // From wherever the parts are now (a change mid-way turns round smoothly).
                self.from = self.parts(now, s);
                self.target = target.to_vec();
                self.start = Some(now);
            }
        } else if !animate || self.jump {
            self.settle(target);
        }
        let v = self.parts(now, s);
        if self.start.is_some_and(|st| now.saturating_duration_since(st) >= DUR) {
            self.settle(target);
        }
        v
    }

    /// No parts any more (the widget shows a message instead): nothing moving, and parts that
    /// come back appear at once.
    pub fn reset(&mut self) {
        self.settle(&[]);
        self.spans.clear();
        self.spans_from.clear();
        self.eased.clear();
    }

    /// Everything where it belongs, nothing moving.
    fn settle(&mut self, target: &[(u32, f32, f32)]) {
        self.target = target.to_vec();
        self.from = target.iter().map(|&(id, x, y)| Part { id, x, y, a: 1.0 }).collect();
        self.start = None;
        self.jump = false;
    }

    /// The parts as they are at `now`.
    fn parts(&self, now: Instant, s: f32) -> Vec<Part> {
        let t = self.start.map_or(1.0, |st| now.saturating_duration_since(st).as_secs_f32() / DUR.as_secs_f32()).clamp(0.0, 1.0);
        // Quick to start, settling softly.
        let p = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let mut v: Vec<Part> = self
            .target
            .iter()
            .map(|&(id, x, y)| match self.from.iter().find(|f| f.id == id) {
                Some(f) => Part { id, x: lerp(f.x, x), y: lerp(f.y, y), a: lerp(f.a, 1.0) },
                // New: in once the others have begun to make room for it.
                None => Part { id, x: x + (1.0 - p) * ENTER * s, y, a: ((p - 0.3) / 0.7).clamp(0.0, 1.0) },
            })
            .collect();
        for f in self.from.iter().filter(|f| !self.target.iter().any(|t| t.0 == f.id)) {
            // Gone: out quickly, before the others move into its place.
            let a = f.a * (1.0 - t / 0.3).max(0.0);
            if a > 0.001 {
                v.push(Part { a, ..*f });
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_side_by_side_follow_a_drag_and_never_overlap() {
        let mut f = Flow::default();
        let now = Instant::now();
        let mid = now + Duration::from_millis(60);
        assert_eq!(f.side_by_side(&[(1, 0.0, 1.0)], now, true), [(1, 0.0, 1.0)]);
        // Dragged wider, the same one on show: right there, no gliding after.
        assert_eq!(f.side_by_side(&[(1, 0.02, 0.98)], now, true), [(1, 0.02, 0.98)]);
        assert!(!f.moving(now));
        // Room for a second one before it, then for only the first again half way.
        for target in [vec![(0, 0.0, 0.5), (1, 0.5, 1.0)], vec![(0, 0.0, 1.0)], vec![(2, 0.0, 0.4), (0, 0.4, 1.0)]] {
            for at in [now, mid] {
                let mut v = f.side_by_side(&target, at, true);
                assert!(f.moving(at));
                v.sort_by(|a, b| a.1.total_cmp(&b.1));
                assert!(v.iter().all(|s| s.2 >= s.1 - 1e-4), "{v:?}");
                assert!(v.windows(2).all(|p| p[0].2 <= p[1].1 + 1e-4), "{v:?}");
            }
        }
        let end = mid + DUR;
        assert_eq!(f.side_by_side(&[(2, 0.0, 0.4), (0, 0.4, 1.0)], end, true).len(), 2);
        assert!(!f.moving(end));
    }

    #[test]
    fn dragging_on_while_a_part_opens_makes_none_jump() {
        let mut f = Flow::default();
        let now = Instant::now();
        f.side_by_side(&[(0, 0.0, 1.0)], now, true);
        f.side_by_side(&[(0, 0.0, 0.5), (1, 0.5, 1.0)], now, true);
        let mid = now + OPEN / 3;
        let was = f.side_by_side(&[(0, 0.0, 0.5), (1, 0.5, 1.0)], mid, true);
        // The same two, somewhat wider: from where they are.
        let is = f.side_by_side(&[(0, 0.0, 0.4), (1, 0.4, 1.0)], mid, true);
        assert!(was.iter().zip(&is).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-4 && (a.2 - b.2).abs() < 1e-4), "{was:?} {is:?}");
        // And there by the time it would have been.
        assert_eq!(f.side_by_side(&[(0, 0.0, 0.4), (1, 0.4, 1.0)], now + DUR, true), [(0, 0.0, 0.4), (1, 0.4, 1.0)]);
        assert!(!f.moving(now + DUR));
    }

    #[test]
    fn what_theres_room_for_comes_in_and_turns_back_without_a_jump() {
        let mut f = Flow::default();
        let now = Instant::now();
        // As it's first drawn it's just there, or not.
        assert_eq!(f.ease(3, false, now, true), 0.0);
        assert!(!f.moving(now));
        assert_eq!(f.ease(3, true, now, true), 0.0);
        let mid = f.ease(3, true, now + EASE / 2, true);
        assert!(mid > 0.3 && mid < 0.7 && f.moving(now));
        // Too narrow again half way: back out from there.
        assert!((f.ease(3, false, now + EASE / 2, true) - mid).abs() < 1e-3);
        assert!(f.ease(3, false, now + EASE / 2 + EASE_OUT / 2, true) < mid);
        assert_eq!(f.ease(3, false, now + EASE * 2, true), 0.0);
        assert!(!f.moving(now));
        assert_eq!(f.ease(3, true, now, false), 1.0);
    }

    #[test]
    fn clearing_mid_move_stops_the_frames() {
        let mut f = Flow::default();
        let now = Instant::now();
        f.at(&[(1, 0.0, 0.0)], now, true, 1.0);
        f.at(&[(1, 40.0, 0.0)], now, true, 1.0);
        assert!(f.moving(now));
        // The widget shows a message instead of its parts: nothing is moving any more.
        f.reset();
        assert!(!f.moving(now));
    }

    fn find(v: &[Part], id: u32) -> Option<Part> {
        v.iter().copied().find(|p| p.id == id)
    }

    #[test]
    fn the_first_layout_shows_at_once() {
        let mut f = Flow::default();
        let t = Instant::now();
        let v = f.at(&[(0, 10.0, 0.0), (1, 50.0, 0.0)], t, true, 1.0);
        assert_eq!(v, vec![Part { id: 0, x: 10.0, y: 0.0, a: 1.0 }, Part { id: 1, x: 50.0, y: 0.0, a: 1.0 }]);
        assert!(!f.moving(t));
    }

    #[test]
    fn a_part_that_stays_glides_to_its_new_place() {
        let mut f = Flow::default();
        let t = Instant::now();
        f.at(&[(0, 10.0, 0.0)], t, true, 1.0);
        let start = f.at(&[(0, 30.0, 0.0)], t, true, 1.0);
        assert_eq!(find(&start, 0).unwrap().x, 10.0);
        let mid = find(&f.at(&[(0, 30.0, 0.0)], t + DUR / 2, true, 1.0), 0).unwrap();
        assert!(mid.x > 10.0 && mid.x < 30.0 && mid.a == 1.0, "{mid:?}");
        assert!(f.moving(t + DUR / 2));
        assert_eq!(find(&f.at(&[(0, 30.0, 0.0)], t + DUR, true, 1.0), 0).unwrap().x, 30.0);
        assert!(!f.moving(t + DUR));
    }

    #[test]
    fn a_new_part_fades_in_from_the_side_and_a_gone_one_fades_out_where_it_was() {
        let mut f = Flow::default();
        let t = Instant::now();
        f.at(&[(0, 10.0, 0.0), (1, 50.0, 0.0)], t, true, 1.0);
        f.at(&[(0, 10.0, 0.0), (2, 60.0, 0.0)], t, true, 1.0);
        let mid = f.at(&[(0, 10.0, 0.0), (2, 60.0, 0.0)], t + DUR / 2, true, 1.0);
        let new = find(&mid, 2).unwrap();
        assert!(new.a > 0.0 && new.a < 1.0 && new.x > 60.0, "{new:?}");
        // The gone one fades out where it was, quickly: gone before the others move into its place.
        let early = find(&f.at(&[(0, 10.0, 0.0), (2, 60.0, 0.0)], t + DUR / 20, true, 1.0), 1).unwrap();
        assert!(early.a > 0.0 && early.a < 1.0 && early.x == 50.0, "{early:?}");
        assert_eq!(find(&mid, 1), None);
        let end = f.at(&[(0, 10.0, 0.0), (2, 60.0, 0.0)], t + DUR, true, 1.0);
        assert_eq!(find(&end, 1), None);
        assert_eq!(find(&end, 2).unwrap(), Part { id: 2, x: 60.0, y: 0.0, a: 1.0 });
    }

    #[test]
    fn changing_course_carries_on_from_where_the_parts_are() {
        let mut f = Flow::default();
        let t = Instant::now();
        f.at(&[(0, 0.0, 0.0)], t, true, 1.0);
        f.at(&[(0, 100.0, 0.0)], t, true, 1.0);
        let half = find(&f.at(&[(0, 100.0, 0.0)], t + DUR / 2, true, 1.0), 0).unwrap().x;
        // Now heading back: it starts from where it got to, not from either end.
        let turned = find(&f.at(&[(0, 0.0, 0.0)], t + DUR / 2, true, 1.0), 0).unwrap().x;
        assert!((turned - half).abs() < 0.01, "{half} then {turned}");
    }

    #[test]
    fn jumping_or_no_animation_goes_straight_there() {
        let mut f = Flow::default();
        let t = Instant::now();
        f.at(&[(0, 10.0, 0.0)], t, true, 1.0);
        f.jump();
        assert_eq!(f.at(&[(1, 40.0, 0.0)], t, true, 1.0), vec![Part { id: 1, x: 40.0, y: 0.0, a: 1.0 }]);
        assert_eq!(f.at(&[(1, 90.0, 0.0)], t, false, 1.0), vec![Part { id: 1, x: 90.0, y: 0.0, a: 1.0 }]);
        assert!(!f.moving(t));
    }
}
