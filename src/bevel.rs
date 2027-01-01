//! The bend of liquid glass drawn by a shader. `slab` bends it with Windows' own means instead: where
//! the settings file says `"liquid_shader": false`, and where the shader doesn't work.
//!
//! Windows' compositor takes no shaders, and it is what moves the dock's pieces, so neither can do it
//! all. The middle of a piece is straight: the compositor shows it from the live copy as ever, right
//! in every picture however the piece moves. Only the bent edge is drawn here, each pixel from the one
//! place the light there comes from, and so as one picture with nothing half-clear over it.
//!
//! It's drawn when the copy behind it changes, in the same commit, and when the piece moves or grows.
//! That it does is told by Windows: a tracker works out the same sums the straight middle is placed
//! by, and reports each change of them. At rest there are none and nothing runs.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use crate::slab::{Part, Place};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::SizeInt32;
use windows::System::{DispatcherQueue, DispatcherQueueHandler, DispatcherQueuePriority};
use windows::UI::Composition::Interactions::*;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows::core::*;

/// The edge of the slab in section is a quarter of a circle: `deep` px in from the edge, light comes
/// from up to `amount` px further in, and straight from behind past `band`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bevel {
    amount: f32,
    band: f32,
}

impl Bevel {
    /// For a piece `least` px across at its narrowest, at display scale `s`; `k`: how thick it is.
    fn of(least: f32, s: f32, k: f32) -> Bevel {
        let h = (least / s).max(4.0);
        Bevel { amount: (0.8 * h).min(60.0) * s * k, band: (0.25 * h).clamp(2.0, 20.0) * s }
    }
}

/// A corner turns light towards the middle of a corner this much rounder than it is.
const WIDER: f32 = 1.53;
/// How many of Windows' pictures ahead a moving edge is drawn for: what's drawn now shows then.
const AHEAD: f32 = 1.0;
/// An edge drawn for a place this far (px at 100%) from where the piece is by now begins to fade, and is
/// gone at the other.
const LATE: (f32, f32) = (3.0, 12.0);
/// A piece that hasn't moved for this long (ms) is at rest: drawn once more, for exactly there.
const SETTLED_MS: u32 = 40;
/// How finely the two scales are told (packed in one number).
const FINE: f32 = 1024.0;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static EDGES: RefCell<Vec<Weak<Edge>>> = const { RefCell::new(Vec::new()) };
    static COPIES: RefCell<Vec<Copy>> = const { RefCell::new(Vec::new()) };
    static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
    static BROKEN: Cell<bool> = const { Cell::new(false) };
    static FAULTS: Cell<Faults> = const { Cell::new(Faults { n: 0, last: None }) };
    static LEFT: Cell<bool> = const { Cell::new(false) };
}

/// So many faults with less than so long (s) between them, and edges aren't drawn this way any more.
const ENOUGH: (u32, u64) = (3, 10);

#[derive(Clone, Copy)]
struct Faults {
    n: u32,
    last: Option<Instant>,
}

impl Faults {
    /// One more, `now`: whether that's enough.
    fn add(&mut self, now: Instant) -> bool {
        let close = self.last.is_some_and(|last| now.duration_since(last).as_secs() < ENOUGH.1);
        *self = Faults { n: if close { self.n + 1 } else { 1 }, last: Some(now) };
        self.n >= ENOUGH.0
    }
}

/// Whether pieces made from now on have their edge drawn this way.
pub fn set_on(on: bool) {
    ON.set(on);
}

pub fn on() -> bool {
    ON.get() && !BROKEN.get()
}

/// The shader has given up since this was last asked: the pieces of glass that are there have to be
/// made again, for `slab` to bend them.
pub fn gave_up() -> bool {
    LEFT.take()
}

/// It works here. (Otherwise it's off from now on, and the log says why.)
fn ready(c: &Compositor) -> bool {
    let Some(device) = crate::liquid::d3d() else { return on() };
    if on() && GPU.with(|g| g.borrow().as_ref().is_none_or(|g| g.device != device)) {
        match Gpu::new(&device, c) {
            Ok(new) => GPU.with(|g| *g.borrow_mut() = Some(new)),
            Err(e) => give_up(&e),
        }
    }
    on()
}

