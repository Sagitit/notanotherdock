//! Liquid in a glass (the batteries' levels): knocked, it swings from side to side and ripples,
//! and settles by itself. Like real water in a small box it has two ways to swing, one with the
//! whole surface tilting and one with the middle rising as the sides sink, each on its own spring.

use std::time::Instant;

/// How fast each way swings (radians a second), and how fast it dies away.
const SWING: [f32; 2] = [13.0, 21.0];
const DAMPING: [f32; 2] = [3.4, 4.6];
/// The most either way moves the surface at the sides (px, before scaling).
const MOST: [f32; 2] = [7.0, 4.0];
/// Under this it's still.
const REST: f32 = 0.12;

#[derive(Default)]
pub struct Slosh {
    /// Where each way of swinging is, and how fast it moves.
    at: [f32; 2],
    speed: [f32; 2],
    last: Option<Instant>,
}

impl Slosh {
    /// The glass moved: `dx` to the right and `dy` up (px, before scaling). The water stays
    /// behind, piling up on the other side.
    pub fn knock(&mut self, dx: f32, dy: f32, now: Instant) {
        self.advance(now);
        for (i, by) in [dx * 9.0 + dy * 5.0, dy * 7.0 + dx * 1.6].into_iter().enumerate() {
            let most = MOST[i] * SWING[i];
            self.speed[i] = (self.speed[i] + by).clamp(-most, most);
        }
        self.last = Some(now);
    }

    pub fn moving(&self) -> bool {
        self.last.is_some()
    }

    /// The two swings now, to draw the surface with (see `rise`).
    pub fn at(&mut self, now: Instant) -> [f32; 2] {
        self.advance(now);
        self.at
    }

    fn advance(&mut self, now: Instant) {
        let Some(last) = self.last else { return };
        let t = now.saturating_duration_since(last).as_secs_f32();
        let mut still = true;
        for i in 0..2 {
            // A damped spring, worked out exactly, so slow frames can't upset it.
            let (d, w) = (DAMPING[i], (SWING[i] * SWING[i] - DAMPING[i] * DAMPING[i]).sqrt());
            let (x, v) = (self.at[i], self.speed[i]);
            let (sin, cos) = (w * t).sin_cos();
            let fade = (-d * t).exp();
            let b = (v + d * x) / w;
            self.at[i] = (fade * (x * cos + b * sin)).clamp(-MOST[i], MOST[i]);
            self.speed[i] = fade * (v * cos - (d * b + w * x) * sin);
            still &= self.at[i].abs() < REST && self.speed[i].abs() < REST * SWING[i];
        }
        self.last = Some(now);
        if still {
            *self = Slosh::default();
        }
    }
}

/// How far the surface is above its level at `x` (0 to 1 across the glass).
pub fn rise(swing: [f32; 2], x: f32) -> f32 {
    let a = std::f32::consts::PI * x;
    swing[0] * a.cos() + swing[1] * (2.0 * a).cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_knock_piles_water_up_behind_then_it_settles_by_itself() {
        let (mut s, t) = (Slosh::default(), Instant::now());
        assert!(!s.moving());
        // Moved to the left: the water rises on the right first.
        s.knock(-6.0, 0.0, t);
        let now = s.at(t + Duration::from_millis(50));
        assert!(rise(now, 1.0) > 1.0 && rise(now, 0.0) < -1.0);
        assert!(s.moving());
        for i in 1..=300 {
            let swing = s.at(t + Duration::from_millis(50 + i * 8));
            assert!(swing[0].abs() <= MOST[0] && swing[1].abs() <= MOST[1]);
        }
        assert!(!s.moving(), "still after 2.5 s");
        assert_eq!(s.at(t + Duration::from_secs(9)), [0.0, 0.0]);
    }

    #[test]
    fn the_same_amount_of_water_whatever_the_wave() {
        let sum: f32 = (0..1000).map(|i| rise([7.0, 4.0], (i as f32 + 0.5) / 1000.0)).sum();
        assert!(sum.abs() < 0.1);
    }

    #[test]
    fn many_knocks_never_throw_it_out_of_the_glass() {
        let (mut s, t) = (Slosh::default(), Instant::now());
        for i in 0..200 {
            s.knock(if i % 9 < 5 { 40.0 } else { -40.0 }, 10.0, t + Duration::from_millis(i * 8));
            let at = s.at(t + Duration::from_millis(i * 8 + 4));
            assert!(at[0].abs() <= MOST[0] && at[1].abs() <= MOST[1]);
        }
    }
}
