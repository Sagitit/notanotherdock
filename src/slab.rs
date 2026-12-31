//! The bend of liquid glass: a piece of it shows what's behind it as a thick slab with a rounded
//! edge does. The middle is what's straight behind; towards the edge the light turns outwards, so
//! the rim shows, squeezed together, what lies just outside the glass.
//!
//! Windows' compositor does the bending itself, from the dock's live copy of the screen
//! (`liquid`), with two nine-grids: one squeezes the picture over the whole bevel, the other lies
//! over its outermost part and squeezes that harder. Where the piece is on the screen is part of
//! the sum, so what shows in the glass is what's behind it in every picture Windows draws,
//! however the piece slides or grows, with nothing drawn anew and nothing to swap when it comes
//! to rest.
//!
//! Windows draws a picture made of other pictures again for each brush that shows it. Bending
//! first down and then across with a brush per strip came to some 170 drawings of each piece in
//! every frame, and brought the whole screen down to 10 pictures a second. So each picture here
//! has one brush, and none is made of another. (A nine-grid of a picture that has one itself also
//! gets its insets wrong.)

use windows::Foundation::Numerics::Vector2;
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

/// How much of the bevel is its outermost part, where the light turns so fast that it has a
/// nine-grid of its own.
const RIM: f32 = 0.2;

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

    /// The two stretches of the bend: over the whole bevel, and over its outermost part.
    fn stretches(&self) -> [Stretch; 2] {
        let shows = |depth: f32| depth - self.turn(depth);
        let rim = rim(self.band);
        if self.band <= rim + 1.0 {
            let whole = Stretch { to: self.band, of: self.band, out: self.turn(0.0) };
            return [whole, whole];
        }
        // Each is as steep as the bend is on the whole between its ends, and goes on like that to
        // the piece's edge. (The outermost pixel, where the light all but lies flat, doesn't count.)
        let inner = (self.band - shows(rim)) / (self.band - rim);
        let outer = (shows(rim) - shows(1.0)) / (rim - 1.0);
        [Stretch { to: self.band, of: self.band, out: inner * self.band - self.band }, Stretch { to: rim, of: shows(rim), out: outer * rim - shows(rim) }]
    }
}

/// The picture from `out` px outside the piece to `of` px inside it, squeezed in between the
/// piece's edge and `to` px inside it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stretch {
    to: f32,
    of: f32,
    out: f32,
}

fn animate(c: &Compositor, target: &CompositionObject, prop: &str, expr: &str, with: &[(&str, &CompositionObject)]) -> Result<()> {
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
    for (name, object) in with {
        ex.SetReferenceParameter(&HSTRING::from(*name), *object)?;
    }
    target.StartAnimation(&HSTRING::from(prop), &ex)
}

/// Fills `body`, which covers the piece of glass `piece`, with what `copy` (a copy of the screen)
/// has behind it, bent at its edges. `radius`: its corners, `size`: as large as it is now or, if
/// it's still to be sized, may be (px at the display's scale `s`), `bend`: the settings' slider.
/// `mask`: the piece's shape, cut to that part of it where it isn't the same all over.
#[allow(clippy::too_many_arguments)]
pub fn fill(c: &Compositor, body: &SpriteVisual, piece: &ContainerVisual, copy: &Visual, place: &Place, (radius, size, s): (f32, (f32, f32), f32), bend: f32, mask: &dyn Fn(Part) -> Result<CompositionBrush>) -> Result<()> {
    let bevel = Bevel::new(radius, size.0.max(4.0 * radius), size.1.max(4.0 * radius), s, bend);
    let [whole, rim] = bevel.stretches();
    let kids = body.Children()?;
    kids.RemoveAll()?;
    if bevel.turn(0.0) < 1.0 || rim == whole {
        body.SetBrush(&squeezed(c, piece, copy, place, whole, false, &mask(Part::All)?)?)?;
    } else {
        body.SetBrush(&squeezed(c, piece, copy, place, whole, false, &mask(Part::Inside)?)?)?;
        let over = c.CreateSpriteVisual()?;
        over.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        over.SetBrush(&squeezed(c, piece, copy, place, rim, true, &mask(Part::Rim)?)?)?;
        kids.InsertAtTop(&over)?;
    }
    Ok(())
}

/// The parts a piece is drawn in: its outermost part lies over the rest.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    All,
    Inside,
    Rim,
}

