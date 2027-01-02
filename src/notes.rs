//! Windows' notifications, for the list above the calendar: reading them, dismissing one or
//! all, and opening the app one came from.
//!
//! Windows lets any app you run read the notifications in its notification centre (the
//! "UserNotificationListener"); it can turn that off in Settings > Privacy > Notifications.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, Once};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS, ENUM_DATE_FORMATS_FLAGS};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::*;

/// One notification, as plain text.
#[derive(Clone, Debug, Default)]
pub struct Note {
    pub id: u32,
    pub app: String,
    /// The app's id, to open it when the notification is clicked.
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// When it came: the time today, or the date before that.
    pub when: String,
    /// The same as Windows gives it: 100 ns since 1601 (0: unknown).
    pub time: i64,
    /// The app's icon (read for the soft look only).
    pub icon: Option<crate::menu::Pic>,
}

impl Note {
    /// Whether it would look the same.
    pub fn same(&self, b: &Note) -> bool {
        (self.id, self.time, &self.title, &self.body, &self.when, self.icon.is_some()) == (b.id, b.time, &b.title, &b.body, &b.when, b.icon.is_some())
    }
}

/// The notifications as last read. The dot by the clock and the panel both go by this one list, so
/// they never disagree, however long Windows takes to hand the next one over.
#[derive(Default)]
struct Latest {
    /// None when Windows doesn't allow reading them.
    notes: Option<Vec<Note>>,
    /// Goes up when the list changes. 0: not read yet.
    version: usize,
    /// Dismissed here, and maybe not gone from Windows yet: a read already under way may still
    /// bring them.
    leaving: Vec<u32>,
}

impl Latest {
    /// Takes in a finished read. True if it changed anything.
    fn take_in(&mut self, mut read: Option<Vec<Note>>) -> bool {
        if let Some(list) = &mut read {
            list.retain(|n| !self.leaving.contains(&n.id));
        }
        let changed = self.version == 0 || match (&self.notes, &read) {
            (Some(a), Some(b)) => a.len() != b.len() || !a.iter().zip(b).all(|(a, b)| a.same(b)),
            (a, b) => a.is_some() != b.is_some(),
        };
        if changed {
            self.notes = read;
            self.version += 1;
        }
        changed
    }

    /// Dismissed ones leave at once. (Not a new version: the panel has let them go itself.)
    fn dismiss(&mut self, ids: &[u32]) {
        self.leaving.extend(ids);
        if let Some(list) = &mut self.notes {
            list.retain(|n| !ids.contains(&n.id));
        }
    }

    fn count(&self) -> usize {
        self.notes.as_ref().map_or(0, Vec::len)
    }
}

static LATEST: Mutex<Latest> = Mutex::new(Latest { notes: None, version: 0, leaving: Vec::new() });
/// How many notifications are in [`LATEST`] (for the dot on the dock's clock).
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// What the thread that talks to Windows is asked to do next. However often it's asked to read,
/// that is one read: on some PCs Windows takes many seconds over it.
#[derive(Default)]
struct Asked {
    read: bool,
    /// Every text again, not only those of new notifications.
    afresh: bool,
    /// With each app's icon.
    icons: bool,
    remove: Vec<u32>,
    /// The window to tell when the list has changed, and the message for it.
    tell: Option<(isize, u32)>,
    /// The same for the dock's own pop-ups, while they're on: they need news soon, and icons.
    popups: Option<(isize, u32)>,
    /// A background read isn't due before this.
    rest_until: Option<Instant>,
    /// Nor one for something that has just come before this: where a read takes seconds, Windows
    /// gets as long a rest from it.
    news_from: Option<Instant>,
}

static ASKED: Mutex<Asked> = Mutex::new(Asked { read: false, afresh: false, icons: false, remove: Vec::new(), tell: None, popups: None, rest_until: None, news_from: None });
static WAKE: Condvar = Condvar::new();

/// How long to leave Windows alone after a read that took this long: as long again, so new
/// notifications still show up soon.
fn rest_after(took: Duration) -> Duration {
    took.clamp(Duration::from_secs(4), Duration::from_secs(30))
}

