//! How the settings window draws its pieces while the dock is liquid glass: round window
//! buttons, a segmented bar for the tabs, rows in rounded groups, and softer switches, sliders
//! and boxes. The other glass types keep the Windows 11 look (drawn in `settings.rs`).

use super::*;
use std::sync::{Arc, OnceLock};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

#[path = "lens.rs"]
pub(crate) mod lens;

/// How far a grouped row's words and controls stay from the group's edge.
pub(super) const INSET: f32 = 15.0;
/// The gap between a group of rows and the next.
pub(super) const GROUP_GAP: f32 = 16.0;
const GROUP_ROUND: f32 = 14.0;
/// The tabs' bar: its top and bottom.
pub(super) const TABS: (f32, f32) = (78.0, 108.0);
/// A switch: how wide and tall, where its knob's middle is when off (from the left), and how far it
/// goes.
const SWITCH: (f32, f32) = (54.0, 24.0);
const SWITCH_FROM: f32 = 17.7;
pub(super) const SWITCH_TRAVEL: f32 = SWITCH.0 - 2.0 * SWITCH_FROM;
/// The same place, from the switch's right end.
pub(super) const SWITCH_OFF: f32 = SWITCH.0 - SWITCH_FROM;
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

/// Each page's icon colour in the sidebar.
const PAGE_COLORS: [u32; 10] = [0x1E7BF0, 0x7D8088, 0xE8772E, 0x3C3D45, 0x6A5BE0, 0xC94389, 0x2A9486, 0x3A9149, 0x8A8C95, 0x17A2B8];

