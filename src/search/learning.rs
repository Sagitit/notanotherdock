//! App IDs are hashed. File paths are stored separately under Windows user encryption.
mod files;
pub(super) use files::file_history;

use super::Item;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const MAX_ENTRIES: usize = 64;
const MAX_AGE: u64 = 24 * 90;

#[derive(Clone, Serialize, Deserialize)]
struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<(String, bool)>,
    weight: f32,
    hour: u64,
    // Length of the last matching name prefix, never arbitrary input.
    prefix: u8,
}

impl Usage {
    fn weight_at(&self, now: u64) -> f32 {
        let age = now.saturating_sub(self.hour);
        if age >= MAX_AGE {
            return 0.;
        }
        self.weight * (-(age as f32) / (24. * 10.)).exp2()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct History(HashMap<u64, Usage>);

pub(super) fn hour() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 3600
}

// Stable across launches. Collisions could only affect rank, never execution.
fn id(item: &Item) -> u64 {
    let seed = match item.kind {
        "File" => 1,
        "Folder" => 2,
        _ => 0xcbf29ce484222325,
    };
    item.target.bytes().fold(seed, |hash, byte| {
        (hash ^ u64::from(byte.to_ascii_lowercase())).wrapping_mul(0x100000001b3)
    })
}

pub(super) fn enabled(item: &Item, cfg: &crate::config::SearchConfig) -> bool {
    match item.kind {
        "App" | "Tool" => cfg.apps && cfg.learning,
        "File" | "Folder" => cfg.file_learning && (cfg.files || cfg.contents || cfg.work),
        _ => false,
    }
}

impl History {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn merge(&mut self, other: &Self) {
        // The UI only needs scores and the handful of verified suggestions.
        self.0.extend(
            other
                .0
                .iter()
                .map(|(k, v)| (*k, Usage { file: None, ..*v })),
        );
    }
    pub(super) fn record(&mut self, item: &Item, prefix: u8, now: u64) {
        let file = matches!(item.kind, "File" | "Folder");
        if file {
            if !files::local(&item.target) {
                return;
            }
        } else if !matches!(item.kind, "App" | "Tool") {
            return;
        }
        let key = id(item);
        self.0.retain(|_, u| now.saturating_sub(u.hour) < MAX_AGE);
        if self.0.len() >= MAX_ENTRIES && !self.0.contains_key(&key) {
            if let Some((&old, _)) = self.0.iter().min_by_key(|(_, u)| u.hour) {
                self.0.remove(&old);
            }
        }
        let u = self.0.entry(key).or_insert(Usage {
            file: file.then(|| (item.target.clone(), item.kind == "Folder")),
            weight: 0.,
            hour: now,
            prefix: 0,
        });
        u.weight = (u.weight_at(now) + 1.).min(16.);
        u.hour = now;
        if prefix > 0 {
            u.prefix = prefix;
        }
    }

    pub(super) fn score(&self, item: &Item, prefix: usize, now: u64) -> u32 {
        if self.0.is_empty() || !matches!(item.kind, "App" | "Tool" | "File" | "Folder") {
            return 0;
        }
        let Some(u) = self.0.get(&id(item)) else {
            return 0;
        };
        let weight = u.weight_at(now);
        if weight == 0. {
            return 0;
        }
        let recent = if now.saturating_sub(u.hour) < 24 {
            0.75
        } else {
            0.
        };
        let learned = if prefix != 0 && prefix == usize::from(u.prefix) {
            2.
        } else {
            0.
        };
        ((weight + recent + learned * weight.min(1.)) * 1024.) as u32
    }

    #[cfg(test)]
    pub(super) fn frequent(&self, items: &[Item], limit: usize, now: u64) -> Vec<Item> {
        self.suggestions(items, &[], limit, now)
    }
    pub(super) fn suggestions(
        &self,
        items: &[Item],
        paths: &[Item],
        limit: usize,
        now: u64,
    ) -> Vec<Item> {
        if self.0.is_empty() {
            return vec![];
        }
        let mut hits: Vec<_> = items
            .iter()
            .filter(|i| matches!(i.kind, "App" | "Tool"))
            .chain(paths)
            .filter_map(|item| {
                let score = self.score(item, 0, now);
                (score > 0).then_some((score, item))
            })
            .collect();
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let mut seen = std::collections::HashSet::new();
        hits.into_iter()
            .filter(|(_, i)| seen.insert(id(i)))
            .take(limit.min(5))
            .map(|(_, i)| i.clone())
            .collect()
    }
}

fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("search-usage.json")
}

