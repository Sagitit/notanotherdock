//! Everything about apps and their windows: finding open windows the way the taskbar does,
//! working out which app each belongs to, launching, switching, minimizing and closing.

use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const APPS_FOLDER: &str = "shell:AppsFolder\\";

/// PKEY_AppUserModel_ID: the ID Windows uses to group a window under an app on the taskbar.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
    pid: 5,
};

/// What a pinned entry points at, used to match it with open windows.
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub exe: Option<String>,   // lowercase full path
    pub aumid: Option<String>, // lowercase app ID
    /// Program file name, e.g. "discord.exe". Catches apps started through an updater
    /// (Discord, Slack, Teams...) whose shortcut points at Update.exe.
    pub exe_name: Option<String>,
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

#[derive(Clone, Debug)]
pub struct WinInfo {
    pub hwnd: HWND,
    pub pid: u32,
    pub exe: String,           // lowercase
    pub aumid: Option<String>, // lowercase
    pub packaged: bool,        // a Store/packaged app: launch it through shell:AppsFolder
    pub aumid_raw: Option<String>,
    pub exe_raw: String,
}

#[derive(Clone, Default)]
struct ProcInfo {
    exe: String,
    packaged_aumid: Option<String>,
}

#[derive(Default)]
pub struct WindowScanner {
    procs: HashMap<u32, ProcInfo>,
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn known_folder_path(id: &GUID) -> Option<std::path::PathBuf> {
    let raw = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.ok()?;
    let path = pwstr_take(raw);
    (!path.is_empty()).then(|| path.into())
}

fn pwstr_take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

/// Works out the program / app ID behind a pinned path (.exe, .lnk or shell:AppsFolder\ID).
pub fn resolve_target(path: &str) -> Target {
    let p = path.trim();
    // (Checked slicing: a path with non-English letters may not split at that byte.)
    if p.len() > APPS_FOLDER.len() && p.get(..APPS_FOLDER.len()).is_some_and(|h| h.eq_ignore_ascii_case(APPS_FOLDER)) {
        return Target { exe: None, aumid: Some(p[APPS_FOLDER.len()..].to_lowercase()), exe_name: None };
    }
    if p.to_lowercase().ends_with(".lnk") {
        // Each dock asks on every refresh: read a shortcut again only when the file changed.
        thread_local! {
            static SHORTCUTS: std::cell::RefCell<HashMap<String, (Option<FileStamp>, Target)>> = std::cell::RefCell::new(HashMap::new());
        }
        let stamp = file_stamp(p);
        if let Some(t) = SHORTCUTS.with(|s| s.borrow().get(p).filter(|(when, _)| stamp.is_some() && *when == stamp).map(|(_, t)| t.clone())) {
            return t;
        }
        let t = resolve_shortcut(p).unwrap_or_default();
        SHORTCUTS.with(|s| {
            let mut s = s.borrow_mut();
            if s.len() > 256 {
                s.clear();
            }
            s.insert(p.to_string(), (stamp, t.clone()));
        });
        return t;
    }
    let exe = expand_env(p).to_lowercase();
    Target { exe_name: Some(file_name(&exe)), exe: Some(exe), aumid: None }
}

fn expand_env(p: &str) -> String {
    if !p.contains('%') {
        return p.to_string();
    }
    let src = wide(p);
    let mut buf = vec![0u16; 1024];
    let n = unsafe { windows::Win32::System::Environment::ExpandEnvironmentStringsW(PCWSTR(src.as_ptr()), Some(&mut buf)) };
    if n == 0 || n as usize > buf.len() {
        return p.to_string();
    }
    String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
}

// Squirrel shortcuts commonly pass a quoted executable name containing spaces.
// Split only the option we need, preserving its quoted value.
fn process_start_name(args: &str) -> Option<String> {
    let mut rest = args.trim_start();
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let option = &rest[..end];
        rest = rest[end..].trim_start();
        if option.eq_ignore_ascii_case("--processStart") {
            let value = if let Some(quoted) = rest.strip_prefix('"') {
                quoted.split_once('"')?.0
            } else {
                rest.split_whitespace().next()?
            };
            return (!value.is_empty()).then(|| file_name(value));
        }
    }
    None
}

fn resolve_shortcut(path: &str) -> Option<Target> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        let mut exe = None;
        if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_ok() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
            if len > 0 {
                exe = Some(String::from_utf16_lossy(&buf[..len]).to_lowercase());
            }
        }
        let mut aumid = None;
        if let Ok(store) = link.cast::<IPropertyStore>() {
            if let Ok(v) = store.GetValue(&PKEY_APP_USER_MODEL_ID) {
                if let Ok(s) = PropVariantToStringAlloc(&v) {
                    let s = pwstr_take(s);
                    if !s.is_empty() {
                        aumid = Some(s.to_lowercase());
                    }
                }
            }
        }
        let mut exe_name = exe.as_deref().map(file_name);
        let mut args = [0u16; 1024];
        if link.GetArguments(&mut args).is_ok() {
            let len = args.iter().position(|&c| c == 0).unwrap_or(0);
            let args = String::from_utf16_lossy(&args[..len]);
            if let Some(name) = process_start_name(&args) { exe_name = Some(name); }
        }
        Some(Target { exe, aumid, exe_name })
    }
}

// VerQueryValue returns an interior pointer. Resolve it back into the
// original allocation and decode bytes without assuming u16 alignment.
fn version_bytes(data: &[u8], address: usize, len: usize) -> Option<&[u8]> {
    let start = address.checked_sub(data.as_ptr() as usize)?;
    data.get(start..start.checked_add(len)?)
}

#[test]
fn version_metadata_stays_inside_its_buffer() {
    let data = [0, 1, 2, 3];
    let base = data.as_ptr() as usize;
    assert_eq!(version_bytes(&data, base + 1, 2), Some(&data[1..3]));
    assert!(version_bytes(&data, 0, 4).is_none());
    assert!(version_bytes(&data, base + 2, 4).is_none());
    assert!(version_bytes(&data, base + 1, usize::MAX).is_none());
}

/// Whether `exe` is the Windows program that draws the frame around Store apps' windows.
pub fn frames_store_apps(exe: &str) -> bool {
    file_name(exe).eq_ignore_ascii_case("ApplicationFrameHost.exe")
}

#[test]
fn the_frame_around_store_apps_is_known_by_its_file() {
    assert!(frames_store_apps(r"C:\Windows\System32\ApplicationFrameHost.exe"));
    assert!(!frames_store_apps(r"C:\Apps\Notepad.exe"));
}

/// A friendly name for a program: its "File description", or else its file name.
pub fn friendly_name(exe_path: &str) -> String {
    let fallback = || {
        let stem = std::path::Path::new(exe_path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut c = stem.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => stem,
        }
    };
    unsafe {
        let path = HSTRING::from(exe_path);
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return fallback();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(&path, 0, size, data.as_mut_ptr() as *mut _).is_err() {
            return fallback();
        }
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr() as *const _, w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len).as_bool() || len < 4 {
            return fallback();
        }
        let Some(pair) = version_bytes(&data, ptr as usize, 4) else { return fallback() };
        let lang = u16::from_le_bytes([pair[0], pair[1]]);
        let cp = u16::from_le_bytes([pair[2], pair[3]]);
        let key = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang, cp));
        if VerQueryValueW(data.as_ptr() as *const _, &key, &mut ptr, &mut len).as_bool() && len > 1 {
            let Some(bytes) = (len as usize).checked_mul(2)
                .and_then(|n| version_bytes(&data, ptr as usize, n)) else { return fallback() };
            let words = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).take_while(|&c| c != 0);
            let s = char::decode_utf16(words).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect::<String>().trim().to_owned();
            if !s.is_empty() {
                return s;
            }
        }
        fallback()
    }
}

