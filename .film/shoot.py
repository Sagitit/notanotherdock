# TEMPORARY, in the filmed builds only: while the file HARBOR_SHOOT names is there, the glass
# stays as it is and the dock's windows are let into screenshots. So a picture can show what
# glass that copies the screen (recordings switch off) really showed.
p = "src/liquid.rs"
s = open(p, encoding="utf-8").read()
at = s.index("pub fn on_message(hwnd: HWND) {")
line = "f.waiting.store(false, Ordering::Release);"
i = s.index(line, at) + len(line)
s = s[:i] + "\n    if shoot() { while f.pool.TryGetNextFrame().is_ok() {} return; }" + s[i:]
s += r'''
unsafe extern "system" fn shoot_each(hwnd: HWND, list: LPARAM) -> windows::Win32::Foundation::BOOL {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowDisplayAffinity, GetWindowThreadProcessId, SetWindowDisplayAffinity, WDA_NONE};
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let mut affinity = 0;
        if pid == std::process::id() && GetWindowDisplayAffinity(hwnd, &mut affinity).is_ok() && affinity != 0 && SetWindowDisplayAffinity(hwnd, WDA_NONE).is_ok() {
            (*(list.0 as *mut Vec<isize>)).push(hwnd.0 as isize);
        }
    }
    true.into()
}

fn shoot() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE};
    thread_local! { static OPENED: std::cell::RefCell<Option<Vec<isize>>> = const { std::cell::RefCell::new(None) }; }
    let on = std::env::var_os("HARBOR_SHOOT").is_some_and(|f| std::path::Path::new(&f).exists());
    OPENED.with(|o| {
        let mut o = o.borrow_mut();
        if on && o.is_none() {
            let mut list: Vec<isize> = Vec::new();
            unsafe { let _ = EnumWindows(Some(shoot_each), LPARAM(&mut list as *mut _ as isize)); }
            crate::health::log(&format!("shoot: {} windows let in", list.len()));
            *o = Some(list);
        } else if !on && let Some(list) = o.take() {
            for h in list {
                unsafe { let _ = SetWindowDisplayAffinity(HWND(h as *mut _), WDA_EXCLUDEFROMCAPTURE); }
            }
        }
    });
    on
}
'''
open(p, "w", encoding="utf-8").write(s)
