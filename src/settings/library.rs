use crate::config::{self, Config, Edge};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, w},
};

const LIMIT: u64 = 4 * 1024 * 1024;
/// The setting that holds the private calendar links.
const LINKS: &str = "calendar_links";
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// `own`: the file stays on this PC (a backup), so it keeps the private calendar links too. A
/// profile or an export may be handed to someone else, and anyone with such a link can read the
/// calendar, so those leave them out.
fn encode(cfg: &Config, profile: bool, own: bool) -> io::Result<String> {
    let mut settings = serde_json::to_value(cfg)?;
    if !own {
        settings.as_object_mut().unwrap().remove(LINKS);
    }
    if profile {
        // A profile follows the desktop. Privacy, search, updates and taskbar ownership stay local.
        let mut keys = serde_json::to_value((&cfg.layout, &cfg.appearance, &cfg.widgets))?;
        let groups = keys.as_array_mut().unwrap();
        settings.as_object_mut().unwrap().retain(|key, _| {
            groups.iter().any(|g| g.get(key).is_some())
                || matches!(
                    key.as_str(),
                    "pinned"
                        | "recovered_pins"
                        | "keep_missing"
                        | "auto_hide"
                        | "smart_hide"
                        | "show_running_apps"
                        | "recycle_bin"
                        | "status_area"
                )
        });
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({
        "format":if profile {"harbor-profile"}else{"harbor-settings"},
        "version":1, "settings":settings
    }))?;
    if text.len() as u64 > LIMIT {
        return Err(invalid(crate::lang::t("Settings exceed 4 MiB.")));
    }
    Ok(text)
}

fn write(path: &Path, cfg: &Config, profile: bool) -> io::Result<()> {
    if !path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("json"))
    {
        return Err(invalid("Choose a file ending in .json."));
    }
    let live = config::config_path();
    if path.exists() && live.exists() && fs::canonicalize(path)? == fs::canonicalize(live)? {
        return Err(invalid(
            crate::lang::t("Choose a different file from the active configuration."),
        ));
    }
    config::write_atomic(path, &encode(cfg, profile, false)?, true)
}

fn snapshot(dir: &Path, cfg: &Config) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let stamp = format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}-{:03}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    );
    let text = encode(cfg, false, true)?;
    for n in 0..100 {
        let path = dir.join(format!("Dock {stamp}-{n:02}.json"));
        if !path.try_exists()? {
            config::write_atomic(&path, &text, true)?;
            return Ok(path);
        }
    }
    Err(invalid(crate::lang::t("Could not allocate a backup filename.")))
}

fn read(path: &Path, current: &Config, profile: bool) -> io::Result<Config> {
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err(invalid(crate::lang::t("File exceeds 4 MiB.")));
    }
    let doc: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let data = if doc.get("format").is_some() {
        let expected = if profile {
            "harbor-profile"
        } else {
            "harbor-settings"
        };
        if doc["format"] != expected || doc["version"] != 1 {
            return Err(invalid(crate::lang::t("Wrong file type or unsupported version.")));
        }
        &doc["settings"]
    } else if profile {
        return Err(invalid(crate::lang::t("Choose a saved desktop profile.")));
    } else {
        &doc
    };
    if !data["pinned"].is_array()
        || !data["icon_size"].is_number()
        || !data["icon_shape"].is_string()
        || (!profile && !data["animation_ms"].is_number())
    {
        return Err(invalid(crate::lang::t("This file is missing required dock settings.")));
    }
    let mut cfg: Config = serde_json::from_value(data.clone())?;
    // A file never takes this PC's calendar links away, and a profile never brings its own.
    if profile || data.get(LINKS).is_none() {
        cfg.widgets.calendar_links = current.widgets.calendar_links.clone();
    }
    if cfg.pinned.len() > 512
        || cfg.recovered_pins.len() > 512
        || cfg.pinned.iter().any(|p| {
            p.folder.len() > 128
                || (p.path.trim().is_empty() && p.folder.is_empty())
                || p.folder
                    .iter()
                    .any(|m| !m.folder.is_empty() || m.path.trim().is_empty())
        })
    {
        return Err(invalid(
            crate::lang::t("Check the number of pins, paths and folder contents."),
        ));
    }
    if !profile {
        return Ok(cfg.normalized());
    }
    let mut next = current.clone();
    next.layout = cfg.layout;
    next.appearance = cfg.appearance;
    next.widgets = cfg.widgets;
    next.pinned = cfg.pinned;
    next.recovered_pins = cfg.recovered_pins;
    next.keep_missing = cfg.keep_missing;
    next.behavior.auto_hide = cfg.behavior.auto_hide;
    next.behavior.smart_hide = cfg.behavior.smart_hide;
    next.behavior.show_running_apps = cfg.behavior.show_running_apps;
    next.behavior.recycle_bin = cfg.behavior.recycle_bin;
    next.status.status_area = cfg.status.status_area;
    Ok(next.normalized())
}

