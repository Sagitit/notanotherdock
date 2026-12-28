//! GPU drawing: the Windows Composition (Visual Layer) setup that WinUI itself is built on,
//! plus Direct2D/DirectWrite for putting icon pixels and label text onto composition surfaces.

use std::mem::ManuallyDrop;
use std::rc::Rc;
use windows::Foundation::Numerics::*;
use windows::Foundation::{Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::System::DispatcherQueueController;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::*;
use windows::core::*;

/// The graphics engine, created once and shared by every dock window (one per display).
pub struct Engine {
    compositor: Compositor,
    device: CompositionGraphicsDevice,
    /// The drawing device under `device` (checked for a driver reset: see `lost`).
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    dwrite: IDWriteFactory,
    _queue: DispatcherQueueController,
}

/// One dock window's view onto the shared engine.
pub struct Gfx {
    pub compositor: Compositor,
    pub root: ContainerVisual,
    pub hwnd: HWND,
    pub(crate) engine: Rc<Engine>,
    outer: ContainerVisual,
    _target: DesktopWindowTarget,
}

impl Engine {
    pub fn new() -> Result<Rc<Engine>> {
        unsafe {
            // WinRT activation factories are cached for the process. Keep one
            // apartment alive for that same lifetime, including the gap between
            // the installer thread exiting and the main UI starting.
            static COM: std::sync::OnceLock<HRESULT> = std::sync::OnceLock::new();
            COM.get_or_init(|| windows::Win32::System::Com::CoIncrementMTAUsage()
                .map_or_else(|error| error.code(), |_| S_OK)).ok()?;
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?;
            let compositor = Compositor::new()?;
            let d3d = create_d3d_device()?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = d2d_factory.CreateDevice(&dxgi)?;
            let interop: ICompositorInterop = compositor.cast()?;
            let device = interop.CreateGraphicsDevice(&d2d_device)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Rc::new(Engine { compositor, device, d3d, d2d: d2d_device, dwrite, _queue: queue }))
        }
    }

    /// Why the drawing device stopped working, if it has (a display driver reset).
    pub fn lost(&self) -> Option<Error> {
        unsafe { self.d3d.GetDeviceRemovedReason().err() }
    }
}

thread_local! {
    /// What is being drawn belongs to a mirrored window.
    static MIRRORED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Which edge a window counts its mouse and client coordinates from.
pub fn lay_out(hwnd: HWND, mirrored: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYOUTRTL};
    unsafe {
        let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let bit = WS_EX_LAYOUTRTL.0 as isize;
        let want = if mirrored { now | bit } else { now & !bit };
        if want != now {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
    }
}

fn turn(outer: &ContainerVisual, mirrored: bool) -> Result<()> {
    outer.SetRelativeOffsetAdjustment(v3(if mirrored { 1.0 } else { 0.0 }, 0.0, 0.0))?;
    outer.SetScale(v3(if mirrored { -1.0 } else { 1.0 }, 1.0, 1.0))
}

thread_local! {
    /// Every window drawn by `Gfx`, to turn when the language changes while it's up.
    static WINDOWS_MADE: std::cell::RefCell<Vec<(isize, ContainerVisual)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The language changed: the windows that are already up change sides to match.
/// (A side dock puts itself back when it's rebuilt.)
pub fn language_changed() {
    crate::lens::stale();
    WINDOWS_MADE.with_borrow(|all| {
        for (hwnd, outer) in all {
            let hwnd = HWND(*hwnd as *mut _);
            lay_out(hwnd, crate::lang::rtl());
            let _ = turn(outer, crate::lang::rtl());
        }
    });
}

pub fn is_mirrored(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_LAYOUTRTL};
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_LAYOUTRTL.0 as isize != 0 }
}

/// Where the top left of what's drawn in a borderless window is on the screen, before any
/// mirroring: the point places are counted from by `GetCursorPos` arithmetic.
pub fn origin(hwnd: HWND) -> POINT {
    let mut w = RECT::default();
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut w) };
    POINT { x: w.left, y: w.top }
}

/// Where `x`, counted the window's own way, is on the screen (a mirrored window counts from its
/// right edge); `window` is where the window is.
pub fn screen_x(hwnd: HWND, window: &RECT, x: i32) -> i32 {
    if is_mirrored(hwnd) { window.right - x } else { window.left + x }
}

/// The other way: where on the window (counted its own way) the screen's `x` is.
pub fn local_x(hwnd: HWND, window: &RECT, x: i32) -> i32 {
    if is_mirrored(hwnd) { window.right - x } else { x - window.left }
}

/// While this is kept, drawing is for a picture that is used as it is, never mirrored (an icon).
pub struct Plain(bool);

impl Plain {
    /// For a picture that's turned over afterwards in Arabic: its words are drawn turned.
    pub fn as_the_language() -> Plain {
        Plain(MIRRORED.replace(crate::lang::rtl()))
    }

    pub fn new() -> Plain {
        Plain(MIRRORED.replace(false))
    }
}

impl Drop for Plain {
    fn drop(&mut self) {
        MIRRORED.set(self.0);
    }
}

/// `draw` with everything flipped left to right about `middle`, when the window is mirrored:
/// what it draws then reads the right way round, in its mirrored place.
pub fn righted<T>(ctx: &ID2D1DeviceContext, middle: f32, draw: impl FnOnce() -> T) -> T {
    if !MIRRORED.get() {
        return draw();
    }
    let mut was = Matrix3x2::default();
    unsafe {
        ctx.GetTransform(&mut was);
        // (flip, then what was set.)
        ctx.SetTransform(&Matrix3x2 { M11: -was.M11, M12: -was.M12, M21: was.M21, M22: was.M22, M31: 2.0 * middle * was.M11 + was.M31, M32: 2.0 * middle * was.M12 + was.M32 });
    }
    // (What `draw` itself draws is flipped with it: not again.)
    MIRRORED.set(false);
    let drawn = draw();
    MIRRORED.set(true);
    unsafe { ctx.SetTransform(&was) };
    drawn
}

/// A line without a letter that reads from the right is kept in its own order ("24 px").
fn in_order(text: &[u16]) -> std::borrow::Cow<'_, [u16]> {
    let right_to_left = text.iter().any(|&c| matches!(c, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF));
    if right_to_left || !text.iter().any(|&c| (0x30..=0x39).contains(&c)) || !crate::lang::rtl() {
        return text.into();
    }
    std::iter::once(0x200E).chain(text.iter().copied()).collect::<Vec<_>>().into()
}

/// Text and pictures that stay the right way round in a mirrored window.
pub trait Upright {
    fn say<B: windows::core::Param<ID2D1Brush>>(&self, text: &[u16], format: &IDWriteTextFormat, rect: *const D2D_RECT_F, brush: B, options: D2D1_DRAW_TEXT_OPTIONS, measuring: DWRITE_MEASURING_MODE);
    fn say_layout<B: windows::core::Param<ID2D1Brush>>(&self, at: D2D_POINT_2F, layout: &IDWriteTextLayout, brush: B, options: D2D1_DRAW_TEXT_OPTIONS);
    fn show_bitmap(&self, bitmap: &ID2D1Bitmap, to: Option<*const D2D_RECT_F>, opacity: f32, interpolation: D2D1_INTERPOLATION_MODE, from: Option<*const D2D_RECT_F>);
}

impl Upright for ID2D1DeviceContext {
    fn say<B: windows::core::Param<ID2D1Brush>>(&self, text: &[u16], format: &IDWriteTextFormat, rect: *const D2D_RECT_F, brush: B, options: D2D1_DRAW_TEXT_OPTIONS, measuring: DWRITE_MEASURING_MODE) {
        let r = unsafe { *rect };
        righted(self, (r.left + r.right) / 2.0, || unsafe { self.DrawText(&in_order(text), format, rect, brush, options, measuring) })
    }

    fn say_layout<B: windows::core::Param<ID2D1Brush>>(&self, at: D2D_POINT_2F, layout: &IDWriteTextLayout, brush: B, options: D2D1_DRAW_TEXT_OPTIONS) {
        let middle = at.x + unsafe { layout.GetMaxWidth() } / 2.0;
        righted(self, middle, || unsafe { self.DrawTextLayout(at, layout, brush, options) })
    }

    fn show_bitmap(&self, bitmap: &ID2D1Bitmap, to: Option<*const D2D_RECT_F>, opacity: f32, interpolation: D2D1_INTERPOLATION_MODE, from: Option<*const D2D_RECT_F>) {
        let draw = || unsafe { self.DrawBitmap(bitmap, to, opacity, interpolation, from, None) };
        // (With no place given it's a whole picture over a whole picture: as it is.)
        match to {
            Some(r) => righted(self, unsafe { ((*r).left + (*r).right) / 2.0 }, draw),
            None => draw(),
        }
    }
}

/// Text formats that read the way the language does.
pub trait Formats {
    #[allow(clippy::too_many_arguments)]
    unsafe fn text_layout(&self, text: &[u16], format: &IDWriteTextFormat, width: f32, height: f32) -> Result<IDWriteTextLayout>;
    unsafe fn text_format<F: windows::core::Param<IDWriteFontCollection>>(&self, family: PCWSTR, collection: F, weight: DWRITE_FONT_WEIGHT, style: DWRITE_FONT_STYLE, stretch: DWRITE_FONT_STRETCH, size: f32, locale: PCWSTR) -> Result<IDWriteTextFormat>;
}

impl Formats for IDWriteFactory {
    unsafe fn text_layout(&self, text: &[u16], format: &IDWriteTextFormat, width: f32, height: f32) -> Result<IDWriteTextLayout> {
        unsafe { self.CreateTextLayout(&in_order(text), format, width, height) }
    }

    unsafe fn text_format<F: windows::core::Param<IDWriteFontCollection>>(&self, family: PCWSTR, collection: F, weight: DWRITE_FONT_WEIGHT, style: DWRITE_FONT_STYLE, stretch: DWRITE_FONT_STRETCH, size: f32, locale: PCWSTR) -> Result<IDWriteTextFormat> {
        unsafe {
            let format = self.CreateTextFormat(family, collection, weight, style, stretch, size, locale)?;
            if crate::lang::rtl() {
                format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            Ok(format)
        }
    }
}

/// Starts drawing onto a surface (every surface is drawn through here, so a lost graphics
/// device is noticed and the dock can restart itself: see `health`).
pub fn begin_draw(interop: &ICompositionDrawingSurfaceInterop, off: &mut POINT, mirrored: bool) -> Result<(ID2D1DeviceContext, Drawing)> {
    begin_draw_part(interop, None, off, mirrored)
}

/// [`begin_draw`] on `part` of the surface only (`None`: all of it); the rest stays as it was.
pub fn begin_draw_part(interop: &ICompositionDrawingSurfaceInterop, part: Option<&RECT>, off: &mut POINT, mirrored: bool) -> Result<(ID2D1DeviceContext, Drawing)> {
    MIRRORED.set(mirrored);
    match unsafe { interop.BeginDraw(part.map(|p| p as *const RECT), off) } {
        Ok(ctx) => Ok((ctx, Drawing(Some(interop.clone())))),
        Err(e) => {
            crate::health::draw_failed(&e);
            Err(e)
        }
    }
}

/// A draw in progress on a surface. `end` finishes it; if drawing stops early on an error,
/// dropping it finishes it anyway: a draw left open blocks every later draw on the device.
pub struct Drawing(Option<ICompositionDrawingSurfaceInterop>);

impl Drawing {
    pub fn end(mut self) -> Result<()> {
        match self.0.take() {
            Some(i) => unsafe { i.EndDraw() },
            None => Ok(()),
        }
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        if let Some(i) = self.0.take() {
            unsafe {
                let _ = i.EndDraw();
            }
        }
    }
}

pub fn color(c: (u8, u8, u8, u8)) -> Color {
    Color { A: c.3, R: c.0, G: c.1, B: c.2 }
}

pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: z }
}

pub fn ms(ms: u32) -> TimeSpan {
    TimeSpan { Duration: ms as i64 * 10_000 }
}

/// `v` kept between `lo` and `hi`, like `clamp`, but never a crash: when there's less room
/// than that (a panel wider than a small or highly scaled screen), it goes to `lo`.
pub fn fit<T: PartialOrd>(v: T, lo: T, hi: T) -> T {
    if hi < lo || v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// How long one background takes to become another.
pub const CROSS_FADE_MS: u32 = 340;

impl Gfx {
    /// Lays the window out from right to left (or back): what is in it is mirrored, and Windows
    /// counts the mouse and its client coordinates from the right edge to match. Text and
    /// pictures are drawn flipped about their own middles (see `Upright`), so they read right.
    pub fn set_mirrored(&self, mirrored: bool) -> Result<()> {
        lay_out(self.hwnd, mirrored);
        turn(&self.outer, mirrored)
    }

    /// For a window that shows the screen's own pictures at the screen's own places (a
    /// minimizing window, a window's preview): it stays as it is in every language.
    pub fn never_mirrored(&self) {
        WINDOWS_MADE.with_borrow_mut(|all| all.retain(|w| w.0 != self.hwnd.0 as isize));
        let _ = self.set_mirrored(false);
    }

    pub fn mirrored(&self) -> bool {
        is_mirrored(self.hwnd)
    }

    pub fn orient_dock(&self, matrix: windows::Foundation::Numerics::Matrix4x4) -> Result<()> {
        // Keep the auto-hide and drift animations in dock coordinates.
        self.contain()?.SetTransformMatrix(matrix)
    }
    /// Holds what's drawn to the window's bottom (`along` = (0, 1)) or right edge ((1, 0)),
    /// `extent` being the window's size that way. Windows resizes a window at once but shows
    /// what we draw for it later: held like this, nothing moves on screen in between.
    pub fn anchor(&self, along: (f32, f32), extent: f32) -> Result<()> {
        let frame = self.contain()?;
        frame.SetRelativeOffsetAdjustment(v3(along.0, along.1, 0.0))?;
        frame.SetOffset(v3(-along.0 * extent, -along.1 * extent, 0.0))
    }
    /// The container around `root` (made the first time).
    pub fn contain(&self) -> Result<ContainerVisual> {
        if let Ok(parent) = self.root.Parent()
            && parent != self.outer
        {
            return Ok(parent);
        }
        let frame = self.compositor.CreateContainerVisual()?;
        frame.SetRelativeSizeAdjustment(v2(1.,1.))?;
        self.outer.Children()?.Remove(&self.root)?;
        self.outer.Children()?.InsertAtTop(&frame)?;
        frame.Children()?.InsertAtTop(&self.root)?;
        Ok(frame)
    }
    pub fn new_icon_context(&self) -> Result<ID2D1DeviceContext> {
        unsafe { self.engine.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }
    }
    pub fn new(engine: &Rc<Engine>, hwnd: HWND) -> Result<Gfx> {
        unsafe {
            let compositor = engine.compositor.clone();
            let desktop: ICompositorDesktopInterop = compositor.cast()?;
            let target = desktop.CreateDesktopWindowTarget(hwnd, true)?;
            let root = compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            // `outer` is only ever mirrored (the root slides and scales by itself).
            let outer = compositor.CreateContainerVisual()?;
            outer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            outer.Children()?.InsertAtTop(&root)?;
            target.SetRoot(&outer)?;
            let gfx = Gfx { compositor, root, hwnd, engine: engine.clone(), outer, _target: target };
            gfx.set_mirrored(crate::lang::rtl())?;
            WINDOWS_MADE.with_borrow_mut(|all| {
                all.retain(|w| windows::Win32::UI::WindowsAndMessaging::IsWindow(HWND(w.0 as *mut _)).as_bool() && w.0 != hwnd.0 as isize);
                all.push((hwnd.0 as isize, gfx.outer.clone()));
            });
            Ok(gfx)
        }
    }

    /// Implicit animations: whenever one of these properties is set, the compositor glides
    /// to the new value on its own thread. No timers or per-frame work in the app.
    pub fn implicit_animations(&self, duration_ms: u32) -> Result<ImplicitAnimationCollection> {
        let c = &self.compositor;
        let coll = c.CreateImplicitAnimationCollection()?;
        if duration_ms == 0 {
            return Ok(coll);
        }
        let ease = c.CreateCubicBezierEasingFunction(v2(0.2, 0.8), v2(0.25, 1.0))?;
        let fin = HSTRING::from("this.FinalValue");
        for (prop, kind) in [("Offset", 3), ("Scale", 3), ("Size", 2), ("Opacity", 1)] {
            let anim: CompositionAnimation = match kind {
                3 => {
                    let a = c.CreateVector3KeyFrameAnimation()?;
                    a.InsertExpressionKeyFrameWithEasingFunction(1.0, &fin, &ease)?;
                    a.SetDuration(ms(duration_ms))?;
                    a.cast()?
                }
                2 => {
                    let a = c.CreateVector2KeyFrameAnimation()?;
                    a.InsertExpressionKeyFrameWithEasingFunction(1.0, &fin, &ease)?;
                    a.SetDuration(ms(duration_ms))?;
                    a.cast()?
                }
                _ => {
                    let a = c.CreateScalarKeyFrameAnimation()?;
                    a.InsertExpressionKeyFrameWithEasingFunction(1.0, &fin, &ease)?;
                    a.SetDuration(ms(duration_ms))?;
                    a.cast()?
                }
            };
            anim.SetTarget(&HSTRING::from(prop))?;
            coll.Insert(&HSTRING::from(prop), &anim)?;
        }
        Ok(coll)
    }

    /// `old` gives way to `new`, both in the same place. The new comes in first and the old goes
    /// last, so there's never less of the two than of one of them.
    pub fn cross_fade(&self, old: &Visual, new: &[&Visual]) -> Result<()> {
        let c = &self.compositor;
        let ease = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.4, 1.0))?;
        let fade = |from: f32, to: f32, wait: f32, until: f32| -> Result<ScalarKeyFrameAnimation> {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from)?;
            if wait > 0.0 {
                a.InsertKeyFrame(wait, from)?;
            }
            a.InsertKeyFrameWithEasingFunction(until, to, &ease)?;
            if until < 1.0 {
                a.InsertKeyFrame(1.0, to)?;
            }
            a.SetDuration(ms(CROSS_FADE_MS))?;
            Ok(a)
        };
        let come = fade(0.0, 1.0, 0.0, 0.7)?;
        for v in new {
            v.StartAnimation(h!("Opacity"), &come)?;
        }
        old.StartAnimation(h!("Opacity"), &fade(1.0, 0.0, 0.3, 1.0)?)
    }

    pub fn engine(&self) -> Rc<Engine> {
        self.engine.clone()
    }

    /// The text engine, for windows that draw their own text (the settings window).
    pub fn dwrite(&self) -> IDWriteFactory {
        self.engine.dwrite.clone()
    }

    /// Draws the titles in the window-preview panel, each centred along the top of its window's
    /// tile. (The panel, the highlight behind the window pointed at and its × are composition
    /// visuals; the live pictures are laid on top by Windows.)
    pub fn draw_preview_titles(&self, surface: &CompositionDrawingSurface, w: f32, h: f32, s: f32, tiles: &[CardTile], white: bool) -> Result<()> {
        // WinUI type ramp: "Caption"/"Body" in Segoe UI Variable.
        let (title_pt, title_bold) = crate::preview::title_style();
        self.draw_preview_part(surface, (w.ceil() as i32, h.ceil() as i32), |ctx, (ox, oy)| unsafe {
            let format = self.preview_text(w!("Segoe UI Variable Text"), title_pt * s, if title_bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL })?;
            let ellipsis = self.engine.dwrite.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &ellipsis)?;
            let ink = preview_ink(crate::settings::popup_dark(), white);
            let text = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a: 1.0 }, None)?;
            for t in tiles {
                let [l, _, r, _] = t.rect;
                // Same gap on both sides (room for the × on the right), so the title stays
                // centred and doesn't shift when the × appears.
                let side = r - t.close[0] + 4.0 * s;
                let wide: Vec<u16> = t.title.encode_utf16().collect();
                ctx.say(
                    &wide,
                    &format,
                    // A pixel up: the line box has more room under the letters than over them.
                    &D2D_RECT_F { left: ox + l + side, top: oy + t.close[1] - s, right: ox + r - side, bottom: oy + t.close[3] - s },
                    &text,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            Ok(())
        })
    }

    /// Draws a window preview's × button (`preview_close_px` big): plain, or on Windows 11's
    /// caption close button `red`. `soft`: round, as it sits on the soft look's highlight.
    pub fn draw_preview_close(&self, surface: &CompositionDrawingSurface, s: f32, red: bool, soft: bool) -> Result<()> {
        let px = preview_close_px(s);
        self.draw_preview_part(surface, (px, px), |ctx, (ox, oy)| unsafe {
            let brush = |r: f32, g: f32, b: f32, a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None);
            let rect = D2D_RECT_F { left: ox, top: oy, right: ox + px as f32, bottom: oy + px as f32 };
            if soft {
                let dot = D2D_RECT_F { left: rect.left + 3.0 * s, top: rect.top + 3.0 * s, right: rect.right - 3.0 * s, bottom: rect.bottom - 3.0 * s };
                let round = (dot.right - dot.left) / 2.0;
                let fill = if red { brush(1.0, 0.231, 0.188, 1.0)? } else { brush(1.0, 1.0, 1.0, 0.24)? };
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: dot, radiusX: round, radiusY: round }, &fill);
                return crate::symbols::draw(ctx, crate::symbols::Symbol::Close, dot, 11.0 * s, &brush(1.0, 1.0, 1.0, 1.0)?.cast()?);
            }
            if red {
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: 4.0 * s, radiusY: 4.0 * s }, &brush(0.769, 0.169, 0.110, 1.0)?);
            }
            let format = self.preview_text(w!("Segoe Fluent Icons"), 10.0 * s, DWRITE_FONT_WEIGHT_NORMAL)?;
            let ink = preview_ink(crate::settings::popup_dark(), red);
            let glyph: Vec<u16> = "\u{E8BB}".encode_utf16().collect();
            ctx.say(&glyph, &format, &rect, &brush(ink, ink, ink, if red { 1.0 } else { 0.786 })?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
            Ok(())
        })
    }

    /// One line of text, centred both ways.
    fn preview_text(&self, family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
        unsafe {
            let f = self.engine.dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            Ok(f)
        }
    }

    /// Makes `surface` `size` big and draws on it from empty; `draw` gets where its corner is.
    fn draw_preview_part(&self, surface: &CompositionDrawingSurface, size: (i32, i32), draw: impl FnOnce(&ID2D1DeviceContext, (f32, f32)) -> Result<()>) -> Result<()> {
        unsafe {
            surface.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = draw(&ctx, (off.x as f32, off.y as f32));
            drawing.end()?;
            result
        }
    }

    /// A plain picture (premultiplied BGRA pixels), e.g. a saved snapshot of a window.
    pub fn image_surface(&self, pixels: &[u8], w: u32, h: u32) -> Result<CompositionDrawingSurface> {
        if !valid_bgra(pixels, w, h) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let surface = self.new_surface(w as f32, h as f32)?;
        self.draw_pixels(&surface, pixels, w, h)?;
        Ok(surface)
    }

    /// Draws a picture (top-down, premultiplied BGRA) over a surface of the same size: whatever
    /// shows that surface shows the new picture straight away, mid-animation too.
    pub fn draw_pixels(&self, surface: &CompositionDrawingSurface, pixels: &[u8], w: u32, h: u32) -> Result<()> {
        if !valid_bgra(pixels, w, h) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            if let Ok(bmp) = ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr() as *const _), w * 4, &props) {
                let (x, y) = (off.x as f32, off.y as f32);
                // Clear first: a redraw must not leave the old picture in the see-through corners.
                let r = D2D_RECT_F { left: x, top: y, right: x + w as f32, bottom: y + h as f32 };
                ctx.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED);
                ctx.Clear(None);
                ctx.PopAxisAlignedClip();
                ctx.show_bitmap(&bmp, Some(&D2D_RECT_F { left: x, top: y, right: x + w as f32, bottom: y + h as f32 }), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None);
            }
            drawing.end()?;
        }
        Ok(())
    }

    /// A rounded rectangle of any size, with smooth corners: a small picture of one drawn by
    /// Direct2D (anti-aliased), stretched by a nine-grid so only its straight middle grows.
    /// Filled white (for masks), or just its outline in `stroke` (width, colour) for a border.
    /// Windows' own rounded clips and shapes come out jagged in the dock, so the glass uses this.
    pub fn rounded_brush(&self, radius: f32, stroke: Option<(f32, Color)>) -> Result<CompositionNineGridBrush> {
        self.rounded_inside(radius, 0.0, stroke)
    }

    /// `rounded_brush`, in from the edge by `gap` (whole) pixels all round.
    pub fn rounded_inside(&self, radius: f32, gap: f32, stroke: Option<(f32, Color)>) -> Result<CompositionNineGridBrush> {
        self.rounded_shape(radius, gap, stroke, 0.0)
    }

    /// The filled one, fading out over the last `fade` px at its top and foot.
    pub fn rounded_fading(&self, radius: f32, gap: f32, fade: f32) -> Result<CompositionNineGridBrush> {
        self.rounded_shape(radius, gap, None, fade)
    }

    fn rounded_shape(&self, radius: f32, gap: f32, stroke: Option<(f32, Color)>, fade: f32) -> Result<CompositionNineGridBrush> {
        let k = gap + radius.ceil().max(fade).max(1.0) + 1.0;
        let px = 2.0 * k + 1.0;
        let surface = self.new_surface(px, px)?;
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let (x, y) = (off.x as f32, off.y as f32);
            ctx.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + px, bottom: y + px }, D2D1_ANTIALIAS_MODE_ALIASED);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = (|| -> Result<()> {
                match stroke {
                    None => {
                        let white = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
                        let rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + gap, top: y + gap, right: x + px - gap, bottom: y + px - gap }, radiusX: radius, radiusY: radius };
                        if fade > 0.0 {
                            let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } };
                            let part = fade / (px - 2.0 * gap);
                            let plain: ID2D1RenderTarget = ctx.cast()?;
                            let stops = plain.CreateGradientStopCollection(&[stop(0.0, 0.0), stop(part, 1.0), stop(1.0 - part, 1.0), stop(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                            let down = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x, y: y + gap }, endPoint: D2D_POINT_2F { x, y: y + px - gap } };
                            ctx.FillRoundedRectangle(&rect, &ctx.CreateLinearGradientBrush(&down, None, &stops)?);
                        } else {
                            ctx.FillRoundedRectangle(&rect, &white);
                        }
                    }
                    Some((w, col)) => {
                        let c = D2D1_COLOR_F { r: col.R as f32 / 255.0, g: col.G as f32 / 255.0, b: col.B as f32 / 255.0, a: col.A as f32 / 255.0 };
                        let b = ctx.CreateSolidColorBrush(&c, None)?;
                        let h = w / 2.0;
                        let rect = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x + h, top: y + h, right: x + px - h, bottom: y + px - h }, radiusX: (radius - h).max(0.0), radiusY: (radius - h).max(0.0) };
                        ctx.DrawRoundedRectangle(&rect, &b, w, None);
                    }
                }
                Ok(())
            })();
            ctx.PopAxisAlignedClip();
            drawing.end()?;
            result?;
        }
        let c = &self.compositor;
        let source = c.CreateSurfaceBrushWithSurface(&surface)?;
        source.SetStretch(CompositionStretch::Fill)?;
        let nine = c.CreateNineGridBrush()?;
        nine.SetSource(&source)?;
        nine.SetInsets(k)?;
        Ok(nine)
    }

    pub fn new_surface(&self, w: f32, h: f32) -> Result<CompositionDrawingSurface> {
        self.engine.device.CreateDrawingSurface(
            Size { Width: w.max(1.0), Height: h.max(1.0) },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    }

    /// A surface that may be far bigger than what's ever drawn of it: Windows keeps only that.
    pub fn new_virtual_surface(&self, size: windows::Graphics::SizeInt32) -> Result<CompositionVirtualDrawingSurface> {
        self.engine.device.CreateVirtualDrawingSurface(size, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
    }

    /// Draws an icon (premultiplied BGRA pixels) into a square surface of `px` pixels,
    /// either as-is or on a uniform tile so every app has the same outline.
    pub fn icon_surface(&self, pixels: &[u8], w: u32, h: u32, px: f32, shape: IconShape, tile: Option<(u8, u8, u8, u8)>, style: IconStyle, tint: IconTint) -> Result<CompositionDrawingSurface> {
        if shape != IconShape::Original && style != IconStyle::Freeform {
            if let Some(art) = IconArt::new(pixels, w, h) {
                return self.tiled_icon(&art, px, shape, tile, style, tint);
            }
        }
        let surface = self.new_surface(px, px)?;
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let _ = draw_icon_image(&ctx, pixels, w, h, (off.x as f32, off.y as f32), px);
            drawing.end()?;
        }
        Ok(surface)
    }

    /// The tile look: a rounded-square (or round) tile in a colour taken from the icon, drawn
    /// in one of the styles (flat, glass, soft 3D…). Icons that already fill a square are
    /// trimmed to the tile; others sit centred on it.
    fn tiled_icon(&self, art: &IconArt, px: f32, shape: IconShape, tile: Option<(u8, u8, u8, u8)>, style: IconStyle, tint: IconTint) -> Result<CompositionDrawingSurface> {
        let spill = tile_spill(px, style);
        let surface = self.new_surface(px + spill * 2.0, px + spill * 2.0)?;
        let (dark, accent) = crate::settings::icon_theme();
        let accent = [accent.r, accent.g, accent.b];
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = righted(&ctx, off.x as f32 + spill + px / 2.0, || draw_tile(&ctx, (off.x as f32, off.y as f32), art, px, shape, tile, style, tint, dark, accent));
            drawing.end()?;
            result?;
        }
        Ok(surface)
    }

    /// A translucent folder tile with up to four launchers.
    pub fn folder_surface(&self, px: f32, pictures: &[Option<(Vec<u8>, u32, u32)>], appearance: IconAppearance) -> Result<CompositionDrawingSurface> {
        let surface = self.new_surface(px, px)?;
        let (dark, accent) = crate::settings::icon_theme();
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(None);
            let result = righted(&ctx, off.x as f32 + px / 2.0, || draw_folder(&ctx, (off.x as f32, off.y as f32), px, pictures, dark, accent, appearance));
            drawing.end()?;
            result?;
        }
        Ok(surface)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct IconAppearance {
    shape: IconShape,
    background: Option<(u8, u8, u8, u8)>,
    style: IconStyle,
    tint: IconTint,
}

impl IconAppearance {
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        Self {
            shape: IconShape::from_setting(&cfg.appearance.icon_shape),
            background: None,
            style: cfg.effective_icon_style(),
            tint: IconTint::from_setting(&cfg.appearance.icon_tint),
        }
    }

    pub fn surface(self, gfx: &Gfx, image: &(Vec<u8>, u32, u32), px: f32) -> Result<CompositionDrawingSurface> {
        gfx.icon_surface(&image.0, image.1, image.2, px, self.shape, self.background, self.style, self.tint)
    }

    /// Renders a tile once on the menu's off-screen device context. Its finished bitmap can be
    /// drawn on the main menu surface without repeating image analysis or restyling.
    pub fn bitmap(self, ctx: &ID2D1DeviceContext, image: &(Vec<u8>, u32, u32), px: f32) -> Result<ID2D1Bitmap1> {
        let px = px.round().max(1.0);
        let spill = tile_spill(px, self.style);
        let size = (px + 2.0 * spill) as u32;
        let _plain = Plain::new();
        unsafe {
            let bitmap = ctx.CreateBitmap(D2D_SIZE_U { width: size, height: size }, None, 0, &icon_bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET))?;
            ctx.SetTarget(&bitmap);
            ctx.SetDpi(96.0, 96.0);
            ctx.BeginDraw();
            ctx.Clear(None);
            let origin = (spill, spill);
            let drawn = self.paint_tile(ctx, image, origin, px).and_then(|styled| {
                if styled { Ok(()) } else { draw_icon_image(ctx, &image.0, image.1, image.2, origin, px) }
            });
            let ended = ctx.EndDraw(None, None);
            ctx.SetTarget(None::<&ID2D1Image>);
            drawn?;
            ended?;
            Ok(bitmap)
        }
    }

    /// Draw the same styled tile onto a larger canvas. Freeform icons use the caller's own fit.
    pub fn paint_tile(self, ctx: &ID2D1DeviceContext, image: &(Vec<u8>, u32, u32), origin: (f32, f32), px: f32) -> Result<bool> {
        if self.shape == IconShape::Original || self.style == IconStyle::Freeform { return Ok(false); }
        let (pixels, w, h) = image;
        let Some(art) = IconArt::new(pixels, *w, *h) else { return Ok(false) };
        let (dark, accent) = crate::settings::icon_theme();
        let spill = tile_spill(px, self.style);
        righted(ctx, origin.0 + px / 2.0, || draw_tile(ctx, (origin.0 - spill, origin.1 - spill), &art, px, self.shape, self.background, self.style, self.tint, dark, [accent.r, accent.g, accent.b]))?;
        Ok(true)
    }
}

/// Direct2D receives only a pointer and a u32 stride. Prove that every
/// scanline is present before passing Rust-owned pixel storage across FFI.
pub(crate) fn valid_bgra(bytes: &[u8], w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w.checked_mul(4)
        .and_then(|stride| (stride as usize).checked_mul(h as usize))
        .is_some_and(|required| required <= bytes.len())
}

#[test]
fn bitmap_input_must_cover_all_rows() {
    assert!(valid_bgra(&[0; 16], 2, 2));
    assert!(!valid_bgra(&[0; 15], 2, 2));
    assert!(!valid_bgra(&[], 0, 2));
    assert!(!valid_bgra(&[0; 4], (1 << 30) + 1, 1));
    assert!(!valid_bgra(&[0; 4], 65536, 65536));
}

pub(crate) fn icon_bitmap_properties(bitmap_options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0, dpiY: 96.0, bitmapOptions: bitmap_options, colorContext: ManuallyDrop::new(None),
    }
}

pub(crate) fn draw_icon_image(ctx: &ID2D1DeviceContext, pixels: &[u8], w: u32, h: u32, (x, y): (f32, f32), px: f32) -> Result<()> {
        if !valid_bgra(pixels, w, h) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
    unsafe {
        let bitmap = ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(pixels.as_ptr().cast()), w * 4, &icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))?;
        let scale = px / w.max(h) as f32;
        let (dw, dh) = (w as f32 * scale, h as f32 * scale);
        let (left, top) = (x + (px - dw) / 2.0, y + (px - dh) / 2.0);
        let rect = D2D_RECT_F { left, top, right: left + dw, bottom: top + dh };
        ctx.show_bitmap(&bitmap, Some(&rect), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None);
    }
    Ok(())
}

