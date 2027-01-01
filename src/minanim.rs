//! The "magic lamp" minimize effect: a minimizing window
//! narrows into a funnel and pours into its app's dock icon; restoring plays it backwards.
//!
//! How: the dock keeps a recent picture of the window, cuts it into slanted pieces the
//! moment it minimizes, and lets the compositor move them. Windows' own minimize animation is
//! switched off for a moment around each minimize the dock sees coming (it would play on top,
//! and can't be switched off per window); see `quiet_windows_animation`.
//! Each piece's path is worked out up front (see `genie`) and handed over as keyframes: the window
//! stretches into a funnel down to the icon, and runs through it row by row.

use crate::genie::{self, Fold, Genie};
use crate::gfx::{Engine, Gfx, ms, v2, v3};
use crate::snapshot;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The genie cuts the window into slanted pieces about this many pixels long, and its shadow (all
/// blur) into longer ones: shorter = smoother curve.
const PIECE_PX: f32 = 16.0;
const SHADOW_PIECE_PX: f32 = 24.0;
/// The most pieces moving at once, whatever the number of windows: Windows' compositor works out
/// every one of them for every frame, and Win+D can bring back eight windows together.
const MAX_PIECES: usize = 256;
const MAX_SHADOW_PIECES: usize = 96;
/// How far (pixels) a piece reaches under the next one, so no seams show between them.
const OVERLAP: f32 = 3.0;

/// Only the end of the funnel shows on the glass. A coarser copy there shares the same
/// surface and piece budget, without a second shadow.
fn glass_pieces(windows: usize) -> usize {
    16.min(MAX_PIECES / windows.max(1) / 4)
}

/// Hold a piece just outside the dock until it can show (or after it leaves on restore).
/// Keep the key either side of the crossing so interpolation there is exactly the same.
fn hold_outside(folds: &mut [[f32; 6]], rows: f32, (lo, hi): (f32, f32)) {
    let side = |&[_, _, _, long, top, lean]: &[f32; 6]| {
        let d = 1.0 + lean * rows;
        let end = long * rows + top;
        if d > 0.0 && top < lo && end < lo * d { -1 }
        else if d > 0.0 && top > hi && end > hi * d { 1 }
        else { 0 }
    };
    let last = folds.len() - 1;
    let (first_side, last_side) = (side(&folds[0]), side(&folds[last]));
    if first_side != 0 {
        let i = folds.iter().take_while(|f| side(f) == first_side).count() - 1;
        let still = folds[i];
        folds[..i].fill(still);
    }
    if last_side != 0 {
        let i = folds.len() - folds.iter().rev().take_while(|f| side(f) == last_side).count();
        let still = folds[i];
        folds[i..].fill(still);
    }
}

#[test]
fn glass_keeps_both_keys_at_the_edge_in_either_direction() {
    // A ten-row piece with perspective: the end lies at (top + 20) / 1.1.
    let mut folds = [0., 20., 40., 50., 70., 90., 110., 130.].map(|top| [1., 0., 0., 2., top, 0.01]);
    hold_outside(&mut folds, 10., (60., 100.));
    assert_eq!(folds.map(|f| f[4]), [40., 40., 40., 50., 70., 90., 110., 110.]);
}

/// How many pieces a window (or its shadow) this long is cut into, with `windows` playing together.
fn piece_count(length: f32, each: f32, most: usize, windows: usize) -> usize {
    ((length / each) as usize).min(most / windows.max(1)).max(12)
}

#[test]
fn windows_playing_together_share_the_pieces() {
    assert_eq!(piece_count(1080.0, PIECE_PX, MAX_PIECES, 1), 67);
    assert_eq!(piece_count(100.0, PIECE_PX, MAX_PIECES, 8), 12);
    for windows in 1..=SLOTS {
        let glass = glass_pieces(windows);
        let picture = piece_count(4320.0, PIECE_PX, MAX_PIECES - windows * glass, windows);
        assert!((8..=16).contains(&glass));
        assert!(picture >= 24 && windows * (picture + glass) <= MAX_PIECES);
        assert!(windows * piece_count(2160.0, SHADOW_PIECE_PX, MAX_SHADOW_PIECES, windows) <= MAX_SHADOW_PIECES);
        assert!(piece_count(1080.0, PIECE_PX, MAX_PIECES, windows) >= 24);
    }
}

/// How far into the icon the genie is when it starts to show on the dock's glass, and when it's
/// all there. The second for a window that lies behind the dock.
const ON_GLASS: (f32, f32) = (0.02, 0.18);
const ON_GLASS_BEHIND: (f32, f32) = (0.26, 0.44);

/// Length of the whole effect.
fn duration_ms() -> u32 {
    crate::motion::ms(if genie() { 480 } else { 300 }, crate::motion::Kind::Lamp)
}
/// After a restore: how long the effect's last frame takes to fade into the real window.
fn handoff_ms() -> u32 {
    crate::motion::ms(110, crate::motion::Kind::Lamp)
}
/// How long the effect's last frame stays fully over a restored window before it fades: some
/// apps (Steam and other web-based ones) show black for a moment while they redraw.
fn hold_ms() -> u32 {
    crate::motion::ms(140, crate::motion::Kind::Lamp)
}
const TIMER_DONE: usize = 1;
const TIMER_HIDE: usize = 2;
/// A restore under the backdrop: bring the window back now (the cover is on the screen).
const TIMER_EARLY: usize = 3;
/// A restore under the backdrop: take a new picture of the window for the effect.
const TIMER_FRESH: usize = 4;
/// A minimize the dock asked for, held back until its cover is on the screen.
const TIMER_MINIMIZE: usize = 5;
/// How long that takes, at most (two screen refreshes, with room to spare).
const MINIMIZE_AFTER_MS: u32 = 40;
/// A cover shown on a minimize-button click, checked: did the window go?
const TIMER_UNSHOW: usize = 6;
const TIMER_RESTORE_FRAME: usize = 7;
/// Win+D: the covers are on the screen; a covered window may have gone; the pictures are old.
const TIMER_COVERS_UP: usize = 8;
const TIMER_GONE: usize = 9;
const TIMER_FORGET: usize = 10;
/// A window is back, and the effect gone: time to look at its shadow.
const TIMER_SHADE: usize = 11;
const UNSHOW_MS: u32 = 300;
/// How long after the window is back new pictures of it are still taken (the effect is
/// mostly opened out by then).
const FRESH_FOR_MS: u128 = 340;
/// The drop shadow drawn under the window during the effect: Windows 11's own, measured off the
/// screen, so nothing changes when the window takes over from the effect or hands over to it.
/// It's two blurred boxes a little inside the window's edges: a near one all round, and a softer
/// far one that falls lower. Sizes in pixels at 100% scale. The window being used has a deeper
/// shadow than the others, and a dark-mode window a darker one.
#[derive(Clone, Copy)]
struct Shade {
    inset: f32,
    near_blur: f32,
    far_blur: f32,
    far_drop: f32,
    /// How dark the near and far boxes are.
    near: f32,
    far: f32,
}

impl Shade {
    fn of(dark: bool, active: bool) -> Self {
        let (near, far) = match (active, dark) {
            (true, false) => (0.327, 0.253),
            (true, true) => (0.795, 0.51),
            (false, false) => (0.68, 0.193),
            (false, true) => (1.73, 0.38),
        };
        if active {
            Shade { inset: 7.6, near_blur: 16.7, far_blur: 21.6, far_drop: 38.7, near, far }
        } else {
            Shade { inset: 14.3, near_blur: 11.6, far_blur: 24.4, far_drop: 41.4, near, far }
        }
    }

    /// How far it reaches above the window and below it (three blurs out, it's gone).
    fn above(self) -> f32 {
        (3.0 * self.near_blur - self.inset).max(3.0 * self.far_blur - self.inset - self.far_drop)
    }
    fn below(self) -> f32 {
        self.far_drop + 3.0 * self.far_blur - self.inset
    }

    /// How much light is left `d` under the middle of the window's bottom edge.
    fn left_below(self, d: f32) -> f32 {
        let dark = |d: f32, blur: f32, dark: f32| (dark * 0.5 * (1.0 - erf(d / (blur * std::f32::consts::SQRT_2)))).min(1.0);
        (1.0 - dark(d + self.inset, self.near_blur, self.near)) * (1.0 - dark(d + self.inset - self.far_drop, self.far_blur, self.far))
    }
}

/// Where a window's shadow is looked at, under its bottom edge (pixels at 100% scale).
const SHADE_LOOK: (f32, f32) = (3.0, 19.0);
/// How wide a strip of it (screen pixels; `snapshot::screen` takes nothing under 80 by 60).
const SHADE_LOOK_WIDE: i32 = 80;

/// The strip under the middle of `win`'s bottom edge where its shadow is looked at, and what
/// `behind`, a picture of `area`, shows there.
fn cut_under(behind: &snapshot::Snap, area: RECT, win: RECT, s: f32) -> Option<(RECT, Vec<u8>)> {
    let left = (win.left + win.right - SHADE_LOOK_WIDE) / 2;
    let strip = RECT {
        left, right: left + SHADE_LOOK_WIDE,
        top: win.bottom + (SHADE_LOOK.0 * s) as i32, bottom: win.bottom + (SHADE_LOOK.1 * s) as i32,
    };
    if strip.left < area.left || strip.right > area.right || strip.top < area.top || strip.bottom > area.bottom { return None; }
    let row = |y: i32| {
        let at = ((y - area.top) as usize * behind.w as usize + (strip.left - area.left) as usize) * 4;
        behind.pixels[at..at + SHADE_LOOK_WIDE as usize * 4].iter().copied()
    };
    Some((strip, (strip.top..strip.bottom).flat_map(row).collect()))
}

#[test]
fn the_strip_under_a_window_is_cut_from_the_right_place() {
    // A picture whose pixels say where they are.
    let area = RECT { left: -100, top: 50, right: 200, bottom: 250 };
    let pixels = (0..200u8).flat_map(|y| (0..300u32).flat_map(move |x| [x as u8, (x >> 8) as u8, y, 255])).collect();
    let behind = snapshot::Snap {
        pixels, w: 300, h: 200, taken: Instant::now(), inset: (0, 0, 0, 0), dark: true, no_border: true, shadow: true,
    };
    let win = RECT { left: 0, top: 60, right: 180, bottom: 200 };
    let (strip, cut) = cut_under(&behind, area, win, 1.25).unwrap();
    assert_eq!(strip, RECT { left: 50, top: 203, right: 130, bottom: 223 });
    assert_eq!(cut.len(), 80 * 20 * 4);
    assert_eq!(cut[..4], [150, 0, 153, 255]);
    assert_eq!(cut[cut.len() - 4..], [229, 0, 172, 255]);
    // It reaches past the picture.
    assert!(cut_under(&behind, area, RECT { bottom: 235, ..win }, 1.25).is_none());
}

/// Whether the shadow under a window, `lit` of the light left at each distance (pixels at 100%
/// scale), is that of the window being used. `None`: it's neither one's.
fn looks_active(dark: bool, lit: &[(f32, f32)]) -> Option<bool> {
    if lit.is_empty() { return None; }
    let off = |active| lit.iter().map(|&(d, l)| (Shade::of(dark, active).left_below(d) - l).abs()).sum::<f32>() / lit.len() as f32;
    let (active, other) = (off(true), off(false));
    (active.min(other) < 0.05 && active.max(other) > 2.0 * active.min(other)).then_some(active < other)
}

#[test]
fn a_windows_shadow_tells_whether_it_is_the_one_in_use() {
    // Measured on Windows 11 26100, a white screen behind: 4, 8 and 16 pixels under the window.
    let seen = |v: [f32; 3]| [4.5, 8.5, 16.5].into_iter().zip(v.map(|v| v / 255.0)).collect::<Vec<_>>();
    assert_eq!(looks_active(true, &seen([113.0, 124.0, 147.0])), Some(true));
    assert_eq!(looks_active(true, &seen([159.0, 173.0, 190.0])), Some(false));
    assert_eq!(looks_active(false, &seen([182.0, 188.0, 201.0])), Some(true));
    assert_eq!(looks_active(false, &seen([207.0, 213.0, 222.0])), Some(false));
    // No shadow, and another window behind it.
    assert_eq!(looks_active(true, &seen([255.0, 255.0, 255.0])), None);
    assert_eq!(looks_active(true, &seen([20.0, 20.0, 20.0])), None);
    assert_eq!(looks_active(true, &[]), None);
}

thread_local! {
    /// Windows that keep the lighter shadow even while they're used (some apps draw their own
    /// title bar and never tell Windows), seen when they came back.
    static ALWAYS_LIGHTER: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Will `target` have the deeper shadow of the window in use? The windows that go or come back
/// together have a slot each, the front one the first.
fn is_front(target: HWND) -> bool {
    SLOT.with(|s| s.get()) == 0 && !ALWAYS_LIGHTER.with_borrow(|w| w.contains(&(target.0 as isize)))
}

/// Windows' thin border line along a window's edge (the picture of the window doesn't have
/// it): a see-through grey, this much of it over whatever is behind the window (its shadow,
/// the wallpaper), not over the window itself. Measured the same on light and dark windows.
const BORDER_ALPHA: f32 = 0.43;
const BORDER_GREY: f32 = 116.0;

/// That line by itself, `size` pixels square, with corners of radius `r` (see `Lamp::shaped`).
fn border_line(size: usize, r: f32) -> Vec<u8> {
    let mut px = vec![0u8; size * size * 4];
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        // From the nearest edges.
        let (x, y) = (i % size, i / size);
        let (x, y) = (x.min(size - 1 - x), y.min(size - 1 - y));
        let (fx, fy) = (r - (x as f32 + 0.5), r - (y as f32 + 0.5));
        let line = if fx > 0.0 && fy > 0.0 {
            let depth = r - (fx * fx + fy * fy).sqrt();
            ((depth + 0.5).min(1.0) - (depth - 0.5).max(0.0)).clamp(0.0, 1.0)
        } else if x == 0 || y == 0 {
            1.0
        } else {
            0.0
        };
        let grey = (BORDER_GREY * BORDER_ALPHA * line).round() as u8;
        p.copy_from_slice(&[grey, grey, grey, (255.0 * BORDER_ALPHA * line).round() as u8]);
    }
    px
}

#[test]
fn the_border_line_is_one_pixel_all_around() {
    let (size, r) = (23, 10.0);
    let px = border_line(size, r);
    let alpha = |x: usize, y: usize| px[(y * size + x) * 4 + 3];
    let whole = (255.0 * BORDER_ALPHA).round() as u8;
    assert_eq!([alpha(11, 0), alpha(0, 11), alpha(22, 11), alpha(11, 22)], [whole; 4]);
    assert_eq!([alpha(11, 1), alpha(1, 11), alpha(11, 11), alpha(0, 0), alpha(22, 22)], [0; 5]);
    // The curve: as much of it in every corner.
    let corner = |fx: bool, fy: bool| -> u32 {
        (0..10).flat_map(|y| (0..10).map(move |x| (x, y)))
            .map(|(x, y)| alpha(if fx { 22 - x } else { x }, if fy { 22 - y } else { y }) as u32).sum()
    };
    let one = corner(false, false);
    assert!(one > 10 * whole as u32 && [corner(true, false), corner(false, true), corner(true, true)] == [one; 3]);
}

/// The scale of the display `win` is on.
fn shadow_scale(win: RECT) -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (96u32, 96u32);
    unsafe {
        let _ = GetDpiForMonitor(MonitorFromRect(&win, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    dx.max(96) as f32 / 96.0
}

/// How far a window's shadow reaches past its edges (screen pixels, with a little room).
fn shadow_reach(win: RECT) -> i32 {
    let s = shadow_scale(win);
    (Shade::of(true, true).below().max(Shade::of(true, false).below()) * s).ceil() as i32 + 8
}

/// A shadow picture: the picture, its size in pixels, how much larger than the window it is on
/// every side and how much lower it sits (see `Lamp::shadow_picture`).
type Shadow = (CompositionDrawingSurface, u32, u32, f32, f32);
type ShadowMade = RefCell<Option<((i32, i32, bool, bool, u32), Shadow)>>;

/// The error function (Abramowitz and Stegun 7.1.26, good to about 1e-7): how much of a
/// blurred edge has been crossed.
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let y = 1.0 - (((((1.061_405_4 * t - 1.453_152) * t) + 1.421_413_7) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-x * x).exp();
    if x >= 0.0 { y } else { -y }
}
/// Keyframes of the plain shrink (the compositor draws straight lines between them).
const STEPS: usize = 20;

/// The plain shrink's timing (cubic bezier 0.4, 0, 0.2, 1): quick to start, gentle to land.
fn scale_ease(t: f32) -> f32 {
    let (x1, y1, x2, y2) = (0.4f32, 0.0f32, 0.2f32, 1.0f32);
    let bez = |a: f32, b: f32, u: f32| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

struct Lamp {
    /// Restore under the backdrop until a new full-size picture arrives.
    awaiting_frame: Option<(HWND, RECT, HMONITOR, Instant)>,
    hwnd: HWND,
    gfx: Gfx,
    /// Last run (window, minimizing?, when): Windows asks twice per minimize.
    last: Option<(isize, bool, Instant)>,
    /// A minimized window the effect is pouring back out: it's restored when the effect ends.
    pending: Option<HWND>,
    /// A minimize that's covered by its plain picture, waiting for its pieces: the window first
    /// (`last` may be another one by then).
    queued: Option<(HWND, Arc<snapshot::Snap>, RECT, RECT, CompositionDrawingSurface)>,
    /// The drop shadow drawn under the effect: switched off once the real window (with its
    /// own) is back under it, so the two never stack.
    shade: RefCell<Option<ContainerVisual>>,
    /// A restore's last frame: one picture exactly over the window (see `run`).
    sharp: RefCell<Option<SpriteVisual>>,
    /// What moves before it, and the border line around it once it has taken over. The line is
    /// see-through: each other one under it (the pieces', the window's own) would show it brighter.
    pieces: RefCell<Option<ContainerVisual>>,
    line: RefCell<Option<SpriteVisual>>,
    /// The genie on the dock's glass, on its way to the icon (see `dock::pour`).
    on_glass: RefCell<Option<crate::dock::pour::Pour>>,
    /// How much the funnel follows its icon, while it plays: let go of, it stops moving.
    share: RefCell<Option<CompositionPropertySet>>,
    /// The last shadow picture drawn, for a window of that size (width, height, dark, scale):
    /// a minimize's cover and its pieces use the same one, and windows keep their size.
    shadow_made: ShadowMade,
    /// Its window is the one in use, with the deeper shadow (see `is_front`).
    front: Cell<bool>,
    /// What was under the bottom edge of the window coming back (the window, its scale, where,
    /// the picture), to see its shadow by once it's there.
    under_edge: RefCell<Option<(HWND, f32, RECT, Vec<u8>)>>,
    /// The still picture of what's behind a window coming back (see `bring_back_early`).
    backdrop: Option<(HWND, Gfx)>,
    /// A window to bring back as soon as the backdrop covers its spot.
    early: Option<HWND>,
    /// The restore playing now: its window, the picture the pieces show (redrawn in place
    /// with new pictures of the window), the picture's size, the window's place, and when
    /// the window came back.
    live: Option<(HWND, CompositionDrawingSurface, u32, u32, RECT, Option<Instant>)>,
    /// The cover for the window in front, built ahead of time and waiting over it, invisible
    /// (see `stand_by`).
    standby: Option<Standby>,
    /// The window to minimize when TIMER_MINIMIZE fires (see `before_minimize`).
    defer_min: Option<HWND>,
    /// A window coming back maximized: its picture from when it went (how it should look).
    /// Browsers and web-based apps (Zen, Steam) draw themselves at their un-maximized size for
    /// their first moments back, so new pictures of them are only used once they look like this
    /// again, and the effect's last frame stays over them until then (see `TIMER_DONE`).
    maxed_look: Option<Arc<snapshot::Snap>>,
    /// A compatible fresh frame has been installed for the handoff.
    settled: Cell<bool>,
    /// A window coming back set off with an enlarged preview, and no sharp picture is in yet.
    soft: Cell<bool>,
    /// Since when the effect's end has been waiting for that.
    settle_wait: Cell<Option<Instant>>,
    /// Coming back with other windows (Win+D): one of them has a backdrop that hides the whole
    /// display, for all of them.
    wide: Cell<bool>,
    /// With them, its window only comes back once the effects have played (see `bring_back_desktop`).
    late: Cell<bool>,
    /// Its last frame is up, and waits for the other windows' since then (see `all_out`).
    out: Cell<Option<Instant>>,
}

/// How long the effect's last frame may wait over a window coming back maximized for it to
/// draw itself at its full size.
// A scaled preview is useful while moving, but should never obscure a ready window
// for another half second. Give a late redraw one capture interval at most.
const SETTLE_MAX_MS: u128 = 120;
const UPSCALED_WAIT_MS: u128 = 55;

#[test]
#[ignore = "Needs Windows composition"]
fn hidden_restore_upgrades_final_sprite() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = Engine::new().unwrap();
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(crate::lamp_wndproc),
            hInstance: HINSTANCE(GetModuleHandleW(None).unwrap().0),
            lpszClassName: w!("HarborDockLamp"),
            ..Default::default()
        });
        let lamp = Lamp::new(&engine).unwrap();
        let win = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let small = lamp.gfx.image_surface(&vec![255;960*540*4], 960, 540).unwrap();
        let sprite = lamp.framed_picture(&small, 0., 0., 1920., 1080.).unwrap();
        let old = sprite.Brush().unwrap();
        *lamp.sharp.borrow_mut() = Some(sprite.clone());
        let snap = snapshot::Snap {
            w:1920, h:1080, pixels:vec![255;1920*1080*4], taken:Instant::now(),
            inset:(0,0,0,0), dark:false, no_border:false, shadow:true,
        };
        lamp.replace_final_image(&snap,win).unwrap();
        assert!(old != sprite.Brush().unwrap());
        let brush: CompositionSurfaceBrush = sprite.Brush().unwrap().cast().unwrap();
        let surface: CompositionDrawingSurface = brush.Surface().unwrap().cast().unwrap();
        assert_eq!(surface.Size().unwrap().Width, 1920.);
        assert_eq!(small.Size().unwrap().Width, 960.);
        assert!(!IsWindowVisible(lamp.hwnd).as_bool());
        let _ = DestroyWindow(lamp.hwnd);
    }
}