fn ask(what: impl FnOnce(&mut Asked)) {
    static WORKER: Once = Once::new();
    WORKER.call_once(|| { std::thread::spawn(work); });
    if let Ok(mut asked) = ASKED.lock() {
        what(&mut asked);
        WAKE.notify_one();
    }
}

/// The one thread that talks to Windows about notifications, one thing at a time: what was
/// dismissed is taken out before the next read.
fn work() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut listener: Option<UserNotificationListener> = None;
    // Each app's icon, once read.
    let mut known: HashMap<String, Option<crate::menu::Pic>> = HashMap::new();
    let mut before: Vec<Note> = Vec::new();
    let mut slow_told = false;
    loop {
        let (remove, afresh, icons) = {
            let Ok(asked) = ASKED.lock() else { return };
            let Ok(mut asked) = WAKE.wait_while(asked, |a| !a.read && a.remove.is_empty()) else { return };
            let remove = std::mem::take(&mut asked.remove);
            if remove.is_empty() {
                asked.read = false;
                (remove, std::mem::take(&mut asked.afresh), asked.icons || asked.popups.is_some())
            } else {
                (remove, false, false)
            }
        };
        if listener.is_none() {
            listener = UserNotificationListener::Current().ok();
        }
        if !remove.is_empty() {
            if let Some(l) = &listener {
                for &id in &remove { let _ = l.RemoveNotification(id); }
            }
            if let Ok(mut latest) = LATEST.lock() {
                latest.leaving.retain(|id| !remove.contains(id));
            }
            continue;
        }
        let started = Instant::now();
        // No second one is lined up by the docks while this one runs.
        if let Ok(mut asked) = ASKED.lock() {
            asked.rest_until = Some(started + Duration::from_secs(3600));
            asked.news_from = asked.rest_until;
        }
        if afresh {
            before.clear();
        }
        let result = listener.as_ref().map(|l| read(l, &before));
        let took = started.elapsed();
        if let Ok(mut asked) = ASKED.lock() {
            asked.rest_until = Some(Instant::now() + rest_after(took));
            asked.news_from = Some(Instant::now() + took);
        }
        if took.as_secs() >= 5 && !std::mem::replace(&mut slow_told, true) {
            crate::health::log(&format!("Windows took {} s to list its notifications", took.as_secs()));
        }
        // It failed: what was read before still stands.
        let Some(Ok((notes, toasts))) = result else {
            listener = None;
            continue;
        };
        update_alerts(toasts);
        before = notes.clone().unwrap_or_default();
        let Some(mut list) = notes else {
            publish(None);
            continue;
        };
        if !icons {
            publish(Some(list));
            continue;
        }
        // The list shows at once; icons not seen before follow.
        give_icons(&mut list, &known);
        publish(Some(list.clone()));
        let mut found = false;
        for note in &list {
            if !note.aumid.is_empty() && !known.contains_key(&note.aumid) {
                let pic = crate::apps::load_icon_now(&format!("{}{}", crate::apps::APPS_FOLDER, note.aumid), 64).map(Arc::new);
                found |= pic.is_some();
                known.insert(note.aumid.clone(), pic);
            }
        }
        if found {
            give_icons(&mut list, &known);
            publish(Some(list));
        }
    }
}

/// Makes a finished read the list everything goes by, and tells the panel if it changed.
fn publish(notes: Option<Vec<Note>>) {
    let Ok(mut latest) = LATEST.lock() else { return };
    let changed = latest.take_in(notes);
    COUNT.store(latest.count(), Ordering::Relaxed);
    drop(latest);
    let tell = ASKED.lock().map_or([None; 2], |a| [a.tell, a.popups]);
    for (window, message) in tell.into_iter().flatten().filter(|_| changed) {
        unsafe { let _ = PostMessageW(HWND(window as *mut _), message, WPARAM(0), LPARAM(0)); }
    }
}

fn give_icons(list: &mut [Note], known: &HashMap<String, Option<crate::menu::Pic>>) {
    for note in list {
        note.icon = known.get(&note.aumid).cloned().flatten();
    }
}

