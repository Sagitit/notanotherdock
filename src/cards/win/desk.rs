//! The desktop's cards in the Windows looks: the same widgets as the notification center's, drawn
//! the way that look's own panels are (Flyouts' plain rows, Board's cards and skies, Tiles' solid
//! blocks). The surface they stand on is the desktop's (see `calendar/desktop.rs`).

use super::super::tile::{Facts, Kind, Plan, Size, WIDE, cities_now, small_city, time_now};
use super::*;
use windows::Win32::Foundation::SYSTEMTIME;

/// How round a card is, as Windows' own panels are.
pub const CORNER: f32 = 8.0;
const PAD: f32 = 14.0;

/// One number with its name: what most of the widgets are made of.
struct Item {
    glyph: &'static str,
    title: String,
    detail: String,
    value: String,
    full: Option<f32>,
    points: Vec<f32>,
    /// What the top of the chart stands for.
    top: f32,
    /// Its tile's colour, and its fill's.
    tile: (Rgb, Rgb),
    /// Its value and its chart, where they're not the accent's.
    ink: Option<Rgb>,
    pic: Option<Pic>,
}

impl Item {
    fn new(symbol: Symbol, title: &str, value: &str) -> Item {
        Item { glyph: icon(symbol), title: title.into(), detail: String::new(), value: value.into(), full: None, points: Vec::new(), top: 1.0, tile: (BLUE, BLUE_FULL), ink: None, pic: None }
    }
}

fn items(facts: &Facts, kind: Kind, dark: bool) -> std::result::Result<Vec<Item>, String> {
    let list = |r: Option<&std::result::Result<Vec<Card>, String>>| -> std::result::Result<Vec<Card>, String> { r.cloned().unwrap_or_else(|| Err("Loading\u{2026}".into())) };
    let all: Vec<Item> = match kind {
        Kind::Stocks => facts.quotes.clone()?.into_iter().filter_map(|c| {
            let Card::Quote { symbol, name, price, change, up, points, .. } = c else { return None };
            let mut i = Item::new(if up { Symbol::Up } else { Symbol::Down }, &symbol, &price);
            let (low, high) = points.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
            i.points = points.iter().map(|v| (v - low) / (high - low).max(f32::EPSILON)).collect();
            i.detail = format!("{change}  {name}");
            i.tile = if up { (RISE, RISE) } else { (FALL, FALL) };
            i.ink = Some(up_down(up, dark));
            Some(i)
        }).collect(),
        Kind::Batteries => facts.rings.clone()?.into_iter().map(|g| {
            let mut i = Item::new(g.symbol, &g.name, &g.value);
            i.full = Some(g.full);
            i.detail = if g.charging { "Charging".into() } else if g.full <= 0.2 { "Battery low".into() } else { String::new() };
            if g.charging {
                let c = crate::widgets::fizz::colour((g.full * 100.0).round() as u32, (0.16, 0.60, 0.27));
                i.tile = (darker(c, 0.55), darker(c, 0.9));
                i.ink = Some(c);
            } else if g.full <= 0.2 {
                i.tile = ((0.52, 0.10, 0.09), (0.86, 0.22, 0.19));
                i.ink = Some(up_down(false, dark));
            }
            i
        }).collect(),
        Kind::Usage => list(facts.other_of(kind))?.into_iter().filter_map(|c| {
            let Card::Graph { symbol, title, value, detail, points, top, .. } = c else { return None };
            let mut i = Item::new(symbol, &title, &value);
            (i.detail, i.points, i.top) = (detail, points, top.max(0.01));
            i.full = value_of(&i.value);
            Some(i)
        }).collect(),
        Kind::Downloads => list(facts.other_of(kind))?.into_iter().filter_map(|c| {
            let Card::Song { pic, title, artist, at } = c else { return None };
            let full = at.map_or(0.0, |a| a.0);
            let mut i = Item::new(Symbol::Download, &title, &format!("{:.0}%", (full * 100.0).floor()));
            (i.detail, i.full, i.pic, i.tile) = (artist, Some(full), pic, (TEAL, TEAL_FULL));
            Some(i)
        }).collect(),
        _ => list(facts.other_of(kind))?.into_iter().filter_map(|c| {
            let Card::Dial { title, detail, value, full } = c else { return None };
            let mut i = Item::new(Symbol::Gauge, &title, &value);
            (i.detail, i.full) = (detail, Some(full));
            i.tile = if kind == Kind::Claude { (CLAY, CLAY_FULL) } else { (TEAL, TEAL_FULL) };
            Some(i)
        }).collect(),
    };
    Ok(all)
}

