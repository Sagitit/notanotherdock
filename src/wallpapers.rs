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
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, RECT, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{GEOCLASS_NATION, GetGeoInfoW, GetUserGeoID, SYSGEOTYPE};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::{DWPOS_FILL, DWPOS_SPAN, DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW};
use windows::core::{Error, HSTRING, PCWSTR, w};

use crate::dynamic::{Now, Plan};
use crate::mica::Picture;

const LIST: &str = "https://sagitit.pages.dev/afterimage-wallpapers/wallpapers.json";
/// Where the site keeps its full-size pictures, beside the list's own folder.
const FULL: &str = "https://sagitit.pages.dev/wallpapers/";
/// Where they were before: a list kept from then points there.
const FULL_WAS: &str = "https://afterimage-art.sagitit.workers.dev/wallpapers/";
const LIST_MAX: usize = 512 * 1024;
const THUMB_MAX: usize = 600 * 1024;
const FULL_MAX: usize = 40 * 1024 * 1024;
/// How old the list may be before opening the page asks again.
const FRESH_SECS: u64 = 10 * 60;
/// Small pictures fetched at once.
const WORKERS: usize = 4;
const DAY: u64 = 24 * 60 * 60;
/// The most of a file of one's own that's taken in (a Mac's run to a couple of hundred MB).
const OWN_MAX: u64 = 700 * 1024 * 1024;
/// The id of a file of one's own starts like this; the site's never do.
const OWN: &str = "own-";

/// A wallpaper added from this PC.
#[derive(Clone, Serialize, Deserialize)]
struct Own {
    id: String,
    name: String,
    size: (u32, u32),
    plan: Plan,
    /// The site's file it was downloaded from; empty for a file added by hand.
    #[serde(default)]
    from: String,
}

/// What Windows lacks to open a HEIC file, and where the Store has it.
#[derive(Clone, Copy, PartialEq)]
pub enum Missing {
    Heif,
    Hevc,
}

impl Missing {
    pub fn words(self) -> &'static str {
        match self {
            Missing::Heif => crate::lang::t("Windows needs HEIF Image Extensions (free) to open this"),
            Missing::Hevc => crate::lang::t("Windows needs HEVC Video Extensions (about US$0.99) to open this"),
        }
    }
    pub fn store(self) -> &'static str {
        match self {
            Missing::Heif => "ms-windows-store://pdp/?ProductId=9PMMSR1CGPWG",
            Missing::Hevc => "ms-windows-store://pdp/?ProductId=9NMZLZ57R3T7",
        }
    }
}

/// Why a file couldn't be added.
#[derive(Clone, Copy, PartialEq)]
enum Refused {
    Missing(Missing),
    Unreadable,
}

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
    /// Where the version that changes through the day is (from the site's page).
    #[serde(skip)]
    pub days: Option<String>,
}

#[derive(Deserialize)]
struct List {
    version: u32,
    wallpapers: Vec<Item>,
}

/// How a picture is put on a screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
    /// One picture over all the screens together.
    Across,
}

impl Fit {
    pub fn name(self) -> &'static str {
        match self {
            Fit::Fill => crate::lang::t("Fill"),
            Fit::Fit => crate::lang::t("Fit"),
            Fit::Stretch => crate::lang::t("Stretch"),
            Fit::Center => crate::lang::t("Center"),
            Fit::Across => crate::lang::t("Across"),
        }
    }
}

/// What's on one screen.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    id: String,
    /// Which part of a picture wider than the screen shows: 0 its left edge, 1 its right.
    pan: f32,
    /// The same for one taller than the screen: 0 its top, 1 its bottom.
    tilt: f32,
    fit: Fit,
    /// Which picture of a file that holds several is up.
    frame: u32,
}

impl Default for Shown {
    fn default() -> Self {
        Shown { id: String::new(), pan: 0.5, tilt: 0.5, fit: Fit::Fill, frame: 0 }
    }
}

/// A rectangle on the desktop: left, top, width, height.
pub type Area = [f32; 4];

