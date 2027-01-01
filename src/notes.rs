//! Windows' notifications, for the list above the calendar: reading them, dismissing one or
//! all, and opening the app one came from.
//!
//! Windows lets any app you run read the notifications in its notification centre (the
//! "UserNotificationListener"); it can turn that off in Settings > Privacy > Notifications.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

/// What a background read left for the calendar to pick up: None until it's done, Some(None)
/// when Windows doesn't allow reading them.
static RESULT: Mutex<Option<Option<Vec<Note>>>> = Mutex::new(None);
static READ_VERSION: AtomicUsize = AtomicUsize::new(0);

enum CalendarJob {
    Read { window: isize, message: u32, version: usize, icons: bool },
    Remove(Vec<u32>),
}

// Keep slow listener calls off the UI thread. A reopen must read after all
// preceding dismissals, and a pending read must never put dismissed cards back.
fn enqueue(job: CalendarJob) {
    use std::sync::{LazyLock, mpsc};
    static QUEUE: LazyLock<mpsc::Sender<CalendarJob>> = LazyLock::new(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            use windows::Win32::System::Com::*;
            let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            // Each app's icon, once read.
            let mut known: HashMap<String, Option<crate::menu::Pic>> = HashMap::new();
            for job in rx {
                match job {
                    CalendarJob::Read { window, message, version, icons } => {
                        let mut notes = read().ok().flatten();
                        if icons && let Some(list) = &mut notes {
                            give_icons(list, &known);
                        }
                        // Hands a list over, unless it's out of date by now.
                        let publish = |notes: Option<Vec<Note>>| {
                            if let Ok(mut result) = RESULT.lock() {
                                if version != READ_VERSION.load(Ordering::Acquire) { return false; }
                                if let Some(list) = &notes { COUNT.store(list.len(), Ordering::Relaxed); }
                                *result = Some(notes);
                            }
                            unsafe { let _ = PostMessageW(HWND(window as *mut _), message, WPARAM(0), LPARAM(0)); }
                            true
                        };
                        if !publish(notes.clone()) || !icons {
                            continue;
                        }
                        // The list shows at once; icons not seen before follow.
                        let Some(mut list) = notes else { continue };
                        let mut found = false;
                        for note in &list {
                            if !note.aumid.is_empty() && !known.contains_key(&note.aumid) {
                                let pic = crate::apps::load_icon_now(&format!("{}{}", crate::apps::APPS_FOLDER, note.aumid), 64).map(std::sync::Arc::new);
                                found |= pic.is_some();
                                known.insert(note.aumid.clone(), pic);
                            }
                        }
                        if found {
                            give_icons(&mut list, &known);
                            publish(Some(list));
                        }
                    }
                    CalendarJob::Remove(ids) => {
                        if let Ok(listener) = UserNotificationListener::Current() {
                            for id in ids { let _ = listener.RemoveNotification(id); }
                        }
                    }
                }
            }
            if initialized { unsafe { CoUninitialize(); } }
        });
        tx
    });
    let _ = QUEUE.send(job);
}

fn give_icons(list: &mut [Note], known: &HashMap<String, Option<crate::menu::Pic>>) {
    for note in list {
        note.icon = known.get(&note.aumid).cloned().flatten();
    }
}

fn invalidate_read() -> usize {
    let version = READ_VERSION.fetch_add(1, Ordering::AcqRel) + 1;
    if let Ok(mut result) = RESULT.lock() { *result = None; }
    version
}

/// How many notifications are in the notification centre, as last read (for the dot on the
/// dock's clock).
static COUNT: AtomicUsize = AtomicUsize::new(0);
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

static COUNTING: AtomicBool = AtomicBool::new(false);

/// How many notifications there are, as last read.
pub fn count() -> usize {
    COUNT.load(Ordering::Relaxed)
}