/// "42%" as 0.42.
fn value_of(value: &str) -> Option<f32> {
    value.trim_end_matches('%').parse::<f32>().ok().map(|v| v / 100.0)
}

/// Columns, rows, and how many items a card of this size holds.
fn grid(kind: Kind, size: Size, n: usize) -> (usize, usize, usize) {
    let most = match (kind, size) {
        (Kind::Stocks, Size::Small) | (Kind::Downloads, Size::Small) | (Kind::Codex | Kind::Claude, Size::Small) => 1,
        (_, Size::Small) => 3,
        (Kind::Stocks, Size::Medium) => 3,
        (Kind::Downloads, Size::Medium) => 2,
        (Kind::Codex | Kind::Claude, Size::Medium) => 2,
        (_, Size::Medium) => 4,
        _ => 6,
    };
    let n = n.clamp(1, most);
    let (c, r) = match (kind, size) {
        (_, Size::Small) => (1, n),
        // (A price and its chart want the card's whole width.)
        (Kind::Stocks | Kind::Downloads, _) => (1, n),
        (Kind::Codex | Kind::Claude, Size::Medium) => (n, 1),
        (_, Size::Medium) => (if n > 2 { 2 } else { n }, if n > 2 { 2 } else { 1 }),
        _ => if n > 3 { (2, n.div_ceil(2)) } else { (1, n) },
    };
    (c, r, n)
}

/// The signs a look's cards wear at the top.
fn heading(s: &Sheet, look: Look, kind: Kind) -> Result<f32> {
    let name = match kind {
        Kind::Usage => "Resources",
        _ => kind.name(),
    };
    Ok(match look {
        Look::Tiles => 8.0,
        Look::Board => {
            s.icon(icon(kind.symbol().0), rect(PAD - 4.0, 8.0, PAD + 18.0, 30.0), 14.0, s.ink(), 0.92)?;
            s.body(name, rect(PAD + 22.0, 8.0, s.w - 8.0, 30.0), 13.0, 600, -1)?;
            36.0
        }
        _ => {
            s.body(name, rect(PAD, 9.0, s.w - PAD, 31.0), 14.0, 600, -1)?;
            36.0
        }
    })
}

