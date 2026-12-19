//! Check launcher targets off the UI thread. Never delete shortcuts or programs.
use crate::{
    apps,
    config::{self, Config, PinnedApp},
    folders,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        Storage::{FileSystem::GetDriveTypeW, Packaging::Appx::GetPackagesByPackageFamily},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
    },
    core::{HSTRING, PWSTR},
};

fn fixed(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == b":\\"
        && unsafe { GetDriveTypeW(&HSTRING::from(&path[..3])) == 3 }
}

fn missing_package(id: &str) -> Option<bool> {
    let (family, app) = id.split_once('!')?;
    let (name, publisher) = family.rsplit_once('_')?;
    if name.is_empty()
        || app.is_empty()
        || publisher.len() != 13
        || !publisher.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return None;
    }
    let (mut count, mut len) = (0, 0);
    let result = unsafe {
        GetPackagesByPackageFamily(
            &HSTRING::from(family),
            &mut count,
            None,
            &mut len,
            PWSTR::null(),
        )
    };
    if result == ERROR_SUCCESS {
        Some(count == 0)
    } else if result == windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER && count > 0 {
        Some(false)
    } else {
        None
    }
}

// Missing paths are not proof of uninstall. Keep a reversible record, including
// the previous folder position, in the same atomic write as the visible pins.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Archived {
    pin: PinnedApp,
    index: usize,
    group: Option<(String, String, usize, Vec<String>)>,
}

impl Archived {
    fn restore(self, pins: &mut Vec<PinnedApp>) {
        let same = |p: &PinnedApp| p.path == self.pin.path && p.args == self.pin.args;
        if pins.iter().any(|p| same(p) || p.folder.iter().any(same)) {
            return;
        }
        if let Some((path, name, slot, others)) = self.group {
            if let Some(group) = pins
                .iter_mut()
                .find(|p| folders::is_folder(p) && p.path == path)
            {
                group.folder.insert(slot.min(group.folder.len()), self.pin);
                return;
            }
            if let Some(i) = pins.iter().position(|p| others.contains(&p.path)) {
                let other = std::mem::replace(
                    &mut pins[i],
                    PinnedApp {
                        path,
                        name,
                        ..Default::default()
                    },
                );
                let mut members = vec![other];
                members.insert(slot.min(1), self.pin);
                pins[i].folder = members;
                return;
            }
        }
        pins.insert(self.index.min(pins.len()), self.pin);
    }
}

pub fn restore_all(cfg: &mut Config) {
    while let Some(entry) = cfg.recovered_pins.pop() {
        cfg.keep_missing.push(entry.pin.path.clone());
        entry.restore(&mut cfg.pinned);
    }
}

#[derive(Default)]
struct Pending(HashMap<String, Instant>);

impl Pending {
    fn check(
        &mut self,
        cfg: &mut Config,
        now: Instant,
        mut status: impl FnMut(&str) -> Option<bool>,
    ) -> bool {
        let mut dirty = false;
        for i in (0..cfg.recovered_pins.len()).rev() {
            if status(&cfg.recovered_pins[i].pin.path) == Some(false) {
                cfg.recovered_pins.remove(i).restore(&mut cfg.pinned);
                dirty = true;
            }
        }
        let mut absent = HashSet::new();
        let mut keep = HashSet::new();
        for pin in cfg
            .pinned
            .iter()
            .flat_map(|p| std::iter::once(p).chain(&p.folder))
        {
            if folders::is_folder(pin) {
                continue;
            }
            let state = status(&pin.path);
            if state != Some(false) && cfg.keep_missing.contains(&pin.path) {
                keep.insert(pin.path.clone());
            } else if state == Some(true) {
                absent.insert(pin.path.clone());
            }
        }
        let old_count = cfg.keep_missing.len();
        cfg.keep_missing.retain(|p| keep.contains(p));
        dirty |= old_count != cfg.keep_missing.len();
        self.0.retain(|path, _| absent.contains(path));
        absent.retain(|path| {
            now.duration_since(*self.0.entry(path.clone()).or_insert(now))
                >= Duration::from_secs(120)
        });
        for index in (0..cfg.pinned.len()).rev() {
            let p = &mut cfg.pinned[index];
            if absent.contains(&p.path) && !folders::is_folder(p) {
                cfg.recovered_pins.push(Archived {
                    index,
                    pin: cfg.pinned.remove(index),
                    group: None,
                });
                dirty = true;
                continue;
            }
            if !p.folder.iter().any(|m| absent.contains(&m.path)) {
                continue;
            }
            let others: Vec<_> = p.folder.iter().map(|m| m.path.clone()).collect();
            for slot in (0..p.folder.len()).rev() {
                if absent.contains(&p.folder[slot].path) {
                    let group = Some((p.path.clone(), p.name.clone(), slot, others.clone()));
                    cfg.recovered_pins.push(Archived {
                        index,
                        pin: p.folder.remove(slot),
                        group,
                    });
                }
            }
            if p.folder.is_empty() {
                cfg.pinned.remove(index);
            } else if p.folder.len() == 1 {
                *p = p.folder.remove(0);
            }
            dirty = true;
        }
        dirty
    }
}

