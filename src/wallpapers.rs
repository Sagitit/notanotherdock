//! Wallpapers from Afterimage: the list of what's on the site, the small pictures of them, and
//! putting one on a screen.
//!
//! The site is only asked when the Wallpapers page is opened, and once a day with "Change it by
//! itself" on. A full picture is only downloaded when it's put on a screen. Everything is kept in
//! `%LOCALAPPDATA%\HarborDock\wallpapers`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Graphics::Imaging::*;
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::{DWPOS_FILL, DWPOS_SPAN, DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Error, HSTRING, PCWSTR};

use crate::mica::Picture;

const LIST: &str = "https://sagitit.github.io/afterimage-wallpapers/wallpapers.json";
/// Where else the list may send us for a picture (the big files may move to these).
const ALSO: [&str; 3] = [
    // Where the site keeps its full-size pictures.
    "https://afterimage-art.sagitit.workers.dev/wallpapers/",
    "https://github.com/sagitit/afterimage-wallpapers/releases/download/",
    "https://raw.githubusercontent.com/sagitit/afterimage-wallpapers/",
];
const LIST_MAX: usize = 512 * 1024;
const THUMB_MAX: usize = 600 * 1024;
const FULL_MAX: usize = 40 * 1024 * 1024;
/// How old the list may be before opening the page asks again.
const FRESH_SECS: u64 = 10 * 60;
/// Small pictures fetched at once.
const WORKERS: usize = 4;
const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub collection: String,
    pub thumb: String,
    pub file: String,
    #[serde(default)]
    pub bytes: u64,
}

#[derive(Deserialize)]
struct List {
    version: u32,
    wallpapers: Vec<Item>,
}

/// What's on one screen.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    id: String,
    /// Which part of a picture wider than the screen shows: 0 its left edge, 1 its right.
    pan: f32,
}

/// What's remembered between runs.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// Every wallpaper that has been on the page: the others are new.
    seen: Vec<String>,
    saved: Vec<String>,
    daily: bool,
    from_saved: bool,
    /// When the daily change last happened (seconds since 1970).
    changed: u64,
    /// By the screen's Windows name.
    screens: BTreeMap<String, Shown>,
}

struct Store {
    state: State,
    items: Vec<Item>,
    /// Which part of the list is on show: "" (all), "saved" or a collection.
    tab: String,
    /// The wallpaper in the big picture.
    pick: String,
    screen: usize,
    /// The part dragged to and not yet put on the screen.
    pan: Option<f32>,
    checking: bool,
    checked: Option<Instant>,
    failed: bool,
    /// What's kept on this PC, in words. Counted off the window's thread (see `count_disk`).
    disk: String,
    /// The screens as the desktop knows them (see `look_at_screens`).
    monitors: Vec<(String, RECT)>,
    /// The wallpaper being downloaded or put up.
    busy: Option<String>,
    set_failed: bool,
    /// The small pictures decoded so far, at the size asked for.
    pictures: HashMap<(String, u32, u32), Arc<Picture>>,
    queued: HashSet<(String, u32, u32)>,
    queue: VecDeque<(String, u32, u32)>,
    workers: usize,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let state: State = std::fs::read(dir().join("state.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let items = std::fs::read(dir().join("list.json")).ok().and_then(|b| parse(&b, &source()).ok()).unwrap_or_default();
    Mutex::new(Store {
        state,
        items,
        tab: String::new(),
        pick: String::new(),
        screen: 0,
        pan: None,
        checking: false,
        checked: None,
        failed: false,
        disk: String::new(),
        monitors: Vec::new(),
        busy: None,
        set_failed: false,
        pictures: HashMap::new(),
        queued: HashSet::new(),
        queue: VecDeque::new(),
        workers: 0,
    })
});
/// The window to tell when something here has changed, and with which message.
static NOTIFY: AtomicIsize = AtomicIsize::new(0);
static NOTIFY_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// A "pictures arrived" message is on its way: the next ones needn't send another.
static PICTURES_SENT: AtomicBool = AtomicBool::new(false);
static CHANGING: AtomicBool = AtomicBool::new(false);

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("HarborDock").join("wallpapers")
}

