//! Search with "Hide side pills": the pills beside the apps go into the dock when search opens,
//! and come back out when it closes.
//!
//! Everything follows one live value, `Q` (0: in place, 1: gone), so turning round halfway
//! carries on from wherever the pills are. What the pills show is never squeezed: it slides
//! in with them, and is swallowed at the dock's end, which it always meets with round corners,
//! fading as less of it is left. A pill the plate has touched is
//! part of it: the plate then goes on to the pill's far end, and the pill's own glass is hidden.
//!
//! In between, the two hang together like drops: both reach a little past the line where they
//! meet and are cut off there, so their round ends show only in part. The less they reach, the
//! deeper the notch between them, until they let go. Nothing appears or goes at once.

use super::*;

/// Where the plate's left and right edges go of their own accord (expressions).
fn raw_ends() -> [String; 2] {
    [
        "(g.L + g.H * g.ML + g.Q * (g.BL - g.L))".into(),
        "(g.R + g.H * g.MR + g.Q * (g.BR - g.R))".into(),
    ]
}

/// The plate's left and right edges, and its top and height (expressions): as laid out, and
/// what search does to them on top. (NL/NR: how far it goes over the pills it has taken in,
/// or towards the next one.)
pub(super) fn plate_exprs() -> [String; 4] {
    let [l, r] = raw_ends();
    [
        format!("(Min({l}, g.NL) - g.KL)"),
        format!("(Max({r}, g.NR) + g.KR)"),
        "(g.Top - g.KV)".into(),
        "(g.Height + 2 * g.KV)".into(),
    ]
}

/// "No pill taken in", for NL and NR.
const FAR: f32 = 1e6;

/// Cuts the plate off where a pill hangs on to it.
pub(super) fn cut_plate(c: &Compositor, plate: &Visual, g: &CompositionPropertySet) -> Result<()> {
    cut_ends(c, plate, "g.CL", "g.CR", &[("g", g)])
}

/// The live values, for a newly built dock (`gone`: search is open with the pills inside).
pub(super) fn reset(g: &CompositionPropertySet, gone: bool) -> Result<()> {
    // EL/ER: the apps' ends at rest, and FL/FR: how far those go to fit the search field.
    // BL/BR: the field's own ends, where the plate's go.
    // DL/DR: how far each side's outermost edge travels.
    // KL/KR/KV: the plate's wobble as the pills land, at each end and up and down.
    // ST: how much further than at rest pills hang together (0 to 1). CL/CR: how much of the
    // plate's ends is cut off, where a pill hangs on to it.
    for k in ["EL", "ER", "FL", "FR", "BL", "BR", "DL", "DR", "KL", "KR", "KV", "ST", "CL", "CR"] {
        g.InsertScalar(&HSTRING::from(k), 0.0)?;
    }
    g.InsertScalar(&HSTRING::from("NL"), FAR)?;
    g.InsertScalar(&HSTRING::from("NR"), -FAR)?;
    g.InsertScalar(&HSTRING::from("Q"), if gone { 1.0 } else { 0.0 })
}

/// One pill, as [`Dock::tie_pills`] finds it.
struct Pill<'a> {
    /// Its left edge and width (expressions).
    left: &'a str,
    width: &'a str,
    left_side: bool,
}

/// What a pill's visuals follow, kept alive for as long as they do.
type Tie = CompositionPropertySet;

/// How the pills are tied now, to tell whether that's still right.
pub(super) struct Tied {
    g: CompositionPropertySet,
    /// The pills, from the apps outwards: which side, and the widget's number (None: the clock).
    order: Vec<(bool, Option<u32>)>,
    neck: Neck,
    tile: Tile,
    joined: bool,
    _ties: Vec<Tie>,
    /// Tied while the pills were moving (see [`Dock::settle_squash`]).
    moving: bool,
}

fn animate(c: &Compositor, target: &CompositionObject, property: &str, expr: &str, refs: &[(&str, &CompositionObject)]) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    for (name, r) in refs {
        ex.SetReferenceParameter(&HSTRING::from(*name), *r)?;
    }
    target.StartAnimation(&HSTRING::from(property), &ex)
}

