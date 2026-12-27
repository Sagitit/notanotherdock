//! Which app last used the camera or the microphone. Windows keeps that itself (it's what its
//! privacy settings show); this only reads it.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::*;

/// Used this long ago (minutes) still counts as recently.
const RECENT: i64 = 5;

pub struct Used {
    pub camera: bool,
    pub app: String,
    /// It's using it right now.
    pub now: bool,
}

/// When an app started and stopped using it (100 ns since 1601; stopped 0: it hasn't), as at `now`:
/// None if that's too long ago, else whether it's still using it and when it last did.
fn how_recent(start: i64, stop: i64, now: i64) -> Option<(bool, i64)> {
    match (start, stop) {
        (0, _) => None,
        (_, 0) => Some((true, now)),
        _ => (now - stop < RECENT * 600_000_000).then_some((false, stop)),
    }
}

/// The app that has the camera or the microphone, or had it last, a few minutes ago at most.
/// The camera comes first.
pub fn last() -> Option<Used> {
    let FILETIME { dwLowDateTime, dwHighDateTime } = unsafe { GetSystemTimeAsFileTime() };
    let now = ((dwHighDateTime as i64) << 32) | dwLowDateTime as i64;
    [true, false].into_iter().find_map(|camera| {
        let root = format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{}", if camera { "webcam" } else { "microphone" });
        let desktop = format!("{root}\\NonPackaged");
        // Store apps are listed by package, all others by their file ("#" for "\").
        let found = |path: &str, desktop: bool| {
            names(path).into_iter().filter(move |n| desktop || n != "NonPackaged").filter_map({
                let path = path.to_string();
                move |name| {
                    let key = format!("{path}\\{name}");
                    let (now, at) = how_recent(time(&key, w!("LastUsedTimeStart")), time(&key, w!("LastUsedTimeStop")), now)?;
                    Some((now, at, name, desktop))
                }
            }).collect::<Vec<_>>()
        };
        let mut all = found(&root, false);
        all.extend(found(&desktop, true));
        let (now, _, name, desktop) = all.into_iter().max_by_key(|a| (a.0, a.1))?;
        let app = if desktop { crate::apps::friendly_name(&name.replace('#', "\\")) } else { store_name(&name) };
        (!app.is_empty()).then_some(Used { camera, app, now })
    })
}

/// "Microsoft.WindowsCamera_8wekyb3d8bbwe" is "Camera".
fn store_name(package: &str) -> String {
    let name = package.split('_').next().unwrap_or_default();
    let name = name.rsplit('.').next().unwrap_or(name);
    let name = name.strip_prefix("Windows").filter(|n| !n.is_empty()).unwrap_or(name);
    // Words that run together are taken apart.
    let mut out = String::new();
    for c in name.chars() {
        if c.is_uppercase() && out.chars().last().is_some_and(char::is_lowercase) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn names(path: &str) -> Vec<String> {
    let mut all = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(path), 0, KEY_READ, &mut key).is_err() {
            return all;
        }
        for i in 0..500 {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() {
                break;
            }
            all.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(key);
    }
    all
}

fn time(path: &str, value: PCWSTR) -> i64 {
    let mut v = 0i64;
    let mut len = 8u32;
    let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), value, RRF_RT_REG_QWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) };
    v
}

#[test]
fn only_what_was_used_just_now_counts() {
    let minute = 600_000_000;
    let now = 1000 * minute;
    assert_eq!(how_recent(0, 0, now), None);
    assert_eq!(how_recent(now - 90 * minute, 0, now), Some((true, now)));
    assert_eq!(how_recent(now - 9 * minute, now - 2 * minute, now), Some((false, now - 2 * minute)));
    assert_eq!(how_recent(now - 9 * minute, now - 6 * minute, now), None);
}

#[test]
fn store_apps_have_readable_names() {
    assert_eq!(store_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "Camera");
    assert_eq!(store_name("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe"), "Sound Recorder");
    assert_eq!(store_name("5319275A.WhatsAppDesktop_cv1g1gvanyjgm"), "Whats App Desktop");
}