/// The list's address. Test builds can point it elsewhere.
fn source() -> String {
    if cfg!(any(debug_assertions, feature = "update-test"))
        && let Ok(url) = std::env::var("HARBOR_WALLPAPERS_URL")
    {
        return url;
    }
    LIST.into()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn save(state: &State) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(bytes) = serde_json::to_vec(state) {
        let _ = write(&dir().join("state.json"), &bytes);
    }
}

/// Writes a whole file or none of it.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}

fn notify() {
    let hwnd = NOTIFY.load(Ordering::Relaxed);
    if hwnd != 0 {
        unsafe {
            let _ = PostMessageW(HWND(hwnd as *mut _), NOTIFY_MSG.load(Ordering::Relaxed), WPARAM(0), LPARAM(0));
        }
    }
}

/// Small pictures arrived: nothing moves, so the page is only painted again, and once for all
/// that arrive before it gets to it. (The message's `WPARAM` is 1.)
fn notify_pictures() {
    let window = NOTIFY.load(Ordering::Relaxed);
    if window != 0 && !PICTURES_SENT.swap(true, Ordering::SeqCst) {
        let sent = unsafe { PostMessageW(HWND(window as *mut _), NOTIFY_MSG.load(Ordering::Relaxed), WPARAM(1), LPARAM(0)) };
        if sent.is_err() {
            PICTURES_SENT.store(false, Ordering::SeqCst);
        }
    }
}

/// The window has the "pictures arrived" message: later ones send a new one.
pub fn pictures_taken() {
    PICTURES_SENT.store(false, Ordering::SeqCst);
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                f();
                CoUninitialize();
            }
        })
        .is_ok()
}

// ---------------------------------------------------------------- the list

/// An address from the list made whole, or None if it points somewhere it shouldn't.
fn resolve(list_url: &str, address: &str) -> Option<String> {
    let base = &list_url[..list_url.rfind('/')? + 1];
    if address.contains("..") || address.contains('\\') || address.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if address.starts_with("https://") {
        return (address.starts_with(base) || ALSO.iter().any(|a| address.starts_with(a))).then(|| address.to_string());
    }
    if address.is_empty() || address.starts_with('/') || address.contains(':') {
        return None;
    }
    Some(format!("{base}{address}"))
}

/// An id names files on the PC, so it's only letters, numbers and hyphens.
fn good_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn parse(bytes: &[u8], url: &str) -> Result<Vec<Item>, String> {
    let list: List = serde_json::from_slice(bytes).map_err(|_| "the list can't be read".to_string())?;
    if list.version != 1 {
        return Err("the list is for a newer dock".into());
    }
    let mut ids = HashSet::new();
    Ok(list
        .wallpapers
        .into_iter()
        .take(2000)
        .filter_map(|mut item| {
            item.thumb = resolve(url, &item.thumb)?;
            item.file = resolve(url, &item.file)?;
            item.name.truncate(item.name.char_indices().nth(60).map_or(item.name.len(), |c| c.0));
            (good_id(&item.id) && !item.name.is_empty() && ids.insert(item.id.clone())).then_some(item)
        })
        .collect())
}

fn fetch_list() -> Result<Vec<Item>, String> {
    let url = source();
    let bytes = crate::net::get(&url, LIST_MAX, "application/json")?;
    let items = parse(&bytes, &url)?;
    let _ = std::fs::create_dir_all(dir());
    let _ = write(&dir().join("list.json"), &bytes);
    Ok(items)
}

/// Takes in a fresh list. The very first one has nothing "new" in it.
fn take(s: &mut Store, items: Vec<Item>) {
    if s.state.seen.is_empty() {
        s.state.seen = items.iter().map(|i| i.id.clone()).collect();
        save(&s.state);
    }
    s.items = items;
}

