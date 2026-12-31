//! The bend of liquid glass: a piece of it shows what's behind it as a thick slab with a rounded
//! edge does. The middle is what's straight behind; towards the edge the light turns outwards, so
//! the rim shows, squeezed together, what lies just outside the glass.
//!
//! Windows' compositor does the bending itself, from the dock's live copy of the screen
//! (`liquid`): the picture is laid out in strips, each squeezed as much as the slab squeezes
//! there, first down and then across. Where the piece is on the screen is part of the sum, so
//! what shows in the glass is what's behind it in every picture Windows draws, however the piece
//! slides or grows, with nothing drawn anew and nothing to swap when it comes to rest.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;
use windows::core::*;

/// Where a piece of glass, `q` in these expressions, lies on the copy of the screen.
pub struct Place<'a> {
    /// Its top left corner (the copy's pixels), across and down.
    pub at: [String; 2],
    /// How large one of its own pixels is there.
    pub scale: [&'a str; 2],
    /// What the expressions name, besides `q`.
    pub with: Vec<(&'a str, CompositionObject)>,
}

/// The bevel at the edge of a piece: how wide it is, and how far the light turns at the most (px).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bevel {
    band: f32,
    thick: f32,
}

/// Where one strip ends and the next begins, as parts of the bevel: close together at the very
/// edge, where the bend changes fast.
const STEPS: [f32; 7] = [0.0, 1.0 / 24.0, 3.0 / 24.0, 6.0 / 24.0, 10.0 / 24.0, 16.0 / 24.0, 1.0];

/// How thick the glass is for the slider's `bend`. It shows from the first few steps (at 3,
/// nearly half as much as at 24), every step further still adds some, and from 24 up it's in step
/// with the slider.
pub fn thickness(bend: f32) -> f32 {
    match bend.max(0.0) {
        b if b <= 3.0 => b * 0.15,
        b if b <= 24.0 => 0.45 + (b - 3.0) * (0.55 / 21.0),
        b => (b / 24.0).min(2.0),
    }
}

/// The bevel's width: as wide as the corner is round, within reason, and never past the middle.
/// (Small pieces get a band wide enough to see.)
pub fn band(radius: f32, half: f32, s: f32) -> f32 {
    (radius.min(half).max(0.0) * 0.9).clamp(12.0 * s, 24.0 * s).min(half).max(1.0)
}

/// The room (px) a copy of the screen needs round a window for the widest bend.
pub fn room(s: f32) -> i32 {
    Bevel { band: 24.0 * s, thick: 24.0 * s * 1.3 * 2.0 }.turn(0.0).ceil() as i32 + 2
}

impl Bevel {
    fn new(radius: f32, w: f32, h: f32, s: f32, bend: f32) -> Bevel {
        let band = band(radius, w.min(h) * 0.5, s).round().max(1.0);
        Bevel { band, thick: band * 1.3 * thickness(bend) }
    }

    /// How far out the light is turned `depth` px inside the edge. The bevel is a quarter of a
    /// circle in section: the bend follows from how steep it is there (Snell's law).
    fn turn(&self, depth: f32) -> f32 {
        let x = 1.0 - (depth / self.band).clamp(0.0, 1.0);
        let steep = (x * x).min(0.999).asin();
        self.thick * (steep - (steep.sin() / 1.5).asin()).tan()
    }

    /// The strips from the edge inwards: where each begins and ends (whole px from the edge), and
    /// where what it shows does.
    fn strips(&self) -> Vec<([f32; 2], [f32; 2])> {
        let few = [0.0, 0.09, 0.36, 1.0];
        let mut at: Vec<f32> = (if way() == 1 { &few[..] } else { &STEPS[..] }).iter().map(|k| (k * self.band).round()).collect();
        at.dedup();
        at.windows(2).map(|w| ([w[0], w[1]], [w[0] - self.turn(w[0]), w[1] - self.turn(w[1])])).collect()
    }
}

