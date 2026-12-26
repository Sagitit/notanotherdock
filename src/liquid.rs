//! Liquid glass: a live, sharp copy of the screen behind the dock, for glass that bends what's
//! behind it the way thick glass does.
//!
//! Windows only hands apps an already-blurred view of what's behind them, which can't be
//! bent convincingly. So with liquid glass on, the dock captures its display itself (Windows'
//! screen capture) and keeps a lightly blurred, more vivid copy of the strip behind it. The
//! glass pieces then show that copy, squeezed near their edges (see `Dock::glass`).
//!
//! The dock window is left out of the capture (it would otherwise see itself), which also
//! leaves it out of screenshots and recordings while liquid glass is on. With "show in
//! recordings" on, nothing is left out, so the glass can't look at the screen: it shows the
//! wallpaper behind it instead, right where it is, and nothing is captured at all.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Posted to the dock window when the screen behind it has changed.
pub const WM_APP_LIQUID: u32 = WM_APP + 40;

/// The copy of the screen behind one pop-up window (a menu, the previews, the calendar…), so
/// its glass is the same liquid glass as the dock's. Drawn from the dock's own screen capture.
pub struct Area {
    hwnd: HWND,
    surface: CompositionDrawingSurface,
    pub visual: SpriteVisual,
    size: std::cell::Cell<(i32, i32)>,
    /// Asked to be drawn (it may not be showing yet: it asks just before it opens).
    wanted: std::cell::Cell<bool>,
}

thread_local! {
    /// The pop-up windows that show liquid glass, by window.
    static AREAS: std::cell::RefCell<std::collections::HashMap<isize, std::rc::Rc<Area>>> = Default::default();
    /// The capture's drawing device (pop-up copies are drawn with it too), once a dock has one.
    static DEVICE: std::cell::RefCell<Option<CompositionGraphicsDevice>> = const { std::cell::RefCell::new(None) };
    /// The same device, for the screen capture.
    static WINRT_DEVICE: std::cell::RefCell<Option<IDirect3DDevice>> = const { std::cell::RefCell::new(None) };
    /// The same device again, to check it still works (see `lost`).
    static D3D_DEVICE: std::cell::RefCell<Option<ID3D11Device>> = const { std::cell::RefCell::new(None) };
    /// "Show in recordings": nothing hides from capture; glass shows the wallpaper.
    static VISIBLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the docks and pop-ups show in screenshots and recordings (`visible`), or hide from
/// them so their glass can copy what's right behind them. Also for the open pop-ups.
fn set_visible(visible: bool) {
    VISIBLE.with(|v| v.set(visible));
    let affinity = if visible { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE };
    AREAS.with(|a| {
        for k in a.borrow().keys() {
            unsafe {
                let _ = SetWindowDisplayAffinity(HWND(*k as *mut _), affinity);
            }
        }
    });
}

/// The screen copy for pop-up window `hwnd`, if a dock is capturing the screen (liquid glass on).
pub fn area(c: &Compositor, hwnd: HWND) -> Option<std::rc::Rc<Area>> {
    if let Some(a) = AREAS.with(|a| a.borrow().get(&(hwnd.0 as isize)).cloned()) {
        return Some(a);
    }
    if FEEDS.with(|f| f.borrow().is_empty()) {
        return None;
    }
    let device = DEVICE.with(|d| d.borrow().clone())?;
    let surface = device
        .CreateDrawingSurface(windows::Foundation::Size { Width: 1.0, Height: 1.0 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
        .ok()?;
    let visual = c.CreateSpriteVisual().ok()?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
    let _ = brush.SetStretch(CompositionStretch::None);
    let _ = brush.SetHorizontalAlignmentRatio(0.0);
    let _ = brush.SetVerticalAlignmentRatio(0.0);
    let _ = visual.SetBrush(&brush);
    unsafe {
        // Like the dock: left out of the capture, or it would see its own glass.
        if !VISIBLE.with(|v| v.get()) {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
    }
    let a = std::rc::Rc::new(Area { hwnd, surface, visual, size: std::cell::Cell::new((1, 1)), wanted: std::cell::Cell::new(true) });
    AREAS.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|k, _| unsafe { IsWindow(HWND(*k as *mut _)) }.as_bool());
        m.insert(hwnd.0 as isize, a.clone());
    });
    refresh();
    Some(a)
}

/// A pop-up moved, resized or opened: redraw the pop-ups' copies from the newest frame (the
/// pop-ups are left out of the capture, so nothing else would tell the dock).
pub fn refresh() {
    AREAS.with(|a| a.borrow().values().for_each(|a| a.wanted.set(true)));
    FEEDS.with(|f| {
        for h in f.borrow().iter().filter_map(|f| f.try_borrow().ok().map(|f| f.hwnd)) {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_APP_LIQUID, WPARAM(0), LPARAM(0));
            }
        }
    });
}

/// Only `hwnd`'s copy is out of date: it moved. (Cheap enough to say at every mouse move;
/// `refresh` would have every pop-up's copy drawn again.)
pub fn moved(hwnd: HWND) {
    let Some(a) = AREAS.with(|a| a.borrow().get(&(hwnd.0 as isize)).cloned()) else { return };
    // (Already asked for and not yet drawn: the dock's been told.)
    if a.wanted.replace(true) {
        return;
    }
    FEEDS.with(|f| {
        for h in f.borrow().iter().filter_map(|f| f.try_borrow().ok().map(|f| f.hwnd)) {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_APP_LIQUID, WPARAM(0), LPARAM(0));
            }
        }
    });
}

type Frame = windows::Graphics::Capture::Direct3D11CaptureFrame;

/// One display's capture, kept apart from its dock: a menu opened from the dock holds the
/// dock busy, and the pop-ups' copies must still be drawn meanwhile.
struct Feed {
    /// The dock window the capture tells about new frames.
    hwnd: isize,
    pool: Direct3D11CaptureFramePool,
    /// A frame is waiting (the capture thread only posts once until it's taken).
    waiting: Arc<AtomicBool>,
    /// The newest frame, kept so a settings change or a pop-up opening shows at once.
    last: Option<Frame>,
    /// The frame pool from before the last pause: `last` still comes from it, so it's closed
    /// once a frame from the new one arrives.
    retired: Option<Direct3D11CaptureFramePool>,
    /// A newer frame than the dock's own copy was drawn from.
    fresh: bool,
    /// Blend the next real change under the dock as a window leaves or returns.
    blend_until: Option<std::time::Instant>,
    /// What's behind each piece of glass, by window (see `Probe`).
    probes: std::collections::HashMap<isize, Probe>,
    /// The display's top-left corner on screen (capture pixels start there).
    origin: POINT,
    /// The display's area on screen.
    monitor: RECT,
    s: f32,
    /// "Show in recordings": the glass shows this instead of what's captured.
    wall: Option<Wall>,
    /// Blur radius (at 100% scaling) and colour boost, from the settings.
    blur: f32,
    vivid: f32,
    /// How liquid glass bends the copy's brightness, to keep words readable.
    tone: Tone,
    /// The blur, colour and tone steps, made at the first draw and kept for the next.
    effects: std::cell::RefCell<Option<Effects>>,
}

