//! The bend of liquid glass: a piece of it shows what's behind it as a thick slab with a rounded
//! edge does. The middle is what's straight behind; at the edge the light turns inwards, all round
//! the shape, so the rim shows what lies further in: a line behind the glass runs up to the edge
//! and turns back there.
//!
//! Windows' compositor does the bending itself, from the dock's live copy of the screen
//! (`liquid`): the piece shows the copy as it is, and over it lie two soft rings along the edge,
//! each with the same picture drawn in towards the middle, the outer one nearly all the way. Where
//! the piece is on the screen is part of the sum, so what shows in the glass is what's behind it
//! in every picture Windows draws, however the piece slides or grows, with nothing drawn anew and
//! nothing to swap when it comes to rest.
//!
//! Windows draws a picture made of other pictures again for each brush that shows it. Bending
//! first down and then across with a brush per strip came to some 170 drawings of each piece in
//! every frame, and brought the whole screen down to 10 pictures a second. So each picture here
//! has one brush, and none is made of another. (A nine-grid of a picture that has one itself also
//! gets its insets wrong.) The rings' own pictures are small: they show only the middle.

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

/// One ring along the edge of a piece: what it shows is drawn in towards the middle by `scale`
/// (1: as it is, 0: all of it), and it's all there `full` px inside the edge and gone at `gone`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ring {
    scale: f32,
    pub full: f32,
    pub gone: f32,
}

/// The rings of a piece at 100% with the bend slider at 24, from the inside out.
const RINGS: [Ring; 2] = [Ring { scale: 0.58, full: 8.0, gone: 19.0 }, Ring { scale: 0.04, full: 2.0, gone: 9.0 }];
/// How far in from the edge lies what the light is drawn in towards (px at 100%), where the piece
/// is large enough and its corners aren't rounder.
const HEART: f32 = 40.0;
/// Half as wide as this (px at 100%) and smaller, a piece has narrower rings.
const SMALL: f32 = 30.0;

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

/// The room (px) a copy of the screen has round a window. (The bend looks inwards, so nothing
/// from further out shows.)
pub fn room(s: f32) -> i32 {
    (8.0 * s).ceil() as i32 + 2
}

/// The rings of a piece `size` large with corners `radius` round, for the slider's `bend`.
fn rings(radius: f32, size: (f32, f32), s: f32, bend: f32) -> Vec<Ring> {
    let thick = thickness(bend);
    if thick <= 0.0 {
        return Vec::new();
    }
    // (It may still be to be sized.)
    let least = size.0.min(size.1);
    let half = if least + 1.0 < 2.0 * radius || least <= 1.0 { 2.0 * radius } else { least * 0.5 };
    let wide = s * (half / (SMALL * s)).clamp(0.4, 1.0) * thick.max(1.0).sqrt();
    let most = half.max(2.0);
    RINGS.map(|r| Ring { scale: 1.0 - (1.0 - r.scale) * thick.min(1.0), full: (r.full * wide).min(most * 0.5), gone: (r.gone * wide).min(most) }).to_vec()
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
/// `mask`: the piece's shape, or a ring along its edge.
#[allow(clippy::too_many_arguments)]
pub fn fill(c: &Compositor, body: &SpriteVisual, piece: &ContainerVisual, copy: &Visual, place: &Place, (radius, size, s): (f32, (f32, f32), f32), bend: f32, mask: &dyn Fn(Part) -> Result<CompositionBrush>) -> Result<()> {
    let kids = body.Children()?;
    kids.RemoveAll()?;
    body.SetBrush(&drawn_in(c, piece, copy, place, None, &mask(Part::All)?)?)?;
    for ring in rings(radius, size, s, bend) {
        let over = c.CreateSpriteVisual()?;
        over.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        over.SetBrush(&drawn_in(c, piece, copy, place, Some((ring.scale, radius.max(HEART * s))), &mask(Part::Ring(ring))?)?)?;
        kids.InsertAtTop(&over)?;
    }
    Ok(())
}

/// The parts a piece is drawn in: the rings lie over the whole.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    All,
    Ring(Ring),
}