fn preset(cfg: &Config, key: &str) -> Config {
    let mut next = cfg.clone();
    let layout = &mut next.layout;
    let (edge, size, gap, mag, hide) = match key {
        "preset_compact" => (Edge::Bottom, 36., 4., 1.35, false),
        "preset_focus" => (Edge::Bottom, 48., 9., 1.15, true),
        "preset_side" => (Edge::Left, 42., 6., 1.4, false),
        _ => return next,
    };
    layout.dock_edge = edge;
    layout.icon_size = size;
    layout.spacing = gap;
    layout.magnification = mag;
    next.set_auto_hide(hide);
    if hide {
        next.behavior.smart_hide = false;
    }
    next
}

fn make_dialog(
    save: bool,
    title: &str,
    folder: Option<&Path>,
) -> windows::core::Result<IFileDialog> {
    unsafe {
        let dialog: IFileDialog = if save {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            d.cast()?
        } else {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.cast()?
        };
        dialog.SetTitle(&HSTRING::from(title))?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | if save {
                    FOS_OVERWRITEPROMPT
                } else {
                    FOS_FILEMUSTEXIST
                },
        )?;
        dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
            pszName: w!("Dock settings (*.json)"),
            pszSpec: w!("*.json"),
        }])?;
        dialog.SetDefaultExtension(w!("json"))?;
        if save {
            dialog.SetFileName(if folder.is_some() {
                w!("My desktop.json")
            } else {
                w!("Dock settings.json")
            })?;
        }
        if let Some(dir) = folder {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(dir.as_os_str()), None)?;
            dialog.SetFolder(&item)?;
        }
        Ok(dialog)
    }
}

fn picker(
    hwnd: HWND,
    save: bool,
    title: &str,
    folder: Option<&Path>,
) -> windows::core::Result<Option<PathBuf>> {
    let dialog = make_dialog(save, title, folder)?;
    dialog_path(hwnd, &dialog)
}

pub(super) fn excluded_folder(hwnd: HWND) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
        dialog.SetTitle(&windows::core::HSTRING::from(crate::lang::t("Exclude folder from dock search")))?;
        dialog.SetOkButtonLabel(&windows::core::HSTRING::from(crate::lang::t("Exclude folder")))?;
        dialog_path(hwnd, &dialog.cast()?)
    }
}

/// Asks for the picture that goes at the start of the top bar.
pub(super) fn bar_picture(hwnd: HWND) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_FILEMUSTEXIST)?;
        dialog.SetTitle(&windows::core::HSTRING::from(crate::lang::t("Choose an icon for the top bar")))?;
        dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: w!("Pictures (*.png, *.jpg, *.ico, *.bmp)"), pszSpec: w!("*.png;*.jpg;*.jpeg;*.ico;*.bmp") }])?;
        dialog_path(hwnd, &dialog.cast()?)
    }
}

/// Asks for a wallpaper of one's own.
pub(super) fn wallpaper_file(hwnd: HWND) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_FILEMUSTEXIST)?;
        dialog.SetTitle(&windows::core::HSTRING::from(crate::lang::t("Choose a wallpaper")))?;
        let kind = windows::core::HSTRING::from(crate::lang::t("Mac wallpapers (*.heic, *.heif)"));
        dialog.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(kind.as_ptr()), pszSpec: w!("*.heic;*.heif") }])?;
        dialog_path(hwnd, &dialog.cast()?)
    }
}