#[test]
#[ignore = "Requires two displays and interactive Windows composition"]
fn cross_display_minimize_without_capture() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let displays = crate::dock::list_displays();
        let src = displays.iter().find(|d| !d.primary).unwrap().rect;
        let dst = displays.iter().find(|d| d.primary).unwrap().rect;
        let engine = Engine::new().unwrap();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(crate::lamp_wndproc),
            hInstance: HINSTANCE(GetModuleHandleW(None).unwrap().0),
            lpszClassName: w!("HarborDockLamp"),
            ..Default::default()
        });
        prepare(&engine);
        for (style, edge, x) in [("scale", crate::config::Edge::Left, dst.left + 8),
            ("genie", crate::config::Edge::Right, dst.right - 48)] {
            set_style(style, edge);
            let target = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Minimize test"),
                WS_POPUP, src.left + 100, src.top + 100, 400, 240, None, None, None, None).unwrap();
            let _ = ShowWindow(target, SW_SHOWMINNOACTIVE);
            let icon = RECT { left: x, top: dst.top + 120, right: x + 40, bottom: dst.top + 160 };
            assert!(!play_minimized(&engine, target, icon));
            LAMP.with(|slot| assert!(slot.borrow().as_ref().unwrap().queued.is_some()));
            on_build();
            LAMP.with(|slot| {
                let slot = slot.borrow();
                let lamp = slot.as_ref().unwrap();
                let mut r = RECT::default();
                GetWindowRect(lamp.hwnd, &mut r).unwrap();
                assert!(lamp.busy() && lamp.gfx.root.Children().unwrap().Count().unwrap() > 1);
                assert!(r.left <= icon.left && r.right >= icon.right);
                assert!(r.left <= src.left + 100 && r.right >= src.left + 500);
            });
            assert!(snapshot::animation_frame(target).is_none());
            DestroyWindow(target).unwrap();
        }
        set_style("scale", crate::config::Edge::Bottom);
    }
}

#[test]
#[ignore = "Restores a temporary test window on an interactive Windows desktop"]
fn restore_animates_without_cached_pixels() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = Engine::new().unwrap();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(crate::lamp_wndproc),
            hInstance: HINSTANCE(GetModuleHandleW(None).unwrap().0),
            lpszClassName: w!("HarborDockLamp"),
            ..Default::default()
        });
        prepare(&engine);
        let displays = crate::dock::list_displays();
        let src = displays.iter().find(|d| !d.primary).unwrap_or(&displays[0]);
        let target = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Restore test"),
            WS_POPUP | WS_BORDER, src.rect.left + 120, src.rect.top + 120, 400, 240, None, None, None, None).unwrap();
        let _ = ShowWindow(target, SW_SHOWMINNOACTIVE);
        let icon = RECT { left: 280, top: 460, right: 320, bottom: 500 };
        assert!(snapshot::animation_frame(target).is_none());
        assert!(restore(&engine, target, icon, HWND_TOPMOST));
        let started = Instant::now();
        let mut animated = false;
        while started.elapsed().as_secs() < 3 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            while snapshot::take_ready().is_some() {}
            let busy = LAMP.with(|slot| {
                let slot = slot.borrow();
                let lamp = slot.as_ref().unwrap();
                animated |= lamp.live.as_ref().is_some_and(|live| live.0 == target)
                    && IsWindowVisible(lamp.hwnd).as_bool();
                lamp.busy()
            });
            if !busy { break; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let restored = !IsIconic(target).as_bool() && MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST) == src.hmon;
        DestroyWindow(target).unwrap();
        assert!(restored && animated && !covering());
    }
}

fn same_shape(w: u32, h: u32, other: &snapshot::Snap) -> bool {
    if w.min(h).min(other.w).min(other.h) < 8 { return false; }
    let a = w as u64 * other.h as u64;
    let b = h as u64 * other.w as u64;
    a.abs_diff(b) <= a.max(b) / 100
}

#[test]
fn restore_accepts_a_sharper_capture_of_the_same_window() {
    let frame = |w:u32,h:u32,shade:u8| snapshot::Snap {
        w,h,pixels:vec![shade; (w*h*4) as usize],taken:Instant::now(),
        inset:(0,0,0,0),dark:false,no_border:false,shadow:true,
    };
    let preview = frame(960,540,180);
    assert!(looks_like(&preview,&frame(1920,1080,180)));
    assert!(looks_like(&preview,&frame(1920,1079,180)));
    assert!(!looks_like(&preview,&frame(1920,1080,0)));
    assert!(!looks_like(&preview,&frame(1280,1024,180)));
    assert_eq!(difference(&preview,&frame(960,540,180)), Some(0.0));
    assert!(difference(&preview,&frame(1280,1024,180)).is_none());
}

// GPU-backed apps can return a solid background before their first paint.
// Ignore the outer border and look for detail inside the window.
fn has_content(snap: &snapshot::Snap) -> bool {
    let (w, h) = (snap.w as usize, snap.h as usize);
    if w < 8 || h < 8 { return false; }
    let center = (h / 2 * w + w / 2) * 4;
    let reference = &snap.pixels[center..center + 3];
    for y in (3..h - 3).step_by((h / 160).max(1)) {
        for x in (3..w - 3).step_by((w / 240).max(1)) {
            let pixel = (y * w + x) * 4;
            if (0..3).any(|i| snap.pixels[pixel + i].abs_diff(reference[i]) > 12) {
                return true;
            }
        }
    }
    false
}

#[test]
fn a_dark_unpainted_window_is_not_ready_for_restore() {
    let mut snap = snapshot::Snap {
        w: 80, h: 60, pixels: vec![26; 80 * 60 * 4], taken: Instant::now(),
        inset: (0, 0, 0, 0), dark: true, no_border: false, shadow: true,
    };
    snap.pixels[..80 * 4].fill(255);
    assert!(!has_content(&snap));
    snap.pixels[80 * 10 * 4..80 * 11 * 4].fill(220);
    assert!(has_content(&snap));
}

/// Compare corresponding points even if the cached frame is a thumbnail.
fn looks_like(a: &snapshot::Snap, b: &snapshot::Snap) -> bool {
    difference(a, b).is_some_and(|d| d < 10.0)
}

/// How much two pictures differ in brightness, on average (of 255). None: in shape too.
fn difference(a: &snapshot::Snap, b: &snapshot::Snap) -> Option<f32> {
    if !same_shape(a.w, a.h, b) { return None; }
    let (cols, rows) = (64, 36);
    let mut sum = 0.0f32;
    for gy in 0..rows {
        for gx in 0..cols {
            let luma = |frame: &snapshot::Snap| {
                let (w, h) = (frame.w as usize, frame.h as usize);
                let x = (gx * 2 + 1) * w / (cols * 2);
                let y = (gy * 2 + 1) * h / (rows * 2);
                let i = (y * w + x) * 4;
                let p = &frame.pixels;
                0.11 * p[i] as f32 + 0.59 * p[i+1] as f32 + 0.3 * p[i+2] as f32
            };
            sum += (luma(a) - luma(b)).abs();
        }
    }
    Some(sum / ((cols * rows) as f32))
}

/// A minimize cover made ready before the minimize: for which window, the window's place and
/// its icon's when it was made, and what `start` would have put up.
struct Standby {
    target: isize,
    place: RECT,
    icon: RECT,
    snap: Arc<snapshot::Snap>,
    win: RECT,
    picture: CompositionDrawingSurface,
    /// When it was built (not just repainted).
    made: Instant,
}

/// Win+D animates every window that can be seen, all at once: an effect each, up to this many
/// (the ones in front). The window in front has the first, and the others follow in the order they
/// lie over each other. Everything else uses the first.
const SLOTS: usize = 8;

thread_local! {
    static LAMPS: [RefCell<Option<Lamp>>; SLOTS] = const { [const { RefCell::new(None) }; SLOTS] };
    static SLOT: Cell<usize> = const { Cell::new(0) };
}

/// The effect being worked with (see `in_slot`).
struct Current;
static LAMP: Current = Current;

impl Current {
    fn with<R>(&self, f: impl FnOnce(&RefCell<Option<Lamp>>) -> R) -> R {
        let slot = SLOT.with(|s| s.get());
        LAMPS.with(|l| f(&l[slot]))
    }
}

/// Runs `f` with `LAMP` being the effect in `slot`.
fn in_slot<R>(slot: usize, f: impl FnOnce() -> R) -> R {
    let before = SLOT.with(|s| s.replace(slot));
    let result = f();
    SLOT.with(|s| s.set(before));
    result
}

fn first_slot() -> bool {
    SLOT.with(|s| s.get()) == 0
}

/// Runs `f` for the effect that `hwnd` is the window of.
pub fn for_window<R>(hwnd: HWND, f: impl FnOnce() -> R) -> R {
    let slot = LAMPS.with(|l| l.iter().position(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.hwnd == hwnd))));
    in_slot(slot.unwrap_or(0), f)
}

static ENABLED: AtomicBool = AtomicBool::new(true);
/// The genie (bending into a funnel) rather than a plain shrink into the icon ("lamp_style").
static GENIE: AtomicBool = AtomicBool::new(false);
static SIDE: AtomicBool = AtomicBool::new(false);

/// Genie or plain shrink (the "lamp_style" setting).
pub fn set_style(style: &str, edge: crate::config::Edge) {
    GENIE.store(style.trim().eq_ignore_ascii_case("genie"), Ordering::Relaxed);
    SIDE.store(edge.side(), Ordering::Relaxed);
}

pub(crate) fn genie() -> bool {
    GENIE.load(Ordering::Relaxed)
}

/// Turns the effect on or off (the "magic_lamp" setting). Off: Windows' own shrink into the icon.
/// On: Windows' own animation stays on, but is switched off for a moment around each minimize
/// (see `quiet_windows_animation`), so it doesn't play on top of the effect (it can't be
/// switched off for one window from outside its app).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if on {
        // Watches for minimize-button clicks, to show the cover before the window goes.
        crate::premin::start();
        // A marker left by an earlier run that had it switched off for a moment and then didn't
        // get to put it back (killed, crashed): it was on in the user's settings, so back on.
        if !HELD.load(Ordering::Relaxed) && (windows_animation() || held_marker().exists()) {
            set_windows_animation(true);
            HELD.store(true, Ordering::Relaxed);
            if let Some(dir) = held_marker().parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            crate::config::write_if_changed(&held_marker(), "1");
        }
    } else {
        release_windows_animation();
        stand_down_all();
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Each `quiet_windows_animation`, numbered: only the last one's timer switches it back on.
static QUIET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The dock has Windows' own animation switched off right now.
static QUIETED: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

/// A minimize is coming (the dock is about to minimize a window, or a minimize button or
/// Win+D, Win+M or Win+Down was pressed: see `premin`): Windows' own animation is switched off
/// for a moment, or it would play its shrink on top of the lamp. It's on the rest of the time,
/// for everything else it animates: maximizing, opening and closing windows.
/// Only when it's on in the user's settings. Any thread.
pub fn quiet_windows_animation() -> u32 {
    if !HELD.load(Ordering::Relaxed) || !ENABLED.load(Ordering::Relaxed) {
        return 0;
    }
    let Ok(mut off) = QUIETED.lock() else { return 0 };
    // Given back while this waited (the effect was turned off).
    if !HELD.load(Ordering::Relaxed) {
        return 0;
    }
    // Off, but not by the dock: the user turned it off since, so it's theirs again.
    if !*off && !windows_animation() {
        HELD.store(false, Ordering::Relaxed);
        let _ = std::fs::remove_file(held_marker());
        log("windows animation: turned off in Windows' settings");
        return 0;
    }
    let n = QUIET.fetch_add(1, Ordering::AcqRel) + 1;
    set_windows_animation(false);
    *off = true;
    drop(off);
    log("windows animation: off for a moment");
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(QUIET_MS));
        let Ok(mut off) = QUIETED.lock() else { return };
        if QUIET.load(Ordering::Acquire) == n && HELD.load(Ordering::Relaxed) {
            set_windows_animation(true);
            *off = false;
        }
    });
    n
}

/// How long Windows' own animation keeps out of a minimize: the minimize itself (the button let
/// go, a few windows going at Win+D) and its start, with room to spare.
const QUIET_MS: u64 = 1500;

/// `target` has just minimized (its app's dock icon is at `icon`): pour its last picture
/// into the icon. Restores that Windows starts itself (Alt+Tab etc.) just appear: the window
/// is already on screen by then, so the effect can't stand in for it.
/// Returns false when the caller should still request a preview.
pub fn play(engine: &Rc<Engine>, target: HWND, icon: RECT) -> bool {
    if !ENABLED.load(Ordering::Relaxed) {
        return true;
    }
    // Win+D's own effects see to it.
    if GOING.with(|g| g.get()).is_some_and(|t| t.elapsed().as_millis() < DESKTOP_MS) {
        return true;
    }
    if windows_animation() {
        log("minimize: skipped, Windows animation on");
        // A cover shown for it that didn't fit any more (too old) goes away too, instead of
        // staying on the screen over whatever comes next.
        LAMP.with(|l| {
            if let Some(lamp) = l.try_borrow_mut().ok().as_mut().and_then(|l| l.as_mut()) {
                if lamp.standby.as_ref().is_some_and(|s| s.target == target.0 as isize) {
                    log("minimize: Windows animates it; waiting cover put away");
                    lamp.clear_standby();
                }
            }
        });
        return true;
    }
    play_minimized(engine, target, icon)
}

fn play_minimized(engine: &Rc<Engine>, target: HWND, icon: RECT) -> bool {
    if !unsafe { IsIconic(target) }.as_bool() {
        log("minimize: skipped, not iconic at event");
        return true;
    }
    let Some(win) = restored_rect(target) else {
        log("minimize: skipped, no restored rectangle");
        return true;
    };
    log(&format!("minimize starts, windows animation on: {}", windows_animation()));
    // Already running for this window.
    let recent = LAMP.with(|l| {
        l.borrow().as_ref().and_then(|l| l.last).is_some_and(|(h, m, t)| h == target.0 as isize && m && t.elapsed().as_millis() < 400)
    });
    if recent {
        log("minimize: skipped, recent minimize");
        return true;
    }
    let t0 = Instant::now();
    // The cover is already built and waiting over the window: just make it visible.
    let ready = LAMP.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().map(|lamp| lamp.take_standby(target, win, icon))).unwrap_or(false));
    if ready {
        log(&format!("minimize: waiting cover shown in {:?}", t0.elapsed()));
        // The cover may be a copy of the screen, which isn't kept. If the picture that is kept, from
        // before the press, shows the same (no other tab since), the window can come back with it.
        let shown = LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(|lamp| lamp.queued.as_ref().map(|q| q.1.clone()))));
        if let Some(shown) = shown {
            snapshot::confirm_last_look(target, |kept| difference(kept, &shown).is_some_and(|d| d < 2.0));
        }
        return true;
    }
    snapshot::collect_press(target);
    let Some(snap) = snapshot::minimize_frame(target)
        .filter(|s| crate::premin::current(target, s.taken) && has_content(s)) else {
        // Not over another window's own picture still on its way: Win+M and Win+D minimize
        // every window at once, and only the one in front has a fresh picture.
        let playing = LAMP.with(|l| l.try_borrow().ok().is_some_and(|l| l.as_ref().is_some_and(|lamp| lamp.busy() && other_minimize(lamp.last, target.0 as isize))));
        if playing {
            log("minimize: another window's effect is playing");
            return false;
        }
        // A fast click can leave us without a new picture. For the moment it shows, shrinking, an
        // older one does. Without any (an app protected from capture), no effect.
        let older = snapshot::get(target).filter(|s| has_content(s) && {
            let shown = visible_part(s, win);
            same_shape((shown.right - shown.left).max(0) as u32, (shown.bottom - shown.top).max(0) as u32, s)
        });
        log(&match &older {
            Some(s) => format!("minimize: no new picture, one {:?} old plays", s.taken.elapsed()),
            None => format!("minimize: no picture that fits, no effect (has one: {})", snapshot::get(target).is_some()),
        });
        if let Some(s) = older { start(engine, target, &s, win, icon, true); }
        return false;
    };
    let started = start(engine, target, &snap, win, icon, true);
    log(&format!("minimize: effect ready in {:?}, picture {}x{} for window {}x{}", t0.elapsed(), snap.w, snap.h, win.right - win.left, win.bottom - win.top));
    started
}

/// Was the last effect another window's minimize?
fn other_minimize(last: Option<(isize, bool, Instant)>, target: isize) -> bool {
    last.is_some_and(|(window, minimizing, _)| minimizing && window != target)
}

#[test]
fn older_pictures_only_give_way_to_another_windows_minimize() {
    let now = Instant::now();
    assert!(other_minimize(Some((1, true, now)), 2));
    assert!(!other_minimize(Some((1, true, now)), 1));
    assert!(!other_minimize(Some((1, false, now)), 2));
    assert!(!other_minimize(None, 2));
}

