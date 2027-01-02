//! Widgets on the desktop: each card in a small window of its own that keeps under every app's
//! window. It's only drawn again when what's on it changes, and not at all while it's covered.
//! Cards are carried there (and back to the dock, the top bar and the notification center) by
//! dragging them.

use super::shelf::{Readers, no_facts, read_facts};
use crate::cards::Pen;
use crate::cards::tile::{self, Facts, GAP, Kind, ROUND, SHADOW, Size};
use crate::config::{Config, WidgetStyle};
use crate::gfx::Engine;
use crate::widgets::{Place, WidgetId};
mod a11y;
pub(crate) use a11y::keyboard_places;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const CLASS: PCWSTR = w!("HarborDockDesktopWidget");
const WM_APP_PUT: u32 = WM_APP + 61;
const WM_APP_LOOK: u32 = WM_APP + 62;
const WM_APP_GROW: u32 = WM_APP + 63;
const WM_APP_PULL: u32 = WM_APP + 66;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_FADE: u32 = WM_APP + 65;
/// How long a card takes to come and to go, and how solid it is while pressed (of 255).
const COME_MS: u32 = 250;
const GO_MS: u32 = 167;
const PRESSED: u8 = 215;
const TIMER_TICK: usize = 1;
const TIMER_HINT: usize = 2;
const TIMER_ROOM: usize = 3;
/// While something on a card never keeps still (liquid, bubbles): as often as the dock draws them.
const TIMER_LIVELY: usize = 4;
const LIVELY_MS: u32 = 33;
/// The same for a sky, which is drawn whole and moves slowly.
const SKY_MS: u32 = 66;

/// What draws the pictures.
struct Canvas {
    d2d: ID2D1Factory1,
    dwrite: IDWriteFactory,
    wic: IWICImagingFactory,
}

impl Canvas {
    fn new() -> Result<Canvas> {
        unsafe {
            Ok(Canvas {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            })
        }
    }

    /// A bitmap `w` by `h` pixels and what draws on it.
    fn surface(&self, w: u32, h: u32) -> Result<(IWICBitmap, ID2D1DeviceContext)> {
        unsafe {
            let bitmap = self.wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let looks = D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let ctx: ID2D1DeviceContext = self.d2d.CreateWicBitmapRenderTarget(&bitmap, &looks)?.cast()?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok((bitmap, ctx))
        }
    }

    /// A picture `w` by `h` pixels, drawn `s` pixels to a DIP with `off` pixels before its corner.
    fn picture(&self, w: i32, h: i32, s: f32, off: f32, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<Vec<u8>> {
        let (w, h) = (w.max(1) as u32, h.max(1) as u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let (bitmap, ctx) = self.surface(w, h)?;
            let _words = crate::gfx::Plain::as_the_language();
            ctx.BeginDraw();
            ctx.Clear(None);
            ctx.SetTransform(&windows::Foundation::Numerics::Matrix3x2::translation(off, off));
            let dark = crate::settings::theme().0;
            let drawn = draw(&Pen { ctx: &ctx, dwrite: &self.dwrite, s, dark, accent: crate::settings::soft_accent(dark) });
            ctx.EndDraw(None, None)?;
            drawn?;
            bitmap.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        }
        Ok(pixels)
    }
}

/// A card with liquid moving on it, kept in layers (see `desk::Layer`): what's under the liquid
/// and what's over it are drawn once, and each picture after that draws only the liquid, and copies
/// only the places it's in.
struct Layers {
    /// Where the card was, its size, and whether its liquid was swinging: what the layers hold.
    key: (i32, i32, Size, bool),
    look: WidgetStyle,
    bitmap: IWICBitmap,
    ctx: ID2D1DeviceContext,
    under: ID2D1Bitmap1,
    over: ID2D1Bitmap1,
    /// Where something moves, in pixels of the picture.
    spots: Vec<RECT>,
    pixels: Vec<u8>,
    w: i32,
    h: i32,
    dark: bool,
    accent: D2D1_COLOR_F,
}

impl Layers {
    #[allow(clippy::too_many_arguments)]
    fn new(canvas: &Canvas, walls: &mut Vec<Wall>, key: (i32, i32, Size, bool), style: Style, look: WidgetStyle, facts: &Facts, s: f32, corner: Corner) -> Result<Layers> {
        use crate::cards::win::desk::{Layer, draw_layer};
        let (at, size) = (POINT { x: key.0, y: key.1 }, key.2);
        let (cw, ch) = pixels_of(size, s);
        let room = (SHADOW * s).round() as i32;
        let (w, h) = (cw + 2 * room, ch + 2 * room);
        let glass = style.glass.then(|| (wall(walls, POINT { x: at.x + cw / 2, y: at.y + ch / 2 }), at));
        let dark = crate::settings::theme().0;
        let accent = crate::settings::accent_on(dark);
        let mut moving = Vec::new();
        let under = canvas.picture(w, h, s, room as f32, |pen| {
            let pen = &Pen { accent, ..*pen };
            pane(pen, glass, size)?;
            draw_layer(pen, look, facts, size, style.moving, Layer::Under, &mut moving)
        })?;
        let over = canvas.picture(w, h, s, room as f32, |pen| {
            draw_layer(&Pen { accent, ..*pen }, look, facts, size, style.moving, Layer::Over, &mut Vec::new())?;
            grip(pen, size, style, corner)
        })?;
        let spots = moving.iter().map(|r| RECT {
            left: (room + (r.left * s).floor() as i32).clamp(0, w),
            top: (room + (r.top * s).floor() as i32).clamp(0, h),
            right: (room + (r.right * s).ceil() as i32).clamp(0, w),
            bottom: (room + (r.bottom * s).ceil() as i32).clamp(0, h),
        }).filter(|r| r.right > r.left && r.bottom > r.top).collect();
        let (bitmap, ctx) = canvas.surface(w as u32, h as u32)?;
        let kept = |pixels: &[u8]| unsafe {
            let size = D2D_SIZE_U { width: w as u32, height: h as u32 };
            ctx.CreateBitmap(size, Some(pixels.as_ptr().cast()), w as u32 * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))
        };
        let (under, over) = (kept(&under)?, kept(&over)?);
        let pixels = vec![0; (w * h * 4) as usize];
        Ok(Layers { key, look, bitmap, ctx, under, over, spots, pixels, w, h, dark, accent })
    }

    /// The next picture: all of it the first time (`whole`), then only where something moves.
    fn draw(&mut self, canvas: &Canvas, facts: &Facts, s: f32, moving: crate::cards::win::desk::Moving, whole: bool) -> Result<()> {
        use crate::cards::win::desk::{Layer, draw_layer};
        use windows::Foundation::Numerics::Matrix3x2;
        let room = (SHADOW * s).round();
        let all = [RECT { left: 0, top: 0, right: self.w, bottom: self.h }];
        let areas: &[RECT] = if whole { &all } else { &self.spots };
        let f = |r: &RECT| D2D_RECT_F { left: r.left as f32, top: r.top as f32, right: r.right as f32, bottom: r.bottom as f32 };
        let ctx = &self.ctx;
        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            for a in areas {
                ctx.PushAxisAlignedClip(&f(a), D2D1_ANTIALIAS_MODE_ALIASED);
                ctx.Clear(None);
                ctx.DrawBitmap(&self.under, Some(&f(a)), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&f(a)), None);
                ctx.PopAxisAlignedClip();
            }
            ctx.SetTransform(&Matrix3x2::translation(room, room));
            let _words = crate::gfx::Plain::as_the_language();
            let pen = Pen { ctx, dwrite: &canvas.dwrite, s, dark: self.dark, accent: self.accent };
            let drawn = draw_layer(&pen, self.look, facts, self.key.2, moving, Layer::Moving, &mut Vec::new());
            ctx.SetTransform(&Matrix3x2::identity());
            for a in areas {
                ctx.DrawBitmap(&self.over, Some(&f(a)), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&f(a)), None);
            }
            ctx.EndDraw(None, None)?;
            drawn?;
            for a in areas {
                let at = ((a.top * self.w + a.left) * 4) as usize;
                let part = WICRect { X: a.left, Y: a.top, Width: a.right - a.left, Height: a.bottom - a.top };
                self.bitmap.CopyPixels(&part, self.w as u32 * 4, &mut self.pixels[at..])?;
            }
        }
        Ok(())
    }
}

/// The blurred wallpaper of one screen: what a card of glass shows through itself.
struct Wall {
    screen: RECT,
    picture: Option<crate::mica::Picture>,
    /// The sharp one, on the graphics card, for Liquid glass's lens: read when a card first
    /// needs it.
    lens: std::cell::OnceCell<Option<crate::lens::Backdrop>>,
    /// The last glass drawn: cards are drawn again and again where they are.
    drawn: std::cell::RefCell<Vec<([i32; 4], std::rc::Rc<Vec<u8>>)>>,
}

impl Wall {
    /// The glass over `under` (screen pixels) as Liquid glass's lens has it.
    fn glass(&self, under: RECT, radius: f32, s: f32) -> Option<std::rc::Rc<Vec<u8>>> {
        let under = [under.left - self.screen.left, under.top - self.screen.top, under.right - under.left, under.bottom - under.top];
        if let Some(d) = self.drawn.borrow().iter().find(|d| d.0 == under) {
            return Some(d.1.clone());
        }
        let backdrop = self.lens.get_or_init(|| crate::lens::backdrop(self.screen)).as_ref()?;
        let pixels = std::rc::Rc::new(crate::lens::still(backdrop, under, radius, s, crate::lang::rtl())?);
        let mut drawn = self.drawn.borrow_mut();
        if drawn.len() >= 8 {
            drawn.remove(0);
        }
        drawn.push((under, pixels.clone()));
        Some(pixels)
    }
}

/// The wallpaper of the screen under `at`, read once until `walls` is emptied.
fn wall(walls: &mut Vec<Wall>, at: POINT) -> &Wall {
    let (mon, ..) = screen(at);
    let i = walls.iter().position(|w| w.screen == mon).unwrap_or_else(|| {
        walls.push(Wall { screen: mon, picture: crate::mica::picture(mon), lens: Default::default(), drawn: Default::default() });
        walls.len() - 1
    });
    &walls[i]
}

/// How strongly the glass is tinted over a wallpaper this light (0-255): enough for white words on
/// dark glass, or dark words on light glass.
fn tint(dark: bool, light: f32) -> f32 {
    if dark { (1.0 - 80.0 / light.max(1.0)).clamp(0.30, 0.66) } else { ((205.0 - light) / (255.0 - light).max(1.0)).clamp(0.35, 0.78) }
}

/// How light the part of the picture behind `r` is (0-255).
fn lightness(p: &crate::mica::Picture, mon: RECT, r: RECT) -> f32 {
    let along = |v: i32, from: i32, to: i32, n: u32| (((v - from) as f32 / (to - from).max(1) as f32 * n as f32) as i32).clamp(0, n as i32 - 1) as usize;
    let (x0, x1) = (along(r.left, mon.left, mon.right, p.w), along(r.right, mon.left, mon.right, p.w));
    let (y0, y1) = (along(r.top, mon.top, mon.bottom, p.h), along(r.bottom, mon.top, mon.bottom, p.h));
    let (mut sum, mut n) = (0.0, 0.0);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y * p.w as usize + x) * 4;
            sum += 0.07 * p.pixels[i] as f32 + 0.72 * p.pixels[i + 1] as f32 + 0.21 * p.pixels[i + 2] as f32;
            n += 1.0;
        }
    }
    sum / n
}

/// The blurred wallpaper right behind `r` of a card at `at`, cut to its corners.
fn behind(pen: &Pen, wall: &Wall, at: POINT, r: D2D_RECT_F, round: f32) -> Result<()> {
    if let Some(p) = &wall.picture {
        let brush = wallpaper(pen.ctx, p)?;
        through(pen, &brush, wall.screen, at, r, round)?;
    }
    Ok(())
}

fn wallpaper(ctx: &ID2D1DeviceContext, p: &crate::mica::Picture) -> Result<ID2D1BitmapBrush1> {
    unsafe {
        let size = D2D_SIZE_U { width: p.w, height: p.h };
        let looks = crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE);
        let bitmap = ctx.CreateBitmap(size, Some(p.pixels.as_ptr().cast()), p.w * 4, &looks)?;
        let props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
        };
        ctx.CreateBitmapBrush(&bitmap, Some(&props), None)
    }
}

fn through(pen: &Pen, brush: &ID2D1BitmapBrush1, mon: RECT, at: POINT, r: D2D_RECT_F, round: f32) -> Result<()> {
    unsafe {
        let size = brush.GetBitmap()?.GetPixelSize();
        // (The picture covers the whole screen; the card shows what's right behind it.)
        let (sx, sy) = ((mon.right - mon.left) as f32 / size.width as f32, (mon.bottom - mon.top) as f32 / size.height as f32);
        // (A card that will be turned over gets the wallpaper turned over first.)
        let (kx, x) = if crate::lang::rtl() { (-sx, (r.left + r.right) * pen.s - (mon.left - at.x) as f32) } else { (sx, (mon.left - at.x) as f32) };
        brush.SetTransform(&windows::Foundation::Numerics::Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: sy, M31: x, M32: (mon.top - at.y) as f32 });
        pen.fill(r, round, &brush.cast()?);
    }
    Ok(())
}

/// A card of glass on the desktop: the wallpaper behind it, blurred, under a tint and an edge. It's
/// a picture like the rest, so it costs nothing while nothing changes.
fn frosted(pen: &Pen, wall: &Wall, at: POINT, size: Size) -> Result<()> {
    let (w, h) = size.dips();
    let r = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h };
    tile::shadow(pen, w, h)?;
    let shade = if pen.dark { (0.0, 0.0, 0.0) } else { (1.0, 1.0, 1.0) };
    let under = RECT { left: at.x, top: at.y, right: at.x + (w * pen.s) as i32, bottom: at.y + (h * pen.s) as i32 };
    let strength = match &wall.picture {
        Some(p) => match wall.glass(under, ROUND * pen.s, pen.s) {
            // Bent at its edges, as the dock's pieces are, and tinted like the flat blur.
            Some(glass) => {
                let (pw, ph) = ((under.right - under.left) as u32, (under.bottom - under.top) as u32);
                unsafe {
                    let looks = crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE);
                    let bitmap = pen.ctx.CreateBitmap(D2D_SIZE_U { width: pw, height: ph }, Some(glass.as_ptr().cast()), pw * 4, &looks)?;
                    pen.ctx.DrawBitmap(&bitmap, Some(&pen.px(r)), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
                }
                tint(pen.dark, lightness(p, wall.screen, under))
            }
            None => {
                behind(pen, wall, at, r, ROUND)?;
                tint(pen.dark, lightness(p, wall.screen, under))
            }
        },
        // (No wallpaper to be had: all but solid.)
        None => 0.85,
    };
    let shade = if wall.picture.is_some() { shade } else if pen.dark { (0.11, 0.11, 0.12) } else { (0.96, 0.96, 0.97) };
    pen.fill(r, ROUND, &pen.brush(shade, strength)?.cast()?);
    tile::edge(pen, w, h)
}

/// How the desktop's cards are dressed, as the settings have it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Style {
    /// One of the Windows looks. None: liquid glass, with its own.
    look: Option<WidgetStyle>,
    /// The wallpaper shows through.
    glass: bool,
    /// How what moves in a Windows look stands now.
    moving: crate::cards::win::desk::Moving,
}

impl Style {
    fn of(cfg: &Config) -> Style {
        match cfg.widget_look() {
            // (As the dock's background is: see-through, or solid.)
            Some(look) => Style { look: Some(look), glass: cfg.glass().tint.3 < 255, moving: Default::default() },
            None => Style { look: None, glass: cfg.glass().liquid && !cfg.liquid_colour(), moving: Default::default() },
        }
    }
}

