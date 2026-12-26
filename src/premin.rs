//! Sees a window's minimize button being clicked a moment before the window does, so the magic
//! lamp's cover (already built and waiting over the window, invisible: see `minanim::stand_by`)
//! can be shown before the window disappears.
//!
//! Windows only says a window is minimizing once it has started to go, which can be a screen
//! refresh too late to cover it: a frame of what's behind it flashes. A mouse watcher hears the
//! button being let go before the window itself does.
//!
//! It also tells Windows' own minimize animation to keep out of the way for a moment (see
//! `minanim::quiet_windows_animation`) when a minimize is coming: a minimize button pressed, or
//! Win+D, Win+M or Win+Down. That animation stays on otherwise, for everything else it does
//! (maximizing, opening, closing).
//!
//! It runs on a thread of its own and does next to nothing for each mouse or key event, so it can
//! never hold them up: a left press is only passed on, and what's under it is asked (which
//! button?) on yet another thread.

use crate::minanim::{LAMP_HWND, WM_APP_LAMP_PRESHOWN};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

// A browser tab can change without changing the HWND or its geometry. For a
// tabbed window the press is the earliest acceptable frame for this minimize,
// including when an older background capture completes after the press.
// Other windows (Outlook, Office) may use a frame from just before the press:
// they often can't be copied in the moment between press and release, and a
// frame a moment old beats animating no picture at all.
#[derive(Default)]
struct CaptionFrames {
    /// Window, when, and whether only a frame from after the press will do.
    press: Option<(isize, Instant, bool)>,
    cover: Option<(isize, Instant)>,
}

/// How old a frame from before the press may be for a window without tabs: covers one round of
/// the two-second foreground capture.
const UNTABBED_GRACE: Duration = Duration::from_millis(2500);

impl CaptionFrames {
    fn current(&self, window: isize, taken: Instant) -> bool {
        self.press.is_none_or(|(target, at, strict)| target != window || taken >= at
            || (!strict && at.duration_since(taken) <= UNTABBED_GRACE))
    }

    fn ready(&self) -> Option<isize> {
        let (target, taken) = self.cover?;
        (self.current(target, taken) && taken.elapsed().as_secs() < 3).then_some(target)
    }
}

static FRAMES: Mutex<CaptionFrames> = Mutex::new(CaptionFrames { press: None, cover: None });

pub fn publish_cover(cover: Option<(isize, Instant)>) {
    if let Ok(mut frames) = FRAMES.lock() { frames.cover = cover; }
}

pub fn current(hwnd: HWND, taken: Instant) -> bool {
    FRAMES.lock().is_ok_and(|frames| frames.current(hwnd.0 as isize, taken))
}

/// Was this window's last press on one that can show another tab since its older pictures?
pub fn pressed_tabbed(hwnd: HWND) -> bool {
    FRAMES.lock().is_ok_and(|frames| frames.press.is_some_and(|(target, _, strict)| strict && target == hwnd.0 as isize))
}

fn ready_target() -> Option<isize> {
    FRAMES.try_lock().ok()?.ready()
}

/// The waiting window's minimize button is held down: which window, where, and since when.
static DOWN: Mutex<Option<(isize, POINT, Instant)>> = Mutex::new(None);

/// Presses where an app that says nothing about its buttons most likely has its minimize button
/// (see `likely_minimize`): the last one, and those that did minimize their window. Where: from
/// the window's top right corner.
#[derive(Default)]
struct Unnamed {
    pressed: Option<(isize, POINT, Instant)>,
    known: Vec<(isize, POINT)>,
}

static UNNAMED: Mutex<Unnamed> = Mutex::new(Unnamed { pressed: None, known: Vec::new() });

impl Unnamed {
    /// Such a press. True when one there has minimized the window before, and the last one did too
    /// (something else may have minimized it just after a click there).
    fn press(&mut self, window: isize, at: POINT, now: Instant) -> bool {
        let near = |p: &POINT, q: POINT| (p.x - q.x).abs() <= SLOP && (p.y - q.y).abs() <= SLOP;
        if let Some((last, there, _)) = self.pressed.replace((window, at, now)) {
            self.known.retain(|(w, p)| *w != last || !near(p, there));
        }
        self.known.iter().any(|(w, p)| *w == window && near(p, at))
    }