fn draw_folder(ctx: &ID2D1DeviceContext, (x, y): (f32, f32), px: f32, pictures: &[Option<(Vec<u8>, u32, u32)>], dark: bool, accent: D2D1_COLOR_F, appearance: IconAppearance) -> Result<()> {
    unsafe {
        let rect = |l: f32, t: f32, r: f32, b: f32| D2D_RECT_F {
            left: x + px * l, top: y + px * t, right: x + px * r, bottom: y + px * b,
        };
        let rounded = |bounds: D2D_RECT_F, r: f32| D2D1_ROUNDED_RECT { rect: bounds, radiusX: px * r, radiusY: px * r };
        let gray = |v, a| D2D1_COLOR_F { r: v, g: v, b: v, a };
        let tinted = |v: f32, a: f32| D2D1_COLOR_F { r: v * 0.85 + accent.r * 0.15, g: v * 0.85 + accent.g * 0.15, b: v * 0.85 + accent.b * 0.15, a };
        let gradient = |top, bottom| -> Result<ID2D1LinearGradientBrush> {
            let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: top }, D2D1_GRADIENT_STOP { position: 1.0, color: bottom }];
            let rt: &ID2D1RenderTarget = ctx;
            let stops = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x, y: y + px * 0.06 },
                    endPoint: D2D_POINT_2F { x, y: y + px * 0.94 },
                },
                None,
                &stops,
            )
        };

        let shadow = ctx.CreateSolidColorBrush(&gray(0.0, if dark { 0.25 } else { 0.16 }), None)?;
        ctx.FillRoundedRectangle(&rounded(rect(0.06, 0.085, 0.94, 0.965), 0.22), &shadow);
        let shell = rounded(rect(0.06, 0.06, 0.94, 0.94), 0.22);
        let face = if dark { gradient(tinted(0.36, 0.53), tinted(0.12, 0.32))? } else { gradient(tinted(1.0, 0.71), tinted(0.73, 0.47))? };
        let rim = if dark { gradient(tinted(0.92, 0.57), tinted(0.70, 0.22))? } else { gradient(gray(1.0, 0.91), tinted(0.59, 0.50))? };
        ctx.FillRoundedRectangle(&shell, &face);
        ctx.DrawRoundedRectangle(&shell, &rim, (px * 0.019).max(1.0), None);

        let well = ctx.CreateSolidColorBrush(&if dark { gray(0.04, 0.34) } else { gray(1.0, 0.38) }, None)?;
        let fallback = ctx.CreateSolidColorBrush(&if dark { gray(0.90, 0.42) } else { gray(0.23, 0.42) }, None)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let count = pictures.len().min(4);
        for i in 0..if count == 0 { 4 } else { count } {
            let cx = if count == 1 { 0.5 } else { 0.32 + (i % 2) as f32 * 0.36 };
            let cy = if (1..=2).contains(&count) { 0.5 } else { 0.32 + (i / 2) as f32 * 0.36 };
            ctx.FillRoundedRectangle(&rounded(rect(cx - 0.158, cy - 0.158, cx + 0.158, cy + 0.158), 0.08), &well);
            if let Some(image) = pictures.get(i).and_then(Option::as_ref) {
                if appearance.paint_tile(ctx, image, (x + px * (cx - 0.134), y + px * (cy - 0.134)), px * 0.268)? {
                    continue;
                }
                let (pixels, w, h) = image;
                if let Some(info) = analyze(pixels, *w, *h) {
                    let [l, t, r, b] = info.bbox;
                    let scale = 0.268 / (r - l).max(b - t);
                    let dw = (r - l) * scale / 2.0;
                    let dh = (b - t) * scale / 2.0;
                    let bitmap = ctx.CreateBitmap(D2D_SIZE_U { width: *w, height: *h }, Some(pixels.as_ptr().cast()), w * 4, &props)?;
                    ctx.show_bitmap(&bitmap, Some(&rect(cx - dw, cy - dh, cx + dw, cy + dh)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        Some(&D2D_RECT_F { left: l, top: t, right: r, bottom: b }));
                    continue;
                }
            }
            if i < count {
                ctx.FillRoundedRectangle(&rounded(rect(cx - 0.068, cy - 0.068, cx + 0.068, cy + 0.068), 0.03), &fallback);
            }
        }
    }
    Ok(())
}

/// Soft 3D's shadows spill past the tile: the picture gets a margin of its own for them, so the
/// tile stays as big as in the other styles (the dock sees the bigger picture and lets it
/// overhang the icon's spot by as much).
pub(crate) fn tile_spill(px: f32, style: IconStyle) -> f32 {
    (px * if matches!(style, IconStyle::Soft | IconStyle::Clay | IconStyle::Raised) { 0.12 } else { 0.0 }).round()
}

/// The share of the tile a loose icon's longer side takes. A long, flat logo may be wider than a
/// square one, or it would look much smaller than its neighbours.
fn loose_size(shape: IconShape, w: f32, h: f32) -> f32 {
    let long = w.max(h) / w.min(h).max(1.0);
    shape.content() * (1.0 + 0.16 * (long - 1.25).clamp(0.0, 1.0))
}

/// How much of a raised tile's height its lower edge takes.
const RAISED_EDGE: f32 = 0.065;

/// The tint of a clear glass tile (red, green, blue, opacity), in dark and light mode.
const CLEAR_DARK: [f32; 4] = [0.04, 0.04, 0.05, 0.22];
const CLEAR_LIGHT: [f32; 4] = [0.26, 0.26, 0.28, 0.36];

/// Draws a tiled icon (see `Gfx::tiled_icon`) with its picture's top-left corner at `origin`,
/// in Windows' `dark` or light mode with its `accent` colour.
#[allow(clippy::too_many_arguments)]
fn draw_tile(ctx: &ID2D1DeviceContext, origin: (f32, f32), art: &IconArt, px: f32, shape: IconShape, tile: Option<(u8, u8, u8, u8)>, style: IconStyle, tint: IconTint, dark: bool, accent: [f32; 3]) -> Result<()> {
    let IconArt { px: pixels, w, h, info, full } = art;
    let (w, h) = (*w, *h);
    let spill = tile_spill(px, style);
    unsafe {
            {
                let inset = (px * 0.04).round();
                let (l, t) = (origin.0 + spill + inset, origin.1 + spill + inset);
                let ts = px - inset * 2.0;
                let factory = ctx.GetFactory()?;
                let outline = |l: f32, t: f32, ts: f32| -> Result<ID2D1Geometry> {
                    Ok(match shape {
                        IconShape::Circle => factory
                            .CreateEllipseGeometry(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: l + ts / 2.0, y: t + ts / 2.0 }, radiusX: ts / 2.0, radiusY: ts / 2.0 })?
                            .cast()?,
                        IconShape::Squircle | IconShape::Original => squircle(&factory, l, t, ts)?.cast()?,
                        _ => shape_outline(&factory, shape, l, t, ts)?.cast()?,
                    })
                };
                let geom = outline(l, t, ts)?;
                // A raised tile shows its lower edge, so its face is a little shorter.
                let lip = if style == IconStyle::Raised { (ts * RAISED_EDGE).round() } else { 0.0 };
                let face = if lip > 0.0 {
                    let part = factory.CreatePathGeometry()?;
                    let sink = part.Open()?;
                    geom.CombineWithGeometry(&outline(l, t - lip, ts)?, D2D1_COMBINE_MODE_INTERSECT, None, 0.25, &sink)?;
                    sink.Close()?;
                    part.cast()?
                } else {
                    geom.clone()
                };
                let user = tile.map(|(r, g, b, a)| [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a as f32 / 255.0]);
                let color = |v: [f32; 4]| D2D1_COLOR_F { r: v[0].clamp(0.0, 1.0), g: v[1].clamp(0.0, 1.0), b: v[2].clamp(0.0, 1.0), a: v[3].clamp(0.0, 1.0) };
                let solid = |c: D2D1_COLOR_F| ctx.CreateSolidColorBrush(&c, None);
                let rt: &ID2D1RenderTarget = &ctx;
                let gradient = |stops: &[D2D1_GRADIENT_STOP], from: (f32, f32), to: (f32, f32)| -> Result<ID2D1LinearGradientBrush> {
                    let stops = rt.CreateGradientStopCollection(stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                    ctx.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: from.0, y: from.1 }, endPoint: D2D_POINT_2F { x: to.0, y: to.1 } },
                        None,
                        &stops,
                    )
                };
                let stop = |position: f32, c: D2D1_COLOR_F| D2D1_GRADIENT_STOP { position, color: c };

                // Tile colour: the setting, else what the style calls for. Flat takes it
                // from the icon: its own edge colour (full-square icons), else a soft tint of its
                // colour (light, or dark for very light icons).
                let base = if info.full_bleed || info.badge { info.edge } else { info.avg };
                // In the coloured styles a brand tile already supplies its own background. The
                // others leave it out, so their tiles all follow the theme.
                let own_back = matches!(style, IconStyle::Flat | IconStyle::GlassColor | IconStyle::Clay | IconStyle::Raised) && info.plain_back();
                let dark = if own_back { luminance(info.edge) < 0.55 } else { dark };
                let tile_dark = if style == IconStyle::Flat && !info.full_bleed && !info.badge {
                    flat_tile_dark(base, dark)
                } else { dark };
                // Coloured glass puts a loose logo on nearly plain white or black glass, as phones do.
                let strength = if info.full_bleed || info.badge { 0.0 } else {
                    match style { IconStyle::GlassColor => 0.94, IconStyle::Clay => 0.74, IconStyle::Raised if dark => 0.84, IconStyle::Raised => 0.93, _ => 0.78 }
                };
                let theme_tone = if info.plain_back() || info.picture || tile_dark != dark {
                    if tile_dark { [0.065, 0.075, 0.095] } else { [0.98, 0.98, 0.99] }
                } else {
                    readable_tone(pixels, base, tile_dark, strength)
                };
                let from_icon = mix(base, theme_tone, strength);
                // Monochrome and Material You: their tile and ink in tones of one colour (the
                // Windows accent colour, the app's own, or none: see `glyph_palette`).
                let palette = (matches!(style, IconStyle::Mono | IconStyle::Material) && user.is_none()).then(|| {
                    let hue = match (tint, style) {
                        (IconTint::Plain, _) | (IconTint::Auto, IconStyle::Mono) => None,
                        (IconTint::App, _) => icon_hue(pixels),
                        _ => Some(oklch(accent)).map(|c| (c[1], c[2])).filter(|c| c.0 > 0.02),
                    };
                    glyph_palette(style, hue, dark)
                });
                let bg = user.unwrap_or(match (style, &palette) {
                    // Clear glass always has white symbols, so it's dimmed just enough for them to
                    // read. What's behind it shows through.
                    (IconStyle::Glass, _) => if dark { CLEAR_DARK } else { CLEAR_LIGHT },
                    (IconStyle::Soft, _) => if dark { [0.20, 0.21, 0.24, 1.0] } else { [0.90, 0.91, 0.94, 1.0] },
                    (_, Some(p)) => mix(p.tile[0], p.tile[1], 0.5),
                    _ => from_icon,
                });
                // A raised tile is solid: its lower edge and shadow lie behind its face.
                let bg = if style == IconStyle::Raised { [bg[0], bg[1], bg[2], 1.0] } else { bg };
                // Clay and raised tiles are lit without greying the app's own colour.
                let own_tone = matches!(style, IconStyle::Clay | IconStyle::Raised);
                let toned = |[r, g, b, a]: [f32; 4], d: f32| {
                    let [r, g, b] = if own_tone { lit_tone([r, g, b], d) } else { [r + d, g + d, b + d] };
                    color([r, g, b, a])
                };
                let shade = |d: f32| toned(bg, d);
                let own_colours = info.plain_back() && user.is_none() && matches!(style, IconStyle::GlassColor | IconStyle::Clay | IconStyle::Raised);
                // The icon's own background, continued across the whole tile.
                let (own, ends) = info.back_gradient();
                let place = |p: (f32, f32)| (l + ts * p.0, t + ts * p.1);
                let own_fill = |(first, last): (f32, f32)| {
                    let c = |v: [f32; 3], d: f32| {
                        // On glass, a badge's colour is toned down a little.
                        let v = mix(v, theme_tone, if info.badge && style == IconStyle::GlassColor { 0.22 } else { 0.0 });
                        toned([v[0], v[1], v[2], 1.0], d)
                    };
                    gradient(&[stop(0.0, c(own[0], first)), stop(1.0, c(own[1], last))], place(ends[0]), place(ends[1]))
                };
                let fill = match style {
                    // Neumorphism: a solid, matte soft grey, gently convex: a touch lighter to the
                    // top left, darker to the bottom right.
                    IconStyle::Soft => gradient(&[stop(0.0, shade(0.035)), stop(1.0, shade(-0.045))], (l, t), (l + ts, t + ts))?,
                    // Glass colour is lighter at the top and deeper below.
                    IconStyle::GlassColor if own_colours => own_fill(if info.badge { (0.07, -0.08) } else { (0.10, -0.10) })?,
                    IconStyle::GlassColor => {
                        let (top, low) = if luminance([bg[0], bg[1], bg[2]]) > 0.5 { (0.02, -0.07) } else { (0.10, -0.03) };
                        gradient(&[stop(0.0, shade(top)), stop(1.0, shade(low))], (l, t), (l, t + ts))?
                    }
                    // Soft 3D clay: the app's colour, a little lighter at the top.
                    IconStyle::Clay if own_colours => own_fill(if info.badge { (0.06, -0.05) } else { (0.07, -0.06) })?,
                    IconStyle::Clay => gradient(&[stop(0.0, shade(0.07)), stop(1.0, shade(-0.06))], (l, t), (l, t + ts))?,
                    // Raised: the tile's face, lit from above.
                    IconStyle::Raised if own_colours => own_fill((0.07, -0.05))?,
                    IconStyle::Raised => gradient(&[stop(0.0, shade(0.05)), stop(1.0, shade(-0.05))], (l, t), (l, t + ts))?,
                    // Monochrome: lit softly from above.
                    // Material You: one flat tone.
                    IconStyle::Mono | IconStyle::Material if palette.is_some() => {
                        let p = palette.as_ref().map_or([[0.5; 3]; 2], |p| p.tile);
                        gradient(&[stop(0.0, color([p[0][0], p[0][1], p[0][2], 1.0])), stop(1.0, color([p[1][0], p[1][1], p[1][2], 1.0]))], (l, t), (l, t + ts))?
                    }
                    IconStyle::Mono => if dark { gradient(&[stop(0.0, shade(0.08)), stop(1.0, shade(-0.05))], (l, t), (l, t + ts))? } else { gradient(&[stop(0.0, shade(0.03)), stop(1.0, shade(-0.06))], (l, t), (l, t + ts))? },
                    IconStyle::Glass | IconStyle::Material => gradient(&[stop(0.0, shade(0.02)), stop(1.0, shade(-0.02))], (l, t), (l, t + ts))?,
                    IconStyle::Flat if info.plain_back() && user.is_none() => {
                        // A plain colour is lit from above. One with a gradient has its own light.
                        let d = 0.05 * (1.0 - (info.slope() / 0.15).min(1.0));
                        own_fill((d, -d))?
                    }
                    _ => gradient(&[stop(0.0, shade(0.05)), stop(1.0, shade(-0.05))], (l, t), (l, t + ts))?,
                };
                if style == IconStyle::Soft {
                    // Neumorphism: the tile is raised out of the surface it sits on, lit from the
                    // top left: a soft dark shadow to the bottom right and a soft light one to the
                    // top left (real blurred shadows of the tile's shape). The solid tile is drawn
                    // over them.
                    let dist = ts * 0.05;
                    let list = ctx.CreateCommandList()?;
                    let target = ctx.GetTarget()?;
                    ctx.SetTarget(&list);
                    ctx.FillGeometry(&geom, &solid(color([0.0, 0.0, 0.0, 1.0]))?, None::<&ID2D1Brush>);
                    ctx.SetTarget(&target);
                    list.Close()?;
                    let shadows: [([f32; 4], f32); 2] = if dark {
                        [([0.0, 0.0, 0.0, 0.62], dist), ([1.0, 1.0, 1.0, 0.09], -dist)]
                    } else {
                        [([0.0, 0.0, 0.0, 0.22], dist), ([1.0, 1.0, 1.0, 0.95], -dist)]
                    };
                    for (c, shift) in shadows {
                        let fx = ctx.CreateEffect(&CLSID_D2D1Shadow)?;
                        fx.SetInput(0, &list, true);
                        fx.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &(dist * 0.9).to_le_bytes())?;
                        let bytes: Vec<u8> = c.iter().flat_map(|v| v.to_le_bytes()).collect();
                        fx.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &bytes)?;
                        ctx.DrawImage(&fx.GetOutput()?, Some(&D2D_POINT_2F { x: shift, y: shift }), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                    }
                }
                // A blurred copy of a shape in one colour, moved by (dx, dy): soft shadows.
                let blurred = |shape: &ID2D1Geometry, c: [f32; 4], deviation: f32, dx: f32, dy: f32| -> Result<()> {
                    let list = ctx.CreateCommandList()?;
                    let target = ctx.GetTarget()?;
                    ctx.SetTarget(&list);
                    ctx.FillGeometry(shape, &solid(color([0.0, 0.0, 0.0, 1.0]))?, None::<&ID2D1Brush>);
                    ctx.SetTarget(&target);
                    list.Close()?;
                    let fx = ctx.CreateEffect(&CLSID_D2D1Shadow)?;
                    fx.SetInput(0, &list, true);
                    fx.SetValue(D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32, D2D1_PROPERTY_TYPE_FLOAT, &deviation.to_le_bytes())?;
                    let bytes: Vec<u8> = c.iter().flat_map(|v| v.to_le_bytes()).collect();
                    fx.SetValue(D2D1_SHADOW_PROP_COLOR.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &bytes)?;
                    ctx.DrawImage(&fx.GetOutput()?, Some(&D2D_POINT_2F { x: dx, y: dy }), None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                    Ok(())
                };
                if style == IconStyle::Clay {
                    // Soft 3D clay: the cushion's soft shadow on the dock, below it.
                    // In a deep tone of its own colour, as clay's shadows are.
                    let d = |v: f32| v * 0.25;
                    blurred(&geom, [d(bg[0]), d(bg[1]), d(bg[2]), if dark { 0.75 } else { 0.45 }], ts * 0.045, 0.0, ts * 0.05)?;
                }
                if style == IconStyle::Raised {
                    // The tile's shadow on the dock, then its lower edge, in a deeper tone.
                    blurred(&geom, [0.0, 0.0, 0.0, if dark { 0.55 } else { 0.34 }], ts * 0.035, 0.0, ts * 0.045)?;
                    let k = if own_back { 0.62 } else if dark { 0.55 } else { 0.76 };
                    let side = side_tone([bg[0], bg[1], bg[2]], k);
                    let deep = |d: f32| color([side[0] * d, side[1] * d, side[2] * d, 1.0]);
                    let edge = gradient(&[stop(0.0, deep(0.90)), stop(0.5, deep(1.06)), stop(1.0, deep(0.90))], (l, t), (l + ts, t))?;
                    ctx.FillGeometry(&geom, &edge, None::<&ID2D1Brush>);
                }
                ctx.FillGeometry(&face, &fill, None::<&ID2D1Brush>);
                let cushion = || -> Result<()> {
                    // Its soft, rounded edges: light gathering inside the top edge and shade inside
                    // the bottom one (blurred shadows of everything outside the tile, kept inside it).
                    let around = factory.CreateRectangleGeometry(&D2D_RECT_F { left: l - ts, top: t - ts, right: l + ts * 2.0, bottom: t + ts * 2.0 })?;
                    let frame = factory.CreatePathGeometry()?;
                    let sink = frame.Open()?;
                    around.CombineWithGeometry(&geom, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink)?;
                    sink.Close()?;
                    let frame: ID2D1Geometry = frame.cast()?;
                    // The parameters hold a reference to the mask: given back once it's pushed.
                    let mut layer = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: D2D_RECT_F { left: l, top: t, right: l + ts, bottom: t + ts },
                        geometricMask: ManuallyDrop::new(Some(geom.clone())),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: Matrix3x2::identity(),
                        opacity: 1.0,
                        opacityBrush: ManuallyDrop::new(None),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    ctx.PushLayer(&layer, None::<&ID2D1Layer>);
                    ManuallyDrop::drop(&mut layer.geometricMask);
                    let result = (|| -> Result<()> {
                        // Shade up from the bottom edge, in a deeper tone of the tile's colour.
                        let d = |v: f32| v * 0.42;
                        blurred(&frame, [d(bg[0]), d(bg[1]), d(bg[2]), 0.62], ts * 0.08, -ts * 0.025, -ts * 0.07)?;
                        // Light down from the top edge: soft and wide, matte (no shine).
                        blurred(&frame, [1.0, 1.0, 1.0, 0.10 + 0.28 * luminance([bg[0], bg[1], bg[2]])], ts * 0.075, ts * 0.025, ts * 0.055)?;
                        Ok(())
                    })();
                    ctx.PopLayer();
                    result
                };

                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                    colorContext: ManuallyDrop::new(None),
                };
                // Monochrome: the icon becomes a single-colour glyph, in the ink that reads on the
                // tile (a see-through tile reads like what's behind it: the dock's glass).
                let seen = luminance([bg[0], bg[1], bg[2]]) * bg[3] + if dark { 0.0 } else { 1.0 - bg[3] };
                let ink = match &palette {
                    Some(p) => p.ink,
                    None if seen > 0.5 => [[0.20, 0.20, 0.22], [0.08, 0.08, 0.09]],
                    None => [[0.98, 0.98, 0.99], [0.82, 0.82, 0.84]],
                };
                // The styles rebuild the icon art itself from its own shapes (see restyle_pixels).
                let restyled;
                let glyph = matches!(style, IconStyle::Mono | IconStyle::Material).then(|| {
                    let light_ink = luminance(ink[0]) > seen;
                    glyph_pixels(pixels, w, h, info, ink, style == IconStyle::Material, light_ink, full.as_deref())
                });
                let covers = match &glyph {
                    Some(g) => g.covers,
                    None => info.picture && user.is_none(),
                };
                let source: &[u8] = match (style, &glyph) {
                    (_, Some(g)) => &g.px,
                    (IconStyle::Flat, _) if info.badge || info.full_bleed => {
                        restyled = restyle_pixels(pixels, w, h, info, style, [bg[0], bg[1], bg[2]], dark);
                        &restyled
                    }
                    // A picture fills the tile as it is, under the style's own light.
                    (IconStyle::Flat | IconStyle::GlassColor | IconStyle::Clay | IconStyle::Raised, _) if covers => full.as_deref().unwrap_or(pixels),
                    (IconStyle::Glass, _) if covers => {
                        // Clear glass etched with the picture: its light parts whiter.
                        let white = [[1.0; 3]; 2];
                        restyled = picture_glyph(full.as_deref().unwrap_or(pixels), w as usize, info, white, true).px;
                        &restyled
                    }
                    (IconStyle::Glass | IconStyle::GlassColor | IconStyle::Soft | IconStyle::Clay | IconStyle::Raised, _) => {
                        restyled = restyle_pixels(pixels, w, h, info, style, [bg[0], bg[1], bg[2]], dark);
                        &restyled
                    }
                    _ => pixels,
                };
                // A nearly uniform badge may lose its entire mark during background removal.
                let empty = !std::ptr::eq(source, pixels.as_slice()) && !source.chunks_exact(4).any(|p| p[3] >= 16);
                let source = if empty { pixels } else { source };
                let bmp = ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(source.as_ptr() as *const _), w * 4, &props)?;
                let [bx0, by0, bx1, by1] = info.bbox;
                let (bw, bh) = (bx1 - bx0, by1 - by0);
                let square = info.full_bleed || info.badge;
                let fill_with_icon = |g: &ID2D1Geometry, gl: f32, gt: f32, gs: f32| -> Result<()> {
                    let s = if info.full_bleed || covers { (gs / bw).max(gs / bh) } else { (gs / bw).min(gs / bh) * 1.02 };
                    let s = if covers { s * 1.02 } else { s };
                    let (dx, dy) = (gl + (gs - bw * s) / 2.0 - bx0 * s, gt + (gs - bh * s) / 2.0 - by0 * s - lip / 2.0);
                    let brush = ctx.CreateBitmapBrush(
                        &bmp,
                        Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                            extendModeX: D2D1_EXTEND_MODE_CLAMP,
                            extendModeY: D2D1_EXTEND_MODE_CLAMP,
                            interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        }),
                        Some(&D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2 { M11: s, M12: 0.0, M21: 0.0, M22: s, M31: dx, M32: dy } }),
                    )?;
                    ctx.FillGeometry(g, &brush, None::<&ID2D1Brush>);
                    Ok(())
                };
                // Draws the picture so that `part` of it is centred at `size` pixels. What lies
                // around that part (a shadow) is drawn too.
                let centred = |part: [f32; 4], size: f32| {
                    let [pl, pt, pr, pb] = part;
                    let s = size / (pr - pl).max(pb - pt).max(1.0);
                    let (x, y) = (l + ts / 2.0 - (pl + pr) / 2.0 * s, t + (ts - lip) / 2.0 - (pt + pb) / 2.0 * s);
                    ctx.show_bitmap(
                        &bmp,
                        Some(&D2D_RECT_F { left: x, top: y, right: x + w as f32 * s, bottom: y + h as f32 * s }),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None);
                };
                let content = loose_size(shape, bw, bh) * ts;
                // A brand tile's mark keeps clear of the tile's edge, in shapes with little room
                // at their corners above all.
                let snug = info.mark.filter(|_| matches!(style, IconStyle::Flat | IconStyle::GlassColor | IconStyle::Clay | IconStyle::Glass | IconStyle::Raised)).and_then(|m| {
                    let most = shape.content() / 0.70 * if style == IconStyle::Raised { 0.74 } else { 0.80 } * ts;
                    let span = (m[2] - m[0]).max(m[3] - m[1]);
                    (span * ts / bw.max(bh) > most).then_some((m, most))
                });
                // Monochrome and Material You: the glyph alone, sized by eye rather than by its
                // box (a solid, square-ish glyph looks bigger than a thin, spiky one of the same
                // size), so every icon reads about as big.
                let glyph_only = |g: &Glyph| {
                    let [gx0, gy0, gx1, gy1] = g.bbox;
                    let (gw, gh) = ((gx1 - gx0).max(1.0), (gy1 - gy0).max(1.0));
                    let long = gw.max(gh) / gw.min(gh);
                    let room = ts * shape.content() / 0.70;
                    let size = room * (0.64 + 0.08 * (long.min(2.0) - 1.0)) * (1.0 - (g.fill - 0.5).max(0.0) * 0.35);
                    centred(g.bbox, size);
                };

                let line = (px / 128.0).max(1.0);
                // A soft light across the top of a coloured glass tile.
                let glow = || -> Result<()> {
                    let light = gradient(&[stop(0.0, color([1.0, 1.0, 1.0, 0.16])), stop(0.5, color([1.0, 1.0, 1.0, 0.0]))], (l, t), (l, t + ts))?;
                    ctx.FillGeometry(&geom, &light, None::<&ID2D1Brush>);
                    Ok(())
                };
                // The tile's own light, under the icon (over a picture, which hides the tile).
                match style {
                    IconStyle::Glass => {
                        // Clear glass: a sheen across the top and light gathering along the bottom.
                        let sheen = gradient(
                            &[stop(0.0, color([1.0, 1.0, 1.0, if dark { 0.16 } else { 0.24 }])), stop(0.45, color([1.0, 1.0, 1.0, 0.03])), stop(1.0, color([1.0, 1.0, 1.0, 0.0]))],
                            (l, t),
                            (l, t + ts),
                        )?;
                        ctx.FillGeometry(&geom, &sheen, None::<&ID2D1Brush>);
                        let pool = gradient(&[stop(0.7, color([1.0, 1.0, 1.0, 0.0])), stop(1.0, color([1.0, 1.0, 1.0, if dark { 0.10 } else { 0.16 }]))], (l, t), (l, t + ts))?;
                        ctx.FillGeometry(&geom, &pool, None::<&ID2D1Brush>);
                    }
                    IconStyle::GlassColor if !covers => glow()?,
                    IconStyle::Clay if !covers => cushion()?,
                    _ => {}
                }
                // Keep every foreground pixel inside the same geometry as the tile.
                let mut clip = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: D2D_RECT_F { left: l, top: t, right: l + ts, bottom: t + ts },
                    geometricMask: ManuallyDrop::new(Some(face.clone())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: 1.,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&clip, None::<&ID2D1Layer>);
                ManuallyDrop::drop(&mut clip.geometricMask);
                let foreground = (|| -> Result<()> {
                match (style, square, &glyph) {
                    _ if empty => centred(info.bbox, content),
                    _ if covers => fill_with_icon(&geom, l, t, ts)?,
                    (_, _, Some(g)) => glyph_only(g),
                    // Only the glyph of a full-square icon is kept: the tile is its background now.
                    (IconStyle::Mono | IconStyle::Material | IconStyle::Glass | IconStyle::Soft, true, _) if snug.is_none() => centred(info.bbox, ts * 0.9),
                    (_, true, _) if user.is_some() => centred(info.bbox, content),
                    (_, true, _) if let Some((mark, size)) = snug => centred(mark, size),
                    (_, true, _) => fill_with_icon(&geom, l, t, ts)?,
                    (_, false, _) => centred(info.bbox, content),
                }
                Ok(())
                })();
                ctx.PopLayer();
                foreground?;
                match style {
                    IconStyle::GlassColor if covers => glow()?,
                    IconStyle::Clay if covers => cushion()?,
                    _ => {}
                }
                // The tile's edges.
                let lit_edges = |hi: f32, lo: f32, width: f32| -> Result<()> {
                    let hi = gradient(&[stop(0.0, color([1.0, 1.0, 1.0, hi])), stop(0.55, color([1.0, 1.0, 1.0, 0.0]))], (l, t), (l + ts, t + ts))?;
                    let lo = gradient(&[stop(0.45, color([0.0, 0.0, 0.0, 0.0])), stop(1.0, color([0.0, 0.0, 0.0, lo]))], (l, t), (l + ts, t + ts))?;
                    ctx.DrawGeometry(&geom, &hi, width, None::<&ID2D1StrokeStyle>);
                    ctx.DrawGeometry(&geom, &lo, width, None::<&ID2D1StrokeStyle>);
                    Ok(())
                };
                match style {
                    IconStyle::GlassColor => {
                        // A glass rim just inside the edge, catching the light at the top-left
                        // corner and again at the bottom right, fading out along the sides
                        // between, so the tile looks bevelled; a faint dark outline keeps it
                        // apart from the dock.
                        let d = line * 0.75;
                        let inner = outline(l + d, t + d, ts - d * 2.0)?;
                        let rim = gradient(
                            &[
                                stop(0.0, color([1.0, 1.0, 1.0, 0.55])),
                                stop(0.22, color([1.0, 1.0, 1.0, 0.18])),
                                stop(0.5, color([1.0, 1.0, 1.0, 0.02])),
                                stop(0.78, color([1.0, 1.0, 1.0, 0.14])),
                                stop(1.0, color([1.0, 1.0, 1.0, 0.38])),
                            ],
                            (l, t),
                            (l + ts, t + ts),
                        )?;
                        ctx.DrawGeometry(&inner, &rim, line * 1.2, None::<&ID2D1StrokeStyle>);
                        ctx.DrawGeometry(&geom, &solid(color([0.0, 0.0, 0.0, 0.18]))?, line, None::<&ID2D1StrokeStyle>);
                    }
                    IconStyle::Glass => {
                        // A bright rim lit from the top left and a fainter inner edge.
                        let rim = gradient(
                            &[stop(0.0, color([1.0, 1.0, 1.0, 0.95])), stop(0.5, color([1.0, 1.0, 1.0, 0.30])), stop(1.0, color([1.0, 1.0, 1.0, 0.70]))],
                            (l, t),
                            (l + ts, t + ts),
                        )?;
                        ctx.DrawGeometry(&geom, &rim, line * 1.8, None::<&ID2D1StrokeStyle>);
                        let d = line * 2.5;
                        ctx.DrawGeometry(&outline(l + d, t + d, ts - d * 2.0)?, &solid(color([1.0, 1.0, 1.0, 0.14]))?, line, None::<&ID2D1StrokeStyle>);
                    }
                    // Lit from the top left, so the tile seems pressed out of the surface.
                    // A fine lit edge, so the tile reads even where its shadows are faint.
                    IconStyle::Soft => lit_edges(if dark { 0.14 } else { 0.85 }, if dark { 0.30 } else { 0.12 }, line)?,
                    // The cushion's own shading is its edge, but a black one needs a faint line to
                    // stand out from its shadow.
                    IconStyle::Clay => {
                        let rim = 0.26 * (1.0 - 8.0 * luminance([bg[0], bg[1], bg[2]])).max(0.0);
                        if rim > 0.0 && !covers {
                            let rim = gradient(&[stop(0.0, color([1.0, 1.0, 1.0, rim])), stop(1.0, color([1.0, 1.0, 1.0, rim * 0.45]))], (l, t), (l, t + ts))?;
                            ctx.DrawGeometry(&geom, &rim, line, None::<&ID2D1StrokeStyle>);
                        }
                    }
                    IconStyle::Raised => {
                        // A fine light along the top, and a fainter one where the face turns
                        // into the lower edge.
                        let (top, low) = if dark { (0.36, 0.16) } else { (0.85, 0.40) };
                        let rim = gradient(
                            &[stop(0.0, color([1.0, 1.0, 1.0, top])), stop(0.18, color([1.0, 1.0, 1.0, top * 0.25])), stop(0.35, color([1.0, 1.0, 1.0, 0.0])), stop(0.85, color([1.0, 1.0, 1.0, 0.0])), stop(1.0, color([1.0, 1.0, 1.0, low]))],
                            (l, t),
                            (l, t + ts - lip),
                        )?;
                        ctx.DrawGeometry(&face, &rim, line, None::<&ID2D1StrokeStyle>);
                    }
                    IconStyle::Mono => {
                        // A fine rim catches the light along
                        // the top, fading down the sides, with a faint outline to keep the tile
                        // apart from the dock.
                        let (top, low) = if luminance([bg[0], bg[1], bg[2]]) > 0.5 { (0.9, 0.0) } else { (0.24, 0.05) };
                        let d = line * 0.5;
                        let rim = gradient(
                            &[stop(0.0, color([1.0, 1.0, 1.0, top])), stop(0.35, color([1.0, 1.0, 1.0, top * 0.25])), stop(0.7, color([1.0, 1.0, 1.0, 0.0])), stop(1.0, color([1.0, 1.0, 1.0, low]))],
                            (l, t),
                            (l, t + ts),
                        )?;
                        ctx.DrawGeometry(&outline(l + d, t + d, ts - d * 2.0)?, &rim, line, None::<&ID2D1StrokeStyle>);
                        let edge = if luminance([bg[0], bg[1], bg[2]]) > 0.5 { color([0.0, 0.0, 0.0, 0.12]) } else { color([0.0, 0.0, 0.0, 0.35]) };
                        ctx.DrawGeometry(&geom, &solid(edge)?, line * 0.75, None::<&ID2D1StrokeStyle>);
                    }
                    _ => {
                        // A faint rim so tiles stay distinct from a similar-coloured dock.
                        let rim = if luminance([bg[0], bg[1], bg[2]]) > 0.5 { color([0.0, 0.0, 0.0, 0.10]) } else { color([1.0, 1.0, 1.0, 0.12]) };
                        ctx.DrawGeometry(&geom, &solid(rim)?, line, None::<&ID2D1StrokeStyle>);
                    }
                }
                Ok(())
            }
    }
}