// Keep only identity and arrival time. Windows can replace a toast under the same ID.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
struct Toast {
    app: String,
    id: u32,
    time: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Alert {
    #[default]
    Quiet,
    History,
    Pending,
}

#[derive(Clone, Default)]
pub(crate) struct Alerts {
    initialized: bool,
    entries: std::collections::BTreeMap<Toast, Alert>,
}

impl Alerts {
    fn restore(&mut self, path: &std::path::Path) {
        if let Ok(data) = std::fs::read(path)
            && let Ok(saved) = serde_json::from_slice::<Vec<Toast>>(&data) {
            // The first Windows read will discard missing or replaced toasts.
            self.entries = saved.into_iter().map(|key| (key, Alert::Pending)).collect();
        }
    }

    fn save(&self, path: &std::path::Path) {
        let pending: Vec<_> = self.entries.iter()
            .filter_map(|(key, state)| (*state == Alert::Pending).then_some(key)).collect();
        if pending.is_empty() {
            let _ = std::fs::remove_file(path);
        } else if let Ok(json) = serde_json::to_string(&pending) {
            let _ = crate::config::write_atomic(path, &json, false);
        }
    }

    fn unchanged(&self, next: &[Toast]) -> bool {
        self.initialized && self.entries.len() == next.len() && next.iter().all(|key| self.entries.contains_key(key))
    }

    /// Whether `apps` have an alert that `acknowledge` would still quieten.
    fn waits_for(&self, apps: &[&str]) -> bool {
        self.entries.iter().any(|(toast, state)| *state != Alert::Quiet && apps.iter().any(|app| app.eq_ignore_ascii_case(&toast.app)))
    }

    fn update(&mut self, next: Vec<Toast>) -> bool {
        if self.unchanged(&next) {
            return false;
        }
        // The first successful read is history, even if it is empty.
        let arrival = if self.initialized { Alert::Pending } else { Alert::History };
        self.initialized = true;
        self.entries = next.into_iter().map(|key| {
            let state = self.entries.get(&key).copied().unwrap_or(arrival);
            (key, state)
        }).collect();
        true
    }

    fn acknowledge(&mut self, apps: &[&str]) -> bool {
        let mut changed = false;
        for (toast, state) in &mut self.entries {
            if apps.iter().any(|app| app.eq_ignore_ascii_case(&toast.app)) {
                changed |= *state == Alert::Pending;
                *state = Alert::Quiet;
            }
        }
        changed
    }

