use super::Item;
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::*,
};

pub(super) fn com(f: impl FnOnce()) {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        f();
        if init {
            CoUninitialize()
        }
    }
}

pub(super) fn apps() -> Result<Vec<Item>> {
    use crate::filedrop::item_name;
    let mut out = vec![];
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            items.Next(&mut slot, None)?;
            let Some(item) = slot[0].take() else { break };
            let name = item_name(&item, SIGDN_NORMALDISPLAY);
            let id = item_name(&item, SIGDN_PARENTRELATIVEPARSING);
            if !name.is_empty() && !id.is_empty() {
                out.push(Item::new(&name, &format!("{}{id}", crate::apps::APPS_FOLDER), "App", ""));
            }
        }
    }
    // The AppsFolder catalog omits many built-in management consoles.
    for (name, file, aliases) in [
        ("Disk Management", "diskmgmt.msc", "partitions|disks|create and format hard disk partitions"),
        ("Computer Management", "compmgmt.msc", "administration"),
        ("Device Manager", "devmgmt.msc", "drivers|devices"),
        ("Event Viewer", "eventvwr.msc", "logs"),
        ("Services", "services.msc", "windows services"),
        ("Task Scheduler", "taskschd.msc", "scheduled tasks"),
        ("Local Group Policy Editor", "gpedit.msc", "group policy"),
        ("System Configuration", "msconfig.exe", "msconfig"),
        ("System Information", "msinfo32.exe", "msinfo32"),
        ("Disk Cleanup", "cleanmgr.exe", "cleanmgr"),
    ] {
        let path = crate::apps::system_program(file);
        if std::path::Path::new(&path).is_file() && !out.iter().any(|i| i.name.eq_ignore_ascii_case(name)) {
            out.push(Item::new(name, &path, "Tool", &format!("{file}|{aliases}")));
        }
    }
    out.sort_by_cached_key(|i| i.name.to_lowercase());
    Ok(out)
}

// ADO Automation takes positional arguments in reverse order.
fn call(obj: &IDispatch, name: PCWSTR, flags: DISPATCH_FLAGS, args: &mut [VARIANT]) -> Result<VARIANT> {
    let mut id = 0;
    let mut value = VARIANT::default();
    let params = DISPPARAMS {
        rgvarg: args.as_mut_ptr(),
        cArgs: args.len() as u32,
        ..Default::default()
    };
    unsafe {
        obj.GetIDsOfNames(&GUID::zeroed(), &name, 1, 0, &mut id)?;
        obj.Invoke(id, &GUID::zeroed(), 0, flags, &params, Some(&mut value), None, None)?;
    }
    Ok(value)
}

/// Only the signed-in user's registered OneDrive and synced library roots.
pub(super) fn sync_roots() -> Vec<String> {
    use windows::Win32::System::Registry::*;
    let mut paths = Vec::new();
    for var in ["OneDriveCommercial", "OneDriveConsumer", "OneDrive"] {
        if let Ok(path) = std::env::var(var) {
            paths.push(path);
        }
    }
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\SyncEngines\\Providers\\OneDrive"), 0, KEY_READ, &mut key).is_ok() {
            for index in 0..128 {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, index, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() {
                    break;
                }
                let mut buf = [0u16; 2048];
                let mut bytes = (buf.len() * 2) as u32;
                if RegGetValueW(key, PCWSTR(name.as_ptr()), w!("MountPoint"), RRF_RT_REG_SZ, None,
                                Some(buf.as_mut_ptr().cast()), Some(&mut bytes)).is_ok() {
                    paths.push(String::from_utf16_lossy(&buf[..(bytes as usize / 2).saturating_sub(1)]));
                }
            }
            let _ = RegCloseKey(key);
        }
    }
    paths.retain(|p| std::path::Path::new(p).is_absolute() && std::path::Path::new(p).parent().is_some());
    paths.sort();
    paths.dedup();
    paths
}

