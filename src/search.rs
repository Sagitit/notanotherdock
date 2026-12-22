#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_solo_release_opens() {
        let mut tap = Tap::default();
        for win in [91, 92] {
            assert!(!tap.event(win, true, false));
            assert!(!tap.event(win, true, false));
            assert!(tap.event(win, false, false));
            for k in [69, 68, 82, 76, 16, 32] {
                assert!(!tap.event(win, true, false));
                assert!(!tap.event(k, true, false));
                assert!(!tap.event(k, false, false));
                assert!(!tap.event(win, false, false));
            }
            assert!(!tap.event(win, true, true));
            assert!(!tap.event(win, false, false));
        }
    }
    #[test]
    fn rank_unique_exact_first() {
        let input = ["Notebook", "Note", "Note", "Notepad"].map(|n| Item::new(n, n, "App", ""));
        assert_eq!(
            rank(&input, "note", 2).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["Note", "Notebook"]
        );
        assert!(rank(&input, "   ", 6).is_empty());
    }
    #[test]
    fn work_scope_never_falls_back_to_every_file() {
        assert!(scoped_sql("budget", true, true, 10, Some(&[])).is_none());
        let roots = [r"C:\Team's files".into(), r"D:\Sync".into()];
        let query = scoped_sql("budget", true, false, 10, Some(&roots)).unwrap();
        assert!(query.contains("(SCOPE='file:C:/Team''s files' OR SCOPE='file:D:/Sync') AND"));
    }
    #[test]
    fn index_terms_are_literal() {
        assert!(sql("'***", true, true, 40).is_none());
        let q = sql("a'b مرحبا", true, false, 40).unwrap();
        assert!(!q.contains("a'b") && q.contains("مرحبا") && !q.contains("Search.Contents"));
        assert!(!sql("test", false, true, 40).unwrap().contains("CONTAINS(System.FileName"));
    }
}

/// How many typed-query results Search keeps. The result setting only sets how
/// many rows are visible at once; the rest are reached by scrolling.
pub(crate) const SCROLLBACK: usize = 40;

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("off", "Off"),
    ("win", "Win"),
    ("alt_space", "Alt + Space"),
    ("ctrl_space", "Ctrl + Space"),
    ("ctrl_alt_space", "Ctrl + Alt + Space"),
];

#[derive(Default)]
struct Tap {
    held: Option<u32>,
    chord: bool,
}
impl Tap {
    fn event(&mut self, key: u32, down: bool, modified: bool) -> bool {
        if matches!(key, 91 | 92) && down && self.held.is_none() {
            self.held = Some(key);
            self.chord = modified;
        } else if self.held == Some(key) {
            if !down {
                self.held = None;
                return !self.chord;
            }
        } else if self.held.is_some() {
            self.chord = true;
        }
        false
    }
}
#[derive(Clone, PartialEq)]
struct Item {
    name: String,
    target: String,
    kind: &'static str,
    terms: String,
}
impl Item {
    fn new(name: &str, target: &str, kind: &'static str, aliases: &str) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
            kind,
            terms: format!("{name} {aliases}").to_lowercase(),
        }
    }
}
fn rank(items: &[Item], q: &str, limit: usize) -> Vec<Item> {
    rank_candidates(items, q, limit)
}

fn rank_candidates<'a>(items: impl IntoIterator<Item = &'a Item>, q: &str, limit: usize) -> Vec<Item> {
    ranked(items, q, limit, None)
}

fn personalized(items: &[Item], q: &str, limit: usize, history: &learning::History, now: u64) -> Vec<Item> {
    ranked(items, q, limit, Some((history, now)))
}

fn ranked<'a>(items: impl IntoIterator<Item = &'a Item>, q: &str, limit: usize, usage: Option<(&learning::History, u64)>) -> Vec<Item> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut hits = Vec::new();
    for item in items {
        let file = matches!(item.kind, "File" | "Folder");
        if !file && !q.split_whitespace().all(|w| item.terms.contains(w)) {
            continue;
        }
        let name = item.name.to_lowercase();
        let score = if name == q {
            0
        } else if name.starts_with(&q) {
            1
        } else if name.contains(&q) {
            2
        } else {
            3
        };
        // Personalization only breaks ties. Exact matches and file relevance stay intact.
        let boost = usage.filter(|_| score != 0 || file)
            .map_or(0, |(h, now)| h.score(item, if score == 1 { q.len() } else { 0 }, now));
        hits.push((score, file, std::cmp::Reverse(boost), item));
    }
    // Stable order keeps Windows Search relevance for equally ranked files.
    hits.sort_by_key(|(score, file, boost, _)| (*file, *score, *boost));
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter(|(_, _, _, i)| seen.insert(i.target.to_lowercase()))
        .take(limit)
        .map(|(_, _, _, i)| i.clone())
        .collect()
}
#[derive(Clone, Default)]
struct Exclusions(Vec<std::path::PathBuf>);