/// Puts an effect window (always-on-top) just under the docks and the top bars, so none vanishes
/// under it: a minimizing window flows into its icon from behind the dock, and the still pictures
/// before and after the effect (as big as a maximized window, or with room for the shadow of one
/// that's close to the top bar) leave them showing.
pub(crate) fn under_docks(hwnd: HWND) {
    unsafe {
        let docks: Vec<HWND> = crate::dock::dock_windows()
            .into_iter()
            .chain(crate::topbar::windows())
            .filter(|d| IsWindowVisible(*d).as_bool() && (GetWindowLongW(*d, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0)
            .collect();
        // The lowest of them in the stacking order: under that one is under all of them.
        let mut lowest = None;
        let mut w = GetTopWindow(None).unwrap_or_default();
        for _ in 0..4096 {
            if w.is_invalid() {
                break;
            }
            if docks.contains(&w) {
                lowest = Some(w);
            }
            w = GetWindow(w, GW_HWNDNEXT).unwrap_or_default();
        }
        if let Some(d) = lowest {
            if d != hwnd {
                let _ = SetWindowPos(hwnd, d, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

thread_local! {
    /// Windows whose covers go up for their return from Win+D. When the last one is up, Windows
    /// is asked to bring them all back.
    static WAITING: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// The windows being brought back, and since when (Windows does it a moment after it's asked).
    static ASKED: RefCell<Option<(Vec<isize>, Instant)>> = const { RefCell::new(None) };
    /// The windows that could be seen when Win+D put them away, the one in front first.
    static PUT_AWAY: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    static PRESSES: Cell<Presses> = const { Cell::new(Presses { turn: false, since: None }) };
    /// All windows that were open then.
    static WERE_OPEN: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// When Win+D last started to put the windows away.
    static GOING: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The pictures they went with, for coming back soon after. Dropped after `keep_pictures_ms`.
    static PICTURES: RefCell<Vec<(isize, Arc<snapshot::Snap>)>> = const { RefCell::new(Vec::new()) };
}

/// How long the cover takes to fade off the other windows.
const REVEAL_MS: u32 = 120;
/// The same for a window that comes back alone.
const OWN_REVEAL_MS: u32 = 80;

/// Fades `visual` out in `over` milliseconds (0: at once), with this much of it left halfway.
fn fade_away(c: &Compositor, visual: &ContainerVisual, over: u32, halfway: f32) {
    let _ = visual.StopAnimation(&HSTRING::from("Opacity"));
    let fading = over > 0 && (|| -> Result<()> {
        let fade = c.CreateScalarKeyFrameAnimation()?;
        let linear = c.CreateLinearEasingFunction()?;
        fade.InsertKeyFrame(0.0, 1.0)?;
        fade.InsertKeyFrameWithEasingFunction(0.5, halfway, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(1.0, 0.0, &linear)?;
        fade.SetDuration(ms(over))?;
        visual.StartAnimation(&HSTRING::from("Opacity"), &fade)
    })().is_ok();
    if !fading { let _ = visual.SetOpacity(0.0); }
}
/// The taskbar's command for Win+D.
const TOGGLE_DESKTOP: usize = 407;
/// How long Windows gets to put the windows away or bring them back after Win+D.
const DESKTOP_MS: u128 = 700;
/// After this (it takes about 30), the dock brings them back itself.
const BACK_MS: u128 = 300;
/// How long an effect waits for the other windows Win+D puts away or brings back.
const TOGETHER_MS: u128 = 150;
const ALL_OUT_MS: u128 = 600;
/// How long the pictures of the windows Win+D put away are kept: for a look at the desktop, and back.
/// Large ones (many windows on 4K displays) only for a quick return.
fn keep_pictures_ms(bytes: usize) -> u32 {
    if bytes <= 96 * 1024 * 1024 { 120_000 } else { 10_000 }
}

#[test]
fn large_pictures_are_not_kept_for_long() {
    let window = |w: usize, h: usize| w * h * 4;
    assert_eq!(keep_pictures_ms(4 * window(2560, 1440)), 120_000);
    assert_eq!(keep_pictures_ms(4 * window(3840, 2160)), 10_000);
}
/// The covers for a Win+D had this long to get on the screen, should nobody say that they have.
const COVERS_UP_MS: u32 = 120;

/// `hwnd` came back from being minimized: the desktop Win+D left is no more. (Heard of late, it may
/// have gone again with the next press.)
pub fn window_back(hwnd: HWND) {
    if unsafe { IsIconic(hwnd) }.as_bool() || GOING.with(|g| g.get()).is_some_and(|t| t.elapsed().as_millis() < DESKTOP_MS) { return; }
    PUT_AWAY.with_borrow_mut(|w| w.clear());
}

/// Does a press of Win+D after one that put windows away bring them back? A window that stayed
/// open is no reason to put them all away again. `gone`: for each of those windows, has it gone
/// (empty once one came back)? `open`: the windows open now, `before`: those open at that press.
fn bring_back(gone: &[bool], open: &[isize], before: &[isize]) -> bool {
    gone.contains(&true) && open.iter().all(|w| before.contains(w))
}

#[test]
fn a_window_that_stays_does_not_make_the_next_press_put_them_away_again() {
    assert!(bring_back(&[true, false], &[2], &[1, 2]));
    assert!(bring_back(&[true, true], &[], &[1, 2]));
    // Opened since: that one is to go too. And one came back, or none ever went.
    assert!(!bring_back(&[true, true], &[3], &[1, 2]));
    assert!(!bring_back(&[], &[2], &[1, 2]));
    assert!(!bring_back(&[false, false], &[1, 2], &[1, 2]));
}

/// Win+D pressed while windows are still on their way: started in the middle, the other way would
/// cut their effects short, hide windows that are coming back, and have no pictures to play with.
/// It waits until they have arrived.
#[derive(Default, Clone, Copy)]
struct Presses {
    /// Go the other way then? Every other press takes the one before it back.
    turn: bool,
    since: Option<Instant>,
}

/// However long that takes, a press isn't kept waiting for longer.
const PRESS_WAIT_MS: u128 = 2500;

impl Presses {
    fn add(&mut self, now: Instant) {
        self.turn = !self.turn;
        self.since.get_or_insert(now);
    }

    /// What to do now: `None`, wait on. Otherwise whether to go the other way.
    fn due(&mut self, on_their_way: bool, now: Instant) -> Option<bool> {
        if on_their_way && self.since.is_some_and(|t| now.duration_since(t).as_millis() < PRESS_WAIT_MS) { return None; }
        Some(std::mem::take(self).turn)
    }
}

#[test]
fn presses_while_windows_are_on_their_way_count_once_they_arrived() {
    let (mut p, t0) = (Presses::default(), Instant::now());
    p.add(t0);
    assert_eq!(p.due(true, t0), None);
    assert_eq!(p.due(false, t0), Some(true));
    // Twice: there and back again is where they are.
    p.add(t0);
    p.add(t0);
    assert_eq!(p.due(false, t0), Some(false));
    for _ in 0..3 { p.add(t0); }
    assert_eq!(p.due(true, t0 + std::time::Duration::from_millis(3000)), Some(true));
    assert_eq!(p.due(false, t0), Some(false));
}

fn on_their_way() -> bool {
    let effects = (0..SLOTS).any(|slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().map_or(true, |l| l.as_ref().is_some_and(|lamp| lamp.busy())))));
    let going = GOING.with(|g| g.get()).is_some_and(|t| t.elapsed().as_millis() < DESKTOP_MS)
        && PUT_AWAY.with_borrow(|p| p.iter().any(|&w| !crate::apps::put_away(HWND(w as *mut _))));
    let coming = ASKED.with_borrow(|a| a.as_ref().map(|a| a.0.clone())).is_some_and(|w| w.into_iter().any(|w| still_coming(HWND(w as *mut _))));
    effects || going || coming || WAITING.with_borrow(|w| !w.is_empty())
}

/// Win+D, which the keyboard watcher kept from Windows (see `premin`). True: call `presses_due`
/// in a moment.
pub fn show_desktop(engine: &Rc<Engine>) -> bool {
    PRESSES.with(|p| {
        let mut presses = p.get();
        presses.add(Instant::now());
        p.set(presses);
    });
    presses_due(engine)
}

/// Carries out the presses, unless windows are still on their way: then true.
pub fn presses_due(engine: &Rc<Engine>) -> bool {
    let on_their_way = on_their_way();
    let due = PRESSES.with(|p| {
        let mut presses = p.get();
        let due = presses.due(on_their_way, Instant::now());
        p.set(presses);
        due
    });
    match due {
        None => return true,
        Some(false) => return false,
        Some(true) if on_their_way => log("show desktop: windows still on their way, not waiting any longer"),
        Some(true) => {}
    }
    let gone: Vec<bool> = PUT_AWAY.with_borrow(|p| p.iter().map(|&w| crate::apps::put_away(HWND(w as *mut _))).collect());
    let open: Vec<isize> = crate::apps::open_windows().iter().map(|w| w.0 as isize).collect();
    if WERE_OPEN.with_borrow(|before| bring_back(&gone, &open, before)) || crate::apps::desktop_showing(unsafe { GetForegroundWindow() }) {
        bring_back_desktop(engine);
    } else {
        put_away_desktop(engine);
    }
    false
}

/// The windows that can be seen, the one in front first, of those with an icon to go to (not
/// small helper windows, a screen recorder's).
fn seen_windows() -> Vec<HWND> {
    let mut above: Vec<RECT> = Vec::new();
    let mut seen: Vec<HWND> = Vec::new();
    for w in crate::apps::open_windows() {
        let Some(area) = crate::apps::visible_bounds(w) else { continue };
        if crate::apps::put_away(w) { continue; }
        if seen.len() < SLOTS && shows(area, &above) && crate::dock::restore_spot(w).is_some() { seen.push(w); }
        above.push(area);
    }
    seen
}

/// The Win key went down. Should it become Win+D, the windows behind others have to be asked for
/// their pictures, which takes them a moment: ask now.
pub fn pictures_soon() {
    if !ENABLED.load(Ordering::Relaxed) { return; }
    for w in seen_windows() {
        if snapshot::minimize_frame(w).is_none() { crate::request_window_snapshot(w); }
    }
}

/// Every window that can be seen goes into its icon. Left to Windows, a window is gone before
/// its cover can be up (browsers), and flashes back as the effect starts. So the covers go up
/// first, then Windows is asked to put them all away, and the effects play once they went.
fn put_away_desktop(engine: &Rc<Engine>) {
    let tops = seen_windows();
    WERE_OPEN.with(|w| w.replace(crate::apps::open_windows().iter().map(|w| w.0 as isize).collect()));
    let t0 = Instant::now();
    quiet_windows_animation();
    // Still coming back from the last one: the effects are in the way of a new picture.
    let playing = (0..SLOTS).any(|slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.busy())))));
    // All pictures first: a cover would get into the next one.
    let waiting = tops.first().is_some_and(|&w| waiting_cover_fits(w));
    let mut snaps: Vec<Option<Arc<snapshot::Snap>>> = tops.iter().enumerate().map(|(slot, &w)| {
        if slot == 0 && waiting { return None; }
        let (_, dock) = crate::dock::restore_spot(w)?;
        snapshot::minimize_frame(w).filter(|s| has_content(s))
            .or_else(|| snapshot::screen_frame(w, dock))
            .or_else(|| if playing { kept_picture(w) } else { None })
            .filter(|s| has_content(s))
    }).collect();
    // Something lies over the rest: ask the windows themselves, which takes longer.
    let ask: Vec<HWND> = (0..tops.len()).filter(|&i| snaps[i].is_none() && !(i == 0 && waiting)).map(|i| tops[i]).collect();
    if !ask.is_empty() {
        let taken = crate::capture_windows_now(&ask);
        log(&format!("show desktop: {} of {} covered windows gave a picture, {:?} so far", taken.len(), ask.len(), t0.elapsed()));
        for (i, &w) in tops.iter().enumerate().filter(|(_, w)| ask.contains(w)) {
            snaps[i] = taken.iter().find(|(t, _)| *t == w).map(|(_, s)| s.clone())
                // Too slow. For a window behind another, an older picture will do.
                .or_else(|| if i > 0 { kept_picture(w).or_else(|| snapshot::get(w)) } else { None })
                .filter(|s| has_content(s));
            if snaps[i].is_none() { log(&format!("show desktop: no picture of a {} window", crate::apps::class_name(w))); }
        }
    }
    // The one in front first: the others' covers go under it (see `Lamp::show_at`), and would hide
    // its window before it's covered.
    let ready: Vec<_> = snaps.into_iter().enumerate().filter_map(|(slot, snap)| {
        if snap.is_none() && !(slot == 0 && waiting) { return None; }
        let w = tops[slot];
        Some((slot, w, place_now(w)?, crate::dock::restore_spot(w)?.0, snap))
    }).collect();
    let mut pictures = Vec::new();
    let mut first = None;
    let mut covered = 0;
    for (slot, w, place, icon, snap) in ready {
        let up = in_slot(slot, || put_up(engine, w, place, icon, snap));
        if let Some((lamp, snap)) = up {
            first.get_or_insert((slot, lamp));
            pictures.push((w.0 as isize, snap));
            covered += 1;
        }
    }
    log(&format!("show desktop: {covered} of {} covers put up in {:?}", tops.len(), t0.elapsed()));
    PICTURES.with(|p| p.replace(pictures));
    PUT_AWAY.with(|p| p.replace(tops.iter().map(|w| w.0 as isize).collect()));
    GOING.with(|g| g.set(Some(Instant::now())));
    let Some((slot, lamp)) = first else {
        let_windows_animate();
        ask_taskbar();
        return;
    };
    unsafe { SetTimer(lamp, TIMER_COVERS_UP, COVERS_UP_MS, None); }
    // The effects share one compositor: this waits for every cover.
    let raw = lamp.0 as isize;
    in_slot(slot, || LAMP.with(|l| {
        let Ok(l) = l.try_borrow() else { return };
        let Some(lamp) = l.as_ref() else { return };
        let _ = lamp.gfx.compositor.RequestCommitAsync().and_then(|op| {
            op.SetCompleted(&windows::Foundation::AsyncActionCompletedHandler::new(move |_, _| {
                unsafe { let _ = PostMessageW(HWND(raw as *mut _), WM_APP_LAMP_COVERS_UP, WPARAM(0), LPARAM(0)); }
                Ok(())
            }))
        });
    }));
}

/// Can any of `area` be seen past the windows `above` it?
fn shows(area: RECT, above: &[RECT]) -> bool {
    if area.left >= area.right || area.top >= area.bottom { return false; }
    let Some((o, rest)) = above.split_first() else { return true };
    if o.left >= area.right || o.right <= area.left || o.top >= area.bottom || o.bottom <= area.top { return shows(area, rest); }
    // What sticks out on each side of it.
    let (top, bottom) = (area.top.max(o.top), area.bottom.min(o.bottom));
    [RECT { bottom: o.top, ..area }, RECT { top: o.bottom, ..area },
        RECT { top, bottom, right: o.left, ..area }, RECT { top, bottom, left: o.right, ..area }]
        .into_iter().any(|part| shows(part, rest))
}

#[test]
fn a_window_shows_unless_the_ones_above_hide_all_of_it() {
    let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
    let area = rect(100, 100, 500, 400);
    assert!(shows(area, &[]));
    assert!(shows(area, &[rect(600, 100, 900, 400)]));
    assert!(!shows(area, &[rect(0, 0, 1920, 1080)]));
    assert!(!shows(area, &[area]));
    assert!(shows(area, &[rect(101, 100, 500, 400)]));
    // Two that hide it together, and the same two with a gap between them.
    assert!(!shows(area, &[rect(0, 0, 300, 500), rect(300, 0, 600, 500)]));
    assert!(shows(area, &[rect(0, 0, 300, 500), rect(301, 0, 600, 500)]));
    assert!(shows(area, &[rect(200, 200, 300, 300), rect(0, 0, 600, 390)]));
}

fn kept_picture(target: HWND) -> Option<Arc<snapshot::Snap>> {
    PICTURES.with_borrow(|p| p.iter().find(|(w, _)| *w == target.0 as isize).map(|(_, s)| s.clone()))
}

/// Covers `target`, which is about to be put away, with its picture (`None`: with the cover that
/// is waiting over it). The pieces follow once it has gone.
fn put_up(engine: &Rc<Engine>, target: HWND, place: RECT, icon: RECT, snap: Option<Arc<snapshot::Snap>>) -> Option<(HWND, Arc<snapshot::Snap>)> {
    if snap.is_none() && !waiting_cover_shown(target) { return None; }
    crate::dock::come_for(target, duration_ms());
    let (earlier, up) = LAMP.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return (None, None) };
        if l.is_none() {
            *l = Lamp::new(engine);
        }
        let Some(lamp) = l.as_mut() else { return (None, None) };
        let Some(snap) = snap else {
            let up = lamp.standby.take().map(|s| {
                crate::premin::publish_cover(None);
                lamp.last = Some((target.0 as isize, true, Instant::now()));
                lamp.queued = Some((target, s.snap.clone(), s.win, s.icon, s.picture));
                (lamp.hwnd, s.snap)
            });
            return (None, up);
        };
        lamp.clear_standby();
        let earlier = lamp.pending.take().or(lamp.early.take());
        lamp.drop_backdrop();
        let win = visible_part(&snap, place);
        lamp.front.set(is_front(target));
        let up = match lamp.cover(&snap, win, icon) {
            Ok(picture) => {
                lamp.last = Some((target.0 as isize, true, Instant::now()));
                lamp.queued = Some((target, snap.clone(), win, icon, picture));
                Some((lamp.hwnd, snap))
            }
            Err(e) => {
                log(&format!("show desktop: cover failed: {e:?}"));
                None
            }
        };
        (earlier, up)
    });
    if let Some(w) = earlier { restore_now(w); }
    up
}

/// Posted to an effect window: the graphics have taken the covers for Win+D.
pub const WM_APP_LAMP_COVERS_UP: u32 = WM_APP + 44;

pub fn on_covers_up(lamp: HWND) {
    // A screen refresh more for them to be on the screen.
    unsafe { SetTimer(lamp, TIMER_COVERS_UP, 17, None); }
}

/// The covers are on the screen: the windows can go.
fn covers_are_up() {
    GOING.with(|g| g.set(Some(Instant::now())));
    quiet_windows_animation();
    ask_taskbar();
    for slot in 0..SLOTS {
        in_slot(slot, || LAMP.with(|l| {
            if let Some(lamp) = l.try_borrow().ok().as_ref().and_then(|l| l.as_ref()).filter(|lamp| lamp.queued.is_some()) {
                unsafe { SetTimer(lamp.hwnd, TIMER_GONE, 10, None); }
            }
        }));
    }
    // One picture per window is a lot to hold on to.
    let kept = PICTURES.with_borrow(|p| p.iter().map(|(_, s)| s.pixels.len()).sum());
    in_slot(0, || LAMP.with(|l| {
        if let Some(lamp) = l.try_borrow().ok().as_ref().and_then(|l| l.as_ref()) {
            unsafe { SetTimer(lamp.hwnd, TIMER_FORGET, keep_pictures_ms(kept), None); }
        }
    }));
}

/// Plays the effect under whose cover a window was put away, once it's gone.
fn play_when_gone(lamp: HWND) {
    let target = LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(|lamp| lamp.queued.as_ref().map(|q| q.0.0 as isize))));
    let Some(target) = target else { return };
    let gone = |w: isize| crate::apps::put_away(HWND(w as *mut _));
    let since = GOING.with(|g| g.get()).map_or(u128::MAX, |t| t.elapsed().as_millis());
    // They go one after another: all set off together, unless one takes its time.
    if gone(target) && (since > TOGETHER_MS || PUT_AWAY.with_borrow(|all| all.iter().all(|&w| gone(w)))) {
        on_build();
    } else if since < DESKTOP_MS {
        unsafe { SetTimer(lamp, TIMER_GONE, 10, None); }
    } else {
        log("show desktop: window didn't go, cover put away");
        LAMP.with(|l| {
            if let Some(lamp) = l.try_borrow_mut().ok().as_mut().and_then(|l| l.as_mut()) { lamp.queued = None; }
        });
        unsafe { SetTimer(lamp, TIMER_HIDE, 10, None); }
    }
}