struct Effects {
    blur: ID2D1Effect,
    vivid: ID2D1Effect,
    lift: ID2D1Effect,
    shade: ID2D1Effect,
}

/// How bright a picture is, spread over red, green and blue (Direct2D's 5 by 4 colour matrix).
fn luma_matrix() -> [u8; 80] {
    let rows: [[f32; 4]; 5] = [[0.2126, 0.2126, 0.2126, 0.0], [0.7152, 0.7152, 0.7152, 0.0], [0.0722, 0.0722, 0.0722, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0; 4]];
    let mut out = [0u8; 80];
    for (to, v) in out.chunks_exact_mut(4).zip(rows.iter().flatten()) {
        to.copy_from_slice(&v.to_le_bytes());
    }
    out
}

impl Effects {
    fn new(ctx: &ID2D1DeviceContext) -> Result<Effects> {
        unsafe {
            let blur = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            set_u32(&blur, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_BORDER_MODE_HARD.0 as u32)?;
            let vivid = ctx.CreateEffect(&CLSID_D2D1Saturation)?;
            vivid.SetInput(0, &blur.GetOutput()?, true);
            let curve = |from: &ID2D1Effect, table: [f32; 5]| -> Result<ID2D1Effect> {
                let e = ctx.CreateEffect(&CLSID_D2D1TableTransfer)?;
                e.SetInput(0, &from.GetOutput()?, true);
                let table: Vec<u8> = table.iter().flat_map(|v| v.to_le_bytes()).collect();
                for colour in [D2D1_TABLETRANSFER_PROP_RED_TABLE, D2D1_TABLETRANSFER_PROP_GREEN_TABLE, D2D1_TABLETRANSFER_PROP_BLUE_TABLE] {
                    e.SetValue(colour.0 as u32, D2D1_PROPERTY_TYPE_BLOB, &table)?;
                }
                Ok(e)
            };
            let lift = curve(&vivid, lift_table())?;
            // Dark glass: how much each spot is dimmed follows how bright it is as a whole, and
            // red, green and blue are dimmed alike, so colours keep their hue.
            let luma = ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            luma.SetInput(0, &vivid.GetOutput()?, true);
            luma.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &luma_matrix())?;
            let dim = curve(&luma, shade_table())?;
            let shade = ctx.CreateEffect(&CLSID_D2D1ArithmeticComposite)?;
            shade.SetInput(0, &vivid.GetOutput()?, true);
            shade.SetInput(1, &dim.GetOutput()?, true);
            // (Just the two multiplied.)
            let times: Vec<u8> = [1.0f32, 0.0, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
            shade.SetValue(D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &times)?;
            Ok(Effects { blur, vivid, lift, shade })
        }
    }
}

/// The wallpaper of one display, for glass that has to show in recordings.
struct Wall {
    /// Read on a thread of its own, which tells the dock window when it's there.
    read: Arc<std::sync::OnceLock<Option<crate::mica::Picture>>>,
    bitmap: std::cell::RefCell<Option<ID2D1Bitmap1>>,
}

impl Wall {
    fn new(monitor: RECT, hwnd: isize) -> Wall {
        let read = Arc::new(std::sync::OnceLock::new());
        let to = read.clone();
        let _ = std::thread::Builder::new().name("glass wallpaper".into()).spawn(move || unsafe {
            use windows::Win32::System::Com::*;
            let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            // A read can fail for a moment (the wallpaper still being written, a display just
            // back): tried again a few times, further apart, while this `Wall` is still wanted.
            let mut tried = 0;
            let picture = loop {
                match crate::mica::sharp(monitor) {
                    Ok(p) => break Some(p),
                    Err(e) => crate::health::log(&format!("liquid glass couldn't read the wallpaper: {}", e.message())),
                }
                let Some(pause) = retry_pause(tried) else { break None };
                std::thread::sleep(pause);
                if Arc::strong_count(&to) == 1 {
                    break None;
                }
                tried += 1;
            };
            let _ = to.set(picture);
            let _ = PostMessageW(HWND(hwnd as *mut _), WM_APP_LIQUID, WPARAM(0), LPARAM(0));
            if init {
                CoUninitialize();
            }
        });
        Wall { read, bitmap: Default::default() }
    }

    /// The picture, on the graphics card from its first use on.
    fn bitmap(&self, ctx: &ID2D1DeviceContext) -> Result<ID2D1Bitmap1> {
        if let Some(b) = self.bitmap.borrow().as_ref() {
            return Ok(b.clone());
        }
        let p = self.read.get().and_then(|p| p.as_ref()).ok_or_else(|| Error::from(E_FAIL))?;
        let size = D2D_SIZE_U { width: p.w, height: p.h };
        let b = unsafe { ctx.CreateBitmap(size, Some(p.pixels.as_ptr().cast()), p.w * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))? };
        *self.bitmap.borrow_mut() = Some(b.clone());
        Ok(b)
    }
}

/// How long to wait before reading the wallpaper again after `tried` + 1 failures; `None`:
/// enough (the next wallpaper change reads it anyway).
fn retry_pause(tried: usize) -> Option<std::time::Duration> {
    [1, 4, 15].get(tried).map(|&s| std::time::Duration::from_secs(s))
}

/// The curve that keeps dark words readable on light liquid glass: what's dark behind the glass
/// is raised by up to `LIFT`, what's light is left alone, so the glass stays clear.
fn lift_table() -> [f32; 5] {
    [0.0, 0.25, 0.5, 0.75, 1.0].map(|x: f32| x + LIFT * (1.0 - x) * (1.0 - x))
}

const LIFT: f32 = 0.18;

/// Its twin for dark liquid glass: how much of itself each spot keeps, by its brightness. Only
/// what's very bright is dimmed (white by `SHADE`), so white words stay readable over a pale
/// background and everything else shows as clear as it is.
fn shade_table() -> [f32; 5] {
    [1.0, 1.0, 1.0, 1.0 - SHADE * 0.3, 1.0 - SHADE]
}

