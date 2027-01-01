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
use crate::config::Edge;
use crate::material::{Part, PARTS};
use crate::power::Follow;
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
///
/// There is one for as long as the window is: glass made once (a widget's card, say) goes on
/// copying from its `visual`, so a new screen copy draws into the same one, never beside it.
pub struct Area {
    /// How far (px) the copy reaches past the window all round, for bends that pull in what's
    /// just outside a piece at the window's edge.
    pub pad: i32,
    hwnd: HWND,
    part: Part,
    /// The picture, and the graphics device it's on.
    surface: std::cell::RefCell<(CompositionDrawingSurface, CompositionGraphicsDevice)>,
    pub visual: SpriteVisual,
    size: std::cell::Cell<(i32, i32)>,
    /// Asked to be drawn (it may not be showing yet: it asks just before it opens).
    wanted: std::cell::Cell<bool>,
    /// Nothing of the screen is on it: not drawn yet, or wiped.
    blank: std::cell::Cell<bool>,
    /// Light glass or dark, where that isn't the theme's (the top bar's follows what's under it, a
    /// pop-up's what it opened over).
    light: std::cell::Cell<Option<bool>>,
    /// The part of the window (its own pixels) that has something in it, where that's less than all
    /// of it: only that is copied and watched. A pop-up's window can be as large as the screen.
    shows: std::cell::Cell<Option<RECT>>,
    /// Asked for while it was hidden, by something that concerned every piece of glass: drawn if
    /// and when it shows.
    owed: std::cell::Cell<bool>,
}

impl Area {
    /// Its window on screen and the part of it that shows, both with the room round them that
    /// the bend draws on.
    fn rects(&self) -> Option<(RECT, RECT)> {
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr) }.ok()?;
        let all = grown(wr, self.pad);
        // (A mirrored window counts its pixels from the right.)
        let w = wr.right - wr.left;
        let turned = |r: RECT| if crate::gfx::is_mirrored(self.hwnd) { RECT { left: w - r.right, right: w - r.left, ..r } } else { r };
        Some((all, self.shows.get().map_or(all, |r| shown_part(wr, turned(r), self.pad))))
    }

    fn visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) }.as_bool()
    }

    /// It's to be drawn: it asked to be, or it owes it and shows by now.
    fn due(&self) -> bool {
        self.wanted.get() || self.owed.get() && self.visible()
    }

    /// Light glass (under dark words) or dark, whatever the theme is.
    pub fn set_light(&self, light: bool) {
        if self.light.replace(Some(light)) != Some(light) {
            self.wanted.set(true);
            nudge();
        }
    }

    /// Whether display `m` is the one its window is on.
    fn is_on(&self, m: RECT) -> bool {
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_ok_and(|()| overlap(&wr, &m))
    }

    /// Takes the picture off it: what was on the screen then must not show again.
    fn wipe(&self) {
        if !self.blank.get() && let Ok(s) = self.surface.try_borrow() {
            crate::bevel::forget(&s.0, &self.visual);
            match clear(&s.0) {
                Ok(()) => self.blank.set(true),
                Err(e) => crate::health::log(&format!("liquid glass: an old copy couldn't be cleared: {}", e.message())),
            }
        }
    }

    /// Ready for the screen copy that has just started: left out of the capture (or not), on
    /// its graphics device, and to be drawn.
    fn revive(&self, device: &CompositionGraphicsDevice) {
        unsafe {
            let _ = SetWindowDisplayAffinity(self.hwnd, if VISIBLE.with(|v| v.get()) { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE });
        }
        if let Ok(mut s) = self.surface.try_borrow_mut() && s.1 != *device {
            let mut made = || -> Result<()> {
                let c = self.visual.Compositor()?;
                let (w, h) = self.size.get();
                let (surface, brush) = copy_surface(&c, device, (w, h))?;
                unscaled(&brush);
                crate::bevel::forget(&s.0, &self.visual);
                self.visual.SetBrush(&brush)?;
                *s = (surface, device.clone());
                Ok(())
            };
            if let Err(e) = made() {
                crate::health::log(&format!("liquid glass: a pop-up's copy couldn't move to the new device: {}", e.message()));
            }
            self.blank.set(true);
        }
        self.wanted.set(true);
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        crate::bevel::forget(&self.surface.get_mut().0, &self.visual);
    }
}

/// Shown pixel for pixel from the top left.
fn unscaled(brush: &CompositionSurfaceBrush) {
    let _ = brush.SetStretch(CompositionStretch::None);
    let _ = brush.SetHorizontalAlignmentRatio(0.0);
    let _ = brush.SetVerticalAlignmentRatio(0.0);
}

/// Leaves nothing on `surface`.
fn clear(surface: &CompositionDrawingSurface) -> Result<()> {
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, false)?;
        ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        drawing.end()
    }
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

/// Can `hwnd`, a window that is neither dock nor pop-up (the top bar), have glass of its own
/// (if it's `wanted`)? Only where a dock's glass copies its display; the window is then left out
/// of the copy, like the dock (unless everything shows in recordings). Otherwise it shows in
/// screenshots as ever.
pub fn own_glass(hwnd: HWND, wanted: bool) -> bool {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        return false;
    }
    let fed = wanted && FEEDS.with(|f| f.borrow().iter().any(|f| f.try_borrow().is_ok_and(|f| f.monitor == mi.rcMonitor)));
    let affinity = if fed && !VISIBLE.with(|v| v.get()) { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe {
        let mut current = 0;
        if GetWindowDisplayAffinity(hwnd, &mut current).is_err() || current != affinity.0 {
            let _ = SetWindowDisplayAffinity(hwnd, affinity);
        }
    }
    fed
}

/// Whether the docks and pop-ups show in screenshots and recordings (`visible`), or hide from
/// them so their glass can copy what's right behind them. Also for the open pop-ups.
fn set_visible(visible: bool) {
    if VISIBLE.replace(visible) != visible {
        crate::topbar::refresh_affinity();
    }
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
    if FEEDS.with(|f| f.borrow().is_empty()) {
        return None;
    }
    if let Some(a) = AREAS.with(|a| a.borrow().get(&(hwnd.0 as isize)).cloned()) {
        return Some(a);
    }
    let device = DEVICE.with(|d| d.borrow().clone())?;
    let surface = device
        .CreateDrawingSurface(windows::Foundation::Size { Width: 1.0, Height: 1.0 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
        .ok()?;
    let visual = c.CreateSpriteVisual().ok()?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
    unscaled(&brush);
    let _ = visual.SetBrush(&brush);
    unsafe {
        // Like the dock: left out of the capture, or it would see its own glass.
        if !VISIBLE.with(|v| v.get()) {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
    }
    let pad = crate::slab::room(unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0);
    let a = std::rc::Rc::new(Area { pad, hwnd, part: Part::of(hwnd), surface: std::cell::RefCell::new((surface, device)), visual, size: std::cell::Cell::new((1, 1)), wanted: std::cell::Cell::new(true), blank: std::cell::Cell::new(true), light: Default::default(), shows: Default::default(), owed: Default::default() });
    AREAS.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|k, _| unsafe { IsWindow(HWND(*k as *mut _)) }.as_bool());
        m.insert(hwnd.0 as isize, a.clone());
    });
    refresh();
    Some(a)
}

/// Window `hwnd` has no liquid glass any more: nothing is copied for it.
pub fn leave(hwnd: HWND) {
    AREAS.with(|a| a.borrow_mut().remove(&(hwnd.0 as isize)));
}

/// The graphics card the glass is drawn with, once a dock captures.
pub fn d3d() -> Option<ID3D11Device> {
    D3D_DEVICE.with(|d| d.borrow().clone())
}

/// Has each display's feed look again soon (a piece of glass is new or has moved).
pub fn nudge() {
    FEEDS.with(|f| {
        for h in f.borrow().iter().filter_map(|f| f.try_borrow().ok().map(|f| f.hwnd)) {
            unsafe {
                let _ = PostMessageW(HWND(h as *mut _), WM_APP_LIQUID, WPARAM(0), LPARAM(0));
            }
        }
    });
}

