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

/// How long (ms) until the sky of weather `code` is drawn again, where `usual` is how long it takes
/// on a PC that's plugged in. On a laptop's battery it takes longer.
pub fn pace(code: u32, usual: u32) -> u32 {
    if crate::power::on_battery() { calm_pace(sign(code), usual) } else { usual }
}

/// On battery: what falls is quick, so it gets more pictures a second than what only drifts or glows.
fn calm_pace(sky: Sign, usual: u32) -> u32 {
    let calm = match sky {
        Sign::Drizzle | Sign::Rain | Sign::Snow | Sign::Thunder => 133,
        Sign::Clear | Sign::MostlyClear | Sign::PartlyCloudy | Sign::Cloudy | Sign::Fog => 250,
    };
    calm.max(usual)
}

/// A number from 0 to 1 that's always the same for particle `i`'s trait `k`.
fn hash(i: usize, k: u32) -> f32 {
    let mut n = (i as u32).wrapping_mul(0x9E37_79B1) ^ k.wrapping_mul(0x85EB_CA6B);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2C1B_3C6D);
    n ^= n >> 13;
    (n & 0xFFFF) as f32 / 65536.0
}

// Nothing below is spread over the widget's width: a widget being made wider or narrower shows
// more or less of the same sky, and what's in it carries on where it was.

/// Columns for something that takes `room` square DIPs each in a sky `h` tall: how far apart
/// they are, and how many reach across `w`.
fn columns(w: f32, h: f32, room: f32) -> (f32, usize) {
    let apart = (room / h).max(5.0);
    (apart, (w / apart).ceil() as usize + 1)
}

/// How far along the clouds' way repeats.
const LANE: f32 = 240.0;

/// Where cloud `i` of each `n` to a lane is along it at `t` seconds.
fn drifted(i: usize, n: usize, t: f32) -> f32 {
    ((i as f32 + 0.3 * hash(i, 4)) * LANE / n as f32 + t * (3.0 + 2.0 * hash(i, 2))) % LANE
}