/// The page is on show in `hwnd`: asks the site for its list unless that was just done.
pub fn open(hwnd: HWND, msg: u32) {
    NOTIFY.store(hwnd.0 as isize, Ordering::Relaxed);
    NOTIFY_MSG.store(msg, Ordering::Relaxed);
    pictures_taken();
    look_at_screens();
    count_disk();
    let mut s = store();
    if s.checking || s.checked.is_some_and(|t| t.elapsed().as_secs() < FRESH_SECS && !s.failed) {
        return;
    }
    s.checking = true;
    let started = spawn("wallpaper list", || {
        let result = fetch_list();
        {
            let mut s = store();
            s.checking = false;
            s.checked = Some(Instant::now());
            s.failed = result.is_err();
            match result {
                Ok(items) => take(&mut s, items),
                Err(e) => crate::health::log(&format!("wallpapers: {e}")),
            }
        }
        notify();
    });
    s.checking = started;
}

/// Said beside the page's title: when the site was last asked.
pub fn status() -> String {
    let s = store();
    let checked = match s.checked {
        _ if s.checking => "checking now".into(),
        None => return "From Afterimage".into(),
        Some(_) if s.failed => "couldn't check just now".into(),
        Some(at) => format!("checked {}", ago(at.elapsed().as_secs())),
    };
    format!("From Afterimage, {checked}")
}

fn ago(secs: u64) -> String {
    let (n, unit) = match secs {
        0..60 => return "just now".into(),
        60..3600 => (secs / 60, "minute"),
        _ => (secs / 3600, "hour"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// The page is left: what was new has been seen, and the pictures are let go.
pub fn close() {
    let mut s = store();
    let new: Vec<String> = new_ids(&s);
    if !new.is_empty() {
        s.state.seen.extend(new);
        save(&s.state);
    }
    s.pictures.clear();
    s.queued.clear();
    s.queue.clear();
    s.pan = None;
    s.set_failed = false;
}

fn new_ids(s: &Store) -> Vec<String> {
    if s.state.seen.is_empty() {
        return Vec::new();
    }
    let seen: HashSet<&str> = s.state.seen.iter().map(String::as_str).collect();
    s.items.iter().filter(|i| !seen.contains(i.id.as_str())).map(|i| i.id.clone()).collect()
}

pub fn new_count() -> usize {
    new_ids(&store()).len()
}

// ---------------------------------------------------------------- what the page shows

pub struct Screen {
    pub name: String,
    pub size: (u32, u32),
}

/// The screens, left to right.
pub fn screens() -> Vec<Screen> {
    let displays = crate::dock::list_displays();
    let many = displays.len() > 1;
    displays
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let size = ((d.rect.right - d.rect.left).max(1) as u32, (d.rect.bottom - d.rect.top).max(1) as u32);
            let shape = if size.1 > size.0 { " (tall)" } else { "" };
            Screen { name: if many { format!("Screen {}{shape}", i + 1) } else { "This screen".into() }, size }
        })
        .collect()
}

pub struct Page {
    pub new: Vec<String>,
    pub shown: Vec<String>,
    pub tabs: Vec<(String, String)>,
    pub tab: String,
    /// Said instead of the pictures when there are none.
    pub empty: Option<(&'static str, &'static str)>,
    pub from_saved: bool,
    pub disk: String,
}

fn title(collection: &str) -> String {
    match collection {
        "gradient" => "Gradients".into(),
        c => c.split('-').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" "),
    }
}