impl Gfx {
    /// A generic placeholder icon (rounded square) for apps whose icon can't be loaded.
    pub fn placeholder_surface(&self, px: f32) -> Result<CompositionDrawingSurface> {
        let surface = self.new_surface(px, px)?;
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.45, g: 0.47, b: 0.52, a: 1.0 }, None)?;
            let (x, y, m) = (off.x as f32, off.y as f32, px * 0.1);
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: x + m, top: y + m, right: x + px - m, bottom: y + px - m },
                    radiusX: px * 0.22,
                    radiusY: px * 0.22,
                },
                &brush,
            );
            drawing.end()?;
        }
        Ok(surface)
    }

    /// Renders a pill-shaped name label into `surface` (resizing it); returns its size. On glass
    /// (`on_glass`) only the text is drawn, with a soft shadow so it reads on any background.
    /// `on_glass`: just the words, for a piece of liquid glass under them; dark words if that
    /// glass is `light`.
    pub fn draw_label(&self, surface: &CompositionDrawingSurface, text: &str, scale: f32, on_glass: bool, light: bool) -> Result<(f32, f32)> {
        unsafe {
            let font = 12.5 * scale;
            let format = self.engine.dwrite.text_format(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font,
                crate::lang::locale(),
            )?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self.engine.dwrite.text_layout(&wide, &format, 2000.0, 200.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let (padx, pady) = (10.0 * scale, 5.0 * scale);
            let w = (m.width + padx * 2.0).ceil();
            let h = (m.height + pady * 2.0).ceil();
            surface.Resize(SizeInt32 { Width: w as i32, Height: h as i32 })?;

            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let (x, y) = (off.x as f32, off.y as f32);
            let bg = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.12, g: 0.12, b: 0.13, a: 0.88 }, None)?;
            let edge = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, None)?;
            let ink = if on_glass && light { 0.08 } else { 1.0 };
            let fg = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a: 0.96 }, None)?;
            let pill = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F { left: x + 0.5, top: y + 0.5, right: x + w - 0.5, bottom: y + h - 0.5 },
                radiusX: (h - 1.0) / 2.0,
                radiusY: (h - 1.0) / 2.0,
            };
            if on_glass {
                let under = 1.0 - ink.round();
                let shade = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: under, g: under, b: under, a: 0.45 }, None)?;
                ctx.say_layout(D2D_POINT_2F { x: x + padx, y: y + pady + scale.max(1.0) }, &layout, &shade, D2D1_DRAW_TEXT_OPTIONS_NONE);
            } else {
                ctx.FillRoundedRectangle(&pill, &bg);
                ctx.DrawRoundedRectangle(&pill, &edge, 1.0, None);
            }
            ctx.say_layout(D2D_POINT_2F { x: x + padx, y: y + pady }, &layout, &fg, D2D1_DRAW_TEXT_OPTIONS_NONE);
            drawing.end()?;
            Ok((w, h))
        }
    }
}

/// What the status area at the dock's right end shows (tray icons, system icons, clock).
pub struct StatusLook<'a> {
    pub edge: crate::config::Edge,
    /// Show the "^" button for the icons in the overflow (it comes first).
    pub overflow: bool,
    /// The overflow is open (the arrow points down).
    pub overflow_open: bool,
    pub tray: Vec<Option<&'a (Vec<u8>, u32, u32)>>,
    /// Segoe Fluent Icons glyphs: network, sound, battery.
    pub glyphs: Vec<String>,
    /// The battery's charge and whether it is plugged in (its glyph is the last one): it is
    /// drawn in colour, green, amber when low and red when nearly empty.
    pub battery: Option<(u8, bool)>,
    /// On a side dock: the network, sound and battery icons one above the other.
    pub stack: bool,
    /// Side dock: the corner radius of the glass 4 px in (where the highlights sit), so the
    /// highlights at the pill's ends follow its curve there.
    pub end_r: f32,
    /// The keyboard language, before the system icons: its letters, and a second line or "".
    pub language: Option<(&'a str, &'a str)>,
    pub time: &'a str,
    pub date: &'a str,
    /// Zone under the mouse (tray icons first, then the system icons, then the clock).
    /// There are notifications: a dot by the clock.
    pub dot: bool,
    pub hover: Option<usize>,
    /// The zone whose panel is open (the clock or the system icons): it stays lit.
    pub lit: Option<usize>,
    /// Light glass: draw dark instead of white.
    pub ink: bool,
    /// Liquid glass: the time large and bold over the date.
    pub soft: bool,
}

impl StatusLook<'_> {
    /// The zone of the keyboard language, or of the system icons without one.
    fn tail(&self) -> usize {
        self.overflow as usize + self.tray.len()
    }

    /// The zone of the system icons. The clock's comes after it.
    pub fn system(&self) -> usize {
        self.tail() + self.language.is_some() as usize
    }
}

/// The time's font, weight, size and how far above the middle it is; the date's size and place.
const SOFT_CLOCK: (f32, f32, f32, f32) = (17.0, -9.0, 12.5, 11.0);

impl Gfx {
    fn text_size(&self, text: &str, family: PCWSTR, size: f32) -> Result<(f32, f32)> {
        self.text_size_in(text, family, DWRITE_FONT_WEIGHT_NORMAL, size)
    }

    /// How wide the time is.
    fn time_width(&self, look: &StatusLook, s: f32) -> Option<f32> {
        if look.soft {
            self.text_size_in(look.time, w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, SOFT_CLOCK.0 * s)
        } else {
            self.text_size(look.time, w!("Segoe UI Variable Text"), 12.5 * s)
        }.ok().map(|m| m.0)
    }

    fn text_size_in(&self, text: &str, family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32) -> Result<(f32, f32)> {
        unsafe {
            let f = self.engine.dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self.engine.dwrite.text_layout(&wide, &f, 2000.0, 200.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((m.width, m.height))
        }
    }

}

/// What the now-playing island shows.
pub struct MusicLook<'a> {
    pub rail_lines: &'a [String],
    pub edge: crate::config::Edge,
    pub title: &'a str,
    pub artist: &'a str,
    pub playing: bool,
    /// The album art (None: a music note instead), or no picture at all (`show_art` off).
    pub art: Option<&'a (Vec<u8>, u32, u32)>,
    pub show_art: bool,
    /// The playing app's logo, as a small badge on the cover's corner (None: no badge).
    pub app_icon: Option<&'a (Vec<u8>, u32, u32)>,
    /// The buttons, and which of them work: previous, play/pause, next.
    pub controls: bool,
    pub volume: Option<f32>,
    pub enabled: [bool; 3],
    /// The track of the bar showing how far through the song it is (its fill is the dock's,
    /// so it moves without drawing this again).
    pub bar: bool,
    /// How wide it was made (None: as wide as the song needs).
    pub width: Option<f32>,
    /// Light glass: draw dark instead of white.
    pub ink: bool,
    /// The colours it stands on (across), and how round its glass is.
    pub behind: Option<((crate::cards::Rgb, crate::cards::Rgb), f32)>,
    /// Windows' own symbols on the buttons, and its sizes of text.
    pub symbols: bool,
    /// How far in (0 to 1) the song's name is, that shows only when there's room for it
    /// (see `MusicPlace::roomy`).
    pub named: f32,
    /// Liquid glass's own look: how round its glass is. Its colour fills all of it.
    pub soft: Option<f32>,
    /// How far in (0 to 1) the next and the previous button are there: they come one at a time.
    pub others: [f32; 2],
}

impl MusicLook<'_> {
    /// How big the song and the artist are written.
    fn text_sizes(&self) -> [f32; 2] {
        if self.symbols || self.soft.is_some() { [14.0, 12.0] } else { [12.5, 11.5] }
    }
}

/// Previous, play and next stay in that order in a mirrored window: the first and last change
/// places (the zones are the song, then the three buttons).
fn ltr_buttons(zones: &mut [[f32; 2]]) {
    if crate::lang::rtl() && zones.len() >= 4 {
        zones.swap(1, 3);
    }
}

/// Where everything on the now-playing island goes, in its own pixels.
pub struct MusicPlace {
    pub max: f32,
    pub w: f32,
    /// The narrowest it can be drawn (just the picture and the buttons).
    pub min: f32,
    /// Each zone's [left, right]: the song, then previous, play/pause and next.
    pub zones: Vec<[f32; 2]>,
    /// The album art's square: left, top, side (side 0: none).
    art: [f32; 3],
    /// Where the song's text starts and ends.
    text: [f32; 2],
    /// The middle of the text and the buttons, top to bottom.
    mid: f32,
    /// The bar's track: left, top, right, bottom.
    pub bar: Option<[f32; 4]>,
    pub volume_bar: Option<[f32; 4]>,
    /// There's room for the song's name, not only the picture and the buttons.
    pub roomy: bool,
    /// How opaque the name is, and its bar.
    pub text_a: f32,
    pub bar_a: f32,
    /// The cover: left, top, width, height.
    cover: [f32; 4],
    /// Liquid glass: there's room for the name, for the next button too, and for all three.
    pub fits: [bool; 3],
}

/// Where everything goes on liquid glass's own (see `Gfx::soft_music`). `needed`: for the words.
fn soft_place(look: &MusicLook, h: f32, s: f32, needed: f32, given: Option<f32>) -> MusicPlace {
    let pad = 8.0 * s;
    let a = if look.show_art { h - 2.0 * pad } else { 0.0 };
    let tx = if a > 0.0 { pad + a + 10.0 * s } else { pad + 9.0 * s };
    let (bw, end, before) = (30.0 * s, 10.0 * s, 6.0 * s);
    let all = if look.controls { 3.0 } else { 0.0 };
    let chrome = |buttons: f32| tx + before + buttons.min(all) * bw + end;
    let min = h.round();
    let max = (chrome(3.0) + needed).max(340.0 * s).min(520.0 * s).ceil().max(min);
    let w = given.unwrap_or((chrome(2.0) + needed.min(190.0 * s)).ceil()).clamp(min, max).round();
    let enough = needed.min(74.0 * s);
    // (The others come once the words are whole, so none of them cuts a name.)
    let fits = [w + 0.5 >= chrome(1.0) + enough, w + 0.5 >= chrome(2.0) + needed.min(150.0 * s), w + 0.5 >= chrome(3.0) + needed.min(150.0 * s)];
    let (n, [next, back]) = (cover_aside(look.named), look.others);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let start = w - end - if look.controls { bw * (1.0 + next + back) } else { 0.0 };
    let right = start - before;
    let text_a = if right - tx < 24.0 * s { 0.0 } else { ((look.named - COVER_FIRST) / (1.0 - COVER_FIRST)).clamp(0.0, 1.0) * (1.0 + (right - tx - enough) / (24.0 * s)).clamp(0.0, 1.0) };
    // The first button moves from the middle of the cover to its place at the end.
    let play = lerp(w / 2.0, start + back * bw + bw / 2.0, n);
    let mut zones = vec![[0.0, if look.controls { (play - bw / 2.0 - back * bw).max(0.0) } else { w }]];
    if look.controls {
        let (l, r) = (play - bw / 2.0, play + bw / 2.0);
        zones.extend([[l - back * bw, l], [l, r], [r, r + next * bw]]);
    }
    let cover = [lerp(0.0, pad, n), lerp(0.0, pad, n), lerp(w, a, n), lerp(h, a, n)];
    let bar_in = if look.controls { back } else { n };
    let bar_a = text_a * (bar_in * 2.0 - 1.0).max(0.0);
    let bar = (look.bar && bar_in > 0.0 && right - tx >= 24.0 * s).then(|| {
        let (bh, bottom) = ((3.0 * s).round().max(2.0), (h - pad - s).round());
        [tx, bottom - bh, right - 7.0 * s, bottom]
    });
    let mid = bar.map_or(h / 2.0, |b| lerp(h / 2.0, (pad + b[1] - 2.0 * s) / 2.0, bar_in));
    let volume_bar = look.volume.filter(|_| look.controls && back >= 1.0 && next >= 1.0).map(|_| {
        let bottom = bar.map_or((h / 2.0 + 18.0 * s).round(), |b| b[3]);
        [zones[1][0] + 7.0 * s, bottom - 3.0 * s, zones[3][1] - 7.0 * s, bottom]
    });
    let mut zones = zones;
    ltr_buttons(&mut zones);
    MusicPlace { w, min, max, roomy: fits[0], text_a, bar_a, fits, zones, volume_bar, cover: if a > 0.0 { cover } else { [0.0; 4] }, art: [pad, pad, a], text: if text_a > 0.0 { [tx, right] } else { [0.0; 2] }, mid, bar }
}

/// The cover moves aside in the first part of the way, and the song comes in beside it in the rest.
const COVER_FIRST: f32 = 0.7;

fn cover_aside(named: f32) -> f32 {
    let t = (named / COVER_FIRST).clamp(0.0, 1.0);
    t * (2.0 - t)
}

/// How round a cover is that's `inside` round by its glass (no more than half its own `side`: with
/// the smallest icons it's only a few pixels across).
fn cover_corner(inside: f32, side: f32, s: f32) -> f32 {
    inside.max(6.0 * s).min(side / 2.0)
}

#[test]
fn liquid_music_fits_the_smallest_dock() {
    for h in 16..=70 {
        for s in [0.1, 0.4, 1.0, 1.25, 2.0] {
            for named in [0.0, 0.3, 0.5, 0.71, 0.8, 1.0] {
                let look = MusicLook {
                    rail_lines: &[], edge: crate::config::Edge::Bottom, title: "", artist: "", playing: true, art: None, show_art: true, app_icon: None, controls: true, volume: None,
                    enabled: [true; 3], bar: true, width: None, ink: false, behind: None, symbols: false, named, soft: Some(22.0), others: [named; 2],
                };
                let p = soft_place(&look, h as f32, s, 100.0 * s, None);
                let r = cover_corner(22.0 - p.cover[1], p.cover[2].min(p.cover[3]), s);
                assert!(p.w >= p.min && p.w <= p.max && r <= p.cover[2].min(p.cover[3]) / 2.0 + 0.01, "{h} {s} {named}");
                assert!(p.text[1] == 0.0 || p.cover[0] + p.cover[2] <= p.text[0] + 0.01, "the song starts on its cover: {h} {s} {named}");
            }
        }
    }
}

#[test]
fn liquid_music_fills_its_width_at_every_size() {
    let look = |width: f32, named: f32, others: [f32; 2]| MusicLook {
        rail_lines: &[], edge: crate::config::Edge::Bottom, title: "", artist: "", playing: true, art: None, show_art: true, app_icon: None, controls: true, volume: None,
        enabled: [true; 3], bar: true, width: Some(width), ink: false, behind: None, symbols: false, named, soft: Some(22.0), others,
    };
    for s in [1.0, 1.25, 2.0] {
        for needed in [50.0, 100.0, 300.0] {
            let mut last = 0;
            for w in 70..=340 {
                let w = w as f32 * s;
                let fits = soft_place(&look(w, 0.0, [0.0; 2]), 70.0 * s, s, needed * s, Some(w)).fits;
                let on = |b: bool| if b { 1.0 } else { 0.0 };
                let p = soft_place(&look(w, on(fits[0]), [on(fits[1]), on(fits[2])]), 70.0 * s, s, needed * s, Some(w));
                assert_eq!(p.w, w.round());
                // More room never shows less, and nothing lies over anything else.
                let shown = fits.iter().filter(|f| **f).count();
                assert!(shown >= last && (fits[0] || !fits[1]) && (fits[1] || !fits[2]));
                last = shown;
                if fits[0] {
                    assert!(p.text[0] >= p.cover[0] + p.cover[2] && p.text[1] <= p.zones[1][0] && p.zones[3][1] <= p.w && p.text_a == 1.0);
                } else {
                    assert_eq!(p.cover, [0.0, 0.0, p.w, 70.0 * s]);
                    assert!(((p.zones[2][0] + p.zones[2][1]) / 2.0 - p.w / 2.0).abs() < 0.01);
                }
            }
            assert_eq!(last, 3);
        }
    }
}

// The local x axis runs down the rail. Give the cover, two text lines
// and each transport control their own vertical space. Widths stay stable
// across tracks and when the player gains or loses seek support.
fn rail_music(h: f32, s: f32, art: bool, controls: bool, seek: bool, volume: bool) -> MusicPlace {
    let pad = 10. * s;
    let side = if art { (h - 2. * pad).max(1.) } else { 0. };
    let center = pad + side + if art { 24. } else { 20. } * s;
    let text_half = ((h - 16. * s) / 2.).max(1.);
    let end = center + 22. * s;
    let mut zones = vec![[0., end]];
    let mut cursor = end;
    if controls {
        for _ in 0..3 {
            zones.push([cursor, cursor + 32. * s]);
            cursor += 32. * s;
        }
    }
    let w = (cursor + pad).ceil();
    let track = |from, to| [from, h - 10. * s, to, h - 7. * s];
    MusicPlace {
        w, min: w, max: w, roomy: true, text_a: 1.0, bar_a: 1.0, fits: [true; 3], zones,
        cover: [pad, (h - side) / 2., side, side],
        art: [pad, (h - side) / 2., side],
        text: [center - text_half, center + text_half],
        mid: h / 2. - if seek { 3. * s } else { 0. },
        bar: seek.then(|| track(pad + 6. * s, end - 6. * s)),
        volume_bar: (controls && volume).then(|| track(end + 6. * s, cursor - 6. * s)),
    }
}

#[test]
fn rail_music_has_disjoint_controls_and_stable_extent() {
    for s in [1., 1.25, 2.] {
        for art in [true, false] {
            let p = rail_music(70. * s, s, art, true, true, true);
            assert_eq!(p.w, rail_music(70. * s, s, art, true, false, false).w);
            assert_eq!(p.zones.len(), 4);
            assert!(p.zones.windows(2).all(|z| z[0][1] == z[1][0]));
            assert!(p.bar.unwrap()[2] < p.volume_bar.unwrap()[0]);
            assert!(p.zones[3][1] < p.w);
        }
    }
}

impl Gfx {
    pub fn music_layout(&self, look: &MusicLook, h: f32, s: f32) -> MusicPlace {
        if look.edge.side() {
            let mut p = rail_music(h, s, look.show_art, look.controls, look.bar, look.volume.is_some());
            let extra = look.rail_lines.len() as f32 * 22. * s;
            p.max += 44. * s;
            p.w += extra;
            p.zones[0][1] += extra;
            for zone in &mut p.zones[1..] { zone[0] += extra; zone[1] += extra; }
            if let Some(bar) = &mut p.bar { bar[2] += extra; }
            if let Some(bar) = &mut p.volume_bar { bar[0] += extra; bar[2] += extra; }
            return p;
        }
        if look.soft.is_some() {
            return self.soft_music(look, h, s);
        }
        let a = if look.show_art { (h - 22.0 * s).round().max(16.0 * s) } else { 0.0 };
        let art_top = ((h - a) / 2.0).round();
        let pad = 8.0 * s;
        let measure = |t: &str, size: f32, bold: bool| {
            let f = if bold { w!("Segoe UI Variable Display") } else { w!("Segoe UI Variable Text") };
            self.text_size(t, f, size * s).map_or(0.0, |m| m.0)
        };
        let bw = 32.0 * s;
        let buttons = if look.controls { 2.0 * s + 3.0 * bw } else { 0.0 };
        // Where the song's name begins, and where the picture's part ends without one.
        let (tx, bare) = if a > 0.0 { (pad + 4.0 * s + a + 10.0 * s, pad + 4.0 * s + a + 4.0 * s) } else { (pad + 8.0 * s, pad + 8.0 * s) };
        let [title, artist] = look.text_sizes();
        let needed = (measure(look.title, title, true) + 4.0 * s)
            .max(measure(look.artist, artist, false) + 2.0 * s).ceil().max(40.0 * s);
        let chrome = tx + 6.0 * s + buttons + pad;
        let min = (bare + buttons + pad).ceil();
        let max = (chrome + needed).ceil().min(520.0 * s).max(min);
        // Wide enough for most names, or as wide as it was made.
        let w = look.width.unwrap_or((chrome + needed.min(190.0 * s)).ceil()).clamp(min, max).round();
        // (The name shows once all of it fits, or enough of it to know it by.)
        let roomy = w - chrome >= needed.min(74.0 * s).floor();
        let n = look.named.clamp(0.0, 1.0);
        // First the buttons move aside, then the name comes in (and the other way round as it goes).
        let (n, seen) = ((n * 2.0).min(1.0), (n * 2.0 - 1.0).max(0.0));
        let song_right = tx + (w - chrome).floor().max(0.0) + 6.0 * s;
        // Without the name the buttons share the room there is; with it they stand together at the end.
        let spread = if look.controls { (w - min) / 3.0 } else { 0.0 };
        let lerp = |a: f32, b: f32| a + (b - a) * n;
        let each = lerp(bw + spread, bw);
        let mut x = if look.controls { lerp(bare, song_right) + 2.0 * s } else { w - pad };
        let mut zones = vec![[pad, x]];
        if look.controls {
            for _ in 0..3 {
                zones.push([x, x + each]);
                x += each;
            }
        }
        let shows_text = n > 0.0 && song_right - 6.0 * s - tx >= 24.0 * s;
        // (Gone as its room goes, too.)
        let text_a = if shows_text { seen * (1.0 + (w - chrome - needed.min(74.0 * s)) / (24.0 * s)).clamp(0.0, 1.0) } else { 0.0 };
        // The bar along the bottom of the text and the buttons, level with the art's bottom.
        let bar = (look.bar && shows_text).then(|| {
            let bh = (3.0 * s).round().max(2.0);
            let bottom = if a > 0.0 { art_top + a - 1.0 * s } else { (h / 2.0 + 18.0 * s).round() };
            let right = song_right - 13.0 * s;
            [tx, (bottom - bh).round(), right, (bottom - bh).round() + bh]
        });
        // The text and the buttons sit in the middle of what's above the bar.
        let mid = match bar {
            Some(b) => ((if a > 0.0 { art_top } else { (h / 2.0 - 18.0 * s).round() }) + b[1] - 2.0 * s) / 2.0,
            None => h / 2.0,
        };
        let art_left = pad + 4.0 * s;
        let volume_bar = look.volume.filter(|_|look.controls).map(|_|{
            let bottom = bar.map_or_else(||(h/2.0+18.0*s).round(), |b|b[3]);
            [zones[1][0]+7.0*s, bottom-3.0*s, zones[3][1]-7.0*s, bottom]
        });
        let mut zones = zones;
        ltr_buttons(&mut zones);
        MusicPlace { w, min, max, roomy, text_a, bar_a: text_a, fits: [true; 3], zones, volume_bar, cover: [art_left.round(), art_top, a, a], art: [art_left.round(), art_top, a], text: if shows_text { [tx, song_right - 6.0 * s] } else { [0.0; 2] }, mid, bar }
    }

    /// The same with liquid glass: the cover fills all of it with play on it; with room for it the
    /// cover moves aside for the song, then the next button comes, then the previous one and the bar.
    fn soft_music(&self, look: &MusicLook, h: f32, s: f32) -> MusicPlace {
        let measure = |t: &str, f: PCWSTR, size: f32| self.text_size(t, f, size * s).map_or(0.0, |m| m.0);
        let [title, artist] = look.text_sizes();
        let needed = (measure(look.title, w!("Segoe UI Variable Display"), title) + 4.0 * s)
            .max(measure(look.artist, w!("Segoe UI Variable Text"), artist) + 2.0 * s).ceil().max(40.0 * s);
        let given = look.width;
        soft_place(look, h, s, needed, given)
    }

    pub fn draw_music(&self, surface: &CompositionDrawingSurface, look: &MusicLook, h: f32, s: f32) -> Result<MusicPlace> {
        let place = self.music_layout(look, h, s);
        let zones = &place.zones;
        unsafe {
            surface.Resize(SizeInt32 { Width: place.w.ceil() as i32, Height: h.ceil() as i32 })?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = (|| -> Result<()> {
                let factory = ctx.GetFactory()?;
                let (ox, oy) = (off.x as f32, off.y as f32);
                let v = if look.ink { 0.0 } else { 1.0 };
                let brush = |a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a }, None);
                let mid = oy + place.mid;
                // The buttons sit in the middle, top to bottom.
                let bmid = oy + h / 2.0 - if place.volume_bar.is_some() { 4.0*s } else { 0.0 };
                let format = |family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT, centre: bool| -> Result<IDWriteTextFormat> {
                    let f = self.engine.dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
                    f.SetTextAlignment(if centre { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    if !centre {
                        // Too long: cut with "…".
                        let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                        let sign = self.engine.dwrite.CreateEllipsisTrimmingSign(&f)?;
                        f.SetTrimming(&trim, &sign)?;
                    }
                    Ok(f)
                };
                if let Some(((from, to), radius)) = look.behind {
                    let (gap, r) = crate::widgets::paint::hover_shape(radius, s, h, place.w);
                    let area = D2D_RECT_F { left: ox + gap, top: oy + gap, right: ox + place.w - gap, bottom: oy + h - gap };
                    let stop = |position: f32, c: crate::cards::Rgb| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: 1.0 } };
                    let plain: ID2D1RenderTarget = ctx.cast()?;
                    let stops = plain.CreateGradientStopCollection(&[stop(0.0, from), stop(1.0, to)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                    let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: area.left, y: area.top }, endPoint: D2D_POINT_2F { x: area.right, y: area.bottom } };
                    ctx.SetTransform(&Matrix3x2::identity());
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area, radiusX: r, radiusY: r }, &ctx.CreateLinearGradientBrush(&line, None, &stops)?);
                }
                // The album art (or a note), with rounded corners and a faint edge.
                let (a, [al, at, aw, ah]) = (place.art[2], place.cover);
                // (How far the cover has moved aside for the song.)
                let aside = if look.soft.is_some() { cover_aside(look.named) } else { 1.0 };
                ctx.SetTransform(&upright(look.edge,ox+al+aw*0.5,oy+at+ah*0.5,1.));
                if a > 0.0 {
                    let r = D2D_RECT_F { left: ox + al, top: oy + at, right: ox + al + aw, bottom: oy + at + ah };
                    // (Following the glass's own corners.)
                    let corner = look.soft.map_or(6.0 * s, |round| cover_corner(round - at, aw.min(ah), s));
                    let round = D2D1_ROUNDED_RECT { rect: r, radiusX: corner, radiusY: corner };
                    let drawn = look.art.is_some_and(|(px, iw, ih)| {
                        if !valid_bgra(px, *iw, *ih) { return false; }
                        let props = D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                            dpiX: 96.0,
                            dpiY: 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                            colorContext: ManuallyDrop::new(None),
                        };
                        let Ok(bmp) = ctx.CreateBitmap(D2D_SIZE_U { width: *iw, height: *ih }, Some(px.as_ptr() as *const _), iw * 4, &props) else { return false };
                        // Filled, cropped from the middle.
                        let k = (aw / *iw as f32).max(ah / *ih as f32);
                        let (cx, cy) = ((*iw as f32 - aw / k) / 2.0, (*ih as f32 - ah / k) / 2.0);
                        let Ok(b) = ctx.CreateBitmapBrush(&bmp, None, None) else { return false };
                        b.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
                        b.SetTransform(&(Matrix3x2::translation(-cx, -cy) * Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: 0.0, M32: 0.0 } * Matrix3x2::translation(r.left, r.top)));
                        ctx.FillRoundedRectangle(&round, &b);
                        true
                    });
                    if !drawn {
                        ctx.FillRoundedRectangle(&round, &brush(0.12)?);
                        let note = format(w!("Segoe Fluent Icons"), (a * 0.42).round(), DWRITE_FONT_WEIGHT_NORMAL, true)?;
                        let g: Vec<u16> = "\u{E8D6}".encode_utf16().collect();
                        ctx.say(&g, &note, &r, &brush(0.8 * aside)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    }
                    let edge = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: r.left + 0.5, top: r.top + 0.5, right: r.right - 0.5, bottom: r.bottom - 0.5 }, radiusX: corner, radiusY: corner };
                    ctx.DrawRoundedRectangle(&edge, &ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, None)?, 1.0, None);
                    if aside < 1.0 {
                        // (So the button on it can be seen, whatever the cover.)
                        ctx.FillRoundedRectangle(&round, &ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.32 * (1.0 - aside) }, None)?);
                    }
                    // The playing app's logo: a small badge on the bottom-right corner, over a
                    // soft dark shadow so it shows on any cover.
                    if let Some((px, iw, ih)) = look.app_icon.filter(|_| aside > 0.0) {
                        let side = (a * 0.42).round();
                        let (bl, bt) = (r.right - side + 3.0 * s, r.bottom - side + 3.0 * s);
                        for (grow, alpha) in [(3.0 * s, 0.18), (1.5 * s, 0.30)] {
                            let shadow = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: bl - grow, top: bt - grow + 1.0 * s, right: bl + side + grow, bottom: bt + side + grow + 1.0 * s },
                                radiusX: side * 0.3 + grow,
                                radiusY: side * 0.3 + grow,
                            };
                            ctx.FillRoundedRectangle(&shadow, &ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: alpha * aside }, None)?);
                        }
                        let props = D2D1_BITMAP_PROPERTIES1 {
                            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                            dpiX: 96.0,
                            dpiY: 96.0,
                            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                            colorContext: ManuallyDrop::new(None),
                        };
                        if valid_bgra(px, *iw, *ih) {
                            if let Ok(bmp) = ctx.CreateBitmap(D2D_SIZE_U { width: *iw, height: *ih }, Some(px.as_ptr() as *const _), iw * 4, &props) {
                                let k = side / (*iw).max(*ih) as f32;
                                let (dw, dh) = (*iw as f32 * k, *ih as f32 * k);
                                let dest = D2D_RECT_F { left: bl + (side - dw) / 2.0, top: bt + (side - dh) / 2.0, right: bl + (side + dw) / 2.0, bottom: bt + (side + dh) / 2.0 };
                                ctx.show_bitmap(&bmp, Some(&dest), aside, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None);
                            }
                        }
                    }
                }
                // The song and the artist, one above the other.
                let text_a = place.text_a;
                if place.text[1] > place.text[0] && text_a > 0.0 {
                    let [title, artist] = look.text_sizes();
                    let (left, right) = (ox + place.text[0], ox + place.text[1]);
                    ctx.SetTransform(&upright(look.edge,(left+right)*0.5,mid,((h-18.*s)/(right-left)).min(1.)));
                    let title_f = format(w!("Segoe UI Variable Display"), title * s, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?;
                    let artist_f = format(w!("Segoe UI Variable Text"), artist * s, DWRITE_FONT_WEIGHT_NORMAL, false)?;
                    if look.edge.side() {
                        title_f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                        artist_f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    }
                    let both = !look.artist.is_empty();
                    let title_box = if both { D2D_RECT_F { left, top: mid - 20.0 * s, right, bottom: mid + 3.5 * s } } else { D2D_RECT_F { left, top: mid - 13.0 * s, right, bottom: mid + 13.0 * s } };
                    let t: Vec<u16> = look.title.encode_utf16().collect();
                    ctx.say(&t, &title_f, &title_box, &brush(0.96 * text_a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                    if both {
                        let t: Vec<u16> = look.artist.encode_utf16().collect();
                        let r = D2D_RECT_F { left, top: mid - 2.0 * s, right, bottom: mid + 19.5 * s };
                        ctx.say(&t, &artist_f, &r, &brush(if look.soft.is_some() && look.ink { 0.94 } else if look.symbols || look.soft.is_some() { 0.78 } else { 0.62 } * text_a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                    }
                }
                for (i, line) in look.rail_lines.iter().enumerate() {
                    let cx = ox + (place.text[0] + place.text[1]) * 0.5 + (30. + 22. * i as f32) * s;
                    ctx.SetTransform(&upright(look.edge, cx, mid, 1.));
                    let font = format(w!("Segoe UI Variable Text"), 11.5 * s, DWRITE_FONT_WEIGHT_NORMAL, false)?;
                    font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    let half = (place.text[1] - place.text[0]) * 0.5;
                    let rect = D2D_RECT_F { left:cx-half, right:cx+half, top:mid-10.*s, bottom:mid+10.*s };
                    ctx.say(&line.encode_utf16().collect::<Vec<_>>(), &font, &rect, &brush(0.83)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                }
                // Previous, play/pause, next: solid, softly rounded shapes.
                if look.controls {
                    let tri = |x0: f32, x1: f32, cy: f32, half: f32| -> Result<ID2D1PathGeometry> {
                        // Pointing right when x1 > x0, left when x1 < x0.
                        let r = 1.6 * s;
                        if x1 > x0 {
                            rounded_polygon(&factory, &[((x0, cy - half), r), ((x1, cy), r), ((x0, cy + half), r)])
                        } else {
                            rounded_polygon(&factory, &[((x0, cy - half), r), ((x0, cy + half), r), ((x1, cy), r)])
                        }
                    };
                    for i in 0..3 {
                        let Some(z) = zones.get(i + 1) else { continue };
                        let there = if look.soft.is_none() { 1.0 } else { [(look.others[1] * 2.0 - 1.0).max(0.0), 1.0, (look.others[0] * 2.0 - 1.0).max(0.0)][i] };
                        if there <= 0.0 { continue; }
                        // (White on the cover, whatever it is beside it.)
                        let v = if look.ink { 1.0 - aside } else { 1.0 };
                        let ink = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a: if look.enabled[i] { 0.96 } else { 0.3 } * there }, None)?;
                        let cx = ox + (z[0] + z[1]) / 2.0;
                        ctx.SetTransform(&upright(look.edge,cx,bmid,1.));
                        if look.symbols {
                            let sign: Vec<u16> = ["\u{F8AC}", if look.playing { "\u{F8AE}" } else { "\u{F5B0}" }, "\u{F8AD}"][i].encode_utf16().collect();
                            let font = format(w!("Segoe Fluent Icons"), 16.0 * s, DWRITE_FONT_WEIGHT_NORMAL, true)?;
                            let r = D2D_RECT_F { left: cx - 14.0 * s, top: bmid - 14.0 * s, right: cx + 14.0 * s, bottom: bmid + 14.0 * s };
                            ctx.say(&sign, &font, &r, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                            continue;
                        }
                        let shapes: Vec<ID2D1PathGeometry> = match i {
                            0 => vec![tri(cx, cx - 8.5 * s, bmid, 5.8 * s)?, tri(cx + 8.5 * s, cx, bmid, 5.8 * s)?],
                            2 => vec![tri(cx - 8.5 * s, cx, bmid, 5.8 * s)?, tri(cx, cx + 8.5 * s, bmid, 5.8 * s)?],
                            _ if look.playing => {
                                for dx in [-4.75 * s, 1.75 * s] {
                                    let bar = D2D_RECT_F { left: cx + dx, top: bmid - 7.0 * s, right: cx + dx + 3.5 * s, bottom: bmid + 7.0 * s };
                                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar, radiusX: 1.2 * s, radiusY: 1.2 * s }, &ink);
                                }
                                vec![]
                            }
                            _ => vec![tri(cx - 4.5 * s, cx + 7.5 * s, bmid, 7.5 * s)?],
                        };
                        for g in shapes {
                            ctx.FillGeometry(&g, &ink, None::<&ID2D1Brush>);
                        }
                    }
                }
                ctx.SetTransform(&Matrix3x2::identity());
                if let (Some(b), Some(level)) = (place.volume_bar, look.volume) {
                    let r = (b[3]-b[1])*0.5;
                    let rect = D2D_RECT_F { left:ox+b[0], top:oy+b[1], right:ox+b[2], bottom:oy+b[3] };
                    let end=rect.left+(rect.right-rect.left)*level;
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX:r, radiusY:r }, &brush(0.22)?);
                    if level>0.0 {
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect:D2D_RECT_F{right:end,..rect}, radiusX:r, radiusY:r }, &brush(0.92)?);
                    }
                    ctx.FillEllipse(&D2D1_ELLIPSE{point:D2D_POINT_2F{x:end,y:rect.top+r},radiusX:3.6*s,radiusY:3.6*s},&brush(1.0)?);
                }
                // The bar's track (the dock draws how far along it is on top).
                if let Some(b) = place.bar {
                    let r = (b[3] - b[1]) / 2.0;
                    let rect = D2D_RECT_F { left: ox + b[0], top: oy + b[1], right: ox + b[2], bottom: oy + b[3] };
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r }, &brush(0.2 * place.bar_a)?);
                }
                Ok(())
            })();
            drawing.end()?;
            result?;
        }
        Ok(place)
    }
}

