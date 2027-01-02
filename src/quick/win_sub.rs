//! The submenus in the Windows looks, laid out as Windows lays out its own Quick Settings pages
//! (measured there): a 48 heading, lists with one edge for symbols and one for words, and the
//! page's link on the darker strip along the bottom.

use super::soft::{Pen, Type};
use super::sub::{At, Do, Look, Row, Sub, foot_link, title};
use super::*;

pub(super) const HEAD: f32 = 48.0;
pub(super) const FOOT: f32 = 48.0;
/// A panel with few tiles grows for a longer list, but only so far; the rest is scrolled to.
pub(super) const BODY: f32 = 320.0;
/// What's pointed at is this far in from the panel's sides.
pub(super) const INSET: f32 = 4.0;
/// Where symbols and where words start, and how far from the right side things end.
const SIGN: f32 = 16.0;
const WORDS: f32 = 44.0;
const END: f32 = 16.0;
/// Room for a level's number, and half the knob on its line.
const NUMBER: f32 = 36.0;
const KNOB: f32 = 10.0;

const BODY_TEXT: Type = Type { size: 14.0, bold: false, centred: false };
const HEADING: Type = Type { size: 14.0, bold: true, centred: false };
pub(super) const CAPTION: Type = Type { size: 12.0, bold: false, centred: false };

/// How tall a row is (DIPs).
pub(super) fn height(row: &Row) -> f32 {
    match row.look {
        Look::Section if row.line => 46.0,
        Look::Section => 37.0,
        Look::Item | Look::Switch if row.detail.is_empty() => 44.0,
        Look::Item | Look::Switch => 56.0,
        Look::Level(_) if row.name.is_empty() => 44.0,
        Look::Level(_) => 60.0,
        Look::Media { .. } => 48.0,
        Look::Note => 52.0,
    }
}

/// The line a level's knob runs along, end to end of the middle of the knob.
pub(super) fn line(row: D2D_RECT_F, s: f32) -> D2D_RECT_F {
    let mid = row.bottom - 22.0 * s;
    D2D_RECT_F { left: row.left + (WORDS - INSET + KNOB) * s, right: row.right - (END - INSET + NUMBER + KNOB) * s, top: mid - 2.0 * s, bottom: mid + 2.0 * s }
}

/// The heading's switch, and the button that looks for networks again.
pub(super) fn switch(card: D2D_RECT_F, s: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: card.right - (END + 48.0) * s, top: card.top + 8.0 * s, right: card.right - END * s, bottom: card.top + 40.0 * s }
}

pub(super) fn again(card: D2D_RECT_F, s: f32) -> D2D_RECT_F {
    let (right, mid) = (card.right - (END - 10.0) * s, card.bottom - FOOT / 2.0 * s);
    D2D_RECT_F { left: right - 36.0 * s, top: mid - 18.0 * s, right, bottom: mid + 18.0 * s }
}

/// Windows' own sign for what a row shows with liquid glass.
pub(super) fn sign(symbol: Symbol) -> &'static str {
    match symbol {
        Symbol::Wifi => "\u{E701}",
        Symbol::Wired => "\u{E839}",
        Symbol::Bluetooth => "\u{E702}",
        Symbol::Mouse => "\u{E962}",
        Symbol::Keyboard => "\u{E765}",
        Symbol::Controller => "\u{E7FC}",
        Symbol::Headphones => "\u{E7F6}",
        Symbol::Plus => "\u{E710}",
        Symbol::Muted => "\u{E74F}",
        Symbol::Loud => "\u{E995}",
        Symbol::Mic => "\u{E720}",
        Symbol::MicOff => "\u{EC54}",
        Symbol::Sun => "\u{E706}",
        Symbol::Night => "\u{E708}",
        Symbol::Contrast => "\u{E790}",
        Symbol::Leaf => "\u{EC0A}",
        Symbol::Gauge => "\u{EC49}",
        Symbol::Bolt => "\u{EC4A}",
        Symbol::Display => "\u{E7F4}",
        Symbol::Cast => "\u{EC15}",
        Symbol::Forward => "\u{E893}",
        // (Only "Allow location" has it.)
        Symbol::Gear => "\u{E81D}",
        _ => "\u{E8D6}",
    }
}

/// A network's sign says how well it's heard.
pub(super) fn waves(bars: u8) -> &'static str {
    match bars {
        0 | 1 => "\u{E872}",
        2 => "\u{E873}",
        3 => "\u{E874}",
        _ => "\u{E701}",
    }
}

