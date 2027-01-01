//! Scrolling with the middle button, as in a browser: hold it and move, or click it once and
//! move, and the page runs towards the pointer, faster the further it is from where it began.
//! A round marker stays at that place until the scrolling stops.

use super::*;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;

/// The marker's radius, and how far the pointer goes before the page moves.
const MARK: f32 = 15.0;
const STILL: f32 = 12.0;

pub(super) struct Auto {
    /// Where it began, and where the pointer is now (window pixels).
    at: f32,
    y: f32,
    /// Where the page is, not rounded to pixels.
    place: f32,
    /// The button is still down, and the pointer has gone far enough to scroll.
    held: bool,
    moved: bool,
    marker: Option<SpriteVisual>,
}

/// Pixels a millisecond, `away` pixels (at scale 1) from where it began.
fn speed(away: f32) -> f32 {
    let far = (away.abs() - STILL).max(0.0);
    (far * 0.006 + far * far * 0.00003).min(9.0) * away.signum()
}

/// Whether the page goes anywhere at `speed` from `place`: not in the still middle, nor past the
/// first or last of its `most` pixels.
fn goes(speed: f32, place: f32, most: f32) -> bool {
    speed < 0.0 && place > 0.0 || speed > 0.0 && place < most
}

impl Settings {
    /// The middle button went down at (x, y). While it's scrolling already, that stops it.
    pub(super) fn auto_start(&mut self, x: f32, y: f32) {
        if self.auto_stop() || self.navigation.max_scroll <= 0.0 {
            return;
        }
        self.commit_text();
        let marker = self.marker(x, y).ok();
        self.input.auto = Some(Auto { at: y, y, place: self.navigation.scroll, held: true, moved: false, marker });
        unsafe { SetCapture(self.hwnd) };
        self.auto_cursor();
        self.start_anim();
    }

    /// Stops it. False if it wasn't scrolling.
    pub(super) fn auto_stop(&mut self) -> bool {
        let Some(auto) = self.input.auto.take() else { return false };
        if let Some(marker) = auto.marker {
            let _ = marker.Parent().and_then(|p| p.Children()?.Remove(&marker));
        }
        self.navigation.scroll_to = self.navigation.scroll;
        unsafe {
            let _ = ReleaseCapture();
            SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
        }
        self.start_anim();
        true
    }

    /// The pointer moved. False if it isn't scrolling.
    pub(super) fn auto_move(&mut self, y: f32) -> bool {
        let s = self.s;
        let Some(auto) = self.input.auto.as_mut() else { return false };
        auto.y = y;
        auto.moved |= (y - auto.at).abs() > STILL * s;
        self.auto_cursor();
        self.start_anim();
        true
    }

    /// The middle button came up: held and pulled, that ends it; clicked, it goes on.
    pub(super) fn auto_release(&mut self) {
        if let Some(auto) = self.input.auto.as_mut() {
            auto.held = false;
            if auto.moved {
                self.auto_stop();
            }
        }
    }

    pub(super) fn auto_cursor(&self) {
        let Some(auto) = self.input.auto.as_ref() else { return };
        let away = (auto.y - auto.at) / self.s;
        let shape = if away.abs() > STILL { IDC_SIZENS } else { IDC_SIZEALL };
        unsafe { SetCursor(LoadCursorW(None, shape).unwrap_or_default()) };
    }

    /// One frame of it, `dt` milliseconds long. True while the page moves: at rest there are no more
    /// frames until the pointer moves (or the page gets longer).
    pub(super) fn auto_tick(&mut self, dt: f32) -> bool {
        let (s, most) = (self.s, self.navigation.max_scroll);
        let Some(auto) = self.input.auto.as_mut() else { return false };
        let speed = speed((auto.y - auto.at) / s);
        auto.place = (auto.place + speed * dt.min(50.0) * s).clamp(0.0, most);
        let goes = goes(speed, auto.place, most);
        let to = auto.place.round();
        self.navigation.scroll = to;
        self.navigation.scroll_to = to;
        goes
    }

    fn marker(&self, x: f32, y: f32) -> Result<SpriteVisual> {
        let s = self.s;
        let side = (2.0 * MARK * s).ceil() + 2.0;
        let picture = self.gfx.new_surface(side, side)?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&picture.cast()?, &mut off, crate::lang::rtl())?;
        let (fill, line) = if self.dark { (0.17, 0.95) } else { (0.99, 0.15) };
        let grey = |v: f32, a: f32| D2D1_COLOR_F { r: v, g: v, b: v, a };
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            ctx.Clear(None);
            let c = side / 2.0;
            let round = |r: f32| D2D1_ELLIPSE { point: D2D_POINT_2F { x: c, y: c }, radiusX: r, radiusY: r };
            let paint = ctx.CreateSolidColorBrush(&grey(fill, 0.95), None)?;
            ctx.FillEllipse(&round(MARK * s), &paint);
            paint.SetColor(&grey(line, 0.45));
            ctx.DrawEllipse(&round(MARK * s - 0.5), &paint, s, None);
            paint.SetColor(&grey(line, 0.9));
            ctx.FillEllipse(&round(2.0 * s), &paint);
            for way in [-1.0, 1.0] {
                let p = |dx: f32, dy: f32| D2D_POINT_2F { x: c + dx * s, y: c + way * dy * s };
                ctx.DrawLine(p(-4.0, 6.0), p(0.0, 10.0), &paint, 1.5 * s, None);
                ctx.DrawLine(p(0.0, 10.0), p(4.0, 6.0), &paint, 1.5 * s, None);
            }
        }
        drawing.end()?;
        let brush = self.gfx.compositor.CreateSurfaceBrushWithSurface(&picture)?;
        brush.SetStretch(CompositionStretch::None)?;
        let visual = self.gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&brush)?;
        visual.SetSize(v2(side, side))?;
        visual.SetOffset(crate::gfx::v3((x - side / 2.0).round(), (y - side / 2.0).round(), 0.0))?;
        self.art.canvas.stage.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }
}

#[cfg(test)]
mod tests {
    use super::{goes, speed};

    #[test]
    fn the_page_runs_faster_the_further_the_pointer_is() {
        assert_eq!(speed(0.0), 0.0);
        assert_eq!(speed(12.0), 0.0);
        assert!(speed(60.0) > speed(30.0) && speed(30.0) > 0.0);
        assert_eq!(speed(-60.0), -speed(60.0));
        assert_eq!(speed(10_000.0), 9.0);
    }

    #[test]
    fn no_frames_are_asked_for_while_the_page_cannot_move() {
        // In the still middle, and pulled on past either end.
        for (away, place) in [(0.0, 50.0), (12.0, 50.0), (-12.0, 50.0), (80.0, 100.0), (-80.0, 0.0)] {
            assert!(!goes(speed(away), place, 100.0), "{away} {place}");
        }
        // Turned round at an end, and however slowly.
        for (away, place) in [(-80.0, 100.0), (80.0, 0.0), (12.01, 50.0), (-12.01, 50.0), (80.0, 99.9)] {
            assert!(goes(speed(away), place, 100.0), "{away} {place}");
        }
        assert!(!goes(speed(80.0), 0.0, 0.0), "a page that fits");
    }
}