/// The shape of what a pill shows: how far in from the glass it starts, and its corner radius.
#[derive(Clone, Copy, PartialEq)]
struct Tile {
    edge: f32,
    round: f32,
}

/// Cuts `v` off, with round corners, where it goes past `end` (dock pixels), having moved by `x.X`.
fn swallow(c: &Compositor, v: &Visual, end: &str, left_side: bool, tile: Tile, g: &CompositionPropertySet, x: &CompositionPropertySet) -> Result<()> {
    let Tile { edge, round } = tile;
    let shape = c.CreateRoundedRectangleGeometry()?;
    let refs: [(&str, &CompositionObject); 4] = [("v", &v.cast()?), ("g", &g.cast()?), ("x", &x.cast()?), ("s", &shape.cast()?)];
    // What's left to see, across: from well outside the pill to the dock's end. (When the pill
    // is in place the shape is well outside all round, so nothing it draws past its edges is cut.)
    let far = 20.0 + 2.0 * round;
    let (from, across) = if left_side {
        (format!("{}", -far), format!("Clamp({end} - {edge} - v.Offset.X - x.X, -{far}, v.Size.X + {far}) + {far}"))
    } else {
        let from = format!("Clamp({end} + {edge} - v.Offset.X - x.X, -{far}, v.Size.X + {far})");
        (from.clone(), format!("v.Size.X + {far} - {from}"))
    };
    let shape = shape.cast()?;
    animate(c, &shape, "Offset", &format!("g.Q > 0 ? Vector2({from}, {edge}) : Vector2(-{far}, -{far})"), &refs)?;
    animate(c, &shape, "Size", &format!("g.Q > 0 ? Vector2({across}, Max(v.Size.Y - {}, 0)) : Vector2(v.Size.X + {1}, v.Size.Y + {1})", 2.0 * edge, 2.0 * far), &refs)?;
    animate(c, &shape, "CornerRadius", &format!("Vector2(Min({round}, s.Size.X * 0.5), Min({round}, s.Size.Y * 0.5))"), &refs)?;
    v.SetClip(&c.CreateGeometricClipWithGeometry(&shape.cast::<CompositionRoundedRectangleGeometry>()?)?)
}

/// How far pills hang together, in pixels.
#[derive(Clone, Copy, PartialEq)]
struct Neck {
    /// The glass's corner radius.
    round: f32,
    /// The gap between pills at rest, and how much further they reach for each other (`ST` 1).
    gap: f32,
    stretch: f32,
}

/// The insets of a clip that cuts nothing.
const OPEN: f32 = -20.0;

/// Cuts `v` off at its left and right by those expressions' values, if more than 0.
fn cut_ends(c: &Compositor, v: &Visual, left: &str, right: &str, refs: &[(&str, &CompositionPropertySet)]) -> Result<()> {
    let clip = c.CreateInsetClip()?;
    for (side, by) in [("LeftInset", left), ("RightInset", right)] {
        bind(c, &clip, side, &format!("{by} > 0 ? {by} : {OPEN}"), refs)?;
    }
    clip.SetTopInset(OPEN)?;
    clip.SetBottomInset(OPEN)?;
    v.SetClip(&clip)
}