/// Display name for a Store app, e.g. "Calculator".
pub fn shell_display_name(parse_name: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(parse_name), None).ok()?;
        let s = pwstr_take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?);
        (!s.is_empty()).then_some(s)
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn is_explorer(exe: &str) -> bool {
    exe.rsplit(['\\', '/']).next().is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
}

const FILE_OPERATION_CLASS: &str = "OperationStatusWindow";

fn app_window_class(exe: &str, class: &str) -> bool {
    if is_explorer(exe) {
        // Keep regular folder windows and real transfers in Explorer's previews.
        return matches!(class, "CabinetWClass" | "ExploreWClass" | FILE_OPERATION_CLASS);
    }
    !matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow")
}

pub fn is_explorer_transfer(hwnd: HWND) -> bool {
    class_name(hwnd) == FILE_OPERATION_CLASS && is_explorer(&window_exe(hwnd))
}

pub fn can_restore_from_tray(path: &str) -> bool {
    // The shell runs even with no folder windows open. In that case, launch Explorer normally.
    path.to_ascii_lowercase().ends_with(".exe") && !is_explorer(path)
}

/// BitChord keeps rendering paused until its own tray action changes its visibility state.
pub fn requires_tray_activation(exe: &str) -> bool {
    exe.rsplit(['\\', '/']).next().is_some_and(|name| name.eq_ignore_ascii_case("BitChord.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squirrel_process_start_preserves_quoted_names() {
        assert_eq!(process_start_name(r#"--processStart "My App.exe" --other"#).as_deref(), Some("my app.exe"));
        assert_eq!(process_start_name("--other value --PROCESSSTART Discord.exe").as_deref(), Some("discord.exe"));
        assert_eq!(process_start_name(r#"--processStart "unfinished"#), None);
        assert_eq!(process_start_name("--processStart"), None);
    }

    #[test]
    fn explorer_groups_folders_and_transfers_but_ignores_shell_helpers() {
        let explorer = r"C:\WINDOWS\Explorer.EXE";
        assert!(app_window_class(explorer, "CabinetWClass"));
        assert!(app_window_class(explorer, "ExploreWClass"));
        assert!(!app_window_class(explorer, "MS_WebcheckMonitor"));
        assert!(app_window_class(explorer, "OperationStatusWindow"));
        assert!(app_window_class(r"C:\Apps\Chat.exe", "ChatWindow"));
    }

    #[test]
    fn explorer_does_not_restore_hidden_shell_windows() {
        assert!(!can_restore_from_tray(r"C:\Windows\Explorer.EXE"));
        assert!(can_restore_from_tray(r"C:\Apps\Chat.EXE"));
        assert!(!can_restore_from_tray(r"C:\Apps\Chat.lnk"));
    }

}

pub(crate) fn window_aumid(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let v = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let s = pwstr_take(PropVariantToStringAlloc(&v).ok()?);
        (!s.is_empty()).then_some(s)
    }
}

/// The program file a window belongs to.
pub fn window_exe(hwnd: HWND) -> String {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 { String::new() } else { process_info(pid).exe }
}

pub fn plays_for(pid: u32, app: &str) -> bool {
    if pid == 0 || app.is_empty() { return false; }
    let info = process_info(pid);
    info.packaged_aumid.as_deref().is_some_and(|id| id.eq_ignore_ascii_case(app))
        || (!info.exe.is_empty() && (info.exe.eq_ignore_ascii_case(app)
            || file_name(&info.exe).eq_ignore_ascii_case(app)))
}

/// The programs that can be behind a player that gives Windows an ID of its own
/// ("in.bitchord.desktop") instead of its file name: the one its window belongs to and the one
/// its Start menu entry opens (that can be a starter, and the window can be closed to the tray).
/// None for Store apps and plain file names, which `plays_for` knows by themselves.
pub fn player_programs(app: &str) -> Vec<String> {
    thread_local! {
        static KNOWN: std::cell::RefCell<Vec<(String, Vec<String>, std::time::Instant)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    if app.is_empty() || app.contains('!') || app.to_ascii_lowercase().ends_with(".exe") {
        return Vec::new();
    }
    // Asked for every second or two while it plays: look again only now and then.
    let known = KNOWN.with_borrow_mut(|k| {
        k.retain(|(_, _, at)| at.elapsed().as_secs() < 10);
        k.iter().find(|(id, ..)| id == app).map(|(_, exes, _)| exes.clone())
    });
    known.unwrap_or_else(|| {
        let window = player_window(app).and_then(|w| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
            Some(process_info(pid).exe).filter(|e| !e.is_empty())
        });
        let mut exes: Vec<String> = window.into_iter().chain(start_menu_program(app)).collect();
        exes.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        // Nothing yet (it's still opening): look again next time.
        if !exes.is_empty() {
            KNOWN.with_borrow_mut(|k| k.push((app.to_string(), exes.clone(), std::time::Instant::now())));
        }
        exes
    })
}

fn start_menu_program(app: &str) -> Option<String> {
    /// PKEY_Link_TargetParsingPath: the program an entry in Start opens.
    const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!("{APPS_FOLDER}{app}")), None).ok()?;
        let p = item.GetString(&TARGET).ok()?;
        let path = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        path.filter(|p| p.to_ascii_lowercase().ends_with(".exe"))
    }
}

/// Whether there's an app by this id in the list of apps. (Asked before opening one: for an id
/// that isn't there Windows answers with an error box.)
pub fn app_exists(id: &str) -> bool {
    !id.is_empty() && unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(format!("{APPS_FOLDER}{id}")), None) }.is_ok()
}

/// Whether process `pid` runs the program at this full path. (Not only its file name: a
/// browser of another make can be called chrome.exe too.)
pub fn runs(pid: u32, exe: &str) -> bool {
    pid != 0 && !exe.is_empty() && process_info(pid).exe.eq_ignore_ascii_case(exe)
}

/// The full path of the program process `pid` runs (empty if Windows won't say).
pub fn exe_of(pid: u32) -> String {
    process_info(pid).exe
}

fn process_info(pid: u32) -> ProcInfo {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return ProcInfo::default();
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let exe = if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        let mut alen = buf.len() as u32;
        let packaged_aumid = if GetApplicationUserModelId(h, &mut alen, PWSTR(buf.as_mut_ptr())) == ERROR_SUCCESS && alen > 1 {
            Some(String::from_utf16_lossy(&buf[..(alen - 1) as usize]))
        } else {
            None
        };
        let _ = CloseHandle(h);
        ProcInfo { exe, packaged_aumid }
    }
}

/// Is this a window the taskbar would show a button for?
pub fn is_dock_settings(hwnd: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)); }
    pid == std::process::id() && class_name(hwnd) == "HarborDockSettings"
}

pub fn is_app_window(hwnd: HWND, own_pid: u32) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() && is_dock_settings(hwnd) { return true; }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let app_window = ex & WS_EX_APPWINDOW.0 != 0;
        if !app_window {
            if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
                return false;
            }
            if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return false;
            }
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok() && cloaked != 0 {
            return false;
        }
        if GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Not Another Dock's own windows are part of the dock, except Settings: it's a window like
        // any app's, so it shows on the dock while open (the Windows taskbar may be hidden).
        if pid == own_pid && class_name(hwnd) != "HarborDockSettings" {
            return false;
        }
        true
    }
}

