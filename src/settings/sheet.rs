//! What the Settings window is on screen, and how its page scrolls: what stays put is one picture,
//! the page another that lies on it, and the scroll bar a third. Windows moves the page itself, in
//! step with the display and without the dock drawing anything (the dock draws on the processor,
//! so redrawing or copying a whole page for every frame of a fast display is far too slow). Only
//! what comes into view for the first time is drawn, before the page sets off to it.

use super::*;
use windows::Graphics::RectInt32;

/// Which part of the window is drawn.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Layer {
    /// All of it as one picture, scrolled where it is.
    All,
    /// What doesn't scroll.
    Still,
    /// The page, unscrolled.
    Page,
}

/// Something to paint again: on the window, or on the unscrolled page.
#[derive(Clone, Copy)]
pub(super) enum Area {
    Still(D2D_RECT_F),
    Page(D2D_RECT_F),
}

/// The page's picture has room for the longest page and the widest window: Windows only keeps the
/// parts that were drawn.
const ROOM: SizeInt32 = SizeInt32 { Width: 8192, Height: 131_072 };

/// How stiff the page's spring is, a millisecond.
const STIFF: f32 = 0.028;
/// The wheel (and more so a touchpad) can send several steps for one frame: they're taken together.
const STEP_MS: f32 = 7.0;

/// The page gliding to where it was scrolled. It keeps its speed when it's sent further on the
/// way, so several turns of the wheel are one movement.
#[derive(Clone, Copy)]
struct Run {
    from: f32,
    /// Pixels a millisecond, at the start.
    speed: f32,
    to: f32,
    since: Instant,
    /// Milliseconds.
    lasts: f32,
}

/// How much of the way back to the start, and of the starting speed, is left after `ms`.
fn weights(ms: f32) -> (f32, f32) {
    let e = (-STIFF * ms).exp();
    ((1.0 + STIFF * ms) * e, ms * e)
}

impl Run {
    fn new(from: f32, speed: f32, to: f32, since: Instant) -> Run {
        let way = to - from;
        // Never backwards, and never so fast that it would go past its end.
        let speed = (speed * way.signum()).clamp(0.0, STIFF * way.abs()) * way.signum();
        let mut run = Run { from, speed, to, since, lasts: 0.0 };
        while run.lasts < 1000.0 && (run.after(run.lasts).0 - to).abs() > 0.4 {
            run.lasts += 4.0;
        }
        run
    }

    /// Where it is after `ms`, and how fast.
    fn after(&self, ms: f32) -> (f32, f32) {
        let (a, b) = weights(ms);
        let x = self.from - self.to;
        let e = (-STIFF * ms).exp();
        (self.to + x * a + self.speed * b, (self.speed - STIFF * (self.speed + STIFF * x) * ms) * e)
    }

    fn at(&self, now: Instant) -> Option<(f32, f32)> {
        let ms = now.duration_since(self.since).as_secs_f32() * 1000.0;
        (ms < self.lasts).then(|| self.after(ms))
    }
}

/// What the scroll bar was last drawn as: how long, its scale, colour, and whether it's wide.
type BarLook = (f32, f32, [f32; 4], bool);

pub(super) struct Canvas {
    pub stage: ContainerVisual,
    /// Everything that stays put, as big as the window.
    pub still: CompositionDrawingSurface,
    pub page: CompositionVirtualDrawingSurface,
    /// The part of the window the page shows in, and the page in it.
    view: ContainerVisual,
    track: ContainerVisual,
    thumb: SpriteVisual,
    thumb_picture: CompositionDrawingSurface,
    bar: Option<BarLook>,
    /// Where the page is scrolled to (`Y`), which the page and the scroll bar follow.
    place: CompositionPropertySet,
    run: Option<Run>,
    /// Where the page was last said to be, in whole pixels.
    pub shown: f32,
    /// From where to where the page's picture is up to date, and all of it that's kept.
    pub drawn: Option<(i32, i32)>,
    kept: Option<(i32, i32)>,
}

