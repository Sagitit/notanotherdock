//! Liquid glass drawn by a pixel shader on the graphics card (`lens.hlsl`): a picture of the
//! screen behind a piece of glass, bent at its edge, frosted and coloured. For glass that stays
//! where it is: the capsules on the top bar and the cards on the desktop. (The dock's own glass
//! and the pop-ups' are bent by Windows as they move: see `slab`.)

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use crate::material::{Part, PARTS};
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindow, IsWindowVisible};
use windows::core::*;

/// What a piece of glass is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A whole card, drawn into a picture of its own.
    Card,
    /// A widget's capsule on the top bar, which has its own blur and shade behind it: only the
    /// bent rim is drawn, and the bar shows through the middle.
    Bar,
}

/// How the glass looks, the same for every piece.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// The frost (px at 100%), the colour strength and how far the edge bends, as the settings
    /// have them, and how much is taken off a bright backdrop (dark glass) or mixed in (light).
    pub blur: f32,
    pub vivid: f32,
    pub bend: f32,
    pub dim: f32,
    pub milk: f32,
    /// Light glass on the dock, under dark words.
    pub light: bool,
    /// The same for the pop-ups.
    pub panels_light: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { blur: 1.6, vivid: 1.6, bend: 24.0, dim: 0.24, milk: 0.18, light: false, panels_light: false }
    }
}

/// The numbers a piece is drawn with: `lens.hlsl`'s constants, but for where things are.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Optics {
    radius: f32,
    band: f32,
    thick: f32,
    /// The frost's spread (px).
    sigma: f32,
    /// How much of the sharp picture shows at the edge and in the middle.
    clear: (f32, f32),
    /// Only the rim is drawn: the live copy underneath is the middle.
    ring: bool,
    /// Colour boost, dimming of what's bright, milkiness, edge glow.
    tone: [f32; 4],
    /// Shadow strength, reach, drop (none here: what's round the glass isn't drawn), and how much of a rim-only piece's edge shows (0: the whole
    /// piece is drawn).
    shade: [f32; 4],
}

/// Everything about how a piece `w` by `h`, with corners `radius` round, is drawn at scale `s`.
fn optics(kind: Kind, look: Look, radius: f32, w: f32, h: f32, s: f32) -> Optics {
    let half = w.min(h) * 0.5;
    let radius = radius.min(half).max(0.0);
    let band = crate::slab::band(radius, half, s);
    let thick = band * 1.3 * crate::slab::thickness(look.bend);
    let light = if kind == Kind::Bar { look.light } else { look.panels_light };
    // One material: the same frost, colour and shade whatever the piece is.
    let sigma = look.blur * s;
    let tone = [look.vivid, if light { 0.0 } else { look.dim }, if light { look.milk } else { 0.0 }, 0.42];
    let rim = if kind == Kind::Bar { 0.6 } else { 0.0 };
    Optics { radius, band, thick, sigma, clear: (0.8, 0.0), ring: true, tone, shade: [0.0, 1.0, 0.0, rim] }
}

/// The nine-grid inset along a side `side` long: the corner, never past the middle.
fn inset(radius: f32, side: f32) -> f32 {
    (radius.ceil() + 2.0).min(((side - 1.0) * 0.5).floor()).max(0.0)
}

/// How far outside a piece the screen shows in it, at the widest its bevel gets.
pub fn draws_in(look: Look, s: f32) -> i32 {
    let band = 24.0 * s;
    let thick = band * 1.3 * (1.0 - (-look.bend.max(0.0) / 5.0).exp());
    (thick * 1.15 + look.blur * s * 3.0).ceil() as i32 + 1
}

/// How far from a piece the screen is needed to draw it: the furthest the bevel turns light from,
/// and what the frost draws in.
fn reach(o: &Optics) -> i32 {
    (o.thick * 1.15 + o.sigma * 2.5).ceil() as i32 + 4
}

struct Piece {
    host: ContainerVisual,
    hwnd: isize,
    part: Part,
    sprite: SpriteVisual,
    nine: CompositionNineGridBrush,
    surface: CompositionDrawingSurface,
    radius: f32,
    s: f32,
    /// Where it rests in its window (px).
    at: Cell<Option<[f32; 4]>>,
    /// What the picture shows now: the display pixels under the piece, and the look.
    painted: Cell<Option<([i32; 4], Look)>>,
    /// The display pixels it was last seen over, and when it last moved.
    seen: Cell<Option<[i32; 4]>>,
    changed: Cell<Instant>,
    /// The display its picture came from.
    drawn: Cell<Option<RECT>>,
    /// Light or dark by itself, whatever the dock is (a capsule on the top bar, whose words
    /// follow the wallpaper under the bar).
    light: Cell<Option<bool>>,
    born: Instant,
    /// Something changed behind it since its picture was drawn, and when that was.
    due: Cell<bool>,
    at_time: Cell<Instant>,
    /// When its picture was last seen not to be black, while the dock was settling in.
    looked: Cell<Option<Instant>>,
    /// Its surface's size and the nine-grid's insets, as last set.
    size: Cell<(u32, u32)>,
    insets: Cell<(f32, f32)>,
}