/// The desktop or the taskbar (clicking these means "no app in front").
pub fn is_desktop(hwnd: HWND) -> bool {
    hwnd == unsafe { GetDesktopWindow() } || matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// The windows Win+D would put away with the display each is on, topmost first.
pub fn open_windows() -> Vec<HWND> {
    unsafe extern "system" fn look(hwnd: HWND, tops: LPARAM) -> BOOL {
        unsafe {
            let tops = &mut *(tops.0 as *mut Vec<HWND>);
            let can_minimize = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_MINIMIZEBOX.0 != 0;
            if can_minimize && !IsIconic(hwnd).as_bool() && is_app_window(hwnd, std::process::id()) {
                tops.push(hwnd);
            }
            TRUE
        }
    }
    let mut tops: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&mut tops as *mut _ as isize));
    }
    tops
}

/// The apps' windows that are minimized.
pub fn minimized_windows() -> Vec<HWND> {
    unsafe extern "system" fn look(hwnd: HWND, found: LPARAM) -> BOOL {
        unsafe {
            if IsIconic(hwnd).as_bool() && is_app_window(hwnd, std::process::id()) {
                (*(found.0 as *mut Vec<HWND>)).push(hwnd);
            }
            TRUE
        }
    }
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(look), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

/// Has Win+D put `hwnd` away? A window that can't be minimized (one with a dialog open) stays, and
/// the desktop comes up over it.
pub fn put_away(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd).as_bool() { return true; }
        let mut above = hwnd;
        for _ in 0..512 {
            above = GetWindow(above, GW_HWNDPREV).unwrap_or_default();
            if above.is_invalid() { break; }
            if matches!(class_name(above).as_str(), "Progman" | "WorkerW") && visible_bounds(above).is_some_and(|d| {
                visible_bounds(hwnd).is_some_and(|w| d.left < w.right && d.right > w.left && d.top < w.bottom && d.bottom > w.top)
            }) { return true; }
        }
        false
    }
}

/// Is everything minimized, with only the desktop left (as after Win+D)? `front`: the window in
/// front.
pub fn desktop_showing(front: HWND) -> bool {
    if !front.is_invalid() && !matches!(class_name(front).as_str(), "Progman" | "WorkerW") {
        return false;
    }
    open_windows().is_empty()
}

/// Where a window really is on screen (without the invisible resize border), or None if
/// it is minimized, hidden or cloaked (e.g. on another virtual desktop).
pub fn visible_bounds(hwnd: HWND) -> Option<RECT> {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok() && cloaked != 0 {
            return None;
        }
        let mut r = RECT::default();
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err() {
            GetWindowRect(hwnd, &mut r).ok()?;
        }
        Some(r)
    }
}

/// For a Store app window hosted by ApplicationFrameHost, find the real app's process.
fn hosted_core_window_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Ctx {
        frame_pid: u32,
        found: Option<u32>,
    }
    unsafe extern "system" fn cb(child: HWND, lp: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lp.0 as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(child, Some(&mut pid)) };
        if pid != ctx.frame_pid && class_name(child) == "Windows.UI.Core.CoreWindow" {
            ctx.found = Some(pid);
            return FALSE;
        }
        TRUE
    }
    let mut ctx = Ctx { frame_pid, found: None };
    unsafe {
        let _ = EnumChildWindows(frame, Some(cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.found
}

impl WindowScanner {
    /// Lists app windows, topmost first.
    pub fn scan(&mut self) -> Vec<WinInfo> {
        // One scan serves every dock refreshing for the same change.
        thread_local! {
            static LAST: std::cell::RefCell<Option<(std::time::Instant, Vec<WinInfo>)>> = const { std::cell::RefCell::new(None) };
        }
        if let Some(wins) = LAST.with(|l| l.borrow().as_ref().filter(|(t, _)| t.elapsed().as_millis() < 60).map(|(_, w)| w.clone())) {
            return wins;
        }
        let wins = self.scan_now();
        LAST.with(|l| *l.borrow_mut() = Some((std::time::Instant::now(), wins.clone())));
        wins
    }

    pub fn scan_now(&mut self) -> Vec<WinInfo> {
        let mut hwnds: Vec<HWND> = Vec::new();
        unsafe extern "system" fn collect(hwnd: HWND, lp: LPARAM) -> BOOL {
            unsafe { (*(lp.0 as *mut Vec<HWND>)).push(hwnd) };
            TRUE
        }
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut hwnds as *mut _ as isize));
        }
        self.procs.clear();
        hwnds.into_iter().filter_map(|hwnd| self.inspect(hwnd)).collect()
    }

    pub(crate) fn inspect(&mut self, hwnd: HWND) -> Option<WinInfo> {
        if !is_app_window(hwnd, std::process::id()) {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let mut info = self.proc_cached(pid);

        if info.exe.to_lowercase().ends_with("\\applicationframehost.exe") {
            if let Some(app_pid) = hosted_core_window_pid(hwnd, pid) {
                info = self.proc_cached(app_pid);

            }
        }
        if !app_window_class(&info.exe, &class_name(hwnd)) {
            return None;
        }
        let prop_aumid = window_aumid(hwnd);
        let packaged = info.packaged_aumid.is_some();
        let aumid_raw = info.packaged_aumid.clone().or(prop_aumid);
        Some(WinInfo {
            hwnd, pid,
            exe: info.exe.to_lowercase(),
            aumid: aumid_raw.as_ref().map(|s| s.to_lowercase()),
            packaged,
            aumid_raw,
            exe_raw: info.exe.clone(),
        })
    }

    fn proc_cached(&mut self, pid: u32) -> ProcInfo {
        if let Some(info) = self.procs.get(&pid) { return info.clone(); }
        let info = process_info(pid);
        if !info.exe.is_empty() || info.packaged_aumid.is_some() { self.procs.insert(pid, info.clone()); }
        info
    }
}

/// A program that comes with Windows, by its full path in the system folder (System32): never
/// looked up by name, which could find a same-named program in the current folder first.
pub fn system_program(name: &str) -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buf)) } as usize;
    let dir = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { r"C:\Windows\System32".to_string() };
    format!(r"{dir}\{name}")
}

/// Opens a program, file or link. On a thread of its own: Windows can take a while to start
/// some apps (Steam…) and handles messages meanwhile, which the dock, busy waiting, would miss
/// (it then thought the mouse was still on it).
pub fn launch(path: &str, args: &str) {
    launch_with_success(path, args, || {});
}

pub(crate) fn launch_with_success(path: &str, args: &str, success: impl FnOnce() + Send + 'static) {
    launch_in(path, args, "", success);
}

// Use the desktop's existing Explorer instance so Windows attributes launched
// processes to the shell. Resolve it per launch in case Explorer restarted.
pub(crate) unsafe fn desktop_view() -> Result<IShellView> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let empty = VARIANT::default();
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()
    }
}

unsafe fn desktop_shell() -> Result<IShellDispatch2> {
    unsafe {
        let background: IDispatch = desktop_view()?.GetItemObject(SVGIO_BACKGROUND)?;
        let folder: IShellFolderViewDual = background.cast()?;
        folder.Application()?.cast()
    }
}