/// Counts the notifications again in the background (each dock asks every few seconds; one
/// count serves them all). One worker thread does every count, keeping Windows' listener.
pub fn recount() {
    static ASK: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if let Ok(mut last) = LAST.lock() {
        if last.is_some_and(|t| t.elapsed().as_millis() < 4000) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    if COUNTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let Ok(mut ask) = ASK.lock() else { return };
    if ask.as_ref().is_none_or(|tx| tx.send(()).is_err()) {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let _ = tx.send(());
        *ask = Some(tx);
        std::thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let mut listener: Option<UserNotificationListener> = None;
            while rx.recv().is_ok() {
                let n = (|| -> Result<usize> {
                    if listener.is_none() {
                        listener = Some(UserNotificationListener::Current()?);
                    }
                    let l = listener.as_ref().expect("just set");
                    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
                        update_alerts(Vec::new());
                        return Ok(0);
                    }
                    let items = l.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
                    let total = items.Size()? as usize;
                    let mut next = Vec::new();
                    for toast in items {
                        if let (Ok(app),Ok(id)) = (toast.AppInfo().and_then(|i|i.AppUserModelId()), toast.Id()) {
                            let app = app.to_string().to_lowercase();
                            if !app.is_empty() {
                                let time = toast.CreationTime().map(|t| t.UniversalTime).unwrap_or(0);
                                next.push(Toast { app, id, time });
                            }
                        }
                    }
                    update_alerts(next);
                    Ok(total)
                })();
                if let Ok(n) = n {
                    COUNT.store(n, Ordering::Relaxed);
                }
                COUNTING.store(false, Ordering::Release);
            }
        });
    }
}

/// Reads the notifications in the background, then posts `msg` to `hwnd`; the result is in
/// [`take`]. `icons`: with each app's icon (which may arrive in a second message).
pub fn fetch(hwnd: HWND, msg: u32, icons: bool) {
    enqueue(CalendarJob::Read { window: hwnd.0 as isize, message: msg, version: invalidate_read(), icons });
}

/// The finished read, if there is one.
pub fn take() -> Option<Option<Vec<Note>>> {
    RESULT.lock().ok().and_then(|mut r| r.take())
}

fn read() -> Result<Option<Vec<Note>>> {
    let listener = UserNotificationListener::Current()?;
    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(None);
    }
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
    let mut notes: Vec<(i64, Note)> = Vec::new();
    for n in list {
        if let Some(note) = to_note(&n) {
            notes.push(note);
        }
    }
    // Newest first.
    notes.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(Some(notes.into_iter().map(|(_, n)| n).collect()))
}

fn to_note(n: &UserNotification) -> Option<(i64, Note)> {
    let id = n.Id().ok()?;
    let (app, aumid) = match n.AppInfo() {
        Ok(info) => (
            info.DisplayInfo().and_then(|d| d.DisplayName()).map(|s| s.to_string()).unwrap_or_default(),
            info.AppUserModelId().map(|s| s.to_string()).unwrap_or_default(),
        ),
        Err(_) => (String::new(), String::new()),
    };
    let binding = n.Notification().ok()?.Visual().ok()?.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok()?;
    let lines: Vec<String> = binding.GetTextElements().ok()?.into_iter().filter_map(|t| t.Text().ok().map(|s| s.to_string())).filter(|s| !s.trim().is_empty()).collect();
    let title = lines.first().cloned().unwrap_or_else(|| app.clone());
    let body = lines.iter().skip(1).map(|s| s.replace(['\r', '\n'], " ")).collect::<Vec<_>>().join(" ");
    let time = n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0);
    Some((time, Note { id, app, aumid, title, body, when: when(time), time, icon: None }))
}

/// How long ago a notification came, in short: "Now", "32m ago", "5h ago", "Yesterday", "3d ago".
/// The date after a week.
pub fn ago(note: &Note) -> String {
    if note.time == 0 {
        return note.when.clone();
    }
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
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
    invalidate_read();
    let _ = COUNT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_sub(ids.len())));
    enqueue(CalendarJob::Remove(ids.to_vec()));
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
