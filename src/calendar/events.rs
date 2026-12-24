//! Your own events, read from the private calendar links in Settings (iCalendar files, as Google
//! and Outlook offer them): what's on today and tomorrow.

use super::{Date, days, from_days, weekday};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    /// Here, in minutes since 1970.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    /// Which of the links it's from.
    pub link: usize,
}

const DAY: i64 = 1440;

/// Which clock a time is by.
#[derive(Clone, Debug, PartialEq)]
enum Clock {
    /// A day, with no time.
    None,
    World,
    /// Whatever the clock says where you are.
    Here,
    Zone(String),
}

#[derive(Clone, Debug)]
struct When {
    /// Minutes since 1970 by its own clock.
    at: i64,
    clock: Clock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug)]
struct Rule {
    every: Every,
    step: i64,
    count: Option<usize>,
    until: Option<When>,
    /// Which weekdays (0: Monday), and which of the month's (0: all, -1: the last).
    weekdays: Vec<(i64, usize)>,
    month_days: Vec<i64>,
    months: Vec<u32>,
    pick: Vec<i64>,
    week_start: usize,
}

/// A change of a time zone's clock: from when, how often, and how far it's from the world's time
/// before and after (minutes).
struct Shift {
    from: i64,
    rule: Option<Rule>,
    before: i64,
    after: i64,
}

#[derive(Default)]
struct Entry {
    uid: String,
    title: String,
    place: String,
    start: Option<When>,
    end: Option<When>,
    lasts: Option<i64>,
    rule: Option<Rule>,
    except: Vec<When>,
    /// It stands in for this one of a repeating event.
    instead_of: Option<When>,
    cancelled: bool,
}

/// The events of `count` days from `first` (days since 1970), soonest first. `here`: the world's
/// time as the clock here shows it.
pub fn read(text: &str, link: usize, first: i64, count: i64, here: &dyn Fn(i64) -> i64) -> Vec<Event> {
    let (entries, zones) = parse(text);
    let offset = |zone: &str, at: i64| zones.get(zone).map(|z| offset_at(z, at));
    let local = |w: &When, at: i64| match &w.clock {
        Clock::None | Clock::Here => at,
        Clock::World => here(at),
        Clock::Zone(z) => offset(z, at).map_or(at, |o| here(at - o)),
    };
    let mut replaced: HashMap<&str, Vec<i64>> = HashMap::new();
    for e in &entries {
        if let Some(w) = &e.instead_of {
            replaced.entry(&e.uid).or_default().push(local(w, w.at));
        }
    }
    let (from, to) = (first * DAY, (first + count) * DAY);
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| !e.cancelled) {
        let Some(start) = &e.start else { continue };
        let all_day = start.clock == Clock::None;
        let lasts = match (&e.end, e.lasts) {
            (Some(end), _) => local(end, end.at) - local(start, start.at),
            (None, Some(l)) => l,
            (None, None) => if all_day { DAY } else { 0 },
        }
        .max(0);
        let mut add = |at: i64| {
            if at < to && (at + lasts > from || at >= from) {
                out.push(Event { title: e.title.clone(), place: e.place.clone(), start: at, end: at + lasts, all_day, link });
            }
        };
        let Some(rule) = e.rule.as_ref().filter(|_| e.instead_of.is_none()) else {
            add(local(start, start.at));
            continue;
        };
        // The last moment it may start, by the event's own clock.
        let until = rule.until.as_ref().map(|u| match (&u.clock, &start.clock) {
            (Clock::None, _) => u.at + DAY - 1,
            (Clock::World, Clock::Zone(z)) => u.at + offset(z, u.at).unwrap_or(0),
            (Clock::World, Clock::Here) => here(u.at),
            _ => u.at,
        });
        let (day, minute) = (start.at.div_euclid(DAY), start.at.rem_euclid(DAY));
        let except: Vec<(i64, bool)> = e.except.iter().map(|w| (local(w, w.at), w.clock == Clock::None)).collect();
        // (Two days more each way: the clocks may be nearly a day apart.)
        for d in occurrences(day, rule, first - lasts / DAY - 2, first + count + 2) {
            let own = d * DAY + minute;
            if until.is_some_and(|u| own > u) {
                break;
            }
            let at = local(start, own);
            let skipped = except.iter().any(|(x, whole)| *x == at || (*whole && x.div_euclid(DAY) == d));
            if !skipped && !replaced.get(e.uid.as_str()).is_some_and(|r| r.contains(&at)) {
                add(at);
            }
        }
    }
    out.sort_by(|a, b| (!a.all_day, a.start, a.end, &a.title).cmp(&(!b.all_day, b.start, b.end, &b.title)));
    out
}

