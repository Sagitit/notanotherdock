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
        (crate::lang::t("Disk Management"), "diskmgmt.msc", "partitions|disks|create and format hard disk partitions"),
        (crate::lang::t("Computer Management"), "compmgmt.msc", "administration"),
        (crate::lang::t("Device Manager"), "devmgmt.msc", "drivers|devices"),
        (crate::lang::t("Event Viewer"), "eventvwr.msc", "logs"),
        (crate::lang::t("Services"), "services.msc", "windows services"),
        (crate::lang::t("Task Scheduler"), "taskschd.msc", "scheduled tasks"),
        (crate::lang::t("Local Group Policy Editor"), "gpedit.msc", "group policy"),
        (crate::lang::t("System Configuration"), "msconfig.exe", "msconfig"),
        (crate::lang::t("System Information"), "msinfo32.exe", "msinfo32"),
        (crate::lang::t("Disk Cleanup"), "cleanmgr.exe", "cleanmgr"),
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
pub(super) fn sync_roots(extra: &str) -> Vec<String> {
    use windows::Win32::System::Registry::*;
    let mut paths = vec![extra.to_string()];
    for var in ["OneDriveCommercial", "OneDriveConsumer", "OneDrive"] {
        if let Ok(path) = std::env::var(var) {
            paths.push(path);
        }
    }
    // Office libraries can be registered only under the individual business
    // account, even when the generic OneDrive environment variables are absent.
    for (base, field) in [
        (w!("Software\\SyncEngines\\Providers\\OneDrive"), w!("MountPoint")),
        (w!("Software\\Microsoft\\OneDrive\\Accounts"), w!("UserFolder")),
    ] {
        let mut key = HKEY::default();
        // SAFETY: buffers are writable for their stated lengths, counted in
        // UTF-16 units for names and bytes for registry values.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, base, 0, KEY_READ, &mut key).is_err() { continue; }
            for index in 0..256 {
                let mut name = [0u16; 1024];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, index, PWSTR(name.as_mut_ptr()), &mut len, None, PWSTR::null(), None, None).is_err() { break; }
                let mut buf = [0u16; 2048];
                let mut bytes = size_of_val(&buf) as u32;
                if RegGetValueW(key, PCWSTR(name.as_ptr()), field, RRF_RT_REG_SZ, None,
                                Some(buf.as_mut_ptr().cast()), Some(&mut bytes)).is_ok() {
                    paths.push(String::from_utf16_lossy(&buf[..(bytes as usize / 2).saturating_sub(1)]));
                }
                if !String::from_utf16_lossy(&name[..len as usize]).starts_with("Business") { continue; }
                let cache = HSTRING::from(format!("{}\\ScopeIdToMountPointPathCache", String::from_utf16_lossy(&name[..len as usize])));
                let mut mounts = HKEY::default();
                if RegOpenKeyExW(key, &cache, 0, KEY_READ, &mut mounts).is_err() { continue; }
                for i in 0..512 {
                    let mut n = name.len() as u32;
                    let mut ty = 0;
                    bytes = size_of_val(&buf) as u32;
                    if RegEnumValueW(mounts, i, PWSTR(name.as_mut_ptr()), &mut n, None, Some(&mut ty),
                        Some(buf.as_mut_ptr().cast()), Some(&mut bytes)).is_err() { break; }
                    if ty == REG_SZ.0 {
                        let data = &buf[..bytes as usize / 2];
                        paths.push(String::from_utf16_lossy(data.split(|&v| v == 0).next().unwrap_or_default()));
                    }
                }
                let _ = RegCloseKey(mounts);
            }
            let _ = RegCloseKey(key);
        }
    }
    paths.retain(|p| {
        use std::path::{Component, Path, Prefix};
        let path = Path::new(p);
        path.is_absolute() && path.parent().is_some()
            && matches!(path.components().next(), Some(Component::Prefix(c)) if matches!(c.kind(), Prefix::Disk(_)))
            && !path.components().any(|c| c == Component::ParentDir)
    });
    paths.retain(|p| std::path::Path::new(p).is_dir());
    paths.sort_by_key(|p| p.to_lowercase());
    paths.dedup_by(|a,b| a.eq_ignore_ascii_case(b));
    paths
}

pub(super) fn files(sql: &str) -> Result<Vec<Item>> {
    files_while(sql, || true)
}