/// Win+D with the desktop showing: the windows it put away pour out of their icons as Windows
/// brings them all back under the effects' covers.
fn bring_back_desktop(engine: &Rc<Engine>) {
    // Pressed again before Windows got to it.
    if ASKED.with_borrow(|a| a.as_ref().is_some_and(|(w, _)| w.iter().any(|&w| still_coming(HWND(w as *mut _))))) { return; }
    let tops: Vec<HWND> = PUT_AWAY.with(|p| p.take()).into_iter().map(|w| HWND(w as *mut _))
        .filter(|&w| unsafe { IsIconic(w) }.as_bool()).take(SLOTS).collect();
    let all: Vec<isize> = tops.iter().map(|w| w.0 as isize).collect();
    // Several windows drawing themselves again, and the new pictures of them, keep the graphics
    // card so busy that the effects stutter. With a picture of each, the effects play first, and
    // the windows come back under their last frames.
    let late = tops.len() > 1 && tops.iter().all(|&w| restored_rect(w).is_some_and(|win| restore_picture(w, win).is_some()));
    quiet_windows_animation();
    WAITING.with(|w| w.replace(all.clone()));
    // (Their time starts once Windows is asked for them.)
    let from = Instant::now() + std::time::Duration::from_millis(if late { duration_ms() as u64 } else { 0 });
    ASKED.with(|a| a.replace(Some((all, from))));
    // What's behind the windows, a picture for each display, before any effect shows. Not while
    // one still does: it would be in the picture.
    let playing = (0..SLOTS).any(|slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.busy())))));
    let display = |w: HWND| unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) };
    let mut behind: Vec<(HMONITOR, Option<(snapshot::Snap, RECT)>)> = Vec::new();
    if !playing && (tops.len() > 1 || tops.iter().any(|&w| others_coming_back(w))) {
        for &w in &tops {
            if behind.iter().any(|(d, _)| *d == display(w)) { continue; }
            let Some((_, dock)) = crate::dock::restore_spot(w) else { continue };
            // The whole display, and what its windows cover of the next one.
            let area = tops.iter().filter(|&&t| display(t) == display(w)).filter_map(|&t| restored_rect(t))
                .fold(whole_display(w), |a, win| union(a, cover_area(win)));
            if let Some(snap) = snapshot::screen(area, dock) { behind.push((display(w), Some((snap, area)))); }
        }
    }
    let mut plain = tops.len();
    // From the back to the front, so that each effect goes over the ones behind it.
    for (slot, &w) in tops.iter().enumerate().rev() {
        // Looked up before the display's picture is taken: a window whose icon is gone needs none.
        let done = crate::dock::restore_spot(w).is_some_and(|(icon, dock)| {
            let share = match behind.iter_mut().find(|(d, _)| *d == display(w)).map(|(_, b)| b.take()) {
                None => Share::Own,
                Some(None) => Share::Under,
                Some(Some((snap, area))) => Share::Display(snap, area),
            };
            let first = matches!(share, Share::Display(..));
            let done = in_slot(slot, || restore_as(engine, w, icon, dock, share, late));
            // The picture went with it: the windows in front take their own.
            if first && !done { behind.retain(|(d, _)| *d != display(w)); }
            done
        });
        if done {
            plain -= 1;
        } else {
            WAITING.with_borrow_mut(|v| v.retain(|&v| v != w.0 as isize));
        }
    }
    if plain == tops.len() {
        // No icons or no way to cover them: Windows brings them back its own way.
        let_windows_animate();
        toggle_desktop();
    } else if WAITING.with_borrow(|w| w.is_empty()) {
        toggle_desktop();
    }
}

/// Is `target` to come back with the others, and hasn't yet?
fn still_coming(target: HWND) -> bool {
    ASKED.with_borrow(|a| a.as_ref().is_some_and(|(w, at)| w.contains(&(target.0 as isize)) && at.elapsed().as_millis() < DESKTOP_MS))
        && unsafe { IsIconic(target) }.as_bool()
}

/// What IShellDispatch4::ToggleDesktop sends. That goes to the first window of the taskbar's
/// name, which is the dock's own while it has a tray (see `tray`).
fn ask_taskbar() -> bool {
    crate::tray::windows_taskbar()
        .is_some_and(|bar| unsafe { PostMessageW(bar, WM_COMMAND, WPARAM(TOGGLE_DESKTOP), LPARAM(0)) }.is_ok())
}

/// Asks Windows to bring the windows back. Should that leave them minimized (Windows had nothing
/// to bring back), the ones in `ASKED` come back by themselves.
fn toggle_desktop() {
    let asked = ask_taskbar();
    let windows = ASKED.with_borrow_mut(|a| a.as_mut().map(|(w, at)| {
        *at = Instant::now();
        w.clone()
    })).unwrap_or_default();
    let Some(&front) = windows.first() else { return };
    std::thread::spawn(move || unsafe {
        let target = HWND(front as *mut _);
        let t0 = Instant::now();
        while asked && t0.elapsed().as_millis() < BACK_MS {
            if !IsIconic(target).as_bool() {
                log(&format!("show desktop: window back after {:?}", t0.elapsed()));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        log(&format!("show desktop: window not brought back (asked: {asked}), restoring {} alone", windows.len()));
        quiet_windows_animation();
        for &w in windows.iter().rev() {
            let _ = ShowWindowAsync(HWND(w as *mut _), SW_RESTORE);
        }
        let _ = SetForegroundWindow(target);
    });
}

/// Would other windows come back on `target`'s display along with it?
fn others_coming_back(target: HWND) -> bool {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        let found = unsafe { &mut *(found.0 as *mut (HWND, bool)) };
        unsafe {
            if hwnd != found.0 && IsIconic(hwnd).as_bool() && crate::apps::is_app_window(hwnd, std::process::id())
                && MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(found.0, MONITOR_DEFAULTTONEAREST) {
                found.1 = true;
            }
        }
        BOOL::from(!found.1)
    }
    let mut found = (target, false);
    unsafe { let _ = EnumWindows(Some(look), LPARAM(&mut found as *mut _ as isize)); }
    found.1
}

/// What hides the windows while the effect of one coming back plays.
enum Share {
    /// A backdrop of its own, for its spot.
    Own,
    /// A backdrop of its own that hides the whole display, for the others too: what was there,
    /// and where.
    Display(snapshot::Snap, RECT),
    /// Another one's backdrop.
    Under,
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

/// The whole display `target` is on.
fn whole_display(target: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST), &mut mi) };
    mi.rcMonitor
}

/// Animate from the target display's icon. Return false for a plain restore.
pub fn restore(engine: &Rc<Engine>, target: HWND, icon: RECT, dock: HWND) -> bool {
    restore_as(engine, target, icon, dock, Share::Own, false)
}

/// A picture sharp enough for `target` to come back with.
fn restore_picture(target: HWND, win: RECT) -> Option<Arc<snapshot::Snap>> {
    snapshot::animation_frame(target).or_else(|| kept_picture(target)).filter(|snap| {
        let visible = visible_part(snap, win);
        visible.right - visible.left <= snap.w as i32 + 2 && visible.bottom - visible.top <= snap.h as i32 + 2
            && has_content(snap)
    })
}

/// `late`: the window comes back when the effect has played (it needs a picture for that).
fn restore_as(engine: &Rc<Engine>, target: HWND, icon: RECT, dock: HWND, share: Share, late: bool) -> bool {
    if !ENABLED.load(Ordering::Relaxed) || !unsafe { IsIconic(target) }.as_bool() {
        return false;
    }
    // Already on its way back (clicked again quickly): starting over would put the window in
    // place at once and pour a second copy out on top of it.
    let coming = LAMP.with(|l| {
        l.try_borrow().ok().is_some_and(|l| l.as_ref().is_some_and(|lamp| lamp.pending == Some(target) || lamp.early == Some(target) || lamp.live.as_ref().is_some_and(|v| v.0 == target)))
    });
    if coming {
        return true;
    }
    let t0 = Instant::now();
    let Some(win) = restored_rect(target) else { return false };
    crate::dock::come_for(target, duration_ms());
    let mut snap = restore_picture(target, win);
    // By itself, it sets off at once, as it looked when it went, soft. A new picture of it takes
    // that one's place on the way. (Waiting for the new one took longer than a tenth of a second.)
    let soft = snap.is_none() && !late && matches!(share, Share::Own);
    if soft {
        snap = snapshot::last_look(target, |look| {
            let at = visible_part(look, win);
            ((at.right - at.left) as u32, (at.bottom - at.top) as u32)
        }).filter(|s| has_content(s)).map(Arc::new);
    }
    let wide = !matches!(share, Share::Own);
    let cover = match share {
        Share::Under => Some(None),
        Share::Display(behind, area) => Some(Some((behind, area))),
        // What's behind the window's spot (and its shadow), before anything changes there.
        // Not while an effect is still on the screen (the window still pouring into its icon, when
        // it's clicked again quickly): the picture would be of the effect, and would stay up as a
        // second, frozen window while this one pours out.
        Share::Own => {
            let area = cover_area(win);
            let playing = LAMP.with(|l| l.try_borrow().ok().is_some_and(|l| l.as_ref().is_some_and(|lamp| lamp.busy())));
            if playing { None } else { snapshot::screen(area, dock).map(|b| Some((b, area))) }
        }
    };
    // (Not without a cover: the window would come back at the very end, so nothing sharp before.)
    if soft && cover.is_none() { snap = None; }
    let soft = soft && snap.is_some();
    let Some(snap) = snap else {
        let Some(cover) = cover else { return false };
        return LAMP.with(|l| {
            let Ok(mut slot) = l.try_borrow_mut() else { return false };
            if slot.is_none() { *slot = Lamp::new(engine); }
            let Some(lamp) = slot.as_mut() else { return false };
            lamp.clear_standby();
            lamp.drop_backdrop();
            lamp.pending = Some(target);
            let destination = unsafe { MonitorFromRect(&win, MONITOR_DEFAULTTONEAREST) };
            lamp.awaiting_frame = Some((target, icon, destination, Instant::now()));
            if !lamp.bring_back_early(engine, cover, dock, false) {
                lamp.pending = None;
                lamp.drop_backdrop();
                return false;
            }
            lamp.wide.set(wide);
            // Also release the cover if the compositor never acknowledges it.
            unsafe { SetTimer(lamp.hwnd, TIMER_RESTORE_FRAME, 350, None); }
            true
        });
    };
    let ok = start(engine, target, &snap, win, icon, false);
    let early = ok
        && cover.is_some_and(|b| {
            LAMP.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().map(|lamp| {
                let early = lamp.bring_back_early(engine, b, dock, late);
                lamp.wide.set(early && wide);
                lamp.late.set(early && late);
                if soft {
                    // It may look different by now: nothing to compare the new picture with.
                    lamp.maxed_look = None;
                    lamp.soft.set(early);
                }
                if crate::apps::is_dock_settings(target) {
                    // The dock's own: it's drawn as soon as it's back, and gives no new pictures.
                    lamp.maxed_look = None;
                    lamp.settled.set(true);
                }
                early
            })).unwrap_or(false))
        });
    log(&format!(
        "restore: effect ready in {:?}, picture {}x{} for window {}x{}, window back early: {early}",
        t0.elapsed(),
        snap.w,
        snap.h,
        win.right - win.left,
        win.bottom - win.top
    ));
    ok
}

/// The window's spot with room for its shadow, kept on the displays it touches. A window
/// spread over two displays needs both halves covered, or the half on the other display shows
/// up before the effect plays.
fn cover_area(win: RECT) -> RECT {
    let screens: Vec<RECT> = crate::dock::list_displays().iter().map(|d| d.rect).collect();
    clip_to_screens(win, shadow_reach(win), &screens)
}

fn clip_to_screens(win: RECT, m: i32, screens: &[RECT]) -> RECT {
    let r = RECT { left: win.left - m, top: win.top - m, right: win.right + m, bottom: win.bottom + m };
    let touched = screens.iter().filter(|d| d.left < win.right && d.right > win.left && d.top < win.bottom && d.bottom > win.top);
    let Some(d) = touched.copied().reduce(|a, b| RECT {
        left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom),
    }) else { return r };
    RECT { left: r.left.max(d.left), top: r.top.max(d.top), right: r.right.min(d.right), bottom: r.bottom.min(d.bottom) }
}

#[test]
fn restore_cover_spans_every_display_the_window_touches() {
    let left = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
    let right = RECT { left: 1920, top: 0, right: 3000, bottom: 1920 };
    let screens = [left, right];
    let alone = RECT { left: 100, top: 100, right: 900, bottom: 700 };
    assert_eq!(clip_to_screens(alone, 20, &screens), RECT { left: 80, top: 80, right: 920, bottom: 720 });
    let edge = RECT { left: 0, top: 0, right: 800, bottom: 600 };
    assert_eq!(clip_to_screens(edge, 20, &screens), RECT { left: 0, top: 0, right: 820, bottom: 620 });
    let split = RECT { left: 1500, top: 100, right: 2500, bottom: 900 };
    assert_eq!(clip_to_screens(split, 20, &screens), RECT { left: 1480, top: 80, right: 2520, bottom: 920 });
}

/// A restore's window is hidden under the backdrop: a picture of the screen taken now would be
/// of the backdrop, not the window.
pub fn covering() -> bool {
    LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().map(|lamp| lamp.live.as_ref().is_some_and(|v| v.5.is_some()) || lamp.early.is_some() || lamp.awaiting_frame.is_some())).unwrap_or(false))
}

/// Posted to the effect window: build the pieces for the minimize that was just covered.
pub const WM_APP_LAMP_BUILD: u32 = WM_APP + 41;
/// Posted to the effect window by the minimize-button watcher (see `premin`): it has just shown
/// the waiting cover for the window in WPARAM.
pub const WM_APP_LAMP_PRESHOWN: u32 = WM_APP + 42;
/// Effect window for the minimize-button watcher.
pub static LAMP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Posted to the effect window when the graphics have taken the cover a window coming back
/// is to return under (WPARAM: how long that took, in milliseconds).
pub const WM_APP_LAMP_COMMITTED: u32 = WM_APP + 43;

/// The cover for a window coming back has reached the graphics: a screen refresh more for it
/// to be on the screen, then the window comes back under it.
pub fn on_committed(lamp: HWND, waited_ms: usize) {
    log(&format!("restore: cover on the screen after {waited_ms} ms"));
    unsafe {
        SetTimer(lamp, TIMER_EARLY, 17, None);
    }
}

/// The minimize-button watcher showed the waiting cover: if the window hasn't gone shortly
/// (the click didn't minimize it after all), the cover goes invisible again.
pub fn on_preshown(lamp: HWND) {
    log("minimize button let go: cover shown");
    unsafe {
        SetTimer(lamp, TIMER_UNSHOW, UNSHOW_MS, None);
    }
}

/// The pieces for a minimize whose plain picture is up: build them and start the effect.
pub fn on_build() {
    LAMP.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return };
        let Some(lamp) = l.as_mut() else { return };
        if let Some((target, snap, win, icon, picture)) = lamp.queued.take() {
            let icon = genie().then(|| crate::dock::hovered_icon(target, icon)).flatten().unwrap_or(icon);
            match lamp.run(target, &snap, win, icon, true, Some(picture)) {
                Ok(_) => log("minimize: effect submitted"),
                Err(e) => log(&format!("minimize: effect build failed: {e:?}")),
            }
        }
    });
}

/// The picture is of the window's visible part: put it exactly there, not over the invisible
/// resize borders Windows counts as part of the window (it would land a few pixels off and
/// stretched, then jump sharp when the window itself takes over).
fn visible_part(snap: &snapshot::Snap, win: RECT) -> RECT {
    // A maximized window (its place is the whole work area): its picture is exactly that, with
    // no invisible borders to take off (they're off the screen). Taking them off anyway put the
    // picture a few pixels inside the screen's edges, rounded, and the window jumped out to
    // them when it took over.
    if !Lamp::framed(win) {
        return win;
    }
    let (l, t, r, b) = snap.inset;
    if win.right - win.left > l + r + 40 && win.bottom - win.top > t + b + 40 {
        RECT { left: win.left + l, top: win.top + t, right: win.right - r, bottom: win.bottom - b }
    } else {
        win
    }
}

/// Where a window that's showing would be put back after a minimize (what `restored_rect`
/// says once it's minimized).
fn place_now(hwnd: HWND) -> Option<RECT> {
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            return GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool().then_some(mi.rcWork);
        }
    }
    restored_rect(hwnd)
}

/// The dock has just taken a fresh picture of the window in front: build its minimize cover now
/// and leave it over the window, invisible (and see-through to the mouse). Windows only says a
/// window is minimizing after it has started to go, a screen refresh too late to build the cover
/// then without a flash of what's behind; a cover that's ready only has to be made visible.
pub fn stand_by(engine: &Rc<Engine>, target: HWND, pressed: Option<Arc<snapshot::Snap>>) {
    if !ENABLED.load(Ordering::Relaxed) {
        return stand_down_all();
    }
    let usable = unsafe { !IsIconic(target).as_bool() && IsWindowVisible(target).as_bool() && (GetWindowLongW(target, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) == 0 };
    let spot = crate::dock::icon_spot(target);
    let snap = pressed.or_else(|| snapshot::animation_frame(target))
        .filter(|s| snapshot::freshness(target, s).as_millis() < 1000 && crate::premin::current(target, s.taken));
    if snap.is_none() {
        log("stand by: no current picture under one second");
        return;
    }
    let (true, Some(place), Some(icon), Some(snap)) = (usable, place_now(target), spot, snap) else {
        log(&format!("stand by: no (usable {usable}, icon {}, picture {})", spot.is_some(), snapshot::get(target).map(|s| format!("{:?} old", s.taken.elapsed())).unwrap_or("none".into())));
        return stand_down_all();
    };
    LAMP.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return };
        if l.is_none() {
            *l = Lamp::new(engine);
        }
        let Some(lamp) = l.as_mut() else { return };
        if lamp.busy() {
            log("stand by: effect busy");
            return;
        }
        let win = visible_part(&snap, place);
        // The waiting cover shows a later picture (copied at the press): keep that one.
        if lamp.standby.as_ref().is_some_and(|s| s.target == target.0 as isize && s.place == place && s.icon == icon && s.snap.taken > snap.taken) {
            return;
        }
        // The same window in the same place: only the picture is new. Paint it over the old one
        // in place: a cover that's rebuilt is blank for a moment (until the graphics card has
        // drawn it), and a minimize just then would show what's behind for a frame.
        let same = lamp.standby.as_ref().is_some_and(|s| s.target == target.0 as isize && s.place == place && s.icon == icon && s.win == win && s.snap.w == snap.w && s.snap.h == snap.h);
        if same {
            // Nothing in the window changed: the cover already shows this picture.
            if lamp.standby.as_ref().is_some_and(|s| s.snap.pixels == snap.pixels) {
                if let Some(s) = lamp.standby.as_mut() {
                    crate::premin::publish_cover(Some((s.target, snap.taken)));
                    s.snap = snap;
                }
                return;
            }
            let pixels = lamp.shaped(&snap, win);
            let painted = lamp.standby.as_ref().is_some_and(|s| lamp.gfx.draw_pixels(&s.picture, &pixels, snap.w, snap.h).is_ok());
            if painted {
                if let Some(s) = lamp.standby.as_mut() {
                    crate::premin::publish_cover(Some((s.target, snap.taken)));
                    s.snap = snap;
                }
                return;
            }
        }
        unsafe {
            let _ = SetLayeredWindowAttributes(lamp.hwnd, COLORREF(0), 0, LWA_ALPHA);
        }
        lamp.front.set(is_front(target));
        match lamp.cover(&snap, win, icon) {
            Ok(picture) => {
                let taken = snap.taken;
                lamp.standby = Some(Standby { target: target.0 as isize, place, icon, snap, win, picture, made: Instant::now() });
                crate::premin::publish_cover(Some((target.0 as isize, taken)));
            }
            Err(e) => {
                log(&format!("waiting cover failed: {e:?}"));
                lamp.standby = None;
                unsafe {
                    let _ = ShowWindow(lamp.hwnd, SW_HIDE);
                }
                lamp.clear_standby();
            }
        }
    });
}

