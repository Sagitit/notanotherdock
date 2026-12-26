//! The weather's signs: one set, drawn here, for every sky by day and by night. Windows' own
//! colour pictures don't match each other (its fog is a white square) and take many times longer
//! to draw.

use super::*;

/// One of the set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sign {
    Clear,
    MostlyClear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunder,
}

/// The sign for a weather code (WMO).
pub fn sign(code: u32) -> Sign {
    match code {
        0 => Sign::Clear,
        1 => Sign::MostlyClear,
        2 => Sign::PartlyCloudy,
        45 | 48 => Sign::Fog,
        51..=57 => Sign::Drizzle,
        61..=67 | 80..=82 => Sign::Rain,
        71..=77 | 85 | 86 => Sign::Snow,
        95..=99 => Sign::Thunder,
        _ => Sign::Cloudy,
    }
}

const SUN_TOP: Rgb = (1.0, 0.86, 0.33);
const SUN_FOOT: Rgb = (0.98, 0.62, 0.11);
/// (Deeper on light glass, where yellow is lost.)
const SUN_ON_LIGHT_TOP: Rgb = (0.95, 0.62, 0.10);
const SUN_ON_LIGHT_FOOT: Rgb = (0.78, 0.40, 0.02);
const MOON_TOP: Rgb = (1.0, 0.94, 0.74);
const MOON_FOOT: Rgb = (0.94, 0.78, 0.42);
const MOON_ON_LIGHT_TOP: Rgb = (0.80, 0.60, 0.20);
const MOON_ON_LIGHT_FOOT: Rgb = (0.66, 0.44, 0.06);
const RAIN: Rgb = (0.35, 0.71, 0.98);