fn area(r: &RECT) -> Area {
    [r.left as f32, r.top as f32, (r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32]
}

/// The smallest area holding them all.
fn around(all: &[Area]) -> Area {
    let Some(first) = all.first() else { return [0.0, 0.0, 1.0, 1.0] };
    let [l, t, r, b] = all.iter().fold([first[0], first[1], first[0], first[1]], |m, a| [m[0].min(a[0]), m[1].min(a[1]), m[2].max(a[0] + a[2]), m[3].max(a[1] + a[3])]);
    [l, t, r - l, b - t]
}

/// Where a picture of `pic`'s size lies on `screen` (from the screen's corner: left, top, width,
/// height), and how much of it is off to each side to drag to. `all`: every screen together.
pub fn lay(pic: (f32, f32), screen: Area, all: Area, fit: Fit, pan: (f32, f32)) -> (Area, (f32, f32)) {
    let (sw, sh) = (screen[2], screen[3]);
    // In a box of this size: moved by `pan` where it's bigger, else in the middle.
    let place = |w: f32, h: f32, bw: f32, bh: f32| {
        let at = |size: f32, room: f32, pan: f32| if size > room { -(size - room) * pan } else { (room - size) / 2.0 };
        ([at(w, bw, pan.0), at(h, bh, pan.1), w, h], ((w - bw).max(0.0), (h - bh).max(0.0)))
    };
    let scaled = |k: f32| ((pic.0 * k).round(), (pic.1 * k).round());
    match fit {
        Fit::Fill => {
            let (w, h) = scaled((sw / pic.0).max(sh / pic.1));
            place(w, h, sw, sh)
        }
        Fit::Fit => {
            let (w, h) = scaled((sw / pic.0).min(sh / pic.1));
            place(w, h, sw, sh)
        }
        Fit::Stretch => ([0.0, 0.0, sw, sh], (0.0, 0.0)),
        Fit::Center => place(pic.0, pic.1, sw, sh),
        Fit::Across => {
            let (w, h) = scaled((all[2] / pic.0).max(all[3] / pic.1));
            let (mut r, room) = place(w, h, all[2], all[3]);
            r[0] -= screen[0] - all[0];
            r[1] -= screen[1] - all[1];
            (r, room)
        }
    }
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
    /// The last one was put on all the screens at once.
    both: bool,
    /// When the daily change last happened (seconds since 1970).
    changed: u64,
    /// By the screen's Windows name.
    screens: BTreeMap<String, Shown>,
    /// Added from this PC.
    own: Vec<Own>,
    /// Where the weather's city is, kept so the sun is right straight after a restart.
    place: Option<(f64, f64)>,
}

struct Store {
    state: State,
    items: Vec<Item>,
    /// Which part of the list is on show: "" (all), "saved" or a collection.
    tab: String,
    /// The wallpaper in the big picture.
    pick: String,
    /// The screen picked, from the left; one past the last is all of them.
    screen: usize,
    /// The part dragged to and the fit picked, not yet put on the screen.
    pan: Option<(f32, f32)>,
    fit: Option<Fit>,
    /// The changing version or the still one, picked for a wallpaper that has both.
    moving: Option<bool>,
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
    /// A file of one's own is being taken in, or why the last one wasn't.
    adding: bool,
    refused: Option<Refused>,
    /// The small pictures decoded so far, at the size asked for.
    pictures: HashMap<(String, u32, u32), Arc<Picture>>,
    queued: HashSet<(String, u32, u32)>,
    queue: VecDeque<(String, u32, u32)>,
    workers: usize,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let state: State = std::fs::read(dir().join("state.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut items = std::fs::read(dir().join("list.json")).ok().and_then(|b| parse(&b, &source()).ok()).unwrap_or_default();
    add_days(&mut items, &kept_days());
    Mutex::new(Store {
        screen: if state.both { usize::MAX } else { 0 },
        state,
        items,
        tab: String::new(),
        pick: String::new(),
        pan: None,
        fit: None,
        moving: None,
        checking: false,
        checked: None,
        failed: false,
        disk: String::new(),
        monitors: Vec::new(),
        busy: None,
        set_failed: false,
        adding: false,
        refused: None,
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
/// A changing wallpaper's next picture is being put up.
static TURNING: AtomicBool = AtomicBool::new(false);
/// The dock's own window, told (with this message) when the next change may have moved.
static KEEPER: AtomicIsize = AtomicIsize::new(0);
static KEEPER_MSG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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
        if let Some(name) = address.strip_prefix(FULL_WAS) {
            return Some(format!("{FULL}{name}"));
        }
        return (address.starts_with(base) || address.starts_with(FULL)).then(|| address.to_string());
    }
    if address.is_empty() || address.starts_with('/') || address.contains(':') {
        return None;
    }
    Some(format!("{base}{address}"))
}

/// An id names files on the PC, so it's only letters, numbers and hyphens.
fn good_id(id: &str) -> bool {
    if id.starts_with(OWN) {
        return false;
    }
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
    let mut items = items;
    add_days(&mut items, &fetch_days(&url));
    Ok(items)
}

fn kept_days() -> BTreeMap<String, String> {
    std::fs::read(dir().join("days.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Which wallpapers have a version that changes, from the site's page beside the list.
fn fetch_days(list_url: &str) -> BTreeMap<String, String> {
    let base = &list_url[..list_url.rfind('/').map_or(0, |k| k + 1)];
    match crate::net::get(base, crate::days::PAGE_MAX, "text/html") {
        Ok(page) => {
            let found = crate::days::on_page(&String::from_utf8_lossy(&page), base);
            if let Ok(bytes) = serde_json::to_vec(&found) {
                let _ = write(&dir().join("days.json"), &bytes);
            }
            found
        }
        // (The last ones known.)
        Err(e) => {
            crate::health::log(&format!("wallpapers through the day: {e}"));
            kept_days()
        }
    }
}

fn add_days(items: &mut [Item], days: &BTreeMap<String, String>) {
    for item in items {
        item.days = days.get(&item.id).cloned();
    }
}

/// Takes in a fresh list. The very first one has nothing "new" in it.
fn take(s: &mut Store, items: Vec<Item>) {
    if s.state.seen.is_empty() {
        s.state.seen = items.iter().map(|i| i.id.clone()).collect();
        save(&s.state);
    }
    s.items = items;
}

impl Store {
    /// The wallpaper called `id`, from the site or from this PC.
    fn item(&self, id: &str) -> Option<Item> {
        if let Some(own) = self.state.own.iter().find(|o| o.id == id) {
            return Some(Item { id: own.id.clone(), name: own.name.clone(), collection: "yours".into(), thumb: String::new(), file: String::new(), bytes: 0, days: None });
        }
        self.items.iter().find(|i| i.id == id).cloned()
    }

    fn own(&self, id: &str) -> Option<&Own> {
        self.state.own.iter().find(|o| o.id == id)
    }

    /// The copy of the site's changing file at `url` that's on this PC.
    fn day_copy(&self, url: &str) -> Option<&Own> {
        self.state.own.iter().find(|o| o.from == url)
    }

    /// The site's wallpaper that `id` on a screen was downloaded for.
    fn site_of(&self, id: &str) -> Option<Item> {
        let from = &self.own(id)?.from;
        self.items.iter().find(|i| i.days.as_ref() == Some(from)).cloned()
    }

    /// Whether the wallpaper on the page called `id` can change through the day.
    fn changes(&self, id: &str) -> bool {
        self.own(id).is_some_and(|o| o.plan.changes()) || self.items.iter().any(|i| i.id == id && i.days.is_some())
    }

    fn size(&self, id: &str) -> (f32, f32) {
        self.own(id).map_or(PICTURE_SIZE, |o| (o.size.0 as f32, o.size.1 as f32))
    }

    /// Which of the file's pictures belongs up now.
    fn frame(&self, id: &str, now: Now) -> u32 {
        self.own(id).map_or(0, |o| o.plan.frame(now))
    }
}

/// The time, the place and Windows' colours, for a wallpaper that goes by them.
fn moment(state: &mut State) -> Now {
    if let Some(place) = crate::widgets::weather::known_place()
        && state.place != Some(place)
    {
        state.place = Some(place);
        save(state);
    }
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let day = |t: &SYSTEMTIME| (t.wHour as f64 * 3600.0 + t.wMinute as f64 * 60.0 + t.wSecond as f64) / 86_400.0;
    let east = ((day(&local) - day(&utc) + 0.5).rem_euclid(1.0) - 0.5) * 360.0;
    let place = whereabouts(state.place, *COUNTRY, east);
    // (Nothing known: a middle latitude, as far east as the clock says.)
    Now { unix: now(), day: day(&local), place: place.unwrap_or((32.0, east)), known: place.is_some(), dark: crate::tiles::dark_mode() }
}

/// The middle of the country picked in Windows' settings (Region).
static COUNTRY: LazyLock<Option<(f64, f64)>> = LazyLock::new(|| unsafe {
    let id = GetUserGeoID(GEOCLASS_NATION);
    let read = |what: u32| {
        let mut text = [0u16; 32];
        let n = GetGeoInfoW(id, SYSGEOTYPE(what as _), Some(&mut text), 0);
        let text = String::from_utf16_lossy(text.get(..(n.max(1) - 1) as usize)?);
        text.trim().replace(',', ".").parse::<f64>().ok()
    };
    // (GEO_LATITUDE and GEO_LONGITUDE)
    Some((read(2)?, read(3)?)).filter(|p| p.0.abs() <= 90.0 && p.1.abs() <= 180.0)
});

/// Where the daylight is taken from: the weather's city, or else the country. One that the clock
/// (`east`: degrees east, going by the time zone) says is far away isn't where this PC is.
fn whereabouts(city: Option<(f64, f64)>, country: Option<(f64, f64)>, east: f64) -> Option<(f64, f64)> {
    let off = |p: &(f64, f64)| ((p.1 - east + 180.0).rem_euclid(360.0) - 180.0).abs();
    // (China keeps one time over 60 degrees, and summer time adds 15.)
    city.filter(|p| off(p) <= 60.0)
        // (A wide country's middle can be hours off: then only how far north it is counts.)
        .or(country.filter(|p| off(p) <= 60.0).map(|p| if off(&p) <= 20.0 { p } else { (p.0, east) }))
}

/// Tells the dock's window to look again at when the next change is.
fn wake_keeper() {
    let window = KEEPER.load(Ordering::Relaxed);
    if window != 0 {
        unsafe {
            let _ = PostMessageW(HWND(window as *mut _), KEEPER_MSG.load(Ordering::Relaxed), WPARAM(0), LPARAM(0));
        }
    }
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
        None => return crate::lang::t("From Afterimage").into(),
        Some(_) if s.failed => crate::lang::t("couldn't check just now").into(),
        Some(at) => crate::lang::tf("checked {}", &[&(ago(at.elapsed().as_secs()))]),
    };
    crate::lang::tf("From Afterimage, {checked}", &[&(checked)])
}

fn ago(secs: u64) -> String {
    let (n, unit) = match secs {
        0..60 => return crate::lang::t("just now").into(),
        60..3600 => (secs / 60, crate::lang::nt!("1 minute ago|{n} minutes ago")),
        _ => (secs / 3600, crate::lang::nt!("1 hour ago|{n} hours ago")),
    };
    crate::lang::plural(n as usize, unit)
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
    s.fit = None;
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
            let shape = if size.1 > size.0 { crate::lang::t(" (tall)") } else { "" };
            Screen { name: if many { crate::lang::tf("Screen {}{shape}", &[&(i + 1), &(shape)]) } else { crate::lang::t("This screen").into() } }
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
        "gradient" => crate::lang::t("Gradients").into(),
        // (The word comes from the site: it may be empty between two hyphens, or in any script.)
        c => c.split('-').filter_map(|w| w.chars().next().map(|first| first.to_uppercase().chain(w[first.len_utf8()..].chars()).collect::<String>())).collect::<Vec<_>>().join(" "),
    }
}

/// What the list under the new ones holds: everything else.
fn below(mut all: Vec<String>, new: &[String]) -> Vec<String> {
    all.retain(|id| !new.contains(id));
    all
}

pub fn page() -> Page {
    let s = store();
    let mut tabs: Vec<(String, String)> = vec![("".into(), crate::lang::t("All").into()), ("saved".into(), crate::lang::t("Saved").into())];
    for c in s.items.iter().map(|i| &i.collection).filter(|c| !c.is_empty() && c.is_ascii()) {
        if !tabs.iter().any(|t| t.0 == *c) {
            tabs.push((c.clone(), title(c)));
        }
    }
    let own: Vec<Item> = s.state.own.iter().filter(|o| o.from.is_empty()).filter_map(|o| s.item(&o.id)).collect();
    if !own.is_empty() {
        tabs.insert(2, ("yours".into(), crate::lang::t("Yours").into()));
    }
    if own.iter().chain(&s.items).any(|i| s.changes(&i.id)) {
        tabs.insert(2, ("day".into(), crate::lang::t("Through the day").into()));
    }
    let shown: Vec<String> = own
        .iter()
        .chain(&s.items)
        .filter(|i| match s.tab.as_str() {
            "" => true,
            "saved" => s.state.saved.contains(&i.id),
            "day" => s.changes(&i.id),
            c => i.collection == c,
        })
        .map(|i| i.id.clone())
        .collect();
    let empty = if !s.items.is_empty() || !s.state.own.is_empty() {
        (shown.is_empty()).then_some((crate::lang::t("Nothing saved yet"), crate::lang::t("Press the heart on a wallpaper to keep it here")))
    } else if s.checking {
        Some((crate::lang::t("Looking at Afterimage"), crate::lang::t("This takes a moment the first time")))
    } else {
        Some((crate::lang::t("Afterimage couldn't be reached"), crate::lang::t("Check the internet connection, then open this page again")))
    };
    // (The new ones have their own section at the top of "All", and aren't said again below it.)
    let new = if s.tab.is_empty() { new_ids(&s) } else { Vec::new() };
    let shown = below(shown, &new);
    Page {
        new,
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
    let all: u64 = ["full", "own", "applied", "thumbs"].iter().flat_map(|f| files(f)).map(|f| f.1).sum();
    let n = full.len();
    crate::lang::tf("{}, {} MB in all", &[&(crate::lang::plural(n, "1 full wallpaper|{n} full wallpapers")), &(all.div_ceil(1_000_000))])
}

/// What the big picture's side says.
pub struct Hero {
    pub id: String,
    pub name: String,
    pub info: String,
    /// What can be picked: each screen, and all of them when there's more than one.
    pub screens: Vec<String>,
    pub screen: usize,
    pub fits: Vec<Fit>,
    pub fit: Fit,
    /// The screens picked: each one's place among them, and where the picture lies on it.
    pub panes: Vec<(Area, Area)>,
    /// All of those together.
    pub desk: (f32, f32),
    pub pan: (f32, f32),
    /// How much of the picture is off the screen to each side (desktop pixels).
    pub room: (f32, f32),
    pub button: &'static str,
    pub can_set: bool,
    pub saved: bool,
    /// For a wallpaper with both: whether the one that changes through the day is picked.
    pub moving: Option<bool>,
    /// The picture's height for its width.
    pub aspect: f32,
}

/// The size every picture on the site has (its list's builder sees to it).
const PICTURE_SIZE: (f32, f32) = (3840.0, 2160.0);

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
    let names = screens();
    let displays: Vec<Area> = crate::dock::list_displays().iter().map(|d| area(&d.rect)).collect();
    let s = store();
    let count = displays.len().min(names.len());
    if count == 0 {
        return None;
    }
    let screen = s.screen.min(if count > 1 { count } else { 0 });
    let both = screen == count;
    let picked: Vec<usize> = if both { (0..count).collect() } else { vec![screen] };
    let on: Vec<Shown> = picked
        .iter()
        .map(|&i| s.monitors.get(i).and_then(|m| s.state.screens.get(&m.0)).cloned().unwrap_or_default())
        .collect();
    let first = on.first()?.clone();
    let item = s
        .item(&s.pick)
        .or_else(|| s.site_of(&first.id))
        .or_else(|| s.item(&first.id))
        .or_else(|| s.items.first().cloned())
        .or_else(|| s.state.own.first().and_then(|o| s.item(&o.id)))?;
    // (The still one only if that's what is up, or was picked.)
    let moving = item.days.as_ref().map(|_| s.moving.unwrap_or(first.id != item.id));
    let day = item.days.as_deref().filter(|_| moving == Some(true));
    // What would be put on the screen: the wallpaper itself, or its changing file once it's here.
    let what = day.and_then(|url| s.day_copy(url)).map_or_else(|| item.id.clone(), |o| o.id.clone());
    let own = s.own(&what);
    let fit = match s.fit.unwrap_or(first.fit) {
        Fit::Across if !both => Fit::Fill,
        fit => fit,
    };
    let pan = s.pan.unwrap_or(if first.id == what { (first.pan, first.tilt) } else { (0.5, 0.5) });
    let near = |a: f32, b: f32| (a - b).abs() < 0.005;
    let is_on = on.iter().all(|x| x.id == what && x.fit == fit && near(x.pan, pan.0) && near(x.tilt, pan.1));
    let chosen: Vec<Area> = picked.iter().map(|&i| displays[i]).collect();
    let desk = around(&chosen);
    let every = around(&displays);
    let mut room = (0.0f32, 0.0f32);
    let panes = chosen
        .iter()
        .map(|a| {
            let (image, off) = lay(s.size(&what), *a, every, fit, pan);
            room = (room.0.max(off.0), room.1.max(off.1));
            ([a[0] - desk[0], a[1] - desk[1], a[2], a[3]], image)
        })
        .collect();
    let kept = own.is_some() || (day.is_none() && dir().join("full").join(&item.id).exists());
    let busy = s.busy.is_some();
    let changes = own.is_some_and(|o| o.plan.changes());
    let button = if s.busy.as_deref() == Some(&item.id) {
        if kept { crate::lang::t("Setting it") } else { crate::lang::t("Downloading") }
    } else if s.set_failed {
        crate::lang::t("Try again")
    } else if is_on {
        if both { if count == 2 { crate::lang::t("On both screens") } else { crate::lang::t("On all screens") } } else { crate::lang::t("On this screen") }
    } else {
        crate::lang::t("Set as wallpaper")
    };
    let mut info = Vec::new();
    if !item.collection.is_empty() {
        info.push(title(&item.collection));
    }
    if let Some(o) = own {
        info.push(o.plan.words().into());
    } else if day.is_some() {
        info.push(crate::lang::t("changes through the day").into());
    }
    // (Without a city the sun's times are only rough.)
    if changes && matches!(own.map(|o| &o.plan), Some(Plan::Sun(_))) && s.state.place.is_none() && crate::widgets::weather::known_place().is_none() {
        info.push(crate::lang::t("no weather city").into());
    }
    // (The site says so in the file's name.)
    if item.file.contains("-4k.") {
        info.push("4K".into());
    }
    // (The list only knows the still one's size.)
    if item.bytes > 0 && day.is_none() {
        info.push(format!("{:.1} MB", item.bytes as f64 / 1e6));
    }
    if kept && own.is_none() {
        info.push(crate::lang::t("on this PC").into());
    }
    if let Some(Refused::Missing(m)) = s.refused
        && day.is_some()
    {
        info = vec![m.words().into()];
    }
    let mut screens: Vec<String> = names.into_iter().take(count).map(|s| s.name).collect();
    let mut fits = vec![Fit::Fill, Fit::Fit, Fit::Stretch, Fit::Center];
    if count > 1 {
        screens.push(if count == 2 { crate::lang::t("Both screens") } else { crate::lang::t("All screens") }.into());
    }
    if both {
        fits.push(Fit::Across);
    }
    Some(Hero {
        saved: s.state.saved.contains(&item.id),
        aspect: { let (w, h) = s.size(&what); h / w },
        moving,
        can_set: !busy && !is_on,
        id: item.id,
        name: item.name,
        info: info.join(", "),
        screens,
        screen,
        fits,
        fit,
        panes,
        desk: (desk[2], desk[3]),
        pan,
        room,
        button,
    })
}

pub fn changes(id: &str) -> bool {
    store().changes(id)
}

pub fn name(id: &str) -> String {
    store().item(id).map(|i| i.name).unwrap_or_default()
}

pub fn is_new(id: &str) -> bool {
    let s = store();
    !id.starts_with(OWN) && !s.state.seen.is_empty() && !s.state.seen.iter().any(|x| x == id)
}

/// The id of the wallpaper in the big picture.
pub fn picked() -> String {
    hero().map(|h| h.id).unwrap_or_default()
}

pub fn pick(id: &str) {
    let mut s = store();
    s.pick = id.into();
    s.pan = None;
    s.moving = None;
    s.set_failed = false;
}

pub fn set_screen(screen: usize) {
    let mut s = store();
    s.screen = screen;
    s.pan = None;
    s.fit = None;
    s.moving = None;
}

pub fn set_fit(fit: Fit) {
    let mut s = store();
    s.fit = Some(fit);
    s.pan = None;
}

pub fn set_moving(moving: bool) {
    let mut s = store();
    s.moving = Some(moving);
    s.pan = None;
    s.set_failed = false;
}

/// What the wallpaper `id` is called.
pub fn name_of(id: &str) -> String {
    store().item(id).map(|i| i.name).unwrap_or_default()
}

pub fn drag_to(pan: f32, tilt: f32) {
    store().pan = Some((pan.clamp(0.0, 1.0), tilt.clamp(0.0, 1.0)));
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
    let mut s = store();
    let saved = |o: &Own| s.state.saved.contains(&o.id) || s.items.iter().any(|i| i.days.as_ref() == Some(&o.from) && s.state.saved.contains(&i.id));
    let unused: Vec<String> = s.state.own.iter().filter(|o| !saved(o) && s.state.screens.values().all(|x| x.id != o.id)).map(|o| o.id.clone()).collect();
    if !unused.is_empty() {
        for id in &unused {
            let _ = std::fs::remove_file(dir().join("own").join(id));
            let _ = std::fs::remove_file(dir().join("thumbs").join(id));
        }
        s.state.own.retain(|o| !unused.contains(&o.id));
        save(&s.state);
    }
    let used: HashSet<&str> = s.state.saved.iter().map(String::as_str).chain(s.state.screens.values().map(|x| x.id.as_str())).collect();
    for (path, _) in files("full") {
        if path.file_name().and_then(|n| n.to_str()).is_none_or(|n| !used.contains(n)) {
            let _ = std::fs::remove_file(path);
        }
    }
    count_disk();
}

// ---------------------------------------------------------------- the small pictures

/// Whether the small picture of `id` cut to `w` x `h` is here (it isn't asked for).
pub fn has_picture(id: &str, w: u32, h: u32) -> bool {
    store().pictures.contains_key(&(id.to_string(), w.max(1), h.max(1)))
}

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
            let url = s.item(&key.0).map(|i| i.thumb);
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

/// A download that fails is tried twice more, a little later each time: a moment without a
/// connection shouldn't leave a picture grey until the page is opened again.
fn tried_again<T>(mut get: impl FnMut() -> Result<T, String>, mut wait: impl FnMut(u64)) -> Result<T, String> {
    get().or_else(|_| {
        wait(1_000);
        get()
    }).or_else(|_| {
        wait(4_000);
        get()
    })
}

#[test]
fn a_failed_download_is_tried_twice_more() {
    let mut calls = 0;
    let got = tried_again(|| { calls += 1; if calls < 3 { Err("no".to_string()) } else { Ok(calls) } }, |_| ());
    assert_eq!(got, Ok(3));
    calls = 0;
    assert!(tried_again(|| -> Result<(), String> { calls += 1; Err("no".into()) }, |_| ()).is_err());
    assert_eq!(calls, 3);
}

fn small((id, w, h): &(String, u32, u32), url: &str) -> Result<Picture, String> {
    // (A file of one's own has its small picture made when it's added.)
    let path = if id.starts_with(OWN) { dir().join("thumbs").join(id) } else { thumb_file(id, url) };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            let bytes = tried_again(|| crate::net::get(url, THUMB_MAX, "image/*"), |ms| std::thread::sleep(std::time::Duration::from_millis(ms)))?;
            let _ = std::fs::create_dir_all(dir().join("thumbs"));
            let _ = write(&path, &bytes);
            bytes
        }
    };
    let screen = [0.0, 0.0, *w as f32, *h as f32];
    cut(&bytes, 0, *w, *h, |pic| lay(pic, screen, screen, Fit::Fill, (0.5, 0.5)).0).map(|pixels| Picture { pixels, w: *w, h: *h }).map_err(|e| {
        let _ = std::fs::remove_file(&path);
        e.to_string()
    })
}

// ---------------------------------------------------------------- putting one up

// ---------------------------------------------------------------- putting one up

fn open_picture(bytes: &[u8]) -> windows::core::Result<BitmapDecoder> {
    // (Windows opens JPEG XL only with an add-on: the dock decodes it itself.)
    let bmp;
    let bytes = if crate::jxl::is(bytes) {
        bmp = crate::jxl::to_bmp(bytes).map_err(|e| Error::new(E_FAIL, e))?;
        &bmp[..]
    } else {
        bytes
    };
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    BitmapDecoder::CreateAsync(&stream)?.get()
}

/// The picture `frame` of the file, cut and scaled to `tw` x `th`.
fn cut(bytes: &[u8], frame: u32, tw: u32, th: u32, at: impl Fn((f32, f32)) -> Area) -> windows::core::Result<Vec<u8>> {
    let decoder = open_picture(bytes)?.GetFrameAsync(frame)?.get()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    // (A picture far bigger than any screen is not one to unpack.)
    if w < 1 || h < 1 || w > 16_384 || h > 16_384 {
        return Err(Error::from(E_FAIL));
    }
    let [x, y, sw, sh] = at((w as f32, h as f32)).map(|v| v.round() as i64);
    // The part of the screen the picture covers; the rest is black.
    let (left, top) = (x.max(0), y.max(0));
    let (wide, high) = ((x + sw).min(tw as i64) - left, (y + sh).min(th as i64) - top);
    if wide < 1 || high < 1 || sw > 32_768 || sh > 32_768 {
        return Err(Error::from(E_FAIL));
    }
    let transform = BitmapTransform::new()?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    transform.SetScaledWidth(sw as u32)?;
    transform.SetScaledHeight(sh as u32)?;
    transform.SetBounds(BitmapBounds { X: (left - x) as u32, Y: (top - y) as u32, Width: wide as u32, Height: high as u32 })?;
    let data = decoder
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore, &transform, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?
        .get()?;
    let px = data.DetachPixelData()?.to_vec();
    let (wide, high) = (wide as usize, high as usize);
    if px.len() != wide * high * 4 {
        return Err(Error::from(E_FAIL));
    }
    if wide == tw as usize && high == th as usize {
        return Ok(px);
    }
    let mut whole = [0u8, 0, 0, 255].repeat(tw as usize * th as usize);
    for (row, line) in px.chunks_exact(wide * 4).enumerate() {
        let from = ((top as usize + row) * tw as usize + left as usize) * 4;
        whole[from..from + wide * 4].copy_from_slice(line);
    }
    Ok(whole)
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
    let path = dir().join(if item.id.starts_with(OWN) { "own" } else { "full" }).join(&item.id);
    if item.id.starts_with(OWN) {
        return std::fs::read(&path).map_err(|e| e.to_string());
    }
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let bytes = crate::net::get(&item.file, FULL_MAX, "image/*")?;
    std::fs::create_dir_all(dir().join("full")).and_then(|_| write(&path, &bytes)).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Without this, Windows mostly swaps a new wallpaper in at once. Asking the desktop's window
/// for the layer it draws wallpaper changes on gets the change faded, as in Windows' own settings.
/// (Not written down by Microsoft: where it does nothing, the picture just changes as before.)
fn softly() {
    unsafe {
        if let Ok(desktop) = FindWindowW(w!("Progman"), None) {
            SendMessageTimeoutW(desktop, 0x052C, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, None);
        }
    }
}

/// Puts `item` on the screen called `monitor`, showing the part at `pan`.
fn put_up(item: &Item, monitor: &str, screen: Area, every: Area, how: &Shown) -> Result<(), String> {
    let (w, h) = (screen[2] as u32, screen[3] as u32);
    // Windows is handed a picture the screen's own size, so it can't fit or cut it its own way:
    // each screen keeps its own fit. From the original, and kept without loss.
    // (A new name each time: Windows keeps what it has for a name it knows.)
    let at = |pic| lay(pic, screen, every, how.fit, (how.pan, how.tilt)).0;
    let [x, y, sw, sh] = at(store().size(&item.id));
    let folder = dir().join("applied");
    let path = folder.join(format!("{}-{}-{w}x{h}-{x}_{y}_{sw}x{sh}.png", item.id, how.frame));
    if !path.exists() {
        let made = cut(&full(item)?, how.frame, w, h, at).and_then(|px| png(&px, w, h)).map_err(|e| {
            // (A download that won't unpack is fetched again; one's own file is left alone.)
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
        softly();
        wall.SetWallpaper(&HSTRING::from(monitor), &HSTRING::from(path.as_os_str())).map_err(|e| e.to_string())?;
    }
    let mut s = store();
    s.state.screens.insert(monitor.into(), Shown { id: item.id.clone(), ..how.clone() });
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
    let Some(item) = s.item(&hero.id) else { return };
    s.busy = Some(item.id.clone());
    s.set_failed = false;
    s.refused = None;
    s.pick = item.id.clone();
    let both = hero.screens.len() > 1 && hero.screen == hero.screens.len() - 1;
    s.state.both = both;
    let now = moment(&mut s.state);
    let mut how = Shown { id: item.id.clone(), pan: hero.pan.0, tilt: hero.pan.1, fit: hero.fit, frame: s.frame(&item.id, now) };
    let day = item.days.clone().filter(|_| hero.moving == Some(true));
    let started = spawn("wallpaper", move || {
        // The changing one is a file of its own, downloaded the first time and kept.
        let item = match day.map(|url| day_item(&url, &item.name)) {
            None => item,
            Some(Ok(copy)) => {
                let mut s = store();
                how.id = copy.id.clone();
                let now = moment(&mut s.state);
                how.frame = s.frame(&copy.id, now);
                copy
            }
            Some(Err(why)) => {
                {
                    let mut s = store();
                    s.busy = None;
                    s.set_failed = true;
                    s.refused = Some(why);
                }
                notify();
                return;
            }
        };
        let found = monitors();
        let every = around(&found.iter().map(|m| area(&m.1)).collect::<Vec<_>>());
        let mut result = if both || found.len() > hero.screen { Ok(()) } else { Err("the screen has gone".to_string()) };
        for (i, (monitor, r)) in found.iter().enumerate() {
            if both || i == hero.screen {
                result = result.and(put_up(&item, monitor, area(r), every, &how));
            }
        }
        {
            let mut s = store();
            s.busy = None;
            match result {
                Ok(()) => (s.pan, s.fit) = (None, None),
                Err(e) => {
                    s.set_failed = true;
                    crate::health::log(&format!("wallpaper: {e}"));
                }
            }
        }
        count_disk();
        notify();
        wake_keeper();
    });
    if !started {
        s.busy = None;
    }
}

/// The site's changing file at `url` as a wallpaper on this PC.
fn day_item(url: &str, name: &str) -> Result<Item, Refused> {
    let kept = {
        let s = store();
        s.day_copy(url).filter(|o| dir().join("own").join(&o.id).exists()).map(|o| o.id.clone())
    };
    let id = match kept {
        Some(id) => id,
        None => {
            let bytes = crate::days::download(url).map_err(|e| {
                crate::health::log(&format!("wallpaper through the day: {e}"));
                Refused::Unreadable
            })?;
            let own = Own { from: url.into(), ..keep(&bytes, name.into())? };
            let id = own.id.clone();
            let mut s = store();
            s.state.own.retain(|o| o.id != id && o.from != url);
            s.state.own.push(own);
            save(&s.state);
            id
        }
    };
    store().item(&id).ok_or(Refused::Unreadable)
}

/// Screens came, went or changed size. Windows keeps each one's own picture; one that goes over
/// all of them is cut for how they were, so it's cut again.
pub fn screens_changed() {
    let across = store().state.screens.values().find(|x| x.fit == Fit::Across).cloned();
    let Some(how) = across else { return };
    spawn("wallpaper over the screens", move || {
        let found = monitors();
        // (Not if a picture was since chosen elsewhere.)
        let ours = dir().join("applied");
        let still_ours = unsafe {
            CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL).is_ok_and(|wall| {
                found.iter().any(|m| {
                    wall.GetWallpaper(&HSTRING::from(m.0.as_str())).is_ok_and(|p| {
                        let path = p.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(p.0 as *const _));
                        Path::new(&path).starts_with(&ours)
                    })
                })
            })
        };
        let item = store().item(&how.id);
        let Some(item) = item.filter(|_| still_ours) else { return };
        let every = around(&found.iter().map(|m| area(&m.1)).collect::<Vec<_>>());
        for (monitor, r) in &found {
            if let Err(e) = put_up(&item, monitor, area(r), every, &how) {
                crate::health::log(&format!("wallpaper over the screens: {e}"));
            }
        }
    });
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
    let (item, kept) = {
        let s = store();
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64 / 100);
        let Some(item) = next(&s.items, &s.state, seed).cloned() else { return };
        (item, s.state.screens.clone())
    };
    let mut done = false;
    let found = monitors();
    let every = around(&found.iter().map(|m| area(&m.1)).collect::<Vec<_>>());
    // (A screen that's new while one picture goes over them all joins in.)
    let across = kept.values().find(|x| x.fit == Fit::Across);
    for (monitor, r) in &found {
        // (A wallpaper that changes by itself through the day was chosen for that: it stays.)
        if kept.get(monitor).is_some_and(|x| store().own(&x.id).is_some_and(|o| o.plan.changes())) {
            done = true;
            continue;
        }
        let how = Shown { frame: 0, ..across.or_else(|| kept.get(monitor)).cloned().unwrap_or_default() };
        match put_up(&item, monitor, area(r), every, &how) {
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

// ---------------------------------------------------------------- one's own, and through the day

/// Whether the desktop on `monitor` still shows what was put there from here.
fn still_ours(wall: &IDesktopWallpaper, monitor: &str) -> bool {
    unsafe {
        wall.GetWallpaper(&HSTRING::from(monitor)).is_ok_and(|p| {
            let path = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            Path::new(&path).starts_with(dir().join("applied"))
        })
    }
}

/// Puts the picture of the moment on every screen whose wallpaper changes by itself, and says in
/// how many milliseconds to look again (None: no screen needs that). Cheap: the pictures are
/// unpacked on another thread. `window` is told with `msg` when this has to be asked again.
pub fn scene_look(window: HWND, msg: u32) -> Option<u32> {
    KEEPER.store(window.0 as isize, Ordering::Relaxed);
    KEEPER_MSG.store(msg, Ordering::Relaxed);
    let (due, wait) = {
        let mut s = store();
        if !s.state.screens.values().any(|x| s.state.own.iter().any(|o| o.id == x.id && o.plan.changes())) {
            return None;
        }
        let now = moment(&mut s.state);
        let mut due = Vec::new();
        let mut wait: Option<u64> = None;
        for (monitor, shown) in &s.state.screens {
            let Some(own) = s.own(&shown.id).filter(|o| o.plan.changes()) else { continue };
            let frame = own.plan.frame(now);
            if frame != shown.frame {
                due.push((monitor.clone(), Shown { frame, ..shown.clone() }));
            }
            wait = [wait, own.plan.next(now)].into_iter().flatten().min();
        }
        (due, wait)
    };
    if !due.is_empty() && !TURNING.swap(true, Ordering::SeqCst) {
        let started = spawn("changing wallpaper", move || {
            turn(due);
            TURNING.store(false, Ordering::SeqCst);
            notify();
        });
        if !started {
            TURNING.store(false, Ordering::SeqCst);
        }
    }
    // (Light and dark have no time of their own: Windows says when they change.)
    wait.map(|secs| secs.clamp(1, 6 * 3600) as u32 * 1000)
}

fn turn(due: Vec<(String, Shown)>) {
    let found = monitors();
    let every = around(&found.iter().map(|m| area(&m.1)).collect::<Vec<_>>());
    let Ok(wall) = (unsafe { CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) }) else { return };
    for (monitor, how) in due {
        // (A screen that's away gets its picture when it's back.)
        let Some((_, r)) = found.iter().find(|m| m.0 == monitor) else { continue };
        // Chosen elsewhere since (Windows' own settings, another app): it's left alone.
        if !still_ours(&wall, &monitor) {
            let mut s = store();
            s.state.screens.remove(&monitor);
            save(&s.state);
            continue;
        }
        let Some(item) = store().item(&how.id) else { continue };
        if let Err(e) = put_up(&item, &monitor, area(r), every, &how) {
            crate::health::log(&format!("changing wallpaper: {e}"));
        }
    }
}

/// What the page says about adding a file.
pub fn adding() -> (&'static str, Option<Missing>) {
    let s = store();
    match s.refused {
        _ if s.adding => (crate::lang::t("Opening your file"), None),
        Some(Refused::Missing(m)) => (m.words(), Some(m)),
        Some(Refused::Unreadable) => (crate::lang::t("That file couldn't be opened"), None),
        None => (crate::lang::t("A Mac .heic changes through the day by itself"), None),
    }
}

/// Whether Windows has anything that reads .heic files (HEIF Image Extensions brings it).
fn knows_heic() -> bool {
    let look = || -> windows::core::Result<bool> {
        for decoder in BitmapDecoder::GetDecoderInformationEnumerator()? {
            for kind in decoder.FileExtensions()? {
                if kind.to_string().eq_ignore_ascii_case(".heic") {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    // (Asked and not answered: don't send anyone to the Store for nothing.)
    look().unwrap_or(true)
}

/// The file's pictures tried out and its small picture made. Ok: its size and notes.
fn take_in(bytes: &[u8], id: &str) -> Result<((u32, u32), Plan), Refused> {
    let heic = bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|b| [b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1"].iter().any(|x| b == *x));
    let unreadable = |e: windows::core::Error| {
        crate::health::log(&format!("own wallpaper: {e}"));
        // (Without the HEIF component Windows has nothing that reads the file at all.)
        // (Windows Server has its name for it and still can't start it: "component" errors.)
        let no_part = [0x8898_2F50, 0x8898_2F8B].contains(&(e.code().0 as u32));
        if heic && (no_part || !knows_heic()) { Refused::Missing(Missing::Heif) } else { Refused::Unreadable }
    };
    let decoder = open_picture(bytes).map_err(unreadable)?;
    let count = decoder.FrameCount().map_err(unreadable)?;
    let plan = crate::dynamic::read(bytes).within(count);
    let frame = plan.cover();
    let picture = decoder.GetFrameAsync(frame).and_then(|f| f.get()).map_err(unreadable)?;
    let (w, h) = (picture.PixelWidth().map_err(|_| Refused::Unreadable)?, picture.PixelHeight().map_err(|_| Refused::Unreadable)?);
    let (tw, th) = (960, (960 * h / w.max(1)).max(1));
    // (The notes and the boxes read; unpacking the picture itself is what wants HEVC.)
    let pixels = cut(bytes, frame, tw, th, |_| [0.0, 0.0, tw as f32, th as f32]).map_err(|_| if heic { Refused::Missing(Missing::Hevc) } else { Refused::Unreadable })?;
    let made = png(&pixels, tw, th).map_err(|_| Refused::Unreadable)?;
    std::fs::create_dir_all(dir().join("thumbs")).and_then(|_| write(&dir().join("thumbs").join(id), &made)).map_err(|_| Refused::Unreadable)?;
    Ok(((w, h), plan))
}

/// Adds the file at `path` to the page, on a thread of its own.
pub fn add_file(path: PathBuf) {
    {
        let mut s = store();
        if s.adding {
            return;
        }
        s.adding = true;
        s.refused = None;
    }
    let started = spawn("own wallpaper", move || {
        let added = add(&path);
        {
            let mut s = store();
            s.adding = false;
            match added {
                Ok(own) => {
                    s.pick = own.id.clone();
                    s.pan = None;
                    s.state.own.retain(|o| o.id != own.id);
                    s.state.own.insert(0, own);
                    save(&s.state);
                }
                Err(why) => s.refused = Some(why),
            }
        }
        count_disk();
        notify();
    });
    if !started {
        store().adding = false;
    }
}

fn add(path: &Path) -> Result<Own, Refused> {
    if std::fs::metadata(path).map_or(true, |m| m.len() > OWN_MAX) {
        return Err(Refused::Unreadable);
    }
    let bytes = std::fs::read(path).map_err(|_| Refused::Unreadable)?;
    keep(&bytes, path.file_stem().map(|n| n.to_string_lossy().chars().take(40).collect()).unwrap_or_else(|| crate::lang::t("Your picture").into()))
}

/// Takes the file's contents in, under `name`.
fn keep(bytes: &[u8], name: String) -> Result<Own, Refused> {
    // Named after what's in it, so the same file added twice is one.
    let stamp = bytes.iter().step_by(61).fold(0xcbf29ce484222325u64 ^ bytes.len() as u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let id = format!("{OWN}{stamp:016x}");
    let (size, plan) = take_in(bytes, &id)?;
    let folder = dir().join("own");
    std::fs::create_dir_all(&folder).and_then(|_| write(&folder.join(&id), bytes)).map_err(|_| Refused::Unreadable)?;
    Ok(Own { id, name, size, plan, from: String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://sagitit.pages.dev/afterimage-wallpapers/wallpapers.json";

    fn item(id: &str) -> Item {
        Item { id: id.into(), name: id.into(), collection: String::new(), thumb: "t.jpg".into(), file: "f.png".into(), bytes: 0, days: None }
    }

    #[test]
    fn any_collection_word_gets_a_title() {
        assert_eq!(title("big-cities"), "Big Cities");
        assert_eq!(title("a--b-"), "A B");
        assert_eq!(title("éclair"), "Éclair");
    }

    #[test]
    fn the_list_only_points_at_the_site_and_its_files() {
        let base = "https://sagitit.pages.dev/afterimage-wallpapers/";
        assert_eq!(resolve(URL, "thumbs/a.jpg"), Some(format!("{base}thumbs/a.jpg")));
        let full = "https://sagitit.pages.dev/wallpapers/a-4k.png";
        assert_eq!(resolve(URL, full), Some(full.into()));
        assert_eq!(resolve(URL, "https://afterimage-art.sagitit.workers.dev/wallpapers/a-4k.png"), Some(full.into()));
        for bad in ["https://sagitit.pages.dev.evil.example/wallpapers/a.png", "https://sagitit.pages.dev/other/a.png", "https://sagitit.github.io/afterimage-wallpapers/a.png", "", "/a.png", "../a.png", "a\\b.png", "//evil.example/a.png", "http://sagitit.pages.dev/wallpapers/a.png", "https://evil.example/a.png", "file:c.png"] {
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
    fn a_picture_is_laid_on_a_screen_each_way() {
        let pic = (3840.0, 2160.0);
        let tall = [0.0, 0.0, 1080.0, 1920.0];
        let wide = [1080.0, 0.0, 1920.0, 1080.0];
        let every = around(&[tall, wide]);
        assert_eq!(every, [0.0, 0.0, 3000.0, 1920.0]);
        assert_eq!(lay(pic, tall, every, Fit::Fill, (0.0, 0.5)).0, [0.0, 0.0, 3413.0, 1920.0]);
        assert_eq!(lay(pic, tall, every, Fit::Fill, (1.0, 0.5)).0[0], -2333.0);
        assert_eq!(lay(pic, tall, every, Fit::Fit, (0.5, 0.5)).0, [0.0, 656.0, 1080.0, 608.0]);
        assert_eq!(lay(pic, tall, every, Fit::Stretch, (0.5, 0.5)).0, [0.0, 0.0, 1080.0, 1920.0]);
        assert_eq!(lay(pic, wide, every, Fit::Center, (0.5, 0.5)), ([-960.0, -540.0, 3840.0, 2160.0], (1920.0, 1080.0)));
        // Across: the two screens show neighbouring parts of one picture.
        let (a, b) = (lay(pic, tall, every, Fit::Across, (0.5, 0.5)).0, lay(pic, wide, every, Fit::Across, (0.5, 0.5)).0);
        assert_eq!((a[2], a[3]), (b[2], b[3]));
        assert_eq!(a[0] - b[0], 1080.0);
    }

    #[test]
    fn a_new_wallpaper_is_on_the_page_once() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(below(ids(&["a", "b", "c"]), &ids(&["b"])), ids(&["a", "c"]));
        assert_eq!(below(ids(&["a", "b"]), &ids(&[])), ids(&["a", "b"]));
        assert!(below(ids(&["a"]), &ids(&["a"])).is_empty());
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
        state.screens.insert("one".into(), Shown { id: "a".into(), ..Default::default() });
        assert!((0..9).all(|seed| next(&items, &state, seed).unwrap().id != "a"));
        state.saved = vec!["b".into()];
        state.from_saved = true;
        assert!((0..9).all(|seed| next(&items, &state, seed).unwrap().id == "b"));
    }

    #[test]
    fn the_daylight_is_from_where_the_pc_is() {
        let (amman, jordan, usa) = ((31.95, 35.93), (31.25, 36.5), (39.45, -98.9));
        assert_eq!(whereabouts(Some(amman), Some(usa), 45.0), Some(amman));
        // A weather city on the other side of the world, or none.
        assert_eq!(whereabouts(Some((34.05, -118.24)), Some(jordan), 45.0), Some(jordan));
        assert_eq!(whereabouts(None, Some(jordan), 45.0), Some(jordan));
        // Windows left on the United States, in Jordan.
        assert_eq!(whereabouts(None, Some(usa), 45.0), None);
        // Los Angeles: the country's middle is too far east.
        assert_eq!(whereabouts(None, Some(usa), -120.0), Some((39.45, -120.0)));
        // Either side of the date line.
        assert_eq!(whereabouts(Some((-17.7, -178.8)), None, 180.0), Some((-17.7, -178.8)));
    }

    #[test]
    fn windows_country_has_a_place() {
        let at = *COUNTRY;
        assert!(at.is_some(), "{at:?}");
    }
}
