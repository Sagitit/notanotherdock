//! The Wi-Fi networks Windows has saved, and how each is guarded. Windows' newer calls only say that
//! of a network in use, so this reads the saved profiles themselves (never their passwords).

use super::sources::Guard;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_INFO_LIST};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{GUID, PCWSTR, PWSTR, s, w};

type Nothing = *const std::ffi::c_void;
type Open = unsafe extern "system" fn(u32, Nothing, *mut u32, *mut HANDLE) -> u32;
type Close = unsafe extern "system" fn(HANDLE, Nothing) -> u32;
type Free = unsafe extern "system" fn(Nothing);
type Adapters = unsafe extern "system" fn(HANDLE, Nothing, *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32;
type Profiles = unsafe extern "system" fn(HANDLE, *const GUID, Nothing, *mut *mut WLAN_PROFILE_INFO_LIST) -> u32;
type Profile = unsafe extern "system" fn(HANDLE, *const GUID, PCWSTR, Nothing, *mut PWSTR, *mut u32, *mut u32) -> u32;

/// Every saved network. None: Windows doesn't say (some editions come without Wi-Fi at all, so its
/// library is only looked for here).
pub fn saved() -> Option<Vec<(String, Option<Guard>)>> {
    unsafe {
        let lib = LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let open = std::mem::transmute::<_, Open>(GetProcAddress(lib, s!("WlanOpenHandle"))?);
        let close = std::mem::transmute::<_, Close>(GetProcAddress(lib, s!("WlanCloseHandle"))?);
        let free = std::mem::transmute::<_, Free>(GetProcAddress(lib, s!("WlanFreeMemory"))?);
        let adapters = std::mem::transmute::<_, Adapters>(GetProcAddress(lib, s!("WlanEnumInterfaces"))?);
        let profiles = std::mem::transmute::<_, Profiles>(GetProcAddress(lib, s!("WlanGetProfileList"))?);
        let profile = std::mem::transmute::<_, Profile>(GetProcAddress(lib, s!("WlanGetProfile"))?);
        let none = std::ptr::null();
        let (mut version, mut wlan) = (0, HANDLE::default());
        if open(2, none, &mut version, &mut wlan) != 0 {
            return None;
        }
        let mut out = None;
        let mut all = std::ptr::null_mut();
        if adapters(wlan, none, &mut all) == 0 && !all.is_null() {
            let first = &raw const (*all).InterfaceInfo;
            for a in std::slice::from_raw_parts(first.cast::<windows::Win32::NetworkManagement::WiFi::WLAN_INTERFACE_INFO>(), (*all).dwNumberOfItems as usize) {
                let mut list = std::ptr::null_mut();
                if profiles(wlan, &a.InterfaceGuid, none, &mut list) != 0 || list.is_null() {
                    continue;
                }
                let out = out.get_or_insert_with(Vec::new);
                let first = &raw const (*list).ProfileInfo;
                for p in std::slice::from_raw_parts(first.cast::<windows::Win32::NetworkManagement::WiFi::WLAN_PROFILE_INFO>(), (*list).dwNumberOfItems as usize) {
                    let end = p.strProfileName.iter().position(|&c| c == 0).unwrap_or(0);
                    let name = String::from_utf16_lossy(&p.strProfileName[..end]);
                    let (mut xml, mut flags, mut access) = (PWSTR::null(), 0, 0);
                    // (No flags: its password stays locked away.)
                    let read = profile(wlan, &a.InterfaceGuid, PCWSTR(p.strProfileName.as_ptr()), none, &mut xml, &mut flags, &mut access) == 0 && !xml.is_null();
                    out.push(if read { told(&xml.to_string().unwrap_or_default(), name) } else { (name, None) });
                    if read {
                        free(xml.0 as Nothing);
                    }
                }
                free(list as Nothing);
            }
            free(all as Nothing);
        }
        close(wlan, none);
        out
    }
}

/// What a saved profile says: its network's name (or else the profile's own) and its guard.
fn told(xml: &str, name: String) -> (String, Option<Guard>) {
    let within = |xml: &str, tag: &str| {
        let from = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
        Some(xml[from..from + xml[from..].find(&format!("</{tag}>"))?].trim().to_string())
    };
    // (In hex, as its plain one may hold anything.)
    let network = within(xml, "SSID").and_then(|s| within(&s, "hex")).and_then(|hex| {
        let bytes: Option<Vec<u8>> = (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
        String::from_utf8(bytes?).ok()
    });
    let guard = within(xml, "authEncryption").and_then(|a| {
        let cipher = within(&a, "encryption").unwrap_or_default();
        Some(match within(&a, "authentication")?.to_ascii_uppercase().as_str() {
            "OPEN" if cipher.eq_ignore_ascii_case("none") => Guard::Open,
            "OWE" => Guard::Open,
            "OPEN" | "SHARED" | "WPAPSK" | "WPA2PSK" | "WPA3SAE" => Guard::Password,
            "WPA" | "WPA2" | "WPA3" | "WPA3ENT" | "WPA3ENT192" => Guard::Account,
            _ => return None,
        })
    });
    (network.filter(|n| !n.is_empty()).unwrap_or(name), guard)
}

#[test]
fn a_saved_profile_tells_its_network_and_guard() {
    let xml = |how: &str, cipher: &str| {
        format!("<?xml version=\"1.0\"?>\n<WLANProfile xmlns=\"x\">\n<name>Mine</name>\n<SSIDConfig>\n<SSID>\n<hex>4361666520C3A9</hex>\n<name>Cafe</name>\n</SSID>\n</SSIDConfig>\n<MSM>\n<security>\n<authEncryption>\n<authentication>{how}</authentication>\n<encryption>{cipher}</encryption>\n<useOneX>false</useOneX>\n</authEncryption>\n</security>\n</MSM>\n</WLANProfile>")
    };
    let guard = |how, cipher| told(&xml(how, cipher), "Mine".into());
    assert_eq!(guard("open", "none"), ("Cafe é".into(), Some(Guard::Open)));
    assert_eq!(guard("open", "WEP").1, Some(Guard::Password));
    assert_eq!(guard("OWE", "AES").1, Some(Guard::Open));
    assert_eq!(guard("WPA2PSK", "AES").1, Some(Guard::Password));
    assert_eq!(guard("WPA3SAE", "AES").1, Some(Guard::Password));
    assert_eq!(guard("WPA2", "AES").1, Some(Guard::Account));
    assert_eq!(guard("Something", "AES").1, None);
    assert_eq!(told("", "Mine".into()), ("Mine".into(), None));
}