/// Stops between rows once `keep_going` says no. The rows so far are returned.
pub(super) fn files_while(sql: &str, mut keep_going: impl FnMut() -> bool) -> Result<Vec<Item>> {
    let rs: IDispatch = unsafe { CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Recordset"))?, None, CLSCTX_INPROC_SERVER)? };
    let connection = "Provider=Search.CollatorDSO;Extended Properties=\"Application=Windows\";";
    call(&rs, w!("Open"), DISPATCH_METHOD, &mut [connection.into(), sql.into()])?;
    let fields = IDispatch::try_from(&call(&rs, w!("Fields"), DISPATCH_PROPERTYGET, &mut [])?)?;
    let field = |index: i32| IDispatch::try_from(&call(&fields, w!("Item"), DISPATCH_PROPERTYGET, &mut [index.into()])?);
    let (name, path, attributes) = (field(0)?, field(1)?, field(2)?);
    let read = |f: &IDispatch| call(f, w!("Value"), DISPATCH_PROPERTYGET, &mut []);
    let mut out = vec![];
    while keep_going() && !bool::try_from(&call(&rs, w!("EOF"), DISPATCH_PROPERTYGET, &mut [])?)? {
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
            crate::lang::t("Display settings"),
            "ms-settings:display",
            "Setting",
            "display|resolution|monitor|brightness|screen",
        ),
        Item::new(crate::lang::t("Night light"), "ms-settings:nightlight", "Setting", "blue light"),
        Item::new(crate::lang::t("Sound settings"), "ms-settings:sound", "Setting", "sound|audio|volume|speakers|microphone"),
        Item::new(crate::lang::t("Notifications"), "ms-settings:notifications", "Setting", "do not disturb|notification"),
        Item::new(crate::lang::t("Focus"), "ms-settings:quietmomentshome", "Setting", "focus session"),
        Item::new(crate::lang::t("Power and battery"), "ms-settings:powersleep", "Setting", "battery|power|sleep"),
        Item::new(crate::lang::t("Storage settings"), "ms-settings:storagesense", "Setting", "storage|disk space"),
        Item::new(crate::lang::t("Multitasking"), "ms-settings:multitasking", "Setting", "snap windows"),
        Item::new(crate::lang::t("About your PC"), "ms-settings:about", "Setting", "system info|computer name"),
        Item::new(crate::lang::t("Bluetooth settings"), "ms-settings:bluetooth", "Setting", "bluetooth|pair device"),
        Item::new(crate::lang::t("Mouse settings"), "ms-settings:mousetouchpad", "Setting", "mouse|pointer"),
        Item::new(crate::lang::t("Touchpad settings"), "ms-settings:devices-touchpad", "Setting", "touchpad|trackpad"),
        Item::new(crate::lang::t("Typing settings"), "ms-settings:typing", "Setting", "typing|keyboard"),
        Item::new(crate::lang::t("Printers and scanners"), "ms-settings:printers", "Setting", "printer|scanner"),
        Item::new(crate::lang::t("Network and internet"), "ms-settings:network-status", "Setting", "network|internet"),
        Item::new(crate::lang::t("Wi-Fi settings"), "ms-settings:network-wifi", "Setting", "wifi|wi-fi|wireless"),
        Item::new(crate::lang::t("Ethernet settings"), "ms-settings:network-ethernet", "Setting", "ethernet"),
        Item::new(crate::lang::t("VPN settings"), "ms-settings:network-vpn", "Setting", "vpn"),
        Item::new(crate::lang::t("Mobile hotspot"), "ms-settings:network-mobilehotspot", "Setting", "hotspot"),
        Item::new(crate::lang::t("Personalization"), "ms-settings:personalization", "Setting", "personalize"),
        Item::new(
            crate::lang::t("Background settings"),
            "ms-settings:personalization-background",
            "Setting",
            "background|wallpaper",
        ),
        Item::new(crate::lang::t("Colors"), "ms-settings:colors", "Setting", "color|dark mode|light mode"),
        Item::new(crate::lang::t("Themes"), "ms-settings:themes", "Setting", "theme"),
        Item::new(crate::lang::t("Lock screen"), "ms-settings:lockscreen", "Setting", ""),
        Item::new(crate::lang::t("Taskbar settings"), "ms-settings:taskbar", "Setting", "taskbar"),
        Item::new(crate::lang::t("Start settings"), "ms-settings:personalization-start", "Setting", "start menu"),
        Item::new(
            crate::lang::t("Installed apps"),
            "ms-settings:appsfeatures",
            "Setting",
            "uninstall|add or remove programs",
        ),
        Item::new(crate::lang::t("Default apps"), "ms-settings:defaultapps", "Setting", "file associations"),
        Item::new(crate::lang::t("Startup apps"), "ms-settings:startupapps", "Setting", "startup"),
        Item::new(crate::lang::t("Date and time"), "ms-settings:dateandtime", "Setting", "time zone|clock"),
        Item::new(crate::lang::t("Language and region"), "ms-settings:regionlanguage", "Setting", "language|region"),
        Item::new(crate::lang::t("Accessibility settings"), "ms-settings:easeofaccess", "Setting", "accessibility"),
        Item::new(crate::lang::t("Text size"), "ms-settings:easeofaccess-display", "Setting", "font size"),
        Item::new(crate::lang::t("Windows Update"), "ms-settings:windowsupdate", "Setting", "check for updates|update"),
        Item::new(
            crate::lang::t("Search indexing settings"),
            "ms-settings:search",
            "Setting",
            "search indexing|search index|search permissions",
        ),
        Item::new(crate::lang::t("Privacy and security"), "ms-settings:privacy", "Setting", "privacy"),
        Item::new(crate::lang::t("Windows Security"), "ms-settings:windowsdefender", "Setting", "defender|virus protection"),
        Item::new(crate::lang::t("Sign-in options"), "ms-settings:signinoptions", "Setting", "windows hello|pin|password"),
        Item::new(crate::lang::t("Game Mode"), "ms-settings:gaming-gamemode", "Setting", "gaming"),
        Item::new(crate::lang::t("Troubleshoot"), "ms-settings:troubleshoot", "Setting", "troubleshooter"),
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
        crate::diagnostics::fault(crate::diagnostics::Fault::SearchApps);
        return cached().map(|c| c.0).unwrap_or_default();
    };
    if let Ok(mut cache) = CATALOG.lock() {
        *cache = Some((std::time::Instant::now(), entries.clone()));
    }
    entries
}