thread_local! {
    static PIECES: RefCell<Vec<Rc<Piece>>> = const { RefCell::new(Vec::new()) };
    /// Each part's (see `material`).
    static LOOKS: Cell<[Look; PARTS]> = Cell::new([Look::default(); PARTS]);
    static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) };
    /// The shaders couldn't be made: don't try at every picture.
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// The looks every part's pieces are drawn with from now on.
pub fn set_look(looks: [Look; PARTS]) {
    if LOOKS.replace(looks) != looks {
        crate::liquid::nudge();
    }
}

/// Gives the capsule `host` in window `hwnd` a lens: its picture of the bent rim lies over `body`.
/// `radius`: its corners (px).
pub fn add(c: &Compositor, hwnd: HWND, host: &ContainerVisual, body: &SpriteVisual, radius: f32, s: f32) {
    // Glass made anew (a new look, say) replaces its old lens and keeps its place.
    let was = remove(host);
    if crate::access::opaque() || FAILED.get() {
        return;
    }
    let made = (|| -> Result<Piece> {
        let device = crate::liquid::graphics().ok_or_else(|| Error::from(E_FAIL))?;
        let surface = device.CreateDrawingSurface(
            windows::Foundation::Size { Width: 1.0, Height: 1.0 },
            windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized,
            windows::Graphics::DirectX::DirectXAlphaMode::Premultiplied,
        )?;
        let source = c.CreateSurfaceBrushWithSurface(&surface)?;
        source.SetStretch(CompositionStretch::Fill)?;
        let nine = c.CreateNineGridBrush()?;
        nine.SetSource(&source)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&nine)?;
        sprite.SetRelativeSizeAdjustment(crate::gfx::v2(1.0, 1.0))?;
        sprite.SetIsVisible(false)?;
        host.Children()?.InsertAbove(&sprite, body)?;
        Ok(Piece {
            host: host.clone(),
            hwnd: hwnd.0 as isize,
            part: Part::of(hwnd),
            sprite,
            nine,
            surface,
            radius,
            s,
            at: Cell::new(was.as_ref().and_then(|p| p.at.get())),
            painted: Cell::new(None),
            seen: Cell::new(None),
            changed: Cell::new(Instant::now()),
            drawn: Cell::new(None),
            light: Cell::new(was.as_ref().and_then(|p| p.light.get())),
            born: Instant::now(),
            due: Cell::new(false),
            at_time: Cell::new(Instant::now()),
            looked: Cell::new(None),
            size: Cell::new((0, 0)),
            insets: Cell::new((-1.0, -1.0)),
        })
    })();
    match made {
        Ok(piece) => {
            if let Ok(mut at) = SETTLING.lock() {
                at.get_or_insert_with(Instant::now);
            }
            PIECES.with(|p| p.borrow_mut().push(Rc::new(piece)));
            crate::liquid::nudge();
        }
        Err(e) => {
            crate::health::log(&format!("liquid glass: a piece has no lens: {}", e.message()));
        }
    }
}

/// Takes `host`'s lens away, if it has one.
fn remove(host: &ContainerVisual) -> Option<Rc<Piece>> {
    let piece = PIECES.with(|p| {
        let mut p = p.borrow_mut();
        let i = p.iter().position(|p| p.host == *host)?;
        Some(p.remove(i))
    })?;
    if let Ok(children) = host.Children() {
        let _ = children.Remove(&piece.sprite);
    }
    Some(piece)
}

/// `host`'s glass is no longer liquid: no lens on it.
pub fn forget(host: &ContainerVisual) {
    remove(host);
}

/// `host`'s glass is light (under dark words) or dark, whatever the dock's is.
pub fn light(host: &ContainerVisual, light: bool) {
    let changed = PIECES.with(|p| p.borrow().iter().find(|p| p.host == *host).is_some_and(|p| p.light.replace(Some(light)) != Some(light)));
    if changed {
        crate::liquid::nudge();
    }
}

/// The windows other than docks and pop-ups that have glass of their own (the top bar), to be
/// watched for changes behind them.
pub fn windows_of_their_own() -> Vec<isize> {
    let mut all: Vec<isize> = PIECES.with(|p| p.borrow().iter().map(|p| p.hwnd).collect());
    all.sort_unstable();
    all.dedup();
    all
}

/// The glass now in window `hwnd` is on its way out (the window is being built afresh): it
/// keeps the pictures it has for as long as it shows, and is never drawn again.
pub fn retire(hwnd: HWND) {
    PIECES.with(|p| p.borrow_mut().retain(|p| p.hwnd != hwnd.0 as isize));
}

/// Throws away pictures from the lost capture, leaving the other displays' glass alone.
pub fn discard(monitor: Option<RECT>) {
    PIECES.with(|p| {
        for piece in p.borrow().iter() {
            if monitor.is_none() || piece.drawn.get() == monitor {
                piece.forget();
            }
        }
    });
    GPU.with(|g| {
        if let Ok(mut g) = g.try_borrow_mut()
            && let Some(g) = g.as_mut()
        {
            (g.sharp, g.half, g.out) = (None, None, None);
        }
    });
    crate::liquid::nudge();
}

