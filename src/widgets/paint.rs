//! Drawing shared by the widgets: text, icons, small bars and the hover pill, in the dock's
//! ink (white, or black on light glass), sized with the dock.

use crate::gfx::{Upright as _, Formats as _};
use super::Ctx;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::CompositionDrawingSurface;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::core::*;

/// Text faces: the dock's bold and regular text, and the Windows icon font.
#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Bold,
    Text,
    Icon,
    /// Colour pictures (the weather).
    Emoji,
}

pub fn format(dwrite: &IDWriteFactory, face: Face, size: f32) -> Result<IDWriteTextFormat> {
    let (family, weight) = match face {
        Face::Bold => (w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD),
        Face::Text => (w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL),
        Face::Icon => (w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL),
        Face::Emoji => (w!("Segoe UI Emoji"), DWRITE_FONT_WEIGHT_NORMAL),
    };
    unsafe {
        let f = dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        // Text that doesn't fit ends in "…" rather than being cut off mid-letter.
        if face != Face::Icon {
            let sign = dwrite.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
        }
        Ok(f)
    }
}

/// How wide `t` is (pixels) at `size` pixels (already scaled).
pub fn measure(ctx: &Ctx, t: &str, face: Face, size: f32) -> f32 {
    let dwrite = ctx.gfx.dwrite();
    let Ok(f) = format(&dwrite, face, size) else { return 0.0 };
    let wide: Vec<u16> = t.encode_utf16().collect();
    unsafe {
        let Ok(layout) = dwrite.text_layout(&wide, &f, 10_000.0, 1_000.0) else { return 0.0 };
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = layout.GetMetrics(&mut m);
        m.widthIncludingTrailingWhitespace
    }
}

/// The first of `choices` (longest first) that fits in `room` pixels, else the last (it ends in
/// "…" when drawn).
pub fn fit<'a>(ctx: &Ctx, choices: &'a [String], face: Face, size: f32, room: f32) -> &'a str {
    choices.iter().find(|c| measure(ctx, c, face, size) <= room).or(choices.last()).map(String::as_str).unwrap_or("")
}

/// A widget's picture being drawn. Positions are the widget's own pixels.
pub struct Paint<'a> {
    pub d: &'a ID2D1DeviceContext,
    dwrite: IDWriteFactory,
    ox: f32,
    oy: f32,
    pub s: f32,
    pub h: f32,
    /// The glass's corner radius (pixels).
    r: f32,
    ink: f32,
}