/// Something that concerns every pop-up's glass changed: their copies are drawn again from the
/// newest frame, those of hidden ones once they show.
pub fn refresh() {
    AREAS.with(|a| a.borrow().values().for_each(|a| if a.visible() { a.wanted.set(true) } else { a.owed.set(true) }));
    nudge();
}

/// The pop-up `hwnd` moved, was resized or is about to open: its copy is drawn again from the newest
/// frame. (Pop-ups are left out of the capture, so nothing else would tell the dock.)
pub fn refresh_one(hwnd: HWND) {
    AREAS.with(|a| {
        if let Some(a) = a.borrow().get(&(hwnd.0 as isize)) {
            a.wanted.set(true);
        }
    });
    nudge();
}

/// Only `part` of pop-up `hwnd` (window pixels; `None`: all of it) has something in it from now on.
/// What comes in with it is drawn at once: it wasn't watched, so it can't be trusted.
pub fn shows(hwnd: HWND, part: Option<RECT>) {
    let Some(a) = AREAS.with(|a| a.borrow().get(&(hwnd.0 as isize)).cloned()) else { return };
    let was = a.shows.replace(part);
    let more = was.is_some_and(|was| part.is_none_or(|now| !holds(&was, &now)));
    if more && a.visible() {
        moved(hwnd);
    }
}

/// Window `hwnd`, with glass on it, has been moved or sized: its copy of what's behind it is
/// drawn again at once, so it changes in the same picture as the window does and never shows what
/// was behind it where it was.
pub fn moved(hwnd: HWND) {
    let Some(a) = AREAS.with(|a| a.borrow().get(&(hwnd.0 as isize)).cloned()) else { return };
    a.wanted.set(true);
    // (Only that copy, not the whole round of looking behind the glass: this comes with every
    // move of the mouse.)
    let feeds: Vec<std::rc::Rc<std::cell::RefCell<Feed>>> = FEEDS.with(|f| f.borrow().clone());
    for feed in feeds {
        if let Ok(f) = feed.try_borrow() {
            let _ = draw_areas(&f, &[]);
        }
    }
}

type Frame = windows::Graphics::Capture::Direct3D11CaptureFrame;

/// How a copy lies, against the screen it's of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Lay {
    Straight,
    /// For a mirrored window (this wide), which shows its glass mirrored too: drawn mirrored, it
    /// comes out right.
    Mirrored(i32),
    /// For a dock at the side (its window this wide), which is laid out like one along the bottom
    /// and then turned to its edge: drawn turned the other way, so the glass there is made, and
    /// bent, the same as along the bottom.
    Turned(Edge, i32),
}

impl Lay {
    /// Where `r`, a part of the window, is on the copy.
    fn part(self, r: RECT) -> RECT {
        match self {
            Lay::Mirrored(w) => RECT { left: w - r.right, right: w - r.left, ..r },
            Lay::Turned(Edge::Left, w) => RECT { left: r.top, top: w - r.right, right: r.bottom, bottom: w - r.left },
            Lay::Turned(Edge::Right, _) => RECT { left: r.top, top: r.left, right: r.bottom, bottom: r.right },
            Lay::Straight | Lay::Turned(Edge::Bottom, _) => r,
        }
    }

    /// How large the copy of something `size` large is.
    fn size(self, size: (i32, i32)) -> (i32, i32) {
        if matches!(self, Lay::Turned(edge, _) if edge.side()) { (size.1, size.0) } else { size }
    }

    /// Takes a picture `size` large, drawn from (0, 0), to where it lies from `off` on.
    fn matrix(self, off: POINT, size: (i32, i32)) -> windows::Foundation::Numerics::Matrix3x2 {
        let (x, y) = (off.x as f32, off.y as f32);
        let m = |a: [f32; 4], x: f32, y: f32| windows::Foundation::Numerics::Matrix3x2 { M11: a[0], M12: a[1], M21: a[2], M22: a[3], M31: x, M32: y };
        match self {
            Lay::Mirrored(_) => m([-1.0, 0.0, 0.0, 1.0], x + size.0 as f32, y),
            Lay::Turned(Edge::Left, _) => m([0.0, -1.0, 1.0, 0.0], x, y + size.0 as f32),
            Lay::Turned(Edge::Right, _) => m([0.0, 1.0, 1.0, 0.0], x, y),
            Lay::Straight | Lay::Turned(Edge::Bottom, _) => m([1.0, 0.0, 0.0, 1.0], x, y),
        }
    }
}

#[test]
fn a_side_docks_copy_lies_as_the_dock_is_laid_out() {
    // A window 200 wide and 900 high, and a spot in it 10 in from its left, 300 down.
    let spot = RECT { left: 10, top: 300, right: 40, bottom: 320 };
    let left = Lay::Turned(Edge::Left, 200);
    assert_eq!(left.part(spot), RECT { left: 300, top: 160, right: 320, bottom: 190 });
    let right = Lay::Turned(Edge::Right, 200);
    assert_eq!(right.part(spot), RECT { left: 300, top: 10, right: 320, bottom: 40 });
    for lay in [Lay::Straight, Lay::Mirrored(200), left, right, Lay::Turned(Edge::Bottom, 200)] {
        // The picture of the spot fills just that place.
        let to = lay.part(spot);
        let m = lay.matrix(POINT { x: to.left, y: to.top }, (30, 20));
        let at = |x: f32, y: f32| (x * m.M11 + y * m.M21 + m.M31, x * m.M12 + y * m.M22 + m.M32);
        let (a, b) = (at(0.0, 0.0), at(30.0, 20.0));
        assert_eq!((a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)), (to.left as f32, to.top as f32, to.right as f32, to.bottom as f32), "{lay:?}");
        assert_eq!(lay.size((30, 20)), (to.right - to.left, to.bottom - to.top));
    }
}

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
    /// How bright the display is where a pop-up may be about to open, and how many frames there
    /// have been (to tell whether that's still so).
    glimpse: std::cell::RefCell<Glimpse>,
    frames: u64,
    /// The display's top-left corner on screen (capture pixels start there).
    origin: POINT,
    /// The display's area on screen.
    monitor: RECT,
    s: f32,
    /// "Show in recordings": the glass shows this instead of what's captured.
    wall: Option<Wall>,
    /// How each part's glass looks (see `material`).
    looks: [crate::lens::Look; PARTS],
    /// The blur, colour and lift steps, made at the first draw and kept for the next.
    effects: std::cell::RefCell<Option<Effects>>,
    /// The capture's session while it runs, and what its pace was last set for (the power, and
    /// whether something was gliding or pouring).
    session: Option<GraphicsCaptureSession>,
    asked: (Follow, bool),
}

struct Effects {
    blur: ID2D1Effect,
    vivid: ID2D1Effect,
    /// How much of each spot is left, by how bright it is.
    shade: ID2D1Effect,
    tone: ID2D1Effect,
    /// The last pixels at the display's edges go on past them.
    edges: ID2D1Effect,
}

/// Where the colour matrix and the tone tables are worked out from.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

