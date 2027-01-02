//! Weather: the sky and temperature for the city typed in Settings, from Open-Meteo (free,
//! no key, no location prompt). Fetched on a thread of its own every 15 minutes, and again
//! when the city or the unit changes; when it can't update, the last reading stays, greyed.

use super::paint::{Face, measure, paint};
use super::{Ctx, Drawn, Widget, WidgetId};
use crate::cards::Ahead;
use crate::cards::signs::Sign;
use crate::config::WidgetsConfig;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use windows::UI::Composition::CompositionDrawingSurface;
use windows::core::*;

/// Now and today.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub temp: f32,
    pub code: u32,
    pub is_day: bool,
    pub high: f32,
    pub low: f32,
}

/// The hours and days to come (shown under the bar along the top).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Forecast {
    pub hours: Vec<Ahead>,
    pub days: Vec<Ahead>,
    /// What more the current reading says.
    pub now: Vec<(String, String)>,
}

/// The next hours and days in a forecast. `clock` and `weekday` put a time ("2026-12-23T19:00", the
/// city's own) and a date in words.
pub fn parse_ahead(json: &[u8], clock: impl Fn(&str) -> String, weekday: impl Fn(&str) -> String) -> Option<Forecast> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let now = v.get("current")?.get("time")?.as_str()?;
    let list = |group: &str, k: &str| v.get(group).and_then(|g| g.get(k)).and_then(|l| l.as_array()).cloned().unwrap_or_default();
    let num = |l: &[serde_json::Value], i: usize| l.get(i).and_then(|x| x.as_f64()).map(|x| x as f32);
    let (times, temps, codes, light) = (list("hourly", "time"), list("hourly", "temperature_2m"), list("hourly", "weather_code"), list("hourly", "is_day"));
    // (Written the same way, so the later one is also the larger text.)
    let first = times.iter().position(|t| t.as_str().is_some_and(|t| t > now))?;
    let unit = v.get("hourly_units").and_then(|u| u.get("wind_speed_10m")).and_then(|u| u.as_str()).map_or("km/h", |u| if u.starts_with("mp") { "mph" } else { "km/h" });
    let at = |group: &str, k: &str, i: usize| v.get(group).and_then(|g| g.get(k)).and_then(|l| l.get(i)).and_then(|x| x.as_f64()).map(|x| x as f32);
    let degrees_of = |label: &str, t: Option<f32>| t.map(|t| (label.to_string(), degrees(t)));
    let percent = |label: &str, p: Option<f32>| p.map(|p| (label.to_string(), format!("{p:.0}%")));
    let wind = |s: Option<f32>| s.map(|s| (crate::lang::t("Wind").to_string(), format!("{s:.0} {unit}")));
    let (feels, rain, humidity) = (crate::lang::t("Feels like"), crate::lang::t("Chance of rain"), crate::lang::t("Humidity"));
    let cur = |k: &str| v.get("current").and_then(|c| c.get(k)).and_then(|x| x.as_f64()).map(|x| x as f32);
    let now_more = [
        degrees_of(feels, cur("apparent_temperature")),
        // (The hour we're in.)
        percent(rain, first.checked_sub(1).and_then(|i| at("hourly", "precipitation_probability", i))),
        wind(cur("wind_speed_10m")),
        percent(humidity, cur("relative_humidity_2m")),
    ];
    let hours = (first..times.len()).take(6).filter_map(|i| {
        let t = num(&temps, i)?;
        let more = [
            degrees_of(feels, at("hourly", "apparent_temperature", i)),
            percent(rain, at("hourly", "precipitation_probability", i)),
            wind(at("hourly", "wind_speed_10m", i)),
            percent(humidity, at("hourly", "relative_humidity_2m", i)),
        ];
        Some(Ahead { name: clock(times[i].as_str()?), code: num(&codes, i)? as u32, day: num(&light, i)? != 0.0, low: t, high: t, more: more.into_iter().flatten().collect() })
    });
    let (dates, high, low, codes) = (list("daily", "time"), list("daily", "temperature_2m_max"), list("daily", "temperature_2m_min"), list("daily", "weather_code"));
    let days = (0..dates.len()).take(5).filter_map(|i| {
        let time = |label: &str, k: &str| {
            let t = v.get("daily").and_then(|d| d.get(k)).and_then(|l| l.get(i)).and_then(|x| x.as_str())?;
            Some((label.to_string(), clock(t)))
        };
        let more = [
            degrees_of(crate::lang::t("High"), num(&high, i)),
            degrees_of(crate::lang::t("Low"), num(&low, i)),
            percent(rain, at("daily", "precipitation_probability_max", i)),
            wind(at("daily", "wind_speed_10m_max", i)),
            time(crate::lang::t("Sunrise"), "sunrise"),
            time(crate::lang::t("Sunset"), "sunset"),
        ];
        Some(Ahead { name: if i == 0 { crate::lang::t("Today").into() } else { weekday(dates[i].as_str()?) }, code: num(&codes, i)? as u32, day: true, low: num(&low, i)?, high: num(&high, i)?, more: more.into_iter().flatten().collect() })
    });
    Some(Forecast { hours: hours.collect(), days: days.collect(), now: now_more.into_iter().flatten().collect() })
}

