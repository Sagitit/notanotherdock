//! The light on the edge of liquid glass, drawn once as a small picture that stretches to any
//! piece (a nine-grid): how much light each spot gets follows the way the edge faces there, as on
//! a thick slab lit from above, with an answer from below; at the sides the line is thin and faint.
//!
//! - a crisp bright line at the edge where it's lit;
//! - a thin dark line at the sides, which keeps the shape clear there (all round on light glass);
//! - a soft glow further in (`sheen`).

use crate::gfx::Gfx;
use crate::slab::Part;
use windows::UI::Composition::{CompositionBrush, CompositionNineGridBrush, CompositionStretch, ContainerVisual, SpriteVisual, VisualCollection};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::core::*;

/// What an edge facing sideways still catches.
const SPLAY: f32 = 0.3;
/// How strong the answer from below is, against the light from above.
const BACK: f32 = 0.85;
/// The dark line at the sides.
const HAIR: f32 = 0.25;
/// The fine dark line all round light glass: white alone doesn't show there. The light lies inside it.
const OUTLINE: f32 = 0.2;

/// The light an edge catches whose way out of the glass goes down by `y` (of a unit vector;
/// negative: up), `SPLAY` to 1.
fn facing(y: f32) -> f32 {
    SPLAY + (if y < 0.0 { 1.0 } else { BACK } - SPLAY) * y * y
}

/// The picture for corners `radius` round at display scale `s`, lit as brightly as `rim` (0 to 1):
/// premultiplied BGRA, `side` pixels square, and the nine-grid's inset.
fn pixels(radius: f32, s: f32, rim: f32, light: bool) -> (Vec<u8>, u32, f32) {
    let r = radius.max(0.0);
    let k = r.ceil().max(1.0) + 1.0;
    let side = 2 * k as u32 + 1;
    let half = side as f32 / 2.0;
    let hair = (0.75 * s).max(1.0);
    // (Never so wide that it reaches the middle of a sharp-cornered piece.)
    let line = (1.25 * s).min(k - hair - 0.5).max(0.5);
    let cover = |d: f32| (0.5 - d).clamp(0.0, 1.0);
    let mut out = vec![0u8; (side * side * 4) as usize];
    for (i, px) in out.chunks_exact_mut(4).enumerate() {
        let x = (i as u32 % side) as f32 + 0.5 - half;
        let y = (i as u32 / side) as f32 + 0.5 - half;
        let (d, _, ny) = outside(x, y, half, r);
        let inside = cover(d);
        if inside <= 0.0 {
            continue;
        }
        let lit = facing(ny);
        let outer = (inside - cover(d + hair)).max(0.0) * rim.min(0.6) / 0.6;
        let (white, dark) = if light {
            (rim * lit * (cover(d + hair) - cover(d + hair + line)).max(0.0), OUTLINE * outer)
        } else {
            (rim * lit * (inside - cover(d + line)).max(0.0), HAIR * outer * (1.0 - lit))
        };
        let white = white.clamp(0.0, 1.0);
        let alpha = white + dark * (1.0 - white);
        let byte = |v: f32| (v * 255.0).round() as u8;
        px.copy_from_slice(&[byte(white), byte(white), byte(white), byte(alpha)]);
    }
    (out, side, k)
}

fn brush(gfx: &Gfx, r: f32, s: f32, rim: f32, light: bool) -> Result<CompositionNineGridBrush> {
    let (px, side, inset) = pixels(r, s, rim, light);
    if side > 4096 {
        return Err(E_INVALIDARG.into());
    }
    let surface = gfx.image_surface(&px, side, side)?;
    let c = &gfx.compositor;
    let source = c.CreateSurfaceBrushWithSurface(&surface)?;
    source.SetStretch(CompositionStretch::Fill)?;
    let nine = c.CreateNineGridBrush()?;
    nine.SetSource(&source)?;
    nine.SetInsets(inset)?;
    // The middle is empty: not drawn at all.
    nine.SetIsCenterHollow(true)?;
    Ok(nine)
}