const SHADE: f32 = 0.24;

const LIVELY: f32 = 1.12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    /// The other looks' steady blur: as it is.
    Plain,
    /// Light liquid glass (see `lift_table`).
    Lift,
    /// Dark liquid glass (see `shade_table`).
    Shade,
}

/// Menus and panels hold words, so their glass is frostier than the dock's: this much more blur.
const POPUP_FROST: f32 = 2.4;

/// The part of window rectangle `window` (screen pixels) that shows, given the bounds of its
/// window region (window pixels), with `pad` pixels round it.
fn shown_part(window: RECT, region: RECT, pad: i32) -> RECT {
    RECT {
        left: (window.left + region.left - pad).max(window.left),
        top: (window.top + region.top - pad).max(window.top),
        right: (window.left + region.right + pad).min(window.right),
        bottom: (window.top + region.bottom + pad).min(window.bottom),
    }
}

/// A dock window on screen, and the part of it its region lets show: the only part its glass
/// needs a copy of.
fn dock_rects(hwnd: HWND, s: f32) -> Option<(RECT, RECT)> {
    let (mut window, mut region) = (RECT::default(), RECT::default());
    unsafe { GetWindowRect(hwnd, &mut window) }.ok()?;
    // (No region, or an empty one: the whole window.)
    let shown = if unsafe { GetWindowRgnBox(hwnd, &mut region) }.0 > NULLREGION.0 { shown_part(window, region, (24.0 * s).ceil() as i32) } else { window };
    Some((window, shown))
}

fn holds(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

/// How often the glass looks for something new behind it, at most. The compositor redraws every
/// bent layer for each new picture, so following a 240 Hz screen would cost four times as much.
const PACE: std::time::Duration = std::time::Duration::from_millis(15);

// Even excluded windows can cause dirty frames. Bound the cost of checking them
// (and of painting if Windows won't exclude the effect window).
// Keep the first sample on time, including after auto-hide, and leave pop-ups alone.
fn probe_interval(dock: bool, seen: bool, pouring: impl FnOnce() -> bool) -> std::time::Duration {
    if dock && seen && pouring() { PACE * 2 } else { PACE }
}

#[test]
fn only_the_live_background_of_the_pouring_dock_slows_down() {
    assert_eq!(probe_interval(true, true, || true), PACE * 2);
    assert_eq!(probe_interval(true, false, || true), PACE);
    assert_eq!(probe_interval(false, true, || true), PACE);
    assert_eq!(probe_interval(true, true, || false), PACE);
}

const TIMER_PROBE: usize = 0x4C51;
/// Compared at an eighth of the size (three halvings), averaged by the graphics card.
const SHRINK: u32 = 3;

/// Tells whether the picture behind one piece of glass really changed. Windows also hands over a
/// frame when only the glass itself was redrawn, though it's left out of the picture: drawing the
/// glass for that would bring on the next one, without end. The graphics card shrinks what's
/// behind, and the small copy is read once it's ready, so nothing ever waits for the card.
#[derive(Default)]
struct Probe {
    /// The part of the display behind this piece (display pixels, clipped to it).
    area: RECT,
    /// The full-size copy (it halves itself) and the small one that can be read.
    copies: Option<(ID3D11Texture2D, ID3D11ShaderResourceView, ID3D11Texture2D)>,
    seen: Vec<u8>,
    /// The small copy is on its way, since then.
    asked: Option<std::time::Instant>,
    last: Option<std::time::Instant>,
    /// Something may have changed since the last look.
    due: bool,
}

impl Probe {
    fn small(&self) -> (usize, usize) {
        let side = |v: i32| ((v as u32 >> SHRINK).max(1)) as usize;
        (side(self.area.right - self.area.left), side(self.area.bottom - self.area.top))
    }

    /// Starts a look at `screen`.
    fn ask(&mut self, device: &ID3D11Device, screen: &ID3D11Texture2D) -> Result<()> {
        let (w, h) = ((self.area.right - self.area.left) as u32, (self.area.bottom - self.area.top) as u32);
        unsafe {
            if self.copies.is_none() {
                let texture = |desc: D3D11_TEXTURE2D_DESC| -> Result<ID3D11Texture2D> {
                    let mut t = None;
                    device.CreateTexture2D(&desc, None, Some(&mut t))?;
                    t.ok_or_else(|| Error::from(E_FAIL))
                };
                let base = D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    // Only down to the size compared: smaller ones would be made for nothing.
                    MipLevels: SHRINK.min(w.max(h).ilog2()) + 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                };
                let full = texture(base)?;
                let (sw, sh) = self.small();
                let small = texture(D3D11_TEXTURE2D_DESC { Width: sw as u32, Height: sh as u32, MipLevels: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..base })?;
                let mut view = None;
                device.CreateShaderResourceView(&full, None, Some(&mut view))?;
                self.copies = Some((full, view.ok_or_else(|| Error::from(E_FAIL))?, small));
            }
            let Some((full, view, small)) = &self.copies else { return Ok(()) };
            let ctx = device.GetImmediateContext()?;
            let a = &self.area;
            let part = D3D11_BOX { left: a.left as u32, top: a.top as u32, front: 0, right: a.right as u32, bottom: a.bottom as u32, back: 1 };
            ctx.CopySubresourceRegion(full, 0, 0, 0, 0, screen, 0, Some(&part));
            ctx.GenerateMips(view);
            ctx.CopySubresourceRegion(small, 0, 0, 0, 0, full, SHRINK.min(w.max(h).ilog2()), None);
            ctx.Flush();
        }
        self.asked = Some(std::time::Instant::now());
        self.last = self.asked;
        self.due = false;
        Ok(())
    }

    /// What the look found: whether the picture differs from the one before, or `None` while
    /// the graphics card is still at it.
    fn answer(&mut self, device: &ID3D11Device) -> Option<bool> {
        let asked = self.asked?;
        let (w, h) = self.small();
        let read = (|| -> Result<Vec<u8>> {
            let Some((_, _, small)) = &self.copies else { return Err(Error::from(E_FAIL)) };
            unsafe {
                let ctx = device.GetImmediateContext()?;
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(small, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut map))?;
                let mut now = Vec::with_capacity(w * h * 4);
                for y in 0..h {
                    now.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), w * 4));
                }
                ctx.Unmap(small, 0);
                Ok(now)
            }
        })();
        match read {
            Ok(now) => {
                self.asked = None;
                let differs = self.seen != now;
                self.seen = now;
                Some(differs)
            }
            Err(e) if e.code() == windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING && asked.elapsed().as_millis() < 500 => None,
            Err(_) => {
                self.asked = None;
                self.copies = None;
                Some(true)
            }
        }
    }
}