static HISTORY: LazyLock<Mutex<Arc<History>>> = LazyLock::new(|| {
    let history = std::fs::metadata(path())
        .ok()
        .filter(|m| m.len() <= 16384)
        .and_then(|_| std::fs::read(path()).ok())
        .and_then(|bytes| serde_json::from_slice::<History>(&bytes).ok())
        .filter(|h| h.0.len() <= MAX_ENTRIES && h.0.values().all(|u| u.file.is_none()))
        .unwrap_or_default();
    Mutex::new(Arc::new(history))
});

pub(super) fn snapshot() -> Arc<History> {
    HISTORY.lock().map(|h| h.clone()).unwrap_or_default()
}

static WRITER: Mutex<()> = Mutex::new(());
use std::sync::atomic::{AtomicUsize, Ordering};
static GENERATION: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];

pub(super) struct Choice {
    prefix: u8,
    generation: usize,
}

impl Choice {
    pub(super) fn new(item: &Item, query: &str) -> Self {
        let q = query.trim().to_lowercase();
        let prefix = if item.name.to_lowercase().starts_with(&q) {
            q.len().try_into().unwrap_or(0)
        } else {
            0
        };
        Self {
            prefix,
            generation: GENERATION[usize::from(matches!(item.kind, "File" | "Folder"))]
                .load(Ordering::Relaxed),
        }
    }

    // Called on the launch worker only after Windows accepts the launch.
    pub(super) fn save(self, item: &Item) {
        let Ok(_guard) = WRITER.lock() else { return };
        let file = matches!(item.kind, "File" | "Folder");
        if self.generation != GENERATION[file as usize].load(Ordering::Relaxed) {
            return;
        }
        let store = if file { &files::STORE } else { &HISTORY };
        let Ok(mut history) = store.lock().map(|v| v.clone()) else {
            return;
        };
        Arc::make_mut(&mut history).record(item, self.prefix, hour());
        if let Ok(mut current) = store.lock() {
            *current = history.clone();
        }
        if file {
            files::save(&history);
        } else if let Ok(bytes) = serde_json::to_string(history.as_ref()) {
            let _ = crate::config::write_atomic(&path(), &bytes, false);
        }
    }
}