/// `hwnd` moved, hid or went away: a cover waiting for it would now be wrong. (`moved`: only if
/// its place really changed.) A window that's minimizing keeps it: that's what it's for.
pub fn stand_down(hwnd: HWND, moved: bool) {
    LAMP.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return };
        let Some(lamp) = l.as_mut() else { return };
        let Some(s) = lamp.standby.as_ref() else { return };
        if s.target != hwnd.0 as isize || unsafe { IsIconic(hwnd) }.as_bool() || (moved && place_now(hwnd) == Some(s.place)) {
            return;
        }
        lamp.clear_standby();
    });
}

/// The dock itself is about to minimize `hwnd` (its icon was clicked): if its cover is waiting,
/// show it now, before the window goes, instead of waiting for Windows to say it's minimizing
/// (which can come a screen refresh too late). With no cover waiting (the window has only just
/// come back, say), one is put up now and the effect minimizes the window itself a moment later,
/// once the cover is on the screen: then it returns None, and the caller does nothing more.
/// Otherwise pass the result to `after_minimize`.
pub fn before_minimize(engine: &Rc<Engine>, hwnd: HWND) -> Option<bool> {
    if !ENABLED.load(Ordering::Relaxed) {
        return Some(false);
    }
    if waiting_cover_shown(hwnd) {
        return Some(true);
    }
    // A foreground capture runs every two seconds. Use a recent frame without waiting.
    let snap = snapshot::minimize_frame(hwnd).filter(|s| has_content(s));
    let (Some(place), Some(icon), Some(snap)) = (place_now(hwnd), crate::dock::icon_spot(hwnd), snap) else { return Some(false) };
    if unsafe { IsIconic(hwnd) }.as_bool() || !start(engine, hwnd, &snap, place, icon, true) {
        return Some(false);
    }
    LAMP.with(|l| {
        if let Some(lamp) = l.try_borrow_mut().ok().as_mut().and_then(|l| l.as_mut()) {
            lamp.defer_min = Some(hwnd);
            unsafe {
                SetTimer(lamp.hwnd, TIMER_MINIMIZE, MINIMIZE_AFTER_MS, None);
            }
        }
    });
    None
}

/// Is there a cover waiting for `hwnd` that fits?
fn waiting_cover_fits(hwnd: HWND) -> bool {
    LAMP.with(|l| l.try_borrow().is_ok_and(|l| l.as_ref().and_then(|lamp| lamp.standby.as_ref()).is_some_and(|s| s.target == hwnd.0 as isize
        && crate::premin::current(hwnd, s.snap.taken) && s.snap.taken.elapsed().as_millis() < 3000
        && place_now(hwnd) == Some(s.place) && crate::dock::icon_spot(hwnd) == Some(s.icon))))
}

/// Shows the cover waiting for `hwnd`, if there's one that fits.
fn waiting_cover_shown(hwnd: HWND) -> bool {
    let fits = waiting_cover_fits(hwnd);
    LAMP.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return false };
        let Some(lamp) = l.as_mut() else { return false };
        if fits {
            // A newer picture of it (the dock takes one just before): paint it in first.
            let newer = snapshot::animation_frame(hwnd).filter(|n| lamp.standby.as_ref().is_some_and(|s| n.taken > s.snap.taken && n.w == s.snap.w && n.h == s.snap.h && n.inset == s.snap.inset));
            if let Some(n) = newer {
                let win = lamp.standby.as_ref().map(|s| s.win).unwrap_or_default();
                let pixels = lamp.shaped(&n, win);
                if lamp.standby.as_ref().is_some_and(|s| lamp.gfx.draw_pixels(&s.picture, &pixels, n.w, n.h).is_ok()) {
                    if let Some(s) = lamp.standby.as_mut() {
                        s.snap = n;
                    }
                }
            }
            unsafe {
                let _ = SetWindowPos(lamp.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            under_docks(lamp.hwnd);
            unsafe {
                let _ = SetLayeredWindowAttributes(lamp.hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
        }
        fits
    })
}

/// After the dock asked `hwnd` to minimize: a cover shown for it goes invisible again if the
/// window didn't (when it did, the effect takes the cover over as usual).
pub fn after_minimize(hwnd: HWND, shown: bool) {
    if !shown || unsafe { IsIconic(hwnd) }.as_bool() {
        return;
    }
    LAMP.with(|l| {
        if let Some(lamp) = l.try_borrow().ok().as_ref().and_then(|l| l.as_ref()) {
            if lamp.standby.as_ref().is_some_and(|s| s.target == hwnd.0 as isize) {
                unsafe {
                    let _ = SetLayeredWindowAttributes(lamp.hwnd, COLORREF(0), 0, LWA_ALPHA);
                }
            }
        }
    });
}

/// Puts away any cover that's waiting.
pub fn stand_down_all() {
    LAMP.with(|l| {
        if let Ok(mut l) = l.try_borrow_mut() {
            if let Some(lamp) = l.as_mut() {
                lamp.clear_standby();
            }
        }
    });
}

fn start(engine: &Rc<Engine>, target: HWND, snap: &Arc<snapshot::Snap>, win: RECT, icon: RECT, minimizing: bool) -> bool {
    if minimizing { crate::dock::come_for(target, duration_ms()); }
    let win = visible_part(snap, win);
    let finish = LAMP.with(|l| {
        let mut l = l.borrow_mut();
        if l.is_none() {
            *l = Lamp::new(engine);
        }
        let lamp = l.as_mut()?;
        lamp.clear_standby();
        // A restore still waiting from an effect that got cut short: do it now.
        let earlier = lamp.pending.take().or(lamp.early.take());
        lamp.drop_backdrop();
        lamp.last = Some((target.0 as isize, minimizing, Instant::now()));
        lamp.front.set(is_front(target));
        let ok = if minimizing {
            // Some apps (browsers) vanish a few milliseconds after saying they're minimizing,
            // sooner than the pieces can be built. So first put up a plain picture of the window
            // exactly where it was (about a millisecond), and build the pieces a moment later.
            match lamp.cover(snap, win, icon) {
                Ok(picture) => {
                    lamp.queued = Some((target, snap.clone(), win, icon, picture));
                    unsafe { PostMessageW(lamp.hwnd, WM_APP_LAMP_BUILD, WPARAM(0), LPARAM(0)).is_ok() }
                }
                Err(e) => {
                    log(&format!("cover failed: {e:?}"));
                    false
                }
            }
        } else {
            match lamp.run(target, snap, win, icon, false, None) {
                Ok(picture) => {
                    lamp.live = Some((target, picture, snap.w, snap.h, win, None));
                    lamp.maxed_look = (!Lamp::framed(win)).then(|| snap.clone());
                    lamp.settled.set(false);
                    lamp.soft.set(false);
                    lamp.settle_wait.set(None);
                    true
                }
                Err(e) => {
                    log(&format!("restore effect failed: {e:?}"));
                    false
                }
            }
        };
        if ok && !minimizing {
            lamp.pending = Some(target);
        }
        Some((earlier, ok))
    });
    let (earlier, ok) = finish.unwrap_or((None, false));
    if let Some(w) = earlier {
        restore_now(w);
    }
    ok
}

/// Restores a window straight into place, without Windows' own zoom animation (the effect
/// has just shown it coming out of the icon).
fn restore_now(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    if WAITING.with_borrow(|w| w.contains(&raw)) {
        WAITING.with_borrow_mut(|w| w.retain(|&w| w != raw));
        // The others' covers aren't all up yet: the last one asks for them all.
        if WAITING.with_borrow(|w| w.is_empty()) {
            quiet_windows_animation();
            toggle_desktop();
        }
        return;
    }
    unsafe {
        let mut ai = ANIMATIONINFO { cbSize: std::mem::size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
        let got = SystemParametersInfoW(SPI_GETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok();
        let was = ai.iMinAnimate;
        if got && was != 0 {
            // Only for this one restore: not saved, and put back straight after.
            ai.iMinAnimate = 0;
            let _ = SystemParametersInfoW(SPI_SETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
        crate::apps::activate(hwnd);
        if got && was != 0 {
            ai.iMinAnimate = was;
            let _ = SystemParametersInfoW(SPI_SETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        }
    }
}

/// Windows' own "animate windows when minimizing and maximizing" is on in the user's settings,
/// and the dock switches it off for a moment around each minimize it sees coming (see
/// `quiet_windows_animation`; never saved, and always put back on when the effect is turned off
/// or the dock quits).
static HELD: AtomicBool = AtomicBool::new(false);

fn windows_animation() -> bool {
    unsafe {
        let mut ai = ANIMATIONINFO { cbSize: std::mem::size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
        SystemParametersInfoW(SPI_GETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok() && ai.iMinAnimate != 0
    }
}

fn set_windows_animation(on: bool) {
    unsafe {
        let mut ai = ANIMATIONINFO { cbSize: std::mem::size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
        let _ = SystemParametersInfoW(SPI_SETANIMATION, ai.cbSize, Some(&mut ai as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
}

/// Gives Windows its own animation back (when the effect is turned off, and on quitting).
pub fn release_windows_animation() {
    let mut off = QUIETED.lock().unwrap_or_else(|e| e.into_inner());
    let (held, marked) = (HELD.swap(false, Ordering::Relaxed), held_marker().exists());
    if to_give_back(held, *off, marked) {
        set_windows_animation(true);
    }
    *off = false;
    if marked {
        let _ = std::fs::remove_file(held_marker());
    }
}

/// Whether Windows' animation has to be switched back on: this run has it `off` for a moment, or
/// an earlier one never put it back (`marked`, and not `held` by this one). Held but not off, it's
/// as the user has it: on, or turned off in Windows' settings since.
fn to_give_back(held: bool, off: bool, marked: bool) -> bool {
    if held { off } else { marked }
}

#[test]
fn an_animation_the_user_turned_off_stays_off() {
    assert!(!to_give_back(true, false, true));
    assert!(to_give_back(true, true, true) && to_give_back(false, false, true));
    assert!(!to_give_back(false, false, false));
}

/// Written while the dock manages Windows' own animation (it was on in the user's settings), so a
/// later run can put it back on even if this one had it switched off for a moment and never got
/// to put it back.
fn held_marker() -> std::path::PathBuf {
    std::env::temp_dir().join("HarborDock").join("windows-animation-held")
}

/// Win+D is about to bring the windows back, or minimize one the effect has no picture of:
/// that's for Windows' own animation, which may still be off for the minimize before. Any thread.
pub fn let_windows_animate() {
    give_back_animation(None);
}

/// A late capture failure must not switch Windows' animation on over a newer minimize.
pub fn capture_failed(hwnd: HWND, press: u32) {
    if snapshot::get(hwnd).is_none() {
        log("minimize button: no cached picture after capture failure");
        give_back_animation(Some(press));
    }
}

fn can_give_back(off: bool, press: Option<u32>, latest: u32) -> bool {
    off && press.is_none_or(|n| n == latest)
}

#[test]
fn failed_capture_only_releases_its_own_suspension() {
    assert!(can_give_back(true, Some(7), 7));
    assert!(!can_give_back(true, Some(7), 8));
    assert!(!can_give_back(false, Some(7), 7));
    assert!(can_give_back(true, None, 8));
}

fn give_back_animation(press: Option<u32>) {
    if !HELD.load(Ordering::Relaxed) || !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Ok(mut off) = QUIETED.lock() else { return };
    if !can_give_back(*off, press, QUIET.load(Ordering::Acquire)) {
        return;
    }
    QUIET.fetch_add(1, Ordering::AcqRel);
    set_windows_animation(true);
    *off = false;
    log("windows animation: left on for this one");
}

/// Makes the effect window ahead of time, so it's ready the first time a window minimizes.
pub fn prepare(engine: &Rc<Engine>) {
    LAMP.with(|l| {
        let mut l = l.borrow_mut();
        if l.is_none() {
            *l = Lamp::new(engine);
        }
    });
}

/// A window has come back: which shadow does it have? (See `ALWAYS_LIGHTER`.)
fn look_at_shadow() {
    let Some((target, s, strip, before)) = LAMP.with(|l| l.try_borrow().ok().and_then(|l| {
        l.as_ref().filter(|lamp| !lamp.busy()).and_then(|lamp| lamp.under_edge.borrow_mut().take())
    })) else { return };
    // Only the window in use says whether it has that window's shadow.
    if unsafe { GetForegroundWindow() } != target || unsafe { IsIconic(target) }.as_bool() { return; }
    let area = RECT { top: strip.top.min(strip.bottom - 60), ..strip };
    let Some(now) = snapshot::screen(area, HWND::default()) else { return };
    let light = |row: &[u8]| row.chunks_exact(4).map(|p| p[0] as u32 + p[1] as u32 + p[2] as u32).sum::<u32>() as f32;
    let row = SHADE_LOOK_WIDE as usize * 4;
    let Some(skip) = now.pixels.len().checked_sub(before.len()).filter(|_| now.w as i32 == SHADE_LOOK_WIDE) else { return };
    // (Too dark a spot says nothing.)
    let lit: Vec<(f32, f32)> = now.pixels[skip..].chunks_exact(row).zip(before.chunks_exact(row)).enumerate()
        .filter(|(_, (_, before))| light(before) > now.w as f32 * 60.0)
        .map(|(y, (now, before))| ((SHADE_LOOK.0 * s).floor() / s + (y as f32 + 0.5) / s, light(now) / light(before))).collect();
    let seen = looks_active(snapshot::is_dark(target), &lit);
    log(&format!("restore: the window's shadow is {}", match seen { Some(true) => "the deeper one", Some(false) => "the lighter one", None => "unclear" }));
    let Some(active) = seen else { return };
    ALWAYS_LIGHTER.with_borrow_mut(|w| {
        w.retain(|&w| w != target.0 as isize && unsafe { IsWindow(HWND(w as *mut _)) }.as_bool());
        if !active { w.push(target.0 as isize); }
    });
}

/// The window waiting under the backdrop comes back (if it hasn't yet), and new pictures of
/// it start counting from now.
fn bring_back_now() {
    let w = LAMP.with(|l| {
        let mut l = l.try_borrow_mut().ok()?;
        let lamp = l.as_mut()?;
        let w = lamp.early.take()?;
        if let Some((_, _, _, since)) = lamp.awaiting_frame.as_mut() {
            *since = Instant::now();
        }
        if let Some(live) = lamp.live.as_mut() {
            live.5 = Some(Instant::now());
        }
        Some(w)
    });
    if let Some(w) = w {
        restore_now(w);
        LAMP.with(|l| {
            let Ok(slot) = l.try_borrow() else { return };
            if let Some(lamp) = slot.as_ref().filter(|lamp| lamp.awaiting_frame.is_some()) {
                crate::request_window_snapshot(w);
                unsafe { SetTimer(lamp.hwnd, TIMER_RESTORE_FRAME, 15, None); }
            }
        });
    }
}

/// Timers on the effect window: when the effect ends, the real window takes over (for a
/// restore), then a moment later, once it has drawn, the effect is put away.
pub fn on_timer(hwnd: HWND, id: usize) {
    unsafe {
        let _ = KillTimer(hwnd, id);
    }
    if id == TIMER_COVERS_UP { return covers_are_up(); }
    if id == TIMER_GONE { return play_when_gone(hwnd); }
    if id == TIMER_SHADE { return look_at_shadow(); }
    if id == TIMER_FORGET {
        PICTURES.with(|p| p.take());
        return;
    }
    if id == TIMER_UNSHOW {
        LAMP.with(|l| {
            if let Some(lamp) = l.try_borrow().ok().as_ref().and_then(|l| l.as_ref()) {
                if lamp.standby.as_ref().is_some_and(|s| !unsafe { IsIconic(HWND(s.target as *mut _)) }.as_bool()) {
                    unsafe {
                        let _ = SetLayeredWindowAttributes(lamp.hwnd, COLORREF(0), 0, LWA_ALPHA);
                    }
                }
            }
        });
        return;
    }
    if id == TIMER_MINIMIZE {
        // Its cover is up: the window can go now.
        let w = LAMP.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().and_then(|lamp| lamp.defer_min.take())));
        if let Some(w) = w {
            unsafe {
                let _ = ShowWindow(w, SW_MINIMIZE);
            }
        }
        return;
    }
    if id == TIMER_RESTORE_FRAME {
        bring_back_now();
        if !pictures_in() {
            unsafe { SetTimer(hwnd, TIMER_RESTORE_FRAME, 10, None); }
            return;
        }
        LAMP.with(|l| {
            let Ok(mut slot) = l.try_borrow_mut() else { return };
            let Some(lamp) = slot.as_mut() else { return };
            let Some((target, icon, destination, since)) = lamp.awaiting_frame else { return };
            lamp.front.set(is_front(target));
            if let Some(snap) = snapshot::animation_frame(target).filter(|s| s.taken >= since && has_content(s))
                && let Some(win) = frame_rect(target)
                && unsafe { MonitorFromRect(&win, MONITOR_DEFAULTTONEAREST) == destination }
                && let Ok(picture) = lamp.run(target, &snap, win, icon, false, None) {
                lamp.awaiting_frame = None;
                lamp.live = Some((target, picture, snap.w, snap.h, win, Some(Instant::now())));
                lamp.settled.set(false);
                lamp.soft.set(false);
                lamp.settle_wait.set(None);
                // (Several at once: not while they move, see `bring_back_desktop`.)
                if !lamp.wide.get() {
                    crate::request_window_snapshot(target);
                    unsafe { SetTimer(hwnd, TIMER_FRESH, 30, None); }
                }
                lamp.maxed_look = None;
                lamp.last = Some((target.0 as isize, false, Instant::now()));
                log("restore: animated new window capture");
            } else if still_coming(target) {
                // Windows is bringing it back with the others: its time starts when it's there.
                lamp.awaiting_frame = Some((target, icon, destination, Instant::now()));
                unsafe { SetTimer(hwnd, TIMER_RESTORE_FRAME, 15, None); }
            } else if since.elapsed().as_millis() < if lamp.wide.get() { TOGETHER_MS * 3 } else { 180 } && !unsafe { IsIconic(target) }.as_bool() {
                crate::request_window_snapshot(target);
                unsafe { SetTimer(hwnd, TIMER_RESTORE_FRAME, 15, None); }
            } else {
                log("restore: fresh capture unavailable");
                if lamp.wide.get() {
                    // The others' effects still need the backdrop.
                    lamp.awaiting_frame = None;
                    unsafe { SetTimer(hwnd, TIMER_DONE, 10, None); }
                } else {
                    lamp.drop_backdrop();
                }
            }
        });
        return;
    }
    if id == TIMER_EARLY {
        // The backdrop is on the screen: the window comes back under it now.
        bring_back_now();
        let soft = LAMP.with(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.soft.get())));
        unsafe {
            SetTimer(hwnd, TIMER_FRESH, if soft { 10 } else { 30 }, None);
        }
        return;
    }
    if id == TIMER_FRESH {
        let again = LAMP.with(|l| {
            let l = l.try_borrow().ok()?;
            let lamp = l.as_ref()?;
            let (target, _, _, _, _, since) = lamp.live.as_ref()?;
            let since = (*since)?;
            lamp.refresh_restore(since);
            if lamp.settled.get() { return Some(0); }
            let again = since.elapsed().as_millis() < FRESH_FOR_MS || lamp.maxed_look.is_some();
            if again {
                crate::request_window_snapshot(*target);
            }
            Some(if again { if lamp.soft.get() { 15 } else { 70 } } else { 0 })
        });
        if let Some(next) = again.filter(|&next| next > 0) {
            unsafe {
                SetTimer(hwnd, TIMER_FRESH, next, None);
            }
        }
        return;
    }
    if id == TIMER_DONE {
        // A window brought back early is already in place, drawn, under the backdrop and the
        // effect's last frame (a picture of it as it is now). The backdrop and the effect's
        // shadow go at once (the window has its own), and the last frame fades over the window.
        // (Fading the backdrop too would let what's behind show through halfway.)
        let wide = LAMP.with(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.wide.get())));
        if wide || covering() {
            bring_back_now();
            // Not back yet: the last frame stays until it is.
            let target = LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(|lamp| lamp.live.as_ref().map(|v| v.0))));
            if target.is_some_and(still_coming) {
                unsafe { SetTimer(hwnd, TIMER_DONE, 15, None); }
                return;
            }
            // A window coming back maximized may still be drawing itself at its un-maximized
            // size (browsers do, for a moment): the last frame (how it looked when it went)
            // stays over it until it has drawn itself as it should, for a while at most.
            let wait = LAMP.with(|l| {
                let l = l.try_borrow().ok()?;
                let lamp = l.as_ref()?;
                if lamp.settled.get() { return None; }
                let started = lamp.settle_wait.get().unwrap_or_else(Instant::now);
                lamp.settle_wait.set(Some(started));
                let (target, _, _, _, _, since) = lamp.live.as_ref()?;
                lamp.refresh_restore(since.unwrap_or(started));
                let late = lamp.late.get();
                if !late { lamp.maxed_look.as_ref()?; }
                // It has only just come back, and has yet to draw itself.
                let limit = if late { hold_ms() as u128 } else if lamp.upscaled() { UPSCALED_WAIT_MS } else { SETTLE_MAX_MS };
                if lamp.settled.get() || started.elapsed().as_millis() >= limit { return None; }
                if late || started.elapsed().as_millis() < 5 { crate::request_window_snapshot(*target); }
                Some(())
            });
            if wait.is_some() {
                unsafe {
                    SetTimer(hwnd, TIMER_DONE, 15, None);
                }
                return;
            }
            if wide && !all_out() {
                unsafe { SetTimer(hwnd, TIMER_DONE, 15, None); }
                return;
            }
            let behind = wide && behind_another();
            let mut reveal = 0;
            LAMP.with(|l| {
                let Ok(l) = l.try_borrow() else { return };
                let Some(lamp) = l.as_ref() else { return };
                // Other windows came back under the cover too: it fades to show them, with the
                // last frame still over this window, before that goes.
                // (The effects end a few milliseconds apart.)
                if lamp.wide.get() { reveal = REVEAL_MS; }
                // Alone, the cover fades as well, quickly: the window's own shadow takes over from the
                // effect's bit by bit, should they differ.
                let own = !lamp.wide.get() && lamp.backdrop.is_some();
                if own { reveal = OWN_REVEAL_MS; }
                let hold = if reveal > 0 && !behind && !own { reveal + 30 } else { reveal };
                lamp.show_sharp();
                if let Some(s) = lamp.shade.borrow().as_ref() {
                    // (Two halves of a shadow are lighter than a whole one: a bit more than half.)
                    fade_away(&lamp.gfx.compositor, s, reveal, 0.64);
                }
                // The effect's shadow and the cover go in the same graphics update (the windows
                // share one compositor), so the window's own shadow comes as the effect's leaves:
                // without the one or the other, the edges would light up for a moment.
                if let Some((_, g)) = &lamp.backdrop {
                    fade_away(&g.compositor, &g.root, reveal, 0.5);
                }
                if let Ok(fade) = lamp.gfx.compositor.CreateScalarKeyFrameAnimation() {
                    let out = if lamp.upscaled() { handoff_ms().min(40) } else { handoff_ms() };
                    let _ = fade.InsertKeyFrame(0.0, 1.0);
                    // Fading, a window behind another would show through that one's fading last
                    // frame, over the real one: it goes at once, before the ones in front.
                    let out = if behind { 1 } else { out };
                    if hold > 0 { let _ = fade.InsertKeyFrame(hold as f32 / (hold + out) as f32, 1.0); }
                    let _ = fade.InsertKeyFrame(1.0, 0.0);
                    let _ = fade.SetDuration(ms(hold + out));
                    let _ = lamp.gfx.root.StartAnimation(&HSTRING::from("Opacity"), &fade);
                }
            });
            unsafe {
                let _ = KillTimer(hwnd, TIMER_FRESH);
                SetTimer(hwnd, TIMER_HIDE, reveal + handoff_ms() + if wide { 70 } else { 40 }, None);
            }
            return;
        }
        let pending = LAMP.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.as_mut().and_then(|lamp| lamp.pending.take())));
        let restored = pending.is_some();
        if let Some(w) = pending {
            // The window draws its own shadow again: put the effect's away at once.
            LAMP.with(|l| {
                let Ok(l) = l.try_borrow() else { return };
                let Some(lamp) = l.as_ref() else { return };
                lamp.show_sharp();
                if let Some(s) = lamp.shade.borrow().as_ref() {
                    let _ = s.StopAnimation(&HSTRING::from("Opacity"));
                    let _ = s.SetOpacity(0.0);
                }
            });
            restore_now(w);
            // The real window is in place under the effect's last frame: fade that out over it,
            // so the hand-over is a soft cross-fade, not a jump.
            LAMP.with(|l| {
                if let Ok(l) = l.try_borrow() {
                    if let Some(lamp) = l.as_ref() {
                        let c = &lamp.gfx.compositor;
                        if let Ok(fade) = c.CreateScalarKeyFrameAnimation() {
                            let _ = fade.InsertKeyFrame(0.0, 1.0);
                            let _ = fade.InsertKeyFrame(hold_ms() as f32 / (hold_ms() + handoff_ms()) as f32, 1.0);
                            let _ = fade.InsertKeyFrame(1.0, 0.0);
                            let _ = fade.SetDuration(ms(hold_ms() + handoff_ms()));
                            let _ = lamp.gfx.root.StartAnimation(&HSTRING::from("Opacity"), &fade);
                        }
                    }
                }
            });
        }
        unsafe {
            SetTimer(hwnd, TIMER_HIDE, if restored { hold_ms() + handoff_ms() + 40 } else { 20 }, None);
        }
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    LAMP.with(|l| {
        if let Ok(mut l) = l.try_borrow_mut() {
            if let Some(lamp) = l.as_mut() {
                let _ = lamp.gfx.root.Children().map(|k| k.RemoveAll());
                lamp.on_glass.take();
                lamp.drop_backdrop();
                // The effect is over: let go of its pictures (the waiting cover keeps its own).
                if lamp.pending.is_none() && lamp.queued.is_none() && lamp.early.is_none() {
                    lamp.live = None;
                    lamp.maxed_look = None;
                    *lamp.sharp.borrow_mut() = None;
                    *lamp.pieces.borrow_mut() = None;
                    *lamp.line.borrow_mut() = None;
                    *lamp.shade.borrow_mut() = None;
                }
            }
        }
    });
    unsafe { SetTimer(hwnd, TIMER_SHADE, 60, None); }
    // The window now in front (the one just brought back, or the next one after a minimize):
    // a fresh picture of it now, so its minimize cover is ready straight away.
    crate::snap_soon();
}

/// Windows that Win+D brings back set off together, once there's a new picture of each. True also
/// when that takes too long, and for a window that comes back alone.
fn pictures_in() -> bool {
    let waiting = |lamp: &Lamp| lamp.awaiting_frame.as_ref().filter(|_| lamp.wide.get()).map(|&(w, _, _, since)| (w, since));
    let Some((mine, since)) = LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(waiting))) else { return true };
    let all: Vec<_> = (0..SLOTS).filter_map(|slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(waiting))))).collect();
    if still_coming(mine) || since.elapsed().as_millis() >= TOGETHER_MS { return true; }
    let mut complete = true;
    for (w, since) in all {
        if still_coming(w) {
            complete = false;
        } else if snapshot::animation_frame(w).is_none_or(|s| s.taken < since || !has_content(&s)) {
            crate::request_window_snapshot(w);
            complete = false;
        }
    }
    complete
}