/// How far a zone is from the world's time when its own clock shows `at`.
fn offset_at(zone: &[Shift], at: i64) -> i64 {
    let mut last: Option<(i64, i64)> = None;
    for s in zone {
        let onset = match &s.rule {
            None => Some(s.from),
            Some(r) => {
                let (day, minute) = (s.from.div_euclid(DAY), s.from.rem_euclid(DAY));
                let until = r.until.as_ref().map(|u| if u.clock == Clock::World { u.at + s.before } else { u.at });
                // (A rule that ended counts from its last time: look back over all of it then.)
                let back = if until.is_some_and(|u| u < at) || r.count.is_some() { day } else { at.div_euclid(DAY) - 800 };
                occurrences(day, r, back, at.div_euclid(DAY)).into_iter().map(|d| d * DAY + minute).filter(|m| *m <= at && until.is_none_or(|u| *m <= u)).next_back()
            }
        };
        if let Some(o) = onset.filter(|o| *o <= at) {
            if last.is_none_or(|l| o >= l.0) {
                last = Some((o, s.after));
            }
        }
    }
    last.map(|l| l.1).or_else(|| zone.iter().min_by_key(|s| s.from).map(|s| s.before)).unwrap_or(0)
}

fn month_length(y: i32, m: u32) -> i64 {
    let next = if m == 12 { Date { y: y + 1, m: 1, d: 1 } } else { Date { y, m: m + 1, d: 1 } };
    days(next) - days(Date { y, m, d: 1 })
}