impl Feed {
    /// There's something to draw the glass from.
    fn ready(&self) -> bool {
        match &self.wall {
            Some(w) => w.read.get().is_some_and(|p| p.is_some()),
            None => self.last.is_some(),
        }
    }

    /// The pieces of glass on this display, and the part of it each one shows (display pixels).
    fn pieces(&self) -> Vec<(isize, RECT)> {
        // The blur draws in what's just outside.
        let soft = |frost: f32| (self.blur * frost * self.s * 3.0).ceil() as i32 + 1;
        let popup = if self.tone == Tone::Plain { 1.0 } else { POPUP_FROST };
        let m = self.monitor;
        let display = RECT { left: 0, top: 0, right: m.right - m.left, bottom: m.bottom - m.top };
        let part = |hwnd: isize, wr: RECT, soft: i32| {
            let size = (wr.right - wr.left, wr.bottom - wr.top);
            let (x, y) = (wr.left - self.origin.x, wr.top - self.origin.y);
            let r = RECT { left: x - soft, top: y - soft, right: x + size.0 + soft, bottom: y + size.1 + soft };
            overlap(&r, &display).then(|| (hwnd, RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(display.right), bottom: r.bottom.min(display.bottom) }))
        };
        let mut all: Vec<_> = dock_rects(HWND(self.hwnd as *mut _), self.s).and_then(|(_, shown)| part(self.hwnd, shown, soft(1.0))).into_iter().collect();
        AREAS.with(|a| {
            let a = a.borrow();
            all.extend(a.values().filter(|a| unsafe { IsWindowVisible(a.hwnd) }.as_bool()).filter_map(|a| {
                let mut wr = RECT::default();
                unsafe { GetWindowRect(a.hwnd, &mut wr) }.ok()?;
                part(a.hwnd.0 as isize, wr, soft(popup))
            }));
        });
        all
    }

    /// Marks the pieces `frame` may have changed something behind. (All of them before Windows 11
    /// 24H2: older Windows doesn't say what changed.)
    fn touched(&mut self, frame: &Frame) {
        let changed = frame.DirtyRegions().map(|d| d.into_iter().map(|c| RECT { left: c.X, top: c.Y, right: c.X + c.Width, bottom: c.Y + c.Height }).collect::<Vec<_>>());
        for p in self.probes.values_mut() {
            p.due |= changed.as_ref().map_or(true, |c| c.iter().any(|c| overlap(c, &p.area)));
        }
    }

    /// Looks behind the glass: which pieces (by window) show something out of date now.
    fn probe(&mut self) -> Vec<isize> {
        let pieces = self.pieces();
        self.probes.retain(|h, _| pieces.iter().any(|(p, _)| p == h));
        let Some(device) = D3D_DEVICE.with(|d| d.borrow().clone()) else { return Vec::new() };
        let screen = self.last.as_ref().and_then(|f| {
            let access: IDirect3DDxgiInterfaceAccess = f.Surface().ok()?.cast().ok()?;
            unsafe { access.GetInterface::<ID3D11Texture2D>() }.ok()
        });
        let mut changed = Vec::new();
        let mut waiting = false;
        for (hwnd, area) in pieces {
            let p = self.probes.entry(hwnd).or_default();
            if p.area != area {
                // Moved, resized or new: drawn at once, and compared from there on.
                if (p.area.right - p.area.left, p.area.bottom - p.area.top) != (area.right - area.left, area.bottom - area.top) {
                    p.copies = None;
                }
                *p = Probe { area, copies: p.copies.take(), last: p.last, due: true, ..Default::default() };
                changed.push(hwnd);
            }
            if self.wall.is_some() {
                // The wallpaper stays as it is.
                p.due = false;
                continue;
            }
            let first = p.seen.is_empty();
            if p.answer(&device) == Some(true) && !first {
                changed.push(hwnd);
            }
            // A deferred change stays due. The timer below drains it even if the last
            // capture was the final frame of the animation.
            let interval = || probe_interval(hwnd == self.hwnd, !p.seen.is_empty(), || crate::dock::pour::playing(hwnd));
            if p.due && p.asked.is_none() && p.last.is_none_or(|l| l.elapsed() >= interval())
                && let Some(screen) = &screen && p.ask(&device, screen).is_err()
            {
                p.copies = None;
                p.due = false;
                changed.push(hwnd);
            }
            waiting |= p.asked.is_some() || p.due;
        }
        if waiting && self.last.is_some() {
            // Back for the answer.
            unsafe { SetTimer(HWND(self.hwnd as *mut _), TIMER_PROBE, 10, Some(probe_again)) };
        }
        changed
    }
}

unsafe extern "system" fn probe_again(hwnd: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(hwnd, id);
        let _ = PostMessageW(hwnd, WM_APP_LIQUID, WPARAM(0), LPARAM(0));
    }
}

fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

thread_local! {
    static FEEDS: std::cell::RefCell<Vec<std::rc::Rc<std::cell::RefCell<Feed>>>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn sees_lamp(monitor: RECT, wallpaper: bool, area: RECT) -> bool {
    !wallpaper && overlap(&area, &monitor)
}

fn take_blend(until: &mut Option<std::time::Instant>, fresh: bool, now: std::time::Instant) -> bool {
    fresh && until.take().is_some_and(|end| now < end)
}

/// How long the glass takes from one picture to the next as a window leaves (see `Liquid::blend`).
const BLEND_MS: u32 = 90;

/// Is the picture from before a transition begun at `since` still on the screen? (A few frames more
/// than it takes: it starts with the next frame, not at once.)
fn still_fading(since: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    since.is_some_and(|at| now.duration_since(at).as_millis() < BLEND_MS as u128 + 50)
}

#[test]
fn a_picture_fading_out_is_not_painted_over() {
    let t0 = std::time::Instant::now();
    let at = |ms| t0 + std::time::Duration::from_millis(ms);
    assert!(!still_fading(None, t0));
    assert!(still_fading(Some(t0), t0) && still_fading(Some(t0), at(BLEND_MS as u64)));
    assert!(!still_fading(Some(t0), at(200)));
}

#[test]
fn only_live_glass_on_the_effects_display_blends_once() {
    let screen = RECT { left: -2560, top: 0, right: 0, bottom: 1440 };
    let area = RECT { left: -80, top: 20, right: 800, bottom: 1440 };
    assert!(sees_lamp(screen, false, area));
    assert!(!sees_lamp(screen, true, area));
    assert!(!sees_lamp(screen, false, RECT { left: 0, ..area }));
    let now = std::time::Instant::now();
    let mut until = Some(now + PACE);
    assert!(!take_blend(&mut until, false, now));
    assert!(take_blend(&mut until, true, now));
    assert!(!take_blend(&mut until, true, now));
    assert!(!take_blend(&mut Some(now), true, now + PACE));
}

/// The sharp funnel already has its own layer above the glass. Keep the moving
/// window out of the live copy, just like the dock. Recheck before showing a
/// reused window: the look, recording setting or display may have changed.
pub(crate) fn lamp(hwnd: HWND, area: RECT, genie: bool, moving_ms: u32) {
    let mut exclude = false;
    if genie {
        FEEDS.with(|feeds| {
            for feed in feeds.borrow().iter() {
                let Ok(mut f) = feed.try_borrow_mut() else { continue };
                if sees_lamp(f.monitor, f.wall.is_some(), area) {
                    exclude = true;
                    if moving_ms > 0 {
                        f.blend_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(moving_ms as u64 + 150));
                    }
                }
            }
        });
    }
    let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe {
        let mut current = 0;
        if (GetWindowDisplayAffinity(hwnd, &mut current).is_err() || current != affinity.0)
            && SetWindowDisplayAffinity(hwnd, affinity).is_err() && exclude {
            crate::minanim::log("Liquid: couldn't exclude the genie from capture");
        }
    }
}