    fn minimized(&mut self, window: isize, now: Instant) {
        let Some((w, at, when)) = self.pressed.take() else { return };
        if w != window || now.duration_since(when) > Duration::from_secs(1) { return; }
        self.known.retain(|(w, _)| *w != window);
        self.known.push((window, at));
        // (Windows come and go.)
        if self.known.len() > 16 { self.known.remove(0); }
    }
}

/// `hwnd` has started to minimize.
pub fn minimized(hwnd: HWND) {
    if let Ok(mut u) = UNNAMED.lock() { u.minimized(hwnd.0 as isize, Instant::now()); }
}
/// Where presses go to be looked at (off the watcher's thread).
static ASK: Mutex<Option<Sender<(Instant, POINT)>>> = Mutex::new(None);
/// Let go before the press had been looked at (a busy computer): where, and when.
static EARLY_UP: Mutex<Option<(POINT, Instant)>> = Mutex::new(None);

/// A left press landed on the desktop's icons (an icon may be being dragged): when the button is
/// let go, the docks check at once that nothing was dropped behind a side dock.
static DESKTOP_PRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A press on the desktop's icons has been looked at (off the hook's thread). If the button was
/// already let go (a quick click on a busy computer), the release has passed: check now rather
/// than leave the flag for some later, unrelated release.
fn desktop_pressed() {
    let released = || EARLY_UP.lock().ok().and_then(|mut u| u.take()).is_some();
    if released() {
        crate::desktop_released();
        return;
    }
    DESKTOP_PRESS.store(true, Ordering::Release);
    // Let go between the look above and the flag going up: the hook missed it, take it here.
    if released() && DESKTOP_PRESS.swap(false, Ordering::AcqRel) {
        crate::desktop_released();
    }
}

/// The desktop's icon view: Explorer's list view inside the desktop's shell view.
unsafe fn is_desktop_icons(hwnd: HWND) -> bool {
    unsafe {
        let parent = GetParent(hwnd).unwrap_or_default();
        let root = GetAncestor(hwnd, GA_ROOT);
        crate::apps::class_name(hwnd) == "SysListView32"
            && crate::apps::class_name(parent) == "SHELLDLL_DefView"
            && matches!(crate::apps::class_name(root).as_str(), "Progman" | "WorkerW")
    }
}

/// How far the mouse may move between press and release, in pixels, for it to still count as
/// a click on the button (a caption button is about this wide).
const SLOP: i32 = 24;

/// Starts watching (once).
pub fn start() {
    if ASK.lock().map(|a| a.is_some()).unwrap_or(true) {
        return;
    }
    let (tx, rx) = channel::<(Instant, POINT)>();
    if let Ok(mut a) = ASK.lock() {
        *a = Some(tx);
    }
    // Asks what's under a press: a minimize button? Then a minimize is coming: Windows' own
    // animation keeps out of it, and the cover waiting over the window gets ready to show.
    std::thread::spawn(move || {
        while let Ok((pressed, pt)) = rx.recv() {
            unsafe {
                if is_desktop_icons(WindowFromPoint(pt)) {
                    desktop_pressed();
                    continue;
                }
                let t0 = Instant::now();
                let (hit, sure) = hit_test(pt);
                if t0.elapsed().as_millis() > 30 {
                    crate::minanim::log(&format!("minimize button watcher: press looked at in {:?} ({hit:?})", t0.elapsed()));
                }
                if hit != Some(HTMINBUTTON) {
                    continue;
                }
                let root = GetAncestor(WindowFromPoint(pt), GA_ROOT);
                if root.is_invalid() { continue; }
                if let Ok(mut frames) = FRAMES.lock() {
                    frames.press = Some((root.0 as isize, pressed, tabbed(&crate::apps::class_name(root))));
                }
                let press = crate::minanim::quiet_windows_animation();
                crate::premin_pressed(root, press);
                // Only likely the button: the cover is ready for when the window goes, but isn't shown
                // before (it would hide what the click does instead).
                if !sure { continue; }
                // Already let go (the look took longer than the click): if it was on the button,
                // the window is about to go: show its cover now, if it's the one waiting.
                let up = EARLY_UP.lock().ok().and_then(|mut u| u.take());
                if let Some((at, when)) = up {
                    let lamp = LAMP_HWND.load(Ordering::Relaxed);
                    let on_button = (at.x - pt.x).abs() <= SLOP && (at.y - pt.y).abs() <= SLOP && when.elapsed().as_millis() < 500;
                    if on_button && lamp != 0 && ready_target() == Some(root.0 as isize) {
                        preshow(root.0 as isize, lamp);
                    }
                    continue;
                }
                if let Ok(mut d) = DOWN.lock() {
                    *d = Some((root.0 as isize, pt, Instant::now()));
                }
            }
        }
    });
    // The watcher itself, with the message loop its hooks need.
    std::thread::spawn(|| unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), HINSTANCE(module.0), 0) else { return };
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), HINSTANCE(module.0), 0).ok();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
        if let Some(k) = keys {
            let _ = UnhookWindowsHookEx(k);
        }
    });
}