/// The days (since 1970) from `low` to `high` a rule that starts on day `start` falls on.
fn occurrences(start: i64, rule: &Rule, low: i64, high: i64) -> Vec<i64> {
    let first = from_days(start);
    let step = rule.step.max(1);
    // Straight to the days asked for, unless it has to be counted from the start.
    let gone = if rule.count.is_some() { 0 } else { (low - start).max(0) };
    let mut k = match rule.every {
        Every::Day => gone / step,
        Every::Week => gone / 7 / step,
        Every::Month => gone / 31 / step,
        Every::Year => gone / 366 / step,
    };
    k = (k - 1).max(0);
    let month = |y: i32, m: u32| -> Vec<i64> {
        let (one, long) = (days(Date { y, m, d: 1 }), month_length(y, m));
        let on = |d: i64| -> bool {
            rule.weekdays.is_empty() || {
                let day = weekday(from_days(one + d - 1));
                rule.weekdays.iter().any(|(nth, w)| {
                    *w == day && match nth {
                        0 => true,
                        n if *n > 0 => (d - 1) / 7 + 1 == *n,
                        n => (long - d) / 7 + 1 == -n,
                    }
                })
            }
        };
        let wanted = |d: i64| match (rule.month_days.is_empty(), rule.weekdays.is_empty()) {
            (true, true) => d == first.d as i64,
            (true, false) => true,
            _ => rule.month_days.iter().any(|m| if *m > 0 { *m == d } else { long + 1 + m == d }),
        };
        (1..=long).filter(|d| wanted(*d) && on(*d)).map(|d| one + d - 1).collect()
    };
    let mut out = Vec::new();
    let mut counted = 0;
    // (Never for ever: a rule may ask for a 31st of February.)
    for _ in 0..50_000 {
        let (mut set, begins): (Vec<i64>, i64) = match rule.every {
            Every::Day => {
                let d = start + k * step;
                let date = from_days(d);
                let long = month_length(date.y, date.m);
                let fits = (rule.weekdays.is_empty() || rule.weekdays.iter().any(|w| w.1 == weekday(date)))
                    && (rule.months.is_empty() || rule.months.contains(&date.m))
                    && (rule.month_days.is_empty() || rule.month_days.iter().any(|m| *m == date.d as i64 || long + 1 + m == date.d as i64));
                (if fits { vec![d] } else { Vec::new() }, d)
            }
            Every::Week => {
                let week = start - ((weekday(first) + 7 - rule.week_start) % 7) as i64 + k * step * 7;
                let on = |w: usize| if rule.weekdays.is_empty() { w == weekday(first) } else { rule.weekdays.iter().any(|x| x.1 == w) };
                ((week..week + 7).filter(|d| on(weekday(from_days(*d))) && (rule.months.is_empty() || rule.months.contains(&from_days(*d).m))).collect(), week)
            }
            Every::Month => {
                let n = first.y as i64 * 12 + first.m as i64 - 1 + k * step;
                let (y, m) = (n.div_euclid(12) as i32, n.rem_euclid(12) as u32 + 1);
                (if rule.months.is_empty() || rule.months.contains(&m) { month(y, m) } else { Vec::new() }, days(Date { y, m, d: 1 }))
            }
            Every::Year => {
                let y = first.y + (k * step) as i32;
                let mut months = if rule.months.is_empty() { vec![first.m] } else { rule.months.clone() };
                months.sort_unstable();
                (months.into_iter().flat_map(|m| month(y, m)).collect(), days(Date { y, m: 1, d: 1 }))
            }
        };
        if begins > high {
            break;
        }
        if !rule.pick.is_empty() {
            let n = set.len() as i64;
            set = (0..n).filter(|i| rule.pick.iter().any(|p| *p == i + 1 || n + p == *i)).map(|i| set[i as usize]).collect();
        }
        for d in set.into_iter().filter(|d| *d >= start) {
            counted += 1;
            if rule.count.is_some_and(|c| counted > c) || d > high {
                return out;
            }
            if d >= low {
                out.push(d);
            }
        }
        k += 1;
    }
    out
}

/// "20261224T093000Z", "20261224".
fn when(value: &str, zone: Option<&str>) -> Option<When> {
    let v = value.trim();
    let n = |a: usize, b: usize| v.get(a..b)?.parse::<i64>().ok();
    let date = Date { y: n(0, 4)? as i32, m: n(4, 6)? as u32, d: n(6, 8)? as u32 };
    if !(1..=12).contains(&date.m) || !(1..=31).contains(&date.d) {
        return None;
    }
    let day = days(date) * DAY;
    if v.len() < 13 {
        return Some(When { at: day, clock: Clock::None });
    }
    let at = day + n(9, 11)? * 60 + n(11, 13)?;
    let clock = match zone {
        _ if v.ends_with('Z') => Clock::World,
        Some(z) => Clock::Zone(z.to_string()),
        None => Clock::Here,
    };
    Some(When { at, clock })
}

/// "+0300", in minutes.
fn offset(value: &str) -> Option<i64> {
    let v = value.trim();
    let (sign, v) = (if v.starts_with('-') { -1 } else { 1 }, v.trim_start_matches(['+', '-']));
    Some(sign * (v.get(0..2)?.parse::<i64>().ok()? * 60 + v.get(2..4)?.parse::<i64>().ok()?))
}

/// "P1DT2H30M", in minutes.
fn duration(value: &str) -> Option<i64> {
    let (mut total, mut n) = (0, 0);
    for c in value.trim().trim_start_matches(['+', '-']).chars() {
        match c {
            '0'..='9' => n = n * 10 + c as i64 - '0' as i64,
            'P' | 'T' => {}
            _ => {
                total += n * match c {
                    'W' => 7 * DAY,
                    'D' => DAY,
                    'H' => 60,
                    'M' => 1,
                    'S' => 0,
                    _ => return None,
                };
                n = 0;
            }
        }
    }
    Some(total)
}