/// The surface size, in pixels, for a `w` by `h` piece of the status area drawn at `density`.
pub fn status_surface_px(w: f32, h: f32, density: f32) -> (i32, i32) {
    (((w * density).ceil() as i32).max(1), ((h * density).ceil() as i32).max(1))
}

/// The size to give the visual showing such a surface, so the compositor shows it pixel for
/// pixel (no resampling, which is what blurs the text).
pub fn status_surface_size(w: f32, h: f32, density: f32) -> (f32, f32) {
    let (pw, ph) = status_surface_px(w, h, density);
    (pw as f32 / density, ph as f32 / density)
}

/// The place nearest to `v` that lands on a whole screen pixel when shown at `density`. Between
/// two pixels a picture is blended across both, which blurs it even at its exact size.
pub fn whole_pixel(v: f32, density: f32) -> f32 {
    (v * density).round() / density
}

/// The battery's charge colour (Windows' success, caution and critical colours): green while
/// charging or above 20%, amber at 20% or less, red at 10% or less. Darker on light glass.
pub fn battery_colour(pct: u8, plugged: bool, ink: bool) -> D2D1_COLOR_F {
    let rgb = |c: u32| D2D1_COLOR_F { r: ((c >> 16) & 255) as f32 / 255., g: ((c >> 8) & 255) as f32 / 255., b: (c & 255) as f32 / 255., a: 1.0 };
    let (dark_glass, light_glass) = if plugged || pct > 20 {
        (0x6CCB5F, 0x0F7B0F)
    } else if pct > 10 {
        (0xFCE100, 0x9D5D00)
    } else {
        (0xFF99A4, 0xC42B1C)
    };
    rgb(if ink { light_glass } else { dark_glass })
}

/// Small text for the status area, as Windows' taskbar clock draws it: natural (symmetric)
/// greyscale smoothing so the font keeps its shape, but grid-fitted vertically and with extra
/// greyscale contrast, so strokes come out solid white rather than half-grey. (GDI-classic
/// rendering was crisp but made Segoe UI Variable thin and spindly.)
pub(crate) unsafe fn crisp_text(ctx: &ID2D1DeviceContext, dwrite: &IDWriteFactory) {
    unsafe {
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        if let Ok(f2) = dwrite.cast::<IDWriteFactory2>() {
            if let Ok(p) = f2.CreateCustomRenderingParams(1.8, 1.0, 1.0, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_GRID_FIT_MODE_ENABLED) {
                ctx.SetTextRenderingParams(&p);
            }
        }
    }
}

/// A side dock's clock "12:53:53 PM" as ("12:53:53", "PM"): the marker after the last space,
/// when it has no digits (AM/PM in any language). None for a 24-hour clock.
pub fn side_clock_split(time: &str) -> Option<(&str, &str)> {
    let (main, mark) = time.trim().rsplit_once(' ')?;
    (!mark.is_empty() && !mark.chars().any(|c| c.is_ascii_digit()) && main.chars().any(|c| c.is_ascii_digit())).then_some((main.trim_end(), mark))
}

/// The hover or open highlight of zone `i`: where it goes along the status area and its corner
/// radius, as [left, right, radius]. On a side dock the end zones' highlights sit 4 px inside
/// the glass all round and take its curve (`end_r`) on all four corners, centred on what they
/// show; the others keep a small 6 px.
pub fn status_highlight(side: bool, zones: &[[f32; 2]], i: usize, w: f32, end_r: f32, s: f32) -> [f32; 3] {
    let z = zones[i];
    let [l, r] = if side && i == 0 {
        [4. * s, z[0] + z[1] - 4. * s]
    } else if side && i + 1 == zones.len() {
        [z[0] + z[1] - (w - 4. * s), w - 4. * s]
    } else {
        return [z[0] + s, (z[1] - s).max(z[0] + s + 1.), 6. * s];
    };
    [l, r.max(l + 1.), end_r.min((r - l) / 2.).max(0.)]
}

/// A side dock's arrow zone: tall enough for a highlight with the glass's full curve at both
/// ends and a straight part between them. The next zone starts where it ends: over a gap
/// between zones nothing is pointed at, and the highlight would blink out instead of gliding.
fn side_arrow_zone(end_r: f32, s: f32) -> [f32; 2] {
    [4. * s, 4. * s + (2. * end_r + 8. * s).max(40. * s)]
}

/// The keyboard language's letters, as big as the clock's.
const LANGUAGE_FONT: f32 = 12.5;

/// Length of one stacked network/sound/battery row on a side dock, in DIPs.
const SIDE_STACK_ROW: f32 = 28.0;

/// Width of one network/sound/battery glyph slot, and the system zone's padding, in DIPs.
const SYS_SLOT: f32 = 22.0;
const SYS_PAD: f32 = 10.0;

impl Gfx {
    /// Where each zone of the status area goes: its width and each zone's [left, right].
    pub fn status_layout(&self, look: &StatusLook, s: f32) -> (f32, Vec<[f32; 2]>) {
        let mut zones = Vec::new();
        let mut x = 6.0 * s;
        if look.overflow && look.edge.side() {
            let arrow = side_arrow_zone(look.end_r, s);
            zones.push(arrow);
            x = arrow[1];
        } else if look.overflow {
            zones.push([x, x + 28.0 * s]);
            x += 28.0 * s;
        }
        let tray_step = if look.edge.side() { 36. } else { 32. } * s;
        for _ in &look.tray {
            zones.push([x, x + tray_step]);
            x += tray_step;
        }
        // As wide as on Windows' taskbar, whichever language is in use: only long letters need more.
        if let Some((code, variant)) = look.language {
            let room = if look.edge.side() {
                42. * s
            } else {
                let wide = [code, variant].map(|t| self.text_size(t, w!("Segoe UI Variable Text"), LANGUAGE_FONT * s).map_or(0.0, |t| t.0)).into_iter().fold(0.0, f32::max);
                (44.0 * s).max(wide + 14.0 * s)
            };
            zones.push([x, x + room]);
            x += room;
        }
        // Side docks use a single Quick Settings row and a fixed clock cell.
        // A notification or a different number of digits must not move the dock.
        if look.edge.side() {
            // Room above and below the icons' row so it doesn't crowd the arrow or the clock.
            // Stacked, each icon gets a row of its own.
            let sys_w = if look.stack { SIDE_STACK_ROW * s * look.glyphs.len().max(1) as f32 + 12. * s } else { 42. * s };
            zones.push([x, x + sys_w]);
            x += sys_w;
            // With an AM/PM marker the clock takes three lines (see `side_clock_lines`).
            let clock = if side_clock_split(look.time).is_some() { 62. } else { 50. } * s;
            zones.push([x, x + clock]);
            return ((x + clock + 6. * s).ceil(), zones);
        }
        // Network, sound and battery sit close together as one group (~15-wide glyphs in 22-wide
        // slots), with roomy padding so the group stands apart from the tray icons and the clock.
        let sys_w = SYS_SLOT * s * look.glyphs.len() as f32 + 2.0 * SYS_PAD * s;
        zones.push([x, x + sys_w]);
        x += sys_w;
        let font = 12.5 * s;
        let tw = self.time_width(look, s).unwrap_or(40.0 * s);
        let dw = self.text_size(look.date, w!("Segoe UI Variable Text"), font).map(|t| t.0).unwrap_or(60.0 * s);
        // Room either side of the time for the notifications dot (it sits just after the time).
        let clock_w = (dw.max(tw + 20.0 * s) + 8.0 * s).ceil();
        zones.push([x, x + clock_w]);
        // The clock ends as far from the right edge as the first icon starts from the left.
        x += clock_w + 10.0 * s;
        (x.ceil(), zones)
    }

    /// Draws the status area's back layer into `surface` (resizing it to fit): the hover
    /// highlight and the overflow button. The tray icons and the system icons with the clock
    /// are pieces of their own (`draw_tray_icon`, `draw_status_tail`), so they can slide when
    /// icons come, go or are moved. Returns its width and zones.
    ///
    /// `density` is how many screen pixels one dock pixel ends up as (below 1 on a side rail
    /// the compositor shrinks to fit the screen): the surface is drawn at that size, so the
    /// compositor shows it pixel for pixel instead of resampling it. Size the visual with
    /// `status_surface_size`.
    pub fn draw_status(&self, surface: &CompositionDrawingSurface, look: &StatusLook, h: f32, s: f32, density: f32) -> Result<(f32, Vec<[f32; 2]>)> {
        let (w, zones) = self.status_layout(look, s);
        unsafe {
            let (pw, ph) = status_surface_px(w, h, density);
            surface.Resize(SizeInt32 { Width: pw, Height: ph })?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0 * density, 96.0 * density);
            crisp_text(&ctx, &self.engine.dwrite);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = (|| -> Result<()> {
                let (ox, oy) = (off.x as f32 / density, off.y as f32 / density);
                let v = if look.ink { 0.0 } else { 1.0 };
                let brush = |a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a }, None);
                // Hover highlight (WinUI subtle fill), pill-shaped like the taskbar's.
                let pill_h = if look.edge.side() { h - 8. * s } else { (h - 14.0 * s).min(44.0 * s) };
                let pill_top = (h - pill_h) / 2.0;
                // What opened a panel stays lit while it is open, as if still pointed at.
                let lit = look.lit.filter(|&i| look.hover != Some(i)).filter(|&i| i < zones.len());
                if let Some(i) = lit {
                    let [l, r, radius] = status_highlight(look.edge.side(), &zones, i, w, look.end_r, s);
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: ox + l, top: oy + pill_top, right: ox + r, bottom: oy + pill_top + pill_h },
                            radiusX: radius,
                            radiusY: radius,
                        },
                        &brush(0.08)?,
                    );
                }
                let white = brush(0.96)?;
                let centred = |family: PCWSTR, size: f32| -> Result<IDWriteTextFormat> {
                    let f = self.engine.dwrite.text_format(family, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
                    f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    Ok(f)
                };
                // The overflow button: an arrow, like the taskbar's.
                if look.overflow {
                    let chevron = centred(w!("Segoe Fluent Icons"), 12.0 * s)?;
                    let z = zones[0];
                    ctx.SetTransform(&upright(look.edge,ox+(z[0]+z[1])*0.5,oy+h*0.5,1.));
                    let arrow = match look.edge {
                        crate::config::Edge::Bottom => if look.overflow_open { "\u{E70D}" } else { "\u{E70E}" },
                        edge if (edge == crate::config::Edge::Left) != look.overflow_open => "\u{E76C}",
                        _ => "\u{E76B}",
                    };
                    let g: Vec<u16> = arrow.encode_utf16().collect();
                    ctx.say(&g, &chevron, &D2D_RECT_F { left: ox + z[0], top: oy, right: ox + z[1], bottom: oy + h }, &white, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                }
                Ok(())
            })();
            drawing.end()?;
            result?;
        }
        Ok((w, zones))
    }

    /// Where the piece with the system icons and the clock starts in the status area (on a
    /// whole pixel, so its text stays crisp), and how wide it is.
    pub fn status_tail_span(look: &StatusLook, zones: &[[f32; 2]]) -> (f32, f32) {
        let sys = zones[look.tail()];
        let end = zones.last().map_or(sys[1], |z| z[1]);
        let left = sys[0].floor();
        (left, (end - left).ceil() + 1.0)
    }

    /// Draws the network, sound and battery icons and the clock into `surface` (resizing it to
    /// fit): the piece of the status area from `status_tail_span`.
    /// `density` as for `draw_status`.
    pub fn draw_status_tail(&self, surface: &CompositionDrawingSurface, look: &StatusLook, zones: &[[f32; 2]], h: f32, s: f32, density: f32) -> Result<()> {
        let (left, w) = Self::status_tail_span(look, zones);
        unsafe {
            let (pw, ph) = status_surface_px(w, h, density);
            surface.Resize(SizeInt32 { Width: pw, Height: ph })?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0*density, 96.0*density);
            crisp_text(&ctx, &self.engine.dwrite);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let result = (|| -> Result<()> {
                // Zones are in status-area units; this piece starts at `left`.
                let (ox, oy) = (off.x as f32 / density - left, off.y as f32 / density);
                let v = if look.ink { 0.0 } else { 1.0 };
                let white = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a: 1.0 }, None)?;
                let dim = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: v, g: v, b: v, a: 0.78 }, None)?;
                let centred_in = |family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32| -> Result<IDWriteTextFormat> {
                    let f = self.engine.dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, crate::lang::locale())?;
                    f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    Ok(f)
                };
                let centred = |family: PCWSTR, size: f32| centred_in(family, DWRITE_FONT_WEIGHT_NORMAL, size);
                let side = look.edge.side();
                let sz = zones[look.system()];
                let count = look.glyphs.len().max(1) as f32;
                // Across a side rail the icons share one row: keep a clear gap between them
                // (glyphs a few pixels smaller than their slots) rather than filling the row.
                let stacked = side && look.stack;
                let step = if stacked { SIDE_STACK_ROW * s } else if side { ((h - 12. * s) / count).min(24. * s) } else { SYS_SLOT * s };
                // Windows' taskbar draws these at 16 px (at 100%).
                let glyph_size = if stacked { 18. * s } else if side { (step - 4.5 * s).min(17. * s).max(s) } else { 16. * s };
                let glyphs = centred(w!("Segoe Fluent Icons"), glyph_size)?;
                let mid = oy + h * 0.5;
                // In a dock too low for two lines (the smallest icons, no thickness) they're drawn
                // smaller, so the date stays clear of the edge.
                let fit = if side { 1.0 } else { (h / (36. * s)).min(1.0) };
                let sys_center = ox + (sz[0] + sz[1]) * 0.5;
                if let Some((code, variant)) = look.language {
                    let z = zones[look.tail()];
                    let cx = ox + (z[0] + z[1]) * 0.5;
                    ctx.SetTransform(&upright(look.edge, cx, mid, 1.));
                    let text = centred(w!("Segoe UI Variable Text"), LANGUAGE_FONT * s * fit)?;
                    let lines = if variant.is_empty() { vec![(code, 0.0)] } else { vec![(code, -8.5 * fit), (variant, 8.5 * fit)] };
                    for (t, dy) in lines {
                        let y = mid + dy * s;
                        let wide: Vec<u16> = t.encode_utf16().collect();
                        ctx.say(&wide, &text, &D2D_RECT_F { left: cx - 40.0 * s, right: cx + 40.0 * s, top: y - 8.5 * s, bottom: y + 8.5 * s }, &white, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    }
                }
                // Rotate the group as a unit so its icons share a horizontal row.
                ctx.SetTransform(&upright(look.edge, sys_center, mid, 1.));
                let last = look.glyphs.len().saturating_sub(1);
                for (k, g) in look.glyphs.iter().enumerate() {
                    let left = sys_center + (k as f32 - count * 0.5) * step;
                    let rect = if stacked {
                        // Its own row along the rail: turned upright about its own centre.
                        let c = left + step * 0.5;
                        ctx.SetTransform(&upright(look.edge, c, mid, 1.));
                        D2D_RECT_F { left, top: mid - step * 0.5, right: left + step, bottom: mid + step * 0.5 }
                    } else {
                        D2D_RECT_F { left, top: oy, right: left + step, bottom: oy + h }
                    };
                    let wide: Vec<u16> = g.encode_utf16().collect();
                    match look.battery.filter(|_| k == last) {
                        Some((pct, plugged)) => {
                            // The battery in colour: its glyph (frame and charge) in the charge's
                            // colour, then the empty frame (with the plug's bolt) over it in
                            // white, so only the charge inside is coloured.
                            let fill = ctx.CreateSolidColorBrush(&battery_colour(pct, plugged, look.ink), None)?;
                            ctx.say(&wide, &glyphs, &rect, &fill, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                            let frame: Vec<u16> = (if plugged { "\u{EBAB}" } else { "\u{EBA0}" }).encode_utf16().collect();
                            ctx.say(&frame, &glyphs, &rect, &white, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                        }
                        None => ctx.say(&wide, &glyphs, &rect, &white, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL),
                    }
                }
                let cz = zones[look.system() + 1];
                let cx = ox + (cz[0] + cz[1]) * 0.5;
                ctx.SetTransform(&upright(look.edge, cx, mid, 1.));
                // Across a side rail "12:53:53 PM" would have to shrink to fit: the time keeps
                // its size and the AM/PM marker gets a small line of its own under it.
                let split = side.then(|| side_clock_split(look.time)).flatten();
                let lines: Vec<(&str, f32, f32)> = match (side, split) {
                    (true, Some((time, mark))) => vec![(time, 15., -17.), (mark, 10.5, -3.), (look.date, 11.5, 10.)],
                    (true, None) => vec![(look.time, 15., -12.), (look.date, 11.5, 5.)],
                    _ if look.soft => vec![(look.time, SOFT_CLOCK.0, SOFT_CLOCK.1), (look.date, SOFT_CLOCK.2, SOFT_CLOCK.3)],
                    _ => vec![(look.time, 12.5, -8.5), (look.date, 12.5, 8.5)],
                };
                for (i, (t, font, dy)) in lines.into_iter().enumerate() {
                    let (size, width, y) = if side {
                        let font = font * s;
                        let room = (h - 4. * s).max(s);
                        let measured = self.text_size(t, w!("Segoe UI Variable Text"), font).map_or(room, |m| m.0);
                        (font * (room / measured.max(1.)).min(1.), h, mid + dy * s)
                    } else {
                        (font * s * fit, cz[1] - cz[0], mid + dy * s * fit)
                    };
                    let (bold, quiet) = (look.soft && i == 0, look.soft && i == 1);
                    let text = if bold { centred_in(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, size)? } else { centred(w!("Segoe UI Variable Text"), size)? };
                    let wide: Vec<u16> = t.encode_utf16().collect();
                    let rect = D2D_RECT_F { left: cx - width * 0.5, right: cx + width * 0.5, top: y - 8.5 * s * fit, bottom: y + 8.5 * s * fit };
                    ctx.say(&wide, &text, &rect, if quiet { &dim } else { &white }, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                }
                if look.dot {
                    // Reserve space below the date instead of shrinking the time.
                    let (x, y) = if side {
                        (cx, mid + if split.is_some() { 24. } else { 18. } * s)
                    } else {
                        let tw = self.time_width(look, s).unwrap_or(40. * s);
                        (cx + tw * 0.5 + 7. * s, mid + if look.soft { SOFT_CLOCK.1 } else { -8.5 } * s * fit)
                    };
                    let (_, accent) = crate::settings::theme();
                    let dot = ctx.CreateSolidColorBrush(&accent, None)?;
                    ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: 3. * s, radiusY: 3. * s }, &dot);
                }
                Ok(())
            })();
            drawing.end()?;
            result?;
        }
        Ok(())
    }

    /// How big a tray icon is drawn, in pixels. Sharp: an icon that is already about the right
    /// size is drawn pixel for pixel; only ones far off are resized.
    pub fn tray_icon_px(img: Option<&(Vec<u8>, u32, u32)>, s: f32) -> f32 {
        let icon = (18.0 * s).round();
        match img {
            Some((_, iw, ih)) if (*iw as f32) <= icon && (*iw as f32) >= icon * 0.8 && iw == ih => *iw as f32,
            _ => icon,
        }
    }

    /// Draws one tray icon into `surface`, resized to a `size` square.
    pub fn draw_tray_icon(&self, surface: &CompositionDrawingSurface, img: &(Vec<u8>, u32, u32), size: f32) -> Result<()> {
        let (px, iw, ih) = img;
        if !valid_bgra(px, *iw, *ih) {
            return Ok(());
        }
        unsafe {
            surface.Resize(SizeInt32 { Width: size as i32, Height: size as i32 })?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, self.mirrored())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: ManuallyDrop::new(None),
            };
            if let Ok(bmp) = ctx.CreateBitmap(D2D_SIZE_U { width: *iw, height: *ih }, Some(px.as_ptr() as *const _), iw * 4, &props) {
                let (x, y) = (off.x as f32, off.y as f32);
                ctx.show_bitmap(&bmp, Some(&D2D_RECT_F { left: x, top: y, right: x + size, bottom: y + size }), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None);
            }
            drawing.end()?;
        }
        Ok(())
    }
}

/// How big a preview's × button is, in whole pixels at scale `s`.
pub fn preview_close_px(s: f32) -> i32 {
    (28.0 * s).round() as i32
}

/// One window in the preview card, in card pixels: [left, top, right, bottom].
pub struct CardTile {
    pub rect: [f32; 4],
    pub close: [f32; 4],
    pub title: String,
}

/// How icons are framed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IconShape {
    /// Each app's own icon, untouched.
    Original,
    /// Every icon on the same smooth rounded-square tile.
    Squircle,
    /// Every icon on the same round tile.
    Circle,
    /// A classic rounded rectangle (plain circular corners).
    Rounded,
    /// A square with only slightly softened corners.
    Square,
    /// A rounded hexagon, point up.
    Hexagon,
    /// Round on three corners, nearly square on the bottom-right one.
    Teardrop,
    /// Big round corners top-left and bottom-right, small ones on the others.
    Leaf,
}

impl IconShape {
    /// Every shape: what the settings file calls it, and what the menus call it.
    pub const ALL: [(IconShape, &'static str, &'static str); 7] = [
        (IconShape::Squircle, "squircle", crate::lang::nt!("Squircle")),
        (IconShape::Rounded, "rounded", crate::lang::nt!("Rounded square")),
        (IconShape::Square, "square", crate::lang::nt!("Square")),
        (IconShape::Circle, "circle", crate::lang::nt!("Circle")),
        (IconShape::Hexagon, "hexagon", crate::lang::nt!("Hexagon")),
        (IconShape::Teardrop, "teardrop", crate::lang::nt!("Teardrop")),
        (IconShape::Leaf, "leaf", crate::lang::nt!("Leaf")),
    ];

    pub fn from_setting(s: &str) -> IconShape {
        match s.trim().to_lowercase().as_str() {
            "original" | "none" => IconShape::Original,
            "circle" | "round" => IconShape::Circle,
            "rounded" | "rounded square" | "rounded-square" => IconShape::Rounded,
            "square" => IconShape::Square,
            "hexagon" | "hex" => IconShape::Hexagon,
            "teardrop" | "drop" => IconShape::Teardrop,
            "leaf" => IconShape::Leaf,
            _ => IconShape::Squircle,
        }
    }

    /// The name the settings file uses for it.
    pub fn setting(self) -> &'static str {
        IconShape::ALL.iter().find(|s| s.0 == self).map_or("squircle", |s| s.1)
    }

    /// How much of the tile a loose glyph (one that doesn't fill a square) may take: less on
    /// shapes that leave less room in their middle.
    fn content(self) -> f32 {
        match self {
            IconShape::Circle => 0.64,
            IconShape::Hexagon => 0.58,
            IconShape::Teardrop | IconShape::Leaf => 0.66,
            IconShape::Square => 0.72,
            _ => 0.70,
        }
    }
}

/// What an icon looks like: where its visible part is and what colours it has.
struct IconInfo {
    /// Visible area [left, top, right, bottom] in pixels (transparent padding trimmed).
    bbox: [f32; 4],
    /// Already a solid square (fills its visible area), so it can be trimmed to the tile.
    full_bleed: bool,
    /// A solid disc or rounded shape with one colour all round its outline: that colour
    /// becomes the tile and the shape melts into it.
    badge: bool,
    /// The icon is a tile of its own (a filled square, rounded or not) without a plain
    /// background, such as a photo or a game's cover: it fills the dock's tile as it is.
    picture: bool,
    /// The background colour fitted along its outline: at its top left corner, and how much it
    /// changes from left to right and from top to bottom.
    back: [[f32; 3]; 3],
    /// Where the mark on a plain background is, unless it runs off the icon's edge.
    mark: Option<[f32; 4]>,
    /// Average colour of the visible pixels, 0..1 RGB.
    avg: [f32; 3],
    /// Average colour along the edges of the visible area.
    edge: [f32; 3],
}

impl IconInfo {
    /// Its plain background covers the whole tile, and only the mark on it is drawn.
    fn plain_back(&self) -> bool {
        self.full_bleed || self.badge
    }

    /// The fitted background colour at (`x`, `y`) in pixels.
    fn back_at(&self, x: f32, y: f32) -> [f32; 3] {
        let [l, t, r, b] = self.bbox;
        let (u, v) = (((x - l) / (r - l).max(1.0)).clamp(0.0, 1.0), ((y - t) / (b - t).max(1.0)).clamp(0.0, 1.0));
        std::array::from_fn(|k| (self.back[0][k] + self.back[1][k] * u + self.back[2][k] * v).clamp(0.0, 1.0))
    }

    /// How much the background changes across the icon.
    fn slope(&self) -> f32 {
        (0..3).map(|k| self.back[1][k].hypot(self.back[2][k])).fold(0.0, f32::max)
    }

    /// The fitted background as a gradient: its two end colours, and where it starts and ends
    /// in the unit square.
    fn back_gradient(&self) -> ([[f32; 3]; 2], [(f32, f32); 2]) {
        // Follow the channel that changes most. Slight drifts sideways count as top to bottom.
        let k = (0..3).max_by(|&a, &b| {
            let size = |k: usize| self.back[1][k].hypot(self.back[2][k]);
            size(a).total_cmp(&size(b))
        }).unwrap_or(0);
        let (mut dx, mut dy) = (self.back[1][k], self.back[2][k]);
        if dx.abs() < 0.10 { (dx, dy) = (0.0, 1.0); }
        let len = dx.hypot(dy).max(1e-6);
        let (dx, dy) = (dx / len, dy / len);
        let reach = (dx.abs() + dy.abs()) / 2.0;
        let ends = [(0.5 - dx * reach, 0.5 - dy * reach), (0.5 + dx * reach, 0.5 + dy * reach)];
        let colours = ends.map(|(u, v)| std::array::from_fn(|k| (self.back[0][k] + self.back[1][k] * u + self.back[2][k] * v).clamp(0.0, 1.0)));
        (colours, ends)
    }
}

// Only the highlighted close button has its own red background.
fn preview_ink(dark: bool, on_red: bool) -> f32 {
    if dark || on_red { 1.0 } else { 0.0 }
}

// Windows can supply a white or black glyph regardless of the panel theme.
fn flat_tile_dark(avg: [f32; 3], dark: bool) -> bool {
    if avg.iter().all(|&c| c >= 0.8) { true }
    else if avg.iter().all(|&c| c <= 0.2) { false }
    else { dark }
}

/// Below which alpha a dark pixel of an icon belongs to a shadow painted into it; 0 without one.
/// A shadow fades out. Faint parts of the logo itself are all about as faint as each other.
fn shadow_below(px: &[u8]) -> f32 {
    let limit = px.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0) as f32 * 0.6;
    let mut counts = [0u32; 16];
    for p in px.chunks_exact(4) {
        if p[3] > 20 && painted_shadow(p, limit) { counts[p[3] as usize / 16] += 1; }
    }
    let most = counts.windows(2).map(|c| c[0] + c[1]).max().unwrap_or(0);
    if most as f32 > counts.iter().sum::<u32>() as f32 * 0.6 { 0.0 } else { limit }
}

/// A dark pixel (premultiplied BGRA) fainter than `below` (see `shadow_below`).
fn painted_shadow(p: &[u8], below: f32) -> bool {
    let a = p[3] as f32;
    a < below && p[..3].iter().all(|&c| c as f32 <= a * 0.15)
}

/// The first and last (exclusive) filled line, leaving out a stray speck or two that a gap
/// separates from the rest of the icon.
fn extent(lines: &[usize]) -> Option<(usize, usize)> {
    let total: usize = lines.iter().sum();
    let skip = |line: &mut dyn Iterator<Item = usize>| -> Option<usize> {
        let (mut seen, mut start) = (0, None);
        for i in line {
            if lines[i] > 0 {
                start = start.or(Some(i));
                seen += lines[i];
            } else if seen * 500 <= total {
                start = None;
                seen = 0;
            }
            if seen * 500 > total { break; }
        }
        start
    };
    Some((skip(&mut (0..lines.len()))?, skip(&mut (0..lines.len()).rev())? + 1))
}