fn open_target(path: &str, args: &str, dir: &str, com: bool) -> std::result::Result<(), u32> {
    unsafe {
        if com && let Ok(shell) = desktop_shell() {
            let _ = CoAllowSetForegroundWindow(&shell, None);
            let optional = |s: &str| if s.is_empty() { VARIANT::default() } else { VARIANT::from(s) };
            // Never replay a dispatched request. An ambiguous COM error could
            // otherwise start a second copy or repeat a user prompt.
            return shell.ShellExecute(&BSTR::from(path), &optional(args), &optional(dir),
                &VARIANT::from("open"), &VARIANT::from(SW_SHOWNORMAL.0))
                .map_err(|e| e.code().0 as u32);
        }
        // No desktop shell (e.g. Explorer is restarting). Retain direct launch.
        let file = HSTRING::from(path);
        let params = HSTRING::from(args);
        let cwd = HSTRING::from(dir);
        let optional = |s: &HSTRING| if s.is_empty() { PCWSTR::null() } else { PCWSTR(s.as_ptr()) };
        let result = ShellExecuteW(None, w!("open"), &file, optional(&params), optional(&cwd), SW_SHOWNORMAL).0 as usize;
        if result > 32 { Ok(()) } else { Err(result as u32) }
    }
}

/// The part before the colon, if this is an address some app has to take (and not a file, a
/// folder or a place in the shell).
fn scheme(target: &str) -> Option<&str> {
    let (scheme, _) = target.split_once(':')?;
    let named = scheme.len() > 1 && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b));
    (named && !scheme.eq_ignore_ascii_case("shell")).then_some(scheme)
}

/// What Windows says opens `of` (a scheme, or a file's ending).
fn opener(of: &str, flags: ASSOCF, what: ASSOCSTR) -> Option<String> {
    let of = HSTRING::from(of);
    let mut out = [0u16; 600];
    let mut len = out.len() as u32;
    unsafe { AssocQueryStringW(flags, what, &of, w!("open"), PWSTR(out.as_mut_ptr()), &mut len).ok().ok()? };
    let said = String::from_utf16_lossy(&out[..(len as usize).saturating_sub(1).min(out.len())]);
    (!said.is_empty()).then_some(said)
}

/// True if there's an app for this address. (Without one, Windows answers with an error box.)
pub fn has_app(target: &str) -> bool {
    scheme(target).is_none_or(|s| opener(s, ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME).is_some())
}

/// Starts the calendar app: Outlook's calendar, or whatever opens calendar files. False if this PC
/// has neither.
pub fn open_calendar_app() -> bool {
    if has_app("outlookcal:") {
        launch("outlookcal:", "");
        return true;
    }
    if let Some(id) = opener(".ics", ASSOCF_NONE, ASSOCSTR_APPID) {
        launch(&format!("{APPS_FOLDER}{id}"), "");
        return true;
    }
    let exe = opener(".ics", ASSOCF_NONE, ASSOCSTR_EXECUTABLE).filter(|e| {
        let name = std::path::Path::new(e).file_name().map(|n| n.to_string_lossy().to_lowercase());
        name.is_some_and(|n| !["openwith.exe", "notepad.exe", "rundll32.exe", "launchwinapp.exe"].contains(&n.as_str()))
    });
    exe.inspect(|e| launch(e, "")).is_some()
}

#[test]
fn only_addresses_are_asked_about() {
    assert_eq!(scheme("ms-clock:"), Some("ms-clock"));
    assert_eq!(scheme("https://example.org"), Some("https"));
    assert_eq!(scheme(r"C:\Windows\explorer.exe"), None);
    assert_eq!(scheme(r"shell:AppsFolder\x"), None);
    assert_eq!(scheme("osk.exe"), None);
}

pub(crate) fn launch_in(path: &str, args: &str, dir: &str, success: impl FnOnce() + Send + 'static) {
    use crate::diagnostics::{self, Operation, Outcome};
    let explorer = std::path::Path::new(path).file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"));
    let activity = diagnostics::begin_activity(if explorer { Operation::ExplorerLaunch } else { Operation::AppLaunch });
    let (path, args, dir) = (path.to_owned(), args.to_owned(), dir.to_owned());
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = open_target(&path, &args, &dir, com);
        diagnostics::finish_activity(activity, result.map_or_else(Outcome::WindowsError, |_| Outcome::Succeeded));
        if com { CoUninitialize(); }
        if result.is_ok() { success(); }
    });
}

/// Brings to the front a window of the app `id`: a program's file name ("Spotify.exe") or a
/// Store app's ID, as Windows' media controls name apps. False if it has none open.
pub fn player_window(id: &str) -> Option<HWND> {
    let id = id.to_lowercase();
    let found = WindowScanner::default().scan().into_iter().find(|w| {
        w.aumid.as_deref() == Some(id.as_str()) || std::path::Path::new(&w.exe).file_name().is_some_and(|f| f.to_string_lossy() == id)
    });
    found.map(|w|w.hwnd)
}

pub fn focus_app(id: &str) -> bool {
    match player_window(id) {
        Some(hwnd) => {
            if unsafe { GetForegroundWindow()==hwnd } {
                if let Some(engine)=crate::ENGINE.with_borrow(Clone::clone){
                    crate::snapshot_before_minimize(hwnd);
                    minimize(&engine,hwnd);
                } else {unsafe{let _=ShowWindow(hwnd,SW_MINIMIZE);}}
            } else { activate(hwnd); }
            true
        }
        None => false,
    }
}

pub fn activate(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    focus(hwnd);
}

/// Brings a window to the front (without restoring it).
fn focus(hwnd: HWND) {
    unsafe {
        if !SetForegroundWindow(hwnd).as_bool() {
            // Windows sometimes refuses focus changes; a no-op Alt press lifts that lock.
            use windows::Win32::UI::Input::KeyboardAndMouse::*;
            let inputs = [
                INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, ..Default::default() } } },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, dwFlags: KEYEVENTF_KEYUP, ..Default::default() } },
                },
            ];
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

pub fn minimize(engine: &std::rc::Rc<crate::gfx::Engine>, hwnd: HWND) {
    // The minimize effect's cover goes up first, so there's no frame without the window.
    // (None: the effect minimizes it itself, once its cover is on the screen.)
    let cover = crate::minanim::before_minimize(engine, hwnd);
    if cover != Some(false) || (crate::dock::icon_spot(hwnd).is_some() && crate::snapshot::get(hwnd).is_some()) {
        crate::minanim::quiet_windows_animation();
    }
    let Some(shown) = cover else { return };
    unsafe {
        let _ = ShowWindow(hwnd, SW_MINIMIZE);
    }
    crate::minanim::after_minimize(hwnd, shown);
}

/// Switches to a window. A minimized one comes back out of its dock icon, if it has one.
pub fn bring_back(engine: &std::rc::Rc<crate::gfx::Engine>, hwnd: HWND) {
    if is_admin_window(hwnd) {
        // (The dock may not restore it itself, but Windows does.)
        unsafe { SwitchToThisWindow(hwnd, true) };
        return;
    }
    if unsafe { IsIconic(hwnd) }.as_bool()
        && let Some((icon, dock)) = crate::dock::restore_spot(hwnd)
        && crate::minanim::restore(engine, hwnd, icon, dock)
    {
        return;
    }
    activate(hwnd);
}