    // New alerts take precedence over older notifications from the same app.
    pub fn indicator(&self, apps: &[&str]) -> Alert {
        self.entries.iter()
            .filter(|(toast, _)| apps.iter().any(|app| app.eq_ignore_ascii_case(&toast.app)))
            .map(|(_, state)| *state)
            .max().unwrap_or_default()
    }
}

// Each dock can read the same snapshot without copying every toast and app ID.
static ALERTS: std::sync::LazyLock<Mutex<Arc<Alerts>>> = std::sync::LazyLock::new(Default::default);
static PENDING_PATH: std::sync::LazyLock<std::path::PathBuf> =
    std::sync::LazyLock::new(|| crate::config::config_dir().join("pending-alerts.json"));

#[cfg(test)]
pub(crate) fn simulate_alert(app: Option<&str>) {
    update_alerts(app.into_iter().map(|app| Toast { app: app.into(), id: 1, time: 1 }).collect());
}

pub(crate) fn alerts(foreground: &[&str]) -> Arc<Alerts> {
    let Ok(mut alerts) = ALERTS.lock() else { return Arc::default() };
    // Copy the shared list only when there is something to change in it.
    if alerts.waits_for(foreground) && Arc::make_mut(&mut alerts).acknowledge(foreground) && !cfg!(test) {
        alerts.save(&PENDING_PATH);
    }
    alerts.clone()
}

fn update_alerts(next: Vec<Toast>) {
    if let Ok(mut alerts) = ALERTS.lock() {
        if !alerts.initialized && !cfg!(test) { Arc::make_mut(&mut alerts).restore(&PENDING_PATH); }
        if alerts.unchanged(&next) || !Arc::make_mut(&mut alerts).update(next) { return; }
        if !cfg!(test) { alerts.save(&PENDING_PATH); }
        drop(alerts);
        crate::refresh_soon();
    }
}

/// How many notifications there are, as last read.
pub fn count() -> usize {
    COUNT.load(Ordering::Relaxed)
}

/// Reads the notifications again in the background, unless that was just done (each dock asks
/// every few seconds; one read serves them all).
pub fn recount() {
    ask(|a| a.read |= a.rest_until.is_none_or(|t| Instant::now() >= t));
}

/// Reads the notifications again now, in the background. From then on `msg` is posted to `hwnd`
/// whenever the list has changed; [`newer`] has it. `icons`: with each app's icon (which may
/// arrive in a second message).
pub fn fetch(hwnd: HWND, msg: u32, icons: bool) {
    ask(|a| (a.read, a.afresh, a.icons, a.tell) = (true, true, icons, Some((hwnd.0 as isize, msg))));
}

/// From now on `msg` is posted to `hwnd` too whenever the list has changed, for the dock's own
/// pop-ups (None: they're off).
pub fn tell_popups(to: Option<(HWND, u32)>) {
    ask(|a| (a.popups, a.rest_until) = (to.map(|(hwnd, msg)| (hwnd.0 as isize, msg)), a.rest_until.filter(|_| to.is_none())));
}

/// When Windows last wrote in its record of notifications. It's only ever asked for that time: a
/// look costs next to nothing, while having the list handed over takes some PCs seconds.
fn last_written() -> Option<std::time::SystemTime> {
    static FILE: std::sync::LazyLock<Option<std::path::PathBuf>> = std::sync::LazyLock::new(|| {
        Some(std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db-wal"))
    });
    // (Asked of the open file: the folder's own list of times lags behind.)
    use std::os::windows::fs::OpenOptionsExt;
    const READ_ATTRIBUTES: u32 = 0x80;
    std::fs::OpenOptions::new().access_mode(READ_ATTRIBUTES).open(FILE.as_ref()?).ok()?.metadata().ok()?.modified().ok()
}

/// Reads the notifications again if Windows has just noted something down, or as [`recount`] does.
/// For the dock's own pop-ups, which are to come soon after the notification does. `seen`: what
/// the last look found.
pub fn look_for_new(seen: &mut Option<std::time::SystemTime>) {
    let now = last_written();
    if now.is_none() || now == *seen {
        return recount();
    }
    ask(|a| if a.news_from.is_none_or(|t| Instant::now() >= t) {
        *seen = now;
        a.read = true;
    });
}

/// The time now, as notifications have it.
pub fn now() -> i64 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64
}

/// The list as last read and its version, if that isn't the version `seen`. None inside: Windows
/// doesn't allow reading them.
pub fn newer(seen: usize) -> Option<(usize, Option<Vec<Note>>)> {
    let latest = LATEST.lock().ok()?;
    (latest.version != seen).then(|| (latest.version, latest.notes.clone()))
}

/// The notifications, newest first (None when not allowed), and what the alerts on the apps' icons
/// go by. Those in `before` are taken from there rather than picked apart again.
fn read(listener: &UserNotificationListener, before: &[Note]) -> Result<(Option<Vec<Note>>, Vec<Toast>)> {
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok((None, Vec::new()));
    }
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
    let (mut notes, mut toasts) = (Vec::new(), Vec::new());
    for n in list {
        let Ok(id) = n.Id() else { continue };
        let time = n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0);
        let old = before.iter().find(|b| time != 0 && (b.id, b.time) == (id, time));
        let note = match old {
            Some(old) => Some(Note { when: when(time), ..old.clone() }),
            None => to_note(&n, id, time),
        };
        // (One with nothing to show still counts for its app's icon.)
        let app = note.as_ref().map_or_else(|| app_of(&n).1, |note| note.aumid.clone()).to_lowercase();
        if !app.is_empty() {
            toasts.push(Toast { app, id, time });
        }
        notes.extend(note);
    }
    notes.sort_by_key(|n| std::cmp::Reverse(n.time));
    Ok((Some(notes), toasts))
}