pub fn page() -> Page {
    let s = store();
    let mut tabs: Vec<(String, String)> = vec![("".into(), "All".into()), ("saved".into(), "Saved".into())];
    for c in s.items.iter().map(|i| &i.collection).filter(|c| !c.is_empty() && c.is_ascii()) {
        if !tabs.iter().any(|t| t.0 == *c) {
            tabs.push((c.clone(), title(c)));
        }
    }
    let shown: Vec<String> = s
        .items
        .iter()
        .filter(|i| match s.tab.as_str() {
            "" => true,
            "saved" => s.state.saved.contains(&i.id),
            c => i.collection == c,
        })
        .map(|i| i.id.clone())
        .collect();
    let empty = if !s.items.is_empty() {
        (shown.is_empty()).then_some(("Nothing saved yet", "Press the heart on a wallpaper to keep it here"))
    } else if s.checking {
        Some(("Looking at Afterimage", "This takes a moment the first time"))
    } else {
        Some(("Afterimage couldn't be reached", "Check the internet connection, then open this page again"))
    };
    Page {
        new: if s.tab.is_empty() { new_ids(&s) } else { Vec::new() },
        shown,
        tabs,
        tab: s.tab.clone(),
        empty,
        from_saved: s.state.from_saved,
        disk: s.disk.clone(),
    }
}

/// Reading the folders takes milliseconds: never while the page is being drawn.
fn count_disk() {
    spawn("wallpaper folders", || {
        let line = disk_line();
        let changed = {
            let mut s = store();
            let changed = s.disk != line;
            s.disk = line;
            changed
        };
        if changed {
            notify();
        }
    });
}

fn files(folder: &str) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(dir().join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (e.path(), m.len())))
        .collect()
}

fn disk_line() -> String {
    let full = files("full");
    let all: u64 = ["full", "applied", "thumbs"].iter().flat_map(|f| files(f)).map(|f| f.1).sum();
    let n = full.len();
    format!("{n} full wallpaper{}, {} MB in all", if n == 1 { "" } else { "s" }, all.div_ceil(1_000_000))
}

/// What the big picture's side says.
pub struct Hero {
    pub id: String,
    pub name: String,
    pub info: String,
    pub screens: Vec<String>,
    pub screen: usize,
    /// The screen's width over its height.
    pub shape: f32,
    /// The narrowest of all the screens' shapes.
    pub tallest: f32,
    pub pan: f32,
    pub button: &'static str,
    pub can_set: bool,
    pub saved: bool,
}

/// Asks the desktop for its screens on another thread. Never on the window's own: the question
/// goes to Explorer, and Windows throws away a click on minimize, maximize or close that's
/// waiting while the thread waits for the answer.
pub fn look_at_screens() {
    spawn("wallpaper screens", || {
        let found = monitors();
        let changed = {
            let mut s = store();
            let changed = s.monitors != found;
            s.monitors = found;
            changed
        };
        if changed {
            notify();
        }
    });
}

/// The screen's Windows name and rectangle. (Not for the window's thread: see above.)
fn monitors() -> Vec<(String, RECT)> {
    let mut found = Vec::new();
    unsafe {
        let Ok(wall) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) else { return found };
        for i in 0..wall.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(id) = wall.GetMonitorDevicePathAt(i) else { continue };
            // (A screen that's been unplugged still has a name, but no place.)
            if let Ok(rect) = wall.GetMonitorRECT(PCWSTR(id.0)) {
                found.push((id.to_string().unwrap_or_default(), rect));
            }
            CoTaskMemFree(Some(id.0 as *const _));
        }
    }
    found.sort_by_key(|(_, r)| (r.left, r.top));
    found
}