fn give_up(e: &Error) {
    if !BROKEN.replace(true) {
        LEFT.set(!edges().is_empty());
        crate::health::log(&format!("liquid glass: bent without the shader from now on, it doesn't work here: {}", e.message()));
    }
}

/// How drawing or copying something went.
fn went(done: Result<()>) {
    let Err(e) = done else { return };
    let mut faults = FAULTS.get();
    let enough = faults.add(Instant::now());
    FAULTS.set(faults);
    if enough {
        give_up(&e);
    } else {
        crate::health::log(&format!("liquid glass: an edge couldn't be drawn: {}", e.message()));
    }
}

/// What the shape of a piece is besides its corners.
#[derive(Default)]
pub struct Shape<'a> {
    /// Its "Scale" is how round the corners are against what they were made with.
    pub corners: Option<&'a CompositionPropertySet>,
    /// It's only a rim: how strong at the edge, and how wide (px).
    pub fading: Option<(f32, f32)>,
    /// The app itself moves and sizes it step by step, and says so ([`Edge::moved`]): where it is on
    /// what holds it, and how large.
    pub stepped: Option<([f32; 2], [f32; 2])>,
}

/// Fills a piece as [`crate::slab::fill`] does, its edge bent by whichever way is on. The edge is
/// drawn for as long as what's given back is kept.
#[allow(clippy::too_many_arguments)]
pub fn fill(c: &Compositor, body: &SpriteVisual, piece: &ContainerVisual, copy: &SpriteVisual, place: &Place, (radius, size, s): (f32, (f32, f32), f32), bend: f32, mask: &dyn Fn(Part) -> Result<CompositionBrush>, shape: Shape) -> Result<Option<Rc<Edge>>> {
    let source: Visual = copy.cast()?;
    let thick = crate::slab::thickness(bend);
    if thick > 0.0 && ready(c) {
        match Edge::new(c, piece, copy, place, (radius, s, thick), &shape) {
            Ok(edge) => {
                crate::slab::fill(c, body, piece, &source, place, (radius, size, s), 0.0, mask)?;
                if shape.fading.is_some() {
                    // (All of it is edge.)
                    body.SetBrush(None)?;
                }
                body.Children()?.InsertAtTop(&edge.over)?;
                return Ok(Some(edge));
            }
            Err(e) => crate::health::log(&format!("liquid glass: an edge couldn't be made: {}", e.message())),
        }
    }
    crate::slab::fill(c, body, piece, &source, place, (radius, size, s), bend, mask)?;
    Ok(None)
}

/// What a tracker told last: up to four values, now and the two times before.
#[derive(Clone, Copy, Default, Debug)]
struct Told {
    at: [[f32; 4]; 3],
    seen: u8,
}

impl Told {
    fn hear(&mut self, now: [f32; 4]) {
        self.at = [now, self.at[0], self.at[1]];
        self.seen = (self.seen + 1).min(3);
    }

    /// The values `ahead` pictures on, as they have been speeding up or slowing down.
    fn soon(&self, ahead: f32) -> [f32; 4] {
        std::array::from_fn(|i| {
            let [a, b, c] = self.at.map(|v| v[i]);
            let (speed, was) = (a - b, b - c);
            let more = speed - was;
            // (Something that jumps, or has only just begun, isn't on its way anywhere.)
            if self.seen < 3 || more.abs() > 0.9 * speed.abs().max(was.abs()) {
                return a;
            }
            let step = ahead * speed + ahead * (ahead + 1.0) * 0.5 * more;
            a + step.clamp(-2.0 * speed.abs(), 2.0 * speed.abs())
        })
    }

    /// It has stopped.
    fn rest(&mut self) {
        self.at = [self.at[0]; 3];
        self.seen = self.seen.min(1);
    }
}

fn unpack(k: f32) -> [f32; 2] {
    let x = (k / 4096.0).floor();
    [x / FINE, (k - x * 4096.0) / FINE]
}