/// The capture for dock window `hwnd` has a new frame (or a pop-up asked for its copy): take
/// it and draw the pop-ups' copies. The dock draws its own copy after, when it's free.
pub fn on_message(hwnd: HWND) {
    let Some(feed) = FEEDS.with(|f| f.borrow().iter().find(|f| f.borrow().hwnd == hwnd.0 as isize).cloned()) else { return };
    let Ok(mut f) = feed.try_borrow_mut() else { return };
    f.waiting.store(false, Ordering::Release);
    while let Ok(frame) = f.pool.TryGetNextFrame() {
        // The first one after a start or a pause: all of the glass needs it.
        if f.last.is_none() || f.retired.is_some() {
            f.probes.clear();
        }
        f.touched(&frame);
        f.last = Some(frame);
        // The kept frame now comes from the current pool: the one from before the pause can go.
        if let Some(old) = f.retired.take() {
            let _ = old.Close();
        }
    }
    if !f.ready() {
        // (The wallpaper is still being read, or the first frame isn't here.)
        return;
    }
    let changed = f.probe();
    let dock = f.hwnd;
    f.fresh |= f.ready() && changed.contains(&dock);
    if !changed.is_empty() || AREAS.with(|a| a.borrow().values().any(|a| a.wanted.get())) {
        let _ = draw_areas(&f, &changed);
    }
}

pub struct Liquid {
    ready: bool,
    initial_blur: std::cell::RefCell<Vec<SpriteVisual>>,
    hwnd: HWND,
    feed: std::rc::Rc<std::cell::RefCell<Feed>>,
    pool: Direct3D11CaptureFramePool,
    /// The display being captured, and the capture while it runs (paused while nobody sees
    /// the glass: see `set_paused`).
    item: GraphicsCaptureItem,
    /// The capture's graphics device (a fresh frame pool is made on it for each restart).
    winrt: IDirect3DDevice,
    session: Option<GraphicsCaptureSession>,
    /// Capture has just started again: the copy still shows the screen from before the pause
    /// until the first new frame is drawn.
    stale: bool,
    token: windows::Foundation::EventRegistrationToken,
    surface: CompositionDrawingSurface,
    /// Reuse the previous picture for the next transition instead of allocating
    /// a dock-wide surface for every minimize.
    previous: Option<(CompositionDrawingSurface, SpriteVisual)>,
    /// When the last transition started: `previous` shows until it has faded out.
    blended: Option<std::time::Instant>,
    /// The copy, laid out like the dock window (not shown itself: the glass pieces take their
    /// parts of it).
    pub visual: SpriteVisual,
    size: std::cell::Cell<(i32, i32)>,
    /// The part of the dock window (screen pixels) the copy was last drawn for; `None` until
    /// the whole surface has been drawn once at its size.
    drawn: std::cell::Cell<Option<RECT>>,
    /// Made with "show in recordings" on (the dock shows in screenshots).
    pub visible: bool,
    device: CompositionGraphicsDevice,
}

fn copy_surface(c: &Compositor, device: &CompositionGraphicsDevice, size: (i32, i32)) -> Result<(CompositionDrawingSurface, CompositionSurfaceBrush)> {
    let surface = device.CreateDrawingSurface(
        windows::Foundation::Size { Width: size.0 as f32, Height: size.1 as f32 },
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        DirectXAlphaMode::Premultiplied,
    )?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    Ok((surface, brush))
}