/// The name and id of the app a notification came from, as far as Windows knows them.
fn app_of(n: &UserNotification) -> (String, String) {
    match n.AppInfo() {
        Ok(info) => (
            info.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default(),
            info.AppUserModelId().map(|s| listed_id(&s.to_string())).unwrap_or_default(),
        ),
        Err(_) => (String::new(), String::new()),
    }
}

/// The id an app's windows, pins and place in the list of apps go by, for the one its
/// notifications carry. Microsoft Edge sends them as a package that's in no list of apps (a
/// website's may have its address after the "!"), while the browser itself goes by "MSEdge".
fn listed_id(aumid: &str) -> String {
    let family = aumid.split('!').next().unwrap_or_default().to_ascii_lowercase();
    match family.as_str() {
        "microsoft.microsoftedge.stable_8wekyb3d8bbwe" => "MSEdge".into(),
        _ => aumid.into(),
    }
}

#[test]
fn a_notification_from_edge_belongs_to_the_browser_on_the_dock() {
    for id in ["Microsoft.MicrosoftEdge.Stable_8wekyb3d8bbwe!App", "microsoft.microsoftedge.stable_8wekyb3d8bbwe!http://localhost:3001/"] {
        assert_eq!(listed_id(id), "MSEdge");
    }
    // Everyone else keeps theirs, an app installed from Edge too.
    for id in ["MSEdge", "Some.App_1234!App", "example.com-1A2B_abcdefgh!App", ""] {
        assert_eq!(listed_id(id), id);
    }
    // So a new one marks Edge's icon, and a click on it finds the browser.
    let mut alerts = Alerts::default();
    alerts.update(Vec::new());
    let app = listed_id("Microsoft.MicrosoftEdge.Stable_8wekyb3d8bbwe!App").to_lowercase();
    alerts.update(vec![Toast { app, id: 1, time: 1 }]);
    assert_eq!(alerts.indicator(&["MSEdge"]), Alert::Pending);
    assert_eq!(opens("MSEdge", true), Some((r"shell:AppsFolder\MSEdge".into(), "")));
}

fn to_note(n: &UserNotification, id: u32, time: i64) -> Option<Note> {
    let (app, aumid) = app_of(n);
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok()?;
    let lines: Vec<String> = binding.GetTextElements().ok()?.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).filter(|s| !s.trim().is_empty()).collect();
    let title = lines.first().cloned().unwrap_or_else(|| app.clone());
    let body = lines.iter().skip(1).map(|s| s.replace(['\r', '\n'], " ")).collect::<Vec<_>>().join(" ");
    Some(Note { id, app, aumid, title, body, when: when(time), time, icon: None })
}

/// How long ago a notification came, in short: "Now", "32m ago", "5h ago", "Yesterday", "3d ago".
/// The date after a week.
pub fn ago(note: &Note) -> String {
    if note.time == 0 {
        return note.when.clone();
    }
    let now = now();
    let days = local_day(now).zip(local_day(note.time)).map_or((now - note.time) / DAY, |(now, then)| now - then);
    short_ago((now - note.time) / 600_000_000, days).unwrap_or_else(|| when(note.time))
}

/// A day in Windows' 100-nanosecond steps.
const DAY: i64 = 864_000_000_000;

