//! The focus ring: a small see-through window over whatever the keyboard is on. It lies over the
//! dock's windows rather than being drawn into them, so it costs nothing until it's needed.

use super::{Kind, Node, nodes, state};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// How often it looks where its node has got to, while it shows (ms).
const LOOK_MS: u32 = 60;

thread_local! {
    static RING: Cell<isize> = const { Cell::new(0) };
    /// What's painted now, so it's painted again only when that changes.
    static PAINTED: Cell<Option<(i32, i32, i32, i32, u32, u32)>> = const { Cell::new(None) };
}

/// Two bands: outside and inside, as 0xRRGGBB with their widths in units of 96 DPI.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    outer: (u32, f32),
    inner: (u32, f32),
    round: Option<f32>,
}

fn look() -> Look {
    // (A COLORREF: red is the low byte.)
    let rgb = |c: u32| (c & 0xff) << 16 | (c & 0xff00) | (c >> 16) & 0xff;
    if crate::access::contrast().is_some() {
        let (hi, bg) = unsafe { (GetSysColor(COLOR_HIGHLIGHT), GetSysColor(COLOR_WINDOW)) };
        return Look { outer: (rgb(hi), 3.0), inner: (rgb(bg), 1.0), round: Some(2.0) };
    }
    let (dark, accent) = crate::settings::theme();
    if crate::motion::soft() {
        let v = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
        let accent = v(accent.r) << 16 | v(accent.g) << 8 | v(accent.b);
        return Look { outer: (accent, 3.0), inner: (0xffffff, 1.0), round: None };
    }
    // Windows' own: a strong outline with a thin one of the other shade inside.
    let (outer, inner) = if dark { (0xffffff, 0x000000) } else { (0x000000, 0xffffff) };
    Look { outer: (outer, 2.0), inner: (inner, 1.0), round: None }
}

pub fn hide() {
    let ring = HWND(RING.get() as *mut _);
    if !ring.is_invalid() {
        unsafe {
            let _ = KillTimer(ring, 1);
            let _ = ShowWindow(ring, SW_HIDE);
        }
    }
    PAINTED.set(None);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TIMER {
        follow();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn window() -> Option<HWND> {
    let ring = HWND(RING.get() as *mut _);
    if !ring.is_invalid() {
        return Some(ring);
    }
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = w!("HarborDockFocusRing");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: HINSTANCE(instance.0), lpszClassName: class, ..Default::default() });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            class, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, HINSTANCE(instance.0), None,
        ).ok()?;
        RING.set(hwnd.0 as isize);
        Some(hwnd)
    }
}

/// The window and node the ring belongs on now.
fn target() -> Option<(HWND, Node)> {
    let (hwnd, key, surface, typing) = state(|s| {
        let w = s.wins.get(&s.current).filter(|_| s.keyboard)?;
        Some((HWND(s.current as *mut _), w.focus?, w.surface, s.typing))
    })??;
    let kind = surface.kind;
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    // (The search has its own highlight: typing there needs no ring. A panel or menu that's
    // closed, though its window may still be fading, has none either.)
    if (typing && kind == Kind::Panel && surface.own_focus.is_some()) || (matches!(kind, Kind::Panel | Kind::Menu) && !(surface.open)(hwnd)) {
        return None;
    }
    // (A settings page or a panel that's no longer in front has no ring.)
    if kind == Kind::Dialog {
        return None;
    }
    if kind == Kind::Window && unsafe { GetForegroundWindow() } != hwnd {
        return None;
    }
    Some((hwnd, nodes(hwnd).into_iter().find(|n| n.key == key)?))
}

/// Puts the ring where the keyboard is (or takes it away).
pub fn follow() {
    if !state(|s| s.keyboard).unwrap_or(false) {
        return;
    }
    let Some(ring) = window() else { return };
    unsafe { SetTimer(ring, 1, LOOK_MS, None) };
    let Some((owner, node)) = target() else {
        unsafe {
            let _ = ShowWindow(ring, SW_HIDE);
        }
        PAINTED.set(None);
        return;
    };
    let s = unsafe { GetDpiForWindow(owner) }.max(96) as f32 / 96.0;
    let look = look();
    let out = ((look.outer.1 + 1.0) * s).round() as i32;
    let r = node.rect;
    let (x, y) = (r.left - out, r.top - out);
    let (wide, high) = (r.right - r.left + 2 * out, r.bottom - r.top + 2 * out);
    if wide <= 2 * out || high <= 2 * out || wide > 8000 || high > 8000 {
        return;
    }
    let round = look.round.map_or(node.round, |r| r * s);
    let now = (x, y, wide, high, round.to_bits(), look.outer.0);
    if PAINTED.get() != Some(now) {
        paint(ring, (x, y), (wide, high), s, round + out as f32, look);
        PAINTED.set(Some(now));
    }
    unsafe {
        let _ = SetWindowPos(ring, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

/// How far inside a rounded box of `w` x `h` with corners `r` the point is (negative: outside).
fn depth(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    -outside
}

/// The ring's picture: premultiplied BGRA.
fn pixels(w: i32, h: i32, s: f32, round: f32, look_outer: (u32, f32), look_inner: (u32, f32)) -> Vec<u32> {
    let (outer, inner) = (look_outer.1 * s, look_inner.1 * s);
    let edge = ((outer + inner).ceil() + round + 2.0) as i32;
    let mut out = vec![0u32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            // The middle is clear: don't work it out.
            if x > edge && x < w - edge && y > edge && y < h - edge {
                continue;
            }
            let d = depth(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, round);
            let cover = |from: f32, to: f32| (d - from + 0.5).clamp(0.0, 1.0) - (d - to + 0.5).clamp(0.0, 1.0);
            let (a, b) = (cover(0.0, outer), cover(outer, outer + inner));
            let total = (a + b).min(1.0);
            if total <= 0.0 {
                continue;
            }
            let part = |shift: u32| {
                ((((look_outer.0 >> shift) & 0xff) as f32) * a + (((look_inner.0 >> shift) & 0xff) as f32) * b).round().min(255.0) as u32
            };
            out[(y * w + x) as usize] = ((total * 255.0).round() as u32) << 24 | part(16) << 16 | part(8) << 8 | part(0);
        }
    }
    out
}

fn paint(ring: HWND, at: (i32, i32), size: (i32, i32), s: f32, round: f32, look: Look) {
    let picture = pixels(size.0, size.1, s, round, look.outer, look.inner);
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(bitmap) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(picture.as_ptr(), bits as *mut u32, picture.len());
                let old = SelectObject(dc, bitmap);
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                let (to, extent, from) = (POINT { x: at.0, y: at.1 }, SIZE { cx: size.0, cy: size.1 }, POINT::default());
                let _ = UpdateLayeredWindow(ring, screen, Some(&to), Some(&extent), dc, Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
            }
            let _ = DeleteObject(bitmap);
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}

#[test]
fn the_ring_is_two_bands_round_a_clear_middle() {
    let (w, h) = (80, 40);
    let p = pixels(w, h, 1.0, 8.0, (0xff0000, 3.0), (0xffffff, 1.0));
    let at = |x: i32, y: i32| p[(y * w + x) as usize];
    assert_eq!(at(40, 1), 0xffff0000);
    assert_eq!(at(40, 3), 0xffffffff);
    assert_eq!(at(40, 20), 0);
    assert_eq!(at(0, 0), 0);
}