fn analyze(px: &[u8], w: u32, h: u32) -> Option<IconInfo> {
    if !valid_bgra(px, w, h) { return None; }
    let (w, h) = (w as usize, h as usize);
    let a = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
    let top_alpha = (0..w * h).map(|i| px[i * 4 + 3]).max().unwrap_or(0);
    // What counts as solid. Icons that are see-through all over have no fully solid pixels.
    let firm = (top_alpha as f32 * 0.78) as u8;
    let shadow = shadow_below(px);
    let (mut rows, mut cols) = (vec![0usize; h], vec![0usize; w]);
    let mut sum = [0f64; 3];
    let mut wsum = 0f64;
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let al = px[i + 3];
            // A faint dark pixel belongs to a shadow painted into the icon. It would push the
            // icon off centre and make it smaller.
            if al > 20 && !painted_shadow(&px[i..i + 4], shadow) {
                rows[y] += 1;
                cols[x] += 1;
                // Premultiplied BGRA: summing the raw channels weights each pixel by its alpha.
                sum[0] += px[i + 2] as f64;
                sum[1] += px[i + 1] as f64;
                sum[2] += px[i] as f64;
                wsum += al as f64;
            }
        }
    }
    let ((x0, x1), (y0, y1)) = (extent(&cols)?, extent(&rows)?);
    if wsum == 0.0 {
        return None;
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let mut solid = 0usize;
    let mut esum = [0f64; 3];
    let mut ecount = 0f64;
    let ring = ((bw.min(bh) as f32) * 0.06).ceil().max(1.0) as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if a(x, y) >= firm {
                solid += 1;
                let on_edge = x < x0 + ring || x >= x1 - ring || y < y0 + ring || y >= y1 - ring;
                if on_edge {
                    let i = (y * w + x) * 4;
                    let al = px[i + 3] as f64;
                    esum[0] += px[i + 2] as f64 / al;
                    esum[1] += px[i + 1] as f64 / al;
                    esum[2] += px[i] as f64 / al;
                    ecount += 1.0;
                }
            }
        }
    }
    let coverage = solid as f32 / (bw * bh) as f32;
    let aspect = bw as f32 / bh as f32;
    let avg = [(sum[0] / wsum) as f32, (sum[1] / wsum) as f32, (sum[2] / wsum) as f32];
    let squareish = coverage >= 0.86 && (0.85..=1.18).contains(&aspect);

    // Is the icon a solid "badge" (a circle, rounded square…) with one colour all round its
    // outline, like Discord's or Steam's? Then that colour can become the tile, as the
    // background layer of an Android adaptive icon.
    let rgb = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        let al = px[i + 3].max(1) as f32;
        [px[i + 2] as f32 / al, px[i + 1] as f32 / al, px[i] as f32 / al]
    };
    let inset = ((bw.min(bh) as f32) * 0.04).ceil().max(2.0) as usize;
    // Outline samples: (place 0..1 across and down the icon, colour).
    let mut outline: Vec<([f32; 2], [f32; 3])> = Vec::new();
    let at = |x: usize, y: usize| [(x - x0) as f32 / (bw.max(2) - 1) as f32, (y - y0) as f32 / (bh.max(2) - 1) as f32];
    for y in y0..y1 {
        if let (Some(l), Some(r)) = ((x0..x1).find(|&x| a(x, y) >= firm), (x0..x1).rev().find(|&x| a(x, y) >= firm)) {
            if r >= l + inset * 2 {
                outline.push((at(l + inset, y), rgb(l + inset, y)));
                outline.push((at(r - inset, y), rgb(r - inset, y)));
            }
        }
    }
    for x in x0..x1 {
        if let (Some(t), Some(b)) = ((y0..y1).find(|&y| a(x, y) >= firm), (y0..y1).rev().find(|&y| a(x, y) >= firm)) {
            if b >= t + inset * 2 {
                outline.push((at(x, t + inset), rgb(x, t + inset)));
                outline.push((at(x, b - inset), rgb(x, b - inset)));
            }
        }
    }
    // Fit colour = corner + across * x + down * y, so badges with a gradient still count as one
    // colour, and the tile gets the same gradient. Fitted twice: the second time without samples
    // far off the first fit, so a bit of logo touching the outline doesn't spoil it.
    let fit = |pts: &[&([f32; 2], [f32; 3])], slanted: bool| -> [[f32; 3]; 3] {
        let n = pts.len().max(1) as f32;
        let mean = |f: &dyn Fn(&([f32; 2], [f32; 3])) -> f32| pts.iter().map(|o| f(o)).sum::<f32>() / n;
        let (mx, my) = (mean(&|o| o.0[0]), mean(&|o| o.0[1]));
        let (xx, yy, xy) = (mean(&|o| (o.0[0] - mx).powi(2)), mean(&|o| (o.0[1] - my).powi(2)), mean(&|o| (o.0[0] - mx) * (o.0[1] - my)));
        let mut out = [[0.0f32; 3]; 3];
        for k in 0..3 {
            let mc = mean(&|o| o.1[k]);
            let (cx, cy) = (mean(&|o| (o.0[0] - mx) * (o.1[k] - mc)), mean(&|o| (o.0[1] - my) * (o.1[k] - mc)));
            let (gx, gy) = if slanted {
                let det = (xx * yy - xy * xy).max(1e-6);
                ((cx * yy - cy * xy) / det, (cy * xx - cx * xy) / det)
            } else {
                (0.0, cy / yy.max(1e-6))
            };
            out[0][k] = mc - gx * mx - gy * my;
            out[1][k] = gx;
            out[2][k] = gy;
        }
        out
    };
    let off = |o: &([f32; 2], [f32; 3]), f: &[[f32; 3]; 3]| {
        (0..3).map(|k| (o.1[k] - (f[0][k] + f[1][k] * o.0[0] + f[2][k] * o.0[1])).powi(2)).sum::<f32>().sqrt()
    };
    let all: Vec<&([f32; 2], [f32; 3])> = outline.iter().collect();
    let try_fit = |slanted: bool, most: f32| {
        let first = fit(&all, slanted);
        let near: Vec<&([f32; 2], [f32; 3])> = outline.iter().filter(|o| off(o, &first) < 0.2).collect();
        let back = fit(if near.len() > 16 { &near } else { &all }, slanted);
        let on_fit = outline.iter().filter(|o| off(o, &back) < most).count() as f32 / outline.len().max(1) as f32;
        (back, on_fit)
    };
    let (mut back, mut on_fit) = try_fit(false, 0.1);
    if on_fit < 0.85 {
        // A slanted gradient has to match closely: an icon in shades of one colour nearly does.
        let slanted = try_fit(true, 0.05);
        if slanted.1 >= 0.92 { (back, on_fit) = slanted; }
    }
    // A solid square only fills the tile if it has a plain background round its edge (Zen,
    // Claude). A square-ish picture such as the File Explorer folder is shown whole instead,
    // or it would look zoomed in and cut off.
    let full_bleed = squareish && on_fit >= 0.85;

    // How completely the icon fills the ellipse that fits its visible area (1.0 for a disc
    // or rounded square; lower for gears, stars and other shapes with notches).
    let (cx, cy, rx, ry) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, bw as f32 / 2.0, bh as f32 / 2.0);
    let (mut inside, mut filled) = (0usize, 0usize);
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
            if dx * dx + dy * dy <= 0.92 * 0.92 {
                inside += 1;
                if a(x, y) >= firm {
                    filled += 1;
                }
            }
        }
    }
    let ellipse_fill = filled as f32 / inside.max(1) as f32;
    let badge = !full_bleed && outline.len() > 16 && ellipse_fill >= 0.985 && on_fit >= 0.85 && (0.8..=1.25).contains(&aspect);

    // A picture with straight sides is a tile of its own even without a plain background. The
    // middle of each side has to be solid, which leaves out folders, discs and documents.
    // An icon of a few pixels has no sides to look at.
    let picture = !full_bleed && !badge && bw.min(bh) >= 8 && coverage >= 0.90 && (0.9..=1.11).contains(&aspect) && {
        let depth = ((bw.min(bh) as f32) * 0.03).ceil() as usize;
        let (sx, sy) = (bw / 5, bh / 5);
        let across = (x0 + sx..x1 - sx).flat_map(|x| [(x, y0 + depth), (x, y1 - 1 - depth)]);
        let down = (y0 + sy..y1 - sy).flat_map(|y| [(x0 + depth, y), (x1 - 1 - depth, y)]);
        let sides: Vec<bool> = across.chain(down).map(|(x, y)| a(x, y) >= firm).collect();
        sides.iter().filter(|&&on| on).count() * 100 >= sides.len() * 97
    };

    let edge = if badge {
        std::array::from_fn(|k| (back[0][k] + (back[1][k] + back[2][k]) / 2.0).clamp(0.0, 1.0))
    } else if ecount > 0.0 {
        [(esum[0] / ecount) as f32, (esum[1] / ecount) as f32, (esum[2] / ecount) as f32]
    } else {
        avg
    };
    let mut info = IconInfo {
        bbox: [x0 as f32, y0 as f32, x1 as f32, y1 as f32],
        full_bleed,
        badge,
        picture,
        back,
        mark: None,
        avg,
        edge,
    };
    // Where the mark is, if the background runs all the way round it.
    if info.plain_back() && on_fit >= 0.96 {
        let (mut rows, mut cols) = (vec![0usize; h], vec![0usize; w]);
        let margin = (inset / 2).max(1);
        let firm_at = |x: usize, y: usize| a(x, y) >= firm;
        for y in y0 + margin..y1 - margin {
            for x in x0 + margin..x1 - margin {
                // Skip the soft outline of a disc or a rounded square.
                let inner = firm_at(x - margin, y - margin) && firm_at(x + margin, y - margin) && firm_at(x - margin, y + margin) && firm_at(x + margin, y + margin);
                if inner && apart(rgb(x, y), info.back_at(x as f32, y as f32)) > 0.12 {
                    rows[y] += 1;
                    cols[x] += 1;
                }
            }
        }
        if let (Some((l, r)), Some((t, b))) = (extent(&cols), extent(&rows)) {
            info.mark = Some([l as f32, t as f32, r as f32, b as f32]);
        }
    }
    Some(info)
}

/// How far a colour stands out from a background colour.
fn apart(c: [f32; 3], back: [f32; 3]) -> f32 {
    let dist = (0..3).map(|k| (c[k] - back[k]).powi(2)).sum::<f32>().sqrt();
    (luminance(c) - luminance(back)).abs().max(0.5 * dist)
}

/// An icon made ready for the tile styles, whatever size and shape it came in.
struct IconArt {
    px: Vec<u8>,
    w: u32,
    h: u32,
    info: IconInfo,
    /// A `picture` with its rounded corners filled in, so that it covers any tile shape.
    full: Option<Vec<u8>>,
}

impl IconArt {
    fn new(pixels: &[u8], w: u32, h: u32) -> Option<IconArt> {
        let mut info = analyze(pixels, w, h)?;
        let (mut px, mut w, mut h) = (pixels[..w as usize * h as usize * 4].to_vec(), w, h);
        // An icon that is see-through all over nearly vanishes on its tile.
        let top = px.chunks_exact(4).map(|p| p[3]).max().unwrap_or(0) as f32;
        if top < 200.0 {
            let gain = (225.0 / top.max(1.0)).min(4.0);
            for v in &mut px { *v = (*v as f32 * gain).min(255.0) as u8; }
        }
        // An old 16 or 32 pixel icon has too few pixels to restyle.
        let size = |i: &IconInfo| (i.bbox[2] - i.bbox[0]).max(i.bbox[3] - i.bbox[1]);
        if size(&info) < 96.0 {
            let k = (128.0 / size(&info)).ceil().min(8.0) as u32;
            if w.max(h) * k <= 1024 {
                px = enlarge(&px, w, h, k);
                (w, h) = (w * k, h * k);
                info = analyze(&px, w, h)?;
            }
        }
        // Room around a loose icon for the shadow its style casts, which would otherwise end in
        // a straight line where the picture does.
        if !info.plain_back() && !info.picture {
            let room = (size(&info) * 0.18).ceil();
            let [l, t, r, b] = info.bbox;
            let short = (room - l.min(t).min(w as f32 - r).min(h as f32 - b)).max(0.0) as u32;
            if short > 0 {
                let (nw, nh) = (w + short * 2, h + short * 2);
                let mut wide = vec![0u8; (nw * nh * 4) as usize];
                for (y, row) in px.chunks_exact(w as usize * 4).enumerate() {
                    let at = ((y as u32 + short) * nw + short) as usize * 4;
                    wide[at..at + row.len()].copy_from_slice(row);
                }
                (px, w, h) = (wide, nw, nh);
                info.bbox = info.bbox.map(|v| v + short as f32);
            }
        }
        let full = info.picture.then(|| fill_corners(&px, w, &info));
        Some(IconArt { px, w, h, info, full })
    }
}

/// A small icon `k` times as big, its colours blended smoothly and its outline kept sharp.
fn enlarge(px: &[u8], w: u32, h: u32, k: u32) -> Vec<u8> {
    let (w, h, k) = (w as usize, h as usize, k as usize);
    let sharpen = px.chunks_exact(4).any(|p| p[3] >= 230);
    // The Mitchell filter: smooth, without visible ringing.
    let weight = |d: f32| {
        let d = d.abs();
        if d < 1.0 { (7.0 * d * d * d - 12.0 * d * d + 16.0 / 3.0) / 6.0 }
        else if d < 2.0 { (-7.0 / 3.0 * d * d * d + 12.0 * d * d - 20.0 * d + 32.0 / 3.0) / 6.0 }
        else { 0.0 }
    };
    let steps = |n: usize| -> Vec<[(usize, f32); 4]> {
        (0..n * k).map(|i| {
            let at = (i as f32 + 0.5) / k as f32 - 0.5;
            let first = at.floor() as isize - 1;
            std::array::from_fn(|j| {
                let p = first + j as isize;
                (p.clamp(0, n as isize - 1) as usize, weight(at - p as f32))
            })
        }).collect()
    };
    let (xs, ys) = (steps(w), steps(h));
    let mut wide = vec![[0.0f32; 4]; w * k * h];
    for y in 0..h {
        for (x, from) in xs.iter().enumerate() {
            wide[y * w * k + x] = std::array::from_fn(|c| from.iter().map(|&(p, m)| px[(y * w + p) * 4 + c] as f32 * m).sum());
        }
    }
    let mut out = Vec::with_capacity(w * h * k * k * 4);
    for from in &ys {
        for x in 0..w * k {
            let v: [f32; 4] = std::array::from_fn(|c| from.iter().map(|&(p, m)| wide[p * w * k + x][c] * m).sum());
            let a = (v[3] / 255.0).clamp(0.0, 1.0);
            let to = if sharpen { ((a - 0.5) * (k as f32 * 0.6).max(1.0) + 0.5).clamp(0.0, 1.0) } else { a };
            let gain = if a > 0.004 { to / a } else { 0.0 };
            for c in &v[..3] { out.push((c * gain).clamp(0.0, to * 255.0).round() as u8); }
            out.push((to * 255.0).round() as u8);
        }
    }
    out
}

/// Fills the see-through corners inside a picture's box with the nearest colour towards its
/// middle.
fn fill_corners(px: &[u8], w: u32, info: &IconInfo) -> Vec<u8> {
    let w = w as usize;
    let mut out = px.to_vec();
    let [l, t, r, b] = info.bbox;
    let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
    for y in t as usize..b as usize {
        for x in l as usize..r as usize {
            let i = (y * w + x) * 4;
            if px[i + 3] >= 250 { continue; }
            let (dx, dy) = (cx - x as f32, cy - y as f32);
            let steps = dx.abs().max(dy.abs()).max(1.0);
            let hit = (1..steps as usize).find_map(|s| {
                let f = s as f32 / steps;
                let j = ((y as f32 + dy * f) as usize * w + (x as f32 + dx * f) as usize) * 4;
                (px[j + 3] >= 250).then_some(j)
            });
            if let Some(j) = hit { out[i..i + 4].copy_from_slice(&px[j..j + 4]); }
        }
    }
    out
}

/// The tile's tone for a loose icon in colour `base`: the theme's own, or a lighter grey in dark
/// mode for an icon that is too dark to read on it (navy on black). Pale icons on a light tile
/// carry their own outline or shading, and a darker tile only makes them look dirty.
fn readable_tone(px: &[u8], base: [f32; 3], dark: bool, strength: f32) -> [f32; 3] {
    if !dark { return [0.98, 0.98, 0.99]; }
    let usual = [0.065, 0.075, 0.095];
    let light = |c: [f32; 3]| luminance(c.map(|v| v.clamp(0.0, 1.0).powf(2.2))) + 0.05;
    let seen: Vec<f32> = px.chunks_exact(4).step_by(7).filter(|p| p[3] >= 128).map(|p| {
        let a = p[3] as f32;
        light([p[2] as f32 / a, p[1] as f32 / a, p[0] as f32 / a])
    }).collect();
    let reads = |tone: [f32; 3]| {
        let m = mix(base, tone, strength);
        let tile = light([m[0], m[1], m[2]]);
        seen.iter().filter(|&&c| c.max(tile) / c.min(tile) >= 1.7).count() as f32 / seen.len().max(1) as f32
    };
    let (mut best, mut score) = (usual, reads(usual));
    // A black or white mark has its tile or its ink reversed instead.
    let plain = base.iter().all(|&c| c <= 0.2) || base.iter().all(|&c| c >= 0.8);
    if plain || score >= 0.7 { return usual; }
    for v in [0.20, 0.30, 0.40] {
        let tone = [v, v + 0.01, v + 0.03];
        let s = reads(tone);
        if s > score + 0.12 { (best, score) = (tone, s); }
    }
    best
}


/// A squircle is a square with smooth, continuously curved corners.
fn squircle(factory: &ID2D1Factory, l: f32, t: f32, size: f32) -> Result<ID2D1PathGeometry> {
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        let (r, cx, cy) = (size / 2.0, l + size / 2.0, t + size / 2.0);
        let n = 5.0f32; // superellipse exponent: higher = squarer
        let pts: Vec<D2D_POINT_2F> = (0..128)
            .map(|i| {
                let th = i as f32 / 128.0 * std::f32::consts::TAU;
                let (c, s) = (th.cos(), th.sin());
                D2D_POINT_2F { x: cx + r * c.signum() * c.abs().powf(2.0 / n), y: cy + r * s.signum() * s.abs().powf(2.0 / n) }
            })
            .collect();
        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&pts[1..]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(path)
    }
}

/// The outline of the polygon-based shapes (rounded square, square, hexagon, teardrop, leaf) in
/// the square at (`l`, `t`) of side `size`.
// The dock lays out along X. Undo the monitor-edge transform independently
// around each control so labels remain upright and their centers stay clickable.
pub fn upright(edge: crate::config::Edge, x:f32, y:f32, scale:f32) -> Matrix3x2 {
    use crate::config::Edge;
    if edge == Edge::Bottom { return Matrix3x2::identity(); }
    let b = if edge==Edge::Left { -scale } else {scale};
    Matrix3x2 { M11:0., M12:b, M21:scale, M22:0., M31:x-scale*y, M32:y-b*x }
}

fn shape_outline(factory: &ID2D1Factory, shape: IconShape, l: f32, t: f32, size: f32) -> Result<ID2D1PathGeometry> {
    let (r, b) = (l + size, t + size);
    let square = |radii: [f32; 4]| -> Vec<((f32, f32), f32)> {
        // Clockwise from the top-left corner; radii as fractions of the side.
        vec![((l, t), radii[0] * size), ((r, t), radii[1] * size), ((r, b), radii[2] * size), ((l, b), radii[3] * size)]
    };
    let corners = match shape {
        IconShape::Rounded => square([0.225; 4]),
        IconShape::Square => square([0.09; 4]),
        IconShape::Teardrop => square([0.5, 0.5, 0.1, 0.5]),
        IconShape::Leaf => square([0.5, 0.12, 0.5, 0.12]),
        _ => {
            // Point-up hexagon as wide as the tile allows, a touch wider than regular so icons
            // keep their size next to the others.
            let (cx, cy) = (l + size / 2.0, t + size / 2.0);
            let (rx, ry) = (size / 2.0, size / 2.0);
            (0..6)
                .map(|i| {
                    let a = (-90.0 + 60.0 * i as f32).to_radians();
                    ((cx + rx * a.cos() / 0.866 * 0.93, cy + ry * a.sin()), 0.13 * size)
                })
                .collect()
        }
    };
    rounded_polygon(factory, &corners)
}

/// A closed polygon whose corners (clockwise, each with its own radius) are rounded off with
/// circular arcs.
fn rounded_polygon(factory: &ID2D1Factory, corners: &[((f32, f32), f32)]) -> Result<ID2D1PathGeometry> {
    let n = corners.len();
    let unit = |a: (f32, f32), b: (f32, f32)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        ((dx / len, dy / len), len)
    };
    // Each corner: where its arc starts and ends, and the two control points between.
    let arcs: Vec<[D2D_POINT_2F; 4]> = (0..n)
        .map(|i| {
            let (p, radius) = corners[i];
            let prev = corners[(i + n - 1) % n].0;
            let next = corners[(i + 1) % n].0;
            let (u_in, len_in) = unit(prev, p);
            let (u_out, len_out) = unit(p, next);
            // The angle the outline turns by at this corner.
            let turn = (u_in.0 * u_out.0 + u_in.1 * u_out.1).clamp(-1.0, 1.0).acos();
            // Never let neighbouring arcs overlap: at most half of each side.
            let d = (radius * (turn / 2.0).tan()).min(len_in / 2.0).min(len_out / 2.0);
            let rr = d / (turn / 2.0).tan().max(1e-6);
            let h = 4.0 / 3.0 * (turn / 4.0).tan() * rr;
            let a = (p.0 - u_in.0 * d, p.1 - u_in.1 * d);
            let z = (p.0 + u_out.0 * d, p.1 + u_out.1 * d);
            let pt = |x: f32, y: f32| D2D_POINT_2F { x, y };
            [pt(a.0, a.1), pt(a.0 + u_in.0 * h, a.1 + u_in.1 * h), pt(z.0 - u_out.0 * h, z.1 - u_out.1 * h), pt(z.0, z.1)]
        })
        .collect();
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.BeginFigure(arcs[0][0], D2D1_FIGURE_BEGIN_FILLED);
        for (i, a) in arcs.iter().enumerate() {
            if i > 0 {
                sink.AddLine(a[0]);
            }
            sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: a[1], point2: a[2], point3: a[3] });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(path)
    }
}

fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// sRGB (0 to 1) as OKLCh: perceived lightness (0 to 1), chroma and hue (radians). Tones of
/// one hue picked by lightness in it look evenly spaced, as Material You's tonal palettes do.
fn oklch(c: [f32; 3]) -> [f32; 3] {
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let (ll, a, bb) = (
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    );
    [ll, (a * a + bb * bb).sqrt(), bb.atan2(a)]
}

/// The sRGB colour of OKLCh lightness `l`, chroma `c` and hue `h`, its chroma lowered until it
/// fits on screen.
fn tone(l: f32, c: f32, h: f32) -> [f32; 3] {
    let mut c = c.max(0.0);
    loop {
        let (a, b) = (c * h.cos(), c * h.sin());
        let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let rgb = [
            4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
            -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
            -0.004_196_086 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
        ];
        if c < 0.002 || rgb.iter().all(|v| (-0.001..=1.001).contains(v)) {
            let enc = |v: f32| {
                let v = v.clamp(0.0, 1.0);
                if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
            };
            return [enc(rgb[0]), enc(rgb[1]), enc(rgb[2])];
        }
        c *= 0.92;
    }
}

/// The colour an icon is mostly about, as (chroma, hue) in OKLCh: its colourful pixels'
/// hues, averaged by how colourful and how solid they are. None for a grey icon.
fn icon_hue(px: &[u8]) -> Option<(f32, f32)> {
    let (mut x, mut y, mut wsum, mut csum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    // Every 3rd pixel is plenty.
    for p in px.chunks_exact(4).step_by(3) {
        let a = p[3] as f32 / 255.0;
        if a < 0.5 {
            continue;
        }
        let c = oklch([p[2] as f32 / 255.0 / a, p[1] as f32 / 255.0 / a, p[0] as f32 / 255.0 / a]);
        let wt = a * c[1] * c[1];
        x += wt * c[2].cos();
        y += wt * c[2].sin();
        wsum += wt;
        csum += a * c[1] * wt;
    }
    if wsum <= 1e-6 {
        return None;
    }
    let chroma = csum / wsum;
    (chroma > 0.04).then(|| (chroma, y.atan2(x)))
}

/// How well an icon shows the differences between the icon styles, for the previews in settings.
/// Best is a loose logo in several clear colours: a tile of its own hides what a style does to
/// tiles, a picture hides what it does to logos, and a grey icon hides what it does to colours.
/// None when there's nothing to draw.
pub fn example_score(image: &(Vec<u8>, u32, u32)) -> Option<f32> {
    let (px, w, h) = image;
    let info = analyze(px, *w, *h)?;
    let kind = if info.picture { 0.0 } else if info.plain_back() { 1.0 } else { 2.0 };
    let [l, t, r, b] = info.bbox;
    let small = if (r - l).max(b - t) < 40.0 { 1.5 } else { 0.0 };
    let (mut x, mut y, mut chroma, mut colourful, mut solid) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for p in px.chunks_exact(4).step_by(3) {
        let a = p[3] as f32 / 255.0;
        if a < 0.5 { continue; }
        let c = oklch([p[2] as f32 / 255.0 / a, p[1] as f32 / 255.0 / a, p[0] as f32 / 255.0 / a]);
        solid += 1.0;
        if c[1] > 0.06 {
            colourful += 1.0;
            chroma += c[1];
            x += c[1] * c[2].cos();
            y += c[1] * c[2].sin();
        }
    }
    if solid == 0.0 { return None; }
    // Hues that point different ways cancel out.
    let variety = if chroma > 0.0 { 1.0 - x.hypot(y) / chroma } else { 0.0 };
    let share = colourful / solid;
    Some(kind - small + (share * 2.0).min(1.0) + variety * share)
}

/// An icon at half its size when it's larger than `most` pixels, and again until it isn't.
pub fn shrink_to(image: &(Vec<u8>, u32, u32), most: u32) -> (Vec<u8>, u32, u32) {
    let (mut px, mut w, mut h) = image.clone();
    while w.max(h) > most && w >= 2 && h >= 2 && w % 2 == 0 && h % 2 == 0 && valid_bgra(&px, w, h) {
        let (nw, nh, row) = (w as usize / 2, h as usize / 2, w as usize * 4);
        let mut out = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                let i = y * 2 * row + x * 8;
                for k in i..i + 4 {
                    out.push(((px[k] as u32 + px[k + 4] as u32 + px[k + row] as u32 + px[k + row + 4] as u32 + 2) / 4) as u8);
                }
            }
        }
        (px, w, h) = (out, nw as u32, nh as u32);
    }
    (px, w, h)
}

/// Whose colour the monochrome and Material You glyphs and tiles take.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IconTint {
    /// The style's own: plain for monochrome, the Windows accent colour for Material You.
    Auto,
    /// No colour: greys, white and black.
    Plain,
    /// The Windows accent colour.
    Accent,
    /// Each app in a tone of its own colour.
    App,
}

impl IconTint {
    /// Every tint: (tint, its setting, the name shown).
    pub const ALL: [(IconTint, &'static str, &'static str); 4] = [
        (IconTint::Auto, "auto", crate::lang::nt!("Style's own")),
        (IconTint::Plain, "plain", crate::lang::nt!("Plain (no colour)")),
        (IconTint::Accent, "accent", crate::lang::nt!("Windows accent colour")),
        (IconTint::App, "app", crate::lang::nt!("Each app's own colour")),
    ];

    pub fn from_setting(s: &str) -> IconTint {
        match s.trim().to_lowercase().as_str() {
            "plain" | "none" | "grey" | "gray" | "neutral" => IconTint::Plain,
            "accent" | "windows" | "theme" => IconTint::Accent,
            "app" | "apps" | "own" | "colour" | "color" => IconTint::App,
            _ => IconTint::Auto,
        }
    }

    pub fn setting(self) -> &'static str {
        IconTint::ALL.iter().find(|t| t.0 == self).map_or("auto", |t| t.1)
    }
}

/// The colours of a monochrome or Material You icon: its tile's (top, bottom) and its glyph's
/// ink (top, bottom). In dark mode a deep tile and light ink, in light mode a pale tile and
/// deep ink; tinted (`hue`: chroma and hue) or plain grey.
struct GlyphPalette {
    tile: [[f32; 3]; 2],
    ink: [[f32; 3]; 2],
}

fn glyph_palette(style: IconStyle, hue: Option<(f32, f32)>, dark: bool) -> GlyphPalette {
    let (c, h) = hue.unwrap_or((0.0, 0.0));
    // Each tone's chroma: a share of the colour's own, never more than `most`.
    let t = |l: f32, share: f32, most: f32| tone(l, (c * share).min(most), h);
    match (style, dark) {
        // A deep tile lit softly from above, and ink that
        // is brightest at the top.
        (IconStyle::Mono, true) => GlyphPalette { tile: [t(0.34, 0.30, 0.045), t(0.21, 0.30, 0.04)], ink: [t(0.98, 0.55, 0.10), t(0.80, 0.75, 0.13)] },
        (IconStyle::Mono, false) => GlyphPalette { tile: [t(1.0, 0.10, 0.012), t(0.935, 0.20, 0.03)], ink: [t(0.40, 0.80, 0.14), t(0.26, 0.80, 0.12)] },
        // Material You's themed icons: one flat tone for the tile, one for the glyph (Android's
        // tones: in dark mode a tone-20 tile of a muted accent and tone-90 ink; in light mode a
        // tone-90 tile and tone-30 ink).
        (_, true) => {
            let tile = t(0.35, 0.40, 0.05);
            let ink = t(0.91, 0.55, 0.075);
            GlyphPalette { tile: [tile, tile], ink: [ink, ink] }
        }
        (_, false) => {
            let tile = t(0.925, 0.45, 0.055);
            let ink = t(0.40, 0.90, 0.13);
            GlyphPalette { tile: [tile, tile], ink: [ink, ink] }
        }
    }
}

/// A glyph for the monochrome and Material You styles: premultiplied BGRA, where its parts are
/// (`bbox`, pixels) and how much of that box it fills (0 to 1), so it can be sized by eye.
struct Glyph {
    px: Vec<u8>,
    bbox: [f32; 4],
    fill: f32,
    /// It covers the whole tile (a picture in shades of the ink).
    covers: bool,
}

/// An icon turned into a one-colour glyph, in `ink` (top, bottom):
/// - a full-square icon or a badge: the part that stands out from its background;
/// - an icon that is a plate with a picture on it (one colour all round its edge, covering
///   much of it, such as a dark rounded square with a white logo): the picture alone;
/// - any other icon: its own shape, its inner detail kept as stronger and fainter ink by how
///   light each part is (`light_ink`: lighter parts stronger, as greyscale shows them on a dark
///   tile; else darker parts stronger). `two_tone` (Material You): just two strengths, with a
///   thin gap cut where two parts meet, as Android's themed icons are drawn;
/// - a picture (`full`, its corners filled in) without such a plate: all of it, in shades.
fn glyph_pixels(px: &[u8], w: u32, h: u32, info: &IconInfo, ink: [[f32; 3]; 2], two_tone: bool, light_ink: bool, full: Option<&[u8]>) -> Glyph {
    let (w, h) = (w as usize, h as usize);
    let n = (w * h).min(px.len() / 4);
    let mut col = vec![[0.0f32; 3]; w * h];
    let mut alpha = vec![0.0f32; w * h];
    let shadow = shadow_below(px);
    for i in 0..n {
        let p = &px[i * 4..i * 4 + 4];
        if painted_shadow(p, shadow) { continue; }
        let a = p[3] as f32 / 255.0;
        if a > 0.0 {
            alpha[i] = a;
            col[i] = [(p[2] as f32 / 255.0 / a).min(1.0), (p[1] as f32 / 255.0 / a).min(1.0), (p[0] as f32 / 255.0 / a).min(1.0)];
        }
    }
    let [_, by0, _, by1] = info.bbox;
    let size = (info.bbox[2] - info.bbox[0]).max(by1 - by0).max(8.0);
    let dist = |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();

    // How far inside its solid outline each pixel is: under 0.9 or so, within a few pixels.
    let solid_mask: Vec<f32> = alpha.iter().map(|&a| if a >= 0.9 { 1.0 } else { 0.0 }).collect();
    let rim = blur(&solid_mask, w, h, ((size * 0.05).round() as usize).max(2));

    // A plate: a solid rounded shape (filling most of its box, unlike a gear or a star) mostly
    // in one colour, which also runs round its edge, with a picture on it in other colours.
    let mut plate = None;
    if !(info.full_bleed || info.badge) {
        let [bx0, by0, bx1, by1] = info.bbox;
        let area = ((bx1 - bx0) * (by1 - by0)).max(1.0);
        let solid: Vec<usize> = (0..w * h).filter(|&i| alpha[i] >= 0.9).collect();
        let solidity = (0..w * h).filter(|&i| alpha[i] >= 0.5).count() as f32 / area;
        if solidity >= 0.8 && solid.len() > 64 {
            // Its main colour: the fullest of the colour boxes (16 levels a channel).
            let bin = |c: [f32; 3]| ((c[0] * 15.0).round() as usize) << 8 | ((c[1] * 15.0).round() as usize) << 4 | (c[2] * 15.0).round() as usize;
            let mut counts = vec![0u32; 4096];
            for &i in &solid {
                counts[bin(col[i])] += 1;
            }
            let top = (0..4096).max_by_key(|&b| counts[b]).unwrap_or(0);
            let centre = [(top >> 8) as f32 / 15.0, ((top >> 4) & 15) as f32 / 15.0, (top & 15) as f32 / 15.0];
            let near: Vec<usize> = solid.iter().copied().filter(|&i| dist(col[i], centre) < 0.12).collect();
            let mut mean = [0.0f32; 3];
            for &i in &near {
                for k in 0..3 {
                    mean[k] += col[i][k] / near.len().max(1) as f32;
                }
            }
            let like = solid.iter().filter(|&&i| dist(col[i], mean) < 0.14).count() as f32 / solid.len() as f32;
            let unlike = solid.iter().filter(|&&i| apart(col[i], mean) > 0.3).count() as f32 / solid.len() as f32;
            // Just inside its outline (past any bevelled lip).
            let outer = blur(&solid_mask, w, h, ((size * 0.02).round() as usize).max(2));
            let ring: Vec<usize> = solid.iter().copied().filter(|&i| outer[i] < 0.95 && outer[i] > 0.55).collect();
            let edge = ring.iter().filter(|&&i| dist(col[i], mean) < 0.14).count() as f32 / ring.len().max(1) as f32;
                    if like >= 0.45 && unlike >= 0.04 && edge >= 0.5 {
                plate = Some(mean);
            }
        }
    }
    let cut = info.plain_back() || plate.is_some();
    if let Some(full) = full.filter(|_| !cut) {
        return picture_glyph(full, w, info, ink, light_ink);
    }

    // How light the icon's solid parts range (ignoring the darkest and lightest few, such as
    // a thin outline), so its tones can be spread over it.
    let mut lums: Vec<f32> = (0..w * h).filter(|&i| alpha[i] > 0.5).map(|i| luminance(col[i])).collect();
    lums.sort_by(|a, b| a.total_cmp(b));
    let (lo, hi) = if lums.is_empty() { (0.0, 1.0) } else { (lums[lums.len() * 5 / 100], lums[(lums.len() * 95 / 100).min(lums.len() - 1)]) };
    let spread = !cut && hi - lo > 0.15;
    // Where two parts of a different lightness meet (inside the icon, not at its outline).
    let seams: Vec<f32> = if spread && two_tone {
        let d = ((size * 0.006).round() as usize).max(1);
        let lum: Vec<f32> = (0..w * h).map(|i| luminance(col[i])).collect();
        let soft = blur(&lum, w, h, d);
        let inner = blur(&alpha, w, h, d + 1);
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                if inner[i] < 0.98 {
                    return 0.0;
                }
                let gx = soft[y * w + (x + d).min(w - 1)] - soft[y * w + x.saturating_sub(d)];
                let gy = soft[(y + d).min(h - 1) * w + x] - soft[y.saturating_sub(d) * w + x];
                let g = (gx * gx + gy * gy).sqrt() / (hi - lo);
                ((g - 0.25) / 0.3).clamp(0.0, 1.0)
            })
            .collect()
    } else {
        Vec::new()
    };

    // An even share of stronger and fainter ink, whichever way the icon's own tones lean:
    // otherwise a mostly dark icon nearly vanishes on a dark tile.
    let ease = if spread {
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for i in (0..w * h).filter(|&i| alpha[i] > 0.5) {
            let t = ((luminance(col[i]) - lo) / (hi - lo)).clamp(0.0, 1.0);
            sum += if light_ink { t } else { 1.0 - t };
            n += 1.0;
        }
        let mean = (sum / n.max(1.0)).clamp(0.02, 0.98);
        (0.45f32.ln() / mean.ln()).clamp(0.35, 1.0)
    } else { 1.0 };
    let gain = if cut { mark_gain(&col, &alpha, &rim, w, |x, y| plate.unwrap_or_else(|| info.back_at(x, y))) } else { 1.0 };

    let mut ks = vec![0.0f32; w * h];
    for i in 0..w * h {
        let a = alpha[i];
        if a <= 0.0 {
            continue;
        }
        let y = i / w;
        let k = if cut {
            let back = plate.unwrap_or_else(|| info.back_at((i % w) as f32, y as f32));
            // Ignoring slight differences: the last trace of a fading background; and the edge of
            // its background (a bevelled lip, a shadow round it).
            let lip = ((rim[i] - 0.93) / 0.06).clamp(0.0, 1.0);
            let (floor, slope) = if plate.is_some() { (0.12, 3.2) } else { (0.10, 3.8) };
            a * lip * ((apart(col[i], back) * gain - floor) * slope).clamp(0.0, 1.0)
        } else if spread {
            let t = ((luminance(col[i]) - lo) / (hi - lo)).clamp(0.0, 1.0);
            let v = (if light_ink { t } else { 1.0 - t }).powf(ease);
            let strength = if two_tone {
                let s = ((v - 0.35) / 0.3).clamp(0.0, 1.0);
                0.45 + 0.55 * s * s * (3.0 - 2.0 * s)
            } else {
                0.34 + 0.66 * v.powf(0.85)
            };
            let gap = seams.get(i).copied().unwrap_or(0.0);
            a * strength * (1.0 - 0.9 * gap)
        } else {
            a
        };
        ks[i] = k;
    }
    // A cut-out glyph loses hair-thin specks and lines (highlights on its background): they
    // vanish at the dock's size anyway, but would make the glyph look bigger than it is.
    if cut {
        let r = ((size * 0.008).round() as usize).max(1);
        let opened = spread_min_max(&spread_min_max(&ks, w, h, r, false), w, h, r, true);
        for (k, o) in ks.iter_mut().zip(opened) {
            *k = k.min(o);
        }
    }
    let mut out = vec![0u8; w * h * 4];
    let (mut gx0, mut gy0, mut gx1, mut gy1, mut sum) = (w, h, 0usize, 0usize, 0.0f32);
    for i in 0..w * h {
        let k = ks[i];
        if k <= 0.0 {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let f = ((y as f32 - by0) / (by1 - by0).max(1.0)).clamp(0.0, 1.0);
        if k > 0.1 {
            gx0 = gx0.min(x);
            gy0 = gy0.min(y);
            gx1 = gx1.max(x + 1);
            gy1 = gy1.max(y + 1);
        }
        sum += k;
        let c = [ink[0][0] + (ink[1][0] - ink[0][0]) * f, ink[0][1] + (ink[1][1] - ink[0][1]) * f, ink[0][2] + (ink[1][2] - ink[0][2]) * f];
        let o = &mut out[i * 4..i * 4 + 4];
        o[0] = (c[2].clamp(0.0, 1.0) * k * 255.0).round() as u8;
        o[1] = (c[1].clamp(0.0, 1.0) * k * 255.0).round() as u8;
        o[2] = (c[0].clamp(0.0, 1.0) * k * 255.0).round() as u8;
        o[3] = (k * 255.0).round() as u8;
    }
    if gx1 <= gx0 || gy1 <= gy0 {
        // Nothing stood out: the icon's whole shape, then.
        return Glyph { px: out, bbox: info.bbox, fill: 0.6, covers: false };
    }
    let area = ((gx1 - gx0) * (gy1 - gy0)) as f32;
    Glyph { px: out, bbox: [gx0 as f32, gy0 as f32, gx1 as f32, gy1 as f32], fill: (sum / area).min(1.0), covers: false }
}