impl Effects {
    fn new(ctx: &ID2D1DeviceContext) -> Result<Effects> {
        unsafe {
            let blur = ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            set_u32(&blur, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_BORDER_MODE_HARD.0 as u32)?;
            // (A matrix of our own, not Windows' saturation effect: that one stops at "as it is".)
            let vivid = ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            vivid.SetInput(0, &blur.GetOutput()?, true);
            let clamp = 1u32.to_le_bytes();
            vivid.SetValue(D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT.0 as u32, D2D1_PROPERTY_TYPE_BOOL, &clamp)?;
            // Dimmed by how bright a spot is, not channel by channel: colours stay theirs.
            let grey = ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            grey.SetInput(0, &vivid.GetOutput()?, true);
            let matrix: Vec<u8> = saturation(0.0).iter().flat_map(|v| v.to_le_bytes()).collect();
            grey.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &matrix)?;
            let shade = ctx.CreateEffect(&CLSID_D2D1TableTransfer)?;
            shade.SetInput(0, &grey.GetOutput()?, true);
            let dimmed = ctx.CreateEffect(&CLSID_D2D1ArithmeticComposite)?;
            dimmed.SetInput(0, &vivid.GetOutput()?, true);
            dimmed.SetInput(1, &shade.GetOutput()?, true);
            // (The two multiplied.)
            let multiply: Vec<u8> = [1.0f32, 0.0, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
            dimmed.SetValue(D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0 as u32, D2D1_PROPERTY_TYPE_VECTOR4, &multiply)?;
            let tone = ctx.CreateEffect(&CLSID_D2D1TableTransfer)?;
            tone.SetInput(0, &dimmed.GetOutput()?, true);
            let edges = ctx.CreateEffect(&CLSID_D2D1Border)?;
            edges.SetInput(0, &tone.GetOutput()?, true);
            set_u32(&edges, D2D1_BORDER_PROP_EDGE_MODE_X.0 as u32, D2D1_BORDER_EDGE_MODE_CLAMP.0 as u32)?;
            set_u32(&edges, D2D1_BORDER_PROP_EDGE_MODE_Y.0 as u32, D2D1_BORDER_EDGE_MODE_CLAMP.0 as u32)?;
            Ok(Effects { blur, vivid, shade, tone, edges })
        }
    }

    /// Sets the steps to `look`, for light or dark glass.
    fn set(&self, look: &crate::lens::Look, light: bool, s: f32) -> Result<()> {
        set_f32(&self.blur, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, look.blur * s)?;
        let matrix = saturation(look.vivid * if light { crate::material::LIGHT_VIVID } else { 1.0 });
        let bytes: Vec<u8> = matrix.iter().flat_map(|v| v.to_le_bytes()).collect();
        unsafe {
            self.vivid.SetValue(D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0 as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, &bytes)?;
            let shade: Vec<u8> = shade_table(look, light).iter().flat_map(|v| v.to_le_bytes()).collect();
            for (channel, table) in [D2D1_TABLETRANSFER_PROP_RED_TABLE, D2D1_TABLETRANSFER_PROP_GREEN_TABLE, D2D1_TABLETRANSFER_PROP_BLUE_TABLE].into_iter().enumerate() {
                self.shade.SetValue(table.0 as u32, D2D1_PROPERTY_TYPE_BLOB, &shade)?;
                let bytes: Vec<u8> = tone_table(look, light, channel).iter().flat_map(|v| v.to_le_bytes()).collect();
                self.tone.SetValue(table.0 as u32, D2D1_PROPERTY_TYPE_BLOB, &bytes)?;
            }
        }
        Ok(())
    }
}

/// Colour strength `k` as Direct2D's 5 by 4 matrix (rows: what red, green, blue and alpha give
/// to each), the same sum `lens.hlsl` does.
fn saturation(k: f32) -> [f32; 20] {
    let mut m = [0.0; 20];
    for from in 0..3 {
        for to in 0..3 {
            m[from * 4 + to] = (1.0 - k) * LUMA[from] + if from == to { k } else { 0.0 };
        }
    }
    m[15] = 1.0;
    m
}

/// How much of a spot dark glass leaves, by how bright it is: it
/// turns down what's bright, so white words read.
fn shade_table(look: &crate::lens::Look, light: bool) -> [f32; 17] {
    use crate::material::DIM_FROM;
    std::array::from_fn(|i| {
        let t = ((i as f32 / 16.0 - DIM_FROM) / (1.0 - DIM_FROM)).clamp(0.0, 1.0);
        if light { 1.0 } else { 1.0 - look.dim * t * t * (3.0 - 2.0 * t) }
    })
}

/// The grey dark glass mixes in (see `material::MIST`).
const MIST_GREY: f32 = 0.77;

/// The curve each channel goes through after that: light glass lifts what's dark and is milky,
/// dark glass is misty.
fn tone_table(look: &crate::lens::Look, light: bool, channel: usize) -> [f32; 17] {
    let milk = [0.985, 0.985, 0.995][channel];
    std::array::from_fn(|i| {
        let v = i as f32 / 16.0;
        if light && look.milk > 0.0 {
            let v = v + 0.18 * (1.0 - v) * (1.0 - v);
            v + (milk - v) * look.milk
        } else if light {
            v
        } else {
            v + (MIST_GREY - v) * look.mist
        }
    })
}

#[test]
fn the_live_copy_is_shaded_as_the_lens_is() {
    let look = crate::lens::Look::default();
    // Grey stays grey however strong the colours are, and nothing is added to it.
    let m = saturation(1.6);
    for to in 0..3 {
        assert!(((m[to] + m[4 + to] + m[8 + to]) - 1.0).abs() < 1e-5);
    }
    // Dark glass turns down only what's bright; light glass lifts what's dark, and nothing
    // passes white.
    let dark = shade_table(&look, false);
    assert!(dark[0] == 1.0 && dark[8] == 1.0 && (dark[16] - (1.0 - look.dim)).abs() < 1e-5);
    assert!(shade_table(&look, true).iter().all(|v| *v == 1.0));
    // Dark glass has a body of its own over black, and white behind it stays dark enough for white
    // words; brighter behind is never darker in the glass.
    let misty = |i: usize| { let v = i as f32 / 16.0 * dark[i]; v + (MIST_GREY - v) * look.mist };
    assert!((tone_table(&look, false, 0)[0] - misty(0)).abs() < 1e-5 && misty(0) > 0.03 && misty(16) < 0.8);
    assert!((1..17).all(|i| misty(i) >= misty(i - 1) - 0.01));
    assert!(tone_table(&crate::lens::Look { mist: 0.0, ..look }, false, 0)[0] == 0.0);
    // (A matrix with no colour left in it gives how bright a spot is.)
    let grey = saturation(0.0);
    assert!(grey[0] == grey[1] && grey[1] == grey[2] && (grey[0] - LUMA[0]).abs() < 1e-6);
    let light = tone_table(&look, true, 0);
    assert!(light[0] > 0.2 && light.iter().all(|v| *v <= 1.0) && light.windows(2).all(|w| w[1] >= w[0]));
}

/// The wallpaper of one display, for glass that has to show in recordings.
struct Wall {
    /// Read on a thread of its own, which tells the dock window when it's there.
    read: Arc<std::sync::OnceLock<Option<crate::mica::Picture>>>,
    bitmap: std::cell::RefCell<Option<ID2D1Bitmap1>>,
    /// The same as a texture.
    texture: std::cell::RefCell<Option<(ID3D11Device, ID3D11Texture2D)>>,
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
        Wall { read, bitmap: Default::default(), texture: Default::default() }
    }

    /// The picture as a texture on `device`, to see how bright it is.
    fn texture(&self, device: &ID3D11Device) -> Option<ID3D11Texture2D> {
        if let Some((_, t)) = self.texture.borrow().as_ref().filter(|(d, _)| d == device) {
            return Some(t.clone());
        }
        let p = self.read.get()?.as_ref()?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: p.w,
            Height: p.h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: p.pixels.as_ptr().cast(), SysMemPitch: p.w * 4, SysMemSlicePitch: 0 };
        let mut t = None;
        unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut t)) }.ok()?;
        let t = t?;
        *self.texture.borrow_mut() = Some((device.clone(), t.clone()));
        Some(t)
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

