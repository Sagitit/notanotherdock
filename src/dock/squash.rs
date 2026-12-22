//! Search with "Hide side pills": the pills beside the apps slide into the dock and are
//! squashed flat against its ends, and come back out when search closes.
//!
//! Everything follows one live value, `Q` (0: in place, 1: gone), so turning round halfway
//! carries on from wherever the pills are. Each side moves as one row: what reaches the dock's
//! end first is squashed first, and the outermost pill last.

use super::*;

/// How far the dock's ends give as the pills land (pixels at 100 % scaling).
const GIVE: f32 = 6.0;
/// How tall a pill still is, as a share of the dock, as the last of it goes in.
const TAPER: f32 = 0.55;

pub(super) type Curve = ((f32, f32), (f32, f32));

/// How long going in or out takes, and its curve: in, it picks up speed and lands hard;
/// out is the same played backwards.
pub(super) fn pace(opening: bool) -> (u32, Curve) {
    let curve = if opening { ((0.5, 0.05), (0.75, 0.75)) } else { ((0.25, 0.25), (0.5, 0.95)) };
    (crate::morph::search_ms(), curve)
}

/// The live values, for a newly built dock (`gone`: search is open with the pills inside).
pub(super) fn reset(g: &CompositionPropertySet, gone: bool) -> Result<()> {
    // EL/ER: the apps' plate at rest. FL/FR: how far its ends go to fit the search field.
    // DL/DR: how far each side's outermost edge travels. BL/BR: the ends' give.
    for k in ["EL", "ER", "FL", "FR", "DL", "DR", "BL", "BR"] {
        g.InsertScalar(&HSTRING::from(k), 0.0)?;
    }
    g.InsertScalar(&HSTRING::from("Q"), if gone { 1.0 } else { 0.0 })
}

/// How wide a pill is drawn (a share of its width) and how far its left edge has moved, for a
/// pill at `left`, `width` wide (both expressions).
fn pill_exprs(left: &str, width: &str, left_side: bool, joined: bool) -> (String, String) {
    // The dock's end the pill goes into (not its settling back, which would let a sliver out). In the joined dock ML/MR belong to the outer ends.
    let mag = |k: &str| if joined { String::new() } else { format!(" + g.H * g.{k}") };
    let (edge, gap) = if left_side {
        let edge = format!("(g.EL + g.Q * g.FL{} - Max(g.BL, 0))", mag("ML"));
        let gap = format!("({edge} - {left} - {width} - g.Q * g.DL)");
        (edge, gap)
    } else {
        let edge = format!("(g.ER + g.Q * g.FR{} + Max(g.BR, 0))", mag("MR"));
        let gap = format!("({left} - {edge} - g.Q * g.DR)");
        (edge, gap)
    };
    let share = format!("g.Q > 0 ? Clamp(({gap} + {width}) / Max({width}, 1), 0, 1) : 1");
    let moved = if left_side {
        format!("g.Q > 0 ? {edge} - Max({gap}, 0) - p.S * {width} - {left} : 0")
    } else {
        format!("g.Q > 0 ? {edge} + Max({gap}, 0) - {left} : 0")
    };
    (share, moved)
}

/// Makes every visual of one pill follow it: `left` is the pill's left edge. Returns the values
/// they follow, to be kept: once let go, they stop where they are.
fn follow(c: &Compositor, g: &CompositionPropertySet, visuals: &[Visual], left: &str, width: &str, left_side: bool, joined: bool) -> Result<[CompositionPropertySet; 2]> {
    // (Two sets: a set can't follow a value of its own.)
    let (p, x) = (c.CreatePropertySet()?, c.CreatePropertySet()?);
    p.InsertScalar(&HSTRING::from("S"), 1.0)?;
    x.InsertScalar(&HSTRING::from("X"), 0.0)?;
    let (share, moved) = pill_exprs(left, width, left_side, joined);
    bind(c, &p, "S", &share, &[("g", g)])?;
    bind(c, &x, "X", &moved, &[("g", g), ("p", &p)])?;
    // Squashed about the pill's own left edge and the dock's middle line, whichever part of
    // the pill this is. Exactly nothing when the pill is in place, so its text stays sharp.
    let tall = format!("({TAPER} + {} * p.S)", 1.0 - TAPER);
    let matrix = format!(
        "Matrix4x4(p.S, 0, 0, 0, 0, {tall}, 0, 0, 0, 0, 1, 0, \
         x.X + (p.S - 1) * (this.Target.Offset.X - {left}), \
         (1 - {tall}) * (g.Top + g.Height * 0.5 - this.Target.Offset.Y), 0, 1)"
    );
    for v in visuals {
        bind(c, v, "TransformMatrix", &matrix, &[("g", g), ("p", &p), ("x", &x)])?;
    }
    Ok([p, x])
}

