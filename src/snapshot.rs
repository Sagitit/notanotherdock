//! Snapshots of windows, so a minimized window still has a picture in the previews.
//!
//! Windows has no live image of a minimized window, so we keep a small copy of each window's
//! last look: taken shortly after it comes to the front, and again just as it is minimized.
//! Foreground captures keep the in-memory image fresh. Disk holds one recovery image per
//! window, refreshed when it is minimized.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Seek, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

// Older recovery files and the temporary animation backdrop may still be this large.
const LEGACY_EDGE: u32 = 3840;
const CACHE_VERSION: [u8; 4] = *b"HDS2";
const ANIMATION_EDGE: u32 = 1920;
const PREVIEW_EDGE: u32 = 960;
const CACHE_PIXEL_BUDGET: usize = 24 * 1024 * 1024;
const WRITER_PIXEL_BUDGET: usize = 24 * 1024 * 1024;

pub struct Snap {
    /// Premultiplied BGRA (fully opaque).
    pub pixels: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// When it was taken.
    pub taken: std::time::Instant,
    /// How far the window's visible edges sit inside its window rectangle (left, top, right,
    /// bottom; screen pixels): Windows counts invisible resize borders as part of the window.
    pub inset: (i32, i32, i32, i32),
    /// A dark-mode window: Windows gives it a darker drop shadow.
    pub dark: bool,
    /// Its outermost pixels are a copy of the ones just inside: Windows' thin border line along
    /// the window's edge isn't in the picture (see `grab`).
    pub no_border: bool,
    /// The effect draws the window's drop shadow under it. (Not under a see-through placeholder:
    /// the shadow is nearly black behind the window, and would show through as a dark box.)
    pub shadow: bool,
}

/// Does the window ask Windows for a dark title bar and frame (dark mode)?
pub fn is_dark(hwnd: HWND) -> bool {
    let mut on = BOOL(0);
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &mut on as *mut _ as *mut _, std::mem::size_of::<BOOL>() as u32) }.is_ok() && on.as_bool()
}

struct Cached {
    pid: u32,
    frame: Arc<Snap>,
    /// The capture as taken: neither shrunk to a thumbnail since nor read back from disk. Only
    /// such a picture may replace the sharp recovery image on disk.
    full: bool,
    /// How long the window has been minimized since the picture was taken (a window that isn't
    /// on the screen doesn't change what it showed), and since when it is now.
    away: Duration,
    left: Option<Instant>,
    /// From before the press that minimized the window, but seen to still be how it looked then.
    confirmed: bool,
}

/// How long a window may have been on the screen since its picture, for the effect to play it.
const ANIMATION_AGE: Duration = Duration::from_secs(3);

#[derive(Default)]
struct FrameCache {
    frames: HashMap<isize, Cached>,
}

impl FrameCache {
    fn animation(&self, key: isize, pid: u32) -> Option<Arc<Snap>> {
        let (frame, full) = self.get_full(key, pid)?;
        (full && frame.taken.elapsed() < ANIMATION_AGE).then_some(frame)
    }

    /// The picture for a minimize. Unlike `animation`, the time the window spent minimized
    /// doesn't count: minimized and brought back a few times quickly (Win+D over and over), it's
    /// never in front long enough for a new one.
    fn minimizing(&self, key: isize, pid: u32) -> Option<Arc<Snap>> {
        let c = self.frames.get(&key).filter(|c| c.pid == pid && c.full)?;
        (c.shown_for() < ANIMATION_AGE).then(|| c.frame.clone())
    }

    /// How a minimized window looked when it went, however long ago that was, in whatever size is
    /// still kept.
    /// Also: whether that has been confirmed.
    fn last_look(&self, key: isize, pid: u32) -> Option<(Arc<Snap>, bool)> {
        let c = self.frames.get(&key).filter(|c| c.pid == pid && c.left.is_some())?;
        (c.shown_for() < ANIMATION_AGE).then(|| (c.frame.clone(), c.confirmed))
    }

    fn left(&mut self, key: isize, pid: u32) {
        if let Some(c) = self.frames.get_mut(&key).filter(|c| c.pid == pid) {
            c.left.get_or_insert_with(Instant::now);
        }
    }

    fn back(&mut self, key: isize, pid: u32) {
        if let Some(c) = self.frames.get_mut(&key).filter(|c| c.pid == pid) {
            c.confirmed = false;
            c.away += c.left.take().map_or(Duration::ZERO, |t| t.elapsed());
        }
    }

    fn get(&self, key: isize, pid: u32) -> Option<Arc<Snap>> {
        self.frames.get(&key).filter(|c| c.pid == pid).map(|c| c.frame.clone())
    }

    /// The picture, and whether it is still the full capture (see `Cached::full`).
    fn get_full(&self, key: isize, pid: u32) -> Option<(Arc<Snap>, bool)> {
        self.frames.get(&key).filter(|c| c.pid == pid).map(|c| (c.frame.clone(), c.full))
    }

    /// A thumbnail for the preview of a minimized window. A full-size capture still in memory (the
    /// writer was too busy to save it on minimize, see `minimized`) stays as it is for the
    /// restore: the preview gets a shrunk copy instead.
    fn preview(&mut self, key: isize, pid: u32) -> Option<Arc<Snap>> {
        let c = self.frames.get(&key).filter(|c| c.pid == pid)?;
        if c.full && edge(&c.frame) > PREVIEW_EDGE {
            return resized(&c.frame, PREVIEW_EDGE).map(Arc::new);
        }
        self.demote(key, pid)
    }

    fn demote(&mut self, key: isize, pid: u32) -> Option<Arc<Snap>> {
        let c = self.frames.get_mut(&key).filter(|c| c.pid == pid)?;
        c.shrink();
        Some(c.frame.clone())
    }

    fn pixel_bytes(&self) -> usize {
        self.frames.values().map(|c| c.frame.pixels.len()).sum()
    }

    /// `capture`: a picture just taken (kept at animation size); otherwise one read back from
    /// disk (kept at preview size).
    fn insert(&mut self, key: isize, pid: u32, frame: Arc<Snap>, capture: bool) -> Arc<Snap> {
        let limit = if capture { ANIMATION_EDGE } else { PREVIEW_EDGE };
        let frame = resized(&frame, limit).map(Arc::new).unwrap_or(frame);
        if edge(&frame) > PREVIEW_EDGE {
            for (&previous, current) in &mut self.frames {
                if previous != key {
                    current.shrink();
                }
            }
        }
        self.frames.insert(key, Cached { pid, frame: frame.clone(), full: capture, away: Duration::ZERO, left: None, confirmed: false });
        let mut bytes = self.pixel_bytes();
        if bytes > CACHE_PIXEL_BUDGET {
            let mut older: Vec<_> = self.frames.iter()
                .filter(|(other, _)| **other != key)
                .map(|(&other, c)| (c.frame.taken, other))
                .collect();
            older.sort_unstable();
            for (_, other) in older {
                if bytes <= CACHE_PIXEL_BUDGET {
                    break;
                }
                if let Some(old) = self.frames.remove(&other) {
                    bytes -= old.frame.pixels.len();
                }
            }
        }
        frame
    }
}

impl Cached {
    /// How long the window has been on the screen since the picture was taken.
    fn shown_for(&self) -> Duration {
        self.frame.taken.elapsed().saturating_sub(self.away + self.left.map_or(Duration::ZERO, |t| t.elapsed()))
    }

    /// Down to a thumbnail (a small window's picture already is one, and stays full).
    fn shrink(&mut self) {
        if let Some(thumb) = resized(&self.frame, PREVIEW_EDGE) {
            self.frame = Arc::new(thumb);
            self.full = false;
        }
    }
}

thread_local! {
    static SNAPS: RefCell<FrameCache> = RefCell::new(FrameCache::default());
    /// The dock's own settings window as the screen showed it when it went, glass and all: which
    /// window, and its picture. Only for the effect, in memory only, and let go of once it's back.
    static OWN_LOOK: RefCell<Option<(isize, Arc<Snap>)>> = const { RefCell::new(None) };
}

/// `look` is the settings window `hwnd` off the screen: the effect plays that (see `OWN_LOOK`).
pub fn keep_own_look(hwnd: HWND, look: Arc<Snap>) {
    OWN_LOOK.set(Some((hwnd.0 as isize, look)));
}

/// The settings window looks different now: its colours or its glass changed.
pub fn forget_own_look() {
    OWN_LOOK.set(None);
}

/// The look kept of `hwnd`, if it's the settings window. On the screen it can change any moment;
/// minimized it doesn't, however long that lasts.
fn own_look(hwnd: HWND) -> Option<Arc<Snap>> {
    OWN_LOOK.with_borrow(|l| l.as_ref().filter(|(h, _)| *h == hwnd.0 as isize).map(|(_, s)| s.clone()))
        .filter(|s| s.taken.elapsed() < ANIMATION_AGE || unsafe { IsIconic(hwnd) }.as_bool())
}

pub fn get(hwnd: HWND) -> Option<Arc<Snap>> {
    let pid = owner_pid(hwnd);
    if let Some(s) = cached(hwnd, pid) {
        return Some(s);
    }
    load_preview(hwnd, pid)
}

pub fn get_preview(hwnd: HWND) -> Option<Arc<Snap>> {
    let pid = owner_pid(hwnd);
    let thumb = SNAPS.with(|s| s.borrow_mut().preview(hwnd.0 as isize, pid));
    thumb.or_else(|| load_preview(hwnd, pid))
}

pub fn preview_dimensions(hwnd: HWND) -> Option<(u32, u32)> {
    let pid = owner_pid(hwnd);
    let (w, h) = cached(hwnd, pid).map(|s| (s.w, s.h)).or_else(|| open_recovery(hwnd, pid).map(|(_, dimensions)| dimensions))?;
    Some(fit_dimensions(w, h, PREVIEW_EDGE))
}

fn load_preview(hwnd: HWND, pid: u32) -> Option<Arc<Snap>> {
    let snap = Arc::new(load_recovery(hwnd, pid, PREVIEW_EDGE, 0)?);
    Some(SNAPS.with(|s| s.borrow_mut().insert(hwnd.0 as isize, pid, snap, false)))
}

