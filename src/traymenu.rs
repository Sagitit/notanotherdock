//! Tray apps' right-click menus, shown in the dock's own glass style.
//!
//! An app draws its tray menu itself, in its own process, so the dock can't restyle it. What it
//! can do, for apps that use Windows' standard menus: when the app's menu appears, hide it,
//! read its items, close it, and show the same items in a glass menu. When you pick one, the
//! dock opens the app's menu again out of sight and chooses that item in it, so the app gets
//! the same command as if you had clicked it there.
//!
//! Apps that draw their menus themselves (Chromium/Electron apps, XAML menus like Xbox's) are
//! read the way screen readers read them, and an item is chosen by asking it to do its action.
//! A menu that describes nothing readable (Steam's) shows as it always has.

use crate::gfx::Engine;
use crate::menu::Entry;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::UI::Accessibility::{AccessibleChildren, AccessibleObjectFromWindow, HWINEVENTHOOK, IAccessible, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Asks a menu window for its menu.
const MN_GETHMENU: u32 = 0x01E1;
/// Highlights an item of a menu window (by position).
const MN_SELECTITEM: u32 = 0x01E5;
/// How long after the click the app's menu may take to appear.
const WAIT: Duration = Duration::from_millis(2500);

/// What the dock is waiting for.
enum Stage {
    /// The app's menu, to read it.
    Read,
    /// The app's menu again, to choose `path` in it (a position at each level; `texts` are the
    /// items' text, to be sure the menu is still the same). `level` is how deep it has got.
    Choose { path: Vec<usize>, texts: Vec<String>, level: usize },
    /// The app's menu, only to move it clear of the icons ("Use original tray menus").
    Place,
}

struct Pending {
    key: String,
    pid: u32,
    at: POINT,
    centre_x: i32,
    dock_top: i32,
    /// The icons are in the bar at the top (or its panel), whose bottom `dock_top` is: menus go below.
    below: bool,
    owner: HWND,
    engine: Rc<Engine>,
    since: Instant,
    stage: Stage,
}

/// One item of the app's menu, as read.
struct Item {
    text: String,
    enabled: bool,
    checked: bool,
    separator: bool,
    sub: Option<Vec<Item>>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
    static HOOK: RefCell<Option<HWINEVENTHOOK>> = const { RefCell::new(None) };
    /// The menu just read, waiting to be shown: its entries, and for each id the path and texts.
    /// Menu windows the dock has hidden (to close any left open), and whether it made them layered.
    static HIDDEN: RefCell<Vec<(isize, bool)>> = const { RefCell::new(Vec::new()) };
    static READY: RefCell<Option<(Vec<Entry>, Vec<(Vec<usize>, Vec<String>)>)>> = const { RefCell::new(None) };
}

/// The dock is reading or about to show a tray app's menu (it may hand the front elsewhere meanwhile).
pub fn reading() -> bool {
    READY.with(|r| r.try_borrow().map(|r| r.is_some()).unwrap_or(true))
        || PENDING.with(|p| p.try_borrow().map(|p| p.as_ref().is_some_and(|p| !matches!(p.stage, Stage::Place) && p.since.elapsed() < WAIT)).unwrap_or(true))
}

/// Notes what happened, when %TEMP%\harbor-tray.log exists (for testing).
fn log(s: &str) {
    log_with(|| s.to_string());
}

/// Like `log`, with the line only put together when the log is on (some are costly).
fn log_with(line: impl FnOnce() -> String) {
    let path = std::env::temp_dir().join("harbor-tray.log");
    if path.exists() {
        crate::tray::append_capped(&path, &line(), false);
    }
}

/// A tray icon was right-clicked: ask its app for its menu, ready to show it as glass.
/// `at` is the icon's centre on screen; the glass menu goes above `dock_top`, centred on
/// `centre_x`, or below it when the icon is in the bar at the top (`below`). `owner` is the window it was clicked in (for its DPI).
pub fn right_click(engine: &Rc<Engine>, owner: HWND, key: &str, at: POINT, centre_x: i32, dock_top: i32, below: bool) {
    let pid = crate::tray::owner_pid(key);
    if pid == std::process::id() {
        expect(None);
        crate::tray::click(key, crate::tray::Click::Right, at);
        return;
    }
    let native = crate::config::Config::load().0.status.native_tray_menus;
    ensure_hook();
    expect(Some(Pending {
        key: key.to_string(),
        pid,
        at,
        centre_x,
        dock_top,
        below,
        owner,
        engine: engine.clone(),
        since: Instant::now(),
        // The app's own menu keeps everything it has (delayed submenus, owner-drawn items):
        // it's only moved, as it opens at the mouse and would cover the icons.
        stage: if native { Stage::Place } else { Stage::Read },
    }));
    log(&format!("right click {key} pid {pid}"));
    crate::tray::click(key, crate::tray::Click::Right, at);
}

/// What to wait for from now on. The menu of an earlier click is done with: it mustn't keep the
/// next one, which can be the same window opened again, from being moved.
fn expect(next: Option<Pending>) {
    OWN.with(|o| o.borrow_mut().take());
    PENDING.with(|p| *p.borrow_mut() = next);
}

fn ensure_hook() {
    HOOK.with(|h| {
        if h.borrow().is_none() {
            let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_MENUPOPUPSTART, EVENT_SYSTEM_MENUPOPUPSTART, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT) };
            if !hook.is_invalid() {
                *h.borrow_mut() = Some(hook);
            }
            // Menus an app draws in a popup window of its own (Xbox's, in XAML) say nothing
            // about being a menu: watch for the app's windows appearing too.
            unsafe {
                let _ = SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
        }
    });
}

