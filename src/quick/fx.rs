//! How the liquid glass Quick Settings' symbols move when they're clicked or what they show
//! changes. Everything is worked out from how long ago it started: nothing runs once it's over.

use crate::symbols::Symbol;
use crate::tiles::Tile;
use std::time::Instant;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext};
use windows::core::Result;

/// What a symbol does. Only the symbol moves: the button round it stays still.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move {
    /// Down, up past its size, and back: a click.
    Bounce,
    /// Windows' own way: pressed in and eased back, never past its size.
    Press,
    /// Once round (dark mode's half disc, the gear).
    Turn,
    /// A push to the left or right: previous, next.
    Back,
    Forward,
    /// The old symbol shrinks away and the new one grows in its place.
    Swap(Symbol),
    /// Wi-Fi: the dot, then each wave lights, one after the other.
    Fill,
    /// Wi-Fi going off: it sinks a little and comes back up.
    Sink,
    /// The Bluetooth rune turns once about its upright.
    Flip,
    /// The speaker shakes its head: no more sound.
    Refuse,
    /// Sound comes back: it fills from the speaker outwards.
    Sweep,
    /// The power mode's sign drops into place.
    Drop,
    /// The moon tips over and rights itself.
    Tilt,
    /// Comes up from below, as over a horizon: night light on, HDR.
    Rise,
    /// Two snips of the scissors.
    Chop,
    /// A second screen slides out beside the first and back.
    Slide,
    /// Waves go out from the corner.
    Radiate,
    /// The figure stretches up, feet where they are.
    Stretch,
    /// Words arriving, a few letters at a time.
    Typing,
    /// The microphone nods.
    Bob,
    /// Rocks from side to side: headphones.
    Sway,
    /// The white circle behind it comes or goes.
    Light,
}

impl Move {
    /// How long it takes at normal speed (ms).
    pub fn ms(self) -> f32 {
        match self {
            Move::Bounce => 460.0,
            Move::Press => 250.0,
            Move::Refuse => 520.0,
            Move::Turn | Move::Flip | Move::Tilt => 520.0,
            Move::Back | Move::Forward => 340.0,
            Move::Swap(_) => 360.0,
            Move::Fill | Move::Radiate | Move::Typing => 640.0,
            Move::Sweep => 500.0,
            Move::Sink | Move::Bob => 360.0,
            Move::Drop | Move::Rise => 440.0,
            Move::Chop | Move::Slide | Move::Stretch => 480.0,
            Move::Sway => 600.0,
            Move::Light => 220.0,
        }
    }
}

/// How much of a symbol is lit so far (the rest is faint), and from where.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cut {
    None,
    /// From the bottom up.
    Up(f32),
    /// From left to right.
    Right(f32),
    /// Out from the bottom left corner.
    Corner(f32),
}

/// How a symbol is drawn at this moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub scale: f32,
    /// Width and height, each on its own.
    pub wide: f32,
    pub tall: f32,
    /// Degrees, clockwise.
    pub turn: f32,
    /// How far to the right and down, as shares of its size.
    pub dx: f32,
    pub dy: f32,
    pub cut: Cut,
}

pub const REST: Pose = Pose { scale: 1.0, wide: 1.0, tall: 1.0, turn: 0.0, dx: 0.0, dy: 0.0, cut: Cut::None };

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
    // Out and back: nothing at both ends.
    let hump = (t * PI).sin();
    // From 1 down to 0, quickly at first.
    let left = (1.0 - t).powi(3);
    // Lit in `n` steps, each eased.
    let steps = |n: f32| {
        let at = (t / 0.85).min(1.0) * n;
        ((at.floor() + smooth(at.fract() * 1.6)) / n).min(1.0)
    };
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
        Move::Turn => Pose { turn: 360.0 * smooth(t), ..REST },
        Move::Back => Pose { dx: -0.22 * hump, ..REST },
        Move::Forward => Pose { dx: 0.22 * hump, ..REST },
        Move::Fill => Pose { cut: Cut::Up(steps(3.0)), ..REST },
        Move::Sink => Pose { dy: 0.16 * hump, scale: 1.0 - 0.1 * hump, ..REST },
        Move::Flip => Pose { wide: (2.0 * PI * smooth(t)).cos(), ..REST },
        Move::Refuse => Pose { dx: 0.2 * (t * 6.0 * PI).sin() * (1.0 - t), ..REST },
        Move::Sweep => Pose { cut: Cut::Right(smooth(t)), ..REST },
        Move::Drop => Pose { dy: -0.6 * left, tall: 1.0 + 0.25 * left - 0.18 * (((t - 0.5) * 2.0).max(0.0) * PI).sin(), ..REST },
        Move::Tilt => Pose { turn: -32.0 * (t * 2.0 * PI).sin() * (1.0 - t * 0.5), ..REST },
        Move::Rise => Pose { dy: 0.7 * left, scale: 1.0 - 0.3 * left, ..REST },
        Move::Chop => Pose { tall: 1.0 - 0.42 * (t * 2.0 * PI).sin().abs(), ..REST },
        Move::Slide => Pose { dx: 0.28 * hump, scale: 1.0 - 0.12 * hump, ..REST },
        Move::Radiate => Pose { cut: Cut::Corner(steps(3.0)), ..REST },
        // (Feet where they are: up by half of what it grows.)
        Move::Stretch => Pose { tall: 1.0 + 0.24 * hump, wide: 1.0 - 0.08 * hump, dy: -0.12 * hump, ..REST },
        Move::Typing => Pose { cut: Cut::Right(steps(4.0)), ..REST },
        Move::Bob => Pose { dy: 0.18 * (t * 2.0 * PI).sin() * (1.0 - t), ..REST },
        Move::Sway => Pose { turn: 14.0 * (t * 4.0 * PI).sin() * (1.0 - t), ..REST },
        Move::Swap(_) | Move::Light => REST,
    }
}

