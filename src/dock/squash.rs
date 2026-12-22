//! Search with "Hide side pills": the pills beside the apps go into the dock when search opens,
//! and come back out when it closes.
//!
//! Everything follows one live value, `Q` (0: in place, 1: gone), so turning round halfway
//! carries on from wherever the pills are. What the pills show is never squeezed: it slides
//! in with them, and fades and is cut off at the dock's end. A pill the plate has touched is
//! part of it: the plate then goes on to the pill's far end, and the pill's own glass is hidden.

use super::*;

/// Where the plate's left and right edges go of their own accord (expressions).
fn raw_ends() -> [String; 2] {
    [
        "(g.L + g.H * g.ML + g.Q * g.GL)".into(),
        "(g.R + g.H * g.MR + g.Q * g.GR)".into(),
    ]
}

/// The plate's left and right edges, and its top and height (expressions): as laid out, and
/// what search does to them on top. (NL/NR: the far ends of the pills it has taken in.)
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

/// The live values, for a newly built dock (`gone`: search is open with the pills inside).
pub(super) fn reset(g: &CompositionPropertySet, gone: bool) -> Result<()> {
    // EL/ER: the apps' ends at rest. FL/FR: how far those go to fit the search field, and
    // GL/GR: how far the plate's do (they differ in the joined dock).
    // DL/DR: how far each side's outermost edge travels.
    // KL/KR/KV: the plate's wobble as the pills land, at each end and up and down.
    for k in ["EL", "ER", "FL", "FR", "GL", "GR", "DL", "DR", "KL", "KR", "KV"] {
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
pub(super) type Tie = CompositionPropertySet;

fn animate(c: &Compositor, target: &CompositionObject, property: &str, expr: &str, refs: &[(&str, &CompositionObject)]) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    for (name, r) in refs {
        ex.SetReferenceParameter(&HSTRING::from(*name), *r)?;
    }
    target.StartAnimation(&HSTRING::from(property), &ex)
}

/// Cuts `v` off where it goes past `edge` (dock pixels), having moved by `x.X`.
fn cut(c: &Compositor, v: &Visual, edge: &str, left_side: bool, g: &CompositionPropertySet, x: &CompositionPropertySet) -> Result<()> {
    let clip = c.CreateInsetClip()?;
    let (side, inset) = if left_side {
        ("RightInset", format!("v.Offset.X + v.Size.X + x.X - {edge}"))
    } else {
        ("LeftInset", format!("{edge} - v.Offset.X - x.X"))
    };
    // (Well outside when the pill is in place, so nothing it draws past its edges is cut.)
    animate(c, &clip.cast()?, side, &format!("g.Q > 0 ? Clamp({inset}, -20, Max(v.Size.X, 0)) : -20"),
        &[("v", &v.cast()?), ("g", &g.cast()?), ("x", &x.cast()?)])?;
    if left_side { clip.SetLeftInset(-20.0)?; } else { clip.SetRightInset(-20.0)?; }
    clip.SetTopInset(-20.0)?;
    clip.SetBottomInset(-20.0)?;
    v.SetClip(&clip)
}

impl Pill<'_> {
    /// Where its far end is once the plate has touched it, and out of the way until then
    /// (an expression; `x.X` is how far it has moved).
    fn far(&self) -> String {
        let [l, r] = raw_ends();
        let Pill { left, width, .. } = self;
        if self.left_side {
            format!("((g.Q > 0) && ({l} <= {left} + {width} + x.X)) ? {left} + x.X : {FAR}")
        } else {
            format!("((g.Q > 0) && ({r} >= {left} + x.X)) ? {left} + {width} + x.X : -{FAR}")
        }
    }

    /// Ties the pill's glass and what it shows to `Q`. `shown`: each visual, and the opacity
    /// it has of its own (an expression of `f`).
    fn tie(&self, c: &Compositor, g: &CompositionPropertySet, glass: &Visual, shown: &[(Visual, &str, Option<&CompositionPropertySet>)], joined: bool) -> Result<Tie> {
        let left_side = self.left_side;
        let x = c.CreatePropertySet()?;
        x.InsertScalar(&HSTRING::from("X"), 0.0)?;
        x.InsertScalar(&HSTRING::from("A"), 1.0)?;
        bind(c, &x, "X", if left_side { "g.Q * g.DL" } else { "-g.Q * g.DR" }, &[("g", g)])?;
        // Seen until the glass is taken in, and gone before it's over the search field.
        bind(c, &x, "A", "1 - Clamp((g.Q - 0.2) / 0.5, 0, 1)", &[("g", g)])?;
        // The apps' end the pill goes into. (In the joined dock ML/MR belong to the outer ends.)
        let edge = match (left_side, joined) {
            (true, false) => "(g.EL + g.Q * g.FL + g.H * g.ML)",
            (true, true) => "(g.EL + g.Q * g.FL)",
            (false, false) => "(g.ER + g.Q * g.FR + g.H * g.MR)",
            (false, true) => "(g.ER + g.Q * g.FR)",
        };
        let slide = "Matrix4x4(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x.X, 0, 0, 1)";
        for (v, own, f) in shown {
            bind(c, v, "TransformMatrix", slide, &[("x", &x)])?;
            cut(c, v, edge, left_side, g, &x)?;
            let mut refs = vec![("x", &x)];
            if let Some(f) = f { refs.push(("f", *f)); }
            bind(c, v, "Opacity", &format!("({own}) * x.A"), &refs)?;
        }
        bind(c, glass, "TransformMatrix", slide, &[("x", &x)])?;
        if joined {
            // Only a line between two parts of the one plate.
            bind(c, glass, "Opacity", "x.A", &[("x", &x)])?;
        } else {
            x.InsertScalar(&HSTRING::from("F"), if left_side { FAR } else { -FAR })?;
            bind(c, &x, "F", &self.far(), &[("g", g), ("x", &x)])?;
            bind(c, glass, "Opacity", &format!("Abs(x.F) < {} ? 0 : 1", FAR / 2.0), &[("x", &x)])?;
        }
        Ok(x)
    }
}