/// Lights the edge of a piece of liquid glass with corners `r` round: one layer over `on`, which
/// follows its size. `each` gets the brush (to have its corners follow a growing panel).
pub fn lit_edge(gfx: &Gfx, on: &VisualCollection, r: f32, s: f32, (rim, light): (f32, bool), each: &dyn Fn(&CompositionNineGridBrush)) -> Result<Vec<SpriteVisual>> {
    if rim <= 0.0 {
        return Ok(Vec::new());
    }
    let nine = brush(gfx, r, s, rim.min(1.0), light)?;
    each(&nine);
    let layer = gfx.compositor.CreateSpriteVisual()?;
    layer.SetBrush(&nine)?;
    layer.SetRelativeSizeAdjustment(windows::Foundation::Numerics::Vector2 { X: 1.0, Y: 1.0 })?;
    on.InsertAtTop(&layer)?;
    Ok(vec![layer])
}

/// How strong the glow of `sheen` is, and how far in it reaches (px at 100%).
const SHEEN: f32 = 0.3;
const SHEEN_IN: f32 = 3.0;
/// The shadow under a loose piece of glass, hardly there: how strong, how far it reaches and falls.
const SHADOW: f32 = 0.05;
const SHADOW_ROOM: f32 = 10.0;
const SHADOW_DROP: f32 = 2.0;

/// How far outside a square `2 * half` wide with corners `r` round a spot is, counted from its
/// middle, and which way is out.
fn outside(x: f32, y: f32, half: f32, r: f32) -> (f32, f32, f32) {
    let (qx, qy) = (x.abs() - (half - r), y.abs() - (half - r));
    let (d, nx, ny) = if qx > 0.0 && qy > 0.0 {
        let l = (qx * qx + qy * qy).sqrt();
        (l - r, qx / l, qy / l)
    } else if qx > qy {
        (qx - r, 1.0, 0.0)
    } else {
        (qy - r, 0.0, 1.0)
    };
    (d, nx * x.signum(), ny * y.signum())
}

/// The picture of `sheen`, white: premultiplied BGRA, its side and the nine-grid's inset.
fn sheen_pixels(r: f32, s: f32) -> (Vec<u8>, u32, f32) {
    // (Wide enough for the glow, but hardly wider than the corners a small piece has.)
    let k = r.max((SHEEN_IN * 2.5 * s).min(2.0 * r)).ceil().max(1.0) + 1.0;
    let side = 2 * k as u32 + 1;
    let half = side as f32 / 2.0;
    let mut out = vec![0u8; (side * side * 4) as usize];
    for (i, px) in out.chunks_exact_mut(4).enumerate() {
        let (d, _, ny) = outside((i as u32 % side) as f32 + 0.5 - half, (i as u32 / side) as f32 + 0.5 - half, half, r);
        let lit = if ny < 0.0 { ny * ny } else { 0.15 * ny * ny };
        let depth = (-d).max(0.0);
        // (Gone by the middle, which is stretched.)
        let glow = (-depth / (SHEEN_IN * s)).exp() * (1.0 - depth / k).max(0.0);
        let v = ((0.5 - d).clamp(0.0, 1.0) * SHEEN * glow * (0.25 + 0.75 * lit) * 255.0).round() as u8;
        px.fill(v);
    }
    (out, side, k)
}

/// The picture of `shadow`, black and nothing under the glass: its side and the inset.
fn shadow_pixels(r: f32, s: f32) -> (Vec<u8>, u32, f32) {
    let room = (SHADOW_ROOM * s).round();
    let k = r.ceil().max(1.0) + 1.0;
    let side = 2 * (k + room) as u32 + 1;
    let (mid, half) = (side as f32 / 2.0, k + 0.5);
    let drop = SHADOW_DROP * s;
    let reach = (room - drop).max(1.0);
    let mut out = vec![0u8; (side * side * 4) as usize];
    for (i, px) in out.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % side) as f32 + 0.5 - mid, (i as u32 / side) as f32 + 0.5 - mid);
        let bare = 1.0 - (0.5 - outside(x, y, half, r).0).clamp(0.0, 1.0);
        let t = (1.0 - outside(x, y - drop, half, r).0.max(0.0) / reach).clamp(0.0, 1.0);
        px[3] = (bare * t * t * (3.0 - 2.0 * t) * 255.0).round() as u8;
    }
    (out, side, k + room)
}

