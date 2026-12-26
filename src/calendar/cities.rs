//! The Clock card's cities: which they are, and finding one by its name.

use crate::config::WidgetsConfig;
use std::sync::Mutex;

/// A city's name and its time zone as Windows calls it.
pub type City = (String, String);

/// How many the wide clock has room for.
pub const MOST: usize = 4;
/// How many of those found by a name are offered.
pub const HITS: usize = 6;

const USUAL: [(&str, &str); 4] = [("New York", "Eastern Standard Time"), ("London", "GMT Standard Time"), ("Dubai", "Arabian Standard Time"), ("Tokyo", "Tokyo Standard Time")];

/// The list a settings file starts out with.
pub fn usual() -> Vec<String> {
    USUAL.iter().map(|(name, zone)| format!("{name}|{zone}")).collect()
}

/// "Amman|Jordan Standard Time", as the settings file has it.
pub fn read(entry: &str) -> Option<City> {
    let (name, zone) = entry.split_once('|')?;
    (!name.trim().is_empty() && !zone.trim().is_empty()).then(|| (name.trim().to_string(), zone.trim().to_string()))
}

pub fn write(city: &City) -> String {
    format!("{}|{}", city.0.replace('|', " "), city.1)
}

/// The wide clock's cities: one to four (the usual ones if the settings name none).
pub fn chosen(w: &WidgetsConfig) -> Vec<City> {
    let list: Vec<City> = w.clock_cities.iter().filter_map(|e| read(e)).take(MOST).collect();
    if list.is_empty() { usual().iter().filter_map(|e| read(e)).collect() } else { list }
}

/// The small clock's city (None: the time here).
pub fn small(w: &WidgetsConfig) -> Option<City> {
    read(&w.clock_small_city)
}

static NOW: Mutex<Option<(Vec<City>, Option<City>)>> = Mutex::new(None);

/// What the clocks are drawn with, from the settings.
pub fn set(w: &WidgetsConfig) -> (Vec<City>, Option<City>) {
    let now = (chosen(w), small(w));
    if let Ok(mut n) = NOW.lock() {
        *n = Some(now.clone());
    }
    now
}

/// What [`set`] was last given.
pub fn shown() -> (Vec<City>, Option<City>) {
    NOW.lock().ok().and_then(|n| n.clone()).unwrap_or_else(|| (usual().iter().filter_map(|e| read(e)).collect(), None))
}

/// A city found by its name.
#[derive(Clone, PartialEq, Debug)]
pub struct Found {
    pub city: City,
    /// Where it is: "Amman Governorate, Jordan".
    pub place: String,
}

/// The last search by name.
#[derive(Clone, Default)]
pub struct Search {
    pub words: String,
    /// None while it's being looked up, or after it couldn't be.
    pub found: Option<Vec<Found>>,
    pub failed: bool,
}

/// The city being changed: what's found next takes its place rather than being added.
static CHANGING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(MOST);

pub fn changing(w: &WidgetsConfig) -> Option<usize> {
    Some(CHANGING.load(std::sync::atomic::Ordering::Relaxed)).filter(|i| *i < chosen(w).len())
}

pub fn change(i: Option<usize>) {
    CHANGING.store(i.unwrap_or(MOST), std::sync::atomic::Ordering::Relaxed);
}

/// Moves city `i` of the list ("up", "down") or takes it out ("remove"): the last one stays.
pub fn edit(w: &mut WidgetsConfig, i: usize, how: &str) {
    let mut list = chosen(w);
    if i >= list.len() {
        return;
    }
    match how {
        "up" if i > 0 => list.swap(i, i - 1),
        "down" if i + 1 < list.len() => list.swap(i, i + 1),
        "remove" if list.len() > 1 => {
            list.remove(i);
        }
        _ => return,
    }
    w.clock_cities = list.iter().map(write).collect();
}

/// Puts a city that was found on the list: in place of the one being changed, or after the others
/// if there's room. True if it went on.
pub fn put(w: &mut WidgetsConfig, city: &City) -> bool {
    let mut list = chosen(w);
    match changing(w) {
        Some(i) => list[i] = city.clone(),
        None if list.len() < MOST => list.push(city.clone()),
        None => return false,
    }
    w.clock_cities = list.iter().map(write).collect();
    true
}

