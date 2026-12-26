//! How fast things move, from the Animations settings, readable from anywhere (any thread).
//!
//! Each kind of animation has its own speed, and an overall speed scales them all: at 200 %
//! everything takes half as long. "Reduce motion" swaps the big moves (pop-ups growing out of
//! the dock, the magic lamp, bouncing icons) for short fades.

use crate::config::AnimationConfig;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};

#[derive(Clone, Copy)]
pub enum Kind {
    /// Quick Settings, the calendar, menus and the overflow pop-up.
    Popup,
    /// The magic-lamp minimize.
    Lamp,
    /// Window previews.
    Preview,
}

static OVERALL: AtomicU32 = AtomicU32::new(100);
static POPUP: AtomicU32 = AtomicU32::new(100);
static LAMP: AtomicU32 = AtomicU32::new(100);
static PREVIEW: AtomicU32 = AtomicU32::new(100);
static REDUCE: AtomicBool = AtomicBool::new(false);
static HOVER_GLIDE: AtomicBool = AtomicBool::new(true);
static SOFT: AtomicBool = AtomicBool::new(false);

/// Liquid glass has its own movements (see [`soft`]).
pub fn set_soft(on: bool) {
    SOFT.store(on, Relaxed);
}

/// With liquid glass: menus, pop-ups and the dock's icons move the liquid glass way.
pub fn soft() -> bool {
    SOFT.load(Relaxed)
}

/// With liquid glass, Windows' own "Animation effects" switch stills everything.
pub fn still() -> bool {
    // (Test runners have the switch off.)
    if cfg!(test) || !soft() {
        return false;
    }
    let mut on = windows::Win32::Foundation::BOOL(1);
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    asked.is_ok() && !on.as_bool()
}

/// Takes the speeds from the settings (called whenever they're loaded).
pub fn apply(cfg: &AnimationConfig) {
    OVERALL.store(cfg.anim_speed.round() as u32, Relaxed);
    POPUP.store(cfg.popup_speed.round() as u32, Relaxed);
    LAMP.store(cfg.lamp_speed.round() as u32, Relaxed);
    PREVIEW.store(cfg.preview_speed.round() as u32, Relaxed);
    REDUCE.store(cfg.reduce_motion, Relaxed);
    HOVER_GLIDE.store(cfg.hover_glide, Relaxed);
}

/// Highlights slide from one thing to the next ("Slide hover highlights"), rather than fade in place.
pub fn hover_glides() -> bool {
    HOVER_GLIDE.load(Relaxed) && !reduced()
}

/// Windows' "Animation effects" switch (Settings > Accessibility > Visual effects).
pub fn windows_animates() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = windows::Win32::Foundation::BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}

/// Big moves are swapped for short fades.
pub fn reduced() -> bool {
    REDUCE.load(Relaxed) || still()
}

/// How long an animation of `kind` that takes `base` ms at normal speed takes now.
pub fn ms_dock(base: u32) -> u32 {
    scaled(base as f32, OVERALL.load(Relaxed) as f32, 100.0).round() as u32
}

pub fn ms(base: u32, kind: Kind) -> u32 {
    msf(base as f32, kind).round() as u32
}

pub fn msf(base: f32, kind: Kind) -> f32 {
    let each = match kind {
        Kind::Popup => &POPUP,
        Kind::Lamp => &LAMP,
        Kind::Preview => &PREVIEW,
    };
    scaled(base, OVERALL.load(Relaxed) as f32, each.load(Relaxed) as f32)
}

/// `base` at `overall` % and `each` % speed (both kept to 25-400 %, so nothing is instant or endless).
pub fn scaled(base: f32, overall: f32, each: f32) -> f32 {
    let speed = (overall.clamp(25.0, 400.0) / 100.0) * (each.clamp(25.0, 400.0) / 100.0);
    base / speed
}

/// Liquid glass's bounce while an app starts: even hops, each this long, until its window shows
/// (and no more than [`HOPS_MOST`]).
pub(crate) const HOP_MS: u32 = 700;
pub(crate) const HOPS_MOST: i32 = 8;

/// One of those hops: up and back down under gravity, a quarter of the icon high. Points along
/// it, as in [`bounce_path`].
pub fn hop_path(base: f32) -> Vec<(f32, f32, f32, f32)> {
    (0..=44).map(|i| {
        let t = i as f32 / 44.0;
        (t, -0.25 * base * 4.0 * t * (1.0 - t), 1.0, 1.0)
    }).collect()
}