/// Windows that can switch what they show (tabs) without changing their HWND or size.
fn tabbed(class: &str) -> bool {
    ["Chrome_WidgetWin_1", "MozillaWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "CabinetWClass"]
        .iter().any(|c| class.eq_ignore_ascii_case(c))
}

/// What the window at `pt` says is there (HTMINBUTTON for its minimize button...). The window
/// right under it is asked first: some apps draw their title bar as a window of its own inside
/// theirs (File Explorer), and only that one knows where its buttons are.
///
/// Only until it's pressed, though: a few milliseconds later that window says its minimize button
/// is title bar, and a look that came too late missed the press. Where the window itself draws its
/// buttons doesn't change, so that's asked too.
///
/// A window with an ordinary Windows title bar is also asked where its buttons are drawn, and
/// that wins: on some Windows builds the hit test still uses the old, narrower button sizes, so
/// the left part of the minimize button reads as title bar, and the left part of the maximize
/// button as minimize.
///
/// Also: whether that's certain.
unsafe fn hit_test(pt: POINT) -> (Option<u32>, bool) {
    unsafe {
        let ask = |w: HWND, pt: POINT| -> Option<u32> {
            let lp = ((pt.y as u32 & 0xFFFF) << 16) | (pt.x as u32 & 0xFFFF);
            let mut hit = 0usize;
            // A busy window may take a while to answer, but it can't minimize before it has
            // (the same thread does both), so the answer is worth waiting for.
            let ok = SendMessageTimeoutW(w, WM_NCHITTEST, WPARAM(0), LPARAM(lp as isize), SMTO_ABORTIFHUNG, 300, Some(&mut hit));
            (ok.0 != 0).then_some(hit as u32)
        };
        let under = WindowFromPoint(pt);
        let root = GetAncestor(under, GA_ROOT);
        let own = ask(under, pt);
        let caption = |hit: Option<u32>| matches!(hit, Some(HTMINBUTTON | HTMAXBUTTON | HTCLOSE | HTCAPTION));
        let own_bar = own != Some(HTMINBUTTON) && (crate::apps::class_name(root) == "CabinetWClass"
            || crate::apps::class_name(under) == "TITLE_BAR_SCAFFOLDING_WINDOW_CLASS");
        // An answer from a title bar window of the app's own (File Explorer) stands as it is.
        if under != root && caption(own) && !own_bar {
            return (own, true);
        }
        let hit = if under == root { own } else { ask(root, pt) };
        // Electron can draw minimize as client content but still exposes maximize
        // for Windows Snap Layouts. Verify that neighbor before suppressing a zoom.
        if hit == Some(HTCLIENT) && crate::apps::class_name(root) == "Chrome_WidgetWin_1" {
            use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
            let mut frame = RECT::default();
            let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(root);
            if DwmGetWindowAttribute(root, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut RECT as *mut _,
                std::mem::size_of::<RECT>() as u32).is_ok()
                && let Some(neighbor) = maximize_neighbor(frame, pt, dpi)
                && ask(root, neighbor) == Some(HTMAXBUTTON) {
                return (Some(HTMINBUTTON), true);
            }
        }
        if !own_bar && hit == Some(HTCLIENT) && let Some(known) = likely_minimize(root, pt, &ask) {
            return (Some(HTMINBUTTON), known);
        }
        if caption(hit) || own_bar {
            let mut info = TITLEBARINFOEX { cbSize: std::mem::size_of::<TITLEBARINFOEX>() as u32, ..Default::default() };
            let ok = SendMessageTimeoutW(root, WM_GETTITLEBARINFOEX, WPARAM(0), LPARAM(&mut info as *mut _ as isize), SMTO_ABORTIFHUNG, 300, None);
            if ok.0 != 0 {
                if let Some(drawn) = drawn_button(&info.rgrect, &info.rgstate, pt) {
                    if own_bar && crate::minanim::logging() {
                        crate::minanim::log(&format!("title bar button {drawn} found where it's drawn: {} said {own:?}, the window {hit:?}", crate::apps::class_name(under)));
                    }
                    return (Some(drawn), true);
                }
            }
        }
        (if own_bar && under != root && caption(own) { own } else { hit }, true)
    }
}

/// Is `pt` where a window that draws its own title bar most likely has its minimize button? Some
/// (BitChord, Discord, Steam) say nothing about any of their three buttons, only where their title
/// bar is.
/// True once a click there has minimized the window.
unsafe fn likely_minimize(root: HWND, pt: POINT, ask: &dyn Fn(HWND, POINT) -> Option<u32>) -> Option<bool> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    unsafe {
        if GetWindowLongPtrW(root, GWL_STYLE) as u32 & WS_MINIMIZEBOX.0 == 0 { return None; }
        let mut frame = RECT::default();
        DwmGetWindowAttribute(root, DWMWA_EXTENDED_FRAME_BOUNDS, &mut frame as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32).ok()?;
        let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(root);
        if !minimize_reach(frame, pt, dpi) { return None; }
        let ask_at = |dip: i32| ask(root, POINT { x: frame.right - dips(dip, dpi), y: pt.y });
        // Where the title bar begins says how wide the buttons are. (Unanswered: a busy window. The
        // first few are left out: the edge may be there to resize the window with.)
        let mut buttons = None;
        for dip in (14..=154).step_by(4) {
            match ask_at(dip)? {
                HTCAPTION => { buttons = Some(dip); break; }
                HTCLIENT => {}
                _ => return None,
            }
        }
        // More of the app's own buttons come first (Discord): the title bar is further left.
        if buttons.is_none() && ![190, 240, 290, 390].iter().any(|&dip| frame.right - dips(dip, dpi) > frame.left && ask_at(dip) == Some(HTCAPTION)) {
            return None;
        }
        if !on_minimize(frame.right - pt.x, buttons, dpi) { return None; }
        let at = POINT { x: frame.right - pt.x, y: pt.y - frame.top };
        Some(UNNAMED.lock().is_ok_and(|mut u| u.press(root.0 as isize, at, Instant::now())))
    }
}