/// Each button's own movement when clicked. `on`: how it shows now, before the click.
pub fn for_tile(tile: Tile, on: bool) -> Move {
    match tile {
        Tile::Wifi if on => Move::Sink,
        Tile::Wifi => Move::Fill,
        Tile::Bluetooth => Move::Flip,
        Tile::Mute if on => Move::Sweep,
        Tile::Mute => Move::Refuse,
        Tile::Hdr => Move::Rise,
        Tile::PowerMode => Move::Drop,
        Tile::DarkMode => Move::Turn,
        Tile::NightLight if on => Move::Tilt,
        Tile::NightLight => Move::Rise,
        Tile::Snip => Move::Chop,
        Tile::Project => Move::Slide,
        Tile::Cast => Move::Radiate,
        Tile::Accessibility => Move::Stretch,
        Tile::LiveCaptions => Move::Typing,
    }
}

/// Draws a symbol `size` pixels across, in the middle of `r`, posed as `pose` says. `draw` is
/// called with how strong to draw it: once, or (while it lights up) faint and then lit.
pub fn posed(ctx: &ID2D1DeviceContext, pose: Pose, r: D2D_RECT_F, size: f32, draw: &mut dyn FnMut(f32) -> Result<()>) -> Result<()> {
    if pose == REST {
        return draw(1.0);
    }
    let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
    let (w, h) = (pose.scale * pose.wide, pose.scale * pose.tall);
    let mut was = Matrix3x2::default();
    unsafe {
        ctx.GetTransform(&mut was);
        let sized = Matrix3x2 { M11: w, M12: 0.0, M21: 0.0, M22: h, M31: cx * (1.0 - w), M32: cy * (1.0 - h) };
        ctx.SetTransform(&(sized * Matrix3x2::rotation(pose.turn, cx, cy) * Matrix3x2::translation(pose.dx * size, pose.dy * size) * was));
    }
    let done = (|| {
        let (half, far) = (size / 2.0, size);
        let lit = match pose.cut {
            Cut::None => return draw(1.0),
            Cut::Up(k) => D2D_RECT_F { left: cx - far, right: cx + far, top: cy + half - size * k, bottom: cy + far },
            Cut::Right(k) => D2D_RECT_F { left: cx - far, right: cx - half + size * k, top: cy - far, bottom: cy + far },
            Cut::Corner(k) => D2D_RECT_F { left: cx - far, right: cx - half + size * k, top: cy + half - size * k, bottom: cy + far },
        };
        draw(0.3)?;
        unsafe { ctx.PushAxisAlignedClip(&lit, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let done = draw(1.0);
        unsafe { ctx.PopAxisAlignedClip() };
        done
    })();
    unsafe { ctx.SetTransform(&was) };
    done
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
            Move::Swap(_) => 1,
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
        self.of(key).map(|(m, t)| pose(m, t)).fold(REST, |a, b| Pose { scale: a.scale * b.scale, wide: a.wide * b.wide, tall: a.tall * b.tall, turn: a.turn + b.turn, dx: a.dx + b.dx, dy: a.dy + b.dy, cut: if a.cut == Cut::None { b.cut } else { a.cut } })
    }

    /// The change of symbol under way: how, and how far.
    pub fn change(&self, key: K) -> Option<(Move, f32)> {
        self.of(key).find(|x| matches!(x.0, Move::Swap(_)))
    }

    /// How far the light behind has come (1: all the way, or nothing's changing).
    pub fn light(&self, key: K) -> f32 {
        self.of(key).find(|x| x.0 == Move::Light).map_or(1.0, |x| smooth(x.1))
    }

    pub fn busy(&self) -> bool {
        self.going.iter().any(|x| x.2.elapsed().as_secs_f32() * 1000.0 < x.3)
    }

    /// What's moving now.
    pub fn busy_ones(&self) -> impl Iterator<Item = K> + '_ {
        self.going.iter().filter(|x| x.2.elapsed().as_secs_f32() * 1000.0 < x.3).map(|x| x.0)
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
        use Move::*;
        for m in [Bounce, Press, Turn, Back, Forward, Fill, Sink, Flip, Refuse, Sweep, Drop, Tilt, Rise, Chop, Slide, Radiate, Stretch, Typing, Bob, Sway] {
            // (Drop and Rise start away from rest, and the lit ones start faint.)
            let from: &[f32] = if matches!(m, Drop | Rise | Fill | Sweep | Radiate | Typing) { &[0.9999, 1.0] } else { &[0.0, 0.9999, 1.0] };
            for &t in from {
                let p = pose(m, t);
                let turn = p.turn.rem_euclid(360.0).min(360.0 - p.turn.rem_euclid(360.0));
                let lit = match p.cut { Cut::None => 1.0, Cut::Up(k) | Cut::Right(k) | Cut::Corner(k) => k };
                assert!((p.scale - 1.0).abs() < 0.01 && (p.wide - 1.0).abs() < 0.01 && (p.tall - 1.0).abs() < 0.01 && turn < 0.5 && p.dx.abs() < 0.01 && p.dy.abs() < 0.01 && lit > 0.99, "{m:?} at {t}: {p:?}");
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
        moves.start(1, Move::Sway, 10_000.0);
        assert_eq!(moves.going.len(), 2);
        assert!(moves.busy() && moves.change(1).is_some() && moves.change(2).is_none());
    }
}