/// Recovery images are for previews. A stale frame would flash over the live app.
pub fn animation_frame(hwnd: HWND) -> Option<Arc<Snap>> {
    if let Some(look) = own_look(hwnd) { return Some(look); }
    if unsafe { IsIconic(hwnd) }.as_bool() && crate::apps::is_dock_settings(hwnd) {
        // Nobody else can ask it for a picture, and it can draw one without being on the screen.
        return crate::settings::snapshot(hwnd).map(Arc::new);
    }
    SNAPS.with(|cache| cache.borrow().animation(hwnd.0 as isize, owner_pid(hwnd)))
        .filter(|frame| crate::premin::current(hwnd, frame.taken))
}

/// The picture to minimize `hwnd` with (see `FrameCache::minimizing`).
pub fn minimize_frame(hwnd: HWND) -> Option<Arc<Snap>> {
    if let Some(look) = own_look(hwnd) { return Some(look); }
    SNAPS.with(|cache| cache.borrow().minimizing(hwnd.0 as isize, owner_pid(hwnd)))
        .filter(|frame| crate::premin::current(hwnd, frame.taken))
}

/// How minimized `hwnd` looked when it went, as large as a new picture of it will be (`size`: what
/// it takes up on the screen, given this one). Made from a preview, so soft: enough to
/// set off with until there's a sharp one.
pub fn last_look(hwnd: HWND, size: impl Fn(&Snap) -> (u32, u32)) -> Option<Snap> {
    let (look, _) = SNAPS.with(|cache| cache.borrow().last_look(hwnd.0 as isize, owner_pid(hwnd)))
        .filter(|(frame, confirmed)| *confirmed || crate::premin::current(hwnd, frame.taken))?;
    let (w, h) = size(&look);
    let (w, h) = fit_dimensions(w, h, ANIMATION_EDGE);
    enlarged(&look, w, h)
}

/// `hwnd` is being minimized: is the picture kept of it `right`?
pub fn confirm_last_look(hwnd: HWND, right: impl Fn(&Snap) -> bool) {
    let pid = owner_pid(hwnd);
    SNAPS.with(|cache| {
        if let Some(c) = cache.borrow_mut().frames.get_mut(&(hwnd.0 as isize)).filter(|c| c.pid == pid) {
            c.confirmed = right(&c.frame);
        }
    });
}

/// `s` drawn larger, `w` by `h`, smoothly. None if that isn't its shape (the window goes to
/// another place than it left).
fn enlarged(s: &Snap, w: u32, h: u32) -> Option<Snap> {
    let (sw, sh) = (s.w as usize, s.h as usize);
    let (across, down) = (s.w as u64 * h as u64, s.h as u64 * w as u64);
    if s.w.min(s.h) < 8 || w < s.w || h < s.h || across.abs_diff(down) > across.max(down) / 100 {
        return None;
    }
    // Where each new pixel's middle falls: the old pixel before it, and how far past it (of 256).
    let places = |new: u32, old: usize| -> Vec<(usize, u32)> {
        (0..new as u64).map(|i| {
            let at = ((2 * i + 1) * 256 * old as u64 / (2 * new as u64)).saturating_sub(128).min((old as u64 - 1) * 256);
            ((at / 256) as usize, (at % 256) as u32)
        }).collect()
    };
    // A pixel is one number, its colours mixed two at a time.
    let mix = |a: u32, b: u32, past: u32| {
        let two = |a: u32, b: u32| (a & 0xFF00FF) * (256 - past) + (b & 0xFF00FF) * past;
        (two(a, b) >> 8 & 0xFF00FF) | (two(a >> 8, b >> 8) & 0xFF00FF00)
    };
    let read = |y: usize, row: &mut [u32]| {
        for (to, p) in row.iter_mut().zip(s.pixels[y * sw * 4..][..sw * 4].chunks_exact(4)) {
            *to = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        }
    };
    let columns = places(w, sw);
    // One pixel more, the last one again: it has none after it.
    let (mut above, mut under, mut row) = (vec![0u32; sw], vec![0u32; sw], vec![0u32; sw + 1]);
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    for ((y, past), out) in places(h, sh).into_iter().zip(pixels.chunks_exact_mut(w as usize * 4)) {
        read(y, &mut above);
        read((y + 1).min(sh - 1), &mut under);
        for ((to, &a), &b) in row.iter_mut().zip(&above).zip(&under) {
            *to = mix(a, b, past);
        }
        row[sw] = row[sw - 1];
        for (to, &(x, past)) in out.chunks_exact_mut(4).zip(&columns) {
            to.copy_from_slice(&mix(row[x], row[x + 1], past).to_le_bytes());
        }
    }
    Some(Snap { pixels, w, h, taken: s.taken, inset: s.inset, dark: s.dark, no_border: s.no_border, shadow: s.shadow })
}

/// Until when each window on the screen has a picture to minimize with. Read by the keyboard
/// watcher (see `can_play`), which can't look in the cache: that's the main thread's.
static PLAYABLE: Mutex<Vec<(isize, Instant)>> = Mutex::new(Vec::new());

fn publish_playable() {
    let now = Instant::now();
    let list = SNAPS.with(|s| s.borrow().frames.iter()
        .filter(|(_, c)| c.full && c.left.is_none())
        .map(|(&h, c)| (h, now + ANIMATION_AGE.saturating_sub(c.shown_for())))
        .collect());
    if let Ok(mut p) = PLAYABLE.lock() { *p = list; }
}

/// Would the effect have a picture of `hwnd` if it minimized now? Any thread, never waits.
pub fn can_play(hwnd: HWND) -> bool {
    PLAYABLE.try_lock().is_ok_and(|p| p.iter().any(|&(h, until)| h == hwnd.0 as isize && Instant::now() < until))
}

/// `hwnd` has come back from being minimized.
pub fn restored(hwnd: HWND) {
    let pid = owner_pid(hwnd);
    if OWN_LOOK.with_borrow(|l| l.as_ref().is_some_and(|(h, _)| *h == hwnd.0 as isize)) { forget_own_look(); }
    SNAPS.with(|s| s.borrow_mut().back(hwnd.0 as isize, pid));
    publish_playable();
}

fn cached(hwnd: HWND, pid: u32) -> Option<Arc<Snap>> {
    SNAPS.with(|s| s.borrow().get(hwnd.0 as isize, pid))
}

/// How long ago `snap` (a picture of `hwnd`) was taken. Only a picture really taken counts as
/// fresh: a window can change with nobody touching it (a video, a progress bar).
pub fn freshness(_hwnd: HWND, snap: &Snap) -> Duration {
    snap.taken.elapsed()
}

#[test]
fn the_settings_windows_own_look_lasts_while_it_is_minimized() {
    use windows::core::w;
    unsafe {
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 200, 100, None, None, None, None).unwrap();
        let Some(old) = Instant::now().checked_sub(Duration::from_secs(60)) else { return };
        let look = Arc::new(Snap { pixels: vec![9; 200 * 100 * 4], w: 200, h: 100, taken: old, inset: (0, 0, 0, 0), dark: true, no_border: true, shadow: true });
        keep_own_look(hwnd, look.clone());
        assert!(own_look(hwnd).is_none(), "on the screen it may have changed since");
        let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        assert!(own_look(hwnd).is_some_and(|s| Arc::ptr_eq(&s, &look)));
        assert!(own_look(HWND::default()).is_none());
        restored(hwnd);
        assert!(own_look(hwnd).is_none(), "let go of once it's back");
        DestroyWindow(hwnd).unwrap();
    }
}

/// Drop snapshots of windows that no longer exist.
pub fn keep_only(alive: &[HWND]) {
    let removed = SNAPS.with_borrow_mut(|cache| {
        let before = cache.frames.len();
        cache.frames.retain(|k, _| alive.iter().any(|h| h.0 as isize == *k));
        cache.frames.len() != before
    });
    if removed { publish_playable(); }
    // Every dock asks on each refresh; the folder is looked through at most every 10 seconds,
    // away from the UI.
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let due = LAST.lock().is_ok_and(|mut last| {
        let due = last.is_none_or(|t| t.elapsed() >= Duration::from_secs(10));
        if due {
            *last = Some(Instant::now());
        }
        due
    });
    if due {
        let _ = std::thread::Builder::new().name("Harbor snapshot tidy".into()).spawn(|| {
            // Skip a periodic pass instead of queuing threads behind slow storage.
            // An explicit switch to memory-only still waits for the writer.
            if let Ok(_swap) = DISK_SWAP.try_lock() {
                prune_locked(&folder());
            }
        });
    }
}

/// Held while a picture file is swapped in, and while the tidy-up checks and deletes one.
static DISK_SWAP: Mutex<()> = Mutex::new(());

/// The most the recovery images may take on disk, and how long one is kept.
const DISK_BUDGET: u64 = 64 * 1024 * 1024;
const DISK_MAX_AGE: Duration = Duration::from_secs(3 * 24 * 3600);

/// A link or junction (never followed: deleting through one could hit someone else's files).
fn is_link(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0
}

static MEMORY_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static CAPTURE_WINDOWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn needs_window_snapshots(cfg: &crate::config::Config) -> bool {
    cfg.previews.window_previews || cfg.lamp()
}

#[test]
fn skip_unused_window_snapshots_even_with_reduce_motion() {
    let mut cfg = crate::config::Config::default();
    cfg.previews.window_previews = false;
    cfg.animation.magic_lamp = true;
    cfg.animation.reduce_motion = true;
    assert!(!needs_window_snapshots(&cfg));
    cfg.animation.reduce_motion = false;
    assert!(needs_window_snapshots(&cfg));
    cfg.animation.magic_lamp = false;
    assert!(!needs_window_snapshots(&cfg));
    cfg.previews.window_previews = true;
    assert!(needs_window_snapshots(&cfg));
}