/// `r` with `by` pixels more all round.
fn grown(r: RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// The part of window rectangle `window` (screen pixels) that shows, given the bounds of its
/// window region (window pixels), with `pad` pixels round it.
fn shown_part(window: RECT, region: RECT, pad: i32) -> RECT {
    let (all, r) = (grown(window, pad), grown(region, pad));
    RECT {
        left: (window.left + r.left).max(all.left),
        top: (window.top + r.top).max(all.top),
        right: (window.left + r.right).min(all.right),
        bottom: (window.top + r.bottom).min(all.bottom),
    }
}

/// A dock window on screen, and the part of it its region lets show: the only part its glass
/// needs a copy of. (Both with the room round them that the bend at the edge draws on.)
fn dock_rects(hwnd: HWND, s: f32) -> Option<(RECT, RECT)> {
    let (mut window, mut region) = (RECT::default(), RECT::default());
    let pad = crate::slab::room(s);
    unsafe { GetWindowRect(hwnd, &mut window) }.ok()?;
    // (No region, or an empty one: the whole window.)
    let shown = if unsafe { GetWindowRgnBox(hwnd, &mut region) }.0 > NULLREGION.0 { shown_part(window, region, pad) } else { grown(window, pad) };
    Some((grown(window, pad), shown))
}

fn holds(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

/// The least time from one look behind the glass to the next: none, so it follows every picture
/// Windows hands over (as often as something really changes, up to the screen's rate), unless a
/// laptop is saving power.
pub(crate) fn pace() -> std::time::Duration {
    let pace = pace_for(crate::power::follow());
    if gliding_now() { pace.max(GLIDING) } else { pace }
}

/// While one of the dock's own glides runs, the glass looks behind it no oftener than this: the
/// glide's pictures come first. (The one place to set it, from what's measured.)
const GLIDING: std::time::Duration = std::time::Duration::from_millis(15);

thread_local! {
    static GLIDES_UNTIL: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// One of the dock's own glides starts, and lasts `ms`.
pub fn gliding(ms: u32) {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms.into());
    GLIDES_UNTIL.set(Some(GLIDES_UNTIL.get().map_or(until, |was| was.max(until))));
}

fn gliding_now() -> bool {
    GLIDES_UNTIL.get().is_some_and(|until| std::time::Instant::now() < until)
}

fn pace_for(follow: Follow) -> std::time::Duration {
    std::time::Duration::from_millis(match follow {
        Follow::Screen => 0,
        Follow::Thirty => 30,
        Follow::Saving => 100,
    })
}

/// How far apart Windows is asked to hand over frames. (Just under the pace, so one that's a
/// little early isn't dropped for the next; never 0, which holds some PCs to about 50 a second.
/// While the dock glides, or a genie pours into it, no oftener than it's looked at then.)
fn frames_every(follow: Follow, busy: bool) -> windows::Foundation::TimeSpan {
    let least = if busy { GLIDING } else { std::time::Duration::from_millis(1) };
    let every = pace_for(follow).saturating_sub(std::time::Duration::from_millis(3)).max(least);
    windows::Foundation::TimeSpan { Duration: every.as_micros() as i64 * 10 }
}

// Behind the dock a genie pouring into it changes every picture, and each new copy of the glass
// costs the pour a little: it's looked at half as often then.
// Keep the first sample on time, including after auto-hide, and leave pop-ups alone.
fn probe_interval(pace: std::time::Duration, dock: bool, seen: bool, pouring: impl FnOnce() -> bool) -> std::time::Duration {
    if dock && seen && pouring() { (pace * 2).max(std::time::Duration::from_millis(30)) } else { pace }
}

#[test]
fn only_the_live_background_of_the_pouring_dock_slows_down() {
    let (full, half) = (std::time::Duration::ZERO, std::time::Duration::from_millis(30));
    assert_eq!(probe_interval(full, true, true, || true), half);
    assert_eq!(probe_interval(full, true, false, || true), full);
    assert_eq!(probe_interval(full, false, true, || true), full);
    assert_eq!(probe_interval(full, true, true, || false), full);
    assert_eq!(probe_interval(half, true, true, || true), half * 2);
}

/// Windows doesn't always say where the screen changed (on Windows 11 24H2 half the changes in
/// some places went unreported), so a new frame that says nothing about a piece still has it
/// looked at, only no more often than this.
const UNTOLD: std::time::Duration = std::time::Duration::from_millis(8);

const TIMER_PROBE: usize = 0x4C51;
/// A look again while a brightness is still settling.
const TIMER_LENS: usize = 0x4C52;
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
    /// Windows said something changed here.
    flagged: bool,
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
        (self.due, self.flagged) = (false, false);
        Ok(())
    }

    /// The small copy's pixels: at once, or `wait`ing for the graphics card.
    fn read(&self, device: &ID3D11Device, wait: bool) -> Result<Vec<u8>> {
        let (w, h) = self.small();
        let Some((_, _, small)) = &self.copies else { return Err(Error::from(E_FAIL)) };
        unsafe {
            let ctx = device.GetImmediateContext()?;
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(small, 0, D3D11_MAP_READ, if wait { 0 } else { D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32 }, Some(&mut map))?;
            let mut now = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                now.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), w * 4));
            }
            ctx.Unmap(small, 0);
            Ok(now)
        }
    }

    /// What the look found: whether the picture differs from the one before, or `None` while
    /// the graphics card is still at it.
    fn answer(&mut self, device: &ID3D11Device) -> Option<bool> {
        let asked = self.asked?;
        match self.read(device, false) {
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
        // The blur and the bend draw in what's just outside.
        let soft = self.looks.iter().map(|look| crate::lens::draws_in(*look, self.s)).max().unwrap_or_default();
        let m = self.monitor;
        let display = RECT { left: 0, top: 0, right: m.right - m.left, bottom: m.bottom - m.top };
        let part = |hwnd: isize, wr: RECT| {
            let size = (wr.right - wr.left, wr.bottom - wr.top);
            let (x, y) = (wr.left - self.origin.x, wr.top - self.origin.y);
            let r = RECT { left: x - soft, top: y - soft, right: x + size.0 + soft, bottom: y + size.1 + soft };
            overlap(&r, &display).then(|| (hwnd, RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(display.right), bottom: r.bottom.min(display.bottom) }))
        };
        let mut all: Vec<_> = dock_rects(HWND(self.hwnd as *mut _), self.s).and_then(|(_, shown)| part(self.hwnd, shown)).into_iter().collect();
        AREAS.with(|a| {
            let a = a.borrow();
            all.extend(a.values().filter(|a| a.visible()).filter_map(|a| part(a.hwnd.0 as isize, a.rects()?.1)));
        });
        all
    }

    /// Marks the pieces `frame` may have changed something behind: all of them, and as flagged
    /// those Windows says changed (all before Windows 11 24H2: older Windows doesn't say).
    fn touched(&mut self, frame: &Frame) {
        let changed = frame.DirtyRegions().map(|d| d.into_iter().map(|c| RECT { left: c.X, top: c.Y, right: c.X + c.Width, bottom: c.Y + c.Height }).collect::<Vec<_>>());
        for p in self.probes.values_mut() {
            p.due = true;
            p.flagged |= changed.as_ref().map_or(true, |c| c.iter().any(|c| overlap(c, &p.area)));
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
                *p = Probe { area, copies: p.copies.take(), last: p.last, due: true, flagged: true, ..Default::default() };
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
            let interval = || {
                let pace = probe_interval(pace(), hwnd == self.hwnd, !p.seen.is_empty(), || crate::dock::pour::playing(hwnd));
                if p.flagged { pace } else { pace.max(UNTOLD) }
            };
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
    /// The wallpapers of displays that aren't copied, for pop-ups carried onto them.
    static OTHER_WALLS: std::cell::RefCell<std::collections::HashMap<(i32, i32, i32, i32), std::rc::Rc<Wall>>> = Default::default();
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
    let later = std::time::Duration::from_millis(15);
    let mut until = Some(now + later);
    assert!(!take_blend(&mut until, false, now));
    assert!(take_blend(&mut until, true, now));
    assert!(!take_blend(&mut until, true, now));
    assert!(!take_blend(&mut Some(now), true, now + later));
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
    // (A laptop plugged in or unplugged counts without a restart.)
    let asked = (crate::power::follow(), gliding_now() || crate::dock::pour::playing(f.hwnd));
    if f.asked != asked {
        f.asked = asked;
        if let Some(session) = &f.session {
            let _ = session.SetMinUpdateInterval(frames_every(asked.0, asked.1));
        }
    }
    while let Ok(frame) = f.pool.TryGetNextFrame() {
        // The first one after a start or a pause: all of the glass needs it.
        if f.last.is_none() || f.retired.is_some() {
            f.probes.clear();
        }
        f.touched(&frame);
        f.last = Some(frame);
        f.frames += 1;
        // The kept frame now comes from the current pool: the one from before the pause can go.
        if let Some(old) = f.retired.take() {
            let _ = old.Close();
        }
    }
    if !f.ready() {
        // (The wallpaper is still being read, or the first frame isn't here.)
        return;
    }
    f.look_ahead();
    let changed = f.probe();
    let dock = f.hwnd;
    f.fresh |= f.ready() && changed.contains(&dock);
    if !changed.is_empty() || AREAS.with(|a| a.borrow().values().any(|a| a.due())) {
        let _ = draw_areas(&f, &changed);
    }
    let again = judge(&f, &feed);
    if again {
        unsafe { SetTimer(HWND(dock as *mut _), TIMER_LENS, 60, Some(probe_again)) };
    }
}

/// The display's picture as a texture: the newest frame, or the wallpaper where that's shown.
fn screen_texture(f: &Feed, device: &ID3D11Device) -> Option<ID3D11Texture2D> {
    if let Some(wall) = &f.wall {
        return wall.texture(device);
    }
    let access: IDirect3DDxgiInterfaceAccess = f.last.as_ref()?.Surface().ok()?.cast().ok()?;
    unsafe { access.GetInterface::<ID3D11Texture2D>() }.ok()
}

/// The pixels of wallpaper picture `p` (of the display `monitor`) under `r` (screen pixels), a
/// few of them.
fn wall_pixels(p: &crate::mica::Picture, monitor: RECT, r: RECT) -> Vec<u8> {
    let (sx, sy) = (p.w as f32 / (monitor.right - monitor.left).max(1) as f32, p.h as f32 / (monitor.bottom - monitor.top).max(1) as f32);
    let mut seen = Vec::new();
    for y in (r.top..r.bottom).step_by(8) {
        for x in (r.left..r.right).step_by(8) {
            let (px, py) = (((x - monitor.left) as f32 * sx) as i64, ((y - monitor.top) as f32 * sy) as i64);
            if px >= 0 && py >= 0 && px < p.w as i64 && py < p.h as i64 {
                let i = ((py * p.w as i64 + px) * 4) as usize;
                if let Some(pixel) = p.pixels.get(i..i + 4) {
                    seen.extend_from_slice(pixel);
                }
            }
        }
    }
    seen
}

/// A few rows of a display's picture, fetched while the pointer is on the dock or the bar: what
/// opens from there asks how pale it is behind it, and then never waits for the graphics card.
#[derive(Default)]
struct Glimpse {
    /// Where the rows are copied to, and its size.
    rows: Option<(ID3D11Texture2D, (u32, u32))>,
    /// On their way, of this frame.
    asked: Option<u64>,
    seen: Option<Seen>,
    /// Something may open until then.
    until: Option<std::time::Instant>,
}

struct Seen {
    pixels: Vec<u8>,
    /// In pixels.
    wide: usize,
    frame: u64,
    at: std::time::Instant,
}

/// One row of this many.
const ROW_EVERY: u32 = 16;
/// How old the rows may be once the screen has changed since, and how soon they're fetched again.
const GLIMPSE_KEEPS: std::time::Duration = std::time::Duration::from_millis(250);
const GLIMPSE_AGAIN: std::time::Duration = std::time::Duration::from_millis(100);
/// How long after the pointer last moved there something may still open.
const EXPECTED: std::time::Duration = std::time::Duration::from_secs(10);

impl Seen {
    fn holds(&self, frames: u64, now: std::time::Instant) -> bool {
        self.frame == frames || now.saturating_duration_since(self.at) < GLIMPSE_KEEPS
    }

    /// The mean brightness of `area` (display pixels). None if too little of it was fetched.
    fn brightness(&self, area: RECT) -> Option<f32> {
        let rows = self.pixels.len() / (self.wide * 4).max(1);
        let (left, right) = ((area.left.max(0) as usize).min(self.wide), (area.right.max(0) as usize).min(self.wide));
        let inside: Vec<usize> = (0..rows).filter(|&i| (area.top..area.bottom).contains(&row_at(i as u32))).collect();
        if inside.len() < 4 || right < left + 8 {
            return None;
        }
        let pixels: Vec<u8> = inside.iter().flat_map(|i| &self.pixels[(i * self.wide + left) * 4..(i * self.wide + right) * 4]).copied().collect();
        crate::lens::brightness(&pixels)
    }
}

/// How far down the display row `i` is.
fn row_at(i: u32) -> i32 {
    (i * ROW_EVERY + ROW_EVERY / 2) as i32
}

impl Glimpse {
    fn ask(&mut self, device: &ID3D11Device, screen: &ID3D11Texture2D, frame: u64) -> Result<()> {
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            screen.GetDesc(&mut desc);
            let (w, rows) = (desc.Width, (desc.Height / ROW_EVERY).max(1));
            if self.rows.as_ref().is_none_or(|r| r.1 != (w, rows)) {
                let desc = D3D11_TEXTURE2D_DESC { Height: rows, MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..desc };
                let mut t = None;
                device.CreateTexture2D(&desc, None, Some(&mut t))?;
                self.rows = Some((t.ok_or_else(|| Error::from(E_FAIL))?, (w, rows)));
            }
            let Some((to, _)) = &self.rows else { return Ok(()) };
            let ctx = device.GetImmediateContext()?;
            for i in 0..rows {
                let y = (row_at(i) as u32).min(desc.Height - 1);
                let part = D3D11_BOX { left: 0, top: y, front: 0, right: w, bottom: y + 1, back: 1 };
                ctx.CopySubresourceRegion(to, 0, 0, i, 0, screen, 0, Some(&part));
            }
            ctx.Flush();
        }
        self.asked = Some(frame);
        Ok(())
    }

    /// Takes the rows if they're here by now.
    fn collect(&mut self, device: &ID3D11Device) {
        let (Some(frame), Some((rows, (w, h)))) = (self.asked, &self.rows) else { return };
        let (wide, mut map) = (*w as usize, D3D11_MAPPED_SUBRESOURCE::default());
        unsafe {
            let Ok(ctx) = device.GetImmediateContext() else { return };
            match ctx.Map(rows, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut map)) {
                Ok(()) => {}
                Err(e) if e.code() == windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING => return,
                Err(_) => {
                    (self.asked, self.rows) = (None, None);
                    return;
                }
            }
            let mut pixels = self.seen.take().map(|s| s.pixels).unwrap_or_default();
            pixels.clear();
            for y in 0..*h as usize {
                pixels.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), wide * 4));
            }
            ctx.Unmap(rows, 0);
            self.seen = Some(Seen { pixels, wide, frame, at: std::time::Instant::now() });
        }
        self.asked = None;
    }
}

