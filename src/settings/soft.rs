//! How the settings window draws its pieces while the dock is liquid glass: round window
//! buttons, a segmented bar for the tabs, rows in rounded groups, and softer switches, sliders
//! and boxes. The other glass types keep the Windows 11 look (drawn in `settings.rs`).

use super::*;
use std::sync::{Arc, OnceLock};

/// How far a grouped row's words and controls stay from the group's edge.
pub(super) const INSET: f32 = 15.0;
/// The gap between a group of rows and the next.
pub(super) const GROUP_GAP: f32 = 16.0;
const GROUP_ROUND: f32 = 14.0;
/// The tabs' bar: its top and bottom.
pub(super) const TABS: (f32, f32) = (78.0, 108.0);
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

/// Each page's icon colour in the sidebar.
const PAGE_COLORS: [u32; 9] = [0x1E7BF0, 0x7D8088, 0xE8772E, 0x3C3D45, 0x6A5BE0, 0xC94389, 0x2A9486, 0x3A9149, 0x8A8C95];

fn hex(c: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    rgba(part(16), part(8), part(0), 1.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(super) fn accent(dark: bool) -> D2D1_COLOR_F {
    hex(if dark { 0x2F80F0 } else { 0x0A6BE8 })
}

/// The page's own surface, and how solid the sidebar is over the blur.
pub(super) fn surface(dark: bool) -> (D2D1_COLOR_F, f32) {
    if dark { (rgba(0.118, 0.118, 0.129, 0.97), 0.42) } else { (rgba(0.984, 0.984, 0.992, 0.97), 0.55) }
}

/// The round window buttons, in the order close, minimize, maximize (`index` is the caption
/// button's: minimize, maximize, close).
pub(super) fn caption_rect(index: usize, s: f32) -> D2D_RECT_F {
    let x = [40.0, 62.0, 18.0][index] * s;
    let y = 16.0 * s;
    rect(x, y, x + 22.0 * s, y + 22.0 * s)
}

/// The room the two arrows beside the title take.
pub(super) const ARROWS: f32 = 82.0;

/// The back arrow beside the title, or the `forward` one.
pub(super) fn arrow_rect(forward: bool, left: f32, s: f32) -> D2D_RECT_F {
    let x = left + if forward { 34.0 * s } else { 0.0 };
    rect(x, 32.0 * s, x + 34.0 * s, 64.0 * s)
}

/// Draws with one context, at one display scale.
pub(super) struct Pen<'a> {
    pub ctx: &'a ID2D1DeviceContext,
    pub s: f32,
    pub dark: bool,
    pub pal: &'a Pal,
}

impl Pen<'_> {
    fn brush(&self, c: D2D1_COLOR_F, a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: c.a * a, ..c }, None) }
    }

    fn fill(&self, r: D2D_RECT_F, round: f32, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        let round = round.min((r.bottom - r.top) / 2.0).min((r.right - r.left) / 2.0);
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c, a)?) };
        Ok(())
    }

    fn line(&self, r: D2D_RECT_F, round: f32, width: f32, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        let h = width / 2.0;
        let r = rect(r.left + h, r.top + h, r.right - h, r.bottom - h);
        let round = round.min((r.bottom - r.top) / 2.0);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &self.brush(c, a)?, width, None) };
        Ok(())
    }

    /// A line through `points`, for the little signs.
    fn sign(&self, points: &[(f32, f32)], width: f32, c: D2D1_COLOR_F, a: f32) -> Result<()> {
        let brush = self.brush(c, a)?;
        for p in points.windows(2) {
            let at = |p: (f32, f32)| D2D_POINT_2F { x: p.0, y: p.1 };
            unsafe { self.ctx.DrawLine(at(p[0]), at(p[1]), &brush, width, None) };
        }
        Ok(())
    }

    /// A soft shadow under the capsule `r`, from layers of (how much bigger, how far down, how dark).
    fn shadow(&self, r: D2D_RECT_F, layers: [(f32, f32, f32); 3], a: f32) -> Result<()> {
        for (grow, down, dim) in layers {
            let (g, d) = (grow * self.s, down * self.s);
            self.fill(rect(r.left - g, r.top - g + d, r.right + g, r.bottom + g + d), 99.0 * self.s, rgba(0.0, 0.0, 0.0, 1.0), dim * a)?;
        }
        Ok(())
    }

    /// A white knob with a soft shadow. Held (`glass` 1), it swells into a drop of glass that
    /// shows what's under it (see [`Pen::lens`]).
    #[allow(clippy::too_many_arguments)]
    fn knob(&self, x: f32, y: f32, w: f32, h: f32, glass: f32, zoom: (f32, f32), a: f32, below: &dyn Fn() -> Result<()>) -> Result<()> {
        let (w, h) = (w * (1.0 + 0.3 * glass), h * (1.0 + 0.4 * glass));
        let r = rect(x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0);
        if glass > 0.0 {
            self.lens(r, glass, zoom, a, below)?;
        }
        let white = a * (1.0 - glass);
        if white > 0.0 {
            self.shadow(r, [(2.0, 1.4, 0.05), (1.0, 0.9, 0.09), (0.4, 0.4, 0.12)], white)?;
            self.fill(r, h, WHITE, white)?;
        }
        Ok(())
    }

    /// Pushes a layer that keeps drawing inside `mask`, see-through as a whole by `opacity`.
    fn push_mask(&self, bounds: D2D_RECT_F, mask: ID2D1Geometry, opacity: f32) {
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        // (The parameters hold a reference to the mask: given back once it's pushed.)
        unsafe {
            self.ctx.PushLayer(&layer, None::<&ID2D1Layer>);
            std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        }
    }

    /// A brush of white or black that changes along the line from `from` to `to`: (where, how
    /// light 0..1, how solid).
    fn shade(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, f32, f32)], a: f32) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops.iter().map(|&(position, v, solid)| D2D1_GRADIENT_STOP { position, color: rgba(v, v, v, solid) }).collect();
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F { x: from.0, y: from.1 },
            endPoint: D2D_POINT_2F { x: to.0, y: to.1 },
        };
        let look = D2D1_BRUSH_PROPERTIES { opacity: a, transform: Matrix3x2::identity() };
        unsafe {
            // (The plain way: the newer one wants colour spaces too.)
            let plain: ID2D1RenderTarget = self.ctx.cast()?;
            let stops = plain.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.ctx.CreateLinearGradientBrush(&line, Some(&look), &stops)
        }
    }

    /// A drop of glass in the capsule `r`, `glass` (0..1) formed. `below` draws what lies under
    /// it, where it lies: it's shown again inside the drop, magnified by `zoom` (across, down)
    /// about the middle and bent harder along the rim, with light on the edge and a shadow.
    pub fn lens(&self, r: D2D_RECT_F, glass: f32, zoom: (f32, f32), a: f32, below: &dyn Fn() -> Result<()>) -> Result<()> {
        const RINGS: usize = 6;
        let s = self.s;
        let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let round = (r.bottom - r.top).min(r.right - r.left) / 2.0;
        let shown = a * (glass * 2.0).min(1.0);
        self.shadow(r, [(4.0, 3.5, 0.035), (2.2, 2.4, 0.05), (0.8, 1.4, 0.08)], shown)?;
        let capsule = |r: D2D_RECT_F, round: f32| D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round };
        let bounds = rect(r.left - 1.0, r.top - 1.0, r.right + 1.0, r.bottom + 1.0);
        // Towards the rim it bends more and more, in steps too small to see.
        let factory = unsafe { self.ctx.GetFactory()? };
        let outer: ID2D1Geometry = unsafe { factory.CreateRoundedRectangleGeometry(&capsule(r, round))?.cast()? };
        let ring = |rim: f32| -> Result<ID2D1Geometry> {
            unsafe {
                let inner = factory.CreateRoundedRectangleGeometry(&capsule(rect(r.left + rim, r.top + rim, r.right - rim, r.bottom - rim), (round - rim).max(0.0)))?;
                factory.CreateGeometryGroup(D2D1_FILL_MODE_ALTERNATE, &[Some(outer.clone()), Some(inner.cast()?)])?.cast()
            }
        };
        let mut before = Matrix3x2::identity();
        unsafe { self.ctx.GetTransform(&mut before) };
        // The page under it, then what's on the page, seen through the glass.
        let page = D2D1_COLOR_F { a: 1.0, ..surface(self.dark).0 };
        let see = |kx: f32, ky: f32| -> Result<()> {
            self.fill(r, round, page, 1.0)?;
            unsafe { self.ctx.SetTransform(&(magnify(cx, cy, kx, ky) * before)) };
            let done = below();
            unsafe { self.ctx.SetTransform(&before) };
            done
        };
        self.push_mask(bounds, outer.clone(), shown);
        let inside = (|| -> Result<()> {
            see(zoom.0, zoom.1)?;
            for i in 1..=RINGS {
                let t = i as f32 / RINGS as f32;
                self.push_mask(bounds, ring((8.0 * (1.0 - t) + 1.2) * s)?, 1.0);
                let more = 1.0 + 0.6 * t * t;
                let bent = see(zoom.0 * more, zoom.1 * more);
                unsafe { self.ctx.PopLayer() };
                bent?;
            }
            // A breath of white, a little more where the light falls in from above.
            self.fill(r, round, WHITE, if self.dark { 0.08 } else { 0.10 })?;
            let gloss = self.shade((cx, r.top), (cx, r.bottom), &[(0.0, 1.0, 0.14), (0.5, 1.0, 0.0), (1.0, 1.0, 0.05)], 1.0)?;
            unsafe { self.ctx.FillRoundedRectangle(&capsule(r, round), &gloss) };
            Ok(())
        })();
        unsafe { self.ctx.PopLayer() };
        inside?;
        self.edge(r, shown)
    }

    /// One of the round window buttons. `lit`: the mouse is over any of them.
    pub fn caption(&self, index: usize, pressed: bool, lit: f32, zoomed: bool) -> Result<()> {
        let r = caption_rect(index, self.s);
        let (x, y, s) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0, self.s);
        let color = hex([0xF5B72E, 0x35C149, 0xF25C54][index]);
        let dot = rect(x - 6.5 * s, y - 6.5 * s, x + 6.5 * s, y + 6.5 * s);
        self.fill(dot, 6.5 * s, color, 1.0)?;
        self.line(dot, 6.5 * s, 0.6 * s, rgba(0.0, 0.0, 0.0, 1.0), 0.16)?;
        if pressed {
            self.fill(dot, 6.5 * s, rgba(0.0, 0.0, 0.0, 1.0), 0.18)?;
        }
        if lit > 0.0 {
            let ink = rgba(0.0, 0.0, 0.0, 0.62);
            let k = 2.6 * s;
            let draw = |p: &[(f32, f32)]| self.sign(p, 1.2 * s, ink, lit);
            match index {
                0 => draw(&[(x - k * 1.15, y), (x + k * 1.15, y)])?,
                1 if zoomed => draw(&[(x - k, y - k), (x + k, y - k), (x + k, y + k), (x - k, y + k), (x - k, y - k)])?,
                1 => {
                    draw(&[(x - k * 1.15, y), (x + k * 1.15, y)])?;
                    draw(&[(x, y - k * 1.15), (x, y + k * 1.15)])?;
                }
                _ => {
                    draw(&[(x - k, y - k), (x + k, y + k)])?;
                    draw(&[(x + k, y - k), (x - k, y + k)])?;
                }
            }
        }
        Ok(())
    }

    /// The sidebar's edge light and the line beside it.
    pub fn sidebar_edge(&self, x: f32, h: f32) -> Result<()> {
        self.fill(rect(x - self.s.max(1.0).round(), 0.0, x, h), 0.0, rgba(0.0, 0.0, 0.0, 1.0), if self.dark { 0.45 } else { 0.09 })
    }

    /// A page in the sidebar: its lit background and coloured tile. Returns the tile, for the icon.
    pub fn page(&self, i: usize, r: D2D_RECT_F, active: bool, hover: f32) -> Result<D2D_RECT_F> {
        let s = self.s;
        if active {
            self.fill(r, 8.0 * s, self.pal.accent, 1.0)?;
        } else if hover > 0.0 {
            self.fill(r, 8.0 * s, self.pal.text, 0.07 * hover)?;
        }
        let cy = (r.top + r.bottom) / 2.0;
        let tile = rect(r.left + 8.0 * s, cy - 11.0 * s, r.left + 30.0 * s, cy + 11.0 * s);
        self.fill(tile, 6.0 * s, hex(PAGE_COLORS[i]), 1.0)?;
        self.line(tile, 6.0 * s, s.max(1.0), WHITE, 0.22)?;
        Ok(tile)
    }

    /// The search box.
    pub fn field(&self, r: D2D_RECT_F, round: f32, typing: bool, a: f32) -> Result<()> {
        self.fill(r, round, self.pal.text, if self.dark { 0.09 } else { 0.065 } * a)?;
        if typing {
            self.line(rect(r.left - 2.0 * self.s, r.top - 2.0 * self.s, r.right + 2.0 * self.s, r.bottom + 2.0 * self.s), round + 2.0 * self.s, 2.5 * self.s, self.pal.accent, 0.6 * a)?;
        }
        Ok(())
    }

    /// The bar the tabs sit in.
    pub fn tab_bar(&self, bar: D2D_RECT_F, a: f32) -> Result<()> {
        self.fill(bar, 99.0 * self.s, self.pal.text, if self.dark { 0.09 } else { 0.065 } * a)
    }

    /// The raised pill on the tab on show, `glass` of the way to a drop of clear glass: a little
    /// bigger than the bar, light, with a soft shadow and a fine bright edge. The tabs' names are
    /// drawn over it, so they never move.
    pub fn tab_pill(&self, on: D2D_RECT_F, glass: f32, a: f32) -> Result<()> {
        let s = self.s;
        let g = (4.0 * glass - 2.0) * s;
        let r = rect(on.left - g, on.top - g, on.right + g, on.bottom + g);
        let round = 99.0 * s;
        self.fill(rect(r.left, r.top + s, r.right, r.bottom + s), round, rgba(0.0, 0.0, 0.0, 1.0), 0.10 * (1.0 - glass) * a)?;
        if glass > 0.0 {
            self.shadow(r, [(3.5, 3.0, 0.03), (1.8, 2.0, 0.05), (0.6, 1.0, 0.07)], glass * a)?;
            // The page itself first, so neither the shadow nor the bar's edge shows through.
            self.fill(r, round, D2D1_COLOR_F { a: 1.0, ..surface(self.dark).0 }, glass * a)?;
        }
        self.fill(r, round, if self.dark { rgba(1.0, 1.0, 1.0, 0.22) } else { WHITE }, a)?;
        if glass > 0.0 {
            self.edge(r, glass * a)?;
        }
        Ok(())
    }

    /// The fine edge of clear glass: light caught along the top, a little back from the bottom.
    fn edge(&self, r: D2D_RECT_F, a: f32) -> Result<()> {
        let (s, cx) = (self.s, (r.left + r.right) / 2.0);
        self.line(rect(r.left - s, r.top - s, r.right + s, r.bottom + s), 99.0 * s, s, rgba(0.0, 0.0, 0.0, 1.0), if self.dark { 0.22 } else { 0.10 } * a)?;
        let (top, side, bottom) = if self.dark { (0.50, 0.14, 0.28) } else { (1.0, 0.7, 0.9) };
        let light = self.shade((cx, r.top), (cx, r.bottom), &[(0.0, 1.0, top), (0.4, 1.0, side), (0.7, 1.0, side), (1.0, 1.0, bottom)], a)?;
        let h = 0.5 * s;
        let inner = rect(r.left + h, r.top + h, r.right - h, r.bottom - h);
        let round = (inner.bottom - inner.top).min(inner.right - inner.left) / 2.0;
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inner, radiusX: round, radiusY: round }, &light, s, None) };
        Ok(())
    }

    /// A row's part of its group's background (`first` and `last` of the group have its round
    /// corners).
    pub fn row(&self, card: D2D_RECT_F, first: bool, last: bool, lit: f32, a: f32) -> Result<()> {
        let s = self.s;
        let out = 2.0 * GROUP_ROUND * s;
        let whole = rect(card.left, if first { card.top } else { card.top - out }, card.right, if last { card.bottom } else { card.bottom + out });
        unsafe { self.ctx.PushAxisAlignedClip(&card, D2D1_ANTIALIAS_MODE_ALIASED) };
        let ground = self.ground();
        let done = self.fill(whole, GROUP_ROUND * s, ground, a).and_then(|_| if lit > 0.0 { self.fill(whole, GROUP_ROUND * s, self.pal.text, 0.05 * lit * a) } else { Ok(()) });
        unsafe { self.ctx.PopAxisAlignedClip() };
        done
    }

    /// The colour of a group of rows, over the page.
    fn ground(&self) -> D2D1_COLOR_F {
        if self.dark { rgba(1.0, 1.0, 1.0, 0.06) } else { rgba(0.0, 0.0, 0.04, 0.045) }
    }

    /// A switch in `ctl`, `t` of the way from off to on (`held`: how far its knob has swollen).
    pub fn switch(&self, ctl: D2D_RECT_F, t: f32, held: f32, a: f32) -> Result<()> {
        let s = self.s;
        let cy = (ctl.top + ctl.bottom) / 2.0;
        let track = rect(ctl.right - 44.0 * s, cy - 12.0 * s, ctl.right, cy + 12.0 * s);
        let draw_track = || -> Result<()> {
            self.fill(track, 12.0 * s, self.pal.text, if self.dark { 0.2 } else { 0.15 } * a * (1.0 - t))?;
            self.fill(track, 12.0 * s, hex(if self.dark { 0x30C452 } else { 0x2FB350 }), a * t)
        };
        draw_track()?;
        // On its way across, the knob is clear glass, like while it's held.
        let glass = held.max((4.0 * t * (1.0 - t)).clamp(0.0, 1.0));
        let x = mix(track.left + 15.0 * s, track.right - 15.0 * s, t);
        let below = || -> Result<()> {
            self.fill(rect(x - 40.0 * s, cy - 30.0 * s, x + 40.0 * s, cy + 30.0 * s), 0.0, self.ground(), a)?;
            draw_track()
        };
        self.knob(x, cy, 26.0 * s, 20.0 * s, glass, (1.12, 0.82), a, &below)
    }

    /// A slider from `x0` to `x1`, `at` of the way along.
    pub fn slider(&self, x0: f32, x1: f32, cy: f32, at: f32, held: f32, a: f32) -> Result<()> {
        let s = self.s;
        let x = mix(x0, x1, at);
        let track = || -> Result<()> {
            self.fill(rect(x0, cy - 2.0 * s, x1, cy + 2.0 * s), 2.0 * s, self.pal.text, if self.dark { 0.2 } else { 0.14 } * a)?;
            self.fill(rect(x0, cy - 2.0 * s, x, cy + 2.0 * s), 2.0 * s, self.pal.accent, a)
        };
        track()?;
        let below = || -> Result<()> {
            self.fill(rect(x - 40.0 * s, cy - 30.0 * s, x + 40.0 * s, cy + 30.0 * s), 0.0, self.ground(), a)?;
            track()
        };
        self.knob(x, cy, 25.0 * s, 17.0 * s, held, (1.6, 1.6), a, &below)
    }

    /// A box that opens a list: rounded, with two small arrows on a coloured dot.
    pub fn list_box(&self, ctl: D2D_RECT_F, lit: f32, held: bool, a: f32) -> Result<()> {
        let s = self.s;
        self.raised(ctl, lit, held, a)?;
        let (x, y, r) = (ctl.right - 14.0 * s, (ctl.top + ctl.bottom) / 2.0, 9.0 * s);
        self.fill(rect(x - r, y - r, x + r, y + r), r, self.pal.accent, a)?;
        for way in [-1.0, 1.0] {
            let tip = y + way * 5.0 * s;
            let foot = y + way * 2.2 * s;
            self.sign(&[(x - 2.8 * s, foot), (x, tip), (x + 2.8 * s, foot)], 1.4 * s, WHITE, a)?;
        }
        Ok(())
    }

    /// A button's body: white and a little above the page.
    pub fn raised(&self, r: D2D_RECT_F, lit: f32, held: bool, a: f32) -> Result<()> {
        let s = self.s;
        if self.dark {
            return self.fill(r, 99.0 * s, WHITE, (0.13 + 0.04 * lit + if held { 0.06 } else { 0.0 }) * a);
        }
        for (grow, down, dim) in [(1.4, 1.0, 0.035), (0.6, 0.5, 0.07)] {
            let (g, d) = (grow * s, down * s);
            self.fill(rect(r.left - g, r.top - g + d, r.right + g, r.bottom + g + d), 99.0 * s, rgba(0.0, 0.0, 0.0, 1.0), dim * a)?;
        }
        self.fill(r, 99.0 * s, WHITE, a)?;
        self.fill(r, 99.0 * s, self.pal.text, (0.03 * lit + if held { 0.07 } else { 0.0 }) * a)
    }

    /// One of the arrows beside the title: faint when it leads nowhere. `lit`: 1 under the mouse,
    /// 2 held.
    pub fn arrow(&self, r: D2D_RECT_F, forward: bool, there: bool, lit: f32, a: f32) -> Result<()> {
        let s = self.s;
        if there && lit > 0.0 {
            self.fill(rect(r.left + 2.0 * s, r.top + 2.0 * s, r.right - 2.0 * s, r.bottom - 2.0 * s), 99.0 * s, self.pal.text, 0.06 * lit * a)?;
        }
        let way = if forward { 1.0 } else { -1.0 };
        let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        self.sign(&[(x - way * 2.4 * s, y - 5.0 * s), (x + way * 2.6 * s, y), (x - way * 2.4 * s, y + 5.0 * s)], 1.6 * s, self.pal.text, if there { 0.8 } else { 0.25 } * a)
    }

    /// A small picture of glass type `kind`: a dock over a wallpaper. `real` is the one made
    /// from the person's own wallpaper and apps (until then, a drawn one).
    #[allow(clippy::too_many_arguments)]
    pub fn glass_picture(&self, kind: &str, real: Option<&ID2D1Bitmap1>, r: D2D_RECT_F, on: bool, lit: f32, held: bool, round: f32, a: f32) -> Result<()> {
        let s = self.s;
        let g = if held { -1.5 * s } else { 0.0 };
        let r = rect(r.left - g, r.top - g, r.right + g, r.bottom + g);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let round = round * s;
        let outline = || -> Result<()> {
            self.line(r, round, s.max(1.0), self.pal.text, (0.08 + 0.1 * lit) * a)?;
            if on {
                let o = 4.5 * s;
                self.line(rect(r.left - o, r.top - o, r.right + o, r.bottom + o), round + o, 3.0 * s, self.pal.accent, a)?;
            }
            Ok(())
        };
        if let Some(bitmap) = real {
            unsafe {
                let size = bitmap.GetPixelSize();
                let stretch = Matrix3x2 { M11: w / size.width as f32, M12: 0.0, M21: 0.0, M22: h / size.height as f32, M31: r.left, M32: r.top };
                let brush = self.ctx.CreateBitmapBrush(bitmap, None, Some(&D2D1_BRUSH_PROPERTIES { opacity: a, transform: stretch }))?;
                self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &brush);
            }
            return outline();
        }
        let stops: Vec<D2D1_GRADIENT_STOP> = [(0.0, 0xB4D4E8), (0.34, 0xB4D4E8), (0.35, 0x648FB3), (0.52, 0x648FB3), (0.53, 0xE3BB70), (0.70, 0xE3BB70), (0.71, 0xC47B45), (1.0, 0xC47B45)]
            .map(|(position, c)| D2D1_GRADIENT_STOP { position, color: hex(c) })
            .into();
        unsafe {
            // (The plain way: the newer one wants colour spaces too.)
            let plain: ID2D1RenderTarget = self.ctx.cast()?;
            let stops = plain.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            // Leaning a little, like a landscape.
            let (dx, dy) = (0.174, 0.985);
            let half = (w * dx + h * dy) / 2.0;
            let (x, y) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: x - dx * half, y: y - dy * half },
                endPoint: D2D_POINT_2F { x: x + dx * half, y: y + dy * half },
            };
            let look = D2D1_BRUSH_PROPERTIES { opacity: a, transform: Matrix3x2::identity() };
            let brush = self.ctx.CreateLinearGradientBrush(&line, Some(&look), &stops)?;
            self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, &brush);
        }
        // The dock, with four apps.
        let app = h * 0.17;
        let pad = app * 0.42;
        let gap = app * 0.36;
        let wide = 4.0 * app + 3.0 * gap + 2.0 * pad + app * 0.9;
        let x = (r.left + r.right - wide) / 2.0;
        let dock = rect(x, r.bottom - h * 0.11 - app - 2.0 * pad, x + wide, r.bottom - h * 0.11);
        let (body, solid) = match kind {
            "liquid" => (WHITE, 0.36),
            "clear" => (WHITE, 0.14),
            "acrylic" => (hex(0x35303A), 0.84),
            "mica" => (hex(0x2E2E36), 1.0),
            "black" => (hex(0x000000), 1.0),
            _ => (hex(0x2B2A2E), 0.62),
        };
        self.fill(dock, app * 0.6, body, solid * a)?;
        if matches!(kind, "liquid" | "clear") {
            self.line(dock, app * 0.6, s, WHITE, if kind == "liquid" { 0.9 } else { 0.35 } * a)?;
        }
        for i in 0..4 {
            let left = x + (wide - 4.0 * app - 3.0 * gap) / 2.0 + i as f32 * (app + gap);
            self.fill(rect(left, dock.top + pad, left + app, dock.top + pad + app), app * 0.28, WHITE, 0.93 * a)?;
        }
        outline()
    }
}