fn file_status(path: &str) -> Option<bool> {
    if !fixed(path) {
        return None;
    }
    Some(!Path::new(path).try_exists().ok()? && !apps::is_running(path))
}

// Resolve both actual desktops, including a redirected user desktop. A folder
// named "Desktop" elsewhere, or an offline desktop, is not evidence of removal.
fn on_desktop(shortcut: &Path) -> bool {
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};
    let Some(parent) = shortcut.parent().filter(|dir| dir.is_dir()) else {
        return false;
    };
    [FOLDERID_PublicDesktop, FOLDERID_Desktop]
        .iter()
        .filter_map(apps::known_folder_path)
        .any(|root| parent.as_os_str().eq_ignore_ascii_case(root.as_os_str()))
}

#[derive(Default)]
struct Sources {
    desktop: HashMap<String, String>,
    catalog: Option<(Instant, Option<HashSet<String>>)>,
}
impl Sources {
    fn missing(&mut self, path: &str) -> Option<bool> {
        let path = path.trim();
        if path
            .get(..apps::APPS_FOLDER.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(apps::APPS_FOLDER))
        {
            let id = &path[apps::APPS_FOLDER.len()..];
            if id.contains('!') {
                return missing_package(id);
            }
            if Path::new(id).is_absolute() {
                return file_status(id);
            }
            if self
                .catalog
                .as_ref()
                .is_none_or(|(t, _)| t.elapsed() >= Duration::from_secs(60))
            {
                self.catalog = Some((Instant::now(), crate::search::desktop_catalog()));
            }
            let registered = self
                .catalog
                .as_ref()?
                .1
                .as_ref()?
                .contains(&path.to_lowercase());
            if registered {
                if let Some(exe) = crate::search::desktop_target(path).filter(|s| fixed(s)) {
                    self.desktop.insert(path.into(), exe);
                }
                return Some(false);
            }
            if let Some(old) = self.desktop.get(path) {
                return file_status(old);
            }
            return Some(true);
        }
        if path.to_ascii_lowercase().ends_with(".lnk") {
            if !fixed(path) {
                return None;
            }
            if !Path::new(path).try_exists().ok()? {
                let lower = path.to_ascii_lowercase();
                return (lower.contains(r"\microsoft\windows\start menu\programs\")
                    || lower.contains(r"\quick launch\user pinned\taskbar\")
                    || on_desktop(Path::new(path))
                    || self.desktop.contains_key(path))
                .then_some(true);
            }
        }
        let exe = apps::resolve_target(path).exe?;
        if !exe.ends_with(".exe") {
            return None;
        }
        self.desktop.insert(path.into(), exe.clone());
        file_status(&exe)
    }
}

pub fn start() {
    std::thread::spawn(|| {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return;
        }
        let mut pending = Pending::default();
        let mut sources = Sources::default();
        loop {
            if let Ok(text) = std::fs::read_to_string(config::config_path())
                && let Ok(mut cfg) =
                    serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}'))
                && pending.check(&mut cfg, Instant::now(), |p| sources.missing(p))
            {
                // A concurrent edit wins. The existing watcher reloads every dock on success.
                let _ = cfg.save_checked(&text, true, None);
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pin(path: &str) -> PinnedApp {
        PinnedApp {
            path: path.into(),
            ..Default::default()
        }
    }
    #[test]
    fn interrupted_upgrade_folder_recovery_and_restart() {
        let mut state = Pending::default();
        let mut cfg = Config::default();
        cfg.pinned = vec![
            pin("a"),
            PinnedApp {
                folder: vec![pin("b"), pin("c")],
                ..pin("group")
            },
            pin("d"),
        ];
        let before = cfg.pinned.clone();
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        assert!(!state.check(&mut cfg, t, |_| Some(true)));
        assert!(!state.check(&mut cfg, at(60), |_| None));
        let absent = |p: &str| Some(matches!(p, "b" | "d"));
        assert!(!state.check(&mut cfg, at(90), absent));
        assert!(!state.check(&mut cfg, at(209), absent));
        assert!(state.check(&mut cfg, at(210), absent));
        assert_eq!(cfg.pinned, [pin("a"), pin("c")]);
        let mut restarted: Config =
            serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert!(Pending::default().check(&mut restarted, at(300), |_| Some(false)));
        assert_eq!(restarted.pinned, before);
        restore_all(&mut cfg);
        assert_eq!(cfg.pinned, before);
        assert!(!state.check(&mut cfg, at(500), absent));
        assert!(state.check(&mut cfg, at(530), |_| Some(false)));
        assert!(cfg.keep_missing.is_empty());
    }

    #[test]
    fn review_renamed_local_file() {
        let old = std::env::temp_dir().join(format!("hd-move-{}.exe", std::process::id()));
        let new = old.with_extension("moved");
        if !fixed(old.to_str().unwrap()) {
            return;
        }
        assert!(!new.exists());
        drop(std::fs::File::create_new(&old).unwrap());
        let mut cfg = Config::default();
        cfg.pinned = vec![pin(old.to_str().unwrap())];
        let original = cfg.pinned.clone();
        let mut state = Pending::default();
        let mut sources = Sources::default();
        let now = Instant::now();
        assert!(!state.check(&mut cfg, now, |p| sources.missing(p)));
        std::fs::rename(&old, &new).unwrap();
        for step in 1..=5 {
            state.check(&mut cfg, now + Duration::from_secs(step * 30), |p| {
                sources.missing(p)
            });
        }
        std::fs::remove_file(new).unwrap();
        assert!(cfg.pinned.is_empty());
        restore_all(&mut cfg);
        assert_eq!(cfg.pinned, original);
    }

    #[test]
    fn missing_desktop_shortcut_after_restart_is_recoverable() {
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};
        let root = apps::known_folder_path(&FOLDERID_PublicDesktop).unwrap();
        if !root.is_dir() || !fixed(root.to_str().unwrap()) {
            return;
        }
        let file = root.join(format!("hd-absent-{}.LNK", std::process::id()));
        let path = file.to_str().unwrap();
        assert!(!file.try_exists().unwrap());
        let mut sources = Sources::default();
        assert_eq!(sources.missing(path), Some(true));
        if let Some(user) = apps::known_folder_path(&FOLDERID_Desktop)
            && user.is_dir()
            && fixed(user.to_str().unwrap())
        {
            let other = user.join(file.file_name().unwrap());
            assert_eq!(sources.missing(other.to_str().unwrap()), Some(true));
        }
        let mut cfg = Config::default();
        cfg.pinned = vec![pin("other"), pin(path)];
        let original = cfg.pinned.clone();
        let mut pending = Pending::default();
        let now = Instant::now();
        for seconds in [0, 30, 60, 90, 119, 120] {
            assert_eq!(
                pending.check(&mut cfg, now + Duration::from_secs(seconds), |p| sources
                    .missing(p)),
                seconds == 120
            );
        }
        assert_eq!(cfg.pinned, [pin("other")]);
        restore_all(&mut cfg);
        assert_eq!(cfg.pinned, original);
        assert!(
            !pending.check(&mut cfg, now + Duration::from_secs(300), |p| sources
                .missing(p))
        );
        assert!(
            !pending.check(&mut cfg, now + Duration::from_secs(450), |p| sources
                .missing(p))
        );
        assert_eq!(cfg.pinned, original);
        let unrelated = std::env::temp_dir()
            .join("Desktop")
            .join(file.file_name().unwrap());
        assert_eq!(sources.missing(unrelated.to_str().unwrap()), None);
    }

    #[test]
    fn review_missing_desktop_search_pin() {
        let mut sources = Sources::default();
        let old = std::env::temp_dir().join("HarborReviewAbsentProgram.exe");
        assert_eq!(
            sources.missing(&format!("{}{}", apps::APPS_FOLDER, old.display())),
            Some(true)
        );
        sources.catalog = Some((Instant::now(), None));
        assert_eq!(sources.missing("shell:AppsFolder\\Desktop.App"), None);
        assert_eq!(sources.missing("relative.exe"), None);
        assert_eq!(
            missing_package("HarborDock.TestAbsent_123456789abcd!App"),
            Some(true)
        );
    }
}