fn sprite(gfx: &Gfx, surface: &CompositionDrawingSurface) -> Result<SpriteVisual> {
    let brush = gfx.compositor.CreateSurfaceBrushWithSurface(surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    let sprite = gfx.compositor.CreateSpriteVisual()?;
    sprite.SetBrush(&brush)?;
    Ok(sprite)
}

impl Canvas {
    pub fn new(gfx: &Gfx, w: f32, h: f32) -> Result<Canvas> {
        let c = &gfx.compositor;
        let stage = c.CreateContainerVisual()?;
        stage.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let still = gfx.new_surface(w, h)?;
        let base = sprite(gfx, &still)?;
        base.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let page = gfx.new_virtual_surface(ROOM)?;
        let sheet = sprite(gfx, &page.cast()?)?;
        sheet.SetSize(v2(ROOM.Width as f32, ROOM.Height as f32))?;
        let thumb_picture = gfx.new_surface(1.0, 1.0)?;
        let thumb = sprite(gfx, &thumb_picture)?;
        let clipped = || -> Result<ContainerVisual> {
            let v = c.CreateContainerVisual()?;
            v.SetClip(&c.CreateInsetClip()?)?;
            Ok(v)
        };
        let (view, track) = (clipped()?, clipped()?);
        view.Children()?.InsertAtTop(&sheet)?;
        track.Children()?.InsertAtTop(&thumb)?;
        let all = stage.Children()?;
        all.InsertAtTop(&base)?;
        all.InsertAtTop(&view)?;
        all.InsertAtTop(&track)?;
        let place = c.CreatePropertySet()?;
        for name in ["Y", "Top", "BarFrom", "BarRoom"] {
            place.InsertScalar(&HSTRING::from(name), 0.0)?;
        }
        place.InsertScalar(h!("Most"), 1.0)?;
        // (Always whole pixels, so its words are as sharp on the way as they are at rest.)
        for (visual, follows) in [(&sheet, "Vector3(0, -(p.Top + Round(p.Y)), 0)"), (&thumb, "Vector3(0, p.BarFrom + p.BarRoom * Clamp(p.Y / p.Most, 0, 1), 0)")] {
            let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(follows))?;
            ex.SetReferenceParameter(h!("p"), &place)?;
            visual.StartAnimation(h!("Offset"), &ex)?;
        }
        Ok(Canvas { stage, still, page, view, track, thumb, thumb_picture, bar: None, place, run: None, shown: 0.0, drawn: None, kept: None })
    }

    /// The page shows in `area` of the window (whole pixels).
    pub fn frame(&self, area: RECT) -> Result<()> {
        self.view.SetOffset(crate::gfx::v3(area.left as f32, area.top as f32, 0.0))?;
        self.view.SetSize(v2((area.right - area.left).max(0) as f32, (area.bottom - area.top).max(0) as f32))?;
        self.place.InsertScalar(h!("Top"), area.top as f32)
    }

    /// Where the page is now, in whole pixels, and whether it's still on its way.
    pub fn look(&mut self) -> (f32, bool) {
        if let Some(run) = self.run {
            match run.at(Instant::now()) {
                Some((y, _)) => self.shown = y.round(),
                None => {
                    self.shown = run.to;
                    self.run = None;
                }
            }
        }
        (self.shown, self.run.is_some())
    }

    /// Where it's going, or is.
    pub fn heading(&self) -> f32 {
        self.run.map_or(self.shown, |r| r.to)
    }

    /// Set off so lately that another step waits for the next frame.
    pub fn just_left(&self) -> bool {
        self.run.is_some_and(|r| r.since.elapsed().as_secs_f32() * 1000.0 < STEP_MS)
    }

    /// Puts the page at `y` at once.
    pub fn put(&mut self, y: f32) {
        self.run = None;
        self.shown = y;
        let _ = self.place.StopAnimation(h!("Y"));
        let _ = self.place.InsertScalar(h!("Y"), y);
    }

    /// Sends the page to `to`.
    pub fn glide(&mut self, to: f32) {
        let now = Instant::now();
        let (from, speed) = self.run.and_then(|r| r.at(now)).unwrap_or((self.heading(), 0.0));
        let run = Run::new(from, speed, to, now);
        if run.lasts <= 0.0 || self.send(&run).is_err() {
            self.put(to);
        } else {
            self.run = Some(run);
        }
    }

    fn send(&self, run: &Run) -> Result<()> {
        const KEYS: usize = 24;
        let c = self.place.Compositor()?;
        let linear = c.CreateLinearEasingFunction()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        for i in 1..KEYS {
            // (Closer together at first, where the speed changes most.)
            let t = (i as f32 / KEYS as f32).powf(1.5);
            let (left, sped) = weights(t * run.lasts);
            // From where Windows really has it, which is a frame or so behind.
            let key = format!("{:.1} + (this.StartingValue - {:.1}) * {left:.6} + ({:.4})", run.to, run.to, run.speed * sped);
            a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(key), &linear)?;
        }
        a.InsertKeyFrameWithEasingFunction(1.0, run.to, &linear)?;
        a.SetDuration(windows::Foundation::TimeSpan { Duration: (run.lasts * 10_000.0) as i64 })?;
        self.place.StartAnimation(h!("Y"), &a)
    }

    /// `from` to `to` of the page has just been drawn.
    pub fn painted(&mut self, from: i32, to: i32) {
        let and = |a: Option<(i32, i32)>| Some(a.map_or((from, to), |a| (a.0.min(from), a.1.max(to))));
        self.drawn = and(self.drawn);
        self.kept = and(self.kept);
    }

    /// Lets go of what was drawn far from where the page is (`h`: the window's height).
    pub fn tidy(&mut self, h: i32) {
        let Some(kept) = self.kept.filter(|k| self.run.is_none() && k.1 - k.0 > 6 * h) else { return };
        let y = self.shown as i32;
        let near = (kept.0.max(y - 2 * h), kept.1.min(y + 3 * h));
        if near.0 >= near.1 || self.page.Trim(&[RectInt32 { X: 0, Y: near.0, Width: ROOM.Width, Height: near.1 - near.0 }]).is_err() {
            return;
        }
        self.kept = Some(near);
        self.drawn = self.drawn.map(|d| (d.0.max(near.0), d.1.min(near.1))).filter(|d| d.0 < d.1);
    }

    /// The scroll bar: its length and the room it moves in (None: the page fits), at the right end
    /// of a window `w` x `h`, below `top`.
    #[allow(clippy::too_many_arguments)]
    pub fn scroll_bar(&mut self, bar: Option<(f32, f32)>, most: f32, (w, h): (f32, f32), top: f32, s: f32, color: D2D1_COLOR_F, wide: bool) -> Result<()> {
        self.track.SetIsVisible(bar.is_some())?;
        let Some((long, track)) = bar else { return Ok(()) };
        let left = (w - 14.0 * s).floor();
        self.track.SetOffset(crate::gfx::v3(left, top, 0.0))?;
        self.track.SetSize(v2(w - left, h - top))?;
        for (name, v) in [("Most", most.max(1.0)), ("BarFrom", 4.0 * s - top), ("BarRoom", track - long)] {
            self.place.InsertScalar(&HSTRING::from(name), v)?;
        }
        let look = (long, s, [color.r, color.g, color.b, color.a], wide);
        if self.bar == Some(look) {
            return Ok(());
        }
        let size = SizeInt32 { Width: (w - left).ceil() as i32, Height: long.ceil() as i32 };
        self.thumb_picture.Resize(size)?;
        self.thumb.SetSize(v2(size.Width as f32, size.Height as f32))?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&self.thumb_picture.cast()?, &mut off, crate::lang::rtl())?;
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            ctx.Clear(None);
            // Thin until the mouse is near it, then wide enough to grab (like Windows 11's).
            let (bw, a) = if wide { (6.0 * s, 0.9) } else { (2.0 * s, 0.8) };
            let right = w - 4.0 * s - left;
            let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: color.a * a, ..color }, None)?;
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(right - bw, 0.0, right, long), radiusX: bw / 2.0, radiusY: bw / 2.0 }, &brush);
        }
        drawing.end()?;
        self.bar = Some(look);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(run: &Run) -> Vec<f32> {
        (0..=(run.lasts / 4.0) as usize).map(|i| run.after(i as f32 * 4.0).0).collect()
    }

    #[test]
    fn the_page_glides_without_going_back_or_past_its_end() {
        let now = Instant::now();
        // From rest, already moving, moving far too fast, and moving the other way.
        for (from, speed, to) in [(0.0, 0.0, 96.0), (50.0, 2.0, 192.0), (90.0, 40.0, 96.0), (300.0, 3.0, 200.0), (4000.0, 0.0, 0.0)] {
            let run = Run::new(from, speed, to, now);
            let way = f32::signum(to - from);
            assert!(frames(&run).windows(2).all(|p| (p[1] - p[0]) * way >= -0.001 && (to - p[1]) * way >= -0.001), "{from} {speed} {to}");
            assert!((run.after(run.lasts).0 - to).abs() <= 0.4 && run.lasts < 700.0);
        }
        assert_eq!(Run::new(5.0, 1.0, 5.0, now).lasts, 0.0);
    }

    #[test]
    fn turning_the_wheel_on_keeps_the_speed() {
        // A notch every 30 ms: no frame is much slower than the one before.
        let now = Instant::now();
        let mut run = Run::new(0.0, 0.0, 96.0, now);
        let mut steps = Vec::new();
        for notch in 2..14 {
            let mut was = run.after(0.0).0;
            for i in 1..=10 {
                let y = run.after(i as f32 * 3.0).0;
                steps.push(y - was);
                was = y;
            }
            let (y, speed) = run.after(30.0);
            run = Run::new(y, speed, notch as f32 * 96.0, now);
        }
        for pair in steps[60..].windows(2) {
            assert!((pair[1] - pair[0]).abs() < pair[0] * 0.12, "{pair:?}");
        }
        // Its speed is what it really moves.
        let run = Run::new(0.0, 0.5, 500.0, now);
        assert!(((run.after(41.0).0 - run.after(39.0).0) / 2.0 - run.after(40.0).1).abs() < 0.01);
    }
}