fn rule(value: &str) -> Option<Rule> {
    let parts: HashMap<String, &str> = value.trim().split(';').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_ascii_uppercase(), v)).collect();
    let numbers = |k: &str| -> Vec<i64> { parts.get(k).map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).unwrap_or_default() };
    let day = |v: &str| ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|d| v.trim().to_ascii_uppercase().ends_with(d));
    Some(Rule {
        every: match parts.get("FREQ")?.to_ascii_uppercase().as_str() {
            "DAILY" => Every::Day,
            "WEEKLY" => Every::Week,
            "MONTHLY" => Every::Month,
            "YEARLY" => Every::Year,
            _ => return None,
        },
        step: numbers("INTERVAL").first().copied().unwrap_or(1),
        count: numbers("COUNT").first().map(|c| (*c).max(0) as usize),
        until: parts.get("UNTIL").and_then(|u| when(u, None)),
        weekdays: parts.get("BYDAY").map(|v| v.split(',').filter_map(|d| Some((d.trim().get(..d.trim().len().checked_sub(2)?)?.parse().unwrap_or(0), day(d)?))).collect()).unwrap_or_default(),
        month_days: numbers("BYMONTHDAY"),
        months: numbers("BYMONTH").into_iter().filter(|m| (1..=12).contains(m)).map(|m| m as u32).collect(),
        pick: numbers("BYSETPOS"),
        week_start: parts.get("WKST").and_then(|d| day(d)).unwrap_or(0),
    })
}

/// A line's name, its time zone if it gives one, and its value.
fn split(line: &str) -> Option<(String, Option<String>, &str)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|(_, c)| {
        quoted ^= *c == '"';
        *c == ':' && !quoted
    })?.0;
    let mut parts = line[..colon].split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let zone = parts.filter_map(|p| p.split_once('=')).find(|(k, _)| k.eq_ignore_ascii_case("TZID")).map(|(_, v)| v.trim_matches('"').to_string());
    Some((name, zone, &line[colon + 1..]))
}

fn words(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse(text: &str) -> (Vec<Entry>, HashMap<String, Vec<Shift>>) {
    // A long line goes on in the next, which starts with a space.
    let mut lines: Vec<String> = Vec::new();
    for l in text.lines() {
        match (l.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(l.to_string()),
        }
    }
    let (mut entries, mut zones) = (Vec::new(), HashMap::<String, Vec<Shift>>::new());
    let mut inside: Vec<String> = Vec::new();
    let (mut e, mut zone, mut shift) = (Entry::default(), String::new(), Shift { from: 0, rule: None, before: 0, after: 0 });
    for line in &lines {
        let Some((name, tz, value)) = split(line) else { continue };
        let what = value.trim().to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" => {
                match what.as_str() {
                    "VEVENT" => e = Entry::default(),
                    "STANDARD" | "DAYLIGHT" => shift = Shift { from: 0, rule: None, before: 0, after: 0 },
                    _ => {}
                }
                inside.push(what);
                continue;
            }
            "END" => {
                inside.pop();
                match what.as_str() {
                    "VEVENT" => entries.push(std::mem::take(&mut e)),
                    "STANDARD" | "DAYLIGHT" => zones.entry(zone.clone()).or_default().push(std::mem::replace(&mut shift, Shift { from: 0, rule: None, before: 0, after: 0 })),
                    _ => {}
                }
                continue;
            }
            _ => {}
        }
        match (inside.last().map(String::as_str), name.as_str()) {
            (Some("VTIMEZONE"), "TZID") => zone = value.trim().to_string(),
            (Some("STANDARD" | "DAYLIGHT"), _) => match name.as_str() {
                "DTSTART" => shift.from = when(value, None).map_or(0, |w| w.at),
                "RRULE" => shift.rule = rule(value),
                "TZOFFSETFROM" => shift.before = offset(value).unwrap_or(0),
                "TZOFFSETTO" => shift.after = offset(value).unwrap_or(0),
                _ => {}
            },
            (Some("VEVENT"), _) => match name.as_str() {
                "UID" => e.uid = value.trim().to_string(),
                "SUMMARY" => e.title = words(value),
                "LOCATION" => e.place = words(value),
                "DTSTART" => e.start = when(value, tz.as_deref()),
                "DTEND" => e.end = when(value, tz.as_deref()),
                "DURATION" => e.lasts = duration(value),
                "RRULE" => e.rule = rule(value),
                "EXDATE" => e.except.extend(value.split(',').filter_map(|v| when(v, tz.as_deref()))),
                "RECURRENCE-ID" => e.instead_of = when(value, tz.as_deref()),
                "STATUS" => e.cancelled = what == "CANCELLED",
                _ => {}
            },
            _ => {}
        }
    }
    (entries, zones)
}