/// "2026-12-23T19:00" as Windows writes a time ("7 PM", "19:00").
fn hour_words(t: &str) -> String {
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    let Some(hour) = t.get(11..13).and_then(|h| h.parse::<u16>().ok()) else { return String::new() };
    let minute = t.get(14..16).and_then(|m| m.parse::<u16>().ok()).unwrap_or(0);
    let time = windows::Win32::Foundation::SYSTEMTIME { wHour: hour, wMinute: minute, wYear: 2026, wMonth: 1, wDay: 1, ..Default::default() };
    let mut buf = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&time), PCWSTR::null(), Some(&mut buf)) };
    let words = String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize]);
    // On a 12-hour clock "7:00 PM" is too long for its column.
    if words.len() > 5 { words.replacen(":00", "", 1) } else { words }
}

/// "2026-12-24" as a short weekday in Windows' language.
fn day_words(t: &str) -> String {
    use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
    let part = |r: std::ops::Range<usize>| t.get(r).and_then(|p| p.parse::<u16>().ok()).unwrap_or(1);
    let date = windows::Win32::Foundation::SYSTEMTIME { wYear: part(0..4), wMonth: part(5..7), wDay: part(8..10), ..Default::default() };
    let mut buf = [0u16; 32];
    let n = unsafe { GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(&date), w!("ddd"), Some(&mut buf), PCWSTR::null()) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

/// The first place found for a city: latitude, longitude and its name.
pub fn parse_place(json: &[u8]) -> Option<(f64, f64, String)> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let r = v.get("results")?.get(0)?;
    Some((r.get("latitude")?.as_f64()?, r.get("longitude")?.as_f64()?, r.get("name")?.as_str()?.to_string()))
}

/// The forecast's current temperature and sky, and today's high and low.
pub fn parse_now(json: &[u8]) -> Option<Weather> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let cur = v.get("current")?;
    let day = v.get("daily")?;
    let first = |k: &str| day.get(k)?.get(0)?.as_f64();
    Some(Weather {
        temp: cur.get("temperature_2m")?.as_f64()? as f32,
        code: cur.get("weather_code")?.as_u64()? as u32,
        is_day: match cur.get("is_day")?.as_u64()? {
            0 => false,
            1 => true,
            _ => return None,
        },
        high: first("temperature_2m_max")? as f32,
        low: first("temperature_2m_min")? as f32,
    })
}

/// A weather code (WMO) in words.
pub fn describe(code: u32) -> &'static str {
    match crate::cards::signs::sign(code) {
        Sign::Clear => crate::lang::t("Clear##sky"),
        Sign::MostlyClear => crate::lang::t("Mostly clear"),
        Sign::PartlyCloudy => crate::lang::t("Partly cloudy"),
        Sign::Cloudy => crate::lang::t("Cloudy"),
        Sign::Fog => crate::lang::t("Fog"),
        Sign::Drizzle => crate::lang::t("Drizzle"),
        Sign::Rain => crate::lang::t("Rain"),
        Sign::Snow => crate::lang::t("Snow"),
        Sign::Thunder => crate::lang::t("Thunderstorm"),
    }
}

/// Text made safe to put in a web address.
fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn place_url(city: &str) -> String {
    format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1", escape(city.trim()))
}

fn forecast_url(lat: f64, lon: f64, fahrenheit: bool) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code,is_day,apparent_temperature,relative_humidity_2m,wind_speed_10m&hourly=temperature_2m,weather_code,is_day,apparent_temperature,precipitation_probability,relative_humidity_2m,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,wind_speed_10m_max,sunrise,sunset&timezone=auto&forecast_days=5{}",
        if fahrenheit { "&temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "" }
    )
}

