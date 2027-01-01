//! Stocks: price and today's change for the symbols set in Settings, from Yahoo Finance's
//! public chart data (no key; it may stop working one day). Fetched on a thread of its own:
//! every minute while a market is open, every 15 otherwise. When it can't update, the last
//! prices stay; one is greyed only once it's really out of date (see `Quote::fresh_until`).
//! Narrower than its quotes, it shows them one at a time, every 5 s.

use super::paint::{Face, measure, paint};
use super::{Ctx, Drawn, Widget, WidgetId};
use crate::config::WidgetsConfig;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::UI::Composition::CompositionDrawingSurface;
use windows::core::*;

/// The symbols in the setting: split on commas and spaces, upper-case, no repeats, at most 10.
pub fn symbols(setting: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in setting.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        let s = s.trim().to_uppercase();
        if !s.is_empty() && !out.contains(&s) && out.len() < 10 {
            out.push(s);
        }
    }
    out
}

/// One symbol's latest price.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub symbol: String,
    pub name: String,
    pub price: f64,
    pub change_pct: f64,
    pub market_open: bool,
    /// When the price is from (seconds since 1970).
    pub time: i64,
    /// The day's prices so far, and yesterday's last.
    pub points: Vec<f32>,
    pub before: f32,
    /// When it was fetched (seconds since 1970).
    pub got: i64,
    /// Until when it counts as up to date without another fetch: 15 minutes with the market
    /// open; closed, until 15 minutes into the next day of trading.
    pub fresh_until: i64,
    /// The last try for it failed. (In a widget's copy: and it's out of date, so shown greyed.)
    pub missed: bool,
}

/// How long a price is up to date with the market trading.
const FRESH: i64 = 15 * 60;

/// When the market next opens, as far as can be told from `start`, the trading day Yahoo gave.
/// (Holidays aren't known: a price is then greyed a day early, and only if fetching also fails.)
fn next_open(symbol: &str, start: i64, offset: i64, now: i64) -> i64 {
    // The days it's shut, 0 being Sunday: Friday and Saturday in Riyadh, Doha, Kuwait and Cairo.
    // (Tel Aviv trades Monday to Friday since 5 January 2026, and Dubai and Abu Dhabi do too.)
    let shut: [i64; 2] = if [".SR", ".QA", ".KW", ".CA"].iter().any(|x| symbol.ends_with(x)) { [5, 6] } else { [6, 0] };
    let mut at = start;
    // (1 January 1970 was a Thursday.)
    while at <= now || shut.contains(&(((at + offset).div_euclid(86_400) + 4).rem_euclid(7))) {
        at += 86_400;
    }
    at
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn parse_quote(json: &[u8]) -> Option<Quote> {
    parse_quote_at(json, now_secs())
}

/// A quote from the chart data, the market open or not at `now` (seconds since 1970).
pub fn parse_quote_at(json: &[u8], now: i64) -> Option<Quote> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let meta = v.get("chart")?.get("result")?.get(0)?.get("meta")?;
    let price = meta.get("regularMarketPrice")?.as_f64()?;
    let prev = meta.get("chartPreviousClose").or_else(|| meta.get("previousClose"))?.as_f64()?;
    let symbol = meta.get("symbol")?.as_str()?.to_string();
    let name = meta.get("longName").or_else(|| meta.get("shortName")).and_then(|n| n.as_str()).unwrap_or(&symbol).to_string();
    let regular = meta.get("currentTradingPeriod").and_then(|p| p.get("regular"));
    let at = |k: &str| regular.and_then(|r| r.get(k)).and_then(|t| t.as_i64());
    let market_open = matches!((at("start"), at("end")), (Some(a), Some(b)) if now >= a && now < b);
    let change_pct = if prev != 0.0 { (price - prev) / prev * 100.0 } else { 0.0 };
    let time = meta.get("regularMarketTime").and_then(|t| t.as_i64()).unwrap_or(now);
    let day = v["chart"]["result"][0]["indicators"]["quote"][0]["close"].as_array();
    let points = day.into_iter().flatten().filter_map(|p| p.as_f64()).map(|p| p as f32).collect();
    let offset = meta.get("gmtoffset").and_then(|t| t.as_i64()).unwrap_or(0);
    let fresh_until = FRESH + match at("start") {
        Some(start) if !market_open => next_open(&symbol, start, offset, now),
        _ => now,
    };
    Some(Quote { symbol, name, price, change_pct, market_open, time, points, before: prev as f32, got: now, fresh_until, missed: false })
}