/// How the four ways of using the screens look.
pub(super) const SCREENS: [&str; 4] = ["\u{E7F4}", "\u{E8C8}", "\u{EBC6}", "\u{E95D}"];

/// One of several, of which one is in use: it's marked at its left edge, as in Windows' lists.
fn is_pick(does: &Do) -> bool {
    matches!(does, Do::Speaker(_) | Do::Mic(_) | Do::Mode(_) | Do::Project(_))
}

/// Draws the page on `card` (window pixels). `places`: its rows; `list`: where they show.
pub(super) fn paint(q: &Quick, pen: &Pen, sub: &Sub, card: D2D_RECT_F, list: D2D_RECT_F, places: &[D2D_RECT_F]) -> Result<()> {
    let s = q.s;
    let ctx = pen.ctx;
    let (dark, accent) = crate::settings::popup_theme();
    let base = if dark { 1.0 } else { 0.0 };
    // (Windows' own strengths: words, quieter words, quiet signs; a fill pointed at, one in use.)
    let tone = |night: f32, day: f32| D2D1_COLOR_F { r: base, g: base, b: base, a: if dark { night } else { day } };
    let (ink, quiet, faint) = (tone(1.0, 0.89), tone(0.79, 0.61), tone(0.54, 0.45));
    let (hovered, chosen) = (tone(0.06, 0.037), tone(0.08, 0.05));
    let on_accent = if dark { hex(0x000000, 1.0) } else { hex(0xFFFFFF, 1.0) };
    let round = 4.0 * s;
    let lit = |at: At| sub.hover == Some(at);
    // (A row's own fill leaves a little room to the next one's.)
    let plate = |r: D2D_RECT_F| D2D_RECT_F { top: r.top + 2.0 * s, bottom: r.bottom - 2.0 * s, ..r };
    let hover = |at: At| {
        let r = q.sub_rect(at);
        if lit(at) { pen.fill(if matches!(at, At::Row(_)) { plate(r) } else { r }, round, hovered) } else { Ok(()) }
    };
    let around = |x: f32, y: f32, half: f32| D2D_RECT_F { left: x - half * s, top: y - half * s, right: x + half * s, bottom: y + half * s };
    let toggle = |right: f32, mid: f32, on: bool, pointed: bool| -> Result<()> {
        let track = D2D_RECT_F { left: right - 40.0 * s, right, top: mid - 10.0 * s, bottom: mid + 10.0 * s };
        let half = if pointed { 7.0 } else { 6.0 };
        if on {
            pen.fill(track, 10.0 * s, accent)?;
            pen.fill(around(track.right - 10.0 * s, mid, half), 10.0 * s, on_accent)
        } else {
            let edge = crate::gfx::ring(track, 10.0 * s, s.round().max(1.0));
            unsafe { ctx.DrawRoundedRectangle(&edge, &ctx.CreateSolidColorBrush(&faint, None)?, s.round().max(1.0), None) };
            pen.fill(around(track.left + 10.0 * s, mid, half), 10.0 * s, quiet)
        }
    };

    // The heading.
    hover(At::Back)?;
    pen.glyph(if crate::lang::rtl() { "\u{E72A}" } else { "\u{E72B}" }, q.sub_rect(At::Back), 12.0, ink)?;
    let words_end = card.right - (END + if sub.switch.is_some() { 56.0 } else { 0.0 }) * s;
    pen.text(title(sub.page), D2D_RECT_F { left: card.left + 48.0 * s, right: words_end, top: card.top, bottom: card.top + HEAD * s }, BODY_TEXT, ink)?;
    if let Some(on) = sub.switch {
        let r = switch(card, s);
        toggle(r.right, (r.top + r.bottom) / 2.0, on, lit(At::Switch))?;
    }

    // The list.
    unsafe { ctx.PushAxisAlignedClip(&list, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let listed = (|| -> Result<()> {
        let (sign_x, words_x, end) = (card.left + (SIGN + 8.0) * s, card.left + WORDS * s, card.right - END * s);
        for (i, (row, &r)) in sub.rows.iter().zip(places).enumerate() {
            if r.bottom < list.top || r.top > list.bottom {
                continue;
            }
            let mid = (r.top + r.bottom) / 2.0;
            let sign_of = row.glyph.or(row.symbol.map(sign));
            let words = D2D_RECT_F { left: words_x, right: end, ..r };
            let edge = D2D_RECT_F { left: card.left + SIGN * s, ..words };
            // A row's words, on one line or two.
            let say = |words: D2D_RECT_F| -> Result<()> {
                if row.detail.is_empty() {
                    return pen.text(&row.name, words, BODY_TEXT, ink);
                }
                pen.text(&row.name, D2D_RECT_F { top: mid - 18.0 * s, bottom: mid + 1.0 * s, ..words }, BODY_TEXT, ink)?;
                pen.text(&row.detail, D2D_RECT_F { top: mid + 1.0 * s, bottom: mid + 17.0 * s, ..words }, CAPTION, quiet)
            };
            match row.look {
                Look::Section => {
                    if row.line {
                        let y = (r.top + 8.0 * s).round();
                        pen.fill(D2D_RECT_F { left: card.left, right: card.right, top: y, bottom: y + 1.0 }, 0.0, tone(0.08, 0.08))?;
                    }
                    pen.text(&row.name, D2D_RECT_F { top: r.bottom - 27.0 * s, bottom: r.bottom - 8.0 * s, ..edge }, HEADING, ink)?;
                }
                Look::Note => pen.passage(&row.name, D2D_RECT_F { top: r.top + 6.0 * s, ..edge }, BODY_TEXT, quiet)?,
                Look::Switch => {
                    hover(At::Row(i))?;
                    if let Some(sign) = sign_of {
                        pen.glyph(sign, around(sign_x, mid, 14.0), 16.0, ink)?;
                    }
                    say(D2D_RECT_F { right: end - 96.0 * s, ..words })?;
                    let state = if row.on { crate::lang::t("On") } else { crate::lang::t("Off") };
                    pen.ending(state, D2D_RECT_F { left: end - 96.0 * s, right: end - 52.0 * s, ..r }, BODY_TEXT, ink)?;
                    toggle(end, mid, row.on, lit(At::Row(i)))?;
                }
                Look::Item => {
                    let pick = is_pick(&row.does);
                    if row.on && (pick || row.does == Do::Nothing && matches!(sub.page, super::sub::Page::Wifi)) {
                        pen.fill(plate(r), round, chosen)?;
                    }
                    if row.does != Do::Nothing {
                        hover(At::Row(i))?;
                    }
                    if row.on && pick {
                        pen.fill(D2D_RECT_F { left: r.left, right: r.left + 3.0 * s, top: mid - 8.0 * s, bottom: mid + 8.0 * s }, 1.5 * s, accent)?;
                    }
                    // (A weak network's sign lies over the whole one, faint.)
                    if row.bars.is_some_and(|n| n < 4) {
                        pen.glyph(sign(Symbol::Wifi), around(sign_x, mid, 14.0), 16.0, tone(0.3, 0.25))?;
                    }
                    if let Some(sign) = sign_of {
                        pen.glyph(sign, around(sign_x, mid, 14.0), 16.0, if row.on && !pick { accent } else { ink })?;
                    }
                    say(D2D_RECT_F { right: end - if row.away { 24.0 * s } else { 0.0 }, ..words })?;
                    if row.away {
                        pen.glyph(crate::lang::more(), around(end - 6.0 * s, mid, 8.0), 12.0, quiet)?;
                    }
                }
                Look::Level(v) => {
                    let line = line(r, s);
                    let mid = (line.top + line.bottom) / 2.0;
                    if !row.name.is_empty() {
                        pen.text(&row.name, D2D_RECT_F { top: r.top + 6.0 * s, bottom: r.top + 24.0 * s, ..words }, CAPTION, quiet)?;
                    }
                    let place = around(sign_x, mid, 8.0);
                    match (&row.icon, sign_of) {
                        (Some(icon), _) => pen.picture(icon, place)?,
                        (None, Some(sign)) => pen.glyph(sign, place, 16.0, ink)?,
                        _ => {}
                    }
                    // (As the sliders on the panel itself.)
                    let silent = matches!(row.symbol, Some(Symbol::Muted | Symbol::MicOff));
                    let body = if silent { tone(0.55, 0.55) } else { accent };
                    let x = line.left + (line.right - line.left) * v;
                    pen.fill(D2D_RECT_F { left: line.left - KNOB * s, right: line.right + KNOB * s, ..line }, 2.0 * s, tone(0.35, 0.3))?;
                    pen.fill(D2D_RECT_F { left: line.left - KNOB * s, right: x, ..line }, 2.0 * s, body)?;
                    pen.fill(around(x, mid, KNOB), KNOB * s, if dark { hex(0x454545, 1.0) } else { hex(0xFFFFFF, 1.0) })?;
                    if !dark {
                        let edge = crate::gfx::ring(around(x, mid, KNOB), KNOB * s, 1.0);
                        unsafe { ctx.DrawRoundedRectangle(&edge, &ctx.CreateSolidColorBrush(&hex(0x000000, 0.12), None)?, 1.0, None) };
                    }
                    pen.fill(around(x, mid, if sub.drag == Some(i) || lit(At::Row(i)) { 7.0 } else { 5.0 }), KNOB * s, body)?;
                    if row.does != Do::Seek {
                        pen.ending(&format!("{}", (v * 100.0).round()), D2D_RECT_F { left: end - NUMBER * s, right: end, top: mid - 10.0 * s, bottom: mid + 10.0 * s }, CAPTION, ink)?;
                    }
                }
                Look::Media { playing } => {
                    for (b, sign) in ["\u{E892}", if playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"].into_iter().enumerate() {
                        hover(At::Media(b))?;
                        pen.glyph(sign, q.sub_rect(At::Media(b)), 16.0, ink)?;
                    }
                }
            }
        }
        // How far down a longer list is.
        if sub.beyond > 0.5 {
            let (seen, all) = ((list.bottom - list.top) / s, (list.bottom - list.top) / s + sub.beyond);
            let tall = ((seen - 8.0) * seen / all).max(24.0);
            let top = list.top + (4.0 + (seen - 8.0 - tall) * (sub.scroll / sub.beyond).clamp(0.0, 1.0)) * s;
            pen.fill(D2D_RECT_F { left: card.right - 4.0 * s, right: card.right - 2.0 * s, top, bottom: top + tall * s }, s, faint)?;
        }
        Ok(())
    })();
    unsafe { ctx.PopAxisAlignedClip() };
    listed?;

    // The strip along the bottom, as under the tiles.
    let strip = D2D_RECT_F { top: card.bottom - FOOT * s, ..card };
    pen.fill(strip, 0.0, strip_tone(dark))?;
    pen.fill(D2D_RECT_F { bottom: strip.top + 1.0, ..strip }, 0.0, tone(0.08, 0.08))?;
    hover(At::Foot)?;
    let foot = q.sub_rect(At::Foot);
    pen.text(foot_link(sub.page).0, D2D_RECT_F { left: foot.left + (SIGN - INSET) * s, ..foot }, CAPTION, quiet)?;
    if q.sub_parts().contains(&At::Again) {
        hover(At::Again)?;
        pen.glyph("\u{E72C}", again(card, s), 14.0, ink)?;
    }
    Ok(())
}

/// The strip along the bottom is a little darker than the panel, here and under the tiles.
pub(super) fn strip_tone(dark: bool) -> D2D1_COLOR_F {
    hex(0x000000, if dark { 0.2 } else { 0.03 })
}

fn hex(c: u32, a: f32) -> D2D1_COLOR_F {
    let part = |by: u32| ((c >> by) & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_levels_line_lies_between_its_sign_and_its_number() {
        for s in [1.0, 1.25, 1.5, 2.0] {
            let row = D2D_RECT_F { left: INSET * s, top: 0.0, right: (W - INSET) * s, bottom: 60.0 * s };
            let line = line(row, s);
            // The knob at either end stays clear of the sign and the number.
            assert!((line.left - KNOB * s - WORDS * s).abs() < 0.01);
            assert!((line.right + KNOB * s - (W - END - NUMBER) * s).abs() < 0.01);
            assert!((line.top + line.bottom) / 2.0 + KNOB * s <= row.bottom);
        }
    }

    #[test]
    fn a_network_heard_better_shows_more_waves() {
        let all: Vec<_> = (1..=4).map(waves).collect();
        assert!(all.windows(2).all(|w| w[0] != w[1]));
        assert_eq!(all[3], sign(Symbol::Wifi));
    }

    #[test]
    fn the_button_to_look_again_is_on_the_strip_clear_of_the_side() {
        let card = D2D_RECT_F { left: 0.0, top: 0.0, right: W, bottom: 400.0 };
        let r = again(card, 1.0);
        assert!(r.top >= 400.0 - FOOT && r.bottom <= 400.0 && r.right <= W - INSET);
    }
}