impl Paint<'_> {
    /// The same `by` pixels further to the right.
    pub fn aside(&self, by: f32) -> Paint<'_> {
        Paint { dwrite: self.dwrite.clone(), ox: self.ox + by, ..*self }
    }

    fn brush(&self, c: (f32, f32, f32), a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.d.CreateSolidColorBrush(&D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a }, None) }
    }

    /// The ink (white, or black on light glass).
    pub fn ink(&self) -> (f32, f32, f32) {
        (self.ink, self.ink, self.ink)
    }

    /// Draws with the cards' pen, in DIPs from the widget's top left.
    pub fn pen(&self, dark: bool, accent: D2D1_COLOR_F, f: impl FnOnce(&crate::cards::Pen) -> Result<()>) -> Result<()> {
        use windows::Foundation::Numerics::Matrix3x2;
        unsafe {
            let mut was = Matrix3x2::default();
            self.d.GetTransform(&mut was);
            self.d.SetTransform(&(Matrix3x2::translation(self.ox, self.oy) * was));
            let drawn = f(&crate::cards::Pen { ctx: self.d, dwrite: &self.dwrite, s: self.s, dark, accent });
            self.d.SetTransform(&was);
            drawn
        }
    }

    /// The weather's sign with its middle at (x, y), `k` across (pixels).
    pub fn sign(&self, code: u32, day: bool, x: f32, y: f32, k: f32, a: f32) -> Result<()> {
        let s = self.s;
        self.pen(self.ink > 0.5, D2D1_COLOR_F::default(), |pen| pen.sign(code, day, x / s, y / s, k / s, a, self.ink < 0.5, 0.0))
    }

    /// The weather moving behind a side dock's widget `w` pixels wide (see `cards::motion`).
    fn weather_motion(&self, w: f32, code: u32, day: bool) -> Result<()> {
        let Some(t) = crate::cards::motion::now() else { return Ok(()) };
        let (s, light) = (self.s, self.ink < 0.5);
        let gap = 5.0;
        let r = D2D_RECT_F { left: gap, top: gap, right: w / s - gap, bottom: self.h / s - gap };
        self.pen(!light, D2D1_COLOR_F::default(), |pen| pen.rounded(r, 8.0, || crate::cards::motion::weather(pen, code, day, r, t, light)))
    }

    /// The colours a widget on a side dock stands on (see `chips::backdrop`), from corner to corner
    /// like the board's blocks, and in from the glass's edge like the highlight.
    fn backdrop(&self, w: f32, (from, to): (crate::cards::Rgb, crate::cards::Rgb)) -> Result<()> {
        // Straight-edged: the widget is cut to its rounded shape, which stays still as this slides.
        let gap = (5.0 * self.s).round();
        let (l, t, r, b) = (self.ox + gap, self.oy + gap, self.ox + w - gap, self.oy + self.h - gap);
        unsafe {
            let stop = |position: f32, c: crate::cards::Rgb| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: 1.0 } };
            let plain: ID2D1RenderTarget = self.d.cast()?;
            let stops = plain.CreateGradientStopCollection(&[stop(0.0, from), stop(1.0, to)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: l, y: t }, endPoint: D2D_POINT_2F { x: r, y: b } };
            let brush = self.d.CreateLinearGradientBrush(&line, None, &stops)?;
            self.d.FillRectangle(&D2D_RECT_F { left: l, top: t, right: r, bottom: b }, &brush);
        }
        Ok(())
    }

    /// Text from `x`, centred on `mid` top to bottom, clipped at `right`. Returns its width.
    pub fn text(&self, t: &str, x: f32, mid: f32, right: f32, face: Face, size: f32, colour: (f32, f32, f32), a: f32) -> Result<f32> {
        let f = format(&self.dwrite, face, size)?;
        let wide: Vec<u16> = t.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.text_layout(&wide, &f, (right - x).max(1.0), size * 2.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let clip = D2D_RECT_F { left: self.ox + x, top: self.oy, right: self.ox + right, bottom: self.oy + self.h };
            self.d.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
            // (Not under emoji: drawn twice they would show in colour twice.)
            for &(down, strength) in if matches!(face, Face::Emoji) { &[][..] } else { crate::cards::shade(colour) } {
                self.d.say_layout(D2D_POINT_2F { x: self.ox + x, y: self.oy + mid - size + down * self.s }, &layout, &self.brush((0.0, 0.0, 0.0), strength * a)?, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            self.d.say_layout(D2D_POINT_2F { x: self.ox + x, y: self.oy + mid - size }, &layout, &self.brush(colour, a)?, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            self.d.PopAxisAlignedClip();
            Ok(m.widthIncludingTrailingWhitespace)
        }
    }

    /// A rounded box.
    pub fn round(&self, l: f32, t: f32, r: f32, b: f32, radius: f32, colour: (f32, f32, f32), a: f32) -> Result<()> {
        let rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: self.ox + l, top: self.oy + t, right: self.ox + r, bottom: self.oy + b }, radiusX: radius, radiusY: radius };
        unsafe { self.d.FillRoundedRectangle(&rect, &self.brush(colour, a)?) };
        Ok(())
    }

    /// A thin bar from `x`, `w` wide, filled `frac` of the way (its fill in `colour`).
    pub fn bar(&self, x: f32, top: f32, w: f32, frac: f32, colour: (f32, f32, f32)) -> Result<()> {
        self.bar_faded(x, top, w, frac, colour, 1.0)
    }

    /// The same, `a` as opaque (fading in or out).
    pub fn bar_faded(&self, x: f32, top: f32, w: f32, frac: f32, colour: (f32, f32, f32), a: f32) -> Result<()> {
        let bh = (3.0 * self.s).round().max(2.0);
        self.draw_bar(x, top, w, bh, frac, colour, a)
    }

    /// A bar centred vertically on the text in its row.
    pub fn centered_bar(&self, x: f32, mid: f32, w: f32, frac: f32, colour: (f32, f32, f32), a: f32) -> Result<()> {
        let height = (3.0 * self.s).round().max(2.0);
        self.draw_bar(x, mid - height / 2.0, w, height, frac, colour, a)
    }

    fn draw_bar(&self, x: f32, top: f32, w: f32, bh: f32, frac: f32, colour: (f32, f32, f32), a: f32) -> Result<()> {
        self.round(x, top, x + w, top + bh, bh / 2.0, self.ink(), 0.22 * a)?;
        let fw = (w * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { bh } else { 0.0 });
        if fw > 0.0 {
            self.round(x, top, x + fw, top + bh, bh / 2.0, colour, 0.95 * a)?;
        }
        Ok(())
    }

    /// The soft pill behind the part from `l` to `r` under the mouse:
    /// the same gap from the glass's edge all round, its corners following the glass's (same
    /// centre, smaller by the gap), so the curves run evenly side by side.
    pub fn hover(&self, l: f32, r: f32) -> Result<()> {
        let (gap, radius) = hover_shape(self.r, self.s, self.h, r - l);
        self.round(l + gap, gap, r - gap, self.h - gap, radius, self.ink(), 0.09)
    }
}