/// The big picture: the one picked, else the one on the screen, else the first.
pub fn hero() -> Option<Hero> {
    let screens = screens();
    let mut s = store();
    let monitors = s.monitors.clone();
    let screen = s.screen.min(screens.len().saturating_sub(1));
    s.screen = screen;
    let on = monitors.get(screen).and_then(|m| s.state.screens.get(&m.0)).cloned().unwrap_or_default();
    let item = s.items.iter().find(|i| i.id == s.pick).or_else(|| s.items.iter().find(|i| i.id == on.id)).or_else(|| s.items.first())?.clone();
    let size = screens.get(screen)?.size;
    let kept = dir().join("full").join(&item.id).exists();
    let pan = s.pan.unwrap_or(if on.id == item.id { on.pan } else { 0.5 });
    let is_on = on.id == item.id && (pan - on.pan).abs() < 0.005;
    let busy = s.busy.is_some();
    let button = if s.busy.as_deref() == Some(&item.id) {
        if kept { "Setting it" } else { "Downloading" }
    } else if s.set_failed {
        "Try again"
    } else if is_on {
        "On this screen"
    } else {
        "Set as wallpaper"
    };
    let mut info = Vec::new();
    if !item.collection.is_empty() {
        info.push(title(&item.collection));
    }
    // (The site says so in the file's name.)
    if item.file.contains("-4k.") {
        info.push("4K".into());
    }
    if item.bytes > 0 {
        info.push(format!("{:.1} MB", item.bytes as f64 / 1e6));
    }
    if kept {
        info.push("on this PC".into());
    }
    Some(Hero {
        saved: s.state.saved.contains(&item.id),
        can_set: !busy && !is_on,
        id: item.id,
        name: item.name,
        info: info.join(", "),
        tallest: screens.iter().map(|s| s.size.0 as f32 / s.size.1 as f32).fold(f32::MAX, f32::min),
        screens: screens.into_iter().map(|s| s.name).collect(),
        screen,
        shape: size.0 as f32 / size.1 as f32,
        pan,
        button,
    })
}

pub fn name(id: &str) -> String {
    store().items.iter().find(|i| i.id == id).map(|i| i.name.clone()).unwrap_or_default()
}

pub fn is_new(id: &str) -> bool {
    let s = store();
    !s.state.seen.is_empty() && !s.state.seen.iter().any(|x| x == id)
}

/// The id of the wallpaper in the big picture.
pub fn picked() -> String {
    hero().map(|h| h.id).unwrap_or_default()
}

pub fn pick(id: &str) {
    let mut s = store();
    s.pick = id.into();
    s.pan = None;
    s.set_failed = false;
}

pub fn set_screen(screen: usize) {
    let mut s = store();
    s.screen = screen;
    s.pan = None;
}

pub fn drag_to(pan: f32) {
    store().pan = Some(pan.clamp(0.0, 1.0));
}

pub fn set_tab(tab: &str) {
    store().tab = tab.into();
}

pub fn toggle_saved() {
    let id = picked();
    let mut s = store();
    match s.state.saved.iter().position(|x| *x == id) {
        Some(k) => {
            s.state.saved.remove(k);
        }
        None if !id.is_empty() => s.state.saved.push(id),
        None => {}
    }
    save(&s.state);
}

pub fn daily() -> bool {
    store().state.daily
}

pub fn set_daily(on: bool) {
    let mut s = store();
    s.state.daily = on;
    // The first change is a day from now.
    s.state.changed = now();
    save(&s.state);
}

pub fn set_from_saved(saved: bool) {
    let mut s = store();
    s.state.from_saved = saved;
    save(&s.state);
}

/// Deletes the full pictures that are neither saved nor on a screen.
pub fn remove_unused() {
    let s = store();
    let used: HashSet<&str> = s.state.saved.iter().map(String::as_str).chain(s.state.screens.values().map(|x| x.id.as_str())).collect();
    for (path, _) in files("full") {
        if path.file_name().and_then(|n| n.to_str()).is_none_or(|n| !used.contains(n)) {
            let _ = std::fs::remove_file(path);
        }
    }
    count_disk();
}

// ---------------------------------------------------------------- the small pictures

/// The small picture of `id` cut to `w` x `h`. None while it's being fetched.
pub fn picture(id: &str, w: u32, h: u32) -> Option<Arc<Picture>> {
    let key = (id.to_string(), w.max(1), h.max(1));
    let mut s = store();
    if let Some(p) = s.pictures.get(&key) {
        return Some(p.clone());
    }
    if s.queued.insert(key.clone()) {
        s.queue.push_back(key);
        if s.workers < WORKERS && spawn("wallpaper pictures", work) {
            s.workers += 1;
        }
    }
    None
}

