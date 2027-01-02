//! Not Another Dock: a lightweight dock for Windows.
//!
//! Design for efficiency: the dock does nothing until something happens. Window changes arrive
//! as system events, config changes as file-system notifications, and all animation runs on
//! the system compositor's own thread (the same engine WinUI uses), so idle CPU stays at zero.
//!
//! Structure: one hidden "controller" window receives system-wide notifications (settings file
//! changed, displays changed, apps opened/closed) and fans them out to the dock windows, one per
//! display the user chose. All docks share a single graphics engine.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod a11y;
mod access;
mod apps;
mod artwork;
mod pin_cleanup;
mod audio;
mod barmark;
mod barmatch;
mod bevel;
mod cards;
mod config;
mod diagnostics;
mod dock;
mod days;
mod dynamic;
mod desktop_icons;
mod genie;
mod gfx;
mod health;
mod install;
mod install_ui;
mod update;
mod preview;
mod minanim;
mod popups;
mod premin;
mod media;
mod net;
mod menu;
mod jumplist;
mod jxl;
mod tiles;
mod boxed;
mod calendar;
mod effects;
mod liquid;
mod lang;
mod material;
mod language;
mod lens;
mod rim;
mod mica;
mod wallpapers;
mod widgets;
mod frames;
mod notes;
mod ghost;
mod overflow;
mod panel_brightness;
mod quick;
mod recent;
mod morph;
mod motion;
mod power;
mod trayicon;
mod search;
mod settings;
mod slab;
mod filedrop;
mod folders;
mod setup;
mod status;
mod tray;
mod traymenu;
mod snapshot;
mod startup;
mod symbols;
mod taskbar;
mod textedit;
mod topbar;

use dock::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 1;
const WM_APP_REFRESH_APPS: u32 = WM_APP + 30;
/// The keyboard language may have changed.
const WM_APP_KEYBOARD: u32 = WM_APP + 31;
/// Another copy was started with --settings: open the settings window.
const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 20;
/// Open the setup screen (first run, Settings' "Run setup again", or --setup from another copy).
const WM_APP_OPEN_SETUP: u32 = WM_APP + 21;
/// A picture of the window in front, taken on another thread, is ready.
const WM_APP_SNAP_READY: u32 = WM_APP + 22;
const WM_MOUSELEAVE: u32 = 0x02A3;

/// "Restart Not Another Dock" was picked: on the way out, start a fresh copy.
pub static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Asked to make way for another copy (an update or an installer), or to be uninstalled.
static REPLACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A smart-hide check is already scheduled (so window moves don't keep postponing it).
static SMART_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Broadcast when Explorer (and so the taskbar) restarts.
static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Windows' message for its shell: among others, that the keyboard language changed.
static SHELL_HOOK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    /// A widget frame that came while its dock was busy, per dock window: sent again shortly.
    static FRAME_RETRY: RefCell<std::collections::HashMap<isize, usize>> = RefCell::new(Default::default());
    static DOCKS: RefCell<Vec<Dock>> = const { RefCell::new(Vec::new()) };
    static ENGINE: RefCell<Option<Rc<gfx::Engine>>> = const { RefCell::new(None) };
}

/// Makes the next panel that isn't there yet, unseen: at the first click on it, making its window,
/// fonts and pictures would hold up its opening. True while there are more to make.
fn make_ready() -> bool {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let Some(engine) = ENGINE.with(|e| e.borrow().clone()) else { return false };
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut mi) }.as_bool() {
        return false;
    }
    // Somewhere they could open from: the middle of the main screen's bottom edge.
    let (r, middle) = (mi.rcMonitor, (mi.rcMonitor.left + mi.rcMonitor.right) / 2);
    let zone = RECT { left: middle - 50, top: r.bottom - 60, right: middle + 50, bottom: r.bottom };
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    match next {
        0 => menu::warm(&engine, zone),
        1 => calendar::warm(&engine, zone),
        2 => quick::warm(&engine, zone),
        _ => return false,
    }
    true
}

/// Runs `f` on the dock that owns `hwnd`. Returns false if re-entered (e.g. while a menu is open).
fn with_dock(hwnd: HWND, f: impl FnOnce(&mut Dock)) -> bool {
    DOCKS.with(|d| match d.try_borrow_mut() {
        Ok(mut docks) => match docks.iter_mut().find(|d| d.hwnd == hwnd) {
            Some(dock) => {
                f(dock);
                true
            }
            None => false,
        },
        Err(_) => false,
    })
}

/// For a one-shot timer: while the docks are busy (a menu open on another display), it goes off
/// again shortly instead of being lost.
fn with_dock_or_later(hwnd: HWND, timer: usize, f: impl FnOnce(&mut Dock)) -> bool {
    if DOCKS.with(|d| d.try_borrow_mut().is_err()) {
        unsafe { SetTimer(hwnd, timer, 150, None) };
        return true;
    }
    with_dock(hwnd, f)
}

fn for_each_dock(mut f: impl FnMut(&mut Dock)) {
    DOCKS.with(|d| {
        if let Ok(mut docks) = d.try_borrow_mut() {
            docks.iter_mut().for_each(&mut f);
        }
    });
}

pub fn apply_settings_soon() {
    let hwnd = controller();
    if !hwnd.is_invalid() { unsafe { SetTimer(hwnd, TIMER_SETTINGS, 1, None); } }
}

pub fn request_theme_refresh() {
    let hwnd = controller();
    if !hwnd.is_invalid() { unsafe { SetTimer(hwnd, TIMER_THEME, 20, None); } }
}

fn controller() -> HWND {
    HWND(CONTROLLER_HWND.load(Ordering::Relaxed) as *mut _)
}

/// Another keyboard language was chosen, or another app came to the front (each may have its own):
/// shows it once the app has taken it.
pub fn keyboard_changed() {
    let c = controller();
    if !c.is_invalid() {
        // (Also called from other threads, which can't set a timer here.)
        let _ = unsafe { PostMessageW(c, WM_APP_KEYBOARD, WPARAM(0), LPARAM(0)) };
    }
}

/// Has the docks look again at which apps are open soon (Not Another Dock's own windows, like
/// Settings, don't raise the window events that usually do it).
pub fn refresh_soon() {
    let c = controller();
    if !c.is_invalid() {
        unsafe {
            let _ = PostMessageW(c, WM_APP_REFRESH_APPS, WPARAM(0), LPARAM(0));
        }
    }
}

/// Posted to the controller by the minimize-button watcher (from its own thread): the minimize
/// button of the window in WPARAM is held down, and no cover is waiting over it.
pub const WM_APP_PREMIN_PRESSED: u32 = WM_APP + 23;
/// Posted to the controller when the mouse is let go after a press on the desktop's icons.
pub const WM_APP_DESKTOP_RELEASED: u32 = WM_APP + 118;
/// Win+D, to be carried out by the dock (see `premin`).
const WM_APP_SHOW_DESKTOP: u32 = WM_APP + 119;
/// Sent to the controller window: a click on Not Another Dock's own tray icon.
const WM_APP_OWN_TRAY: u32 = WM_APP + 24;
/// Posted to the controller window: open the dock's menu for a click on that icon.
const WM_APP_TRAY_MENU: u32 = WM_APP + 25;
/// Controller timer: put Not Another Dock's own tray icon next to the clock, the first time.
const TIMER_OWN_TRAY: usize = 40;
/// Controller timer: look over the dock's drawing every few seconds (see `health`).
const TIMER_HEALTH: usize = 41;
const HEALTH_EVERY_MS: u32 = 5000;
/// Controller timer: restart to put the drawing right, a moment after trouble was seen.
const TIMER_REPAIR: usize = 42;
/// Online updates: time to ask GitHub, or to switch to a downloaded update (see `update`).
const TIMER_UPDATE: usize = 43;
/// Controller timer: widgets changed while a menu held the docks; tell them once it lets go.
const TIMER_MEDIA: usize = 44;
/// Controller timer: the wallpaper changed (a slideshow, say): only Mica's picture follows it.
const TIMER_WALLPAPER: usize = 45;
/// Controller timer: Windows' colours changed (the accent follows the wallpaper, say): the docks
/// are drawn again only if their look uses what changed.
const TIMER_THEME: usize = 46;
// A file-watcher notification must not postpone a local edit by 250 ms.
const TIMER_SETTINGS: usize = 47;
/// Controller timer: a desktop icon drop arrived while the docks were busy (a menu open).
const TIMER_DESKTOP_RELEASED: usize = 48;
/// Win+D was pressed while windows were still on their way.
const TIMER_SHOW_DESKTOP: usize = 49;
const TIMER_WORK_AREA: usize = 50;
/// The keyboard language may have changed: look at it again.
const TIMER_KEYBOARD: usize = 51;
/// Win+Space went through Windows' language list. (Windows sends this, though it isn't among the
/// documented ones, and leaves out `HSHELL_LANGUAGE`; the status area's own second hand catches
/// whatever neither of them tells.)
const HSHELL_INPUT_SWITCH: u32 = 56;
/// Looks at the keyboard language still to come after the next one.
static KEYBOARD_LOOKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The tray icons changed while a menu was open.
const TIMER_TRAY: usize = 60;
/// The panels are made ready one by one, a moment after the start (see [`make_ready`]).
const TIMER_READY: usize = 63;
/// Controller timer: is it time for another wallpaper? (Only does anything with that switched on.)
const TIMER_WALLPAPERS_DAILY: usize = 64;
/// The next time a changing wallpaper has another picture to show.
const TIMER_WALLPAPERS_SCENE: usize = 65;
const WM_APP_SCENE: u32 = WM_APP + 121;
/// Health checks in a row that found a dock hidden by Windows.
static CLOAKED_CHECKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// The dock window seen hidden by Windows on the last health check (0: none).
static CLOAKED_DOCK: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// The restart waiting on `TIMER_REPAIR` is for a dock hidden by Windows: called off if it shows again.
static REPAIR_FOR_CLOAK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The taskbar was shown because no dock worked (see `keep_a_dock`).
static TASKBAR_LENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many times we've waited for Windows to list our own tray icon.
static OWN_TRAY_TRIES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The minimize button of `hwnd` was just pressed (see `WM_APP_PREMIN_PRESSED`).
/// The mouse was let go after pressing on the desktop's icons (any thread; see `premin`).
pub fn desktop_released() {
    unsafe {
        let _ = PostMessageW(controller(), WM_APP_DESKTOP_RELEASED, WPARAM(0), LPARAM(0));
    }
}