/// How much to amplify a mark that hardly stands out from its background (black on near black):
/// 1 for most icons.
fn mark_gain(col: &[[f32; 3]], alpha: &[f32], rim: &[f32], w: usize, back: impl Fn(f32, f32) -> [f32; 3]) -> f32 {
    let mut far: Vec<f32> = (0..col.len()).filter(|&i| alpha[i] > 0.9 && rim[i] > 0.98)
        .map(|i| apart(col[i], back((i % w) as f32, (i / w) as f32))).collect();
    if far.is_empty() { return 1.0; }
    far.sort_by(f32::total_cmp);
    let peak = far[far.len() * 98 / 100];
    // Below that it is noise, not a mark.
    if peak < 0.03 { 1.0 } else { (0.36 / peak).max(1.0) }
}

/// A picture in shades of the ink, covering the tile.
fn picture_glyph(full: &[u8], w: usize, info: &IconInfo, ink: [[f32; 3]; 2], light_ink: bool) -> Glyph {
    let lum = |p: &[u8]| luminance([p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0]);
    let mut sorted: Vec<f32> = full.chunks_exact(4).step_by(5).filter(|p| p[3] >= 250).map(lum).collect();
    sorted.sort_by(f32::total_cmp);
    let pick = |share: usize| sorted.get(sorted.len() * share / 100).copied().unwrap_or(0.5);
    let (lo, hi) = (pick(3), pick(97));
    let [_, top, _, bottom] = info.bbox;
    let mut px = vec![0u8; full.len()];
    for (i, (out, p)) in px.chunks_exact_mut(4).zip(full.chunks_exact(4)).enumerate() {
        if p[3] < 128 { continue; }
        let t = ((lum(p) - lo) / (hi - lo).max(0.05)).clamp(0.0, 1.0);
        let k = 0.08 + 0.84 * if light_ink { t } else { 1.0 - t };
        let f = (((i / w) as f32 - top) / (bottom - top).max(1.0)).clamp(0.0, 1.0);
        let c = mix(ink[0], ink[1], f);
        for j in 0..3 { out[j] = (c[2 - j] * k * 255.0).round() as u8; }
        out[3] = (k * 255.0).round() as u8;
    }
    Glyph { px, bbox: info.bbox, fill: 1.0, covers: true }
}

/// Blend colour `a` toward `b` by `t` (0..1); returns RGBA with full opacity.
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 4] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, 1.0]
}

pub(crate) fn create_d3d_device() -> Result<ID3D11Device> {
    unsafe {
        for driver in [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] {
            let mut device = None;
            let ok = D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            );
            if ok.is_ok() {
                if let Some(d) = device {
                    return Ok(d);
                }
            }
        }
        Err(Error::from(E_FAIL))
    }
}

/// A panel's own colour: from its top (or top left corner) to its foot (or bottom right).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ground {
    pub top: Color,
    pub foot: Color,
    /// From corner to corner.
    pub across: bool,
    /// A sky or a song's colours, deep enough for white words whatever the theme.
    pub deep: bool,
}

/// Smooth rounded corners for a glass panel (a container of full-size layers: blur, tint,
/// content). Windows' rounded clips come out jagged, so instead each layer is cut by the smooth
/// Direct2D mask from `rounded_brush`, and the outline is drawn the same way. Both stretch with
/// the panel, so they only need redoing when the radius or colour changes.
pub struct Rounded {
    /// What the panel stands on instead of the usual tint. Takes effect with the next `fit`.
    pub ground: Option<Ground>,
    layers: Vec<(SpriteVisual, CompositionBrush)>,
    border: Vec<SpriteVisual>,
    look: Option<(f32, f32, (u8, u8, u8, u8), bool, (u32, u32), usize, (u8, u8, u8, u8), Option<Ground>)>,
    /// "Scale": how big the corners are against the radius fitted (1: as fitted). Every corner
    /// piece follows it, so a panel growing out of a rounder shape can start with its corners.
    corners: Option<CompositionPropertySet>,
    /// The radius fitted (pixels).
    radius: f32,
    /// Whose glass it is (see `material`), as of the last `fit`.
    part: crate::material::Part,
    /// The panel itself.
    host: ContainerVisual,
    /// Without its own glass for now (see `bare`).
    bare: std::cell::Cell<bool>,
    /// What `host` sits on, where that isn't the window's root (the search's results): the
    /// glass copies what's behind where it is in the window, not on that.
    pub inside: Option<ContainerVisual>,
}

/// The corner pieces of `nine` follow `corners`' "Scale".
fn follow_corners(c: &Compositor, nine: &CompositionNineGridBrush, corners: &CompositionPropertySet) -> Result<()> {
    for side in ["LeftInsetScale", "TopInsetScale", "RightInsetScale", "BottomInsetScale"] {
        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from("p.Scale"))?;
        ex.SetReferenceParameter(&HSTRING::from("p"), corners)?;
        nine.StartAnimation(&HSTRING::from(side), &ex)?;
    }
    Ok(())
}

/// Liquid glass for a pop-up panel: its part of the screen copy, cut to the panel's rounded
/// shape and fixed to the screen however the panel slides, grows or is scaled, with what it sits
/// on (`inside`). The bent rim is the lens's, drawn over it.
fn copy_of(gfx: &Gfx, panel: &ContainerVisual, inside: Option<&ContainerVisual>, area: &crate::liquid::Area, mask: &CompositionBrush) -> Result<CompositionBrush> {
    let c = &gfx.compositor;
    let patch = patch_of(gfx, panel, inside, area, 0.0)?;
    let picture = c.CreateSurfaceBrushWithSurface(&patch)?;
    picture.SetStretch(CompositionStretch::Fill)?;
    let shaped = c.CreateMaskBrush()?;
    shaped.SetSource(&picture)?;
    shaped.SetMask(mask)?;
    shaped.cast()
}

/// What `area` has behind `panel`, and `out` pixels further all round, wherever the panel goes.
fn patch_of(gfx: &Gfx, panel: &ContainerVisual, inside: Option<&ContainerVisual>, area: &crate::liquid::Area, out: f32) -> Result<CompositionVisualSurface> {
    let c = &gfx.compositor;
    let patch = c.CreateVisualSurface()?;
    patch.SetSourceVisual(&area.visual)?;
    let on = if inside.is_some() { "o.Offset" } else { "Vector2(0, 0)" };
    // (And with the whole window's picture, which slides a panel in from the side.)
    let at = format!(
        "Vector2(r.Offset.X + w.Offset.X + {on}.X + p.Offset.X + p.CenterPoint.X * (1 - p.Scale.X) + {pad} - {out} * p.Scale.X, r.Offset.Y + w.Offset.Y + {on}.Y + p.Offset.Y + p.CenterPoint.Y * (1 - p.Scale.Y) + {pad} - {out} * p.Scale.Y)",
        pad = area.pad,
    );
    let size = format!("Vector2(Max((p.Size.X + {0}) * p.Scale.X, 1), Max((p.Size.Y + {0}) * p.Scale.Y, 1))", 2.0 * out);
    for (prop, expr) in [("SourceOffset", at.as_str()), ("SourceSize", size.as_str())] {
        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
        ex.SetReferenceParameter(&HSTRING::from("p"), panel)?;
        if prop == "SourceOffset" {
            ex.SetReferenceParameter(&HSTRING::from("r"), &gfx.root)?;
            ex.SetReferenceParameter(&HSTRING::from("w"), &gfx.outer)?;
        }
        if let Some(on) = inside {
            ex.SetReferenceParameter(&HSTRING::from("o"), on)?;
        }
        patch.StartAnimation(&HSTRING::from(prop), &ex)?;
    }
    Ok(patch)
}

/// Bends `patch`, the picture behind `piece` less `depth` pixels all round, like the rounded edge
/// of a thick slab of glass, and cuts it to `mask`. The light at such an edge turns inwards: the
/// rim shows what's behind the glass `depth` pixels further in, stretched over a band `band`
/// wide. The middle stays as it is, and nothing from outside the piece ever shows in it.
///
/// Red, green and blue bend over slightly different widths, for the faint colour fringe of real
/// glass. It's all worked out by the compositor, so it follows the piece as it moves and grows.
pub fn bend(c: &Compositor, piece: &ContainerVisual, patch: &CompositionVisualSurface, band: f32, depth: f32, mask: &CompositionBrush) -> Result<CompositionBrush> {
    bent(c, piece, patch, band, depth, mask).or_else(|e| {
        // Glass that bends evenly, without the colours, is better than a dock without glass.
        crate::health::log(&format!("liquid glass bends plainly: {}", e.message()));
        let plain = c.CreateMaskBrush()?;
        plain.SetSource(&stretched(c, piece, patch, depth, 0.0, band)?)?;
        plain.SetMask(mask)?;
        plain.cast()
    })
}

/// `patch`, a picture of `piece` less `from` pixels all round, stretched near its edges to end
/// only `to` pixels inside it. The stretch is in a band `band` wide inside the piece.
fn stretched(c: &Compositor, piece: &ContainerVisual, patch: &CompositionVisualSurface, from: f32, to: f32, band: f32) -> Result<CompositionNineGridBrush> {
    let picture = c.CreateSurfaceBrushWithSurface(patch)?;
    picture.SetStretch(CompositionStretch::Fill)?;
    let grid = c.CreateNineGridBrush()?;
    grid.SetSource(&picture)?;
    // Windows measures the insets on the picture as filled out to the size it's drawn at, not on
    // the picture itself, so they depend on the size of the piece. (Taken as plain pixels of the
    // picture, the middle would be stretched too: a short pill would show a smear of a few rows.)
    for (sides, axis) in [(["Left", "Right"], "X"), (["Top", "Bottom"], "Y")] {
        let inset = format!("({} * Max(p.Size.{axis} - {}, 1) / Max(p.Size.{axis} - {}, 1))", band - from, 2.0 * to, 2.0 * from);
        for side in sides {
            for (prop, expr) in [("Inset", inset.clone()), ("InsetScale", format!("{} / {inset}", band - to))] {
                let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                ex.SetReferenceParameter(&HSTRING::from("p"), piece)?;
                grid.StartAnimation(&HSTRING::from(format!("{side}{prop}")), &ex)?;
            }
        }
    }
    Ok(grid)
}

fn bent(c: &Compositor, piece: &ContainerVisual, patch: &CompositionVisualSurface, band: f32, depth: f32, mask: &CompositionBrush) -> Result<CompositionBrush> {
    // (One stretch, straight from the picture. Stretches of stretches would curve more softly, but
    // Windows gets their insets wrong, and every layer more costs time on every frame.)
    //
    // Each stretch is drawn on its own first, and only then are the colours and the shape put
    // together. Stretched pictures in one brush are cut up along each other's lines, into so many
    // pieces that a dock's worth of glass held up the whole screen for 15 ms each time it was drawn
    // again (sliding in, or something moving behind it).
    let color = |k: f32| -> Result<CompositionBrush> {
        let drawn = c.CreateSpriteVisual()?;
        drawn.SetBrush(&stretched(c, piece, patch, depth, 0.0, (band * k).max(depth + 1.0))?)?;
        let picture = c.CreateVisualSurface()?;
        picture.SetSourceVisual(&drawn)?;
        for (target, prop) in [(drawn.cast::<CompositionObject>()?, h!("Size")), (picture.cast()?, h!("SourceSize"))] {
            let ex = c.CreateExpressionAnimationWithExpression(h!("p.Size"))?;
            ex.SetReferenceParameter(h!("p"), piece)?;
            target.StartAnimation(prop, &ex)?;
        }
        let flat = c.CreateSurfaceBrushWithSurface(&picture)?;
        flat.SetStretch(CompositionStretch::Fill)?;
        flat.cast()
    };
    crate::effects::split_masked(c, &[color(1.0 + FRINGE)?, color(1.0)?, color(1.0 - FRINGE)?], mask)?.cast()
}

/// The bend Windows draws itself round a lensed piece of glass: `patch`, a picture of what's
/// behind `piece` and `out` pixels further all round, drawn into it, so that the band `band` wide
/// inside its edge shows what's just outside, pulled in. It costs nothing but while it shows, and
/// goes wherever the piece goes (see `lens::add`).
pub fn rim(c: &Compositor, piece: &ContainerVisual, patch: &CompositionVisualSurface, band: f32, out: f32, mask: &CompositionBrush) -> Result<SpriteVisual> {
    let bent = c.CreateMaskBrush()?;
    bent.SetSource(&stretched(c, piece, patch, -out, 0.0, band)?)?;
    bent.SetMask(mask)?;
    let sprite = c.CreateSpriteVisual()?;
    sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    sprite.SetBrush(&bent)?;
    Ok(sprite)
}

/// How far the colours part at the rim of liquid glass.
const FRINGE: f32 = 0.1;

/// How far in from the rim the glass bends light from, for a bend setting of `bend` pixels: more
/// for a stronger bend, easing off at half the band, so a picture is never stretched to nothing.
pub fn bend_depth(band: f32, bend: f32) -> f32 {
    band * 0.5 * (1.0 - (-bend / band.max(1.0)).exp())
}

impl Rounded {
    /// Takes the panel's layers as they are now (call once its children are in place).
    pub fn new(panel: &ContainerVisual) -> Rounded {
        let mut layers = Vec::new();
        if let Ok(kids) = panel.Children() {
            if let Ok(it) = kids.First() {
                while it.HasCurrent().unwrap_or(false) {
                    if let Ok(sprite) = it.Current().and_then(|v| v.cast::<SpriteVisual>()) {
                        if let Ok(brush) = sprite.Brush() {
                            layers.push((sprite, brush));
                        }
                    }
                    if !it.MoveNext().unwrap_or(false) {
                        break;
                    }
                }
            }
        }
        let corners = panel.Compositor().and_then(|c| c.CreatePropertySet()).ok();
        if let Some(p) = &corners {
            let _ = p.InsertScalar(&HSTRING::from("Scale"), 1.0);
        }
        Rounded { ground: None, layers, border: Vec::new(), look: None, corners, radius: 0.0, part: crate::material::Part::Panel, host: panel.clone(), bare: Default::default(), inside: None }
    }

    /// Without the panel's own glass (its blur, tint and edge): only what's drawn on it shows.
    pub fn bare(&self, bare: bool) {
        for (sprite, _) in self.layers.iter().filter(|(_, b)| b.cast::<CompositionSurfaceBrush>().is_err()) {
            let _ = sprite.SetIsVisible(!bare);
        }
        self.bare.set(bare);
        crate::lens::show(&self.host, !bare);
        for edge in &self.border {
            let _ = edge.SetIsVisible(!bare);
        }
    }

    /// Gives the tint the colour that goes with the theme now.
    pub fn retint(&self) {
        self.retint_with(panel_tint(self.part, crate::settings::popup_dark()));
    }

    fn retint_with(&self, tint: Color) {
        for (_, brush) in &self.layers {
            if let Ok(solid) = brush.cast::<CompositionColorBrush>() {
                let _ = solid.SetColor(tint);
            }
        }
    }

    /// The property set whose "Scale" sizes the corners (see [`Rounded::corner_scale`]).
    pub fn corners(&self) -> Option<&CompositionPropertySet> {
        self.corners.as_ref()
    }

    /// The "Scale" that gives a `w` by `h` panel corners of radius `r` (0: the radius fitted),
    /// as near as fits.
    pub fn corner_scale(&self, r: f32, w: f32, h: f32) -> f32 {
        if self.radius <= 0.0 {
            return 1.0;
        }
        let want = if r > 0.0 { r / self.radius } else { 1.0 };
        // Each corner piece is `rounded_brush`'s inset wide, a little more than the radius.
        let inset = self.radius.ceil().max(1.0) + 1.0;
        want.min(w.min(h) / (2.0 * inset)).max(0.05)
    }

    /// Rounds the layers by `r` pixels and outlines them with a `thick` line of `edge`.
    pub fn fit(&mut self, gfx: &Gfx, panel: &ContainerVisual, r: f32, thick: f32, edge: Color) -> Result<()> {
        self.fit_with_config(&crate::config::Config::load().0, gfx, panel, r, thick, edge)
    }

    pub fn fit_with_config(&mut self, cfg: &crate::config::Config, gfx: &Gfx, panel: &ContainerVisual, r: f32, thick: f32, edge: Color) -> Result<()> {
        // With the dock in liquid glass, its panels are the same glass: livelier colour behind
        // them, and light along the edge instead of a hairline.
        let liquid = cfg.glass().liquid;
        // The dock's own copy of the screen behind this pop-up, bent at its edges like the
        // dock's glass (not Windows' blur, which only hands out an already-blurred picture).
        let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(gfx.hwnd) }.max(96) as f32 / 96.0;
        let area = if liquid { crate::liquid::area(&gfx.compositor, gfx.hwnd) } else { None };
        if area.is_some() {
            // It may have moved or opened: bring its copy up to date.
            crate::liquid::refresh();
        }
        let lens_key = area.as_ref().map(|a| std::rc::Rc::as_ptr(a) as usize).unwrap_or(0);
        // The tint follows the dock's glass type, so a switch in Settings (dark to acrylic, say)
        // reaches a pop-up that was made under the old one.
        let part = crate::material::Part::of(gfx.hwnd);
        let material = crate::material::of(part, cfg);
        let tint = panel_tint_of(part, cfg, crate::settings::popup_dark());
        let look = (r, thick, (edge.A, edge.R, edge.G, edge.B), liquid, (material.rim.round() as u32, material.bend.round() as u32), lens_key, (tint.A, tint.R, tint.G, tint.B), self.ground);
        if self.look == Some(look) {
            return Ok(());
        }
        let c = &gfx.compositor;
        self.radius = r;
        self.part = part;
        self.retint_with(tint);
        let corners = self.corners.clone();
        let follow = |nine: &CompositionNineGridBrush| {
            if let Some(p) = &corners {
                if let Err(e) = follow_corners(c, nine, p) {
                    crate::health::log(&format!("panel corners can't follow: {e}"));
                }
            }
        };
        if area.is_none() {
            crate::lens::forget(panel);
        }
        let mask_grid = gfx.rounded_brush(r, None)?;
        follow(&mask_grid);
        let mask: CompositionBrush = mask_grid.cast()?;
        for (sprite, brush) in &self.layers {
            if let (true, Some(a)) = (brush.cast::<CompositionBackdropBrush>().is_ok(), area.as_ref()) {
                sprite.SetBrush(&copy_of(gfx, panel, self.inside.as_ref(), a, &mask)?)?;
                let under: Vec<&ContainerVisual> = [&gfx.root, &gfx.outer].into_iter().chain(self.inside.as_ref()).collect();
                let size = panel.Size()?;
                let (band, out) = crate::lens::moving_rim(r, size.X.max(4.0 * r), size.Y.max(4.0 * r), scale, material.bend);
                let edge = patch_of(gfx, panel, self.inside.as_ref(), a, out).and_then(|patch| rim(c, panel, &patch, band, out, &mask));
                let edge = edge.inspect_err(|e| crate::health::log(&format!("liquid glass: a panel's edge can't bend on the move: {}", e.message()))).ok();
                crate::lens::add(c, gfx.hwnd, panel, sprite, edge, crate::lens::Kind::Panel, r, scale, &under);
                crate::lens::show(panel, !self.bare.get());
            } else if brush.cast::<CompositionBackdropBrush>().is_ok() {
                // Windows' mask brush won't take the blur: an alpha-mask effect will.
                let shaped = if liquid { crate::effects::vivid_masked(c, brush, &mask, 1.7)? } else { crate::effects::masked(c, brush, &mask)? };
                sprite.SetBrush(&shaped)?;
            } else {
                let m = c.CreateMaskBrush()?;
                match self.ground.filter(|_| brush.cast::<CompositionColorBrush>().is_ok()) {
                    Some(g) => {
                        let shades = c.CreateLinearGradientBrush()?;
                        shades.SetStartPoint(v2(0.0, 0.0))?;
                        shades.SetEndPoint(v2(if g.across { 1.0 } else { 0.0 }, 1.0))?;
                        for (at, colour) in [(0.0, g.top), (1.0, g.foot)] {
                            shades.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, colour)?)?;
                        }
                        m.SetSource(&shades)?;
                    }
                    None => m.SetSource(brush)?,
                }
                m.SetMask(&mask)?;
                sprite.SetBrush(&m)?;
            }
        }
        for old in self.border.drain(..) {
            let _ = panel.Children()?.Remove(&old);
        }
        if liquid {
            // (Sized by this panel's own scale: `thick`.)
            self.border = crate::rim::lit_edge(gfx, &panel.Children()?, r, thick, material.rim / 100.0, &follow)?;
        } else {
            let border = c.CreateSpriteVisual()?;
            let line = gfx.rounded_brush(r, Some((thick, edge)))?;
            follow(&line);
            border.SetBrush(&line)?;
            border.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            panel.Children()?.InsertAtTop(&border)?;
            self.border = vec![border];
        }
        self.look = Some(look);
        Ok(())
    }
}

/// Draws see-through (`k`: 0 to 1) as a whole: something on its way out, icon and all.
pub fn faded(ctx: &ID2D1DeviceContext, k: f32, draw: impl FnOnce() -> Result<()>) -> Result<()> {
    if k >= 0.999 {
        return draw();
    }
    let mut layer = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F { left: -1.0e7, top: -1.0e7, right: 1.0e7, bottom: 1.0e7 },
        geometricMask: std::mem::ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: k.max(0.0),
        opacityBrush: std::mem::ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        ctx.PushLayer(&layer, None::<&ID2D1Layer>);
        std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
        std::mem::ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    let done = draw();
    unsafe { ctx.PopLayer() };
    done
}

/// One piece of glass floating on its own: where it is on the panel, how round, and how it looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shard {
    pub rect: D2D_RECT_F,
    pub round: f32,
    pub tint: Color,
    /// 0 to 1, for one that comes or goes.
    pub alpha: f32,
}

/// A panel's own glass as separate pieces, with nothing between them: each bends what's behind it
/// and has its own lit edge.
pub struct Shards {
    root: ContainerVisual,
    made: Vec<MadeShard>,
    /// What the pieces were made with: the screen copy, the edge's bend and light, the scale, and
    /// whether they're solid.
    look: (usize, u32, u32, u32, bool),
    area: Option<std::rc::Rc<crate::liquid::Area>>,
    /// Where their panel is in the window, when it isn't the window's own panel (see
    /// `lens::on_panel`).
    pub on: Option<(f32, f32)>,
}

struct MadeShard {
    holder: ContainerVisual,
    tint: CompositionColorBrush,
    shown: Shard,
}

impl Shard {
    /// As round as `round`, or as fits. (Its corners are drawn a pixel wider than they are round.)
    pub fn new(rect: D2D_RECT_F, round: f32, tint: Color) -> Shard {
        let fits = ((rect.right - rect.left).min(rect.bottom - rect.top) / 2.0 - 1.0).floor();
        Shard { rect, round: round.min(fits).max(1.0), tint, alpha: 1.0 }
    }
}

impl Shards {
    /// Under everything on `panel`.
    pub fn new(c: &Compositor, panel: &ContainerVisual) -> Result<Shards> {
        let root = c.CreateContainerVisual()?;
        panel.Children()?.InsertAtBottom(&root)?;
        Ok(Shards { root, made: Vec::new(), look: Default::default(), area: None, on: None })
    }

    /// Over everything on `panel` so far: for a piece that's picked up and carried.
    pub fn over(c: &Compositor, panel: &ContainerVisual) -> Result<Shards> {
        let root = c.CreateContainerVisual()?;
        panel.Children()?.InsertAtTop(&root)?;
        Ok(Shards { root, made: Vec::new(), look: Default::default(), area: None, on: None })
    }

    /// Takes over the settings and the scale. Call when the panel is laid out.
    pub fn dress(&mut self, gfx: &Gfx, cfg: &crate::config::Config, s: f32) {
        self.area = crate::liquid::area(&gfx.compositor, gfx.hwnd);
        if self.area.is_some() {
            crate::liquid::refresh();
        }
        let material = crate::material::of(crate::material::Part::of(gfx.hwnd), cfg);
        let look = (self.area.as_ref().map_or(0, |a| std::rc::Rc::as_ptr(a) as usize), material.bend.to_bits(), material.rim.to_bits(), s.to_bits(), crate::access::opaque());
        if look != self.look {
            self.look = look;
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        self.made.clear();
        let _ = self.root.Children().and_then(|k| k.RemoveAll());
    }

    /// A spot on the panel (pixels) is on one of the pieces.
    pub fn hold(&self, x: f32, y: f32) -> bool {
        self.made.iter().any(|m| m.shown.alpha > 0.0 && x >= m.shown.rect.left && x < m.shown.rect.right && y >= m.shown.rect.top && y < m.shown.rect.bottom)
    }

    /// Shows `pieces`, the later ones over the earlier.
    pub fn show(&mut self, gfx: &Gfx, panel: &ContainerVisual, pieces: &[Shard]) {
        // Making a piece takes long enough to drop frames, so one that's nearly as round (less
        // than anyone can see) is moved and sized instead, from wherever it is in the list.
        let near = 2.0 * f32::from_bits(self.look.3);
        for (i, piece) in pieces.iter().enumerate() {
            let fits = |m: &MadeShard| (m.shown.round - piece.round).abs() <= near;
            if self.made.get(i).is_some_and(|m| !fits(m))
                && let Some(j) = (i + 1..self.made.len()).find(|&j| fits(&self.made[j]))
            {
                self.made.swap(i, j);
                // (Later pieces stay over earlier ones.)
                let kids = self.root.Children();
                let _ = kids.and_then(|k| {
                    k.Remove(&self.made[i].holder)?;
                    if i == 0 { k.InsertAtBottom(&self.made[i].holder) } else { k.InsertAbove(&self.made[i].holder, &self.made[i - 1].holder) }
                });
            }
            if self.made.get(i).is_none_or(|m| !fits(m)) {
                let on: Result<CompositionObject> = panel.cast();
                match on.and_then(|p| self.make(gfx, piece, ["p.Offset.X", "p.Offset.Y"], &[("p", &p)], true)) {
                    Ok(new) => {
                        let kids = self.root.Children();
                        if let Some(old) = self.made.get(i) {
                            let _ = kids.and_then(|k| k.InsertAbove(&new.holder, &old.holder).and_then(|_| k.Remove(&old.holder)));
                            self.made[i] = new;
                        } else {
                            let _ = kids.and_then(|k| k.InsertAtTop(&new.holder));
                            self.made.push(new);
                        }
                    }
                    Err(e) => {
                        crate::health::log(&format!("a piece of glass couldn't be made: {}", e.message()));
                        return;
                    }
                }
            }
            let m = &mut self.made[i];
            let r = piece.rect;
            // (Also when nothing changed: a piece just made has to be told where it is.)
            crate::lens::place(&m.holder, [r.left, r.top, r.right - r.left, r.bottom - r.top]);
            if let Some(on) = self.on {
                crate::lens::on_panel(&m.holder, on);
            }
            if m.shown == *piece {
                continue;
            }
            let _ = m.holder.SetOffset(v3(r.left, r.top, 0.0));
            let _ = m.holder.SetSize(v2(r.right - r.left, r.bottom - r.top));
            let _ = m.holder.SetOpacity(piece.alpha.clamp(0.0, 1.0));
            let _ = m.tint.SetColor(if crate::access::opaque() { solid_tint(piece.tint) } else { piece.tint });
            // (Its corners stay as they were made.)
            m.shown = Shard { round: m.shown.round, ..*piece };
        }
        for m in self.made.iter_mut().skip(pieces.len()) {
            if m.shown.alpha != 0.0 {
                m.shown.alpha = 0.0;
                let _ = m.holder.SetOpacity(0.0);
            }
        }
    }

    /// A piece of this glass for something that moves by itself: it goes in that one's layer, and
    /// is as large and placed as its owner makes it. `at`: where that layer is in the window, x and
    /// y, as expressions of what `with` names.
    pub fn follower(&self, gfx: &Gfx, round: f32, tint: Color, at: [&str; 2], with: &[(&str, &CompositionObject)]) -> Result<ContainerVisual> {
        // (Its size is its owner's to say.)
        let piece = Shard::new(D2D_RECT_F { left: 0.0, top: 0.0, right: 4.0 * round, bottom: 4.0 * round }, round, tint);
        let made = self.make(gfx, &piece, at, with, false)?;
        made.holder.SetOpacity(1.0)?;
        // (Nothing shows through it with Windows' transparency effects off.)
        made.tint.SetColor(if crate::access::opaque() { solid_tint(tint) } else { tint })?;
        Ok(made.holder)
    }

    /// `lensed`: it stays where it's put, so it gets a lens (one that moves by itself shows the
    /// flat bend, which follows it).
    fn make(&self, gfx: &Gfx, piece: &Shard, at: [&str; 2], with: &[(&str, &CompositionObject)], lensed: bool) -> Result<MadeShard> {
        let c = &gfx.compositor;
        let s = f32::from_bits(self.look.3);
        let r = piece.round;
        let holder = c.CreateContainerVisual()?;
        let (w, h) = (piece.rect.right - piece.rect.left, piece.rect.bottom - piece.rect.top);
        holder.SetSize(v2(w, h))?;
        holder.SetOffset(v3(piece.rect.left, piece.rect.top, 0.0))?;
        let mask: CompositionBrush = gfx.rounded_brush(r, None)?.cast()?;
        let body = c.CreateSpriteVisual()?;
        body.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        match &self.area {
            Some(area) => {
                let band = (r * 0.8).max(5.0 * s).min(w.min(h) * 0.34).max(1.0);
                // (With a lens over it, the copy is flat: the rim is the lens's.)
                let depth = if lensed { 0.0 } else { bend_depth(band, f32::from_bits(self.look.1) * s) };
                let patch = c.CreateVisualSurface()?;
                patch.SetSourceVisual(&area.visual)?;
                for (prop, expr) in [
                    ("SourceOffset", format!("Vector2(rt.Offset.X + wn.Offset.X + {} + q.Offset.X + {pad} + {depth}, rt.Offset.Y + wn.Offset.Y + {} + q.Offset.Y + {pad} + {depth})", at[0], at[1], pad = area.pad)),
                    ("SourceSize", format!("Vector2(Max(q.Size.X - {0}, 1), Max(q.Size.Y - {0}, 1))", 2.0 * depth)),
                ] {
                    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                    if prop == "SourceOffset" {
                        for (name, object) in with {
                            ex.SetReferenceParameter(&HSTRING::from(*name), *object)?;
                        }
                        ex.SetReferenceParameter(&HSTRING::from("rt"), &gfx.root)?;
                        ex.SetReferenceParameter(&HSTRING::from("wn"), &gfx.outer)?;
                    }
                    ex.SetReferenceParameter(&HSTRING::from("q"), &holder)?;
                    patch.StartAnimation(&HSTRING::from(prop), &ex)?;
                }
                if lensed {
                    let picture = c.CreateSurfaceBrushWithSurface(&patch)?;
                    picture.SetStretch(CompositionStretch::Fill)?;
                    let shaped = c.CreateMaskBrush()?;
                    shaped.SetSource(&picture)?;
                    shaped.SetMask(&mask)?;
                    body.SetBrush(&shaped)?;
                } else {
                    body.SetBrush(&bend(c, &holder, &patch, band, depth, &mask)?)?;
                }
            }
            None => body.SetBrush(&crate::effects::vivid_masked(c, &c.CreateHostBackdropBrush()?.cast()?, &mask, 1.7)?)?,
        }
        let tint = c.CreateColorBrushWithColor(if crate::access::opaque() { solid_tint(piece.tint) } else { piece.tint })?;
        let film = c.CreateSpriteVisual()?;
        film.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let shaped = c.CreateMaskBrush()?;
        shaped.SetSource(&tint)?;
        shaped.SetMask(&mask)?;
        film.SetBrush(&shaped)?;
        let kids = holder.Children()?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&film)?;
        if let Some(area) = self.area.as_ref().filter(|_| lensed) {
            // The bend for while it's on the move: what's behind it and a little further out.
            let (band, out) = crate::lens::moving_rim(r, w.max(4.0 * r), h.max(4.0 * r), s, f32::from_bits(self.look.1));
            let edge = (|| -> Result<SpriteVisual> {
                let patch = c.CreateVisualSurface()?;
                patch.SetSourceVisual(&area.visual)?;
                for (prop, expr) in [
                    ("SourceOffset", format!("Vector2(rt.Offset.X + wn.Offset.X + {} + q.Offset.X + {pad} - {out}, rt.Offset.Y + wn.Offset.Y + {} + q.Offset.Y + {pad} - {out})", at[0], at[1], pad = area.pad)),
                    ("SourceSize", format!("Vector2(q.Size.X + {0}, q.Size.Y + {0})", 2.0 * out)),
                ] {
                    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                    if prop == "SourceOffset" {
                        for (name, object) in with {
                            ex.SetReferenceParameter(&HSTRING::from(*name), *object)?;
                        }
                        ex.SetReferenceParameter(&HSTRING::from("rt"), &gfx.root)?;
                        ex.SetReferenceParameter(&HSTRING::from("wn"), &gfx.outer)?;
                    }
                    ex.SetReferenceParameter(&HSTRING::from("q"), &holder)?;
                    patch.StartAnimation(&HSTRING::from(prop), &ex)?;
                }
                rim(c, &holder, &patch, band, out, &mask)
            })();
            let edge = edge.inspect_err(|e| crate::health::log(&format!("liquid glass: a card's edge can't bend on the move: {}", e.message()))).ok();
            crate::lens::add(c, gfx.hwnd, &holder, &body, edge, crate::lens::Kind::Card, r, s, &[&gfx.root, &gfx.outer]);
        }
        // Its lit edge (see `rim`).
        let rim = f32::from_bits(self.look.2) / 100.0;
        crate::rim::lit_edge(gfx, &kids, r, s, rim, &|_| {})?;
        // (Not yet as asked: `show` sets the rest.)
        Ok(MadeShard { holder, tint, shown: Shard { alpha: -1.0, ..*piece } })
    }
}