impl Feed {
    /// Keeps the glimpse up to date for as long as something may open.
    fn look_ahead(&self) {
        let now = std::time::Instant::now();
        let mut g = self.glimpse.borrow_mut();
        if self.wall.is_some() || g.until.is_none_or(|until| now >= until) {
            return;
        }
        let Some(device) = D3D_DEVICE.with(|d| d.borrow().clone()) else { return };
        g.collect(&device);
        let old = g.seen.as_ref().is_none_or(|s| s.frame != self.frames && now.saturating_duration_since(s.at) >= GLIMPSE_AGAIN);
        if old && g.asked.is_none() && let Some(screen) = screen_texture(self, &device) && g.ask(&device, &screen, self.frames).is_err() {
            g.rows = None;
        }
    }
}

/// The pointer is on the dock or the bar of display `monitor`: something may open there soon.
pub fn expect(monitor: RECT) {
    FEEDS.with(|all| {
        for f in all.borrow().iter().filter_map(|f| f.try_borrow().ok()).filter(|f| f.monitor == monitor) {
            f.glimpse.borrow_mut().until = Some(std::time::Instant::now() + EXPECTED);
            f.look_ahead();
        }
    });
}

#[test]
fn a_glimpse_tells_how_pale_it_is_where_something_opens() {
    // 64 x 160 pixels, ten rows of them: the right half white.
    let wide = 64;
    let pixels: Vec<u8> = (0..10 * wide).flat_map(|i| [if i % wide >= 32 { 255 } else { 0 }; 4]).collect();
    let now = std::time::Instant::now();
    let seen = Seen { pixels, wide, frame: 7, at: now };
    let at = |left, top, right, bottom| seen.brightness(RECT { left, top, right, bottom });
    assert!(at(0, 0, 32, 160).unwrap() < 0.01);
    assert!(at(32, 0, 64, 160).unwrap() > 0.99);
    assert!((at(0, 0, 64, 160).unwrap() - 0.5).abs() < 0.01);
    assert!((at(-50, -50, 900, 900).unwrap() - 0.5).abs() < 0.01, "past the display's edges");
    assert!(at(0, 0, 64, 40).is_none(), "too few rows to go by");
    // Nothing on the screen has changed since: as good as new. Otherwise only for a moment.
    let later = now + std::time::Duration::from_secs(5);
    assert!(seen.holds(7, later) && !seen.holds(8, later) && seen.holds(8, now + GLIMPSE_AGAIN));
}

