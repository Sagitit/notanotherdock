//! Liquid glass drawn by a pixel shader on the graphics card (`lens.hlsl`): a picture of the
//! screen behind a piece of glass, bent at its edge, frosted and coloured. For the cards on the
//! desktop, which are pictures themselves. (All other glass is bent by Windows as it moves: see
//! `slab`.) Also: whether glass is light or dark for what's behind it.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use crate::material::{Part, PARTS};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::*;

/// How the glass looks, the same for every piece.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// The frost (px at 100%), the colour strength and how far the edge bends, as the settings
    /// have them, and how much is taken off a bright backdrop (dark glass) or mixed in (light).
    pub blur: f32,
    pub vivid: f32,
    pub bend: f32,
    pub dim: f32,
    pub mist: f32,
    pub milk: f32,
    /// Light glass on the dock, under dark words.
    pub light: bool,
    /// The same for the pop-ups.
    pub panels_light: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { blur: 1.6, vivid: 1.6, bend: 24.0, dim: 0.3, mist: 0.05, milk: 0.17, light: false, panels_light: false }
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
    /// Colour boost, dimming of what's bright, milkiness, edge glow.
    tone: [f32; 4],
}

/// Everything about how a card `w` by `h`, with corners `radius` round, is drawn at scale `s`.
fn optics(look: Look, radius: f32, w: f32, h: f32, s: f32) -> Optics {
    let half = w.min(h) * 0.5;
    let radius = radius.min(half).max(0.0);
    let band = crate::slab::band(radius, half, s);
    // As soft as it always was, in the wallpaper's own colours (the card's tint goes over it);
    // only its edge is sharp enough to show the bend.
    Optics { radius, band, thick: band * 1.3 * crate::slab::thickness(look.bend), sigma: 22.0 * s, clear: (0.5, 0.0), tone: [1.0, 0.0, 0.0, 0.1] }
}

/// How far outside a piece the screen shows in it, at the widest its bevel gets.
pub fn draws_in(look: Look, s: f32) -> i32 {
    crate::slab::room(s) + (look.blur * s * 3.0).ceil() as i32
}

/// How far from a piece the screen is needed to draw it: the furthest the bevel turns light from,
/// and what the frost draws in.
fn reach(o: &Optics) -> i32 {
    (o.thick * 1.15 + o.sigma * 2.5).ceil() as i32 + 4
}

thread_local! {
    /// Each part's (see `material`).
    static LOOKS: Cell<[Look; PARTS]> = Cell::new([Look::default(); PARTS]);
    static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) };
    /// The shaders couldn't be made: don't try at every picture.
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// The looks every part's glass is drawn with from now on.
pub fn set_look(looks: [Look; PARTS]) {
    LOOKS.set(looks);
}

/// How `part`'s glass looks now.
pub fn look(part: Part) -> Look {
    LOOKS.get()[part as usize]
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
    let o = optics(look(Part::Desktop), radius, under[2] as f32, under[3] as f32, s);
    let device = &backdrop.device;
    let drawn = GPU.with(|g| -> Result<Vec<u8>> {
        let mut g = g.borrow_mut();
        if g.as_ref().is_none_or(|g| g.device != *device) {
            *g = Some(Gpu::new(device).inspect_err(|_| FAILED.set(true))?);
        }
        let (out, (w, h)) = g.as_mut().ok_or_else(|| Error::from(E_FAIL))?.render(&backdrop.texture, under, &o, s, mirrored)?;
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
    clear: [f32; 4],
}

const SHADERS: &str = include_str!("lens.hlsl");

pub(crate) fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let mut code = None;
    let mut errors = None;
    let done = unsafe { D3DCompile(source.as_ptr().cast(), source.len(), s!("glass.hlsl"), None, None, entry, target, 0, 0, &mut code, Some(&mut errors)) };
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
            device.CreateVertexShader(&compile(SHADERS, s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?;
            for (entry, to) in [(s!("down"), &mut down), (s!("blur"), &mut blur), (s!("lens"), &mut lens)] {
                device.CreatePixelShader(&compile(SHADERS, entry, s!("ps_4_0"))?, None, Some(to))?;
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

    /// Draws the picture of a piece over the display pixels `under`. Returns it and its size.
    fn render(&mut self, screen: &ID3D11Texture2D, under: [i32; 4], o: &Optics, s: f32, mirrored: bool) -> Result<(Texture, (u32, u32))> {
        let [left, top, w, h] = under;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { screen.GetDesc(&mut desc) };
        let far = reach(o);
        // The part of the display needed.
        let (x0, y0) = ((left - far).max(0), (top - far).max(0));
        let (x1, y1) = ((left + w + far).min(desc.Width as i32), (top + h + far).min(desc.Height as i32));
        if x1 - x0 < 2 || y1 - y0 < 2 {
            return Err(Error::from(E_FAIL));
        }
        let (rw, rh) = ((x1 - x0) as u32, (y1 - y0) as u32);
        let (hw, hh) = (rw.div_ceil(2), rh.div_ceil(2));
        let size = (w as u32, h as u32);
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
                glass: [0.0, 0.0, w as f32, h as f32],
                origin: [(left - x0) as f32, (top - y0) as f32, rw as f32 - 0.5, rh as f32 - 0.5],
                texel: [1.0 / sharp.w as f32, 1.0 / sharp.h as f32, 0.5 / half[0].w as f32, 0.5 / half[0].h as f32],
                shape: [o.radius, o.band, o.thick, s],
                tone: o.tone,
                clear: [o.clear.0, o.clear.1, if mirrored { 1.0 } else { 0.0 }, 0.0],
                ..Default::default()
            };
            self.pass(&ctx, &self.lens, &c, [Some(&sharp.view), Some(&half[0].view)], &out.target, size);
        }
        Ok((out, size))
    }
}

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
    fn the_bevel_never_passes_the_middle() {
        for (w, h, r, s) in [(600.0, 70.0, 26.0, 1.0), (40.0, 40.0, 20.0, 2.0), (300.0, 12.0, 6.0, 1.25), (9.0, 9.0, 0.0, 1.0)] {
            let o = optics(Look::default(), r, w, h, s);
            assert!(o.band <= w.min(h) * 0.5 + 0.01 && o.radius <= w.min(h) * 0.5, "{o:?}");
            assert!(reach(&o) as f32 >= o.thick);
        }
    }

    #[test]
    fn the_bend_follows_its_slider() {
        // A few steps of bend already show: a few pixels at the edge of a small piece.
        assert!(optics(Look { bend: 3.0, ..Look::default() }, 8.0, 200.0, 36.0, 1.0).thick > 6.0);
        // No bend asked for, none given.
        assert_eq!(optics(Look { bend: 0.0, ..Look::default() }, 20.0, 300.0, 70.0, 1.0).thick, 0.0);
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
            compile(SHADERS, entry, target).unwrap_or_else(|e| panic!("{}: {}", unsafe { entry.display() }, e.message()));
        }
    }
}