pub(crate) fn reset(files: bool) -> std::io::Result<()> {
    let _guard = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    GENERATION[files as usize].fetch_add(1, Ordering::Relaxed);
    let store = if files { &files::STORE } else { &HISTORY };
    if let Ok(mut current) = store.lock() {
        *current = Arc::default();
    }
    match std::fs::remove_file(if files { files::path() } else { path() }) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(name: &str) -> Item {
        Item::new(name, name, "App", "")
    }

    #[test]
    fn learns_prefix_before_truncation_and_preserves_exact_matches() {
        let items = [app("Teams"), app("Terminal"), app("Te")];
        let mut h = History::default();
        assert!(h.frequent(&items, 5, 100).is_empty());
        h.record(&items[1], 2, 100);
        assert_eq!(
            super::super::personalized(&items[..2], "TE", 1, &h, 100)[0].name,
            "Terminal"
        );
        assert_eq!(
            super::super::personalized(&items, "te", 1, &h, 100)[0].name,
            "Te"
        );
        assert!(super::super::personalized(&items, "abc", 5, &h, 100).is_empty());
        assert_eq!(h.frequent(&items, 5, 100)[0].name, "Terminal");
        assert!(h.frequent(&items[..1], 5, 100).is_empty());
    }

    #[test]
    fn prefix_affinity_wins_a_tie_and_unrelated_input_is_not_kept() {
        let items = [app("Teams"), app("Terminal")];
        let mut h = History::default();
        for (item, query) in items.iter().zip(["tea", "TE"]) {
            h.record(item, Choice::new(item, query).prefix, 14);
        }
        assert_eq!(Choice::new(&items[1], "some unrelated input").prefix, 0);
        assert_eq!(
            super::super::personalized(&items, "te", 1, &h, 14)[0].name,
            "Terminal"
        );
        assert_eq!(
            super::super::personalized(&items, "t", 1, &h, 14)[0].name,
            "Teams"
        );
        assert_eq!(
            super::super::personalized(&items, "te", 1, &History::default(), 14)[0].name,
            "Teams"
        );
    }

    #[test]
    fn frequency_recency_and_expiry_are_bounded() {
        let items = [app("Teams"), app("Terminal")];
        let mut h = History::default();
        for _ in 0..5 {
            h.record(&items[0], 0, 100);
        }
        h.record(&items[1], 0, 101);
        assert_eq!(h.frequent(&items, 1, 101)[0].name, "Teams");
        h.record(&items[1], 0, 100 + 24 * 35);
        assert_eq!(h.frequent(&items, 1, 100 + 24 * 35)[0].name, "Terminal");
        assert!(h.frequent(&items, 5, 100 + 24 * 130).is_empty());
        for i in 0..200 {
            h.record(&app(&i.to_string()), 0, 4000 + i);
        }
        assert_eq!(h.0.len(), MAX_ENTRIES);
    }

    #[test]
    fn app_and_path_learning_are_independent() {
        let mut cfg: crate::config::SearchConfig = serde_json::from_str("{}").unwrap();
        let app = app("test");
        let root = std::env::current_dir().unwrap();
        let items =
            ["File", "Folder"].map(|kind| Item::new("Test", root.to_str().unwrap(), kind, ""));
        assert!(enabled(&app, &cfg));
        assert!(items.iter().all(|i| !enabled(i, &cfg)));
        cfg.file_learning = true;
        cfg.learning = false;
        assert!(!enabled(&app, &cfg));
        assert!(items.iter().all(|i| enabled(i, &cfg)));
        let mut h = History::default();
        h.record(&items[1], 2, 100);
        let mut session = History::default();
        session.merge(&h);
        assert_eq!(
            super::super::personalized(&items, "te", 1, &session, 101)[0].kind,
            "Folder"
        );
        assert_eq!(
            super::super::personalized(&items, "te", 1, &History::default(), 101)[0].kind,
            "File"
        );
        assert_eq!(session.suggestions(&[], &items, 5, 101).len(), 1);
        assert!(session.frequent(&items, 5, 101).is_empty());
    }
    #[test]
    fn no_commands_or_relative_paths_in_app_history() {
        let mut h = History::default();
        for kind in ["File", "Folder", "Power", "Shortcut", "Setting", "Action"] {
            h.record(&Item::new("Private", "secret", kind, ""), 0, 20);
        }
        assert!(h.0.is_empty());
        let item = app("PrivateApp");
        h.record(&item, 2, 20);
        let json = serde_json::to_string(&h).unwrap();
        assert!(!json.contains("Private"));
        let restored: History = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.frequent(&[item], 1, 21).len(), 1);
    }
}

#[cfg(test)]
#[test]
#[ignore = "Local performance check, run with --release"]
fn benchmark_search_learning() {
    use std::{hint::black_box, time::Instant};
    let apps: Vec<_> = (0..1000)
        .map(|i| {
            Item::new(
                &format!("Test app {i}"),
                &format!("shell:AppsFolder\\Example.App{i}_family!App"),
                "App",
                "",
            )
        })
        .collect();
    let mut usage = History::default();
    for item in apps.iter().take(MAX_ENTRIES) {
        usage.record(item, 2, 1000);
    }
    let bench = |label: &str, run: &dyn Fn() -> Vec<Item>| {
        let mut samples = Vec::new();
        for _ in 0..500 {
            let start = Instant::now();
            black_box(run());
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        println!("{label} median {:?}, p95 {:?}", samples[250], samples[475]);
    };
    bench("No personalization", &|| super::rank(&apps, "te", 6));
    bench("Personalized", &|| {
        super::personalized(&apps, "te", 6, &usage, 1000)
    });
    bench(crate::lang::t("Frequent apps"), &|| usage.frequent(&apps, 6, 1000));
    let paths: Vec<_> = (0..64)
        .map(|i| {
            Item::new(
                &format!("Test {i}"),
                &format!(r"C:\Documents\Test {i}.txt"),
                "File",
                "",
            )
        })
        .collect();
    let mut files = History::default();
    for item in &paths {
        files.record(item, 2, 1000);
    }
    assert_eq!(files.0.len(), 64);
    usage.merge(&files);
    let mut mixed = apps.clone();
    mixed.extend_from_slice(&paths[..30]);
    bench("Mixed ranking", &|| {
        super::personalized(&mixed, "te", 6, &usage, 1000)
    });
    bench("Mixed suggestions", &|| {
        usage.suggestions(&apps, &paths[..5], 6, 1000)
    });
}