/// A Windows look's surface: the colour of its panels, over the wallpaper when it's see-through.
fn pane(pen: &Pen, wall: Option<(&Wall, POINT)>, size: Size) -> Result<()> {
    let (w, h) = size.dips();
    let brush = wall.and_then(|(wall, at)| wall.picture.as_ref().map(|p| (p, wall.screen, at)))
        .map(|(p, mon, at)| wallpaper(pen.ctx, p).map(|b| (b, mon, at))).transpose()?;
    pane_at(pen, brush.as_ref().map(|(b, mon, at)| (b, *mon, *at)), (w, h))
}

fn pane_at(pen: &Pen, glass: Option<(&ID2D1BitmapBrush1, RECT, POINT)>, (w, h): (f32, f32)) -> Result<()> {
    let round = crate::cards::win::desk::CORNER;
    let r = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h };
    for i in 0..8 {
        let far = i as f32 * 1.6;
        pen.fill(D2D_RECT_F { left: -far, top: 2.0 - far, right: w + far, bottom: h + 2.0 + far }, round + far, &pen.brush((0.0, 0.0, 0.0), 0.014)?.cast()?);
    }
    let shade = if pen.dark { (0.15, 0.15, 0.17) } else { (0.95, 0.95, 0.97) };
    let opacity = match glass {
        Some((brush, mon, at)) => {
            through(pen, brush, mon, at, r, round)?;
            0.82
        }
        _ => 1.0,
    };
    pen.fill(r, round, &pen.brush(shade, opacity)?.cast()?);
    let edge = crate::gfx::ring(pen.px(D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }), round * pen.s, 1.0);
    let colour = if pen.dark { ((1.0, 1.0, 1.0), 0.10) } else { ((0.0, 0.0, 0.0), 0.10) };
    unsafe { pen.ctx.DrawRoundedRectangle(&edge, &pen.brush(colour.0, colour.1)?, 1.0, None) };
    Ok(())
}

/// A card as it looks at `at` (screen pixels), of glass or in its own colour.
fn card(pen: &Pen, facts: &Facts, kind: Kind, size: Size, style: Style, glass: Option<(&Wall, POINT)>) -> Result<()> {
    if let Some(look) = style.look {
        // (Windows' accent, as that look's panels wear it.)
        let pen = &Pen { accent: crate::settings::accent_on(pen.dark), ..*pen };
        pane(pen, glass, size)?;
        return crate::cards::win::desk::draw(pen, look, facts, kind, size, style.moving);
    }
    match glass {
        Some((wall, at)) => {
            // Over a pale piece of wallpaper the card is light glass with dark words.
            let (w, h) = size.dips();
            let under = RECT { left: at.x, top: at.y, right: at.x + (w * pen.s) as i32, bottom: at.y + (h * pen.s) as i32 };
            let pale = wall.picture.as_ref().is_some_and(|p| lightness(p, wall.screen, under) > 178.0);
            let pen = &match pale && pen.dark {
                true => Pen { dark: false, accent: crate::settings::soft_accent(false), ..*pen },
                false => Pen { ..*pen },
            };
            frosted(pen, wall, at, size)?;
            tile::draw_contents(pen, facts, kind, size, true, true)
        }
        None => tile::draw(pen, facts, kind, size, true, false),
    }
}

/// Puts a picture (premultiplied BGRA) on a layered window at `at`.
fn present(hwnd: HWND, pixels: &[u8], w: i32, h: i32, at: POINT) {
    // In Arabic the whole picture is turned over (its words were drawn turned, so they come out
    // right), and the window counts the mouse from its right edge to match.
    let turned: Vec<u8>;
    let pixels = if crate::lang::rtl() && pixels.len() == (w * h * 4) as usize {
        turned = pixels.chunks_exact(w as usize * 4).flat_map(|row| row.chunks_exact(4).rev().flatten().copied()).collect();
        &turned[..]
    } else {
        pixels
    };
    crate::gfx::lay_out(hwnd, crate::lang::rtl());
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() && pixels.len() == (w * h * 4) as usize {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
                let old = SelectObject(dc, bmp);
                let size = SIZE { cx: w, cy: h };
                let alpha = SOLID.with_borrow(|s| s.get(&(hwnd.0 as isize)).copied().unwrap_or(255));
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
                let _ = UpdateLayeredWindow(hwnd, screen, Some(&at), Some(&size), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
            }
            let _ = DeleteObject(bmp);
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

fn window(extra: WINDOW_EX_STYLE) -> Option<HWND> {
    thread_local!(static REGISTERED: Cell<bool> = const { Cell::new(false) });
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        if !REGISTERED.with(|r| r.replace(true)) {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: HINSTANCE(instance.0), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        }
        CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra, CLASS, w!("Widget"), WS_POPUP, 0, 0, 1, 1, None, None, HINSTANCE(instance.0), None).ok()
    }
}

/// How solid a window's picture is drawn from now on (255: as it is).
fn keep_solid(hwnd: HWND, alpha: u8) {
    SOLID.with_borrow_mut(|s| if alpha == 255 { s.remove(&(hwnd.0 as isize)) } else { s.insert(hwnd.0 as isize, alpha) });
}

/// The same, for the picture it already shows (nothing is drawn again).
fn set_solid(hwnd: HWND, alpha: u8) {
    keep_solid(hwnd, alpha);
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
    unsafe {
        let _ = UpdateLayeredWindow(hwnd, None, None, None, None, None, COLORREF(0), Some(&blend), ULW_ALPHA);
    }
}

/// A window on its way in or out.
struct Fade {
    hwnd: HWND,
    from: u8,
    to: u8,
    since: std::time::Instant,
    lasts: f32,
    frames: crate::frames::FrameClock,
}

fn fade_window(hwnd: HWND, from: u8, to: u8, lasts: u32) {
    let frames = crate::frames::FrameClock::new();
    frames.start(hwnd, WM_APP_FADE);
    let lasts = crate::motion::msf(lasts as f32, crate::motion::Kind::Popup).max(1.0);
    FADES.with_borrow_mut(|f| f.push(Fade { hwnd, from, to, since: std::time::Instant::now(), lasts, frames }));
}

/// A frame of it. A window that has faded right out is closed.
fn fade_step(hwnd: HWND, generation: usize) {
    let step = FADES.with_borrow(|f| {
        let f = f.iter().find(|f| f.hwnd == hwnd)?;
        f.frames.arrived(hwnd, WM_APP_FADE, generation).then(|| (f.from, f.to, (f.since.elapsed().as_secs_f32() * 1000.0 / f.lasts).min(1.0)))
    });
    let Some((from, to, t)) = step else { return };
    // (Coming: quick, then gently. Going: the other way about.)
    let part = if to > from { 1.0 - (1.0 - t).powi(3) } else { t.powi(3) };
    set_solid(hwnd, (f32::from(from) + (f32::from(to) - f32::from(from)) * part).round() as u8);
    if t >= 1.0 {
        FADES.with_borrow_mut(|f| {
            f.retain(|f| {
                if f.hwnd == hwnd {
                    f.frames.stop();
                }
                f.hwnd != hwnd
            })
        });
        if to == 0 {
            destroy(hwnd);
        }
    }
}

/// Windows fade unless its animations are off.
fn fades(cfg: &Config) -> bool {
    cfg.dock_ms() > 0 && !crate::motion::still()
}

/// A card taken off the desktop fades where it was.
fn see_off(cfg: &Config, hwnd: HWND) {
    if !fades(cfg) || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return destroy(hwnd);
    }
    unsafe {
        let _ = KillTimer(hwnd, TIMER_TICK);
        let _ = KillTimer(hwnd, TIMER_LIVELY);
        crate::widgets::set_card_seen(hwnd.0 as isize, None, false);
        SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32);
    }
    let from = SOLID.with_borrow(|s| s.get(&(hwnd.0 as isize)).copied().unwrap_or(255));
    fade_window(hwnd, from, 0, GO_MS);
}