impl Pen<'_> {
    /// The sign for `code` with its middle at (x, y), `k` across, `a` as opaque. `light`: it stands on
    /// something light. `t`: seconds, for the sun's turning and what falls (0: it's still).
    #[allow(clippy::too_many_arguments)]
    pub fn sign(&self, code: u32, day: bool, x: f32, y: f32, k: f32, a: f32, light: bool, t: f32) -> Result<()> {
        self.faded_to(a, |p| p.draw_sign(sign(code), day, x, y, k, light, t))
    }

    fn faded_to(&self, a: f32, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        if a <= 0.005 { Ok(()) } else { self.faded(a, draw) }
    }

    fn draw_sign(&self, sign: Sign, day: bool, x: f32, y: f32, k: f32, light: bool, t: f32) -> Result<()> {
        // (White clouds are lost on light glass.)
        let (fair, dull, behind) = if light {
            (((0.58, 0.69, 0.85), (0.36, 0.48, 0.67)), ((0.50, 0.58, 0.70), (0.30, 0.39, 0.52)), ((0.44, 0.53, 0.67), (0.30, 0.39, 0.54)))
        } else {
            (((1.0, 1.0, 1.0), (0.80, 0.87, 0.97)), ((0.94, 0.96, 0.99), (0.67, 0.75, 0.86)), ((0.78, 0.84, 0.93), (0.60, 0.68, 0.80)))
        };
        let star = |x: f32, y: f32, k: f32| if day { self.sun(x, y, k, t * 0.4, light) } else { self.crescent(x, y + super::afloat(t, k), k, light) };
        let bob = super::drift(t, k);
        match sign {
            Sign::Clear => star(x, y, k),
            Sign::MostlyClear => {
                star(x - 0.05 * k, y - 0.05 * k, 0.88 * k)?;
                self.puff(x + 0.20 * k + bob, y + 0.24 * k, 0.60 * k, fair)
            }
            Sign::PartlyCloudy => {
                star(x + 0.17 * k, y - 0.16 * k, 0.70 * k)?;
                self.puff(x - 0.06 * k + bob, y + 0.13 * k, 0.88 * k, fair)
            }
            Sign::Cloudy => {
                self.puff(x + 0.17 * k - bob, y - 0.13 * k, 0.66 * k, behind)?;
                self.puff(x - 0.06 * k + bob, y + 0.09 * k, 0.88 * k, fair)
            }
            Sign::Fog => {
                self.puff(x, y - 0.15 * k, 0.84 * k, dull)?;
                let b: ID2D1Brush = self.brush(if light { (0.34, 0.43, 0.57) } else { (0.86, 0.91, 0.97) }, 1.0)?.cast()?;
                for (i, (from, to)) in [(-0.40, 0.30), (-0.26, 0.40)].into_iter().enumerate() {
                    let y = y + (0.225 + i as f32 * 0.165) * k;
                    let drift = super::drift(t, k) * if i == 0 { 1.0 } else { -1.0 };
                    self.fill(rect(x + from * k + drift, y, x + to * k + drift, y + 0.08 * k), 0.04 * k, &b);
                }
                Ok(())
            }
            Sign::Drizzle | Sign::Rain | Sign::Snow => {
                let c = match (sign, light) { (Sign::Snow, false) => WHITE, (Sign::Snow, true) => (0.25, 0.49, 0.78), (_, true) => (0.05, 0.42, 0.78), _ => RAIN };
                let b: ID2D1Brush = self.brush(c, 1.0)?.cast()?;
                for i in 0..3 {
                    // Each falls in its own time, and is hidden by the cloud as it starts again.
                    let way = if t > 0.0 { (t * if sign == Sign::Snow { 0.35 } else { 0.9 } + i as f32 * 0.37 + 0.45).fract() } else { [0.62, 0.86, 0.62][i] };
                    let (px, py) = (x + (i as f32 - 1.0) * 0.23 * k, y + (0.06 + 0.32 * way) * k);
                    match sign {
                        Sign::Snow => self.flake(px, py + 0.02 * k, 0.085 * k, &b)?,
                        Sign::Drizzle => self.dot(px, py + 0.02 * k, 0.05 * k, &b),
                        _ => unsafe { self.ctx.DrawLine(self.at(px + 0.035 * k, py - 0.06 * k), self.at(px - 0.035 * k, py + 0.08 * k), &b, 0.075 * k * self.s, &self.round_line()?) },
                    }
                }
                self.puff(x + 0.5 * bob, y - 0.13 * k, 0.92 * k, dull)
            }
            Sign::Thunder => {
                self.puff(x + 0.5 * bob, y - 0.13 * k, 0.92 * k, dull)?;
                let flash = if t > 0.0 && (t * 0.7).fract() < 0.06 { 0.45 } else { 1.0 };
                let at = [(0.07, -0.04), (-0.17, 0.23), (-0.02, 0.23), (-0.08, 0.46), (0.17, 0.14), (0.02, 0.14)];
                self.faded(flash, |p| p.polygon(&at.map(|(u, v)| (x + u * k, y + v * k)), &p.gradient((x, y - 0.04 * k), (x, y + 0.46 * k), &[(0.0, SUN_TOP, 1.0), (1.0, SUN_FOOT, 1.0)])?))
            }
        }
    }

    fn sun(&self, x: f32, y: f32, k: f32, turned: f32, light: bool) -> Result<()> {
        let (top, foot) = if light { (SUN_ON_LIGHT_TOP, SUN_ON_LIGHT_FOOT) } else { (SUN_TOP, SUN_FOOT) };
        let b = self.gradient((x, y - 0.42 * k), (x, y + 0.42 * k), &[(0.0, top, 1.0), (1.0, foot, 1.0)])?;
        self.dot(x, y, 0.235 * k, &b);
        let line = self.round_line()?;
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4 + turned).sin_cos();
            unsafe { self.ctx.DrawLine(self.at(x + 0.345 * k * cos, y + 0.345 * k * sin), self.at(x + 0.43 * k * cos, y + 0.43 * k * sin), &b, 0.075 * k * self.s, &line) };
        }
        Ok(())
    }

    /// The moon, a crescent open to the upper right.
    fn crescent(&self, x: f32, y: f32, k: f32, light: bool) -> Result<()> {
        // (Its two horns, joined by the outer circle and back by the inner one.)
        let (big, small) = (0.38 * k, 0.31 * k);
        let (a, b) = ((x - 0.02 * k, y - 0.38 * k), (x + 0.38 * k, y + 0.02 * k));
        let shape = unsafe {
            let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            let arc = |to: (f32, f32), r: f32, way, size| D2D1_ARC_SEGMENT { point: self.at(to.0, to.1), size: D2D_SIZE_F { width: r * self.s, height: r * self.s }, rotationAngle: 0.0, sweepDirection: way, arcSize: size };
            sink.BeginFigure(self.at(a.0, a.1), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddArc(&arc(b, big, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_ARC_SIZE_LARGE));
            sink.AddArc(&arc(a, small, D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_ARC_SIZE_SMALL));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            shape
        };
        let (top, foot) = if light { (MOON_ON_LIGHT_TOP, MOON_ON_LIGHT_FOOT) } else { (MOON_TOP, MOON_FOOT) };
        let b = self.gradient((x, y - big), (x, y + big), &[(0.0, top, 1.0), (1.0, foot, 1.0)])?;
        unsafe {
            self.ctx.FillGeometry(&shape, &b, None);
            // (Rounds off the horns.)
            self.ctx.DrawGeometry(&shape, &b, 0.05 * k * self.s, &self.round_line()?);
        }
        Ok(())
    }

    /// A cloud, lighter at the top.
    fn puff(&self, x: f32, y: f32, k: f32, (top, foot): (Rgb, Rgb)) -> Result<()> {
        let b = self.gradient((x, y - 0.29 * k), (x, y + 0.28 * k), &[(0.0, top, 1.0), (0.35, top, 1.0), (1.0, foot, 1.0)])?;
        self.dot(x - 0.27 * k, y + 0.09 * k, 0.19 * k, &b);
        self.dot(x - 0.03 * k, y - 0.03 * k, 0.26 * k, &b);
        self.dot(x + 0.26 * k, y + 0.06 * k, 0.22 * k, &b);
        self.fill(rect(x - 0.29 * k, y + 0.02 * k, x + 0.28 * k, y + 0.28 * k), 0.12 * k, &b);
        Ok(())
    }

    /// A snowflake: three lines crossed.
    fn flake(&self, x: f32, y: f32, r: f32, b: &ID2D1Brush) -> Result<()> {
        let line = self.round_line()?;
        for i in 0..3 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_3 + std::f32::consts::FRAC_PI_6).sin_cos();
            unsafe { self.ctx.DrawLine(self.at(x - r * cos, y - r * sin), self.at(x + r * cos, y + r * sin), b, 0.42 * r * self.s, &line) };
        }
        Ok(())
    }

    fn polygon(&self, points: &[(f32, f32)], b: &ID2D1Brush) -> Result<()> {
        unsafe {
            let shape = self.ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            sink.BeginFigure(self.at(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
            points[1..].iter().for_each(|p| sink.AddLine(self.at(p.0, p.1)));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            self.ctx.FillGeometry(&shape, b, None);
        }
        Ok(())
    }
}

#[test]
fn every_kind_of_weather_has_its_own_sign() {
    let of = |codes: &[u32]| codes.iter().map(|&c| sign(c)).collect::<Vec<_>>();
    assert_eq!(of(&[0, 1, 2, 3, 45, 48]), [Sign::Clear, Sign::MostlyClear, Sign::PartlyCloudy, Sign::Cloudy, Sign::Fog, Sign::Fog]);
    assert_eq!(of(&[53, 63, 81, 75, 85, 96]), [Sign::Drizzle, Sign::Rain, Sign::Rain, Sign::Snow, Sign::Snow, Sign::Thunder]);
}