/// What the lenses are drawn from is a new picture altogether: all of them are out of date.
pub fn stale() {
    PIECES.with(|p| p.borrow().iter().for_each(|p| p.painted.set(None)));
}

/// Since when the screen may still be coming together: from the first lens (at sign-in, say)
/// and from every wake. A picture drawn then can be of a black screen, seen as a thick black
/// band inside every piece's edge until something behind it changes.
static SETTLING: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
const SETTLING_IN: Duration = Duration::from_secs(120);
/// An edge came out black since [`take_black`] was last asked.
static BLACK: AtomicBool = AtomicBool::new(false);

fn settling() -> Option<Duration> {
    SETTLING.lock().ok()?.map(|at| at.elapsed()).filter(|t| *t < SETTLING_IN)
}

/// The PC is back from sleep.
pub fn woke() {
    if let Ok(mut at) = SETTLING.lock() {
        *at = Some(Instant::now());
    }
    // (Pictures from before may give way to black ones: each is looked at again.)
    PIECES.with(|p| p.borrow().iter().for_each(|p| p.looked.set(None)));
}

/// Called every few seconds: while settling in, every picture is drawn afresh. `black`: one was
/// held back since the last call, so it's drawn again even if settling in has just ended.
pub fn settle_in(black: bool) {
    if black || settling().is_some() {
        // (Due, not stale: a stale picture would fade in anew, which shows.)
        PIECES.with(|p| p.borrow().iter().for_each(|p| p.due.set(true)));
        crate::liquid::nudge();
    }
}

/// Whether an edge has been drawn black: the screen copy it came from may be an old black one.
pub fn take_black() -> bool {
    BLACK.swap(false, Ordering::Relaxed)
}

/// While settling in: whether `piece`'s new picture is black where it shows, and so isn't to be
/// put up. (A truly black wallpaper reads the same: the plain glass shown instead is black there
/// too, and after two minutes the picture goes up as it is.)
fn came_out_black(device: &ID3D11Device, texture: &ID3D11Texture2D, size: (u32, u32), piece: &Piece) -> bool {
    let Some(age) = settling() else { return false };
    // (Reading waits for the graphics card: a picture seen to be right is trusted for a second.)
    if piece.looked.get().is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
        return false;
    }
    let black = read_back(device, texture, size).is_ok_and(|pixels| black_edge(&pixels));
    piece.looked.set((!black).then(Instant::now));
    if black && !BLACK.swap(true, Ordering::Relaxed) {
        crate::health::log(&format!("liquid glass: an edge came out black, {} s after starting or waking", age.as_secs()));
    }
    black
}

/// Whether the parts of a picture (BGRA) that show are all but black.
fn black_edge(pixels: &[u8]) -> bool {
    let showing: Vec<u8> = pixels.chunks_exact(4).filter(|p| p[3] > 200).flatten().copied().collect();
    brightness(&showing).is_some_and(|b| b < 0.03)
}

#[test]
fn a_black_edge_is_told_from_a_dark_one() {
    let black = [0u8, 0, 0, 255].repeat(4);
    let dusk = [30u8, 20, 15, 255].repeat(4);
    assert!(black_edge(&black) && !black_edge(&dusk));
    // Nothing shows: nothing to tell.
    assert!(!black_edge(&[0u8; 16]));
}

/// The first `size` pixels of `texture`, waited for.
fn read_back(device: &ID3D11Device, texture: &ID3D11Texture2D, (w, h): (u32, u32)) -> Result<Vec<u8>> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe {
        texture.GetDesc(&mut desc);
        (desc.Width, desc.Height, desc.Usage, desc.BindFlags, desc.CPUAccessFlags) = (w, h, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
        let mut copy = None;
        device.CreateTexture2D(&desc, None, Some(&mut copy))?;
        let copy = copy.ok_or_else(|| Error::from(E_FAIL))?;
        let ctx = device.GetImmediateContext()?;
        let part = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
        ctx.CopySubresourceRegion(&copy, 0, 0, 0, 0, texture, 0, Some(&part));
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            pixels.extend_from_slice(std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), w as usize * 4));
        }
        ctx.Unmap(&copy, 0);
        Ok(pixels)
    }
}

/// The capsule `host` rests at `rect` (x, y, width, height, px) in its window.
pub fn place(host: &ContainerVisual, rect: [f32; 4]) {
    let moved = PIECES.with(|p| {
        p.borrow().iter().find(|p| p.host == *host).is_some_and(|p| {
            let moved = p.at.replace(Some(rect)) != Some(rect);
            if moved {
                p.changed.set(Instant::now());
            }
            moved
        })
    });
    if moved {
        crate::liquid::nudge_later(SETTLE);
    }
}