impl Pill<'_> {
    /// Ties what the pill shows to `Q`: each visual, and the opacity it has of its own (an
    /// expression of `f`). Returns the pill's live values: M, how far it has moved, X, the
    /// same with the plate's wobble, and A, how much of it shows.
    fn tie(&self, c: &Compositor, g: &CompositionPropertySet, shown: &[(Visual, &str, Option<&CompositionPropertySet>)], tile: Tile, joined: bool) -> Result<Tie> {
        let left_side = self.left_side;
        let x = c.CreatePropertySet()?;
        for (k, v) in [("M", 0.0), ("X", 0.0), ("A", 1.0)] {
            x.InsertScalar(&HSTRING::from(k), v)?;
        }
        bind(c, &x, "M", if left_side { "g.Q * g.DL" } else { "-g.Q * g.DR" }, &[("g", g)])?;
        bind(c, &x, "X", if left_side { "x.M - g.KL" } else { "x.M + g.KR" }, &[("g", g), ("x", &x)])?;
        // The apps' end the pill goes into. (In the joined dock ML/MR belong to the outer ends.)
        // Where the search field is wider than the apps, that's soon the field's end.
        let fast = |to: &str, wider: &str| format!("({wider} ? Clamp(g.Q * 5, 0, 1) : g.Q) * {to}");
        let edge = if left_side { format!("(g.EL + {})", fast("g.FL", "g.FL < 0")) } else { format!("(g.ER + {})", fast("g.FR", "g.FR > 0")) };
        let edge = match (left_side, joined) {
            (_, true) => edge,
            (true, false) => format!("({edge} + g.H * g.ML)"),
            (false, false) => format!("({edge} + g.H * g.MR)"),
        };
        // Fades as less of it is left outside, and all of it is gone before the search field is
        // all there.
        let (left, width) = (self.left, self.width);
        let out = if left_side { format!("{edge} - {left} - x.X") } else { format!("{left} + {width} + x.X - {edge}") };
        bind(c, &x, "A", &format!("g.Q > 0 ? Clamp(({out}) / Max({width}, 1) * 1.4, 0, 1) * (1 - Clamp((g.Q - 0.4) / 0.45, 0, 1)) : 1"), &[("g", g), ("x", &x)])?;
        for (v, own, f) in shown {
            bind(c, v, "TransformMatrix", SLIDE, &[("x", &x)])?;
            swallow(c, v, &edge, left_side, tile, g, &x)?;
            let mut refs = vec![("x", &x)];
            if let Some(f) = f { refs.push(("f", *f)); }
            bind(c, v, "Opacity", &format!("({own}) * x.A"), &refs)?;
        }
        Ok(x)
    }

    /// Works out how the pill meets the plate: `x` is its live values and `inner` those of the
    /// next one towards the apps.
    fn meet(&self, c: &Compositor, g: &CompositionPropertySet, x: &Tie, inner: Option<&Tie>, neck: &Neck) -> Result<()> {
        let Pill { left, width, left_side } = *self;
        let [raw_l, raw_r] = raw_ends();
        // Expressions for the left side, or the right one.
        let on = |l: String, r: String| if left_side { l } else { r };
        // Taken in once this far inside the plate, when each reaches this far past the line.
        let deep = neck.round * 0.7;
        let most = neck.round - deep / 2.0;
        let mut refs = vec![("g", g), ("x", x)];
        if let Some(p) = inner { refs.push(("p", p)); }
        for (k, expr) in [
            // F: its far end. P: the end of the dock it meets. G: the gap between the two.
            ("F", on(format!("{left} + x.M"), format!("{left} + {width} + x.M"))),
            ("P", match inner {
                Some(_) => on(format!("Min({raw_l}, p.F)"), format!("Max({raw_r}, p.F)")),
                None => on(raw_l, raw_r),
            }),
            ("G", on(format!("x.P - {left} - {width} - x.M"), format!("{left} + x.M - x.P"))),
            // T: 1 once the plate has taken it in. E: how far both reach past the line.
            ("T", format!("((g.Q > 0) && (x.G < -{deep})) ? 1 : 0")),
            ("E", format!("((Max(g.Q, g.ST) > 0) && (x.T < 1)) ? {most} * (1 - Clamp((x.G + {deep}) / ({} + g.ST * {}), 0, 1)) : 0", neck.gap + deep, neck.stretch)),
            // O: where the line is, outwards from P (on a whole pixel, so both end there cleanly).
            ("O", on("x.P - Floor(x.P - x.G * 0.5 - g.KL) - g.KL".into(), "Floor(x.P + x.G * 0.5 + g.KR) - x.P - g.KR".into())),
            // C: what's cut off this one, and D: off the end it meets.
            ("C", "(x.E > x.G * 0.5) ? Max(x.E - x.G + x.O, 0) : 0".into()),
            ("D", "(x.E > x.G * 0.5) ? Max(x.E - x.O, 0) : 0".into()),
        ] {
            x.InsertScalar(&HSTRING::from(k), 0.0)?;
            bind(c, x, k, &expr, &refs)?;
        }
        Ok(())
    }

    /// Ties the pill's glass to its live values, and to those of the next one outwards.
    fn tie_glass(&self, c: &Compositor, g: &CompositionPropertySet, glass: &Visual, x: &Tie, outer: Option<&Tie>) -> Result<()> {
        let Pill { left, width, left_side } = *self;
        let (mut reach, mut cut_off) = ("0", "0");
        let mut refs = vec![("g", g), ("x", x)];
        if let Some(n) = outer {
            (reach, cut_off) = ("n.E", "n.D");
            refs.push(("n", n));
        }
        let from = if left_side { reach } else { "x.E" };
        bind(c, glass, "Offset", &format!("Vector3({left} + x.X - {from}, g.Top - g.KV, 0)"), &refs)?;
        bind(c, glass, "Size", &format!("Vector2({width} + x.E + {reach}, g.Height + 2 * g.KV)"), &refs)?;
        let (l, r) = if left_side { (cut_off, "x.C") } else { ("x.C", cut_off) };
        cut_ends(c, glass, l, r, &refs)?;
        bind(c, glass, "Opacity", "1 - x.T", &[("x", x)])
    }
}