/// The hover pill's gap from the glass's edge and its corner radius, for glass with corners
/// `glass_r` round, `h` tall, and a part `w` wide (pixels): concentric with the glass's corners,
/// never rounder than a pill.
pub(crate) fn hover_shape(glass_r: f32, s: f32, h: f32, w: f32) -> (f32, f32) {
    let gap = (5.0 * s).round();
    let most = ((h - 2.0 * gap) / 2.0).min((w - 2.0 * gap) / 2.0).max(0.0);
    // Exactly concentric: on nearly square glass the pill is nearly square too.
    let r = (glass_r - gap).max(0.0).min(most);
    (gap, r)
}

/// Draws the light on one part of a widget `w` wide (see `Drawn::lights`).
pub fn light(ctx: &Ctx, surface: &CompositionDrawingSurface, w: f32, lit: &[[f32; 2]]) -> Result<()> {
    if crate::cards::win::chips::lights_blocks(ctx.cfg, ctx.id) {
        return crate::cards::win::chips::light(ctx, surface, w, lit);
    }
    paint(ctx, surface, w, |p| {
        if ctx.cfg.layout.dock_edge.side() {
            return p.hover(0.0, ctx.h);
        }
        lit.iter().try_for_each(|z| p.hover(z[0], z[1]))
    })
}

/// Draws a widget `w` wide (sizing its surface), clear first; `f` paints it.
pub fn paint(ctx: &Ctx, surface: &CompositionDrawingSurface, w: f32, f: impl FnOnce(&Paint) -> Result<()>) -> Result<()> {
    unsafe {
        // A crowded side rail is scaled again by the compositor. Rasterize
        // glyphs at double resolution before that fractional transform.
        let side = ctx.cfg.layout.dock_edge.side();
        let density = if side { 2.0 } else { 1.0 };
        surface.Resize(SizeInt32 { Width: (w*density).ceil().max(1.0) as i32, Height: (ctx.h*density).ceil() as i32 })?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (d, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        d.SetDpi(96.0*density, 96.0*density);
        d.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        // The dock rotates the surface. Swap the drawing bounds about its
        // centre so extra rail height adds rows without scaling the artwork.
        let (x, y) = (off.x as f32 / density, off.y as f32 / density);
        let shift = if side { (w - ctx.h) / 2. } else { 0. };
        d.SetTransform(&crate::gfx::upright(ctx.cfg.layout.dock_edge, x + w/2., y + ctx.h/2., 1.));
        let p = Paint { d: &d, dwrite: ctx.gfx.dwrite(), ox: x + shift, oy: y - shift,
            s: ctx.s, h: if side { w } else { ctx.h }, r: ctx.radius, ink: if ctx.light { 0.0 } else { 1.0 } };
        let result = f(&p);
        drawing.end()?;
        result
    }
}

impl Paint<'_> {
    /// A picture (BGRA pixels, premultiplied) in a `side`-pixel square at (x, y), rounded.
    pub fn image(&self, px: &(Vec<u8>, u32, u32), x: f32, y: f32, side: f32, radius: f32) -> Result<()> {
        use std::mem::ManuallyDrop;
        use windows::Foundation::Numerics::Matrix3x2;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        let (pixels, iw, ih) = px;
        if !crate::gfx::valid_bgra(pixels, *iw, *ih) {
            return Ok(());
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        unsafe {
            let bmp = self.d.CreateBitmap(D2D_SIZE_U { width: *iw, height: *ih }, Some(pixels.as_ptr() as *const _), iw * 4, &props)?;
            // Fitted inside the square, kept in proportion, in the middle.
            let k = side / (*iw).max(*ih) as f32;
            let (w, h) = (*iw as f32 * k, *ih as f32 * k);
            let (l, t) = (self.ox + x + (side - w) / 2.0, self.oy + y + (side - h) / 2.0);
            let b = self.d.CreateBitmapBrush(&bmp, None, None)?;
            b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            b.SetTransform(&(Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 } * Matrix3x2::translation(l, t)));
            let rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }, radiusX: radius, radiusY: radius };
            self.d.FillRoundedRectangle(&rect, &b);
        }
        Ok(())
    }
}