/// What the reader thread knows.
#[derive(Default)]
struct State {
    /// The city and unit wanted (set by the widget), and the ones last fetched for.
    want: (String, bool),
    got_for: (String, bool),
    place: Option<(f64, f64, String)>,
    now: Option<Weather>,
    ahead: Forecast,
    fetched: Option<Instant>,
    /// The last try failed.
    failed: bool,
    /// When the reading was fetched (seconds since 1970), failed tries in a row, and whether
    /// the last found no internet.
    got: i64,
    misses: u32,
    offline: bool,
    /// No such city.
    unknown: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WANTED: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// What the reader sleeps on, rung when the city or unit changes, or its widget can be seen again.
static BELL: super::Bell = super::Bell::new();

/// Has the reader look whether a fetch is due.
pub(super) fn wake() {
    BELL.ring();
}

const EVERY: Duration = Duration::from_secs(15 * 60);
/// A reading this old (seconds), and not replaceable, is shown greyed: four fetches' worth.
const OLD: i64 = 60 * 60;

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Greyed: nothing came last time, and there's no reading or it's an hour old.
fn is_old(failed: bool, has: bool, got: i64, now: i64) -> bool {
    failed && (!has || now - got >= OLD)
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut g = STATE.lock().ok()?;
    Some(f(g.get_or_insert_with(State::default)))
}

/// Where the weather's city is, once it has been looked up.
pub fn known_place() -> Option<(f64, f64)> {
    STATE.lock().ok()?.as_ref()?.place.as_ref().map(|p| (p.0, p.1))
}

impl State {
    /// How long until the next fetch (none: at once).
    fn due_in(&self, now: Instant) -> Duration {
        match self.fetched {
            Some(t) if self.want == self.got_for => {
                let every = if self.failed { super::retry_after(self.misses) } else { EVERY };
                every.saturating_sub(now.saturating_duration_since(t))
            }
            _ => Duration::ZERO,
        }
    }
}

/// Fetches when the city or unit changed, every 15 minutes, and sooner after a failure. In between,
/// and while nobody can see the weather, it sleeps.
fn start() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = std::thread::Builder::new().name("weather".into()).spawn(|| {
        loop {
            if WANTED.load(Ordering::SeqCst) == 0 && super::reader_leaves(&WANTED, &STARTED) {
                return;
            }
            let seen = super::seen(WidgetId::Weather);
            let (want, known, left) = with_state(|st| {
                let place = st.place.clone().filter(|_| st.want.0 == st.got_for.0);
                (st.want.clone(), place, Some(st.due_in(Instant::now())))
            })
            .unwrap_or_default();
            let left = left.filter(|_| seen && !want.0.trim().is_empty());
            if left.is_some_and(|l| l.is_zero()) {
                fetch(&want.0, want.1, known);
                crate::media::poke();
                continue;
            }
            BELL.wait(super::sleep_for(left));
        }
    });
    if started.is_err() {
        STARTED.store(false, Ordering::Relaxed);
    }
}

