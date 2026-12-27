//! Online updates. The installed copy asks GitHub for the latest release when it starts and every
//! few hours, downloads a newer HarborDock.exe in the background, checks it against the SHA-256
//! GitHub lists, a required Minisign signature, and its file version (plus any pinned
//! Authenticode publisher), then switches when nobody is using the PC (a few minutes without
//! mouse or keyboard, and nothing full-screen), or else the next time Not Another Dock starts.
//!
//! The switch is the installer's own update: the downloaded program is started with `--update`,
//! asks the running dock to quit, puts itself in its place and starts it (see `install`).

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Posted to the controller when what's known about updates changed (Settings shows it).
pub const WM_APP_UPDATE: u32 = WM_APP + 27;

const FEED: &str = "https://api.github.com/repos/Sagitit/notanotherdock/releases/latest";
const ASSETS: [&str; 2] = ["NotAnotherDock.exe", "HarborDock.exe"];
/// How often to ask, and how long nobody must have used the PC before switching.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(60);
const IDLE_BEFORE_SWITCH_MS: u32 = 3 * 60 * 1000;
const MAX_SIGNATURE: usize = 1024;
const UPDATE_KEY: &str = include_str!("../packaging/signing/update.pub");
const MAX_DOWNLOAD: usize = 64 * 1024 * 1024;

fn publisher_pin() -> std::result::Result<Option<[u8; 32]>, &'static str> {
    signing_config(option_env!("DOCK_UPDATE_SIGNER_SHA256"))
}

fn signing_config(value: Option<&str>) -> std::result::Result<Option<[u8; 32]>, &'static str> {
    value.map(|s| parse_sha256(s).ok_or("invalid publisher fingerprint")).transpose()
}

#[test]
fn bad_signer_is_never_unsigned() {
    assert_eq!(signing_config(None), Ok(None));
    for v in ["", "bad", &"g".repeat(64)] { assert!(signing_config(Some(v)).is_err()); }
    assert_eq!(signing_config(Some(&"ab".repeat(32))), Ok(Some([0xab;32])));
}

pub(crate) fn parse_sha256(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let mut hash = [0; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(hash)
}

#[derive(Clone, PartialEq, Debug)]
enum Status {
    NotChecked,
    Checking,
    UpToDate,
    /// Newer version out, but this copy isn't installed (it can't update itself).
    Available(String),
    Downloading(String),
    /// Downloaded and checked: switches over when the PC is idle.
    Ready(String),
    Failed(String),
}

struct State {
    status: Status,
    busy: bool,
    last_check: Option<Instant>,
    started: Instant,
    last_switch_try: Option<Instant>,
    ctl: isize,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.lock().ok()?.as_mut().map(f)
}

/// Where downloads wait: %LOCALAPPDATA%\HarborDock\update.
fn update_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("HarborDock").join("update"))
}

/// The downloaded program waiting to be switched to, and its version.
fn ready_file() -> Option<PathBuf> {
    update_dir().map(|d| d.join("ready.txt"))
}

/// The last version an update switched to (so a release whose program reports an older version
/// than its tag can't make it update over and over).
fn applied_file() -> Option<PathBuf> {
    update_dir().map(|d| d.join("applied.txt"))
}

/// The last version that couldn't be put in: its version, when (seconds since 1970) and how many
/// times. It's left alone for a while, or the dock would download it and restart over and over.
fn failed_file() -> Option<PathBuf> {
    update_dir().map(|d| d.join("failed.txt"))
}

type Failure = ((u32, u32, u32), u64, u32);

fn parse_failure(text: &str) -> Option<Failure> {
    let mut lines = text.lines();
    Some((parse_version(lines.next()?)?, lines.next()?.trim().parse().ok()?, lines.next()?.trim().parse().ok()?))
}