#[test]
fn cities_are_added_changed_moved_and_removed() {
    let mut w = WidgetsConfig::default();
    let names = |w: &WidgetsConfig| chosen(w).into_iter().map(|c| c.0).collect::<Vec<_>>();
    let amman = ("Amman".to_string(), "Jordan Standard Time".to_string());
    change(None);
    assert!(!put(&mut w, &amman), "four is the most");
    change(Some(1));
    assert!(put(&mut w, &amman));
    change(None);
    assert_eq!(names(&w), ["New York", "Amman", "Dubai", "Tokyo"]);
    edit(&mut w, 1, "up");
    edit(&mut w, 3, "remove");
    assert_eq!(names(&w), ["Amman", "New York", "Dubai"]);
    edit(&mut w, 0, "remove");
    edit(&mut w, 0, "remove");
    edit(&mut w, 0, "remove");
    assert_eq!(names(&w), ["Dubai"], "one stays");
    assert!(put(&mut w, &amman));
    assert_eq!(names(&w), ["Dubai", "Amman"]);
}

static SEARCH: Mutex<Search> = Mutex::new(Search { words: String::new(), found: None, failed: false });

pub fn search_now() -> Search {
    SEARCH.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Looks `words` up (the same place the weather finds its city), and calls `done` when it has.
pub fn search(words: &str, done: impl FnOnce() + Send + 'static) {
    let words = words.trim().to_string();
    if let Ok(mut s) = SEARCH.lock() {
        *s = Search { words: words.clone(), found: None, failed: false };
    }
    if words.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let url = crate::widgets::weather::place_url(&words).replace("&count=1", "&count=12");
        let found = crate::net::get(&url, 256 * 1024, "application/json").ok().map(|body| parse(&body, windows_zone));
        if let Ok(mut s) = SEARCH.lock() {
            // (Something else may have been typed meanwhile.)
            if s.words != words {
                return;
            }
            s.failed = found.is_none();
            s.found = found;
        }
        done();
    });
}

/// The places in the answer that have a time zone Windows knows.
fn parse(body: &[u8], zone_of: impl Fn(&str) -> Option<String>) -> Vec<Found> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else { return Vec::new() };
    let mut out: Vec<Found> = Vec::new();
    for r in v["results"].as_array().into_iter().flatten() {
        let (Some(name), Some(zone)) = (r["name"].as_str(), r["timezone"].as_str().and_then(&zone_of)) else { continue };
        let place = [r["admin1"].as_str(), r["country"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let found = Found { city: (name.to_string(), zone), place };
        if !out.contains(&found) {
            out.push(found);
        }
    }
    out.truncate(HITS);
    out
}

/// Windows' name for a time zone of the world's list ("Asia/Amman").
pub fn windows_zone(iana: &str) -> Option<String> {
    use windows::Win32::Globalization::{U_ZERO_ERROR, ucal_getWindowsTimeZoneID};
    let id: Vec<u16> = iana.encode_utf16().collect();
    let mut out = [0u16; 128];
    let mut status = U_ZERO_ERROR;
    let len = unsafe { ucal_getWindowsTimeZoneID(id.as_ptr(), id.len() as i32, out.as_mut_ptr(), out.len() as i32, &mut status) };
    (status.0 <= 0 && len > 0).then(|| String::from_utf16_lossy(&out[..(len as usize).min(out.len())]))
}

#[test]
fn the_list_keeps_to_one_to_four() {
    let mut w = WidgetsConfig::default();
    assert_eq!(chosen(&w).len(), 4);
    w.clock_cities = vec!["Amman|Jordan Standard Time".into(), "nonsense".into()];
    assert_eq!(chosen(&w), [("Amman".to_string(), "Jordan Standard Time".to_string())]);
    w.clock_cities.clear();
    assert_eq!(chosen(&w)[1].0, "London");
    assert_eq!(small(&w), None);
}

#[test]
fn cities_windows_doesnt_name_have_a_time_zone() {
    for (iana, zone) in [("Asia/Amman", "Jordan Standard Time"), ("Asia/Riyadh", "Arab Standard Time"), ("America/Los_Angeles", "Pacific Standard Time")] {
        assert_eq!(windows_zone(iana).as_deref(), Some(zone));
    }
    assert_eq!(windows_zone("Nowhere/Here"), None);
    let body = br#"{"results":[{"name":"Amman","admin1":"Amman","country":"Jordan","timezone":"Asia/Amman"},{"name":"Lost","timezone":"Nowhere/Here"}]}"#;
    let got = parse(body, windows_zone);
    assert_eq!((got.len(), got[0].place.as_str()), (1, "Amman, Jordan"));
}