pub fn configure(cfg: &crate::config::Config) {
    let enabled = needs_window_snapshots(cfg);
    if CAPTURE_WINDOWS.swap(enabled, Ordering::AcqRel) && !enabled {
        SNAPS.with_borrow_mut(|cache| CAPTURES.lock().unwrap().disable(cache));
        PRESSED.set(None);
        publish_playable();
    }
    let on = cfg.previews.memory_only_previews;
    if MEMORY_ONLY.swap(on, Ordering::AcqRel) != on && on {
        let _ = std::thread::Builder::new().name("Clear saved previews".into()).spawn(|| prune_disk(&folder()));
    }
}

fn prune_disk(dir: &Path) {
    let _swap = DISK_SWAP.lock();
    prune_locked(dir);
}

fn prune_locked(dir: &Path) {
    let budget = if MEMORY_ONLY.load(Ordering::Acquire) { 0 } else { DISK_BUDGET };
    let _ = make_room(dir, None, budget, true);
}

// Called under DISK_SWAP. Include minimized windows, excluding only the
// destination being atomically replaced. Never walk through a junction.
fn make_room(dir: &Path, replacing: Option<&Path>, budget: u64, tidy: bool) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(dir)?;
    if is_link(&meta) || !meta.is_dir() { return Err(std::io::Error::other("Invalid preview directory")); }
    let mut kept = Vec::new();
    let mut total = 0u64;
    for f in std::fs::read_dir(dir)? {
        let f = f?;
        let path = f.path();
        if replacing == Some(path.as_path()) { continue; }
        let name = f.file_name().to_string_lossy().into_owned();
        let meta = f.metadata()?;
        if is_link(&meta) || !meta.is_file() { continue; }
        if let Some(stem) = name.strip_suffix(".tmp") {
            if tidy && stem.rsplit_once('.').map(|(_,pid)|pid) != Some(&*std::process::id().to_string()) {
                let _ = std::fs::remove_file(path);
            }
            continue;
        }
        let Some(key) = name.strip_suffix(".bin").and_then(|s| isize::from_str_radix(s,16).ok()) else { continue };
        let time = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let stale = time.elapsed().is_ok_and(|age| age > DISK_MAX_AGE);
        if (budget == 0 || stale || (tidy && !unsafe { IsWindow(HWND(key as _)) }.as_bool()))
            && std::fs::remove_file(&path).is_ok() { continue; }
        total = total.saturating_add(meta.len());
        kept.push((time, meta.len(), path));
    }
    if total <= budget { return Ok(()); }
    kept.sort_unstable();
    for (_,len,path) in kept {
        if std::fs::remove_file(path).is_ok() { total -= len; }
        if total <= budget { return Ok(()); }
    }
    Err(std::io::Error::other("Preview storage limit reached"))
}