fn work() {
    loop {
        let (key, url) = {
            let mut s = store();
            // The last asked for is what's on show now.
            let Some(key) = s.queue.pop_back() else {
                s.workers -= 1;
                return;
            };
            let url = s.items.iter().find(|i| i.id == key.0).map(|i| i.thumb.clone());
            (key, url)
        };
        let Some(url) = url else { continue };
        match small(&key, &url) {
            Ok(p) => {
                store().pictures.insert(key, Arc::new(p));
                notify_pictures();
            }
            // (Left in `queued`: not asked again until the page is opened again.)
            Err(e) => crate::health::log(&format!("wallpaper picture: {e}")),
        }
    }
}

/// The kept copy of the small picture is named after its address, so a changed one is fetched.
fn thumb_file(id: &str, url: &str) -> PathBuf {
    let stamp = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    dir().join("thumbs").join(format!("{id}-{stamp:016x}"))
}

fn small((id, w, h): &(String, u32, u32), url: &str) -> Result<Picture, String> {
    let path = thumb_file(id, url);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = crate::net::get(url, THUMB_MAX, "image/*")?;
            let _ = std::fs::create_dir_all(dir().join("thumbs"));
            let _ = write(&path, &bytes);
            bytes
        }
    };
    cut(&bytes, *w, *h, 0.5).map(|pixels| Picture { pixels, w: *w, h: *h }).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })
}

// ---------------------------------------------------------------- putting one up

/// Where a `w` x `h` picture covering a `tw` x `th` screen is cut: its size once scaled, and the
/// corner the screen's part starts at.
fn crop(w: u32, h: u32, tw: u32, th: u32, pan: f32) -> (u32, u32, u32, u32) {
    let k = (tw as f64 / w.max(1) as f64).max(th as f64 / h.max(1) as f64);
    let (sw, sh) = (((w as f64 * k).ceil() as u32).max(tw), ((h as f64 * k).ceil() as u32).max(th));
    let pan = pan.clamp(0.0, 1.0);
    (sw, sh, ((sw - tw) as f32 * pan).round() as u32, (sh - th) / 2)
}

/// The picture in `bytes`, filling `tw` x `th`: BGRA pixels.
fn cut(bytes: &[u8], tw: u32, th: u32, pan: f32) -> windows::core::Result<Vec<u8>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    // (A picture far bigger than any screen is not one to unpack.)
    if w < 1 || h < 1 || w > 16_384 || h > 16_384 {
        return Err(Error::from(E_FAIL));
    }
    let (sw, sh, x, y) = crop(w, h, tw, th, pan);
    let transform = BitmapTransform::new()?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    transform.SetScaledWidth(sw)?;
    transform.SetScaledHeight(sh)?;
    transform.SetBounds(BitmapBounds { X: x, Y: y, Width: tw, Height: th })?;
    let data = decoder
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?
        .get()?;
    let px = data.DetachPixelData()?.to_vec();
    if px.len() != tw as usize * th as usize * 4 {
        return Err(Error::from(E_FAIL));
    }
    Ok(px)
}

fn png(pixels: &[u8], w: u32, h: u32) -> windows::core::Result<Vec<u8>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId()?, &stream)?.get()?;
    encoder.SetPixelData(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, w, h, 96.0, 96.0, pixels)?;
    encoder.FlushAsync()?.get()?;
    let size = stream.Size()? as u32;
    stream.Seek(0)?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.get()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