/// How far in from the edge (px) the outermost part of a bevel `band` px wide reaches.
pub fn rim(band: f32) -> f32 {
    (RIM * band.round()).round().max(2.0)
}

/// What's behind `piece`, squeezed at its edges as `by` says and cut to `mask`; `hollow`: only
/// that, without the middle.
fn squeezed(c: &Compositor, piece: &ContainerVisual, copy: &Visual, place: &Place, by: Stretch, hollow: bool, mask: &CompositionBrush) -> Result<CompositionBrush> {
    let q: CompositionObject = piece.cast()?;
    let mut with: Vec<(&str, &CompositionObject)> = place.with.iter().map(|(n, o)| (*n, o)).collect();
    with.push(("q", &q));
    let ([x, y], [kx, ky], out) = (&place.at, place.scale, by.out);
    let behind = c.CreateVisualSurface()?;
    behind.SetSourceVisual(copy)?;
    let object: CompositionObject = behind.cast()?;
    animate(c, &object, "SourceOffset", &format!("Vector2({x} - {out} * {kx}, {y} - {out} * {ky})"), &with)?;
    animate(c, &object, "SourceSize", &format!("Vector2(Max((q.Size.X + {0}) * {kx}, 1), Max((q.Size.Y + {0}) * {ky}, 1))", 2.0 * out), &[("q", &q)])?;
    let picture = c.CreateSurfaceBrushWithSurface(&behind)?;
    picture.SetStretch(CompositionStretch::Fill)?;
    let shaped = c.CreateMaskBrush()?;
    shaped.SetMask(mask)?;
    if out < 0.5 {
        shaped.SetSource(&picture)?;
        return shaped.cast();
    }
    let grid = c.CreateNineGridBrush()?;
    grid.SetSource(&picture)?;
    grid.SetIsCenterHollow(hollow)?;
    // Windows measures the insets on the picture as filled out to the size it's drawn at, not on
    // the picture itself, so they depend on the size of the piece.
    for (sides, axis) in [(["Left", "Right"], "X"), (["Top", "Bottom"], "Y")] {
        let inset = format!("({} * Max(q.Size.{axis}, 1) / (Max(q.Size.{axis}, 1) + {}))", by.of + out, 2.0 * out);
        for side in sides {
            for (prop, sum) in [("Inset", inset.clone()), ("InsetScale", format!("{} / {inset}", by.to))] {
                animate(c, &grid.cast()?, &format!("{side}{prop}"), &sum, &[("q", &q)])?;
            }
        }
    }
    shaped.SetSource(&grid)?;
    shaped.cast()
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
    fn the_two_stretches_follow_the_slab_and_meet() {
        for (radius, w, h, s, bend) in [(26.0, 300.0, 78.0, 1.0, 40.0), (21.0, 80.0, 80.0, 1.0, 24.0), (40.0, 900.0, 600.0, 2.0, 48.0), (8.0, 200.0, 36.0, 1.25, 3.0)] {
            let b = Bevel::new(radius, w, h, s, bend);
            let shown = |by: Stretch, at: f32| -by.out + at * (by.of + by.out) / by.to;
            let [whole, rim] = b.stretches();
            assert!((shown(whole, b.band) - b.band).abs() < 0.01 && (shown(whole, rim.to) - shown(rim, rim.to)).abs() < 0.01);
            // What's further in shows further in: nothing is mirrored.
            assert!(rim.of > -rim.out && whole.out >= 0.0 && rim.out >= whole.out, "{rim:?}");
            assert!(rim.out <= room(s) as f32);
            // Past the outermost pixels, no spot is far off the true bend.
            let mut at = 1.0 + s;
            while at < b.band {
                let by = if at < rim.to { rim } else { whole };
                assert!((shown(by, at) - (at - b.turn(at))).abs() < 0.22 * b.band, "{at}: {}", shown(by, at));
                at += 0.5;
            }
        }
    }

    #[test]
    fn no_bend_asked_for_none_given() {
        assert_eq!(Bevel::new(20.0, 300.0, 70.0, 1.0, 0.0).turn(0.0), 0.0);
        // A few steps already show, on a small menu's piece too.
        assert!(Bevel::new(8.0, 200.0, 36.0, 1.0, 3.0).turn(0.0) > 5.0);
    }
}
