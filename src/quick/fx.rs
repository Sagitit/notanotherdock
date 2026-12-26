//! How the liquid glass Quick Settings' symbols move when they're clicked or what they show
//! changes. Everything is worked out from how long ago it started: nothing runs once it's over.

use crate::symbols::Symbol;
use std::time::Instant;

/// What a symbol does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move {
    /// Down, up past its size, and back: a click.
    Bounce,
    /// Windows' own way: pressed in and eased back, never past its size.
    Press,
    /// A bell's shake: sound on or off.
    Shake,
    /// Once round (dark mode's half disc, the gear).
    Turn,
    /// A push to the left or right: previous, next.
    Back,
    Forward,
    /// The old symbol shrinks away and the new one grows in its place.
    Swap(Symbol),
    /// Lights up from the bottom: Wi-Fi's waves, one after the other.
    Fill,
    /// The white circle behind it comes or goes.
    Light,
}

impl Move {
    /// How long it takes at normal speed (ms).
    pub fn ms(self) -> f32 {
        match self {
            Move::Bounce => 460.0,
            Move::Press => 250.0,
            Move::Shake => 620.0,
            Move::Turn => 520.0,
            Move::Back | Move::Forward => 340.0,
            Move::Swap(_) => 360.0,
            Move::Fill => 640.0,
            Move::Light => 220.0,
        }
    }
}

/// How a symbol is drawn at this moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub scale: f32,
    /// Degrees, clockwise.
    pub turn: f32,
    /// How far to the right, as a share of its size.
    pub dx: f32,
}

pub const REST: Pose = Pose { scale: 1.0, turn: 0.0, dx: 0.0 };

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The pose `t` (0 to 1) of the way through `m`. It starts and ends at rest.
pub fn pose(m: Move, t: f32) -> Pose {
    use std::f32::consts::PI;
    if !(0.0..1.0).contains(&t) {
        return REST;
    }
    match m {
        // A quick dip, then a spring past full size that dies away.
        Move::Bounce => {
            let scale = if t < 0.18 {
                1.0 - 0.2 * (t / 0.18 * PI / 2.0).sin()
            } else {
                let u = (t - 0.18) / 0.82;
                1.0 + (1.0 - u) * (1.0 - u) * (-0.2 * (u * 3.0 * PI).cos() + 0.24 * (u * 3.0 * PI).sin())
            };
            Pose { scale, ..REST }
        }
        Move::Press => Pose { scale: 1.0 - 0.18 * if t < 0.3 { (t / 0.3 * PI / 2.0).sin() } else { (1.0 - (t - 0.3) / 0.7).powi(3) }, ..REST },
        Move::Shake => Pose { turn: 18.0 * (t * 7.0 * PI).sin() * (1.0 - t) * (1.0 - t), ..REST },
        Move::Turn => Pose { turn: 360.0 * smooth(t), ..REST },
        Move::Back => Pose { dx: -0.22 * (t * PI).sin(), ..REST },
        Move::Forward => Pose { dx: 0.22 * (t * PI).sin(), ..REST },
        Move::Swap(_) | Move::Fill | Move::Light => REST,
    }
}

/// A swap at `t`: how big and how strong the old symbol and the new one are.
pub fn swap(t: f32) -> ((f32, f32), (f32, f32)) {
    let t = t.clamp(0.0, 1.0);
    let out = smooth(t / 0.4);
    let in_ = ((t - 0.3) / 0.7).clamp(0.0, 1.0);
    // Past full size and back, as it lands.
    let grown = 1.0 + 2.7 * (in_ - 1.0).powi(3) + 1.7 * (in_ - 1.0).powi(2);
    ((1.0 - 0.45 * out, 1.0 - out), (0.55 + 0.45 * grown, smooth(in_ * 2.5)))
}

/// Something that moves: which one (`K`), how, and since when.
pub struct Moves<K> {
    going: Vec<(K, Move, Instant, f32)>,
}

impl<K> Default for Moves<K> {
    fn default() -> Self {
        Moves { going: Vec::new() }
    }
}

impl<K: Copy + PartialEq> Moves<K> {
    /// Starts `m` on `key` (in place of what it was doing of the same sort: a swap or the light
    /// behind go on beside a bounce).
    pub fn start(&mut self, key: K, m: Move, ms: f32) {
        let sort = |m: Move| match m {
            Move::Swap(_) | Move::Fill => 1,
            Move::Light => 2,
            _ => 0,
        };
        self.going.retain(|x| !(x.0 == key && sort(x.1) == sort(m)) && x.2.elapsed().as_secs_f32() * 1000.0 < x.3);
        self.going.push((key, m, Instant::now(), ms.max(1.0)));
    }

    fn of(&self, key: K) -> impl Iterator<Item = (Move, f32)> + '_ {
        self.going.iter().filter(move |x| x.0 == key).map(|x| (x.1, x.2.elapsed().as_secs_f32() * 1000.0 / x.3)).filter(|x| x.1 < 1.0)
    }

    pub fn pose(&self, key: K) -> Pose {
        self.of(key).map(|(m, t)| pose(m, t)).fold(REST, |a, b| Pose { scale: a.scale * b.scale, turn: a.turn + b.turn, dx: a.dx + b.dx })
    }

    /// The change of symbol under way: how, and how far.
    pub fn change(&self, key: K) -> Option<(Move, f32)> {
        self.of(key).find(|x| matches!(x.0, Move::Swap(_) | Move::Fill))
    }

    /// How far the light behind has come (1: all the way, or nothing's changing).
    pub fn light(&self, key: K) -> f32 {
        self.of(key).find(|x| x.0 == Move::Light).map_or(1.0, |x| smooth(x.1))
    }

    pub fn busy(&self) -> bool {
        self.going.iter().any(|x| x.2.elapsed().as_secs_f32() * 1000.0 < x.3)
    }

    pub fn clear(&mut self) {
        self.going.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_move_starts_and_ends_at_rest() {
        for m in [Move::Bounce, Move::Press, Move::Shake, Move::Turn, Move::Back, Move::Forward] {
            for t in [0.0, 0.9999, 1.0] {
                let p = pose(m, t);
                let turn = p.turn.rem_euclid(360.0).min(360.0 - p.turn.rem_euclid(360.0));
                assert!((p.scale - 1.0).abs() < 0.01 && turn < 0.5 && p.dx.abs() < 0.01, "{m:?} at {t}: {p:?}");
            }
        }
        // A bounce goes down first, then past its size.
        assert!(pose(Move::Bounce, 0.18).scale < 0.85);
        assert!((0..100).map(|i| pose(Move::Bounce, i as f32 / 100.0).scale).fold(0.0, f32::max) > 1.08);
    }

    #[test]
    fn a_swap_hands_over_from_the_old_symbol_to_the_new() {
        let (old, new) = swap(0.0);
        assert_eq!((old.1, new.1), (1.0, 0.0));
        let (old, new) = swap(1.0);
        assert_eq!(old.1, 0.0);
        assert!((new.0 - 1.0).abs() < 0.001 && new.1 == 1.0);
    }

    #[test]
    fn a_bounce_and_a_swap_run_beside_each_other() {
        let mut moves = Moves::<u8>::default();
        assert!(!moves.busy() && moves.light(1) == 1.0 && moves.pose(1) == REST);
        moves.start(1, Move::Bounce, 10_000.0);
        moves.start(1, Move::Swap(Symbol::Wifi), 10_000.0);
        moves.start(1, Move::Shake, 10_000.0);
        assert_eq!(moves.going.len(), 2);
        assert!(moves.busy() && moves.change(1).is_some() && moves.change(2).is_none());
    }
}