/// How bright what's on the screen is at `r` (screen pixels), 0 to 1: looked at once, for a
/// pop-up about to open there. None without Liquid glass's copy of that display.
pub fn brightness(r: RECT) -> Option<f32> {
    let centre = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    FEEDS.with(|all| {
        all.borrow().iter().find_map(|feed| {
            let f = feed.try_borrow().ok()?;
            let m = f.monitor;
            if !(m.left..m.right).contains(&centre.0) || !(m.top..m.bottom).contains(&centre.1) {
                return None;
            }
            if let Some(wall) = &f.wall {
                return crate::lens::brightness(&wall_pixels(wall.read.get()?.as_ref()?, m, r));
            }
            let device = D3D_DEVICE.with(|d| d.borrow().clone())?;
            let screen = screen_texture(&f, &device)?;
            let area = RECT { left: r.left.max(m.left) - m.left, top: r.top.max(m.top) - m.top, right: r.right.min(m.right) - m.left, bottom: r.bottom.min(m.bottom) - m.top };
            if area.right - area.left < 8 || area.bottom - area.top < 8 {
                return None;
            }
            let mut glimpse = f.glimpse.borrow_mut();
            glimpse.collect(&device);
            let now = std::time::Instant::now();
            if let Some(b) = glimpse.seen.as_ref().filter(|s| s.holds(f.frames, now)).and_then(|s| s.brightness(area)) {
                return Some(b);
            }
            let mut probe = Probe { area, ..Default::default() };
            probe.ask(&device, &screen).ok()?;
            // (Opened without the pointer, or from elsewhere. Waited for: once, as it opens.)
            crate::lens::brightness(&probe.read(&device, true).ok()?)
        })
    })
}