/// The first hop's height relative to the icon side.
pub(crate) const BOUNCE_HEIGHT: f32 = 0.42;

/// An icon bouncing as its app starts, like a ball: a little crouch (it squashes), a throw up
/// and back under gravity, three times, each lower and so quicker. `base`: the icon's size.
/// Returns points along it (time from 0 to 1, how high: negative is up, how wide, how tall)
/// and how long it all takes in ms.
pub fn bounce_path(base: f32) -> (Vec<(f32, f32, f32, f32)>, f32) {
    // Each hop's height, as a share of the icon. Gravity is slower than real (at icon size
    // real gravity looks twitchy) and grows with the icon, so a bounce takes as long at any size.
    const HOPS: [f32; 3] = [BOUNCE_HEIGHT, 0.2, 0.07];
    const CROUCH_MS: f32 = 70.0;
    const REST_MS: f32 = 60.0;
    let g = 0.0009 * base / 46.0;
    let hops: Vec<(f32, f32)> = HOPS.iter().map(|k| (k * base, 2.0 * (2.0 * k * base / g).sqrt())).collect();
    let total = hops.iter().map(|h| CROUCH_MS + h.1).sum::<f32>() + REST_MS;
    let at = |t: f32| -> (f32, f32, f32) {
        let mut start = 0.0;
        for &(h, flight) in &hops {
            if t < start + CROUCH_MS {
                // Squashes and springs back, less for lower hops.
                let s = ((t - start) / CROUCH_MS * std::f32::consts::PI).sin() * 0.1 * h / (HOPS[0] * base);
                return (0.0, 1.0 + s * 0.6, 1.0 - s);
            }
            start += CROUCH_MS;
            if t < start + flight {
                let u = t - start;
                let v0 = g * flight / 2.0;
                return (-(v0 * u - 0.5 * g * u * u).max(0.0), 1.0, 1.0);
            }
            start += flight;
        }
        (0.0, 1.0, 1.0)
    };
    // About one point every 8 ms (the compositor draws straight lines between them).
    let n = (total / 8.0).ceil() as usize;
    let mut frames: Vec<(f32, f32, f32, f32)> = (0..n)
        .map(|i| {
            let t = total * i as f32 / n as f32;
            let (y, sx, sy) = at(t);
            (i as f32 / n as f32, y, sx, sy)
        })
        .collect();
    frames.push((1.0, 0.0, 1.0, 1.0));
    (frames, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bounce_crouches_hops_lower_each_time_and_lands() {
        let (frames, total) = bounce_path(46.0);
        // Three hops after a crouch each: about 1.1 s in all.
        assert!(total > 1000.0 && total < 1300.0, "{total}");
        // Starts and ends resting, the right way up and full size.
        assert_eq!(frames.first().map(|f| (f.1, f.2, f.3)), Some((0.0, 1.0, 1.0)));
        assert_eq!(frames.last().map(|f| (f.0, f.1, f.2, f.3)), Some((1.0, 0.0, 1.0, 1.0)));
        // Goes up (negative y) about 42% of the icon at most, never below its spot.
        let top = frames.iter().map(|f| f.1).fold(0.0f32, f32::min);
        assert!((top + 0.42 * 46.0).abs() < 0.8, "{top}");
        assert!(frames.iter().all(|f| f.1 <= 0.0));
        // Squashes (wider, shorter) only a little.
        assert!(frames.iter().all(|f| f.3 >= 0.88 && f.2 <= 1.07));
        assert!(frames.iter().any(|f| f.3 < 0.95));
        assert!(frames.windows(2).all(|w| w[1].0 > w[0].0));
    }

    #[test]
    fn a_hop_leaves_and_lands_where_it_stood() {
        let hop = hop_path(48.0);
        assert_eq!((hop[0].1.abs(), hop.last().unwrap().1.abs()), (0.0, 0.0));
        assert!((hop.iter().map(|f| f.1).fold(0.0f32, f32::min) + 12.0).abs() < 0.1);
    }

    #[test]
    fn double_speed_halves_the_time_and_speeds_multiply() {
        assert_eq!(scaled(300.0, 100.0, 100.0), 300.0);
        assert_eq!(scaled(300.0, 200.0, 100.0), 150.0);
        assert_eq!(scaled(300.0, 200.0, 50.0), 300.0);
        assert_eq!(scaled(300.0, 50.0, 100.0), 600.0);
    }
}
