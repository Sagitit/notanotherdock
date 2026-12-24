//! The drop of clear glass that a held switch, slider or tab turns into, worked out pixel by pixel:
//! what's under it is drawn together, pushed out towards the rim and folded back in at the very
//! edge, with light on the rim and a soft shadow. (Small enough to do on the processor: a few
//! thousand points a frame, and only while something is held.)

/// The shape and the state of the drop. Sizes in pixels; `s`: pixels to a DIP.
#[derive(Clone, Copy)]
pub struct Lens {
    /// Half its width and height.
    pub half: (f32, f32),
    pub s: f32,
    pub dark: bool,
    /// How big it is against the real thing's measures (1 for a switch 28 DIPs tall).
    pub k: f32,
    /// How far it has turned to glass, 0..1: at 0 it's all `body`.
    pub glass: f32,
    /// What it's made of when it isn't glass (red, green, blue, how solid).
    pub body: [f32; 4],
    /// A little light in the glass itself (over a page with next to nothing on it).
    pub milk: f32,
}

/// Its picture: premultiplied BGRA, with room around it for the shadow.
pub struct Drop {
    pub pixels: Vec<u8>,
    pub w: usize,
    pub h: usize,
    /// Where the picture's corner goes, in whole pixels (so it's never blurred by lying between two).
    pub left: f32,
    pub top: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far inside a capsule of `half` size a point is (outside: negative), and which way is out.
fn inside(half: (f32, f32), x: f32, y: f32) -> (f32, (f32, f32)) {
    let round = half.0.min(half.1);
    let (qx, qy) = (x.abs() - (half.0 - round), y.abs() - (half.1 - round));
    let far = qx.max(0.0).hypot(qy.max(0.0));
    let d = round - far - qx.max(qy).min(0.0);
    let way = if far > 1e-4 { (qx.max(0.0) / far * x.signum(), qy.max(0.0) / far * y.signum()) } else { (0.0, y.signum()) };
    (d, way)
}

impl Lens {
    /// How far out (in the real thing's DIPs) the glass looks, `d` in from its rim: more and more
    /// towards the rim.
    fn pull(d: f32) -> f32 {
        const DEEP: f32 = 14.0;
        const MOST: f32 = 24.0;
        let t = (1.0 - d / DEEP).clamp(0.0, 1.0);
        MOST * (1.0 - (1.0 - t * t).max(0.0).sqrt())
    }