/// How much of the glass shows at the edge of a piece that is only a rim (see `fading`).
pub const FADING: f32 = 0.6;

/// The cut of glass that shows only at its edge, fading inwards over the bend: what the piece
/// lies on shows through its middle. Only `part` of it, for glass drawn in parts. Its picture's
/// side and the inset.
fn fading_pixels(r: f32, s: f32, part: Part) -> (Vec<u8>, u32, f32) {
    let band = crate::slab::band(r, r, s);
    cut_pixels(r, r.max(band), part, &|depth| {
        let rim = (1.0 - depth / band).max(0.0);
        FADING * rim * rim
    })
}

/// The shape of a piece with corners `r` round, or a ring along its edge, as strong as `by` says
/// for how far in a spot is; nothing changes any more `room` px in.
fn cut_pixels(r: f32, room: f32, part: Part, by: &dyn Fn(f32) -> f32) -> (Vec<u8>, u32, f32) {
    let k = room.ceil().max(1.0) + 1.0;
    let side = 2 * k as u32 + 1;
    let half = side as f32 / 2.0;
    let mut out = vec![0u8; (side * side * 4) as usize];
    for (i, px) in out.chunks_exact_mut(4).enumerate() {
        let d = outside((i as u32 % side) as f32 + 0.5 - half, (i as u32 / side) as f32 + 0.5 - half, half, r).0;
        let depth = (-d).max(0.0);
        let there = match part {
            Part::All => 1.0,
            Part::Ring(ring) => {
                let t = ((depth - ring.full) / (ring.gone - ring.full).max(0.1)).clamp(0.0, 1.0);
                1.0 - t * t * (3.0 - 2.0 * t)
            }
        };
        px.fill(((0.5 - d).clamp(0.0, 1.0) * there * by(depth) * 255.0).round() as u8);
    }
    (out, side, k)
}

pub fn fading(gfx: &Gfx, r: f32, s: f32, part: Part) -> Result<CompositionNineGridBrush> {
    stretched(gfx, fading_pixels(r, s, part))
}

/// The cut of `part` of a whole piece of glass, whose shape is `mask`. `each` as for `lit_edge`.
pub fn cut(gfx: &Gfx, r: f32, mask: &CompositionBrush, part: Part, each: &dyn Fn(&CompositionNineGridBrush)) -> Result<CompositionBrush> {
    let Part::Ring(ring) = part else { return Ok(mask.clone()) };
    let nine = stretched(gfx, cut_pixels(r, r.max(ring.gone), part, &|_| 1.0))?;
    each(&nine);
    nine.cast()
}

fn stretched(gfx: &Gfx, (px, side, inset): (Vec<u8>, u32, f32)) -> Result<CompositionNineGridBrush> {
    if side > 4096 {
        return Err(E_INVALIDARG.into());
    }
    let c = &gfx.compositor;
    let source = c.CreateSurfaceBrushWithSurface(&gfx.image_surface(&px, side, side)?)?;
    source.SetStretch(CompositionStretch::Fill)?;
    let nine = c.CreateNineGridBrush()?;
    nine.SetSource(&source)?;
    nine.SetInsets(inset)?;
    nine.SetIsCenterHollow(true)?;
    Ok(nine)
}