pub fn close(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// True if the window in front covers the whole monitor (a game, video, presentation...).
/// A short-lived helper window rather than an app's own: a menu, a hidden or see-through
/// window apps bring to the front to open their tray menus, a tool popup. `strict` also counts
/// any always-on-top popup without a title bar (menus drawn by apps such as Discord and Steam).
pub fn is_transient(h: HWND, strict: bool) -> bool {
    unsafe {
        if h.is_invalid() || !IsWindowVisible(h).as_bool() {
            return true;
        }
        if class_name(h) == "#32768" {
            return true;
        }
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) != 0 {
            return true;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok() && cloaked != 0 {
            return true;
        }
        if ex & WS_EX_LAYERED.0 != 0 {
            let mut alpha = 255u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            if GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok() && flags.0 & LWA_ALPHA.0 != 0 && alpha < 16 {
                return true;
            }
        }
        strict && style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0 && ex & WS_EX_TOPMOST.0 != 0
    }
}

pub fn foreground_is_fullscreen(monitor: RECT) -> bool {
    is_fullscreen(unsafe { GetForegroundWindow() }, monitor)
}

pub fn is_fullscreen(fg: HWND, monitor: RECT) -> bool {
    unsafe {
        if fg.is_invalid() || IsIconic(fg).as_bool() {
            return false;
        }
        if is_desktop(fg) {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(fg, GWL_EXSTYLE) as u32;
        // Tray apps (Discord, Steam...) bring a hidden or see-through helper window to the front
        // to open their menus: that's not a full-screen game or video.
        let _ = ex;
        if is_transient(fg, false) {
            return false;
        }
        let borderless = style & WS_CAPTION.0 != WS_CAPTION.0;
        borderless && r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom
    }
}

type FileStamp = (std::time::SystemTime, u64, Option<std::time::SystemTime>);
pub(crate) type IconStamp = (Option<FileStamp>, Option<FileStamp>, Option<FileStamp>);

fn file_stamp(path: &str) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len(), meta.created().ok()))
}

pub(crate) fn icon_stamp(path: &str) -> IconStamp {
    if !std::path::Path::new(path).is_absolute() { return (None, None, None); }
    let (target, resource) = if path.to_ascii_lowercase().ends_with(".lnk") {
        (resolve_target(path).exe.as_deref().and_then(file_stamp),
         shortcut_resource(path).as_ref().and_then(|(file, _)| file_stamp(file)))
    } else { (None, None) };
    (file_stamp(path), target, resource)
}

// Icons, as top-down, premultiplied BGRA pixels.
thread_local! {
    /// Icons already read, by (path, size): asking the shell again is slow, and the dock
    /// rebuilds itself after each settings change.
    static ICONS: std::cell::RefCell<HashMap<(String, i32), (IconStamp, IconPixels)>> = std::cell::RefCell::new(HashMap::new());
}

#[test]
#[ignore = "Requires a running temporary installer with an embedded icon"]
fn temporary_installer_uses_embedded_artwork() {
    let installer = WindowScanner::default().scan_now().into_iter()
        .find(|w| file_name(&w.exe) == "setup.tmp").expect("open a setup.tmp installer");
    let path = &installer.exe_raw;
    let embedded = extract_exe(path, 256).expect("installer icon");
    assert!(visible_icon(&embedded));
    assert!(load_running_icon(path, 256).as_ref() == Some(&embedded));
}

pub(crate) fn load_running_icon(path: &str, size: i32) -> Option<IconPixels> {
    // Inno Setup runs a PE named setup.tmp. The shell returns a document icon
    // for .tmp, so read resources first only for a known running program.
    let image = std::path::Path::new(path);
    if image.is_absolute() && image.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        && let Some(icon) = extract_exe(path, size).filter(visible_icon) {
        return Some(icon);
    }
    load_icon(path, size)
}

pub fn load_icon(path: &str, size: i32) -> Option<(Vec<u8>, u32, u32)> {
    let key = (path.to_lowercase(), size);
    let stamp = icon_stamp(path);
    if stamp.0.is_some() && let Some(hit) = ICONS.with(|c| {
        c.borrow().get(&key).filter(|(v, _)| v == &stamp).map(|(_, image)| image.clone())
    }) {
        return Some(hit);
    }
    let icon = load_icon_now(path, size).filter(visible_icon);
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        // At most 96 icons and 24 MiB of pixels.
        let bytes: usize = c.values().map(|(_, (p, _, _))| p.len()).sum();
        if c.len() > 96 || bytes > 24 << 20 {
            c.clear();
        }
        if stamp.0.is_some() && let Some(image) = &icon { c.insert(key, (stamp, image.clone())); }
    });
    icon
}

pub(crate) fn office_exe(path: &str) -> Option<&'static str> {
    let name = file_name(path);
    let id = name.strip_prefix("microsoft.office.desktop_8wekyb3d8bbwe!")
        .or_else(|| name.strip_prefix("microsoft.office."))
        .or_else(|| name.strip_suffix(".lnk").map(|v| v.strip_prefix("microsoft ").unwrap_or(v)))
        .or_else(|| name.strip_suffix(".exe"))?;
    let id = id.strip_suffix(".15").or_else(|| id.strip_suffix(".16")).unwrap_or(id);
    Some(match id.strip_suffix(".exe").unwrap_or(id) {
        "excel" => "EXCEL.EXE",
        "word" | "winword" => "WINWORD.EXE",
        "powerpoint" | "powerpnt" => "POWERPNT.EXE",
        "outlook" => "OUTLOOK.EXE",
        "onenote" => "ONENOTE.EXE",
        "access" | "msaccess" => "MSACCESS.EXE",
        "publisher" | "mspub" => "MSPUB.EXE",
        "visio" => "VISIO.EXE",
        "project" | "winproj" => "WINPROJ.EXE",
        _ => return None,
    })
}

#[test]
fn office_shell_ids_shortcuts_and_documents() {
    for (name, exe) in [
        (r"shell:AppsFolder\Microsoft.Office.EXCEL.EXE.15","EXCEL.EXE"),
        (r"shell:AppsFolder\Microsoft.Office.WINWORD.EXE.15","WINWORD.EXE"),
        ("Microsoft.Office.Desktop_8wekyb3d8bbwe!PowerPoint","POWERPNT.EXE"),
        ("Microsoft Word.lnk","WINWORD.EXE"), (r"C:\Office\EXCEL.EXE","EXCEL.EXE"),
    ] { assert_eq!(office_exe(name), Some(exe)); }
    for name in ["Excel.xlsx","Not Excel.lnk","word.docx","word.exe.pdf"] {
        assert_eq!(office_exe(name), None);
    }
}

pub(crate) type IconPixels = (Vec<u8>, u32, u32);

pub(crate) fn visible_icon((bytes, w, h): &IconPixels) -> bool {
    crate::gfx::valid_bgra(bytes, *w, *h)
        && bytes.chunks_exact(4).take(*w as usize * *h as usize).any(|pixel| pixel[3] != 0)
}

#[test]
fn icon_alpha_must_be_visible_inside_the_declared_bounds() {
    assert!(!visible_icon(&(vec![255, 255, 255, 0, 0, 0, 0, 255], 1, 1)));
    assert!(!visible_icon(&(vec![255; 4], 1, 2)));
    assert!(visible_icon(&(vec![0, 0, 0, 255], 1, 1)));
}

fn owned_icon(icon: HICON) -> Option<IconPixels> {
    if icon.is_invalid() { return None; }
    let result = unsafe { crate::tray::icon_raw(icon) };
    unsafe { let _ = DestroyIcon(icon); }
    result.filter(|(data,_,_)| data.chunks_exact(4).any(|p| p[3] != 0))
}