const SLIDE: &str = "Matrix4x4(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x.X, 0, 0, 1)";

impl Dock {
    /// Ties the side pills to `Q`, and to where they and the dock's ends are now. If they're the
    /// same pills as last time (and not `anew`), only the distances change.
    fn tie_pills(&self, bar: (i32, i32), anew: bool) -> Result<()> {
        let g = self.visuals.g.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        let c = &self.gfx.compositor;
        let joined = self.cfg.layout.pill_spacing == 0.0;
        let (l, r) = (self.rest.left.round(), self.rest.right.round());
        let (bl, br) = (bar.0 as f32, bar.1 as f32);
        let (dl, dr) = ((bl - self.rest.outer_left).max(0.0), (self.rest.outer_right - br).max(0.0));
        for (k, v) in [("EL", l), ("ER", r), ("FL", bl - l), ("FR", br - r), ("BL", bl), ("BR", br),
            ("DL", dl), ("DR", dr)] {
            g.InsertScalar(&HSTRING::from(k), v)?;
        }
        let m = self.metrics();
        let neck = Neck { round: self.corner_px(&m), gap: (crate::widgets::px(self.cfg.layout.pill_spacing, m.s) - 1.0).max(0.5), stretch: 40.0 * m.s };
        // (One there's no room for isn't shown.)
        let slots = |left_side: bool| {
            let mut slots: Vec<_> = self.strip.slots.iter().enumerate()
                .filter(|(_, w)| (w.strip == crate::widgets::Strip::Left) == left_side)
                .filter_map(|(i, w)| self.rest.widget_left.get(i).filter(|l| !l.is_nan()).map(|l| (*l, w)))
                .collect();
            slots.sort_by(|a, b| if left_side { b.0.total_cmp(&a.0) } else { a.0.total_cmp(&b.0) });
            slots
        };
        let mut order: Vec<_> = [true, false].into_iter().flat_map(|side| slots(side).into_iter().map(move |(_, w)| (side, Some(w.n)))).collect();
        if self.status.is_some() { order.push((false, None)); }
        // (Liquid glass's widgets are as big as their glass, and so are all of them at the side.)
        let edge = if self.cfg.layout.dock_edge.side() || self.cfg.dock_look().is_some_and(crate::cards::win::chips::soft) { 0.0 } else { (5.0 * widget_scale(&self.cfg, &m)).round() };
        let tile = Tile { edge, round: (neck.round - edge).max(0.0) };
        // What follows a value that is moving when it's tied can stay where it is once that
        // value stops, so the ties are left alone unless they have to change.
        if !anew && self.search.tied.borrow().as_ref().is_some_and(|t| t.g == *g && t.order == order && t.neck == neck && t.tile == tile && t.joined == joined) {
            return Ok(());
        }
        let mut ties: Vec<Tie> = Vec::new();
        for left_side in [true, false] {
            let mut side: Vec<(String, String, Visual, Tie)> = Vec::new();
            for (_, w) in slots(left_side) {
                let (left, width) = (crate::widgets::slot::WidgetSlot::left_expr(w.n), format!("(g.W{}W * g.SideScale)", w.n));
                let shown = [(w.sprite.cast()?, TAKEOVER_IN, Some(&w.fx)), (w.ghost.cast()?, TAKEOVER_OUT, Some(&w.fx)), (w.light.cast()?, "1", None), (w.ground.cast()?, GROUND_IN, Some(&w.fx)), (w.rim.cast()?, GROUND_IN, Some(&w.fx))];
                let x = Pill { left: &left, width: &width, left_side }.tie(c, g, &shown, tile, joined)?;
                side.push((left, width, w.island.cast()?, x));
            }
            if !left_side && let Some(st) = &self.status {
                st.pod.SetSize(v2(self.win_w, m.win_h))?;
                let (left, width) = (STATUS_LEFT.to_string(), "(g.TW * g.SideScale)".to_string());
                let x = Pill { left: &left, width: &width, left_side }.tie(c, g, &[(st.pod.cast()?, "1", None)], tile, joined)?;
                side.push((left, width, st.island.cast()?, x));
            }
            if joined {
                // Only lines between two parts of the one plate.
                for (_, _, line, x) in &side {
                    bind(c, line, "TransformMatrix", SLIDE, &[("x", x)])?;
                    bind(c, line, "Opacity", "x.A", &[("x", x)])?;
                }
            } else {
                for (i, (left, width, _, x)) in side.iter().enumerate() {
                    let inner = i.checked_sub(1).map(|i| &side[i].3);
                    Pill { left, width, left_side }.meet(c, g, x, inner, &neck)?;
                }
                for (i, (left, width, glass, x)) in side.iter().enumerate() {
                    Pill { left, width, left_side }.tie_glass(c, g, glass, x, side.get(i + 1).map(|p| &p.3))?;
                }
                // The plate goes to the far end of the last pill it has taken in, and reaches
                // for the next one.
                let (end, cut_off, sign, none) = if left_side { ("NL", "CL", "-", FAR) } else { ("NR", "CR", "+", -FAR) };
                let (mut to, mut by) = (side.last().map_or(format!("{none}"), |_| format!("x{}.F", side.len() - 1)), "0".to_string());
                for i in (0..side.len()).rev() {
                    to = format!("(x{i}.T > 0 ? {to} : x{i}.P {sign} x{i}.E)");
                    by = format!("(x{i}.T > 0 ? {by} : x{i}.D)");
                }
                // (All the way in, the plate is the search field's size, wherever the pills are.)
                (to, by) = (format!("(g.Q >= 1 ? {none} : {to})"), format!("(g.Q >= 1 ? 0 : {by})"));
                let names: Vec<_> = (0..side.len()).map(|i| format!("x{i}")).collect();
                let refs: Vec<_> = names.iter().zip(&side).map(|(n, p)| (n.as_str(), &p.3)).chain([("g", g)]).collect();
                bind(c, g, end, &to, &refs)?;
                bind(c, g, cut_off, &by, &refs)?;
            }
            ties.extend(side.into_iter().map(|p| p.3));
        }
        self.search.tied.replace(Some(Tied { g: g.clone(), order, neck, tile, joined, _ties: ties, moving: self.squash_left().is_some() }));
        Ok(())
    }

