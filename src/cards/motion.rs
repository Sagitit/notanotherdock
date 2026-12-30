//! The weather moving quietly behind a widget's words: rain and snow falling, clouds and fog
//! drifting, the sun glowing, stars twinkling. Faint, so the words stay easy to read, and still
//! (nothing drawn) with Windows' animations off.

use super::signs::{Sign, sign};
use super::*;

/// Seconds to draw by. None: nothing may move, so nothing is drawn.
pub fn now() -> Option<f32> {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    (crate::motion::windows_animates() && !crate::motion::reduced())
        .then(|| START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() % 3600.0)
}

/// A number from 0 to 1 that's always the same for particle `i`'s trait `k`.
fn hash(i: usize, k: u32) -> f32 {
    let mut n = (i as u32).wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA6B);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2C1B_3C6D);
    n ^= n >> 13;
    (n & 0xFFFF) as f32 / 65536.0
}

/// How many of something fit `area` (square DIPs), one to each `room`.
fn count(area: f32, room: f32, most: usize) -> usize {
    ((area / room).round() as usize).clamp(3, most)
}

/// The weather `code` moving over `r` (DIPs), at `t` seconds. `light`: it stands on something light.
pub fn weather(pen: &Pen, code: u32, day: bool, r: D2D_RECT_F, t: f32, light: bool) -> Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w < 4.0 || h < 4.0 {
        return Ok(());
    }
    unsafe { pen.ctx.PushAxisAlignedClip(&pen.px(r), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = scene(pen, sign(code), day, r, t, light);
    unsafe { pen.ctx.PopAxisAlignedClip() };
    drawn
}

fn scene(pen: &Pen, sky: Sign, day: bool, r: D2D_RECT_F, t: f32, light: bool) -> Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let area = w * h;
    // Where `i` is on its way through `span`, going `speed` DIPs a second.
    let along = |i: usize, speed: f32, span: f32| (hash(i, 1) + t * speed * (0.8 + 0.4 * hash(i, 2)) / span).fract() * span;
    let clouds = |n: usize, strength: f32| -> Result<()> {
        let c = if light { (0.42, 0.53, 0.70) } else { (1.0, 1.0, 1.0) };
        let b: ID2D1Brush = pen.brush(c, 1.0)?.cast()?;
        for i in 0..n {
            let k = (h * 0.55).clamp(20.0, 64.0) * (0.75 + 0.5 * hash(i, 3));
            // (Spread along the way, so they don't bunch up.)
            let span = w + 2.0 * k;
            let x = r.left - k + ((i as f32 / n as f32 + hash(i, 4) * 0.3 / n as f32) * span + t * (3.0 + 2.0 * hash(i, 2))) % span;
            let y = r.top + h * (0.22 + 0.62 * ((i as f32 * 0.618 + 0.2) % 1.0));
            pen.faded(strength, |p| {
                p.dot(x - 0.27 * k, y + 0.04 * k, 0.17 * k, &b);
                p.dot(x, y - 0.06 * k, 0.24 * k, &b);
                p.dot(x + 0.26 * k, y + 0.02 * k, 0.19 * k, &b);
                p.fill(rect(x - 0.3 * k, y, x + 0.3 * k, y + 0.21 * k), 0.1 * k, &b);
                Ok(())
            })?;
        }
        Ok(())
    };
    let stars = |n: usize| -> Result<()> {
        let c = if light { (0.32, 0.38, 0.68) } else { (1.0, 0.98, 0.90) };
        let b = pen.brush(c, 1.0)?;
        for i in 0..n {
            let twinkle = (t * (0.6 + hash(i, 3)) + hash(i, 4) * std::f32::consts::TAU).sin();
            unsafe { b.SetOpacity(0.18 + 0.42 * twinkle.max(0.0)) };
            // (A square's worth each, so they're spread out.)
            let x = r.left + w * ((i as f32 + hash(i, 5)) / n as f32);
            let y = r.top + h * (0.08 + 0.84 * hash(i, 6));
            pen.dot(x, y, 0.6 + 0.7 * hash(i, 7), &b.cast()?);
        }
        Ok(())
    };
    let falling = |n: usize, speed: f32, long: f32, strength: f32| -> Result<()> {
        let c = if light { (0.10, 0.40, 0.76) } else { (0.80, 0.90, 1.0) };
        let b: ID2D1Brush = pen.brush(c, strength)?.cast()?;
        let line = pen.round_line()?;
        for i in 0..n {
            let span = h + long + 2.0;
            let x = r.left + w * ((i as f32 + hash(i, 5)) / n as f32);
            let y = r.top - long + along(i, speed, span);
            unsafe { pen.ctx.DrawLine(pen.at(x, y), pen.at(x - long * 0.32, y + long), &b, 1.1 * pen.s, &line) };
        }
        Ok(())
    };
    match sky {
        Sign::Clear | Sign::MostlyClear => {
            if day {
                let c = if light { (1.0, 0.66, 0.10) } else { (1.0, 0.90, 0.55) };
                let breath = (t * 0.7).sin();
                let b: ID2D1Brush = pen.brush(c, 0.055)?.cast()?;
                let (x, y) = (r.left + (h * 0.55).min(w / 2.0), r.top + h / 2.0);
                for (i, k) in [0.45, 0.68, 0.95].into_iter().enumerate() {
                    pen.dot(x, y, h.min(90.0) * k * (1.0 + 0.09 * breath * (i + 1) as f32 / 2.0), &b);
                }
            } else {
                stars(count(area, 650.0, 40))?;
            }
            if sky == Sign::MostlyClear { clouds(1, 0.13)?; }
        }
        Sign::PartlyCloudy | Sign::Cloudy => {
            if !day { stars(count(area, 1100.0, 24))?; }
            let n = if sky == Sign::Cloudy { 3 } else { 2 };
            clouds(n + (w / 220.0) as usize, if sky == Sign::Cloudy { 0.18 } else { 0.15 })?;
        }
        Sign::Fog => {
            let c = if light { (0.40, 0.50, 0.66) } else { (1.0, 1.0, 1.0) };
            // Soft banks: each a few faint layers, one inside another, so none has a hard edge.
            let b: ID2D1Brush = pen.brush(c, 0.04)?.cast()?;
            for i in 0..3 {
                let y = r.top + h * (0.26 + 0.28 * i as f32);
                let drift = (t * 0.35 + i as f32 * 2.1).sin() * 16.0;
                let (from, to) = (r.left + w * 0.3 * hash(i, 1) + drift, r.right - w * 0.3 * hash(i, 2) + drift);
                for k in [1.0, 0.75, 0.5, 0.28] {
                    let tall = h * 0.26 * k;
                    let inset = w * 0.16 * (1.0 - k);
                    pen.fill(rect(from + inset, y - tall / 2.0, to - inset, y + tall / 2.0), tall / 2.0, &b);
                }
            }
        }
        Sign::Drizzle => falling(count(area, 380.0, 60), 26.0, 4.0, 0.34)?,
        Sign::Rain => falling(count(area, 430.0, 60), 58.0, 9.0, 0.32)?,
        Sign::Thunder => {
            // A far flash now and then.
            let age = t % 7.0;
            if age < 0.45 {
                let b: ID2D1Brush = pen.brush((1.0, 0.97, 0.85), 0.13 * (1.0 - age / 0.45))?.cast()?;
                pen.fill(r, 0.0, &b);
            }
            falling(count(area, 430.0, 60), 66.0, 10.0, 0.32)?;
        }
        Sign::Snow => {
            let c = if light { (0.30, 0.52, 0.82) } else { (1.0, 1.0, 1.0) };
            let b: ID2D1Brush = pen.brush(c, 0.55)?.cast()?;
            let n = count(area, 420.0, 60);
            for i in 0..n {
                let span = h + 6.0;
                let y = r.top - 3.0 + along(i, 11.0, span);
                let x = r.left + w * ((i as f32 + hash(i, 5)) / n as f32) + 3.0 * (t * 0.9 + 7.0 * hash(i, 6)).sin();
                pen.dot(x, y, 0.8 + 0.9 * hash(i, 7), &b);
            }
        }
    }
    Ok(())
}