fn hex(c: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((c >> shift) & 255) as f32 / 255.0;
    rgba(part(16), part(8), part(0), 1.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A knob grows a little past its size as it lifts off, and settles back.
pub(crate) fn lift(t: f32) -> f32 {
    t + 1.7 * t * t * (1.0 - t)
}

fn plain(c: D2D1_COLOR_F) -> [f32; 3] {
    [c.r, c.g, c.b]
}

/// Puts a drop of glass on the page.
pub(crate) fn lay(ctx: &ID2D1DeviceContext, d: &lens::Drop, a: f32) -> Result<()> {
    let looks = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    unsafe {
        let size = D2D_SIZE_U { width: d.w as u32, height: d.h as u32 };
        let picture = ctx.CreateBitmap(size, Some(d.pixels.as_ptr() as *const _), d.w as u32 * 4, &looks)?;
        let to = rect(d.left, d.top, d.left + d.w as f32, d.top + d.h as f32);
        ctx.DrawBitmap(&picture, Some(&to), a, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
    }
    Ok(())
}

/// The tabs' names as pictures, for the glass to bend: premultiplied BGRA, from the bar's corner,
/// once all plain and once all bright.
pub(super) struct Words {
    plain: Vec<u8>,
    bright: Vec<u8>,
    w: usize,
    h: usize,
    /// How many names there are.
    count: usize,
}

/// What a held pill keeps from one picture to the next: the names (and what they were made for),
/// and where its glass looks in the shapes it has taken.
#[derive(Default)]
pub(super) struct TabDrop {
    pub words: Option<([u32; 4], Words)>,
    maps: Vec<([u32; 5], lens::Map)>,
}

impl TabDrop {
    /// Let go: nothing is kept.
    pub fn rest(&mut self) {
        *self = TabDrop::default();
    }
}

impl Words {
    /// Has `draw` write on an empty picture of this size, plain and then (`true`) bright.
    pub fn new(ctx: &ID2D1DeviceContext, w: f32, h: f32, count: usize, draw: &dyn Fn(&ID2D1RenderTarget, bool) -> Result<()>) -> Result<Words> {
        use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapCacheOnLoad};
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
        let (w, h) = (w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32);
        let picture = |bright: bool| -> Result<Vec<u8>> {
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            unsafe {
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                let picture = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
                let looks = D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                let target = ctx.GetFactory()?.CreateWicBitmapRenderTarget(&picture, &looks)?;
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                target.BeginDraw();
                target.Clear(None);
                let drawn = draw(&target, bright);
                target.EndDraw(None, None)?;
                drawn?;
                picture.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
            }
            Ok(pixels)
        };
        Ok(Words { plain: picture(false)?, bright: picture(true)?, w: w as usize, h: h as usize, count })
    }

    /// The words at a point (from the bar's corner), over `base`.
    fn over(&self, base: [f32; 3], x: f32, y: f32, bright: bool) -> [f32; 3] {
        let (x, y) = (x - 0.5, y - 0.5);
        if !(x >= 0.0 && y >= 0.0) {
            return base;
        }
        let (x0, y0) = (x as usize, y as usize);
        if x0 + 1 >= self.w || y0 + 1 >= self.h {
            return base;
        }
        let pixels = if bright { &self.bright } else { &self.plain };
        let (at, row) = ((y0 * self.w + x0) * 4, self.w * 4);
        let four = [at, at + 4, at + row, at + row + 4];
        // (Most of the bar has no words on it.)
        if four.iter().all(|i| pixels[i + 3] == 0) {
            return base;
        }
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let parts = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let mut sum = [0.0f32; 4];
        for (i, part) in four.into_iter().zip(parts) {
            for (sum, v) in sum.iter_mut().zip(&pixels[i..i + 4]) {
                *sum += *v as f32 * (part / 255.0);
            }
        }
        std::array::from_fn(|c| base[c] * (1.0 - sum[3]) + sum[2 - c])
    }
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

    /// A knob with its middle at (`x`, `y`): white with a soft shadow, and `glass` of the way to a
    /// drop of clear glass over `under` (see [`lens`]). `half`: half its size at rest and as glass.
    fn knob(&self, at: (f32, f32), half: [(f32, f32); 2], k: f32, glass: f32, a: f32, under: &dyn Fn((f32, f32), (f32, f32)) -> [f32; 3]) -> Result<()> {
        if glass > 0.0 {
            let t = lift(glass);
            let half = (mix(half[0].0, half[1].0, t) * self.s, mix(half[0].1, half[1].1, t) * self.s);
            return self.drop(&lens::Lens { half, s: self.s, dark: self.dark, k, glass, body: [1.0; 4], milk: 0.08 }, at, a, under);
        }
        let (w, h) = (half[0].0 * self.s, half[0].1 * self.s);
        let r = rect(at.0 - w, at.1 - h, at.0 + w, at.1 + h);
        self.shadow(r, [(2.0, 1.4, 0.05), (1.0, 0.9, 0.09), (0.4, 0.4, 0.12)], a)?;
        self.fill(r, h, WHITE, a)
    }

    /// Draws a drop of glass with its middle at `at`.
    fn drop(&self, lens: &lens::Lens, at: (f32, f32), a: f32, under: &dyn Fn((f32, f32), (f32, f32)) -> [f32; 3]) -> Result<()> {
        lay(self.ctx, &lens.draw(at, &|p, q| lens::whole(under(p, q))), a)
    }

    /// The colour of the page, and of a group of rows on it.
    fn grounds(&self) -> ([f32; 3], [f32; 3]) {
        let page = plain(surface(self.dark).0);
        let g = self.ground();
        (page, lens::over(page, plain(g), g.a))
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

    /// The raised pill on the tab on show (`on`) in its `bar`.
    pub fn tab_pill(&self, on: D2D_RECT_F, a: f32) -> Result<()> {
        let g = 2.0 * self.s;
        let r = rect(on.left + g, on.top + g, on.right - g, on.bottom - g);
        self.fill(rect(r.left, r.top + self.s, r.right, r.bottom + self.s), 99.0 * self.s, rgba(0.0, 0.0, 0.0, 1.0), 0.10 * a)?;
        self.fill(r, 99.0 * self.s, if self.dark { rgba(1.0, 1.0, 1.0, 0.22) } else { WHITE }, a)
    }

    /// The same pill on its way to a drop of clear glass (`glass`), over the bar and the tabs'
    /// names (from `held`, where the one numbered `lit` is the bright one). `lag`: how far it
    /// still has to go, in tabs: it stretches on the way.
    ///
    /// It has to keep up with a fast screen while dragged, so only the drop is worked out, and
    /// where it looks is kept for each shape it takes: the shapes are a few steps apart.
    pub fn tab_drop(&self, on: D2D_RECT_F, bar: D2D_RECT_F, held: &mut TabDrop, lit: usize, glass: f32, lag: f32, a: f32) -> Result<()> {
        let TabDrop { words: Some((_, words)), maps } = held else { return Ok(()) };
        let s = self.s;
        let glass = (glass * 16.0).ceil().clamp(1.0, 16.0) / 16.0;
        let lag = (lag.min(1.0) * 8.0).round() / 8.0 * glass;
        let t = lift(glass);
        let half = ((on.right - on.left) / 2.0 + (9.0 * t - 2.0) * s, (on.bottom - on.top) / 2.0 + (7.2 * t - 2.0) * s);
        let half = ((half.0 * (1.0 + 0.14 * lag) * 2.0).round() / 2.0, (half.1 * (1.0 - 0.09 * lag) * 2.0).round() / 2.0);
        let (page, _) = self.grounds();
        let text = plain(self.pal.text);
        let fill = if self.dark { 0.09 } else { 0.065 };
        // (The pill's own colour goes under the words, so it's not the drop's to add.)
        let solid = if self.dark { 0.22 } else { 1.0 } * (1.0 - glass * 1.4).clamp(0.0, 1.0);
        let key = [half.0.to_bits(), half.1.to_bits(), glass.to_bits(), s.to_bits(), self.dark as u32];
        let at = match maps.iter().position(|m| m.0 == key) {
            Some(i) => i,
            None => {
                if maps.len() >= 24 {
                    maps.remove(0);
                }
                let lens = lens::Lens { half, s, dark: self.dark, k: (bar.bottom - bar.top) / (32.0 * s), glass, body: [0.0; 4], milk: 0.02 };
                maps.push((key, lens.map((0.0, 0.0))));
                maps.len() - 1
            }
        };
        // The bar: a capsule. (Most looks are into its straight part, which is quicker to tell.)
        let (left, top, right, bottom) = (bar.left, bar.top, bar.right, bar.bottom);
        let round = (bottom - top) / 2.0;
        let cover = |p: (f32, f32)| {
            if p.0 > left + round && p.0 < right - round { (round - (p.1 - (top + bottom) / 2.0).abs() + 0.5).clamp(0.0, 1.0) } else { lens::covers((left, top, right, bottom), round, p) }
        };
        let corner = (left.floor(), top.floor());
        let each = (right - left) / words.count.max(1) as f32;
        let middle = (((on.left + on.right) / 2.0).round(), ((on.top + on.bottom) / 2.0).round());
        // (The bar's own colour, worked out once: nearly every look is well inside it.)
        let inside = lens::over(page, text, fill);
        let drop = maps[at].1.paint(middle, &|p: (f32, f32), q: (f32, f32)| {
            let covered = cover(p);
            let on_bar = if covered >= 1.0 { inside } else { lens::over(page, text, fill * covered) };
            let name = ((q.0 - left) / each).floor();
            lens::whole(words.over(lens::over(on_bar, [1.0; 3], solid), q.0 - corner.0, q.1 - corner.1, name == lit as f32))
        });
        lay(self.ctx, &drop, a)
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
        let track = rect(ctl.right - SWITCH.0 * s, cy - SWITCH.1 / 2.0 * s, ctl.right, cy + SWITCH.1 / 2.0 * s);
        let (round, off, green) = (SWITCH.1 / 2.0 * s, if self.dark { 0.2 } else { 0.15 }, hex(if self.dark { 0x30C452 } else { 0x2FB350 }));
        self.fill(track, round, self.pal.text, off * a * (1.0 - t))?;
        self.fill(track, round, green, a * t)?;
        // On its way across, the knob is clear glass, like while it's held.
        let glass = held.max((4.0 * t * (1.0 - t)).clamp(0.0, 1.0));
        let x = track.left + (SWITCH_FROM + SWITCH_TRAVEL * t) * s;
        let (_, card) = self.grounds();
        let colour = lens::over(lens::over(card, plain(self.pal.text), off * (1.0 - t)), plain(green), t);
        let under = |p: (f32, f32), _: (f32, f32)| lens::over(card, colour, lens::covers((track.left, track.top, track.right, track.bottom), round, p));
        // (The real one's measures, 28 tall there: 37 by 24 at rest, 58 by 38 as glass.)
        self.knob((x, cy), [(15.9, 10.3), (24.9, 16.4)], SWITCH.1 / 28.0, glass, a, &under)
    }

    /// A slider from `x0` to `x1`, `at` of the way along.
    pub fn slider(&self, x0: f32, x1: f32, cy: f32, at: f32, held: f32, a: f32) -> Result<()> {
        let s = self.s;
        let x = mix(x0, x1, at);
        let (top, bottom, off) = (cy - 2.0 * s, cy + 2.0 * s, if self.dark { 0.2 } else { 0.14 });
        self.fill(rect(x0, top, x1, bottom), 2.0 * s, self.pal.text, off * a)?;
        self.fill(rect(x0, top, x, bottom), 2.0 * s, self.pal.accent, a)?;
        let (_, card) = self.grounds();
        let (line, done) = (lens::over(card, plain(self.pal.text), off), plain(self.pal.accent));
        let under = |p: (f32, f32), _: (f32, f32)| {
            let base = lens::over(card, line, lens::covers((x0, top, x1, bottom), 2.0 * s, p));
            lens::over(base, done, lens::covers((x0, top, x, bottom), 2.0 * s, p))
        };
        self.knob((x, cy), [(12.5, 8.5), (21.0, 13.9)], 0.74, held, a, &under)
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
            "acrylic" => (hex(0x35303A), 0.84),
            "mica" => (hex(0x2E2E36), 1.0),
            "black" => (hex(0x000000), 1.0),
            _ => (hex(0x2B2A2E), 0.62),
        };
        self.fill(dock, app * 0.6, body, solid * a)?;
        if kind == "liquid" {
            self.line(dock, app * 0.6, s, WHITE, 0.9 * a)?;
        }
        for i in 0..4 {
            let left = x + (wide - 4.0 * app - 3.0 * gap) / 2.0 + i as f32 * (app + gap);
            self.fill(rect(left, dock.top + pad, left + app, dock.top + pad + app), app * 0.28, WHITE, 0.93 * a)?;
        }
        outline()
    }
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
    Acrylic,
    Mica,
    Solid,
}

impl Look {
    pub fn of(kind: &str) -> Look {
        match kind {
            "liquid" => Look::Liquid,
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
        Look::Liquid | Look::Solid => 0,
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
                    Look::Glass => 0.3 * (0.5 + facing / 2.0),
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