/// Win+D was pressed. False if the docks can't see to it.
pub fn show_desktop() -> bool {
    let c = controller();
    unsafe { !IsHungAppWindow(c).as_bool() && PostMessageW(c, WM_APP_SHOW_DESKTOP, WPARAM(0), LPARAM(0)).is_ok() }
}

/// The Win key went down: it may become Win+D.
pub fn show_desktop_soon() {
    unsafe {
        let _ = PostMessageW(controller(), WM_APP_SHOW_DESKTOP, WPARAM(1), LPARAM(0));
    }
}

pub fn premin_pressed(hwnd: HWND, press: u32) {
    unsafe {
        let _ = PostMessageW(controller(), WM_APP_PREMIN_PRESSED, WPARAM(hwnd.0 as usize), LPARAM(press as isize));
    }
}

/// How soon after a window comes back from being minimized its picture is taken.
const BACK_SNAP_MS: u32 = 250;
thread_local! {
    /// When a window last came back from being minimized.
    static LAST_BACK: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn just_back() -> bool {
    LAST_BACK.with(|b| b.get()).is_some_and(|t| t.elapsed().as_millis() < 600)
}

/// Takes a picture of the window in front soon (see TIMER_SNAP), instead of at the next round.
pub fn snap_soon() {
    unsafe {
        SetTimer(controller(), TIMER_SNAP, 30, None);
    }
}

fn foreground_snapshot_target(fg: HWND, monitor: RECT) -> bool {
    // The desktop and taskbars have no minimize target. Capturing them also
    // displaces the last real window from the full-resolution preview cache.
    if fg.is_invalid() || apps::is_desktop(fg) {
        return false;
    }
    unsafe {
        !IsIconic(fg).as_bool() && (IsZoomed(fg).as_bool() || !apps::foreground_is_fullscreen(monitor))
    }
}

#[test]
fn desktop_never_needs_a_minimize_snapshot() {
    assert!(!foreground_snapshot_target(unsafe { GetDesktopWindow() }, RECT::default()));
    assert!(!foreground_snapshot_target(HWND::default(), RECT::default()));
}

pub fn request_window_snapshot(hwnd: HWND) {
    snapshot::capture_soon(hwnd, controller(), WM_APP_SNAP_READY, snapshot::Purpose::Preview);
}

/// The icon of `hwnd`, the window in front, is being clicked (see `snapshot::before_click`).
pub fn snapshot_before_click(hwnd: HWND) {
    snapshot::before_click(hwnd, controller(), WM_APP_SNAP_READY);
}

/// The dock is about to minimize `hwnd`: its picture as it is right now, for the effect and the
/// previews (waiting a moment for it; a window that doesn't answer keeps its older picture).
pub fn snapshot_before_minimize(hwnd: HWND) {
    snapshot::capture_before_minimize(hwnd, controller(), WM_APP_SNAP_READY, std::time::Duration::from_millis(250));
}

/// Pictures of `windows` as they are now, of those that give one soon enough (see
/// `snapshot::capture_now`).
pub fn capture_windows_now(windows: &[HWND]) -> Vec<(HWND, std::sync::Arc<snapshot::Snap>)> {
    snapshot::capture_now(windows, controller(), WM_APP_SNAP_READY, std::time::Duration::from_millis(150))
}

/// Opens the setup screen once the current message is handled (from Settings).
pub fn open_setup() {
    unsafe {
        let _ = PostMessageW(controller(), WM_APP_OPEN_SETUP, WPARAM(0), LPARAM(0));
    }
}

fn lparam_point(lp: LPARAM) -> (f32, f32) {
    let x = (lp.0 & 0xFFFF) as u16 as i16 as f32;
    let y = ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
    (x, y)
}

#[test]
fn status_timer_survives_another_docks_menu() {
    unsafe {
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE::default(), w!("STATIC"), w!(""), WINDOW_STYLE::default(),
            0, 0, 0, 0, HWND_MESSAGE, None, None, None).unwrap();
        assert_ne!(SetTimer(hwnd, TIMER_STATUS, 1000, None), 0);
        DOCKS.with(|docks| {
            let _menu = docks.borrow_mut();
            dock_wndproc(hwnd, WM_TIMER, WPARAM(TIMER_STATUS), LPARAM(0));
        });
        let pending = KillTimer(hwnd, TIMER_STATUS);
        DestroyWindow(hwnd).unwrap();
        assert!(pending.is_ok(), "a busy dock must not lose its next clock tick");
    }
}