/// A window appeared. If it's a popup of the app whose icon was just right-clicked (and not a
/// Windows or Chromium menu, which `on_event` handles), it may be its menu: try reading it.
unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, obj: i32, child: i32, _thread: u32, _time: u32) {
    unsafe {
        if obj != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 || GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        let wanted = PENDING.with(|p| p.borrow().as_ref().map(|p| (p.pid, p.since.elapsed() < WAIT)));
        let Some((want_pid, true)) = wanted else { return };
        let place = PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| matches!(p.stage, Stage::Place)));
        let busy = ACC_POLL.with(|p| p.borrow().is_some()) || READY.with(|r| r.borrow().is_some());
        if busy || (place && OWN.with(|o| o.borrow().is_some())) {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != want_pid {
            return;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let popup = style & WS_POPUP.0 != 0;
        // A page a Chromium app shows as its menu (BitChord's): no popup, only kept on top. Unlike
        // a menu of Chromium's own, it says nothing `on_event` hears and has no items to read.
        let page = class == "Chrome_WidgetWin_1" && !popup && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        if class == "#32768" || (class == "Chrome_WidgetWin_1" && !page) || class.starts_with("tooltips") {
            return;
        }
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        if !(popup || page) || style & WS_CAPTION.0 == WS_CAPTION.0 || rect.right - rect.left < 60 || rect.bottom - rect.top < 40 {
            return;
        }
        log(&format!("popup window {hwnd:?} class {class} rect {},{},{},{}", rect.left, rect.top, rect.right, rect.bottom));
        if place || page {
            PENDING.with(|p| {
                if let Some(p) = p.borrow_mut().as_mut() {
                    p.stage = Stage::Place;
                }
            });
            keep_clear(hwnd);
            return;
        }
        hide(hwnd);
        start_acc_with(hwnd, Some(rect));
    }
}