/// A price, short: 2 decimals, none past 10,000 (with a thousands comma), 4 under 1.
pub fn price(p: f64) -> String {
    if p >= 10_000.0 {
        let whole = format!("{:.0}", p);
        let mut out = String::new();
        for (k, ch) in whole.chars().enumerate() {
            if k > 0 && (whole.len() - k) % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        out
    } else if p < 1.0 {
        format!("{p:.4}")
    } else {
        format!("{p:.2}")
    }
}

fn change(pct: f64) -> String {
    format!("{}{:.2}%", if pct >= 0.0 { "+" } else { "\u{2212}" }, pct.abs())
}

/// "15:32", local time.
pub(super) fn clock(secs: i64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (secs as u64 + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
    }
    format!("{:02}:{:02}", local.wHour, local.wMinute)
}

#[derive(Default)]
struct State {
    want: Vec<String>,
    quotes: Vec<Quote>,
    fetched: Option<Instant>,
    /// The symbols last fetched (a missing one is retried on the normal schedule, not at once).
    asked: Vec<String>,
    failed: bool,
    /// Failed tries in a row, and whether the last found no internet.
    misses: u32,
    offline: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WANTED: AtomicUsize = AtomicUsize::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
/// What the reader sleeps on, rung when there's something to fetch, or the turns start or stop.
static BELL: super::Bell = super::Bell::new();

/// Has the reader look whether a fetch or a turn is due.
pub(super) fn wake() {
    BELL.ring();
}

/// Sets one of these, waking the reader if that's a change.
fn set(what: &AtomicBool, to: bool) {
    if what.swap(to, Ordering::Relaxed) != to {
        BELL.ring();
    }
}

/// Shows one quote at a time: which one, and whether it should move on every 5 s.
static TURN: AtomicUsize = AtomicUsize::new(0);
static ROTATE: AtomicBool = AtomicBool::new(false);
/// The mouse wheel just moved them on: the next turn waits a little longer.
static SCROLLED: AtomicBool = AtomicBool::new(false);
/// They move on by themselves (see `stocks_scroll`), and the mouse is on the widget: not then.
static RESTORED: AtomicBool = AtomicBool::new(false);
static BY_ITSELF: AtomicBool = AtomicBool::new(true);
static HOVERED: AtomicBool = AtomicBool::new(false);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut g = STATE.lock().ok()?;
    Some(f(g.get_or_insert_with(State::default)))
}

impl State {
    /// How long until the next fetch (none: at once).
    fn due_in(&self, now: Instant) -> Duration {
        match self.fetched {
            Some(t) if self.want == self.asked => {
                let open = self.quotes.iter().any(|q| q.market_open);
                let every = if self.misses > 0 { super::retry_after(self.misses) } else if open { Duration::from_secs(60) } else { Duration::from_secs(15 * 60) };
                every.saturating_sub(now.saturating_duration_since(t))
            }
            _ => Duration::ZERO,
        }
    }
}

/// How long a quote stays before the next one's turn.
const TURN_TIME: Duration = Duration::from_secs(5);

/// When the quotes last moved on, or were held: the next turn is [`TURN_TIME`] later.
struct Turns {
    since: Instant,
    hovered: bool,
}

impl Turns {
    /// How long until the next turn (none: it's time), after what happened since the last look.
    fn due_in(&mut self, now: Instant, scrolled: bool, hovered: bool, resized: Option<Instant>) -> Duration {
        if scrolled {
            self.since = now + TURN_TIME;
        }
        // Not while the mouse is on it, and a whole turn once it's gone.
        if hovered || self.hovered {
            self.since = now;
        }
        self.hovered = hovered;
        // Not while a widget is being resized (the quote would change under the mouse), and a
        // little later still.
        if let Some(at) = resized {
            self.since = self.since.max(at + Duration::from_secs(2));
        }
        (self.since + TURN_TIME).saturating_duration_since(now)
    }
}

/// Fetches when it's due and moves the quotes on when it's their turn. In between, and while nobody
/// can see them, it sleeps.
fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let started = std::thread::Builder::new().name("stocks".into()).spawn(|| {
        let mut turns = Turns { since: Instant::now(), hovered: false };
        loop {
            if WANTED.load(Ordering::Relaxed) == 0 {
                STARTED.store(false, Ordering::Relaxed);
                return;
            }
            let seen = super::seen(WidgetId::Stocks);
            let (want, left) = with_state(|st| (st.want.clone(), Some(st.due_in(Instant::now())))).unwrap_or_default();
            let mut left = left.filter(|_| seen && !want.is_empty());
            if left.is_some_and(|l| l.is_zero()) {
                fetch(&want);
                crate::media::poke();
                left = with_state(|st| st.due_in(Instant::now()));
            }
            let hovered = HOVERED.load(Ordering::Relaxed);
            let turn = turns.due_in(Instant::now(), SCROLLED.swap(false, Ordering::Relaxed), hovered, super::resized_at());
            if !hovered && ROTATE.load(Ordering::Relaxed) && BY_ITSELF.load(Ordering::Relaxed) && !crate::motion::reduced() && super::dock_shown() {
                if turn.is_zero() {
                    turns.since = Instant::now();
                    TURN.fetch_add(1, Ordering::Relaxed);
                    crate::media::poke();
                }
                let turn = if turn.is_zero() { TURN_TIME } else { turn };
                left = Some(left.map_or(turn, |l| l.min(turn)));
            }
            BELL.wait(super::sleep_for(left));
        }
    });
    if started.is_err() {
        STARTED.store(false, Ordering::Relaxed);
    }
}