/// One item in its place.
fn cell(s: &Sheet, look: Look, i: &Item, r: D2D_RECT_F) -> Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let tiles = look == Look::Tiles;
    match look {
        Look::Tiles => s.tile(r, i.tile.0, i.tile.1, i.full.unwrap_or(0.0))?,
        Look::Board => s.card(r)?,
        _ => {}
    }
    let white = |a: f32| (if tiles { WHITE } else { s.ink() }, a);
    let (ink, strong) = white(0.96);
    let (soft, faint) = white(if tiles { 0.92 } else if s.dark() { 0.786 } else { 0.62 });
    let value = if tiles { WHITE } else { i.ink.unwrap_or(s.ink()) };
    let line = i.ink.unwrap_or(if tiles { WHITE } else { s.accent() });
    let chart = |r: D2D_RECT_F| -> Result<()> {
        if i.points.len() < 2 {
            return Ok(());
        }
        let points: Vec<f32> = i.points[i.points.len().saturating_sub(60)..].iter().map(|v| (v / i.top).clamp(0.0, 1.0)).collect();
        s.chart(&points, None, r, r.bottom + 2.0, if tiles { WHITE } else { line })
    };
    let bar = |y: f32, x0: f32, x1: f32| -> Result<()> {
        match i.full {
            // (A tile's own fill already says how full.)
            Some(f) if !tiles => s.bar(rect(x0, y, x1, y + 3.0), f, if i.ink.is_some() { line } else { s.accent() }),
            _ => Ok(()),
        }
    };
    let pad = if look == Look::Flyouts { 0.0 } else { 9.0 };
    let (l, rt) = (r.left + pad, r.right - pad);
    if h >= 96.0 && w >= 90.0 {
        s.icon(i.glyph, rect(l, r.top + 8.0, l + 18.0, r.top + 28.0), 14.0, ink, 0.92)?;
        s.text(&i.title, rect(l + 24.0, r.top + 8.0, rt, r.top + 28.0), 12.0, 600, -1, ink, strong)?;
        let big = if w >= 150.0 { 34.0 } else { 26.0 };
        s.text(&i.value, rect(l, r.top + 30.0, rt, r.top + 30.0 + big * 1.35), big, if tiles { 350 } else { 600 }, -1, value, 1.0)?;
        let under = r.top + 34.0 + big * 1.35;
        if h - (under - r.top) > 36.0 {
            chart(rect(l, under, rt, r.bottom - 26.0))?;
        }
        bar(r.bottom - 27.0, l, rt)?;
        return s.text(&i.detail, rect(l, r.bottom - 22.0, rt, r.bottom - 6.0), 11.0, 400, -1, soft, faint);
    }
    // A row: its name and value, with what it has to say under them.
    let value_w = 70.0f32.min(w * 0.45);
    let two = h >= 42.0 && !i.detail.is_empty();
    let tall = if two { 34.0 } else { 18.0 } + if i.full.is_some() && !tiles { 7.0 } else { 0.0 };
    let top = r.top + ((h - tall) / 2.0).max(1.0);
    let mut x = l;
    if w >= 200.0 {
        match &i.pic {
            Some(pic) => s.picture(Some(pic), x, top + 1.0, 30.0, 4.0, ink)?,
            None => s.icon(i.glyph, rect(x, top, x + 20.0, top + 20.0), 15.0, ink, 0.92)?,
        }
        x += if i.pic.is_some() { 40.0 } else { 26.0 };
    }
    let chart_w = if w >= 260.0 && i.points.len() > 1 { 80.0 } else { 0.0 };
    let name_end = rt - value_w - if chart_w > 0.0 { chart_w + 10.0 } else { 0.0 };
    s.text(&i.title, rect(x, top, name_end, top + 18.0), 12.0, 600, -1, ink, strong)?;
    s.text(&i.value, rect(rt - value_w, top, rt, top + 18.0), 13.0, 600, 1, value, 1.0)?;
    if two {
        s.text(&i.detail, rect(x, top + 17.0, rt - if chart_w > 0.0 { chart_w + value_w } else { 0.0 }, top + 34.0), 11.0, 400, -1, soft, faint)?;
    }
    if chart_w > 0.0 {
        chart(rect(name_end + 8.0, top + 2.0, name_end + 8.0 + chart_w, top + tall - 4.0))?;
    }
    bar(top + if two { 36.0 } else { 20.0 }, x, rt)
}

/// The stock a click `v` down the card lands on, of `n`: these rows aren't liquid glass's.
pub fn stock_at(look: Look, size: Size, n: usize, v: f32) -> Option<usize> {
    let (_, rows, n) = grid(Kind::Stocks, size, n);
    let top = if look == Look::Tiles { 8.0 } else { 36.0 };
    let foot = if look == Look::Flyouts { 10.0 } else { 8.0 };
    let row = (size.dips().1 - top - foot) / rows as f32;
    let i = if size == Size::Small { 0 } else { ((v - top) / row).max(0.0) as usize };
    (i < n).then_some(i)
}

