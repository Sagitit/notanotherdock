use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    
};
pub const ID: i32 = 0x5343;
pub const TOGGLE: u32 = WM_APP + 116;
thread_local! {
    static ACTIVE:RefCell<(String,u32)>=RefCell::new(("off".into(),0));
    static TAP:RefCell<super::Tap>=RefCell::default();
    /// The shortcut the user was last told is taken.
    static TOLD:RefCell<Option<String>>=const { RefCell::new(None) };
}

fn change(active: &mut String, key: &str, mut bind: impl FnMut(&str) -> bool) -> bool {
    if active == key {
        return true;
    }
    if bind(key) {
        *active = key.into();
        true
    } else {
        if !bind(active) {
            *active = "off".into();
        }
        false
    }
}

#[test]
fn failed_registration_can_retry_the_same_key() {
    let mut active = "alt_space".to_string();
    let mut calls = vec![];
    assert!(!change(&mut active, "ctrl_space", |key| {
        calls.push(key.to_owned());
        key == "alt_space"
    }));
    assert_eq!(calls, ["ctrl_space", "alt_space"]);
    assert_eq!(active, "alt_space");
    assert!(change(&mut active, "ctrl_space", |_| true));
    assert_eq!(active, "ctrl_space");
}

pub fn configure(hwnd: HWND, key: &str) {
    let failed = ACTIVE.with_borrow_mut(|(active, thread)| unsafe {
        let mut registered = active != "off";
        !change(active, key, |key| {
            if *thread != 0 {
                let _ = PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0));
                *thread = 0;
            } else if registered {
                let _ = UnregisterHotKey(hwnd, ID);
            }
            registered = false;
            let mods = match key {
                "win" => {
                    // A busy graphics or settings thread must never delay keyboard input.
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let Ok(module) = GetModuleHandleW(None) else {
                            return;
                        };
                        let Ok(hook) = SetWindowsHookExW(
                            WH_KEYBOARD_LL,
                            Some(keyboard),
                            HINSTANCE(module.0),
                            0,
                        ) else {
                            return;
                        };
                        let mut msg = MSG::default();
                        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                        if tx.send(GetCurrentThreadId()).is_ok() {
                            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                                DispatchMessageW(&msg);
                            }
                        }
                        let _ = UnhookWindowsHookEx(hook);
                    });
                    *thread = rx
                        .recv_timeout(std::time::Duration::from_secs(1))
                        .unwrap_or_default();
                    return *thread != 0;
                }
                "alt_space" => MOD_ALT,
                "ctrl_space" => MOD_CONTROL,
                "ctrl_alt_space" => MOD_CONTROL | MOD_ALT,
                _ => return true,
            };
            RegisterHotKey(hwnd, ID, mods | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok()
        })
    });
    if !failed {
        TOLD.set(None);
    } else if TOLD.replace(Some(key.into())).as_deref() != Some(key) {
        crate::diagnostics::fault(crate::diagnostics::Fault::SettingsApply);
        // Said once, and on a thread of its own: the dock carries on meanwhile.
        std::thread::spawn(|| unsafe {
            MessageBoxW(
                HWND::default(),
                &windows::core::HSTRING::from(crate::lang::t("This shortcut is unavailable. Choose another in Settings > Search.")),
                &windows::core::HSTRING::from(crate::lang::t("Dock search")),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            );
        });
    }
}

unsafe extern "system" fn keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let event = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let win = matches!(event.vkCode, 91 | 92);
            if !event.flags.contains(LLKHF_INJECTED) {
                let modified = win
                    && down
                    && [VK_CONTROL, VK_MENU, VK_SHIFT]
                        .iter()
                        .any(|v| GetAsyncKeyState(v.0 as i32) < 0);
                // Neither was down until now: a new press, not the key repeating.
                let fresh = win && down && [VK_LWIN, VK_RWIN].iter().all(|v| GetAsyncKeyState(v.0 as i32) >= 0);
                if TAP.with_borrow_mut(|tap| tap.event(event.vkCode, down, modified, fresh)) {
                    // The original Win down goes through so every chord is native. For a
                    // tap, precede its release with an unassigned virtual key to mask Start.
                    let key = |vk, flags| INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT {
                                wVk: VIRTUAL_KEY(vk),
                                dwFlags: flags,
                                ..Default::default()
                            },
                        },
                    };
                    let sequence = [
                        key(0xe8, KEYBD_EVENT_FLAGS(0)),
                        key(0xe8, KEYEVENTF_KEYUP),
                        key(event.vkCode as u16, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
                    ];
                    if SendInput(&sequence, size_of::<INPUT>() as i32) == 3 {
                        let _ = PostMessageW(crate::controller(), TOGGLE, WPARAM(0), LPARAM(0));
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}