fn last_failure() -> Option<Failure> {
    parse_failure(&std::fs::read_to_string(failed_file()?).ok()?)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether `v` failed too recently to try again: a day after the first time, up to a week.
fn resting(failure: Option<Failure>, v: (u32, u32, u32), now: u64) -> bool {
    const DAY: u64 = 24 * 60 * 60;
    failure.is_some_and(|(failed, at, times)| {
        let wait = DAY * (1u64 << times.saturating_sub(1).min(3)).min(7);
        // (A time still to come: the PC's clock was wrong then.)
        failed == v && now >= at && now - at < wait
    })
}

fn note_failure(v: (u32, u32, u32)) {
    let times = last_failure().filter(|f| f.0 == v).map_or(1, |f| f.2.saturating_add(1));
    if let Some(f) = failed_file() {
        let _ = std::fs::write(f, format!("{}\n{}\n{times}", show(v), now_secs()));
    }
}

pub fn version() -> (u32, u32, u32) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

/// "v1.2.3" or "1.2.3" (anything after a '-' or '+' is ignored).
fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let core = tag.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u32>().ok());
    let v = (parts.next()??, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0));
    Some(v)
}

fn show(v: (u32, u32, u32)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Starts keeping track (the controller window gets WM_APP_UPDATE when something changes).
pub fn init(ctl: HWND) {
    if let Ok(mut s) = STATE.lock() {
        *s = Some(State { status: Status::NotChecked, busy: false, last_check: None, started: Instant::now(), last_switch_try: None, ctl: ctl.0 as isize });
    }
    // A download that was made but not switched to yet (the dock restarted meanwhile).
    if let Some(v) = pending() {
        with(|s| s.status = Status::Ready(show(v)));
    }
}

fn auto_on() -> bool {
    crate::config::Config::load().0.behavior.auto_update
}

/// What Settings says about updates.
pub fn status_text() -> String {
    let status = with(|s| s.status.clone()).unwrap_or(Status::NotChecked);
    let me = show(version());
    match status {
        Status::NotChecked if !crate::install::is_installed_copy() => crate::lang::tf("Version {me}. Updates install by themselves once you install the dock", &[&(me)]),
        Status::NotChecked => crate::lang::tf("Version {me}", &[&(me)]),
        Status::Checking => crate::lang::t("Checking\u{2026}").into(),
        Status::UpToDate => crate::lang::tf("Version {me} is the latest", &[&(me)]),
        Status::Available(v) => crate::lang::tf("Version {v} is out. Download it from GitHub and install it to get it", &[&(v)]),
        Status::Downloading(v) => crate::lang::tf("Downloading version {v}\u{2026}", &[&(v)]),
        Status::Ready(v) => crate::lang::tf("Version {v} is ready. It goes in when you're away from the PC, or the next time Not Another Dock starts", &[&(v)]),
        Status::Failed(why) => crate::lang::tf("Couldn't update: {why}. It tries again later", &[&(why)]),
    }
}

/// Asks GitHub now ("Check now" in Settings).
pub fn check_now() {
    start_check(true);
}

/// Every minute or so (from the controller): ask GitHub when it's time, and switch to a
/// downloaded update when nobody is using the PC.
pub fn tick() {
    let installed = crate::install::is_installed_copy();
    if !installed || !auto_on() {
        return;
    }
    let due = with(|s| {
        !s.busy
            && match s.last_check {
                None => s.started.elapsed() >= if testing() { Duration::from_secs(2) } else { FIRST_CHECK_AFTER },
                Some(t) => t.elapsed() >= CHECK_EVERY,
            }
    })
    .unwrap_or(false);
    if due {
        start_check(false);
    }
    if matches!(with(|s| s.status.clone()), Some(Status::Ready(_))) && idle_ms() >= if testing() { 0 } else { IDLE_BEFORE_SWITCH_MS } && !fullscreen() {
        let tried_lately = with(|s| s.last_switch_try.is_some_and(|t| t.elapsed() < Duration::from_secs(10 * 60))).unwrap_or(true);
        if !tried_lately {
            with(|s| s.last_switch_try = Some(Instant::now()));
            switch_now();
        }
    }
}

fn idle_ms() -> u32 {
    let mut lii = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut lii).as_bool() {
            return 0;
        }
        GetTickCount().wrapping_sub(lii.dwTime)
    }
}

