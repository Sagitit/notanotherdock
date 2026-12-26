//! Win+T, Windows' own shortcut to the taskbar, goes to the dock while the dock stands in for
//! the taskbar (and only then). Pressed again, it goes on to the top bar and desktop widgets.
//! Windows won't give Win+T to `RegisterHotKey`, so a keyboard hook takes it.

use std::cell::Cell;
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The hook's thread, while it runs.
static THREAD: Mutex<u32> = Mutex::new(0);

pub fn set(on: bool) {
    let Ok(mut thread) = THREAD.lock() else { return };
    if on == (*thread != 0) {
        return;
    }
    if !on {
        unsafe {
            let _ = PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        *thread = 0;
        return;
    }
    // On a thread of its own: a busy dock must never delay typing.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keys), HINSTANCE(module.0), 0) else { return };
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        if tx.send(GetCurrentThreadId()).is_ok() {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                DispatchMessageW(&msg);
            }
        }
        let _ = UnhookWindowsHookEx(hook);
    });
    *thread = rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap_or_default();
}

/// What a key does: (taken from Windows, goes to the dock). `held` is whether T is already ours.
fn decide(key: u32, down: bool, win: bool, other: bool, held: bool) -> (bool, bool) {
    if key != VK_T.0 as u32 {
        return (false, false);
    }
    match (down, held) {
        (true, true) => (true, false),
        (true, false) if win && !other => (true, true),
        (false, true) => (true, false),
        _ => (false, false),
    }
}

unsafe extern "system" fn keys(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    thread_local!(static HELD: Cell<bool> = const { Cell::new(false) });
    unsafe {
        if code != HC_ACTION as i32 {
            return CallNextHookEx(None, code, wp, lp);
        }
        let event = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let held = |keys: &[VIRTUAL_KEY]| keys.iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
        let (take, go) = decide(event.vkCode, down, held(&[VK_LWIN, VK_RWIN]), held(&[VK_CONTROL, VK_MENU, VK_SHIFT]), HELD.get());
        // Others still hear of it (so the dock's own Win tap doesn't count the Win key alone).
        let next = CallNextHookEx(None, code, wp, lp);
        if !take {
            return next;
        }
        HELD.set(down);
        if go {
            // A key nothing uses, so letting go of Win doesn't open Start.
            let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xe8), dwFlags: flags, ..Default::default() } } };
            SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
            let _ = PostMessageW(crate::controller(), super::WM_APP_TO_DOCK, WPARAM(0), LPARAM(0));
        }
        LRESULT(1)
    }
}

#[test]
fn only_win_t_is_taken_and_only_once_a_press() {
    let t = VK_T.0 as u32;
    assert_eq!(decide(t, true, true, false, false), (true, true));
    // Held down, then let go.
    assert_eq!(decide(t, true, true, false, true), (true, false));
    assert_eq!(decide(t, false, false, false, true), (true, false));
    // A plain T, Win+Shift+T and other keys stay Windows' and the apps'.
    assert_eq!(decide(t, true, false, false, false), (false, false));
    assert_eq!(decide(t, false, false, false, false), (false, false));
    assert_eq!(decide(t, true, true, true, false), (false, false));
    assert_eq!(decide(VK_E.0 as u32, true, true, false, false), (false, false));
}