    /// The pills are in, or out again: everything is put where it was going, and tied once more
    /// if that had to be done on the way (see `tie_pills`).
    pub(super) fn settle_squash(&mut self) {
        if self.search.until.is_none() || self.squash_left().is_some() { return; }
        self.search.until = None;
        if let Some(g) = &self.visuals.g {
            set(g, "Q", if self.search.bar.is_some() && self.search.squash { 1.0 } else { 0.0 });
            for k in ["KL", "KR", "KV", "ST"] { set(g, k, 0.0); }
        }
        let moving = self.search.tied.borrow().as_ref().is_some_and(|t| t.moving);
        if moving && let Some(bar) = self.search.to {
            let _ = self.tie_pills(bar, true);
        }
    }

    /// Something beside the apps changed while search has the pills inside the dock.
    pub(super) fn follow_squash(&self) {
        if self.search.squash && let Some(bar) = self.search.bar {
            let _ = self.tie_pills(bar, false);
        }
    }

    /// Sends the side pills into the dock, or lets them back out, from wherever they are.
    pub(super) fn squash_pills(&mut self, bar: (i32, i32), opening: bool) {
        let Some(g) = self.visuals.g.clone() else { return };
        let c = self.gfx.compositor.clone();
        let now = std::time::Instant::now();
        let turning = self.search.until.is_some_and(|t| t > now);
        self.search.to = Some(bar);
        if let Err(e) = self.tie_pills(bar, opening && !turning) {
            crate::health::log(&format!("side pills couldn't follow search: {}", e.message()));
        }
        // (Longer than the crossfade, which hands over to the search field at the same time.)
        let travel = (bar.0 as f32 - self.rest.outer_left).max(self.rest.outer_right - bar.1 as f32) / self.scale;
        let total = (crate::morph::search_ms() as f32 * 1.8 * way_longer(travel)) as u32;
        self.search.until = Some(now + std::time::Duration::from_millis(total as u64));
        let has = |a: f32, b: f32| if (a - b).abs() > 0.5 { 1.0 } else { 0.0 };
        let (left, right) = (has(self.rest.outer_left, self.rest.left), has(self.rest.outer_right, self.rest.right));
        let _ = play(&c, &g, opening, turning, total, travel, self.scale, left, right);
    }