fn fetch(want: &[String]) {
    use crate::diagnostics::{self, Operation, Outcome};
    let activity = diagnostics::begin_activity(Operation::Stocks);
    let mut got = Vec::new();
    let mut missed = Vec::new();
    for sym in want {
        let url = format!("https://query1.finance.yahoo.com/v8/finance/chart/{}?range=1d&interval=15m", sym.replace('^', "%5E"));
        match crate::net::get(&url, 512 * 1024, "application/json").ok().and_then(|b| parse_quote(&b)) {
            Some(q) => got.push(Quote { symbol: sym.clone(), ..q }),
            None => missed.push(sym.clone()),
        }
    }
    diagnostics::finish_activity(activity, Outcome::result(missed.is_empty()));
    let offline = !missed.is_empty() && crate::status::network_now() == crate::status::Net::Offline;
    with_state(|st| {
        st.fetched = Some(Instant::now());
        st.asked = want.to_vec();
        // A symbol that never had a price is most likely mistyped: the others are still up to date.
        st.failed = got.is_empty() && !missed.is_empty() || missed.iter().any(|s| st.quotes.iter().any(|q| &q.symbol == s));
        st.misses = if st.failed { st.misses.saturating_add(1) } else { 0 };
        st.offline = offline;
        // Keep the last price of any that didn't come, in the order asked for.
        let mut old = std::mem::take(&mut st.quotes);
        old.iter_mut().for_each(|q| q.missed |= missed.contains(&q.symbol));
        st.quotes = want.iter().filter_map(|s| got.iter().chain(old.iter()).find(|q| &q.symbol == s).cloned()).collect();
    });
}

/// The quotes' charts in a number: another one when a chart is drawn another way.
fn charts(quotes: &[Quote]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for q in quotes {
        q.points.len().hash(&mut h);
        q.points.iter().for_each(|p| p.to_bits().hash(&mut h));
    }
    h.finish()
}

/// Why a greyed price is old.
fn why(q: &Quote, offline: bool) -> String {
    let at = clock(q.got);
    if offline {
        crate::lang::tf("Old price from {}: no internet connection", &[&at])
    } else {
        crate::lang::tf("Old price from {}: the price service isn't answering", &[&at])
    }
}

/// A quote picked in the panel: this and its place in the list.
const QUOTE: usize = 100;

fn open_quote(q: &Quote) {
    crate::apps::launch(&format!("https://finance.yahoo.com/quote/{}", q.symbol.replace('^', "%5E")), "");
}

pub struct StocksWidget {
    /// Not all of them are on show: the wheel moves them on.
    hidden: bool,
    quotes: Vec<Quote>,
    /// The last fetch failed (said when there's no price to show at all).
    stale: bool,
    offline: bool,
    want: usize,
    /// The quotes on show, and where each is (for clicks and labels).
    shown: Vec<usize>,
    turn: usize,
    /// Its quotes gliding to their places as it's made wider or narrower, and the first it last drew.
    flow: super::flow::Flow,
    drawn_first: usize,
}