fn destroy(hwnd: HWND) {
    keep_solid(hwnd, 255);
    crate::widgets::set_card_seen(hwnd.0 as isize, None, false);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// The screen a point is on (the nearest): its whole and its work area, and pixels to a DIP.
fn screen(at: POINT) -> (RECT, RECT, f32) {
    let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dx, mut dy) = (96, 96);
    unsafe {
        let mon = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(mon, &mut m);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    (m.rcMonitor, m.rcWork, dx.max(96) as f32 / 96.0)
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

fn pixels_of(size: Size, s: f32) -> (i32, i32) {
    let (w, h) = size.dips();
    ((w * s).round() as i32, (h * s).round() as i32)
}

fn overlaps(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Where a card `size` let go at `at` comes to rest: lined up with the screen's edges and the
/// other cards when it's near them, inside `area`, and on top of none of them.
fn snap(at: (i32, i32), size: (i32, i32), area: RECT, others: &[RECT], gap: i32, reach: i32) -> (i32, i32) {
    let (w, h) = size;
    let fit = |x: i32, y: i32| (x.clamp(area.left, (area.right - w).max(area.left)), y.clamp(area.top, (area.bottom - h).max(area.top)));
    let mut xs = vec![area.left + gap, area.right - gap - w];
    let mut ys = vec![area.top + gap, area.bottom - gap - h];
    for o in others {
        xs.extend([o.left, o.right - w, o.right + gap, o.left - gap - w]);
        ys.extend([o.top, o.bottom - h, o.bottom + gap, o.top - gap - h]);
    }
    let near = |v: i32, to: &[i32]| to.iter().copied().filter(|t| (t - v).abs() <= reach).min_by_key(|t| (t - v).abs()).unwrap_or(v);
    let free = |(x, y): (i32, i32)| {
        let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        !others.iter().any(|o| overlaps(&r, o))
    };
    let first = fit(near(at.0, &xs), near(at.1, &ys));
    if free(first) {
        return first;
    }
    xs.push(at.0);
    ys.push(at.1);
    let far = |p: &(i32, i32)| ((p.0 - at.0) as i64).pow(2) + ((p.1 - at.1) as i64).pow(2);
    xs.iter().flat_map(|x| ys.iter().map(|y| fit(*x, *y))).filter(|p| free(*p)).min_by_key(far).unwrap_or(first)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Corner {
    Off,
    Near,
    Hot,
}

fn corner(r: RECT, p: POINT, s: f32, rtl: bool, sizes: &[Size]) -> Corner {
    let x = if rtl { p.x - r.left } else { r.right - 1 - p.x };
    let y = r.bottom - 1 - p.y;
    if sizes.len() < 2 || x < 0 || y < 0 {
        return Corner::Off;
    }
    match x.max(y) as f32 / s {
        d if d < 22.0 => Corner::Hot,
        d if d < 38.0 => Corner::Near,
        _ => Corner::Off,
    }
}

// A dark rim keeps the light stroke visible over pale cards. The picture itself mirrors.
fn grip(pen: &Pen, size: Size, style: Style, corner: Corner) -> Result<()> {
    if corner == Corner::Off {
        return Ok(());
    }
    let (w, h) = size.dips();
    let radius = if style.look.is_some() { 15.0 } else { ROUND };
    let hot = corner == Corner::Hot;
    let point = |i: i32| {
        let a = (12.0 + i as f32 * 3.0).to_radians();
        D2D_POINT_2F { x: (w - radius + (radius - 5.0) * a.cos()) * pen.s, y: (h - radius + (radius - 5.0) * a.sin()) * pen.s }
    };
    for (colour, alpha, width) in [((0.0, 0.0, 0.0), 0.48, 4.0), ((1.0, 1.0, 1.0), 0.95, 2.0)] {
        let brush = pen.brush(colour, if hot { alpha } else { alpha * 0.65 })?;
        for i in if hot { 0..22 } else { 3..19 } {
            unsafe { pen.ctx.DrawLine(point(i), point(i + 1), &brush, width * pen.s, None) };
        }
    }
    Ok(())
}

/// How much of a pull past the smallest or largest size shows, and the most that does (DIPs), as
/// the control center's controls give.
const GIVE: f32 = 0.3;
const GIVE_MOST: f32 = 12.0;

fn rubber(value: f32, low: f32, high: f32, limit: f32) -> f32 {
    let edge = value.clamp(low, high);
    let extra = value - edge;
    edge + (extra * GIVE).clamp(-limit, limit)
}

fn pulled(start: RECT, dx: i32, dy: i32, rtl: bool, s: f32, sizes: &[Size]) -> RECT {
    let (min_w, min_h) = pixels_of(sizes[0], s);
    let (max_w, max_h) = pixels_of(sizes[sizes.len() - 1], s);
    let give = |v: i32, lo: i32, hi: i32| rubber(v as f32, lo as f32, hi as f32, GIVE_MOST * s).round() as i32;
    let w = give(start.right - start.left + if rtl { -dx } else { dx }, min_w, max_w);
    let h = give(start.bottom - start.top + dy, min_h, max_h);
    let left = if rtl { start.right - w } else { start.left };
    RECT { left, top: start.top, right: left + w, bottom: start.top + h }
}

fn nearest(sizes: &[Size], (w, h): (i32, i32), s: f32) -> Size {
    *sizes.iter().min_by_key(|&&size| {
        let (x, y) = pixels_of(size, s);
        (x - w).pow(2) + (y - h).pow(2)
    }).unwrap()
}

// Across adds Medium, down turns it into Large. On the square diagonal the two
// square pictures fade straight into each other, without a switch at the midpoint.
fn shares((w, h): (i32, i32), s: f32, sizes: &[Size]) -> [f32; 3] {
    let (a, b) = pixels_of(sizes[0], s);
    let (c, d) = pixels_of(sizes[sizes.len() - 1], s);
    let along = |n: i32, span: i32| (n as f32 / span as f32).clamp(0.0, 1.0);
    if sizes.len() < 3 {
        let span = (c - a).pow(2) + (d - b).pow(2);
        let t = along((w - a) * (c - a) + (h - b) * (d - b), span.max(1));
        return [1.0 - t, t, 0.0];
    }
    let x = along(w - a, c - a);
    let y = along(h - b, d - b);
    if y > x {
        let t = (x + y) * 0.5;
        [1.0 - t, 0.0, t]
    } else {
        [1.0 - x, x - y, y]
    }
}

// Two layouts at once are hard to read: one is gone before the next comes.
fn seen(shares: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| {
        let next = (0..3).filter(|&k| k != i).map(|k| shares[k]).fold(0.0, f32::max);
        let t = ((shares[i] - next) / 0.24).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    })
}

fn progress(since: std::time::Instant, away: bool) -> f32 {
    let lasts = crate::motion::msf(if away { 340.0 } else { 260.0 }, crate::motion::Kind::Popup).max(1.0);
    (since.elapsed().as_secs_f32() * 1000.0 / lasts).min(1.0)
}

fn ease_size(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

struct Glide {
    from: RECT,
    to: RECT,
    size: Size,
    since: Option<std::time::Instant>,
}

impl Glide {
    fn frame(&mut self) -> RECT {
        // A quick release can get ahead of the last picture the clock drew.
        let Some(since) = self.since else {
            self.since = Some(std::time::Instant::now());
            return self.from;
        };
        let t = ease_size(progress(since, false));
        let go = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
        let (a, b) = (self.from, self.to);
        RECT { left: go(a.left, b.left), top: go(a.top, b.top), right: go(a.right, b.right), bottom: go(a.bottom, b.bottom) }
    }
}

// One surface for the whole pull. Only the ground changes shape. The writing and
// pictures keep their proportions, and the wallpaper stays still behind them.
struct Pull {
    frames: crate::frames::FrameClock,
    glide: Option<Glide>,
    last: Option<RECT>,
    bitmap: IWICBitmap,
    ctx: ID2D1DeviceContext,
    pictures: Vec<ID2D1Bitmap1>,
    glass: Option<(ID2D1BitmapBrush1, RECT)>,
    dark: bool,
    tint: f32,
    style: Style,
    pixels: Vec<u8>,
}

impl Pull {
    fn new(c: &Card, canvas: &Canvas, walls: &mut Vec<Wall>, style: Style) -> Result<Pull> {
        let s = c.s;
        let sizes = c.kind.sizes();
        let (w, h) = pixels_of(sizes[sizes.len() - 1], s);
        let spare = ((GIVE_MOST + 2.0 * SHADOW) * s).ceil() as u32 + 2;
        let (bitmap, ctx) = canvas.surface(w as u32 + spare, h as u32 + spare)?;
        let mut dark = crate::settings::theme().0;
        let mut strength = 0.85;
        let mut glass = None;
        if style.glass {
            let wall = wall(walls, POINT { x: c.at.0, y: c.at.1 });
            if let Some(p) = &wall.picture {
                let light = lightness(p, wall.screen, c.rect());
                if style.look.is_none() && light > 178.0 {
                    dark = false;
                }
                strength = tint(dark, light);
                glass = Some((wallpaper(&ctx, p)?, wall.screen));
            }
        }
        let accent = if style.look.is_some() { crate::settings::accent_on(dark) } else { crate::settings::soft_accent(dark) };
        let mut pictures = Vec::new();
        for &size in sizes {
            let (w, h) = pixels_of(size, s);
            let pixels = canvas.picture(w, h, s, 0.0, |pen| {
                let pen = &Pen { dark, accent, ..*pen };
                match style.look {
                    Some(look) => crate::cards::win::desk::draw(pen, look, &c.facts, c.kind, size, c.moving),
                    None => tile::draw_contents(pen, &c.facts, c.kind, size, true, style.glass),
                }
            })?;
            let dims = D2D_SIZE_U { width: w as u32, height: h as u32 };
            pictures.push(unsafe { ctx.CreateBitmap(dims, Some(pixels.as_ptr().cast()), w as u32 * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))? });
        }
        let frames = crate::frames::FrameClock::new();
        frames.start(c.hwnd, WM_APP_PULL);
        Ok(Pull { frames, glide: None, last: None, bitmap, ctx, pictures, glass, dark, tint: strength, style, pixels: Vec::new() })
    }

    fn draw(&mut self, canvas: &Canvas, walls: &mut Vec<Wall>, c: &Card, r: RECT) -> Result<()> {
        if self.last == Some(r) {
            return Ok(());
        }
        let style = self.style;
        let (w, h, s) = (r.right - r.left, r.bottom - r.top, c.s);
        let room = (SHADOW * s).round() as i32;
        let (pw, ph) = (w + 2 * room, h + 2 * room);
        let at = POINT { x: r.left, y: r.top };
        let ctx = &self.ctx;
        let pen = &Pen { ctx, dwrite: &canvas.dwrite, s, dark: self.dark, accent: crate::settings::soft_accent(self.dark) };
        let dims = (w as f32 / s, h as f32 / s);
        let glass = self.glass.as_ref().map(|(b, mon)| (b, *mon, at));
        // Bent at its edges while it's pulled too, as it is at rest.
        let bent = (style.look.is_none() && style.glass).then(|| wall(walls, POINT { x: c.at.0, y: c.at.1 }).glass(r, ROUND * s, s)).flatten();
        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&windows::Foundation::Numerics::Matrix3x2::identity());
            let clip = D2D_RECT_F { left: 0.0, top: 0.0, right: pw as f32, bottom: ph as f32 };
            ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
            ctx.SetTransform(&windows::Foundation::Numerics::Matrix3x2::translation(room as f32, room as f32));
            ctx.Clear(None);
            let ground = if style.look.is_some() {
                pane_at(pen, glass, dims)
            } else if style.glass {
                (|| {
                    let (w, h) = dims;
                    let face = D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h };
                    tile::shadow(pen, w, h)?;
                    if let Some(bent) = &bent {
                        let looks = crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE);
                        let picture = ctx.CreateBitmap(D2D_SIZE_U { width: (r.right - r.left) as u32, height: (r.bottom - r.top) as u32 }, Some(bent.as_ptr().cast()), (r.right - r.left) as u32 * 4, &looks)?;
                        ctx.DrawBitmap(&picture, Some(&pen.px(face)), 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                    } else if let Some((brush, mon, at)) = glass {
                        through(pen, brush, mon, at, face, ROUND)?;
                    }
                    let shade = if self.dark { (0.0, 0.0, 0.0) } else { (1.0, 1.0, 1.0) };
                    pen.fill(face, ROUND, &pen.brush(shade, self.tint)?.cast()?);
                    tile::edge(pen, w, h)
                })()
            } else {
                tile::ground_at(pen, &c.facts, c.kind, dims)
            };
            for (picture, alpha) in self.pictures.iter().zip(seen(shares((w, h), s, c.kind.sizes()))) {
                if alpha <= 0.0 {
                    continue;
                }
                let size = picture.GetPixelSize();
                let k = (w as f32 / size.width as f32).min(h as f32 / size.height as f32);
                // (From the corner that stays put, so a heading stays put with it.)
                let fit = D2D_RECT_F { left: 0.0, top: 0.0, right: size.width as f32 * k, bottom: size.height as f32 * k };
                ctx.DrawBitmap(picture, Some(&fit), alpha, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            ctx.PopAxisAlignedClip();
            ctx.EndDraw(None, None)?;
            ground?;
            self.pixels.resize((pw * ph * 4) as usize, 0);
            let part = WICRect { X: 0, Y: 0, Width: pw, Height: ph };
            self.bitmap.CopyPixels(&part, pw as u32 * 4, &mut self.pixels)?;
        }
        present(c.hwnd, &self.pixels, pw, ph, POINT { x: r.left - room, y: r.top - room });
        self.last = Some(r);
        Ok(())
    }

    /// What it shows now, to fade out of.
    fn shot(self, s: f32) -> Option<Shot> {
        let (r, room) = (self.last?, (SHADOW * s).round() as i32);
        Some(Shot { pixels: self.pixels, w: r.right - r.left + 2 * room, h: r.bottom - r.top + 2 * room, at: POINT { x: r.left - room, y: r.top - room } })
    }
}

struct Card {
    hwnd: HWND,
    kind: Kind,
    size: Size,
    /// Where the settings have it, and where it is on screen (which differs while its screen is
    /// unplugged).
    saved: (i32, i32),
    at: (i32, i32),
    s: f32,
    facts: Facts,
    readers: Readers,
    /// What its picture was drawn from.
    drawn: Option<(Facts, String, bool)>,
    /// On its way from one size to another.
    grow: Option<Grow>,
    corner: Corner,
    pull: Option<Pull>,
    /// Its liquid: knocked about as the card is, and how it's drawn right now.
    slosh: crate::widgets::slosh::Slosh,
    moving: crate::cards::win::desk::Moving,
    /// How often (ms) what moves on it is drawn now (0: nothing does).
    every: u32,
    born: std::time::Instant,
    /// What it's drawn from while something on it moves. None: not drawn yet, or changed since.
    layers: Option<Layers>,
}

/// A card's picture, shadow room and all, and where its corner goes.
struct Shot {
    pixels: Vec<u8>,
    w: i32,
    h: i32,
    at: POINT,
}

/// A change of size as it's seen: the card's frame goes from one to the other while the old
/// picture fades into the new one. Both are drawn once; each frame only mixes them.
struct Grow {
    from: Shot,
    to: Shot,
    since: std::time::Instant,
    frames: crate::frames::FrameClock,
    /// It's leaving for the top bar (with this size): at the end it moves there.
    away: Option<(Kind, Size)>,
}

/// `shot` drawn `w` x `h`, added into `out` at `share` of 256.
fn mix(out: &mut [u8], w: i32, h: i32, shot: &Shot, share: u32) {
    if share == 0 {
        return;
    }
    // Where each column reads from, in 256ths.
    let along = |i: i32, to: i32, from: i32| {
        let at = ((i as i64 * 2 + 1) * from as i64 * 128 / to as i64 - 128).clamp(0, (from as i64 - 1) * 256) as usize;
        (at >> 8, (at >> 8).min(from as usize - 1), ((at >> 8) + 1).min(from as usize - 1), (at & 255) as u32)
    };
    let columns: Vec<_> = (0..w).map(|x| along(x, w, shot.w)).collect();
    let line = shot.w as usize * 4;
    for (y, row) in out.chunks_exact_mut(w as usize * 4).enumerate().take(h as usize) {
        let (_, y0, y1, fy) = along(y as i32, h, shot.h);
        let (a, b) = (&shot.pixels[y0 * line..][..line], &shot.pixels[y1 * line..][..line]);
        for (px, &(_, x0, x1, fx)) in row.chunks_exact_mut(4).zip(&columns) {
            for c in 0..4 {
                let top = a[x0 * 4 + c] as u32 * (256 - fx) + a[x1 * 4 + c] as u32 * fx;
                let foot = b[x0 * 4 + c] as u32 * (256 - fx) + b[x1 * 4 + c] as u32 * fx;
                let v = (top * (256 - fy) + foot * fy) >> 16;
                px[c] = (px[c] as u32 + ((v * share) >> 8)).min(255) as u8;
            }
        }
    }
}

/// The picture `t` (0-1) of the way of a card flying off: from `from` to the box `to` (screen
/// pixels), shrinking, and fading only as it arrives.
fn flight(from: &Shot, to: RECT, t: f32) -> Shot {
    // (Off gently, then quickly, and gently in.)
    let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
    let lerp = |a: i32, b: i32| a + ((b - a) as f32 * e).round() as i32;
    let (w, h) = (lerp(from.w, to.right - to.left).max(1), lerp(from.h, to.bottom - to.top).max(1));
    let mut pixels = vec![0; (w * h * 4) as usize];
    mix(&mut pixels, w, h, from, ((1.0 - e * e * e * e) * 256.0) as u32);
    Shot { pixels, w, h, at: POINT { x: lerp(from.at.x, to.left), y: lerp(from.at.y, to.top) } }
}

/// The picture `t` (0-1) of the way from `from` to `to`.
fn between(from: &Shot, to: &Shot, t: f32) -> Shot {
    let lerp = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
    let (w, h) = (lerp(from.w, to.w), lerp(from.h, to.h));
    let mut pixels = vec![0; (w * h * 4) as usize];
    // (The old one is gone by the time the frame is most of the way there.)
    let new = ((t * 1.6).min(1.0) * 256.0) as u32;
    mix(&mut pixels, w, h, from, 256 - new);
    mix(&mut pixels, w, h, to, new);
    Shot { pixels, w, h, at: POINT { x: lerp(from.at.x, to.at.x), y: lerp(from.at.y, to.at.y) } }
}

impl Card {
    fn rect(&self) -> RECT {
        let (w, h) = pixels_of(self.size, self.s);
        RECT { left: self.at.0, top: self.at.1, right: self.at.0 + w, bottom: self.at.1 + h }
    }

    /// Nothing of it can be seen: another window is over its middle and all its corners.
    fn covered(&self) -> bool {
        let r = self.rect();
        let in_ = (22.0 * self.s) as i32;
        [((r.left + r.right) / 2, (r.top + r.bottom) / 2), (r.left + in_, r.top + in_), (r.right - in_, r.top + in_), (r.left + in_, r.bottom - in_), (r.right - in_, r.bottom - in_)]
            .into_iter()
            .all(|(x, y)| unsafe { WindowFromPoint(POINT { x, y }) } != self.hwnd)
    }

    /// Reads what it shows and draws it if that changed (`anyway`: even so).
    fn draw(&mut self, canvas: &Canvas, walls: &mut Vec<Wall>, cfg: &Config, anyway: bool) {
        read_facts(&mut self.facts, &mut self.readers, cfg, &[self.kind], 0, true);
        // (Its clocks' hands move, so its picture does.)
        let time = if self.kind == Kind::Clock {
            let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
            format!("{}:{}:{}", t.wHour, t.wMinute, t.wSecond)
        } else {
            String::new()
        };
        let dark = crate::settings::theme().0;
        self.sway(cfg);
        if self.pull.is_some() || (!anyway && self.grow.is_some()) {
            return;
        }
        if !anyway && self.drawn.as_ref().is_some_and(|d| d.0 == self.facts && d.1 == time && d.2 == dark) {
            return;
        }
        self.layers = None;
        if self.paint(canvas, walls, Style::of(cfg)) {
            self.drawn = Some((self.facts.clone(), time, dark));
        }
    }

    /// Moves what moves, under the same switches as in the dock, and says whether it goes on.
    fn sway(&mut self, cfg: &Config) -> bool {
        use crate::cards::win::desk;
        // The sky behind a weather card (see `cards::motion`), in every look.
        if self.kind == Kind::Weather {
            self.moving = Default::default();
            return self.facts.weather.is_ok() && cfg.dock_ms() > 0 && crate::cards::motion::now().is_some();
        }
        let motion = cfg.widgets.battery_motion && crate::motion::windows_animates() && cfg.dock_ms() > 0 && !crate::motion::reduced();
        let look = cfg.widget_look().filter(|_| self.kind == Kind::Batteries && motion);
        let Some(look) = look else {
            self.moving = Default::default();
            return false;
        };
        let now = std::time::Instant::now();
        let liquid = look != WidgetStyle::Flyouts;
        self.moving = desk::Moving { swing: if liquid { self.slosh.at(now) } else { [0.0; 2] }, time: Some(self.born.elapsed().as_secs_f32() % 3600.0) };
        desk::lively(look, self.kind, &self.facts) || (liquid && self.slosh.moving())
    }

    /// Starts or stops drawing it many times a second: only while something on it moves and it can
    /// be seen.
    fn keep_moving(&mut self, cfg: &Config, seen: bool) {
        let moves = self.pull.is_none() && self.sway(cfg) && seen;
        let every = match &self.facts.weather {
            _ if !moves => 0,
            Ok(w) if self.kind == Kind::Weather => crate::cards::motion::pace(w.code, SKY_MS),
            _ => LIVELY_MS,
        };
        // (Setting a timer that runs would start its wait again.)
        if every == std::mem::replace(&mut self.every, every) {
            return;
        }
        unsafe {
            if every > 0 {
                SetTimer(self.hwnd, TIMER_LIVELY, every, None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_LIVELY);
            }
        }
    }

    /// The next picture of what moves on it.
    fn frame(&mut self, canvas: &Canvas, walls: &mut Vec<Wall>, cfg: &Config) {
        let going = self.sway(cfg);
        if self.grow.is_none() && self.pull.is_none() {
            // (The last one comes to rest level, drawn whole.)
            let drawn = match cfg.widget_look() {
                Some(look) if going && self.kind == Kind::Batteries => self.layered(canvas, walls, cfg, look).inspect_err(|e| crate::health::log(&format!("a desktop widget's liquid couldn't be drawn: {}", e.message()))).is_ok(),
                _ => false,
            };
            if !drawn {
                self.layers = None;
                self.paint(canvas, walls, Style::of(cfg));
            }
        }
        if !going {
            self.every = 0;
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_LIVELY);
            }
        }
    }

    /// The next picture of its liquid, from layers made the first time.
    fn layered(&mut self, canvas: &Canvas, walls: &mut Vec<Wall>, cfg: &Config, look: WidgetStyle) -> Result<()> {
        let key = (self.at.0, self.at.1, self.size, self.moving.swing != [0.0; 2]);
        let fresh = self.layers.as_ref().is_none_or(|l| l.key != key || l.look != look);
        if fresh {
            let style = Style { moving: self.moving, ..Style::of(cfg) };
            self.layers = Some(Layers::new(canvas, walls, key, style, look, &self.facts, self.s, self.corner)?);
        }
        let Some(l) = &mut self.layers else { return Ok(()) };
        l.draw(canvas, &self.facts, self.s, self.moving, fresh)?;
        let room = (SHADOW * self.s).round() as i32;
        present(self.hwnd, &l.pixels, l.w, l.h, POINT { x: self.at.0 - room, y: self.at.1 - room });
        Ok(())
    }

    /// What was last read, drawn where the card is now.
    fn shot(&self, canvas: &Canvas, walls: &mut Vec<Wall>, style: Style) -> Option<Shot> {
        let (w, h) = pixels_of(self.size, self.s);
        let room = (SHADOW * self.s).round() as i32;
        let (kind, size, facts, at) = (self.kind, self.size, &self.facts, POINT { x: self.at.0, y: self.at.1 });
        let glass = style.glass.then(|| (wall(walls, POINT { x: at.x + w / 2, y: at.y + h / 2 }), at));
        let style = Style { moving: self.moving, ..style };
        match canvas.picture(w + 2 * room, h + 2 * room, self.s, room as f32, |pen| {
            card(pen, facts, kind, size, style, glass)?;
            grip(pen, size, style, self.corner)
        }) {
            Ok(pixels) => Some(Shot { pixels, w: w + 2 * room, h: h + 2 * room, at: POINT { x: at.x - room, y: at.y - room } }),
            Err(e) => {
                crate::health::log(&format!("a desktop widget couldn't be drawn: {}", e.message()));
                None
            }
        }
    }

    /// Draws what was last read, where the card is now.
    fn paint(&self, canvas: &Canvas, walls: &mut Vec<Wall>, style: Style) -> bool {
        self.shot(canvas, walls, style).inspect(|s| present(self.hwnd, &s.pixels, s.w, s.h, s.at)).is_some()
    }

    /// The next picture of its way to a new size, or off to the bar; the last one ends it. Says
    /// where a card that has arrived is to be moved (once the desk is free again).
    fn step(&mut self) -> Option<(Kind, Size)> {
        let g = self.grow.as_ref()?;
        let t = progress(g.since, g.away.is_some());
        if let Some((kind, size)) = g.away {
            let to = RECT { left: g.to.at.x, top: g.to.at.y, right: g.to.at.x + g.to.w, bottom: g.to.at.y + g.to.h };
            let s = flight(&g.from, to, t);
            present(self.hwnd, &s.pixels, s.w, s.h, s.at);
            if t >= 1.0 {
                g.frames.stop();
                self.grow = None;
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                return Some((kind, size));
            }
            return None;
        }
        if t >= 1.0 {
            present(self.hwnd, &g.to.pixels, g.to.w, g.to.h, g.to.at);
            self.grow = None;
        } else {
            // (Quick away, gently into place.)
            let s = between(&g.from, &g.to, ease_size(t));
            present(self.hwnd, &s.pixels, s.w, s.h, s.at);
        }
        None
    }
}

