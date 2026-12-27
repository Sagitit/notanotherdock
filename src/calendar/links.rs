//! Reads the private calendar links in Settings now and then, away from the panel's own thread.

use super::events::{self, Event};
use super::{Date, days, from_days, today};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

const AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);
/// A calendar of many years is a few megabytes at most.
const MOST: usize = 24 * 1024 * 1024;

#[derive(Default)]
struct State {
    links: Vec<String>,
    tried: Option<Instant>,
    reading: bool,
    /// Each link's events of these days, and why it has none.
    got: Vec<std::result::Result<Vec<Event>, &'static str>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The links in the setting: "webcal:" ones are plain HTTPS.
pub fn split(setting: &str) -> Vec<String> {
    setting
        .split([',', ' ', '\n', '\r', '\t'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| match l.split_once("://") {
            Some((k, rest)) if k.eq_ignore_ascii_case("webcal") || k.eq_ignore_ascii_case("webcals") => format!("https://{rest}"),
            _ => l.to_string(),
        })
        .collect()
}

/// The world's time, in minutes since 1970, as the clock here shows it.
fn here(at: i64) -> i64 {
    let (day, minute) = (at.div_euclid(1440), at.rem_euclid(1440));
    let d = from_days(day);
    let world = SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDay: d.d as u16, wHour: (minute / 60) as u16, wMinute: (minute % 60) as u16, ..Default::default() };
    let mut l = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &world, &mut l) }.is_err() {
        return at;
    }
    days(Date { y: l.wYear as i32, m: l.wMonth as u32, d: l.wDay as u32 }) * 1440 + l.wHour as i64 * 60 + l.wMinute as i64
}

/// Has the links read again if it's been a while (or they changed). `soon`: someone is looking.
pub fn keep(setting: &str, soon: bool) {
    let links = split(setting);
    let Ok(mut state) = STATE.lock() else { return };
    let state = state.get_or_insert_with(State::default);
    if state.links != links {
        *state = State { links: links.clone(), ..Default::default() };
    }
    let wait = if soon { AGAIN_AFTER / 5 } else { AGAIN_AFTER };
    if links.is_empty() || state.reading || state.tried.is_some_and(|t| t.elapsed() < wait) {
        return;
    }
    (state.reading, state.tried) = (true, Some(Instant::now()));
    // (Yesterday to the day after tomorrow, so it holds past midnight.)
    let first = days(today()) - 1;
    std::thread::spawn(move || {
        let got: Vec<_> = links
            .iter()
            .enumerate()
            .map(|(i, link)| {
                let bytes = crate::net::get(link, MOST, "text/calendar").map_err(|e| match e.as_str() {
                    "bad address" => crate::lang::t("This link isn't right"),
                    "not a secure address" => crate::lang::t("The link must be https"),
                    _ => crate::lang::t("Couldn't read the calendar"),
                })?;
                let text = String::from_utf8_lossy(&bytes);
                if !text.contains("BEGIN:VCALENDAR") {
                    return Err(crate::lang::t("This link isn't a calendar"));
                }
                Ok(events::read(&text, i, first, 4, &here))
            })
            .collect();
        if let Ok(mut state) = STATE.lock() {
            if let Some(state) = state.as_mut().filter(|s| s.links == links) {
                state.reading = false;
                // One that can't be reached just now keeps what it had.
                let had = std::mem::take(&mut state.got);
                state.got = got.into_iter().enumerate().map(|(i, g)| match (g, had.get(i)) {
                    (Err(_), Some(Ok(old))) => Ok(old.clone()),
                    (g, _) => g,
                }).collect();
            }
        }
        crate::media::poke();
    });
}

/// The links with no events to show (counted from 0), and why.
pub fn failed() -> Vec<(usize, &'static str)> {
    let Ok(state) = STATE.lock() else { return Vec::new() };
    let got = state.iter().flat_map(|s| &s.got);
    got.enumerate().filter_map(|(i, g)| g.as_ref().err().map(|why| (i, *why))).collect()
}

/// The events read last, soonest first, or why there are none. None: no links.
pub fn events() -> Option<std::result::Result<Vec<Event>, &'static str>> {
    let state = STATE.lock().ok()?;
    let state = state.as_ref().filter(|s| !s.links.is_empty())?;
    if state.got.is_empty() {
        return Some(Err(crate::lang::t("Reading your calendar\u{2026}")));
    }
    if let Some(Err(why)) = state.got.iter().find(|g| g.is_err()).filter(|_| state.got.iter().all(|g| g.is_err())) {
        return Some(Err(why));
    }
    let mut all: Vec<Event> = state.got.iter().flatten().flatten().cloned().collect();
    all.sort_by_key(|e| (!e.all_day, e.start, e.end));
    Some(Ok(all))
}

#[test]
fn links_are_split_and_webcal_is_https() {
    assert_eq!(split(" webcal://a.example/x.ics, https://b.example/y.ics\n"), ["https://a.example/x.ics", "https://b.example/y.ics"]);
    assert!(split(" , ").is_empty());
}

#[test]
fn a_failed_link_is_named_and_the_others_events_stay() {
    let had = STATE.lock().unwrap().replace(State { links: vec!["a".into(), "b".into()], got: vec![Ok(Vec::new()), Err("no")], ..Default::default() });
    let (events, failed) = (events(), failed());
    *STATE.lock().unwrap() = had;
    assert!(matches!(events, Some(Ok(_))));
    assert_eq!(failed, [(1, "no")]);
}