    /// Draws it with its middle at `at`, over `under`: the colour of the page at a point.
    /// It's asked with two points, one for what lies on the page and one for words, which the glass
    /// doesn't make smaller. (Red, green, blue, how solid; premultiplied, for a page that's glass
    /// itself.)
    pub fn draw(&self, at: (f32, f32), under: &dyn Fn((f32, f32), (f32, f32)) -> [f32; 4]) -> Drop {
        let unit = self.s * self.k;
        let room = (12.0 * unit).ceil();
        let (left, top) = ((at.0 - self.half.0 - room).floor(), (at.1 - self.half.1 - room).floor());
        let (w, h) = (((at.0 + self.half.0 + room).ceil() - left) as usize, ((at.1 + self.half.1 + room).ceil() - top) as usize);
        let (middle, page) = ((at.0 - left, at.1 - top), at);
        let mut pixels = vec![0u8; w * h * 4];
        let glass = self.glass.clamp(0.0, 1.0);
        let solid = self.body[3] * (1.0 - glass * 1.4).clamp(0.0, 1.0);
        for j in 0..h {
            for i in 0..w {
                let (x, y) = (i as f32 + 0.5 - middle.0, j as f32 + 0.5 - middle.1);
                let (d, way) = inside(self.half, x, y);
                let cover = (d + 0.5).clamp(0.0, 1.0);
                // Outside: the shadow, a little below it, and a dark hairline along the edge.
                let fall = -inside(self.half, x, y - 2.5 * unit).0 / unit;
                let shadow = if self.dark { 0.17 } else { 0.085 } * (1.0 - (fall / 9.0).clamp(0.0, 1.0)).powi(2) * smooth(-4.0, 1.0, fall);
                let side = way.0 * way.0;
                let line = (1.0 - (d + 0.5).abs() / (0.9 * self.s.max(1.0))).max(0.0) * if self.dark { 0.38 + 0.25 * side } else { 0.10 + 0.13 * side } * glass;
                let dim = 1.0 - (1.0 - shadow) * (1.0 - line);
                let mut seen = [0.0f32; 4];
                if cover > 0.0 {
                    let deep = d / unit;
                    let see = |x: f32, y: f32| -> [f32; 4] {
                        let (d, way) = inside(self.half, x, y);
                        let deep = d / unit;
                        // Out: between the rim's own way and that of an ellipse, so the ends draw in
                        // evenly.
                        let (ex, ey) = (x / (self.half.0 * self.half.0), y / (self.half.1 * self.half.1));
                        let e = ex.hypot(ey).max(1e-6);
                        let (nx, ny) = ((way.0 + ex / e) / 2.0, (way.1 + ey / e) / 2.0);
                        let n = nx.hypot(ny).max(1e-6);
                        let (nx, ny) = (nx / n, ny / n);
                        // Up and down it only pulls along the straight sides: round the ends what runs
                        // on under the rim opens towards it instead.
                        let along = smooth(0.70, 0.96, way.1.abs());
                        let flare = 0.62 * (1.0 - along) * (1.0 - smooth(0.0, 4.0, deep)) * glass;
                        // At the very edge it folds back in: a fine line of what's in the middle.
                        let fold = along * (1.0 - smooth(0.4, 1.4, deep));
                        let pull = Self::pull(deep) * glass * (1.0 - fold);
                        let fold = fold * glass;
                        // The colours part a little near the rim.
                        let split = 0.9 * (1.0 - deep / 7.0).clamp(0.0, 1.0) * glass;
                        let look = |by: f32| {
                            let by = by * unit;
                            // (Sideways it looks less far: past the end of a switch there's only page.)
                            let at = (x + nx * by * (0.25 + 0.75 * along), (y * (1.0 - flare) + ny * by * along) * (1.0 - 0.5 * fold));
                            let zoom = 0.10 * glass;
                            under((page.0 + at.0 + x * zoom, page.1 + at.1 + y * zoom), (page.0 + at.0, page.1 + at.1))
                        };
                        let mut seen = look(pull);
                        if split > 0.02 {
                            (seen[0], seen[2]) = (look(pull + split)[0], look(pull - split)[2]);
                            seen[3] = seen[3].max(seen[0]).max(seen[2]);
                        }
                        seen
                    };
                    // Near the rim it's drawn together so much that one look a pixel gives steps.
                    seen = if deep < 14.0 && glass > 0.0 {
                        let (a, b) = (see(x - 0.25, y - 0.25), see(x + 0.25, y + 0.25));
                        std::array::from_fn(|c| (a[c] + b[c]) / 2.0)
                    } else { see(x, y) };
                    let v = y / self.half.1;
                    // Lit from below, a little shade under its top; a trace of milk in the dark.
                    let above = (0.75 - 0.75 * way.1).min(1.0) * (1.0 - smooth(0.0, 0.8, v));
                    let shade = if self.dark { 0.17 } else { 0.09 } * above * (0.45 + 0.55 * smooth(1.0, 8.0, deep)) * (1.0 - smooth(9.0, 18.0, deep));
                    let rim = (1.0 - (d - 0.6 * self.s) / self.s).clamp(0.0, 1.0) * way.1 * way.1;
                    let light = if self.dark { self.milk + 0.10 * rim } else { 0.0 };
                    for (c, v) in seen.iter_mut().enumerate() {
                        let whole = if c == 3 { 1.0 } else { self.body[c] };
                        let clear = *v * (1.0 - shade * glass) + if c == 3 { shade * glass } else { 0.0 };
                        let clear = clear + (1.0 - clear) * light * glass;
                        *v = clear + (whole - clear) * solid;
                    }
                }
                let at = (j * w + i) * 4;
                // The hairline lies over the drop's own edge too.
                let edge = 1.0 - line * cover;
                for c in 0..3 {
                    pixels[at + 2 - c] = (seen[c] * edge * cover * 255.0 + 0.5) as u8;
                }
                let solid = 1.0 - (1.0 - seen[3]) * edge;
                pixels[at + 3] = ((solid * cover + dim * (1.0 - cover)) * 255.0 + 0.5) as u8;
            }
        }
        Drop { pixels, w, h, left, top }
    }
}

/// How much of the capsule or box `r` (left, top, right, bottom; corners `round`) covers the pixel
/// at a point.
pub fn covers(r: (f32, f32, f32, f32), round: f32, at: (f32, f32)) -> f32 {
    let half = ((r.2 - r.0) / 2.0, (r.3 - r.1) / 2.0);
    let round = round.min(half.0).min(half.1);
    let (x, y) = (at.0 - (r.0 + r.2) / 2.0, at.1 - (r.1 + r.3) / 2.0);
    let (qx, qy) = (x.abs() - (half.0 - round), y.abs() - (half.1 - round));
    let d = round - qx.max(0.0).hypot(qy.max(0.0)) - qx.max(qy).min(0.0);
    (d + 0.5).clamp(0.0, 1.0)
}

/// A colour with nothing behind it.
pub fn whole(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 1.0]
}

/// `top` laid over `base`, `a` solid.
pub fn over(base: [f32; 3], top: [f32; 3], a: f32) -> [f32; 3] {
    std::array::from_fn(|c| base[c] + (top[c] - base[c]) * a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lens(glass: f32) -> Lens {
        Lens { half: (29.0, 19.0), s: 1.0, dark: true, k: 1.0, glass, body: [1.0; 4], milk: 0.08 }
    }

    /// A green bar 28 tall on black, as a switch has.
    fn bar(at: (f32, f32), _: (f32, f32)) -> [f32; 4] {
        whole(over([0.0; 3], [0.0, 1.0, 0.0], covers((-60.0, -14.0, 60.0, 14.0), 14.0, at)))
    }

    #[test]
    fn glass_draws_the_bar_together_and_shows_the_page_around_it() {
        let d = lens(1.0).draw((0.0, 0.0), &bar);
        let green = |y: f32| d.pixels[((y - d.top) as usize * d.w + -d.left as usize) * 4 + 1];
        assert!(green(0.0) > 200 && green(8.0) > 200);
        // Without the glass this would still be the bar.
        assert!(green(12.5) < 60, "{}", green(12.5));
    }

    #[test]
    fn let_go_it_is_a_plain_white_knob() {
        let d = lens(0.0).draw((0.0, 0.0), &bar);
        let at = (-d.top as usize * d.w + -d.left as usize) * 4;
        assert_eq!(d.pixels[at..at + 4], [255; 4]);
        // And nothing but shadow outside it.
        assert_eq!(d.pixels[..3], [0; 3]);
    }

    #[test]
    fn colours_stay_within_how_solid_they_are() {
        for glass in [0.0, 0.4, 1.0] {
            assert!(lens(glass).draw((0.3, 0.7), &bar).pixels.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
        }
    }
}