impl Liquid {
    /// With `visible` ("show in recordings"), the dock stays in screenshots and its glass shows
    /// the wallpaper.
    pub fn new(c: &Compositor, hwnd: HWND, s: f32, visible: bool) -> Result<Liquid> {
        unsafe {
            // One graphics device for every dock's capture and every pop-up's copy: a pop-up on
            // another display draws from that display's frames, which must be on its device.
            let shared = DEVICE.with(|d| d.borrow().clone()).zip(WINRT_DEVICE.with(|d| d.borrow().clone())).filter(|_| lost().is_none());
            let (device, winrt_device) = match shared {
                Some(shared) => shared,
                None => {
                    // The capture needs a real graphics card (the dock itself draws in software).
                    let mut d3d = None;
                    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
                    let d3d: ID3D11Device = d3d.ok_or_else(|| Error::from(E_FAIL))?;
                    // The capture runs on its own thread.
                    if let Ok(mt) = d3d.cast::<ID3D11Multithread>() {
                        let _ = mt.SetMultithreadProtected(true);
                    }
                    let dxgi: IDXGIDevice = d3d.cast()?;
                    let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
                    let d2d = factory.CreateDevice(&dxgi)?;
                    let device = c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;
                    let winrt_device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
                    DEVICE.with(|d| *d.borrow_mut() = Some(device.clone()));
                    WINRT_DEVICE.with(|d| *d.borrow_mut() = Some(winrt_device.clone()));
                    D3D_DEVICE.with(|d| *d.borrow_mut() = Some(d3d.clone()));
                    (device, winrt_device)
                }
            };

            // HARBOR_LIQUID_TEST=1 (for checking the look in screenshots) does the same as
            // "show in recordings".
            let shown = visible || std::env::var("HARBOR_LIQUID_TEST").is_ok_and(|v| v == "1");
            set_visible(shown);
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            // Otherwise the dock is left out of the capture: it would see its own glass.
            SetWindowDisplayAffinity(hwnd, if shown { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE })?;
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(monitor, &mut mi).ok()?;
            let item: GraphicsCaptureItem = factory_interop()?.CreateForMonitor(monitor)?;
            let mut wr = RECT::default();
            GetWindowRect(hwnd, &mut wr)?;
            let size = ((wr.right - wr.left).max(1), (wr.bottom - wr.top).max(1));
            let (surface, brush) = copy_surface(c, &device, size)?;
            let visual = c.CreateSpriteVisual()?;
            visual.SetBrush(&brush)?;
            visual.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            // The capture last: nothing after it can fail and leave it open.
            let waiting = Arc::new(AtomicBool::new(false));
            let (pool, token) = open_pool(&winrt_device, &item, &waiting, hwnd.0 as isize)?;
            let session = match (!shown).then(|| start_session(&pool, &item)).transpose() {
                Ok(s) => s,
                Err(e) => {
                    let _ = pool.RemoveFrameArrived(token);
                    let _ = pool.Close();
                    return Err(e);
                }
            };
            let feed = std::rc::Rc::new(std::cell::RefCell::new(Feed {
                hwnd: hwnd.0 as isize,
                pool: pool.clone(),
                waiting,
                last: None,
                retired: None,
                fresh: false,
                blend_until: None,
                probes: Default::default(),
                origin: POINT { x: mi.rcMonitor.left, y: mi.rcMonitor.top },
                monitor: mi.rcMonitor,
                wall: shown.then(|| Wall::new(mi.rcMonitor, hwnd.0 as isize)),
                s,
                blur: 1.6,
                vivid: 1.45,
                tone: Tone::Plain,
                effects: Default::default(),
            }));
            FEEDS.with(|f| f.borrow_mut().push(feed.clone()));
            Ok(Liquid { ready: false, initial_blur: Default::default(), hwnd, feed, pool, item, winrt: winrt_device, session, stale: false, token, surface, previous: None, blended: None, visual, size: std::cell::Cell::new(size), drawn: Default::default(), visible, device })
        }
    }

    /// Keep Windows blur visible until the first successful capture draw.
    pub fn pending_first_frame(&self) -> bool { !self.ready }

    pub fn hold_blur(&self, blur: SpriteVisual) {
        self.initial_blur.borrow_mut().push(blur);
    }

    /// Stops copying the screen while nobody sees the glass (the dock tucked away or hidden for
    /// a full-screen app, and no pop-up showing liquid glass), and starts again for its return.
    /// The newest frame is kept, so the glass has a picture straight away.
    pub fn set_paused(&mut self, paused: bool) {
        if self.feed.try_borrow().map_or(true, |f| f.wall.is_some()) {
            return;
        }
        if paused {
            if let Some(s) = self.session.take() {
                let _ = s.Close();
            }
        } else if self.session.is_none() {
            // A frame pool takes one capture session only: the next one needs a fresh pool.
            self.session = self
                .reopen()
                .inspect_err(|e| crate::health::log(&format!("liquid glass: copying the screen couldn't start again: {}", e.message())))
                .ok();
            // Until a new frame is drawn (if capture couldn't start again, none comes, and a
            // return waits out its short limit).
            self.stale = true;
        }
    }

    /// A new frame pool and capture session in place of the paused ones. The old pool is kept
    /// until a frame from the new one arrives: the newest frame, still in use, comes from it.
    fn reopen(&mut self) -> Result<GraphicsCaptureSession> {
        let feed = self.feed.clone();
        let mut f = feed.try_borrow_mut().map_err(|_| Error::from(E_FAIL))?;
        let (pool, token) = open_pool(&self.winrt, &self.item, &f.waiting, self.hwnd.0 as isize)?;
        let session = match start_session(&pool, &self.item) {
            Ok(s) => s,
            Err(e) => {
                let _ = pool.RemoveFrameArrived(token);
                let _ = pool.Close();
                return Err(e);
            }
        };
        let _ = self.pool.RemoveFrameArrived(self.token);
        let old = std::mem::replace(&mut self.pool, pool.clone());
        self.token = token;
        f.pool = pool;
        if f.retired.is_some() {
            // The kept frame still comes from the pool retired before: the one just replaced
            // gave none, so it can go now.
            let _ = old.Close();
        } else {
            f.retired = Some(old);
        }
        // The kept frame is from before the pause: not a new picture for the dock.
        f.fresh = false;
        // A frame the old pool announced is gone with it: let the new pool announce its own.
        f.waiting.store(false, Ordering::Release);
        Ok(session)
    }

    /// The wallpaper changed: glass that shows it (see `Wall`) reads it again.
    pub fn wallpaper_changed(&self) {
        if let Ok(mut f) = self.feed.try_borrow_mut() && f.wall.is_some() {
            f.wall = Some(Wall::new(f.monitor, f.hwnd));
            // (All of the glass is drawn again once it's there.)
            f.probes.clear();
        }
    }

    /// Still showing the screen from before a pause (no new frame drawn since it ended).
    pub fn stale(&self) -> bool {
        self.stale
    }

    /// The blur and colour boost from the settings.
    pub fn set_look(&self, blur: f32, vivid: f32, tone: Tone) {
        if let Ok(mut f) = self.feed.try_borrow_mut() {
            f.blur = blur;
            f.vivid = vivid;
            f.tone = tone;
        }
    }

    /// The dock window's region changed: the copy is drawn again for what shows now, straight
    /// away. (What's outside isn't watched, so it can't be trusted when it shows again.)
    pub fn cover(&self) {
        if !self.ready {
            return;
        }
        let Ok(f) = self.feed.try_borrow() else { return };
        let changed = dock_rects(self.hwnd, f.s).is_some_and(|(_, shown)| self.drawn.get() != Some(shown));
        if changed && f.ready() {
            let _ = self.draw(&f);
        }
    }

    /// The screen behind the dock changed: redraw the copy from the newest frame.
    pub fn on_frame(&mut self, skip: bool) {
        let fresh = self.feed.try_borrow().map(|f| f.fresh).unwrap_or(false);
        // Only a picture really drawn ends the wait for a current one.
        if fresh && !skip && self.redraw() {
            self.stale = false;
        }
    }