/// Messages for a dock window: mouse input and that dock's own timers.
extern "system" fn dock_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = a11y::message(hwnd, &dock::KEYBOARD, msg, wp, lp) {
        return done;
    }
    // Only the side islands receive mouse events while search owns the app strip.
    if search::replaced(hwnd) {
        match msg {
            WM_MOUSEACTIVATE => {
                search::dismiss();
                return LRESULT(MA_NOACTIVATE as isize);
            }
            WM_MOUSEMOVE => return LRESULT(0),
            _ => {}
        }
    }
    let handled = match msg {
        WM_MOUSEMOVE => {
            let (x, y) = lparam_point(lp);
            with_dock(hwnd, |d| d.on_mouse_move(x, y))
        }
        // On a widget's edge: the left-right arrows (drag to make it wider or narrower).
        WM_SETCURSOR if crate::dock::grip_cursor() && (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            unsafe {
                if let Ok(c) = LoadCursorW(None, if crate::dock::vertical_grip() { IDC_SIZENS } else { IDC_SIZEWE }) {
                    SetCursor(c);
                }
            }
            return LRESULT(1);
        }
        WM_MOUSELEAVE => {
            // Busy (a menu open, an app starting): check again shortly rather than lose it.
            if !with_dock(hwnd, |d| d.on_mouse_leave()) {
                unsafe {
                    SetTimer(hwnd, crate::dock::TIMER_LEAVE, 50, None);
                }
            }
            true
        }
        calendar::desktop::WM_APP_VISIT => {
            with_dock(hwnd, |d| d.visit(wp.0, lp.0));
            true
        }
        crate::dock::WM_APP_WIDGET_FRAME => {
            // Busy (a menu open): this frame keeps the animation going, so it's sent again
            // shortly rather than lost (the frame clock waits for it).
            if !with_dock(hwnd, |d| d.on_flow_frame(wp.0)) {
                FRAME_RETRY.with(|r| r.borrow_mut().insert(hwnd.0 as isize, wp.0));
                unsafe {
                    SetTimer(hwnd, crate::dock::TIMER_FRAME_RETRY, 30, None);
                }
            }
            true
        }
        crate::dock::WM_APP_DROP_LEAVE => {
            if !with_dock(hwnd, |d| d.drop_leave()) {
                unsafe {
                    SetTimer(hwnd, crate::dock::TIMER_DROP_LEAVE, 50, None);
                }
            }
            true
        }
        crate::dock::WM_APP_COME => {
            with_dock(hwnd, |d| d.come_for(wp.0 as u32));
            true
        }
        // Files were recycled or the bin emptied: its picture changes at once (the timer would
        // see it soon too).
        crate::dock::WM_APP_BIN => {
            with_dock(hwnd, |d| d.bin_updated());
            true
        }
        crate::liquid::WM_APP_LIQUID => {
            // The pop-ups' copies first: the dock may be busy (a menu of its own is open).
            crate::liquid::on_message(hwnd);
            with_dock(hwnd, |d| d.on_liquid_frame())
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lp);
            with_dock(hwnd, |d| d.on_left_down(x, y))
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_point(lp);
            with_dock(hwnd, |d| d.on_left_up(x, y))
        }
        WM_CAPTURECHANGED => with_dock(hwnd, |d| d.cancel_drag()),
        WM_MBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = lparam_point(lp);
            with_dock(hwnd, |d| d.on_click(x, y, msg))
        }
        WM_MOUSEWHEEL => {
            // Wheel messages carry screen coordinates.
            let mut pt = POINT { x: (lp.0 & 0xFFFF) as u16 as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as i32 };
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            }
            let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16;
            with_dock(hwnd, |d| d.on_wheel(pt.x as f32, pt.y as f32, delta))
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER => {
            let id = wp.0;
            if id != TIMER_REGION {
                unsafe {
                    let _ = KillTimer(hwnd, id);
                }
            }
            match id {
                TIMER_LIVELY => with_dock_or_later(hwnd, id, |d| d.on_lively()),
                TIMER_FADED => {
                    // (Busy: the timer comes again.)
                    with_dock(hwnd, |d| d.on_faded());
                    true
                }
                TIMER_VISIBILITY => {
                    if !with_dock(hwnd, |d| d.recheck_visibility()) {
                        unsafe { SetTimer(hwnd, id, 150, None); }
                    }
                    true
                }
                TIMER_REFRESH | crate::dock::TIMER_ART => with_dock_or_later(hwnd, id, |d| d.refresh()),
                crate::dock::TIMER_DESKTOP_ICONS => {
                    // (Busy, a menu open: try again shortly.)
                    if !with_dock(hwnd, |d| d.make_room_on_desktop()) {
                        unsafe { SetTimer(hwnd, id, 500, None); }
                    }
                    true
                }
                TIMER_REGION => with_dock(hwnd, |d| d.on_region_timer()),
                crate::dock::TIMER_BOUNCE => {
                    if !with_dock(hwnd, |d| d.on_bounce_timer()) {
                        unsafe { SetTimer(hwnd, id, 32, None); }
                    }
                    true
                }
                TIMER_AUTOHIDE => with_dock_or_later(hwnd, id, |d| d.tuck()),
                crate::dock::TIMER_GONE => with_dock_or_later(hwnd, id, |d| d.on_gone_timer()),
                crate::dock::TIMER_DWELL => with_dock_or_later(hwnd, id, |d| d.on_dwell_timer()),
                TIMER_PREVIEW => with_dock_or_later(hwnd, id, |d| d.on_preview_timer()),
                TIMER_PREVIEW_HIDE => with_dock_or_later(hwnd, id, |d| d.on_preview_hide_timer()),
                TIMER_STATUS => {
                    // A menu on another monitor borrows all docks, but only ticks its own clock.
                    if !with_dock(hwnd, Dock::on_status_timer) {
                        unsafe { SetTimer(hwnd, id, 150, None); }
                    }
                    true
                }
                TIMER_TIP => with_dock_or_later(hwnd, id, |d| d.on_tip_timer()),
                crate::dock::TIMER_FRAME_RETRY => {
                    if let Some(generation) = FRAME_RETRY.with(|r| r.borrow_mut().remove(&(hwnd.0 as isize))) {
                        unsafe {
                            let _ = PostMessageW(hwnd, crate::dock::WM_APP_WIDGET_FRAME, WPARAM(generation), LPARAM(0));
                        }
                    }
                    true
                }
                crate::dock::TIMER_DROP_LEAVE => {
                    unsafe {
                        let _ = PostMessageW(hwnd, crate::dock::WM_APP_DROP_LEAVE, WPARAM(0), LPARAM(0));
                    }
                    true
                }
                TIMER_BIN => {
                    // (Busy, a menu open: look again shortly.)
                    if !with_dock(hwnd, |d| d.check_bin()) {
                        unsafe {
                            SetTimer(hwnd, id, 500, None);
                        }
                    }
                    true
                }
                // While the dock is busy (its menu open), these must not be lost: try again shortly.
                crate::dock::TIMER_LEAVE => {
                    // (Still busy: the next try.)
                    if !with_dock(hwnd, |d| d.on_leave_timer()) {
                        unsafe {
                            SetTimer(hwnd, id, 50, None);
                        }
                    }
                    true
                }
                TIMER_REVEAL | TIMER_STOW => {
                    let done = with_dock(hwnd, |d| if id == TIMER_REVEAL { d.finish_reveal() } else { d.on_stow_timer() });
                    if !done && DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                        unsafe {
                            SetTimer(hwnd, id, 16, None);
                        }
                    }
                    true
                }
                _ => false,
            }
        }
        WM_DPICHANGED => unsafe {
            SetTimer(controller(), TIMER_REBUILD, 400, None);
            false
        },
        _ => false,
    };
    if handled && msg != WM_DPICHANGED {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Runs  on the dock whose preview popup is hwnd.
fn with_preview_dock(hwnd: HWND, f: impl FnOnce(&mut Dock)) -> bool {
    DOCKS.with(|d| match d.try_borrow_mut() {
        Ok(mut docks) => match docks.iter_mut().find(|d| d.preview.as_ref().is_some_and(|p| p.hwnd == hwnd)) {
            Some(dock) => {
                f(dock);
                true
            }
            None => false,
        },
        Err(_) => false,
    })
}

/// Messages for a window-preview popup.
extern "system" fn preview_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_MOUSEMOVE => {
            let (x, y) = lparam_point(lp);
            with_preview_dock(hwnd, |d| d.on_preview_mouse_move(x, y))
        }
        WM_MOUSELEAVE => with_preview_dock(hwnd, |d| d.on_preview_mouse_leave()),
        WM_LBUTTONUP => {
            let (x, y) = lparam_point(lp);
            with_preview_dock(hwnd, |d| d.on_preview_click(x, y))
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        preview::WM_APP_PREVIEW_FRAME => {
            // A nested message loop can borrow the dock while the only queued frame arrives.
            // Resume from elapsed time when the owner is available again.
            if !with_preview_dock(hwnd, |d| d.on_preview_frame(wp.0))
                && DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                unsafe { SetTimer(hwnd, preview::TIMER_RESUME_FADE, 30, None); }
            }
            true
        }
        WM_TIMER => with_preview_dock(hwnd, |d| d.on_preview_window_timer(wp.0)),
        _ => false,
    };
    if handled {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The minimize-effect window: shows the animation only; never takes the mouse or focus.
extern "system" fn lamp_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            minanim::for_window(hwnd, || minanim::on_timer(hwnd, wp.0));
            LRESULT(0)
        }
        minanim::WM_APP_LAMP_PRESHOWN => {
            minanim::on_preshown(hwnd);
            LRESULT(0)
        }
        minanim::WM_APP_LAMP_BUILD => {
            minanim::for_window(hwnd, minanim::on_build);
            LRESULT(0)
        }
        minanim::WM_APP_LAMP_COVERS_UP => {
            minanim::on_covers_up(hwnd);
            LRESULT(0)
        }
        minanim::WM_APP_LAMP_COMMITTED => {
            minanim::on_committed(hwnd, wp.0);
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Messages for the hidden controller window: things that concern every dock.
extern "system" fn controller_wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APP_REFRESH_APPS => {
            // A notification worker cannot install a timer on another thread's window.
            unsafe { SetTimer(hwnd, TIMER_REFRESH, 120, None); }
            LRESULT(0)
        }
        WM_APP_KEYBOARD => {
            unsafe { SetTimer(hwnd, TIMER_KEYBOARD, 60, None) };
            LRESULT(0)
        }
        a11y::WM_APP_TO_DOCK => {
            keyboard_to_dock();
            LRESULT(0)
        }
        search::TOGGLE | WM_HOTKEY if msg == search::TOGGLE || wp.0 == search::ID as usize => {
            search::toggle();
            return LRESULT(0);
        }
        WM_TIMER => {
            let id = wp.0;
            unsafe {
                let _ = KillTimer(hwnd, id);
            }
            let id = if id == TIMER_SETTINGS { TIMER_CONFIG } else { id };
            if matches!(id, TIMER_REFRESH | TIMER_CONFIG | TIMER_REBUILD | TIMER_WORK_AREA | TIMER_MEDIA | TIMER_WALLPAPER | TIMER_THEME | TIMER_KEYBOARD | TIMER_SMART | TIMER_TRAY) && DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                // The context menu pumps messages while borrowing the docks. Keep this
                // notification pending until the menu releases them.
                unsafe { SetTimer(hwnd, id, 150, None) };
                return LRESULT(0);
            }
            // Nor while an icon or widget is being dragged: the drop is worked out from the dock as
            // it was when the drag began (which app is at which place).
            // A drag whose button is no longer down is left over (its release went missing): it's
            // called off rather than holding reloads back for good.
            if matches!(id, TIMER_CONFIG | TIMER_REBUILD | TIMER_WORK_AREA) && !main_button_down() {
                for_each_dock(|d| {
                    if d.dragging() {
                        unsafe {
                            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                        }
                        d.cancel_drag();
                    }
                });
            }
            if matches!(id, TIMER_CONFIG | TIMER_REBUILD | TIMER_WORK_AREA | TIMER_THEME) && DOCKS.with(|d| d.try_borrow().is_ok_and(|docks| docks.iter().any(Dock::dragging))) {
                unsafe { SetTimer(hwnd, id, 150, None) };
                return LRESULT(0);
            }
            match id {
                TIMER_REFRESH => {
                    for_each_dock(|d| d.refresh());
                    topbar::look();
                    settings::icons_changed();
                }
                TIMER_KEYBOARD => {
                    let left = KEYBOARD_LOOKS.load(Ordering::Relaxed);
                    if left > 0 {
                        KEYBOARD_LOOKS.store(left - 1, Ordering::Relaxed);
                        unsafe { SetTimer(hwnd, TIMER_KEYBOARD, 60 << (4 - left.min(3)), None) };
                    }
                    status::forget();
                    for_each_dock(|d| d.keyboard_changed());
                    topbar::look();
                }
                TIMER_SHOW_DESKTOP => {
                    if ENGINE.with(|e| e.borrow().clone()).is_some_and(|engine| minanim::presses_due(&engine)) {
                        unsafe { SetTimer(hwnd, TIMER_SHOW_DESKTOP, 15, None); }
                    }
                }
                TIMER_DESKTOP_RELEASED => unsafe {
                    let _ = KillTimer(hwnd, TIMER_DESKTOP_RELEASED);
                    let _ = PostMessageW(hwnd, WM_APP_DESKTOP_RELEASED, WPARAM(0), LPARAM(0));
                },
                TIMER_MEDIA => unsafe {
                    let _ = KillTimer(hwnd, TIMER_MEDIA);
                    for_each_dock(|d| d.widgets_changed());
                    topbar::widgets_changed();
                    quick::media_changed();
                    calendar::refresh();
                },
                TIMER_CONFIG => {
                    if settings::preview_active() {
                        unsafe { SetTimer(hwnd, TIMER_CONFIG, 100, None); }
                        return LRESULT(0);
                    }
                    if config::busy() {
                        // Another program has the settings file open: read it once it's let go.
                        unsafe { SetTimer(hwnd, TIMER_CONFIG, 1000, None); }
                        return LRESULT(0);
                    }
                    let (cfg, text) = config::Config::load();
                    diagnostics::configured(&cfg);
                    if lang::choose(&cfg.behavior.language) {
                        language_changed();
                    }
                    if settings::set_panel_mode(cfg.glass_mode()) { request_theme_refresh(); }
                    snapshot::configure(&cfg);
                    media::keep_paused(cfg.widgets.now_playing_paused);
                    search::configure(hwnd, &cfg.search.shortcut);
                    if cfg.shows_tray() {
                        tray::start(hwnd, WM_APP_TRAY);
                    } else {
                        tray::stop();
                    }
                    for_each_dock(|d| d.apply_config(&cfg, &text));
                    sync_configured_docks(&cfg);
                    // An open notification center changes with it (its widgets' colour or glass).
                    calendar::refresh();
                    // Not while it stands in for a dock that doesn't work (see `keep_a_dock`).
                    let hide = cfg.behavior.hide_taskbar && !TASKBAR_LENT.load(Ordering::Relaxed);
                    if hide != taskbar::is_hidden() { taskbar::apply(hide); }
                    settings::config_changed();
                    setup::config_changed();
                    // OLED care may have been switched on (or off: one more tick puts it back).
                    unsafe {
                        SetTimer(hwnd, TIMER_OLED, 500, None);
                    }
                }
                TIMER_TASKBAR => {
                    taskbar::appeared(config::Config::load().0.behavior.hide_taskbar && !TASKBAR_LENT.load(Ordering::Relaxed));
                }
                TIMER_SNAP => unsafe {
                    let fg = GetForegroundWindow();
                    // Not for full-screen games and videos: reading their picture costs them frames.
                    let mut mi = windows::Win32::Graphics::Gdi::MONITORINFO { cbSize: std::mem::size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32, ..Default::default() };
                    let _ = windows::Win32::Graphics::Gdi::GetMonitorInfoW(windows::Win32::Graphics::Gdi::MonitorFromWindow(fg, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST), &mut mi);
                    // A maximized window is no game, even when it fills the screen (the taskbar is
                    // hidden, and browsers draw their own title bar): keep its picture fresh.
                    // Taken every time, even with nobody at the mouse or keyboard: a video or a
                    // progress bar changes by itself. An unchanged picture costs no redraw (the
                    // cover skips identical pixels).
                    if foreground_snapshot_target(fg, mi.rcMonitor) {
                        // With the fresh picture, the minimize cover waits ready over it.
                        // Taken on a thread of its own (see WM_APP_SNAP_READY).
                        snapshot::capture_soon(fg, hwnd, WM_APP_SNAP_READY, snapshot::Purpose::Foreground);
                    } else {
                        minanim::stand_down_all();
                    }
                    // With the magic lamp on, keep the picture fresh: a minimize then starts
                    // straight away instead of waiting on a slow read of the screen.
                    if minanim::enabled() {
                        // (Just back from being minimized, it may not have finished drawing.)
                        SetTimer(hwnd, TIMER_SNAP, if just_back() { 700 } else { 2000 }, None);
                    }
                },
                TIMER_OLED => unsafe {
                    // How long since the last mouse or keyboard input.
                    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
                    use windows::Win32::System::SystemInformation::GetTickCount;
                    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
                    let idle = if GetLastInputInfo(&mut li).as_bool() { GetTickCount().wrapping_sub(li.dwTime) } else { 0 };
                    // While a dock is busy (its menu is open), try again on the next tick: the
                    // docks couldn't be asked whether they still need it.
                    let mut needed = DOCKS.with(|d| d.try_borrow_mut().is_err());
                    let mut on = None;
                    for_each_dock(|d| {
                        d.oled_tick(idle);
                        needed |= d.oled_active();
                        on = Some(d.oled_care());
                    });
                    if let Some(on) = on {
                        needed |= topbar::oled_tick(on, idle);
                    }
                    // Only while a dock uses it (a settings change starts it again).
                    if needed {
                        SetTimer(hwnd, TIMER_OLED, 500, None);
                    }
                },
                TIMER_HEALTH => unsafe {
                    check_health();
                    notes::recount();
                    calendar::keep_ready();
                    diagnostics::tick(hwnd);
                    SetTimer(hwnd, TIMER_HEALTH, HEALTH_EVERY_MS, None);
                },
                TIMER_UPDATE if !cfg!(feature = "store") => unsafe {
                    update::tick();
                    SetTimer(hwnd, TIMER_UPDATE, update::tick_every_ms(), None);
                },
                TIMER_WALLPAPERS_DAILY => {
                    wallpapers::daily_look();
                    unsafe { SetTimer(hwnd, TIMER_WALLPAPERS_DAILY, 30 * 60 * 1000, None) };
                }
                TIMER_WALLPAPERS_SCENE => scene_look(hwnd),
                TIMER_READY => {
                    // (Not while a menu is open: it's asked again a little later.)
                    let busy = DOCKS.with(|d| d.try_borrow_mut().is_err()) || menu::is_open();
                    let more = busy || make_ready();
                    if more {
                        unsafe { SetTimer(hwnd, TIMER_READY, if busy { 1000 } else { 200 }, None) };
                    }
                }
                TIMER_REPAIR => unsafe {
                    if DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                        // A menu is open: once it closes.
                        SetTimer(hwnd, TIMER_REPAIR, 1000, None);
                    } else if REPAIR_FOR_CLOAK.swap(false, Ordering::Relaxed) && cloaked_dock().is_none() {
                        health::log("the dock is showing again: not restarting");
                        diagnostics::graphics_recovery(diagnostics::Recovery::Succeeded);
                    } else if health::may_repair() {
                        health::log("restarting to put the dock right");
                        diagnostics::graphics_recovery(diagnostics::Recovery::Restarting);
                        RESTART.store(true, Ordering::Relaxed);
                        PostQuitMessage(0);
                    }
                },
                TIMER_SYNC => sync_docks(),
                TIMER_REBUILD => {
                    sync_docks();
                    for_each_dock(|d| d.rebuild());
                }
                TIMER_WORK_AREA => {
                    sync_docks();
                    for_each_dock(|d| if !d.fits() { d.rebuild() });
                }
                TIMER_WALLPAPER => {
                    for_each_dock(|d| d.wallpaper_changed());
                    topbar::wallpaper_changed();
                    calendar::desktop::wallpaper_changed();
                }
                TIMER_THEME => {
                    scene_look(controller());
                    for_each_dock(|d| d.theme_changed());
                    quick::theme_changed();
                    calendar::theme_changed();
                    popups::theme_changed();
                    overflow::theme_changed();
                    menu::theme_changed();
                    search::theme_changed();
                    topbar::theme_changed();
                    settings::theme_changed();
                    setup::theme_changed();
                }
                TIMER_TRAY => for_each_dock(|d| d.redraw_status()),
                TIMER_SMART => {
                    SMART_PENDING.store(false, Ordering::Relaxed);
                    for_each_dock(|d| d.update_smart_hide());
                    topbar::look();
                }
                TIMER_OWN_TRAY => {
                    // Once Windows has listed the new icon, show it next to the clock (only the
                    // first time: after that it stays where you put it).
                    if tray::promote_own(trayicon::UID) {
                        config::write_if_changed(&config::config_dir().join("tray-icon-placed"), "");
                    } else if OWN_TRAY_TRIES.fetch_add(1, Ordering::Relaxed) < 20 {
                        unsafe {
                            SetTimer(hwnd, TIMER_OWN_TRAY, 1500, None);
                        }
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CONFIG_CHANGED => unsafe {
            SetTimer(hwnd, TIMER_CONFIG, 250, None);
            LRESULT(0)
        },
        WM_APP_TRAY => {
            overflow::refresh();
            if DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                // A menu holds the docks: they show the change once it lets go.
                unsafe { SetTimer(hwnd, TIMER_TRAY, 150, None) };
            }
            for_each_dock(|d| d.redraw_status());
            topbar::look();
            LRESULT(0)
        }
        WM_APP_OPEN_SETTINGS => {
            if let Some(engine) = ENGINE.with(|e| e.borrow().clone()) {
                settings::open_by_itself(&engine);
            }
            LRESULT(0)
        }
        WM_APP_OWN_TRAY => {
            if trayicon::clicked(lp) {
                // Posted: when the icon sits in the dock's own clock-and-tray area, this arrives
                // while the dock is still handling the click and can't open a menu yet.
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_TRAY_MENU, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_APP_TRAY_MENU => {
            // The dock's own menu, on the dock of the display the mouse is on.
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            DOCKS.with(|d| {
                if let Ok(mut docks) = d.try_borrow_mut() {
                    // No drag carries on under the menu (see `Dock::on_click`).
                    if docks.iter().any(Dock::dragging) {
                        unsafe {
                            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                        }
                        docks.iter_mut().for_each(Dock::cancel_drag);
                    }
                    let i = docks.iter().position(|d| d.on_display(pt)).unwrap_or(0);
                    if let Some(dock) = docks.get_mut(i) {
                        dock.tray_menu();
                    }
                }
            });
            LRESULT(0)
        }
        WM_ENDSESSION if wp.0 != 0 => {
            diagnostics::shutdown(diagnostics::End::Shutdown);
            // Signing out or shutting down (the power button can do it): Windows ends the dock
            // without its usual way out, so give the taskbar back now.
            taskbar::apply(false);
            LRESULT(0)
        }
        WM_APP_OPEN_SETUP => {
            if let Some(engine) = ENGINE.with(|e| e.borrow().clone()) {
                setup::open(&engine);
            }
            LRESULT(0)
        }
        WM_APP_SNAP_READY => {
            while let Some((w, purpose, got)) = snapshot::take_ready() {
                let foreground = unsafe { GetForegroundWindow() } == w;
                let up = !unsafe { IsIconic(w) }.as_bool();
                if let snapshot::Purpose::PreMinimize(press) = purpose {
                    if minanim::logging() {
                        minanim::log(&format!("minimize button: window capture kept {got}, still up {up}"));
                    }
                    if up && !got { minanim::capture_failed(w, press); }
                }
                let for_cover = up && (matches!(purpose, snapshot::Purpose::PreMinimize(_))
                    || (purpose == snapshot::Purpose::Foreground && foreground));
                if for_cover {
                    if let Some(engine) = ENGINE.with(|e| e.borrow().clone()).filter(|_| got) {
                        minanim::stand_by(&engine, w, None);
                    } else {
                        minanim::stand_down(w, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_DESKTOP_RELEASED => {
            // An icon may have been dropped behind a side dock: move it out right away (or as
            // soon as a menu holding the docks closes).
            if DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                unsafe { SetTimer(hwnd, TIMER_DESKTOP_RELEASED, 200, None); }
            } else {
                for_each_dock(|d| d.make_room_soon());
            }
            LRESULT(0)
        }
        WM_APP_SHOW_DESKTOP if wp.0 == 1 => {
            minanim::pictures_soon();
            LRESULT(0)
        }
        WM_APP_SHOW_DESKTOP => {
            if let Some(engine) = ENGINE.with(|e| e.borrow().clone()) {
                if minanim::show_desktop(&engine) {
                    unsafe { SetTimer(hwnd, TIMER_SHOW_DESKTOP, 15, None); }
                }
            }
            LRESULT(0)
        }
        WM_APP_PREMIN_PRESSED => {
            // Refresh even an existing cover: the active tab may have changed.
            let w = HWND(wp.0 as *mut _);
            let press = lp.0 as u32;
            if minanim::enabled() && unsafe { IsWindow(w).as_bool() && !IsIconic(w).as_bool() } {
                if minanim::logging() {
                    minanim::log(&format!("minimize button: Explorer {}, tabbed {}, cached {}, icon {}",
                        apps::class_name(w) == "CabinetWClass", premin::pressed_tabbed(w), snapshot::preview_dimensions(w).is_some(), dock::icon_spot(w).is_some()));
                }
                let engine = ENGINE.with(|e| e.borrow().clone());
                if let Some(engine) = engine
                    && let Some((_, dock)) = dock::restore_spot(w)
                    && let Some(frame) = snapshot::pressed_frame(w, dock) {
                    minanim::log("minimize button: screen copy ready");
                    if apps::is_dock_settings(w) { snapshot::keep_own_look(w, frame.clone()); }
                    minanim::stand_by(&engine, w, Some(frame));
                    // The screen copy is for the effect only. The preview needs a picture from
                    // now too, or it keeps the tab that was open before.
                    if premin::pressed_tabbed(w) { request_window_snapshot(w); }
                } else {
                    // Give the window-only capture a chance even on a first click with no preview.
                    minanim::log("minimize button: no screen copy at the press, asking the window for a picture");
                    if !snapshot::capture_soon(w, hwnd, WM_APP_SNAP_READY, snapshot::Purpose::PreMinimize(press)) {
                        minanim::log("minimize button: window capture unavailable");
                        minanim::capture_failed(w, press);
                    }
                }
            } else {
                minanim::log("minimize button: disabled or window already gone");
            }
            LRESULT(0)
        }
        diagnostics::WM_APP_DELIVERY => {
            settings::diagnostics_changed();
            LRESULT(0)
        }
        update::WM_APP_UPDATE => {
            // Settings shows where updates stand.
            settings::config_changed();
            LRESULT(0)
        }
        update::WM_APP_READY => LRESULT(isize::from(dock_works() == Some(true))),
        install::WM_APP_QUIT => unsafe {
            // A newer copy is being installed, or Not Another Dock uninstalled: end the usual way
            // (the taskbar comes back).
            REPLACED.store(true, Ordering::Relaxed);
            PostQuitMessage(0);
            LRESULT(0)
        },
        WM_APP_SCENE => {
            scene_look(hwnd);
            LRESULT(0)
        }
        // Woken from sleep, or the clock was changed: the right picture at once.
        WM_POWERBROADCAST | WM_TIMECHANGE => unsafe {
            scene_look(hwnd);
            // Back from sleep: the displays may not be what they were, and the bar along the
            // top may have to be made again.
            if msg == WM_POWERBROADCAST && (wp.0 as u32 == PBT_APMRESUMEAUTOMATIC || wp.0 as u32 == PBT_APMRESUMESUSPEND) {
                sync_soon();
                widgets::wake_readers();
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        },
        WM_APP_SYNC_DOCKS => {
            sync_docks();
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => unsafe {
            if msg == WM_DISPLAYCHANGE {
                quick::warm_brightness();
                wallpapers::screens_changed();
                scene_look(hwnd);
            }
            tiles::colours_changed();
            // "Text size", "Transparency effects" or a contrast theme.
            access::refresh();
            // A wallpaper slideshow sends these every few minutes (the new picture, then the
            // accent colour that follows it): drawing the whole dock again would flash it.
            let timer = match setting_change(msg, wp, lp) {
                SettingChange::Wallpaper => TIMER_WALLPAPER,
                SettingChange::Colours => TIMER_THEME,
                SettingChange::WorkArea => TIMER_WORK_AREA,
                SettingChange::Other => TIMER_REBUILD,
            };
            SetTimer(hwnd, timer, if timer == TIMER_THEME { 45 } else { 400 }, None);
            DefWindowProcW(hwnd, msg, wp, lp)
        },
        media::WM_APP_MEDIA => {
            // The song, or play/pause, changed (or the app playing it).
            if DOCKS.with(|d| d.try_borrow_mut().is_err()) {
                // A menu holds the docks: tell them once it lets go.
                unsafe { SetTimer(hwnd, TIMER_MEDIA, 150, None) };
            } else {
                for_each_dock(|d| d.widgets_changed());
                topbar::widgets_changed();
                quick::media_changed();
                calendar::refresh();
            }
            LRESULT(0)
        }
        startup::WM_APP_STARTUP_CHANGED => {
            // Starting with Windows was changed (or couldn't be): show how it is now.
            settings::config_changed();
            setup::config_changed();
            LRESULT(0)
        }
        // (The top bit only says the message came from a full-screen app.)
        _ if msg != 0 && msg == SHELL_HOOK.load(Ordering::Relaxed) => {
            if matches!(wp.0 as u32 & 0x7FFF, HSHELL_LANGUAGE | HSHELL_INPUT_SWITCH) {
                // The app may take a moment to follow: a few looks, further and further apart.
                KEYBOARD_LOOKS.store(3, Ordering::Relaxed);
                keyboard_changed();
            }
            LRESULT(0)
        }
        _ if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) => unsafe {
            for_each_dock(|d| d.reservation.release());
            SetTimer(hwnd, TIMER_REBUILD, 700, None);
            // Explorer restarted and brought a fresh taskbar: hide it again once it's settled.
            SetTimer(hwnd, TIMER_TASKBAR, 500, None);
            // And put Not Another Dock's own icon back in its tray.
            trayicon::add(hwnd, WM_APP_OWN_TRAY);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Puts a changing wallpaper's picture of the moment up, and sets the timer for the next one.
fn scene_look(hwnd: HWND) {
    unsafe {
        match wallpapers::scene_look(hwnd, WM_APP_SCENE) {
            Some(ms) => {
                SetTimer(hwnd, TIMER_WALLPAPERS_SCENE, ms, None);
            }
            None => {
                let _ = KillTimer(hwnd, TIMER_WALLPAPERS_SCENE);
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum SettingChange {
    /// A new desktop picture.
    Wallpaper,
    /// Light or dark mode, or the accent colour.
    Colours,
    /// The room windows have (also when the dock's own top bar comes or goes): only docks it
    /// moves are built again.
    WorkArea,
    /// Anything else (displays, scaling...): the docks are built again.
    Other,
}

fn setting_change(msg: u32, wp: WPARAM, lp: LPARAM) -> SettingChange {
    if msg == WM_DWMCOLORIZATIONCOLORCHANGED || msg == WM_THEMECHANGED {
        return SettingChange::Colours;
    }
    if msg != WM_SETTINGCHANGE {
        return SettingChange::Other;
    }
    if wp.0 == SPI_SETDESKWALLPAPER.0 as usize {
        return SettingChange::Wallpaper;
    }
    if wp.0 == SPI_SETWORKAREA.0 as usize {
        return SettingChange::WorkArea;
    }
    let topic = if lp.0 == 0 { String::new() } else { unsafe { PCWSTR(lp.0 as *const u16).to_string().unwrap_or_default() } };
    if wp.0 == 0 && topic == "ImmersiveColorSet" { SettingChange::Colours } else { SettingChange::Other }
}

const CLOAK_TROUBLE: &str = "the dock window stayed hidden by Windows";

/// The dock window (on any display) that Windows is hiding although it should show, if any.
/// `None` too while the docks are busy (a menu open).
fn cloaked_dock() -> Option<isize> {
    DOCKS.with(|d| d.try_borrow().ok().and_then(|docks| docks.iter().find(|d| d.cloaked()).map(|d| d.hwnd.0 as isize)))
}

/// Looks for signs that Windows broke the dock's drawing (see `health`), and if there are,
/// restarts the dock a moment later.
fn check_health() {
    if let Some(e) = ENGINE.with(|e| e.borrow().as_ref().and_then(|e| e.lost())) {
        diagnostics::graphics_error(e.code().0 as u32);
        health::want_repair(&format!("graphics device lost ({:#010x})", e.code().0 as u32));
    }
    if let Some(e) = liquid::lost() {
        diagnostics::graphics_error(e.code().0 as u32);
        health::want_repair(&format!("liquid glass graphics device lost ({:#010x})", e.code().0 as u32));
    }
    // (Pop-ups dress themselves afresh as they open.)
    if DOCKS.with(|d| d.try_borrow().is_ok()) && bevel::gave_up() {
        for_each_dock(|d| d.rebuild());
        topbar::theme_changed();
    }
    if health::dwm_restarted() {
        health::want_repair("the desktop compositor (DWM) restarted");
    }
    // The same dock window hidden by Windows on three looks in a row (not just a moment, as in
    // Task View).
    if DOCKS.with(|d| d.try_borrow().is_ok()) {
        let now = cloaked_dock().unwrap_or(0);
        let before = CLOAKED_DOCK.swap(now, Ordering::Relaxed);
        let n = if now != 0 && now == before { CLOAKED_CHECKS.fetch_add(1, Ordering::Relaxed) + 1 } else { 0 };
        if n == 0 {
            CLOAKED_CHECKS.store(0, Ordering::Relaxed);
        }
        if n >= 2 {
            CLOAKED_CHECKS.store(0, Ordering::Relaxed);
            health::want_repair(CLOAK_TROUBLE);
        }
    }
    // Liquid glass whose screen copy couldn't start again (Windows refused it for a moment):
    // try again.
    for_each_dock(|d| d.check_capture());
    keep_a_dock();
    if let Some(reason) = health::take_wanted() {
        REPAIR_FOR_CLOAK.store(reason == CLOAK_TROUBLE, Ordering::Relaxed);
        // A moment to let Windows settle (a driver or the compositor coming back).
        unsafe {
            SetTimer(controller(), TIMER_REPAIR, 3000, None);
        }
    }
}

/// No dock works (its window couldn't draw, say, while Windows was recovering): give the
/// taskbar back meanwhile, and try again. Once a dock works again (made here, or by a rebuild
/// after a display change), the taskbar goes back to what the settings say.
fn keep_a_dock() {
    if dock_works() == Some(true) {
        settle_taskbar();
        return;
    }
    if dock_works().is_none() {
        return;
    }
    let (cfg, _) = config::Config::load();
    if wanted_displays(&cfg, &list_displays()).is_empty() {
        return;
    }
    if taskbar::is_hidden() {
        health::log("no working dock: showing the taskbar until there is one");
        taskbar::apply(false);
        TASKBAR_LENT.store(true, Ordering::Relaxed);
    }
    if ENGINE.with(|e| e.borrow().as_ref().is_some_and(|e| e.lost().is_some())) {
        // Nothing can be drawn with a lost device: only a restart helps (see `check_health`).
        return;
    }
    // Try again: a dock that couldn't draw builds itself again, a missing one is made.
    for_each_dock(|d| {
        if !d.usable() {
            d.rebuild();
        }
    });
    sync_docks();
    if dock_works() == Some(true) {
        settle_taskbar();
    }
}

/// Whether any dock works (`None` while the docks are busy: a menu open). None does while the
/// drawing device is lost, however they were built (until a restart, which may be held back).
fn dock_works() -> Option<bool> {
    let lost = ENGINE.with(|e| e.borrow().as_ref().is_some_and(|e| e.lost().is_some()));
    DOCKS.with(|d| d.try_borrow().ok().map(|d| !lost && d.iter().any(|d| d.usable())))
}

pub fn sample_diagnostic_capabilities() {
    if diagnostics::active() {
        diagnostics::capabilities(list_displays().len(), tiles::hdr(), status::output_available());
    }
}

/// The taskbar was shown while no dock worked: a dock works again, so hide it again if the
/// settings ask for that.
fn settle_taskbar() {
    if TASKBAR_LENT.swap(false, Ordering::Relaxed) {
        health::log("dock working again");
        if config::Config::load().0.behavior.hide_taskbar {
            taskbar::apply(true);
        }
    }
}

/// The dock speaks another language: what is on screen is built again with its words.
fn language_changed() {
    gfx::language_changed();
    search::warm();
    crate::status::forget();
    for_each_dock(|d| d.rebuild());
    topbar::theme_changed();
    topbar::widgets_changed();
    quick::theme_changed();
    calendar::theme_changed();
    popups::theme_changed();
    overflow::theme_changed();
    menu::theme_changed();
    search::theme_changed();
    settings::language_changed();
}

/// Makes sure there is exactly one dock on each display the settings ask for.
fn sync_docks() {
    sync_configured_docks(&config::Config::load().0);
}

/// The same in a second, when Windows has settled which displays there are.
pub fn sync_soon() {
    unsafe {
        SetTimer(controller(), TIMER_SYNC, 1000, None);
    }
}

fn sync_configured_docks(cfg: &config::Config) {
    let displays = list_displays();
    let wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);
    let Some(engine) = ENGINE.with(|e| e.borrow().clone()) else { return };
    DOCKS.with(|d| {
        let Ok(mut docks) = d.try_borrow_mut() else {
            // Busy (a menu open, which now stays open while settings change): try again in a
            // moment. Not by posting straight back: posted messages come before the mouse, so
            // that would shut out the clicks that close the menu.
            unsafe {
                SetTimer(controller(), TIMER_SYNC, 150, None);
            }
            return;
        };
        docks.retain_mut(|dock| {
            let keep = wanted.contains(&dock.hmon);
            if !keep {
                dock.reservation.release();
                dock::forget_icon_spots(dock.hwnd);
                unsafe {
                    crate::widgets::forget_dock(dock.hwnd.0 as isize);
                    filedrop::unregister(dock.hwnd);
                    let _ = DestroyWindow(dock.hwnd);
                }
            }
            keep
        });
        for &mon in &wanted {
            if docks.iter().any(|d| d.hmon == mon) {
                continue;
            }
            if let Some(dock) = create_dock(&engine, mon) {
                docks.push(dock);
            }
        }
    });
    topbar::sync(&engine, cfg, &wanted);
    calendar::desktop::sync(&engine, cfg);
    popups::configure(&engine, cfg.status.own_popups);
}

/// The app window `w` belongs to, if the dock shows it: its name, whether it's kept in the dock,
/// and its windows.
pub fn app_on_dock(w: HWND) -> Option<(String, bool, Vec<HWND>)> {
    DOCKS.with(|d| d.try_borrow().ok()?.iter().find_map(|d| d.app_of(w)))
}

/// The display the dock's notification pop-ups belong on (the main one, if it has a dock), the part
/// of it free for windows, and where the dock is there. None while the docks are busy.
pub fn popup_room() -> Option<(RECT, RECT, Option<RECT>)> {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO};
    DOCKS.with(|d| {
        let docks = d.try_borrow().ok()?;
        let room = |d: &Dock| {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            unsafe { GetMonitorInfoW(d.hmon, &mut mi) }.as_bool().then(|| (mi.dwFlags & windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY != 0, mi.rcWork, d.spot()))
        };
        let all: Vec<_> = docks.iter().filter_map(room).collect();
        let (_, work, (monitor, dock)) = *all.iter().find(|r| r.0).or(all.first())?;
        Some((monitor, work, dock))
    })
}

/// Opens another window of the app `w` belongs to, as its dock icon's menu does. False if the dock
/// doesn't show it.
pub fn open_on_dock(w: HWND) -> bool {
    let mut done = false;
    for_each_dock(|d| done = done || d.open_app_of(w));
    done
}

/// Keeps the app `w` belongs to in the dock, or takes it out.
pub fn keep_on_dock(w: HWND, keep: bool) {
    let mut done = false;
    for_each_dock(|d| done = done || d.keep_app_of(w, keep));
}

/// Changes the settings the way a dock does, and has everything follow.
pub fn edit_config(edit: impl FnOnce(&mut config::Config)) {
    let mut edit = Some(edit);
    for_each_dock(|d| {
        if let Some(edit) = edit.take() {
            d.edit_config(edit);
        }
    });
    apply_settings_soon();
}

/// The windows the keyboard can be brought to, in F6 order: the docks, the top bars, the
/// widgets on the desktop.
pub fn keyboard_places() -> Vec<(HWND, &'static a11y::Surface)> {
    let mut all: Vec<_> = dock::dock_windows().into_iter().map(|h| (h, &dock::KEYBOARD)).collect();
    all.sort_by_key(|(h, _)| h.0 as isize);
    all.extend(topbar::keyboard_places());
    all.extend(calendar::desktop::keyboard_places());
    all.retain(|(h, _)| a11y::visible(*h));
    all
}

/// The keyboard comes to the dock on the display in use (again: on to the next place).
pub fn keyboard_to_dock() {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    let all = keyboard_places();
    let front = unsafe { GetForegroundWindow() };
    if let Some(i) = all.iter().position(|(h, _)| *h == front) {
        let (to, surface) = all[(i + 1) % all.len()];
        a11y::take(to, surface);
        return;
    }
    let near = |w: HWND| unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) };
    let here = near(front);
    if let Some(&(h, surface)) = all.iter().find(|(h, _)| near(*h) == here).or(all.first()) {
        a11y::take(h, surface);
    }
}

/// The docks show the widgets their settings have now.
pub fn show_widgets() {
    for_each_dock(|d| d.widgets_changed());
}

pub fn toggle_auto_hide() {
    let mut done = false;
    for_each_dock(|d| {
        if !std::mem::replace(&mut done, true) {
            d.toggle_auto_hide();
        }
    });
}

fn create_dock(engine: &Rc<gfx::Engine>, mon: HMONITOR) -> Option<Dock> {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            w!("HarborDockWindow"),
            w!("Not Another Dock"),
            WS_POPUP,
            0,
            0,
            100,
            100,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
        .ok()?;
        // Let the compositor blur what's behind the dock (acrylic / frosted glass).
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
        let gfx = gfx::Gfx::new(engine, hwnd).inspect_err(|e| health::log(&format!("dock window couldn't draw: {}", e.message())));
        let Ok(gfx) = gfx else {
            let _ = DestroyWindow(hwnd);
            return None;
        };
        let dock = Dock::new(hwnd, gfx, mon);
        // Files, shortcuts and apps can be dragged onto it (to pin them, or into the Recycle Bin).
        filedrop::register(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(dock)
    }
}

/// System notifications about windows opening, closing, hiding, gaining focus...
/// We only schedule a (debounced) refresh here: no work happens per event.
unsafe extern "system" fn win_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    unsafe {
        if event == EVENT_OBJECT_SHOW && taskbar::is_hidden() && taskbar::is_taskbar(hwnd) {
            // Windows brought the taskbar back (e.g. Win key): hide it again right away.
            SetTimer(controller(), TIMER_TASKBAR, 30, None);
            return;
        }
        if event == EVENT_OBJECT_SHOW || event == EVENT_SYSTEM_FOREGROUND || event == EVENT_OBJECT_UNCLOAKED {
            dock::route_launch(hwnd);
        }
        if event == EVENT_OBJECT_HIDE || event == EVENT_OBJECT_DESTROY || event == EVENT_OBJECT_CLOAKED {
            // A minimize cover waiting over it would be wrong now.
            minanim::stand_down(hwnd, false);
        }
        if event == EVENT_OBJECT_LOCATIONCHANGE {
            // A window moved or resized (also maximize/restore). Check smart hide at most
            // every 100 ms, so it keeps up while a window is being dragged.
            if hwnd.is_invalid() || GetAncestor(hwnd, GA_ROOT) != hwnd {
                return;
            }
            minanim::stand_down(hwnd, true);
            // Maximized or un-maximized (no effect plays: see `minanim::on_moved`).
            if minanim::on_moved(hwnd) {
                // A fresh picture of its new look, for its minimize.
                SetTimer(controller(), TIMER_SNAP, 450, None);
            }
            if !SMART_PENDING.swap(true, Ordering::Relaxed) {
                SetTimer(controller(), TIMER_SMART, 100, None);
            }
            return;
        }
        if event == EVENT_SYSTEM_MINIMIZESTART {
            // Pour it into its dock icon (the magic lamp), from the picture the dock keeps fresh:
            // some apps vanish within milliseconds, so the effect has to be up at once.
            let spot = (dock::icon_spot(hwnd), ENGINE.with(|e| e.borrow().clone()));
            if minanim::logging() && apps::class_name(hwnd) == "CabinetWClass" {
                minanim::log(&format!("Explorer minimize event: icon {}, engine {}", spot.0.is_some(), spot.1.is_some()));
            }
            let played = match &spot {
                (Some(r), Some(engine)) => minanim::play(engine, hwnd, *r),
                _ => false,
            };
            if !played {
                // Keep a picture for the preview without replaying an old capture.
                request_window_snapshot(hwnd);
            }
            snapshot::minimized(hwnd);
            premin::minimized(hwnd);
            diagnostics::window(false);
        }
        if event == EVENT_SYSTEM_MINIMIZEEND {
            snapshot::restored(hwnd);
            minanim::window_back(hwnd);
            diagnostics::window(true);
            LAST_BACK.with(|b| b.set(Some(std::time::Instant::now())));
            SetTimer(controller(), TIMER_SNAP, BACK_SNAP_MS, None);
        }
        if event == EVENT_SYSTEM_FOREGROUND {
            keyboard_changed();
            topbar::look();
            if taskbar::is_hidden() && taskbar::is_taskbar(hwnd) {
                // With the last window gone, Windows hands the focus to its hidden taskbar, which
                // would slide up over the dock.
                SetTimer(controller(), TIMER_TASKBAR, 30, None);
            }
            // Once it has settled in front, save how it looks for minimized-window previews.
            // One that has just come back may be minimized again at once (Win+D twice): sooner.
            SetTimer(controller(), TIMER_SNAP, if just_back() { BACK_SNAP_MS } else { 700 }, None);
        }
        if event != EVENT_OBJECT_DESTROY && event != EVENT_SYSTEM_FOREGROUND {
            if hwnd.is_invalid() || GetAncestor(hwnd, GA_ROOT) != hwnd {
                return;
            }
        }
        let c = controller();
        if !c.is_invalid() {
            SetTimer(c, TIMER_REFRESH, 120, None);
        }
    }
}

/// Watches the settings folder so edits to config.json apply instantly.
fn watch_config(hwnd_raw: isize) {
    std::thread::spawn(move || unsafe {
        let dir = config::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let Ok(handle) = FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) else {
            return;
        };
        // Ignore diagnostic checkpoints and unrelated support files in this directory.
        let stamp = || std::fs::metadata(config::config_path()).ok().map(|m| (m.modified().ok(), m.len()));
        let mut last = stamp();
        loop {
            if WaitForSingleObject(handle, INFINITE) != WAIT_OBJECT_0 {
                break;
            }
            if FindNextChangeNotification(handle).is_err() { break; }
            let current = stamp();
            if current != last {
                last = current;
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_CONFIG_CHANGED, WPARAM(0), LPARAM(0));
            }
        }
    });
}

fn fatal(msg: &str) -> ! {
    unsafe {
        MessageBoxW(HWND::default(), &HSTRING::from(msg), w!("Not Another Dock"), MB_ICONERROR);
    }
    std::process::exit(1);
}

fn main() {
    // A copy started only to open a JPEG XL picture: nothing else of the dock runs in it.
    if std::env::args().nth(1).is_some_and(|a| a == jxl::ARG) {
        std::process::exit(jxl::run_helper());
    }
    unsafe {
        // Windows' own language until the settings are read (the installer has no others).
        lang::choose("");
        if !cfg!(feature = "store") {
            // The standalone build manages its own installer and sign-in service.
            if let Some(code) = startup::handle_start() {
                std::process::exit(code);
            }
            if !install::handle_start() {
                return;
            }
        }
        // One copy of the app at a time.
        let _mutex = CreateMutexW(None, true, w!("HarborDock.SingleInstance"));
        let want_settings = std::env::args().any(|a| a.eq_ignore_ascii_case("--settings"));
        let want_setup = std::env::args().any(|a| a.eq_ignore_ascii_case("--setup"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Already running: "HarborDock.exe --settings" opens that copy's settings window.
            if want_settings {
                if let Ok(ctl) = FindWindowW(w!("HarborDockController"), None) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = PostMessageW(ctl, WM_APP_OPEN_SETTINGS, WPARAM(0), LPARAM(0));
                }
            }
            if want_setup {
                if let Ok(ctl) = FindWindowW(w!("HarborDockController"), None) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = PostMessageW(ctl, WM_APP_OPEN_SETUP, WPARAM(0), LPARAM(0));
                }
            }
            return;
        }
        let started = std::time::Instant::now();
        diagnostics::install_crash_notes();
        diagnostics::resume();
        // Started at sign-in: loaded now, shown as soon as Explorer's taskbar is there.
        startup::wait_for_shell();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if !cfg!(feature = "store") {
            dock::register_app();
        }

        let instance = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(dock_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockWindow"),
            hCursor: cursor,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(controller_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockController"),
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(preview_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockPreview"),
            hCursor: cursor,
            ..Default::default()
        });
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(lamp_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockLamp"),
            ..Default::default()
        });
        // Hidden top-level window: receives display/setting broadcasts that message-only windows miss.
        let ctl = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("HarborDockController"),
            w!("Not Another Dock Controller"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
        .unwrap_or_else(|e| {
            diagnostics::startup(started, false);
            fatal(&format!("Could not start Not Another Dock.\n\n{e}"))
        });
        CONTROLLER_HWND.store(ctl.0 as isize, Ordering::Relaxed);
        let _ = RegisterShellHookWindow(ctl);
        let cfg = config::Config::load().0;
        lang::choose(&cfg.behavior.language);
        diagnostics::configured(&cfg);
        diagnostics::monitor(ctl);
        settings::set_panel_mode(cfg.glass_mode());
        media::keep_paused(cfg.widgets.now_playing_paused);
        media::start(ctl);
        // (A little after starting, so it isn't in the way of that.)
        SetTimer(ctl, TIMER_WALLPAPERS_DAILY, 90 * 1000, None);
        // (A changing wallpaper's picture of the moment can't wait that long.)
        SetTimer(ctl, TIMER_WALLPAPERS_SCENE, 2000, None);

        let engine = gfx::Engine::new().unwrap_or_else(|e| {
            diagnostics::graphics_error(e.code().0 as u32);
            diagnostics::startup(started, false);
            fatal(&format!("Graphics setup failed.\n\n{e}"))
        });
        minanim::prepare(&engine);
        snapshot::configure(&cfg);
        minanim::set_enabled(cfg.lamp());
        minanim::set_style(&cfg.animation.lamp_style, cfg.layout.dock_edge);
        ENGINE.with(|e| *e.borrow_mut() = Some(engine));
        if cfg.behavior.hide_taskbar {
            taskbar::apply(true);
        } else {
            taskbar::ensure_visible();
        }
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        SHELL_HOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Ordering::Relaxed);
        SetTimer(ctl, TIMER_OLED, 500, None);
        if cfg.shows_tray() {
            // Show the tray icons in the dock: apps now tell the dock about them too.
            tray::start(ctl, WM_APP_TRAY);
        }
        // The apps' jump lists, read ahead in the background for the dock's menus.
        jumplist::warm();
        search::warm(); // Shared by search and shell jump-list identity resolution.
        search::configure(ctl, &cfg.search.shortcut);
        // Not Another Dock's own tray icon: click it for Settings.
        trayicon::add(ctl, WM_APP_OWN_TRAY);
        if !config::config_dir().join("tray-icon-placed").exists() {
            SetTimer(ctl, TIMER_OWN_TRAY, 1500, None);
        }
        // Keep a fresh picture of the window in front from the start (not only once another
        // window comes to the front): the magic lamp starts from it.
        SetTimer(ctl, TIMER_SNAP, 700, None);
        notes::recount();
        quick::warm_brightness();
        SetTimer(ctl, TIMER_READY, 1500, None);
        sync_docks();
        // No dock could be made: not without a taskbar too (and try again).
        keep_a_dock();
        diagnostics::startup(started, dock_works() == Some(true));
        sample_diagnostic_capabilities();
        health::log(&format!("Not Another Dock {} started", env!("CARGO_PKG_VERSION")));
        // Remember which compositor is running now, then check every few seconds.
        let _ = health::dwm_restarted();
        SetTimer(ctl, TIMER_HEALTH, HEALTH_EVERY_MS, None);
        if !cfg!(feature = "store") {
            update::init(ctl);
            SetTimer(ctl, TIMER_UPDATE, update::tick_every_ms(), None);
        }
        if !cfg!(feature = "store") && std::env::var("HARBOR_TEST_REPAIR").is_ok_and(|v| v == "1") {
            // For checking the self-restart: act as if the drawing broke.
            health::want_repair("test (HARBOR_TEST_REPAIR=1)");
        }
        if want_settings {
            let _ = PostMessageW(ctl, WM_APP_OPEN_SETTINGS, WPARAM(0), LPARAM(0));
        }
        // The first time Not Another Dock starts: a short guide to set it up.
        if want_setup || !setup::done() {
            let _ = PostMessageW(ctl, WM_APP_OPEN_SETUP, WPARAM(0), LPARAM(0));
        }

        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        ];
        for (lo, hi) in ranges {
            SetWinEventHook(lo, hi, None, Some(win_event), 0, 0, flags);
        }
        // The settings window is the dock's own, and goes into its icon like any other.
        SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(win_event), std::process::id(), 0, WINEVENT_OUTOFCONTEXT);
        watch_config(ctl.0 as isize);
        pin_cleanup::start();

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        search::configure(ctl, "off");
        trayicon::remove(ctl);
        DOCKS.with(|d| d.borrow_mut().clear());
        topbar::clear();
        tray::stop();
        // Always give the taskbar back on the way out.
        taskbar::apply(false);
        minanim::release_windows_animation();
        diagnostics::shutdown(if REPLACED.load(Ordering::Relaxed) { diagnostics::End::Replaced } else { diagnostics::End::Quit });
        if RESTART.load(Ordering::Relaxed) {
            // Let go of the one-copy lock first, so the new copy doesn't think we're still running.
            if let Ok(m) = &_mutex {
                let _ = ReleaseMutex(*m);
                let _ = CloseHandle(*m);
            }
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
        // Then just end: tearing down the glass panels after the graphics engine has gone
        // makes Windows fault on the way out.
        let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
    }
}

/// The main mouse button (left, or right with the buttons swapped) is held down right now.
fn main_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // GetAsyncKeyState reads the physical buttons.
    let key = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    (unsafe { GetAsyncKeyState(key.0 as i32) }) < 0
}

#[cfg(test)]
mod setting_change_tests {
    use super::*;

    #[test]
    fn a_new_wallpaper_or_accent_does_not_rebuild_the_dock() {
        let topic = |s: &str| HSTRING::from(s);
        let colours = topic("ImmersiveColorSet");
        let other = topic("Environment");
        assert_eq!(setting_change(WM_SETTINGCHANGE, WPARAM(SPI_SETDESKWALLPAPER.0 as usize), LPARAM(0)), SettingChange::Wallpaper);
        assert_eq!(setting_change(WM_SETTINGCHANGE, WPARAM(0), LPARAM(colours.as_ptr() as isize)), SettingChange::Colours);
        assert_eq!(setting_change(WM_DWMCOLORIZATIONCOLORCHANGED, WPARAM(0), LPARAM(0)), SettingChange::Colours);
        assert_eq!(setting_change(WM_SETTINGCHANGE, WPARAM(0), LPARAM(other.as_ptr() as isize)), SettingChange::Other);
        assert_eq!(setting_change(WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize), LPARAM(0)), SettingChange::WorkArea);
        assert_eq!(setting_change(WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)), SettingChange::Other);
    }
}
