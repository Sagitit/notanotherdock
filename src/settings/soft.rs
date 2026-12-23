//! How the settings window draws its pieces while the dock is liquid glass: round window
//! buttons, a segmented bar for the tabs, rows in rounded groups, and softer switches, sliders
//! and boxes. The other glass types keep the Windows 11 look (drawn in `settings.rs`).

use super::*;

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

    /// A white knob with a soft shadow. Held (`glass` 1), it swells into a clear drop of glass
    /// and what's under it shows through.
    fn knob(&self, x: f32, y: f32, w: f32, h: f32, glass: f32, a: f32) -> Result<()> {
        let (w, h) = (w * (1.0 + 0.3 * glass), h * (1.0 + 0.4 * glass));
        let r = rect(x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0);
        for (grow, down, dim) in [(2.0, 1.4, 0.05), (1.0, 0.9, 0.09), (0.4, 0.4, 0.12)] {
            let g = grow * self.s;
            let d = down * self.s;
            self.fill(rect(r.left - g, r.top - g + d, r.right + g, r.bottom + g + d), h, rgba(0.0, 0.0, 0.0, 1.0), dim * a * (1.0 - 0.6 * glass))?;
        }
        self.fill(r, h, WHITE, a * mix(1.0, 0.34, glass))?;
        if glass > 0.0 {
            self.line(r, h, 1.6 * self.s, WHITE, 0.95 * glass * a)?;
        }
        Ok(())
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

    /// The bar the tabs sit in, with the one on show raised.
    pub fn tabs(&self, bar: D2D_RECT_F, on: D2D_RECT_F, a: f32) -> Result<()> {
        let s = self.s;
        self.fill(bar, 99.0 * s, self.pal.text, if self.dark { 0.09 } else { 0.065 } * a)?;
        let on = rect(on.left + 2.0 * s, on.top + 2.0 * s, on.right - 2.0 * s, on.bottom - 2.0 * s);
        self.fill(rect(on.left, on.top + s, on.right, on.bottom + s), 99.0 * s, rgba(0.0, 0.0, 0.0, 1.0), 0.10 * a)?;
        self.fill(on, 99.0 * s, if self.dark { rgba(1.0, 1.0, 1.0, 0.22) } else { WHITE }, a)
    }

    /// A row's part of its group's background (`first` and `last` of the group have its round
    /// corners).
    pub fn row(&self, card: D2D_RECT_F, first: bool, last: bool, lit: f32, a: f32) -> Result<()> {
        let s = self.s;
        let out = 2.0 * GROUP_ROUND * s;
        let whole = rect(card.left, if first { card.top } else { card.top - out }, card.right, if last { card.bottom } else { card.bottom + out });
        unsafe { self.ctx.PushAxisAlignedClip(&card, D2D1_ANTIALIAS_MODE_ALIASED) };
        let ground = if self.dark { rgba(1.0, 1.0, 1.0, 0.06) } else { rgba(0.0, 0.0, 0.04, 0.045) };
        let done = self.fill(whole, GROUP_ROUND * s, ground, a).and_then(|_| if lit > 0.0 { self.fill(whole, GROUP_ROUND * s, self.pal.text, 0.05 * lit * a) } else { Ok(()) });
        unsafe { self.ctx.PopAxisAlignedClip() };
        done
    }

    /// A switch in `ctl`, `t` of the way from off to on (`held`: how far its knob has swollen).
    pub fn switch(&self, ctl: D2D_RECT_F, t: f32, held: f32, a: f32) -> Result<()> {
        let s = self.s;
        let cy = (ctl.top + ctl.bottom) / 2.0;
        let track = rect(ctl.right - 44.0 * s, cy - 12.0 * s, ctl.right, cy + 12.0 * s);
        self.fill(track, 12.0 * s, self.pal.text, if self.dark { 0.2 } else { 0.15 } * a * (1.0 - t))?;
        self.fill(track, 12.0 * s, hex(if self.dark { 0x30C452 } else { 0x2FB350 }), a * t)?;
        // On its way across, the knob is clear glass, like while it's held.
        let glass = held.max((4.0 * t * (1.0 - t)).clamp(0.0, 1.0));
        self.knob(mix(track.left + 15.0 * s, track.right - 15.0 * s, t), cy, 26.0 * s, 20.0 * s, glass, a)
    }

    /// A slider from `x0` to `x1`, `at` of the way along.
    pub fn slider(&self, x0: f32, x1: f32, cy: f32, at: f32, held: f32, a: f32) -> Result<()> {
        let s = self.s;
        let x = mix(x0, x1, at);
        self.fill(rect(x0, cy - 2.0 * s, x1, cy + 2.0 * s), 2.0 * s, self.pal.text, if self.dark { 0.2 } else { 0.14 } * a)?;
        self.fill(rect(x0, cy - 2.0 * s, x, cy + 2.0 * s), 2.0 * s, self.pal.accent, a)?;
        self.knob(x, cy, 25.0 * s, 17.0 * s, held, a)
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

    /// A small picture of glass type `kind`: a dock over a wallpaper.
    pub fn glass_picture(&self, kind: &str, r: D2D_RECT_F, on: bool, lit: f32, held: bool, a: f32) -> Result<()> {
        let s = self.s;
        let g = if held { -1.5 * s } else { 0.0 };
        let r = rect(r.left - g, r.top - g, r.right + g, r.bottom + g);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let round = 10.0 * s;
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
            let look = D2D1_BRUSH_PROPERTIES { opacity: a, transform: windows::Foundation::Numerics::Matrix3x2::identity() };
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
        self.line(r, round, s.max(1.0), self.pal.text, (0.08 + 0.1 * lit) * a)?;
        if on {
            let o = 4.5 * s;
            self.line(rect(r.left - o, r.top - o, r.right + o, r.bottom + o), round + o, 3.0 * s, self.pal.accent, a)?;
        }
        Ok(())
    }
}

#[test]
fn window_buttons_sit_apart_in_the_corner() {
    let [min, max, close] = [0, 1, 2].map(|i| caption_rect(i, 1.0));
    assert!(close.right <= min.left && min.right <= max.left && max.right < NAV_W);
}