const LIGHT_PANEL: Color = Color { A: 170, R: 243, G: 243, B: 243 };

/// `tint` as it looks over solid dark glass: what a piece floating on the desktop is painted
/// when nothing may show through it.
fn solid_tint(tint: Color) -> Color {
    let a = tint.A as u32;
    let over = |c: u8, under: u32| ((c as u32 * a + under * (255 - a)) / 255) as u8;
    Color { A: 255, R: over(tint.R, 36), G: over(tint.G, 35), B: over(tint.B, 36) }
}

#[test]
fn a_solid_piece_keeps_its_look_over_dark_glass() {
    let card = solid_tint(Color { A: 66, R: 36, G: 35, B: 36 });
    assert_eq!((card.A, card.R, card.G, card.B), (255, 36, 35, 36));
    let lit = solid_tint(Color { A: 255, R: 255, G: 255, B: 255 });
    assert_eq!((lit.R, lit.G, lit.B), (255, 255, 255));
}
/// The least tint of a panel over the dock's own glass, so its text reads.
const PANEL_LEAST: u8 = 102;

/// The tint of the glass panels that rise out of the dock (menus, calendar, Quick Settings):
/// in dark mode the dock's own background colour, so they look like the same glass.

pub fn panel_tint(part: crate::material::Part, dark: bool) -> Color {
    panel_tint_of(part, &crate::config::Config::load().0, dark)
}

/// [`panel_tint`] for the dock's glass as `cfg` sets it.
pub fn panel_tint_for(cfg: &crate::config::Config, dark: bool) -> Color {
    panel_tint_of(crate::material::Part::Panel, cfg, dark)
}

/// [`panel_tint_for`] the glass of `part`.
pub fn panel_tint_of(part: crate::material::Part, cfg: &crate::config::Config, dark: bool) -> Color {
    let look = cfg.glass_themed();
    let material = crate::material::of(part, cfg);
    if !dark {
        // Liquid glass stays clear in the light theme: its panels are as thin as the dark ones
        // (what keeps the text readable is the copy behind them, see `liquid::lift_table`).
        let a = if crate::access::opaque() { 255 } else { LIGHT_PANEL.A };
        let thin = ((material.tint * 2.55).round() as u8).saturating_add(material.extra_tint);
        return if look.liquid { Color { A: if crate::access::opaque() { 255 } else { thin }, ..LIGHT_PANEL } } else { Color { A: a, ..LIGHT_PANEL } };
    }
    // Liquid glass is the dock's own, with a little more of its tint under small words.
    let words = material.extra_tint;
    if look.liquid {
        let (r, g, b) = if look.light { let (r, g, b, _) = crate::config::DARK_GLASS; (r, g, b) } else { (look.tint.0, look.tint.1, look.tint.2) };
        let a = (material.tint * 2.55).round() as u8;
        let a = if crate::access::opaque() { 255 } else { a.saturating_add(words) };
        return Color { A: a, R: r, G: g, B: b };
    }
    // Light or nearly clear dock glass: the panels keep the dark glass, so their text reads.
    let (r, g, b, a) = if look.light { crate::config::DARK_GLASS } else { look.tint };
    let a = a.max(PANEL_LEAST);
    Color { A: a, R: r, G: g, B: b }
}

/// How icon tiles are drawn (their "material").
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IconStyle {
    /// A smooth tile in the icon's colour.
    Flat,
    /// White glass logo floating over a see-through tile.
    Glass,
    /// Each app's colours, with shiny glass edges lit from the
    /// top and the logo floating over its tile.
    GlassColor,
    /// Neumorphism: a tile the colour of a soft surface, lit from the top left.
    Soft,
    /// Soft 3D clay: a soft cushion of a tile in the app's colour, with its logo inflated.
    Clay,
    /// Chunky: a tile with a thick lower edge, its logo raised off it, over soft shadows.
    Raised,
    /// Every icon as a single-colour glyph on a plain tile.
    Mono,
    /// Material You: a tile in a pastel tone of the app's colour.
    Material,
    /// Each app's own shape, no tile (the same as the "Original icons" shape).
    Freeform,
}

impl IconStyle {
    /// Every style: (style, its setting, the name shown).
    pub const ALL: [(IconStyle, &'static str, &'static str); 8] = [
        (IconStyle::Flat, "flat", crate::lang::nt!("Filled")),
        (IconStyle::Glass, "glass", crate::lang::nt!("Clear")),
        (IconStyle::GlassColor, "glass-color", crate::lang::nt!("Glass")),
        (IconStyle::Clay, "clay", crate::lang::nt!("Clay")),
        (IconStyle::Raised, "raised", crate::lang::nt!("Raised")),
        (IconStyle::Mono, "mono", crate::lang::nt!("Mono")),
        (IconStyle::Material, "material", crate::lang::nt!("Material You")),
        (IconStyle::Freeform, "freeform", crate::lang::nt!("Freeform")),
    ];

    pub fn from_setting(s: &str) -> IconStyle {
        match s.trim().to_lowercase().as_str() {
            "glass" | "liquid" | "liquid glass" | "glassmorphism" | "glass-clear" | "clear glass" => IconStyle::Glass,
            "glass-color" | "glass-colour" | "glass color" | "glass colour" | "colour glass" | "color glass" => IconStyle::GlassColor,
            "soft" | "neumorphism" | "neumorphic" | "soft 3d" => IconStyle::GlassColor,
            "clay" | "claymorphism" | "soft 3d clay" | "puffy" | "inflated" => IconStyle::Clay,
            "raised" | "chunky" => IconStyle::Raised,
            "mono" | "monochrome" | "glyph" | "glyphs" => IconStyle::Mono,
            "material" | "material you" | "android" => IconStyle::Material,
            "freeform" | "free" | "custom" | "silhouette" => IconStyle::Freeform,
            _ => IconStyle::Flat,
        }
    }
}

/// Icon art rebuilt in a style from its own shapes. The glyph (a loose icon's own shape, or the
/// part of a full-square icon that stands out from its background) becomes a height map lit
/// from the top left:
/// - the two liquid glass styles: see `glass_pixels`;
/// - soft 3D: see `soft_pixels` and `clay_pixels`;
/// - raised: see `raised_pixels`.
/// Premultiplied BGRA, the same size as the icon.
fn restyle_pixels(px: &[u8], w: u32, h: u32, info: &IconInfo, style: IconStyle, surface: [f32; 3], dark: bool) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let n = w * h;
    let cut = info.plain_back();
    // Keep the stylized relief, but give unplated monochrome marks readable ink.
    let light_surface = luminance(surface) > 0.5;
    let reverse_ink = !cut && matches!(style, IconStyle::GlassColor | IconStyle::Clay | IconStyle::Soft | IconStyle::Raised)
        && if light_surface { info.avg.iter().all(|&v| v >= 0.8) } else { info.avg.iter().all(|&v| v <= 0.2) };
    let mut col = vec![[0.0f32; 3]; n];
    let mut alpha = vec![0.0f32; n];
    let mut mask = vec![0.0f32; n];
    let [bx0, by0, bx1, by1] = info.bbox;
    // These styles cast a shadow of their own.
    let shadow = shadow_below(px);
    for i in 0..n.min(px.len() / 4) {
        let p = &px[i * 4..i * 4 + 4];
        if painted_shadow(p, shadow) { continue; }
        let a = p[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let c = [(p[2] as f32 / 255.0 / a).min(1.0), (p[1] as f32 / 255.0 / a).min(1.0), (p[0] as f32 / 255.0 / a).min(1.0)];
        col[i] = if reverse_ink { c.map(|v| 1.0 - v) } else { c };
        alpha[i] = a;
        mask[i] = a;
    }
    if cut {
        // Keep the mark alone, compared with the background's own colour at each spot.
        let size = (bx1 - bx0).max(by1 - by0).max(8.0);
        let solid: Vec<f32> = alpha.iter().map(|&a| if a >= 0.9 { 1.0 } else { 0.0 }).collect();
        let rim = blur(&solid, w, h, ((size * 0.02).round() as usize).max(1));
        let gain = mark_gain(&col, &alpha, &rim, w, |x, y| info.back_at(x, y));
        for i in 0..n {
            if alpha[i] <= 0.0 { continue; }
            let back = info.back_at((i % w) as f32, (i / w) as f32);
            // The soft outline of a disc isn't part of a mark that stays clear of it.
            let lip = if info.mark.is_some() { ((rim[i] - 0.90) / 0.08).clamp(0.0, 1.0) } else { 1.0 };
            mask[i] = alpha[i] * lip * if style == IconStyle::Flat {
                let distance = (0..3).map(|k| (col[i][k] - back[k]).abs()).fold(0.0f32, f32::max);
                ((distance - 0.035) * 6.0).clamp(0.0, 1.0)
            } else {
                // White on clear glass, even a trace of the background would show.
                let trace = if style == IconStyle::Glass { 0.07 } else { 0.02 };
                ((apart(col[i], back) * gain - trace) * 3.6).clamp(0.0, 1.0)
            };
        }
    }
    if style == IconStyle::Flat {
        // Carry only the mark across the tile, without a second circular plate.
        let mut out = px.to_vec();
        for (pixel, (a,k)) in out.chunks_exact_mut(4).zip(alpha.iter().zip(mask.iter())) {
            let opacity = k / a.max(0.001);
            for c in pixel { *c = (*c as f32 * opacity).round() as u8; }
        }
        return out;
    }
    // Softness in proportion to the visible icon.
    let size = (bx1 - bx0).max(by1 - by0).max(8.0);
    if style == IconStyle::Soft {
        return soft_pixels(&col, &mask, w, h, size, dark);
    }
    if style == IconStyle::Clay {
        return clay_pixels(&col, &alpha, &mask, w, h, size, cut, surface);
    }
    if style == IconStyle::Raised {
        return raised_pixels(&col, if cut { &mask } else { &alpha }, w, h, size, cut, (by0, by1), surface);
    }
    glass_pixels(&col, &alpha, &mask, w, h, size, by0, by1 - by0, cut, style == IconStyle::GlassColor, dark, luminance(surface))
}

/// Liquid glass rebuilt from the glyph (`mask`, from `restyle_pixels`), lit from the
/// top left. A lightly blurred copy of the glyph gives the crisp bright edge where its sides
/// face the light; a softer one its gentle curve; a much softer one, dropped a little, the
/// shadow it casts, so it floats.
/// - clear (`colour` false): the glyph alone, as white glass without its colours; never shaded
///   dark, it only gets clearer where it's darker or curves away;
/// - colour: the glyph keeps its colours as coloured glass (a full-square icon loses its
///   background, which the tile, in that colour, stands in for), with bright rims and a shadow.
/// `top` and `tall`: where the visible icon starts and how tall it is (pixels). `surface`: how
/// light the tile is.
/// Premultiplied BGRA.
#[allow(clippy::too_many_arguments)]
fn glass_pixels(col: &[[f32; 3]], alpha: &[f32], mask: &[f32], w: usize, h: usize, size: f32, top: f32, tall: f32, cut: bool, colour: bool, dark: bool, surface: f32) -> Vec<u8> {
    let n = w * h;
    // Coloured glass needs bolder rims and shadow to read once the icon is shrunk to the dock.
    let k = |clear: f32, coloured: f32| (size * if colour { coloured } else { clear }).round().max(1.0) as usize;
    let (rc, rs, rsh, drop) = (k(0.012, 0.028), k(0.03, 0.06), k(0.04, 0.06), k(0.03, 0.045));
    let crisp = blur(mask, w, h, rc);
    let soft = blur(&blur(mask, w, h, rs), w, h, rs);
    let shadow = blur(&blur(mask, w, h, rsh), w, h, rsh);
    // Coloured glass casts a chromatic shadow: a deep tone of the glyph's own colour nearby
    // (its colour blurred like the shadow, then divided by the shadow).
    let tint: Vec<[f32; 3]> = if colour {
        let ch = |k: usize| blur(&blur(&(0..n).map(|i| col[i][k] * mask[i]).collect::<Vec<_>>(), w, h, rsh), w, h, rsh);
        let (r, g, b) = (ch(0), ch(1), ch(2));
        (0..n).map(|i| {
            let s = shadow[i].max(1e-4);
            [(r[i] / s).min(1.0) * 0.15, (g[i] / s).min(1.0) * 0.15, (b[i] / s).min(1.0) * 0.15]
        }).collect()
    } else {
        Vec::new()
    };
    // How squarely a spot faces the light: about 1 on an edge facing it, -1 on one facing away,
    // 0 on flat parts. `k` undoes the blur's spreading of the edge. Clear glass is lit from the
    // top left. Coloured glass is lit mostly from above and a little from the left
    // so its sides catch some light too.
    let facing = |map: &[f32], x: usize, y: usize, k: f32| -> (f32, f32) {
        let gx = (map[y * w + (x + 1).min(w - 1)] - map[y * w + x.saturating_sub(1)]) * k;
        let gy = (map[(y + 1).min(h - 1) * w + x] - map[y.saturating_sub(1) * w + x]) * k;
        let face = if colour { gy * 0.9 + gx * 0.45 } else { (gx + gy) * std::f32::consts::FRAC_1_SQRT_2 };
        (face, (gx * gx + gy * gy).sqrt().min(1.0))
    };
    let (kc, ks) = ((2 * rc + 1) as f32 / 2.0, (2 * rs + 1) as f32 / 2.0);
    // The wide glow's map (coloured glass only): about 4 dock pixels across.
    let rw = k(0.06, 0.06);
    let wide = if colour { blur(&blur(mask, w, h, rw), w, h, rw) } else { Vec::new() };
    let kw = (2 * rw + 1) as f32 / 2.0;
    let white = [1.0f32; 3];
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let shade = match (colour, dark) {
        (true, true) => 0.65,
        (true, false) => 0.45,
        (false, true) => 0.40,
        (false, false) => 0.30,
    };
    // Clear glass has no colours to tell an icon's parts apart, so its darker parts are clearer.
    let (lo, hi) = {
        let mut lums: Vec<f32> = (0..n).step_by(3).filter(|&i| mask[i] > 0.5).map(|i| luminance(col[i])).collect();
        lums.sort_by(f32::total_cmp);
        let pick = |share: usize| lums.get(lums.len() * share / 100).copied().unwrap_or(0.0);
        (pick(5), pick(95))
    };
    let detail = !colour && !cut && hi - lo > 0.15;
    let mut out = vec![0u8; n * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let m = mask[i];
            let s = if y >= drop { shadow[(y - drop) * w + x] } else { 0.0 };
            if m <= 0.0 && s <= 0.0 && alpha[i] <= 0.0 {
                continue;
            }
            let (face, edge) = facing(&crisp, x, y, kc);
            let (curve, _) = facing(&soft, x, y, ks);
            let hl = (face.max(0.0) * 1.2).min(1.0) * m;
            let rim = edge * m * 0.35;
            let (c, a) = if colour {
                // Coloured glass: lighter towards its top, a little see-through towards its
                // bottom (the tile's colour shows through), a gentle bulge, and a bright rim all
                // round, strongest on its top edges and again, fainter, on its bottom ones, where
                // light passing through the glass gathers.
                // Besides the thin rims, add a wide soft glow just
                // inside the top edges (fainter inside the bottom ones) and slightly darker sides.
                let g = if cut { m } else { alpha[i] };
                let t = ((y as f32 - top) / tall.max(1.0)).clamp(0.0, 1.0);
                let spec = (face.max(0.0) * 1.3 + (-face).max(0.0) * 0.75).min(1.0) * m;
                let gyw = (wide[(y + 1).min(h - 1) * w + x] - wide[y.saturating_sub(1) * w + x]) * kw;
                let glow = (gyw.max(0.0) + (-gyw).max(0.0) * 0.5).min(1.0) * m * 0.4;
                let gxc = (crisp[y * w + (x + 1).min(w - 1)] - crisp[y * w + x.saturating_sub(1)]) * kc;
                let gyc = (crisp[(y + 1).min(h - 1) * w + x] - crisp[y.saturating_sub(1) * w + x]) * kc;
                let side = (gxc.abs() - gyc.abs()).max(0.0).min(1.0) * m;
                let mut c = mix3(col[i], white, 0.14 * (1.0 - t));
                c = mix3(c, white, (curve.max(0.0) * 0.35).min(0.35) * m);
                c = mix3(c, white, glow);
                c = [c[0] * (1.0 - 0.22 * side), c[1] * (1.0 - 0.22 * side), c[2] * (1.0 - 0.22 * side)];
                c = mix3(c, white, spec.max(edge * m * 0.3) * 0.9);
                // The light may not wash a dark mark out of a lighter tile.
                let (own, now) = (luminance(col[i]), luminance(c));
                let gap = surface - own;
                let most = own + gap * (0.34 - 0.2 * gap + 0.14 * face.clamp(0.0, 1.0));
                if gap > 0.15 && now > most {
                    c = mix3(c, col[i], (now - most) / (now - own).max(1e-4));
                }
                let mut a = g * if cut { 0.97 - 0.12 * t } else { 1.0 - 0.12 * t };
                a += spec * 0.8 * (1.0 - a);
                // Over its chromatic shadow, which shows only outside the glyph.
                let sa = s * shade * (1.0 - g);
                let total = a + sa * (1.0 - a);
                if total <= 0.0 {
                    continue;
                }
                let st = if y >= drop { tint[(y - drop) * w + x] } else { [0.0; 3] };
                let under = sa * (1.0 - a);
                ([(c[0] * a + st[0] * under) / total, (c[1] * a + st[1] * under) / total, (c[2] * a + st[2] * under) / total], total)
            } else {
                let c = white;
                let mut a = m * 0.94;
                if detail {
                    let t = ((luminance(col[i]) - lo) / (hi - lo)).clamp(0.0, 1.0);
                    a *= 0.45 + 0.55 * t;
                }
                a += rim * 0.5 * (1.0 - a);
                a *= 1.0 - 0.22 * (-curve).clamp(0.0, 1.0);
                a += hl * (1.0 - a);
                // Over its shadow (black), which shows only outside the glyph.
                let sa = s * shade * (1.0 - m);
                let total = a + sa * (1.0 - a);
                if total <= 0.0 {
                    continue;
                }
                ([c[0] * a / total, c[1] * a / total, c[2] * a / total], total)
            };
            let a = a.clamp(0.0, 1.0);
            let o = &mut out[i * 4..i * 4 + 4];
            o[0] = (c[2].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[1] = (c[1].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[2] = (c[0].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// Soft 3D (neumorphism): the glyph alone, raised out of its tile like the tile is out of the
/// dock, lit from the top left. Neumorphism lives on contrast it doesn't have, so the glyph is
/// clear: light in dark mode, dark in light mode, plain (no app colour), its own light and dark
/// parts kept as lighter and darker tones; a crisp lit edge on its top-left sides and a shaded one on its
/// bottom-right sides; and, outside it, a soft dark shadow to the bottom right and a soft light
/// one to the top left. Premultiplied BGRA.
fn soft_pixels(col: &[[f32; 3]], mask: &[f32], w: usize, h: usize, size: f32, dark: bool) -> Vec<u8> {
    let n = w * h;
    let px = |f: f32| (size * f).round().max(1.0) as usize;
    let (rc, rsh, off) = (px(0.022), px(0.035), px(0.03));
    let crisp = blur(mask, w, h, rc);
    let soft = blur(&blur(mask, w, h, rsh), w, h, rsh);
    let k = (2 * rc + 1) as f32 / 2.0;
    let ink = if dark { 0.92 } else { 0.30 };
    let (dark_a, light_a) = if dark { (0.60, 0.10) } else { (0.22, 0.85) };
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let mut out = vec![0u8; n * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let m = mask[i];
            // The shadow lies to the bottom right (its shape moved down-right), the light to
            // the top left.
            let sd = if x >= off && y >= off { soft[(y - off) * w + x - off] } else { 0.0 };
            let sl = if x + off < w && y + off < h { soft[(y + off) * w + x + off] } else { 0.0 };
            let (sa, la) = (sd * dark_a * (1.0 - m), sl * light_a * (1.0 - m));
            if m <= 0.0 && sa <= 0.0 && la <= 0.0 {
                continue;
            }
            let gx = (crisp[y * w + (x + 1).min(w - 1)] - crisp[y * w + x.saturating_sub(1)]) * k;
            let gy = (crisp[(y + 1).min(h - 1) * w + x] - crisp[y.saturating_sub(1) * w + x]) * k;
            let face = (gx + gy) * std::f32::consts::FRAC_1_SQRT_2;
            // Its own parts stay apart: lighter parts of the icon a little lighter.
            let detail = 0.7 + 0.3 * luminance(col[i]);
            // Plain, without the app's colour, as neumorphic icons are.
            let mut c = [ink * detail; 3];
            c = mix3(c, [1.0; 3], (face.max(0.0) * 0.75).min(1.0) * m);
            c = mix3(c, [0.0; 3], ((-face).max(0.0) * if dark { 0.55 } else { 0.35 }).min(1.0) * m);
            // Glyph over its two shadows (white light over the black shadow where they meet).
            let under_a = sa + la * (1.0 - sa);
            let under_c = if under_a > 0.0 { la / under_a } else { 0.0 };
            let a = m + under_a * (1.0 - m);
            if a <= 0.0 {
                continue;
            }
            let u = under_a * (1.0 - m);
            let c = [(c[0] * m + under_c * u) / a, (c[1] * m + under_c * u) / a, (c[2] * m + under_c * u) / a];
            let a = a.clamp(0.0, 1.0);
            let o = &mut out[i * 4..i * 4 + 4];
            o[0] = (c[2].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[1] = (c[1].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[2] = (c[0].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// A colour lit (`d` above 0) or shaded (below 0), keeping its hue and strength: adding the same
/// to every channel would grey it. Black stays nearly black, and white stays white.
fn lit_tone(c: [f32; 3], d: f32) -> [f32; 3] {
    // Even pure black takes a trace of light.
    const TRACE: f32 = 0.02;
    let most = c[0].max(c[1]).max(c[2]);
    let to = (most + d * (0.3 + 0.7 * most)).clamp(0.0, 1.0);
    c.map(|v| ((v + TRACE) * (to + TRACE) / (most + TRACE) - TRACE).clamp(0.0, 1.0))
}

/// The side of something raised: a deeper tone of its face (`k` of it). Black has no deeper
/// tone, so its side catches a little light instead and still shows.
fn side_tone(c: [f32; 3], k: f32) -> [f32; 3] {
    let dark = 1.0 - c[0].max(c[1]).max(c[2]).clamp(0.0, 1.0);
    c.map(|v| v * k + 0.17 * dark.powi(3))
}

/// A shape with its outer corners rounded off. Parts too thin for that stay as they are.
fn soften(mask: &[f32], w: usize, h: usize, size: f32) -> Vec<f32> {
    let r = (size * 0.035).round() as usize;
    if r == 0 { return mask.to_vec(); }
    let wide = blur(&blur(mask, w, h, r), w, h, r);
    // The blur climbs from 0 to 1 over about 4r pixels: back to an edge a pixel or two soft.
    let k = r as f32 * 1.5;
    let round: Vec<f32> = mask.iter().zip(&wide).map(|(m, v)| m.min(((v - 0.44) * k + 0.5).clamp(0.0, 1.0))).collect();
    // Small lettering is all corners.
    if round.iter().sum::<f32>() < 0.94 * mask.iter().sum::<f32>() { return mask.to_vec(); }
    // What went is a corner if it's small, and a thin part of the shape if it's long.
    let mut gone: Vec<bool> = mask.iter().zip(&round).map(|(m, v)| m - v > 0.3).collect();
    let mut thin = vec![0.0f32; mask.len()];
    let mut part = Vec::new();
    for start in 0..gone.len() {
        if !gone[start] { continue; }
        gone[start] = false;
        part.clear();
        part.push(start);
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0, h, 0);
        let mut next = 0;
        while next < part.len() {
            let (x, y) = (part[next] % w, part[next] / w);
            next += 1;
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                if nx < w && ny < h && std::mem::take(&mut gone[ny * w + nx]) { part.push(ny * w + nx); }
            }
        }
        if (x1 - x0).max(y1 - y0) > r * 5 / 2 {
            for &i in &part { thin[i] = 1.0; }
        }
    }
    let keep = spread_min_max(&thin, w, h, 2, true);
    mask.iter().zip(&round).zip(&keep).map(|((m, v), k)| if *k > 0.0 { *m } else { *v }).collect()
}

/// Soft 3D (clay): the glyph inflated like a soft cushion of clay, lit from above (a little from the
/// left). Its corners are rounded off, and wide blurs of it are its height, so it bulges most in the
/// middle of each stroke:
/// - faces turned to the light are lighter (matte: no shine, least of all on dark clay);
/// - those turned away are shaded in a deeper tone of its own colour (a full-square icon's glyph
///   picks up some of the tile's colour, `back`, there, as light bounces off the tile);
/// - its edges, where it curves down onto the tile, a little darker all round.
/// It sits on the tile over a soft shadow in a deep tone of the tile's colour. A full-square icon
/// keeps only its glyph (the tile stands in for its background). Premultiplied BGRA.
#[allow(clippy::too_many_arguments)]
fn clay_pixels(col: &[[f32; 3]], alpha: &[f32], mask: &[f32], w: usize, h: usize, size: f32, cut: bool, back: [f32; 3]) -> Vec<u8> {
    let n = w * h;
    let px = |f: f32| (size * f).round().max(1.0) as usize;
    let shape = soften(if cut { mask } else { alpha }, w, h, size);
    // Big enough to still show once the icon is shrunk to dock size.
    let (rim, dome, rsh, drop) = (px(0.045), px(0.11), px(0.055), px(0.055));
    let near = blur(&blur(&shape, w, h, rim), w, h, rim);
    let far = blur(&blur(&shape, w, h, dome), w, h, dome);
    let shadow = blur(&blur(&shape, w, h, rsh), w, h, rsh);
    let norm = |x: f32, y: f32, z: f32| {
        let len = (x * x + y * y + z * z).sqrt();
        (x / len, y / len, z / len)
    };
    // Undo the blur's spreading, so the steepest slope of each is about 1, then puff it up.
    let slope = |x: usize, y: usize| {
        let of = |map: &[f32], r: usize, much: f32| {
            let k = (2 * r + 1) as f32 / 2.0 * much;
            ((map[y * w + (x + 1).min(w - 1)] - map[y * w + x.saturating_sub(1)]) * k, (map[(y + 1).min(h - 1) * w + x] - map[y.saturating_sub(1) * w + x]) * k)
        };
        let (a, b) = (of(&near, rim, 0.9), of(&far, dome, 1.0));
        (a.0 + b.0, a.1 + b.1)
    };
    let (lx, ly, lz) = norm(-0.45, -0.85, 1.0);
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let shade = [back[0] * 0.35, back[1] * 0.35, back[2] * 0.35];
    let mut out = vec![0u8; n * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let g = shape[i];
            let s = if y >= drop { shadow[(y - drop) * w + x] } else { 0.0 };
            let sa = s * 0.55 * (1.0 - g);
            if g <= 0.0 && sa <= 0.0 {
                continue;
            }
            let (gx, gy) = slope(x, y);
            let (nx, ny, nz) = norm(-gx, -gy, 1.0);
            // How much more (or less) this spot faces the light than a flat one.
            let lit = nx * lx + ny * ly + nz * lz - lz;
            let mut c = col[i];
            if lit > 0.0 {
                let most = 0.12 + 0.30 * luminance(c);
                c = mix3(c, [1.0; 3], most * (lit * 3.0).min(1.0) * g);
            } else {
                // Light colours need less shade to look round, and turn grey with more.
                let deep = 0.55 + 0.20 * luminance(c);
                c = mix3(c, c.map(|v| v * deep), ((-lit) * 1.5).min(0.8) * g);
            }
            // Darker where it curves down onto the tile.
            let edge = (1.0 - near[i] * 1.5).clamp(0.0, 1.0) * g;
            c = mix3(c, c.map(|v| v * 0.7), edge * 0.25);
            // Glyph over its shadow, which shows only outside it.
            let a = g + sa * (1.0 - g);
            if a <= 0.0 {
                continue;
            }
            let c = mix3(shade, c, g / a);
            let a = a.clamp(0.0, 1.0);
            let o = &mut out[i * 4..i * 4 + 4];
            o[0] = (c[2].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[1] = (c[1].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[2] = (c[0].clamp(0.0, 1.0) * a * 255.0).round() as u8;
            o[3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// Raised: the glyph as a flat piece with some thickness, standing off its tile. It keeps its own
/// colours, a little lighter towards its top; below it, its side shows in a deeper tone; and it
/// casts a soft shadow in a deep tone of the tile's colour. `ends`: the top and bottom of the
/// visible icon. A full-square icon keeps only its glyph (`cut`). Premultiplied BGRA.
#[allow(clippy::too_many_arguments)]
fn raised_pixels(col: &[[f32; 3]], shape: &[f32], w: usize, h: usize, size: f32, cut: bool, ends: (f32, f32), back: [f32; 3]) -> Vec<u8> {
    // A full-square icon is drawn bigger than a loose one, so its glyph needs less.
    let scale = if cut { 0.74 } else { 1.0 };
    let px = |f: f32| (size * f * scale).round().max(1.0) as usize;
    let (depth, soft, drop) = (px(0.036), px(0.03), px(0.055));
    // Leave out faint traces of the background.
    let glyph: Vec<f32> = shape.iter().map(|&v| if cut { ((v - 0.35) / 0.4).clamp(0.0, 1.0) } else { v }).collect();
    let shadow = blur(&blur(&glyph, w, h, soft), w, h, soft);
    let deep = [back[0] * 0.2, back[1] * 0.2, back[2] * 0.2];
    // The side takes the glyph's colour nearby, but not from its soft outline, which has some of
    // the background in it.
    let inner = spread_min_max(&glyph, w, h, 2, false);
    let near = blur(&inner, w, h, depth);
    let tint: [Vec<f32>; 3] = std::array::from_fn(|k| blur(&col.iter().zip(&inner).map(|(c, i)| c[k] * i).collect::<Vec<_>>(), w, h, depth));
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let v = ((y as f32 - ends.0) / (ends.1 - ends.0).max(1.0)).clamp(0.0, 1.0);
        for x in 0..w {
            let i = y * w + x;
            let g = glyph[i];
            // The side: the glyph's lowest solid spot within reach above this one.
            let (mut side, mut from) = (0.0f32, i);
            for k in 1..=depth.min(y) {
                let j = i - k * w;
                if glyph[j] > side + 0.01 { (side, from) = (glyph[j], j); }
            }
            let s = if y >= drop { shadow[i - drop * w] * 0.5 } else { 0.0 };
            // Glyph over side over shadow.
            let (a2, a3) = (side * (1.0 - g), s * (1.0 - g) * (1.0 - side));
            let a = g + a2 + a3;
            if a <= 0.0 { continue; }
            let top = lit_tone(col[i], 0.05 - 0.10 * v);
            let side_colour = if near[from] > 0.02 { std::array::from_fn(|k| (tint[k][from] / near[from]).min(1.0)) } else { col[from] };
            let low = side_tone(side_colour, 0.55);
            for k in 0..3 {
                out[i * 4 + 2 - k] = ((top[k] * g + low[k] * a2 + deep[k] * a3).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            out[i * 4 + 3] = (a.min(1.0) * 255.0).round() as u8;
        }
    }
    out
}

/// The least (or with `most`, the greatest) value within `r` pixels of each, across and down:
/// shrinking or growing shapes.
fn spread_min_max(src: &[f32], w: usize, h: usize, r: usize, most: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| if most { a.max(b) } else { a.min(b) };
    let start = if most { f32::MIN } else { f32::MAX };
    let mut tmp = vec![0.0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            tmp[y * w + x] = (x.saturating_sub(r)..(x + r + 1).min(w)).fold(start, |v, xx| pick(v, src[y * w + xx]));
        }
    }
    let mut out = vec![0.0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (y.saturating_sub(r)..(y + r + 1).min(h)).fold(start, |v, yy| pick(v, tmp[yy * w + x]));
        }
    }
    out
}

/// A box blur of radius `r` (rows, then columns).
fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; src.len()];
    let mut out = vec![0.0f32; src.len()];
    let k = (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..y * w + w];
        let mut sum: f32 = (0..=r).map(|x| row[x.min(w - 1)]).sum::<f32>() + row[0] * r as f32;
        for x in 0..w {
            tmp[y * w + x] = sum / k;
            let add = row[(x + r + 1).min(w - 1)];
            let sub = row[x.saturating_sub(r)];
            sum += add - sub;
        }
    }
    for x in 0..w {
        let at = |y: usize| tmp[y.min(h - 1) * w + x];
        let mut sum: f32 = (0..=r).map(at).sum::<f32>() + at(0) * r as f32;
        for y in 0..h {
            out[y * w + x] = sum / k;
            sum += at(y + r + 1) - at(y.saturating_sub(r));
        }
    }
    out
}

#[cfg(test)]
mod tests_support {
    /// A 64×64 transparent icon with a plus sign in `c` (premultiplied BGRA).
    pub fn plus(c: [u8; 3]) -> Vec<u8> {
        let mut px = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let on = ((26..38).contains(&x) && (12..52).contains(&y)) || ((12..52).contains(&x) && (26..38).contains(&y));
                if on {
                    let i = (y * 64 + x) * 4;
                    px[i..i + 4].copy_from_slice(&[c[2], c[1], c[0], 255]);
                }
            }
        }
        px
    }

    /// Unpremultiplied (rgb, alpha) at (x, y) of a 64-wide picture.
    pub fn at(px: &[u8], x: usize, y: usize) -> ([f32; 3], f32) {
        let p = &px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        let a = p[3] as f32 / 255.0;
        if a <= 0.0 {
            return ([0.0; 3], 0.0);
        }
        ([p[2] as f32 / 255.0 / a, p[1] as f32 / 255.0 / a, p[0] as f32 / 255.0 / a], a)
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::*;
    use super::*;

    #[test]
    fn preview_contrast_follows_panel_and_close_highlight() {
        assert_eq!(preview_ink(false, false), 0.0);
        assert_eq!(preview_ink(true, false), 1.0);
        assert_eq!(preview_ink(false, true), 1.0);
    }

    #[test]
    fn flat_icon_contrast_preserves_monochrome_marks() {
        for dark in [false, true] {
            assert!(flat_tile_dark([1.0; 3], dark));
            assert!(!flat_tile_dark([0.0; 3], dark));
            assert_eq!(flat_tile_dark([0.2, 0.5, 0.9], dark), dark);
        }
    }

    #[test]
    fn from_setting_glass() {
        assert_eq!(IconStyle::from_setting("glass"), IconStyle::Glass);
        assert_eq!(IconStyle::from_setting("glass-color"), IconStyle::GlassColor);
        assert_eq!(IconStyle::from_setting("Glass Colour"), IconStyle::GlassColor);
        assert!(IconStyle::ALL.contains(&(IconStyle::Glass, "glass", "Clear")));
        assert!(IconStyle::ALL.contains(&(IconStyle::GlassColor, "glass-color", "Glass")));
    }

    #[test]
    fn stylized_monochrome_marks_contrast_with_their_tiles() {
        for (dark, value) in [(false, 255), (true, 0)] {
            let px = plus([value; 3]);
            let info = analyze(&px, 64, 64).unwrap();
            for style in [IconStyle::GlassColor, IconStyle::Soft, IconStyle::Clay, IconStyle::Raised] {
                let surface = if dark { [0.1; 3] } else { [0.95; 3] };
                let out = restyle_pixels(&px, 64, 64, &info, style, surface, dark);
                let (c, a) = at(&out, 32, 32);
                assert!(a > 0.5 && (luminance(c) - luminance(surface)).abs() > 0.4, "{style:?} {dark} {c:?}");
            }
        }
    }

    #[test]
    fn clear_glass_logo_reads_white() {
        let px = plus([0, 0, 0]);
        let info = analyze(&px, 64, 64).unwrap();
        assert!(!info.full_bleed && !info.badge);
        for dark in [true, false] {
            let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Glass, [1.0; 3], dark);
            let (c, a) = at(&out, 32, 32);
            assert!(luminance(c) > 0.8, "centre luminance {} (dark {dark})", luminance(c));
            assert!(a > 0.5, "centre alpha {a}");
        }
    }

    #[test]
    fn clear_glass_has_no_colour_and_a_see_through_tile() {
        for c in [[255, 0, 0], [30, 60, 220], [0, 0, 0]] {
            let px = plus(c);
            let info = analyze(&px, 64, 64).unwrap();
            let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Glass, [0.3; 3], true);
            assert!(out.chunks_exact(4).all(|p| p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1), "{c:?}");
            assert!(at(&out, 32, 32).1 > 0.85, "{c:?}");
        }
        assert!(CLEAR_DARK[3] < 0.4 && CLEAR_LIGHT[3] < 0.4);
    }

    #[test]
    fn clear_glass_casts_shadow() {
        let px = plus([0, 0, 0]);
        let info = analyze(&px, 64, 64).unwrap();
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Glass, [1.0; 3], true);
        // Just under the plus's right arm, outside the logo.
        let (c, a) = at(&out, 46, 39);
        assert!(a > 0.0, "no shadow under the logo");
        assert!(luminance(c) < 0.3, "shadow luminance {}", luminance(c));
        // And none above it.
        assert!(at(&out, 46, 22).1 < a);
    }

    #[test]
    fn colour_glass_keeps_colour() {
        let px = plus([255, 0, 0]);
        let info = analyze(&px, 64, 64).unwrap();
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::GlassColor, [1.0; 3], true);
        let (c, a) = at(&out, 32, 32);
        assert!(c[0] > 2.0 * c[1] && a > 0.9, "centre {c:?} {a}");
        // The top-left edge catches the light.
        let (e, _) = at(&out, 13, 27);
        assert!(e[1] > c[1] + 0.15, "edge not lit: {e:?}");
        // So does the far (bottom right) edge, more faintly.
        let (f, _) = at(&out, 50, 36);
        assert!(f[1] > c[1] + 0.1, "far edge not lit: {f:?}");
        // Lighter at the top of the logo than at its bottom.
        assert!(at(&out, 32, 14).0[1] > at(&out, 32, 49).0[1]);
        // Its shadow, under the right arm, is a deep red, not black.
        let (s, sa) = at(&out, 46, 39);
        assert!(sa > 0.0 && s[0] > 0.05 && s[0] < 0.3 && s[0] > 3.0 * s[1] + 0.03, "shadow {s:?} {sa}");
    }
}

/// The styles have to suit any app's icon, however it was drawn.
#[cfg(test)]
mod any_icon_tests {
    use super::tests_support::*;
    use super::*;

    /// A 64×64 icon: the colour (red, green, blue, alpha) at each (x, y).
    fn icon(at: impl Fn(i32, i32) -> [u8; 4]) -> Vec<u8> {
        let mut px = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let [r, g, b, a] = at(x, y);
                let m = |c: u8| (c as u32 * a as u32 / 255) as u8;
                px.extend_from_slice(&[m(b), m(g), m(r), a]);
            }
        }
        px
    }

    fn rounded(x: i32, y: i32, r: i32) -> bool {
        let d = |v: i32| (r - v).max(v - (63 - r)).max(0);
        d(x) * d(x) + d(y) * d(y) <= r * r
    }

    /// A busy picture: no plain colour round its edge.
    fn scene(x: i32, y: i32) -> [u8; 4] {
        [if (x / 9) % 2 == 0 { 230 } else { 20 }, if (y / 7) % 2 == 0 { 200 } else { 40 }, (x * 4) as u8, 255]
    }

    #[test]
    fn specks_and_painted_shadows_do_not_move_the_icon() {
        let plain = |x: i32, y: i32| if (16..40).contains(&x) && (12..36).contains(&y) { [220, 60, 40, 255] } else { [0; 4] };
        let bbox = analyze(&icon(plain), 64, 64).unwrap().bbox;
        assert_eq!(bbox, [16.0, 12.0, 40.0, 36.0]);
        let speck = icon(|x, y| if (x, y) == (62, 1) { [0, 0, 0, 255] } else { plain(x, y) });
        assert_eq!(analyze(&speck, 64, 64).unwrap().bbox, bbox);
        let shadow = icon(|x, y| if plain(x, y)[3] == 0 && (14..46).contains(&x) && (16..48).contains(&y) { [0, 0, 0, (150 - (x + y - 30) * 2).max(0) as u8] } else { plain(x, y) });
        assert_eq!(analyze(&shadow, 64, 64).unwrap().bbox, bbox);
        // Parts drawn in a fainter black are the icon, not its shadow.
        let faint = icon(|x, y| if (44..52).contains(&x) && (12..36).contains(&y) { [0, 0, 0, 80] } else { plain(x, y) });
        assert_eq!(analyze(&faint, 64, 64).unwrap().bbox, [16.0, 12.0, 52.0, 36.0]);
        // Two separate parts are both the icon.
        let parts = icon(|x, y| if y == 60 && (10..50).contains(&x) { [220, 60, 40, 255] } else { plain(x, y) });
        assert_eq!(analyze(&parts, 64, 64).unwrap().bbox, [10.0, 12.0, 50.0, 61.0]);
    }

    #[test]
    fn icons_of_a_few_pixels_are_handled() {
        use IconStyle::*;
        for (w, h) in (1..=10u32).flat_map(|w| (1..=10u32).map(move |h| (w, h))) {
            for busy in [false, true] {
                let px: Vec<u8> = (0..w * h).flat_map(|i| if busy && i % 3 == 0 { [20, 200, 90, 255] } else { [200, 60, 40, 255] }).collect();
                let Some(art) = IconArt::new(&px, w, h) else { continue };
                assert!(valid_bgra(&art.px, art.w, art.h));
                assert_eq!(art.px.len(), (art.w * art.h * 4) as usize);
                glyph_pixels(&art.px, art.w, art.h, &art.info, [[0.2; 3], [0.9; 3]], true, true, art.full.as_deref());
                for style in [Glass, GlassColor, Clay, Soft, Raised] {
                    restyle_pixels(&art.px, art.w, art.h, &art.info, style, [0.1; 3], true);
                }
            }
        }
    }

    #[test]
    fn a_picture_fills_the_tile_but_a_folder_does_not() {
        for r in [0, 12] {
            let px = icon(|x, y| if rounded(x, y, r) { scene(x, y) } else { [0; 4] });
            let art = IconArt::new(&px, 64, 64).unwrap();
            assert!(art.info.picture, "corner radius {r}");
            assert!(art.full.unwrap().chunks_exact(4).all(|p| p[3] == 255), "corner radius {r}");
        }
        // A tab along half of the top, like a folder's.
        let folder = icon(|x, y| if y >= 8 || x < 28 { scene(x, y) } else { [0; 4] });
        assert!(!analyze(&folder, 64, 64).unwrap().picture);
        let disc = icon(|x, y| if (x - 32).pow(2) + (y - 32).pow(2) < 900 { scene(x, y) } else { [0; 4] });
        assert!(!analyze(&disc, 64, 64).unwrap().picture);
    }

    #[test]
    fn a_slanted_gradient_is_a_plain_background() {
        let px = icon(|x, y| {
            if !rounded(x, y, 12) { return [0; 4]; }
            if (24..40).contains(&x) && (20..44).contains(&y) { return [255; 4]; }
            let t = (x + y) as f32 / 126.0;
            [(250.0 - 100.0 * t) as u8, (120.0 - 90.0 * t) as u8, (40.0 + 180.0 * t) as u8, 255]
        });
        let info = analyze(&px, 64, 64).unwrap();
        assert!(info.plain_back());
        assert_eq!(info.mark, Some([24.0, 20.0, 40.0, 44.0]));
        let (_, [from, to]) = info.back_gradient();
        assert!(from.0 < 0.2 && from.1 < 0.2 && to.0 > 0.8 && to.1 > 0.8, "{from:?} {to:?}");
        // Four flat shades of one colour, as some logos have, are not a background.
        let shades = icon(|x, y| if rounded(x, y, 4) { [20, if x < 32 { 100 } else { 160 }, if y < 32 { 60 } else { 110 }, 255] } else { [0; 4] });
        assert!(!analyze(&shades, 64, 64).unwrap().plain_back());
    }

    #[test]
    fn a_black_mark_on_a_near_black_tile_still_reads() {
        let px = icon(|x, y| if (20..44).contains(&x) && (20..44).contains(&y) { [0, 0, 0, 255] } else { [22, 22, 24, 255] });
        let info = analyze(&px, 64, 64).unwrap();
        let g = glyph_pixels(&px, 64, 64, &info, [[1.0; 3]; 2], false, true, None);
        assert!(at(&g.px, 32, 32).1 > 0.6 && at(&g.px, 6, 6).1 < 0.1);
        assert_eq!(g.bbox, [20.0, 20.0, 44.0, 44.0]);
    }

    #[test]
    fn style_previews_prefer_a_loose_colourful_logo() {
        let disc = |c: fn(i32) -> [u8; 4]| (icon(move |x, y| if (x - 32).pow(2) + (y - 32).pow(2) < 24 * 24 && (x - y).abs() > 3 { c(x) } else { [0; 4] }), 64, 64);
        let colours = disc(|x| if x < 25 { [40, 60, 230, 255] } else if x < 38 { [60, 200, 60, 255] } else { [230, 120, 40, 255] });
        let one = disc(|_| [230, 120, 40, 255]);
        let grey = disc(|_| [120, 120, 120, 255]);
        let tile = (icon(|x, y| if (x - 32).pow(2) + (y - 32).pow(2) < 15 * 15 { [255; 4] } else { [230, 120, 40, 255] }), 64, 64);
        let score = |i| example_score(i).unwrap();
        assert!(score(&colours) > score(&one));
        assert!(score(&one) > score(&grey));
        assert!(score(&one) > score(&tile), "{} {}", score(&one), score(&tile));
        assert!(example_score(&(vec![0; 64 * 64 * 4], 64, 64)).is_none());
        // Half the size keeps the look, and small or odd-sized icons are left as they are.
        let (px, w, h) = shrink_to(&one, 32);
        assert_eq!((px.len(), w, h), (32 * 32 * 4, 32, 32));
        assert_eq!(px[(16 * 32 + 10) * 4..][..4], [40, 120, 230, 255]);
        assert_eq!(shrink_to(&one, 64), one);
        assert_eq!(shrink_to(&(vec![9; 65 * 65 * 4], 65, 65), 64).1, 65);
    }

    #[test]
    fn small_and_faint_icons_are_made_up_for() {
        let px: Vec<u8> = (0..16 * 16).flat_map(|i| if (3..13).contains(&(i % 16)) && (3..13).contains(&(i / 16)) { [30, 90, 220, 255] } else { [0; 4] }).collect();
        let art = IconArt::new(&px, 16, 16).unwrap();
        let size = art.info.bbox[2] - art.info.bbox[0];
        assert!(size >= 78.0 && (art.info.bbox[0] + size / 2.0 - art.w as f32 / 2.0).abs() < 2.0, "{:?} in {}", art.info.bbox, art.w);
        let faint = icon(|x, _| if (10..50).contains(&x) { [80, 90, 240, 80] } else { [0; 4] });
        let art = IconArt::new(&faint, 64, 64).unwrap();
        assert!(art.px.chunks_exact(4).any(|p| p[3] > 200));
    }

    #[test]
    fn a_loose_icon_has_room_for_its_shadow() {
        let art = IconArt::new(&vec![0u8; 0], 0, 0);
        assert!(art.is_none());
        let px = icon(|x, y| if x >= y { [200, 40, 40, 255] } else { [0; 4] });
        let IconArt { w, h, info, .. } = IconArt::new(&px, 64, 64).unwrap();
        let [l, t, r, b] = info.bbox;
        let room = (r - l) * 0.17;
        assert!(l >= room && t >= room && w as f32 - r >= room && h as f32 - b >= room);
    }

    #[test]
    fn tile_tone_only_moves_for_icons_that_would_be_lost() {
        let of = |c: [u8; 3], dark| readable_tone(&plus(c), c.map(|v| v as f32 / 255.0), dark, 0.78);
        assert!(luminance(of([0, 0, 170], true)) > 0.15);
        assert_eq!(of([40, 150, 240], true), [0.065, 0.075, 0.095]);
        assert_eq!(of([40, 150, 240], false), [0.98, 0.98, 0.99]);
        assert_eq!(of([240, 225, 140], false), [0.98, 0.98, 0.99]);
    }

    #[test]
    fn coloured_glass_keeps_a_thin_dark_mark_dark() {
        let px = icon(|x, y| if y % 12 < 4 && (12..52).contains(&x) && (12..52).contains(&y) { [10, 10, 10, 255] } else { [30, 215, 96, 255] });
        let info = analyze(&px, 64, 64).unwrap();
        let green = [0.12, 0.84, 0.38];
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::GlassColor, green, true);
        let (c, a) = at(&out, 32, 25);
        assert!(a > 0.6 && luminance(green) - luminance(c) > 0.25, "{c:?} {a}");
    }
}

#[cfg(test)]
mod soft_tests {
    use super::tests_support::*;
    use super::*;

    #[test]
    fn soft_glyph_reads_and_casts_both_shadows() {
        let px = plus([0, 0, 0]);
        let info = analyze(&px, 64, 64).unwrap();
        let d = restyle_pixels(&px, 64, 64, &info, IconStyle::Soft, [0.2; 3], true);
        // A light glyph in dark mode, a dark one in light mode.
        assert!(luminance(at(&d, 32, 32).0) > 0.6);
        let l = restyle_pixels(&px, 64, 64, &info, IconStyle::Soft, [0.9; 3], false);
        assert!(luminance(at(&l, 32, 32).0) < 0.45);
        // Dark shadow just below-right of the right arm; light just above-left of the left arm.
        let (s, sa) = at(&d, 53, 39);
        assert!(sa > 0.05 && luminance(s) < 0.2, "shadow {s:?} {sa}");
        let (g, ga) = at(&l, 11, 25);
        assert!(ga > 0.05 && luminance(g) > 0.8, "light {g:?} {ga}");
    }
}

#[cfg(test)]
mod clay_tests {
    use super::tests_support::*;
    use super::*;

    #[test]
    fn raised_glyph_shows_its_side_and_keeps_colour() {
        assert_eq!(IconStyle::from_setting("raised"), IconStyle::Raised);
        let px = plus([230, 40, 30]);
        let info = analyze(&px, 64, 64).unwrap();
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Raised, [0.95; 3], false);
        let (c, a) = at(&out, 32, 32);
        assert!(a > 0.95 && c[0] > 2.5 * c[1], "{c:?} {a}");
        // Right below its arm: the side, in a deeper red. Further down: its shadow.
        let (side, a) = at(&out, 46, 38);
        assert!(a > 0.95 && side[0] < c[0] * 0.75 && side[0] > 2.5 * side[1], "{side:?} {a}");
        let (dark, a) = at(&out, 46, 41);
        assert!((0.05..0.6).contains(&a) && luminance(dark) < 0.3, "{dark:?} {a}");
        // Nothing above it.
        assert!(at(&out, 46, 22).1 < 0.05);
    }

    #[test]
    fn clay_is_matte_with_round_corners() {
        // Black clay stays black, matte: no shine.
        let px = plus([0, 0, 0]);
        let info = analyze(&px, 64, 64).unwrap();
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Clay, [0.9; 3], false);
        for (x, y) in [(32, 32), (32, 14), (14, 32), (50, 32), (32, 50)] {
            let (c, a) = at(&out, x, y);
            assert!(a > 0.9 && luminance(c) < 0.25, "{x} {y} {c:?}");
        }
        // A square loses its corners but not its sides, and a thin line stays whole.
        let on = |x: usize, y: usize| (30..90).contains(&x) && (30..90).contains(&y) || (30..90).contains(&x) && (96..98).contains(&y);
        let mask: Vec<f32> = (0..120 * 120).map(|i| if on(i % 120, i / 120) { 1.0 } else { 0.0 }).collect();
        let out = soften(&mask, 120, 120, 120.0);
        assert!(out[30 * 120 + 30] < 0.1 && out[89 * 120 + 89] < 0.1);
        assert!(out[60 * 120 + 30] > 0.9 && out[96 * 120 + 60] > 0.9 && out[96 * 120 + 31] > 0.9);
    }

    #[test]
    fn clay_and_raised_keep_black_white_and_colours() {
        // Lit or shaded, black stays nearly black, white white, and a colour as strong.
        for d in [0.07, -0.06] {
            assert!(luminance(lit_tone([0.0; 3], d)) < 0.03);
            assert!(lit_tone([1.0; 3], d).iter().all(|&v| v > 0.93));
            let c = lit_tone([0.35, 0.40, 0.95], d);
            assert!(c[2] > 2.2 * c[0], "{c:?}");
        }
        // A black side still shows next to its black face.
        assert!(luminance(side_tone([0.0; 3], 0.6)) > 0.1 && side_tone([1.0; 3], 0.6)[0] < 0.65);
        for (rgb, dark) in [([255, 255, 255], true), ([0, 0, 0], false), ([88, 101, 242], true)] {
            let px = plus(rgb);
            let info = analyze(&px, 64, 64).unwrap();
            for style in [IconStyle::Clay, IconStyle::Raised] {
                let surface = if dark { [0.02; 3] } else { [0.95; 3] };
                let (c, _) = at(&restyle_pixels(&px, 64, 64, &info, style, surface, dark), 32, 32);
                for k in 0..3 {
                    assert!((c[k] - rgb[k] as f32 / 255.0).abs() < 0.12, "{style:?} {rgb:?} {c:?}");
                }
            }
        }
    }

    #[test]
    fn clay_glyph_is_puffy_and_keeps_colour() {
        assert_eq!(IconStyle::from_setting("clay"), IconStyle::Clay);
        assert_eq!(IconStyle::from_setting("soft"), IconStyle::GlassColor);
        let px = plus([200, 60, 60]);
        let info = analyze(&px, 64, 64).unwrap();
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Clay, [0.0; 3], true);
        // Keeps its colour in the middle of a stroke.
        let (c, a) = at(&out, 32, 20);
        assert!(c[0] > 1.8 * c[1] && a > 0.9, "middle {c:?}");
        // Lit near its top edge, shaded near its bottom edge.
        assert!(luminance(at(&out, 32, 13).0) > luminance(at(&out, 32, 50).0) + 0.1);
        // A soft shadow under it.
        let (s, sa) = at(&out, 46, 39);
        assert!(sa > 0.05 && luminance(s) < 0.1, "shadow {s:?} {sa}");
        // On a blue tile its shadow is a deep blue, not grey.
        let out = restyle_pixels(&px, 64, 64, &info, IconStyle::Clay, [0.2, 0.3, 0.9], true);
        let (s, sa) = at(&out, 46, 39);
        assert!(sa > 0.05 && s[2] > 2.0 * s[0] + 0.03, "blue shadow {s:?} {sa}");
    }
}