/// Does this window lie behind another that comes back with it?
fn behind_another() -> bool {
    let place = |lamp: &Lamp| lamp.live.as_ref().filter(|_| lamp.wide.get()).map(|l| l.4);
    let look = |slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().and_then(place))));
    let mine = SLOT.with(|s| s.get());
    look(mine).is_some_and(|a| (0..mine).filter_map(look)
        .any(|b| a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top))
}

/// This window's last frame is up. Are the last frames of all windows that Win+D brings back?
/// They leave together: the backdrop hides every window until it goes.
fn all_out() -> bool {
    let first = LAMP.with(|l| l.try_borrow().ok().and_then(|l| l.as_ref().map(|lamp| {
        let at = lamp.out.get();
        lamp.out.set(at.or(Some(Instant::now())));
        at.unwrap_or_else(Instant::now)
    })));
    first.is_none_or(|at| at.elapsed().as_millis() >= ALL_OUT_MS)
        || (0..SLOTS).all(|slot| in_slot(slot, || LAMP.with(|l| l.try_borrow().ok()
            .is_none_or(|l| l.as_ref().is_none_or(|lamp| !lamp.wide.get() || lamp.out.get().is_some())))))
}

impl Lamp {
    fn new(engine: &Rc<Engine>) -> Option<Lamp> {
        let (hwnd, gfx) = Self::make_window(engine)?;
        Some(Lamp {
            awaiting_frame: None,
            hwnd,
            gfx,
            last: None,
            pending: None,
            queued: None,
            shade: RefCell::new(None),
            sharp: RefCell::new(None),
            pieces: RefCell::new(None),
            line: RefCell::new(None),
            on_glass: RefCell::new(None),
            share: RefCell::new(None),
            shadow_made: RefCell::new(None),
            front: Cell::new(true),
            under_edge: RefCell::new(None),
            backdrop: None,
            early: None,
            live: None,
            standby: None,
            defer_min: None,
            maxed_look: None,
            settled: Cell::new(false),
            soft: Cell::new(false),
            settle_wait: Cell::new(None),
            wide: Cell::new(false),
            late: Cell::new(false),
            out: Cell::new(None),
        })
    }