/// The light a thick slab gathers along its edge, just over `body`, one of `on`: there whatever
/// the edge highlight is set to, at rest and on the move. `each` as for `lit_edge`.
pub fn sheen(gfx: &Gfx, on: &VisualCollection, body: &SpriteVisual, r: f32, s: f32, each: &dyn Fn(&CompositionNineGridBrush)) -> Result<SpriteVisual> {
    let nine = stretched(gfx, sheen_pixels(r, s))?;
    each(&nine);
    let layer = gfx.compositor.CreateSpriteVisual()?;
    layer.SetBrush(&nine)?;
    layer.SetRelativeSizeAdjustment(windows::Foundation::Numerics::Vector2 { X: 1.0, Y: 1.0 })?;
    on.InsertAbove(&layer, body)?;
    Ok(layer)
}

/// The soft shadow round `piece`, a loose piece of glass, under everything in it (`on`). A small
/// piece casts less of one.
pub fn shadow(gfx: &Gfx, on: &VisualCollection, piece: &ContainerVisual, r: f32, s: f32) -> Result<()> {
    let c = &gfx.compositor;
    let room = (SHADOW_ROOM * s).round();
    let layer = c.CreateSpriteVisual()?;
    layer.SetBrush(&stretched(gfx, shadow_pixels(r, s))?)?;
    layer.SetRelativeSizeAdjustment(windows::Foundation::Numerics::Vector2 { X: 1.0, Y: 1.0 })?;
    layer.SetSize(windows::Foundation::Numerics::Vector2 { X: 2.0 * room, Y: 2.0 * room })?;
    layer.SetOffset(windows::Foundation::Numerics::Vector3 { X: -room, Y: -room, Z: 0.0 })?;
    let strength = if crate::settings::popup_dark() { SHADOW } else { SHADOW * 0.7 };
    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("{strength} * Clamp(q.Size.Y / {}, 0, 1)", 56.0 * s)))?;
    ex.SetReferenceParameter(&HSTRING::from("q"), piece)?;
    layer.StartAnimation(&HSTRING::from("Opacity"), &ex)?;
    on.InsertAtBottom(&layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(px: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * side + x) * 4) as usize;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    #[test]
    fn the_edge_is_lit_from_above_with_an_answer_from_below_and_dark_at_the_sides() {
        assert!(facing(-1.0) > facing(1.0) && facing(1.0) > 2.0 * facing(0.0));
        let (px, side, k) = pixels(20.0, 1.0, 0.6, false);
        let mid = k as u32;
        let (top, bottom, left, right) = (at(&px, side, mid, 0), at(&px, side, mid, side - 1), at(&px, side, 0, mid), at(&px, side, side - 1, mid));
        // Bright lines above and below, and two sides alike, fainter and with a dark line in them.
        assert!(top[0] > bottom[0] && bottom[0] > 100, "{top:?} {bottom:?}");
        assert!(left == right && left[3] > left[0] + 20 && left[0] < bottom[0] / 2, "{left:?} {right:?}");
        // The light is a thin line.
        assert!(at(&px, side, mid, 3)[3] == 0);
        // Light glass: a dark line all round, the light just inside it.
        let (px, side, _) = pixels(20.0, 1.0, 0.6, true);
        for (x, y) in [(mid, 0), (mid, side - 1), (0, mid), (side - 1, mid)] {
            let p = at(&px, side, x, y);
            assert!(p[0] < 20 && p[3] > 35, "{p:?}");
        }
        assert!(at(&px, side, mid, 1)[0] > 100 && at(&px, side, mid, 4)[3] == 0);
    }

    #[test]
    fn the_stretched_middle_is_empty_and_colours_are_premultiplied() {
        for (r, s) in [(0.0, 1.0), (1.0, 1.0), (6.0, 1.5), (27.0, 2.0)] {
            for light in [false, true] {
                let (px, side, k) = pixels(r, s, 1.0, light);
                assert_eq!(px.len() as u32, side * side * 4);
                assert_eq!(at(&px, side, k as u32, k as u32)[3], 0, "radius {r} at {s}");
                assert!(px.chunks_exact(4).all(|p| p[0] <= p[3]));
            }
        }
    }
}