/// "10 – 10:30AM", or "10:00 – 10:30" by a 24-hour clock.
pub fn span(start: i64, end: i64, whole_day_clock: bool) -> String {
    let part = |at: i64| (at.rem_euclid(DAY) / 60, at.rem_euclid(DAY) % 60);
    let show = |at: i64, half: bool| {
        let (h, m) = part(at);
        if whole_day_clock {
            return format!("{h:02}:{m:02}");
        }
        let minutes = if m == 0 { String::new() } else { format!(":{m:02}") };
        format!("{}{minutes}{}", (h + 11) % 12 + 1, if !half { "" } else if h < 12 { "AM" } else { "PM" })
    };
    if end <= start {
        return show(start, true);
    }
    let same_half = part(start).0 / 12 == part(end).0 / 12 && end - start < DAY;
    format!("{} \u{2013} {}", show(start, !same_half), show(end, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZONES: &str = "BEGIN:VTIMEZONE\nTZID:Central\nBEGIN:STANDARD\nDTSTART:16011028T030000\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:16010325T020000\nRRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nEND:DAYLIGHT\nEND:VTIMEZONE\n";

    fn day(y: i32, m: u32, d: u32) -> i64 {
        days(Date { y, m, d })
    }

    /// What's on that day: titles and spans, with the clock here 3 hours ahead of the world's.
    fn on(events: &str, y: i32, m: u32, d: u32) -> Vec<(String, String)> {
        let text = format!("BEGIN:VCALENDAR\n{ZONES}{events}END:VCALENDAR\n");
        read(&text, 0, day(y, m, d), 1, &|w| w + 180).into_iter().map(|e| (e.title, if e.all_day { "all day".into() } else { span(e.start, e.end, false) })).collect()
    }

    fn event(lines: &str) -> String {
        format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\n{lines}\nEND:VEVENT\n")
    }

    fn times(events: &str, y: i32, m: u32, d: u32) -> Vec<String> {
        on(events, y, m, d).into_iter().map(|e| e.1).collect()
    }

    #[test]
    fn times_by_any_clock_show_as_here() {
        assert_eq!(times(&event("DTSTART:20261224T070000Z\nDTEND:20261224T073000Z"), 2026, 12, 24), ["10 \u{2013} 10:30AM"]);
        assert_eq!(times(&event("DTSTART:20261224T110000\nDURATION:PT2H"), 2026, 12, 24), ["11AM \u{2013} 1PM"]);
        // In winter that zone is an hour ahead of the world's time, in summer two.
        assert_eq!(times(&event("DTSTART;TZID=Central:20261224T100000\nDTEND;TZID=Central:20261224T110000"), 2026, 12, 24), ["12 \u{2013} 1PM"]);
        assert_eq!(times(&event("DTSTART;TZID=\"Central\":20260701T100000\nDTEND;TZID=Central:20260701T110000"), 2026, 7, 1), ["11AM \u{2013} 12PM"]);
        // Late there is tomorrow here.
        assert_eq!(times(&event("DTSTART:20261224T220000Z\nDTEND:20261224T230000Z"), 2026, 12, 25), ["1 \u{2013} 2AM"]);
    }

    #[test]
    fn whole_days_come_first_and_last_as_long_as_they_say() {
        let list = event("DTSTART:20261224T070000Z\nDTEND:20261224T073000Z") + "BEGIN:VEVENT\nUID:b\nSUMMARY:Trip\\, by\n  train\nDTSTART;VALUE=DATE:20261223\nDTEND;VALUE=DATE:20261225\nEND:VEVENT\n";
        assert_eq!(on(&list, 2026, 12, 24)[0], ("Trip, by train".to_string(), "all day".to_string()));
        assert!(times(&list, 2026, 12, 25).is_empty());
    }

    #[test]
    fn repeating_ones_come_back_on_their_days() {
        let weekly = event("DTSTART;TZID=Central:20200106T090000\nDTEND;TZID=Central:20200106T093000\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH");
        let fits = |d: u32| !times(&weekly, 2026, 12, d).is_empty();
        assert_eq!((14..=31).filter(|d| fits(*d)).collect::<Vec<_>>(), [14, 17, 28, 31]);
        let days_of = |rule: &str, m: u32| (1..=31).filter(|d| *d <= month_length(2026, m) as u32 && !times(&event(&format!("DTSTART:20250131T090000\nRRULE:{rule}")), 2026, m, *d).is_empty()).collect::<Vec<_>>();
        assert!(days_of("FREQ=MONTHLY", 2).is_empty());
        assert_eq!(days_of("FREQ=MONTHLY", 3), [31]);
        assert_eq!(days_of("FREQ=MONTHLY;BYMONTHDAY=-1", 2), [28]);
        assert_eq!(days_of("FREQ=MONTHLY;BYDAY=2TU", 12), [8]);
        assert_eq!(days_of("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", 10), [30]);
        assert_eq!(days_of("FREQ=YEARLY;BYMONTH=6;BYDAY=-1FR", 6), [26]);
    }

    #[test]
    fn repeating_ends_when_told() {
        let daily = |rule: &str| event(&format!("DTSTART:20261220T090000\nRRULE:FREQ=DAILY;{rule}"));
        let last = |rule: &str| (20..=31).filter(|d| !times(&daily(rule), 2026, 12, *d).is_empty()).max();
        assert_eq!(last("COUNT=3"), Some(22));
        assert_eq!(last("INTERVAL=3;COUNT=3"), Some(26));
        assert_eq!(last("UNTIL=20261224"), Some(24));
        assert_eq!(last("UNTIL=20261224T055959Z"), Some(23));
    }

    #[test]
    fn a_moved_or_cancelled_one_isnt_shown_twice() {
        let list = event("DTSTART:20261220T090000\nDTEND:20261220T100000\nRRULE:FREQ=DAILY\nEXDATE:20261223T090000") + &event("RECURRENCE-ID:20261224T090000\nDTSTART:20261224T150000\nDTEND:20261224T160000") + &event("RECURRENCE-ID:20261225T090000\nDTSTART:20261225T090000\nSTATUS:CANCELLED");
        assert_eq!(times(&list, 2026, 12, 22), ["9 \u{2013} 10AM"]);
        assert!(times(&list, 2026, 12, 23).is_empty());
        assert_eq!(times(&list, 2026, 12, 24), ["3 \u{2013} 4PM"]);
        assert!(times(&list, 2026, 12, 25).is_empty());
    }

    #[test]
    fn spans_read_like_a_clock() {
        assert_eq!(span(9 * 60 + 30, 10 * 60, false), "9:30 \u{2013} 10AM");
        assert_eq!(span(11 * 60, 13 * 60 + 30, false), "11AM \u{2013} 1:30PM");
        assert_eq!(span(16 * 60, 17 * 60 + 30, true), "16:00 \u{2013} 17:30");
        assert_eq!(span(0, 0, false), "12AM");
    }

    #[test]
    fn nonsense_shows_nothing() {
        for bad in ["", "<html>", "BEGIN:VEVENT\nDTSTART:2026\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART:20269924T990000\nEND:VEVENT", "END:VEVENT\nEND:X"] {
            assert!(read(bad, 0, 0, 40_000, &|w| w).iter().all(|e| e.title.is_empty()));
        }
    }
}