/// Something full-screen in front (a film, a game, a presentation): don't switch now.
fn fullscreen() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        // A maximized window (an app with its own title bar, say) isn't a film or a game.
        if IsZoomed(fg).as_bool() {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut mi).as_bool() && crate::apps::foreground_is_fullscreen(mi.rcMonitor)
    }
}

fn set_status(status: Status) {
    let ctl = with(|s| {
        s.status = status;
        s.ctl
    });
    if let Some(ctl) = ctl {
        unsafe {
            let _ = PostMessageW(HWND(ctl as *mut _), WM_APP_UPDATE, WPARAM(0), LPARAM(0));
        }
    }
}

/// `asked`: the user wants it now, so a version that failed lately is tried again too.
fn start_check(asked: bool) {
    let go = with(|s| {
        if s.busy {
            return false;
        }
        s.busy = true;
        s.last_check = Some(Instant::now());
        true
    })
    .unwrap_or(false);
    if !go {
        return;
    }
    let before = with(|s| s.status.clone()).unwrap_or(Status::NotChecked);
    if !matches!(before, Status::Ready(_)) {
        set_status(Status::Checking);
    }
    let activity = crate::diagnostics::begin_activity(crate::diagnostics::Operation::Updater);
    std::thread::spawn(move || {
        let result = check_and_download(activity.as_ref(), asked);
        crate::diagnostics::finish_activity(activity, crate::diagnostics::Outcome::result(result.is_ok()));
        match result {
            Ok(s) => {
                if s == Status::UpToDate {
                    crate::health::log("update: checked, up to date");
                }
                set_status(s)
            }
            Err(e) => {
                crate::health::log(&format!("update: {e}"));
                // A download that's ready stays ready.
                if matches!(before, Status::Ready(_)) {
                    set_status(before);
                } else {
                    set_status(Status::Failed(e));
                }
            }
        }
        with(|s| s.busy = false);
    });
}

/// Test builds only (feature "update-test", HARBOR_UPDATE_TEST=1): ask soon, switch without waiting.
fn testing() -> bool {
    cfg!(feature = "update-test") && std::env::var("HARBOR_UPDATE_TEST").is_ok_and(|v| v == "1")
}

/// How often the controller calls `tick`.
pub fn tick_every_ms() -> u32 {
    if testing() { 3000 } else { 60_000 }
}

/// The feed to ask (HARBOR_UPDATE_FEED, in test builds only: a pretend release).
fn feed() -> String {
    if cfg!(feature = "update-test") {
        if let Some(f) = std::env::var("HARBOR_UPDATE_FEED").ok().filter(|f| !f.is_empty()) {
            return f;
        }
    }
    FEED.to_string()
}

