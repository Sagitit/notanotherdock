//! Optionally hides the Windows taskbar while the dock runs, and always brings it back.
//!
//! Hiding = Windows' own "automatically hide the taskbar" (so apps get the full screen)
//! plus hiding the taskbar windows themselves (so they don't pop up at the screen edge
//! and steal the mouse from the dock). Both are undone when the option is turned off or
//! the dock quits.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// An Explorer appbar reserves only the resting strip, per monitor.
pub const APPBAR_CHANGED: u32 = WM_APP + 89;

/// The edge of a display a strip is kept free on: one of the dock's, or the top (the top bar's).
#[derive(Clone, Copy, PartialEq, Default)]
enum Side { #[default] Bottom, Left, Right, Top }

impl From<crate::config::Edge> for Side {
    fn from(edge: crate::config::Edge) -> Self {
        use crate::config::Edge;
        match edge { Edge::Left => Side::Left, Edge::Right => Side::Right, Edge::Bottom => Side::Bottom }
    }
}

#[derive(Default)]
pub struct Reservation {
    window: Option<HWND>,
    edge: Side,
    area: Option<RECT>,
}

extern "system" fn appbar_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == APPBAR_CHANGED && wp.0 == 1 {
            let ctl = crate::controller();
            if !ctl.is_invalid() { SetTimer(ctl, crate::dock::TIMER_REBUILD, 180, None); }
            return LRESULT(0);
        }
        DefWindowProcW(hwnd,msg,wp,lp)
    }
}

fn valid_strip(m: RECT, r: RECT) -> bool {
    r.left >= m.left && r.top >= m.top && r.right <= m.right && r.bottom <= m.bottom
        && r.right.checked_sub(r.left).is_some_and(|w| w > 0)
        && r.bottom.checked_sub(r.top).is_some_and(|h| h > 0)
}

#[test]
fn strip_stays_on_its_monitor_with_negative_coordinates() {
    let monitor = RECT { left: -1920, right: 0, top: -100, bottom: 980 };
    let strip = RECT { left: -1920, right: -1860, ..monitor };
    assert!(valid_strip(monitor, strip));
    assert!(!valid_strip(monitor, RECT { right: 1, ..strip }));
    assert!(!valid_strip(monitor, RECT { right: -1920, ..strip }));
    assert!(!valid_strip(monitor, RECT::default()));
}

impl Reservation {
    pub fn current_area(&self) -> Option<RECT> { self.area }

    pub fn edge_changed(&self, edge:crate::config::Edge) -> bool {
        self.window.is_some() && self.edge != edge.into()
    }