fn dips(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

/// Can `pt` be on a window's minimize button at all: the third from the right, 28 to 46 DIP wide?
fn minimize_reach(frame: RECT, pt: POINT, dpi: u32) -> bool {
    let x = frame.right - pt.x;
    x > dips(56, dpi) && x <= dips(138, dpi) && (0..dips(40, dpi)).contains(&(pt.y - frame.top))
}

/// Is `x` (pixels from the window's right edge) on the last of three buttons, which end where the
/// title bar begins, `buttons` DIP from the edge? 44 to 46 DIP wide when that's too far to be
/// theirs (more of the app's own come first), or too near for three.
fn on_minimize(x: i32, buttons: Option<i32>, dpi: u32) -> bool {
    let (from, to) = match buttons {
        // (The title bar begins up to 4 DIP before where it was found.)
        Some(end) if end < 84 => return false,
        Some(end) if end <= 142 => ((end - 2) * 2 / 3, end),
        _ => (88, 138),
    };
    x > dips(from, dpi) && x <= dips(to, dpi)
}

// Three 46 DIP caption buttons, measured from the visible right edge.
fn maximize_neighbor(frame: RECT, pt: POINT, dpi: u32) -> Option<POINT> {
    let scale = |dip: i32| (dip * dpi as i32 + 48) / 96;
    let x = frame.right - pt.x;
    let y = pt.y - frame.top;
    (x > scale(92) && x <= scale(138) && (0..scale(40)).contains(&y))
        .then_some(POINT { x: frame.right - scale(69), y: pt.y })
}

/// Which of the minimize, maximize and close buttons a window's title bar draws at `pt`, from
/// where it says they are (`WM_GETTITLEBARINFOEX`: boxes and states, in its order). None when it
/// draws none of them there, or doesn't say (apps that draw their own title bar give empty
/// boxes): the hit test's answer stands then.
fn drawn_button(rects: &[RECT; 6], states: &[u32; 6], pt: POINT) -> Option<u32> {
    const UNAVAILABLE: u32 = 0x1;
    const INVISIBLE: u32 = 0x8000;
    const OFFSCREEN: u32 = 0x10000;
    let at = |i: usize| {
        let r = &rects[i];
        states[i] & (INVISIBLE | OFFSCREEN) == 0 && pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
    };
    if at(2) {
        // A greyed-out minimize button doesn't minimize anything.
        return Some(if states[2] & UNAVAILABLE == 0 { HTMINBUTTON } else { HTCAPTION });
    }
    if at(3) {
        return Some(HTMAXBUTTON);
    }
    if at(5) {
        return Some(HTCLOSE);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, right: i32) -> RECT {
        RECT { left, top: 81, right, bottom: 118 }
    }

    /// Character Map at 125 % on Windows build 26300: where its title bar draws its buttons.
    fn charmap() -> ([RECT; 6], [u32; 6]) {
        let rects = [RECT { left: 18, top: 81, right: 582, bottom: 118 }, RECT::default(), rect(403, 463), rect(463, 522), RECT::default(), rect(522, 582)];
        // Maximize greyed out, the help button and the reserved slot not there.
        (rects, [0x100000, 0x8000, 0, 0x1, 0x8000, 0])
    }

    #[test]
    fn caption_press_rejects_the_previous_tab_even_with_a_ready_cover() {
        let before = Instant::now();
        let press = before + std::time::Duration::from_millis(750);
        let mut frames = CaptionFrames { cover: Some((42, before)), ..Default::default() };
        assert_eq!(frames.ready(), Some(42));
        frames.press = Some((42, press, true));
        assert_eq!(frames.ready(), None);
        assert!(!frames.current(42, before));
        assert!(frames.current(43, before));
        frames.cover = Some((42, press + std::time::Duration::from_millis(5)));
        assert_eq!(frames.ready(), Some(42));
    }

    #[test]
    fn untabbed_windows_accept_a_frame_from_just_before_the_press() {
        let before = Instant::now();
        let press = before + Duration::from_millis(600);
        let mut frames = CaptionFrames { cover: Some((7, before)), press: Some((7, press, false)) };
        assert!(frames.current(7, before));
        assert_eq!(frames.ready(), Some(7));
        assert!(!frames.current(7, press - UNTABBED_GRACE - Duration::from_millis(1)));
        frames.press = Some((7, press, true));
        assert!(!frames.current(7, before));
        assert!(tabbed("Chrome_WidgetWin_1") && tabbed("CabinetWClass"));
        assert!(!tabbed("rctrl_renwnd32") && !tabbed("OpusApp"));
    }

    #[test]
    fn custom_minimize_checks_the_adjacent_snap_button() {
        for (left, dpi) in [(1920, 96), (-2560, 144), (0, 192)] {
            let frame = RECT { left, top: -80, right: left + 1353, bottom: 776 };
            let at = |x: i32, y: i32| POINT {
                x: frame.right - (x * dpi + 48) / 96, y: frame.top + (y * dpi + 48) / 96,
            };
            assert_eq!(maximize_neighbor(frame, at(115, 17), dpi as u32), Some(at(69, 17)));
            for pt in [at(23, 17), at(69, 17), at(150, 17), at(115, 45)] {
                assert_eq!(maximize_neighbor(frame, pt, dpi as u32), None);
            }
        }
    }

    #[test]
    fn an_unnamed_minimize_button_is_the_third_one_whatever_their_width() {
        let on = |dip: i32, buttons| on_minimize(dips(dip, 120), buttons, 120);
        // BitChord: 45 DIP wide, the title bar right beside them (found at 138).
        for dip in [93, 110, 134] { assert!(on(dip, Some(138))); }
        for dip in [22, 67, 88] { assert!(!on(dip, Some(138))); }
        // Steam: 32 DIP wide, found at 98. Its maximize button is no minimize.
        for dip in [67, 78, 94] { assert!(on(dip, Some(98))); }
        for dip in [16, 48, 62, 110] { assert!(!on(dip, Some(98))); }
        // Discord: more buttons before the title bar.
        for dip in [92, 115, 136] { assert!(on(dip, None)); }
        for dip in [67, 86, 146] { assert!(!on(dip, None)); }
        // Two buttons only.
        assert!(!on(70, Some(78)));
        let frame = RECT { left: 614, top: 122, right: 2013, bottom: 1177 };
        let at = |x: i32, y: i32| POINT { x: frame.right - x, y: frame.top + y };
        assert!(minimize_reach(frame, at(98, 30), 120) && minimize_reach(frame, at(165, 20), 120));
        for pt in [at(55, 20), at(180, 20), at(137, 60), at(137, -5)] {
            assert!(!minimize_reach(frame, pt, 120));
        }
    }

    #[test]
    fn an_unnamed_button_is_known_once_it_has_minimized_its_window() {
        let (mut u, t0) = (Unnamed::default(), Instant::now());
        let at = |ms| t0 + Duration::from_millis(ms);
        let button = POINT { x: 137, y: 20 };
        assert!(!u.press(7, button, t0));
        // It did something else, and the window went later, some other way.
        u.minimized(7, at(1500));
        assert!(!u.press(7, button, at(2000)));
        u.minimized(8, at(2100));
        assert!(!u.press(7, button, at(3000)));
        u.minimized(7, at(3100));
        assert!(u.press(7, POINT { x: 125, y: 30 }, at(4000)));
        assert!(!u.press(7, POINT { x: 100, y: 20 }, at(4100)) && !u.press(8, button, at(4200)));
    }

    #[test]
    fn a_place_whose_click_leaves_the_window_up_is_no_longer_the_button() {
        let (mut u, t0) = (Unnamed::default(), Instant::now());
        let at = |ms| t0 + Duration::from_millis(ms);
        let place = POINT { x: 110, y: 20 };
        // Some other button, and Win+Down right after it.
        u.press(7, place, t0);
        u.minimized(7, at(500));
        assert!(u.press(7, place, at(2000)));
        assert!(!u.press(7, place, at(3000)));
        // One that does minimize it stays known.
        u.minimized(7, at(3010));
        assert!(u.press(7, place, at(4000)));
        u.minimized(7, at(4010));
        assert!(u.press(7, place, at(5000)));
    }

    #[test]
    #[ignore = "Requires a visible Electron window with custom caption buttons"]
    fn live_custom_caption() {
        let coord = |name| std::env::var(name).unwrap().parse::<i32>().unwrap();
        let pt = POINT { x: coord("DOCK_TEST_MIN_X"), y: coord("DOCK_TEST_MIN_Y") };
        unsafe {
            assert_eq!(hit_test(pt).0, Some(HTMINBUTTON));
            assert_eq!(hit_test(POINT { x: pt.x + 46, ..pt }).0, Some(HTMAXBUTTON));
            assert_ne!(hit_test(POINT { x: pt.x + 92, ..pt }).0, Some(HTMINBUTTON));
        }
    }

    #[test]
    fn the_drawn_minimize_button_counts_where_the_hit_test_says_title_bar() {
        let (rects, states) = charmap();
        // The hit test says title bar from 403 to 447; clicking there minimizes.
        assert_eq!(drawn_button(&rects, &states, POINT { x: 420, y: 100 }), Some(HTMINBUTTON));
        assert_eq!(drawn_button(&rects, &states, POINT { x: 462, y: 100 }), Some(HTMINBUTTON));
    }

    #[test]
    fn the_drawn_maximize_button_is_not_a_minimize() {
        let (rects, states) = charmap();
        // The hit test says minimize from 448 to 491; clicking at 470 doesn't minimize.
        assert_eq!(drawn_button(&rects, &states, POINT { x: 470, y: 100 }), Some(HTMAXBUTTON));
        assert_eq!(drawn_button(&rects, &states, POINT { x: 560, y: 100 }), Some(HTCLOSE));
    }

    #[test]
    fn elsewhere_or_without_boxes_the_hit_test_stands() {
        let (rects, states) = charmap();
        assert_eq!(drawn_button(&rects, &states, POINT { x: 200, y: 100 }), None);
        assert_eq!(drawn_button(&rects, &states, POINT { x: 420, y: 130 }), None);
        // An app that draws its own title bar (Electron, Store apps) says nothing.
        assert_eq!(drawn_button(&[RECT::default(); 6], &[0x8000; 6], POINT { x: 0, y: 0 }), None);
        assert_eq!(drawn_button(&[RECT::default(); 6], &[0; 6], POINT { x: 0, y: 0 }), None);
    }

    #[test]
    fn a_greyed_out_minimize_button_is_not_a_minimize() {
        let (rects, mut states) = charmap();
        states[2] = 0x1;
        assert_eq!(drawn_button(&rects, &states, POINT { x: 420, y: 100 }), Some(HTCAPTION));
    }
}

/// A Win+D the dock carries out itself: Windows never hears of the D, held down (repeats) or let
/// go, nor of a Win let go with nothing pressed in between (it would open Start).
#[derive(Default)]
struct Taken {
    /// When the D was last heard. A held key repeats well within `HELD_KEY`.
    d: Option<Instant>,
    win: bool,
}

const HELD_KEY: Duration = Duration::from_millis(1200);

impl Taken {
    fn take(&mut self, now: Instant) {
        *self = Taken { d: Some(now), win: true };
    }

    /// Is this D press or release part of the one taken?
    fn d_event(&mut self, down: bool, now: Instant) -> bool {
        let ours = self.d.is_some_and(|at| now.duration_since(at) < HELD_KEY);
        self.d = (down && ours).then_some(now);
        ours
    }

    /// Is this the release of the Win key held for it?
    fn win_event(&mut self, down: bool) -> bool {
        std::mem::take(&mut self.win) && !down
    }
}

#[test]
fn a_taken_show_desktop_press_is_hidden_from_windows_to_the_end() {
    let (mut taken, t0) = (Taken::default(), Instant::now());
    let at = |ms| t0 + Duration::from_millis(ms);
    assert!(!taken.d_event(true, t0) && !taken.win_event(false));
    taken.take(t0);
    assert!(taken.d_event(true, at(500)) && taken.d_event(true, at(530)));
    assert!(taken.d_event(false, at(560)));
    // The next press is a new one, and only the Win key's release is still to come.
    assert!(!taken.d_event(true, at(700)));
    assert!(taken.win_event(false) && !taken.win_event(false));
    // A release that was never heard doesn't eat a letter typed later.
    taken.take(t0);
    assert!(!taken.d_event(true, at(1300)));
    assert!(!taken.win_event(true) && !taken.win_event(false));
}

thread_local! {
    static TAKEN: std::cell::RefCell<Taken> = std::cell::RefCell::default();
}

/// Win+M (minimize all) and Win+Down (minimize) are about to minimize windows: Windows' own
/// animation keeps out of it, if the effect has a picture of the window in front to play.
///
/// Win+D the dock carries out itself: by the time anyone hears from Windows that a window goes or
/// comes back it has happened, too late to cover it. The dock takes the key, and asks Windows for
/// what it does once its covers are up (`minanim::show_desktop`).
unsafe extern "system" fn key_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        // The others watching the keyboard still hear of a key kept from Windows (the dock's own
        // Win key search would take Win+D for a tap of Win).
        let keep = || {
            CallNextHookEx(None, code, wp, lp);
            LRESULT(1)
        };
        if code >= 0 {
            let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let vk = (*(lp.0 as *const KBDLLHOOKSTRUCT)).vkCode;
            let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
            if vk == VK_D.0 as u32 && TAKEN.with_borrow_mut(|t| t.d_event(down, Instant::now())) {
                return keep();
            }
            if (vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32) && TAKEN.with_borrow_mut(|t| t.win_event(down)) {
                // An unassigned key before its release, as in `search::shortcut`.
                let key = |vk, flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: flags, ..Default::default() } } };
                let sequence = [key(0xe8, KEYBD_EVENT_FLAGS(0)), key(0xe8, KEYEVENTF_KEYUP),
                    key(vk as u16, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)];
                if SendInput(&sequence, std::mem::size_of::<INPUT>() as i32) == 3 {
                    return keep();
                }
            }
            let win = held(VK_LWIN) || held(VK_RWIN);
            // The first press (it's not held yet): a D may follow.
            if down && !win && (vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32) && crate::minanim::enabled() {
                crate::show_desktop_soon();
            }
            if down && win && [VK_D, VK_M, VK_DOWN].iter().any(|k| k.0 as u32 == vk) {
                // With Ctrl it's a new virtual desktop.
                let desktop = vk == VK_D.0 as u32 && ![VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().any(held);
                if desktop && crate::minanim::enabled() && crate::show_desktop() {
                    TAKEN.with_borrow_mut(|t| t.take(Instant::now()));
                    return keep();
                }
                if crate::snapshot::can_play(GetForegroundWindow()) {
                    crate::minanim::quiet_windows_animation();
                } else {
                    crate::minanim::let_windows_animate();
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// The window `h` is about to minimize: show the cover waiting over it, on the effect window
/// `lamp`.
fn preshow(h: isize, lamp: isize) {
    unsafe {
        let lamp = HWND(lamp as *mut _);
        let _ = SetLayeredWindowAttributes(lamp, COLORREF(0), 255, LWA_ALPHA);
        // The dock's thread takes it from here (and hides the cover again if the window doesn't
        // go after all).
        let _ = PostMessageW(lamp, WM_APP_LAMP_PRESHOWN, WPARAM(h as usize), LPARAM(0));
    }
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            let m = wp.0 as u32;
            if m == WM_LBUTTONDOWN || m == WM_LBUTTONUP {
                let pt = (*(lp.0 as *const MSLLHOOKSTRUCT)).pt;
                if m == WM_LBUTTONDOWN {
                    if let Ok(mut d) = DOWN.try_lock() {
                        *d = None;
                    }
                    if let Ok(mut u) = EARLY_UP.try_lock() {
                        *u = None;
                    }
                    if let Ok(a) = ASK.try_lock() {
                        if let Some(tx) = a.as_ref() {
                            let _ = tx.send((Instant::now(), pt));
                        }
                    }
                } else {
                    if DESKTOP_PRESS.swap(false, Ordering::AcqRel) {
                        crate::desktop_released();
                    }
                    let down = DOWN.try_lock().ok().and_then(|mut d| d.take());
                    match down {
                        Some((h, at, when)) => {
                            let lamp = LAMP_HWND.load(Ordering::Relaxed);
                            // Let go on the button it was pressed on: the window is about to minimize.
                            if ready_target() == Some(h) && lamp != 0 && (pt.x - at.x).abs() <= SLOP && (pt.y - at.y).abs() <= SLOP && when.elapsed().as_secs() < 5 {
                                preshow(h, lamp);
                            }
                        }
                        // The press is still being looked at (or wasn't on a minimize button):
                        // the look decides when it's done.
                        None => {
                            if let Ok(mut u) = EARLY_UP.try_lock() {
                                *u = Some((pt, Instant::now()));
                            }
                        }
                    }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}