    /// The effect window itself (hidden), with its graphics.
    fn make_window(engine: &Rc<Engine>) -> Option<(HWND, Gfx)> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                w!("HarborDockLamp"),
                w!("Not Another Dock minimize effect"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                HINSTANCE(instance.0),
                None,
            )
            .ok()?;
            let no_round = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
            // No fade when it's shown: it must cover the window the moment that disappears.
            let off = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as *const _, 4);
            let gfx = Gfx::new(engine, hwnd).ok()?;
            gfx.never_mirrored();
            // Layered and see-through to the mouse: it can wait over a window, invisible (see
            // `stand_by`), and be made visible in an instant.
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            if first_slot() { LAMP_HWND.store(hwnd.0 as isize, Ordering::Relaxed); }
            Some((hwnd, gfx))
        }
    }

    /// Playing something (not just a cover waiting, invisible).
    fn busy(&self) -> bool {
        (unsafe { IsWindowVisible(self.hwnd) }.as_bool() && self.standby.is_none()) || self.queued.is_some() || self.pending.is_some() || self.early.is_some() || self.live.is_some() || self.awaiting_frame.is_some() || self.wide.get()
    }

    /// Puts a waiting cover away, and makes the effect window visible again for what comes next.
    ///
    /// The effect window is swapped for a new one. The old one has the cover on the screen
    /// (invisible), and moved somewhere else for the next effect it would show that picture
    /// there for a screen refresh, until its new content arrives: a copy of the window that was
    /// in front, out of place, as another window starts coming back.
    fn clear_standby(&mut self) {
        if first_slot() { crate::premin::publish_cover(None); }
        if self.standby.take().is_some() {
            *self.shade.borrow_mut() = None;
            self.on_glass.take();
            match Self::make_window(&self.gfx.engine()) {
                Some((hwnd, gfx)) => {
                    let old = std::mem::replace(&mut self.hwnd, hwnd);
                    drop(std::mem::replace(&mut self.gfx, gfx));
                    unsafe {
                        let _ = DestroyWindow(old);
                    }
                }
                None => {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                    }
                    let _ = self.gfx.root.Children().map(|k| k.RemoveAll());
                }
            }
        }
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
        }
    }

    /// `target` is minimizing from `place` into `icon`: if the cover waiting is for just that,
    /// show it (the pieces follow, as after `cover`). Otherwise leaves it for `start` to clear.
    fn take_standby(&mut self, target: HWND, place: RECT, icon: RECT) -> bool {
        let fits = self.standby.as_ref().is_some_and(|s| s.target == target.0 as isize && s.place == place && s.icon == icon && crate::premin::current(target, s.snap.taken) && snapshot::freshness(target, &s.snap).as_millis() < 3000);
        if !fits {
            if logging() && let Some(s) = &self.standby
                && s.target == target.0 as isize && crate::premin::pressed_tabbed(target)
                && !crate::premin::current(target, s.snap.taken) {
                log("minimize: waiting cover predates tabbed press");
            }
            log(&match self.standby.as_ref() {
                None => "minimize: no cover waiting".to_string(),
                Some(s) => format!(
                    "minimize: cover waiting doesn't fit (same window {}, place {}, icon {}, picture {:?} old)",
                    s.target == target.0 as isize,
                    s.place == place,
                    s.icon == icon,
                    s.snap.taken.elapsed()
                ),
            });
            return false;
        }
        let Some(s) = self.standby.take() else { return false };
        crate::premin::publish_cover(None);
        log(&format!("minimize: cover built {:?} ago", s.made.elapsed()));
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            // Above everything but the docks (other windows may have come up over it since).
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        under_docks(self.hwnd);
        crate::dock::come_for(target, duration_ms());
        self.last = Some((target.0 as isize, true, Instant::now()));
        self.queued = Some((target, s.snap, s.win, s.icon, s.picture));
        unsafe { PostMessageW(self.hwnd, WM_APP_LAMP_BUILD, WPARAM(0), LPARAM(0)).is_ok() }
    }

    /// The window that hides a window coming back from the dock: a still picture of what was
    /// behind it, just under the dock. Made the first time it's needed.
    fn backdrop(&mut self, engine: &Rc<Engine>) -> Option<&(HWND, Gfx)> {
        if self.backdrop.is_none() {
            unsafe {
                let instance = GetModuleHandleW(None).ok()?;
                // Layered and a hair short of opaque: apps that stop drawing while something
                // covers them (browsers do) don't count it as covering, so they draw themselves
                // fresh for their picture.
                let hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                    w!("HarborDockLamp"),
                    w!("Not Another Dock restore cover"),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    HINSTANCE(instance.0),
                    None,
                )
                .ok()?;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 254, LWA_ALPHA);
                let no_round = DWMWCP_DONOTROUND;
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
                let off = BOOL(1);
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const _ as *const _, 4);
                let gfx = Gfx::new(engine, hwnd).ok()?;
                gfx.never_mirrored();
                self.backdrop = Some((hwnd, gfx));
            }
        }
        self.backdrop.as_ref()
    }

    /// Puts the backdrop away, and stops refreshing the picture.
    ///
    /// The backdrop window goes for good: each restore gets a new one. One that was hidden and
    /// shown again comes back with its last picture on it (from the restore before, stretched
    /// to its new size), and keeps it until something in it changes: the end of the effect.
    /// That showed an old picture of the screen while the window poured out: windows that
    /// were there vanished, or ones long gone came back.
    fn drop_backdrop(&mut self) {
        self.awaiting_frame = None;
        self.live = None;
        self.wide.set(false);
        self.late.set(false);
        self.out.set(None);
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_RESTORE_FRAME);
            let _ = KillTimer(self.hwnd, TIMER_EARLY);
            let _ = KillTimer(self.hwnd, TIMER_FRESH);
        }
        if let Some((hwnd, gfx)) = self.backdrop.take() {
            drop(gfx);
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    /// A restore has just started pouring out of the icon: cover the spot where the window will
    /// be with what's there now (`behind`, a picture of `area`), bring the real window back under
    /// that cover straight away, and keep taking new pictures of it for the effect. So the window
    /// that pours out is the window as it is now, and it has the keyboard from the click on.
    /// Keep the backdrop opaque under the dock. Smart Hide can slide the dock
    /// away mid-restore, exposing the real window through any transparent cutout.
    /// (`None`: another effect's backdrop covers it, see `Share`.)
    /// `late`: only once the effect has played.
    fn bring_back_early(&mut self, engine: &Rc<Engine>, cover: Option<(snapshot::Snap, RECT)>, dock: HWND, late: bool) -> bool {
        if self.pending.is_none() {
            return false;
        }
        if let Some((behind, area)) = cover && !self.put_backdrop(engine, behind, area, dock) {
            return false;
        }
        if late {
            // The end of the effect brings it back (see `TIMER_DONE`).
            self.early = self.pending.take();
            return true;
        }
        let (lamp, t0) = (self.hwnd.0 as isize, Instant::now());
        // The window comes back under the cover only once the cover is on the screen: once the
        // graphics have taken it (then a screen refresh more). A fixed wait wasn't always enough:
        // with the graphics card busy (a big browser window), the window showed by itself for a
        // moment, then vanished under the cover as that arrived late, then poured out.
        let waiting = self.gfx.compositor.RequestCommitAsync().and_then(|op| {
            op.SetCompleted(&windows::Foundation::AsyncActionCompletedHandler::new(move |_, _| {
                unsafe {
                    let _ = PostMessageW(HWND(lamp as *mut _), WM_APP_LAMP_COMMITTED, WPARAM(t0.elapsed().as_millis() as usize), LPARAM(0));
                }
                Ok(())
            }))
        });
        if waiting.is_err() {
            unsafe {
                SetTimer(self.hwnd, TIMER_EARLY, 34, None);
            }
        }
        self.early = self.pending.take();
        true
    }

    /// Hides `area` behind `behind`, a picture of it.
    fn put_backdrop(&mut self, engine: &Rc<Engine>, behind: snapshot::Snap, area: RECT, dock: HWND) -> bool {
        let (w, h) = (behind.w as usize, behind.h as usize);
        if w as i32 != area.right - area.left || h as i32 != area.bottom - area.top {
            return false;
        }
        let Some((bd, gfx)) = self.backdrop(engine) else { return false };
        let bd = *bd;
        let shown = (|| -> Result<()> {
            let picture = gfx.image_surface(&behind.pixels, w as u32, h as u32)?;
            let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&picture)?;
            let sprite = gfx.compositor.CreateSpriteVisual()?;
            sprite.SetBrush(&brush)?;
            sprite.SetSize(v2(w as f32, h as f32))?;
            let kids = gfx.root.Children()?;
            kids.RemoveAll()?;
            let _ = gfx.root.StopAnimation(&HSTRING::from("Opacity"));
            gfx.root.SetOpacity(1.0)?;
            kids.InsertAtTop(&sprite)?;
            Ok(())
        })();
        if shown.is_err() {
            return false;
        }
        unsafe {
            let _ = SetWindowPos(bd, HWND_TOPMOST, area.left, area.top, w as i32, h as i32, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            // Under the dock and the effect (which sits just under the dock), so the dock stays
            // live and the window pours out over the cover; over everything else.
            let _ = SetWindowPos(bd, dock, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
        // (And under the top bar: a picture of the screen doesn't have it.)
        under_docks(bd);
        self.backdrops_under();
        *self.under_edge.borrow_mut() = self.strip_under(&behind, area);
        true
    }

    /// The part of `behind`, a picture of `area`, just under the window coming back.
    fn strip_under(&self, behind: &snapshot::Snap, area: RECT) -> Option<(HWND, f32, RECT, Vec<u8>)> {
        let (target, win) = match &self.live {
            Some((target, _, _, _, win, _)) => (*target, *win),
            // Without a picture of it yet, it's only known where it will be.
            None => {
                let target = self.pending?;
                let (r, (left, top, right, bottom)) = (restored_rect(target)?, snapshot::guess_inset(target));
                (target, RECT { left: r.left + left, top: r.top + top, right: r.right - right, bottom: r.bottom - bottom })
            }
        };
        if !Self::framed(win) { return None; }
        let s = shadow_scale(win);
        let (strip, pixels) = cut_under(behind, area, win, s)?;
        Some((target, s, strip, pixels))
    }

    /// The effect windows of the other slots, and theirs of the backdrop.
    fn others(&self) -> Vec<(usize, HWND, Option<HWND>)> {
        (0..SLOTS).filter_map(|slot| in_slot(slot, || LAMP.with(|l| {
            // (This one is being worked with, so can't be looked at.)
            let l = l.try_borrow().ok()?;
            let lamp = l.as_ref().filter(|lamp| lamp.hwnd != self.hwnd)?;
            Some((slot, lamp.hwnd, lamp.backdrop.as_ref().map(|b| b.0)))
        }))).collect()
    }

    /// Shows the effect window over the windows, just under the docks and the effects of windows
    /// in front of this one.
    fn show_at(&self, (x, y, w, h): (i32, i32, i32, i32), moving: bool) {
        crate::liquid::lamp(self.hwnd, RECT { left: x, top: y, right: x + w, bottom: y + h }, genie(), if moving { duration_ms() } else { 0 });
        let mine = SLOT.with(|s| s.get());
        let front = self.others().into_iter().filter(|&(slot, w, _)| slot < mine && unsafe { IsWindowVisible(w) }.as_bool()).last();
        unsafe {
            let _ = SetWindowPos(self.hwnd, front.map_or(HWND_TOPMOST, |f| f.1), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        if front.is_none() { under_docks(self.hwnd); }
    }

    /// Every backdrop goes under every effect.
    fn backdrops_under(&self) {
        let others = self.others();
        let mut lamps: Vec<(usize, HWND)> = others.iter().map(|&(slot, w, _)| (slot, w)).collect();
        lamps.push((SLOT.with(|s| s.get()), self.hwnd));
        let Some((_, last)) = lamps.into_iter().filter(|l| unsafe { IsWindowVisible(l.1) }.as_bool()).max_by_key(|l| l.0) else { return };
        for bd in others.iter().filter_map(|o| o.2).chain(self.backdrop.as_ref().map(|b| b.0)) {
            unsafe {
                let _ = SetWindowPos(bd, last, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
    }

    fn upscaled(&self) -> bool {
        self.live.as_ref().is_some_and(|(_, _, w, h, win, _)| {
            win.right - win.left > *w as i32 + 2 || win.bottom - win.top > *h as i32 + 2
        })
    }

    fn refresh_restore(&self, since: Instant) {
        let Some((target, picture, w, h, win, _)) = &self.live else { return };
        if self.settled.get() { return; }
        let Some(snap) = snapshot::get(*target).filter(|s| s.taken >= since && has_content(s)) else { return };
        if snap.w < *w || snap.h < *h || !same_shape(*w, *h, &snap) { return; }
        if self.maxed_look.as_ref().is_some_and(|old| !looks_like(old, &snap)) { return; }
        let updated = if (snap.w, snap.h) == (*w, *h) {
            self.gfx.draw_pixels(picture, &self.shaped(&snap, *win), *w, *h)
        } else {
            // The moving pieces use source-pixel coordinates. Only replace the final
            // sprite's brush, so a sharper image cannot shift the piece geometry.
            self.replace_final_image(&snap, *win)
        };
        // The first one after a soft picture may be from before the window has drawn itself again:
        // one more follows.
        self.settled.set(updated.is_ok() && !self.soft.replace(false));
    }

    fn replace_final_image(&self, snap: &snapshot::Snap, win: RECT) -> Result<()> {
        let sharp = self.sharp.borrow();
        let sprite = sharp.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        let surface = self.picture(snap, win)?;
        let brush = self.gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        sprite.SetBrush(&brush)
    }

    /// A restore's end: its last frame, exactly over the window and pixel for pixel, is what the
    /// window takes over from, even when the timer fires a moment before the effect has drawn
    /// that frame (the effect starts a frame or two after it was set up).
    fn show_sharp(&self) {
        if let Some(s) = self.sharp.borrow().as_ref() {
            let _ = s.StopAnimation(&HSTRING::from("Opacity"));
            let _ = s.SetOpacity(1.0);
            if let Some(line) = self.line.borrow().as_ref() {
                let _ = line.StopAnimation(&HSTRING::from("Opacity"));
                let _ = line.SetOpacity(1.0);
            }
            if let Some(pieces) = self.pieces.borrow().as_ref() {
                let _ = pieces.StopAnimation(&HSTRING::from("Opacity"));
                let _ = pieces.SetOpacity(0.0);
            }
        }
    }

    /// The last frame without its border line, which goes into `under` by itself: the shadow's
    /// visual, that fades as the window's own shadow and border come. Windows 10 has no such line.
    fn part_line(&self, sharp: &SpriteVisual, under: &ContainerVisual, x: f32, y: f32, w: f32, h: f32) -> Result<SpriteVisual> {
        let c = &self.gfx.compositor;
        let r = (8.0 * self.scale()).round().min(w.min(h) / 2.0);
        let inner = v2(r - 1.0, r - 1.0);
        let clip = c.CreateRectangleClipWithSidesAndRadius(1.0, 1.0, w - 1.0, h - 1.0, inner, inner, inner, inner)?;
        // Its corners, and one pixel between them to stretch.
        let n = r.ceil() as u32 + 1;
        let size = 2 * n + 1;
        let picture = self.gfx.image_surface(&border_line(size as usize, r), size, size)?;
        let brush = c.CreateSurfaceBrushWithSurface(&picture)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        let nine = c.CreateNineGridBrush()?;
        nine.SetSource(&brush)?;
        nine.SetInsets(n as f32)?;
        nine.SetIsCenterHollow(true)?;
        let line = c.CreateSpriteVisual()?;
        line.SetBrush(&nine)?;
        line.SetOffset(v3(x, y, 0.0))?;
        line.SetSize(v2(w, h))?;
        // (Last what shows: nothing is left behind if a step before it fails.)
        sharp.SetClip(&clip)?;
        under.Children()?.InsertAtTop(&line)?;
        Ok(line)
    }

    /// The window's picture as the effect shows it: with Windows 11's rounded corners cut in
    /// (smooth-edged) when the window has them, and the thin border line Windows draws along its
    /// edge (a picture of the window doesn't have it: without it, the line would pop in the
    /// moment the window itself takes over).
    fn shaped(&self, snap: &snapshot::Snap, win: RECT) -> Vec<u8> {
        let mut px = snap.pixels.clone();
        if !Self::framed(win) {
            return px;
        }
        let (w, h) = (snap.w as usize, snap.h as usize);
        if w < 4 || h < 4 {
            return px;
        }
        let border = snap.no_border;
        // A pixel of the window: `keep` of it there at all (cut away at a rounded corner), and
        // `line` of that the see-through border instead of the window (premultiplied).
        let paint = |px: &mut [u8], i: usize, line: f32, keep: f32| {
            let inner = (keep - line).max(0.0);
            for c in 0..3 {
                let v = snap.pixels[i + c] as f32;
                px[i + c] = (v * inner + BORDER_GREY * BORDER_ALPHA * line).round().clamp(0.0, 255.0) as u8;
            }
            px[i + 3] = (snap.pixels[i + 3] as f32 * inner + 255.0 * BORDER_ALPHA * line).round().clamp(0.0, 255.0) as u8;
        };
        if border {
            for x in 0..w {
                for y in [0, h - 1] {
                    paint(&mut px, (y * w + x) * 4, 1.0, 1.0);
                }
            }
            for y in 1..h - 1 {
                for x in [0, w - 1] {
                    paint(&mut px, (y * w + x) * 4, 1.0, 1.0);
                }
            }
        }
        let r = (8.0 * self.scale()).round().min(w.min(h) as f32 / 2.0);
        let n = r.ceil() as usize;
        for dy in 0..n.min(h) {
            for dx in 0..n.min(w) {
                // How far this pixel's middle is inside the corner's circle.
                let (fx, fy) = (r - (dx as f32 + 0.5), r - (dy as f32 + 0.5));
                if fx <= 0.0 || fy <= 0.0 {
                    continue;
                }
                let depth = r - (fx * fx + fy * fy).sqrt();
                let keep = (depth + 0.5).clamp(0.0, 1.0);
                // The border follows the curve: the outermost pixel's width inside it.
                let line = if border { ((depth + 0.5).min(1.0) - (depth - 0.5).max(0.0)).clamp(0.0, 1.0) } else { 0.0 };
                if keep >= 1.0 && line <= 0.0 {
                    continue;
                }
                for (x, y) in [(dx, dy), (w - 1 - dx, dy), (dx, h - 1 - dy), (w - 1 - dx, h - 1 - dy)] {
                    paint(&mut px, (y * w + x) * 4, line, keep);
                }
            }
        }
        px
    }

    /// A window with Windows 11's frame (rounded corners and a drop shadow): not one that
    /// fills its display's work area (maximized), which has neither.
    fn framed(win: RECT) -> bool {
        unsafe {
            let mon = MonitorFromRect(&win, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return true;
            }
            let wa = mi.rcWork;
            !(win.left <= wa.left && win.top <= wa.top && win.right >= wa.right && win.bottom >= wa.bottom)
        }
    }

    fn scale(&self) -> f32 {
        unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96.0
    }

    /// The window's drop shadow as a picture, the one Windows gives it (none for a maximized
    /// window): `m` larger than the window on every side, to be shown `off` lower than the
    /// window. Drawn at half size (it's all blur) and stretched. Returns the picture, its size
    /// in pixels, `m` and `off`.
    fn shadow_picture(&self, snap: &snapshot::Snap, win: RECT, ww: f32, wh: f32) -> Result<Option<Shadow>> {
        let dark = snap.dark;
        if !snap.shadow || !Self::framed(win) {
            return Ok(None);
        }
        let s = self.scale();
        let active = self.front.get();
        let key = (ww.round() as i32, wh.round() as i32, dark, active, s.to_bits());
        if let Some((k, made)) = self.shadow_made.borrow().as_ref() {
            if *k == key {
                return Ok(Some(made.clone()));
            }
        }
        let t0 = Instant::now();
        let shade = Shade::of(dark, active);
        let (above, below) = (shade.above() * s, shade.below() * s);
        let (m, off) = (((above + below) / 2.0).ceil(), ((below - above) / 2.0).round());
        // (Any coarser and stretching it back up darkens it next to the window's sides.)
        let down = 2.0;
        let (w, h) = (((ww + 2.0 * m) / down).ceil() as usize, ((wh + 2.0 * m) / down).ceil() as usize);
        // Where the window is in the picture, and the boxes a little inside its edges. (The
        // picture is stretched to exactly its full size: each of its pixels is a hair under
        // `down` wide.)
        let (left, top) = (m, m - off);
        let inset = shade.inset * s;
        let (step_x, step_y) = ((ww + 2.0 * m) / w as f32, (wh + 2.0 * m) / h as f32);
        let (bl, br) = (left + inset, (left + ww - inset).max(left + inset + 1.0));
        let (bt, bb) = (top + inset, (top + wh - inset).max(top + inset + 1.0));
        let drop = shade.far_drop * s;
        // How dark a box's shadow is at a distance from it (negative: inside): it fades with the
        // distance from the box, so round its corners too, as Windows' does (a blurred box's
        // corners would come out much lighter). Looked up, in quarter pixels.
        let table = |blur: f32, dark: f32| -> (Vec<f32>, f32) {
            let reach = 4.0 * blur * s;
            let k = 1.0 / (blur * s * std::f32::consts::SQRT_2);
            ((0..=(8.0 * reach) as usize).map(|i| (dark * 0.5 * (1.0 - erf((i as f32 / 4.0 - reach) * k))).min(1.0)).collect(), reach)
        };
        let ((near_t, near_r), (far_t, far_r)) = (table(shade.near_blur, shade.near), table(shade.far_blur, shade.far));
        let at = |t: &[f32], reach: f32, dist: f32| -> f32 {
            // (A float turned into a whole number stops at 0: no check needed below it.)
            let i = ((dist + reach) * 4.0 + 0.5) as usize;
            if i < t.len() { t[i] } else { 0.0 }
        };
        // Distance from a point to a box, `dx`/`dy` how far it is past the box's nearer edges.
        let dist = |dx: f32, dy: f32| -> f32 {
            if dy <= 0.0 {
                dx.max(dy)
            } else if dx <= 0.0 {
                dy
            } else {
                (dx * dx + dy * dy).sqrt()
            }
        };
        // The shadow is the same on the left and the right: work out the left half only.
        let half = w.div_ceil(2);
        let past_x: Vec<f32> = (0..half).map(|i| { let x = (i as f32 + 0.5) * step_x; (bl - x).max(x - br) }).collect();
        // Black, premultiplied: only the alpha is set. The two boxes lie over each other.
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            let fy = (y as f32 + 0.5) * step_y;
            let (near_dy, far_dy) = ((bt - fy).max(fy - bb), (bt + drop - fy).max(fy - bb - drop));
            let row = &mut px[y * w * 4..(y + 1) * w * 4];
            for (x, &dx) in past_x.iter().enumerate() {
                let a = 1.0 - (1.0 - at(&near_t, near_r, dist(dx, near_dy))) * (1.0 - at(&far_t, far_r, dist(dx, far_dy)));
                let v = (a * 255.0 + 0.5) as u8;
                row[x * 4 + 3] = v;
                row[(w - 1 - x) * 4 + 3] = v;
            }
        }
        let picture = self.gfx.image_surface(&px, w as u32, h as u32)?;
        log(&format!("shadow {w}x{h} drawn in {:?}", t0.elapsed()));
        let made = (picture, w as u32, h as u32, m, off);
        *self.shadow_made.borrow_mut() = Some((key, made.clone()));
        Ok(Some(made))
    }

    /// Moves `picture` (`pw` by `ph` pixels) between the boxes `from` and `to` (x, y, width,
    /// height) in one piece: the plain shrink.
    #[allow(clippy::too_many_arguments)]
    fn shrink(&self, kids: &VisualCollection, picture: &CompositionDrawingSurface, pw: u32, ph: u32, from: (f32, f32, f32, f32), to: (f32, f32, f32, f32), minimizing: bool, linear: &LinearEasingFunction) -> Result<()> {
        let c = &self.gfx.compositor;
        let (pw, ph) = (pw as f32, ph as f32);
        let sprite = self.framed_picture(picture, from.0, from.1, pw, ph)?;
        sprite.SetBorderMode(CompositionBorderMode::Soft)?;
        // Quick to start, gentle to land, both ways.
        let at = |t: f32| {
            let p = if minimizing { scale_ease(t) } else { 1.0 - scale_ease(t) };
            let mix = |a: f32, b: f32| a + (b - a) * p;
            (v3(mix(from.0, to.0), mix(from.1, to.1), 0.0), v3(mix(from.2, to.2) / pw, mix(from.3, to.3) / ph, 1.0))
        };
        let (offset, scale) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector3KeyFrameAnimation()?);
        for s in 0..=STEPS {
            let t = s as f32 / STEPS as f32;
            let (o, z) = at(t);
            offset.InsertKeyFrameWithEasingFunction(t, o, linear)?;
            scale.InsertKeyFrameWithEasingFunction(t, z, linear)?;
        }
        let (o, z) = at(0.0);
        sprite.SetOffset(o)?;
        sprite.SetScale(z)?;
        for (prop, anim) in [("Offset", offset), ("Scale", scale)] {
            anim.SetDuration(ms(duration_ms()))?;
            sprite.StartAnimation(&HSTRING::from(prop), &anim)?;
        }
        kids.InsertAtTop(&sprite)
    }

    /// Cuts `picture` (`pw` by `ph` pixels) into `n` pieces, rows for a bottom dock or columns for
    /// one at the side, and folds each into its part of the funnel all the way between the boxes
    /// `from` and `to` (x, y, width, height). Every piece reaches `overlap` pixels under the next.
    #[allow(clippy::too_many_arguments)]
    fn pour(&self, kids: &VisualCollection, picture: &CompositionDrawingSurface, pw: u32, ph: u32, n: usize, from: (f32, f32, f32, f32), to: (f32, f32, f32, f32), genie: &Genie, side: bool, linear: &LinearEasingFunction, overlap: f32, glass: Option<(f32, f32)>) -> Result<()> {
        use windows::Foundation::Numerics::Matrix4x4;
        let c = &self.gfx.compositor;
        let axes = |x: f32, y: f32| if side { (y, x) } else { (x, y) };
        let (fx, fy) = axes(from.0, from.1);
        let (fw, fh) = axes(from.2, from.3);
        let tx = axes(to.0, to.1).0;
        let tw = axes(to.2, to.3).0;
        let (pw, ph) = if side { (ph, pw) } else { (pw, ph) };
        let n = n.min(ph as usize).max(1);
        // The lines between the pieces: whole rows of the picture, and where they are at each key
        // frame. Neighbours share theirs, so the pieces together are the picture.
        let rows: Vec<usize> = (0..=n).map(|i| i * ph as usize / n).collect();
        let lines: Vec<Vec<genie::Line>> = rows
            .iter()
            .map(|&r| {
                let y = fy + r as f32 * fh / ph as f32;
                (0..=genie::STEPS).map(|s| genie.line(y, (fx + fw / 2.0, fw), (tx + tw / 2.0, tw), s as f32 / genie::STEPS as f32)).collect()
            })
            .collect();
        // The numbers of a fold that move, in the transform (which counts rows down, not across).
        let names: [&HSTRING; 6] = if side {
            [h!("TransformMatrix._22"), h!("TransformMatrix._12"), h!("TransformMatrix._42"), h!("TransformMatrix._11"), h!("TransformMatrix._41"), h!("TransformMatrix._14")]
        } else {
            [h!("TransformMatrix._11"), h!("TransformMatrix._21"), h!("TransformMatrix._41"), h!("TransformMatrix._22"), h!("TransformMatrix._42"), h!("TransformMatrix._24")]
        };
        for i in 0..n {
            // This piece's rows of the picture: the shared picture, shifted so they show. Nothing
            // is redrawn while the effect plays.
            let count = (rows[i + 1] - rows[i]) as f32;
            let brush = c.CreateSurfaceBrushWithSurface(picture)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            let (ox, oy) = axes(0.0, -(rows[i] as f32));
            brush.SetOffset(v2(ox, oy))?;
            let piece = c.CreateSpriteVisual()?;
            piece.SetBrush(&brush)?;
            // Soft edges: the funnel's sides come out smooth. Without an overlap (the shadow, whose
            // own edges are see-through) they'd leave faint lines between the pieces.
            piece.SetBorderMode(if overlap > 0.0 { CompositionBorderMode::Soft } else { CompositionBorderMode::Hard })?;
            // The last piece has none after it to reach under.
            let more = if i + 1 == n { 0.0 } else { (overlap * ph as f32 / fh).min(count) };
            let (w, h) = axes(pw as f32, count + more);
            piece.SetSize(v2(w, h))?;
            let mut folds: Vec<[f32; 6]> = lines[i]
                .iter()
                .zip(&lines[i + 1])
                .map(|(a, b)| Fold::between(*a, *b, pw as f32, count))
                .map(|f| [f.wide, f.slant, f.left, f.long, f.top, f.lean])
                .collect();
            if let Some(band) = glass { hold_outside(&mut folds, count + more, band); }
            let [wide, slant, left, long, top, lean] = folds[0];
            let still = Matrix4x4 { M33: 1.0, M44: 1.0, ..Default::default() };
            piece.SetTransformMatrix(if side {
                Matrix4x4 { M22: wide, M12: slant, M42: left, M11: long, M41: top, M14: lean, ..still }
            } else {
                Matrix4x4 { M11: wide, M21: slant, M41: left, M22: long, M42: top, M24: lean, ..still }
            })?;
            for (k, name) in names.into_iter().enumerate() {
                let anim = c.CreateScalarKeyFrameAnimation()?;
                for (s, fold) in folds.iter().enumerate() {
                    // Once rows have arrived in the icon, only the ends of a flat stretch matter.
                    if s > 0 && s < genie::STEPS && folds[s - 1][k] == fold[k] && folds[s + 1][k] == fold[k] {
                        continue;
                    }
                    anim.InsertKeyFrameWithEasingFunction(s as f32 / genie::STEPS as f32, fold[k], linear)?;
                }
                anim.SetDuration(ms(duration_ms()))?;
                piece.StartAnimation(name, &anim)?;
            }
            kids.InsertAtTop(&piece)?;
        }
        Ok(())
    }

    /// The window's picture for the graphics card, with Windows 11's rounded corners cut into
    /// it (smooth-edged) when the window has them: every part of the effect, the still cover,
    /// the bending pieces and the last sharp frame, then has the same corners.
    fn picture(&self, snap: &snapshot::Snap, win: RECT) -> Result<CompositionDrawingSurface> {
        self.gfx.image_surface(&self.shaped(snap, win), snap.w, snap.h)
    }

    /// The window's picture at the window's place.
    fn framed_picture(&self, picture: &CompositionDrawingSurface, x: f32, y: f32, w: f32, h: f32) -> Result<SpriteVisual> {
        let c = &self.gfx.compositor;
        let brush = c.CreateSurfaceBrushWithSurface(picture)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        sprite.SetOffset(v3(x, y, 0.0))?;
        sprite.SetSize(v2(w, h))?;
        Ok(sprite)
    }

    /// Shows the window's picture, still, exactly where the window was (the first frame of a
    /// minimize, up before the window itself disappears). Returns the picture for the pieces.
    fn cover(&self, snap: &snapshot::Snap, win: RECT, icon: RECT) -> Result<CompositionDrawingSurface> {
        let (bx, by, bw, bh) = bounds(win, icon);
        let kids = self.gfx.root.Children()?;
        kids.RemoveAll()?;
        self.on_glass.take();
        // A hand-over fade from an earlier restore may still be running.
        let _ = self.gfx.root.StopAnimation(&HSTRING::from("Opacity"));
        self.gfx.root.SetOpacity(1.0)?;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DONE);
            let _ = KillTimer(self.hwnd, TIMER_HIDE);
        }
        let picture = self.picture(snap, win)?;
        let (x, y, w, h) = ((win.left - bx) as f32, (win.top - by) as f32, (win.right - win.left) as f32, (win.bottom - win.top) as f32);
        let shadow_box = self.gfx.compositor.CreateContainerVisual()?;
        kids.InsertAtTop(&shadow_box)?;
        if let Some((spic, _, _, m, off)) = self.shadow_picture(snap, win, w, h)? {
            shadow_box.Children()?.InsertAtTop(&self.framed_picture(&spic, x - m, y - m + off, w + 2.0 * m, h + 2.0 * m)?)?;
        }
        *self.shade.borrow_mut() = Some(shadow_box);
        *self.sharp.borrow_mut() = None;
        *self.pieces.borrow_mut() = None;
        *self.line.borrow_mut() = None;
        kids.InsertAtTop(&self.framed_picture(&picture, x, y, w, h)?)?;
        self.show_at((bx, by, bw, bh), false);
        Ok(picture)
    }

    fn run(&self, target: HWND, snap: &snapshot::Snap, win: RECT, icon: RECT, minimizing: bool, picture: Option<CompositionDrawingSurface>) -> Result<CompositionDrawingSurface> {
        let c = &self.gfx.compositor;
        // The effect window covers the window and the icon.
        let (bx, by, bw, bh) = bounds(win, icon);
        let (wx, wy, ww, wh) = ((win.left - bx) as f32, (win.top - by) as f32, (win.right - win.left) as f32, (win.bottom - win.top) as f32);
        let (ix, iy, iw, ih) = ((icon.left - bx) as f32, (icon.top - by) as f32, (icon.right - icon.left) as f32, (icon.bottom - icon.top) as f32);
        let side = genie() && SIDE.load(Ordering::Relaxed);
        let along = |x: f32, y: f32| if side { x } else { y };
        let windows = 1 + LAMPS.with(|l| l.iter().filter(|l| l.try_borrow().is_ok_and(|l| l.as_ref().is_some_and(|lamp| lamp.hwnd != self.hwnd && lamp.busy()))).count());
        let (from, to) = (along(wx, wy), along(ix, iy));
        let slot = (ix, iy, iw, ih);
        let icon_box = if genie() { genie::landing(side, slot) } else { slot };
        let (ix, iy, iw, ih) = icon_box;
        let start = along(ix, iy);
        let funnel = genie().then(|| Genie::new(minimizing, (from, from + along(ww, wh)), (start, start + along(iw, ih))));
        // The dock's glass begins a little ahead of the icon's slot.
        let (depth, dock) = (along(slot.2, slot.3), along(slot.2, slot.3) * 0.4);
        let funnel = funnel.map(|g| g.into_dock((start - to).abs() + dock));

        let kids = self.gfx.root.Children()?;
        kids.RemoveAll()?;
        self.on_glass.take();
        let linear = c.CreateLinearEasingFunction()?;
        // The plain shrink fades into the icon over its last quarter (and out of it, restoring):
        // all of it at once, so rows the pieces overlap don't show as bands.
        let _ = self.gfx.root.StopAnimation(&HSTRING::from("Opacity"));
        self.gfx.root.SetOpacity(1.0)?;
        if !genie() {
            let fade = c.CreateScalarKeyFrameAnimation()?;
            for s in 0..=STEPS {
                let t = s as f32 / STEPS as f32;
                let p = if minimizing { scale_ease(t) } else { 1.0 - scale_ease(t) };
                fade.InsertKeyFrameWithEasingFunction(t, (1.0 - (p - 0.75) / 0.25).clamp(0.0, 1.0), &linear)?;
            }
            fade.SetDuration(ms(duration_ms()))?;
            self.gfx.root.SetOpacity(if minimizing { 1.0 } else { 0.0 })?;
            self.gfx.root.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        }
        // The picture goes to the graphics card once; each piece shows its own rows of it.
        let picture = match picture {
            Some(p) => p,
            None => self.picture(snap, win)?,
        };
        // The window's shadow, in pieces of its own that take the same paths as the window's:
        // it bends and shrinks into the icon with the window, and grows back out with it.
        let shadow_box = c.CreateContainerVisual()?;
        kids.InsertAtTop(&shadow_box)?;
        if let Some((spic, sw, sh, m, off)) = self.shadow_picture(snap, win, ww, wh)? {
            let (kw, kh) = (iw / ww, ih / wh);
            let from = (wx - m, wy - m + off, ww + 2.0 * m, wh + 2.0 * m);
            let to = (ix - m * kw, iy + (off - m) * kh, (ww + 2.0 * m) * kw, (wh + 2.0 * m) * kh);
            let under = shadow_box.Children()?;
            match &funnel {
                Some(g) => self.pour(&under, &spic, sw, sh, piece_count(along(from.2, from.3), SHADOW_PIECE_PX, MAX_SHADOW_PIECES, windows), from, to, g, side, &linear, 0.0, None)?,
                None => self.shrink(&under, &spic, sw, sh, from, to, minimizing, &linear)?,
            }
        }
        *self.shade.borrow_mut() = Some(shadow_box.clone());
        let whole = (wx, wy, ww, wh);
        let pieces = c.CreateContainerVisual()?;
        kids.InsertAtTop(&pieces)?;
        let moving = pieces.Children()?;
        match &funnel {
            Some(g) => {
                // All three containers use effect-window pixels. Clip the wide opening
                // frames and the overlap between pieces at the very same line.
                let (l, t, r, b) = g.clip(side, bw as f32, bh as f32);
                let clip = c.CreateRectangleClipWithSides(l, t, r, b)?;
                pieces.SetClip(&clip)?;
                shadow_box.SetClip(&clip)?;
                let glass = crate::dock::pour::onto_glass((bx, by), icon, side);
                let extra = if glass.is_some() { glass_pieces(windows) } else { 0 };
                let n = piece_count(along(ww, wh), PIECE_PX, MAX_PIECES - windows * extra, windows);
                let draw = |kids: &VisualCollection, count, band| self.pour(kids, &picture, snap.w, snap.h, count, whole, icon_box, g, side, &linear, OVERLAP, band);
                draw(&moving, n, None)?;
                if let Some(glass) = glass {
                    // A window already behind the dock narrows before it shows over the glass.
                    let behind = from < to + depth + dock && from + along(ww, wh) > to - dock;
                    let band = (glass.band.0.max(along(l, t)), glass.band.1.min(along(r, b)));
                    if glass.pieces.SetClip(&clip).and_then(|_| glass.pieces.Children()).and_then(|kids| draw(&kids, extra, Some(band)))
                        .and_then(|_| self.fade_glass(&glass.pieces, minimizing, behind, &linear)).is_ok() {
                        *self.on_glass.borrow_mut() = Some(glass);
                    }
                }
            }
            None => self.shrink(&moving, &picture, snap.w, snap.h, whole, icon_box, minimizing, &linear)?,
        }
        if let Some(g) = &funnel {
            let on_glass = self.on_glass.borrow();
            let parts = [Some(&pieces), Some(&shadow_box), on_glass.as_ref().map(|glass| &glass.pieces)];
            if let Err(e) = self.follow_icon(g, target, icon, side, &linear, parts.into_iter().flatten()) {
                log(&format!("genie: can't follow the icon: {e:?}"));
            }
        }
        if !minimizing {
            // The pieces overlap and sit at in-between positions (no seams while they
            // move), which leaves the opened-out window slightly soft. On the very last frame a
            // single picture, exactly over the window and pixel for pixel, takes their place,
            // so the hand-over to the window itself is sharp to sharp.
            let sharp = self.framed_picture(&picture, wx, wy, ww, wh)?;
            let line = if snap.no_border && Self::framed(win) {
                let under = self.shade.borrow().clone();
                under.and_then(|under| self.part_line(&sharp, &under, wx, wy, ww, wh).ok())
            } else {
                None
            };
            // From `from` to 1 - `from`, at once, at `at`.
            let switch = |visual: &Visual, from: f32, at: f32| -> Result<()> {
                visual.SetOpacity(from)?;
                let step = c.CreateScalarKeyFrameAnimation()?;
                step.InsertKeyFrame(0.0, from)?;
                step.InsertKeyFrameWithEasingFunction(at, from, &linear)?;
                step.InsertKeyFrameWithEasingFunction(at + 0.001, 1.0 - from, &linear)?;
                step.InsertKeyFrameWithEasingFunction(1.0, 1.0 - from, &linear)?;
                step.SetDuration(ms(duration_ms()))?;
                visual.StartAnimation(&HSTRING::from("Opacity"), &step)
            };
            switch(&sharp.cast()?, 0.0, 0.99)?;
            // (Never a moment without either.)
            switch(&pieces.cast()?, 1.0, 0.991)?;
            if let Some(line) = &line { switch(&line.cast()?, 0.0, 0.991)?; }
            kids.InsertAtTop(&sharp)?;
            *self.sharp.borrow_mut() = Some(sharp);
            *self.pieces.borrow_mut() = Some(pieces);
            *self.line.borrow_mut() = line;
        } else {
            *self.sharp.borrow_mut() = None;
            *self.pieces.borrow_mut() = None;
            *self.line.borrow_mut() = None;
        }
        self.show_at((bx, by, bw, bh), true);
        // The restore covers stay under the effects.
        self.backdrops_under();
        // Fade the last bit as it disappears into the icon (or appears out of it).
        let fade = c.CreateScalarKeyFrameAnimation()?;
        if minimizing && genie() {
            // The last rows are as narrow as the icon when they get there, and still moving.
            fade.InsertKeyFrame(0.0, 1.0)?;
            fade.InsertKeyFrame(0.92, 1.0)?;
            fade.InsertKeyFrame(1.0, 0.0)?;
        } else if minimizing && SIDE.load(Ordering::Relaxed) {
            // A side dock's glass covers the icon from the side: a picture still showing when it
            // reaches the glass leaves a sliver peeking out beside the dock. Be gone by then.
            fade.InsertKeyFrame(0.0, 1.0)?;
            fade.InsertKeyFrame(0.7, 1.0)?;
            fade.InsertKeyFrame(0.9, 0.0)?;
            fade.InsertKeyFrame(1.0, 0.0)?;
        } else if minimizing {
            fade.InsertKeyFrame(0.0, 1.0)?;
            fade.InsertKeyFrame(0.85, 1.0)?;
            fade.InsertKeyFrame(1.0, 0.0)?;
        } else {
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(0.08, 1.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
        }
        fade.SetDuration(ms(duration_ms()))?;
        self.gfx.root.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        unsafe {
            SetTimer(self.hwnd, TIMER_DONE, duration_ms() + 30, None);
        }
        Ok(picture)
    }

    /// Leans the funnel so that its end stays behind the icon, which moves while this plays: with
    /// the mouse, and by a few pixels with OLED care.
    fn follow_icon<'a>(&self, g: &Genie, target: HWND, icon: RECT, side: bool, linear: &LinearEasingFunction, parts: impl Iterator<Item = &'a ContainerVisual>) -> Result<()> {
        let Some(live) = crate::dock::live_icon(target, icon, side) else { return Ok(()) };
        let c = &self.gfx.compositor;
        let share = c.CreatePropertySet()?;
        share.InsertScalar(h!("K"), g.follow(0.0))?;
        let anim = c.CreateScalarKeyFrameAnimation()?;
        for s in 0..=genie::STEPS {
            let t = s as f32 / genie::STEPS as f32;
            anim.InsertKeyFrameWithEasingFunction(t, g.follow(t), linear)?;
        }
        anim.SetDuration(ms(duration_ms()))?;
        share.StartAnimation(h!("K"), &anim)?;
        let (hinge, each) = g.hinge();
        let most = (if side { icon.bottom - icon.top } else { icon.right - icon.left }) as f32;
        let lean = format!("k.K * {each} * Clamp({} * (s.Offset.X + w.Offset.X + ({})), -{most}, {most})", live.scale, live.from);
        let (turn, back) = if side { (h!("TransformMatrix._12"), h!("TransformMatrix._42")) } else { (h!("TransformMatrix._21"), h!("TransformMatrix._41")) };
        for part in parts {
            part.SetTransformMatrix(windows::Foundation::Numerics::Matrix4x4 { M11: 1.0, M22: 1.0, M33: 1.0, M44: 1.0, ..Default::default() })?;
            for (name, expr) in [(turn, lean.clone()), (back, format!("-({hinge}) * {lean}"))] {
                let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                ex.SetReferenceParameter(h!("k"), &share)?;
                ex.SetReferenceParameter(h!("s"), &live.slot)?;
                ex.SetReferenceParameter(h!("w"), &live.root)?;
                part.StartAnimation(name, &ex)?;
            }
        }
        *self.share.borrow_mut() = Some(share);
        Ok(())
    }

    /// Fade in over the glass as the window leaves, and out with the effect at the icon.
    fn fade_glass(&self, picture: &ContainerVisual, minimizing: bool, behind: bool, linear: &LinearEasingFunction) -> Result<()> {
        let fade = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        let (none, all) = if behind { ON_GLASS_BEHIND } else { ON_GLASS };
        let (none, all) = (genie::time(minimizing, none), genie::time(minimizing, all));
        let keys = if minimizing { [(none, 0.0), (all, 1.0), (0.92, 1.0)] } else { [(0.08, 1.0), (all, 1.0), (none, 0.0)] };
        fade.InsertKeyFrame(0.0, 0.0)?;
        for (at, value) in keys {
            fade.InsertKeyFrameWithEasingFunction(at, value, linear)?;
        }
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(ms(duration_ms()))?;
        picture.SetOpacity(0.0)?;
        picture.StartAnimation(h!("Opacity"), &fade)
    }
}

/// Where the effect window goes: over both the window and its icon.
fn bounds(win: RECT, icon: RECT) -> (i32, i32, i32, i32) {
    // With room around the window for its shadow.
    let m = shadow_reach(win);
    let bx = win.left.min(icon.left) - m;
    let by = win.top.min(icon.top) - m;
    (bx, by, win.right.max(icon.right) + m - bx, win.bottom.max(icon.bottom) + m - by)
}

/// Where a minimized window will reappear.
fn restored_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(hwnd, &mut wp).ok()?;
        // A maximized window can move displays without moving its normal rectangle.
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() { return None; }
        if wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0 {
            return Some(mi.rcWork);
        }
        // The saved position is relative to the work area, not the screen.
        let (dx, dy) = (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top);
        let r = wp.rcNormalPosition;
        let restored = RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy };
        (MonitorFromRect(&restored, MONITOR_DEFAULTTONEAREST) == mon).then_some(restored)
    }
}