    pub fn release(&mut self) {
        self.area = None;
        if let Some(hwnd) = self.window.take() {
            let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
            unsafe {
                crate::tray::appbar_message(ABM_REMOVE, &mut data);
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    // Explorer owns the work area. Give it a fixed, invisible window with exactly
    // the requested bounds. The visible dock is much deeper for hover and bounce.
    fn register(&mut self, monitor: RECT) -> Option<HWND> {
        if let Some(hwnd) = self.window { return Some(hwnd); }
        unsafe {
            let instance = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok()?.0);
            let class = w!("HarborDockReservedStrip");
            RegisterClassW(&WNDCLASSW { hInstance:instance, lpszClassName:class, lpfnWndProc:Some(appbar_proc), ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!(""), WS_POPUP,
                monitor.left,monitor.top,1,1,None,None,instance,None).ok()?;
            let mut data = APPBARDATA { cbSize:size_of::<APPBARDATA>() as u32, hWnd:hwnd, uCallbackMessage:APPBAR_CHANGED, ..Default::default() };
            if crate::tray::appbar_message(ABM_NEW,&mut data)==0 {
                crate::health::log("Work area registration failed");
                let _ = DestroyWindow(hwnd);
                return None;
            }
            self.window = Some(hwnd);
            Some(hwnd)
        }
    }

    pub fn place(&mut self, monitor: RECT, height: i32, edge: crate::config::Edge) -> Option<RECT> {
        self.place_on(monitor, height, edge.into())
    }

    /// Keeps the strip along the top of the display free, for the top bar.
    pub fn place_top(&mut self, monitor: RECT, height: i32) -> Option<RECT> {
        self.place_on(monitor, height, Side::Top)
    }

    fn place_on(&mut self, monitor: RECT, height: i32, edge: Side) -> Option<RECT> {
        if height <= 0 || !valid_strip(monitor, monitor) {
            self.release();
            return None;
        }
        if edge != self.edge { self.release(); self.edge = edge; }
        let hwnd = self.register(monitor)?;
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd,
            uCallbackMessage: APPBAR_CHANGED, uEdge: match edge { Side::Left => ABE_LEFT, Side::Right => ABE_RIGHT, Side::Bottom => ABE_BOTTOM, Side::Top => ABE_TOP }, rc: monitor, ..Default::default() };
        let size = |r: &mut RECT| {
            match edge {
                Side::Left => r.right = r.left.saturating_add(height),
                Side::Right => r.left = r.right.saturating_sub(height),
                Side::Bottom => r.top = r.bottom.saturating_sub(height),
                Side::Top => r.bottom = r.top.saturating_add(height),
            }
            valid_strip(monitor, *r)
        };
        unsafe {
            if !size(&mut data.rc) { self.release(); return None; }
            if crate::tray::appbar_message(ABM_QUERYPOS, &mut data) == 0 {
                crate::health::log("Work area query failed");
                self.release();
                return None;
            }
            if !size(&mut data.rc) { self.release(); return None; }
            if self.area != Some(data.rc) {
                if crate::tray::appbar_message(ABM_SETPOS, &mut data) == 0 {
                    crate::health::log("Work area placement failed");
                    self.release();
                    return None;
                }
                let r = data.rc;
                if !valid_strip(monitor, r) || SetWindowPos(hwnd, HWND_BOTTOM, r.left, r.top,
                    r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER).is_err() {
                    self.release();
                    return None;
                }
                self.area = Some(r);
                crate::tray::appbar_message(ABM_WINDOWPOSCHANGED,&mut data);
            }
            self.area
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) { self.release(); }
}

#[test]
#[ignore = "Checks Explorer work areas on an interactive Windows desktop"]
fn repeated_reservations_reach_explorer() {
    use crate::config::Edge;
    use windows::Win32::Graphics::Gdi::*;
    let state = || unsafe {
        let monitor = MonitorFromPoint(POINT::default(),MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize:size_of::<MONITORINFO>() as u32,..Default::default() };
        GetMonitorInfoW(monitor,&mut info).unwrap();
        info
    };
    use windows::Win32::UI::HiDpi::*;
    let previous = unsafe {SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)};
    struct Host;
    impl Drop for Host { fn drop(&mut self) { crate::tray::stop(); } }
    crate::tray::start(HWND::default(), 0);
    let _host = Host;
    let before = state();
    let mut bar = Reservation::default();
    for edge in [Edge::Bottom, Edge::Bottom, Edge::Left, Edge::Right] {
        let r = bar.place(before.rcMonitor,32,edge).expect("register appbar");
        std::thread::sleep(std::time::Duration::from_millis(180));
        let w = state().rcWork;
        let matched = match edge {
            Edge::Bottom => w.bottom <= r.top && w.bottom < before.rcWork.bottom,
            Edge::Left => w.left >= r.right && w.left > before.rcWork.left,
            Edge::Right => w.right <= r.left && w.right < before.rcWork.right,
        };
        bar.release();
        assert!(matched,"{edge:?}: originally {:?}, reserved {r:?}, got {w:?}",before.rcWork);
        for _ in 0..25 {
            if state().rcWork == before.rcWork { break; }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        assert_eq!(state().rcWork,before.rcWork);
    }
    unsafe { let _=SetThreadDpiAwarenessContext(previous); }
}

/// We are currently hiding the taskbar.
static HIDDEN: AtomicBool = AtomicBool::new(false);
/// We switched Windows' taskbar auto-hide on, so we switch it back off when done.
static WE_SET_AUTOHIDE: AtomicBool = AtomicBool::new(false);

const ABS_AUTOHIDE: u32 = 0x1;

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

/// Is this one of the taskbar windows (main or on another display)?
pub fn is_taskbar(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    let cls = String::from_utf16_lossy(&buf[..n]);
    cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd"
}

fn taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        // Windows' own taskbar, not the dock's tray window of the same name.
        if let Some(main) = crate::tray::windows_taskbar() {
            out.push(main);
        }
        let mut after = HWND::default();
        while let Ok(h) = FindWindowExW(HWND::default(), after, w!("Shell_SecondaryTrayWnd"), None) {
            if h.is_invalid() {
                break;
            }
            out.push(h);
            after = h;
        }
    }
    out
}

fn autohide_state() -> u32 {
    let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    crate::tray::appbar_message(ABM_GETSTATE, &mut abd) as u32
}

/// False if it didn't take (no taskbar to set it on: Explorer restarting, say).
fn set_autohide(on: bool) -> bool {
    let Some(&main) = taskbars().first() else { return false };
    let state = autohide_state();
    let new = if on { state | ABS_AUTOHIDE } else { state & !ABS_AUTOHIDE };
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: main,
        lParam: LPARAM(new as isize),
        ..Default::default()
    };
    crate::tray::appbar_message(ABM_SETSTATE, &mut abd);
    // Read back, with the same taskbar still there (without one the state reads as off).
    let took = (autohide_state() & ABS_AUTOHIDE != 0) == on;
    took && unsafe { IsWindow(main).as_bool() } && taskbars().first() == Some(&main)
}

