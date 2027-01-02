//! A Mac "dynamic" wallpaper: one HEIC file holding several pictures, with notes saying when
//! each one shows (by the clock, by where the sun is, or light and dark). Only the notes are read
//! here; Windows unpacks the pictures.
//!
//! The notes are a binary property list, written in base64 into the file's XMP as
//! `apple_desktop:solar`, `apple_desktop:h24` or `apple_desktop:apr`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// When each picture shows. The numbers are places of pictures in the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    /// One picture, set like any other.
    #[default]
    Plain,
    /// From a time of day on (0 is midnight, 0.5 noon), earliest first.
    Hours(Vec<(f64, u32)>),
    /// The sun's height and compass direction (degrees) each picture was made for.
    Sun(Vec<(f64, f64, u32)>),
    /// Windows' light or dark mode.
    Looks { light: u32, dark: u32 },
}

/// Hours from noon that a file's pictures go by, on its morning and its evening side: sunrise and
/// sunset, and the sun 6 and 12 degrees under the horizon (first and last light, and real night).
const DAY: [(f64, [f64; 2]); 3] = [(-0.833, [5.5, 6.0]), (-6.0, [7.0, 7.5]), (-12.0, [8.5, 9.0])];

/// What decides which picture shows now.
#[derive(Clone, Copy)]
pub struct Now {
    /// Seconds since 1970.
    pub unix: u64,
    /// The time of day here, 0 to 1.
    pub day: f64,
    /// Latitude and longitude.
    pub place: (f64, f64),
    /// Whether the place is known. If not, it's only a guess from the clock.
    pub known: bool,
    pub dark: bool,
}

impl Now {
    fn later(self, secs: u64) -> Now {
        Now { unix: self.unix + secs, day: (self.day + secs as f64 / 86_400.0).rem_euclid(1.0), ..self }
    }

    /// The time of day to look up in a file that goes by the clock. Such files are drawn for one
    /// day, with the sun up at about 6:30 and down at 6. So that the evening's picture isn't still
    /// there at night in winter, or up long before the evening in summer, the real day is stretched
    /// onto that one. The clock itself where the place isn't known or the sun doesn't rise or set.
    fn file_day(&self) -> f64 {
        if !self.known {
            return self.day;
        }
        let (dec, hour) = sky(self.unix, self.place.1);
        let hour = (hour.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
        let (lat, evening) = (self.place.0.to_radians(), hour >= 0.0);
        // How far from noon (in degrees of the earth's turn) the sun gets to each height.
        let reach = |height: f64| (height.to_radians().sin() - lat.sin() * dec.sin()) / (lat.cos() * dec.cos());
        if !(-1.0..=1.0).contains(&reach(DAY[0].0)) {
            return self.day;
        }
        let (mut from, mut file) = (0.0, 0.0);
        let steps = DAY.iter().map(|(height, at)| (reach(*height).clamp(-1.0, 1.0).acos().to_degrees(), at[evening as usize]));
        for (to, at) in steps.chain([(180.0, 12.0)]) {
            if hour.abs() <= to && to > from {
                let off = file + (at - file) * (hour.abs() - from) / (to - from);
                return ((12.0 + if evening { off } else { -off }) / 24.0).rem_euclid(1.0);
            }
            (from, file) = (to, at);
        }
        self.day
    }
}

impl Plan {
    pub fn changes(&self) -> bool {
        *self != Plan::Plain
    }

    pub fn words(&self) -> &'static str {
        match self {
            Plan::Plain => crate::lang::t("one picture"),
            Plan::Hours(_) => crate::lang::t("changes with the time of day"),
            Plan::Sun(_) => crate::lang::t("changes with the sun"),
            Plan::Looks { .. } => crate::lang::t("follows light and dark mode"),
        }
    }