/// The weather `code` moving over `r` (DIPs), at `t` seconds. `light`: it stands on something light.
pub fn weather(pen: &Pen, code: u32, day: bool, r: D2D_RECT_F, t: f32, light: bool) -> Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w < 4.0 || h < 4.0 {
        return Ok(());
    }
    unsafe { pen.ctx.PushAxisAlignedClip(&pen.px(r), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = scene(pen, sign(code), day, r, t, light, true);
    unsafe { pen.ctx.PopAxisAlignedClip() };
    drawn
}

/// The same on a dock at the side: without the clouds, which would only ever be half there.
pub fn weather_beside(pen: &Pen, code: u32, day: bool, r: D2D_RECT_F, t: f32, light: bool) -> Result<()> {
    unsafe { pen.ctx.PushAxisAlignedClip(&pen.px(r), D2D1_ANTIALIAS_MODE_ALIASED) };
    let drawn = scene(pen, sign(code), day, r, t, light, false);
    unsafe { pen.ctx.PopAxisAlignedClip() };
    drawn
}

#[allow(clippy::too_many_arguments)]
fn scene(pen: &Pen, sky: Sign, day: bool, r: D2D_RECT_F, t: f32, light: bool, cloudy: bool) -> Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // Where `i` is on its way through `span`, going `speed` DIPs a second.
    let along = |i: usize, speed: f32, span: f32| (hash(i, 1) + t * speed * (0.8 + 0.4 * hash(i, 2)) / span).fract() * span;
    let clouds = |n: usize, strength: f32| -> Result<()> {
        let c = if light { (0.42, 0.53, 0.70) } else { (1.0, 1.0, 1.0) };
        let b: ID2D1Brush = pen.brush(c, 1.0)?.cast()?;
        for i in 0..if cloudy { n } else { 0 } {
            let k = (h * 0.55).clamp(20.0, 64.0) * (0.75 + 0.5 * hash(i, 3));
            let y = r.top + h * (0.22 + 0.62 * ((i as f32 * 0.618 + 0.2) % 1.0));
            // (The one coming in from the left, and on to the right edge.)
            let mut x = r.left + drifted(i, n, t) - LANE;
            while x - 0.5 * k < r.right {
                if x + 0.5 * k > r.left {
                    pen.faded(strength, |p| {
                        p.dot(x - 0.27 * k, y + 0.04 * k, 0.17 * k, &b);
                        p.dot(x, y - 0.06 * k, 0.24 * k, &b);
                        p.dot(x + 0.26 * k, y + 0.02 * k, 0.19 * k, &b);
                        p.fill(rect(x - 0.3 * k, y, x + 0.3 * k, y + 0.21 * k), 0.1 * k, &b);
                        Ok(())
                    })?;
                }
                x += LANE;
            }
        }
        Ok(())
    };
    let stars = |room: f32| -> Result<()> {
        let c = if light { (0.32, 0.38, 0.68) } else { (1.0, 0.98, 0.90) };
        let b = pen.brush(c, 1.0)?;
        let (apart, n) = columns(w, h, room);
        for i in 0..n {
            let twinkle = (t * (0.6 + hash(i, 3)) + hash(i, 4) * std::f32::consts::TAU).sin();
            unsafe { b.SetOpacity(0.18 + 0.42 * twinkle.max(0.0)) };
            let x = r.left + apart * (i as f32 + hash(i, 5));
            let y = r.top + h * (0.08 + 0.84 * hash(i, 6));
            pen.dot(x, y, 0.6 + 0.7 * hash(i, 7), &b.cast()?);
        }
        Ok(())
    };
    let falling = |room: f32, speed: f32, long: f32, strength: f32| -> Result<()> {
        let c = if light { (0.10, 0.40, 0.76) } else { (0.80, 0.90, 1.0) };
        let b: ID2D1Brush = pen.brush(c, strength)?.cast()?;
        let line = pen.round_line()?;
        let (apart, n) = columns(w, h, room);
        for i in 0..n {
            let span = h + long + 2.0;
            let x = r.left + apart * (i as f32 + hash(i, 5));
            let y = r.top - long + along(i, speed, span);
            unsafe { pen.ctx.DrawLine(pen.at(x, y), pen.at(x - long * 0.32, y + long), &b, 1.1 * pen.s, &line) };
        }
        Ok(())
    };
    match sky {
        Sign::Clear | Sign::MostlyClear => {
            if day {
                // Sunlight coming in from the top right corner: it thins to nothing with no
                // edge, so it never reads as a shape behind the words.
                let (r_, g, b) = if light { (1.0, 0.66, 0.10) } else { (1.0, 0.90, 0.55) };
                let strength = if light { 0.30 } else { 0.24 } * (1.0 + 0.16 * (t * 0.7).sin());
                let stops = [(0.0, 1.0), (0.25, 0.6), (0.5, 0.27), (0.75, 0.07), (1.0, 0.0)]
                    .map(|(position, a)| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: r_, g, b, a: a * strength } });
                let reach = (h * 1.2).min(w * 0.7).min(190.0) * pen.s;
                unsafe {
                    let plain: ID2D1RenderTarget = pen.ctx.cast()?;
                    let stops = plain.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                    let corner = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pen.at(r.right, r.top), gradientOriginOffset: Default::default(), radiusX: reach, radiusY: reach };
                    let sun: ID2D1Brush = plain.CreateRadialGradientBrush(&corner, None, &stops)?.cast()?;
                    pen.ctx.FillRectangle(&pen.px(r), &sun);
                }
            } else {
                stars(650.0)?;
            }
            if sky == Sign::MostlyClear { clouds(1, 0.13)?; }
        }
        Sign::PartlyCloudy | Sign::Cloudy => {
            if !day { stars(1100.0)?; }
            let n = if sky == Sign::Cloudy { 3 } else { 2 };
            clouds(n + 1, if sky == Sign::Cloudy { 0.18 } else { 0.15 })?;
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
        Sign::Drizzle => falling(380.0, 26.0, 4.0, 0.34)?,
        Sign::Rain => falling(430.0, 58.0, 9.0, 0.32)?,
        Sign::Thunder => {
            // A far flash now and then.
            let age = t % 7.0;
            if age < 0.45 {
                let b: ID2D1Brush = pen.brush((1.0, 0.97, 0.85), 0.13 * (1.0 - age / 0.45))?.cast()?;
                pen.fill(r, 0.0, &b);
            }
            falling(430.0, 66.0, 10.0, 0.32)?;
        }
        Sign::Snow => {
            let c = if light { (0.30, 0.52, 0.82) } else { (1.0, 1.0, 1.0) };
            let b: ID2D1Brush = pen.brush(c, 0.55)?.cast()?;
            let (apart, n) = columns(w, h, 420.0);
            for i in 0..n {
                let span = h + 6.0;
                let y = r.top - 3.0 + along(i, 11.0, span);
                let x = r.left + apart * (i as f32 + hash(i, 5)) + 3.0 * (t * 0.9 + 7.0 * hash(i, 6)).sin();
                pen.dot(x, y, 0.8 + 0.9 * hash(i, 7), &b);
            }
        }
    }
    Ok(())
}

#[test]
fn on_battery_the_sky_is_drawn_less_often() {
    for usual in [66, 90, 100] {
        for code in [0, 1, 2, 3, 45, 51, 61, 71, 95] {
            assert!(calm_pace(sign(code), usual) > usual);
        }
        assert!(calm_pace(Sign::Rain, usual) < calm_pace(Sign::Cloudy, usual), "rain is quicker than clouds");
    }
    // Never more often than when plugged in.
    assert_eq!(calm_pace(Sign::Rain, 500), 500);
}

#[test]
fn a_wider_sky_only_shows_more_of_the_same_one() {
    let (narrow, few) = columns(90.0, 60.0, 430.0);
    let (wide, many) = columns(300.0, 60.0, 430.0);
    assert_eq!(narrow, wide);
    assert!(many > few);
    // Where a cloud is doesn't ask how wide the widget is, and it moves on steadily.
    for i in 0..3 {
        let step = (drifted(i, 3, 1000.1) - drifted(i, 3, 1000.0) + LANE) % LANE;
        assert!(step > 0.2 && step < 0.6, "{step}");
    }
}