fn fetch(city: &str, fahrenheit: bool, known: Option<(f64, f64, String)>) {
    use crate::diagnostics::{self, NetworkStep, Operation, Outcome, StepIssue};
    let activity = diagnostics::begin_activity(Operation::Weather);
    let place = match known {
        Some(p) => Some(p),
        None => match crate::net::get_tracked(&place_url(city), 256 * 1024, "application/json", activity.as_ref(), NetworkStep::WeatherLocation) {
            Ok(body) => match parse_place(&body) {
                Some(p) => Some(p),
                None => {
                    diagnostics::step_issue(activity.as_ref(), StepIssue::UnknownLocation);
                    diagnostics::finish_activity(activity, Outcome::Unavailable);
                    with_state(|st| {
                        st.unknown = true;
                        st.now = None;
                        st.place = None;
                        st.fetched = Some(Instant::now());
                        st.got_for = (city.to_string(), fahrenheit);
                    });
                    return;
                }
            },
            Err(_) => None,
        },
    };
    let now = place.as_ref().and_then(|p| {
        let body = crate::net::get_tracked(&forecast_url(p.0, p.1, fahrenheit), 256 * 1024, "application/json", activity.as_ref(), NetworkStep::WeatherForecast).ok()?;
        let reading = parse_now(&body);
        if reading.is_none() {
            diagnostics::step_issue(activity.as_ref(), StepIssue::ForecastData);
        }
        Some((reading?, parse_ahead(&body, hour_words, day_words).unwrap_or_default()))
    });
    diagnostics::finish_activity(activity, Outcome::result(now.is_some()));
    let offline = now.is_none() && crate::status::network_now() == crate::status::Net::Offline;
    with_state(|st| {
        st.fetched = Some(Instant::now());
        st.unknown = false;
        match now {
            Some((w, ahead)) => {
                st.now = Some(w);
                st.ahead = ahead;
                st.place = place;
                st.failed = false;
                st.got = now_secs();
                st.misses = 0;
                st.got_for = (city.to_string(), fahrenheit);
            }
            None => {
                st.failed = true;
                st.misses = st.misses.saturating_add(1);
                st.offline = offline;
                if st.got_for != (city.to_string(), fahrenheit) {
                    st.ahead = Forecast::default();
                }
                // A different city: the old one's reading would be wrong.
                if st.got_for.0 != city {
                    st.now = None;
                    st.place = place;
                } else if st.got_for.1 != fahrenheit {
                    // Same city, other unit: show the reading it has, in the new unit.
                    if let Some(w) = st.now.as_mut() {
                        let conv = |t: f32| if fahrenheit { t * 9.0 / 5.0 + 32.0 } else { (t - 32.0) * 5.0 / 9.0 };
                        w.temp = conv(w.temp);
                        w.high = conv(w.high);
                        w.low = conv(w.low);
                    }
                }
                st.got_for = (city.to_string(), fahrenheit);
            }
        }
    });
}

/// What's shown.
#[derive(Clone, Default, PartialEq)]
struct Look {
    city: String,
    now: Option<Weather>,
    ahead: Forecast,
    stale: bool,
    offline: bool,
    got: i64,
    unknown: bool,
    fahrenheit: bool,
}

pub struct WeatherWidget {
    look: Look,
    /// With liquid glass its widgets are glass: so is the panel's card.
    glass: bool,
    /// The sky is moving behind it (see `cards::motion`), so it's drawn again and again.
    lively: bool,
    engine: Option<Rc<crate::gfx::Engine>>,
    /// Its parts gliding to their places as it's made wider or narrower.
    flow: super::flow::Flow,
}

impl Default for WeatherWidget {
    fn default() -> Self {
        WANTED.fetch_add(1, Ordering::SeqCst);
        WeatherWidget { look: Look::default(), glass: false, engine: None, flow: Default::default(), lively: false }
    }
}

impl Drop for WeatherWidget {
    fn drop(&mut self) {
        if WANTED.fetch_sub(1, Ordering::Relaxed) == 1 {
            BELL.ring();
        }
    }
}

/// "21°". (Just under zero is "0°", not "-0°".)
pub fn degrees(t: f32) -> String {
    format!("{:.0}\u{B0}", t.round() + 0.0)
}

/// How many of the hours ahead the widget has room for.
const HOURS: usize = 5;

/// What the widget draws of the hours ahead: each one's name, sky and temperature.
fn hours_drawn(hours: &[Ahead]) -> Vec<(&str, u32, bool, String)> {
    hours.iter().take(HOURS).map(|h| (h.name.as_str(), h.code, h.day, degrees(h.high))).collect()
}

impl WeatherWidget {
    /// Why a greyed reading is old.
    fn why(&self) -> String {
        let at = super::stocks::clock(self.look.got);
        if self.look.offline {
            crate::lang::tf("Old reading from {}: no internet connection", &[&at])
        } else {
            crate::lang::tf("Old reading from {}: the weather service isn't answering", &[&at])
        }
    }

    /// The words for the label and the widest view.
    fn words(&self) -> (String, String, String) {
        let l = &self.look;
        match l.now {
            Some(w) => {
                let deg = degrees;
                (deg(w.temp), describe(w.code).to_string(), format!("H {} L {}", deg(w.high), deg(w.low)))
            }
            None => (String::new(), String::new(), String::new()),
        }
    }
}