/// Scales by (`kx`, `ky`) about (`cx`, `cy`).
fn magnify(cx: f32, cy: f32, kx: f32, ky: f32) -> Matrix3x2 {
    Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: cx * (1.0 - kx), M32: cy * (1.0 - ky) }
}

/// The size the wallpaper is kept at for the pictures of the glass types (their shape).
const WALL: (u32, u32) = (480, 298);

/// Reads the wallpaper of the display at `monitor` for the pictures, on a thread of its own,
/// and tells `hwnd` with `msg` when it's there.
pub(super) fn read_wallpaper(monitor: RECT, hwnd: HWND, msg: u32) -> Arc<OnceLock<crate::mica::Picture>> {
    let result = Arc::new(OnceLock::new());
    let ready = result.clone();
    let hwnd = hwnd.0 as isize;
    let _ = std::thread::Builder::new().name("glass pictures".into()).spawn(move || unsafe {
        use windows::Win32::System::Com::*;
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            if let Ok(full) = crate::mica::sharp(monitor) {
                let _ = ready.set(cover(&full, WALL.0, WALL.1));
                let _ = PostMessageW(HWND(hwnd as *mut _), msg, WPARAM(0), LPARAM(0));
            }
            CoUninitialize();
        }
    });
    result
}

/// `src` cut to the shape of `w` x `h` (evenly off the sides) and shrunk to it, each pixel the
/// average of those it covers.
pub(super) fn cover(src: &crate::mica::Picture, w: u32, h: u32) -> crate::mica::Picture {
    let (w, h) = (w.max(1), h.max(1));
    let step = (src.w as f32 / w as f32).min(src.h as f32 / h as f32);
    let (x0, y0) = ((src.w as f32 - w as f32 * step) / 2.0, (src.h as f32 - h as f32 * step) / 2.0);
    let span = |from: f32, most: u32| {
        let a = (from.max(0.0) as u32).min(most - 1);
        a..((from + step).ceil() as u32).clamp(a + 1, most)
    };
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            let mut n = 0;
            for sy in span(y0 + y as f32 * step, src.h) {
                for sx in span(x0 + x as f32 * step, src.w) {
                    let p = ((sy * src.w + sx) * 4) as usize;
                    for c in 0..3 {
                        sum[c] += src.pixels[p + c] as u32;
                    }
                    n += 1;
                }
            }
            pixels.extend_from_slice(&[(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
        }
    }
    crate::mica::Picture { pixels, w, h }
}

/// What a glass type does with the wallpaper behind its dock.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    Liquid,
    Glass,
    Clear,
    Acrylic,
    Mica,
    Solid,
}