fn list(s: &Sheet, look: Look, kind: Kind, size: Size, all: &[Item], h: f32) -> Result<()> {
    let top = heading(s, look, kind)?;
    let (cols, rows, n) = grid(kind, size, all.len());
    let (side, gap) = match look { Look::Flyouts => (PAD, 10.0), Look::Board => (8.0, 4.0), _ => (8.0, 4.0) };
    let foot = if look == Look::Flyouts { 10.0 } else { 8.0 };
    let cw = (s.w - 2.0 * side - gap * (cols - 1) as f32) / cols as f32;
    let ch = (h - top - foot - gap * (rows - 1) as f32) / rows as f32;
    for (k, i) in all.iter().take(n).enumerate() {
        // The last one alone in its row takes the whole of it.
        let alone = k + 1 == n && k % cols == 0;
        let (x, y) = (side + (k % cols) as f32 * (cw + gap), top + (k / cols) as f32 * (ch + gap));
        cell(s, look, i, rect(x, y, if alone { s.w - side } else { x + cw }, y + ch))?;
    }
    Ok(())
}

fn weather(s: &Sheet, look: Look, w: &Weather, size: Size, h: f32) -> Result<()> {
    let (top, bottom) = sky(w.code, w.day);
    let degrees = crate::widgets::weather::degrees;
    let pad = if look == Look::Flyouts { PAD } else { 8.0 };
    let (l, r) = (pad, s.w - pad);
    // The part that's now: on the sky, but for Flyouts.
    let head = if size == Size::Small { h - 2.0 * pad } else if look == Look::Tiles { 76.0 } else { 80.0 };
    let ink = if look == Look::Flyouts { s.ink() } else { WHITE };
    let hero_foot = match (look, size) {
        (Look::Board, Size::Medium) => h - 8.0,
        (Look::Board, Size::Large) => 8.0 + 160.0,
        _ => pad + head,
    };
    if look != Look::Flyouts {
        s.shade(rect(l, pad, r, hero_foot), if look == Look::Board { 4.0 } else { 3.0 }, top, bottom, false)?;
    }
    let x = l + 8.0;
    if size == Size::Small {
        s.text(&w.city, rect(x, pad + 6.0, r - 4.0, pad + 24.0), 12.0, 600, -1, ink, 1.0)?;
        s.text(&w.temp, rect(x, pad + 24.0, r, pad + 72.0), 36.0, if look == Look::Tiles { 350 } else { 600 }, -1, ink, 1.0)?;
        s.sign(w.code, w.day, r - 26.0, pad + 48.0, 34.0)?;
        s.text(&w.word, rect(x, h - pad - 42.0, r - 4.0, h - pad - 24.0), 12.0, 600, -1, ink, 1.0)?;
        return s.text(&high_low(w), rect(x, h - pad - 24.0, r - 4.0, h - pad - 6.0), 11.0, 400, -1, ink, 0.85);
    }
    s.sign(w.code, w.day, x + 24.0, pad + 36.0, 46.0)?;
    s.text(&w.temp, rect(x + 56.0, pad + 10.0, x + 150.0, pad + 62.0), 36.0, if look == Look::Tiles { 350 } else { 600 }, -1, ink, 1.0)?;
    s.text(&w.city, rect(x + 140.0, pad + 16.0, r - 8.0, pad + 34.0), 13.0, 600, 1, ink, 1.0)?;
    s.text(&format!("{}  \u{B7}  {}", w.word, high_low(w)), rect(x + 110.0, pad + 36.0, r - 8.0, pad + 54.0), 11.0, 400, 1, ink, 0.85)?;
    let hours: Vec<_> = w.hours.iter().take(5).collect();
    let y = match look { Look::Flyouts => pad + 70.0, Look::Board => pad + 76.0, _ => pad + head + 4.0 };
    let hours_h = match (size, look) { (Size::Medium, _) => h - y - pad, (_, Look::Board) => 72.0, _ => 76.0 };
    if !hours.is_empty() {
        if look == Look::Flyouts {
            s.card(rect(l, y, r, y + hours_h))?;
        }
        let gap = if look == Look::Tiles { 4.0 } else { 0.0 };
        let cw = (r - l - gap * (hours.len() - 1) as f32) / hours.len() as f32;
        for (i, hour) in hours.iter().enumerate() {
            let a = l + i as f32 * (cw + gap);
            if look == Look::Tiles {
                s.tile(rect(a, y, a + cw, y + hours_h), darker(BLUE, 0.8), BLUE, 0.0)?;
            }
            s.text(&hour.name, rect(a, y + 4.0, a + cw, y + 20.0), 11.0, 400, 0, ink, 0.9)?;
            s.sign(hour.code, hour.day, a + cw / 2.0, y + hours_h / 2.0 + 1.0, 24.0)?;
            s.text(&degrees(hour.high), rect(a + 3.0, y + hours_h - 20.0, a + cw, y + hours_h - 3.0), 12.0, 600, 0, ink, 1.0)?;
        }
    }
    if size != Size::Large {
        return Ok(());
    }
    let y = match look { Look::Flyouts => y + hours_h + 8.0, Look::Board => hero_foot + 4.0, _ => y + hours_h + 4.0 };
    let days: Vec<_> = w.days.iter().take(5).collect();
    let n = days.len().max(1) as f32;
    let ink = if look == Look::Tiles { WHITE } else { s.ink() };
    if look == Look::Board {
        s.card(rect(l, y, r, h - pad))?;
    }
    let gap = if look == Look::Tiles { 3.0 } else { 0.0 };
    let each = (h - pad - y - gap * (n - 1.0)) / n;
    let (low, high) = w.days.iter().fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(d.low), b.max(d.high)));
    let span = (high - low).max(1.0);
    for (i, d) in days.iter().enumerate() {
        let t = y + i as f32 * (each + gap);
        let mid = t + each / 2.0;
        if look == Look::Tiles {
            s.tile(rect(l, t, r, t + each), BLUE, BLUE, 0.0)?;
        }
        let row = |a: f32, b: f32| rect(a, mid - 9.0, b, mid + 9.0);
        s.text(&d.name, row(l + 9.0, l + 80.0), 12.0, 600, -1, ink, 0.96)?;
        s.sign(d.code, true, l + 92.0, mid, 20.0)?;
        s.text(&degrees(d.low), row(l + 106.0, l + 142.0), 12.0, 400, 1, ink, 0.75)?;
        s.text(&degrees(d.high), row(r - 44.0, r - 9.0), 12.0, 600, 1, ink, 0.96)?;
        let (x0, x1) = (l + 152.0, r - 52.0);
        s.fill(rect(x0, mid - 2.0, x1, mid + 2.0), 2.0, ink, 0.18)?;
        let (from, to) = ((d.low - low) / span, (d.high - low) / span);
        let b = mix(x0, x1, to).max(x0 + 5.0);
        let a = mix(x0, x1, from).min(b - 5.0);
        s.shade(rect(a, mid - 2.0, b, mid + 2.0), 2.0, warmth(from), warmth(to), true)?;
    }
    Ok(())
}