    /// Draws the copy again from the newest frame (after a settings change). True if it drew.
    pub fn redraw(&mut self) -> bool {
        let feed = self.feed.clone();
        let Ok(mut f) = feed.try_borrow_mut() else { return false };
        let fresh = std::mem::take(&mut f.fresh);
        let blend = take_blend(&mut f.blend_until, fresh, std::time::Instant::now());
        if blend && self.ready && !self.stale && f.ready() && self.blend(&f).is_ok() {
            return true;
        }
        match f.ready() {
            true if self.draw(&f).is_ok() => {
                if !self.ready {
                    self.ready = true;
                    for blur in self.initial_blur.get_mut().drain(..) {
                        if let Ok(parent) = blur.Parent() {
                            let _ = parent.Children().and_then(|children| children.Remove(&blur));
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The real window can disappear from the capture in one frame. Keep the
    /// previous brush over the new one briefly. All lenses share this transition,
    /// and later updates keep drawing into the new surface while it plays.
    fn blend(&mut self, f: &Feed) -> Result<()> {
        let (wr, shown) = dock_rects(self.hwnd, f.s).ok_or_else(|| Error::from(E_FAIL))?;
        let size = (wr.right - wr.left, wr.bottom - wr.top);
        // (During a transition the spare surface is still on the screen, fading out: the new
        // picture goes straight into the one coming in.)
        if self.size.get() != size || self.drawn.get().is_none_or(|old| !holds(&old, &shown)) || still_fading(self.blended, std::time::Instant::now()) {
            return self.draw(f);
        }
        let c = self.visual.Compositor()?;
        if self.previous.is_none() {
            let (spare, brush) = copy_surface(&c, &self.device, size)?;
            let old = c.CreateSpriteVisual()?;
            old.SetOpacity(0.0)?;
            old.SetBrush(&brush)?;
            self.visual.Children()?.InsertAtTop(&old)?;
            self.previous = Some((spare, old));
        }
        let (spare, old) = self.previous.as_mut().ok_or_else(|| Error::from(E_FAIL))?;
        old.SetSize(self.visual.Size()?)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0.0, 1.0)?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(crate::gfx::ms(BLEND_MS))?;
        let dimensions = spare.Size()?;
        if dimensions.Width != size.0 as f32 || dimensions.Height != size.1 as f32 {
            spare.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
        }
        let at = POINT { x: wr.left - f.origin.x, y: wr.top - f.origin.y };
        paint(f, spare, None, at, size, 1.0)?;
        let brush = old.Brush()?;
        old.SetBrush(&self.visual.Brush()?)?;
        self.visual.SetBrush(&brush)?;
        std::mem::swap(spare, &mut self.surface);
        old.StartAnimation(h!("Opacity"), &fade)?;
        self.blended = Some(std::time::Instant::now());
        self.drawn.set(Some(wr));
        Ok(())
    }

    fn draw(&self, f: &Feed) -> Result<()> {
        let (wr, shown) = dock_rects(self.hwnd, f.s).ok_or_else(|| Error::from(E_FAIL))?;
        let size = ((wr.right - wr.left).max(1), (wr.bottom - wr.top).max(1));
        if size != self.size.get() {
            self.surface.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
            self.visual.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            self.size.set(size);
            self.drawn.set(None);
        }
        // Only what shows is drawn again. (A surface's first draw must be all of it.)
        let shown = if self.drawn.get().is_some() { shown } else { wr };
        let part = RECT { left: shown.left - wr.left, top: shown.top - wr.top, right: shown.right - wr.left, bottom: shown.bottom - wr.top };
        if part.right <= part.left || part.bottom <= part.top {
            return Ok(());
        }
        let whole = holds(&shown, &wr);
        // The part of the display behind it.
        let at = POINT { x: shown.left - f.origin.x, y: shown.top - f.origin.y };
        paint(f, &self.surface, (!whole).then_some(&part), at, (part.right - part.left, part.bottom - part.top), 1.0)?;
        self.drawn.set(Some(shown));
        Ok(())
    }
}

/// Draws the copies behind the open pop-ups on this feed's display: those in `changed`, and the
/// ones that asked.
fn draw_areas(f: &Feed, changed: &[isize]) -> Result<()> {
    if !f.ready() {
        return Ok(());
    }
    let areas: Vec<std::rc::Rc<Area>> = AREAS.with(|a| a.borrow().values().cloned().collect());
    for a in areas {
        unsafe {
            let mut wr = RECT::default();
            if GetWindowRect(a.hwnd, &mut wr).is_err() {
                continue;
            }
            let (cx, cy) = ((wr.left + wr.right) / 2, (wr.top + wr.bottom) / 2);
            let m = f.monitor;
            if cx < m.left || cx >= m.right || cy < m.top || cy >= m.bottom {
                continue;
            }
            if !a.wanted.replace(false) && !changed.contains(&(a.hwnd.0 as isize)) {
                continue;
            }
            let size = ((wr.right - wr.left).max(1), (wr.bottom - wr.top).max(1));
            if size != a.size.get() {
                a.surface.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
                a.visual.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
                a.size.set(size);
            }
            paint(f, &a.surface, None, POINT { x: wr.left - f.origin.x, y: wr.top - f.origin.y }, size, if f.tone == Tone::Plain { 1.0 } else { POPUP_FROST })?;
        }
    }
    Ok(())
}

/// Draws the part of the display at `at` (display pixels), `size` big, blurred and made more
/// vivid, onto `surface`: over `part` of it (the rest stays as it was), or all of it.
fn paint(f: &Feed, surface: &CompositionDrawingSurface, part: Option<&RECT>, at: POINT, size: (i32, i32), frost: f32) -> Result<()> {
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw_part(&interop, part, &mut off)?;
        let result = (|| -> Result<()> {
            ctx.SetDpi(96.0, 96.0);
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let screen = match (&f.wall, &f.last) {
                (Some(wall), _) => wall.bitmap(&ctx)?,
                (None, Some(frame)) => {
                    let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
                    let dxgi: IDXGISurface = access.GetInterface()?;
                    ctx.CreateBitmapFromDxgiSurface(&dxgi, Some(&props))?
                }
                _ => return Err(Error::from(E_FAIL)),
            };
            let mut kept = f.effects.try_borrow_mut().map_err(|_| Error::from(E_FAIL))?;
            if kept.is_none() {
                *kept = Some(Effects::new(&ctx)?);
            }
            let Some(e) = kept.as_ref() else { return Err(Error::from(E_FAIL)) };
            set_f32(&e.blur, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, f.blur * frost * f.s)?;
            // Liquid glass gathers colour: what's behind it shows livelier than it is.
            let lively = if f.tone == Tone::Plain { f.vivid } else { (f.vivid * LIVELY).min(2.0) };
            set_f32(&e.vivid, D2D1_SATURATION_PROP_SATURATION.0 as u32, lively)?;
            let output = match f.tone {
                Tone::Plain => e.vivid.GetOutput()?,
                Tone::Lift => e.lift.GetOutput()?,
                Tone::Shade => e.shade.GetOutput()?,
            };
            e.blur.SetInput(0, &screen, true);
            let (x, y) = (at.x as f32, at.y as f32);
            let area = D2D_RECT_F { left: x, top: y, right: x + size.0 as f32, bottom: y + size.1 as f32 };
            ctx.DrawImage(
                &output,
                Some(&D2D_POINT_2F { x: off.x as f32, y: off.y as f32 }),
                Some(&area),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_COPY,
            );
            // Drawn now, and the frame let go of: the capture needs its buffers back.
            let flushed = ctx.Flush(None, None);
            e.blur.SetInput(0, None::<&ID2D1Image>, true);
            flushed
        })();
        drawing.end()?;
        result
    }
}

impl Drop for Liquid {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        if let Some(s) = self.session.take() {
            let _ = s.Close();
        }
        let _ = self.pool.Close();
        if let Some(old) = self.feed.try_borrow_mut().ok().and_then(|mut f| f.retired.take()) {
            let _ = old.Close();
        }
        let me = self.hwnd.0 as isize;
        FEEDS.with(|f| f.borrow_mut().retain(|f| f.try_borrow().map(|f| f.hwnd != me).unwrap_or(true)));
        if FEEDS.with(|f| f.borrow().is_empty()) {
            // Liquid glass is off: the pop-ups go back to Windows' blur, and to screenshots.
            // The graphics device is kept for next time: a graphics driver may hold on to hundreds
            // of handles and tens of megabytes for every one made, also after it's let go, and
            // displays waking up or a setting changed starts liquid glass afresh.
            for (k, _) in AREAS.with(|a| std::mem::take(&mut *a.borrow_mut())) {
                unsafe {
                    let _ = SetWindowDisplayAffinity(HWND(k as *mut _), WDA_NONE);
                }
            }
        }
        unsafe {
            let _ = SetWindowDisplayAffinity(self.hwnd, WDA_NONE);
        }
    }
}

/// Why liquid glass's graphics device stopped working, if it has (a display driver reset).
pub fn lost() -> Option<Error> {
    D3D_DEVICE.with(|d| d.borrow().as_ref().and_then(|d| unsafe { d.GetDeviceRemovedReason().err() }))
}

/// A frame pool for capturing `item`: each new frame tells dock window `hwnd` (once, until the
/// dock takes it: see `waiting`).
fn open_pool(device: &IDirect3DDevice, item: &GraphicsCaptureItem, waiting: &Arc<AtomicBool>, hwnd: isize) -> Result<(Direct3D11CaptureFramePool, windows::Foundation::EventRegistrationToken)> {
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
    let w = waiting.clone();
    let token = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        if !w.swap(true, Ordering::AcqRel) {
            unsafe {
                if PostMessageW(HWND(hwnd as *mut _), WM_APP_LIQUID, WPARAM(0), LPARAM(0)).is_err() {
                    w.store(false, Ordering::Release);
                }
            }
        }
        Ok(())
    }));
    match token {
        Ok(token) => Ok((pool, token)),
        Err(e) => {
            let _ = pool.Close();
            Err(e)
        }
    }
}