impl Dock {
    /// Ties the side pills to `Q`, and to where they and the dock's ends are now.
    fn tie_pills(&self, bar: (i32, i32)) -> Result<()> {
        let g = self.visuals.g.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        let c = &self.gfx.compositor;
        let joined = self.cfg.layout.pill_spacing == 0.0;
        let (l, r) = (self.rest.left.round(), self.rest.right.round());
        let (pl, pr) = self.rest.plate_edges(joined);
        let (bl, br) = (bar.0 as f32, bar.1 as f32);
        let (dl, dr) = ((bl - self.rest.outer_left).max(0.0), (self.rest.outer_right - br).max(0.0));
        for (k, v) in [("EL", l), ("ER", r), ("FL", bl - l), ("FR", br - r), ("GL", bl - pl.round()), ("GR", br - pr.round()),
            ("DL", dl), ("DR", dr)] {
            g.InsertScalar(&HSTRING::from(k), v)?;
        }
        // (Each with the side it's on.)
        let mut ties: Vec<(bool, Tie)> = Vec::new();
        for w in &self.strip.slots {
            let (left, width) = (crate::widgets::slot::WidgetSlot::left_expr(w.n), format!("g.W{}W", w.n));
            let pill = Pill { left: &left, width: &width, left_side: w.strip == crate::widgets::Strip::Left };
            let shown = [(w.sprite.cast()?, TAKEOVER_IN, Some(&w.fx)), (w.ghost.cast()?, TAKEOVER_OUT, Some(&w.fx))];
            ties.push((pill.left_side, pill.tie(c, g, &w.island.cast()?, &shown, joined)?));
        }
        if let Some(st) = &self.status {
            let m = self.metrics();
            st.pod.SetSize(v2(self.win_w, m.win_h))?;
            let pill = Pill { left: STATUS_LEFT, width: "g.TW", left_side: false };
            ties.push((false, pill.tie(c, g, &st.island.cast()?, &[(st.pod.cast()?, "1", None)], joined)?));
        }
        if !joined {
            // The plate goes as far as the furthest pill it has taken in, on each side.
            for (name, left_side, pick, none) in [("NL", true, "Min", FAR), ("NR", false, "Max", -FAR)] {
                let side: Vec<_> = ties.iter().filter(|t| t.0 == left_side).enumerate().map(|(i, t)| (format!("x{i}"), &t.1)).collect();
                let furthest = side.iter().fold(format!("{none}"), |e, (x, _)| format!("{pick}({e}, {x}.F)"));
                let refs: Vec<_> = side.iter().map(|(x, t)| (x.as_str(), *t)).collect();
                bind(c, g, name, &furthest, &refs)?;
            }
        }
        self.search.ties.replace(ties.into_iter().map(|t| t.1).collect());
        Ok(())
    }