/// With HARBOR_LAMP_LOG set, notes how long the effect took to start (in %TEMP%).
pub fn log(line: &str) {
    if logging() {
        crate::tray::append_capped(&std::env::temp_dir().join("harbor-lamp.log"), line, true);
    }
}

/// HARBOR_LAMP_LOG is set (read once): worth putting a log line together.
pub fn logging() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("HARBOR_LAMP_LOG").is_some())
}

// ---------------------------------------------------------------- maximize / un-maximize

thread_local! {
    /// Each window's last visible rectangle and whether it was maximized or minimized, to tell
    /// a maximize or un-maximize from any other move.
    static PLACES: RefCell<std::collections::HashMap<isize, (RECT, bool, bool)>> = RefCell::new(std::collections::HashMap::new());
}

fn frame_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut r = RECT::default();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err() {
            GetWindowRect(hwnd, &mut r).ok()?;
        }
        Some(r)
    }
}

/// A window moved or resized: true if it has just been maximized or un-maximized (its look
/// changed: the caller takes a fresh picture of it, for its minimize).
///
/// The dock plays no effect for it: Windows' own zoom does.
pub fn on_moved(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let Some(now) = frame_rect(hwnd) else { return false };
        let (zoomed, iconic) = (IsZoomed(hwnd).as_bool(), IsIconic(hwnd).as_bool());
        let before = PLACES.with(|p| p.borrow_mut().insert(hwnd.0 as isize, (now, zoomed, iconic)));
        let Some((_, was_zoomed, was_iconic)) = before else { return false };
        // Only a switch between maximized and normal (minimizing and restoring are the lamp's).
        !iconic && !was_iconic && zoomed != was_zoomed
    }
}

/// Forgets windows that are gone.
pub fn forget_gone() {
    PLACES.with(|p| p.borrow_mut().retain(|k, _| unsafe { IsWindow(HWND(*k as *mut _)) }.as_bool()));
}