impl Default for StocksWidget {
    fn default() -> Self {
        WANTED.fetch_add(1, Ordering::Relaxed);
        StocksWidget { quotes: Vec::new(), stale: false, offline: false, want: 0, shown: Vec::new(), turn: 0, flow: Default::default(), drawn_first: 0, hidden: false }
    }
}

impl Drop for StocksWidget {
    fn drop(&mut self) {
        if WANTED.fetch_sub(1, Ordering::Relaxed) == 1 {
            ROTATE.store(false, Ordering::Relaxed);
            HOVERED.store(false, Ordering::Relaxed);
            BELL.ring();
        }
    }
}

/// The left edges of the quotes on show (`widths`, in order), centred as a row in glass `w` wide.
pub(crate) fn places(widths: &[f32], w: f32, gap: f32) -> Vec<f32> {
    let used = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    let mut x = ((w - used) / 2.0).round();
    widths.iter().map(|cw| {
        let at = x;
        x += cw + gap;
        at
    }).collect()
}

/// Where a line `line` wide starts, to sit in the middle of a quote at `x`, `card` wide.
fn centred(x: f32, card: f32, line: f32) -> f32 {
    x + (card - line) / 2.0
}

impl Widget for StocksWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Stocks
    }

    fn update(&mut self, cfg: &WidgetsConfig) -> bool {
        start();
        let want = symbols(&cfg.stocks_symbols);
        set(&BY_ITSELF, cfg.stocks_scroll);
        // The one scrolled to last time is first again.
        if !RESTORED.swap(true, Ordering::Relaxed) && let Some(&first) = cfg.widget_first.get(WidgetId::Stocks.key()) {
            TURN.store(first, Ordering::Relaxed);
        }
        self.want = want.len();
        let got = with_state(|st| {
            if st.want != want {
                st.want = want.clone();
                BELL.ring();
            }
            (st.quotes.iter().filter(|q| want.contains(&q.symbol)).cloned().collect::<Vec<_>>(), st.failed, st.offline)
        });
        if let Some((mut quotes, stale, offline)) = got {
            let now = now_secs();
            quotes.iter_mut().for_each(|q| q.missed &= now >= q.fresh_until);
            self.quotes = quotes;
            self.stale = stale;
            self.offline = offline;
        }
        self.turn = TURN.load(Ordering::Relaxed);
        true
    }

    fn key(&self, ctx: &Ctx) -> String {
        let q: Vec<String> = self.quotes.iter().map(|q| format!("{}{}{:.3}{}{}{}", q.symbol, price(q.price), q.change_pct, q.market_open, q.name, q.missed)).collect();
        // (The day's chart, in the looks that draw it.)
        let charts = ctx.cfg.dock_look().filter(|l| *l != crate::config::WidgetStyle::Tiles).map(|_| charts(&self.quotes));
        format!("{}|{}|{}|{}|{charts:?}", q.join(","), self.stale, self.want, self.turn)
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        let s = ctx.s;
        let (pad, gap, size) = (14.0 * s, 18.0 * s, 13.0 * s);
        let message = if self.want == 0 {
            Some(crate::lang::t("Add symbols"))
        } else if self.quotes.is_empty() {
            Some(if self.stale { crate::lang::t("Can't update") } else { crate::lang::t("Loading\u{2026}") })
        } else {
            None
        };
        if ctx.cfg.layout.dock_edge.side() {
            self.flow.reset();
            self.shown.clear();
            // (The next one's price shows too once there's a second row.)
            self.hidden = message.is_none() && self.quotes.len() > 1 + usize::from(super::paint::rail_extra(ctx) >= 2);
            set(&ROTATE, self.hidden);
            if message.is_some() {
                let value = if self.want == 0 { crate::lang::t("Set up") } else if self.stale { crate::lang::t("Offline") } else { "…" };
                return super::paint::rail_tile(ctx, surface, crate::lang::t("Stocks"), Face::Text, value, 0);
            }
            let index = self.turn % self.quotes.len();
            self.shown.push(index);
            let q = &self.quotes[index];
            let colour = match (ctx.light, q.change_pct >= 0.) {
                (true, true) => (0.02, 0.38, 0.18),
                (true, false) => (0.75, 0.08, 0.10),
                (false, true) => (0.42, 0.94, 0.60),
                (false, false) => (1., 0.58, 0.54),
            };
            let delta = if q.missed { crate::lang::t("Stale").into() } else { change(q.change_pct) };
            let market = if q.market_open { crate::lang::t("Open") } else { crate::lang::t("Closed") };
            let next = &self.quotes[(index + 1) % self.quotes.len()];
            let next_price = price(next.price);
            let second = if self.quotes.len() > 1 { (next.symbol.as_str(), next_price.as_str()) }
                         else { (crate::lang::t("Company"), q.name.as_str()) };
            return super::paint::rail_details(ctx, surface, &q.symbol, Face::Bold, &price(q.price), index,
                super::paint::Detail::Change(&delta, if q.missed { (0.75, 0.58, 0.32) } else { colour }),
                &[(crate::lang::t("Market"), market), second]);
        }
        if let Some(m) = message {
            self.hidden = false;
            set(&ROTATE, false);
            // No quotes drawn: none can still be moving (or it would redraw every frame).
            self.flow.reset();
            let w = (2.0 * pad + measure(ctx, m, Face::Text, size)).ceil();
                paint(ctx, surface, w, |p| {
                p.text(m, pad, (p.h / 2.0).round(), w, Face::Text, size, p.ink(), 0.8)?;
                Ok(())
            })?;
            self.shown.clear();
            return Ok(Drawn { w, zones: vec![[0.0, w]], min: w, max: w, form: 0, page: 0, ..Default::default() });
        }
        if let Some(look) = ctx.cfg.dock_look() {
            use crate::cards::win::chips;
            let chips: Vec<_> = self.quotes.iter().map(|q| chips::Chip::Quote { symbol: q.symbol.clone(), price: price(q.price), change: change(q.change_pct), up: q.change_pct >= 0.0, points: q.points.clone(), old: q.missed }).collect();
            let mut first = self.turn % chips.len();
            let turn = chips::Turn { first: &mut first, drawn_first: &mut self.drawn_first, flow: &mut self.flow };
            let shown = chips::draw(ctx, surface, look, &chips, turn)?;
            // (Too narrow for them all, they take turns, from the one on show.)
            self.hidden = !shown.all;
            set(&ROTATE, self.hidden);
            self.shown = shown.items;
            return Ok(shown.drawn);
        }
        // Each quote: the symbol and price over the change.
        let card = |q: &Quote| {
            let top = measure(ctx, &q.symbol, Face::Bold, size) + 8.0 * s + measure(ctx, &price(q.price), Face::Text, size);
            top.max(measure(ctx, &change(q.change_pct), Face::Text, 11.5 * s)).ceil()
        };
        let widths: Vec<f32> = self.quotes.iter().map(card).collect();
        let widest = widths.iter().cloned().fold(0.0, f32::max);
        let min = (2.0 * pad + widest).ceil();
        let max = (2. * pad + widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32).ceil().min(520.0 * s).max(min);
        // Room for two side by side, whichever two are on show.
        let mut sorted = widths.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let natural: f32 = 2.0 * pad + sorted.iter().take(2).sum::<f32>() + if widths.len() > 1 { gap } else { 0.0 };
        let keep = super::pages::room_for(&widths, ctx.preferred_form.unwrap_or(0) as usize, pad, gap);
        let w = ctx.width.unwrap_or(natural).max(keep).clamp(min, max).round();
        // As many side by side as fit; if that's not all of them, as many as fit from the one
        // whose turn it is (they take turns every 5 s, and the mouse wheel moves them on).
        let n = self.quotes.len();
        let all = super::pages::shown(&widths, 0, w - 2.0 * pad, gap).len() == n;
        let rotate = !all;
        self.hidden = rotate;
        set(&ROTATE, rotate);
        let first = self.turn % n;
        self.shown = super::pages::shown(&widths, first, w - 2.0 * pad, gap);
        let fit = self.shown.len();
        let shown_w: Vec<f32> = self.shown.iter().map(|&k| widths[k]).collect();
        let spots = places(&shown_w, w, gap);
        // Moved on to other quotes (scrolled, or their turn): they slide in whole, so the parts
        // don't also move. Otherwise (made wider or narrower) each quote glides to its place.
        if first != self.drawn_first {
            self.flow.jump();
            self.drawn_first = first;
        }
        let target: Vec<(u32, f32, f32)> = self.shown.iter().zip(&spots).map(|(&k, x)| (k as u32, x - w / 2.0, 0.0)).collect();
        let parts = self.flow.at(&target, std::time::Instant::now(), ctx.animate(), s);
        let quotes = &self.quotes;
        paint(ctx, surface, w, |p| {
            let mid = (p.h / 2.0).round();
            for part in &parts {
                let k = part.id as usize;
                let (Some(q), Some(&cw)) = (quotes.get(k), widths.get(k)) else { continue };
                let (x, a) = (part.x + w / 2.0, if q.missed { 0.5 } else { 0.96 } * part.a);
                // Each line in the middle of its quote.
                let top = measure(ctx, &q.symbol, Face::Bold, size) + 8.0 * s + measure(ctx, &price(q.price), Face::Text, size);
                let tx = x + centred(0.0, cw, top).round();
                let sw = p.text(&q.symbol, tx, mid - 8.0 * s, x + cw, Face::Bold, size, p.ink(), a)?;
                p.text(&price(q.price), tx + sw + 8.0 * s, mid - 8.0 * s, x + cw + 2.0 * s, Face::Text, size, p.ink(), a * 0.85)?;
                let colour = if q.change_pct >= 0.0 { (0.33, 0.85, 0.47) } else { (1.0, 0.42, 0.4) };
                let colour = if q.missed { p.ink() } else { colour };
                let ch = change(q.change_pct);
                let cx = x + centred(0.0, cw, measure(ctx, &ch, Face::Text, 11.5 * s)).round();
                p.text(&ch, cx, mid + 9.0 * s, x + cw + 2.0 * s, Face::Text, 11.5 * s, colour, a)?;
            }
            Ok(())
        })?;
        Ok(Drawn { w, zones: vec![[0.0, w]], min, max, form: fit as u8, page: first as u32, eases: true, ..Default::default() })
    }

    fn moving(&self) -> bool {
        self.flow.moving(std::time::Instant::now())
    }

    fn first_item(&self) -> Option<usize> {
        (!self.quotes.is_empty()).then(|| self.turn % self.quotes.len())
    }

    fn hovered(&mut self, on: bool) {
        set(&HOVERED, on);
    }

    fn scroll(&mut self, steps: i32) -> bool {
        let n = self.quotes.len();
        if n < 2 || !self.hidden {
            return false;
        }
        let t = super::pages::scrolled(self.turn % n, n, steps);
        TURN.store(t, Ordering::Relaxed);
        self.turn = t;
        SCROLLED.store(true, Ordering::Relaxed);
        BELL.ring();
        true
    }

    fn brief(&self) -> super::Brief {
        // The first of your symbols; the rest are a turn of the wheel or a click away.
        let mut from_first = self.quotes.iter().cycle().skip(if self.quotes.is_empty() { 0 } else { self.turn % self.quotes.len() }).take(self.quotes.len());
        let text = from_first.next().map_or(String::new(), |q| format!("{} {}", q.symbol, change(q.change_pct)));
        super::Brief { symbol: Some(crate::symbols::Symbol::Stocks), text, more: from_first.map(|q| super::Brief { text: format!("{} {}", q.symbol, change(q.change_pct)), ..Default::default() }).collect(), setup: self.want == 0, ..Default::default() }
    }

    fn item(&self, _zone: usize) -> usize {
        self.shown.first().copied().unwrap_or(0)
    }

    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>) {
        use crate::menu::Entry;
        let mut e = vec![Entry::Header(crate::lang::t("Stocks").into())];
        e.extend(self.quotes.iter().enumerate().map(|(i, q)| Entry::Card {
            id: Some(QUOTE + i),
            card: crate::cards::Card::Quote {
                symbol: q.symbol.clone(),
                name: q.name.clone(),
                price: price(q.price),
                change: change(q.change_pct),
                up: q.change_pct >= 0.0,
                points: q.points.clone(),
                before: q.before,
            },
        }));
        if self.quotes.is_empty() {
            e.push(Entry::Label(crate::lang::t("Waiting for prices\u{2026}").into()));
        } else if let Some(q) = self.quotes.iter().find(|q| q.missed) {
            e.push(Entry::Label(why(q, self.offline)));
        }
        (e, None)
    }

    fn click(&mut self, _zone: usize) {
        if let Some(q) = self.shown.first().and_then(|&k| self.quotes.get(k)) {
            open_quote(q);
        }
    }

    /// Several: a click shows them all, each opening its own page.
    fn list(&self, open: bool) -> Option<Vec<crate::menu::Entry>> {
        (open || self.quotes.len() > 1).then(|| self.details().0)
    }

    fn picked(&mut self, id: usize) {
        if let Some(q) = id.checked_sub(QUOTE).and_then(|i| self.quotes.get(i)) {
            open_quote(q);
        }
    }

    fn tip(&self, _zone: usize) -> String {
        let on_show: Vec<&Quote> = self.shown.iter().filter_map(|&k| self.quotes.get(k)).collect();
        let mut t = match on_show[..] {
            [] => return if self.want == 0 { crate::lang::t("Stocks: add symbols in Settings").into() } else { crate::lang::t("Stocks").into() },
            [q] => crate::lang::tf("{} \u{B7} {} \u{B7} {} \u{B7} as of {}", &[&(q.name), &(price(q.price)), &(change(q.change_pct)), &(clock(q.time))]),
            _ => on_show.iter().map(|q| format!("{} {} {}", q.symbol, price(q.price), change(q.change_pct))).collect::<Vec<_>>().join(" \u{B7} "),
        };
        if let Some(q) = on_show.iter().find(|q| q.missed) {
            // (With several on show, which one.)
            if on_show.len() > 1 {
                t.push_str(&format!(" \u{B7} {}", q.symbol));
            }
            t.push_str(&format!(" \u{B7} {}", why(q, self.offline)));
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAPL: &[u8] = br#"{"chart":{"result":[{"meta":{"currency":"USD","symbol":"AAPL","regularMarketPrice":110.0,"chartPreviousClose":100.0,"longName":"Apple Inc.","shortName":"Apple Inc.","regularMarketTime":1765300000,"currentTradingPeriod":{"pre":{"start":1765270800,"end":1765290600},"regular":{"start":1765290600,"end":1765314000}}},"timestamp":[1765300000],"indicators":{"quote":[{}]}}],"error":null}}"#;

    #[test]
    fn the_quotes_on_show_stand_in_the_middle_of_the_glass() {
        for w in [229.0, 300.0] {
            let x = places(&[86.0, 90.0], w, 20.0);
            assert!((x[0] - (w - (x[1] + 90.0))).abs() <= 1.0, "{x:?} in {w}");
            assert_eq!(x[1] - x[0], 106.0);
        }
    }

    #[test]
    fn both_lines_sit_in_the_middle_of_their_quote() {
        assert_eq!(centred(100.0, 90.0, 60.0), 115.0);
        assert_eq!(centred(100.0, 90.0, 90.0), 100.0);
    }

    #[test]
    fn symbols_cleans_input() {
        assert_eq!(symbols(" aapl,msft  aapl ,^gspc"), vec!["AAPL", "MSFT", "^GSPC"]);
        assert_eq!(symbols(""), Vec::<String>::new());
        assert_eq!(symbols("a b c d e f g h i j k l").len(), 10);
    }

    #[test]
    fn parse_quote_change_pct() {
        let q = parse_quote_at(AAPL, 1765300000).unwrap();
        assert_eq!(q.symbol, "AAPL");
        assert_eq!(q.name, "Apple Inc.");
        assert_eq!(q.price, 110.0);
        assert!((q.change_pct - 10.0).abs() < 1e-9);
        assert!(q.market_open);
        assert!(!parse_quote_at(AAPL, 1765320000).unwrap().market_open);
    }

    #[test]
    fn parse_rejects_garbage() {
        assert!(parse_quote(b"<html>").is_none());
        assert!(parse_quote(br#"{"chart":{"result":null,"error":{"code":"Not Found"}}}"#).is_none());
    }

    #[test]
    fn prices_read_short() {
        assert_eq!(price(189.234), "189.23");
        assert_eq!(price(23_456.7), "23,457");
        assert_eq!(price(0.51234), "0.5123");
    }

    #[test]
    fn a_closed_markets_price_is_the_latest_until_it_opens_again() {
        // Friday's session in New York, 09:30 to 16:00 (gmtoffset -5 h): asked after the close.
        let (start, end) = (1_765_549_800, 1_765_573_200);
        let json = format!(r#"{{"chart":{{"result":[{{"meta":{{"symbol":"AAPL","regularMarketPrice":1.0,"chartPreviousClose":1.0,"gmtoffset":-18000,"currentTradingPeriod":{{"regular":{{"start":{start},"end":{end}}}}}}}}}],"error":null}}}}"#);
        let q = parse_quote_at(json.as_bytes(), end + 60).unwrap();
        // Monday's opening, and 15 minutes.
        assert_eq!(q.fresh_until, start + 3 * 86_400 + FRESH);
        // With the market open it's 15 minutes from the fetch.
        assert_eq!(parse_quote_at(json.as_bytes(), start + 60).unwrap().fresh_until, start + 60 + FRESH);
        // Saturday in Riyadh: Sunday trades.
        let thursday = 1_765_436_400 - 3 * 3600;
        assert_eq!(next_open("2222.SR", thursday, 3 * 3600, thursday + 2 * 86_400), thursday + 3 * 86_400);
    }

    #[test]
    fn each_exchange_has_its_own_days_off() {
        // 24 December 2026, a Thursday, 10:00 in Dubai.
        let (thursday, day) = (1_798_092_000, 86_400);
        let next = |symbol, offset_hours: i64, days| (next_open(symbol, thursday, offset_hours * 3600, thursday + days * day) - thursday) / day;
        // Riyadh, Doha, Kuwait and Cairo: shut on Friday and Saturday.
        for (symbol, offset) in [("2222.SR", 3), ("QNBK.QA", 3), ("NBK.KW", 3), ("COMI.CA", 2)] {
            assert_eq!([0, 1, 2, 3].map(|d| next(symbol, offset, d)), [3, 3, 3, 4], "{symbol}");
        }
        // Tel Aviv (since January 2026), Dubai, New York: shut on Saturday and Sunday.
        for (symbol, offset) in [("TEVA.TA", 2), ("EMAAR.AE", 4), ("AAPL", -5)] {
            assert_eq!([0, 1, 2, 3].map(|d| next(symbol, offset, d)), [1, 4, 4, 4], "{symbol}");
        }
    }

    #[test]
    fn a_chart_that_changes_is_drawn_again() {
        let json = br#"{"chart":{"result":[{"meta":{"symbol":"A","regularMarketPrice":2.0,"chartPreviousClose":1.0},"indicators":{"quote":[{"close":[1.0,1.5,2.0]}]}}]}}"#;
        let was = vec![parse_quote(json).unwrap()];
        let mut now = was.clone();
        assert_eq!(charts(&was), charts(&now));
        // The same price, got there another way.
        now[0].points[1] = 1.9;
        assert_ne!(charts(&was), charts(&now));
        assert_ne!(charts(&was), charts(&[Quote { points: vec![1.0, 1.5], ..was[0].clone() }]));
    }

    #[test]
    fn the_reader_sleeps_until_a_fetch_or_a_turn_is_due() {
        let (now, secs) = (Instant::now(), Duration::from_secs);
        let mut st = State { want: vec!["A".into()], ..Default::default() };
        assert!(st.due_in(now).is_zero(), "never fetched");
        (st.asked, st.fetched) = (st.want.clone(), Some(now));
        assert_eq!(st.due_in(now + secs(60)), secs(14 * 60));
        st.misses = 1;
        assert_eq!(st.due_in(now), super::super::retry_after(1));
        st.want.push("B".into());
        assert!(st.due_in(now).is_zero(), "at once for another symbol");

        let mut t = Turns { since: now, hovered: false };
        assert_eq!(t.due_in(now + secs(1), false, false, None), secs(4));
        assert!(t.due_in(now + secs(5), false, false, None).is_zero());
        // The mouse on it holds them; once it's gone, a whole turn.
        t.due_in(now + secs(6), false, true, None);
        assert_eq!(t.due_in(now + secs(30), false, false, None), secs(5));
        assert_eq!(t.due_in(now + secs(31), false, false, None), secs(4));
        // Scrolled: a turn longer. Resized: two seconds longer.
        assert_eq!(t.due_in(now + secs(32), true, false, None), secs(10));
        let mut t = Turns { since: now, hovered: false };
        assert_eq!(t.due_in(now + secs(4), false, false, Some(now + secs(4))), secs(7));
    }
}