/// Starts a card's flight from where it is into the top bar of its screen. False: it can't be
/// shown (or movement is off), so it's to be moved at once.
fn fly_to_bar(hwnd: HWND, kind: Kind, size: Size) -> bool {
    if crate::motion::reduced() || kind.widget().is_none() {
        return false;
    }
    let (mon, _, s) = screen(cursor());
    let Some(spot) = crate::topbar::widget_spot(mon) else { return false };
    with(|d| {
        let c = d.cards.iter_mut().find(|c| c.hwnd == hwnd)?;
        let from = c.shot(&d.canvas, &mut d.walls, Style::of(&d.cfg))?;
        // (About as tall as the bar's widgets, and the card's own shape.)
        let h = (24.0 * s).round() as i32;
        let w = from.w * h / from.h.max(1);
        let to = Shot { pixels: Vec::new(), w, h, at: POINT { x: spot.x - w, y: spot.y - h / 2 } };
        let frames = crate::frames::FrameClock::new();
        frames.start(c.hwnd, WM_APP_GROW);
        c.grow = Some(Grow { from, to, since: std::time::Instant::now(), frames, away: Some((kind, size)) });
        // (Over the bar as it gets there, and out of the mouse's way.)
        unsafe {
            SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32);
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        Some(())
    })
    .flatten()
    .is_some()
}

/// Where something carried would go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    Dock,
    Center,
    Desktop,
}

/// What's being carried by the mouse: the drop areas, and where on the desktop it'd land.
struct Carry {
    kind: Kind,
    size: Size,
    /// A picture of it under the mouse (a card of the desktop moves itself).
    ghost: Option<HWND>,
    /// What the ghost shows, to draw its glass again as it goes.
    facts: Facts,
    zones: Option<(HWND, Zone, RECT, RECT)>,
    /// Where it was last shown, and whether it's a desktop card moving itself: that one is over
    /// the dock when enough of it covers the dock, wherever the mouse holds it.
    shown: (i32, i32),
    own_card: bool,
    /// The window that's showing what's carried: the drop areas go under it.
    under: Option<HWND>,
    slot: Option<(HWND, i32, i32)>,
}

impl Carry {
    fn close(&mut self) {
        for h in [self.ghost.take(), self.zones.take().map(|z| z.0), self.slot.take().map(|s| s.0)].into_iter().flatten() {
            destroy(h);
        }
    }
}

struct Press {
    hwnd: HWND,
    from: POINT,
    at: (i32, i32),
    moved: bool,
    corner: bool,
}

struct Desk {
    engine: Rc<Engine>,
    canvas: Canvas,
    /// A window of its own for messages to itself.
    home: HWND,
    /// The settings as they were when last given.
    cfg: Config,
    cards: Vec<Card>,
    /// The wallpapers behind cards of glass.
    walls: Vec<Wall>,
    press: Option<Press>,
    carry: Option<Carry>,
    /// The note that widgets can be moved.
    hint: Option<HWND>,
}

thread_local! {
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
    /// Windows drawn less than solid, and those on their way in or out.
    static SOLID: RefCell<std::collections::HashMap<isize, u8>> = RefCell::new(Default::default());
    static FADES: RefCell<Vec<Fade>> = const { RefCell::new(Vec::new()) };
    /// The card just let go on the desktop by hand.
    static DROPPED: Cell<Option<Kind>> = const { Cell::new(None) };
    /// The desktop is what's showing: the cards are over it rather than under everything.
    static RAISED: Cell<bool> = const { Cell::new(false) };
    /// What's to be moved once everyone is done with their own work.
    static PENDING: RefCell<Vec<(Kind, Option<Place>, Option<Size>)>> = const { RefCell::new(Vec::new()) };
    /// Just sent to the dock: what, and where it came from.
    static SENT: Cell<Option<(Kind, Option<(Place, Size)>)>> = const { Cell::new(None) };
    /// The note on screen that the dock has no room.
    static NOTE: Cell<Option<HWND>> = const { Cell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Desk) -> R) -> Option<R> {
    DESK.with(|d| d.try_borrow_mut().ok()?.as_mut().map(f))
}

// Settings took the card away or changed it under the pointer.
fn cancel_corner(press: &mut Option<Press>, hwnd: HWND) {
    if press.as_ref().is_some_and(|p| p.hwnd == hwnd && p.corner) {
        *press = None;
        set_solid(hwnd, 255);
        unsafe {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
        }
    }
}

/// Puts the desktop's cards where the settings have them.
pub(crate) fn sync(engine: &Rc<Engine>, cfg: &Config) {
    if DESK.with(|d| d.try_borrow().is_ok_and(|d| d.is_none())) {
        let (Ok(canvas), Some(home)) = (Canvas::new(), window(WINDOW_EX_STYLE(0))) else { return };
        DESK.with(|d| *d.borrow_mut() = Some(Desk { engine: engine.clone(), canvas, home, cfg: cfg.clone(), cards: Vec::new(), walls: Vec::new(), press: None, carry: None, hint: None }));
        unsafe {
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
    }
    with(|d| {
        let changed = d.cfg.widgets != cfg.widgets || d.cfg.behavior.language != cfg.behavior.language || Style::of(&d.cfg) != Style::of(cfg);
        (d.engine, d.cfg) = (engine.clone(), cfg.clone());
        // (The wallpaper is looked at afresh; it's only read again if it's another one.)
        d.walls.clear();
        let wanted = crate::widgets::desktop_cards(cfg);
        d.cards.retain(|c| {
            let keep = wanted.iter().any(|w| w.0.kind == c.kind);
            if !keep {
                cancel_corner(&mut d.press, c.hwnd);
                see_off(cfg, c.hwnd);
            }
            keep
        });
        for (tile, x, y) in wanted {
            // (One that was left under the dock comes out above it.)
            let (work, s) = room_at(POINT { x, y });
            let (w, h) = pixels_of(tile.size, s);
            let at = (x.clamp(work.left, (work.right - w).max(work.left)), y.clamp(work.top, (work.bottom - h).max(work.top)));
            let mut made = false;
            let i = match d.cards.iter().position(|c| c.kind == tile.kind) {
                Some(i) => i,
                None => {
                    let Some(hwnd) = window(WINDOW_EX_STYLE(0)) else { continue };
                    made = true;
                    d.cards.push(Card { hwnd, kind: tile.kind, size: tile.size, saved: (x, y), at, s, facts: no_facts(), readers: Vec::new(), drawn: None, grow: None, corner: Corner::Off, pull: None, slosh: Default::default(), moving: Default::default(), every: 0, born: std::time::Instant::now(), layers: None });
                    d.cards.len() - 1
                }
            };
            let c = &mut d.cards[i];
            // (One let go there by hand is already where it was carried.)
            let carried_here = made && DROPPED.get() == Some(tile.kind);
            if carried_here {
                DROPPED.set(None);
            }
            let comes = made && !carried_here && fades(cfg);
            if comes {
                keep_solid(c.hwnd, 0);
            }
            if changed || (c.size, c.at, c.s) != (tile.size, at, s) {
                cancel_corner(&mut d.press, c.hwnd);
                if c.pull.take().is_some() {
                    c.drawn = None;
                }
            } else if c.pull.is_some() {
                continue;
            }
            c.corner = Corner::Off;
            let fresh = c.drawn.is_none();
            // (Already on its way there: let it arrive.)
            if c.grow.is_some() && (c.size, c.at, c.s) == (tile.size, at, s) {
                c.saved = (x, y);
                continue;
            }
            if !fresh && c.size != tile.size {
                c.slosh.knock((tile.size.dips().0 - c.size.dips().0) * 0.1, 0.0, std::time::Instant::now());
            }
            // A card that changes size is seen to, from how it looked to how it will.
            let from = (!fresh && c.size != tile.size && !crate::motion::reduced()).then(|| c.shot(&d.canvas, &mut d.walls, Style::of(cfg))).flatten();
            (c.size, c.saved, c.at, c.s, c.drawn, c.grow, c.layers) = (tile.size, (x, y), at, s, None, None, None);
            match from {
                Some(from) => {
                    read_facts(&mut c.facts, &mut c.readers, cfg, &[c.kind], 0, true);
                    if let Some(to) = c.shot(&d.canvas, &mut d.walls, Style::of(cfg)) {
                        let frames = crate::frames::FrameClock::new();
                        frames.start(c.hwnd, WM_APP_GROW);
                        c.grow = Some(Grow { from, to, since: std::time::Instant::now(), frames, away: None });
                        c.drawn = Some((c.facts.clone(), String::new(), crate::settings::theme().0));
                    }
                }
                None => c.draw(&d.canvas, &mut d.walls, cfg, true),
            }
            if fresh {
                crate::widgets::set_card_seen(c.hwnd.0 as isize, c.kind.widget(), c.kind.widget().is_some());
                show(c.hwnd);
                order(c.hwnd);
                if comes {
                    fade_window(c.hwnd, 0, 255, COME_MS);
                }
                // The first time it's soon drawn again: what it shows may still be on its way.
                unsafe { SetTimer(c.hwnd, TIMER_TICK, 1000, None) };
            }
        }
        hint(d, cfg);
    });
}

/// The wallpaper changed: the glass shows the new one.
pub(crate) fn wallpaper_changed() {
    with(|d| {
        d.walls.clear();
        if Style::of(&d.cfg).glass {
            for c in &mut d.cards {
                c.layers = None;
                if c.pull.is_some() || c.grow.is_some() { continue; }
                c.paint(&d.canvas, &mut d.walls, Style::of(&d.cfg));
            }
        }
    });
}

/// Under every window, or over the desktop when that's what's showing.
fn order(hwnd: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe {
        if RAISED.get() {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
        } else {
            let _ = SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
            let _ = SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, flags);
        }
    }
}

/// Win+D brings the desktop up over everything: the cards come with it, and go back under once a
/// window is in front again.
fn look() {
    let front = unsafe { GetForegroundWindow() };
    let showing = crate::apps::desktop_showing(front);
    if showing != RAISED.get() {
        RAISED.set(showing);
        if let Some(all) = with(|d| d.cards.iter().map(|c| c.hwnd).collect::<Vec<_>>()) {
            all.into_iter().for_each(order);
        }
    }
}

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    if let Some(home) = with(|d| d.home) {
        // (The other windows are still on their way down.)
        unsafe { SetTimer(home, TIMER_TICK, 250, None) };
    }
}

/// Moves it once whoever asked is done (they may be holding the dock or the panel).
fn later(kind: Kind, to: Option<Place>, size: Option<Size>) {
    PENDING.with(|p| p.borrow_mut().push((kind, to, size)));
    if let Some(home) = with(|d| d.home) {
        unsafe {
            let _ = PostMessageW(home, WM_APP_PUT, WPARAM(0), LPARAM(0));
        }
    }
}

fn put_pending() {
    let moves: Vec<_> = PENDING.with(|p| p.borrow_mut().drain(..).collect());
    if moves.is_empty() {
        return;
    }
    crate::edit_config(|c| {
        for (kind, to, size) in &moves {
            if *to == Some(Place::Dock) {
                SENT.set(Some((*kind, place_of(c, *kind))));
            }
            crate::widgets::put(c, *kind, *to, *size);
        }
        c.widgets.move_hint_seen = true;
    });
    // (The dock that saved it takes the file as already seen.)
    crate::show_widgets();
    watch_room(None);
    super::refresh();
    let cfg = Config::load().0;
    if let Some(engine) = with(|d| d.engine.clone()) {
        sync(&engine, &cfg);
    }
    // (A card the dock hid and couldn't take is shown again.)
    with(|d| {
        for c in &d.cards {
            unsafe {
                if !IsWindowVisible(c.hwnd).as_bool() {
                    let _ = ShowWindow(c.hwnd, SW_SHOWNA);
                }
            }
        }
    });
}

/// Where this kind of widget's card is now, and how big.
pub(super) fn place_of(cfg: &Config, kind: Kind) -> Option<(Place, Size)> {
    if let Some((t, x, y)) = crate::widgets::desktop_cards(cfg).into_iter().find(|c| c.0.kind == kind) {
        return Some((Place::Desktop(x, y), t.size));
    }
    kind.widget().filter(|id| crate::widgets::in_center(cfg, *id))?;
    let listed = cfg.widgets.center_widgets.iter().flatten().filter_map(|w| tile::Tile::read(w, 0)).find(|t| t.kind == kind);
    Some((Place::Center, listed.map_or(kind.sizes()[0], |t| t.size)))
}

/// Something went to the dock (from `sent`): soon it's looked whether it found room there.
pub(super) fn watch_room(sent: Option<(Kind, Option<(Place, Size)>)>) {
    if sent.is_some() {
        SENT.set(sent);
    }
    if SENT.get().is_some() && let Some(home) = with(|d| d.home) {
        unsafe { SetTimer(home, TIMER_ROOM, 700, None) };
    }
}

/// A widget the dock or the bar is too full to show would be nowhere: it goes back where it was,
/// with a word on why.
fn look_for_room() {
    let Some((kind, from)) = SENT.take() else { return };
    let (Some(id), Some((from, size))) = (kind.widget(), from) else { return };
    if !crate::widgets::no_room(id) {
        return;
    }
    let mut bar = false;
    crate::edit_config(|c| {
        bar = c.bar();
        crate::widgets::put(c, kind, Some(from), Some(size));
    });
    crate::show_widgets();
    super::refresh();
    let cfg = Config::load().0;
    let Some(engine) = with(|d| d.engine.clone()) else { return };
    sync(&engine, &cfg);
    close_note();
    let title = if bar { crate::lang::t("No room in the top bar.") } else { crate::lang::t("No room in the dock.") };
    let note = with(|d| banner(d, title, crate::lang::t("Remove a widget there, or make one smaller."))).flatten();
    if let Some(h) = note {
        unsafe { SetTimer(h, TIMER_HINT, 8_000, None) };
        NOTE.set(note);
    }
}