/// What stands in one cell of a side dock's widget, round its reading. A widget there is a column
/// of cells laid out alike: a sign or short name on top, the reading under it, and one more thing.
pub enum Detail<'a> {
    Plain,
    Meter(f32, (f32, f32, f32)),
    Change(&'a str, (f32, f32, f32)),
    /// The weather's sign in place of the name.
    Sky(u32, bool),
    /// The provider's logo in place of the name, with the name beside it, and its bar.
    Quota(Option<&'a (Vec<u8>, u32, u32)>, Option<f32>, (f32, f32, f32)),
    /// Two lines of the same size in place of a name and a reading (the reading may be empty).
    Pair,
}

pub struct Cell<'a> {
    pub top: &'a str,
    pub face: Face,
    pub value: &'a str,
    pub detail: Detail<'a>,
}

/// A cell's height and the room above and below a column of them, in 70ths of the dock's
/// thickness (one cell and both margins make a square).
const CELL: f32 = 58.;
const MARGIN: f32 = 6.;
/// The room for words across the 70: clear of the card's edge and its round corners.
const ACROSS: f32 = 52.;

pub fn rail_tile(ctx: &Ctx, surface: &CompositionDrawingSurface, top: &str, face: Face,
                 value: &str, page: usize) -> Result<super::Drawn> {
    rail_card(ctx, surface, top, face, value, page, Detail::Plain)
}

pub fn rail_card(ctx: &Ctx, surface: &CompositionDrawingSurface, top: &str, face: Face,
                 value: &str, page: usize, detail: Detail) -> Result<super::Drawn> {
    rail_cells(ctx, surface, &[Cell { top, face, value, detail }], page)
}

