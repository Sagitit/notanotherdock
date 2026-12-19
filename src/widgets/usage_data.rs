use serde_json::Value;

/// How long a reading of unknown length and no reset time stays on screen.
const MAX_AGE_WITHOUT_RESET: u64 = 20 * 60;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct UsageWindow {
    pub minutes: Option<u64>,
    pub used: f64,
    pub resets_at: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Snapshot {
    pub observed_at: u64,
    pub windows: Vec<UsageWindow>,
}

pub(super) fn codex_snapshot(result: &Value, observed_at: u64) -> Option<Snapshot> {
    let bucket = result["rateLimitsByLimitId"]["codex"].as_object().or_else(|| {
        let legacy = result["rateLimits"].as_object()?;
        legacy.get("limitId").and_then(Value::as_str).is_none_or(|id| id == "codex").then_some(legacy)
    })?;
    let windows = ["primary", "secondary"].into_iter().filter_map(|name| {
        let window = bucket.get(name)?;
        usage_window(&window["usedPercent"], &window["resetsAt"], window["windowDurationMins"].as_u64())
    });
    snapshot(observed_at, windows)
}

pub(super) fn claude_snapshot(json: &[u8], now: u64) -> Option<Snapshot> {
    let reading: Value = serde_json::from_slice(json).ok()?;
    let observed_at = reading["observed_at"].as_u64().filter(|&time| time > 0 && time <= now)?;
    let limits = &reading["rate_limits"];
    let windows = [("five_hour", 300), ("seven_day", 10_080)].into_iter().filter_map(|(name, minutes)| {
        let window = &limits[name];
        usage_window(&window["used_percentage"], &window["resets_at"], Some(minutes))
    });
    snapshot(observed_at, windows)
}

/// The Claude desktop app's own record of plan usage (its plan-usage-history.json): the newest
/// sample. It has the 5-hour and 7-day percentages but no reset times. Nothing secret is in it.
pub(super) fn claude_desktop_snapshot(json: &[u8], now: u64) -> Option<Snapshot> {
    let history: Value = serde_json::from_slice(json).ok()?;
    if history["version"].as_u64() != Some(2) {
        return None;
    }
    let latest = history["samples"].as_array()?.iter().filter(|sample| sample["t"].as_u64().is_some()).max_by_key(|sample| sample["t"].as_u64())?;
    // Milliseconds.
    let observed_at = latest["t"].as_u64().map(|t| t / 1000).filter(|&time| time > 0 && time <= now)?;
    let usage = &latest["u"];
    let windows = [("fh", 300), ("sd", 10_080)].into_iter().filter_map(|(key, minutes)| usage_window(&usage[key], &Value::Null, Some(minutes)));
    snapshot(observed_at, windows)
}

/// Claude's reply about the signed-in plan (`api/oauth/usage`): the 5-hour and 7-day windows,
/// each a percentage used and a reset time. A window it leaves empty is skipped.
pub(super) fn claude_api_snapshot(json: &[u8], observed_at: u64) -> Option<Snapshot> {
    let reply: Value = serde_json::from_slice(json).ok()?;
    let windows = [("five_hour", 300), ("seven_day", 10_080)].into_iter().filter_map(|(name, minutes)| {
        let window = reply.get(name)?;
        let reset = window["resets_at"].as_str().and_then(unix_from_rfc3339).map_or(Value::Null, Value::from);
        usage_window(&window["utilization"], &reset, Some(minutes))
    });
    snapshot(observed_at, windows)
}

/// Seconds since 1970 for an RFC 3339 time such as `2026-11-23T03:00:00.5+03:00`.
fn unix_from_rfc3339(text: &str) -> Option<u64> {
    let digits = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
    };
    let b = text.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    let (hour, minute, second) = (digits(11, 13)?, digits(14, 16)?, digits(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let end = fraction.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(fraction.len());
        if end == 0 {
            return None;
        }
        rest = &fraction[end..];
    }
    let offset = match rest.as_bytes() {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let hours: i64 = rest.get(1..3)?.parse().ok()?;
            let minutes: i64 = rest.get(4..6)?.parse().ok()?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let total = hours * 3600 + minutes * 60;
            if *sign == b'+' { total } else { -total }
        }
        _ => return None,
    };
    // Days from 1970-01-01 to the date (Howard Hinnant's days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second - offset).ok()
}

/// The newer of two readings (`first` if they're as old). A window with no reset time borrows
/// the other reading's while that time is still ahead: the window hasn't reset since.
pub(super) fn newest(first: Option<Snapshot>, second: Option<Snapshot>, now: u64) -> Option<Snapshot> {
    let (mut pick, other) = match (first, second) {
        (Some(a), Some(b)) if b.observed_at > a.observed_at => (b, Some(a)),
        (Some(a), b) => (a, b),
        (None, b) => (b?, None),
    };
    if let Some(other) = other {
        for window in pick.windows.iter_mut().filter(|w| w.resets_at.is_none()) {
            window.resets_at = other.windows.iter().find(|o| o.minutes == window.minutes).and_then(|o| o.resets_at).filter(|&reset| reset > now);
        }
    }
    Some(pick)
}