/// The full picture, downloaded if it isn't kept already.
fn full(item: &Item) -> Result<Vec<u8>, String> {
    let path = dir().join("full").join(&item.id);
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let bytes = crate::net::get(&item.file, FULL_MAX, "image/*")?;
    std::fs::create_dir_all(dir().join("full")).and_then(|_| write(&path, &bytes)).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Puts `item` on the screen called `monitor`, showing the part at `pan`.
fn put_up(item: &Item, monitor: &str, area: RECT, pan: f32) -> Result<(), String> {
    let bytes = full(item)?;
    let (w, h) = ((area.right - area.left).max(1) as u32, (area.bottom - area.top).max(1) as u32);
    // Windows is handed a picture the screen's own size, so it can't cut it anywhere else.
    // (A new name each time: Windows keeps what it has for a name it knows.)
    let folder = dir().join("applied");
    let path = folder.join(format!("{}-{w}x{h}-{}.png", item.id, (pan * 1000.0).round() as u32));
    if !path.exists() {
        let made = cut(&bytes, w, h, pan).and_then(|px| png(&px, w, h)).map_err(|e| {
            let _ = std::fs::remove_file(dir().join("full").join(&item.id));
            e.to_string()
        })?;
        std::fs::create_dir_all(&folder).and_then(|_| write(&path, &made)).map_err(|e| e.to_string())?;
    }
    unsafe {
        let wall: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        // One picture stretched over every screen would not do; anything else is left alone.
        if wall.GetPosition().is_ok_and(|p| p == DWPOS_SPAN) {
            let _ = wall.SetPosition(DWPOS_FILL);
        }
        wall.SetWallpaper(&HSTRING::from(monitor), &HSTRING::from(path.as_os_str())).map_err(|e| e.to_string())?;
    }
    let mut s = store();
    s.state.screens.insert(monitor.into(), Shown { id: item.id.clone(), pan });
    save(&s.state);
    // The pictures made for what was on a screen before are done with.
    let used: Vec<String> = s.state.screens.values().map(|x| format!("{}-", x.id)).collect();
    for (old, _) in files("applied") {
        if old != path && old.file_name().and_then(|n| n.to_str()).is_some_and(|n| !used.iter().any(|u| n.starts_with(u.as_str()))) {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(())
}

/// Puts the wallpaper in the big picture on the screen picked, on a thread of its own.
pub fn set_picked() {
    let Some(hero) = hero().filter(|h| h.can_set) else { return };
    let mut s = store();
    let Some(item) = s.items.iter().find(|i| i.id == hero.id).cloned() else { return };
    s.busy = Some(item.id.clone());
    s.set_failed = false;
    s.pick = item.id.clone();
    let started = spawn("wallpaper", move || {
        let result = match monitors().get(hero.screen) {
            Some((monitor, area)) => put_up(&item, monitor, *area, hero.pan),
            None => Err("the screen has gone".into()),
        };
        {
            let mut s = store();
            s.busy = None;
            match result {
                Ok(()) => s.pan = None,
                Err(e) => {
                    s.set_failed = true;
                    crate::health::log(&format!("wallpaper: {e}"));
                }
            }
        }
        notify();
    });
    if !started {
        s.busy = None;
    }
}

// ---------------------------------------------------------------- once a day

fn due(daily: bool, changed: u64, now: u64) -> bool {
    // (A clock set back doesn't stop the changes for good.)
    daily && (now >= changed.saturating_add(DAY) || changed > now.saturating_add(DAY))
}

/// The next one: from the saved ones if asked (and there are any), and not one that's up.
fn next<'a>(items: &'a [Item], state: &State, seed: u64) -> Option<&'a Item> {
    let saved = |i: &Item| state.saved.contains(&i.id);
    let narrow = state.from_saved && items.iter().any(saved);
    let pool: Vec<&Item> = items.iter().filter(|i| !narrow || saved(i)).collect();
    let fresh: Vec<&Item> = pool.iter().copied().filter(|i| state.screens.values().all(|x| x.id != i.id)).collect();
    let pool = if fresh.is_empty() { pool } else { fresh };
    (!pool.is_empty()).then(|| pool[(seed % pool.len() as u64) as usize])
}

/// Called now and then: with "Change it by itself" on and a day gone by, puts up another one.
pub fn daily_look() {
    {
        let s = store();
        if !due(s.state.daily, s.state.changed, now()) {
            return;
        }
    }
    if CHANGING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = spawn("daily wallpaper", || {
        change();
        CHANGING.store(false, Ordering::SeqCst);
        notify();
    });
    if !started {
        CHANGING.store(false, Ordering::SeqCst);
    }
}

fn change() {
    match fetch_list() {
        Ok(items) => take(&mut store(), items),
        // Offline: the kept list, and the next look tries again.
        Err(e) => crate::health::log(&format!("wallpapers: {e}")),
    }
    let (item, pans) = {
        let s = store();
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100);
        let Some(item) = next(&s.items, &s.state, seed).cloned() else { return };
        (item, s.state.screens.clone())
    };
    let mut done = false;
    for (monitor, area) in monitors() {
        match put_up(&item, &monitor, area, pans.get(&monitor).map_or(0.5, |x| x.pan)) {
            Ok(()) => done = true,
            Err(e) => crate::health::log(&format!("daily wallpaper: {e}")),
        }
    }
    if done {
        let mut s = store();
        s.state.changed = now();
        save(&s.state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://sagitit.github.io/afterimage-wallpapers/wallpapers.json";

    fn item(id: &str) -> Item {
        Item { id: id.into(), name: id.into(), collection: String::new(), thumb: "t.jpg".into(), file: "f.png".into(), bytes: 0 }
    }

    #[test]
    fn the_list_only_points_at_the_site_and_its_files() {
        let base = "https://sagitit.github.io/afterimage-wallpapers/";
        assert_eq!(resolve(URL, "thumbs/a.jpg"), Some(format!("{base}thumbs/a.jpg")));
        let release = "https://github.com/sagitit/afterimage-wallpapers/releases/download/v1/a.png";
        assert_eq!(resolve(URL, release), Some(release.into()));
        let full = "https://afterimage-art.sagitit.workers.dev/wallpapers/a-4k.png";
        assert_eq!(resolve(URL, full), Some(full.into()));
        for bad in ["https://afterimage-art.sagitit.workers.dev.evil.example/wallpapers/a.png", "", "/a.png", "../a.png", "a\\b.png", "//evil.example/a.png", "http://sagitit.github.io/afterimage-wallpapers/a.png", "https://evil.example/a.png", "file:c.png"] {
            assert_eq!(resolve(URL, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_list_drops_what_could_not_be_a_file_name() {
        let json = br#"{"version":1,"wallpapers":[
            {"id":"good-one","name":"Good","thumb":"t/g.jpg","file":"w/g.png"},
            {"id":"../bad","name":"Bad","thumb":"t/b.jpg","file":"w/b.png"},
            {"id":"good-one","name":"Twice","thumb":"t/g.jpg","file":"w/g.png"},
            {"id":"away","name":"Away","thumb":"t/a.jpg","file":"https://evil.example/a.png"}]}"#;
        let items = parse(json, URL).unwrap();
        assert_eq!(items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Good"]);
        assert!(parse(br#"{"version":2,"wallpapers":[]}"#, URL).is_err());
    }

    #[test]
    fn a_wide_picture_on_a_tall_screen_is_cut_where_it_was_dragged() {
        assert_eq!(crop(3840, 2160, 1080, 1920, 0.0), (3414, 1920, 0, 0));
        assert_eq!(crop(3840, 2160, 1080, 1920, 1.0), (3414, 1920, 2334, 0));
        assert_eq!(crop(3840, 2160, 2560, 1440, 0.5), (2560, 1440, 0, 0));
    }

    #[test]
    fn the_last_check_is_said_in_words() {
        assert_eq!(ago(20), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(2 * 3600 + 5), "2 hours ago");
    }

    #[test]
    fn the_daily_change_waits_a_day_and_picks_another_one() {
        assert!(!due(false, 0, DAY * 3));
        assert!(!due(true, DAY, DAY * 2 - 1));
        assert!(due(true, DAY, DAY * 2));
        assert!(due(true, DAY * 9, DAY));
        let items = [item("a"), item("b"), item("c")];
        let mut state = State::default();
        state.screens.insert("one".into(), Shown { id: "a".into(), pan: 0.5 });
        assert!((0..9).all(|seed| next(&items, &state, seed).unwrap().id != "a"));
        state.saved = vec!["b".into()];
        state.from_saved = true;
        assert!((0..9).all(|seed| next(&items, &state, seed).unwrap().id == "b"));
    }
}