/// Draws as many of `cells` (up to three) as the widget has been made tall enough for.
pub fn rail_cells(ctx: &Ctx, surface: &CompositionDrawingSurface, cells: &[Cell], page: usize) -> Result<super::Drawn> {
    let w = ctx.h;
    let s = w / 70.;
    let most = cells.len().clamp(1, 3);
    let shown = (1 + rail_extra(ctx)).min(most);
    let extent = (2. * MARGIN + shown as f32 * CELL) * s;
    paint(ctx, surface, extent, |p| {
        if let Some(c) = ctx.cfg.widget_look().and_then(|l| crate::cards::win::chips::backdrop(l, ctx.id, None)) {
            p.backdrop(w, c)?;
        }
        if let (crate::widgets::WidgetId::Weather, Some(&Detail::Sky(code, day))) = (ctx.id, cells.first().map(|c| &c.detail)) {
            p.weather_motion(w, code, day)?;
        }
        let ink = p.ink();
        // In the middle of the column, smaller if it's long (and ending in "…" if still too long).
        let line = |text: &str, face, mid: f32, size: f32, alpha, colour| -> Result<()> {
            let mut size = size * s;
            let mut width = measure(ctx, text, face, size);
            // (The font's shapes change with its size: measured again once it's smaller.)
            for _ in 0..2 {
                if width > ACROSS * s {
                    size *= (ACROSS * s / width * 0.98).max(0.6);
                    width = measure(ctx, text, face, size);
                }
            }
            let across = width.min(ACROSS * s);
            let left = (w - across) / 2.;
            p.text(text, left, mid * s, left + across + 3. * s, face, size, colour, alpha)?;
            Ok(())
        };
        for (i, cell) in cells.iter().take(shown).enumerate() {
            let y = MARGIN + i as f32 * CELL;
            if i > 0 {
                p.round(17. * s, y * s, w - 17. * s, (y + 1.) * s, 0.5 * s, ink, 0.18)?;
            }
            // (Without something under it, the name and reading sit in the middle of the cell.)
            let y = if matches!(cell.detail, Detail::Plain) { y + 5. } else { y };
            match cell.detail {
                Detail::Pair if cell.value.is_empty() => line(cell.top, cell.face, y + 29., 15., 1., ink)?,
                Detail::Pair => {
                    line(cell.top, cell.face, y + 21., 15., 1., ink)?;
                    line(cell.value, cell.face, y + 39., 15., 1., ink)?;
                }
                _ => {
                    match cell.detail {
                        Detail::Sky(code, day) => p.sign(code, day, w / 2., (y + 17.) * s, 26. * s, 1.)?,
                        Detail::Quota(Some(logo), _, _) => {
                            let size = 12. * s;
                            let across = measure(ctx, cell.top, Face::Bold, size).min(28. * s);
                            let x = (w - 20. * s - across) / 2.;
                            p.image(logo, x, (y + 7.) * s, 17. * s, 3. * s)?;
                            p.text(cell.top, x + 20. * s, (y + 15.) * s, x + 21. * s + across, Face::Bold, size, ink, 0.9)?;
                        }
                        _ => {
                            let size = match cell.face { Face::Emoji => 22., Face::Icon => 21., _ => 13. };
                            line(cell.top, cell.face, y + 15., size, 0.92, ink)?;
                        }
                    }
                    line(cell.value, Face::Bold, y + 34., 18., 1., ink)?;
                    match cell.detail {
                        Detail::Meter(frac, colour) | Detail::Quota(_, Some(frac), colour) => {
                            p.centered_bar(14. * s, (y + 49.) * s, 42. * s, frac, colour, 1.)?;
                        }
                        Detail::Change(delta, colour) => line(delta, Face::Bold, y + 49., 12., 1., colour)?,
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    })?;
    Ok(super::Drawn { w: extent, zones: vec![[0., extent]], min: w, max: (2. * MARGIN + most as f32 * CELL) * s,
        form: shown as u8, page: page as u32, ..Default::default() })
}

/// How many rows under its reading a side dock's widget has been made tall enough for.
pub fn rail_extra(ctx: &Ctx) -> usize {
    (ctx.preferred_form.unwrap_or(1).saturating_sub(1) as usize).min(2)
}

#[cfg(test)]
mod tests {
    use super::hover_shape;

    #[test]
    fn hover_pill_follows_the_glass_corners() {
        // 64 px glass, corners 16 px, scale 1: the same gap all round, curves sharing a centre.
        let (gap, r) = hover_shape(16.0, 1.0, 64.0, 200.0);
        assert!((gap + r - 16.0).abs() < 0.01, "gap {gap} + radius {r} = glass radius");
        // A pill-shaped dock: the highlight is a pill too, never rounder than half its height.
        let (gap, r) = hover_shape(32.0, 1.0, 64.0, 200.0);
        assert!((r - (64.0 - 2.0 * gap) / 2.0).abs() < 0.01);
        // Small corners stay concentric too (6 px glass: 5 px gap, 1 px curve).
        let (gap, r) = hover_shape(6.0, 1.0, 64.0, 200.0);
        assert!((gap + r - 6.0).abs() < 0.01, "gap {gap} + radius {r}");
        // Square corners: only slightly softened, not 10 px round.
        let (_, r) = hover_shape(0.0, 1.0, 64.0, 200.0);
        assert!(r <= 3.0);
        // A narrow part can't be rounder than half its width.
        let (gap, r) = hover_shape(16.0, 1.0, 64.0, 20.0);
        assert!(r <= (20.0 - 2.0 * gap) / 2.0 + 0.01);
    }
}