fn usage_window(used: &Value, reset: &Value, minutes: Option<u64>) -> Option<UsageWindow> {
    Some(UsageWindow {
        minutes: minutes.filter(|&duration| duration > 0),
        used: used.as_f64().filter(|time| (0.0..=100.0).contains(time))?,
        resets_at: reset.as_u64().filter(|&time| time > 0),
    })
}

fn snapshot(observed_at: u64, windows: impl Iterator<Item = UsageWindow>) -> Option<Snapshot> {
    let windows: Vec<_> = windows.collect();
    (!windows.is_empty()).then_some(Snapshot { observed_at, windows })
}

impl Snapshot {
    pub fn expires_at(&self, window: &UsageWindow) -> u64 {
        // Without a reset time, a reading stays (with its age) until its window must have reset
        // since: the Claude desktop app may not check again for hours.
        let lasts = window.minutes.map_or(MAX_AGE_WITHOUT_RESET, |minutes| minutes.saturating_mul(60));
        window.resets_at.unwrap_or(self.observed_at.saturating_add(lasts))
    }

    pub fn active(&self, now: u64) -> impl Iterator<Item = &UsageWindow> {
        self.windows.iter().filter(move |window| now < self.expires_at(window))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selects_the_codex_bucket_and_keeps_both_windows() {
        let payload = json!({
            "rateLimits": {"limitId": "codex", "primary": {"usedPercent": 5}},
            "rateLimitsByLimitId": {
                "codex": {
                    "limitId": "codex",
                    "primary": {"usedPercent": 0, "windowDurationMins": 300, "resetsAt": 2_000},
                    "secondary": {"usedPercent": 43, "windowDurationMins": 10_080, "resetsAt": 3_000}
                },
                "codex_other": {"limitId": "codex_other", "primary": {"usedPercent": 100}}
            }
        });
        assert_eq!(codex_snapshot(&payload, 1_000), Some(Snapshot {
            observed_at: 1_000,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 0.0, resets_at: Some(2_000) },
                UsageWindow { minutes: Some(10_080), used: 43.0, resets_at: Some(3_000) },
            ],
        }));
    }

    #[test]
    fn supports_a_codex_response_with_one_legacy_window() {
        let payload = json!({"rateLimits": {"primary": null, "secondary": {"usedPercent": 100, "resetsAt": null}}});
        assert_eq!(codex_snapshot(&payload, 1_000), Some(Snapshot {
            observed_at: 1_000,
            windows: vec![UsageWindow { minutes: None, used: 100.0, resets_at: None }],
        }));
    }

    #[test]
    fn keeps_only_claude_subscription_windows_and_observation_time() {
        let payload = br#"{
            "observed_at":1000,
            "rate_limits":{
                "five_hour":{"used_percentage":23.5,"resets_at":2000},
                "seven_day":{"used_percentage":41.2,"resets_at":3000},
                "spend_limit":{"used_percentage":99,"resets_at":3000}
            },
            "session_id":"ignore this"
        }"#;
        assert_eq!(claude_snapshot(payload, 1_100), Some(Snapshot {
            observed_at: 1_000,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 23.5, resets_at: Some(2_000) },
                UsageWindow { minutes: Some(10_080), used: 41.2, resets_at: Some(3_000) },
            ],
        }));
    }

    #[test]
    fn reads_the_newest_claude_desktop_sample() {
        let history = br#"{"version":2,"samples":[
            {"t":1000000,"org":"o","u":{"fh":50,"sd":7}},
            {"t":1200000,"org":"o","u":{"fh":10,"sd":0}},
            {"t":1100000,"org":"o","u":{"fh":80,"sd":9}}
        ]}"#;
        assert_eq!(claude_desktop_snapshot(history, 1_300), Some(Snapshot {
            observed_at: 1_200,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 10.0, resets_at: None },
                UsageWindow { minutes: Some(10_080), used: 0.0, resets_at: None },
            ],
        }));
        // A newer format, a sample from the future, or nothing usable: no reading.
        assert_eq!(claude_desktop_snapshot(br#"{"version":3,"samples":[{"t":1000000,"u":{"fh":1}}]}"#, 1_300), None);
        assert_eq!(claude_desktop_snapshot(br#"{"version":2,"samples":[{"t":9000000,"u":{"fh":1}}]}"#, 1_300), None);
        assert_eq!(claude_desktop_snapshot(br#"{"version":2,"samples":[{"t":1000000,"u":{"fh":101}}]}"#, 1_300), None);
    }

    #[test]
    fn reads_claude_plan_usage_with_reset_times() {
        let reply = br#"{
            "five_hour": {"utilization": 0.0, "resets_at": "2026-11-23T03:00:00Z"},
            "seven_day": {"utilization": 32.5, "resets_at": "2026-11-29T06:00:00.123456+03:00"},
            "seven_day_opus": {"utilization": 90, "resets_at": null}
        }"#;
        assert_eq!(claude_api_snapshot(reply, 1_000), Some(Snapshot {
            observed_at: 1_000,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 0.0, resets_at: Some(1_795_402_800) },
                UsageWindow { minutes: Some(10_080), used: 32.5, resets_at: Some(1_795_921_200) },
            ],
        }));
        // An empty window is left out; a bad reset time is dropped, not guessed.
        let partial = br#"{"five_hour": null, "seven_day": {"utilization": 24, "resets_at": "soon"}}"#;
        assert_eq!(claude_api_snapshot(partial, 1_000), Some(Snapshot {
            observed_at: 1_000,
            windows: vec![UsageWindow { minutes: Some(10_080), used: 24.0, resets_at: None }],
        }));
        assert_eq!(claude_api_snapshot(br#"{"five_hour": {"utilization": 120}}"#, 1_000), None);
        assert_eq!(claude_api_snapshot(b"not json", 1_000), None);
    }

    #[test]
    fn rfc3339_times_become_unix_seconds() {
        assert_eq!(unix_from_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_from_rfc3339("2000-02-29T12:00:00Z"), Some(951_825_600));
        assert_eq!(unix_from_rfc3339("2026-11-23T03:00:00-01:30"), Some(1_795_408_200));
        assert_eq!(unix_from_rfc3339("2026-11-23T03:00:00"), None);
        assert_eq!(unix_from_rfc3339("2026-13-23T03:00:00Z"), None);
        assert_eq!(unix_from_rfc3339("2026-11-23T03:00:00.Z"), None);
    }

    #[test]
    fn the_newer_reading_wins_and_borrows_reset_times_still_ahead() {
        let status_line = Snapshot {
            observed_at: 1_000,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 5.0, resets_at: Some(1_500) },
                UsageWindow { minutes: Some(10_080), used: 2.0, resets_at: Some(9_000) },
            ],
        };
        let desktop = Snapshot {
            observed_at: 1_600,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 12.0, resets_at: None },
                UsageWindow { minutes: Some(10_080), used: 3.0, resets_at: None },
            ],
        };
        // The 5-hour window reset at 1 500, so its old reset time isn't carried over.
        assert_eq!(newest(Some(status_line.clone()), Some(desktop.clone()), 1_700), Some(Snapshot {
            observed_at: 1_600,
            windows: vec![
                UsageWindow { minutes: Some(300), used: 12.0, resets_at: None },
                UsageWindow { minutes: Some(10_080), used: 3.0, resets_at: Some(9_000) },
            ],
        }));
        // An older desktop reading changes nothing.
        let old = Snapshot { observed_at: 900, ..desktop.clone() };
        assert_eq!(newest(Some(status_line.clone()), Some(old), 1_100), Some(status_line.clone()));
        assert_eq!(newest(None, Some(desktop.clone()), 1_700), Some(desktop));
        assert_eq!(newest(None, None, 1_700), None);
    }

    #[test]
    fn missing_and_invalid_usage_are_never_reported_as_zero() {
        let invalid = br#"{"observed_at":1000,"rate_limits":{"five_hour":{"used_percentage":101},"seven_day":{"used_percentage":null}}}"#;
        assert_eq!(claude_snapshot(invalid, 1_100), None);
        assert_eq!(claude_snapshot(br#"{"rate_limits":{"five_hour":{"used_percentage":0}}}"#, 1_100), None);
        assert_eq!(codex_snapshot(&json!({"rateLimits":{"primary":{"usedPercent":-1}}}), 1_100), None);
    }

    #[test]
    fn an_expired_window_is_never_displayed_as_current() {
        let snapshot = Snapshot {
            observed_at: 1_000,
            windows: vec![UsageWindow { minutes: Some(300), used: 99.0, resets_at: Some(2_000) }],
        };
        assert_eq!(snapshot.active(1_999).count(), 1);
        assert_eq!(snapshot.active(2_000).count(), 0);
    }

    #[test]
    fn a_reading_without_reset_stays_until_its_window_must_have_reset() {
        let payload = br#"{"observed_at":1000,"rate_limits":{"five_hour":{"used_percentage":42},"seven_day":{"used_percentage":7}}}"#;
        let snapshot = claude_snapshot(payload, 1000).unwrap();
        assert_eq!(snapshot.active(1000 + 5 * 3600 - 1).next().unwrap().resets_at, None);
        assert_eq!(snapshot.active(1000 + 5 * 3600).map(|w| w.minutes).collect::<Vec<_>>(), vec![Some(10_080)]);
        assert_eq!(snapshot.active(1000 + 7 * 86_400).count(), 0);
        let unknown = Snapshot { observed_at: 1000, windows: vec![UsageWindow { minutes: None, used: 1.0, resets_at: None }] };
        assert_eq!(unknown.active(1000 + 20 * 60).count(), 0);
    }
}
