#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_solo_release_opens() {
        let mut tap = Tap::default();
        for win in [91, 92] {
            assert!(!tap.event(win, true, false, true));
            assert!(!tap.event(win, true, false, false));
            assert!(tap.event(win, false, false, false));
            for k in [69, 68, 82, 76, 16, 32] {
                assert!(!tap.event(win, true, false, false));
                assert!(!tap.event(k, true, false, false));
                assert!(!tap.event(k, false, false, false));
                assert!(!tap.event(win, false, false, false));
            }
            assert!(!tap.event(win, true, true, false));
            assert!(!tap.event(win, false, false, false));
        }
    }
    #[test]
    fn the_first_tap_after_locking_with_win_l_opens() {
        let mut tap = Tap::default();
        assert!(!tap.event(91, true, false, true));
        assert!(!tap.event(76, true, false, false));
        // The PC locks: neither release is seen. Unlocked, the key is pressed anew.
        assert!(!tap.event(91, true, false, true));
        assert!(tap.event(91, false, false, false));
        // The same with the other Win key.
        assert!(!tap.event(91, true, false, true));
        assert!(!tap.event(76, true, false, false));
        assert!(!tap.event(92, true, false, true));
        assert!(tap.event(92, false, false, false));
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
    fn names(items: &[Item], q: &str) -> Vec<String> {
        rank(items, q, 40).into_iter().map(|i| i.name).collect()
    }
    fn file(name: &str) -> Item {
        Item::new(name, &format!("C:/{name}"), "File", "")
    }
    #[test]
    fn a_close_guess_stays_above_files_that_arrive_later() {
        let app = |n: &str| Item::new(n, n, "App", "");
        let mut guess = file("Excel costs.xlsx");
        guess.guess = true;
        let mut items = vec![guess, app("Excel"), app("Word"), file("inside only.pdf"), file("exel list.txt")];
        // The typed spelling exists as a file name, so guessed files stay away.
        assert_eq!(names(&items, "exel"), ["Excel", "exel list.txt", "inside only.pdf"]);
        items.remove(4);
        assert_eq!(names(&items, "exel"), ["Excel", "Excel costs.xlsx", "inside only.pdf"]);
        items.push(app("Exel Viewer"));
        assert_eq!(names(&items, "exel"), ["Exel Viewer", "inside only.pdf"]);
    }
    #[test]
    fn a_loose_guess_follows_files_with_the_name() {
        let items = [file("plan.docx"), Item::new("Media Player", "player", "App", ""), file("inside only.pdf")];
        assert_eq!(names(&items, "plan"), ["plan.docx", "Media Player", "inside only.pdf"]);
    }
    #[test]
    fn a_full_page_of_text_matches_does_not_bury_the_app() {
        let mut items: Vec<_> = (0..40).map(|n| file(&format!("generated {n}.js"))).collect();
        items.extend(["Task Manager", "Zen Browser", "Google Chrome", "Magazine"].map(|n| Item::new(n, n, "App", "")));
        for (q, app) in [("tak manager", "Task Manager"), ("chrd", "Google Chrome")] {
            assert_eq!(names(&items, q)[0], app, "{q}");
        }
        // Letters in the middle of another name don't prove the spelling right.
        assert_eq!(names(&items, "zin")[..2], ["Magazine", "Zen Browser"]);
    }
    #[test]
    fn only_the_closest_typos_are_kept() {
        let items = ["Xalculator Tools", "Old Calculator", "Calculator"].map(|n| Item::new(n, n, "App", ""));
        assert_eq!(names(&items, "calcolator"), ["Calculator", "Old Calculator"]);
    }
    #[test]
    fn initials_beat_files() {
        let items = [file("inside only.pdf"), file("vsc.txt"), Item::new("Visual Studio Code", "code", "App", "")];
        assert_eq!(names(&items, "vsc"), ["Visual Studio Code", "vsc.txt", "inside only.pdf"]);
    }
    #[test]
    fn guessed_rows_are_marked_and_dropped_when_nothing_fits() {
        let mut guess = file("Budget.xlsx");
        guess.guess = true;
        assert!(rank(&[guess.clone()], "budegt", 5)[0].guess);
        assert!(!rank(&[guess.clone()], "budget", 5)[0].guess);
        assert!(names(&[guess], "holiday").is_empty());
    }
    #[test]
    fn settings_understand_typos() {
        let items = providers::settings();
        let shut_down = format!("power:{}", crate::power::Action::ShutDown.id());
        for (q, target) in [
            ("bluetoth", "ms-settings:bluetooth"), ("wallpapre", "ms-settings:personalization-background"),
            ("shutdwon", shut_down.as_str()), ("blutooth settings", "ms-settings:bluetooth"),
        ] {
            assert_eq!(rank(&items, q, 5).first().map(|i| i.target.as_str()), Some(target), "{q}");
        }
    }
    #[test]
    fn similar_names_query_is_literal_and_scoped() {
        let none = Exclusions::default();
        let q = similar_query("budegt o'b", None, &none).unwrap();
        assert!(q.contains(r#""bu*""#) && q.contains(r#"AND ("o*") AND ("b*")"#));
        assert!(!q.contains("Search.Contents"));
        assert!(similar_query("budegt", Some(&[]), &none).is_none());
        assert!(similar_query("abc", None, &none).is_none());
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

    #[test]
    fn rows_keep_their_places_between_letters() {
        let names = |rows: &[Item]| rows.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        let items: Vec<_> = ["Stream", "Sound", "Storage", "Start", "Startup", "Stream Support"].iter().map(|n| Item::new(n, n, "App", "")).collect();
        let shown = names(&rank(&items, "s", 5));
        assert_eq!(shown, ["Stream", "Sound", "Storage", "Start", "Startup"]);
        // "Sound" goes. The new row takes its place and nothing else moves.
        let mut next = rank(&items, "st", 5);
        keep_places(&mut next, &shown);
        assert_eq!(names(&next), ["Stream", "Stream Support", "Storage", "Start", "Startup"]);
        // The best match comes first even if it was further away.
        let mut next = rank(&items, "sta", 5);
        keep_places(&mut next, &shown);
        assert_eq!(names(&next), ["Start", "Startup"]);
        // A better fit stays above a worse one, wherever they were.
        let mixed = [Item::new("Paint", "Paint", "App", ""), Item::new("Paper", "Paper", "App", ""), Item::new("My Pages", "My Pages", "App", "")];
        let mut next = rank(&mixed, "pa", 5);
        keep_places(&mut next, &["Paint", "My Pages", "Paper"].map(String::from));
        assert_eq!(names(&next), ["Paint", "Paper", "My Pages"]);
        // Late files never move the apps.
        let mut next = rank(&[file("storm.txt"), items[2].clone(), items[3].clone()], "st", 5);
        keep_places(&mut next, &["Storage", "storm.txt", "Start"].map(String::from));
        assert_eq!(names(&next), ["Storage", "Start", "storm.txt"]);
    }
}

/// How many typed-query results Search keeps. The result setting only sets how
/// many rows are visible at once; the rest are reached by scrolling.
pub(crate) const SCROLLBACK: usize = 40;

pub const SHORTCUTS: &[(&str, &str)] = &[
    ("off", crate::lang::nt!("Off")),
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
    /// `fresh`: neither Win key was down before. Locking the PC with Win+L hides the release of both
    /// keys, so a key still noted as held may not be.
    fn event(&mut self, key: u32, down: bool, modified: bool, fresh: bool) -> bool {
        if matches!(key, 91 | 92) && down && (self.held.is_none() || fresh) {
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
/// The fit of rows that keep the order they were given in.
const UNRANKED: (u8, u8) = (u8::MAX, 0);
/// The fit of rows left over from the last query.
const LEFT_OVER: (u8, u8) = (u8::MAX - 1, 0);
#[derive(Clone, PartialEq)]
struct Item {
    name: String,
    target: String,
    kind: &'static str,
    terms: String,
    /// Fits only by initials or with a typo. Such a file must still resemble the query to be shown.
    guess: bool,
    /// Left over from the last query to fill the list until the files for this one arrive.
    held: bool,
    /// How well it fits. Rows that fit equally well may trade places. See `keep_places`.
    fit: (u8, u8),
}
impl Item {
    fn new(name: &str, target: &str, kind: &'static str, aliases: &str) -> Self {
        Self {
            name: name.into(),
            target: target.into(),
            kind,
            // (Also found by its English name, whatever language it is shown in.)
            terms: format!("{name} {aliases} {}", crate::lang::english_of(name).unwrap_or("")).trim_end().to_lowercase(),
            guess: false,
            held: false,
            fit: UNRANKED,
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
    use matching::Fit;
    let typed = matching::Typed::new(q);
    let prefix = q.trim().to_lowercase().len();
    if prefix == 0 {
        return vec![];
    }
    let mut hits = Vec::new();
    // Closest typo, and whether an app or a file is really called what was typed.
    let (mut closest, mut named, mut named_file) = (u8::MAX, false, false);
    for item in items {
        let file = matches!(item.kind, "File" | "Folder");
        let fit = match typed.fit(&item.name, &item.terms, file) {
            // The index also returns files for the text inside them.
            None | Some(Fit::Typo { .. } | Fit::Initials) if file && !item.guess => None,
            None | Some(Fit::Initials) if file => continue,
            None => continue,
            fit => fit,
        };
        // Apps and settings are known at once and files arrive later. Close guesses go above
        // every file, so the row next to the field stays put. Text inside files comes last:
        // on a PC with source code almost any slip turns up in some file.
        let (group, level, literal) = match fit {
            Some(Fit::Literal(level)) => (if file { 3 } else { 0 }, level, true),
            Some(Fit::Initials) => (1, 0, false),
            None => (6, 0, true),
            Some(Fit::Typo { edits, lead }) => {
                closest = closest.min(edits);
                (if file { 5 } else if edits < 2 { 2 } else { 4 }, edits * 2 + u8::from(!lead), false)
            }
        };
        named |= group == 0 && typed.starts_a_word(&item.terms);
        named_file |= group == 3;
        // Personalization only breaks ties. Exact matches and file relevance stay intact.
        let boost = usage.filter(|_| fit != Some(Fit::Literal(0)) || file)
            .map_or(0, |(h, now)| h.score(item, if fit == Some(Fit::Literal(1)) { prefix } else { 0 }, now));
        // Among equal guesses the shorter name is the closer one.
        let length = if matches!(fit, Some(Fit::Typo { .. })) { item.name.len() } else { 0 };
        hits.push(((group, level, std::cmp::Reverse(boost), length), literal, item));
    }
    // A word that really names something wasn't a typo. Otherwise only the closest guesses help.
    hits.retain(|((group, level, ..), ..)| {
        !matches!(group, 2 | 4 | 5) || level / 2 == closest && !named && !(*group == 5 && named_file)
    });
    // Stable order keeps Windows Search relevance for equally ranked files.
    hits.sort_by_key(|(key, ..)| *key);
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter(|(.., i)| seen.insert(i.target.to_lowercase()))
        .take(limit)
        .map(|((group, level, ..), literal, i)| Item { guess: !literal, fit: (group, level), ..i.clone() })
        .collect()
}
/// Lets rows that were already on screen stay where they were, so the list doesn't shuffle
/// with every letter. Only rows that fit equally well trade places, and the best match
/// always comes first.
fn keep_places(rows: &mut [Item], shown: &[String]) {
    let end = rows.len().min(shown.len());
    let mut start = 1;
    while start < end {
        let fit = rows[start].fit;
        let stop = (start..end).find(|i| rows[*i].fit != fit).unwrap_or(end);
        if fit != UNRANKED {
            for place in start..stop {
                if let Some(from) = (start..stop).find(|i| rows[*i].target == shown[place]) {
                    rows.swap(from, place);
                }
            }
        }
        start = stop;
    }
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
    select(&parts.join(" OR "), "System.Search.Rank", limit, roots, excluded)
}

fn select(condition: &str, order: &str, limit: u32, roots: Option<&[String]>, excluded: &Exclusions) -> Option<String> {
    let scope = match roots {
        None => "SCOPE='file:'".to_string(),
        Some([]) => return None,
        Some(paths) => paths.iter().map(|p| {
            let path = p.replace('\\', "/").replace('\'', "''");
            format!("SCOPE='file:{path}'")
        }).collect::<Vec<_>>().join(" OR "),
    };
    // Apply before TOP so excluded results don't crowd out eligible matches.
    let mut exclusions = String::new();
    for folder in &excluded.0 {
        let path = folder.to_string_lossy().replace('\'', "''");
        let url = path.replace('\\', "/");
        exclusions.push_str(&format!(" AND NOT (SCOPE='file:{url}' OR System.ItemPathDisplay='{path}')"));
    }
    Some(format!(
        "SELECT TOP {limit} System.ItemNameDisplay, System.ItemPathDisplay, System.FileAttributes FROM SystemIndex WHERE ({scope}) AND ({condition}){exclusions} ORDER BY {order} DESC"
    ))
}

/// Names worth comparing for typos. The Windows index only matches the start of words,
/// so this asks for a wider set, newest first, and `providers::name_matches` picks from it.
fn similar_query(q: &str, roots: Option<&[String]>, excluded: &Exclusions) -> Option<String> {
    let words = matching::Typed::new(q).index_groups()?.iter()
        .map(|starts| format!("({})", starts.iter().map(|s| format!("\"{s}*\"")).collect::<Vec<_>>().join(" OR ")))
        .collect::<Vec<_>>()
        .join(" AND ");
    select(&format!("CONTAINS(System.FileName, '{words}')"), "System.DateModified", 1000, roots, excluded)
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
mod matching;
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
#[ignore = "Requires Windows Search. DOCK_TEST_TYPO sets what is typed"]
fn index_finds_names_with_a_typo() {
    providers::com(|| {
        let typed = std::env::var("DOCK_TEST_TYPO").unwrap_or("windwos".into());
        let none = Exclusions::default();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let as_typed = providers::files(&index_query(&typed, true, false, 40, None, &none).unwrap()).unwrap();
            let first = start.elapsed();
            let wide = providers::files(&similar_query(&typed, None, &none).unwrap()).unwrap();
            let looked = start.elapsed() - first;
            let found = providers::name_matches(&wide, &typed, 40);
            println!("{typed}: {} as typed in {first:?}, {} compared in {looked:?}, {} found", as_typed.len(), wide.len(), found.len());
            assert!(as_typed.is_empty() && !found.is_empty());
        }
        // Typing on gives up the wider look instead of reading every row.
        let mut rows = 0;
        let query = similar_query(&typed, None, &none).unwrap();
        let some = providers::files_while(&query, || { rows += 1; rows <= 2 }).unwrap();
        assert!(rows <= 3 && some.len() <= 2);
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
        // Missing spaces, a stray number before the target and common spellings.
        for q in ["10 lb to kg", "10lb to kg", "10lb to 4 kg", "10 pounds in kgs", "10LB  into kg"] {
            assert_eq!(addons::convert(q).as_deref(), Some("4.5359237 kg"), "{q}");
        }
        assert_eq!(addons::convert("5 in in cm").as_deref(), Some("12.7 cm"));
        assert_eq!(addons::convert("-40f to c").as_deref(), Some("-40 c"));
        for q in ["10 lb", "lb to kg", "10 days to kg", "10 to kg", "10 lb to 4", "10 lb to kg please"] {
            assert_eq!(addons::convert(q), None, "{q}");
        }
    }
    #[test]
    fn settings_that_do_not_rebuild() {
        let base = crate::config::Config::default();
        let mut next = base.clone();
        next.search.limit = 12;
        next.animation.popup_speed = 175.;
        next.widgets.now_playing_bar = false;
        assert!(!base.needs_rebuild(&next));
        // The glass's sliders restyle what's there; its colour's opacity is only the tint.
        next.appearance.liquid_rim = 90.;
        next.appearance.liquid_bend = 3.;
        next.appearance.liquid_blur = 7.;
        next.appearance.liquid_vivid = 2.;
        next.appearance.liquid_follow = !next.appearance.liquid_follow;
        assert!(base.glass_differs(&next));
        assert!(!base.needs_rebuild(&next));
        assert!(!base.icons_differ(&next));
        let mut tinted = base.clone();
        tinted.appearance.icon_tint.push('0');
        assert!(base.icons_differ(&tinted));
        let mut glass = base.clone();
        glass.appearance.background_color = "liquid".into();
        let mut tinted = glass.clone();
        tinted.appearance.liquid_dark = 70.;
        assert!(!glass.needs_rebuild(&tinted));
        let mut other = base.clone();
        other.appearance.background_color = "acrylic".into();
        assert!(base.needs_rebuild(&other));
        next.layout.icon_size += 1.;
        assert!(base.needs_rebuild(&next));
    }
}