fn close_note() {
    if let Some(h) = NOTE.take() {
        destroy(h);
    }
}

/// The other cards on the desktop.
fn others(d: &Desk, kind: Kind) -> Vec<RECT> {
    d.cards.iter().filter(|c| c.kind != kind).map(Card::rect).collect()
}

/// A free place for a card that was sent to the desktop: down its right side.
fn free_spot(d: &Desk, kind: Kind, size: Size) -> (i32, i32) {
    let (work, s) = room_at(POINT::default());
    let (w, h) = pixels_of(size, s);
    let gap = (GAP * s) as i32;
    snap((work.right - w - gap, work.top + gap + (30.0 * s) as i32), (w, h), work, &others(d, kind), gap, 0)
}

/// "Move to Desktop" in a widget's menu.
pub(crate) fn send(id: WidgetId) {
    if let Some(kind) = crate::widgets::center_kind(id) {
        send_card(kind, size_for(kind));
    }
}

pub(crate) fn send_card(kind: Kind, size: Size) {
    if let Some((x, y)) = with(|d| free_spot(d, kind, size)) {
        later(kind, Some(Place::Desktop(x, y)), Some(size));
    }
}

/// The size a widget off the dock takes on the desktop.
fn size_for(kind: Kind) -> Size {
    let sizes = kind.sizes();
    if matches!(kind, Kind::Music | Kind::Weather | Kind::Stocks) { sizes[1.min(sizes.len() - 1)] } else { sizes[0] }
}

/// Posted to a dock: a card is over it, has left it, or was let go on it (see `Dock::visit`).
pub(crate) const WM_APP_VISIT: u32 = WM_APP + 64;
pub(crate) const VISIT_LEAVE: usize = 0x100;
pub(crate) const VISIT_KEEP: usize = 0x200;

thread_local! {
    /// The dock a card is visiting, and the widget it is there.
    static VISITING: Cell<Option<(isize, usize)>> = const { Cell::new(None) };
}

/// The dock along the top or foot of the screen `at` is on.
fn dock_at(at: POINT) -> Option<HWND> {
    let (mon, ..) = screen(at);
    let mut last = HWND::default();
    while let Ok(hwnd) = unsafe { FindWindowExW(None, last, w!("HarborDockWindow"), None) } {
        last = hwnd;
        let (mut pid, mut r) = (0, RECT::default());
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == std::process::id() && unsafe { IsWindowVisible(hwnd) }.as_bool() && unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() && unsafe { PtInRect(&mon, POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }) }.as_bool() {
            return Some(hwnd);
        }
    }
    None
}

/// Over the dock, a card becomes one of its widgets; off it, a card again.
fn visit(cfg: &Config, kind: Kind, card: HWND, zone: Zone) {
    let at = cursor();
    let id = kind.widget().and_then(|id| crate::widgets::WidgetId::ALL.iter().position(|w| *w == id));
    // (With the bar on the dock holds no widgets: a pill shown in it would only jump up to the
    // bar when it's let go.)
    let dock = id.filter(|_| !cfg.bar() && zone == Zone::Dock).and_then(|_| dock_at(at));
    if VISITING.get().is_some_and(|v| dock.is_none_or(|d| d.0 as isize != v.0)) {
        end_visit(false);
    }
    let (Some(dock), Some(id)) = (dock, id) else { return };
    VISITING.set(Some((dock.0 as isize, id)));
    unsafe {
        let _ = PostMessageW(dock, WM_APP_VISIT, WPARAM(id), LPARAM(card.0 as isize));
    }
}

fn end_visit(keep: bool) {
    if let Some((dock, id)) = VISITING.take() {
        unsafe {
            let _ = PostMessageW(HWND(dock as *mut _), WM_APP_VISIT, WPARAM(id | if keep { VISIT_KEEP } else { VISIT_LEAVE }), LPARAM(0));
        }
    }
}

/// A widget of the dock or the top bar is being carried away from it.
pub(crate) fn carry(id: WidgetId) {
    if let Some(kind) = crate::widgets::center_kind(id) {
        carried(kind, size_for(kind), None, false);
    }
}

/// A card is being carried outside where it came from. `own`: the window that's still showing it
/// under the mouse (without one, a picture of it is).
pub(crate) fn carry_card(kind: Kind, size: Size, own: Option<HWND>) {
    carried(kind, size, own, true);
}

/// `visits`: it isn't the dock's own, so over the dock it becomes one of its widgets.
fn carried(kind: Kind, size: Size, own: Option<HWND>, visits: bool) {
    with(|d| {
        if d.carry.as_ref().is_none_or(|c| c.kind != kind) {
            if let Some(mut c) = d.carry.take() {
                c.close();
            }
            let (mut facts, mut readers) = (no_facts(), Vec::new());
            read_facts(&mut facts, &mut readers, &d.cfg, &[kind], 0, false);
            d.carry = Some(Carry { kind, size, ghost: None, facts, zones: None, under: own, slot: None, shown: (0, 0), own_card: false });
        }
        let at = cursor();
        let (_, _, s) = screen(at);
        let (w, h) = pixels_of(size, s);
        let style = Style::of(&d.cfg);
        let glass = style.glass;
        let Some(c) = &mut d.carry else { return };
        c.under = own;
        let new = own.is_none() && c.ghost.is_none();
        if own.is_some() {
            if let Some(g) = c.ghost.take() {
                destroy(g);
            }
        } else if new {
            c.ghost = window(WS_EX_TRANSPARENT | WS_EX_TOPMOST);
        }
        // (Near a place it'd line up with, it goes there itself.)
        let (x, y) = magnet(d, kind, size, (at.x - w / 2, at.y - h / 2));
        let Some(c) = &mut d.carry else { return };
        if let Some(g) = c.ghost {
            let room = (SHADOW * s).round() as i32;
            let left = POINT { x, y };
            if new || glass {
                // (Glass shows what's behind it, so it's drawn again wherever it goes.)
                let behind = glass.then(|| (wall(&mut d.walls, at), left));
                if let Ok(px) = d.canvas.picture(w + 2 * room, h + 2 * room, s, room as f32, |pen| card(pen, &c.facts, kind, size, style, behind)) {
                    present(g, &px, w + 2 * room, h + 2 * room, POINT { x: left.x - room, y: left.y - room });
                }
            }
            unsafe {
                let _ = SetWindowPos(g, HWND_TOPMOST, left.x - room, left.y - room, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
            if new {
                show(g);
            }
        }
        let shown = if own.is_some() { (at.x - w / 2, at.y - h / 2) } else { (x, y) };
        areas(d, shown);
        if visits && let Some(g) = d.carry.as_ref().and_then(|c| c.ghost) {
            visit(&d.cfg, kind, g, zone_at(&d.cfg, cursor(), kind));
        }
    });
}

/// Nothing is carried any more.
pub(crate) fn uncarry() {
    end_visit(false);
    with(|d| {
        if let Some(mut c) = d.carry.take() {
            c.close();
        }
    });
}

/// A widget of the dock or the top bar was let go away from it. True if it goes elsewhere.
pub(crate) fn drop_widget(id: WidgetId) -> bool {
    let mut gone = false;
    if let Some(kind) = crate::widgets::center_kind(id) {
        let at = cursor();
        gone = with(|d| zone_at(&d.cfg, at, kind) != Zone::Dock).unwrap_or(false);
        drop_card(kind, size_for(kind));
    }
    uncarry();
    gone
}

/// A card was let go outside the notification center.
pub(super) fn drop_later(kind: Kind, size: Size) -> bool {
    let left = drop_card(kind, size);
    uncarry();
    left
}

/// True if it was let go somewhere else than the notification center.
fn drop_card(kind: Kind, size: Size) -> bool {
    let at = cursor();
    let (_, _, s) = screen(at);
    let (w, h) = pixels_of(size, s);
    let Some(cfg) = with(|d| d.cfg.clone()) else { return false };
    let zone = zone_at(&cfg, at, kind);
    end_visit(zone == Zone::Dock);
    match zone {
        // (Over the dock it came from, or the panel: it stays where it was.)
        Zone::Dock => later(kind, kind.widget().map(|_| Place::Dock), Some(size)),
        Zone::Center => later(kind, Some(Place::Center), Some(size)),
        Zone::Desktop => {
            if let Some((x, y)) = with(|d| landing(d, kind, size, (at.x - w / 2, at.y - h / 2))) {
                DROPPED.set(Some(kind));
                later(kind, Some(Place::Desktop(x, y)), Some(size));
            }
        }
    }
    zone != Zone::Center
}

fn landing(d: &Desk, kind: Kind, size: Size, at: (i32, i32)) -> (i32, i32) {
    let (work, s) = room_at(cursor());
    snap(at, pixels_of(size, s), work, &others(d, kind), (GAP * s) as i32, (20.0 * s) as i32)
}

thread_local! {
    /// What's carried is over the dock or the bar just now: less of it will do to stay there.
    static STAYING: Cell<bool> = const { Cell::new(false) };
    /// Each dock along a screen's foot, and the glass it shows (screen pixels).
    static SHOWN: RefCell<Vec<(isize, RECT)>> = const { RefCell::new(Vec::new()) };
}

/// A dock says where its glass is (None: it isn't along the foot of a screen).
pub(crate) fn dock_shows(dock: HWND, glass: Option<RECT>) {
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|d| d.0 != dock.0 as isize);
        if let Some(r) = glass {
            s.push((dock.0 as isize, r));
        }
    });
}

/// The dock grew or shrank under a card: the outline follows it.
pub(crate) fn dock_resized() {
    with(|d| {
        if let Some(at) = d.carry.as_ref().map(|c| c.shown) {
            areas(d, at);
        }
    });
}

/// The box drawn for the dock at the foot of the screen `mon`: it takes in all the dock shows.
/// The flag: there is a dock there that has said what it shows.
fn dock_box(mon: RECT, s: f32) -> (RECT, bool) {
    let across = (mon.right - mon.left) * 15 / 100;
    let mut b = RECT { left: mon.left + across, top: mon.bottom - (110.0 * s) as i32, right: mon.right - across, bottom: mon.bottom };
    let mut found = false;
    let room = (12.0 * s) as i32;
    SHOWN.with(|all| {
        for (_, r) in all.borrow().iter() {
            let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
            if unsafe { PtInRect(&mon, middle) }.as_bool() {
                found = true;
                b.left = b.left.min(r.left - room).max(mon.left);
                b.right = b.right.max(r.right + room).min(mon.right);
                b.top = b.top.min(r.top - room);
            }
        }
    });
    (b, found)
}

/// Whether enough of a card covers the dock's box to count as on it. `staying`: it already is,
/// so less of it will do (no flicker at the line).
fn covers(card: RECT, dock: RECT, s: f32, staying: bool) -> bool {
    let across = card.right.min(dock.right) - card.left.max(dock.left);
    let deep = card.bottom - dock.top;
    across * 2 >= (card.right - card.left).min(dock.right - dock.left) && deep as f32 >= if staying { 28.0 } else { 55.0 } * s
}

/// The same for the top bar, which runs the screen's whole width: a card pushed up into it, at
/// least half way across the bar's height, is on it. (A card resting under the bar isn't.)
fn covers_bar(card_top: i32, screen_top: i32, s: f32, staying: bool) -> bool {
    (card_top - screen_top) as f32 <= if staying { 40.0 } else { 20.0 } * s
}

/// The glass of the dock at the foot of the screen `mon`, if there is one.
fn dock_glass(mon: RECT) -> Option<RECT> {
    SHOWN.with(|all| all.borrow().iter().map(|d| d.1).find(|r| {
        unsafe { PtInRect(&mon, POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }) }.as_bool()
    }))
}

/// [`zone_at`] the mouse; a desktop card (`own`) is also on the dock when enough of it is.
fn zone_of(cfg: &Config, kind: Kind, size: Size, at: (i32, i32), own: bool) -> Zone {
    let pt = cursor();
    let zone = zone_at(cfg, pt, kind);
    if zone != Zone::Desktop || !own || kind.widget().is_none() {
        return zone;
    }
    let (mon, _, s) = screen(pt);
    let (w, h) = pixels_of(size, s);
    let card = RECT { left: at.0, top: at.1, right: at.0 + w, bottom: at.1 + h };
    // With the bar on, widgets live up there: pushing a card into the bar, or onto the dock,
    // sends it to the bar. (Only the dock's glass counts then, not the wide box round it.)
    let on = if cfg.bar() {
        let staying = STAYING.get();
        // (As high as the box that stands for the dock with the bar off, but only as wide as
        // the dock is.)
        let high = mon.bottom - (110.0 * s) as i32;
        covers_bar(card.top, mon.top, s, staying) || dock_glass(mon).is_some_and(|g| covers(card, RECT { top: g.top.min(high), ..g }, s, staying))
    } else {
        covers(card, dock_box(mon, s).0, s, VISITING.get().is_some())
    };
    if on { Zone::Dock } else { zone }
}

/// The part of each of our docks and top bars that shows (screen pixels). Found by where they
/// are, not by what's under the mouse: the card being carried or the panel may be over them.
fn docks() -> Vec<RECT> {
    let mut all = Vec::new();
    for class in [w!("HarborDockWindow"), w!("HarborDockTopBar")] {
        let mut last = HWND::default();
        while let Ok(hwnd) = unsafe { FindWindowExW(None, last, class, None) } {
            last = hwnd;
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            let (mut window, mut region) = (RECT::default(), RECT::default());
            if pid != std::process::id() || !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { GetWindowRect(hwnd, &mut window) }.is_err() {
                continue;
            }
            if unsafe { GetWindowRgnBox(hwnd, &mut region) }.0 > NULLREGION.0 {
                window = RECT { left: window.left + region.left, top: window.top + region.top, right: window.left + region.right, bottom: window.top + region.bottom };
            }
            all.push(window);
        }
    }
    all
}

/// The docks and bars on the screen `mon`.
fn docks_on(mon: RECT) -> impl Iterator<Item = RECT> {
    docks().into_iter().filter(move |r| {
        let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
        unsafe { PtInRect(&mon, middle) }.as_bool()
    })
}

/// `area` without what the docks and bars cover: a card let go there would lie under them.
fn clear_of(area: RECT, mon: RECT, docks: impl Iterator<Item = RECT>) -> RECT {
    let mut a = area;
    for d in docks {
        if d.right - d.left >= d.bottom - d.top {
            if d.top + d.bottom > mon.top + mon.bottom {
                a.bottom = a.bottom.min(d.top);
            } else {
                a.top = a.top.max(d.bottom);
            }
        } else if d.left + d.right > mon.left + mon.right {
            a.right = a.right.min(d.left);
        } else {
            a.left = a.left.max(d.right);
        }
    }
    a
}

/// A screen's room for cards, and its scale.
fn room_at(at: POINT) -> (RECT, f32) {
    let (mon, work, s) = screen(at);
    (clear_of(work, mon, docks_on(mon)), s)
}

/// Whether the mouse is on the dock, or in the box that's drawn for it at the foot of the screen
/// (which stands taller than the dock).
fn on_dock(cfg: &Config, at: POINT, mon: RECT, s: f32) -> bool {
    let near = (8.0 * s) as i32;
    let (dock, said) = dock_box(mon, s);
    if !cfg.bar() && unsafe { PtInRect(&dock, at) }.as_bool() {
        return true;
    }
    // (While a widget is moved, the dock's window is far taller than its glass.)
    if !cfg.bar() && said {
        return false;
    }
    docks_on(mon).any(|d| unsafe { PtInRect(&RECT { left: d.left - near, top: d.top - near, right: d.right + near, bottom: d.bottom + near }, at) }.as_bool())
}