impl Piece {
    /// Throws its picture away: it's of something that may be gone.
    fn forget(&self) {
        if self.drawn.take().is_none() {
            return;
        }
        let _ = self.sprite.SetIsVisible(false);
        self.painted.set(None);
        self.due.set(false);
    }
}

/// Forgets the pieces that have gone.
fn prune() {
    PIECES.with(|p| {
        p.borrow_mut().retain(|p| unsafe { IsWindow(HWND(p.hwnd as *mut _)) }.as_bool() && (p.host.Parent().is_ok() || p.born.elapsed() < Duration::from_secs(2)));
    });
}

/// The display's picture the lenses are drawn from, and where the display is on the screen.
pub struct Screen<'a> {
    pub texture: &'a ID3D11Texture2D,
    pub monitor: RECT,
}

/// A piece that just moved is drawn once it has stayed put this long, past the end of any glide:
/// drawing during a movement costs the screen a frame.
const SETTLE: Duration = Duration::from_millis(100);

/// Draws the pictures that are out of date, for the pieces on `screen`'s display: all of window
/// `changed`'s (something changed behind it), and any that rest somewhere new. True while some
/// wait for their piece to stop moving (ask again shortly).
pub fn paint(device: &ID3D11Device, screen: &Screen, changed: &[isize]) -> bool {
    if FAILED.get() {
        return false;
    }
    prune();
    let pieces: Vec<Rc<Piece>> = PIECES.with(|p| p.borrow().clone());
    let looks = LOOKS.get();
    let mut waiting = false;
    let m = screen.monitor;
    for piece in pieces {
        // A window that's out of sight keeps no picture: it would be an old one by the time
        // it shows again.
        if !unsafe { IsWindowVisible(HWND(piece.hwnd as *mut _)) }.as_bool() {
            piece.forget();
            continue;
        }
        let Some([x, y, w, h]) = piece.at.get() else { continue };
        if w < 4.0 || h < 4.0 {
            continue;
        }
        let mut window = RECT::default();
        if unsafe { GetWindowRect(HWND(piece.hwnd as *mut _), &mut window) }.is_err() {
            continue;
        }
        // The display pixels under it.
        // (In Arabic the window is mirrored: places in it are counted from its right edge, and
        // what's drawn in it shows flipped.)
        let mirrored = crate::gfx::is_mirrored(HWND(piece.hwnd as *mut _));
        let across = if mirrored { window.right - (x + w).round() as i32 } else { window.left + x.round() as i32 };
        let (left, top) = (across - m.left, window.top + y.round() as i32 - m.top);
        let under = [left, top, w.round() as i32, h.round() as i32];
        let centre = (left + under[2] / 2, top + under[3] / 2);
        if centre.0 < 0 || centre.1 < 0 || centre.0 >= m.right - m.left || centre.1 >= m.bottom - m.top {
            continue;
        }
        // (Its window may be what moves it, sliding the dock away, say: that counts too.)
        if piece.seen.replace(Some(under)).is_some_and(|was| was != under) {
            piece.changed.set(Instant::now());
        }
        let look = looks[piece.part as usize];
        let look = match piece.light.get() {
            Some(light) => Look { light, ..look },
            None => look,
        };
        let painted = piece.painted.get();
        if changed.contains(&piece.hwnd) {
            piece.due.set(true);
        }
        if painted == Some((under, look)) {
            if !piece.due.get() {
                continue;
            }
            // (While what's behind keeps changing, a video say: as often as the live copy is.)
            if piece.at_time.get().elapsed() < crate::liquid::pace() {
                waiting = true;
                continue;
            }
        }
        // On the move: drawn again once it rests.
        if painted.is_some_and(|(was, l)| l == look && was != under) && piece.changed.get().elapsed() < SETTLE {
            let _ = piece.sprite.SetIsVisible(false);
            piece.painted.set(Some(([i32::MIN; 4], look)));
            waiting = true;
            continue;
        }
        match draw(device, screen.texture, &piece, under, mirrored, look) {
            Ok(true) => {}
            // Black: plain glass for now, and the bend comes once there's a picture.
            Ok(false) => {
                piece.forget();
                piece.painted.set(Some((under, look)));
                piece.due.set(false);
                piece.at_time.set(Instant::now());
                continue;
            }
            Err(e) => {
                crate::health::log(&format!("liquid glass: a lens couldn't be drawn: {}", e.message()));
                return false;
            }
        }
        piece.painted.set(Some((under, look)));
        piece.drawn.set(Some(m));
        piece.due.set(false);
        piece.at_time.set(Instant::now());
        let _ = piece.sprite.SetIsVisible(true);
    }
    waiting
}

/// A display's wallpaper on the graphics card, for glass drawn into a picture of one's own (the
/// desktop's cards, which are pictures on their windows).
pub struct Backdrop {
    device: ID3D11Device,
    texture: ID3D11Texture2D,
}