fn extract_exe(path: &str, size: i32) -> Option<IconPixels> {
    extract_resource(path, 0, size)
}

fn extract_resource(path: &str, index: i32, size: i32) -> Option<IconPixels> {
    let mut icon = HICON::default();
    let px = size.clamp(16, 256) as u32;
    unsafe {
        SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, px | (16 << 16)).ok().ok()?;
    }
    owned_icon(icon)
}

fn installed_office(exe: &str, size: i32) -> Option<IconPixels> {
    use windows::Win32::System::Registry::*;
    let key = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}"));
    for view in [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY] {
        let mut buf = [0u16; 2048];
        let mut bytes = size_of_val(&buf) as u32;
        if unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, PCWSTR::null(), RRF_RT_REG_SZ | view,
            None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)) }.is_ok() {
            let path = String::from_utf16_lossy(buf.split(|&c| c == 0).next().unwrap_or_default());
            let path = path.trim_matches('"');
            if file_name(path).eq_ignore_ascii_case(exe) && let Some(i) = extract_exe(path,size) { return Some(i); }
        }
    }
    for base in ["ProgramFiles","ProgramFiles(x86)","ProgramW6432"].into_iter().filter_map(std::env::var_os) {
        for sub in [r"Microsoft Office\root\Office16",r"Microsoft Office\Office16",r"Microsoft Office\Office15"] {
            let path = std::path::Path::new(&base).join(sub).join(exe);
            if path.is_file() && let Some(i) = extract_exe(&path.to_string_lossy(),size) { return Some(i); }
        }
    }
    None
}

fn shell_image(path: &str, size: i32, flags: SIIGBF) -> Option<IconPixels> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let factory: IShellItemImageFactory = item.cast().ok()?;
        let hbmp = factory.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let result = bitmap_pixels(hbmp);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        result
    }
}

// Some packages expose their logo through AppInfo even when AppsFolder
// only returns a generic tile. Decode it on the search worker.
fn package_logo(path: &str, size: i32) -> Option<IconPixels> {
    let id = path.strip_prefix(APPS_FOLDER).filter(|id| id.contains('!'))?;
    let app = windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&HSTRING::from(id)).ok()?;
    let side = size as f32;
    let logo = app.DisplayInfo().ok()?.GetLogo(windows::Foundation::Size { Width: side, Height: side }).ok()?;
    crate::media::decode(&logo.cast().ok()?).ok()
        .filter(|(pixels,_,_)| pixels.chunks_exact(4).any(|p| p[3] > 0))
}

// Compare at the returned pixel size. A valid Shell bitmap can still be
// the generic Windows application or document placeholder.
pub(crate) fn generic_artwork(image: &IconPixels) -> bool {
    if image.1 != image.2 || !(16..=256).contains(&image.1) { return false; }
    thread_local! {
        static DEFAULTS: std::cell::RefCell<HashMap<u32,Vec<IconPixels>>> = Default::default();
    }
    DEFAULTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.entry(image.1).or_insert_with(|| {
            [SIID_APPLICATION,SIID_DOCNOASSOC,SIID_DOCASSOC].into_iter()
                .filter_map(|id|crate::filedrop::stock_icon(id,image.1 as i32)).collect()
        }).contains(image)
    })
}

fn shortcut_resource(path: &str) -> Option<(String, i32)> {
    thread_local! {
        static RESOURCES: std::cell::RefCell<HashMap<String, (FileStamp, Option<(String, i32)>)>> = Default::default();
    }
    let stamp = file_stamp(path);
    if let Some(resource) = RESOURCES.with(|cache| cache.borrow().get(path)
        .filter(|(old, _)| Some(*old) == stamp).map(|(_, resource)| resource.clone())) {
        return resource;
    }
    let resource = read_shortcut_resource(path)?;
    if let Some(stamp) = stamp {
        RESOURCES.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.len() >= 256 { cache.clear(); }
            cache.insert(path.to_owned(), (stamp, resource.clone()));
        });
    }
    resource
}

fn read_shortcut_resource(path: &str) -> Option<Option<(String, i32)>> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0; 1024];
        let mut index = 0;
        link.GetIconLocation(&mut buf, &mut index).ok()?;
        let len = buf.iter().position(|&c| c == 0)?;
        Some((len > 0).then(|| (expand_env(&String::from_utf16_lossy(&buf[..len])), index)))
    }
}

#[test]
fn changed_shortcut_uses_its_new_custom_icon() {
    let path = std::env::temp_dir().join(format!("hd-logo-{}.lnk", std::process::id()));
    assert!(!path.exists());
    let root = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let target = root.join("explorer.exe");
    let other = root.join("System32/cmd.exe");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        let file: IPersistFile = link.cast().unwrap();
        link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
        for resource in [&target, &other] {
            link.SetIconLocation(&HSTRING::from(resource.as_os_str()), 0).unwrap();
            file.Save(&HSTRING::from(path.as_os_str()), true).unwrap();
            let pixels = load_icon(path.to_str().unwrap(), 64).unwrap();
            assert!(pixels == extract_exe(resource.to_str().unwrap(), 64).unwrap());
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn shortcut_stamp_tracks_custom_icon_resource() {
    let base = std::env::temp_dir().join(format!("hd-resource-{}", std::process::id()));
    let link_path = base.with_extension("lnk");
    let resource = base.with_extension("ico");
    std::fs::write(&resource, b"first").unwrap();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.SetPath(&HSTRING::from(r"C:\Windows\explorer.exe")).unwrap();
        link.SetIconLocation(&HSTRING::from(resource.as_os_str()), 0).unwrap();
        link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(link_path.as_os_str()), true).unwrap();
    }
    let before = icon_stamp(link_path.to_str().unwrap());
    std::fs::write(&resource, b"updated resource").unwrap();
    assert_ne!(before, icon_stamp(link_path.to_str().unwrap()));
    std::fs::remove_file(link_path).unwrap();
    std::fs::remove_file(resource).unwrap();
}

#[test]
fn explorer_uses_its_embedded_icon_before_the_shell_cache() {
    let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
    let path = path.to_str().unwrap();
    assert!(load_icon_now(path, 64).unwrap() == extract_exe(path, 64).unwrap());
}

// The shell sometimes centers a legacy icon in a translucent document frame.
// Ignore that frame when deciding whether to request a native-size bitmap.
fn undersized_artwork((pixels, w, h): &IconPixels) -> bool {
    if *w <= 32 || *h <= 32 || !crate::gfx::valid_bgra(pixels, *w, *h) { return false; }
    let mut ink = false;
    for (i, px) in pixels.chunks_exact(4).take(*w as usize * *h as usize).enumerate() {
        if px[3] < 96 { continue; }
        let (x, y) = (i as u32 % w, i as u32 / w);
        if x < w / 4 || x >= w - w / 4 || y < h / 4 || y >= h - h / 4 { return false; }
        ink = true;
    }
    ink
}

#[test]
fn shell_frame_does_not_count_as_full_size_artwork() {
    let mut image = (vec![0; 128 * 128 * 4], 128, 128);
    for x in 0..128 { image.0[x * 4 + 3] = 77; }
    assert!(!undersized_artwork(&image));
    image.0[(64 * 128 + 64) * 4 + 3] = 255;
    assert!(undersized_artwork(&image));
    image.0[(64 * 128 + 12) * 4 + 3] = 255;
    assert!(!undersized_artwork(&image));
}

