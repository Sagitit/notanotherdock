use super::*;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::core::{HSTRING, PCWSTR};

pub(super) fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("search-files.dat")
}

pub(super) fn local(target: &str) -> bool {
    let b = target.as_bytes();
    b.len() <= 4096
        && b.len() > 3
        && b[0].is_ascii_alphabetic()
        && &b[1..3] == b":\\"
        && unsafe { GetDriveTypeW(&HSTRING::from(&target[..3])) == 3 }
}

// Only the current Windows user can decrypt this cache. Never fall back to plaintext.
fn protect(bytes: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().ok()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
        .ok()?;
        if out.pbData.is_null() {
            return None;
        }
        let result = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData.cast()));
        Some(result)
    }
}

fn load() -> Option<History> {
    if std::fs::metadata(path()).ok()?.len() > 2 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path()).ok()?;
    let h: History = serde_json::from_slice(&protect(&bytes, false)?).ok()?;
    (h.0.len() <= MAX_ENTRIES && h.0.values().all(|u| u.file.is_some())).then_some(h)
}
pub(super) static STORE: LazyLock<Mutex<Arc<History>>> =
    LazyLock::new(|| Mutex::new(Arc::new(load().unwrap_or_default())));

pub(super) fn save(h: &History) {
    if let Some(data) = serde_json::to_vec(h).ok().and_then(|b| protect(&b, true)) {
        let _ = crate::config::write_atomic_bytes(&path(), &data, false);
    }
}

pub(in crate::search) fn file_history(limit: usize, excluded: &crate::search::Exclusions) -> (Arc<History>, Vec<Item>) {
    let history = STORE.lock().map(|h| h.clone()).unwrap_or_default();
    let rows = verified(&history, limit, hour(), excluded);
    (history, rows)
}

// Run on the index worker. Check only as many candidates as needed for the list.
fn verified(h: &History, limit: usize, now: u64, excluded: &crate::search::Exclusions) -> Vec<Item> {
    if limit == 0 {
        return vec![];
    }
    let mut candidates: Vec<_> =
        h.0.values()
            .filter_map(|u| {
                let (path, dir) = u.file.as_ref()?;
                let weight = u.weight_at(now);
                (weight > 0.).then_some((
                    weight
                        + if now.saturating_sub(u.hour) < 24 {
                            0.75
                        } else {
                            0.
                        },
                    path,
                    *dir,
                ))
            })
            .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    candidates
        .into_iter()
        .filter_map(|(_, path, dir)| {
            if excluded.contains(path) || !local(path) {
                return None;
            }
            let p = std::path::Path::new(path);
            let meta = p.metadata().ok()?;
            if !(if dir { meta.is_dir() } else { meta.is_file() }) {
                return None;
            }
            Some(Item::new(
                p.file_name()?.to_str()?,
                path,
                if dir { "Folder" } else { "File" },
                "",
            ))
        })
        .take(limit.min(5))
        .collect()
}

#[test]
fn independent_history_on_disk() {
    // Use a child process so the real profile and the other tests are never affected.
    let root = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("history-test-{}", std::process::id()));
    let profile = root.join("HarborDock");
    std::fs::create_dir_all(&profile).unwrap();
    for phase in ["save", "reload"] {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "search::learning::files::isolated_history_worker",
                "--ignored",
            ])
            .env("APPDATA", &root)
            .env("LOCALAPPDATA", &root)
            .env("HARBOR_HISTORY_TEST", phase)
            .env("HARBOR_HISTORY_ROOT", &root)
            .status()
            .unwrap();
        assert!(status.success());
        let dir = if cfg!(feature = "store") {
            root.join("HarborDock.Store")
        } else {
            profile.clone()
        };
        assert_eq!(dir.join("search-files.dat").exists(), phase == "save");
        if phase == "reload" && dir != profile {
            std::fs::remove_dir(dir).unwrap();
        }
    }
    std::fs::remove_dir(profile).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
#[ignore = "run by independent_history_on_disk with a temporary profile"]
fn isolated_history_worker() {
    let Ok(phase) = std::env::var("HARBOR_HISTORY_TEST") else {
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("HARBOR_HISTORY_ROOT").unwrap());
    assert!(root.starts_with(std::env::current_dir().unwrap().join("target")));
    assert_eq!(crate::config::config_dir().parent(), Some(root.as_path()));
    std::fs::create_dir_all(crate::config::config_dir()).unwrap();
    let folder = Item::new("Test", root.to_str().unwrap(), "Folder", "");
    if phase == "save" {
        let app = Item::new("Test", "test-app", "App", "");
        Choice::new(&app, "te").save(&app);
        Choice::new(&folder, "te").save(&folder);
    } else {
        assert_eq!(file_history(5, &Default::default()).1.len(), 1);
        let pending = Choice::new(&folder, "te");
        reset(true).unwrap();
        pending.save(&folder);
        assert!(file_history(5, &Default::default()).1.is_empty());
        assert_eq!(snapshot().0.len(), 1);
        reset(false).unwrap();
        assert!(root.exists());
    }
}

#[test]
fn encrypted_files_round_trip_and_skip_missing_targets() {
    let mut h = History::default();
    let root = std::env::current_dir().unwrap();
    for (p, kind) in [
        (root.clone(), "Folder"),
        (root.join("Cargo.toml"), "File"),
        (root.join("missing-example-123.test"), "File"),
    ] {
        h.record(&Item::new("test", p.to_str().unwrap(), kind, ""), 0, 20);
    }
    assert_eq!(h.0.len(), 3);
    let plain = serde_json::to_vec(&h).unwrap();
    let data = protect(&plain, true).unwrap();
    assert!(!data.windows(10).any(|w| w == b"Cargo.toml"));
    let restored: History = serde_json::from_slice(&protect(&data, false).unwrap()).unwrap();
    let none = crate::search::Exclusions::default();
    assert_eq!(verified(&restored, 5, 21, &none).len(), 2);
    assert_eq!(verified(&restored, 1, 21, &none).len(), 1);
    assert!(verified(&restored, 5, 21 + MAX_AGE, &none).is_empty());
    let excluded = crate::search::Exclusions::new(&[root.to_string_lossy().into_owned()]);
    assert!(verified(&restored, 5, 21, &excluded).is_empty());
    assert!(!local(r"\\server\share\secret"));
}