impl Dock {
    /// Ties the side pills to `Q`, and to where they and the dock's ends are now.
    fn tie_pills(&self, bar: (i32, i32)) -> Result<()> {
        let g = self.visuals.g.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        let c = &self.gfx.compositor;
        let (l, r) = (self.rest.left.round(), self.rest.right.round());
        let (bl, br) = (bar.0 as f32, bar.1 as f32);
        for (k, v) in [("EL", l), ("ER", r), ("FL", bl - l), ("FR", br - r),
            ("DL", (bl - self.rest.outer_left).max(0.0)), ("DR", (self.rest.outer_right - br).max(0.0))] {
            g.InsertScalar(&HSTRING::from(k), v)?;
        }
        let joined = self.cfg.layout.pill_spacing == 0.0;
        let mut ties = Vec::new();
        for w in &self.strip.slots {
            let parts = [w.island.cast()?, w.ghost.cast()?, w.sprite.cast()?];
            ties.push(follow(c, g, &parts, &crate::widgets::slot::WidgetSlot::left_expr(w.n), &format!("g.W{}W", w.n),
                w.strip == crate::widgets::Strip::Left, joined)?);
        }
        if let Some(st) = &self.status {
            let mut parts: Vec<Visual> = vec![st.island.cast()?, st.sprite.cast()?, st.tail.cast()?];
            for p in st.icons.values() { parts.push(p.visual.cast()?); }
            ties.push(follow(c, g, &parts, STATUS_LEFT, "g.TW", false, joined)?);
        }
        self.search.ties.replace(ties);
        Ok(())
    }

    /// Something beside the apps changed while search has the pills inside the dock.
    pub(super) fn follow_squash(&self) {
        if self.search.squash && let Some(bar) = self.search.bar {
            let _ = self.tie_pills(bar);
        }
    }

    /// Squashes the side pills into the dock, or lets them back out, from wherever they are.
    pub(super) fn squash_pills(&self, bar: (i32, i32), opening: bool) {
        let Some(g) = self.visuals.g.as_ref() else { return };
        let c = &self.gfx.compositor;
        let (ms, curve) = pace(opening);
        if let Err(e) = self.tie_pills(bar) {
            crate::health::log(&format!("side pills couldn't follow search: {}", e.message()));
        }
        glide_eased(c, g, "Q", &mut 0.0, if opening { 1.0 } else { 0.0 }, ms, curve);
        for (name, pills) in [("BL", self.rest.outer_left < self.rest.left - 0.5), ("BR", self.rest.outer_right > self.rest.right + 0.5)] {
            if pills { let _ = give(c, g, name, GIVE * self.scale, ms, opening); }
        }
    }
}

/// One end of the dock gives as pills land in it (or leave) and settles back.
fn give(c: &Compositor, g: &CompositionPropertySet, name: &str, by: f32, dur: u32, opening: bool) -> Result<()> {
    let a = c.CreateScalarKeyFrameAnimation()?;
    let soft = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.6, 1.0))?;
    a.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
    // (Shares of 1.7 times the slide: the last pill lands at 1 / 1.7.)
    let steps: &[(f32, f32)] = if opening { &[(0.25, 0.0), (0.62, 1.0), (0.81, -0.25), (1.0, 0.0)] } else { &[(0.12, 0.5), (0.45, 0.0), (1.0, 0.0)] };
    for &(t, k) in steps {
        a.InsertKeyFrameWithEasingFunction(t, by * k, &soft)?;
    }
    a.SetDuration(ms(dur * 17 / 10))?;
    g.StartAnimation(&HSTRING::from(name), &a)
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
        d.cfg.animation.reduce_motion = false;
        d.cfg.animation.animation_ms = 140;
        d.cfg.search.whole_dock = true;
        for spacing in [8.0, 0.0] {
            d.cfg.layout.pill_spacing = spacing;
            d.rebuild();
            assert!(d.status.is_some() && !d.strip.slots.is_empty());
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