fn music(s: &mut Sheet, look: Look, song: &Card, size: Size, h: f32) -> Result<()> {
    let Card::Song { pic, title, artist, at } = song else { return Ok(()) };
    let c = pic.as_ref().map_or(PLUM, |p| tint(p));
    let coloured = look != Look::Flyouts;
    let ink = if coloured { WHITE } else { s.ink() };
    match look {
        Look::Board => s.shade(rect(6.0, 6.0, s.w - 6.0, h - 6.0), 4.0, c, darker(c, 0.45), true)?,
        Look::Tiles => s.tile(rect(6.0, 6.0, s.w - 6.0, h - 6.0), darker(c, 0.7), c, 0.0)?,
        _ => {}
    }
    // (The buttons stand where a click looks for them: see `tile::music_part`.)
    let button = |s: &mut Sheet, x: f32, y: f32, symbol: Symbol, main: bool| -> Result<()> {
        let r = rect(x - 20.0, y - 20.0, x + 20.0, y + 20.0);
        let on = if s.dark() { (0.0, 0.0, 0.0) } else { WHITE };
        match look {
            Look::Tiles => s.fill(rect(x - 24.0, y - 20.0, x + 24.0, y + 20.0), 3.0, darker(c, if main { 1.25 } else { 0.55 }), 1.0)?,
            _ if main => s.fill(r, 20.0, if coloured { WHITE } else { s.accent() }, 1.0)?,
            _ => {}
        }
        let glyph = match (main, look) { (true, Look::Board) => c, (true, Look::Flyouts) => on, _ => ink };
        s.icon(icon(symbol), r, 16.0, glyph, 1.0)
    };
    let cover = |s: &Sheet, x: f32, y: f32, side: f32| -> Result<()> {
        if pic.is_some() {
            return s.picture(pic.as_ref(), x, y, side, 4.0, ink);
        }
        let r = rect(x, y, x + side, y + side);
        s.fill(r, 4.0, ink, 0.10)?;
        s.icon(icon(Symbol::Music), r, side * 0.44, ink, 0.9)
    };
    if size == Size::Small {
        cover(s, PAD, PAD, 62.0)?;
        button(s, 132.0, 36.0, Symbol::Play, true)?;
        s.text(title, rect(PAD, 100.0, s.w - PAD, 120.0), 13.0, 600, -1, ink, 1.0)?;
        return s.text(artist, rect(PAD, 120.0, s.w - PAD, 138.0), 12.0, 400, -1, ink, 0.8);
    }
    cover(s, 18.0, 18.0, 128.0)?;
    let (l, r) = (162.0, WIDE - 18.0);
    s.text(title, rect(l, 22.0, r, 42.0), 14.0, 600, -1, ink, 1.0)?;
    s.text(artist, rect(l, 42.0, r, 60.0), 12.0, 400, -1, ink, 0.8)?;
    if let Some((full, done, left)) = at {
        s.bar(rect(l, 72.0, r, 76.0), *full, if coloured { WHITE } else { s.accent() })?;
        s.text(done, rect(l, 80.0, l + 60.0, 96.0), 11.0, 400, -1, ink, 0.8)?;
        s.text(left, rect(r - 60.0, 80.0, r, 96.0), 11.0, 400, 1, ink, 0.8)?;
    }
    button(s, 192.0, 124.0, Symbol::Back, false)?;
    button(s, 246.0, 124.0, Symbol::Play, true)?;
    button(s, 300.0, 124.0, Symbol::Forward, false)
}