/// The bent edge of one piece.
pub struct Edge {
    over: SpriteVisual,
    copy: SpriteVisual,
    radius: f32,
    s: f32,
    thick: f32,
    fading: (f32, f32),
    /// Where it is on the copy and its scales; how large it is and how round.
    told: [Cell<Told>; 2],
    /// Where the app has put it, if that isn't part of what's told.
    stepped: Cell<Option<([f32; 2], [f32; 2])>>,
    /// "At": where the picture on it was drawn for. It fades out as far as it's late for where the
    /// piece is by then, and the straight glass under it shows.
    drawn: CompositionPropertySet,
    trackers: RefCell<Vec<InteractionTracker>>,
    moving: Cell<bool>,
    /// The app is moving or sizing it.
    sizing: Cell<bool>,
    dirty: Cell<bool>,
    picture: RefCell<Option<Picture>>,
}

struct Picture {
    surface: CompositionDrawingSurface,
    /// Whose it is.
    device: CompositionGraphicsDevice,
    size: (i32, i32),
}

impl Edge {
    fn new(c: &Compositor, piece: &ContainerVisual, copy: &SpriteVisual, place: &Place, (radius, s, thick): (f32, f32, f32), shape: &Shape) -> Result<Rc<Edge>> {
        let over = c.CreateSpriteVisual()?;
        over.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let edge = Rc::new(Edge { over, copy: copy.clone(), radius, s, thick, fading: shape.fading.unwrap_or_default(), told: Default::default(), stepped: Cell::new(shape.stepped), drawn: c.CreatePropertySet()?, trackers: Default::default(), moving: Cell::new(false), sizing: Cell::new(false), dirty: Cell::new(false), picture: Default::default() });
        let q: CompositionObject = piece.cast()?;
        let ([x, y], [kx, ky]) = (&place.at, place.scale);
        let part = |k: &str| format!("Floor(Clamp({k}, 0, 3.99) * {FINE} + 0.5)");
        // (Where the app puts it is known before Windows could tell.)
        let [tx, ty] = [x, y].map(|sum| if shape.stepped.is_some() { sum.replace("q.Offset.X", "0").replace("q.Offset.Y", "0") } else { sum.clone() });
        let round = if shape.corners.is_some() { "cs.Scale" } else { "1" };
        for (i, sum) in [format!("Vector3({tx}, {ty}, {} * 4096 + {})", part(kx), part(ky)), format!("Vector3({}, {round})", if shape.stepped.is_some() { "0, 0" } else { "q.Size.X, q.Size.Y" })].iter().enumerate() {
            let owner: IInteractionTrackerOwner = Ear { edge: Rc::downgrade(&edge), which: i }.into();
            let tracker = InteractionTracker::CreateWithOwner(c, &owner)?;
            let far = 3.0e7;
            tracker.SetMinPosition(Vector3 { X: -far, Y: -far, Z: -far })?;
            tracker.SetMaxPosition(Vector3 { X: far, Y: far, Z: far })?;
            let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(sum))?;
            ex.SetReferenceParameter(h!("q"), &q)?;
            if i == 0 {
                for (name, object) in &place.with {
                    ex.SetReferenceParameter(&HSTRING::from(*name), object)?;
                }
            } else if let Some(p) = shape.corners {
                ex.SetReferenceParameter(h!("cs"), p)?;
            }
            tracker.TryUpdatePositionWithAnimation(&ex)?;
            edge.trackers.borrow_mut().push(tracker);
        }
        edge.drawn.InsertVector2(h!("At"), Vector2::default())?;
        let (near, far) = (LATE.0 * s, LATE.1 * s);
        let late = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("1 - Clamp((Max(Abs({x} - drawn.At.X), Abs({y} - drawn.At.Y)) - {near}) / {}, 0, 1)", far - near)))?;
        late.SetReferenceParameter(h!("drawn"), &edge.drawn)?;
        late.SetReferenceParameter(h!("q"), &q)?;
        for (name, object) in &place.with {
            late.SetReferenceParameter(&HSTRING::from(*name), object)?;
        }
        edge.over.StartAnimation(h!("Opacity"), &late)?;
        EDGES.with(|e| {
            let mut e = e.borrow_mut();
            e.retain(|e| e.strong_count() > 0);
            e.push(Rc::downgrade(&edge));
        });
        Ok(edge)
    }

    /// Draws it for where it is (`ahead`: will be) from the copy as it is.
    fn draw(&self, ahead: f32) -> Result<()> {
        self.dirty.set(false);
        if BROKEN.get() {
            return Ok(());
        }
        let (at, size) = (self.told[0].get(), self.told[1].get());
        if at.seen == 0 || size.seen == 0 {
            // (Windows hasn't said where it is yet.)
            return Ok(());
        }
        let ([mut x, mut y, kx, ky], [mut w, mut h, round, _]) = (at.soon(ahead), size.soon(ahead));
        if let Some((put, large)) = self.stepped.get() {
            (x, y, w, h) = (x + put[0], y + put[1], large[0], large[1]);
        }
        if w < 2.0 || h < 2.0 || kx <= 0.0 || ky <= 0.0 {
            return Ok(());
        }
        let source = self.copy.Brush()?.cast::<CompositionSurfaceBrush>()?.Surface()?.cast::<CompositionDrawingSurface>()?;
        COPIES.with(|copies| {
            let copies = copies.borrow();
            let Some(copy) = copies.iter().find(|c| c.surface == source) else { return Ok(()) };
            GPU.with(|g| {
                let g = g.borrow();
                let Some(gpu) = g.as_ref() else { return Ok(()) };
                // At rest pixel for pixel. Growing, the picture is stretched to the piece's size, so
                // its edges are the piece's whatever size it was drawn for.
                let moving = ahead > 0.0 || self.sizing.get();
                let want = (w.round() as i32, h.round() as i32);
                let mut picture = self.picture.borrow_mut();
                let fits = picture.as_ref().is_some_and(|p| p.device == gpu.onto && (p.size == want || moving && p.size.0 >= want.0 && p.size.1 >= want.1));
                if !fits {
                    let was = picture.as_ref().filter(|p| p.device == gpu.onto).map(|p| p.size);
                    let size = match was {
                        Some(was) if moving => (was.0.max(want.0 + want.0 / 4), was.1.max(want.1 + want.1 / 4)),
                        _ => want,
                    };
                    match picture.as_mut().filter(|_| was.is_some()) {
                        Some(p) => {
                            p.surface.Resize(SizeInt32 { Width: size.0, Height: size.1 })?;
                            p.size = size;
                        }
                        None => {
                            let surface = gpu.onto.CreateDrawingSurface(Size { Width: size.0 as f32, Height: size.1 as f32 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
                            let brush = self.over.Compositor()?.CreateSurfaceBrushWithSurface(&surface)?;
                            brush.SetStretch(CompositionStretch::Fill)?;
                            self.over.SetBrush(&brush)?;
                            *picture = Some(Picture { surface, device: gpu.onto.clone(), size });
                        }
                    }
                }
                let Some(p) = picture.as_ref() else { return Ok(()) };
                let b = Bevel::of(w.min(h), self.s, self.thick);
                let one = [w / p.size.0 as f32, h / p.size.1 as f32];
                let constants = Constants {
                    piece: [w, h, self.radius * round, one[0].max(one[1])],
                    at: [x, y, kx, ky],
                    bend: [b.amount, b.band, WIDER, 0.0],
                    from: [1.0 / copy.size.0 as f32, 1.0 / copy.size.1 as f32, 0.0, 0.0],
                    fade: [self.fading.0, self.fading.1, one[0], one[1]],
                };
                self.drawn.InsertVector2(h!("At"), Vector2 { X: x, Y: y })?;
                gpu.draw(&p.surface, p.size, constants, &copy.view)
            })
        })
    }

    /// The app has put it `at` a place on what holds it, `size` large (see [`Shape::stepped`]): drawn
    /// for there in the same commit.
    pub fn moved(&self, at: [f32; 2], size: [f32; 2]) {
        if self.stepped.replace(Some((at, size))) != Some((at, size)) {
            self.sizing.set(true);
            went(self.draw(if self.moving.get() { AHEAD } else { 0.0 }));
            settle();
        }
    }

    /// Nothing of the screen is left on it.
    fn wipe(&self) {
        let _ = self.over.SetBrush(None);
        self.picture.take();
    }
}

impl Drop for Edge {
    fn drop(&mut self) {
        for t in self.trackers.get_mut().drain(..) {
            let _ = t.Close();
        }
    }
}

#[implement(IInteractionTrackerOwner)]
struct Ear {
    edge: Weak<Edge>,
    which: usize,
}

impl IInteractionTrackerOwner_Impl for Ear_Impl {
    fn CustomAnimationStateEntered(&self, _: Option<&InteractionTracker>, _: Option<&InteractionTrackerCustomAnimationStateEnteredArgs>) -> Result<()> {
        Ok(())
    }
    fn IdleStateEntered(&self, _: Option<&InteractionTracker>, _: Option<&InteractionTrackerIdleStateEnteredArgs>) -> Result<()> {
        Ok(())
    }
    fn InertiaStateEntered(&self, _: Option<&InteractionTracker>, _: Option<&InteractionTrackerInertiaStateEnteredArgs>) -> Result<()> {
        Ok(())
    }
    fn InteractingStateEntered(&self, _: Option<&InteractionTracker>, _: Option<&InteractionTrackerInteractingStateEnteredArgs>) -> Result<()> {
        Ok(())
    }
    fn RequestIgnored(&self, _: Option<&InteractionTracker>, _: Option<&InteractionTrackerRequestIgnoredArgs>) -> Result<()> {
        Ok(())
    }
    fn ValuesChanged(&self, _: Option<&InteractionTracker>, args: Option<&InteractionTrackerValuesChangedArgs>) -> Result<()> {
        let (Some(edge), Some(args)) = (self.edge.upgrade(), args) else { return Ok(()) };
        let p = args.Position()?;
        let mut told = edge.told[self.which].get();
        let [third, fourth] = if self.which == 0 { unpack(p.Z) } else { [p.Z, 0.0] };
        told.hear([p.X, p.Y, third, fourth]);
        edge.told[self.which].set(told);
        edge.moving.set(told.seen > 1);
        edge.dirty.set(true);
        soon();
        Ok(())
    }
}

/// Every edge that has moved is drawn once Windows has told of all of them.
fn soon() {
    if ASKED.replace(true) {
        return;
    }
    let asked = DispatcherQueue::GetForCurrentThread().and_then(|q| q.TryEnqueueWithPriority(DispatcherQueuePriority::High, &DispatcherQueueHandler::new(|| {
        follow();
        Ok(())
    })));
    if !asked.is_ok_and(|a| a) {
        follow();
    }
}

fn edges() -> Vec<Rc<Edge>> {
    EDGES.with(|e| e.borrow().iter().filter_map(Weak::upgrade).collect())
}

fn follow() {
    ASKED.set(false);
    let mut moving = false;
    for e in edges().iter().filter(|e| e.dirty.get()) {
        moving |= e.moving.get();
        went(e.draw(if e.moving.get() { AHEAD } else { 0.0 }));
    }
    if moving {
        settle();
    }
}

/// Everything that moves is looked at again once it may have come to rest.
fn settle() {
    unsafe { TIMER.set(SetTimer(HWND::default(), TIMER.get(), SETTLED_MS, Some(settled))) };
}

unsafe extern "system" fn settled(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(HWND::default(), id);
    }
    TIMER.set(0);
    for e in edges().iter().filter(|e| e.moving.replace(false) | e.sizing.replace(false)) {
        for t in &e.told {
            let mut told = t.get();
            told.rest();
            t.set(told);
        }
        went(e.draw(0.0));
    }
}