/// Starts capturing the display into `pool` (no mouse pointer, no yellow frame).
fn start_session(pool: &Direct3D11CaptureFramePool, item: &GraphicsCaptureItem) -> Result<GraphicsCaptureSession> {
    let session = pool.CreateCaptureSession(item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    // No yellow frame around the screen (Windows 11).
    let _ = session.SetIsBorderRequired(false);
    // Newer Windows then hands over no more frames than the glass will look at.
    let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: PACE.as_micros() as i64 * 10 });
    session.StartCapture()?;
    Ok(session)
}

/// A pop-up showing liquid glass is open or about to open (it needs the capture running).
pub fn popups_showing() -> bool {
    AREAS.with(|a| a.borrow().values().any(|a| a.wanted.get() || unsafe { IsWindowVisible(a.hwnd) }.as_bool()))
}

fn factory_interop() -> Result<IGraphicsCaptureItemInterop> {
    windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
}

fn set_f32(e: &ID2D1Effect, index: u32, v: f32) -> Result<()> {
    unsafe { e.SetValue(index, D2D1_PROPERTY_TYPE_FLOAT, &v.to_le_bytes()) }
}

fn set_u32(e: &ID2D1Effect, index: u32, v: u32) -> Result<()> {
    unsafe { e.SetValue(index, D2D1_PROPERTY_TYPE_ENUM, &v.to_le_bytes()) }
}

#[test]
fn only_what_the_region_shows_is_copied() {
    let window = RECT { left: 100, top: 800, right: 900, bottom: 1000 };
    let region = RECT { left: 200, top: 120, right: 600, bottom: 200 };
    assert_eq!(shown_part(window, region, 10), RECT { left: 290, top: 910, right: 710, bottom: 1000 });
    assert!(holds(&window, &shown_part(window, region, 10)) && !holds(&shown_part(window, region, 10), &window));
}

#[test]
fn dark_glass_dims_only_the_very_bright() {
    let t = shade_table();
    assert_eq!((t[0], t[2], t[4]), (1.0, 1.0, 1.0 - SHADE));
    // (What's brighter still shows brighter.)
    assert!((0..4).all(|i| (i as f32 + 1.0) * 0.25 * t[i + 1] > i as f32 * 0.25 * t[i]));
}

#[test]
fn light_glass_raises_only_the_dark() {
    let t = lift_table();
    assert_eq!((t[0], t[4]), (LIFT, 1.0));
    assert!(t.windows(2).all(|w| w[0] < w[1]) && t[2] - 0.5 < 0.05);
}

#[test]
fn a_failed_wallpaper_read_is_tried_a_few_times() {
    assert!((0..3).all(|i| retry_pause(i).is_some_and(|p| p.as_secs() >= 1)));
    assert!(retry_pause(3).is_none());
}

#[test]
fn areas_touch_each_other() {
    let glass = RECT { left: 100, top: 900, right: 700, bottom: 1000 };
    let at = |left, top, w, h| RECT { left, top, right: left + w, bottom: top + h };
    assert!(overlap(&glass, &at(690, 950, 50, 10)));
    assert!(!overlap(&glass, &at(700, 900, 50, 50)) && !overlap(&glass, &at(0, 0, 1920, 900)));
    assert!(!overlap(&RECT::default(), &glass));
}
