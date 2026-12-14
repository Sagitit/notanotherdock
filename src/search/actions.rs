use super::Item;
use crate::{
    apps,
    config::{Config, PinnedApp},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::CoTaskMemFree,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::*,
};

fn path(item: &Item) -> Option<String> {
    let id = item.target.strip_prefix(apps::APPS_FOLDER).unwrap_or(&item.target);
    if std::path::Path::new(id).is_absolute() {
        return Some(id.into());
    }
    if let Some((key, relative)) = id.strip_prefix('{').and_then(|s| s.split_once("}\\")) {
        if let Ok(folder) = unsafe { windows::Win32::System::Com::CLSIDFromString(&HSTRING::from(format!("{{{key}}}"))) } {
            if let Ok(raw) = unsafe { SHGetKnownFolderPath(&folder, KNOWN_FOLDER_FLAG(0), None) } {
                let base = unsafe { raw.to_string() };
                unsafe { CoTaskMemFree(Some(raw.0.cast())) }
                if let Ok(base) = base {
                    let candidate = std::path::Path::new(&base).join(relative);
                    if candidate.is_file() {
                        return Some(candidate.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    unsafe {
        let shell: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(item.target.as_str()), None).ok()?;
        let p = shell
            .GetString(&PropertiesSystem::PROPERTYKEY {
                fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25),
                pid: 2,
            })
            .ok()?;
        let value = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        value.filter(|v| std::path::Path::new(v).is_absolute())
    }
}
fn package_dir(family: &str) -> Option<String> {
    use windows::Win32::Storage::Packaging::Appx::*;
    unsafe {
        let family = HSTRING::from(family);
        let (mut count, mut len) = (0, 0);
        let _ = GetPackagesByPackageFamily(&family, &mut count, None, &mut len, PWSTR::null());
        if count == 0 || len == 0 {
            return None;
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut buffer = vec![0u16; len as usize];
        GetPackagesByPackageFamily(&family, &mut count, Some(names.as_mut_ptr()), &mut len, PWSTR(buffer.as_mut_ptr()))
            .ok()
            .ok()?;
        for name in names.into_iter().take(count as usize) {
            let mut n = 0;
            let _ = GetPackagePathByFullName(PCWSTR(name.0), &mut n, PWSTR::null());
            if n == 0 {
                continue;
            }
            let mut buf = vec![0u16; n as usize];
            if GetPackagePathByFullName(PCWSTR(name.0), &mut n, PWSTR(buf.as_mut_ptr())).is_ok() {
                let folder = String::from_utf16_lossy(&buf[..n.saturating_sub(1) as usize]);
                if std::path::Path::new(&folder).is_dir() {
                    return Some(folder);
                }
            }
        }
        None
    }
}
fn location(item: &Item) -> Option<String> {
    if let Some(p) = path(item).filter(|p| std::path::Path::new(p).exists()) {
        return Some(p);
    }
    let id = item.target.strip_prefix(apps::APPS_FOLDER)?;
    if let Some(window) = apps::WindowScanner::default()
        .scan()
        .into_iter()
        .find(|w| w.aumid_raw.as_ref().is_some_and(|a| a.eq_ignore_ascii_case(id)) && std::path::Path::new(&w.exe_raw).is_file())
    {
        return Some(window.exe_raw);
    }
    if let Some((family, _)) = id.split_once('!') {
        return package_dir(family);
    }
    None
}
fn reveal(item: &Item) {
    let Some(file) = location(item) else {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
                HWND::default(),
                w!("Windows did not provide a local location for this app."),
                w!("Open file location"),
                windows::Win32::UI::WindowsAndMessaging::MB_OK,
            );
        }
        return;
    };
    if item.kind == "App" && std::path::Path::new(&file).is_dir() {
        apps::launch(&file, "");
        return;
    }
    unsafe {
        let mut pidl = std::ptr::null_mut();
        if SHParseDisplayName(&HSTRING::from(file.as_str()), None, &mut pidl, 0, None).is_ok() && !pidl.is_null() {
            let opened = SHOpenFolderAndSelectItems(pidl, None, 0).is_ok();
            CoTaskMemFree(Some(pidl.cast()));
            if opened {
                return;
            }
        }
    }
    if let Some(folder) = std::path::Path::new(&file).parent() {
        apps::launch(&folder.to_string_lossy(), "")
    }
}
pub fn available(item: &Item) -> bool {
    matches!(item.kind, "App" | "File" | "Folder")
}
fn settings_uri(target: &str) -> Option<String> {
    let (family, app) = target.strip_prefix(apps::APPS_FOLDER)?.split_once('!')?;
    if app.is_empty() || !family.contains('_') || !family.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return None;
    }
    Some(format!("ms-settings:appsfeatures-app?{family}"))
}
pub fn list(item: &Item, cfg: &Config) -> Vec<Item> {
    let mut rows = vec![];
    let mut add = |name: &str, key: &str| rows.push(Item::new(name, key, "Action", ""));
    add("Open", "open");
    if item.kind == "App" {
        let executable = path(item);
        if executable.as_ref().is_some_and(|p| p.to_lowercase().ends_with(".exe")) {
            add("Run as administrator", "admin")
        }
        if !cfg.pinned.iter().any(|p| p.path.eq_ignore_ascii_case(&item.target)) {
            add("Pin to dock", "pin")
        }
        if settings_uri(&item.target).is_some() {
            add("App settings", "settings")
        } else if executable.is_some() {
            add("App properties", "properties")
        }
        add("Uninstall…", "uninstall");
    }
    add("Open file location", "location");
    rows
}
pub fn power_command(item: &Item) -> Option<crate::power::Action> {
    if item.kind != "Power" { return None; }
    crate::power::Action::from_id(item.target.strip_prefix("power:")?.parse().ok()?)
}

pub fn run(dock: HWND, item: Item, action: &str) {
    if item.kind == "Power" {
        if action == "confirm-power"
            && let Some(command) = power_command(&item) {
            command.run();
        }
        return;
    }
    match action {
        "pin" => {
            crate::with_dock(dock, |d| {
                if d.edit_config(|c| {
                    if !c.pinned.iter().any(|p| p.path.eq_ignore_ascii_case(&item.target)) {
                        c.pinned.push(PinnedApp {
                            name: item.name,
                            path: item.target,
                            args: String::new(),
                            folder: vec![],
                        })
                    }
                }) {
                    d.refresh();
                }
            });
        }
        "admin" => {
            if let Some(p) = path(&item).filter(|p| p.to_lowercase().ends_with(".exe")) {
                unsafe {
                    ShellExecuteW(
                        HWND::default(),
                        w!("runas"),
                        &HSTRING::from(p),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
        }
        "location" => {
            std::thread::spawn(move || super::providers::com(|| reveal(&item)));
        }
        "settings" => {
            if let Some(uri) = settings_uri(&item.target) {
                apps::launch(&uri, "")
            }
        }
        "properties" => {
            if let Some(file) = path(&item) {
                std::thread::spawn(move || {
                    super::providers::com(|| unsafe {
                        let _ = SHObjectProperties(HWND::default(), SHOP_FILEPATH, &HSTRING::from(file), PCWSTR::null());
                    })
                });
            }
        }
        "uninstall" => apps::launch("ms-settings:appsfeatures", ""),
        "open" => apps::launch(&item.target, ""),
        _ => {}
    }
}
#[test]
fn settings_use_package_family_only() {
    assert_eq!(
        settings_uri(r"shell:AppsFolder\Vendor.Player_123!Main").as_deref(),
        Some("ms-settings:appsfeatures-app?Vendor.Player_123")
    );
    assert!(settings_uri(r"shell:AppsFolder\C:\App.exe").is_none());
}
#[test]
#[ignore = "Installed applications on Windows"]
fn installed_locations() {
    super::providers::com(|| {
        let catalog = super::providers::apps().unwrap();
        for name in ["BitChord", "Steam", "Epic Games Launcher", "Claude", "ChatGPT"] {
            let Some(app) = catalog.iter().find(|i| i.name == name) else { continue };
            let file = location(app);
            println!("{name} => {file:?}");
            assert!(file.is_some_and(|f| std::path::Path::new(&f).exists()), "{name}");
        }
    })
}
#[test]
fn actions_follow_target() {
    let app = Item::new("Test", r"C:\Test.exe", "App", "");
    let rows = list(&app, &Config::default());
    assert!(rows.iter().any(|i| i.target == "admin"));
    assert_eq!(list(&Item::new("Notes", r"C:\notes.txt", "File", ""), &Config::default()).len(), 2);
}