/// The top bar, the dock, the notification center or the desktop: what's at this point.
fn zone_at(cfg: &Config, at: POINT, kind: Kind) -> Zone {
    let (mon, _, s) = screen(at);
    let bar = cfg.bar() && at.y < mon.top + (34.0 * s) as i32;
    if kind.widget().is_some() && (bar || on_dock(cfg, at, mon, s)) {
        Zone::Dock
    } else if cfg.glass().liquid && (super::open_at().is_some_and(|r| unsafe { PtInRect(&r, at) }.as_bool()) || if crate::lang::rtl() { at.x < mon.left + (60.0 * s) as i32 } else { at.x > mon.right - (60.0 * s) as i32 }) {
        Zone::Center
    } else {
        Zone::Desktop
    }
}

/// Where what's carried is shown: at the mouse, or, close to where it'd come to rest on the
/// desktop, there.
fn magnet(d: &Desk, kind: Kind, size: Size, at: (i32, i32)) -> (i32, i32) {
    if zone_of(&d.cfg, kind, size, at, d.carry.as_ref().is_some_and(|c| c.own_card)) != Zone::Desktop {
        return at;
    }
    let (_, _, s) = screen(cursor());
    let to = landing(d, kind, size, at);
    let near = (20.0 * s) as i32;
    if (to.0 - at.0).abs() <= near && (to.1 - at.1).abs() <= near { to } else { at }
}