pub(crate) fn load_icon_now(path: &str, size: i32) -> Option<IconPixels> {
    let link = path.to_ascii_lowercase().ends_with(".lnk").then(|| resolve_target(path));
    let target = link.as_ref().and_then(|t| t.exe.as_deref()).unwrap_or(path);
    let exe = std::path::Path::new(target).is_absolute() && target.to_ascii_lowercase().ends_with(".exe");
    // Shell images can outlive a replacement at the same path. Respect an
    // explicit shortcut icon before using the target's current resources.
    let custom = link.as_ref().and_then(|_| shortcut_resource(path));
    if let Some((file, index)) = &custom
        && let Some(i) = extract_resource(file, *index, size).filter(visible_icon).filter(|i| !generic_artwork(i)) {
        return Some(i);
    }
    if let Some(logo) = package_logo(path, size).filter(visible_icon).filter(|i| !generic_artwork(i)) {
        return Some(trim_search_artwork(logo));
    }
    if exe && custom.is_none() && link.as_ref().is_none_or(|t| t.aumid.is_none())
        && let Some(i) = extract_exe(target, size).filter(visible_icon).filter(|i| !generic_artwork(i)) {
        return Some(i);
    }
    if let Some(app) = office_exe(target).or_else(|| office_exe(path)) {
        if let Some(i) = installed_office(app, size).filter(|i| !generic_artwork(i)) { return Some(i); }
    }
    let app = exe || path.starts_with(APPS_FOLDER) || link.is_some();
    let usable = |i: &IconPixels| visible_icon(i) && (!app || !generic_artwork(i));
    shell_image(path, size, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).filter(usable)
        .or_else(|| shell_image(path, size, SIIGBF_ICONONLY).filter(usable))
        .or_else(|| shell_image(path, 64, SIIGBF_ICONONLY).filter(usable))
        .map(|image| {
            if app && undersized_artwork(&image) {
                // Preserve custom shortcut icons. For direct executables the
                // resource extractor can scale the original without a frame.
                if exe && link.is_none()
                    && let Some(icon) = extract_exe(target, size).filter(usable).filter(|i| !undersized_artwork(i)) {
                    return icon;
                }
                return shell_image(path, 32, SIIGBF_ICONONLY).filter(usable).unwrap_or(image);
            }
            image
        })
        .or_else(|| {
            // Retry with the canonical AppsFolder namespace.
            if let Some(id) = path.strip_prefix(APPS_FOLDER) {
                let clsid = format!(r"shell:::{{4234d49b-0245-4df3-b780-3893943456e1}}\{id}");
                return shell_image(&clsid, size, SIIGBF_ICONONLY).filter(usable);
            }
            None
        })
        .or_else(|| {
            let id = link.as_ref()?.aumid.as_deref()?;
            let app = format!("{APPS_FOLDER}{id}");
            package_logo(&app, size).filter(usable)
                .or_else(|| shell_image(&app, size, SIIGBF_ICONONLY).filter(usable))
        })
        .or_else(|| if exe { extract_exe(target, size).filter(usable) } else { None })
}

// Some package logos put a small glyph inside a much larger transparent
// canvas. Crop once in the search worker, before the bitmap enters the cache.
fn trim_search_artwork(image: IconPixels) -> IconPixels {
    let (pixels, w, h) = image;
    if !crate::gfx::valid_bgra(&pixels, w, h) { return (pixels, w, h); }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let stride = w as usize * 4;
    for (y, row) in pixels.chunks_exact(stride).take(h as usize).enumerate() {
        for (x, pixel) in row.chunks_exact(4).enumerate() {
            if pixel[3] <= 8 { continue; }
            left = left.min(x as u32);
            right = right.max(x as u32 + 1);
            top = top.min(y as u32);
            bottom = y as u32 + 1;
        }
    }
    if left >= right || (left == 0 && top == 0 && right == w && bottom == h) {
        return (pixels, w, h);
    }
    let mut cropped = Vec::with_capacity(((right - left) * 4) as usize * (bottom - top) as usize);
    for row in pixels[top as usize * stride..bottom as usize * stride].chunks_exact(stride) {
        cropped.extend_from_slice(&row[left as usize * 4..right as usize * 4]);
    }
    (cropped, right - left, bottom - top)
}

#[test]
fn search_artwork_removes_padding_without_stretching_or_clipping() {
    let mut padded = vec![0; 10 * 8 * 4];
    for (x, y) in [(3, 2), (4, 2), (6, 3)] {
        padded[(y * 10 + x) * 4 + 3] = 255;
    }
    let (pixels, w, h) = trim_search_artwork((padded, 10, 8));
    assert_eq!((w, h), (4, 2));
    assert_eq!(pixels[3], 255);
    assert_eq!(pixels[31], 255);
    for image in [(vec![0; 16], 2, 2), (vec![255; 16], 2, 2), (vec![], 3, 3)] {
        assert_eq!(trim_search_artwork(image.clone()), image);
    }
}