/// The wallpaper of the display `monitor` as it is, sharp. None without Liquid glass running.
pub fn backdrop(monitor: RECT) -> Option<Backdrop> {
    let device = crate::liquid::d3d()?;
    // (Read on a thread of its own: it uses COM and waits on WinRT calls.)
    let picture = std::thread::spawn(move || unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        let p = crate::mica::sharp(monitor).ok();
        windows::Win32::System::Com::CoUninitialize();
        p
    })
    .join()
    .ok()??;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: picture.w,
        Height: picture.h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: picture.pixels.as_ptr().cast(), SysMemPitch: picture.w * 4, SysMemSlicePitch: 0 };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }.ok()?;
    Some(Backdrop { device, texture: texture? })
}

/// The glass of a card over `under` (x, y, width, height, display pixels) of `backdrop`, its
/// corners `radius` px round, not yet tinted: premultiplied BGRA, `width` by `height`.
pub fn still(backdrop: &Backdrop, under: [i32; 4], radius: f32, s: f32, mirrored: bool) -> Option<Vec<u8>> {
    if FAILED.get() || under[2] < 4 || under[3] < 4 {
        return None;
    }
    let look = LOOKS.get()[Part::Desktop as usize];
    let mut o = optics(Kind::Card, look, radius, under[2] as f32, under[3] as f32, s);
    // A desktop card is as soft as it always was, in the wallpaper's own colours (the card's tint
    // goes over it); only its edge is sharp enough to show the bend.
    o.sigma = 22.0 * s;
    o.clear = (0.5, 0.0);
    o.tone = [1.0, 0.0, 0.0, 0.3];
    // (A picture by itself: the whole card is drawn.)
    o.ring = false;
    let device = &backdrop.device;
    let drawn = GPU.with(|g| -> Result<Vec<u8>> {
        let mut g = g.borrow_mut();
        if g.as_ref().is_none_or(|g| g.device != *device) {
            *g = Some(Gpu::new(device).inspect_err(|_| FAILED.set(true))?);
        }
        let (out, (w, h)) = g.as_mut().ok_or_else(|| Error::from(E_FAIL))?.render(&backdrop.texture, under, 0, &o, s, mirrored)?;
        read_back(device, &out.texture, (w, h))
    });
    drawn.inspect_err(|e| crate::health::log(&format!("liquid glass: a card couldn't be drawn: {}", e.message()))).ok()
}

/// The graphics card's part: the shaders, and the textures they work in (grown as needed).
struct Gpu {
    device: ID3D11Device,
    vs: ID3D11VertexShader,
    down: ID3D11PixelShader,
    blur: ID3D11PixelShader,
    lens: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    /// The copy of the screen round the piece.
    sharp: Option<Texture>,
    /// Two half-size ones the frost is made in.
    half: Option<[Texture; 2]>,
    /// The piece's picture.
    out: Option<Texture>,
}

#[derive(Clone)]
struct Texture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    target: ID3D11RenderTargetView,
    w: u32,
    h: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    take: [f32; 4],
    step: [f32; 4],
    glass: [f32; 4],
    origin: [f32; 4],
    texel: [f32; 4],
    shape: [f32; 4],
    tone: [f32; 4],
    shade: [f32; 4],
    clear: [f32; 4],
}

const SHADERS: &str = include_str!("lens.hlsl");

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code = None;
    let mut errors = None;
    let done = unsafe { D3DCompile(SHADERS.as_ptr().cast(), SHADERS.len(), s!("lens.hlsl"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
    let bytes = |b: &ID3DBlob| unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()) }.to_vec();
    match (done, code) {
        (Ok(()), Some(code)) => Ok(bytes(&code)),
        (done, _) => {
            if let Some(e) = errors {
                crate::health::log(&format!("liquid glass shader: {}", String::from_utf8_lossy(&bytes(&e))));
            }
            Err(done.err().unwrap_or_else(|| Error::from(E_FAIL)))
        }
    }
}