/// Bounded breadth-first fallback for synced folders missing from SystemIndex.
/// Only directory entries are inspected. Never read document bodies, follow
/// symlinks or persist names. The worker is scoped to an open search panel.
pub(super) fn synced_names(roots: &[String], excluded: &super::Exclusions, mut keep_going: impl FnMut() -> bool) -> Option<(Vec<Item>,bool)> {
    use std::{collections::{HashSet, VecDeque}, path::PathBuf, time::Instant};
    let mut queue: VecDeque<_> = roots.iter().filter(|p| !excluded.contains(p)).map(PathBuf::from).collect();
    let mut seen = HashSet::new();
    let start = Instant::now();
    let mut out = Vec::new();
    let mut partial = false;
    while let Some(dir) = queue.pop_front() {
        if !keep_going() { return None; }
        if start.elapsed().as_secs() >= 5 { partial = true; break; }
        if !seen.insert(dir.clone()) || dir.is_symlink() { continue; }
        let Ok(entries) = std::fs::read_dir(&dir) else { partial = true; continue };
        for entry in entries {
            let Ok(entry) = entry else { partial = true; continue };
            if out.len().is_multiple_of(128) && !keep_going() { return None; }
            if out.len() >= 50_000 || start.elapsed().as_secs() >= 5 {
                return Some((out,true));
            }
            let Ok(kind) = entry.file_type() else { partial = true; continue };
            if kind.is_symlink() || !(kind.is_dir() || kind.is_file()) { continue; }
            let path = entry.path();
            if kind.is_dir() && excluded.contains(&path.to_string_lossy()) { continue; }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("~$") || name.eq_ignore_ascii_case("desktop.ini") { continue; }
            out.push(Item::new(&name, &path.to_string_lossy(), if kind.is_dir() { "Folder" } else { "File" }, ""));
            if kind.is_dir() { queue.push_back(path); }
        }
    }
    Some((out,partial))
}

/// Whether any of these files carries the typed words in its name, not only in its text.
pub(super) fn any_named(items: &[Item], terms: &str) -> bool {
    let typed = super::matching::Typed::new(terms);
    items.iter().any(|i| matches!(typed.fit(&i.name, &i.terms, true), Some(super::matching::Fit::Literal(_))))
}