/// The picture on `copy` has been drawn: the edges that bend it are, too, in the same commit.
pub fn refresh(copy: &SpriteVisual) {
    for e in edges().iter().filter(|e| e.copy == *copy) {
        went(e.draw(if e.moving.get() { AHEAD } else { 0.0 }));
    }
}

/// A copy of the screen as a texture, as it is on `surface`.
struct Copy {
    surface: CompositionDrawingSurface,
    bitmap: ID2D1Bitmap1,
    view: ID3D11ShaderResourceView,
    device: ID3D11Device,
    size: (i32, i32),
}

/// `surface` is being drawn with `ctx`, its `part` (px) there at `off`: kept as a texture as well.
pub fn copied(surface: &CompositionDrawingSurface, ctx: &ID2D1DeviceContext, off: POINT, part: Option<&RECT>) {
    if let (Some(device), Ok(c)) = (crate::liquid::d3d(), surface.Compositor())
        && ready(&c)
    {
        went(copy(surface, ctx, off, part, device));
    }
}

fn copy(surface: &CompositionDrawingSurface, ctx: &ID2D1DeviceContext, off: POINT, part: Option<&RECT>, device: ID3D11Device) -> Result<()> {
    let size = surface.Size()?;
    let size = (size.Width as i32, size.Height as i32);
    COPIES.with(|copies| {
        let mut copies = copies.borrow_mut();
        copies.retain(|c| c.device == device && (c.surface != *surface || c.size == size));
        let i = match copies.iter().position(|c| c.surface == *surface) {
            Some(i) => i,
            None => {
                copies.push(Copy::new(surface, ctx, &device, size)?);
                copies.len() - 1
            }
        };
        let part = part.copied().unwrap_or(RECT { left: 0, top: 0, right: size.0, bottom: size.1 });
        let from = D2D_RECT_U { left: off.x as u32, top: off.y as u32, right: (off.x + part.right - part.left) as u32, bottom: (off.y + part.bottom - part.top) as u32 };
        unsafe { copies[i].bitmap.CopyFromRenderTarget(Some(&D2D_POINT_2U { x: part.left as u32, y: part.top as u32 }), ctx, Some(&from)) }
    })
}