/// "15:30", or as Windows has it here, without the seconds.
fn time_of(t: &SYSTEMTIME) -> String {
    use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
    let mut out = [0u16; 32];
    let n = unsafe { GetTimeFormatEx(windows::core::PCWSTR::null(), TIME_NOSECONDS, Some(t), windows::core::PCWSTR::null(), Some(&mut out)) };
    String::from_utf16_lossy(&out[..(n.max(1) - 1) as usize])
}

fn clock(s: &Sheet, look: Look, size: Size, h: f32) -> Result<()> {
    let block = |s: &Sheet, r: D2D_RECT_F| match look {
        Look::Tiles => s.tile(r, BLUE, BLUE, 0.0),
        Look::Board => s.card(r),
        _ => Ok(()),
    };
    let ink = if look == Look::Tiles { WHITE } else { s.ink() };
    let weight = if look == Look::Board { 600 } else { 350 };
    let here = time_now();
    if size == Size::Small {
        let (city, t) = match small_city() { Some((name, t)) => (name, t), None => ("Local time".into(), here) };
        block(s, rect(8.0, 8.0, s.w - 8.0, h - 8.0))?;
        s.text(&time_of(&t), rect(4.0, 44.0, s.w - 4.0, 96.0), 34.0, weight, 0, ink, 1.0)?;
        return s.text(&city, rect(10.0, 100.0, s.w - 10.0, 120.0), 13.0, 600, 0, ink, 0.85);
    }
    let there = cities_now();
    let n = there.len().max(1) as f32;
    let gap = if look == Look::Flyouts { 0.0 } else { 4.0 };
    let cw = (s.w - 16.0 - gap * (n - 1.0)) / n;
    for (i, (name, t)) in there.iter().enumerate() {
        let x = 8.0 + i as f32 * (cw + gap);
        block(s, rect(x, 8.0, x + cw, h - 8.0))?;
        if look == Look::Flyouts && i > 0 {
            s.fill(rect(x, 34.0, x + 1.0, h - 34.0), 0.0, s.ink(), 0.14)?;
        }
        let (day, off) = super::super::tile::apart(t, &here);
        s.text(name, rect(x + 2.0, 36.0, x + cw - 2.0, 54.0), 12.0, 600, 0, ink, 0.96)?;
        s.text(&time_of(t), rect(x, 60.0, x + cw, 96.0), if n > 3.0 { 17.0 } else { 22.0 }, weight, 0, ink, 1.0)?;
        s.text(day, rect(x, 104.0, x + cw, 118.0), 11.0, 400, 0, ink, 0.75)?;
        s.text(&off, rect(x, 118.0, x + cw, 132.0), 11.0, 400, 0, ink, 0.75)?;
    }
    Ok(())
}