/// The day it is on the clock here at that time, counted from long ago: one more from midnight on.
fn local_day(universal: i64) -> Option<i64> {
    use windows::Win32::System::Time::SystemTimeToFileTime;
    let mut ft = FILETIME { dwLowDateTime: universal as u32, dwHighDateTime: (universal >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
        SystemTimeToFileTime(&local, &mut ft).ok()?;
    }
    Some(((((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) / DAY as u64) as i64)
}

/// `minutes` ago, `days` being how many midnights were in between: what came at 11 PM was "2h ago"
/// at 1 AM as far as the clock goes, but yesterday.
fn short_ago(minutes: i64, days: i64) -> Option<String> {
    Some(match (minutes, days) {
        (..1, _) => crate::lang::t("Now").into(),
        // (The last hour is told in minutes, past midnight too.)
        (1..60, _) => crate::lang::tf("{minutes}m ago", &[&(minutes)]),
        (_, ..1) => crate::lang::tf("{}h ago", &[&(minutes / 60)]),
        (_, 1) => crate::lang::t("Yesterday").into(),
        (_, 2..7) => crate::lang::tf("{}d ago", &[&(days)]),
        _ => return None,
    })
}

#[test]
fn times_are_told_as_how_long_ago() {
    let say = |(m, d)| short_ago(m, d).unwrap_or_default();
    assert_eq!([(-5, 0), (0, 0), (32, 0), (60, 0), (1439, 0)].map(say), ["Now", "Now", "32m ago", "1h ago", "23h ago"]);
    // Just past midnight: still minutes for the first hour, then yesterday.
    assert_eq!([(0, 1), (59, 1), (60, 1), (120, 1)].map(say), ["Now", "59m ago", "Yesterday", "Yesterday"]);
    // 11 PM on Monday, seen at 5 AM on Wednesday: 30 hours, but two days back.
    assert_eq!(say((30 * 60, 2)), "2d ago");
    // 1 AM on Monday, seen at 11 PM on Tuesday: 46 hours, and yesterday.
    assert_eq!(say((46 * 60, 1)), "Yesterday");
    // The days the clocks change are 23 or 25 hours long.
    assert_eq!([(23 * 60, 1), (24 * 60 + 30, 0)].map(say), ["Yesterday", "24h ago"]);
    assert_eq!([(6 * 1440, 6), (6 * 1440 + 60, 7), (7 * 1440, 7)].map(|(m, d)| short_ago(m, d)), [Some("6d ago".into()), None, None]);
}

#[test]
fn a_day_here_starts_at_midnight_here() {
    // From one noon to the next there's one midnight, whatever the time zone. (1 January 2026, 12:00 UTC.)
    let start = 134_117_424_000_000_000;
    let days: Vec<i64> = (0..400).map(|d| local_day(start + d * DAY).unwrap()).collect();
    assert!(days.windows(2).all(|w| (0..=2).contains(&(w[1] - w[0]))));
    assert!((398..=400).contains(&(days[399] - days[0])));
}

/// "4:44 PM" for today, the short date before that.
fn when(universal: i64) -> String {
    unsafe {
        let ft = FILETIME { dwLowDateTime: universal as u32, dwHighDateTime: (universal >> 32) as u32 };
        let mut utc = SYSTEMTIME::default();
        let mut local = SYSTEMTIME::default();
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
        let now = windows::Win32::System::SystemInformation::GetLocalTime();
        let mut buf = [0u16; 64];
        let n = if (now.wYear, now.wMonth, now.wDay) == (local.wYear, local.wMonth, local.wDay) {
            GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&local), PCWSTR::null(), Some(&mut buf))
        } else {
            GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&local), w!("d MMM"), Some(&mut buf), PCWSTR::null())
        };
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }
}

/// Takes one notification out of the notification centre.
pub fn dismiss(id: u32) {
    clear_all(&[id]);
}

/// Only remove the notifications present when clicked. New arrivals may be queued behind them.
pub fn clear_all(ids: &[u32]) {
    if let Ok(mut latest) = LATEST.lock() {
        latest.dismiss(ids);
        COUNT.store(latest.count(), Ordering::Relaxed);
    }
    ask(|a| a.remove.extend(ids));
}

/// Opens the app a notification came from, or for one of Windows' own senders the place it's
/// about, and takes the notification away, as Windows does. False, and the notification stays, if
/// there's nothing to open.
pub fn open(note: &Note) -> bool {
    let Some((target, args)) = opens(&note.aumid, crate::apps::app_exists(&note.aumid)) else {
        crate::health::log(&format!("a notification's sender isn't an app that can be opened: {}", note.aumid));
        return false;
    };
    if !crate::apps::has_app(&target) {
        return false;
    }
    dismiss(note.id);
    crate::apps::launch(&target, args);
    true
}