/// Takes a menu window out of sight (it keeps working, so it can be read and driven).
fn hide(menu: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(menu, GWL_EXSTYLE);
        HIDDEN.with(|h| {
            let mut h = h.borrow_mut();
            if !h.iter().any(|(w, _)| *w == menu.0 as isize) {
                h.push((menu.0 as isize, ex & WS_EX_LAYERED.0 as isize == 0));
            }
        });
        SetWindowLongPtrW(menu, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(menu, COLORREF(0), 0, LWA_ALPHA);
        let _ = SetWindowPos(menu, None, -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

/// Makes a hidden menu window solid again, wherever it is. An app may keep one window for its menu
/// and show it again later, by itself.
fn solid(menu: HWND, made_layered: bool) {
    unsafe {
        let _ = SetLayeredWindowAttributes(menu, COLORREF(0), 255, LWA_ALPHA);
        if made_layered {
            SetWindowLongPtrW(menu, GWL_EXSTYLE, GetWindowLongPtrW(menu, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as isize));
        }
    }
}

/// Brings a hidden menu window back where it was. Like hiding it, done without waiting on its
/// app (a hung app must not hold the dock up).
fn unhide(menu: HWND, rect: RECT) {
    unsafe {
        let _ = SetLayeredWindowAttributes(menu, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetWindowPos(menu, None, rect.left, rect.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

/// Where an app's own menu goes: like the glass ones, just above the dock or the hidden icons'
/// panel (`dock_top`), centred on the icon. On a dock at the side of the screen, whose icons have
/// nothing above them to clear, it stays where it is. For icons in the bar at the top, it goes `below`.
fn clear_of_icons(menu: RECT, centre_x: i32, dock_top: i32, below: bool, screen: RECT, gap: i32) -> RECT {
    let (w, h) = (menu.right - menu.left, menu.bottom - menu.top);
    if dock_top == screen.bottom || w <= 0 || h <= 0 {
        return menu;
    }
    let left = crate::gfx::fit(centre_x - w / 2, screen.left + gap, screen.right - w - gap);
    // Below the bar it's kept above the bottom of the screen (a long menu then covers the bar).
    let top = if below { (dock_top + gap).min(screen.bottom - gap - h).max(screen.top + gap) } else { (dock_top - gap - h).max(screen.top + gap) };
    RECT { left, top, right: left + w, bottom: top + h }
}

/// `clear_of_icons`, for the menu asked for last.
fn own_place(menu: RECT) -> RECT {
    let Some((centre_x, dock_top, below, owner)) = PENDING.with(|p| p.borrow().as_ref().map(|p| (p.centre_x, p.dock_top, p.below, p.owner))) else { return menu };
    unsafe {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromPoint(POINT { x: centre_x, y: dock_top - 1 }, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return menu;
        }
        let gap = 10 * windows::Win32::UI::HiDpi::GetDpiForWindow(owner).max(96) as i32 / 96;
        clear_of_icons(menu, centre_x, dock_top, below, mi.rcMonitor, gap)
    }
}

/// The same for a window that's only probably the menu (an app can open others): moved only if it
/// reaches over the icons and there's room for all of it above them (or `below`).
fn clear_if_over(menu: RECT, to: RECT, dock_top: i32, below: bool) -> Option<RECT> {
    let over = if below { menu.top < dock_top } else { menu.bottom > dock_top && to.bottom < dock_top };
    (over && to != menu).then_some(to)
}

fn own_window_place(menu: RECT) -> Option<RECT> {
    let (dock_top, below) = PENDING.with(|p| p.borrow().as_ref().map(|p| (p.dock_top, p.below)))?;
    clear_if_over(menu, own_place(menu), dock_top, below)
}

/// A menu the app draws in a window of its own (BitChord's), being kept clear of the icons while
/// it opens: many are put in place, or grow, just after they appear.
struct OwnWindow {
    hwnd: HWND,
    since: Instant,
    moves: u32,
    /// Where it was when last looked at, and when it was last asked to move.
    seen: RECT,
    asked: Option<Instant>,
}

/// How long such a menu may take to settle.
const SETTLE: Duration = Duration::from_millis(600);

thread_local! {
    static OWN: RefCell<Option<OwnWindow>> = const { RefCell::new(None) };
}

fn keep_clear(hwnd: HWND) {
    if OWN.with(|o| o.borrow().is_some()) {
        return;
    }
    OWN.with(|o| *o.borrow_mut() = Some(OwnWindow { hwnd, since: Instant::now(), moves: 0, seen: RECT::default(), asked: None }));
    settle_own();
}

unsafe extern "system" fn poll_own(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    settle_own();
}

fn settle_own() {
    let Some((hwnd, since, moves, seen, asked)) = OWN.with(|o| o.borrow().as_ref().map(|o| (o.hwnd, o.since, o.moves, o.seen, o.asked))) else { return };
    unsafe {
        let showing = IsWindowVisible(hwnd).as_bool();
        // Another icon was clicked since, or the app keeps putting it back: leave it be.
        let ours = PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| matches!(p.stage, Stage::Place) && p.since <= since));
        if !ours || !showing || moves > 4 || since.elapsed() > SETTLE {
            OWN.with(|o| o.borrow_mut().take());
            // Closed at once, it wasn't the menu: that may still come.
            if ours && showing {
                PENDING.with(|p| p.borrow_mut().take());
            }
            return;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            // A busy app takes a moment to move it: don't ask again meanwhile.
            let waiting = rect == seen && asked.is_some_and(|t| t.elapsed() < Duration::from_millis(100));
            let to = own_window_place(rect).filter(|_| !waiting);
            OWN.with(|o| {
                if let Some(o) = o.borrow_mut().as_mut() {
                    o.seen = rect;
                    if to.is_some() {
                        o.asked = Some(Instant::now());
                        o.moves += 1;
                    }
                }
            });
            if let Some(to) = to {
                log(&format!("own window {},{},{},{} moved to {},{}", rect.left, rect.top, rect.right, rect.bottom, to.left, to.top));
                let _ = SetWindowPos(hwnd, None, to.left, to.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
        }
        SetTimer(None, 0, 15, Some(poll_own));
    }
}

fn key(menu: HWND, vk: u16) {
    unsafe {
        // A XAML menu takes keys in an input window inside it, not in the menu window.
        let target = FindWindowExW(menu, None, w!("Windows.UI.Input.InputSite.WindowClass"), None).ok().filter(|h| !h.is_invalid()).unwrap_or(menu);
        let _ = PostMessageW(target, WM_KEYDOWN, WPARAM(vk as usize), LPARAM(0));
    }
}

/// Sends a menu message, waiting at most half a second for the app (a busy app must not hold
/// the dock up).
fn ask(hwnd: HWND, msg: u32, wp: WPARAM) -> Option<isize> {
    let mut result = 0usize;
    let ok = unsafe { SendMessageTimeoutW(hwnd, msg, wp, LPARAM(0), SMTO_ABORTIFHUNG | SMTO_BLOCK, 500, Some(&mut result)) };
    (ok.0 != 0).then_some(result as isize)
}

/// Was process `pid` started by `owner` (directly, or by a process it started)? That's how an
/// app's helper (a menu drawn in a process of its own) is told from an unrelated app.
fn helper_of(pid: u32, owner: u32) -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    if owner == 0 {
        return false;
    }
    let mut parents = std::collections::HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            parents.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    // A few generations up at most (process ids are reused: stop at a loop).
    let mut at = pid;
    for _ in 0..4 {
        match parents.get(&at) {
            Some(&p) if p == owner => return true,
            Some(&p) if p != 0 && p != at => at = p,
            _ => return false,
        }
    }
    false
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, _obj: i32, _child: i32, _thread: u32, _time: u32) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let wanted = PENDING.with(|p| p.borrow().as_ref().map(|p| (p.pid, p.since.elapsed() < WAIT)));
        let Some((want_pid, in_time)) = wanted else { return };
        if !in_time {
            PENDING.with(|p| p.borrow_mut().take());
            return;
        }
        if pid != want_pid {
            // Some apps draw their menus in a helper process of their own (Steam's comes from
            // steamwebhelper, which it started). Only such a helper's menu counts: any other
            // app's popup that happens to open just then is left alone.
            if pid == std::process::id() || !helper_of(pid, want_pid) {
                return;
            }
            log(&format!("menu from helper process {pid}"));
        }
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        if PENDING.with(|p| p.borrow().as_ref().is_some_and(|p| matches!(p.stage, Stage::Place))) {
            let mut class = [0u16; 16];
            let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..n]) != "#32768" {
                keep_clear(hwnd);
                return;
            }
            {
                let to = own_place(rect);
                log(&format!("own menu {},{},{},{} moved to {},{}", rect.left, rect.top, rect.right, rect.bottom, to.left, to.top));
                if to != rect {
                    let _ = SetWindowPos(hwnd, None, to.left, to.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
                }
            }
            // Its submenus open beside it by themselves.
            PENDING.with(|p| p.borrow_mut().take());
            return;
        }
        hide(hwnd);
        let hmenu = HMENU(ask(hwnd, MN_GETHMENU, WPARAM(0)).unwrap_or(0) as *mut _);
        {
            let mut class = [0u16; 64];
            let n = GetClassNameW(hwnd, &mut class);
            log(&format!("popup {:?} class {} rect {},{},{},{} menu {:?}", hwnd, String::from_utf16_lossy(&class[..n.max(0) as usize]), rect.left, rect.top, rect.right, rect.bottom, hmenu));
        }
        if hmenu.is_invalid() {
            // Drawn by the app in a window of its own: read it through accessibility.
            start_acc(hwnd);
            return;
        }
        let items = read(hmenu, 0);
        let Some(items) = items else {
            // Not a menu the dock can show: let the app's own menu be seen.
            log("menu can't be read: showing the app's own");
            unhide(hwnd, own_place(rect));
            PENDING.with(|p| p.borrow_mut().take());
            return;
        };
        let stage_choose = PENDING.with(|p| match p.borrow().as_ref().map(|p| &p.stage) {
            Some(Stage::Choose { path, texts, level }) => Some((path.clone(), texts.clone(), *level)),
            _ => None,
        });
        match stage_choose {
            None => {
                // Read it, close it, and show it as glass once this event is done.
                key(hwnd, VK_ESCAPE.0);
                let mut ids = Vec::new();
                let entries = to_entries(&items, &mut Vec::new(), &mut Vec::new(), &mut ids);
                log(&format!("read {} items", items.len()));
                READY.with(|r| *r.borrow_mut() = Some((entries, ids)));
                SetTimer(None, 0, 1, Some(show_glass));
            }
            Some((path, texts, level)) => {
                let idx = path[level];
                let ok = items.get(idx).is_some_and(|it| it.text == texts[level] && it.enabled);
                if !ok {
                    log("menu changed: showing the app's own");
                    unhide(hwnd, if level == 0 { own_place(rect) } else { rect });
                    PENDING.with(|p| p.borrow_mut().take());
                    return;
                }
                // If the app didn't take the selection in time, Enter could choose whatever it
                // has highlighted instead: give the user the app's own menu back to pick from.
                if ask(hwnd, MN_SELECTITEM, WPARAM(idx)).is_none() {
                    log("menu didn't answer: showing the app's own");
                    unhide(hwnd, if level == 0 { own_place(rect) } else { rect });
                    PENDING.with(|p| p.borrow_mut().take());
                    return;
                }
                if level + 1 == path.len() {
                    log(&format!("choosing {:?}", texts));
                    key(hwnd, VK_RETURN.0);
                    sweep_later(800);
                    PENDING.with(|p| p.borrow_mut().take());
                } else {
                    // Open the submenu; its window comes as another event.
                    PENDING.with(|p| {
                        if let Some(Pending { stage: Stage::Choose { level, .. }, since, .. }) = p.borrow_mut().as_mut() {
                            *level += 1;
                            *since = Instant::now();
                        }
                    });
                    key(hwnd, VK_RIGHT.0);
                }
            }
        }
    }
}

/// In `ms`, closes any menu the dock hid and left open (if choosing in it went wrong, it must
/// not linger out of sight, holding its app up).
fn sweep_later(ms: u32) {
    unsafe {
        SetTimer(None, 0, ms, Some(sweep));
    }
}

unsafe extern "system" fn sweep(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
        for (h, made_layered) in HIDDEN.with(|h| std::mem::take(&mut *h.borrow_mut())) {
            let hwnd = HWND(h as *mut _);
            let mut r = RECT::default();
            if IsWindow(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok() && r.left <= -30000 {
                log("closing a menu left open");
                key(hwnd, VK_ESCAPE.0);
            }
            if IsWindow(hwnd).as_bool() {
                solid(hwnd, made_layered);
            }
        }
    }
}

/// Shows the menu just read as glass; if something is picked, has the app's menu choose it.
unsafe extern "system" fn show_glass(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
        let Some((entries, ids)) = READY.with(|r| r.borrow_mut().take()) else { return };
        let Some((engine, owner, centre_x, dock_top, below, at)) = PENDING.with(|p| p.borrow().as_ref().map(|p| (p.engine.clone(), p.owner, p.centre_x, p.dock_top, p.below, p.at))) else {
            return;
        };
        let half = (20.0 * windows::Win32::UI::HiDpi::GetDpiForWindow(owner).max(96) as f32 / 96.0) as i32;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let beside = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() && dock_top == mi.rcMonitor.bottom;
        // Below the bar or beside a side dock it grows out of the icon right-clicked; above the
        // dock or the hidden icons it rises from their top edge, like every menu there.
        if below || beside {
            crate::menu::grow_from(RECT { left: at.x - half, top: at.y - half, right: at.x + half, bottom: at.y + half });
        }
        let picked = if below {
            crate::menu::run_with(&engine, owner, entries, crate::menu::Place::Below { centre_x, top: dock_top + half / 2 }, &mut |_| crate::menu::Reply::Pass)
        } else {
            crate::menu::run(&engine, owner, entries, centre_x, dock_top)
        };
        let Some((path, texts)) = picked.and_then(|i| ids.get(i).cloned()) else {
            PENDING.with(|p| p.borrow_mut().take());
            return;
        };
        let again = PENDING.with(|p| {
            let mut b = p.borrow_mut();
            let p = b.as_mut()?;
            p.stage = Stage::Choose { path, texts, level: 0 };
            p.since = Instant::now();
            Some((p.key.clone(), p.at))
        });
        if let Some((key, at)) = again {
            sweep_later(3000);
            crate::tray::click(&key, crate::tray::Click::Right, at);
        }
    }
}

/// Reads a menu's items. None if any can't be shown (no text to show: drawn by the app
/// itself from its own data, or only a picture).
fn read(hmenu: HMENU, depth: usize) -> Option<Vec<Item>> {
    let n = unsafe { GetMenuItemCount(hmenu) };
    if n <= 0 || depth > 3 {
        log(&format!("menu has {n} items at depth {depth}"));
        return None;
    }
    let mut items = Vec::new();
    for pos in 0..n as u32 {
        let mut info = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING, ..Default::default() };
        if unsafe { GetMenuItemInfoW(hmenu, pos, true, &mut info) }.is_err() {
            log(&format!("item {pos}: can't read it"));
            return None;
        }
        // What the first read said (the second, for the text, may not keep it).
        let (kind, state, submenu, len) = (info.fType, info.fState, info.hSubMenu, info.cch);
        if kind.contains(MFT_SEPARATOR) {
            items.push(Item { text: String::new(), enabled: false, checked: false, separator: true, sub: None });
            continue;
        }
        let mut buf = vec![0u16; len as usize + 1];
        let mut text = MENUITEMINFOW { cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_STRING, dwTypeData: PWSTR(buf.as_mut_ptr()), cch: len + 1, ..Default::default() };
        let raw = if len > 0 && unsafe { GetMenuItemInfoW(hmenu, pos, true, &mut text) }.is_ok() { String::from_utf16_lossy(&buf[..text.cch as usize]) } else { String::new() };
        // Items the app draws itself are fine as long as they carry their text too (many do).
        if raw.trim().is_empty() {
            log(&format!("item {pos}: no text (type {:?})", kind));
            return None;
        }
        let sub = if submenu.is_invalid() { None } else { Some(read(submenu, depth + 1)?) };
        items.push(Item {
            text: raw,
            enabled: !(state.contains(MFS_DISABLED) || state.contains(MFS_GRAYED)),
            checked: state.contains(MFS_CHECKED),
            separator: false,
            sub,
        });
    }
    Some(items)
}

/// "&Open\tCtrl+O" → "Open": no access-key marks, no shortcut.
fn label(raw: &str) -> String {
    let text = raw.split('\t').next().unwrap_or("");
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// The glass menu's entries for `items`; each item's id indexes `ids` (its path and texts).
fn to_entries(items: &[Item], path: &mut Vec<usize>, texts: &mut Vec<String>, ids: &mut Vec<(Vec<usize>, Vec<String>)>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (pos, it) in items.iter().enumerate() {
        if it.separator {
            // No separator first, last or twice in a row.
            if !out.is_empty() && !matches!(out.last(), Some(Entry::Separator)) {
                out.push(Entry::Separator);
            }
            continue;
        }
        path.push(pos);
        texts.push(it.text.clone());
        let text = label(&it.text);
        match &it.sub {
            Some(sub) if path.len() == 1 => {
                let inner = to_entries(sub, path, texts, ids);
                out.push(Entry::group(&text, None, inner));
            }
            Some(sub) => {
                // Deeper levels unfold as indented items under their parent's name.
                out.push(Entry::Label(text.clone()));
                for e in to_entries(sub, path, texts, ids) {
                    out.push(match e {
                        Entry::Item { .. } => e.indented(),
                        other => other,
                    });
                }
            }
            None => {
                ids.push((path.clone(), texts.clone()));
                let mut e = if it.checked { Entry::tick(ids.len() - 1, &text, true) } else { Entry::item(ids.len() - 1, &text, None) };
                if !it.enabled {
                    e = e.enabled(false);
                }
                out.push(e);
            }
        }
        path.pop();
        texts.pop();
    }
    while matches!(out.last(), Some(Entry::Separator)) {
        out.pop();
    }
    out
}

// ---------------------------------------------------------------- menus drawn by the app

// Some apps (Discord, Steam and other Chromium-based ones) draw their menus in a window of
// their own rather than as a Windows menu. Those menus still describe their items to
// accessibility tools (as screen readers use), so the dock reads them that way, and picks an
// item by asking it to do its action.

const ROLE_MENUITEM: i32 = 12;
const ROLE_SEPARATOR: i32 = 21;
/// XAML menus' items read as buttons.
const ROLE_PUSHBUTTON: i32 = 43;
/// A window's own parts, never menu items: title bar, system menu bar, scroll bars, size grip.
const ROLE_TITLEBAR: i32 = 1;
const ROLE_MENUBAR: i32 = 2;
const ROLE_SCROLLBAR: i32 = 3;
const ROLE_GRIP: i32 = 4;
const ROLE_WINDOW: i32 = 9;
const STATE_UNAVAILABLE: i32 = 0x1;
const STATE_CHECKED: i32 = 0x10;
const STATE_INVISIBLE: i32 = 0x8000;
const STATE_HASPOPUP: i32 = 0x4000_0000;
/// How long to wait for such a menu to describe its items.
const ACC_WAIT: Duration = Duration::from_millis(800);

/// One item of a menu read through accessibility, and how to act on it.
struct AccItem {
    acc: IAccessible,
    child: i32,
    item: Item,
    popup: bool,
}

/// A menu window being read through accessibility.
struct AccPoll {
    hwnd: HWND,
    since: Instant,
    /// For a window only guessed to be the menu (see `on_show`): where it was, to put it back
    /// if it turns out to have no items.
    guess: Option<RECT>,
}

thread_local! {
    static ACC_POLL: RefCell<Option<AccPoll>> = const { RefCell::new(None) };
}

/// The menu's items, in order (empty until it has laid them out).
fn read_acc(hwnd: HWND) -> Vec<AccItem> {
    let mut out = Vec::new();
    unsafe {
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        if AccessibleObjectFromWindow(hwnd, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p).is_err() || p.is_null() {
            return out;
        }
        let acc = IAccessible::from_raw(p);
        walk(&acc, 0, false, &mut out);
    }
    out
}

/// `in_frame`: `acc` is a window's frame, whose title bar, system menu and scroll bars are
/// skipped (elsewhere a menu bar can hold the menu's own items, as Chromium's does).
unsafe fn walk(acc: &IAccessible, depth: usize, in_frame: bool, out: &mut Vec<AccItem>) {
    unsafe {
        if depth > 6 {
            return;
        }
        // A menu has tens of items: a provider claiming thousands is not one (and is not read).
        let n = acc.accChildCount().unwrap_or(0);
        if n <= 0 || n > 400 || out.len() > 400 {
            return;
        }
        let mut kids = vec![VARIANT::default(); n as usize];
        let mut got = 0i32;
        if AccessibleChildren(acc, 0, &mut kids, &mut got).is_err() {
            return;
        }
        for v in kids.iter().take(got.max(0) as usize) {
            let raw = v.as_raw();
            let vt = raw.Anonymous.Anonymous.vt;
            let (node, child) = if vt == 9 {
                // An object of its own.
                let ptr = raw.Anonymous.Anonymous.Anonymous.pdispVal;
                let Some(unk) = IUnknown::from_raw_borrowed(&ptr) else { continue };
                let Ok(a) = unk.cast::<IAccessible>() else { continue };
                (a, 0)
            } else if vt == 3 {
                // A simple element of this object.
                (acc.clone(), raw.Anonymous.Anonymous.Anonymous.lVal)
            } else {
                continue;
            };
            let id = VARIANT::from(child);
            let role = node.get_accRole(&id).ok().and_then(|r| i32::try_from(&r).ok()).unwrap_or(0);
            let state = node.get_accState(&id).ok().and_then(|r| i32::try_from(&r).ok()).unwrap_or(0);
            // Only items are skipped when invisible: a XAML menu's own inner window reads as
            // invisible even while it is on screen, and its items are inside it.
            let hidden = state & STATE_INVISIBLE != 0;
            match role {
                ROLE_TITLEBAR | ROLE_MENUBAR | ROLE_SCROLLBAR | ROLE_GRIP if in_frame => {}
                ROLE_MENUITEM | ROLE_PUSHBUTTON | ROLE_SEPARATOR if hidden => {}
                ROLE_MENUITEM | ROLE_PUSHBUTTON => {
                    let name = node.get_accName(&id).map(|b| b.to_string()).unwrap_or_default();
                    if name.trim().is_empty() {
                        continue;
                    }
                    out.push(AccItem {
                        acc: node.clone(),
                        child,
                        item: Item { text: name, enabled: state & STATE_UNAVAILABLE == 0, checked: state & STATE_CHECKED != 0, separator: false, sub: None },
                        popup: state & STATE_HASPOPUP != 0,
                    });
                }
                ROLE_SEPARATOR => out.push(AccItem {
                    acc: node.clone(),
                    child,
                    item: Item { text: String::new(), enabled: false, checked: false, separator: true, sub: None },
                    popup: false,
                }),
                _ if child == 0 => walk(&node, depth + 1, role == ROLE_WINDOW, out),
                _ => {}
            }
        }
    }
}

/// What a window says about itself to accessibility, briefly (for the test log).
fn dump_acc(hwnd: HWND) -> String {
    unsafe fn go(acc: &IAccessible, depth: usize, s: &mut String) {
        unsafe {
            let n = acc.accChildCount().unwrap_or(-1);
            s.push_str(&format!("[{n}"));
            if n > 0 && depth < 5 {
                let mut kids = vec![VARIANT::default(); n as usize];
                let mut got = 0i32;
                if AccessibleChildren(acc, 0, &mut kids, &mut got).is_ok() {
                    for v in kids.iter().take(got.max(0) as usize) {
                        let raw = v.as_raw();
                        if raw.Anonymous.Anonymous.vt != 9 {
                            s.push_str(" e");
                            continue;
                        }
                        let ptr = raw.Anonymous.Anonymous.Anonymous.pdispVal;
                        let Some(unk) = IUnknown::from_raw_borrowed(&ptr) else { continue };
                        let Ok(a) = unk.cast::<IAccessible>() else { continue };
                        let id = VARIANT::from(0);
                        let role = a.get_accRole(&id).ok().and_then(|r| i32::try_from(&r).ok()).unwrap_or(0);
                        let state = a.get_accState(&id).ok().and_then(|r| i32::try_from(&r).ok()).unwrap_or(0);
                        s.push_str(&format!(" r{role}/{state:x}"));
                        go(&a, depth + 1, s);
                    }
                }
            }
            s.push(']');
        }
    }
    let mut s = String::new();
    unsafe {
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        if AccessibleObjectFromWindow(hwnd, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p).is_err() || p.is_null() {
            return "no accessibility".into();
        }
        go(&IAccessible::from_raw(p), 0, &mut s);
    }
    s
}

/// A menu window that isn't a Windows menu appeared: read it through accessibility once it
/// has laid out its items.
fn start_acc(hwnd: HWND) {
    start_acc_with(hwnd, None);
}

fn start_acc_with(hwnd: HWND, guess: Option<RECT>) {
    ACC_POLL.with(|p| *p.borrow_mut() = Some(AccPoll { hwnd, since: Instant::now(), guess }));
    unsafe {
        SetTimer(None, 0, 15, Some(poll_acc));
    }
}

unsafe extern "system" fn poll_acc(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
        let Some((hwnd, since)) = ACC_POLL.with(|p| p.borrow().as_ref().map(|p| (p.hwnd, p.since))) else { return };
        if !IsWindow(hwnd).as_bool() {
            ACC_POLL.with(|p| p.borrow_mut().take());
            PENDING.with(|p| p.borrow_mut().take());
            return;
        }
        // It may have moved itself into place since: out of sight again.
        hide(hwnd);
        let items = read_acc(hwnd);
        if !items.iter().any(|i| !i.item.separator) {
            if since.elapsed() < ACC_WAIT {
                SetTimer(None, 0, 15, Some(poll_acc));
            } else {
                log_with(|| format!("nothing to read after {} ms: {}", since.elapsed().as_millis(), dump_acc(hwnd)));
                match ACC_POLL.with(|p| p.borrow_mut().take()).and_then(|p| p.guess) {
                    // Not a menu after all (or one with nothing to read): back as it was.
                    Some(rect) => {
                        log("no items: left as it is");
                        unhide(hwnd, own_window_place(rect).unwrap_or(rect));
                        PENDING.with(|p| {
                            if let Some(p) = p.borrow_mut().as_mut() {
                                p.stage = Stage::Place;
                            }
                        });
                        keep_clear(hwnd);
                    }
                    None => show_own(hwnd),
                }
            }
            return;
        }
        ACC_POLL.with(|p| p.borrow_mut().take());
        let stage_choose = PENDING.with(|p| match p.borrow().as_ref().map(|p| &p.stage) {
            Some(Stage::Choose { path, texts, .. }) => Some((path.clone(), texts.clone())),
            _ => None,
        });
        match stage_choose {
            None => {
                key(hwnd, VK_ESCAPE.0);
                let plain: Vec<Item> = items.iter().map(|i| Item { text: i.item.text.clone(), enabled: i.item.enabled, checked: i.item.checked, separator: i.item.separator, sub: None }).collect();
                let mut ids = Vec::new();
                let entries = to_entries(&plain, &mut Vec::new(), &mut Vec::new(), &mut ids);
                log(&format!("read {} items (accessibility)", plain.len()));
                READY.with(|r| *r.borrow_mut() = Some((entries, ids)));
                SetTimer(None, 0, 1, Some(show_glass));
            }
            Some((path, texts)) => {
                let Some(it) = items.get(path[0]).filter(|i| i.item.text == texts[0] && i.item.enabled) else {
                    log("menu changed: showing the app's own");
                    show_own(hwnd);
                    return;
                };
                if it.popup {
                    // Its submenu is the app's own: let it be seen where the menu really is.
                    log("opening a submenu: showing the app's own");
                    show_own(hwnd);
                    return;
                }
                log(&format!("choosing {:?} (accessibility)", texts));
                let _ = it.acc.accDoDefaultAction(&VARIANT::from(it.child));
                PENDING.with(|p| p.borrow_mut().take());
                sweep_later(800);
            }
        }
    }
}

/// Gives up on showing this menu as glass: closes the hidden one and asks the app for its menu
/// again, this time left as it is.
fn show_own(hwnd: HWND) {
    key(hwnd, VK_ESCAPE.0);
    // The app may show this same window again.
    if let Some((_, made_layered)) = HIDDEN.with(|h| {
        let mut h = h.borrow_mut();
        h.iter().position(|(w, _)| *w == hwnd.0 as isize).map(|i| h.remove(i))
    }) {
        solid(hwnd, made_layered);
    }
    let again = PENDING.with(|p| p.borrow_mut().take().map(|p| (p.key, p.at)));
    if let Some((k, at)) = again {
        log("showing the app's own menu");
        crate::tray::click(&k, crate::tray::Click::Right, at);
    }
}

#[test]
fn an_apps_own_menu_opens_clear_of_the_icons() {
    let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
    // At the mouse, over the hidden icons' panel (its top at 1200).
    let menu = RECT { left: 2300, top: 1000, right: 2500, bottom: 1250 };
    assert_eq!(clear_of_icons(menu, 2290, 1200, false, screen, 12), RECT { left: 2190, top: 938, right: 2390, bottom: 1188 });
    // Kept on the screen at the side, and at the top when it's taller than the room there is.
    assert_eq!(clear_of_icons(menu, 2550, 1200, false, screen, 12).right, 2548);
    assert_eq!(clear_of_icons(menu, 2290, 200, false, screen, 12).top, 12);
    // Below the bar at the top, and kept above the bottom of the screen when it's long.
    assert_eq!(clear_of_icons(menu, 2290, 32, true, screen, 12).top, 44);
    assert_eq!(clear_of_icons(menu, 2290, 1300, true, screen, 12).bottom, 1428);
    let tall = RECT { bottom: menu.top + 1420, ..menu };
    assert_eq!(clear_of_icons(tall, 2290, 32, true, screen, 12).top, 12);
    // A window that may not be the menu: only when it's over the icons and fits above them.
    let over = |menu, top| clear_if_over(menu, clear_of_icons(menu, 2290, top, false, screen, 12), top, false);
    assert_eq!(over(menu, 1200), Some(RECT { left: 2190, top: 938, right: 2390, bottom: 1188 }));
    assert_eq!(over(menu, 1250), None);
    assert_eq!(over(menu, 200), None);
    // Icons in the bar at the top (its bottom at 38): below them, and only if it's over the bar.
    let up = RECT { left: 2300, top: 20, right: 2500, bottom: 270 };
    let to = clear_of_icons(up, 2290, 38, true, screen, 12);
    assert_eq!(to, RECT { left: 2190, top: 50, right: 2390, bottom: 300 });
    assert_eq!(clear_if_over(up, to, 38, true), Some(to));
    assert_eq!(clear_if_over(to, to, 38, true), None);
    // A dock at the side passes the screen's bottom.
    assert_eq!(clear_of_icons(menu, 40, 1440, false, screen, 12), menu);
}

#[test]
fn another_click_lets_go_of_the_menu_before() {
    let menu = OwnWindow { hwnd: HWND::default(), since: Instant::now(), moves: 0, seen: RECT::default(), asked: None };
    OWN.with(|o| *o.borrow_mut() = Some(menu));
    expect(None);
    assert!(OWN.with(|o| o.borrow().is_none()));
}