fn calendar(s: &Sheet, look: Look, facts: &Facts, size: Size, h: f32) -> Result<()> {
    let tiles = look == Look::Tiles;
    let ink = if tiles { WHITE } else { s.ink() };
    let block = |s: &Sheet, r: D2D_RECT_F| match look {
        Look::Tiles => s.tile(r, BLUE, BLUE, 0.0),
        Look::Board => s.card(r),
        _ => Ok(()),
    };
    let accent = if tiles { WHITE } else { s.accent() };
    let on_accent = if tiles { BLUE } else if s.dark() { (0.0, 0.0, 0.0) } else { WHITE };
    let month = |s: &Sheet, m: &super::super::tile::Month, l: f32, t: f32, cw: f32, ch: f32, size: f32| -> Result<()> {
        for (i, name) in m.letters.iter().enumerate() {
            s.text(name, rect(l + i as f32 * cw, t, l + (i + 1) as f32 * cw, t + ch), size, 600, 0, ink, 0.6)?;
        }
        for day in 1..=m.long {
            let i = m.starts + day as usize - 1;
            let (x, y) = (l + (i % 7) as f32 * cw, t + (i / 7 + 1) as f32 * ch);
            let today = m.today == Some(day);
            if today {
                let side = ch.min(cw);
                let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                s.fill(rect(cx - side / 2.0, cy - side / 2.0, cx + side / 2.0, cy + side / 2.0), if tiles { 3.0 } else { side / 2.0 }, accent, 1.0)?;
            }
            s.text(&day.to_string(), rect(x, y, x + cw, y + ch), size, if today { 700 } else { 400 }, 0, if today { on_accent } else { ink }, 0.96)?;
        }
        Ok(())
    };
    let day = |s: &Sheet, weekday: &str, number: u32, l: f32| -> Result<()> {
        s.text(weekday, rect(l, 14.0, l + 140.0, 32.0), 13.0, 600, -1, ink, 0.85)?;
        s.text(&number.to_string(), rect(l - 1.0, 32.0, l + 140.0, 72.0), 32.0, if look == Look::Board { 600 } else { 350 }, -1, ink, 1.0)
    };
    let m = &facts.month;
    if let Some(a) = &facts.agenda {
        let plans = |s: &Sheet, list: &[Plan], x: f32, mut y: f32, wide: f32, none: &str| -> Result<()> {
            if list.is_empty() {
                return s.text(none, rect(x, y, x + wide, y + 16.0), 12.0, 400, -1, ink, 0.6);
            }
            for p in list {
                if y + 32.0 > h - 12.0 {
                    break;
                }
                s.fill(rect(x, y + 2.0, x + 3.0, y + 30.0), 1.5, p.color, 1.0)?;
                s.text(&p.title, rect(x + 9.0, y, x + wide, y + 16.0), 12.0, 600, -1, ink, 0.96)?;
                s.text(&p.time, rect(x + 9.0, y + 15.0, x + wide, y + 31.0), 11.0, 400, -1, ink, 0.7)?;
                y += 36.0;
            }
            Ok(())
        };
        let why = a.why.as_deref().unwrap_or("No more events today");
        let left = if size == Size::Small { s.w - 8.0 } else { s.w / 2.0 - 2.0 };
        block(s, rect(8.0, 8.0, left, h - 8.0))?;
        day(s, &m.weekday, m.day, 17.0)?;
        plans(s, &a.today, 17.0, 78.0, left - 25.0, why)?;
        if size != Size::Small {
            let x = s.w / 2.0 + 2.0;
            block(s, rect(x, 8.0, s.w - 8.0, h - 8.0))?;
            day(s, &a.next.0, a.next.1, x + 9.0)?;
            plans(s, &a.tomorrow, x + 9.0, 78.0, s.w - x - 25.0, "Nothing planned")?;
        }
        return Ok(());
    }
    match size {
        Size::Small => {
            block(s, rect(6.0, 6.0, s.w - 6.0, h - 6.0))?;
            s.text(&m.name, rect(14.0, 12.0, s.w - 10.0, 30.0), 12.0, 600, -1, ink, 1.0)?;
            month(s, m, 12.0, 30.0, 20.0, 17.6, 10.5)
        }
        Size::Medium => {
            block(s, rect(8.0, 8.0, 164.0, h - 8.0))?;
            day(s, &m.weekday, m.day, 18.0)?;
            s.text(&m.title, rect(18.0, 128.0, 160.0, 146.0), 12.0, 400, -1, ink, 0.75)?;
            // (Its white words want a tile under them.)
            if tiles {
                block(s, rect(168.0, 8.0, s.w - 8.0, h - 8.0))?;
            }
            month(s, m, 180.0, 16.0, 21.0, 18.8, 11.0)
        }
        Size::Large => {
            block(s, rect(8.0, 8.0, s.w - 8.0, h - 8.0))?;
            s.text(&facts.shown.title, rect(20.0, 16.0, 260.0, 42.0), 16.0, 600, -1, ink, 1.0)?;
            month(s, &facts.shown, 14.0, 50.0, 45.2, 39.6, 14.0)
        }
    }
}