fn dialog_path(hwnd: HWND, dialog: &IFileDialog) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        if let Err(e) = dialog.Show(hwnd) {
            if e.code() == windows::core::HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e);
        }
        let path = crate::filedrop::item_name(&dialog.GetResult()?, SIGDN_FILESYSPATH);
        Ok(Some(PathBuf::from(path)))
    }
}

pub(super) fn run(hwnd: HWND, key: &str) {
    let result = manage(hwnd, key);
    let (text, style) = match result {
        Ok(None) => return,
        Ok(Some(message)) => (message, MB_ICONINFORMATION),
        Err(e) => (
            crate::lang::tf("The operation could not be completed.\n\n{e}", &[&(e)]),
            MB_ICONWARNING,
        ),
    };
    unsafe {
        MessageBoxW(
            hwnd,
            &HSTRING::from(text),
            &windows::core::HSTRING::from(crate::lang::t("Dock profiles and backups")),
            MB_OK | style,
        );
    }
}

fn manage(hwnd: HWND, key: &str) -> io::Result<Option<String>> {
    let Some(result) = super::with(|s| {
        s.commit_text();
        s.document.save()?;
        Ok::<_, io::Error>((s.document.cfg.clone(), s.document.revision.clone()))
    }) else {
        return Ok(None);
    };
    let (cfg, revision) = result?;
    let backups = config::config_dir().join(crate::lang::t("Backups"));
    let profiles = config::config_dir().join(crate::lang::t("Profiles"));
    if key == "back_up" {
        let path = snapshot(&backups, &cfg)?;
        return Ok(Some(crate::lang::tf("Settings backed up to\n{}", &[&(path.display())])));
    }
    let (next, label) = if key.starts_with("preset_") {
        let name = match key {
            "preset_side" => crate::lang::t("Left rail"),
            "preset_focus" => crate::lang::t("Focus"),
            _ => crate::lang::t("Compact"),
        };
        (
            preset(&cfg, key),
            crate::lang::tf("Apply the {name} layout? Your pins and widgets stay in place.", &[&(name)]),
        )
    } else {
        let (save, profile, title, dir) = match key {
            "save_profile" => (true, true, crate::lang::t("Save a named desktop profile"), Some(&profiles)),
            "load_profile" => (false, true, crate::lang::t("Choose a desktop profile"), Some(&profiles)),
            "recover_backup" => (false, false, crate::lang::t("Restore a settings backup"), Some(&backups)),
            "export_settings" => (true, false, crate::lang::t("Export dock settings"), None),
            "import_settings" => (false, false, crate::lang::t("Import dock settings"), None),
            _ => return Ok(None),
        };
        if let Some(dir) = dir {
            fs::create_dir_all(dir)?;
        }
        let Some(path) =
            picker(hwnd, save, title, dir.map(PathBuf::as_path)).map_err(io::Error::other)?
        else {
            return Ok(None);
        };
        if save {
            write(&path, &cfg, profile)?;
            return Ok(Some(crate::lang::tf("Saved to\n{}", &[&(path.display())])));
        }
        let next = read(&path, &cfg, profile)?;
        let scope = if profile {
            crate::lang::t("Switch layout, appearance, widgets and pins")
        } else {
            crate::lang::t("Replace dock settings and pins")
        };
        let label = crate::lang::tf("{scope} using this file?\n{}\n\n{} top-level pins. Only use trusted files. Pins may include program paths and launch arguments.", &[&(scope), &(path.display()), &(next.pinned.len())]);
        (next, label)
    };
    if next == cfg {
        return Ok(Some(crate::lang::t("These settings are already active.").into()));
    }
    let question = crate::lang::tf("{label}\n\nYour current settings will be backed up first.", &[&(label)]);
    if unsafe {
        MessageBoxW(
            hwnd,
            &HSTRING::from(question),
            &windows::core::HSTRING::from(crate::lang::t("Apply changes?")),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        )
    } != IDYES
    {
        return Ok(None);
    }
    snapshot(&backups, &cfg)?;
    next.save_checked(&revision, true, None)?;
    super::config_changed();
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Edge, PinnedApp};
    #[test]
    #[ignore = "Checks native dialogs and the current user's config without changing it"]
    fn hidden_profile_roundtrip() {
        use windows::Win32::System::Com::*;
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("harbor-native-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for save in [true, false] {
            let dialog = make_dialog(save, "Dock settings", Some(&dir)).unwrap();
            assert!(
                unsafe { dialog.GetOptions() }
                    .unwrap()
                    .contains(FOS_FORCEFILESYSTEM)
            );
        }
        let cfg = read(&config::config_path(), &Config::default(), false).unwrap();
        let path = dir.join("test.json");
        for profile in [true, false] {
            write(&path, &cfg, profile).unwrap();
            let restored = read(&path, &cfg, profile).unwrap();
            assert!(restored == cfg);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
        unsafe {
            CoUninitialize();
        }
    }
    #[test]
    fn calendar_links_stay_on_this_pc() {
        let dir = std::env::temp_dir().join(format!("harbor-library-links-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let link = |name: &str| format!("https://calendar.example/{name}.ics");
        let mut mine = Config::default();
        mine.widgets.calendar_links = link("mine");
        let mut here = Config::default();
        here.widgets.calendar_links = link("here");
        // A backup is this PC's own: it keeps them, and restoring brings them back.
        let backup = snapshot(&dir, &mine).unwrap();
        assert!(std::fs::read_to_string(&backup).unwrap().contains("mine.ics"));
        assert_eq!(read(&backup, &here, false).unwrap().widgets.calendar_links, link("mine"));
        // A profile or an export leaves them out, and reading one leaves this PC's alone.
        let file = dir.join("Shared.json");
        for profile in [true, false] {
            write(&file, &mine, profile).unwrap();
            assert!(!std::fs::read_to_string(&file).unwrap().contains(LINKS));
            assert_eq!(read(&file, &here, profile).unwrap().widgets.calendar_links, link("here"));
        }
        // A profile saved by an older version still holds them: they're not taken from it.
        std::fs::write(&file, encode(&mine, true, true).unwrap()).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("mine.ics"));
        assert_eq!(read(&file, &here, true).unwrap().widgets.calendar_links, link("here"));
        for path in [file, backup] {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn backups_profiles_and_presets() {
        let dir = std::env::temp_dir().join(format!("harbor-library-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut a = Config::default();
        a.layout.icon_size = 61.;
        a.pinned.push(PinnedApp {
            path: "example.exe".into(),
            args: "--work".into(),
            ..Default::default()
        });
        let backup = snapshot(&dir, &a).unwrap();
        let another = snapshot(&dir, &a).unwrap();
        assert_ne!(backup, another);
        let mut b = Config::default();
        b.search.limit = 2;
        b.behavior.hide_taskbar = !a.behavior.hide_taskbar;
        assert_eq!(read(&backup, &b, false).unwrap(), a);
        let file = dir.join("Work.json");
        write(&file, &a, true).unwrap();
        let loaded = read(&file, &b, true).unwrap();
        assert_eq!(loaded.layout, a.layout);
        assert_eq!(loaded.pinned, a.pinned);
        assert_eq!(loaded.search, b.search);
        assert_eq!(loaded.behavior.hide_taskbar, b.behavior.hide_taskbar);
        assert!(read(&file, &b, false).is_err());
        for key in ["preset_compact", "preset_side", "preset_focus"] {
            let changed = preset(&a, key);
            assert_ne!(changed.layout, a.layout);
            assert_eq!(changed.pinned, a.pinned);
            assert_eq!(changed.search, a.search);
            if key == "preset_side" {
                assert_eq!(changed.layout.dock_edge, Edge::Left);
            }
        }
        for bad in [
            "{}",
            "[]",
            "{",
            r#"{"version":200,"settings":{}}"#,
            r#"{"pinned":[]}"#,
        ] {
            std::fs::write(&file, bad).unwrap();
            assert!(read(&file, &b, false).is_err());
        }
        assert_eq!(read(&backup, &b, false).unwrap(), a);
        for path in [file, backup, another] {
            std::fs::remove_file(path).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