#[cfg(test)]
mod mono_tests {
    use super::tests_support::*;
    use super::*;

    /// A plus whose upper arm is dark blue and the rest light yellow, like a folder's tab.
    fn two_part_plus() -> Vec<u8> {
        let mut px = plus([240, 200, 60]);
        for y in 12..26 {
            for x in 26..38 {
                let i = (y * 64 + x) * 4;
                px[i..i + 4].copy_from_slice(&[150, 60, 30, 255]);
            }
        }
        px
    }

    #[test]
    fn mono_keeps_inner_detail_as_tones() {
        assert_eq!(IconStyle::from_setting("mono"), IconStyle::Mono);
        let px = two_part_plus();
        let info = analyze(&px, 64, 64).unwrap();
        let ink = [[0.98; 3], [0.82; 3]];
        // On a dark tile the light part gets the strongest ink, the dark part faint.
        let g = glyph_pixels(&px, 64, 64, &info, ink, false, true, None);
        let (light, la) = at(&g.px, 32, 32);
        let (_, da) = at(&g.px, 32, 18);
        assert!(la > 0.9 && da < 0.45 && da > 0.2, "tones {la} {da}");
        assert!(luminance(light) > 0.7, "ink {light:?}");
        // On a light tile the other way round.
        let g = glyph_pixels(&px, 64, 64, &info, ink, false, false, None);
        assert!(at(&g.px, 32, 18).1 > 0.9 && at(&g.px, 32, 32).1 < 0.45);
        // Fading a little toward the bottom.
        let g = glyph_pixels(&px, 64, 64, &info, ink, false, true, None);
        assert!(luminance(at(&g.px, 32, 50).0) < luminance(at(&g.px, 32, 30).0));
        // Its box is the plus's.
        assert_eq!(g.bbox, [12.0, 12.0, 52.0, 52.0]);
    }

    #[test]
    fn material_is_two_tone_with_a_gap_between_parts() {
        let px = two_part_plus();
        let info = analyze(&px, 64, 64).unwrap();
        let g = glyph_pixels(&px, 64, 64, &info, [[0.9; 3]; 2], true, true, None);
        let (_, la) = at(&g.px, 32, 34);
        let (_, da) = at(&g.px, 32, 16);
        assert!(la > 0.95 && (0.4..0.55).contains(&da), "tones {la} {da}");
        // A thin gap where the two parts meet.
        let seam = (24..28).map(|y| at(&g.px, 32, y).1).fold(1.0f32, f32::min);
        assert!(seam < 0.25, "seam {seam}");
        // Flat: no fade toward the bottom.
        assert!((at(&g.px, 32, 50).0[0] - at(&g.px, 32, 34).0[0]).abs() < 0.01);
    }

    #[test]
    fn palettes_follow_mode_and_colour() {
        assert_eq!(IconTint::from_setting("accent"), IconTint::Accent);
        assert_eq!(IconTint::from_setting("app"), IconTint::App);
        assert_eq!(IconTint::from_setting(""), IconTint::Auto);
        assert_eq!(IconTint::App.setting(), "app");
        let blue = oklch([0.1, 0.4, 0.9]);
        let hue = Some((blue[1], blue[2]));
        for style in [IconStyle::Mono, IconStyle::Material] {
            // Dark mode: a deep tile and light ink; light mode the other way round.
            let d = glyph_palette(style, hue, true);
            assert!(luminance(d.tile[0]) < 0.3 && luminance(d.ink[0]) > 0.75, "{style:?} dark");
            let l = glyph_palette(style, hue, false);
            assert!(luminance(l.tile[1]) > 0.85 && luminance(l.ink[0]) < 0.4, "{style:?} light");
            // Tinted: blue, not grey.
            assert!(d.ink[0][2] > d.ink[0][0] + 0.03 && l.tile[1][2] > l.tile[1][0] + 0.02, "{style:?} tint");
            // Plain: grey.
            let p = glyph_palette(style, None, true);
            assert!((p.ink[0][0] - p.ink[0][2]).abs() < 0.01);
        }
        // The icon's own colour is found, and a grey icon has none.
        let h = icon_hue(&plus([200, 30, 30])).unwrap();
        assert!(h.1.abs() < 0.8, "red hue {}", h.1);
        assert!(icon_hue(&plus([120, 120, 120])).is_none());
        // OKLCh round trip.
        let back = tone(blue[0], blue[1], blue[2]);
        assert!((back[0] - 0.1).abs() < 0.01 && (back[2] - 0.9).abs() < 0.01, "{back:?}");
    }

    #[test]
    fn old_3d_setting_falls_back_to_flat() {
        assert_eq!(IconStyle::from_setting("3d"), IconStyle::Flat);
        assert!(IconStyle::ALL.iter().all(|(_, key, _)| *key != "3d"));
    }
}

/// A picture of the tile styles for real icons, to look them over side by side (not a check:
/// run it by hand with `cargo test --release style_sheet -- --ignored`). It draws each icon in
/// HARBOR_SHEET_ICONS (paths split by `|`) in each style of HARBOR_SHEET_STYLES (settings split
/// by `,`), a row per style in dark mode and then in light mode, at HARBOR_SHEET_PX pixels, and
/// saves it as a bitmap to HARBOR_SHEET_OUT.
#[cfg(test)]
mod sheet {
    use super::*;
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    #[ignore]
    fn style_sheet() {
        let Ok(out) = std::env::var("HARBOR_SHEET_OUT") else { return };
        let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
        let paths: Vec<String> = var("HARBOR_SHEET_ICONS", "").split('|').filter(|s| !s.trim().is_empty()).map(String::from).collect();
        // Each "style" or "style:tint".
        let styles: Vec<(IconStyle, IconTint)> = var("HARBOR_SHEET_STYLES", "flat,mono,3d,material")
            .split(',')
            .map(|s| {
                let (style, tint) = s.split_once(':').unwrap_or((s, "auto"));
                (IconStyle::from_setting(style), IconTint::from_setting(tint))
            })
            .collect();
        let shape = IconShape::from_setting(&var("HARBOR_SHEET_SHAPE", "squircle"));
        let px: f32 = var("HARBOR_SHEET_PX", "96").parse().unwrap_or(96.0);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let ui = UISettings::new().unwrap();
            let accent = |k: UIColorType| ui.GetColorValue(k).map(|c| [c.R as f32 / 255.0, c.G as f32 / 255.0, c.B as f32 / 255.0]).unwrap();
            let icons: Vec<(Vec<u8>, u32, u32)> = paths.iter().filter_map(|p| crate::apps::load_icon(p, 256)).collect();
            assert!(!icons.is_empty(), "no icons loaded");
            // HARBOR_SHEET_DUMP: a folder to save each icon as it was loaded, to look at.
            if let Ok(dir) = std::env::var("HARBOR_SHEET_DUMP") {
                for (k, (p, w, h)) in icons.iter().enumerate() {
                    std::fs::write(format!("{dir}/icon{k}.bmp"), bmp(*w, *h, p)).unwrap();
                }
            }
            let d3d = create_d3d_device().unwrap();
            let dxgi: IDXGIDevice = d3d.cast().unwrap();
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            let device = factory.CreateDevice(&dxgi).unwrap();
            let ctx = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap();
            let cell = (px * 1.3).round();
            let (cols, rows) = (icons.len() as u32, styles.len() as u32 * 2);
            let (bw, bh) = ((cell as u32) * cols, (cell as u32) * rows);
            let props = |options| D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: options,
                colorContext: ManuallyDrop::new(None),
            };
            let target = ctx.CreateBitmap(D2D_SIZE_U { width: bw, height: bh }, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET)).unwrap();
            ctx.SetTarget(&target);
            ctx.SetDpi(96.0, 96.0);
            ctx.BeginDraw();
            for (row, (dark, (style, tint))) in [true, false].iter().flat_map(|d| styles.iter().map(move |s| (*d, *s))).enumerate() {
                let y = row as f32 * cell;
                // The dock's glass, roughly: dark grey in dark mode, pale in light mode.
                let back = if dark { D2D1_COLOR_F { r: 0.12, g: 0.12, b: 0.13, a: 1.0 } } else { D2D1_COLOR_F { r: 0.90, g: 0.90, b: 0.92, a: 1.0 } };
                let brush = ctx.CreateSolidColorBrush(&back, None).unwrap();
                ctx.FillRectangle(&D2D_RECT_F { left: 0.0, top: y, right: bw as f32, bottom: y + cell }, &brush);
                let accent = accent(if dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 });
                for (col, (pixels, w, h)) in icons.iter().enumerate() {
                    let spill = tile_spill(px, style);
                    let x = col as f32 * cell + (cell - px) / 2.0 - spill;
                    let top = y + (cell - px) / 2.0 - spill;
                    if style == IconStyle::Freeform {
                        continue;
                    }
                    let art = IconArt::new(pixels, *w, *h).unwrap();
                    draw_tile(&ctx, (x, top), &art, px, shape, None, style, tint, dark, accent).unwrap();
                }
            }
            ctx.EndDraw(None, None).unwrap();
            let cpu = ctx.CreateBitmap(D2D_SIZE_U { width: bw, height: bh }, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)).unwrap();
            cpu.CopyFromBitmap(None, &target, None).unwrap();
            let map = cpu.Map(D2D1_MAP_OPTIONS_READ).unwrap();
            let mut pixels = Vec::with_capacity((bw * bh * 4) as usize);
            for y in 0..bh {
                pixels.extend_from_slice(std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), (bw * 4) as usize));
            }
            cpu.Unmap().unwrap();
            std::fs::write(&out, bmp(bw, bh, &pixels)).unwrap();
        }
    }

    /// A 32-bit, top-down .bmp file of `w` by `h` BGRA pixels.
    fn bmp(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        file.extend_from_slice(b"BM");
        for v in [54 + w * h * 4, 0, 54, 40] {
            file.extend_from_slice(&v.to_le_bytes());
        }
        file.extend_from_slice(&(w as i32).to_le_bytes());
        file.extend_from_slice(&(-(h as i32)).to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&32u16.to_le_bytes());
        for v in [0u32, w * h * 4, 2835, 2835, 0, 0] {
            file.extend_from_slice(&v.to_le_bytes());
        }
        file.extend_from_slice(&px[..(w * h * 4) as usize]);
        file
    }
}

#[cfg(test)]
mod status_highlight_tests {
    use super::*;

    #[test]
    fn whole_pixels_at_any_scale() {
        for density in [1., 0.97, 0.8333, 0.61] {
            for v in [0., 7., 412.5, 903.25] {
                let p = whole_pixel(v, density) * density;
                assert!((p - p.round()).abs() < 0.001 && (p - v * density).abs() < 0.501);
            }
        }
    }

    #[test]
    fn side_end_highlights_are_whole_and_centred() {
        for (end_r, s) in [(16., 1.), (28., 1.), (0., 1.), (20., 1.25)] {
            let arrow = side_arrow_zone(end_r, s);
            let start = arrow[1];
            let zones = [arrow, [start, start + 36. * s], [start + 36. * s, start + 98. * s]];
            let w = start + 104. * s;
            for i in [0, 2] {
                let [l, r, radius] = status_highlight(true, &zones, i, w, end_r, s);
                assert!((l + r - zones[i][0] - zones[i][1]).abs() < 0.01);
                assert!(radius == end_r && r - l >= 2. * end_r);
            }
            assert!((status_highlight(true, &zones, 0, w, end_r, s)[0] - 4. * s).abs() < 0.01);
            assert!((status_highlight(true, &zones, 2, w, end_r, s)[1] - (w - 4. * s)).abs() < 0.01);
            assert_eq!(status_highlight(true, &zones, 1, w, end_r, s)[2], 6. * s);
        }
    }
}

#[test]
fn a_stronger_bend_goes_deeper_but_never_leaves_the_glass() {
    let band = 16.0;
    let depth = [0.0, 6.0, 12.0, 28.0, 40.0].map(|b| bend_depth(band, b));
    assert_eq!(depth[0], 0.0);
    assert!(depth.windows(2).all(|r| r[0] < r[1]) && depth[4] <= band * 0.5, "{depth:?}");
    // Even the narrowest colour stretches a strip that's really there.
    assert!(band * (1.0 - FRINGE) - depth[4] > 1.0);
}

#[test]
#[ignore = "Needs interactive Windows composition"]
fn windows_takes_the_bent_glass() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine = Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let c = &gfx.compositor;
        let piece = c.CreateContainerVisual().unwrap();
        piece.SetSize(Vector2 { X: 200.0, Y: 60.0 }).unwrap();
        let patch = c.CreateVisualSurface().unwrap();
        patch.SetSourceVisual(&piece).unwrap();
        let mask: CompositionBrush = gfx.rounded_brush(20.0, None).unwrap().cast().unwrap();
        bent(c, &piece, &patch, 20.0, 16.0, &mask).unwrap();
    }
}

#[test]
fn light_liquid_panels_are_as_clear_as_dark_ones() {
    let mut cfg = crate::config::Config::default();
    cfg.appearance.background_color = "liquid".into();
    for strength in [0.0, 12.0, 60.0] {
        cfg.appearance.liquid_dark = strength;
        cfg.appearance.glass_theme = "light".into();
        let light = panel_tint_for(&cfg, false).A;
        cfg.appearance.glass_theme = "dark".into();
        assert_eq!(light, panel_tint_for(&cfg, true).A, "{strength}");
    }
    cfg.appearance.background_color = "acrylic".into();
    assert_eq!(panel_tint_for(&cfg, false).A, 170);
}