pub(super) fn files(sql: &str) -> Result<Vec<Item>> {
    let rs: IDispatch = unsafe { CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Recordset"))?, None, CLSCTX_INPROC_SERVER)? };
    let connection = "Provider=Search.CollatorDSO;Extended Properties=\"Application=Windows\";";
    call(&rs, w!("Open"), DISPATCH_METHOD, &mut [connection.into(), sql.into()])?;
    let fields = IDispatch::try_from(&call(&rs, w!("Fields"), DISPATCH_PROPERTYGET, &mut [])?)?;
    let field = |index: i32| IDispatch::try_from(&call(&fields, w!("Item"), DISPATCH_PROPERTYGET, &mut [index.into()])?);
    let (name, path, attributes) = (field(0)?, field(1)?, field(2)?);
    let read = |f: &IDispatch| call(f, w!("Value"), DISPATCH_PROPERTYGET, &mut []);
    let mut out = vec![];
    while !bool::try_from(&call(&rs, w!("EOF"), DISPATCH_PROPERTYGET, &mut [])?)? {
        let target = read(&path)?.to_string();
        let title = read(&name)?.to_string();
        if std::path::Path::new(&target).is_absolute() && !title.is_empty() {
            let folder = u32::try_from(&read(&attributes)?).unwrap_or_default() & 16 != 0;
            out.push(Item::new(&title, &target, if folder { "Folder" } else { "File" }, ""));
        }
        call(&rs, w!("MoveNext"), DISPATCH_METHOD, &mut [])?;
    }
    Ok(out)
}

pub(super) fn settings() -> Vec<Item> {
    let mut list = vec![
        Item::new(
            "Display settings",
            "ms-settings:display",
            "Setting",
            "display|resolution|monitor|brightness|screen",
        ),
        Item::new("Night light", "ms-settings:nightlight", "Setting", "blue light"),
        Item::new("Sound settings", "ms-settings:sound", "Setting", "sound|audio|volume|speakers|microphone"),
        Item::new("Notifications", "ms-settings:notifications", "Setting", "do not disturb|notification"),
        Item::new("Focus", "ms-settings:quietmomentshome", "Setting", "focus session"),
        Item::new("Power and battery", "ms-settings:powersleep", "Setting", "battery|power|sleep"),
        Item::new("Storage settings", "ms-settings:storagesense", "Setting", "storage|disk space"),
        Item::new("Multitasking", "ms-settings:multitasking", "Setting", "snap windows"),
        Item::new("About your PC", "ms-settings:about", "Setting", "system info|computer name"),
        Item::new("Bluetooth settings", "ms-settings:bluetooth", "Setting", "bluetooth|pair device"),
        Item::new("Mouse settings", "ms-settings:mousetouchpad", "Setting", "mouse|pointer"),
        Item::new("Touchpad settings", "ms-settings:devices-touchpad", "Setting", "touchpad|trackpad"),
        Item::new("Typing settings", "ms-settings:typing", "Setting", "typing|keyboard"),
        Item::new("Printers and scanners", "ms-settings:printers", "Setting", "printer|scanner"),
        Item::new("Network and internet", "ms-settings:network-status", "Setting", "network|internet"),
        Item::new("Wi-Fi settings", "ms-settings:network-wifi", "Setting", "wifi|wi-fi|wireless"),
        Item::new("Ethernet settings", "ms-settings:network-ethernet", "Setting", "ethernet"),
        Item::new("VPN settings", "ms-settings:network-vpn", "Setting", "vpn"),
        Item::new("Mobile hotspot", "ms-settings:network-mobilehotspot", "Setting", "hotspot"),
        Item::new("Personalization", "ms-settings:personalization", "Setting", "personalize"),
        Item::new(
            "Background settings",
            "ms-settings:personalization-background",
            "Setting",
            "background|wallpaper",
        ),
        Item::new("Colors", "ms-settings:colors", "Setting", "color|dark mode|light mode"),
        Item::new("Themes", "ms-settings:themes", "Setting", "theme"),
        Item::new("Lock screen", "ms-settings:lockscreen", "Setting", ""),
        Item::new("Taskbar settings", "ms-settings:taskbar", "Setting", "taskbar"),
        Item::new("Start settings", "ms-settings:personalization-start", "Setting", "start menu"),
        Item::new(
            "Installed apps",
            "ms-settings:appsfeatures",
            "Setting",
            "uninstall|add or remove programs",
        ),
        Item::new("Default apps", "ms-settings:defaultapps", "Setting", "file associations"),
        Item::new("Startup apps", "ms-settings:startupapps", "Setting", "startup"),
        Item::new("Date and time", "ms-settings:dateandtime", "Setting", "time zone|clock"),
        Item::new("Language and region", "ms-settings:regionlanguage", "Setting", "language|region"),
        Item::new("Accessibility settings", "ms-settings:easeofaccess", "Setting", "accessibility"),
        Item::new("Text size", "ms-settings:easeofaccess-display", "Setting", "font size"),
        Item::new("Windows Update", "ms-settings:windowsupdate", "Setting", "check for updates|update"),
        Item::new(
            "Search indexing settings",
            "ms-settings:search",
            "Setting",
            "search indexing|search index|search permissions",
        ),
        Item::new("Privacy and security", "ms-settings:privacy", "Setting", "privacy"),
        Item::new("Windows Security", "ms-settings:windowsdefender", "Setting", "defender|virus protection"),
        Item::new("Sign-in options", "ms-settings:signinoptions", "Setting", "windows hello|pin|password"),
        Item::new("Game Mode", "ms-settings:gaming-gamemode", "Setting", "gaming"),
        Item::new("Troubleshoot", "ms-settings:troubleshoot", "Setting", "troubleshooter"),
    ];
    for action in crate::power::Action::ALL {
        let aliases = match action {
            crate::power::Action::ShutDown => "shutdown|power off|turn off",
            crate::power::Action::Restart => "reboot",
            crate::power::Action::SignOut => "log off|logout|signout",
            crate::power::Action::Lock => "lock pc",
            crate::power::Action::Sleep => "suspend",
        };
        list.push(Item::new(action.label(), &format!("power:{}",action.id()), "Power", aliases));
    }
    list
}
static CATALOG: std::sync::Mutex<Option<(std::time::Instant, Vec<Item>)>> = std::sync::Mutex::new(None);
pub(super) fn cached() -> Option<(Vec<Item>, bool)> {
    CATALOG
        .lock()
        .ok()?
        .as_ref()
        .map(|(time, apps)| (apps.clone(), time.elapsed().as_secs() < 90))
}
pub(super) fn reload() -> Vec<Item> {
    let Ok(entries) = apps() else {
        return cached().map(|c| c.0).unwrap_or_default();
    };
    if let Ok(mut cache) = CATALOG.lock() {
        *cache = Some((std::time::Instant::now(), entries.clone()));
    }
    entries
}