impl Gpu {
    fn new(device: &ID3D11Device) -> Result<Gpu> {
        unsafe {
            let (mut vs, mut down, mut blur, mut lens) = (None, None, None, None);
            device.CreateVertexShader(&compile(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?;
            for (entry, to) in [(s!("down"), &mut down), (s!("blur"), &mut blur), (s!("lens"), &mut lens)] {
                device.CreatePixelShader(&compile(entry, s!("ps_4_0"))?, None, Some(to))?;
            }
            let mut constants = None;
            let desc = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Constants>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            device.CreateBuffer(&desc, None, Some(&mut constants))?;
            let mut sampler = None;
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let (Some(vs), Some(down), Some(blur), Some(lens), Some(constants), Some(sampler)) = (vs, down, blur, lens, constants, sampler) else { return Err(Error::from(E_FAIL)) };
            Ok(Gpu { device: device.clone(), vs, down, blur, lens, constants, sampler, sharp: None, half: None, out: None })
        }
    }

    /// `slot`'s texture, at least `w` by `h`.
    fn room(device: &ID3D11Device, slot: &mut Option<Texture>, w: u32, h: u32) -> Result<Texture> {
        if let Some(t) = slot.as_ref().filter(|t| t.w >= w && t.h >= h) {
            return Ok(t.clone());
        }
        let (w, h) = (w.max(slot.as_ref().map_or(0, |t| t.w)).next_multiple_of(64), h.max(slot.as_ref().map_or(0, |t| t.h)).next_multiple_of(64));
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let (mut texture, mut view, mut target) = (None, None, None);
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let t = texture.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
            device.CreateShaderResourceView(t, None, Some(&mut view))?;
            device.CreateRenderTargetView(t, None, Some(&mut target))?;
        }
        let (Some(texture), Some(view), Some(target)) = (texture, view, target) else { return Err(Error::from(E_FAIL)) };
        let made = Texture { texture, view, target, w, h };
        *slot = Some(made.clone());
        Ok(made)
    }

    /// Fills `size` of `to` with what `shader` makes of `from`.
    unsafe fn pass(&self, ctx: &ID3D11DeviceContext, shader: &ID3D11PixelShader, constants: &Constants, from: [Option<&ID3D11ShaderResourceView>; 2], to: &ID3D11RenderTargetView, size: (u32, u32)) {
        unsafe {
            ctx.UpdateSubresource(&self.constants, 0, None, (constants as *const Constants).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
            ctx.OMSetBlendState(None, None, u32::MAX);
            ctx.OMSetDepthStencilState(None, 0);
            ctx.RSSetState(None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.GSSetShader(None, None);
            ctx.PSSetShader(shader, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.PSSetShaderResources(0, Some(&[from[0].cloned(), from[1].cloned()]));
            ctx.Draw(3, 0);
            // (Let go: the next pass draws into what this one read.)
            ctx.PSSetShaderResources(0, Some(&[None, None]));
            ctx.OMSetRenderTargets(Some(&[None]), None);
        }
    }

    /// Draws the picture of a piece over the display pixels `under`, `m` of room round it.
    /// Returns it and its size.
    fn render(&mut self, screen: &ID3D11Texture2D, under: [i32; 4], m: i32, o: &Optics, s: f32, mirrored: bool) -> Result<(Texture, (u32, u32))> {
        let [left, top, w, h] = under;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { screen.GetDesc(&mut desc) };
        let far = reach(o).max(m);
        // The part of the display needed.
        let (x0, y0) = ((left - far).max(0), (top - far).max(0));
        let (x1, y1) = ((left + w + far).min(desc.Width as i32), (top + h + far).min(desc.Height as i32));
        if x1 - x0 < 2 || y1 - y0 < 2 {
            return Err(Error::from(E_FAIL));
        }
        let (rw, rh) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let (hw, hh) = (rw.div_ceil(2), rh.div_ceil(2));
        let size = ((w + 2 * m) as u32, (h + 2 * m) as u32);
        let device = self.device.clone();
        let sharp = Self::room(&device, &mut self.sharp, rw, rh)?;
        let half = match self.half.as_ref().filter(|t| t[0].w >= hw && t[0].h >= hh) {
            Some(t) => t.clone(),
            None => {
                let was = self.half.take();
                let (mut a, mut b) = (was.as_ref().map(|t| t[0].clone()), was.map(|t| t[1].clone()));
                let made = [Self::room(&device, &mut a, hw, hh)?, Self::room(&device, &mut b, hw, hh)?];
                self.half = Some(made.clone());
                made
            }
        };
        let out = Self::room(&device, &mut self.out, size.0, size.1)?;
        unsafe {
            let ctx = device.GetImmediateContext()?;
            let part = D3D11_BOX { left: x0 as u32, top: y0 as u32, front: 0, right: x1 as u32, bottom: y1 as u32, back: 1 };
            ctx.CopySubresourceRegion(&sharp.texture, 0, 0, 0, 0, screen, 0, Some(&part));
            let mut c = Constants::default();
            // Half size, then the blur across and down.
            c.take = [0.0, 0.0, 2.0 / sharp.w as f32, 2.0 / sharp.h as f32];
            // (The textures are kept and may be bigger: nothing is read past the copied part.)
            c.step = [(rw as f32 - 0.5) / sharp.w as f32, (rh as f32 - 0.5) / sharp.h as f32, 0.0, 0.0];
            self.pass(&ctx, &self.down, &c, [Some(&sharp.view), None], &half[0].target, (hw, hh));
            let sigma = o.sigma * 0.5;
            if sigma >= 0.3 {
                let last = [(hw as f32 - 0.5) / half[0].w as f32, (hh as f32 - 0.5) / half[0].h as f32];
                c.take = [last[0], last[1], 1.0 / half[0].w as f32, 1.0 / half[0].h as f32];
                c.step = [1.0 / half[0].w as f32, 0.0, sigma, 0.0];
                self.pass(&ctx, &self.blur, &c, [Some(&half[0].view), None], &half[1].target, (hw, hh));
                c.take = [last[0], last[1], 1.0 / half[1].w as f32, 1.0 / half[1].h as f32];
                c.step = [0.0, 1.0 / half[1].h as f32, sigma, 0.0];
                self.pass(&ctx, &self.blur, &c, [Some(&half[1].view), None], &half[0].target, (hw, hh));
            }
            let c = Constants {
                glass: [m as f32, m as f32, w as f32, h as f32],
                origin: [(left - m - x0) as f32, (top - m - y0) as f32, rw as f32 - 0.5, rh as f32 - 0.5],
                texel: [1.0 / sharp.w as f32, 1.0 / sharp.h as f32, 0.5 / half[0].w as f32, 0.5 / half[0].h as f32],
                shape: [o.radius, o.band, o.thick, s],
                tone: o.tone,
                shade: o.shade,
                clear: [o.clear.0, o.clear.1, if mirrored { 1.0 } else { 0.0 }, if o.ring { 1.0 } else { 0.0 }],
                ..Default::default()
            };
            self.pass(&ctx, &self.lens, &c, [Some(&sharp.view), Some(&half[0].view)], &out.target, size);
        }
        Ok((out, size))
    }
}

/// Draws `piece`'s picture of what's in `screen` under it, and puts it on its surface.
/// False: it came out black and wasn't put there (see [`came_out_black`]).
fn draw(device: &ID3D11Device, screen: &ID3D11Texture2D, piece: &Piece, under: [i32; 4], mirrored: bool, look: Look) -> Result<bool> {
    let (w, h) = (under[2] as f32, under[3] as f32);
    let o = optics(Kind::Bar, look, piece.radius, w, h, piece.s);
    let (picture, size) = GPU.with(|g| -> Result<_> {
        let mut g = g.borrow_mut();
        if g.as_ref().is_none_or(|g| g.device != *device) {
            *g = Some(Gpu::new(device).inspect_err(|_| FAILED.set(true))?);
        }
        g.as_mut().ok_or_else(|| Error::from(E_FAIL))?.render(screen, under, 0, &o, piece.s, mirrored)
    })?;
    if came_out_black(device, &picture.texture, size, piece) {
        return Ok(false);
    }
    // (Both only when they change: each is work for Windows, on every picture otherwise.)
    if piece.size.get() != size {
        piece.surface.Resize(windows::Graphics::SizeInt32 { Width: size.0 as i32, Height: size.1 as i32 })?;
        piece.size.set(size);
    }
    let (across, down) = (inset(o.radius, w), inset(o.radius, h));
    if piece.insets.replace((across, down)) != (across, down) {
        piece.nine.SetInsetsWithValues(across, down, across, down)?;
    }
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = piece.surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, false)?;
        let done = (|| -> Result<()> {
            ctx.SetDpi(96.0, 96.0);
            let dxgi: IDXGISurface = picture.texture.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bitmap = ctx.CreateBitmapFromDxgiSurface(&dxgi, Some(&props))?;
            let part = D2D_RECT_F { left: 0.0, top: 0.0, right: size.0 as f32, bottom: size.1 as f32 };
            ctx.DrawImage(&bitmap, Some(&D2D_POINT_2F { x: off.x as f32, y: off.y as f32 }), Some(&part), D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_COMPOSITE_MODE_BOUNDED_SOURCE_COPY);
            // (Drawn now: the next piece draws into the same texture.)
            ctx.Flush(None, None)
        })();
        drawing.end()?;
        done.map(|()| true)
    }
}

/// The pop-up that opened last is over a pale backdrop.
static POPUP_PALE: AtomicBool = AtomicBool::new(false);

/// The open pop-ups are the light ones (see [`popup_over`]).
pub fn popup_pale() -> bool {
    POPUP_PALE.load(Ordering::Relaxed)
}

/// A pop-up is about to open with its panel at `panel` (screen pixels): light over a pale
/// backdrop, and it stays as it opened, whatever moves behind it.
pub fn popup_over(panel: RECT) {
    let now = crate::liquid::brightness(panel).is_some_and(|b| b > PALE_ABOVE || (b > DARK_BELOW && pale()));
    POPUP_PALE.store(now, Ordering::Relaxed);
}

/// How bright what's behind the dock is, to switch the glass between dark and light: see
/// [`judge`].
static PALE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static WATCH: Cell<Watch> = Cell::new(Watch::default());
}

/// What `judge` remembers between looks.
#[derive(Clone, Copy, Default)]
struct Watch {
    /// The brightness, evened out over time, and when it was last looked at.
    even: Option<(f32, Instant)>,
    leaning: Option<Instant>,
    turned: Option<Instant>,
}

/// The wallpaper (or whatever is behind the dock) is so pale that the glass and its words are
/// the light ones.
pub fn pale() -> bool {
    PALE.load(Ordering::Relaxed)
}

/// Turns light above this mean brightness, and dark again below the other: far apart, so a
/// backdrop near either doesn't switch to and fro.
const PALE_ABOVE: f32 = 0.70;
const DARK_BELOW: f32 = 0.58;
/// The new brightness has to last this long, and the glass keeps a look at least this long: a
/// video or a window dragged past doesn't make it flicker.
const STEADY: Duration = Duration::from_millis(1200);
const HOLD: Duration = Duration::from_secs(4);
/// How fast the brightness that counts follows the one seen.
const EVEN: f32 = 0.8;

/// Whether glass that is `pale` now should be the other way over a backdrop this bright (0 to 1).
fn turns(pale: bool, brightness: f32) -> bool {
    if pale { brightness < DARK_BELOW } else { brightness > PALE_ABOVE }
}

/// The mean brightness of premultiplied BGRA pixels.
pub fn brightness(pixels: &[u8]) -> Option<f32> {
    let mut sum = 0u64;
    let mut n = 0u64;
    for p in pixels.chunks_exact(4) {
        sum += 29 * p[0] as u64 + 150 * p[1] as u64 + 77 * p[2] as u64;
        n += 1;
    }
    (n > 0).then(|| sum as f32 / (n * 256 * 255) as f32)
}

/// What's behind the dock is this bright now. True while a change is being waited out (look
/// again shortly).
pub fn judge(brightness: f32) -> bool {
    let (mut watch, now) = (WATCH.get(), Instant::now());
    let turn = watch.look(PALE.load(Ordering::Relaxed), brightness, now);
    WATCH.set(watch);
    if turn == Some(true) {
        PALE.fetch_xor(true, Ordering::Relaxed);
        crate::request_theme_refresh();
    }
    turn == Some(false)
}

impl Watch {
    /// Takes in one look at glass that is `pale` now. `Some(true)`: it should turn over now;
    /// `Some(false)`: it may soon, look again; `None`: all is well.
    fn look(&mut self, pale: bool, brightness: f32, now: Instant) -> Option<bool> {
        let even = match self.even {
            None => brightness,
            // (A long pause counts as a short one: looks only come when something changes.)
            Some((even, at)) => even + (brightness - even) * (1.0 - (-now.duration_since(at).as_secs_f32().min(0.1) / EVEN).exp()),
        };
        self.even = Some((even, now));
        if !turns(pale, even) {
            self.leaning = None;
            // (Still on its way to the other side of the line?)
            return turns(pale, brightness).then_some(false);
        }
        let since = *self.leaning.get_or_insert(now);
        if now.duration_since(since) < STEADY || self.turned.is_some_and(|t| now.duration_since(t) < HOLD) {
            return Some(false);
        }
        (self.leaning, self.turned) = (None, Some(now));
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bevel_never_passes_the_middle_and_the_grid_keeps_it() {
        for (w, h, r, s) in [(600.0, 70.0, 26.0, 1.0), (40.0, 40.0, 20.0, 2.0), (300.0, 12.0, 6.0, 1.25), (9.0, 9.0, 0.0, 1.0)] {
            for kind in [Kind::Bar, Kind::Card] {
                let o = optics(kind, Look::default(), r, w, h, s);
                assert!(o.band <= w.min(h) * 0.5 + 0.01 && o.radius <= w.min(h) * 0.5, "{o:?}");
                assert!(2.0 * inset(o.radius, w) < w && 2.0 * inset(o.radius, h) < h);
                assert!(reach(&o) as f32 >= o.thick);
            }
        }
    }

    #[test]
    fn dark_glass_dims_and_the_bend_follows_its_slider() {
        let dark = Look::default();
        let light = Look { light: true, panels_light: true, ..dark };
        assert!(optics(Kind::Bar, dark, 20.0, 300.0, 70.0, 1.0).tone[1] > 0.0);
        assert_eq!(optics(Kind::Bar, light, 20.0, 300.0, 70.0, 1.0).tone[1], 0.0);
        // A few steps of bend already show: a few pixels at the edge of a small piece.
        assert!(optics(Kind::Bar, Look { bend: 3.0, ..dark }, 8.0, 200.0, 36.0, 1.0).thick > 6.0);
        // No bend asked for, none given.
        assert_eq!(optics(Kind::Bar, Look { bend: 0.0, ..dark }, 20.0, 300.0, 70.0, 1.0).thick, 0.0);
    }

    #[test]
    fn a_pale_backdrop_turns_the_glass_light_and_stays_until_it_is_clearly_darker() {
        assert!(turns(false, 0.9) && !turns(false, 0.65));
        assert!(!turns(true, 0.65) && turns(true, 0.4));
        let white = [255u8; 16];
        let black = [0u8, 0, 0, 255].repeat(4);
        assert!(brightness(&white).is_some_and(|b| b > 0.99));
        assert!(brightness(&black).is_some_and(|b| b < 0.01));
        assert_eq!(brightness(&[]), None);
    }

    #[test]
    #[cfg(windows)]
    fn windows_compiles_the_lens_shaders() {
        for (entry, target) in [(s!("vs"), s!("vs_4_0")), (s!("down"), s!("ps_4_0")), (s!("blur"), s!("ps_4_0")), (s!("lens"), s!("ps_4_0"))] {
            compile(entry, target).unwrap_or_else(|e| panic!("{}: {}", unsafe { entry.display() }, e.message()));
        }
    }
}