    /// Something beside the apps changed while search has the pills inside the dock.
    pub(super) fn follow_squash(&self) {
        if self.search.squash && let Some(bar) = self.search.bar {
            let _ = self.tie_pills(bar);
        }
    }

    /// Sends the side pills into the dock, or lets them back out, from wherever they are.
    pub(super) fn squash_pills(&mut self, bar: (i32, i32), opening: bool) {
        let Some(g) = self.visuals.g.clone() else { return };
        let c = self.gfx.compositor.clone();
        if let Err(e) = self.tie_pills(bar) {
            crate::health::log(&format!("side pills couldn't follow search: {}", e.message()));
        }
        let now = std::time::Instant::now();
        let turning = self.search.until.is_some_and(|t| t > now);
        // (Longer than the crossfade, which hands over to the search field at the same time.)
        let total = crate::morph::search_ms() * 9 / 5;
        self.search.until = Some(now + std::time::Duration::from_millis(total as u64));
        let has = |a: f32, b: f32| if (a - b).abs() > 0.5 { 1.0 } else { 0.0 };
        let (left, right) = (has(self.rest.outer_left, self.rest.left), has(self.rest.outer_right, self.rest.right));
        let _ = play(&c, &g, opening, turning, total, self.scale, left, right);
    }

    /// The pills are on their way in or out (and the dock wobbling), and how much longer.
    pub(super) fn squash_left(&self) -> Option<u32> {
        let left = self.search.until?.saturating_duration_since(std::time::Instant::now()).as_millis() as u32;
        (left > 0).then_some(left)
    }
}

/// A stop on the way: when (a share of the whole), what value, and the curve that leads to it.
type Stop = (f32, f32, ((f32, f32), (f32, f32)));

const SOFT: ((f32, f32), (f32, f32)) = ((0.35, 0.0), (0.65, 1.0));

/// The way in or out, and the plate's wobble at the end of it. `turning`: the way before
/// wasn't finished yet.
#[allow(clippy::too_many_arguments)]
fn play(c: &Compositor, g: &CompositionPropertySet, opening: bool, turning: bool, total: u32, s: f32, left: f32, right: f32) -> Result<()> {
    // The way: Q.
    let way: &[Stop] = if !opening {
        // Thrown out, a touch too far, and back.
        &[(0.55, -0.02, ((0.1, 0.5), (0.35, 1.0))), (0.9, 0.0, SOFT)]
    } else if turning {
        &[(0.56, 1.0, ((0.5, 0.0), (0.85, 0.6)))]
    } else {
        // Back a touch first, then in, faster and faster.
        &[(0.17, -0.025, SOFT), (0.58, 1.0, ((0.55, 0.0), (0.9, 0.65)))]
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
    run("KV", tall, s * left.max(right))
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
            d.tie_pills((400, 800)).unwrap();
            d.search_visible(Some(d.search_anchor().0));
            assert!(d.search.squash);
            d.search_visible(None);
            assert!(!d.search.squash && d.search.bar.is_none());
        }
        drop(d);
        let _ = DestroyWindow(hwnd);
    }
}