impl Exclusions {
    fn new(folders: &[String]) -> Self {
        Self(folders.iter().map(|p| std::path::PathBuf::from(p.to_lowercase()))
            .filter(|path| path.is_absolute()).collect())
    }

    fn contains(&self, path: &str) -> bool {
        if self.0.is_empty() { return false; }
        let lower = path.to_lowercase();
        let path = std::path::Path::new(&lower);
        self.0.iter().any(|folder| path.starts_with(folder))
    }
}

#[cfg(test)]
fn sql(q: &str, names: bool, contents: bool, limit: u32) -> Option<String> {
    scoped_sql(q, names, contents, limit, None)
}

#[cfg(test)]
fn scoped_sql(q: &str, names: bool, contents: bool, limit: u32, roots: Option<&[String]>) -> Option<String> {
    index_query(q, names, contents, limit, roots, &Exclusions::default())
}

fn index_query(q: &str, names: bool, contents: bool, limit: u32, roots: Option<&[String]>, excluded: &Exclusions) -> Option<String> {
    let scope = match roots {
        None => "SCOPE='file:'".to_string(),
        Some([]) => return None,
        Some(paths) => paths.iter().map(|p| {
            let path = p.replace('\\', "/").replace('\'', "''");
            format!("SCOPE='file:{path}'")
        }).collect::<Vec<_>>().join(" OR "),
    };
    let words = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(6)
        .map(|s| format!("\"{s}*\""))
        .collect::<Vec<_>>()
        .join(" AND ");
    if words.is_empty() {
        return None;
    }
    let mut parts = vec![];
    if names {
        parts.push(format!("CONTAINS(System.FileName, '{words}')"))
    }
    if contents {
        parts.push(format!("CONTAINS(System.Search.Contents, '{words}')"))
    }
    if parts.is_empty() {
        return None;
    }
    // Apply before TOP so excluded results don't crowd out eligible matches.
    let mut exclusions = String::new();
    for folder in &excluded.0 {
        let path = folder.to_string_lossy().replace('\'', "''");
        let url = path.replace('\\', "/");
        exclusions.push_str(&format!(" AND NOT (SCOPE='file:{url}' OR System.ItemPathDisplay='{path}')"));
    }
    Some(format!(
        "SELECT TOP {limit} System.ItemNameDisplay, System.ItemPathDisplay, System.FileAttributes FROM SystemIndex WHERE ({scope}) AND ({}){exclusions} ORDER BY System.Search.Rank DESC",
        parts.join(" OR ")
    ))
}