/// Shows the places something carried can go, and lights the one it's over.
fn areas(d: &mut Desk, at: (i32, i32)) {
    let Some(carry) = &d.carry else { return };
    let (kind, size) = (carry.kind, carry.size);
    let own = carry.own_card;
    let pt = cursor();
    let zone = zone_of(&d.cfg, kind, size, at, own);
    STAYING.set(zone == Zone::Dock);
    let (mon, _, s) = screen(pt);
    let (dock, _) = dock_box(mon, s);
    if let Some(c) = &mut d.carry {
        c.shown = at;
    }
    let cfg = &d.cfg;
    if d.carry.as_ref().is_some_and(|c| c.zones.as_ref().is_none_or(|z| z.1 != zone || z.2 != mon || z.3 != dock)) {
        let hwnd = d.carry.as_ref().and_then(|c| c.zones.as_ref().map(|z| z.0)).or_else(|| window(WS_EX_TRANSPARENT | WS_EX_TOPMOST));
        let Some(hwnd) = hwnd else { return };
        let (w, h) = (mon.right - mon.left, mon.bottom - mon.top);
        let glass = dock_glass(mon).map(|g| D2D_RECT_F { left: (g.left - mon.left) as f32 / s - 8.0, top: (g.top - mon.top) as f32 / s - 8.0, right: (g.right - mon.left) as f32 / s + 8.0, bottom: h as f32 / s - 4.0 });
        if let Ok(px) = d.canvas.picture(w, h, s, 0.0, |pen| draw_areas(pen, cfg, kind, zone, (w as f32 / s, h as f32 / s), D2D_RECT_F { left: if crate::lang::rtl() { (mon.right - dock.right) as f32 / s } else { (dock.left - mon.left) as f32 / s }, top: (dock.top - mon.top) as f32 / s, right: if crate::lang::rtl() { (mon.right - dock.left) as f32 / s } else { (dock.right - mon.left) as f32 / s }, bottom: h as f32 / s - 4.0 }, glass)) {
            present(hwnd, &px, w, h, POINT { x: mon.left, y: mon.top });
            // (Under the card from the first: over it for even a moment, it would blink.)
            if let Some(u) = d.carry.as_ref().and_then(|c| c.under) {
                unsafe {
                    let _ = SetWindowPos(hwnd, u, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            show(hwnd);
        }
        if let Some(c) = &mut d.carry {
            c.zones = Some((hwnd, zone, mon, dock));
            // What's carried stays over them.
            if let Some(g) = c.ghost {
                unsafe {
                    let _ = SetWindowPos(g, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }
    // Where on the desktop it'd come to rest, outlined when that's somewhere else than it is:
    // under the card itself the outline only makes it look like two.
    // (Headed for the dock, it has no landing place to show.)
    let (w, h) = pixels_of(size, s);
    let toward = kind.widget().is_some() && at.1 + h > dock.top && at.0 < dock.right && at.0 + w > dock.left;
    let spot = (zone == Zone::Desktop && !toward).then(|| landing(d, kind, size, at)).filter(|spot| *spot != at);
    let Some(c) = &mut d.carry else { return };
    match spot {
        Some((x, y)) => {
            if c.slot.is_none() && let Some(hwnd) = window(WS_EX_TRANSPARENT | WS_EX_TOPMOST) {
                let line = |pen: &Pen| -> Result<()> {
                    let r = D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32 / pen.s, bottom: h as f32 / pen.s };
                    let round = if Style::of(&d.cfg).look.is_some() { crate::cards::win::desk::CORNER } else { ROUND };
                    pen.fill(r, round, &pen.brush((1.0, 1.0, 1.0), 0.18)?.cast()?);
                    let edge = crate::gfx::ring(pen.px(r), round * pen.s, 2.0 * pen.s);
                    unsafe { pen.ctx.DrawRoundedRectangle(&edge, &pen.brush((1.0, 1.0, 1.0), 0.8)?, 2.0 * pen.s, None) };
                    Ok(())
                };
                if let Ok(px) = d.canvas.picture(w, h, s, 0.0, line) {
                    present(hwnd, &px, w, h, POINT { x, y });
                    unsafe {
                        let _ = SetWindowPos(hwnd, c.under.unwrap_or(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    }
                    show(hwnd);
                    c.slot = Some((hwnd, x, y));
                }
            }
            if let Some((hwnd, ..)) = c.slot {
                c.slot = Some((hwnd, x, y));
                unsafe {
                    let _ = SetWindowPos(hwnd, c.under.unwrap_or(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        None => {
            if let Some((hwnd, ..)) = c.slot.take() {
                destroy(hwnd);
            }
        }
    }
}

fn draw_areas(pen: &Pen, cfg: &Config, kind: Kind, over: Zone, (w, h): (f32, f32), dock: D2D_RECT_F, glass: Option<D2D_RECT_F>) -> Result<()> {
    let blue = (0.04, 0.52, 1.0);
    let label = |words: &str, x: f32, y: f32, on: bool| -> Result<()> {
        let wide = pen.width(words, 13.0, 600)? + 28.0;
        let l = (x - wide / 2.0).clamp(6.0, (w - wide - 6.0).max(6.0));
        pen.fill(D2D_RECT_F { left: l, top: y, right: l + wide, bottom: y + 30.0 }, 15.0, &pen.brush(if on { blue } else { (0.11, 0.11, 0.12) }, 0.95)?.cast()?);
        pen.text(words, D2D_RECT_F { left: l, top: y, right: l + wide, bottom: y + 30.0 }, 13.0, 600, 0, (1.0, 1.0, 1.0), 1.0)
    };
    let area = |r: D2D_RECT_F, on: bool| -> Result<()> {
        if on {
            pen.fill(r, 16.0, &pen.brush(blue, 0.18)?.cast()?);
        }
        let edge = crate::gfx::ring(pen.px(r), 16.0 * pen.s, 2.0 * pen.s);
        unsafe { pen.ctx.DrawRoundedRectangle(&edge, &pen.brush(if on { blue } else { (1.0, 1.0, 1.0) }, if on { 1.0 } else { 0.45 })?, 2.0 * pen.s, None) };
        Ok(())
    };
    let bar = cfg.bar();
    let center = cfg.glass().liquid;
    if kind.widget().is_some() {
        let (r, at) = if bar {
            (D2D_RECT_F { left: 4.0, top: 3.0, right: w - 4.0, bottom: 34.0 }, 42.0)
        } else {
            (dock, dock.top - 38.0)
        };
        area(r, over == Zone::Dock)?;
        label(if bar { crate::lang::t("Top Bar") } else { crate::lang::t("Dock") }, w / 2.0, at, over == Zone::Dock)?;
        if bar && let Some(glass) = glass {
            area(glass, over == Zone::Dock)?;
            label(crate::lang::t("Top Bar"), (glass.left + glass.right) / 2.0, glass.top - 38.0, over == Zone::Dock)?;
        }
    }
    if center {
        area(D2D_RECT_F { left: w - 60.0, top: 42.0, right: w - 4.0, bottom: h - 56.0 }, over == Zone::Center)?;
        label(crate::lang::t("Notification Center"), w - 90.0, h / 2.0, over == Zone::Center)?;
    }
    label(crate::lang::t("Desktop"), w / 2.0, h / 2.0, over == Zone::Desktop)
}

/// The note that widgets can be moved, once, near the foot of the main screen.
fn hint(d: &mut Desk, cfg: &Config) {
    let any = !d.cards.is_empty() || WidgetId::ALL.into_iter().any(|w| crate::widgets::enabled(cfg, w));
    if cfg.widgets.move_hint_seen || !any {
        if let Some(h) = d.hint.take() {
            destroy(h);
        }
        return;
    }
    if d.hint.is_some() {
        return;
    }
    if let Some(hwnd) = banner(d, crate::lang::t("You can move widgets."), crate::lang::t("Drag one to the desktop, or right-click it.")) {
        unsafe { SetTimer(hwnd, TIMER_HINT, 30_000, None) };
        d.hint = Some(hwnd);
    }
}

/// A short note near the foot of the main screen.
fn banner(d: &mut Desk, title: &str, line: &str) -> Option<HWND> {
    let hwnd = window(WS_EX_TOPMOST)?;
    let (_, work, s) = screen(POINT::default());
    // (Other languages' words are longer.)
    let wide = if line == "Drag one to the desktop, or right-click it." { 360.0 } else { 500.0 };
    let (w, h) = ((wide * s) as i32, (62.0 * s) as i32);
    let words = |pen: &Pen| -> Result<()> {
        pen.fill(D2D_RECT_F { left: 0.0, top: 0.0, right: wide, bottom: 62.0 }, 16.0, &pen.brush((0.04, 0.46, 0.92), 1.0)?.cast()?);
        let white = (1.0, 1.0, 1.0);
        pen.text(title, D2D_RECT_F { left: 16.0, top: 9.0, right: wide - 16.0, bottom: 29.0 }, 13.0, 650, -1, white, 1.0)?;
        pen.text(line, D2D_RECT_F { left: 16.0, top: 31.0, right: wide - 50.0, bottom: 51.0 }, 12.0, 400, -1, white, 0.92)?;
        pen.text("\u{2715}", D2D_RECT_F { left: wide - 34.0, top: 20.0, right: wide - 10.0, bottom: 42.0 }, 13.0, 600, 0, white, 0.9)
    };
    if let Ok(px) = d.canvas.picture(w, h, s, 0.0, words) {
        present(hwnd, &px, w, h, POINT { x: (work.left + work.right - w) / 2, y: work.bottom - h - (150.0 * s) as i32 });
        show(hwnd);
        Some(hwnd)
    } else {
        destroy(hwnd);
        None
    }
}

fn hint_seen() {
    crate::edit_config(|c| c.widgets.move_hint_seen = true);
    if let Some(h) = with(|d| d.hint.take()).flatten() {
        destroy(h);
    }
}

/// A click on a card (at u, v in DIPs): what a click on it in the notification center does.
fn click(hwnd: HWND, u: f32, v: f32) {
    let Some(Some((engine, kind, size, weather_missing, row))) = with(|d| {
        let c = d.cards.iter().find(|c| c.hwnd == hwnd)?;
        let (rows, high) = tile::stock_rows(c.size);
        let row = if c.size == Size::Small { 0 } else { ((v - 17.0) / high).max(0.0) as usize };
        let row = match Style::of(&d.cfg).look {
            Some(look) => crate::cards::win::desk::stock_at(look, c.size, c.facts.quotes.as_ref().map_or(0, Vec::len), v),
            None => (row < rows).then_some(row),
        };
        Some((d.engine.clone(), c.kind, c.size, c.facts.weather.is_err(), row))
    }) else {
        return;
    };
    let act = |f: &dyn Fn(&mut dyn crate::widgets::Widget)| {
        with(|d| {
            if let Some(c) = d.cards.iter_mut().find(|c| c.hwnd == hwnd) {
                for (_, w) in &mut c.readers {
                    f(w.as_mut());
                }
            }
        });
    };
    match kind {
        Kind::Calendar if Config::load().0.widgets.calendar_links.trim().is_empty() => crate::settings::open_calendar(&engine),
        // (With no calendar app on this PC, our own calendar.)
        Kind::Calendar => {
            if !crate::apps::open_calendar_app() && !super::is_open() {
                let (mon, work, s) = screen(POINT::default());
                let top = work.top.max(mon.top);
                let corner = RECT { left: work.right - (130.0 * s) as i32, top, right: work.right - (10.0 * s) as i32, bottom: top + (30.0 * s) as i32 };
                super::toggle(&engine, corner, corner.bottom, corner, 8.0 * s);
            }
        }
        Kind::Clock => crate::status::open("ms-clock:"),
        Kind::Weather if weather_missing => crate::settings::open_widget(&engine, WidgetId::Weather),
        Kind::Stocks => {
            if let Some(i) = row {
                act(&|w| w.picked(100 + i));
            }
        }
        Kind::Music => act(&|w| w.click(tile::music_part(size, u, v))),
        _ => act(&|w| w.click(0)),
    }
}

/// A right-click on a card: its sizes and where else it can go.
fn menu(hwnd: HWND) {
    use crate::menu::Entry;
    const CENTER: usize = 20;
    const DOCK: usize = 21;
    const REMOVE: usize = 22;
    const CITIES: usize = 23;
    let Some(Some((engine, kind, size))) = with(|d| d.cards.iter().find(|c| c.hwnd == hwnd).map(|c| (d.engine.clone(), c.kind, c.size))) else { return };
    let cfg = Config::load().0;
    let mut entries: Vec<Entry> = kind.sizes().iter().enumerate().map(|(i, s)| Entry::tick(i + 1, s.name(), *s == size)).collect();
    entries.push(Entry::Separator);
    if cfg.glass().liquid {
        entries.push(Entry::item(CENTER, crate::lang::t("Move to Notification Center"), None));
    }
    if kind.widget().is_some() {
        entries.push(Entry::item(DOCK, if cfg.bar() { crate::lang::t("Move to Top Bar") } else { crate::lang::t("Move to Dock") }, None));
    }
    entries.push(Entry::item(REMOVE, crate::lang::t("Remove Widget"), None));
    if kind == Kind::Clock {
        entries.extend([Entry::Separator, Entry::item(CITIES, crate::lang::t("Edit Cities\u{2026}"), None)]);
    }
    let p = cursor();
    let anchor = RECT { left: p.x, top: p.y, right: p.x + 1, bottom: p.y + 1 };
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    crate::menu::grow_from(anchor);
    let picked = crate::menu::drop_down(&engine, hwnd, entries, anchor, 190.0);
    order(hwnd);
    let Some((x, y)) = with(|d| d.cards.iter().find(|c| c.hwnd == hwnd).map(|c| c.saved)).flatten() else { return };
    match picked {
        Some(CENTER) => later(kind, Some(Place::Center), Some(size)),
        Some(DOCK) => later(kind, Some(Place::Dock), None),
        Some(REMOVE) => later(kind, None, None),
        Some(CITIES) => crate::settings::open_clock(&engine),
        Some(i) => {
            if let Some(size) = kind.sizes().get(i - 1) {
                // It keeps off the others at its new size.
                let at = with(|d| {
                    let (work, s) = room_at(POINT { x, y });
                    snap((x, y), pixels_of(*size, s), work, &others(d, kind), (GAP * s) as i32, 0)
                });
                if let Some((x, y)) = at {
                    later(kind, Some(Place::Desktop(x, y)), Some(*size));
                }
            }
        }
        None => {}
    }
}

fn hover(hwnd: HWND, here: bool) -> bool {
    with(|d| {
        if let Some(p) = &d.press {
            return p.hwnd == hwnd && p.corner;
        }
        let Some(c) = d.cards.iter_mut().find(|c| c.hwnd == hwnd) else { return false };
        if c.grow.is_some() || c.pull.is_some() {
            return false;
        }
        let next = if here { corner(c.rect(), cursor(), c.s, crate::lang::rtl(), c.kind.sizes()) } else { Corner::Off };
        if next != c.corner {
            c.corner = next;
            c.layers = None;
            c.paint(&d.canvas, &mut d.walls, Style::of(&d.cfg));
            if next != Corner::Off {
                let mut event = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe { let _ = TrackMouseEvent(&mut event); }
            }
        }
        next == Corner::Hot
    }).unwrap_or(false)
}

fn pull_rect(c: &Card, press: &Press, now: POINT) -> RECT {
    pulled(c.rect(), now.x - press.from.x, now.y - press.from.y, crate::lang::rtl(), c.s, c.kind.sizes())
}

// Keep the saved size until the last frame. Then sync sees a card already in place.
fn finish_pull(d: &mut Desk, i: usize, target: Option<(Size, RECT)>) -> Option<(Kind, Place, Size)> {
    let c = &mut d.cards[i];
    let from = c.pull.take().filter(|_| !crate::motion::reduced()).and_then(|p| p.shot(c.s));
    c.layers = None;
    c.corner = Corner::Off;
    let save = target.filter(|(size, _)| *size != c.size).map(|(size, r)| {
        c.slosh.knock((size.dips().0 - c.size.dips().0) * 0.1, 0.0, std::time::Instant::now());
        c.size = size;
        c.at = (r.left, r.top);
        (c.kind, Place::Desktop(r.left, r.top), size)
    });
    c.drawn = None;
    // At rest it may be dark where it was light: it fades into that.
    let to = from.is_some().then(|| c.shot(&d.canvas, &mut d.walls, Style::of(&d.cfg))).flatten();
    if let (Some(from), Some(to)) = (from, to) {
        let frames = crate::frames::FrameClock::new();
        frames.start(c.hwnd, WM_APP_GROW);
        c.grow = Some(Grow { from, to, since: std::time::Instant::now(), frames, away: None });
        c.drawn = Some((c.facts.clone(), String::new(), crate::settings::theme().0));
    } else {
        c.draw(&d.canvas, &mut d.walls, &d.cfg, true);
    }
    c.keep_moving(&d.cfg, true);
    save
}

fn let_go(d: &mut Desk, press: &Press, now: POINT, cancel: bool) -> Option<(Kind, Place, Size)> {
    let i = d.cards.iter().position(|c| c.hwnd == press.hwnd)?;
    let c = &d.cards[i];
    if cancel || c.pull.is_none() {
        return finish_pull(d, i, None);
    }
    let from = pull_rect(c, press, now);
    let size = nearest(c.kind.sizes(), (from.right - from.left, from.bottom - from.top), c.s);
    let mut to = c.rect();
    if size != c.size {
        let (area, s) = room_at(POINT { x: to.left, y: to.top });
        let (w, h) = pixels_of(size, s);
        let x = if crate::lang::rtl() { to.right - w } else { to.left };
        let (left, top) = snap((x, to.top), (w, h), area, &others(d, c.kind), (GAP * s) as i32, 0);
        to = RECT { left, top, right: left + w, bottom: top + h };
    }
    if crate::motion::reduced() || from == to {
        return finish_pull(d, i, Some((size, to)));
    }
    let pull = d.cards[i].pull.as_mut()?;
    let since = (pull.last == Some(from)).then(std::time::Instant::now);
    pull.glide = Some(Glide { from, to, size, since });
    None
}

fn pull_frame(d: &mut Desk, hwnd: HWND, generation: usize) -> Option<(Kind, Place, Size)> {
    let i = d.cards.iter().position(|c| c.hwnd == hwnd)?;
    let c = &mut d.cards[i];
    let pull = c.pull.as_mut()?;
    if !pull.frames.arrived(hwnd, WM_APP_PULL, generation) {
        return None;
    }
    let r = match &mut pull.glide {
        Some(g) => {
            let r = g.frame();
            if r == g.to {
                let target = (g.size, g.to);
                return finish_pull(d, i, Some(target));
            }
            r
        }
        None => pull_rect(c, d.press.as_ref()?, cursor()),
    };
    let mut pull = c.pull.take()?;
    if let Err(e) = pull.draw(&d.canvas, &mut d.walls, c, r) {
        crate::health::log(&format!("a desktop widget couldn't be resized: {}", e.message()));
        return finish_pull(d, i, None);
    }
    c.pull = Some(pull);
    None
}

fn save_pull(save: Option<(Kind, Place, Size)>) {
    if let Some((kind, at, size)) = save {
        later(kind, Some(at), Some(size));
    }
}

fn press(hwnd: HWND) {
    let held = with(|d| {
        let c = d.cards.iter().find(|c| c.hwnd == hwnd)?;
        if c.pull.is_some() || c.grow.as_ref().is_some_and(|g| g.away.is_some()) {
            return None;
        }
        let from = cursor();
        let corner = corner(c.rect(), from, c.s, crate::lang::rtl(), c.kind.sizes()) == Corner::Hot;
        if corner && c.grow.is_some() {
            return None;
        }
        d.press = Some(Press { hwnd, from, at: c.at, moved: false, corner });
        Some(())
    });
    if held.flatten().is_some() {
        set_solid(hwnd, PRESSED);
        unsafe { SetCapture(hwnd) };
        if unsafe { GetCapture() } != hwnd {
            release(hwnd, true);
        }
    }
}

fn moved(hwnd: HWND) {
    let step = with(|d| {
        let p = d.press.as_mut().filter(|p| p.hwnd == hwnd)?;
        if p.corner && p.moved {
            return None;
        }
        let now = cursor();
        let (dx, dy) = (now.x - p.from.x, now.y - p.from.y);
        let i = d.cards.iter().position(|c| c.hwnd == hwnd)?;
        let s = d.cards[i].s;
        if !p.moved && (dx as f32).hypot(dy as f32) < 5.0 * s {
            return None;
        }
        if !p.moved {
            set_solid(hwnd, 255);
        }
        p.moved = true;
        let c = &mut d.cards[i];
        if c.corner != Corner::Off {
            c.corner = Corner::Off;
            c.layers = None;
            if !p.corner {
                c.paint(&d.canvas, &mut d.walls, Style::of(&d.cfg));
            }
        }
        if p.corner {
            match Pull::new(c, &d.canvas, &mut d.walls, Style::of(&d.cfg)) {
                Ok(pull) => {
                    c.pull = Some(pull);
                    c.keep_moving(&d.cfg, true);
                }
                Err(e) => crate::health::log(&format!("a desktop widget couldn't start resizing: {}", e.message())),
            }
            return None;
        }
        let p_at = p.at;
        let (kind, size) = (d.cards[i].kind, d.cards[i].size);
        d.cards[i].grow = None;
        if d.carry.is_none() {
            STAYING.set(false);
            d.carry = Some(Carry { kind, size, ghost: None, facts: no_facts(), zones: None, under: Some(hwnd), slot: None, shown: (0, 0), own_card: true });
            // It lets the mouse through while it's carried, to see what's under it, and comes
            // over everything before the drop areas show.
            unsafe {
                SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as i32);
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        let at = magnet(d, kind, size, (p_at.0 + dx, p_at.1 + dy));
        let was = d.cards[i].at;
        let s = d.cards[i].s;
        d.cards[i].slosh.knock((at.0 - was.0) as f32 / s, (at.1 - was.1) as f32 / s, std::time::Instant::now());
        d.cards[i].at = at;
        d.cards[i].keep_moving(&d.cfg, true);
        areas(d, at);
        let zone = zone_of(&d.cfg, kind, size, at, true);
        visit(&d.cfg, kind, hwnd, zone);
        // Glass shows what's behind it: drawn again as it goes.
        if Style::of(&d.cfg).glass {
            d.cards[i].paint(&d.canvas, &mut d.walls, Style::of(&d.cfg));
        }
        let room = (SHADOW * s).round() as i32;
        Some((at.0 - room, at.1 - room))
    });
    if let Some(Some((x, y))) = step {
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

fn release(hwnd: HWND, cancel: bool) {
    let Some(press) = with(|d| {
        d.press.as_ref().filter(|p| p.hwnd == hwnd)?;
        d.press.take()
    }).flatten() else { return };
    let now = cursor();
    set_solid(hwnd, 255);
    unsafe {
        if !cancel {
            let _ = ReleaseCapture();
        }
    }
    let Some(Some((kind, size, at, s))) = with(|d| d.cards.iter().find(|c| c.hwnd == hwnd).map(|c| (c.kind, c.size, c.at, c.s))) else { return };
    if !press.moved {
        if cancel {
            hover(hwnd, false);
        } else {
            let p = cursor();
            let across = if crate::lang::rtl() { at.0 + pixels_of(size, s).0 - p.x } else { p.x - at.0 };
            click(hwnd, across as f32 / s, (p.y - at.1) as f32 / s);
        }
        return;
    }
    if press.corner {
        if !cancel && let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
            unsafe { SetCursor(arrow) };
        }
        save_pull(with(|d| let_go(d, &press, now, cancel)).flatten());
        return;
    }
    unsafe { SetWindowLongW(hwnd, GWL_EXSTYLE, GetWindowLongW(hwnd, GWL_EXSTYLE) & !(WS_EX_TRANSPARENT.0 as i32)) };
    if cancel {
        with(|d| {
            if let Some(c) = d.cards.iter_mut().find(|c| c.hwnd == hwnd) {
                c.at = press.at;
                c.drawn = None;
            }
        });
        tick(hwnd);
    } else {
        // (Where the card itself is, not where the mouse holds it.)
        let Some(cfg) = with(|d| d.cfg.clone()) else { return };
        let zone = zone_of(&cfg, kind, size, at, true);
        end_visit(zone == Zone::Dock);
        // With the bar on it's seen flying up there, so it doesn't just vanish from over the
        // dock. (It stays on top until it's there.)
        if zone == Zone::Dock && cfg.bar() && fly_to_bar(hwnd, kind, size) {
            uncarry();
            return;
        }
        match zone {
            Zone::Dock => later(kind, Some(Place::Dock), Some(size)),
            Zone::Center => later(kind, Some(Place::Center), Some(size)),
            Zone::Desktop => {
                if let Some((x, y)) = with(|d| landing(d, kind, size, at)) {
                    later(kind, Some(Place::Desktop(x, y)), Some(size));
                }
            }
        }
    }
    uncarry();
    order(hwnd);
}

fn tick(hwnd: HWND) {
    // Windows may still be on their way down when the front one changes, so the first card keeps
    // looking. (It's cheap while a window is in front.)
    if with(|d| d.cards.first().is_some_and(|c| c.hwnd == hwnd)) == Some(true) {
        look();
    }
    with(|d| {
        if d.press.as_ref().is_some_and(|p| p.hwnd == hwnd) {
            return;
        }
        if let Some(c) = d.cards.iter_mut().find(|c| c.hwnd == hwnd) {
            let seen = !c.covered();
            crate::widgets::set_card_seen(hwnd.0 as isize, c.kind.widget(), seen && c.kind.widget().is_some());
            if c.drawn.is_none() || seen {
                c.draw(&d.canvas, &mut d.walls, &d.cfg, false);
            }
            c.keep_moving(&d.cfg, seen);
        }
    });
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // (Its cards only: not the note, or its window for messages to itself.)
    if with(|d| d.cards.iter().any(|c| c.hwnd == hwnd)) == Some(true)
        && let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp)
    {
        return done;
    }
    let hint = with(|d| d.hint == Some(hwnd)).unwrap_or(false);
    if NOTE.get() == Some(hwnd) {
        return match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONUP | WM_TIMER => {
                close_note();
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        };
    }
    match msg {
        WM_APP_FADE => fade_step(hwnd, wp.0),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN if !hint => press(hwnd),
        WM_SETCURSOR if !hint && hover(hwnd, true) => {
            let shape = if crate::lang::rtl() { IDC_SIZENESW } else { IDC_SIZENWSE };
            if let Ok(pointer) = unsafe { LoadCursorW(None, shape) } {
                unsafe { SetCursor(pointer) };
                return LRESULT(1);
            }
        }
        WM_MOUSELEAVE if !hint => { hover(hwnd, false); }
        WM_MOUSEMOVE if !hint => moved(hwnd),
        WM_LBUTTONUP if hint => hint_seen(),
        WM_LBUTTONUP => release(hwnd, false),
        WM_CAPTURECHANGED => release(hwnd, true),
        WM_RBUTTONUP if !hint && !with(|d| d.cards.iter().any(|c| c.hwnd == hwnd && c.pull.is_some())).unwrap_or(false) => {
            hint_seen();
            menu(hwnd);
        }
        WM_TIMER if wp.0 == TIMER_HINT => hint_seen(),
        WM_TIMER if wp.0 == TIMER_ROOM => {
            unsafe {
                let _ = KillTimer(hwnd, TIMER_ROOM);
            }
            look_for_room();
        }
        WM_TIMER if wp.0 == TIMER_LIVELY => {
            with(|d| {
                if let Some(c) = d.cards.iter_mut().find(|c| c.hwnd == hwnd) {
                    c.frame(&d.canvas, &mut d.walls, &d.cfg);
                }
            });
        }
        WM_TIMER => {
            if with(|d| d.home == hwnd).unwrap_or(false) {
                unsafe {
                    let _ = KillTimer(hwnd, TIMER_TICK);
                    let _ = PostMessageW(hwnd, WM_APP_LOOK, WPARAM(0), LPARAM(0));
                }
            } else {
                tick(hwnd);
            }
        }
        WM_APP_PUT => put_pending(),
        WM_APP_PULL => save_pull(with(|d| pull_frame(d, hwnd, wp.0)).flatten()),
        WM_APP_GROW => {
            let arrived = with(|d| {
                let c = d.cards.iter_mut().find(|c| c.hwnd == hwnd)?;
                if !c.grow.as_ref()?.frames.arrived(hwnd, WM_APP_GROW, wp.0) {
                    return None;
                }
                c.step()
            });
            if let Some((kind, size)) = arrived.flatten() {
                later(kind, Some(Place::Dock), Some(size));
            }
        }
        WM_APP_LOOK => look(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

#[test]
fn resize_corner_is_inside_the_face_and_mirrors() {
    let r = RECT { left: -500, top: 20, right: -100, bottom: 420 };
    for rtl in [false, true] {
        let hit = |x, y| corner(r, POINT { x: if rtl { r.left + x } else { r.right - 1 - x }, y: r.bottom - 1 - y }, 1.5, rtl, Kind::Clock.sizes());
        assert_eq!(hit(32, 32), Corner::Hot);
        assert_eq!(hit(33, 0), Corner::Near);
        assert_eq!(hit(0, 33), Corner::Near);
        assert_eq!(hit(399, 0), Corner::Off);
        assert_eq!(hit(-1, 0), Corner::Off);
        assert_eq!(hit(0, -1), Corner::Off);
        assert_eq!(hit(0, 57), Corner::Off);
    }
    assert_eq!(corner(r, POINT { x: -110, y: 410 }, 1.5, false, &[Size::Medium]), Corner::Off);
}

#[test]
fn pull_keeps_the_far_corner_and_gives_only_outside_the_range() {
    let start = RECT { left: -164, top: 0, right: 0, bottom: 164 };
    let sizes = Kind::Weather.sizes();
    assert_eq!(pulled(start, 100, 30, false, 1.0, sizes), RECT { right: 100, bottom: 194, ..start });
    assert_eq!(pulled(start, -100, 30, true, 1.0, sizes), RECT { left: -264, bottom: 194, ..start });
    let band = |n| rubber(n, 164.0, 344.0, GIVE_MOST);
    for i in -1000..1500 {
        let x = i as f32;
        assert!(band(x) <= band(x + 1.0));
        assert!((152.0..=356.0).contains(&band(x)));
        if (164..=344).contains(&i) {
            assert_eq!(band(x), x);
        }
    }
    for edge in [164.0, 344.0] {
        assert!((band(edge + 0.01) - band(edge - 0.01)).abs() < 0.02);
    }
    assert_eq!(rubber(500.0, 164.0, 164.0, GIVE_MOST), 176.0);
}

#[test]
fn layout_fades_follow_both_axes() {
    let weights = |w, h| shares((w, h), 1.0, Kind::Weather.sizes());
    assert_eq!(weights(164, 164), [1.0, 0.0, 0.0]);
    assert_eq!(weights(254, 164), [0.5, 0.5, 0.0]);
    assert_eq!(weights(344, 164), [0.0, 1.0, 0.0]);
    assert_eq!(weights(344, 254), [0.0, 0.5, 0.5]);
    assert_eq!(weights(344, 400), [0.0, 0.0, 1.0]);
    assert_eq!(weights(254, 254), [0.5, 0.0, 0.5]);
    assert_eq!(weights(299, 209), [0.25, 0.5, 0.25]);
    assert_eq!(weights(209, 299), [0.5, 0.0, 0.5]);
    assert_eq!(shares((254, 254), 1.0, &[Size::Small, Size::Large]), [0.5, 0.5, 0.0]);
    assert_eq!(shares((254, 195), 1.0, Kind::Clock.sizes()), [0.5, 0.5, 0.0]);
    // Never two to be read at once, and whole at each size.
    for i in 0..=100 {
        for k in 0..=100 {
            let a = seen(weights(164 + i * 180 / 100, 164 + k * 180 / 100));
            assert!(a.iter().filter(|a| **a > 0.0).count() < 2);
        }
    }
    for (w, h) in [(164, 164), (344, 164), (344, 344)] {
        assert_eq!(seen(weights(w, h)), weights(w, h));
    }
}

#[test]
fn nearest_layout_is_one_the_card_has() {
    use Size::*;
    assert_eq!(nearest(&[Medium], (164, 164), 1.0), Medium);
    assert_eq!(nearest(Kind::Clock.sizes(), (253, 344), 1.0), Small);
    assert_eq!(nearest(Kind::Clock.sizes(), (344, 344), 1.0), Medium);
    let sizes = Kind::Weather.sizes();
    assert_eq!(nearest(sizes, (200, 200), 1.0), Small);
    assert_eq!(nearest(sizes, (688, 507), 2.0), Medium);
    assert_eq!(nearest(sizes, (688, 509), 2.0), Large);
    assert_eq!(nearest(sizes, (250, 320), 1.0), Large);
}

#[test]
fn a_card_lines_up_and_keeps_off_the_others() {
    let area = RECT { left: 0, top: 0, right: 1000, bottom: 700 };
    // Near the screen's edge it lines up with it, a gap in.
    assert_eq!(snap((830, 10), (164, 164), area, &[], 16, 20), (820, 16));
    // Beside another card it lines up with it.
    let one = RECT { left: 820, top: 16, right: 984, bottom: 180 };
    assert_eq!(snap((830, 190), (164, 164), area, &[one], 16, 20), (820, 196));
    // Let go on top of it, it goes beside it instead.
    let got = snap((815, 30), (164, 164), area, &[one], 16, 20);
    assert!(!overlaps(&RECT { left: got.0, top: got.1, right: got.0 + 164, bottom: got.1 + 164 }, &one), "{got:?}");
    // It never leaves the screen.
    assert_eq!(snap((-500, 900), (164, 164), area, &[], 16, 20), (0, 536));
}

#[test]
fn cards_keep_out_from_under_the_dock_and_the_bar() {
    let mon = RECT { left: 0, top: 0, right: 1000, bottom: 700 };
    let dock = RECT { left: 200, top: 620, right: 800, bottom: 700 };
    let bar = RECT { left: 0, top: 0, right: 1000, bottom: 30 };
    let left = RECT { left: 0, top: 100, right: 70, bottom: 600 };
    let got = clear_of(mon, mon, [dock, bar, left].into_iter());
    assert_eq!((got.left, got.top, got.right, got.bottom), (70, 30, 1000, 620));
}

#[test]
fn a_card_changing_size_goes_from_one_picture_to_the_other() {
    let shot = |w: i32, h: i32, v: u8, x: i32| Shot { pixels: vec![v; (w * h * 4) as usize], w, h, at: POINT { x, y: 0 } };
    let (from, to) = (shot(10, 10, 200, 0), shot(30, 20, 100, 40));
    let start = between(&from, &to, 0.0);
    assert!(start.w == 10 && start.h == 10 && start.pixels.iter().all(|p| *p == 200));
    let end = between(&from, &to, 1.0);
    assert!(end.w == 30 && end.h == 20 && end.at.x == 40 && end.pixels.iter().all(|p| *p == 100));
    // Halfway, the frame is halfway and the picture is mostly the new one, with no holes.
    let half = between(&from, &to, 0.5);
    assert!(half.w == 20 && half.h == 15 && half.at.x == 20 && half.pixels.iter().all(|p| (100..130).contains(p)), "{:?}", half.pixels[0]);
}

/// Every card, every size, in every look there is to choose, light and dark, over a picture of a
/// wallpaper: `GRID_DIR` gets one sheet per theme (raw BGRA, its size in its name).
#[test]
#[ignore = "draws pictures to be looked at"]
fn every_desktop_card_in_every_look() {
    use crate::cards::{Ahead, Card as Panel, Ring, Weather};
    use crate::symbols::Symbol;
    use super::cities;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let Ok(dir) = std::env::var("GRID_DIR") else { return };
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let wave = |from: f32, by: f32, step: f32| -> Vec<f32> { (0..60).map(|i| from + by * ((i as f32 * step).sin() + (i as f32 * step * 2.7).sin() * 0.6)).collect() };
    let ahead = |name: &str, code, day, low, high| Ahead { name: name.into(), code, day, low, high, more: vec![] };
    let graph = |symbol, title: &str, value: &str, detail: &str, from| Panel::Graph { symbol, title: title.into(), value: value.into(), room: "100%", detail: detail.into(), points: wave(from, 0.12, 0.4), top: 1.0, shown: 1.0, color: (0.3, 0.6, 1.0) };
    let song = Panel::Song { pic: None, badge: None, title: "Weightless".into(), artist: "Marconi Union".into(), at: Some((0.4, "2:41".into(), "-5:19".into())) };
    let download = |title: &str, detail: &str, full| Panel::Song { pic: None, badge: None, title: title.into(), artist: detail.into(), at: Some((full, String::new(), String::new())) };
    let dial = |title: &str, detail: &str, value: &str, full| Panel::Dial { title: title.into(), detail: detail.into(), value: value.into(), full, pic: None, gone: Some(0.55) };
    let quote = |symbol: &str, name: &str, price: &str, change: &str, up, from| Panel::Quote { symbol: symbol.into(), name: name.into(), price: price.into(), change: change.into(), up, points: wave(from, 0.2, 0.3), before: from };
    let ring = |symbol, name: &str, percent: u32, charging| Ring { symbol, name: name.into(), value: format!("{percent}%"), full: percent as f32 / 100.0, charging, fizzes: false };
    let mut facts = no_facts();
    facts.month = super::shelf::month(2026, 12);
    facts.month.today = Some(26);
    facts.shown = facts.month.clone();
    facts.cities = cities::set(&Config::default().widgets);
    facts.weather = Ok(Weather {
        city: "Amman".into(), temp: "14\u{B0}".into(), word: crate::lang::t("Partly cloudy").into(), range: "H:15\u{B0} L:6\u{B0}".into(), code: 2, day: true,
        hours: ["1 PM", "2 PM", "3 PM", "4 PM", "5 PM"].iter().enumerate().map(|(i, n)| ahead(n, [2, 2, 3, 61, 3][i], i < 4, 12.0, 15.0 - i as f32)).collect(),
        days: [crate::lang::t("Sun"), crate::lang::t("Mon"), crate::lang::t("Tue"), crate::lang::t("Wed"), crate::lang::t("Thu")].iter().enumerate().map(|(i, n)| ahead(n, [1, 61, 3, 0, 2][i], true, 5.0 + i as f32, 13.0 + (i % 3) as f32 * 2.0)).collect(),
        note: None, bare: false, more: vec![], picked: 0,
    });
    facts.quotes = Ok(vec![quote("MSFT", "Microsoft", "486.12", "+1.24%", true, 0.4), quote("AAPL", "Apple", "262.30", "-0.62%", false, 0.6), quote("NVDA", "NVIDIA", "188.05", "+2.10%", true, 0.3), quote("TSLA", "Tesla", "421.90", "-1.85%", false, 0.7), quote("AMZN", "Amazon", "231.44", "+0.31%", true, 0.5), quote("GOOG", "Alphabet", "318.02", "+0.88%", true, 0.45)]);
    facts.rings = Ok(vec![ring(Symbol::Mouse, "MX Master 3S", 78, false), ring(Symbol::Headphones, "WH-1000XM5", 14, false), ring(Symbol::Keyboard, "Keychron K8", 55, true), ring(Symbol::Controller, "Xbox controller", 92, false)]);
    facts.other = vec![
        (Kind::Music, Ok(vec![song])),
        (Kind::Usage, Ok(vec![graph(Symbol::Processor, crate::lang::t("Processor"), "29%", "4.2 GHz", 0.3), graph(Symbol::Memory, crate::lang::t("Memory"), "42%", crate::lang::t("13.4 of 32 GB"), 0.42), graph(Symbol::Graphics, crate::lang::t("Graphics"), "18%", "RTX 4070", 0.2), graph(Symbol::Download, crate::lang::t("Network"), "17 MB/s", crate::lang::t("0.6 MB/s up"), 0.5)])),
        (Kind::Downloads, Ok(vec![download("Hollow Knight: Silksong", "3.1 of 7.8 GB", 0.4), download("Baldur's Gate 3", crate::lang::t("Queued"), 0.0), download(crate::lang::t("Update"), crate::lang::t("1.2 of 1.4 GB"), 0.86)])),
        (Kind::Codex, Ok(vec![dial(crate::lang::t("5 hour limit"), crate::lang::t("Resets in 2 h 10 min"), "34%", 0.34), dial(crate::lang::t("Weekly limit"), crate::lang::t("Resets Monday"), "61%", 0.61)])),
        (Kind::Claude, Ok(vec![dial(crate::lang::t("Current session"), crate::lang::t("Resets in 3 h"), "48%", 0.48), dial(crate::lang::t("All models"), crate::lang::t("Resets Thursday"), "92%", 0.92)])),
    ];
    let canvas = Canvas::new().unwrap();
    let looks = [(Some(WidgetStyle::Board), false), (Some(WidgetStyle::Board), true), (Some(WidgetStyle::Flyouts), false), (Some(WidgetStyle::Flyouts), true), (Some(WidgetStyle::Tiles), false), (Some(WidgetStyle::Tiles), true), (None, false), (None, true)];
    let (column, row) = (164 + 344 + 344 + 4 * 24, 344 + 24);
    let (w, h) = (column * looks.len() as i32, row * Kind::ALL.len() as i32);
    for dark in [false, true] {
        // A wallpaper: a sunset's colours with a few hard edges, to see through the glass.
        let (pw, ph) = (w as u32 / 8, h as u32 / 8);
        let paper = |x: i32, y: i32| -> [u8; 4] {
            let t = y as f32 / h as f32 * 10.0;
            let (band, f) = (t as i32 % 2, t.fract());
            let stripe = if (x + y / 2) % 220 < 40 { 40.0 } else { 0.0 };
            let c = if band == 0 { [190.0 - 80.0 * f, 120.0 + 40.0 * f, 90.0 + 140.0 * f] } else { [110.0 + 80.0 * f, 160.0 - 40.0 * f, 230.0 - 140.0 * f] };
            [(c[0] + stripe) as u8, (c[1] + stripe) as u8, (c[2] + stripe).min(255.0) as u8, 255]
        };
        let blurred: Vec<u8> = (0..ph as i32).flat_map(|y| (0..pw as i32).flat_map(move |x| paper(x * 8, y * 8))).collect();
        let wall = Wall { lens: Default::default(), drawn: Default::default(), screen: RECT { left: 0, top: 0, right: w, bottom: h }, picture: Some(crate::mica::Picture { w: pw, h: ph, pixels: blurred }) };
        let mut sheet: Vec<u8> = (0..h).flat_map(|y| (0..w).flat_map(move |x| paper(x, y))).collect();
        for (c, &(look, glass)) in looks.iter().enumerate() {
            for (r, kind) in Kind::ALL.into_iter().enumerate() {
                let mut x = c as i32 * column + 24;
                for &size in kind.sizes() {
                    let y = r as i32 * row + 12;
                    let (cw, ch) = pixels_of(size, 1.0);
                    let room = SHADOW as i32;
                    let at = POINT { x, y };
                    let pixels = canvas
                        .picture(cw + 2 * room, ch + 2 * room, 1.0, room as f32, |pen| {
                            let pen = Pen { dark, accent: crate::settings::soft_accent(dark), ..*pen };
                            card(&pen, &facts, kind, size, Style { look, glass, moving: Default::default() }, glass.then_some((&wall, at)))
                        })
                        .unwrap();
                    for (py, line) in pixels.chunks_exact((cw + 2 * room) as usize * 4).enumerate() {
                        for (px, p) in line.chunks_exact(4).enumerate() {
                            let (sx, sy) = (x - room + px as i32, y - room + py as i32);
                            if (0..w).contains(&sx) && (0..h).contains(&sy) {
                                let o = ((sy * w + sx) * 4) as usize;
                                for k in 0..3 {
                                    sheet[o + k] = (p[k] as u32 + sheet[o + k] as u32 * (255 - p[3] as u32) / 255).min(255) as u8;
                                }
                            }
                        }
                    }
                    x += cw + 24;
                }
            }
        }
        std::fs::write(format!("{dir}/{}-{w}x{h}.bgra", if dark { "dark" } else { "light" }), sheet).unwrap();
    }
}

#[test]
fn a_card_counts_as_on_the_dock_when_enough_of_it_covers_it() {
    let dock = RECT { left: 300, top: 940, right: 1600, bottom: 1080 };
    let card = |bottom: i32| RECT { left: 100, top: bottom - 400, right: 600, bottom };
    assert!(!covers(card(960), dock, 1.0, false));
    assert!(covers(card(1000), dock, 1.0, false));
    // Once on it, it stays with less, and leaves a little higher.
    assert!(covers(card(970), dock, 1.0, true));
    assert!(!covers(card(960), dock, 1.0, true));
    // Mostly beside the dock doesn't count.
    assert!(!covers(RECT { left: 0, top: 600, right: 450, bottom: 1080 }, dock, 1.0, false));
}

#[test]
fn a_card_pushed_into_the_top_bar_is_on_it_and_one_resting_under_it_isnt() {
    // Resting under the bar: its 30, then the gap the cards keep.
    assert!(!covers_bar(30 + GAP as i32, 0, 1.0, false));
    assert!(covers_bar(20, 0, 1.0, false) && covers_bar(-100, 0, 1.0, false));
    // Once on it, it takes a little more to leave.
    assert!(covers_bar(36, 0, 1.0, true) && !covers_bar(36, 0, 1.0, false));
    // On a screen lower down, at 150%.
    assert!(covers_bar(1100, 1080, 1.5, false) && !covers_bar(1160, 1080, 1.5, false));
}

#[test]
fn a_card_flying_to_the_bar_shrinks_into_it_and_is_gone_at_the_end() {
    let from = Shot { pixels: vec![200; 100 * 80 * 4], w: 100, h: 80, at: POINT { x: 400, y: 700 } };
    let to = RECT { left: 1500, top: 3, right: 1530, bottom: 27 };
    let start = flight(&from, to, 0.0);
    assert_eq!((start.w, start.h, start.at.x, start.at.y, start.pixels[3]), (100, 80, 400, 700, 200));
    let half = flight(&from, to, 0.5);
    assert!(half.w < 100 && half.w > 30 && half.at.y < 700 && half.pixels[3] > 150);
    let end = flight(&from, to, 1.0);
    assert_eq!((end.w, end.h, end.at.x, end.at.y, end.pixels[3]), (30, 24, 1500, 3, 0));
}