impl Look {
    pub fn of(kind: &str) -> Look {
        match kind {
            "liquid" => Look::Liquid,
            "clear" => Look::Clear,
            "acrylic" => Look::Acrylic,
            "mica" => Look::Mica,
            "black" => Look::Solid,
            _ => Look::Glass,
        }
    }
}

/// Where the little dock sits in a picture `w` x `h`: its left, top, right and bottom, the side
/// of an app and the space between two.
pub(super) fn mini_dock(w: f32, h: f32) -> ([f32; 4], f32, f32) {
    let app = (h * 0.19).round();
    let (pad, gap) = ((app * 0.4).round(), (app * 0.3).round());
    let wide = 4.0 * app + 3.0 * gap + 2.0 * pad;
    let left = ((w - wide) / 2.0).round();
    let bottom = (h * 0.9).round();
    ([left, bottom - app - 2.0 * pad, left + wide, bottom], app, gap)
}

/// The wallpaper `bg` with the empty dock of glass type `look` over it (`tint`: its colour and
/// how solid; `s`: the display scale). Premultiplied BGRA, opaque.
pub(super) fn scene(bg: &crate::mica::Picture, look: Look, tint: (u8, u8, u8, u8), s: f32) -> Vec<u8> {
    let (w, h) = (bg.w as usize, bg.h as usize);
    let ([l, t, r, b], _, _) = mini_dock(w as f32, h as f32);
    let (cx, cy, hw, hh) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
    let round = (b - t) * 0.36;
    // What shows through the dock: the wallpaper, blurred as much as this glass blurs.
    let soften = match look {
        Look::Liquid | Look::Clear | Look::Solid => 0,
        Look::Glass => (s.round() as usize).max(1),
        Look::Acrylic => (h / 16).max(2),
        Look::Mica => (h / 4).max(4),
    };
    let mut under = bg.pixels.clone();
    if soften > 0 {
        crate::mica::blur(&mut under, w, h, soften, 3);
    }
    let (tr, tg, tb, ta) = tint;
    let (colour, solid) = match look {
        Look::Liquid => ([255.0; 3], 0.04),
        Look::Clear => ([255.0; 3], 0.09),
        // A thinner coat than the dock's own: the picture is small.
        Look::Glass => ([tb, tg, tr].map(f32::from), ta as f32 / 255.0 * 0.6),
        Look::Acrylic => ([tb, tg, tr].map(f32::from), ta as f32 / 255.0),
        // (A little thinner too, so it doesn't pass for solid.)
        Look::Mica => ([tb, tg, tr].map(f32::from), ta as f32 / 255.0 * 0.9),
        Look::Solid => ([tb, tg, tr].map(f32::from), 1.0),
    };
    let sample = |x: f32, y: f32| -> [f32; 3] {
        let (x, y) = (x.clamp(0.0, (w - 1) as f32), y.clamp(0.0, (h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        std::array::from_fn(|c| {
            let at = |x: usize, y: usize| under[(y * w + x) * 4 + c] as f32;
            mix(mix(at(x0, y0), at(x1, y0), fx), mix(at(x0, y1), at(x1, y1), fx), fy)
        })
    };
    // How far outside the dock's outline a point is (inside: negative), and which way is out.
    let outline = |x: f32, y: f32| -> (f32, (f32, f32)) {
        let (dx, dy) = (x - cx, y - cy);
        let (qx, qy) = (dx.abs() - (hw - round), dy.abs() - (hh - round));
        let far = qx.max(0.0).hypot(qy.max(0.0));
        let out = far + qx.max(qy).min(0.0) - round;
        let way = if far > 0.0 { (qx.max(0.0) / far * dx.signum(), qy.max(0.0) / far * dy.signum()) } else if qx > qy { (dx.signum(), 0.0) } else { (0.0, dy.signum()) };
        (out, way)
    };
    let mut out = bg.pixels.clone();
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let at = (y * w + x) * 4;
            let (edge, way) = outline(px, py);
            // The dock's shadow, a little below it.
            let below = outline(px, py - 1.5 * s).0.max(0.0);
            let shade = 1.0 - 0.22 * (1.0 - below / (5.0 * s)).max(0.0).powi(2);
            let cover = (0.5 - edge).clamp(0.0, 1.0);
            let mut seen: [f32; 3] = std::array::from_fn(|c| out[at + c] as f32 * shade);
            if cover > 0.0 {
                let (mut fx, mut fy) = (px - 0.5, py - 0.5);
                if look == Look::Liquid {
                    // Magnified, and pulled hard toward the middle along the rim: thick glass.
                    let bend = (1.0 + edge / ((b - t) * 0.34)).clamp(0.0, 1.0).powi(2) * (b - t) * 0.4;
                    fx = cx + (fx - cx) / 1.12 - way.0 * bend;
                    fy = cy + (fy - cy) / 1.12 - way.1 * bend;
                }
                let through = sample(fx, fy);
                // Light on the rim, most at the top left and the bottom right.
                let rim = (1.0 + edge / (1.4 * s)).clamp(0.0, 1.0);
                let facing = (way.0 * 0.6 + way.1 * 0.8).abs();
                let light = rim * match look {
                    Look::Liquid => 0.25 + 0.7 * facing * facing,
                    Look::Glass | Look::Clear => 0.3 * (0.5 + facing / 2.0),
                    _ => 0.12,
                };
                for c in 0..3 {
                    let glass = mix(mix(through[c], colour[c], solid), 255.0, light);
                    seen[c] = mix(seen[c], glass, cover);
                }
            }
            for c in 0..3 {
                out[at + c] = seen[c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

#[test]
fn window_buttons_sit_apart_in_the_corner() {
    let [min, max, close] = [0, 1, 2].map(|i| caption_rect(i, 1.0));
    assert!(close.right <= min.left && min.right <= max.left && max.right < NAV_W);
}

#[test]
fn the_wallpaper_is_cut_to_the_pictures_shape_and_averaged() {
    // Four pixels across, two down: a square picture takes the middle two columns.
    let mut pixels = Vec::new();
    for _ in 0..2 {
        for v in [0u8, 100, 200, 255] {
            pixels.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let src = crate::mica::Picture { pixels, w: 4, h: 2 };
    let out = cover(&src, 1, 1);
    assert_eq!((out.w, out.h, out.pixels), (1, 1, vec![150, 150, 150, 255]));
    assert_eq!(cover(&src, 8, 4).pixels.len(), 8 * 4 * 4);
}

#[test]
fn each_glass_type_covers_the_wallpaper_its_own_way() {
    let (w, h) = (112u32, 70u32);
    let pixels = (0..w * h).flat_map(|i| [if i % w % 8 < 4 { 30 } else { 220 }, 90, 90, 255]).collect();
    let bg = crate::mica::Picture { pixels, w, h };
    let tint = (32, 32, 32, 215);
    let [liquid, mica, solid] = [Look::Liquid, Look::Mica, Look::Solid].map(|look| scene(&bg, look, tint, 1.0));
    // Well away from the dock, all show the wallpaper as it is.
    for p in [&liquid, &mica, &solid] {
        assert_eq!(p[..(w * 4) as usize], bg.pixels[..(w * 4) as usize]);
        assert_eq!(p.len(), bg.pixels.len());
    }
    let ([_, t, _, b], _, _) = mini_dock(w as f32, h as f32);
    let middle = ((t + b) / 2.0) as u32 * w * 4 + w / 2 * 4;
    assert_eq!(solid[middle as usize..middle as usize + 3], [32, 32, 32]);
    // Mica blurs the stripes away; liquid glass keeps them.
    let spread = |p: &[u8]| {
        let row: Vec<u8> = (w / 2 - 8..w / 2 + 8).map(|x| p[((((t + b) / 2.0) as u32 * w + x) * 4) as usize]).collect();
        row.iter().max().unwrap() - row.iter().min().unwrap()
    };
    assert!(spread(&mica) < 20 && spread(&liquid) > 100);
    assert_eq!(Look::of("system"), Look::Glass);
}

#[test]
fn glass_magnifies_about_its_middle() {
    let m = magnify(10.0, 20.0, 2.0, 0.5);
    assert_eq!((10.0 * m.M11 + m.M31, 20.0 * m.M22 + m.M32), (10.0, 20.0));
    assert_eq!(14.0 * m.M11 + m.M31, 18.0);
}