#[test]
fn excluded_folder_boundaries_and_index_scope() {
    let excluded = Exclusions::new(&[r"D:\Team's files\Archived\".into(), r"\\server\Share\Old".into()]);
    assert!(excluded.contains("d:/team's files/ARCHIVED"));
    assert!(excluded.contains(r"D:\Team's files\Archived\2025\file.xlsx"));
    assert!(excluded.contains(r"\\SERVER\share\old\file.txt"));
    assert!(!excluded.contains(r"D:\Team's files\Archived projects\file.xlsx"));
    let sql = index_query("budget", true, true, 8, None, &excluded).unwrap();
    assert!(sql.contains("NOT (SCOPE='file:d:/team''s files/archived/"));
}

mod actions;
pub(crate) fn desktop_target(target: &str) -> Option<String> {
    actions::path(&Item::new("", target, "App", ""))
}
pub(crate) fn desktop_catalog() -> Option<std::collections::HashSet<String>> {
    let ids: std::collections::HashSet<_> = providers::apps().ok()?.into_iter()
        .filter(|i| i.kind == "App").map(|i| i.target.to_lowercase()).collect();
    (!ids.is_empty()).then_some(ids)
}
pub(crate) mod learning;
pub(crate) mod addons;
mod providers;
#[test]
#[ignore = "Requires Windows Search"]
fn index_accepts_exclusions() {
    providers::com(|| {
        let excluded = Exclusions::new(&[r"C:\Windows\Temp".into()]);
        let query = index_query("windows", true, true, 12, None, &excluded).unwrap();
        let hits = providers::files(&query).unwrap();
        assert!(hits.iter().all(|row| !excluded.contains(&row.target)));
    });
}

#[test]
#[ignore = "Requires an interactive Windows profile with indexing enabled"]
fn local_providers() {
    providers::com(|| {
        let apps = providers::apps().unwrap();
        assert!(apps.len() > 5);
        for (names, content) in [(true,true),(true,false),(false,true)] {
            let start = std::time::Instant::now();
            let hits = providers::files(&sql("steam", names, content, 12).unwrap()).unwrap();
            println!("Steam names={names} content={content} {} hits {:?}", hits.len(), start.elapsed());
        }
        let files = providers::files(&sql("windows", true, true, 40).unwrap()).unwrap();
        println!("{} apps, {} index hits", apps.len(), files.len());
        assert!(!files.is_empty());
        for (names, contents) in [(true, false), (false, true)] {
            providers::files(&sql("windows", names, contents, 40).unwrap()).unwrap();
        }
    });
}

mod panel;
pub(crate) use panel::{dismiss, replaced, theme_changed};
mod shortcut;
pub use shortcut::{ID, TOGGLE, configure};

pub fn toggle() {
    panel::toggle()
}

#[test]
fn nearest_result_stays_at_bottom() {
    assert_eq!(panel::row_at(48., 3), Some(0));
    assert_eq!(panel::row_at(49., 3), Some(1));
    assert_eq!(panel::row_at(0., 3), None);
    assert_eq!(panel::row_at(145., 3), None);
}

#[test]
fn named_apps_and_settings_beat_exact_files() {
    let mut items = providers::settings();
    items.push(Item::new("Epic Games Launcher", "epic", "App", ""));
    items.push(Item::new("Epic Games", "file", "File", ""));
    items.push(Item::new("Wifi", "file2", "File", ""));
    assert_eq!(rank(&items, "epic games", 1)[0].target, "epic");
    assert_eq!(rank(&items, "wifi", 1)[0].target, "ms-settings:network-wifi");
}
#[test]
#[ignore = "Local Windows catalog and media checks"]
fn installed_sources() {
    providers::com(|| {
        let now = std::time::Instant::now();
        let apps = providers::reload();
        println!("Catalog {:?} entries {}", now.elapsed(), apps.len());
        let start = std::time::Instant::now();
        let (mut entries, fresh) = providers::cached().unwrap();
        assert!(fresh);
        entries.extend(providers::settings());
        let hit = rank(&entries, "epic games launcher", 5);
        println!("Cached catalog and first ranking {:?}", start.elapsed());
        assert_eq!(hit[0].kind, "App");
        println!(
            "Epic actions {:?}",
            actions::list(&hit[0], &crate::config::Config::default())
                .iter()
                .map(|i| i.target.as_str())
                .collect::<Vec<_>>()
        );
        assert!(crate::apps::load_icon(&hit[0].target, 40).is_some());
        let mut files = providers::files(&sql("wifi", true, true, 40).unwrap()).unwrap();
        entries.append(&mut files);
        assert_eq!(rank(&entries, "wifi", 5)[0].target, "ms-settings:network-wifi");
    });
}
pub fn warm() {
    std::thread::spawn(|| {
        let _ = learning::snapshot();
        providers::com(|| {
            providers::reload();
        })
    });
}
#[cfg(test)]
pub(crate) fn refresh_catalog() {
    providers::reload();
}

pub(crate) fn catalog_id(name: &str) -> Option<String> {
    let (apps, _) = providers::cached()?;
    let mut hits = apps.iter().filter(|i| i.name.eq_ignore_ascii_case(name));
    let entry = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    Some(entry.target.strip_prefix(crate::apps::APPS_FOLDER)?.into())
}

#[cfg(test)]
mod revisions {
    use super::*;
    #[test]
    fn local_math_and_units() {
        assert_eq!(addons::calculate("2+3*4").as_deref(), Some("14"));
        assert_eq!(addons::calculate("=(2+3)*-4").as_deref(), Some("-20"));
        assert_eq!(addons::calculate("20 / 0"), None);
        assert_eq!(addons::calculate("123"), None);
        assert_eq!(addons::convert("2 km to m").as_deref(), Some("2000 m"));
        assert_eq!(addons::convert("12 kg to m"), None);
    }
    #[test]
    fn settings_that_do_not_rebuild() {
        let base = crate::config::Config::default();
        let mut next = base.clone();
        next.search.limit = 12;
        next.animation.popup_speed = 175.;
        next.widgets.now_playing_bar = false;
        assert!(!base.needs_rebuild(&next));
        next.layout.icon_size += 1.;
        assert!(base.needs_rebuild(&next));
    }
}