/// What a click on a notification from `aumid` opens, and with what (`listed`: it's in the list of
/// apps). Several of Windows' own senders aren't.
fn opens(aumid: &str, listed: bool) -> Option<(String, &'static str)> {
    if listed {
        return Some((format!("{}{aumid}", crate::apps::APPS_FOLDER), ""));
    }
    let id = aumid.to_ascii_lowercase();
    let has = |part: &str| id.contains(part);
    let place = if has("securityandmaintenance") {
        return Some(("control.exe".into(), "/name Microsoft.ActionCenter"));
    } else if has("defender") || has("securitycenter") || has("sechealth") {
        "windowsdefender:"
    } else if has("windowsupdate") || has("musnotif") {
        "ms-settings:windowsupdate"
    } else if has("autoplay") {
        "ms-settings:autoplay"
    } else if has("storagesense") || has("lowdisk") {
        "ms-settings:storagesense"
    } else if has("backupreminder") {
        "ms-settings:backup"
    } else if has("bluetooth") || has("bthquickpair") {
        "ms-settings:bluetooth"
    } else {
        return None;
    };
    Some((place.into(), ""))
}

#[test]
fn a_notification_opens_its_app_or_windows_own_place_and_otherwise_nothing() {
    assert_eq!(opens("Some.App!App", true), Some((r"shell:AppsFolder\Some.App!App".into(), "")));
    assert_eq!(opens("Windows.Defender.SecurityCenter", false), Some(("windowsdefender:".into(), "")));
    assert_eq!(opens("Windows.SystemToast.WindowsUpdate.MoNotification", false), Some(("ms-settings:windowsupdate".into(), "")));
    assert_eq!(opens("Windows.SystemToast.AutoPlay", false), Some(("ms-settings:autoplay".into(), "")));
    assert_eq!(opens("Windows.SystemToast.SecurityAndMaintenance", false).map(|x| x.0), Some("control.exe".into()));
    assert_eq!(opens("Windows.SystemToast.Suggested", false), None);
    assert_eq!(opens("", false), None);
}


#[cfg(test)]
mod alert_tests {
    use super::*;

    fn toast(app: &str, id: u32, time: i64) -> Toast {
        Toast { app: app.into(), id, time }
    }

    #[test]
    fn acknowledging_a_notification_preserves_the_previous_readers_view() {
        let mut state = Arc::new(Alerts::default());
        Arc::make_mut(&mut state).update(vec![]);
        Arc::make_mut(&mut state).update(vec![toast("mail", 1, 2)]);
        let reader = state.clone();
        assert!(Arc::make_mut(&mut state).acknowledge(&["mail"]));
        assert_eq!(reader.indicator(&["mail"]), Alert::Pending);
        assert_eq!(state.indicator(&["mail"]), Alert::Quiet);
        // Nothing left to quieten and nothing new: neither is a reason to copy the list.
        assert!(!state.waits_for(&["mail"]) && !state.waits_for(&[]));
        assert!(state.unchanged(&[toast("mail", 1, 2)]));
    }

    #[test]
    fn restart_resumes_only_unacknowledged_surviving_toasts() {
        let path = std::env::temp_dir().join(format!("dock-alerts-{}.json", std::process::id()));
        let mut before = Alerts::default();
        let old = toast("old", 1, 1);
        let mail = toast("mail", 2, 2);
        before.update(vec![old.clone()]);
        before.update(vec![old.clone(), mail.clone(), toast("removed", 3, 3), toast("changed", 4, 4)]);
        before.save(&path);
        let mut after = Alerts::default();
        after.restore(&path);
        after.update(vec![old, mail, toast("changed", 4, 5)]);
        assert_eq!(after.indicator(&["mail"]), Alert::Pending);
        assert_eq!(after.indicator(&["removed"]), Alert::Quiet);
        assert_eq!(after.indicator(&["old"]), Alert::History);
        assert_eq!(after.indicator(&["changed"]), Alert::History);
        assert!(after.acknowledge(&["mail"]));
        after.save(&path);
        assert!(!path.exists());
    }