/// Nothing of `surface` is kept any more, nor of what was drawn from it on `copy`.
pub fn forget(surface: &CompositionDrawingSurface, copy: &SpriteVisual) {
    COPIES.with(|c| c.borrow_mut().retain(|c| c.surface != *surface));
    edges().iter().filter(|e| e.copy == *copy).for_each(|e| e.wipe());
}

impl Copy {
    fn new(surface: &CompositionDrawingSurface, ctx: &ID2D1DeviceContext, device: &ID3D11Device, size: (i32, i32)) -> Result<Copy> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0.max(1) as u32,
            Height: size.1.max(1) as u32,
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
            let texture = texture.ok_or_else(|| Error::from(E_FAIL))?;
            device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            device.CreateRenderTargetView(&texture, None, Some(&mut target))?;
            if let Some(target) = &target {
                device.GetImmediateContext()?.ClearRenderTargetView(target, &[0.0; 4]);
            }
            let bitmap = ctx.CreateBitmapFromDxgiSurface(&texture.cast::<IDXGISurface>()?, Some(&crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE)))?;
            Ok(Copy { surface: surface.clone(), bitmap, view: view.ok_or_else(|| Error::from(E_FAIL))?, device: device.clone(), size })
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants {
    piece: [f32; 4],
    at: [f32; 4],
    bend: [f32; 4],
    from: [f32; 4],
    fade: [f32; 4],
}