    /// The picture that shows at `now`.
    pub fn frame(&self, now: Now) -> u32 {
        match self {
            Plan::Plain => 0,
            // (Before the first time of the day, the last one is still up.)
            Plan::Hours(at) => {
                let day = now.file_day();
                at.iter().rev().find(|x| x.0 <= day + 1e-9).or(at.last()).map_or(0, |x| x.1)
            }
            Plan::Sun(at) => {
                let here = direction(sun(now.unix, now.place));
                let near = |x: &(f64, f64, u32)| direction((x.0, x.1)).iter().zip(here).map(|(a, b)| a * b).sum::<f64>();
                at.iter().max_by(|a, b| near(a).total_cmp(&near(b))).map_or(0, |x| x.2)
            }
            Plan::Looks { light, dark } => if now.dark { *dark } else { *light },
        }
    }

    /// The picture that stands for the file on the page: the one of the day.
    pub fn cover(&self) -> u32 {
        match self {
            Plan::Plain => 0,
            Plan::Hours(at) => at.iter().min_by(|a, b| (a.0 - 0.5).abs().total_cmp(&(b.0 - 0.5).abs())).map_or(0, |x| x.1),
            Plan::Sun(at) => at.iter().max_by(|a, b| a.0.total_cmp(&b.0)).map_or(0, |x| x.2),
            Plan::Looks { light, .. } => *light,
        }
    }

    /// Seconds until the picture next changes by the clock or the sun. None if it won't.
    pub fn next(&self, now: Now) -> Option<u64> {
        match self {
            Plan::Plain | Plan::Looks { .. } => None,
            Plan::Hours(at) if !now.known => {
                let up = self.frame(now);
                at.iter()
                    .filter(|x| x.1 != up)
                    .map(|x| ((x.0 - now.day).rem_euclid(1.0) * 86_400.0).ceil() as u64 + 1)
                    .min()
            }
            Plan::Hours(_) | Plan::Sun(_) => {
                let up = self.frame(now);
                (1..=2 * 24 * 60).map(|m| m * 60).find(|&secs| self.frame(now.later(secs)) != up)
            }
        }
    }

    /// Drops what points past the file's `count` pictures.
    pub fn within(self, count: u32) -> Plan {
        match self {
            Plan::Hours(mut at) => {
                at.retain(|x| x.1 < count);
                if at.is_empty() { Plan::Plain } else { Plan::Hours(at) }
            }
            Plan::Sun(mut at) => {
                at.retain(|x| x.2 < count);
                if at.is_empty() { Plan::Plain } else { Plan::Sun(at) }
            }
            Plan::Looks { light, dark } if light >= count || dark >= count => Plan::Plain,
            other => other,
        }
    }
}