pub(crate) fn search_icon(path: &str, kind: &str, size: i32) -> Option<IconPixels> {
    if matches!(kind, "App" | "Tool") {
        return load_icon_now(path, size).map(trim_search_artwork);
    }
    // For file results, never load a shortcut or executable as artwork.
    // Use cached thumbnails or the extension's registered icon.
    let folder = kind == "Folder";
    if !folder && kind != "File" { return None; }
    let ext = std::path::Path::new(path).extension().and_then(|v| v.to_str())
        .filter(|e| e.len() <= 32 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("").to_ascii_lowercase();
    if !folder && matches!(ext.as_str(), "png"|"jpg"|"jpeg"|"webp"|"heic"|"gif"|"bmp"|"tiff"|"avif")
        && path.as_bytes().get(1..3) == Some(b":\\")
        && let Some(i) = shell_image(path, size, SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY) {
        return Some(i);
    }
    let name = if folder { "folder".into() } else { format!("item.{ext}") };
    let attr = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let mut info = SHFILEINFOW::default();
    unsafe {
        SHGetFileInfoW(&HSTRING::from(name), attr, Some(&mut info), size_of_val(&info) as u32,
            SHGFI_ICON | SHGFI_USEFILEATTRIBUTES | SHGFI_LARGEICON);
    }
    owned_icon(info.hIcon)
}

unsafe fn bitmap_pixels(hbmp: HBITMAP) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(HGDIOBJ(hbmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (bm.bmWidth as u32, bm.bmHeight.unsigned_abs());
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // negative = top-down rows
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let hdc = GetDC(HWND::default());
        if hdc.is_invalid() { return None; }
        let lines = GetDIBits(hdc, hbmp, 0, h, Some(px.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS);
        ReleaseDC(HWND::default(), hdc);
        if lines != h as i32 {
            return None;
        }
        // Icons without any alpha are fully opaque.
        if px.iter().all(|&v| v == 0) { return None; }
        if px.chunks_exact(4).all(|p| p[3] == 0) {
            px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        }
        // Shell bitmaps are normally premultiplied; if any colour exceeds its alpha, they aren't.
        let straight = px.chunks_exact(4).any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
        if straight {
            for p in px.chunks_exact_mut(4) {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }
        Some((px, w, h))
    }
}

/// True when a window belongs to a program running as administrator while the dock isn't:
/// Windows then blocks the dock from restoring, minimizing or closing it.
pub fn is_admin_window(hwnd: HWND) -> bool {
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe fn elevated(process: windows::Win32::Foundation::HANDLE) -> Option<bool> {
        unsafe {
            let mut token = windows::Win32::Foundation::HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
            let mut e = TOKEN_ELEVATION::default();
            let mut len = 0u32;
            let ok = GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok();
            let _ = windows::Win32::Foundation::CloseHandle(token);
            ok.then_some(e.TokenIsElevated != 0)
        }
    }
    unsafe {
        if elevated(GetCurrentProcess()).unwrap_or(false) {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        // Not allowed to look at its token: it runs above the dock.
        let admin = elevated(p).unwrap_or(true);
        let _ = windows::Win32::Foundation::CloseHandle(p);
        admin
    }
}

/// The main windows of a program, by its path: top-level, not owned by another window, with a
/// title bar and a title, not a tool window, and at least 300 × 200 (minimized ones by their
/// restored size). `visible`: only shown
/// ones, else only hidden ones (an app closed to the tray keeps its window, hidden).
pub fn main_windows(exe: &str, visible: bool) -> Vec<HWND> {
    struct Find {
        exe: String,
        visible: bool,
        found: Vec<(i64, HWND)>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let f = &mut *(l.0 as *mut Find);
            if IsWindowVisible(h).as_bool() != f.visible || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return TRUE;
            }
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if style & WS_CAPTION.0 != WS_CAPTION.0 || ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindowTextLengthW(h) == 0 {
                return TRUE;
            }
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            if IsIconic(h).as_bool() {
                // Minimized, it's only a stub: judge it by the size it comes back at.
                let mut place = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                if GetWindowPlacement(h, &mut place).is_ok() {
                    r = place.rcNormalPosition;
                }
            }
            let (w, hh) = ((r.right - r.left) as i64, (r.bottom - r.top) as i64);
            if w < 300 || hh < 200 {
                return TRUE;
            }
            if window_exe(h).eq_ignore_ascii_case(&f.exe) {
                f.found.push((w * hh, h));
            }
            TRUE
        }
    }
    let mut f = Find { exe: exe.to_string(), visible, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
    }
    // Biggest first.
    f.found.sort_by(|a, b| b.0.cmp(&a.0));
    f.found.into_iter().map(|(_, h)| h).collect()
}

/// Shows an app that's running with its window hidden (closed to the tray). True if it had one.
pub fn show_hidden(exe: &str) -> bool {
    let Some(&h) = main_windows(exe, false).first() else { return false };
    unsafe {
        // Asynchronously (a hung app mustn't hang the dock), restored if it was minimized,
        // and brought forward.
        let _ = ShowWindowAsync(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
    }
    focus(h);
    true
}

/// Brings back an app whose main window is minimized, as the taskbar does (a restore asked of
/// the window itself, so a hung app can't hang the dock). True if it had one.
pub fn restore_minimized(exe: &str) -> bool {
    let Some(h) = main_windows(exe, true).into_iter().find(|&h| unsafe { IsIconic(h) }.as_bool()) else { return false };
    unsafe {
        let _ = PostMessageW(h, WM_SYSCOMMAND, WPARAM(SC_RESTORE as usize), LPARAM(0));
    }
    focus(h);
    true
}

/// The program to end for a window. None if ending it would take more than its app with it: File
/// Explorer is also the desktop and the taskbar, and one program shows every Store app's window.
fn ends_with(hwnd: HWND) -> Option<u32> {
    let owner = |h: HWND| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    let pid = owner(hwnd);
    if class_name(hwnd) == "ApplicationFrameWindow" {
        return hosted_core_window_pid(hwnd, pid);
    }
    (pid != owner(unsafe { GetShellWindow() })).then_some(pid)
}

/// Ends the programs of these windows straight away (the taskbar's "End task"), never the dock
/// itself. A window whose program does more than its app is closed instead. Returns how many
/// were ended.
pub fn end_task(windows: &[HWND]) -> usize {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    let mut pids: Vec<u32> = windows
        .iter()
        .filter_map(|&h| {
            let pid = ends_with(h);
            if pid.is_none() {
                close(h);
            }
            pid
        })
        .filter(|&p| p != 0 && p != std::process::id())
        .collect();
    pids.sort_unstable();
    pids.dedup();
    pids.into_iter()
        .filter(|&pid| unsafe {
            let Ok(p) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
            let ok = TerminateProcess(p, 1).is_ok();
            let _ = CloseHandle(p);
            ok
        })
        .count()
}

/// Whether a program (by path) is running at all.
pub fn is_running(exe: &str) -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(name)
                    && process_info(e.th32ProcessID).exe.eq_ignore_ascii_case(exe)
                {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Whether a process has any window showing at all (a window, a menu, a pop-up). A minimized
/// window isn't showing.
pub fn shows_anything(pid: u32) -> bool {
    struct Find {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let f = &mut *(l.0 as *mut Find);
            let mut p = 0u32;
            GetWindowThreadProcessId(h, Some(&mut p));
            if p == f.pid && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() {
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                if r.right - r.left > 4 && r.bottom - r.top > 4 {
                    f.found = true;
                    return FALSE;
                }
            }
            TRUE
        }
    }
    let mut f = Find { pid, found: false };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
    }
    f.found
}

#[test]
#[ignore = "Windows stock icon and packaged application icon fixture"]
fn artwork_fixture_rejects_generic_application_at_two_scales() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/harbor.ico");
    for size in [32,64] {
        let generic = crate::filedrop::stock_icon(SIID_APPLICATION,size).unwrap();
        assert!(generic_artwork(&generic));
        let custom = extract_exe(&path.to_string_lossy(),size).unwrap();
        assert!(!generic_artwork(&custom));
        assert_ne!(generic, custom);
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;

    #[test]
    #[ignore = "helper for desktop_launch, invoked by the test executable"]
    fn launch_probe() {
        use windows::Win32::System::Diagnostics::ToolHelp::*;
        let Some(marker) = std::env::args().skip_while(|s| s != "--skip").nth(1) else { return };
        assert!(marker.starts_with("Harbor launch ") && marker.ends_with(".txt"));
        assert_eq!(std::path::Path::new(&marker).components().count(), 1);
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
            let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            Process32FirstW(snap, &mut entry).unwrap();
            while entry.th32ProcessID != std::process::id() {
                Process32NextW(snap, &mut entry).unwrap();
            }
            let _ = CloseHandle(snap);
            use std::io::Write;
            let mut out = std::fs::File::create_new(std::env::temp_dir().join(marker)).unwrap();
            write!(out, "{}", entry.th32ParentProcessID).unwrap();
        }
    }

    #[test]
    #[ignore = "requires a running Windows Explorer desktop"]
    fn desktop_launch() {
        let marker = format!("Harbor launch {}.txt", std::process::id());
        let file = std::env::temp_dir().join(&marker);
        assert!(!file.exists());
        let args = format!(r#"--ignored --exact apps::launch_tests::launch_probe --skip "{marker}""#);
        let (tx, rx) = std::sync::mpsc::channel();
        launch_with_success(std::env::current_exe().unwrap().to_str().unwrap(), &args, move || tx.send(()).unwrap());
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        for _ in 0..100 {
            if let Some(parent) = std::fs::read_to_string(&file).ok().and_then(|s| s.parse::<u32>().ok()) {
                std::fs::remove_file(file).unwrap();
                let mut explorer = 0;
                unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut explorer)); }
                eprintln!("launcher {} parent {parent} desktop {explorer}", std::process::id());
                assert_eq!(parent, explorer);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("launch probe did not report its parent");
    }
}