/// What's on a card of this look, drawn with its top left corner at (0, 0) on the card's surface.
pub fn draw(pen: &Pen, look: Look, facts: &Facts, kind: Kind, size: Size) -> Result<()> {
    let (w, h) = size.dips();
    let mut s = Sheet { pen: Some(pen), w, top: 0.0, spots: vec![], seconds: 9.0, grown: 1.0, dock: false, part: Part::All };
    // With nothing to show: what it is, and why.
    let missing = |s: &Sheet, why: &str| -> Result<()> {
        let ink = if look == Look::Tiles {
            s.tile(rect(8.0, 8.0, w - 8.0, h - 8.0), BLUE, BLUE, 0.0)?;
            WHITE
        } else {
            s.ink()
        };
        s.icon(icon(kind.symbol().0), rect(w / 2.0 - 16.0, h / 2.0 - 38.0, w / 2.0 + 16.0, h / 2.0 - 6.0), 24.0, ink, 0.7)?;
        for (i, line) in s.two_lines(why, w - 24.0, 12.0, 400).iter().take(2).enumerate() {
            let y = h / 2.0 + 2.0 + i as f32 * 17.0;
            s.text(line, rect(8.0, y, w - 8.0, y + 17.0), 12.0, 400, 0, ink, 0.85)?;
        }
        Ok(())
    };
    match kind {
        Kind::Calendar => calendar(&s, look, facts, size, h),
        Kind::Clock => clock(&s, look, size, h),
        Kind::Weather => match &facts.weather {
            Ok(now) => weather(&s, look, now, size, h),
            Err(why) => missing(&s, why),
        },
        Kind::Music => match facts.other_of(kind) {
            Some(Ok(cards)) => cards.first().map_or(Ok(()), |c| music(&mut s, look, c, size, h)),
            Some(Err(why)) => missing(&s, why),
            None => missing(&s, "Loading\u{2026}"),
        },
        _ => match items(facts, kind, pen.dark) {
            Ok(all) if !all.is_empty() => list(&s, look, kind, size, &all, h),
            Ok(_) => missing(&s, "Nothing to show right now"),
            Err(why) => missing(&s, &why),
        },
    }
}