fn check_and_download(activity: Option<&crate::diagnostics::Activity>, asked: bool) -> std::result::Result<Status, String> {
    use crate::diagnostics::{self, NetworkStep, StepIssue};
    let manifest = |message: &str| {
        diagnostics::step_issue(activity, StepIssue::UpdateManifest);
        message.to_string()
    };
    let storage = |error: std::io::Error| {
        diagnostics::step_issue(activity, StepIssue::UpdateStorage);
        error.to_string()
    };
    let unavailable_storage = || {
        diagnostics::step_issue(activity, StepIssue::UpdateStorage);
        crate::lang::t("no place to keep the download").to_string()
    };
    let body = crate::net::get_tracked(&feed(), 1024 * 1024, "application/vnd.github+json", activity, NetworkStep::UpdateFeed)?;
    let release: serde_json::Value = serde_json::from_slice(&body).map_err(|_| manifest("GitHub's answer didn't make sense"))?;
    let tag = release["tag_name"].as_str().ok_or_else(|| manifest(crate::lang::t("no version in GitHub's answer")))?;
    let latest = parse_version(tag).ok_or_else(|| manifest(crate::lang::t("no version in GitHub's answer")))?;
    if latest <= version() {
        clear_downloads();
        return Ok(Status::UpToDate);
    }
    let v = show(latest);
    if !crate::install::is_installed_copy() {
        return Ok(Status::Available(v));
    }
    // Optional Authenticode pin is additional to the mandatory Minisign key.
    let pin = publisher_pin()?;
    if applied_version() == Some(latest) {
        // Switched to this release before, yet it still says it's older: don't go round again.
        crate::health::log(&format!("update: version {v} was already put in; not again"));
        return Ok(Status::UpToDate);
    }
    if !asked && resting(last_failure(), latest, now_secs()) {
        crate::health::log(&format!("update: version {v} couldn't be put in lately; waiting before the next try"));
        return Ok(Status::Failed(crate::lang::tf("version {v} didn't start on this PC", &[&(v)])));
    }
    if pending() == Some(latest) {
        return Ok(Status::Ready(v));
    }
    let asset = release["assets"]
        .as_array()
        .and_then(|assets| ASSETS.iter().find_map(|name| {
            assets.iter().find(|asset| asset["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
        }))
        .ok_or_else(|| manifest(crate::lang::t("the release has no Not Another Dock installer")))?;
    let url = asset["browser_download_url"].as_str().ok_or_else(|| manifest(crate::lang::t("the release has no download link")))?;
    // GitHub lists each file's SHA-256: the download must match it exactly.
    let want = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).and_then(parse_sha256).ok_or_else(|| manifest(crate::lang::t("the release lists no valid checksum")))?;
    let signature_url = signature_url(&release, asset).ok_or_else(|| {
        diagnostics::step_issue(activity, StepIssue::UpdateVerification);
        crate::lang::t("missing or ambiguous Minisign update signature").to_string()
    })?;
    let signature = crate::net::get_tracked(signature_url, MAX_SIGNATURE, "application/octet-stream", activity, NetworkStep::UpdateInstaller)?;
    let signature = std::str::from_utf8(&signature).map_err(|_| manifest(crate::lang::t("invalid update signature encoding")))?;
    set_status(Status::Downloading(v.clone()));
    crate::health::log(&format!("update: downloading version {v}"));
    let dir = update_dir().ok_or_else(unavailable_storage)?;
    std::fs::create_dir_all(&dir).map_err(storage)?;
    let file = dir.join(format!("HarborDock-{v}.exe"));
    let (part, mut staging) = create_staging_file(&dir, &v).map_err(storage)?;
    let downloaded = crate::net::get_into_tracked(url, MAX_DOWNLOAD, "application/octet-stream", &mut staging, activity, NetworkStep::UpdateInstaller);
    drop(staging);
    let staged = downloaded.and_then(|_| {
        if verified_update(&part, latest, want, signature, pin, false).is_none() {
            diagnostics::step_issue(activity, StepIssue::UpdateVerification);
            return Err(crate::lang::t("the installer failed signature, checksum or version verification").into());
        }
        std::fs::rename(&part, &file).map_err(storage)
    });
    if let Err(error) = staged {
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    let ready = ready_file().ok_or_else(unavailable_storage)?;
    crate::config::write_atomic(&ready, &format!("{v}\n{}\n{signature}", hex_sha256(want)), true).map_err(storage)?;
    crate::health::log(&format!("update: version {v} downloaded and checked"));
    Ok(Status::Ready(v))
}

fn create_staging_file(dir: &Path, version: &str) -> std::io::Result<(PathBuf, File)> {
    // A killed download can leave its file behind, so give each attempt its own path.
    let id = unsafe { windows::Win32::System::Com::CoCreateGuid() }.map_err(std::io::Error::other)?;
    let part = dir.join(format!("HarborDock-{version}-{id:?}.part.exe"));
    let file = OpenOptions::new().write(true).create_new(true).open(&part)?;
    Ok((part, file))
}

/// A downloaded update newer than this copy, still matching its checksum.
fn pending() -> Option<(u32, u32, u32)> {
    pending_file().map(|(v, _, _)| v)
}

fn pending_file() -> Option<((u32, u32, u32), PathBuf, File)> {
    let pin = publisher_pin().ok()?;
    let mut text = String::new();
    File::open(ready_file()?).ok()?.take((MAX_SIGNATURE + 256) as u64).read_to_string(&mut text).ok()?;
    let (v, want, signature) = parse_ready(&text)?;
    if v <= version() {
        return None;
    }
    let file = update_dir()?.join(format!("HarborDock-{}.exe", show(v)));
    let checked = verified_update(&file, v, want, signature, pin, true)?;
    Some((v, file, checked))
}

fn applied_version() -> Option<(u32, u32, u32)> {
    parse_version(std::fs::read_to_string(applied_file()?).ok()?.trim())
}

/// Removes everything updates kept (uninstalling).
pub fn forget() {
    if let Some(dir) = update_dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Removes downloads (keeps the note of what was put in last).
fn clear_downloads() {
    let Some(dir) = update_dir() else { return };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if (name.starts_with("harbordock-") && (name.ends_with(".exe") || name.ends_with(".part"))) || name == "ready.txt" {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Starts the downloaded program to put itself in place (it quits this one). False if there's
/// nothing to switch to.
fn switch_now() -> bool {
    let Some((v, file, locked)) = pending_file() else {
        set_status(Status::NotChecked);
        return false;
    };
    start_verified_update(v, &file, locked)
}

fn start_verified_update(v: (u32, u32, u32), file: &Path, locked: File) -> bool {
    crate::health::log(&format!("update: switching to version {}", show(v)));
    let started = std::process::Command::new(file).arg("--update").spawn().is_ok();
    drop(locked);
    started
}

/// At start, for the installed copy: a downloaded update is waiting, so put it in instead of
/// starting this one. True if it was started (this copy should end).
pub fn switch_at_start() -> bool {
    if !auto_on() {
        return false;
    }
    if let Some((v, file, locked)) = pending_file() {
        return start_verified_update(v, &file, locked);
    }
    clear_downloads();
    false
}

pub const WM_APP_READY: u32 = WM_APP + 117;

#[derive(Debug, PartialEq)]
enum Relaunch { Ready, Exited, Unconfirmed }

fn launch_and_wait(target: &Path) -> Relaunch {
    let Ok(mut child) = std::process::Command::new(target).arg("--skip-update").spawn() else {
        return Relaunch::Exited;
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(Some(_)) = child.try_wait() { return Relaunch::Exited; }
        unsafe {
            if let Ok(hwnd) = FindWindowW(w!("HarborDockController"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let mut ready = 0;
                if pid == child.id() && SendMessageTimeoutW(hwnd, WM_APP_READY, WPARAM(0),
                    LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut ready)).0 != 0 && ready == 1 {
                    return Relaunch::Ready;
                }
            }
        }
        if Instant::now() >= deadline { return Relaunch::Unconfirmed; }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn confirm_swap(target:&Path, backup:&Path, mut start:impl FnMut(&Path)->Relaunch) -> std::io::Result<()> {
    match start(target) {
        Relaunch::Ready => {
            let _ = std::fs::remove_file(backup);
            Ok(())
        }
        Relaunch::Unconfirmed => Err(std::io::Error::other("Replacement still running without readiness. Previous executable retained.")),
        Relaunch::Exited => {
            // Windows can keep the image mapped briefly after process exit.
            for attempt in 0..=20 {
                match std::fs::rename(backup, target) {
                    Ok(()) => break,
                    Err(e) if attempt == 20 => return Err(e),
                    Err(_) => std::thread::sleep(Duration::from_millis(250)),
                }
            }
            let message = if start(target) == Relaunch::Ready {
                "Replacement exited. Restored previous dock."
            } else { "Previous executable restored but startup unconfirmed." };
            Err(std::io::Error::other(message))
        }
    }
}

pub fn run_update(me: &Path, target: &Path) {
    let release = show(version());
    let result = match crate::install::install_quietly(me,target) {
        Ok(backup) => confirm_swap(target,&backup,launch_and_wait),
        Err(e) => {
            if target.is_file() && unsafe { FindWindowW(w!("HarborDockController"),None) }.is_err() {
                let _ = launch_and_wait(target);
            }
            Err(e)
        }
    };
    // A failed package must not immediately trigger another switch.
    if let Some(f) = ready_file() { let _ = std::fs::remove_file(f); }
    match result {
        Ok(()) => {
            if let Some(f) = applied_file() { let _ = std::fs::write(f, release); }
            if let Some(f) = failed_file() { let _ = std::fs::remove_file(f); }
            crate::install::clear_leftovers(target);
        }
        Err(e) => {
            note_failure(version());
            crate::health::log(&format!("update: {e}"));
        }
    }
}

#[test]
fn update_relaunch_recovery_uses_only_temporary_files() {
    let dir=std::env::temp_dir().join(format!("hd-rollback-{}",std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let target=dir.join("replacement");
    let previous=dir.join("previous");
    std::fs::write(&target,"new").unwrap();
    std::fs::write(&previous,"old").unwrap();
    assert!(confirm_swap(&target,&previous, |_| Relaunch::Unconfirmed).is_err());
    assert!(previous.exists());
    let mut calls=0;
    let result=confirm_swap(&target,&previous, |path| {
        calls+=1;
        if calls==1 {Relaunch::Exited} else {
            assert_eq!(std::fs::read_to_string(path).unwrap(),"old");
            Relaunch::Ready
        }
    });
    assert!(result.is_err());
    assert_eq!(calls,2);
    std::fs::write(&previous,"old").unwrap();
    confirm_swap(&target,&previous, |_| Relaunch::Ready).unwrap();
    assert!(!previous.exists());
    std::fs::remove_file(target).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn signature_url<'a>(release: &'a serde_json::Value, installer: &serde_json::Value) -> Option<&'a str> {
    let expected = format!("{}.minisig", installer["name"].as_str()?);
    let mut matches = release["assets"].as_array()?.iter()
        .filter(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&expected)));
    let url = matches.next()?["browser_download_url"].as_str()?;
    matches.next().is_none().then_some(url)
}

fn parse_ready(text: &str) -> Option<((u32, u32, u32), [u8; 32], &str)> {
    let mut fields = text.splitn(3, '\n');
    let v = parse_version(fields.next()?)?;
    let digest = parse_sha256(fields.next()?)?;
    let signature = fields.next()?;
    if signature.is_empty() || signature.len() > MAX_SIGNATURE { return None; }
    Some((v, digest, signature))
}

fn verify_minisign(mut input: impl Read, signature: &str) -> Option<()> {
    if signature.len() > MAX_SIGNATURE || signature.lines().count() != 4 { return None; }
    let key = minisign_verify::PublicKey::decode(UPDATE_KEY).ok()?;
    let signature = minisign_verify::Signature::decode(signature).ok()?;
    if signature.trusted_comment() != "Not Another Dock Windows update" { return None; }
    let mut verifier = key.verify_stream(&signature).ok()?;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let n = input.read(&mut buffer).ok()?;
        if n == 0 { break; }
        verifier.update(&buffer[..n]);
    }
    verifier.finalize().ok()
}

fn verified_update(path: &Path, version: (u32, u32, u32), checksum: [u8; 32], signature: &str, pin: Option<[u8; 32]>, cached_only: bool) -> Option<File> {
    // Hold this handle through process creation so the verified executable cannot be replaced.
    let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size == 0 || size > MAX_DOWNLOAD as u64 || sha256(&mut file)? != checksum {
        return None;
    }
    file.rewind().ok()?;
    verify_minisign(&mut file, signature)?;
    file.rewind().ok()?;
    let path = HSTRING::from(path.as_os_str());
    let handle = HANDLE(file.as_raw_handle());
    let signed = pin.is_none_or(|pin| signed_by(&path, handle, pin, cached_only));
    (signed && file_version(&path) == Some(version)).then_some(file)
}

fn file_version(path: &HSTRING) -> Option<(u32, u32, u32)> {
    unsafe {
        let size = GetFileVersionInfoSizeW(path, None);
        if size == 0 || size > 1024 * 1024 { return None; }
        let mut bytes = vec![0u8; size as usize];
        GetFileVersionInfoW(path, 0, size, bytes.as_mut_ptr().cast()).ok()?;
        let mut value = std::ptr::null_mut();
        let mut len = 0;
        if !VerQueryValueW(bytes.as_ptr().cast(), w!("\\"), &mut value, &mut len).as_bool()
            || value.is_null() || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = value.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        (info.dwSignature == 0xFEEF04BD).then_some((info.dwFileVersionMS >> 16, info.dwFileVersionMS & 0xffff, info.dwFileVersionLS >> 16))
    }
}

fn signed_by(path: &HSTRING, handle: HANDLE, pin: [u8; 32], cached_only: bool) -> bool {
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        hFile: handle,
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: if cached_only { WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | WTD_CACHE_ONLY_URL_RETRIEVAL } else { WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT },
        ..Default::default()
    };
    let mut policy = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    unsafe {
        let trusted = WinVerifyTrustEx(HWND::default(), &mut policy, &mut data) == 0;
        let mut actual = [0u8; 32];
        let mut len = actual.len() as u32;
        let matches = trusted && {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            !provider.is_null() && WTHelperGetProvSignerFromChain(provider, 0, false, 0).as_ref()
                .filter(|signer| signer.csCertChain != 0)
                .and_then(|signer| signer.pasCertChain.as_ref())
                .is_some_and(|leaf| !leaf.pCert.is_null()
                    && CertGetCertificateContextProperty(leaf.pCert, CERT_SHA256_HASH_PROP_ID, Some(actual.as_mut_ptr().cast()), &mut len).is_ok()
                    && len == 32 && actual == pin)
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrustEx(HWND::default(), &mut policy, &mut data);
        matches
    }
}

pub(crate) fn sha256(mut data: impl Read) -> Option<[u8; 32]> {
    struct Hash(BCRYPT_HASH_HANDLE);
    impl Drop for Hash {
        fn drop(&mut self) { unsafe { let _ = BCryptDestroyHash(self.0); } }
    }
    let mut handle = BCRYPT_HASH_HANDLE::default();
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }.ok().ok()?;
    let hash = Hash(handle);
    let mut buffer = [0u8; 16 * 1024];
    loop {
        let n = data.read(&mut buffer).ok()?;
        if n == 0 { break; }
        unsafe { BCryptHashData(hash.0, &buffer[..n], 0) }.ok().ok()?;
    }
    let mut digest = [0u8; 32];
    unsafe { BCryptFinishHash(hash.0, &mut digest, 0) }.ok().ok()?;
    Some(digest)
}

fn hex_sha256(hash: [u8; 32]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_require_one_matching_signature_and_signed_ready_metadata() {
        use serde_json::json;
        let exe = json!({"name":"NotAnotherDock.exe"});
        let sig = json!({"name":"NotAnotherDock.exe.minisig", "browser_download_url":"https://example.org/sig"});
        assert!(signature_url(&json!({"assets":[exe]}), &exe).is_none());
        assert!(signature_url(&json!({"assets":[sig, sig]}), &exe).is_none());
        assert_eq!(signature_url(&json!({"assets":[exe, sig]}), &exe), Some("https://example.org/sig"));
        let old = format!("1.4.7\n{}\n", "00".repeat(32));
        assert!(parse_ready(&old).is_none());
        assert!(parse_ready(&(old + &"X".repeat(MAX_SIGNATURE + 1))).is_none());
        assert!(minisign_verify::PublicKey::decode(UPDATE_KEY).is_ok());
        for bad in ["", "x\ny\nz\nw", "unsigned"] {
            assert!(verify_minisign(&b"installer"[..], bad).is_none());
        }
    }

    #[test]
    #[ignore = "requires a local installer and its detached signature"]
    fn local_minisign_release_gate() {
        let path = PathBuf::from(std::env::var_os("DOCK_SIGNED_TEST_FIXTURE").unwrap());
        let signature = std::fs::read_to_string(path.with_extension("exe.minisig")).unwrap();
        let digest = sha256(File::open(&path).unwrap()).unwrap();
        let ready = format!("{}\n{}\n{signature}", show(version()), hex_sha256(digest));
        let (v, hash, sig) = parse_ready(&ready).unwrap();
        for cached in [false, true] {
            assert!(verified_update(&path, v, hash, sig, None, cached).is_some());
            assert!(verified_update(&path, v, hash, "", None, cached).is_none());
            assert!(verified_update(&path, v, [0; 32], sig, None, cached).is_none());
            assert!(verified_update(&path, (v.0 + 1, v.1, v.2), hash, sig, None, cached).is_none());
        }
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[0] ^= 1;
        assert!(verify_minisign(&bytes[..], sig).is_none());
    }

    #[test]
    fn an_leftover_partial_download_does_not_block_the_next_attempt() {
        let id = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap();
        let dir = std::env::temp_dir().join(format!("dock-update-{id:?}"));
        std::fs::create_dir(&dir).unwrap();
        let (first, file) = create_staging_file(&dir, "1.2.3").unwrap();
        drop(file);
        let (retry, file) = create_staging_file(&dir, "1.2.3").unwrap();
        drop(file);
        assert_ne!(first, retry);
        assert!(first.is_file());
        for path in [first, retry] { std::fs::remove_file(path).unwrap(); }
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[ignore = "requires a trusted Authenticode-signed PE fixture and its signer fingerprint"]
    fn verifies_the_expected_publisher_and_signed_file_version() {
        let path = PathBuf::from(std::env::var_os("DOCK_SIGNED_TEST_FIXTURE").unwrap());
        let signature = std::fs::read_to_string(path.with_extension("exe.minisig")).unwrap();
        let pin = parse_sha256(&std::env::var("DOCK_SIGNED_TEST_PIN").unwrap()).unwrap();
        let digest = sha256(File::open(&path).unwrap()).unwrap();
        let version = file_version(&HSTRING::from(path.as_os_str())).unwrap();
        assert!(verified_update(&path, version, digest, &signature, Some(pin), false).is_some());
        assert!(verified_update(&path, version, digest, &signature, Some(pin), true).is_some());
        assert!(verified_update(&path, version, digest, &signature, Some([0; 32]), true).is_none());
        assert!(verified_update(&path, version, [0; 32], &signature, Some(pin), true).is_none());
        assert!(verified_update(&path, (version.0 + 1, version.1, version.2), digest, &signature, Some(pin), true).is_none());
    }

    #[test]
    fn a_version_that_failed_is_left_alone_for_a_while() {
        const DAY: u64 = 24 * 60 * 60;
        let failed = parse_failure("1.6.0\n1000000\n1");
        assert_eq!(failed, Some(((1, 6, 0), 1_000_000, 1)));
        assert!(resting(failed, (1, 6, 0), 1_000_000));
        assert!(!resting(failed, (1, 6, 0), 1_000_000 + DAY));
        // Longer each time, a week at most.
        let again = |times| Some(((1, 6, 0), 0, times));
        assert!(resting(again(2), (1, 6, 0), DAY));
        assert!(!resting(again(2), (1, 6, 0), 2 * DAY));
        assert!(resting(again(u32::MAX), (1, 6, 0), 7 * DAY - 1));
        assert!(!resting(again(u32::MAX), (1, 6, 0), 7 * DAY));
        // Not a newer version, nor after the clock was put right.
        assert!(!resting(failed, (1, 6, 1), 1_000_000));
        assert!(!resting(failed, (1, 6, 0), 5));
        assert!(parse_failure("1.6.0").is_none() && parse_failure("").is_none());
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.10"), Some((1, 10, 0)));
        assert_eq!(parse_version("v2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_version("nope"), None);
        assert!(parse_version("v1.0.10") > parse_version("v1.0.9"));
    }

    #[test]
    fn checksum() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let hash = sha256(&b"abc"[..]).unwrap();
        assert_eq!(hex_sha256(hash), expected);
        assert_eq!(parse_sha256(&expected.to_ascii_uppercase()), Some(hash));
        assert!(parse_sha256("invalid").is_none());
    }
}