/// Tells the glass how bright what's behind the main dock is (see `lens::judge`). True while
/// it's worth another look soon.
fn judge(f: &Feed, feed: &std::rc::Rc<std::cell::RefCell<Feed>>) -> bool {
    if !FEEDS.with(|all| all.borrow().first().is_some_and(|first| std::rc::Rc::ptr_eq(first, feed))) {
        return false;
    }
    let brightness = match &f.wall {
        Some(wall) => dock_rects(HWND(f.hwnd as *mut _), f.s).and_then(|(window, shown)| {
            // (The lower part of what shows: where the dock itself rests.)
            let low = RECT { top: shown.top.max(window.bottom - crate::slab::room(f.s) - (90.0 * f.s) as i32), ..shown };
            crate::lens::brightness(&wall_pixels(wall.read.get()?.as_ref()?, f.monitor, low))
        }),
        None => f.probes.get(&f.hwnd).filter(|p| p.asked.is_none()).and_then(|p| crate::lens::brightness(&p.seen)),
    };
    brightness.is_some_and(crate::lens::judge)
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
    /// When the flat copy was last drawn for a new frame.
    token: windows::Foundation::EventRegistrationToken,
    surface: CompositionDrawingSurface,
    /// Reuse the previous picture for the next transition instead of allocating
    /// a dock-wide surface for every minimize.
    previous: Option<(CompositionDrawingSurface, SpriteVisual)>,
    /// When the last transition started: `previous` shows until it has faded out.
    blended: Option<std::time::Instant>,
    /// The copy, laid out like the dock with `pad` pixels more all round (not shown itself: the
    /// glass pieces take their parts of it).
    pub visual: SpriteVisual,
    pub pad: i32,
    /// The edge of the screen the dock is at.
    edge: Edge,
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
            let pad = crate::slab::room(s);
            wr = grown(wr, pad);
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
                glimpse: Default::default(),
                frames: 0,
                origin: POINT { x: mi.rcMonitor.left, y: mi.rcMonitor.top },
                monitor: mi.rcMonitor,
                wall: shown.then(|| Wall::new(mi.rcMonitor, hwnd.0 as isize)),
                s,
                looks: [crate::lens::Look::default(); PARTS],
                effects: Default::default(),
                session: session.clone(),
                asked: (crate::power::follow(), false),
            }));
            FEEDS.with(|f| f.borrow_mut().push(feed.clone()));
            // A bar on this display may only now have a feed.
            crate::topbar::refresh_affinity();
            AREAS.with(|a| {
                let mut a = a.borrow_mut();
                a.retain(|k, _| IsWindow(HWND(*k as *mut _)).as_bool());
                a.values().for_each(|a| a.revive(&device));
            });
            Ok(Liquid { ready: false, initial_blur: Default::default(), hwnd, feed, pool, item, winrt: winrt_device, session, stale: false, token, surface, previous: None, blended: None, visual, pad, edge: Edge::Bottom, size: std::cell::Cell::new(size), drawn: Default::default(), visible, device })
        }
    }

    /// The dock is at this edge of the screen: the copy is laid out as it is from its next draw on.
    pub fn turn(&mut self, edge: Edge) {
        if std::mem::replace(&mut self.edge, edge) != edge {
            // (Made anew even at the same size: it lies differently.)
            self.size.set((0, 0));
        }
    }

    fn lay(&self, wide: i32) -> Lay {
        match self.edge {
            Edge::Bottom if crate::gfx::is_mirrored(self.hwnd) => Lay::Mirrored(wide),
            Edge::Bottom => Lay::Straight,
            edge => Lay::Turned(edge, wide),
        }
    }

    /// Keep Windows blur visible until the first successful capture draw.
    pub fn pending_first_frame(&self) -> bool { !self.ready }

    pub fn hold_blur(&self, blur: SpriteVisual) {
        self.initial_blur.borrow_mut().push(blur);
    }

    /// Stops copying the screen while nobody sees the glass (the dock tucked away or hidden for
    /// a full-screen app, and no pop-up or top bar showing liquid glass), and starts again for its return.
    pub fn set_paused(&mut self, paused: bool) {
        if self.feed.try_borrow().map_or(true, |f| f.wall.is_some()) {
            return;
        }
        if paused {
            if let Some(s) = self.session.take() {
                let _ = s.Close();
                // Nothing of the screen is kept while nobody looks: it may be long gone by
                // the time the glass shows again.
                self.forget();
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

    /// Throws away every picture of the screen: the kept frame, what's been copied from it
    /// (the dock's and the pop-ups' copies) and what was seen behind the glass.
    fn forget(&mut self) {
        if let Ok(mut f) = self.feed.try_borrow_mut() {
            f.last = None;
            f.fresh = false;
            f.blend_until = None;
            f.probes.clear();
            *f.glimpse.borrow_mut() = Glimpse::default();
            f.session = None;
            if let Some(old) = f.retired.take() {
                let _ = old.Close();
            }
        }
        for surface in self.previous.take().map(|p| p.0).iter().chain([&self.surface]) {
            crate::bevel::forget(surface, &self.visual);
        }
        let _ = self.visual.Children().and_then(|c| c.RemoveAll());
        if let Err(e) = clear(&self.surface) {
            crate::health::log(&format!("liquid glass: an old copy couldn't be cleared: {}", e.message()));
        }
        self.drawn.set(None);
        // (What's open on another display goes on with that display's copy.)
        let monitor = self.feed.try_borrow().ok().map(|f| f.monitor);
        let feeds = displays_fed();
        let goes = |a: &Area| monitor.is_none_or(|m| match a.part {
            Part::TopBar => a.is_on(m),
            _ => !a.visible() || a.rects().is_none_or(|(_, shown)| copied_from(shown, m, &feeds)),
        });
        AREAS.with(|a| a.borrow().values().filter(|a| goes(a)).for_each(|a| a.wipe()));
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
        (f.session, f.asked) = (Some(session.clone()), (crate::power::follow(), false));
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
        OTHER_WALLS.with(|w| w.borrow_mut().clear());
        if let Ok(mut f) = self.feed.try_borrow_mut() && f.wall.is_some() {
            f.wall = Some(Wall::new(f.monitor, f.hwnd));
            // (All of the glass is drawn again once it's there.)
            f.probes.clear();
            AREAS.with(|a| a.borrow().values().for_each(|a| a.wanted.set(true)));
        }
    }

    /// It has drawn its first copy.
    pub fn drawn_yet(&self) -> bool {
        self.ready
    }

    /// Still showing the screen from before a pause (no new frame drawn since it ended).
    pub fn stale(&self) -> bool {
        self.stale
    }

    /// How each part's glass looks, from the settings.
    pub fn set_look(&self, looks: [crate::lens::Look; PARTS]) {
        if let Ok(mut f) = self.feed.try_borrow_mut() {
            f.looks = looks;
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
    /// previous brush over the new one briefly. All the pieces share this transition,
    /// and later updates keep drawing into the new surface while it plays.
    fn blend(&mut self, f: &Feed) -> Result<()> {
        let (wr, shown) = dock_rects(self.hwnd, f.s).ok_or_else(|| Error::from(E_FAIL))?;
        let size = (wr.right - wr.left, wr.bottom - wr.top);
        let lay = self.lay(size.0);
        let laid = lay.size(size);
        // (During a transition the spare surface is still on the screen, fading out: the new
        // picture goes straight into the one coming in.)
        if self.size.get() != laid || self.drawn.get().is_none_or(|old| !holds(&old, &shown)) || still_fading(self.blended, std::time::Instant::now()) {
            return self.draw(f);
        }
        let c = self.visual.Compositor()?;
        if self.previous.is_none() {
            let (spare, brush) = copy_surface(&c, &self.device, laid)?;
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
        if dimensions.Width != laid.0 as f32 || dimensions.Height != laid.1 as f32 {
            spare.Resize(SizeInt32 { Width: laid.0, Height: laid.1 })?;
        }
        let at = POINT { x: wr.left - f.origin.x, y: wr.top - f.origin.y };
        paint(f, (Part::Dock, None), None, spare, None, at, size, lay)?;
        let brush = old.Brush()?;
        old.SetBrush(&self.visual.Brush()?)?;
        self.visual.SetBrush(&brush)?;
        std::mem::swap(spare, &mut self.surface);
        crate::bevel::refresh(&self.visual);
        old.StartAnimation(h!("Opacity"), &fade)?;
        self.blended = Some(std::time::Instant::now());
        self.drawn.set(Some(wr));
        Ok(())
    }

    fn draw(&self, f: &Feed) -> Result<()> {
        let (wr, shown) = dock_rects(self.hwnd, f.s).ok_or_else(|| Error::from(E_FAIL))?;
        let lay = self.lay((wr.right - wr.left).max(1));
        let size = lay.size(((wr.right - wr.left).max(1), (wr.bottom - wr.top).max(1)));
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
        paint(f, (Part::Dock, None), None, &self.surface, (!whole).then_some(&part), at, (part.right - part.left, part.bottom - part.top), lay)?;
        self.drawn.set(Some(shown));
        crate::bevel::refresh(&self.visual);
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
    // The other displays that are copied (a display with no dock on it isn't).
    let others: Vec<std::rc::Rc<std::cell::RefCell<Feed>>> = FEEDS.with(|all| all.borrow().clone());
    for a in areas {
        let Some((wr, shown)) = a.rects() else { continue };
        // Drawn by a copy of a display it's on, or if none of them is, by any.
        let copied = |m: &RECT| overlap(&wr, m);
        if !copied(&f.monitor) && others.iter().any(|o| o.try_borrow().is_ok_and(|o| copied(&o.monitor) && o.ready())) {
            continue;
        }
        if !a.due() && !changed.contains(&(a.hwnd.0 as isize)) {
            continue;
        }
        a.wanted.set(false);
        a.owed.set(false);
        let size = ((wr.right - wr.left).max(1), (wr.bottom - wr.top).max(1));
        if size != a.size.get() {
            a.surface.borrow().0.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
            a.visual.SetSize(windows::Foundation::Numerics::Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
            a.size.set(size);
            a.blank.set(true);
        }
        // (A surface's first draw must be all of it, and a window reaching off its display,
        // as one at the screen's side does with the room round it, is drawn only in part.)
        if a.blank.get() {
            clear(&a.surface.borrow().0)?;
        }
        // Across two displays, each draws its own part. (On one, all of it: past the display's
        // edge its last pixels go on.)
        let displays = displays_under(wr);
        for &m in &displays {
            let on = if displays.len() == 1 { shown } else { RECT { left: shown.left.max(m.left), top: shown.top.max(m.top), right: shown.right.min(m.right), bottom: shown.bottom.min(m.bottom) } };
            if on.right <= on.left || on.bottom <= on.top {
                continue;
            }
            let part = RECT { left: on.left - wr.left, top: on.top - wr.top, right: on.right - wr.left, bottom: on.bottom - wr.top };
            let (at, size) = (POINT { x: on.left - m.left, y: on.top - m.top }, (on.right - on.left, on.bottom - on.top));
            let part = (part.right - part.left < wr.right - wr.left || part.bottom - part.top < wr.bottom - wr.top).then_some(part);
            let lay = if crate::gfx::is_mirrored(a.hwnd) { Lay::Mirrored(wr.right - wr.left) } else { Lay::Straight };
            if m == f.monitor {
                paint(f, (a.part, Some(a.light.get())), None, &a.surface.borrow().0, part.as_ref(), at, size, lay)?;
                a.blank.set(false);
            } else if let Some(other) = others.iter().filter_map(|o| o.try_borrow().ok()).find(|o| o.monitor == m && o.ready()) {
                paint(&other, (a.part, Some(a.light.get())), None, &a.surface.borrow().0, part.as_ref(), at, size, lay)?;
                a.blank.set(false);
            } else {
                // No copy of that display: its wallpaper.
                let wall = OTHER_WALLS.with(|w| w.borrow_mut().entry((m.left, m.top, m.right, m.bottom)).or_insert_with(|| std::rc::Rc::new(Wall::new(m, f.hwnd))).clone());
                if wall.read.get().is_some() {
                    // (If it couldn't be read, this display's copy stands in.)
                    let _ = paint(f, (a.part, Some(a.light.get())), Some(&wall), &a.surface.borrow().0, part.as_ref(), at, size, lay);
                    a.blank.set(false);
                } else {
                    // Drawn again once it's read.
                    a.wanted.set(true);
                }
            }
        }
        crate::bevel::refresh(&a.visual);
    }
    Ok(())
}

/// The displays window rectangle `wr` reaches onto. (All of them: one as large as its display,
/// with the room round it, has every corner off it.)
fn displays_under(wr: RECT) -> Vec<RECT> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
            unsafe { &mut *(list.0 as *mut Vec<RECT>) }.push(mi.rcMonitor);
        }
        true.into()
    }
    let mut found: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(HDC::default(), Some(&wr), Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

/// Draws the part of the display at `at` (display pixels), `size` big, blurred and made more
/// vivid, onto `surface`: over `part` of it (the rest stays as it was), or all of it.
#[allow(clippy::too_many_arguments)]
fn paint(f: &Feed, of: (Part, Option<Option<bool>>), instead: Option<&Wall>, surface: &CompositionDrawingSurface, part: Option<&RECT>, at: POINT, size: (i32, i32), lay: Lay) -> Result<()> {
    let laid = part.map(|p| lay.part(*p));
    let part = laid.as_ref();
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw_part(&interop, part, &mut off, false)?;
        let result = (|| -> Result<()> {
            ctx.SetDpi(96.0, 96.0);
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let screen = match (instead.or(f.wall.as_ref()), &f.last) {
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
            // (`of`: whose glass, and for a pop-up's whether it's light by itself: they go light or
            // dark by the theme, the dock's by what's behind it.)
            let look = f.looks[of.0 as usize];
            e.set(&look, of.1.map_or(look.light, |own| own.unwrap_or(look.panels_light)), f.s)?;
            let output = e.edges.GetOutput()?;
            e.blur.SetInput(0, &screen, true);
            let (x, y) = (at.x as f32, at.y as f32);
            let area = D2D_RECT_F { left: x, top: y, right: x + size.0 as f32, bottom: y + size.1 as f32 };
            ctx.SetTransform(&lay.matrix(off, size));
            ctx.DrawImage(
                &output,
                Some(&D2D_POINT_2F { x: 0.0, y: 0.0 }),
                Some(&area),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_COPY,
            );
            ctx.SetTransform(&windows::Foundation::Numerics::Matrix3x2::identity());
            // Drawn now, and the frame let go of: the capture needs its buffers back.
            let flushed = ctx.Flush(None, None);
            e.blur.SetInput(0, None::<&ID2D1Image>, true);
            flushed?;
            crate::bevel::copied(surface, &ctx, off, part);
            Ok(())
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
        // (By which feed it is: one that's busy just now must not stay behind.)
        FEEDS.with(|f| f.borrow_mut().retain(|f| !std::rc::Rc::ptr_eq(f, &self.feed)));
        self.forget();
        crate::topbar::refresh_affinity();
        if FEEDS.with(|f| f.borrow().is_empty()) {
            // Liquid glass is off: the pop-ups go back to Windows' blur, and to screenshots.
            // The graphics device is kept for next time: a graphics driver may hold on to hundreds
            // of handles and tens of megabytes for every one made, also after it's let go, and
            // displays waking up or a setting changed starts liquid glass afresh.
            AREAS.with(|a| {
                for k in a.borrow().keys() {
                    unsafe {
                        let _ = SetWindowDisplayAffinity(HWND(*k as *mut _), WDA_NONE);
                    }
                }
            });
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
    let _ = session.SetMinUpdateInterval(frames_every(crate::power::follow(), false));
    session.StartCapture()?;
    Ok(session)
}

/// A pop-up showing liquid glass is open on display `monitor`, or about to open somewhere (it needs
/// that display's capture running).
pub fn popups_showing(monitor: RECT) -> bool {
    let feeds = displays_fed();
    AREAS.with(|a| a.borrow().values().filter(|a| a.part != Part::TopBar).any(|a| a.wanted.get() || a.visible() && a.rects().is_none_or(|(_, shown)| copied_from(shown, monitor, &feeds))))
}

/// The displays with a dock that copies them.
fn displays_fed() -> Vec<RECT> {
    FEEDS.with(|f| f.borrow().iter().filter_map(|f| f.try_borrow().ok().map(|f| f.monitor)).collect())
}

/// Whether glass that shows at `shown` is drawn from the copy of `monitor`: it reaches onto that
/// display, or onto none of those that are copied (`feeds`), when any of them will do.
fn copied_from(shown: RECT, monitor: RECT, feeds: &[RECT]) -> bool {
    overlap(&shown, &monitor) || !feeds.iter().any(|f| overlap(&shown, f))
}

#[test]
fn only_the_displays_under_a_panel_are_copied_for_it() {
    let at = |left, top, right, bottom| RECT { left, top, right, bottom };
    let (one, two) = (at(0, 0, 2560, 1440), at(2560, 0, 3640, 1920));
    let feeds = [one, two];
    let menu = at(100, 900, 400, 1380);
    assert!(copied_from(menu, one, &feeds));
    assert!(!copied_from(menu, two, &feeds), "a menu on the first display keeps the second one's copy running");
    // Across the edge between them, each is needed.
    let across = at(2400, 100, 2700, 500);
    assert!(copied_from(across, one, &feeds) && copied_from(across, two, &feeds));
    // On a display without a dock, any copy will do: none may stop.
    let third = at(-1920, 0, -1500, 400);
    assert!(copied_from(third, one, &feeds) && copied_from(third, two, &feeds));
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
fn a_window_larger_than_its_display_is_still_on_it() {
    // (The first display: it holds the desktop's origin.)
    let one = displays_under(RECT { left: 0, top: 0, right: 1, bottom: 1 });
    assert_eq!(one.len(), 1);
    let m = one[0];
    let around = RECT { left: m.left - 30, top: m.top - 30, right: m.right + 30, bottom: m.bottom + 30 };
    assert!(displays_under(around).contains(&m), "{around:?}");
}

#[test]
fn only_what_the_region_shows_is_copied() {
    let window = RECT { left: 100, top: 800, right: 900, bottom: 1000 };
    let region = RECT { left: 200, top: 120, right: 600, bottom: 200 };
    assert_eq!(shown_part(window, region, 10), RECT { left: 290, top: 910, right: 710, bottom: 1010 });
    assert!(holds(&grown(window, 10), &shown_part(window, region, 10)) && !holds(&shown_part(window, region, 10), &window));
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

/// Old screen copies must not come back: a widget's card once showed, for as long as the dock
/// ran, the page that had been on the screen when "Show the dock in recordings" was switched.
#[test]
#[ignore = "Needs interactive Windows composition"]
fn glass_keeps_no_old_copy_of_the_screen() {
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP};
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let window = || CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, 0, 0, 200, 80, None, None, None, None).unwrap();
        let (dock, popup) = (window(), window());
        let gfx = crate::gfx::Gfx::new(&engine, dock).unwrap();
        let c = gfx.compositor.clone();
        let mut copying = Liquid::new(&c, dock, 1.0, false).unwrap();
        let card = area(&c, popup).expect("a pop-up's copy");
        // As if it had been drawn from the screen.
        card.blank.set(false);
        copying.set_paused(true);
        assert!(card.blank.get(), "paused: nothing of the screen is kept");
        assert!(copying.feed.borrow().last.is_none() && copying.feed.borrow().probes.is_empty());
        copying.set_paused(false);
        card.blank.set(false);
        drop(copying);
        assert!(card.blank.get(), "the copy is gone, and so is what it drew");
        assert!(FEEDS.with(|f| f.borrow().is_empty()));
        assert!(area(&c, popup).is_none(), "no liquid glass, no copy");
        // Started again (with the dock in recordings): glass that was made before draws from
        // the same picture as glass made now, so it can't stay with the old one.
        let shown = Liquid::new(&c, dock, 1.0, true).unwrap();
        let again = area(&c, popup).unwrap();
        assert!(std::rc::Rc::ptr_eq(&card, &again));
        assert!(again.wanted.get() && again.blank.get());
        assert!(shown.feed.borrow().wall.is_some() && shown.session.is_none(), "the wallpaper, not the screen");
        drop(shown);
        let _ = DestroyWindow(popup);
        let _ = DestroyWindow(dock);
    }
}