fn way() -> u32 {
    static WAY: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *WAY.get_or_init(|| std::env::var("HARBOR_SLAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// One stretch of the bend: the picture made so far, which reaches `from` px past the piece all
/// round, squeezed to reach only `to`, all of it outside the depth `keep`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Step {
    from: f32,
    to: f32,
    keep: f32,
}

impl Bevel {
    fn steps(&self, out: f32, way: u32) -> Vec<Step> {
        let at = |d: f32| d - self.turn(d);
        let b = self.band;
        // Inside to out: each knot (depth in the glass) is where the bend gets steeper.
        let knots: &[f32] = match way { 2 => &[0.36, 0.09], 3 => &[0.15], _ => &[] };
        // Where the glass's very edge (0) and depth `d` have come to after the steps so far.
        let mut steps = Vec::new();
        let (mut keep, mut reach) = (b, 0.0f32);
        let mut maps: Vec<(f32, f32)> = Vec::new();
        let through = |maps: &[(f32, f32)], d: f32| maps.iter().fold(d, |u, &(keep, slope)| if u < keep { keep - slope * (keep - u) } else { u });
        for k in knots {
            let d = k * b;
            let u = through(&maps, d);
            let slope = ((keep - at(d)) / (keep - u)).max(1.0);
            let from = (slope * (keep + reach) - keep).round().max(reach);
            let slope = (keep + from) / (keep + reach);
            steps.push(Step { from, to: reach, keep });
            maps.push((keep, slope));
            reach = from;
            keep = through(&maps, d);
        }
        steps.push(Step { from: out.max(reach), to: reach, keep });
        steps.reverse();
        steps
    }
}

impl Step {
    fn grid(&self, c: &Compositor, q: &CompositionObject, from: &CompositionVisualSurface) -> Result<CompositionBrush> {
        let grid = c.CreateNineGridBrush()?;
        grid.SetSource(&filled(c, from)?)?;
        let (source, target) = (self.keep + self.from, self.keep + self.to);
        for (sides, axis) in [(["Left", "Right"], "X"), (["Top", "Bottom"], "Y")] {
            // (Windows measures the insets on the picture as filled out to the size it's drawn at.)
            let inset = format!("({source} * (Max(q.Size.{axis}, 1) + {}) / (Max(q.Size.{axis}, 1) + {}))", 2.0 * self.to, 2.0 * self.from);
            for side in sides {
                animate(c, &grid.cast()?, &format!("{side}Inset"), &inset, &[("q", q)])?;
                animate(c, &grid.cast()?, &format!("{side}InsetScale"), &format!("{target} / {inset}"), &[("q", q)])?;
            }
        }
        grid.cast()
    }
}

fn animate(c: &Compositor, target: &CompositionObject, prop: &str, expr: &str, with: &[(&str, &CompositionObject)]) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    for (name, object) in with {
        ex.SetReferenceParameter(&HSTRING::from(*name), *object)?;
    }
    target.StartAnimation(&HSTRING::from(prop), &ex)
}

fn filled(c: &Compositor, picture: &CompositionVisualSurface) -> Result<CompositionSurfaceBrush> {
    let brush = c.CreateSurfaceBrushWithSurface(picture)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    Ok(brush)
}

/// What fills the piece of glass `piece`: what `copy` (a copy of the screen) has behind it, bent
/// at its edges and cut to `mask`. `radius`: its corners, `size`: as large as it is now or, if
/// it's still to be sized, may be (px at the display's scale `s`), `bend`: the settings' slider.
pub fn body(c: &Compositor, piece: &ContainerVisual, copy: &Visual, place: &Place, (radius, size, s): (f32, (f32, f32), f32), bend: f32, mask: &CompositionBrush) -> Result<CompositionBrush> {
    let bevel = Bevel::new(radius, size.0.max(4.0 * radius), size.1.max(4.0 * radius), s, bend);
    let out = bevel.turn(0.0).ceil();
    let q: CompositionObject = piece.cast()?;
    // What's behind it, and `out` further all round.
    let behind = c.CreateVisualSurface()?;
    behind.SetSourceVisual(copy)?;
    let mut with: Vec<(&str, &CompositionObject)> = place.with.iter().map(|(n, o)| (*n, o)).collect();
    with.push(("q", &q));
    let ([x, y], [kx, ky]) = (&place.at, place.scale);
    let object: CompositionObject = behind.cast()?;
    animate(c, &object, "SourceOffset", &format!("Vector2({x} - {out} * {kx}, {y} - {out} * {ky})"), &with)?;
    animate(c, &object, "SourceSize", &format!("Vector2(Max((q.Size.X + {0}) * {kx}, 1), Max((q.Size.Y + {0}) * {ky}, 1))", 2.0 * out), &[("q", &q)])?;
    let picture = if out < 1.0 {
        behind
    } else {
        match way() {
            2..=4 => {
                let steps = bevel.steps(out, way());
                let (last, first) = steps.split_last().unwrap();
                let mut from = behind;
                for step in first {
                    let drawn = c.CreateSpriteVisual()?;
                    drawn.SetBrush(&step.grid(c, &q, &from)?)?;
                    let picture = c.CreateVisualSurface()?;
                    picture.SetSourceVisual(&drawn)?;
                    let size = format!("Vector2(Max(q.Size.X, 1) + {0}, Max(q.Size.Y, 1) + {0})", 2.0 * step.to);
                    animate(c, &drawn.cast()?, "Size", &size, &[("q", &q)])?;
                    animate(c, &picture.cast()?, "SourceSize", &size, &[("q", &q)])?;
                    from = picture;
                }
                let shaped = c.CreateMaskBrush()?;
                shaped.SetSource(&last.grid(c, &q, &from)?)?;
                shaped.SetMask(mask)?;
                return shaped.cast();
            }
            _ => {}
        }
        let down = squeezed(c, &q, &behind, &bevel, out, true)?;
        squeezed(c, &q, &down, &bevel, out, false)?
    };
    let shaped = c.CreateMaskBrush()?;
    shaped.SetSource(&filled(c, &picture)?)?;
    shaped.SetMask(mask)?;
    shaped.cast()
}

/// `from`, a picture that reaches `out` px past both ends of the piece `q`, squeezed at both to
/// end with it: `down` the piece (it still reaches past its sides then), or across.
///
/// (Windows works out every expression afresh for every picture it draws, so there's one for the
/// size, twice, and the strips hang from the two ends by themselves.)
fn squeezed(c: &Compositor, q: &CompositionObject, from: &CompositionVisualSurface, bevel: &Bevel, out: f32, down: bool) -> Result<CompositionVisualSurface> {
    let refs = [("q", q)];
    let size = if down { format!("Vector2(Max(q.Size.X + {}, 1), Max(q.Size.Y, 1))", 2.0 * out) } else { "Vector2(Max(q.Size.X, 1), Max(q.Size.Y, 1))".into() };
    let holder = c.CreateContainerVisual()?;
    // (Neighbours meet at a sharp line, not at two soft ones with something between.)
    holder.SetBorderMode(CompositionBorderMode::Hard)?;
    animate(c, &holder.cast()?, "Size", &size, &refs)?;
    let kids = holder.Children()?;
    let along = |v: f32, other: f32| if down { Vector2 { X: other, Y: v } } else { Vector2 { X: v, Y: other } };
    let on = |v: Vector2| Vector3 { X: v.X, Y: v.Y, Z: 0.0 };
    // The picture squeezed by `k`, `shift` px from the near end (or from the far one).
    let part = |k: f32, shift: f32, far: bool| -> Result<SpriteVisual> {
        let brush = c.CreateSurfaceBrushWithSurface(from)?;
        brush.SetStretch(CompositionStretch::None)?;
        let end = if far { 1.0 } else { 0.0 };
        brush.SetHorizontalAlignmentRatio(if down { 0.0 } else { end })?;
        brush.SetVerticalAlignmentRatio(if down { end } else { 0.0 })?;
        // (Scaled about the sprite's own top left corner: what's aligned to its far end comes
        // back to it.)
        brush.SetScale(along(k, 1.0))?;
        brush.SetOffset(along(shift, 0.0))?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        kids.InsertAtTop(&sprite)?;
        Ok(sprite)
    };
    // All of it as it is, then the strips over its two ends.
    part(1.0, -out, false)?.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
    for (to, of) in bevel.strips() {
        let wide = to[1] - to[0];
        let k = wide / (of[1] - of[0]);
        for far in [false, true] {
            // How far the picture's own end lies outside the strip's.
            let past = k * (of[0] + out);
            // (Aligned to the strip's far end and then scaled about its near one, the picture ends
            // at `k * wide`.)
            let strip = part(k, if far { past + wide - k * wide } else { -past }, far)?;
            strip.SetRelativeSizeAdjustment(along(0.0, 1.0))?;
            strip.SetSize(along(wide, 0.0))?;
            if far {
                strip.SetRelativeOffsetAdjustment(on(along(1.0, 0.0)))?;
            }
            strip.SetOffset(on(along(if far { -to[1] } else { to[0] }, 0.0)))?;
        }
    }
    let picture = c.CreateVisualSurface()?;
    picture.SetSourceVisual(&holder)?;
    animate(c, &picture.cast()?, "SourceSize", &size, &refs)?;
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_bend_on_the_slider_is_always_more_bend() {
        let mut was = 0.0;
        for step in 1..=48 {
            let now = thickness(step as f32);
            assert!(now > was && now >= (step as f32 / 24.0).min(1.6), "{step}");
            was = now;
        }
    }

    #[test]
    fn the_strips_follow_the_slab_closely_and_leave_no_gap() {
        for (radius, w, h, s, bend) in [(26.0, 300.0, 78.0, 1.0, 40.0), (21.0, 80.0, 80.0, 1.0, 24.0), (40.0, 900.0, 600.0, 2.0, 48.0), (8.0, 200.0, 36.0, 1.25, 3.0)] {
            let b = Bevel::new(radius, w, h, s, bend);
            let strips = b.strips();
            assert_eq!((strips[0].0[0], strips.last().unwrap().0[1]), (0.0, b.band));
            assert!(strips.windows(2).all(|w| w[0].0[1] == w[1].0[0] && w[0].1[1] == w[1].1[0]));
            // What's further in shows further in: nothing is mirrored.
            assert!(strips.iter().all(|(to, of)| to[1] > to[0] && of[1] > of[0]), "{strips:?}");
            // Past the outermost pixels, no spot is more than two pixels off the true bend.
            for (to, of) in &strips {
                let mut at = to[0].max(1.0 + s);
                while at < to[1] {
                    let shown = of[0] + (at - to[0]) / (to[1] - to[0]) * (of[1] - of[0]);
                    assert!((shown - (at - b.turn(at))).abs() < 2.0 * s, "{at}: {shown}");
                    at += 0.5;
                }
            }
            assert!(b.turn(0.0) <= room(s) as f32);
        }
    }

    #[test]
    fn no_bend_asked_for_none_given() {
        assert_eq!(Bevel::new(20.0, 300.0, 70.0, 1.0, 0.0).turn(0.0), 0.0);
        // A few steps already show, on a small menu's piece too.
        assert!(Bevel::new(8.0, 200.0, 36.0, 1.0, 3.0).turn(0.0) > 5.0);
    }
}