impl Widget for WeatherWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Weather
    }

    fn update(&mut self, cfg: &WidgetsConfig) -> bool {
        start();
        self.glass = cfg.liquid_widgets.trim().eq_ignore_ascii_case("glass");
        let want = (cfg.weather_city.trim().to_string(), cfg.weather_fahrenheit);
        let look = with_state(|st| {
            if st.want != want {
                st.want = want.clone();
                BELL.ring();
            }
            let fresh = st.got_for == want;
            Look {
                city: st.place.as_ref().filter(|_| fresh).map_or(want.0.clone(), |p| p.2.clone()),
                // A reading in the other unit or for another city isn't shown.
                now: st.now.filter(|_| fresh),
                ahead: if fresh { st.ahead.clone() } else { Forecast::default() },
                stale: is_old(st.failed, fresh && st.now.is_some(), st.got, now_secs()),
                offline: st.offline,
                got: st.got,
                unknown: st.unknown && fresh,
                fahrenheit: want.1,
            }
        });
        self.look = look.unwrap_or_default();
        true
    }

    fn moving(&self) -> bool {
        self.flow.moving(std::time::Instant::now())
    }

    fn key(&self, _ctx: &Ctx) -> String {
        let l = &self.look;
        let look = _ctx.cfg.dock_look();
        let first = l.ahead.hours.first().map(|h| &h.name);
        // (What's drawn of the hours ahead, in the looks that draw them.)
        let ahead = look.and(l.now).map(|n| (crate::cards::win::next_change(n.code, &l.ahead.hours), hours_drawn(&l.ahead.hours)));
        format!("{}|{:?}|{}|{}|{}|{first:?}|{ahead:?}|{}", l.city, l.now, l.stale, l.unknown, l.fahrenheit, look.map_or(0, crate::cards::win::chips::face))
    }

    fn lively(&self) -> bool {
        self.lively
    }

    /// (A sky behind words only drifts, so half as many pictures a second do.)
    fn sway_pace(&self, usual: u32) -> u32 {
        self.look.now.map_or(2 * usual, |w| crate::cards::motion::pace(w.code, 2 * usual))
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        self.engine = Some(ctx.gfx.engine());
        let s = ctx.s;
        let (pad, size) = (14.0 * s, 13.0 * s);
        let l = self.look.clone();
        let (temp, word, range) = self.words();
        // Without a reading: a short message in place of the temperature.
        let message = if l.city.is_empty() {
            Some(crate::lang::t("Set city"))
        } else if l.unknown {
            Some(crate::lang::t("City not found"))
        } else if l.now.is_none() {
            Some(if l.stale { crate::lang::t("Can't update") } else { crate::lang::t("Loading\u{2026}") })
        } else {
            None
        };
        let icon = "\u{1F321}\u{FE0F}";
        self.lively = message.is_none() && !l.stale && ctx.animate() && crate::cards::motion::now().is_some();
        if ctx.cfg.layout.dock_edge.side() && let Some(m) = message {
            self.flow.reset();
            let word = if l.unknown && !l.city.is_empty() { crate::lang::t("No city") } else if l.stale && !l.city.is_empty() { crate::lang::t("Offline") } else { m };
            return crate::cards::win::rail::notice(ctx, surface, crate::lang::t("Weather"), word);
        }
        if let (Some(look), Some(now), None) = (ctx.cfg.dock_look(), l.now, message) {
            use crate::cards::win::{chips, next_change};
            let chip = chips::Chip::Weather {
                code: now.code, day: now.is_day, temp: temp.clone(), word: word.clone(), old: l.stale,
                range: crate::lang::tf("High {}, low {}", &[&(degrees(now.high)), &(degrees(now.low))]),
                hint: next_change(now.code, &l.ahead.hours),
                brief: format!("H:{} L:{}", degrees(now.high), degrees(now.low)),
                ends: [degrees(now.high), degrees(now.low)],
                hours: l.ahead.hours.iter().take(HOURS).cloned().collect(),
            };
            let turn = chips::Turn { first: &mut 0, drawn_first: &mut 0, flow: &mut self.flow };
            return chips::draw(ctx, surface, look, &[chip], turn).map(|s| s.drawn);
        }
        let icon_w = 24.0 * s;
        let big = 16.0 * s;
        let main = message.map_or(temp.clone(), |m| m.to_string());
        let main_face = if message.is_some() { Face::Text } else { Face::Bold };
        let main_size = if message.is_some() { size } else { big };
        let main_w = measure(ctx, &main, main_face, main_size).ceil();
        let base = 2.0 * pad + icon_w + 8.0 * s + main_w;
        // Wider: the sky in words; widest: today's high and low and the city.
        let word_w = measure(ctx, &word, Face::Text, size).ceil();
        let extra_text = format!("{range} \u{B7} {}", l.city);
        let extra_w = measure(ctx, &extra_text, Face::Text, 11.5 * s).ceil();
        let with_word = base + 10.0 * s + word_w;
        let full = base + 10.0 * s + word_w.max(extra_w);
        let min = base.ceil();
        let natural = if message.is_some() { base } else { full };
        let max = natural.ceil().min(520.0 * s).max(min);
        let requested = ctx.width.unwrap_or(natural).clamp(min, max).round();
        let (w, level) = if message.is_some() { (requested, 0) }
            else { weather_size(requested, with_word, full, ctx.preferred_form) };
        let show_word = level >= 1;
        let show_extra = level >= 2;
        let alpha = if l.stale { 0.5 } else { 0.96 };
        // Its parts: 0 the icon, 1 the temperature, 2 the sky in words, 3 the high/low and city.
        // Made wider or narrower, they glide to their places, the words fading in or out.
        let used = if show_extra { full } else if show_word { with_word } else { base };
        let x0 = ((w - used) / 2.0 + pad).round();
        let tx = x0 + icon_w + 8.0 * s;
        let wx = tx + main_w + 10.0 * s;
        let c = w / 2.0;
        let mut target = vec![(0, x0 - c, 0.0), (1, tx - c, 0.0)];
        if show_extra {
            target.push((2, wx - c, -8.0 * s));
            target.push((3, wx - c, 9.0 * s));
        } else if show_word {
            target.push((2, wx - c, 0.0));
        }
        let parts = self.flow.at(&target, std::time::Instant::now(), ctx.animate(), s);
        paint(ctx, surface, w, |p| {
            let mid = (p.h / 2.0).round();
            for part in &parts {
                let (x, y, a) = (part.x + c, mid + part.y, part.a);
                match part.id {
                    0 if l.now.is_some() => l.now.map_or(Ok(()), |w| p.sign(w.code, w.is_day, x + 12.0 * s, y, 24.0 * s, if l.stale { 0.55 } else { 1.0 } * a)).map(|_| 0.0)?,
                    0 => p.text(icon, x, y, x + icon_w + 4.0 * s, Face::Emoji, 18.0 * s, p.ink(), if l.stale { 0.55 } else { 1.0 } * a)?,
                    1 => p.text(&main, x, y, x + main_w + 2.0 * s, main_face, main_size, p.ink(), alpha * a)?,
                    2 => p.text(&word, x, y, w - pad, Face::Text, size, p.ink(), alpha * a)?,
                    _ => p.text(&extra_text, x, y, w - pad, Face::Text, 11.5 * s, p.ink(), alpha * 0.65 * a)?,
                };
            }
            Ok(())
        })?;
        Ok(Drawn { w, zones: vec![[0.0, w]], min, max, form: if show_extra { 2 } else if show_word { 1 } else { 0 }, page: 0, eases: true, ..Default::default() })
    }

    fn brief(&self) -> super::Brief {
        use crate::symbols::Symbol;
        let symbol = match self.look.now {
            Some(w) => match w.code {
                0 | 1 if !w.is_day => Symbol::Moon,
                0 => Symbol::Sun,
                1 | 2 if w.is_day => Symbol::CloudSun,
                45 | 48 => Symbol::Fog,
                51..=67 | 80..=82 => Symbol::Rain,
                71..=77 | 85 | 86 => Symbol::Snow,
                95..=99 => Symbol::Storm,
                _ => Symbol::Cloud,
            },
            None => Symbol::CloudSun,
        };
        super::Brief { symbol: Some(symbol), text: self.words().0, more: self.look.now.iter().map(|_| super::Brief { text: self.words().1, ..Default::default() }).collect(), setup: self.look.city.is_empty() || self.look.unknown, ..Default::default() }
    }

    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>) {
        use crate::menu::Entry;
        let e = match self.look.now {
            Some(w) => {
                let (temp, word, _) = self.words();
                let card = crate::cards::Weather {
                    city: self.look.city.clone(),
                    temp,
                    word,
                    range: format!("H:{}  L:{}", degrees(w.high), degrees(w.low)),
                    code: w.code,
                    day: w.is_day,
                    hours: self.look.ahead.hours.clone(),
                    days: self.look.ahead.days.clone(),
                    note: self.look.stale.then(|| self.why()),
                    bare: self.glass,
                    more: self.look.ahead.now.clone(),
                    picked: crate::cards::weather_picked(),
                };
                let card = crate::cards::Card::Weather(card);
                let spots = card.spots();
                std::iter::once(Entry::Card { id: None, card }).chain(spots.into_iter().map(Entry::Spot)).collect()
            }
            None => vec![Entry::Header(self.look.city.clone()), Entry::Label(crate::lang::t("Waiting for the weather\u{2026}").into())],
        };
        (e, Some(crate::lang::t("Open the forecast")))
    }

    fn click(&mut self, _zone: usize) {
        let city = self.look.city.trim().to_string();
        if city.is_empty() || self.look.unknown {
            if let Some(e) = &self.engine {
                crate::settings::open_widget(e, crate::widgets::WidgetId::Weather);
            }
            return;
        }
        // The Windows Weather app if it's there, or the forecast in the browser.
        let app = crate::apps::has_app("bingweather:");
        if app {
            crate::apps::launch("bingweather:", "");
        } else {
            crate::apps::launch(&format!("https://www.bing.com/search?q=weather+{}", escape(&city)), "");
        }
    }

    fn tip(&self, _zone: usize) -> String {
        let l = &self.look;
        if l.city.is_empty() {
            return crate::lang::t("Weather: click to choose a city").into();
        }
        if l.unknown {
            return crate::lang::tf("Couldn't find \u{201C}{}\u{201D}: click to change it", &[&(l.city)]);
        }
        if l.now.is_none() {
            return crate::lang::tf("Weather for {}", &[&(l.city)]);
        }
        let (temp, word, range) = self.words();
        let mut t = format!("{word} \u{B7} {temp} \u{B7} {range} \u{B7} {}", l.city);
        if l.stale {
            t.push_str(&format!(" \u{B7} {}", self.why()));
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: &[u8] = br#"{"results":[{"id":292223,"name":"Dubai","latitude":25.07725,"longitude":55.30927,"elevation":7.0,"country":"United Arab Emirates","admin1":"Dubai"}],"generationtime_ms":0.6}"#;
    const NOW: &str = r#"{"latitude":25.0,"longitude":55.25,"current_units":{"temperature_2m":"C"},"current":{"time":"2026-12-09T03:00","interval":900,"temperature_2m":21.4,"weather_code":0,"is_day":0},"daily":{"time":["2026-12-09"],"temperature_2m_max":[26.1],"temperature_2m_min":[19.8]}}"#;

    #[test]
    fn just_under_zero_has_no_minus() {
        assert_eq!([-0.3, 0.3, -0.6, 21.4].map(degrees), ["0\u{B0}", "0\u{B0}", "-1\u{B0}", "21\u{B0}"]);
    }

    #[test]
    fn parse_place_dubai() {
        let (lat, lon, name) = parse_place(PLACE).unwrap();
        assert!((lat - 25.07725).abs() < 1e-6 && (lon - 55.30927).abs() < 1e-6);
        assert_eq!(name, "Dubai");
        assert_eq!(parse_place(br#"{"generationtime_ms":0.2}"#), None);
    }

    #[test]
    fn parse_now_reads_temp_code_daylight_high_low() {
        assert_eq!(parse_now(NOW.as_bytes()), Some(Weather { temp: 21.4, code: 0, is_day: false, high: 26.1, low: 19.8 }));
    }

    #[test]
    fn parse_rejects_garbage() {
        assert_eq!(parse_now(b"<html>"), None);
        assert_eq!(parse_place(b"<html>"), None);
    }

    #[test]
    fn describe_codes() {
        assert_eq!(describe(61), "Rain");
        assert_eq!(describe(95), "Thunderstorm");
        assert_eq!(describe(3), "Cloudy");
    }

    #[test]
    fn a_forecast_says_whether_its_day_for_the_sign() {
        let night = parse_now(NOW.as_bytes()).unwrap();
        let day = parse_now(NOW.replace(r#""is_day":0"#, r#""is_day":1"#).as_bytes()).unwrap();
        assert_eq!((night.is_day, day.is_day), (false, true));
        assert_eq!(describe(night.code), "Clear");
    }

    #[test]
    fn a_forecast_says_more_about_now_each_hour_and_each_day() {
        let json = br#"{"current":{"time":"2026-12-23T18:15","apparent_temperature":6.6,"relative_humidity_2m":71,"wind_speed_10m":12.4},
            "hourly_units":{"wind_speed_10m":"mp/h"},
            "hourly":{"time":["2026-12-23T18:00","2026-12-23T19:00"],"temperature_2m":[9,8],"weather_code":[0,61],"is_day":[0,0],
                "apparent_temperature":[7,5],"precipitation_probability":[10,80],"wind_speed_10m":[12,14],"relative_humidity_2m":[70,75]},
            "daily":{"time":["2026-12-23"],"temperature_2m_max":[12],"temperature_2m_min":[7],"weather_code":[61],
                "precipitation_probability_max":[90],"wind_speed_10m_max":[20],"sunrise":["2026-12-23T06:41"],"sunset":["2026-12-23T16:44"]}}"#;
        let ahead = parse_ahead(json, |t| t[11..].to_string(), |t| t.to_string()).unwrap();
        let values = |m: &[(String, String)]| m.iter().map(|x| x.1.clone()).collect::<Vec<_>>();
        assert_eq!(values(&ahead.now), ["7\u{b0}", "10%", "12 mph", "71%"]);
        assert_eq!(values(&ahead.hours[0].more), ["5\u{b0}", "80%", "14 mph", "75%"]);
        assert_eq!(values(&ahead.days[0].more), ["12\u{b0}", "7\u{b0}", "90%", "20 mph", "06:41", "16:44"]);
    }

    #[test]
    fn city_goes_into_the_address_safely() {
        assert_eq!(place_url("New York"), "https://geocoding-api.open-meteo.com/v1/search?name=New%20York&count=1");
        assert_eq!(place_url("Zürich&x"), "https://geocoding-api.open-meteo.com/v1/search?name=Z%C3%BCrich%26x&count=1");
    }

    #[test]
    fn the_reader_sleeps_until_a_fetch_is_due() {
        let now = Instant::now();
        let dubai = ("Dubai".to_string(), false);
        let mut st = State { want: dubai.clone(), ..Default::default() };
        assert!(st.due_in(now).is_zero(), "never fetched");
        (st.got_for, st.fetched) = (dubai, Some(now));
        assert_eq!(st.due_in(now), EVERY);
        assert_eq!(st.due_in(now + Duration::from_secs(60)), EVERY - Duration::from_secs(60));
        assert!(st.due_in(now + EVERY).is_zero());
        (st.failed, st.misses) = (true, 1);
        assert_eq!(st.due_in(now), super::super::retry_after(1), "sooner after a failure");
        st.want.1 = true;
        assert!(st.due_in(now).is_zero(), "at once in another unit");
    }

    #[test]
    fn an_hour_ahead_that_changes_is_drawn_again() {
        #[allow(clippy::needless_update)]
        let hour = |high: f32, code| Ahead { name: "7 PM".into(), code, day: true, high, ..Default::default() };
        let was = [hour(21.2, 1), hour(20.0, 1)];
        // The temperature or the sky of a later hour, which the hint about rain says nothing of.
        assert_ne!(hours_drawn(&was), hours_drawn(&[hour(21.2, 1), hour(18.0, 1)]));
        assert_ne!(hours_drawn(&was), hours_drawn(&[hour(21.2, 1), hour(20.0, 3)]));
        // Nothing seen changes: it isn't drawn for that.
        assert_eq!(hours_drawn(&was), hours_drawn(&[hour(21.4, 1), hour(20.1, 1)]));
        let more = [hour(21.2, 1), hour(21.2, 1), hour(21.2, 1), hour(21.2, 1), hour(21.2, 1), hour(3.0, 71)];
        assert_eq!(hours_drawn(&more), hours_drawn(&more[..5]));
    }

    #[test]
    fn a_reading_is_greyed_only_once_it_is_an_hour_old() {
        assert!(!is_old(true, true, 1000, 1000 + OLD - 1), "one missed fetch");
        assert!(is_old(true, true, 1000, 1000 + OLD));
        assert!(!is_old(false, true, 1000, 1000 + 10 * OLD), "about to be fetched");
        assert!(is_old(true, false, 0, 5));
    }
}

#[test]
fn preserved_detail_survives_longer_weather(){
    assert_eq!(weather_size(120.,150.,190.,Some(1)),(150.,1));
    assert_eq!(weather_size(120.,90.,115.,Some(1)),(120.,1));
    assert_eq!(weather_size(120.,150.,190.,None),(120.,0));
}

fn weather_size(width: f32, word: f32, full: f32, preferred: Option<u8>) -> (f32, u8) {
    let level = preferred.unwrap_or(if width + 0.5 >= full { 2 } else if width + 0.5 >= word { 1 } else { 0 });
    let required = match level { 0 => 0.0, 1 => word, _ => full };
    (width.max(required.ceil()), level)
}