    #[test]
    fn focus_acknowledges_only_this_app_until_a_new_notification() {
        let mut alerts = Alerts::default();
        let a = toast("one", 1, 10);
        let b = toast("two", 1, 10);
        alerts.update(vec![a.clone(), b.clone()]);
        assert_eq!(alerts.indicator(&["ONE"]), Alert::History);
        alerts.acknowledge(&["one"]);
        assert!(!alerts.update(vec![b.clone(), a.clone()]));
        assert_eq!(alerts.indicator(&["one"]), Alert::Quiet);
        assert_eq!(alerts.indicator(&["two"]), Alert::History);
        alerts.update(vec![a, b, toast("one", 2, 12)]);
        assert_eq!(alerts.indicator(&["one"]), Alert::Pending);
        alerts.update(vec![toast("one", 1, 10), toast("two", 1, 10), toast("one", 2, 12)]);
        assert_eq!(alerts.indicator(&["one"]), Alert::Pending);
        assert_eq!(alerts.indicator(&["two"]), Alert::History);
    }

    #[test]
    fn replaced_and_reused_toasts_can_bounce_again() {
        let mut alerts = Alerts::default();
        alerts.update(vec![toast("mail", 1, 10)]);
        alerts.acknowledge(&["mail"]);
        alerts.update(vec![toast("mail", 1, 11)]);
        assert_eq!(alerts.indicator(&["mail"]), Alert::Pending);
        alerts.acknowledge(&["mail"]);
        alerts.update(vec![]);
        alerts.update(vec![toast("mail", 1, 11)]);
        assert_eq!(alerts.indicator(&["mail"]), Alert::Pending);
    }
}

#[cfg(test)]
#[test]
fn startup_history_is_quiet_but_first_new_toast_jumps() {
    for existing in [false, true] {
        let mut alerts = Alerts::default();
        let toast = |id| Toast { app: "mail".into(), id, time: 100 };
        alerts.update(if existing { vec![toast(1)] } else { vec![] });
        assert_eq!(alerts.indicator(&["mail"]), if existing { Alert::History } else { Alert::Quiet });
        alerts.update(vec![toast(2)]);
        assert_eq!(alerts.indicator(&["mail"]), Alert::Pending);
    }
}

#[cfg(test)]
mod list_tests {
    use super::*;

    fn list(ids: &[u32]) -> Option<Vec<Note>> {
        Some(ids.iter().map(|&id| Note { id, time: id as i64, ..Default::default() }).collect())
    }

    #[test]
    fn the_dot_and_the_panel_go_by_the_same_list() {
        let mut latest = Latest::default();
        assert_eq!((latest.count(), latest.version), (0, 0));
        // Even an empty first read is news; the same list again isn't.
        assert!(latest.take_in(list(&[])) && !latest.take_in(list(&[])));
        assert!(latest.take_in(list(&[3, 2, 1])) && !latest.take_in(list(&[3, 2, 1])));
        assert_eq!((latest.count(), latest.version), (3, 2));
        // As many, but not the same ones.
        assert!(latest.take_in(list(&[4, 3, 2])));
        // No longer allowed: nothing to show, and no dot.
        assert!(latest.take_in(None) && !latest.take_in(None));
        assert_eq!(latest.count(), 0);
    }

    #[test]
    fn a_slow_read_does_not_bring_back_what_was_dismissed() {
        let mut latest = Latest::default();
        latest.take_in(list(&[3, 2, 1]));
        latest.dismiss(&[2]);
        assert_eq!(latest.count(), 2);
        assert!(!latest.take_in(list(&[3, 2, 1])));
        assert!(latest.take_in(list(&[4, 3, 2, 1])));
        assert_eq!(latest.notes.unwrap().iter().map(|n| n.id).collect::<Vec<_>>(), [4, 3, 1]);
    }

    #[test]
    fn a_slow_windows_is_asked_less_often() {
        assert_eq!([0, 2, 18, 300].map(|s| rest_after(Duration::from_secs(s)).as_secs()), [4, 4, 18, 30]);
    }
}