/// What's behind `piece` cut to `mask`; `by`: along the edges (up to so many px in, or half the
/// piece) drawn in towards the middle by a scale.
fn drawn_in(c: &Compositor, piece: &ContainerVisual, copy: &Visual, place: &Place, by: Option<(f32, f32)>, mask: &CompositionBrush) -> Result<CompositionBrush> {
    let q: CompositionObject = piece.cast()?;
    let mut with: Vec<(&str, &CompositionObject)> = place.with.iter().map(|(n, o)| (*n, o)).collect();
    with.push(("q", &q));
    let ([x, y], [kx, ky]) = (&place.at, place.scale);
    // How far in the picture begins.
    let (k, deep) = by.unwrap_or((1.0, 0.0));
    let heart = format!("Clamp(Min(q.Size.X, q.Size.Y) * 0.5 - 0.5, 0.5, {deep})");
    let cut = if by.is_some() { format!("({} * {heart})", 1.0 - k) } else { "0".into() };
    let behind = c.CreateVisualSurface()?;
    behind.SetSourceVisual(copy)?;
    let object: CompositionObject = behind.cast()?;
    animate(c, &object, "SourceOffset", &format!("Vector2({x} + {cut} * {kx}, {y} + {cut} * {ky})"), &with)?;
    animate(c, &object, "SourceSize", &format!("Vector2(Max((q.Size.X - 2 * {cut}) * {kx}, 1), Max((q.Size.Y - 2 * {cut}) * {ky}, 1))"), &[("q", &q)])?;
    let picture = c.CreateSurfaceBrushWithSurface(&behind)?;
    picture.SetStretch(CompositionStretch::Fill)?;
    let shaped = c.CreateMaskBrush()?;
    shaped.SetMask(mask)?;
    if by.is_none() {
        shaped.SetSource(&picture)?;
        return shaped.cast();
    }
    let grid = c.CreateNineGridBrush()?;
    grid.SetSource(&picture)?;
    // Windows measures the insets on the picture as filled out to the size it's drawn at, not on
    // the picture itself, so they depend on the size of the piece.
    for (sides, axis) in [(["Left", "Right"], "X"), (["Top", "Bottom"], "Y")] {
        let size = format!("Max(q.Size.{axis}, 1)");
        let left = format!("Max({size} - 2 * {cut}, 0.1)");
        for side in sides {
            for (prop, sum) in [("Inset", format!("{k} * {heart} * {size} / {left}")), ("InsetScale", format!("{left} / ({k} * {size})"))] {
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
        // It draws in further up to 24, and reaches further in from there.
        let of = |bend| rings(26.0, (300.0, 78.0), 1.0, bend);
        assert!(of(12.0)[1].scale > of(24.0)[1].scale && of(24.0)[1].scale == of(40.0)[1].scale && of(40.0)[1].gone > of(24.0)[1].gone);
    }

    #[test]
    fn the_rings_fit_the_piece_and_the_outer_one_draws_in_more() {
        for (radius, size, s, bend) in [(26.0, (300.0, 78.0), 1.0, 40.0), (21.0, (80.0, 80.0), 1.0, 24.0), (40.0, (900.0, 600.0), 2.0, 48.0), (15.0, (120.0, 30.0), 1.25, 24.0), (8.0, (0.0, 0.0), 1.25, 3.0)] {
            let all = rings(radius, size, s, bend);
            assert_eq!(all.len(), RINGS.len());
            assert!(all.iter().all(|r| r.scale < 1.0 && r.scale > 0.0 && r.full < r.gone && r.gone <= if size.0 > 0.0 { size.0.min(size.1) * 0.5 } else { 2.0 * radius }), "{all:?}");
            assert!(all.windows(2).all(|w| w[1].scale < w[0].scale && w[1].gone <= w[0].gone), "{all:?}");
        }
    }

    #[test]
    fn no_bend_asked_for_none_given() {
        assert!(rings(20.0, (300.0, 70.0), 1.0, 0.0).is_empty());
        // A few steps already show, on a small menu's piece too.
        assert!(rings(8.0, (200.0, 36.0), 1.0, 3.0)[1].scale < 0.7);
    }
}
