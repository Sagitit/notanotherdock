//! Windows' notifications, for the list above the calendar: reading them, dismissing one or
//! all, and opening the app one came from.
//!
//! Windows lets any app you run read the notifications in its notification centre (the
//! "UserNotificationListener"); it can turn that off in Settings > Privacy > Notifications.

use std::sync::Mutex;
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
}

/// What a background read left for the calendar to pick up: None until it's done, Some(None)
/// when Windows doesn't allow reading them.
static RESULT: Mutex<Option<Option<Vec<Note>>>> = Mutex::new(None);

/// How many notifications are in the notification centre, as last read (for the dot on the
/// dock's clock).
static COUNT: AtomicUsize = AtomicUsize::new(0);
// Keep only identity and arrival time. Windows can replace a toast under the same ID.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Toast {
    app: String,
    id: u32,
    time: i64,
}

#[derive(Clone, Default)]
pub(crate) struct Alerts {
    pub revision: u64,
    // Some(revision) until the app is viewed, then None until the toast disappears.
    entries: std::collections::BTreeMap<Toast, Option<u64>>,
}

impl Alerts {
    fn update(&mut self, next: Vec<Toast>) -> bool {
        if self.revision != 0 && self.entries.len() == next.len() && next.iter().all(|key| self.entries.contains_key(key)) {
            return false;
        }
        self.revision += 1;
        // The first successful read is history, even if it is empty.
        let arrival = if self.revision == 1 { 0 } else { self.revision };
        self.entries = next.into_iter().map(|key| {
            let state = self.entries.get(&key).copied().unwrap_or(Some(arrival));
            (key, state)
        }).collect();
        true
    }

    fn acknowledge(&mut self, apps: &[&str]) {
        for (toast, state) in &mut self.entries {
            if apps.iter().any(|app| app.eq_ignore_ascii_case(&toast.app)) {
                *state = None;
            }
        }
    }

    /// Return (show amber, bounce). Each dock tracks its own last rendered revision.
    pub fn indicator(&self, apps: &[&str], since: u64) -> (bool, bool) {
        let latest = self.entries.iter().filter_map(|(toast, state)| {
            state.filter(|_| apps.iter().any(|app| app.eq_ignore_ascii_case(&toast.app)))
        }).max();
        (latest.is_some(), latest.is_some_and(|r| r > since))
    }
}

static ALERTS: std::sync::LazyLock<Mutex<Alerts>> = std::sync::LazyLock::new(Default::default);

pub(crate) fn alert_revision() -> u64 {
    ALERTS.lock().map(|a| a.revision).unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn simulate_alert(app: Option<&str>) {
    update_alerts(app.into_iter().map(|app| Toast { app: app.into(), id: 1, time: 1 }).collect());
}

pub(crate) fn alerts(foreground: &[&str]) -> Alerts {
    let Ok(mut alerts) = ALERTS.lock() else { return Alerts::default() };
    alerts.acknowledge(foreground);
    alerts.clone()
}

fn update_alerts(next: Vec<Toast>) {
    if let Ok(mut alerts) = ALERTS.lock() && alerts.update(next) {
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
/// [`take`].
pub fn fetch(hwnd: HWND, msg: u32) {
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let notes = read().ok().flatten();
        if let Ok(mut r) = RESULT.lock() {
            *r = Some(notes);
        }
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), msg, WPARAM(0), LPARAM(0));
        }
    });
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
    COUNT.store(notes.len(), Ordering::Relaxed);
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
    Some((time, Note { id, app, aumid, title, body, when: when(time) }))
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
    let _ = COUNT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_sub(1)));
    if let Ok(l) = UserNotificationListener::Current() {
        let _ = l.RemoveNotification(id);
    }
}

/// Empties the notification centre: takes each of these out (Windows' own "clear all" call
/// can leave them behind), then asks it to clear anything else.
pub fn clear_all(ids: &[u32]) {
    COUNT.store(0, Ordering::Relaxed);
    if let Ok(l) = UserNotificationListener::Current() {
        for &id in ids {
            let _ = l.RemoveNotification(id);
        }
        let _ = l.ClearNotifications();
    }
}

/// Opens the app a notification came from (and takes the notification away, as Windows does).
pub fn open(note: &Note) {
    dismiss(note.id);
    if !note.aumid.is_empty() {
        crate::status::open(&format!("shell:AppsFolder\\{}", note.aumid));
    }
}


#[cfg(test)]
mod alert_tests {
    use super::*;

    fn toast(app: &str, id: u32, time: i64) -> Toast {
        Toast { app: app.into(), id, time }
    }

    #[test]
    fn focus_acknowledges_only_this_app_until_a_new_notification() {
        let mut alerts = Alerts::default();
        let a = toast("one", 1, 10);
        let b = toast("two", 1, 10);
        alerts.update(vec![a.clone(), b.clone()]);
        let initial = alerts.revision;
        assert_eq!(alerts.indicator(&["ONE"], initial), (true, false));
        alerts.acknowledge(&["one"]);
        assert!(!alerts.update(vec![b.clone(), a.clone()]));
        assert_eq!(alerts.indicator(&["one"], initial), (false, false));
        assert_eq!(alerts.indicator(&["two"], initial), (true, false));
        alerts.update(vec![a, b, toast("one", 2, 12)]);
        assert_eq!(alerts.indicator(&["one"], initial), (true, true));
        assert_eq!(alerts.indicator(&["one"], alerts.revision), (true, false));
        assert_eq!(alerts.indicator(&["two"], initial), (true, false));
    }

    #[test]
    fn replaced_and_reused_toasts_can_bounce_again() {
        let mut alerts = Alerts::default();
        alerts.update(vec![toast("mail", 1, 10)]);
        alerts.acknowledge(&["mail"]);
        let before = alerts.revision;
        alerts.update(vec![toast("mail", 1, 11)]);
        assert_eq!(alerts.indicator(&["mail"], before), (true, true));
        alerts.acknowledge(&["mail"]);
        alerts.update(vec![]);
        let before = alerts.revision;
        alerts.update(vec![toast("mail", 1, 11)]);
        assert_eq!(alerts.indicator(&["mail"], before), (true, true));
    }
}

#[cfg(test)]
#[test]
fn startup_history_is_quiet_but_first_new_toast_jumps() {
    for existing in [false, true] {
        let mut alerts = Alerts::default();
        let toast = |id| Toast { app: "mail".into(), id, time: 100 };
        alerts.update(if existing { vec![toast(1)] } else { vec![] });
        assert_eq!(alerts.indicator(&["mail"], 0), (existing, false));
        let before = alerts.revision;
        alerts.update(vec![toast(2)]);
        assert_eq!(alerts.indicator(&["mail"], before), (true, true));
    }
}