#[test]
fn preview_budget_includes_all_recovery_files() {
    let dir = std::env::temp_dir().join(format!("dock-limit-{}",std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["1.bin","2.bin","3.bin"] { std::fs::write(dir.join(name),[0;32]).unwrap(); }
    let old = dir.join("4.bin");
    let file = std::fs::File::create(&old).unwrap();
    file.set_modified(std::time::SystemTime::now()-DISK_MAX_AGE-Duration::from_secs(60)).unwrap();
    drop(file);
    make_room(&dir,None,64,false).unwrap();
    assert!(!old.exists());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(),2);
    make_room(&dir,None,0,false).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join("HarborDock").join("snaps")
}

fn owner_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

struct SaveJob {
    key: isize,
    pid: u32,
    snap: Arc<Snap>,
    full: bool,
}

/// Pixel bytes and jobs held by the writer: queued or being written.
static WRITER_PIXELS: AtomicUsize = AtomicUsize::new(0);
static WRITER_JOBS: AtomicUsize = AtomicUsize::new(0);
const WRITER_QUEUE: usize = 8;
/// Preview seeds may fill only this many places in the queue: the rest stay free for the sharp
/// images saved on minimize.
const SEED_JOBS: usize = 6;
/// How far the sharp images may take the writer past its pixel budget (two full-size frames).
const FULL_EXTRA_PIXELS: usize = 32 * 1024 * 1024;

impl Drop for SaveJob {
    fn drop(&mut self) {
        WRITER_PIXELS.fetch_sub(self.snap.pixels.len(), Ordering::AcqRel);
        WRITER_JOBS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether a save may join the writer's queue, given what it already holds.
fn writer_admits(full: bool, jobs_before: usize, pixels_before: usize, bytes: usize) -> bool {
    let pixels = pixels_before.saturating_add(bytes);
    if full {
        pixels <= WRITER_PIXEL_BUDGET + FULL_EXTRA_PIXELS
    } else {
        jobs_before < SEED_JOBS && pixels <= WRITER_PIXEL_BUDGET
    }
}

// A single writer owns each staging filename. A slow disk can skip preview updates
// without blocking the dock or accumulating an unbounded queue of full-size images.
static WRITER: LazyLock<Option<mpsc::SyncSender<SaveJob>>> = LazyLock::new(|| {
    let (send, recv) = mpsc::sync_channel(WRITER_QUEUE);
    std::thread::Builder::new().name("Harbor snapshot cache".into()).spawn(move || {
        while let Ok(job) = recv.recv() {
            let _ = write_snapshot(job);
        }
    }).ok()?;
    Some(send)
});

/// `full`: the sharp image saved on minimize. Preview seeds are dropped when the writer is busy;
/// a sharp image still finds a free place in the queue (see `SEED_JOBS`) and some room past
/// the pixel budget. True when it was queued.
fn save(hwnd: HWND, pid: u32, snap: Arc<Snap>, full: bool) -> bool {
    if MEMORY_ONLY.load(Ordering::Acquire) { return false; }
    let Some(writer) = &*WRITER else { return false };
    let bytes = snap.pixels.len();
    let jobs_before = WRITER_JOBS.fetch_add(1, Ordering::AcqRel);
    let pixels_before = WRITER_PIXELS.fetch_add(bytes, Ordering::AcqRel);
    // From here the job gives both counts back when it's dropped: refused, or written.
    let job = SaveJob { key: hwnd.0 as isize, pid, snap, full };
    writer_admits(full, jobs_before, pixels_before, bytes) && writer.try_send(job).is_ok()
}

fn write_snapshot(job: SaveJob) -> std::io::Result<()> {
    let SaveJob { key, pid, snap, full } = &job;
    if MEMORY_ONLY.load(Ordering::Acquire) || owner_pid(HWND(*key as *mut _)) != *pid {
        return Ok(());
    }
    store_checkpoint(&folder(), *key, *pid, snap, *full).map(|_| ())
}

/// Returns true when a recovery image was written.
fn store_checkpoint(dir: &Path, key: isize, pid: u32, snap: &Snap, full: bool) -> std::io::Result<bool> {
    if std::fs::symlink_metadata(dir).is_ok_and(|m| is_link(&m)) {
        return Err(std::io::Error::other("Invalid preview directory"));
    }
    let dest = dir.join(format!("{key:x}.bin"));
    if let Ok(mut file) = std::fs::File::open(&dest)
        && file.metadata()?.modified()?.elapsed().is_ok_and(|age| age <= DISK_MAX_AGE) {
        if let Some(size) = read_cache_header(&mut file, pid) {
            // Foreground refreshes already have a recovery image. A full-size minimize only
            // needs to replace it if the pixels or dimensions changed.
            if !full || (size == (snap.w, snap.h) && same_pixels(&mut file, &snap.pixels)) {
                return Ok(false);
            }
        }
    }

    // Seed a new cache at preview size. A minimize saves the sharp image used to restore it.
    let smaller = if full && snap.pixels.len() as u64 + 16 <= DISK_BUDGET { None } else { resized(snap, PREVIEW_EDGE) };
    let frame = smaller.as_ref().unwrap_or(snap);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{key:x}.{}.tmp", std::process::id()));
    // This run's writer is the only one using this name, so anything already there was left by a
    // crashed run that had the same process id: remove it (a link itself, never what it points
    // to) and start a new file.
    let create = || std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp);
    let mut file = match create() {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            std::fs::remove_file(&tmp)?;
            create()?
        }
        other => other?,
    };
    let written = (|| {
        file.write_all(&CACHE_VERSION)?;
        for v in [pid, frame.w, frame.h] {
            file.write_all(&v.to_le_bytes())?;
        }
        file.write_all(&frame.pixels)
    })();
    drop(file);
    // Swapped in while the tidy-up isn't deciding what to delete (see `prune_disk`).
    let result = written.and_then(|()| {
        let _swap = DISK_SWAP.lock();
        if MEMORY_ONLY.load(Ordering::Acquire) { return Err(std::io::Error::other("Memory-only previews")); }
        let room = DISK_BUDGET.checked_sub(std::fs::metadata(&tmp)?.len())
            .ok_or_else(|| std::io::Error::other("Oversized preview"))?;
        make_room(dir, Some(&dest), room, false)?;
        std::fs::rename(&tmp, dest)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result.map(|()| true)
}

fn same_pixels(file: &mut std::fs::File, pixels: &[u8]) -> bool {
    let mut buffer = [0; 16 * 1024];
    pixels.chunks(buffer.len()).all(|chunk| {
        let saved = &mut buffer[..chunk.len()];
        file.read_exact(saved).is_ok() && saved == chunk
    })
}

fn cache_pixel_bytes(w: u32, h: u32) -> Option<usize> {
    if !(1..=LEGACY_EDGE).contains(&w) || !(1..=LEGACY_EDGE).contains(&h) {
        return None;
    }
    Some(w as usize * h as usize * 4)
}

fn read_cache_header(file: &mut std::fs::File, expected_owner: u32) -> Option<(u32, u32)> {
    let mut header = [0u8; 16];
    file.read_exact(&mut header).ok()?;
    // Older caches may contain a desktop-region fallback. Use only window-only captures.
    if header[..4] != CACHE_VERSION {
        return None;
    }
    let word = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
    let (pid, w, h) = (word(4), word(8), word(12));
    let len = cache_pixel_bytes(w, h)?;
    // The same window (a handle is reused once its window is gone).
    if pid == 0 || pid != expected_owner || file.metadata().ok()?.len() != (header.len() + len) as u64 {
        return None;
    }
    Some((w, h))
}

fn load_recovery(hwnd: HWND, expected_owner: u32, limit: u32, min_edge: u32) -> Option<Snap> {
    let (mut file, (w, h)) = open_recovery(hwnd, expected_owner)?;
    if w.max(h).min(limit) <= min_edge {
        return None;
    }
    let (pixels, w, h) = read_frame_pixels(&mut file, w, h, limit).ok()?;
    let old = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(3600)).unwrap_or_else(std::time::Instant::now);
    Some(Snap { pixels, w, h, taken: old, inset: guess_inset(hwnd), dark: is_dark(hwnd), no_border: true, shadow: true })
}

fn open_recovery(hwnd: HWND, expected_owner: u32) -> Option<(std::fs::File, (u32, u32))> {
    if !CAPTURE_WINDOWS.load(Ordering::Acquire) || MEMORY_ONLY.load(Ordering::Acquire) { return None; }
    let mut file = std::fs::File::open(folder().join(format!("{:x}.bin", hwnd.0 as isize))).ok()?;
    if file.metadata().ok()?.modified().ok()?.elapsed().ok()? > DISK_MAX_AGE { return None; }
    let dimensions = read_cache_header(&mut file, expected_owner)?;
    Some((file, dimensions))
}

/// Downsample older recovery files while reading, with one source row as scratch space.
fn read_frame_pixels(file: &mut (impl Read + Seek), w: u32, h: u32, limit: u32) -> std::io::Result<(Vec<u8>, u32, u32)> {
    let (tw, th) = fit_dimensions(w, h, limit);
    let target_stride = tw as usize * 4;
    let mut pixels = vec![0u8; target_stride * th as usize];
    if (tw, th) == (w, h) {
        file.read_exact(&mut pixels)?;
        return Ok((pixels, tw, th));
    }
    let mut row = vec![0u8; w as usize * 4];
    let mut next = 0;
    for (y, target) in pixels.chunks_exact_mut(target_stride).enumerate() {
        let source = y * h as usize / th as usize;
        if source != next {
            file.seek_relative(((source - next) * row.len()) as i64)?;
        }
        file.read_exact(&mut row)?;
        next = source + 1;
        sample_row(&row, target);
    }
    Ok((pixels, tw, th))
}

/// `hwnd` is being minimized: keep its picture sharp on disk too, so it still comes back sharp
/// after the dock restarts. A thumbnail never replaces a sharper image already saved; it only
/// seeds one when there's none.
pub fn minimized(hwnd: HWND) {
    let pid = owner_pid(hwnd);
    if let Some((s, full)) = SNAPS.with(|c| c.borrow().get_full(hwnd.0 as isize, pid)) {
        // Keep the one sharp capture until the next large capture replaces it.
        // Saving a copy shouldn't turn an immediate restore into an enlarged preview.
        save(hwnd, pid, s, full);
    }
    SNAPS.with(|s| s.borrow_mut().left(hwnd.0 as isize, pid));
    publish_playable();
}

/// A title-bar press can race a GPU app repainting for PrintWindow. Copy the
/// unobstructed, composited frame directly into the temporary animation only.
/// Never put screen pixels in the preview cache or write them to disk.
pub fn pressed_frame(hwnd: HWND, dock: HWND) -> Option<Arc<Snap>> {
    let front = || unsafe { GetForegroundWindow() } == hwnd;
    if !front() { return None; }
    screen_frame(hwnd, dock).filter(|_| front())
}

/// Do the displays, which never overlap, show all of `area`?
fn on_displays(area: RECT, displays: &[RECT]) -> bool {
    let size = |r: &RECT| i64::from((r.right - r.left).max(0)) * i64::from((r.bottom - r.top).max(0));
    let shown: i64 = displays.iter().map(|d| size(&RECT { left: area.left.max(d.left), top: area.top.max(d.top),
        right: area.right.min(d.right), bottom: area.bottom.min(d.bottom) })).sum();
    shown == size(&area)
}

#[test]
fn a_window_across_two_displays_shows_whole_only_without_a_gap() {
    let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
    let displays = [rect(0, 0, 1920, 1080), rect(1920, 0, 3840, 900)];
    assert!(on_displays(rect(100, 100, 900, 700), &displays));
    assert!(on_displays(rect(1500, 100, 2500, 900), &displays));
    assert!(!on_displays(rect(1500, 100, 2500, 901), &displays));
    assert!(!on_displays(rect(-1, 100, 900, 700), &displays));
}

fn capture_excluded(hwnd: HWND) -> bool {
    let mut affinity = 0;
    unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_ok() && affinity != WDA_NONE.0
}

/// A copy of `hwnd` off the screen, if it shows all of it.
pub fn screen_frame(hwnd: HWND, dock: HWND) -> Option<Arc<Snap>> {
    unsafe {
        if IsIconic(hwnd).as_bool() { return None; }
        if capture_excluded(hwnd) { return None; }
        let mut wr = RECT::default();
        GetWindowRect(hwnd, &mut wr).ok()?;
        let mut area = RECT::default();
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut area as *mut _ as *mut _,
            std::mem::size_of::<RECT>() as u32).ok()?;
        if IsZoomed(hwnd).as_bool() {
            // Maximized, its edges can lie a little past the display's.
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                let m = mi.rcMonitor;
                area = RECT { left: area.left.max(m.left), top: area.top.max(m.top), right: area.right.min(m.right), bottom: area.bottom.min(m.bottom) };
            }
        }
        // All of it on the screen: it may be spread over two displays.
        let displays: Vec<RECT> = crate::dock::list_displays().iter().map(|d| d.rect).collect();
        if !on_displays(area, &displays) { return None; }
        // Avoid drawing floating menus or other windows into the animation.
        let mut above = hwnd;
        for depth in 0..=256 {
            if depth == 256 { return None; }
            let Ok(next) = GetWindow(above, GW_HWNDPREV) else { break };
            if next.is_invalid() { break; }
            above = next;
            if above == dock || !IsWindowVisible(above).as_bool() || IsIconic(above).as_bool() { continue; }
            let mut other = RECT::default();
            // What it shows: a maximized window's invisible borders reach onto the next display.
            let shown = DwmGetWindowAttribute(above, DWMWA_EXTENDED_FRAME_BOUNDS, &mut other as *mut _ as *mut _,
                std::mem::size_of::<RECT>() as u32).is_ok() || GetWindowRect(above, &mut other).is_ok();
            if !shown || other.left >= area.right || other.right <= area.left
                || other.top >= area.bottom || other.bottom <= area.top { continue; }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(above, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok()
                && cloaked != 0 { continue; }
            let mut alpha = 255u8;
            if GetLayeredWindowAttributes(above, None, Some(&mut alpha), None).is_ok() && alpha == 0 { continue; }
            crate::minanim::log(&format!("screen copy blocked by a {} window",
                crate::apps::class_name(above)));
            return None;
        }
        let mut frame = screen(area, dock)?;
        let mut after = RECT::default();
        GetWindowRect(hwnd, &mut after).ok()?;
        if IsIconic(hwnd).as_bool() || wr != after { return None; }
        frame.inset = (area.left-wr.left, area.top-wr.top, wr.right-area.right, wr.bottom-area.bottom);
        frame.dark = is_dark(hwnd);
        Some(Arc::new(frame))
    }
}

/// What's on the screen in `area`, as it is now (top-down BGRA, opaque).
/// Used only for a temporary compositor backdrop.
pub fn screen(area: RECT, dock: HWND) -> Option<Snap> {
    unsafe {
        // The live dock slides independently above the restore cover. Capturing
        // its pixels here would leave a second, stationary dock behind it.
        // The top bars stay above the cover as well.
        let bars = if dock.is_invalid() { Vec::new() } else { crate::topbar::windows() };
        let left_out: Vec<HWND> = std::iter::once(dock).chain(bars).filter(|&w| {
            let (mut bounds, mut affinity) = (RECT::default(), 0);
            GetWindowRect(w, &mut bounds).is_ok()
                && bounds.left < area.right && bounds.right > area.left
                && bounds.top < area.bottom && bounds.bottom > area.top
                && IsWindowVisible(w).as_bool()
                && GetWindowDisplayAffinity(w, &mut affinity).is_ok()
                && affinity == WDA_NONE.0
                && SetWindowDisplayAffinity(w, WDA_EXCLUDEFROMCAPTURE).is_ok()
        }).collect();
        if !left_out.is_empty() { let _ = DwmFlush(); }
        let frame = grab(GetDesktopWindow(), Some(area));
        for w in left_out { let _ = SetWindowDisplayAffinity(w, WDA_NONE); }
        frame
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Preview,
    Foreground,
    /// Which temporary suspension of Windows animation this press belongs to.
    PreMinimize(u32),
}

#[derive(Default)]
struct CaptureQueue {
    generation: usize,
    /// Windows being captured: why, and since when.
    in_flight: HashMap<isize, (Purpose, Instant)>,
    /// Finished captures: window, owner, picture (if it worked), and when it started.
    ready: VecDeque<(isize, u32, Option<Snap>, Instant)>,
}

static CAPTURES: LazyLock<Mutex<CaptureQueue>> = LazyLock::new(|| Mutex::new(CaptureQueue::default()));
const CAPTURE_LIMIT: usize = 4;
/// A capture still running after this is stuck on a window that stopped responding. It keeps
/// its window from getting a second worker, but no longer takes up one of the shared slots...
const CAPTURE_STALL: Duration = Duration::from_secs(2);
/// ...up to this many workers in all, stuck ones included: each holds a thread and the window's
/// bitmap until its window answers.
const CAPTURE_THREADS: usize = 6;

impl CaptureQueue {
    /// The minimize event may beat the worker's posted message to the main thread.
    /// Take only a finished press capture for this window. Leave all other jobs alone.
    fn take_press(&mut self, window: isize) -> Option<(u32, Snap)> {
        let (Purpose::PreMinimize(_), _) = self.in_flight.get(&window)? else { return None };
        let index = self.ready.iter().position(|(h, _, snap, _)| *h == window && snap.is_some())?;
        let (_, pid, snap, _) = self.ready.remove(index)?;
        self.in_flight.remove(&window);
        Some((pid, snap?))
    }

    fn disable(&mut self, cache: &mut FrameCache) {
        cache.frames.clear();
        self.generation = self.generation.wrapping_add(1);
        for (window, ..) in self.ready.drain(..) {
            self.in_flight.remove(&window);
        }
    }

    // Keep blocked PrintWindow workers counted until they actually return.
    fn accept_completion(&mut self, window: isize, generation: usize) -> bool {
        if generation == self.generation { return true; }
        self.in_flight.remove(&window);
        false
    }

    fn begin(&mut self, window: isize, purpose: Purpose) -> bool {
        if let Some((current, _)) = self.in_flight.get_mut(&window) {
            if matches!(purpose, Purpose::PreMinimize(_)) || *current == Purpose::Preview {
                *current = purpose;
            }
            return false;
        }
        let running = self.in_flight.values().filter(|(_, since)| since.elapsed() < CAPTURE_STALL).count();
        if running >= CAPTURE_LIMIT || self.in_flight.len() >= CAPTURE_THREADS {
            return false;
        }
        self.in_flight.insert(window, (purpose, Instant::now()));
        true
    }
}

/// PrintWindow can wait for the target's UI thread. Keep at most one worker per target
/// and bound the total so a stalled window can't block Not Another Dock's own UI or spawn workers indefinitely.
/// True when a worker will report back, including one already working for this window.
pub fn capture_soon(hwnd: HWND, notify: HWND, msg: u32, purpose: Purpose) -> bool {
    if !CAPTURE_WINDOWS.load(Ordering::Relaxed) || crate::apps::is_dock_settings(hwnd) { return false; }
    let pid = owner_pid(hwnd);
    // A window that has stopped responding would only tie up a worker.
    if pid == 0 || unsafe { IsIconic(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() } {
        return false;
    }
    let (h, n) = (hwnd.0 as isize, notify.0 as isize);
    let generation = {
        let mut queue = CAPTURES.lock().unwrap();
        if !queue.begin(h, purpose) {
            return queue.in_flight.contains_key(&h);
        }
        queue.generation
    };
    let worker = std::thread::Builder::new().name("Harbor window capture".into()).spawn(move || {
        let hwnd = HWND(h as *mut _);
        let started = std::time::Instant::now();
        let mut snap = (owner_pid(hwnd) == pid).then(|| unsafe { grab(hwnd, None) }).flatten();
        // Gone while it was being copied: what came back may be anything.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            snap = None;
        }
        if let Some(s) = &mut snap {
            s.taken = started;
        }
        let mut pending = CAPTURES.lock().unwrap();
        if !pending.accept_completion(h, generation) { return; }
        if unsafe { PostMessageW(HWND(n as *mut _), msg, WPARAM(0), LPARAM(0)) }.is_ok() {
            // The message handler takes the same lock before reading the completion.
            pending.ready.push_back((h, pid, snap, started));
        } else {
            pending.in_flight.remove(&h);
        }
    });
    if worker.is_err() {
        CAPTURES.lock().unwrap().in_flight.remove(&h);
        return false;
    }
    true
}

/// Pick up a picture already taken before minimize, without waiting for PrintWindow.
pub fn collect_press(hwnd: HWND) {
    let taken = CAPTURES.lock().ok().and_then(|mut q| q.take_press(hwnd.0 as isize));
    if let Some((pid, snap)) = taken
        && owner_pid(hwnd) == pid && crate::premin::current(hwnd, snap.taken)
        && newer(cached(hwnd, pid).map(|c| c.taken), snap.taken) {
        keep(hwnd, pid, Arc::new(snap));
        crate::minanim::log("minimize: collected window capture at event");
    }
}

/// Keeps a finished window-only capture on the main thread.
pub fn take_ready() -> Option<(HWND, Purpose, bool)> {
    let (h, pid, snap, started, purpose) = {
        let mut pending = CAPTURES.lock().ok()?;
        let (h, pid, snap, started) = pending.ready.pop_front()?;
        let (purpose, _) = pending.in_flight.remove(&h)?;
        (h, pid, snap, started, purpose)
    };
    let hwnd = HWND(h as *mut _);
    if let Purpose::PreMinimize(press) = purpose && !crate::premin::current(hwnd, started) {
        // A promoted worker started before the press. Even a failed attempt belongs to
        // the old tab: give the actual press its own chance once the slot is free.
        if owner_pid(hwnd) == pid && !unsafe { IsIconic(hwnd) }.as_bool() {
            crate::minanim::log("minimize button: retrying pre-press capture");
            crate::premin_pressed(hwnd, press);
        }
        return Some((hwnd, Purpose::Preview, false));
    }
    // One that was already running at a press may show the tab before: the preview needs another.
    if snap.as_ref().is_some_and(|s| !crate::premin::current(hwnd, s.taken))
        && owner_pid(hwnd) == pid && !unsafe { IsIconic(hwnd) }.as_bool() {
        crate::request_window_snapshot(hwnd);
    }
    Some((hwnd, purpose, keep_ready(hwnd, pid, snap, true)))
}

/// A picture that comes in after a later one doesn't replace it.
fn newer(cached: Option<Instant>, taken: Instant) -> bool {
    cached.is_none_or(|at| taken >= at)
}

/// `seed`: also queue it as the window's preview-size recovery image if it has none yet.
fn keep_ready(hwnd: HWND, pid: u32, snap: Option<Snap>, seed: bool) -> bool {
    // (Every picture here was finished while the window was still up: see `capture_soon`.)
    let Some(frame) = snap.filter(|_| owner_pid(hwnd) == pid) else { return false };
    if !newer(cached(hwnd, pid).map(|c| c.taken), frame.taken) { return false; }
    let frame = Arc::new(frame);
    // The window minimized before its picture was handed in: `minimized` has saved an older one
    // (of another tab, perhaps), so this one takes its place on disk too.
    let late = unsafe { IsIconic(hwnd) }.as_bool();
    if seed || late {
        save(hwnd, pid, frame.clone(), late);
    }
    keep(hwnd, pid, frame);
    true
}

/// The longest a mouse button is held down for the picture taken then to still do.
const CLICK: Duration = Duration::from_millis(400);

thread_local! {
    /// The window in front whose icon was last pressed, and when.
    static PRESSED: std::cell::Cell<Option<(isize, Instant)>> = const { std::cell::Cell::new(None) };
}

/// The mouse button went down on the icon of `hwnd`, the window in front: it's about to be
/// minimized, once the button is let go. Its picture is taken meanwhile. Main thread.
pub fn before_click(hwnd: HWND, notify: HWND, msg: u32) {
    PRESSED.set(Some((hwnd.0 as isize, Instant::now())));
    capture_soon(hwnd, notify, msg, Purpose::Preview);
}

/// The dock is about to minimize `hwnd` (its icon was clicked): take its picture first, waiting
/// at most `wait` for it, since a minimized window can't be captured (`before_click` has usually
/// taken it by now). A window too slow to answer
/// keeps the picture it had. Main thread. True when a picture taken after the click was kept.
///
/// No preview seed is queued: the minimize right after saves this picture at full size.
pub fn capture_before_minimize(hwnd: HWND, notify: HWND, msg: u32, wait: Duration) -> bool {
    // Do not wait for a capture that will never be queued.
    if !CAPTURE_WINDOWS.load(Ordering::Relaxed) { return false; }
    if crate::apps::is_dock_settings(hwnd) {
        // What it draws itself has no glass behind it, and would flash dark as the effect starts.
        // (The press on its minimize button may have copied it off the screen already.)
        if own_look(hwnd).is_none_or(|s| s.taken.elapsed() > CLICK) {
            let dock = crate::dock::restore_spot(hwnd).map_or(HWND::default(), |(_, dock)| dock);
            match screen_frame(hwnd, dock) {
                Some(look) => {
                    crate::settings::on_screen(hwnd, &look);
                    keep_own_look(hwnd, look);
                }
                None => forget_own_look(),
            }
        }
        return keep_ready(hwnd,owner_pid(hwnd),crate::settings::snapshot(hwnd),false);
    }
    let now = Instant::now();
    // Only a picture taken from the click on counts: the window may have changed since the last one.
    let asked = PRESSED.take().filter(|&(h, at)| h == hwnd.0 as isize && at.elapsed() < CLICK).map_or(now, |(_, at)| at);
    // That picture is already in.
    if cached(hwnd, owner_pid(hwnd)).is_some_and(|s| s.taken >= asked) {
        return true;
    }
    capture_soon(hwnd, notify, msg, Purpose::Preview);
    let h = hwnd.0 as isize;
    let until = now + wait;
    loop {
        {
            let Ok(mut pending) = CAPTURES.lock() else { return false };
            if let Some(i) = pending.ready.iter().position(|(k, ..)| *k == h) {
                let (_, pid, snap, started) = pending.ready.remove(i).unwrap();
                pending.in_flight.remove(&h);
                drop(pending);
                // A capture already running for it when the icon was clicked started before it:
                // keep it if it worked (it's newer than what's cached), then take another one.
                let current = started >= asked;
                let kept = keep_ready(hwnd, pid, snap, false);
                if current || Instant::now() >= until {
                    return kept && current;
                }
                capture_soon(hwnd, notify, msg, Purpose::Preview);
                continue;
            }
            // Nothing running for it (no free worker, or it has stopped responding).
            if !pending.in_flight.contains_key(&h) {
                return false;
            }
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
}

/// Pictures of several windows, a few at a time, waiting at most `wait` for them all. Main thread.
pub fn capture_now(windows: &[HWND], notify: HWND, msg: u32, wait: Duration) -> Vec<(HWND, Arc<Snap>)> {
    if !CAPTURE_WINDOWS.load(Ordering::Acquire) { return Vec::new(); }
    let until = Instant::now() + wait;
    let mut left = windows.to_vec();
    let mut taken = Vec::new();
    loop {
        left.retain(|&hwnd| {
            let h = hwnd.0 as isize;
            if crate::apps::is_dock_settings(hwnd) {
                if keep_ready(hwnd, owner_pid(hwnd), crate::settings::snapshot(hwnd), false) {
                    taken.extend(cached(hwnd, owner_pid(hwnd)).map(|s| (hwnd, s)));
                }
                return false;
            }
            let done = CAPTURES.lock().ok().and_then(|mut pending| {
                let i = pending.ready.iter().position(|(k, ..)| *k == h)?;
                pending.in_flight.remove(&h);
                pending.ready.remove(i)
            });
            let Some((_, pid, snap, _)) = done else {
                // (Does nothing while one is under way, or as many as may run at once.)
                capture_soon(hwnd, notify, msg, Purpose::Preview);
                return true;
            };
            if keep_ready(hwnd, pid, snap, false) { taken.extend(cached(hwnd, pid).map(|s| (hwnd, s))); }
            false
        });
        if left.is_empty() || Instant::now() >= until { return taken; }
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn keep(hwnd: HWND, pid: u32, snap: Arc<Snap>) {
    SNAPS.with(|s| {
        let mut s = s.borrow_mut();
        s.insert(hwnd.0 as isize, pid, snap, true);
        if unsafe { IsIconic(hwnd) }.as_bool() { s.left(hwnd.0 as isize, pid); }
    });
    publish_playable();
}

/// Did the app hand back a picture with nothing in it? What it hasn't drawn is pure black, though
/// its title bar is often there. A very dark app isn't blank: its background is only nearly black,
/// or it's pure black (Discord's darkest look) with something in rows all the way down.
fn is_blank(pixels: &[u8], w: usize) -> bool {
    let light = |p: &[u8]| p[0] as u32 + p[1] as u32 + p[2] as u32;
    if pixels.chunks_exact(4).filter(|p| light(p) > 0).count() > pixels.len() / 4 / 4 {
        return false;
    }
    // (Without the sides: a border or scroll bar may be drawn around nothing.)
    let side = w / 25 + 1;
    let rows = pixels.chunks_exact(w * 4);
    let all = rows.len();
    let drawn = rows.filter(|r| r.chunks_exact(4).skip(side).take(w.saturating_sub(2 * side)).any(|p| light(p) > 24)).count();
    drawn <= all / 3
}

unsafe fn grab(hwnd: HWND, area: Option<RECT>) -> Option<Snap> {
    unsafe {
        let from_screen = area.is_some();
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() || (!from_screen && capture_excluded(hwnd)) {
            return None;
        }
        let mut wr = RECT::default();
        // The visible part (without the invisible resize borders around it).
        let mut fr = RECT::default();
        if let Some(a) = area {
            wr = a;
            fr = a;
        } else {
            GetWindowRect(hwnd, &mut wr).ok()?;
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut fr as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err() {
                fr = wr;
            }
        }
        let (ww, wh) = (wr.right.checked_sub(wr.left)?, wr.bottom.checked_sub(wr.top)?);
        let (cw, ch) = (fr.right.checked_sub(fr.left)?, fr.bottom.checked_sub(fr.top)?);
        // Minimized windows sit far off-screen with a tiny size: nothing worth keeping.
        if cw < 80 || ch < 60 || ww <= 0 || wh <= 0 || wr.left <= -30000 {
            return None;
        }
        let (cx, cy) = ((fr.left - wr.left).max(0), (fr.top - wr.top).max(0));
        let inset = (cx, cy, (wr.right - fr.right).max(0), (wr.bottom - fr.bottom).max(0));
        let limit = if from_screen { LEGACY_EDGE } else { ANIMATION_EDGE };
        let (tw, th) = fit_dimensions(cw as u32, ch as u32, limit);
        let (tw, th) = (tw as i32, th as i32);

        let screen = GetDC(HWND::default());
        if screen.is_invalid() { return None; }
        let full_dc = CreateCompatibleDC(screen);
        if full_dc.is_invalid() { ReleaseDC(HWND::default(), screen); return None; }
        let full = CreateCompatibleBitmap(screen, ww, wh);
        let old_full = if full.is_invalid() { HGDIOBJ::default() } else { SelectObject(full_dc, full) };
        let ok = !old_full.is_invalid() && if from_screen {
            BitBlt(full_dc, 0, 0, ww, wh, screen, wr.left, wr.top, SRCCOPY).is_ok()
        } else {
            // PW_RENDERFULLCONTENT (2): also captures GPU-drawn content (browsers, modern apps).
            PrintWindow(hwnd, full_dc, PRINT_WINDOW_FLAGS(2)).as_bool()
        };

        let small_dc = CreateCompatibleDC(screen);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: tw,
                biHeight: -th, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let small = (ok && !small_dc.is_invalid()).then(|| CreateDIBSection(small_dc, &bi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0).ok()).flatten();
        let mut result = None;
        if let Some(small) = small {
            let old_small = SelectObject(small_dc, small);
            SetStretchBltMode(small_dc, HALFTONE);
            let _ = SetBrushOrgEx(small_dc, 0, 0, None);
            // An app that leaves display scaling to Windows draws its picture at its unscaled
            // size: only the top-left part of the bitmap is filled.
            let s = if from_screen { 1.0 } else { picture_scale(hwnd) };
            let at = |v: i32| (v as f32 * s).round() as i32;
            // Do not expose pixels if GDI failed to select, copy or finish the bitmap.
            if !old_small.is_invalid() && !bits.is_null()
                && StretchBlt(small_dc, 0, 0, tw, th, full_dc, at(cx), at(cy), at(cw), at(ch), SRCCOPY).as_bool()
                && GdiFlush().as_bool() {
                let len = (tw * th * 4) as usize;
                let mut pixels = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
                // GDI leaves alpha at 0; make it opaque.
                for p in pixels.chunks_exact_mut(4) {
                    p[3] = 255;
                }
                let blank = !from_screen && is_blank(&pixels, tw as usize);
                // Windows hands over the window's 1-pixel border drawn dark (on screen it's faint):
                // take the pixels just inside it instead, so the picture has no black outline.
                if !from_screen && tw > 4 && th > 4 {
                    let (wu, hu) = (tw as usize, th as usize);
                    for y in 0..hu {
                        for (dst, src) in [(0usize, 1usize), (wu - 1, wu - 2)] {
                            let (d, s) = ((y * wu + dst) * 4, (y * wu + src) * 4);
                            pixels.copy_within(s..s + 4, d);
                        }
                    }
                    for (dst, src) in [(0usize, 1usize), (hu - 1, hu - 2)] {
                        let (d, s) = (dst * wu * 4, src * wu * 4);
                        pixels.copy_within(s..s + wu * 4, d);
                    }
                }
                // Only the window's own picture can be a blank stand-in. What's copied off the
                // screen is what's there, however dark: a page in a pure-black dark mode (X)
                // was turned down every time, and the effect kept playing an old picture of
                // the window (another page) instead.
                if !blank {
                    result = Some(Snap { pixels, w: tw as u32, h: th as u32, taken: std::time::Instant::now(), inset, dark: is_dark(hwnd), no_border: !from_screen, shadow: true });
                }
            }
            if !old_small.is_invalid() { SelectObject(small_dc, old_small); }
            let _ = DeleteObject(small);
        }
        if !old_full.is_invalid() { SelectObject(full_dc, old_full); }
        if !full.is_invalid() { let _ = DeleteObject(full); }
        if !small_dc.is_invalid() { let _ = DeleteDC(small_dc); }
        let _ = DeleteDC(full_dc);
        ReleaseDC(HWND::default(), screen);
        result
    }
}

/// How big the window draws its own picture compared to its size on screen: below 1 for an
/// app that isn't aware of display scaling (Windows enlarges it on screen, not in its picture).
fn picture_scale(hwnd: HWND) -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
    unsafe {
        let wdpi = GetDpiForWindow(hwnd);
        let (mut mx, mut my) = (0u32, 0u32);
        let ok = GetDpiForMonitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut mx, &mut my).is_ok();
        if ok && wdpi > 0 && mx > 0 && wdpi < mx { wdpi as f32 / mx as f32 } else { 1.0 }
    }
}

fn edge(snap: &Snap) -> u32 {
    snap.w.max(snap.h)
}

fn fit_dimensions(w: u32, h: u32, limit: u32) -> (u32, u32) {
    let edge = w.max(h) as u64;
    if edge <= limit as u64 {
        return (w, h);
    }
    let scaled = |dimension: u32| ((dimension as u64 * limit as u64 + edge / 2) / edge).max(1) as u32;
    (scaled(w), scaled(h))
}

fn sample_row(source: &[u8], target: &mut [u8]) {
    let tw = target.len() / 4;
    let sw = source.len() / 4;
    for (x, pixel) in target.chunks_exact_mut(4).enumerate() {
        let from = x * sw / tw * 4;
        pixel.copy_from_slice(&source[from..from + 4]);
    }
}

fn resized(s: &Snap, limit: u32) -> Option<Snap> {
    if edge(s) <= limit {
        return None;
    }
    let (w, h) = fit_dimensions(s.w, s.h, limit);
    let stride = s.w as usize * 4;
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    for (y, target) in pixels.chunks_exact_mut(w as usize * 4).enumerate() {
        let from = y * s.h as usize / h as usize * stride;
        sample_row(&s.pixels[from..from + stride], target);
    }
    Some(Snap { pixels, w, h, taken: s.taken, inset: s.inset, dark: s.dark, no_border: s.no_border, shadow: s.shadow })
}

/// The invisible resize borders of a window that can't be asked (minimized): Windows' sizing
/// border plus padding on the left, right and bottom, none at the top.
pub fn guess_inset(hwnd: HWND) -> (i32, i32, i32, i32) {
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if style & WS_THICKFRAME.0 == 0 {
            return (0, 0, 0, 0);
        }
        let dpi = GetDpiForWindow(hwnd).max(96);
        let b = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (b, 0, b, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Needs an interactive foreground window"]
    fn press_copies_visible_pixels_without_caching_or_overlay() {
        use windows::core::w;
        unsafe {
            let target = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Title bar capture test"),
                WS_POPUP | WS_BORDER, 360, 290, 440, 260, None, None, None, None).unwrap();
            let _ = ShowWindow(target, SW_SHOW);
            crate::apps::activate(target);
            DwmFlush().unwrap();
            let visible = pressed_frame(target, HWND::default());
            let overlay = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("STATIC"), w!(""), WS_POPUP | WS_VISIBLE, 400, 300, 100, 100, None, None, None, None).unwrap();
            let obscured = pressed_frame(target, HWND::default());
            DestroyWindow(overlay).unwrap();
            let cached = animation_frame(target);
            DestroyWindow(target).unwrap();
            assert!(visible.is_some());
            assert!(obscured.is_none() && cached.is_none());
        }
    }

    #[test]
    #[ignore = "Requires an interactive Windows desktop"]
    fn backdrop_omits_the_live_dock_and_restores_capture() {
        use windows::core::w;
        use windows::Win32::System::Com::*;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let engine = crate::gfx::Engine::new().unwrap();
            let dock = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"), w!(""), WS_POPUP, 230, 230, 160, 90, None, None, None, None).unwrap();
            let gfx = crate::gfx::Gfx::new(&engine, dock).unwrap();
            let sprite = gfx.compositor.CreateSpriteVisual().unwrap();
            let color = windows::UI::Color { A: 255, R: 240, G: 40, B: 170 };
            sprite.SetBrush(&gfx.compositor.CreateColorBrushWithColor(color).unwrap()).unwrap();
            sprite.SetSize(crate::gfx::v2(160., 90.)).unwrap();
            gfx.root.Children().unwrap().InsertAtTop(&sprite).unwrap();
            let _ = ShowWindow(dock, SW_SHOWNOACTIVATE);
            let mut msg = MSG::default();
            for _ in 0..5 {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                DwmFlush().unwrap();
            }
            let area = RECT { left: 230, top: 230, right: 390, bottom: 320 };
            let center = |frame: Snap| frame.pixels[(45 * 160 + 80) * 4..][..3].to_vec();
            let before = center(grab(GetDesktopWindow(), Some(area)).unwrap());
            let behind = center(screen(area, dock).unwrap());
            DwmFlush().unwrap();
            let after = center(grab(GetDesktopWindow(), Some(area)).unwrap());
            DestroyWindow(dock).unwrap();
            assert_eq!(before, after);
            assert_ne!(before, behind);
        }
    }

    #[test]
    fn a_late_picture_never_replaces_a_later_one() {
        let first = Instant::now();
        let second = first + Duration::from_millis(20);
        assert!(newer(None, first) && newer(Some(first), second) && newer(Some(first), first));
        assert!(!newer(Some(second), first));
    }

    #[test]
    fn animations_never_enlarge_thumbnails_or_replay_old_frames() {
        let mut cache = FrameCache::default();
        cache.insert(1, 1, Arc::new(frame(1200, 600, 0)), true);
        assert_eq!(cache.preview(1, 1).unwrap().w, PREVIEW_EDGE);
        assert_eq!(cache.animation(1, 1).unwrap().w, 1200);
        cache.demote(1, 1);
        assert!(cache.animation(1, 1).is_none());
        let mut old = frame(800, 600, 0);
        old.taken -= Duration::from_secs(4);
        cache.insert(2, 1, Arc::new(old), true);
        assert!(cache.animation(2, 1).is_none());
        assert!(cache.preview(2, 1).is_some());
    }

    #[test]
    fn time_spent_minimized_does_not_age_the_minimize_picture() {
        let mut cache = FrameCache::default();
        let mut old = frame(800, 600, 0);
        old.taken -= Duration::from_secs(10);
        cache.insert(1, 1, Arc::new(old), true);
        assert!(cache.minimizing(1, 1).is_none());
        // Taken 10 seconds ago, but the window was minimized for 8 of them.
        cache.frames.get_mut(&1).unwrap().away = Duration::from_secs(8);
        assert!(cache.minimizing(1, 1).is_some() && cache.animation(1, 1).is_none());
        cache.frames.get_mut(&1).unwrap().away = Duration::from_secs(6);
        assert!(cache.minimizing(1, 1).is_none());
        // Minimized 9 seconds ago and still away; then back.
        let c = cache.frames.get_mut(&1).unwrap();
        (c.away, c.left) = (Duration::ZERO, Instant::now().checked_sub(Duration::from_secs(9)));
        assert!(cache.minimizing(1, 1).is_some());
        cache.back(1, 1);
        assert!(cache.minimizing(1, 1).is_some() && cache.frames[&1].left.is_none());
        cache.demote(1, 1);
        cache.frames.get_mut(&1).unwrap().full = false;
        assert!(cache.minimizing(1, 1).is_none());
    }

    #[test]
    fn a_minimized_window_keeps_its_last_look() {
        let mut cache = FrameCache::default();
        let mut old = frame(1920, 1080, 0);
        old.taken -= Duration::from_secs(60);
        cache.insert(1, 1, Arc::new(old), true);
        assert!(cache.last_look(1, 1).is_none(), "it's on the screen");
        cache.frames.get_mut(&1).unwrap().left = Instant::now().checked_sub(Duration::from_secs(59));
        cache.demote(1, 1);
        assert!(cache.minimizing(1, 1).is_none());
        assert_eq!(cache.last_look(1, 1).map(|(s, _)| s.w), Some(PREVIEW_EDGE));
        assert!(cache.last_look(1, 2).is_none());
        // It went 10 seconds after the picture: it may have looked different by then.
        cache.frames.get_mut(&1).unwrap().left = Instant::now().checked_sub(Duration::from_secs(50));
        assert!(cache.last_look(1, 1).is_none());
    }

    #[test]
    fn a_preview_is_enlarged_smoothly_to_the_size_of_a_new_picture() {
        let mut small = frame(16, 8, 0);
        for (i, p) in small.pixels.chunks_exact_mut(4).enumerate() {
            let v = if i % 16 < 8 { 0 } else { 200 };
            p.copy_from_slice(&[v, v, v, 255]);
        }
        let big = enlarged(&small, 32, 16).unwrap();
        assert_eq!((big.w, big.h, big.pixels.len()), (32, 16, 32 * 16 * 4));
        let row: Vec<u8> = big.pixels[5 * 32 * 4..][..32 * 4].chunks_exact(4).map(|p| { assert_eq!(p[3], 255); p[0] }).collect();
        assert!(row[..15].iter().all(|&v| v == 0) && row[17..].iter().all(|&v| v == 200));
        assert_eq!(row[15..17], [50, 150]);
        assert_eq!(enlarged(&small, 16, 8).unwrap().pixels, small.pixels);
        assert!(enlarged(&small, 32, 24).is_none() && enlarged(&small, 8, 4).is_none());
    }

    #[test]
    fn four_hd_frames_and_one_4k_frame_keep_one_bounded_animation_image() {
        let mut cache = FrameCache::default();
        for key in 1..=4 {
            cache.insert(key, 1, Arc::new(frame(1920, 1080, 10)), true);
        }
        cache.insert(5, 1, Arc::new(frame(3840, 2160, 11)), true);

        let newest = cache.get(5, 1).unwrap();
        assert_eq!((newest.w, newest.h), (1920, 1080));
        for key in 1..=4 {
            let thumb = cache.get(key, 1).unwrap();
            assert_eq!((thumb.w, thumb.h), (960, 540));
        }
        assert_eq!(cache.pixel_bytes(), 16_588_800);

        let thumb = cache.demote(5, 1).unwrap();
        assert_eq!((thumb.w, thumb.h), (960, 540));
        assert_eq!(cache.pixel_bytes(), 10_368_000);
    }

    #[test]
    fn cached_recovery_thumbnails_cannot_grow_past_the_byte_budget() {
        let mut cache = FrameCache::default();
        for key in 1..=20 {
            cache.insert(key, 1, Arc::new(frame(960, 960, 10)), false);
            assert!(cache.pixel_bytes() <= CACHE_PIXEL_BUDGET);
        }
        assert!(cache.get(1, 1).is_none());
        assert!(cache.get(20, 1).is_some());
        assert!(cache.get(20, 2).is_none());
    }

    #[test]
    fn recovery_image_downsamples_while_reading() {
        let mut source = Vec::new();
        for i in 0..32u8 {
            source.extend_from_slice(&[i, i, i, 255]);
        }
        let mut file = std::io::Cursor::new(source);
        let (pixels, w, h) = read_frame_pixels(&mut file, 8, 4, 4).unwrap();
        assert_eq!((w, h), (4, 2));
        let first_channels: Vec<_> = pixels.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(first_channels, [0, 2, 4, 6, 16, 18, 20, 22]);
    }

    #[test]
    fn disabling_capture_releases_live_frames_and_invalidates_unfinished_work() {
        let mut cache = FrameCache::default();
        let image = Arc::new(frame(640, 360, 7));
        let weak = Arc::downgrade(&image);
        cache.insert(1, 42, image, true);
        assert_eq!(cache.pixel_bytes(), 640 * 360 * 4);
        let mut queue = CaptureQueue::default();
        assert!(queue.begin(1, Purpose::Preview));
        assert!(queue.begin(2, Purpose::Foreground));
        let old = queue.generation;
        queue.ready.push_back((1, 42, Some(frame(100, 100, 7)), Instant::now()));
        queue.disable(&mut cache);
        assert!(weak.upgrade().is_none());
        assert!(queue.ready.is_empty());
        assert!(!queue.in_flight.contains_key(&1));
        // A stuck worker still counts against the limit, even after re-enabling.
        assert!(!queue.begin(2, Purpose::Preview));
        assert!(!queue.accept_completion(2, old));
        assert!(queue.begin(2, Purpose::Preview));
        assert!(queue.accept_completion(2, queue.generation));
    }

    fn frame(w: u32, h: u32, value: u8) -> Snap {
        Snap {
            pixels: vec![value; (w * h * 4) as usize],
            w,
            h,
            taken: std::time::Instant::now(),
            inset: (0, 0, 0, 0),
            dark: false,
            no_border: true,
            shadow: true,
        }
    }

    #[test]
    fn periodic_captures_write_once_and_minimize_updates_the_recovery_image() {
        let dir = std::env::temp_dir().join(format!("harbor-snapshot-checkpoint-{}", std::process::id()));
        let path = dir.join("1234.bin");
        let first = frame(1000, 20, 1);
        let newer = frame(1000, 20, 2);
        assert!(store_checkpoint(&dir, 0x1234, 71, &first, false).unwrap());
        let initial = std::fs::read(&path).unwrap();
        for _ in 0..20 {
            assert!(!store_checkpoint(&dir, 0x1234, 71, &first, false).unwrap());
            assert!(!store_checkpoint(&dir, 0x1234, 71, &newer, false).unwrap());
        }
        assert_eq!(std::fs::read(&path).unwrap(), initial);

        assert!(store_checkpoint(&dir, 0x1234, 71, &newer, true).unwrap());
        let sharp = std::fs::read(&path).unwrap();
        assert_eq!(sharp.len(), 16 + newer.pixels.len());
        assert_eq!(&sharp[16..], &newer.pixels);
        assert!(!store_checkpoint(&dir, 0x1234, 71, &newer, true).unwrap());
        assert!(!store_checkpoint(&dir, 0x1234, 71, &first, false).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), sharp);

        let mut latest = newer;
        *latest.pixels.last_mut().unwrap() = 3;
        assert!(store_checkpoint(&dir, 0x1234, 71, &latest, true).unwrap());
        let sharp = std::fs::read(&path).unwrap();
        assert_eq!(&sharp[16..], &latest.pixels);

        // A fresh process can reuse the checkpoint, including the full-size frame.
        assert!(!store_checkpoint(&dir, 0x1234, 71, &first, false).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), sharp);
        std::fs::remove_file(&path).unwrap();
        assert!(store_checkpoint(&dir, 0x1234, 71, &first, false).unwrap());
        // A window with a different owner needs its own checkpoint.
        assert!(store_checkpoint(&dir, 0x1234, 72, &latest, false).unwrap());
        assert_eq!(&std::fs::read(&path).unwrap()[4..8], &72u32.to_le_bytes());
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_very_dark_window_is_not_a_blank_picture() {
        let (w, h) = (100usize, 90usize);
        let picture = |color: &dyn Fn(usize, usize) -> u8| -> Vec<u8> {
            (0..w * h).flat_map(|i| { let c = color(i % w, i / w); [c, c, c, 255] }).collect()
        };
        assert!(is_blank(&picture(&|_, _| 0), w));
        // Only the title bar, a border and a scroll bar drawn.
        assert!(is_blank(&picture(&|x, y| if y < 6 || x == 0 || x > 96 || y == h - 1 { 60 } else { 0 }), w));
        // Nearly black all over, little on it.
        assert!(!is_blank(&picture(&|x, y| if x < 9 && y % 9 == 0 { 200 } else { 7 }), w));
        // A pure black page with lines of text.
        assert!(!is_blank(&picture(&|x, y| if (20..40).contains(&x) && y % 4 < 2 { 200 } else { 0 }), w));
        assert!(!is_blank(&picture(&|_, _| 255), w));
    }

    #[test]
    fn minimize_collects_only_its_completed_press() {
        let mut q = CaptureQueue::default();
        assert!(q.begin(1, Purpose::Preview));
        assert!(q.begin(2, Purpose::PreMinimize(7)));
        assert!(q.take_press(2).is_none());
        for h in [1, 2] {
            q.ready.push_back((h, h as u32, Some(frame(16, 12, 100)), Instant::now()));
        }
        assert!(q.take_press(1).is_none());
        assert_eq!(q.take_press(2).unwrap().0, 2);
        assert!(q.take_press(2).is_none());
        assert!(q.in_flight.contains_key(&1) && !q.in_flight.contains_key(&2));
        assert_eq!(q.ready.len(), 1);
        assert_eq!(q.ready[0].0, 1);
    }

    #[test]
    fn capture_queue_deduplicates_targets_and_bounds_worker_count() {
        let mut queue = CaptureQueue::default();
        assert!(queue.begin(1, Purpose::Preview));
        assert!(!queue.begin(1, Purpose::PreMinimize(1)));
        assert!(queue.in_flight[&1].0 == Purpose::PreMinimize(1));
        assert!(!queue.begin(1, Purpose::PreMinimize(2)));
        assert!(!queue.begin(1, Purpose::Foreground));
        assert!(queue.in_flight[&1].0 == Purpose::PreMinimize(2));
        assert!(queue.begin(2, Purpose::Foreground));
        assert!(queue.begin(3, Purpose::Foreground));
        assert!(queue.begin(4, Purpose::Foreground));
        assert!(!queue.begin(5, Purpose::Foreground));
        queue.in_flight.remove(&1);
        assert!(queue.begin(5, Purpose::Foreground));
    }

    #[test]
    fn cache_dimensions_are_bounded_before_allocating_image_bytes() {
        assert_eq!(cache_pixel_bytes(1920, 1080), Some(8_294_400));
        assert_eq!(cache_pixel_bytes(1, 0), None);
        assert_eq!(cache_pixel_bytes(3840, 3841), None);
    }

    #[test]
    fn pruning_keeps_this_runs_staged_snapshot_and_removes_leftovers() {
        let dir = std::env::temp_dir().join(format!("harbor-snapshot-stage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ours = dir.join(format!("1234.{}.tmp", std::process::id()));
        let crashed = dir.join(format!("1234.{}.tmp", std::process::id().wrapping_add(1)));
        let legacy = dir.join("1234.tmp");
        for f in [&ours, &crashed, &legacy] {
            std::fs::write(f, b"staged image").unwrap();
        }
        prune_disk(&dir);
        let kept = [ours.exists(), crashed.exists(), legacy.exists()];
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(kept, [true, false, false]);
    }

    #[test]
    fn only_an_untouched_capture_may_replace_the_sharp_recovery_image() {
        let mut cache = FrameCache::default();
        cache.insert(1, 1, Arc::new(frame(1920, 1080, 10)), true);
        assert!(cache.get_full(1, 1).unwrap().1);
        // Another window's capture shrinks this one to a thumbnail.
        cache.insert(2, 1, Arc::new(frame(1920, 1080, 11)), true);
        let (thumb, full) = cache.get_full(1, 1).unwrap();
        assert_eq!((thumb.w, full), (960, false));
        assert!(cache.get_full(2, 1).unwrap().1);
        // A small window's picture is already thumbnail-sized: shrinking leaves it full.
        cache.insert(3, 1, Arc::new(frame(800, 600, 12)), true);
        cache.demote(3, 1);
        assert!(cache.get_full(3, 1).unwrap().1);
        // A picture read back from disk is never written back over it.
        cache.insert(4, 1, Arc::new(frame(800, 600, 13)), false);
        assert!(!cache.get_full(4, 1).unwrap().1);
    }

    #[test]
    fn a_stalled_capture_stops_taking_up_a_shared_slot() {
        let mut queue = CaptureQueue::default();
        let long_ago = Instant::now().checked_sub(CAPTURE_STALL * 2).unwrap();
        queue.in_flight.insert(1, (Purpose::Foreground, long_ago));
        queue.in_flight.insert(2, (Purpose::Foreground, long_ago));
        for key in 3..3 + CAPTURE_LIMIT as isize {
            assert!(queue.begin(key, Purpose::Foreground));
        }
        assert!(!queue.begin(99, Purpose::Foreground));
        // The stalled window still gets no second worker.
        assert!(!queue.begin(1, Purpose::Foreground));
    }

    #[test]
    fn a_preview_leaves_a_retained_sharp_frame_sharp() {
        let mut cache = FrameCache::default();
        cache.insert(1, 1, Arc::new(frame(1920, 1080, 10)), true);
        let thumb = cache.preview(1, 1).unwrap();
        assert_eq!((thumb.w, thumb.h), (960, 540));
        let (kept, full) = cache.get_full(1, 1).unwrap();
        assert_eq!((kept.w, full), (1920, true));
        // Once demoted (saved on minimize), the preview is the cached thumbnail itself.
        cache.demote(1, 1);
        assert_eq!(cache.preview(1, 1).unwrap().w, 960);
        assert_eq!(cache.pixel_bytes(), 960 * 540 * 4);
    }

    #[test]
    fn preview_seeds_leave_room_for_the_sharp_minimize_save() {
        let frame = 1920 * 1080 * 4;
        // Seeds stop at their share of the queue and at the pixel budget.
        assert!(writer_admits(false, SEED_JOBS - 1, 0, frame));
        assert!(!writer_admits(false, SEED_JOBS, 0, frame));
        assert!(!writer_admits(false, 0, WRITER_PIXEL_BUDGET, frame));
        // A sharp save still fits with the seeds' share full and the budget used up...
        assert!(SEED_JOBS + 2 <= WRITER_QUEUE);
        assert!(writer_admits(true, SEED_JOBS, WRITER_PIXEL_BUDGET, 1920 * 1920 * 4));
        // ...but the writer's memory stays bounded.
        assert!(!writer_admits(true, 0, WRITER_PIXEL_BUDGET + FULL_EXTRA_PIXELS, frame));
    }

    #[test]
    fn a_staging_file_left_by_a_crashed_run_does_not_block_saves() {
        let dir = std::env::temp_dir().join(format!("harbor-snapshot-leftover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let leftover = dir.join(format!("abc.{}.tmp", std::process::id()));
        std::fs::write(&leftover, b"half-written").unwrap();
        let written = store_checkpoint(&dir, 0xabc, 7, &frame(100, 80, 5), true);
        let saved = std::fs::read(dir.join("abc.bin"));
        let leftover_gone = !leftover.exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(written.unwrap());
        assert_eq!(saved.unwrap().len(), 16 + 100 * 80 * 4);
        assert!(leftover_gone);
    }

    #[test]
    fn stalled_captures_cannot_pile_up_past_the_thread_cap() {
        let mut queue = CaptureQueue::default();
        let long_ago = Instant::now().checked_sub(CAPTURE_STALL * 2).unwrap();
        for key in 1..=CAPTURE_THREADS as isize {
            queue.in_flight.insert(key, (Purpose::Foreground, long_ago));
        }
        assert!(!queue.begin(99, Purpose::PreMinimize(1)));
        queue.in_flight.remove(&1);
        assert!(queue.begin(99, Purpose::PreMinimize(1)));
    }
}