/// How far north the sun stands at `unix`, and how far past noon it is at longitude `lon`, in
/// radians. (The astronomical almanac's short formula.)
fn sky(unix: u64, lon: f64) -> (f64, f64) {
    let d = unix as f64 / 86_400.0 - 10_957.5;
    let g = (357.529 + 0.985_600_28 * d).to_radians();
    let q = 280.459 + 0.985_647_36 * d;
    let l = (q + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let e = (23.439 - 0.000_000_36 * d).to_radians();
    let ra = (e.cos() * l.sin()).atan2(l.cos());
    let dec = (e.sin() * l.sin()).asin();
    (dec, ((18.697_374_558 + 24.065_709_824_419_08 * d) * 15.0 + lon).to_radians() - ra)
}

/// Where the sun is at `unix` seen from `place`: its height over the horizon and its compass
/// direction from north, in degrees.
pub fn sun(unix: u64, (lat, lon): (f64, f64)) -> (f64, f64) {
    let (dec, hour) = sky(unix, lon);
    let lat = lat.to_radians();
    let height = (lat.sin() * dec.sin() + lat.cos() * dec.cos() * hour.cos()).asin();
    let north = (-hour.sin()).atan2(dec.tan() * lat.cos() - lat.sin() * hour.cos());
    (height.to_degrees(), north.to_degrees().rem_euclid(360.0))
}

fn direction((height, north): (f64, f64)) -> [f64; 3] {
    let (h, n) = (height.to_radians(), north.to_radians());
    [h.cos() * n.cos(), h.cos() * n.sin(), h.sin()]
}

// ---------------------------------------------------------------- reading the notes

/// The notes of the file in `bytes`. Plain when it has none that can be read.
pub fn read(bytes: &[u8]) -> Plan {
    let get = |name: &str| note(bytes, name).and_then(|text| base64(&text)).and_then(|b| Value::read(&b));
    if let Some(list) = get("apple_desktop:solar").as_ref().and_then(|v| v.get("si")).and_then(Value::list) {
        let at: Vec<_> = list.iter().filter_map(|x| Some((x.number("a")?, x.number("z")?, x.index("i")?))).collect();
        if !at.is_empty() {
            return Plan::Sun(at);
        }
    }
    if let Some(list) = get("apple_desktop:h24").as_ref().and_then(|v| v.get("ti")).and_then(Value::list) {
        let mut at: Vec<_> = list.iter().filter_map(|x| Some((x.number("t")?.rem_euclid(1.0), x.index("i")?))).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !at.is_empty() {
            return Plan::Hours(at);
        }
    }
    if let Some(v) = get("apple_desktop:apr")
        && let (Some(light), Some(dark)) = (v.index("l"), v.index("d"))
    {
        return Plan::Looks { light, dark };
    }
    Plan::Plain
}

fn find(all: &[u8], what: &[u8]) -> Option<usize> {
    all.windows(what.len()).position(|w| w == what)
}

/// The text of the XMP tag `name`, written as an attribute or as an element.
fn note(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut from = 0;
    while let Some(k) = find(&bytes[from..], name.as_bytes()) {
        let rest = &bytes[from + k + name.len()..];
        from += k + name.len();
        let (text, end) = match rest {
            [b'=', quote @ (b'"' | b'\''), text @ ..] => (text, *quote),
            [b'>', text @ ..] => (text, b'<'),
            _ => continue,
        };
        return text.iter().take(100_000).position(|&c| c == end).map(|n| text[..n].to_vec());
    }
    None
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for &c in text.iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// What a binary property list holds, as far as the notes use it.
enum Value {
    Number(f64),
    List(Vec<Value>),
    Map(HashMap<String, Value>),
    Other,
}

impl Value {
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(m) => m.get(key),
            _ => None,
        }
    }
    fn list(&self) -> Option<&Vec<Value>> {
        match self {
            Value::List(l) => Some(l),
            _ => None,
        }
    }
    fn number(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Some(Value::Number(n)) if n.is_finite() => Some(*n),
            _ => None,
        }
    }
    fn index(&self, key: &str) -> Option<u32> {
        self.number(key).filter(|n| (0.0..1000.0).contains(n)).map(|n| n as u32)
    }

    fn read(b: &[u8]) -> Option<Value> {
        if !b.starts_with(b"bplist00") || b.len() < 40 {
            return None;
        }
        let tail = &b[b.len() - 32..];
        let list = List { b, offset: tail[6] as usize, reference: tail[7] as usize, table: int(&tail[24..32])? as usize };
        // (A list that names itself can't go on for ever.)
        list.object(int(&tail[16..24])? as usize, &mut 4000, 0)
    }
}

/// A big-endian whole number of up to eight bytes.
fn int(b: &[u8]) -> Option<u64> {
    (1..=8).contains(&b.len()).then(|| b.iter().fold(0, |n, &x| (n << 8) | x as u64))
}

struct List<'a> {
    b: &'a [u8],
    offset: usize,
    reference: usize,
    table: usize,
}