/// Names that fit as typed. If there are none, the closest ones with a typo.
pub(super) fn name_matches(items: &[Item], terms: &str, limit: usize) -> Vec<Item> {
    use super::matching::{Fit, Typed};
    let typed = Typed::new(terms);
    let mut literal = vec![];
    let mut similar = vec![];
    let mut closest = u8::MAX;
    for item in items {
        match typed.fit(&item.name, &item.terms, true) {
            Some(Fit::Literal(_)) => literal.push(item),
            Some(Fit::Typo { edits, .. }) if literal.is_empty() && edits <= closest => {
                if edits < closest { similar.clear(); }
                closest = edits;
                similar.push(Item { guess: true, ..item.clone() });
            }
            _ => {}
        }
    }
    if literal.is_empty() {
        super::rank(&similar, terms, limit)
    } else {
        super::rank_candidates(literal, terms, limit)
    }
}

#[test]
fn excluded_sync_tree_is_skipped_even_as_a_separate_root() {
    let dir = std::env::temp_dir().join(format!("dock-sync-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let archive = dir.join("Archived");
    std::fs::create_dir(&archive).unwrap();
    std::fs::write(archive.join("hidden.txt"), "").unwrap();
    std::fs::create_dir(dir.join("Archived projects")).unwrap();
    let roots = [dir.display().to_string(), archive.display().to_string()];
    let excluded = super::Exclusions::new(&roots[1..]);
    let (items, partial) = synced_names(&roots, &excluded, || true).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!partial);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "Archived projects");
}

#[test]
fn exact_synced_name_wins_even_at_end_of_library() {
    let mut library: Vec<_> = (0..49999).map(|n| {
        let name = format!("Budget.xlsx backup {n}");
        Item::new(&name, &name, "File", "")
    }).collect();
    library.push(Item::new("Budget.xlsx", "Budget.xlsx", "File", ""));
    assert_eq!(name_matches(&library, "budget.xlsx", 10)[0].name, "Budget.xlsx");
}

#[test]
fn synced_names_fall_back_to_typos() {
    let library = ["Budget 2026.xlsx", "Holiday plan.docx"].map(|n| Item::new(n, n, "File", ""));
    let found = |q| name_matches(&library, q, 10).into_iter().map(|i| (i.name, i.guess)).collect::<Vec<_>>();
    assert_eq!(found("budegt"), [("Budget 2026.xlsx".to_string(), true)]);
    assert_eq!(found("budget"), [("Budget 2026.xlsx".to_string(), false)]);
    assert!(found("invoice").is_empty());
}

#[test]
#[ignore = "Uses the local Windows Shell and installed apps"]
fn installed_search_artwork() {
    com(|| {
        for (path, kind) in [(r"C:\Missing\sample.xlsx","File"),(r"C:\Missing\sample.docx","File"),
            (r"C:\Missing\photo.jpg","File"),(r"C:\Missing","Folder")] {
            assert!(crate::apps::search_icon(path,kind,48).is_some(),"{kind} artwork");
        }
        let catalog = apps().unwrap();
        let mut checked = [0;4];
        for item in &catalog {
            let path = item.target.to_ascii_lowercase();
            let group = if item.kind == "Tool" { 0 }
                else if crate::apps::office_exe(&item.target).is_some() { 1 }
                else if path.contains("microsoft.windows.photos_") { 2 }
                else if path.contains("microsoft.windowscalculator_") { 3 }
                else { continue };
            for size in [32,64] {
                let image = crate::apps::search_icon(&item.target,item.kind,size)
                    .unwrap_or_else(|| panic!("missing artwork for {}",item.name));
                assert!(!crate::apps::generic_artwork(&image),"generic artwork for {}",item.name);
            }
            checked[group] += 1;
        }
        for (name,count) in ["Tools","Office","Photos","Calculator"].into_iter().zip(checked) {
            if count == 0 { println!("{name} untested (absent from catalog)"); }
            else { println!("{name} checked {count}"); }
        }
        assert!(checked[0] > 0);
    });
}

#[test]
fn cancelled_sync_walk_cannot_become_a_cached_empty_result() {
    let missing = [std::env::temp_dir().join("nad-missing-sync-root-test").to_string_lossy().into_owned()];
    let excluded = super::Exclusions::default();
    assert!(synced_names(&missing,&excluded,||false).is_none());
    assert!(synced_names(&missing,&excluded,||true).unwrap().1);
    assert!(!synced_names(&[],&excluded,||true).unwrap().1);
}
