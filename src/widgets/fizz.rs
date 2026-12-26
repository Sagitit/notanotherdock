//! A battery on charge: its colour (orange, turning green as it fills up) and the bubbles fizzing
//! in it. Everything here is worked out from the time alone, so nothing needs remembering between
//! one picture and the next.

use crate::cards::Rgb;

const ORANGE: Rgb = (1.0, 0.52, 0.10);

/// Orange up to 80%, then turning to `green`, all of it from 95%.
pub fn colour(percent: u32, green: Rgb) -> Rgb {
    let t = ((percent as f32 - 80.0) / 15.0).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    // (Round the colour wheel, by way of yellow: straight across would pass through a muddy olive.)
    let ((h, s, v), (gh, gs, gv)) = (to_hsv(ORANGE), to_hsv(green));
    from_hsv(h + (gh - h) * t, s + (gs - s) * t, v + (gv - v) * t)
}

/// Hue (in sixths of a turn), saturation and brightness.
fn to_hsv((r, g, b): Rgb) -> (f32, f32, f32) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0.0 { 0.0 } else if max == r { ((g - b) / d).rem_euclid(6.0) } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h, if max <= 0.0 { 0.0 } else { d / max }, max)
}

fn from_hsv(h: f32, s: f32, v: f32) -> Rgb {
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    (f(5.0), f(3.0), f(1.0))
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

/// A number from 0 to 1 that's always the same for the same `i`.
fn chance(i: f32) -> f32 {
    ((i * 91.7 + 13.1).sin() * 43758.547).rem_euclid(1.0)
}

/// Bubble `i` of those from `seed`, `t` seconds on: how far it has got (0 to 1, over and over at
/// its own pace), and three numbers of its own for where it goes and how big it is.
pub fn bubble(t: f32, seed: usize, i: usize) -> (f32, [f32; 3]) {
    let of = |add: usize| chance((seed * 7 + i + add) as f32);
    let own = [of(0), of(40), of(80)];
    ((t * (0.34 + 0.54 * own[0]) + own[1]).rem_euclid(1.0), own)
}

/// Its size (DIPs), growing a little on the way up.
pub fn size(q: f32, own: f32) -> f32 {
    (0.8 + 2.1 * own * own) * (0.75 + 0.35 * q)
}

/// How far (DIPs) the surface is above its level at `x` (0 to 1 across it), `t` seconds on, when
/// nothing has knocked it: a slow swell `most` high. `back`: the far side, which runs the other way.
pub fn swell(t: f32, x: f32, most: f32, speed: f32, back: bool) -> f32 {
    let (way, ahead) = if back { (-1.0, 2.4) } else { (1.0, 0.0) };
    most * ((x * 7.2 + t * speed * way + ahead).sin() + 0.45 * (x * 15.0 + t * speed * 1.7).sin()) / 1.45
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orange_until_nearly_full_then_green() {
        let green = (0.2, 0.7, 0.3);
        let close = |a: Rgb, b: Rgb| (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs() < 1e-5;
        assert!(close(colour(0, green), ORANGE) && close(colour(80, green), ORANGE));
        for p in [95, 100] {
            let c = colour(p, green);
            assert!(close(c, green));
        }
        let between = colour(88, green);
        assert!(between.0 < ORANGE.0 && between.0 > green.0);
    }

    #[test]
    fn bubbles_and_swell_stay_in_bounds() {
        for i in 0..200 {
            let t = i as f32 * 0.173;
            let (q, own) = bubble(t, 3, i);
            assert!((0.0..=1.0).contains(&q) && own.iter().all(|v| (0.0..=1.0).contains(v)));
            assert!(size(q, own[2]) < 4.0);
            assert!(swell(t, (i % 25) as f32 / 24.0, 1.1, 1.6, i % 2 == 0).abs() <= 1.1001);
        }
    }
}