    /// The pills are on their way in or out (and the dock wobbling), and how much longer.
    pub(super) fn squash_left(&self) -> Option<u32> {
        let left = self.search.until?.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        (left > 0).then_some(left)
    }
}

/// How much longer the way takes with many or wide pills, whose ends go further.
fn way_longer(travel: f32) -> f32 {
    1.0 + 0.3 * ((travel - 250.0) / 400.0).clamp(0.0, 1.0)
}

/// A stop on the way: when (a share of the whole), what value, and the curve that leads to it.
type Stop = (f32, f32, ((f32, f32), (f32, f32)));

const SOFT: ((f32, f32), (f32, f32)) = ((0.35, 0.0), (0.65, 1.0));

/// The way in or out, and the plate's wobble at the end of it. `turning`: the way before
/// wasn't finished yet.
#[allow(clippy::too_many_arguments)]
fn play(c: &Compositor, g: &CompositionPropertySet, opening: bool, turning: bool, total: u32, travel: f32, s: f32, left: f32, right: f32) -> Result<()> {
    // The way: Q. (Back and too far are a few pixels, however far the pills go.)
    let (back, over) = (-(9.0 / travel.max(1.0)).min(0.025), -(6.0 / travel.max(1.0)).min(0.01));
    let way: &[Stop] = if !opening {
        // Thrown out, a touch too far, and back.
        &[(0.55, over, ((0.1, 0.5), (0.35, 1.0))), (0.9, 0.0, SOFT)]
    } else if turning {
        &[(0.56, 1.0, ((0.5, 0.0), (0.85, 0.6)))]
    } else {
        // Back a touch first, then in, faster and faster.
        &[(0.17, back, SOFT), (0.58, 1.0, ((0.55, 0.0), (0.9, 0.65)))]
    };
    // The wobble at each end (more than 0: outwards) and up and down, in pixels.
    let (ends, tall): (&[Stop], &[Stop]) = if opening {
        (
            &[(0.38, 0.0, SOFT), (0.6, -5.0, SOFT), (0.74, 9.0, SOFT), (0.88, -2.0, SOFT), (1.0, 0.0, SOFT)],
            &[(0.35, 0.0, SOFT), (0.6, 6.0, SOFT), (0.75, -3.0, SOFT), (0.89, 1.0, SOFT), (1.0, 0.0, SOFT)],
        )
    } else {
        (
            &[(0.12, -4.0, SOFT), (0.35, 3.0, SOFT), (0.6, 0.0, SOFT)],
            &[(0.12, 3.0, SOFT), (0.4, 0.0, SOFT)],
        )
    };
    let run = |name: &str, stops: &[Stop], by: f32| -> Result<()> {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        for &(t, v, (p, q)) in stops {
            a.InsertKeyFrameWithEasingFunction(t, v * by, &c.CreateCubicBezierEasingFunction(v2(p.0, p.1), v2(q.0, q.1))?)?;
        }
        let last = stops.last().map_or(0.0, |s| s.1 * by);
        if stops.last().is_some_and(|s| s.0 < 1.0) { a.InsertKeyFrame(1.0, last)?; }
        a.SetDuration(ms(total))?;
        g.StartAnimation(&HSTRING::from(name), &a)
    };
    run("Q", way, 1.0)?;
    run("KL", ends, s * left)?;
    run("KR", ends, s * right)?;
    run("KV", tall, s * left.max(right))?;
    // Going in, they catch on to each other early. Coming out, they hang on until they're
    // nearly in place, and let go slowly.
    let hang: &[Stop] = if opening && turning {
        &[(0.32, 0.8, SOFT), (0.6, 0.0, SOFT)]
    } else if opening {
        &[(0.17, 0.0, SOFT), (0.32, 0.8, SOFT), (0.6, 0.0, SOFT)]
    } else {
        &[(0.06, 1.0, SOFT), (0.3, 1.0, SOFT), (0.8, 0.0, SOFT)]
    };
    run("ST", hang, 1.0)
}