struct Gpu {
    device: ID3D11Device,
    /// The same device, for the edges' pictures.
    onto: CompositionGraphicsDevice,
    vs: ID3D11VertexShader,
    edge: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
}

impl Gpu {
    fn new(device: &ID3D11Device, c: &Compositor) -> Result<Gpu> {
        let compile = |entry, target| crate::lens::compile(include_str!("bevel.hlsl"), entry, target);
        unsafe {
            let onto = c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(device)?;
            let (mut vs, mut edge, mut constants, mut sampler) = (None, None, None, None);
            device.CreateVertexShader(&compile(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?;
            device.CreatePixelShader(&compile(s!("edge"), s!("ps_4_0"))?, None, Some(&mut edge))?;
            let desc = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<Constants>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
            device.CreateBuffer(&desc, None, Some(&mut constants))?;
            let desc = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() };
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let (Some(vs), Some(edge), Some(constants), Some(sampler)) = (vs, edge, constants, sampler) else { return Err(Error::from(E_FAIL)) };
            Ok(Gpu { device: device.clone(), onto, vs, edge, constants, sampler })
        }
    }

    /// Draws one edge onto `surface`, `size` large: it shows with the next change of the visuals.
    fn draw(&self, surface: &CompositionDrawingSurface, size: (i32, i32), mut constants: Constants, copy: &ID3D11ShaderResourceView) -> Result<()> {
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut off = POINT::default();
            let texture: ID3D11Texture2D = interop.BeginDraw(None, &mut off)?;
            let result = (|| -> Result<()> {
                let mut target = None;
                self.device.CreateRenderTargetView(&texture, None, Some(&mut target))?;
                (constants.from[2], constants.from[3]) = (off.x as f32, off.y as f32);
                let ctx = self.device.GetImmediateContext()?;
                ctx.UpdateSubresource(&self.constants, 0, None, (&constants as *const Constants).cast(), 0, 0);
                ctx.OMSetRenderTargets(Some(&[target]), None);
                ctx.OMSetBlendState(None, None, u32::MAX);
                ctx.OMSetDepthStencilState(None, 0);
                ctx.RSSetState(None);
                ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: off.x as f32, TopLeftY: off.y as f32, Width: size.0 as f32, Height: size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
                ctx.IASetInputLayout(None);
                ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                ctx.VSSetShader(&self.vs, None);
                ctx.GSSetShader(None, None);
                ctx.PSSetShader(&self.edge, None);
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
                ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                ctx.PSSetShaderResources(0, Some(&[Some(copy.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None]));
                ctx.OMSetRenderTargets(Some(&[None]), None);
                Ok(())
            })();
            interop.EndDraw()?;
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bend_grows_with_the_piece_up_to_a_point_and_with_the_display() {
        assert_eq!(Bevel::of(64.0, 1.0, 1.0), Bevel { amount: 51.2, band: 16.0 });
        assert_eq!(Bevel::of(300.0, 1.0, 1.0), Bevel { amount: 60.0, band: 20.0 });
        assert_eq!(Bevel::of(600.0, 2.0, 1.0), Bevel { amount: 120.0, band: 40.0 });
        // Never past the middle of a whole piece.
        for least in [10.0, 32.0, 64.0, 100.0, 500.0] {
            let b = Bevel::of(least, 1.0, 1.0);
            assert!(b.band <= least * 0.5 && b.amount <= least * 0.81, "{least}");
        }
    }

    #[test]
    fn a_steady_move_is_drawn_where_it_will_be_and_a_stop_where_it_is() {
        let mut t = Told::default();
        t.hear([10.0, 0.0, 1.0, 1.0]);
        assert_eq!(t.soon(1.0), [10.0, 0.0, 1.0, 1.0]);
        // (One step may be a jump.)
        t.hear([14.0, 0.0, 1.0, 1.0]);
        assert_eq!(t.soon(1.0)[0], 14.0);
        t.hear([18.0, 0.0, 1.0, 1.0]);
        assert_eq!(t.soon(1.0), [22.0, 0.0, 1.0, 1.0]);
        assert_eq!(t.soon(0.0)[0], 18.0);
        t.rest();
        assert_eq!(t.soon(1.0)[0], 18.0);
    }

    #[test]
    fn a_fault_now_and_then_is_borne_and_a_row_of_them_is_not() {
        let start = Instant::now();
        let at = |s| start + std::time::Duration::from_secs(s);
        let mut f = Faults { n: 0, last: None };
        assert!([0, 20, 40, 60, 65].iter().all(|&s| !f.add(at(s))));
        assert!(f.add(at(66)));
    }

    #[test]
    fn two_scales_fit_in_one_number() {
        for (x, y) in [(1.0f32, 1.0f32), (0.5, 1.25), (3.9, 0.01)] {
            let packed = (x * FINE + 0.5).floor() * 4096.0 + (y * FINE + 0.5).floor();
            let [a, b] = unpack(packed);
            assert!((a - x).abs() < 0.001 && (b - y).abs() < 0.001, "{a} {b}");
        }
    }
}