impl List<'_> {
    fn part(&self, from: usize, len: usize) -> Option<&[u8]> {
        self.b.get(from..from.checked_add(len)?)
    }

    fn object(&self, k: usize, left: &mut u32, deep: u32) -> Option<Value> {
        *left = left.checked_sub(1)?;
        // (The notes go three deep. A file that goes on and on would use up the thread's stack.)
        if deep > 8 {
            return None;
        }
        let mut at = int(self.part(self.table.checked_add(k.checked_mul(self.offset)?)?, self.offset)?)? as usize;
        let marker = *self.b.get(at)?;
        at += 1;
        let (kind, mut count) = (marker >> 4, (marker & 15) as usize);
        if count == 15 && matches!(kind, 0x4 | 0x5 | 0x6 | 0xA | 0xD) {
            let size = 1usize << (*self.b.get(at)? & 15).min(3);
            count = int(self.part(at + 1, size)?)? as usize;
            at += 1 + size;
        }
        if count > 4096 {
            return None;
        }
        let item = |from: usize, n: usize| int(self.part(from + n * self.reference, self.reference)?).map(|k| k as usize);
        Some(match kind {
            0x1 => Value::Number(int(self.part(at, 1 << count.min(3))?)? as i64 as f64),
            0x2 if count == 2 => Value::Number(f32::from_be_bytes(self.part(at, 4)?.try_into().ok()?) as f64),
            0x2 if count == 3 => Value::Number(f64::from_be_bytes(self.part(at, 8)?.try_into().ok()?)),
            0xA => Value::List((0..count).map(|n| self.object(item(at, n)?, left, deep + 1)).collect::<Option<_>>()?),
            0xD => {
                let mut map = HashMap::new();
                for n in 0..count {
                    let key = self.text(item(at, n)?)?;
                    map.insert(key, self.object(item(at, count + n)?, left, deep + 1)?);
                }
                Value::Map(map)
            }
            _ => Value::Other,
        })
    }

    fn text(&self, k: usize) -> Option<String> {
        let at = int(self.part(self.table.checked_add(k.checked_mul(self.offset)?)?, self.offset)?)? as usize;
        let marker = *self.b.get(at)?;
        (marker >> 4 == 0x5 && marker & 15 != 15).then(|| String::from_utf8_lossy(self.part(at + 1, (marker & 15) as usize).unwrap_or_default()).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: Now = Now { unix: 1_782_205_200, day: 0.5, place: (31.95, 35.93), known: false, dark: false };

    #[test]
    fn our_own_test_files_are_read() {
        let day = read(include_bytes!("../assets/test/day.heic"));
        assert_eq!(day, Plan::Hours(vec![(0.0, 0), (0.25, 1), (0.5, 2), (0.75, 3)]));
        let sun = read(include_bytes!("../assets/test/sun.heic"));
        assert!(matches!(&sun, Plan::Sun(at) if at.len() == 4 && at[2] == (60.0, 180.0, 2)));
        assert_eq!(read(include_bytes!("../assets/test/looks.heic")), Plan::Looks { light: 0, dark: 1 });
        assert_eq!(read(include_bytes!("../assets/test/plain.heic")), Plan::Plain);
        assert_eq!(read(b"apple_desktop:h24=\"YnBsaXN0MDA=\""), Plan::Plain);
    }

    #[test]
    fn notes_that_hold_themselves_are_left_alone() {
        // A list whose only item is itself.
        let mut b = b"bplist00".to_vec();
        b.extend([0xA1, 0x00, 0x08]);
        let table = 10u64;
        b.extend([0u8; 6]);
        b.extend([1, 1]);
        for n in [1u64, 0, table] {
            b.extend(n.to_be_bytes());
        }
        assert!(Value::read(&b).is_none());
    }

    #[test]
    fn the_clock_picks_the_picture_and_says_when_the_next_one_is() {
        let p = Plan::Hours(vec![(0.25, 1), (0.5, 2), (0.75, 3)]);
        assert_eq!(p.frame(NOON), 2);
        assert_eq!(p.frame(Now { day: 0.1, ..NOON }), 3);
        assert_eq!(p.next(NOON), Some(21_601));
        assert_eq!(p.cover(), 2);
    }

    #[test]
    fn a_clock_files_evening_ends_when_it_is_dark_outside() {
        // The site's Saltwater: sunset from 17:45, night from 19:30.
        let p = Plan::Hours([0.0, 5.0, 6.5, 8.5, 11.0, 15.5, 17.75, 19.5].iter().enumerate().map(|(i, h)| (h / 24.0, i as u32)).collect());
        // `unix` at midnight UTC, and how far ahead the clock is.
        let at = |midnight: u64, ahead: f64, place, time: f64| Now {
            unix: (midnight as f64 + (time - ahead) * 3600.0) as u64,
            day: time / 24.0,
            place,
            known: true,
            dark: false,
        };
        // 2 January 2027 in Amman: the sun rises at 7:38 and sets at 17:45.
        let amman = |time| at(1_798_848_000, 3.0, (31.95, 35.93), time);
        let seen: Vec<_> = [1.0, 7.4, 8.0, 12.5, 17.0, 17.75, 18.3, 18.63].iter().map(|&t| p.frame(amman(t))).collect();
        assert_eq!(seen, [0, 1, 2, 4, 5, 6, 7, 7]);
        assert_eq!(p.frame(Now { known: false, ..amman(18.63) }), 6);
        // The next change is found, and is a change.
        let wait = p.next(amman(17.75)).unwrap();
        assert!((10 * 60..45 * 60).contains(&wait), "{wait}");
        assert_eq!(p.frame(amman(17.75).later(wait)), 7);
        // 21 June 2027: still day at 18:30, and night at 21:00.
        let june = |time| at(1_813_536_000, 3.0, (31.95, 35.93), time);
        assert_eq!([12.5, 18.5, 19.7, 21.0].map(|t| p.frame(june(t))), [4, 5, 6, 7]);
        // South of the equator it's summer in January (Sydney, sunset at 20:10).
        let sydney = |time| at(1_798_848_000, 11.0, (-33.87, 151.21), time);
        assert_eq!([13.0, 18.0, 20.1, 21.5].map(|t| p.frame(sydney(t))), [4, 5, 6, 7]);
        // The sun doesn't rise: the clock decides.
        let north = at(1_798_848_000, 1.0, (78.2, 15.6), 12.0);
        assert_eq!(p.frame(north), 4);
        // Through a whole day every picture has its turn, in order.
        for (midnight, place) in [(1_798_848_000, (31.95, 35.93)), (1_813_536_000, (59.3, 18.1)), (1_798_848_000, (-33.87, 151.21))] {
            let mut now = Now { unix: midnight, day: 0.0, place, known: true, dark: false };
            let mut turns = 0;
            let end = now.unix + 86_400;
            while let Some(wait) = p.next(now) {
                now = now.later(wait);
                if now.unix > end { break }
                turns += 1;
            }
            assert!((7..=8).contains(&turns), "{place:?} {turns}");
        }
    }

    #[test]
    fn the_sun_is_where_it_should_be() {
        // 23 June 2026, 09:00 UTC: just before noon in Amman, the sun high in the south-east.
        let (height, north) = sun(NOON.unix, NOON.place);
        assert!((76.0..82.0).contains(&height), "{height}");
        assert!((100.0..180.0).contains(&north), "{north}");
        let p = Plan::Sun(vec![(-30.0, 0.0, 0), (60.0, 180.0, 1)]);
        assert_eq!(p.frame(NOON), 1);
        assert_eq!(p.frame(Now { unix: NOON.unix + 12 * 3600, ..NOON }), 0);
        let wait = p.next(NOON).unwrap();
        assert!((3600..12 * 3600).contains(&wait), "{wait}");
    }

    #[test]
    fn light_and_dark_follow_windows_and_missing_pictures_are_dropped() {
        let p = Plan::Looks { light: 0, dark: 1 };
        assert_eq!((p.frame(NOON), p.frame(Now { dark: true, ..NOON }), p.next(NOON)), (0, 1, None));
        assert_eq!(p.within(1), Plan::Plain);
    }
}