/// A note that Not Another Dock switched Windows' taskbar auto-hide on, kept on disk: a copy that was
/// ended before it could switch it back off (force-closed, or replaced by an update) leaves
/// the job to the next one, or to the uninstaller.
fn note_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("HarborDock").join("taskbar-autohide-was-ours"))
}

fn noted() -> bool {
    note_path().is_some_and(|p| p.exists())
}

fn clear_note() {
    if let Some(p) = note_path() { let _ = std::fs::remove_file(p); }
}

fn claim_autohide(already: bool, marker: Option<&std::path::Path>, enable: impl FnOnce() -> bool) -> Option<bool> {
    if already { return Some(marker.is_some_and(|p| p.is_file())); }
    let path = marker?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    crate::config::write_atomic(path, "1", true).ok()?;
    if enable() { Some(true) } else {
        let _ = std::fs::remove_file(path);
        None
    }
}

#[test]
fn marker_required_before_changing_autohide() {
    assert_eq!(claim_autohide(false, None, || panic!()), None);
    assert_eq!(claim_autohide(true, None, || panic!()), Some(false));
    let p = std::env::temp_dir().join(format!("hd-marker-{}",std::process::id()));
    assert_eq!(claim_autohide(false, Some(&p), || { assert!(p.is_file()); false }), None);
    assert!(!p.exists());
}

/// Hide or show the taskbar to match the setting. Safe to call repeatedly.
pub fn apply(hide: bool) {
    if hide {
        let Some(owned) = claim_autohide(autohide_state() & ABS_AUTOHIDE != 0,
             note_path().as_deref(), || set_autohide(true) || autohide_state() & ABS_AUTOHIDE != 0) else { return };
        WE_SET_AUTOHIDE.store(owned, Ordering::Relaxed);
        HIDDEN.store(true, Ordering::Relaxed);
        rehide();
        crate::a11y::win_t::set(true);
    } else if HIDDEN.swap(false, Ordering::Relaxed) {
        crate::a11y::win_t::set(false);
        for h in taskbars() {
            unsafe {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
        if WE_SET_AUTOHIDE.swap(false, Ordering::Relaxed) || noted() {
            // The note stays until it really is off.
            if set_autohide(false) {
                clear_note();
            }
        }
    }
}

/// Safety net at start-up when the option is off: if a previous run ended without
/// restoring the taskbar (e.g. it was force-closed), show it again.
pub fn ensure_visible() {
    for h in taskbars() {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
    }
    // And auto-hide, if it was ours.
    if noted() && set_autohide(false) {
                clear_note();
    }
}

/// There's a fresh taskbar (Explorer started, or started again). `hide` as the settings ask.
pub fn appeared(hide: bool) {
    // It wasn't there yet when it was to be hidden.
    if hide && !is_hidden() {
        apply(true);
    }
    rehide();
}

/// Hide the taskbar windows again (Windows shows them after Explorer restarts, etc.).
pub fn rehide() {
    if !is_hidden() {
        return;
    }
    for h in taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
}