#[test]
#[ignore = "requires a Windows desktop compositor"]
fn hidden_side_pills_follow_search() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
        let mut d = Dock::new(hwnd, Gfx::new(&engine, hwnd).unwrap(), MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
        d.cfg.layout.dock_edge = config::Edge::Bottom;
        d.cfg.status.status_area = true;
        d.cfg.widgets.resources = true;
        d.cfg.widgets.stocks = true;
        d.cfg.animation.reduce_motion = false;
        d.cfg.animation.animation_ms = 140;
        d.cfg.search.whole_dock = true;
        for spacing in [8.0, 0.0] {
            d.cfg.layout.pill_spacing = spacing;
            d.rebuild();
            assert!(d.status.is_some() && d.strip.slots.len() >= 2);
            // A refused expression would leave the pills standing.
            d.tie_pills((400, 800), true).unwrap();
            d.search_visible(Some(d.search_anchor().0));
            assert!(d.search.squash);
            // The dock laid out again on the way (an app opened, a value ticked): the pills keep
            // following what they follow.
            let ties = |d: &Dock| d.search.tied.borrow().as_ref().map(|t| (t._ties.clone(), t.moving)).unwrap();
            let before = ties(&d);
            d.relayout_islands();
            assert!(ties(&d) == before);
            // A pill gone on the way: tied anew at once, and once more when they've settled.
            let gone = d.strip.slots.pop().unwrap();
            d.drop_slot(&gone);
            d.relayout_islands();
            assert!(ties(&d).0 != before.0 && ties(&d).1);
            d.search.until = Some(std::time::Instant::now());
            d.settle_squash();
            assert!(!ties(&d).1);
            d.search_visible(None);
            assert!(!d.search.squash && d.search.bar.is_none());
        }
        drop(d);
        let _ = DestroyWindow(hwnd);
    }
}
