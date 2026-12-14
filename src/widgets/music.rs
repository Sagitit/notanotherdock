//! Now playing (see `media`): the album art, the song and the artist (click: go to the app),
//! previous, play/pause and next buttons, and a bar showing how far through the song it is
//! (dragged to jump, in apps that allow it). Shows while something plays.

use super::{Ctx, Drawn, Widget, WidgetId};
use crate::config::Config;
use crate::gfx::{color, v2, v3};
use crate::media::Now;
use windows::UI::Composition::*;
use windows::core::*;

#[derive(Default)]
pub struct MusicWidget {
    now: Now,
    c: Option<Compositor>,
    /// The bar: its box (clipped round) and the fill inside, stretched by the compositor as
    /// the song plays.
    bar_box: Option<ContainerVisual>,
    fill: Option<SpriteVisual>,
    /// Where the bar is within the widget: [left, top, right, bottom].
    bar: Option<[f32; 4]>,
    /// The fill's colour (white, or black on light glass).
    fill_ink: bool,
    /// Where in the song the bar is being dragged to (0 to 1), while it is.
    seeking: Option<f32>,
    volume_bar: Option<[f32; 4]>,
    adjusting: Option<f32>,
    output: Option<f32>,
    volume_tween: Option<(f32, std::time::Instant)>,
}

fn volume_at(b: [f32; 4], x: f32) -> f32 {
    ((x - b[0]) / (b[2] - b[0]).max(1.0)).clamp(0.0, 1.0)
}

impl MusicWidget {
    fn level(&self, cfg: &Config) -> Option<f32> {
        if cfg.now_playing_controls && cfg.now_playing_volume {
            self.adjusting.or(self.output)
        } else {
            None
        }
    }
    fn display_volume(&mut self, cfg: &Config) -> Option<f32> {
        let target = self.level(cfg);
        if let (Some((from, time)), Some(to)) = (self.volume_tween, target) {
            let t = (time.elapsed().as_secs_f32() * 1000. / crate::motion::ms(125, crate::motion::Kind::Popup).max(1) as f32).min(1.);
            if t < 1. && !crate::motion::reduced() && self.adjusting.is_none() {
                return Some(to + (from - to) * (1. - t).powi(3));
            }
        }
        self.volume_tween = None;
        target
    }
    fn set_volume(&mut self, u: f32) {
        self.volume_tween = None;
        if let Some(track) = self.volume_bar {
            let level = volume_at(track, u);
            if self.adjusting != Some(level) {
                self.adjusting = Some(level);
                self.output = Some(level);
                crate::status::set_volume(level);
            }
        }
    }
    /// How far along the bar `u` is (0 to 1).
    fn fraction(&self, u: f32) -> Option<f32> {
        let b = self.bar?;
        Some(((u - b[0]) / (b[2] - b[0]).max(1.0)).clamp(0.0, 1.0))
    }

    /// Holds the bar's fill at `at` (0 to 1).
    fn show_at(&self, at: f32) {
        let Some(fill) = &self.fill else { return };
        let _ = fill.StopAnimation(&HSTRING::from("Scale.X"));
        let _ = fill.SetScale(v3(at, 1.0, 1.0));
    }

    /// Puts the bar's fill where the song is and, while it plays, lets the compositor move it
    /// along to the end by itself (nothing to do here every second).
    fn progress(&self) {
        if self.seeking.is_some() || self.bar.is_none() {
            return;
        }
        let (Some(c), Some(fill)) = (&self.c, &self.fill) else { return };
        let Some((at, left)) = self.now.progress() else { return };
        let playing = self.now.playing && left > 0.05;
        let blend = if crate::motion::reduced() { 0. } else { 0.16_f32.min(left * 0.5) };
        if blend <= 0. && !playing {
            self.show_at(at);
            return;
        }
        let duration = if playing { left } else { blend };
        let result = (|| -> Result<()> {
            let a = c.CreateScalarKeyFrameAnimation()?;
            if blend > 0. {
                a.InsertExpressionKeyFrame(0., &HSTRING::from("this.StartingValue"))?;
                let end = if playing { at + (1. - at) * blend / left } else { at };
                a.InsertKeyFrameWithEasingFunction(blend / duration, end, &c.CreateCubicBezierEasingFunction(v2(0.2, 0.65), v2(0.35, 1.))?)?;
            } else {
                a.InsertKeyFrame(0., at)?;
            }
            if playing {
                a.InsertKeyFrameWithEasingFunction(1., 1., &c.CreateLinearEasingFunction()?)?;
            }
            a.SetDuration(windows::Foundation::TimeSpan {
                Duration: (duration as f64 * 10_000_000.) as i64,
            })?;
            fill.StartAnimation(&HSTRING::from("Scale.X"), &a)
        })();
        if result.is_err() {
            self.show_at(at)
        }
    }

    /// Puts the bar's box where the picture has its track.
    fn place_bar(&mut self, c: &Compositor, bar: Option<[f32; 4]>, ink: bool) -> Result<()> {
        if self.bar == bar && self.fill_ink == ink {
            return Ok(());
        }
        self.bar = bar;
        self.fill_ink = ink;
        let (Some(bar_box), Some(fill)) = (&self.bar_box, &self.fill) else {
            return Ok(());
        };
        let Some(b) = bar else { return bar_box.SetIsVisible(false) };
        let size = v2(b[2] - b[0], b[3] - b[1]);
        bar_box.SetOffset(v3(b[0], b[1], 0.0))?;
        bar_box.SetSize(size)?;
        let round = c.CreateRoundedRectangleGeometry()?;
        round.SetSize(size)?;
        round.SetCornerRadius(v2(size.Y / 2.0, size.Y / 2.0))?;
        bar_box.SetClip(&c.CreateGeometricClipWithGeometry(&round)?)?;
        fill.SetSize(size)?;
        let v = if ink { 0 } else { 255 };
        fill.SetBrush(&c.CreateColorBrushWithColor(color((v, v, v, 235)))?)?;
        bar_box.SetIsVisible(true)
    }

    fn shows_bar(&self, cfg: &Config) -> bool {
        cfg.now_playing_bar && self.now.length >= 1.0
    }
}

impl Widget for MusicWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Music
    }

    fn update(&mut self, cfg: &Config) -> bool {
        let Some(now) = crate::media::current() else { return false };
        if now.title.trim().is_empty() || !(now.playing || cfg.now_playing_paused) {
            return false;
        }
        self.now = now;
        if cfg.now_playing_volume && cfg.now_playing_controls {
            let level = crate::status::read().volume.map(|(v, mute)| if mute { 0.0 } else { v });
            if level != self.output && self.adjusting.is_none() {
                self.volume_tween = self.display_volume(cfg).map(|v| (v, std::time::Instant::now()));
                self.output = level;
            }
        }
        true
    }

    fn key(&self, ctx: &Ctx) -> String {
        let cfg = ctx.cfg;
        let icon = cfg.now_playing_app_icon && self.now.app_icon.is_some();
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{:?}",
            self.now.key(),
            cfg.now_playing_art,
            cfg.now_playing_controls,
            self.shows_bar(cfg),
            icon,
            self.now.app,
            self.now.source,
            self.level(cfg)
        )
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        let volume = self.display_volume(ctx.cfg);
        let n = &self.now;
        // Without the extras ("- Remastered 2009", "(feat. …)"); the tip has it in full.
        let title = super::names::tidy(&n.title);
        let look = crate::gfx::MusicLook {
            title: &title,
            artist: &n.artist,
            playing: n.playing,
            art: n.art.as_deref(),
            show_art: ctx.cfg.now_playing_art,
            app_icon: if ctx.cfg.now_playing_app_icon { n.app_icon.as_deref() } else { None },
            controls: ctx.cfg.now_playing_controls,
            volume,
            enabled: [n.can_prev, n.can_toggle, n.can_next],
            bar: self.shows_bar(ctx.cfg),
            hover: ctx.hover,
            pressed: ctx.pressed,
            width: ctx.width,
            ink: ctx.light,
        };
        let place = ctx.gfx.draw_music(surface, &look, ctx.h, ctx.s)?;
        self.volume_bar = place.volume_bar;
        let _ = self.place_bar(ctx.c, place.bar, ctx.light);
        Ok(Drawn {
            w: place.w,
            zones: place.zones,
            min: place.min,
            max: (520.0 * ctx.s).max(place.min),
            form: 0,
            page: self.now.source as u32,
        })
    }

    fn attach(&mut self, c: &Compositor, sprite: &SpriteVisual) -> Result<()> {
        let bar_box = c.CreateContainerVisual()?;
        let fill = c.CreateSpriteVisual()?;
        bar_box.Children()?.InsertAtTop(&fill)?;
        bar_box.SetIsVisible(false)?;
        sprite.Children()?.InsertAtTop(&bar_box)?;
        self.c = Some(c.clone());
        self.bar_box = Some(bar_box);
        self.fill = Some(fill);
        self.bar = None;
        Ok(())
    }

    fn moving(&self) -> bool {
        self.volume_tween.is_some()
    }

    fn sync(&mut self, _ctx: &Ctx) {
        self.progress();
    }

    fn scroll(&mut self, steps: i32) -> bool {
        if self.now.sources < 2 {
            return false;
        }
        crate::media::scroll(steps);
        true
    }

    fn click(&mut self, zone: usize) {
        use crate::media::Button;
        let n = &self.now;
        match zone {
            0 => crate::media::open_player(),
            1 if n.can_prev => crate::media::press(Button::Previous),
            2 if n.can_toggle => crate::media::press(Button::PlayPause),
            3 if n.can_next => crate::media::press(Button::Next),
            _ => {}
        }
    }

    fn tip(&self, zone: usize) -> String {
        let n = &self.now;
        match zone {
            0 if n.sources > 1 => format!("{} · {} of {} · Scroll to switch players", n.title, n.source + 1, n.sources),
            0 if n.artist.is_empty() => n.title.clone(),
            0 => format!("{} – {}", n.title, n.artist),
            1 => "Previous".into(),
            2 => (if n.playing { "Pause" } else { "Play" }).into(),
            _ => "Next".into(),
        }
    }

    /// On the bar (with some room around it: it's thin), in an app that can jump: drag to seek.
    fn on_press(&mut self, u: f32, v: f32, s: f32) -> bool {
        if let Some(b) = self.volume_bar {
            if u >= b[0] - 5.0 * s && u <= b[2] + 5.0 * s && v >= b[1] - 5.0 * s && v <= b[3] + 5.0 * s {
                self.set_volume(u);
                return true;
            }
        }
        let Some(b) = self.bar else { return false };
        if self.now.length < 1.0 || !self.now.can_seek {
            return false;
        }
        let room = 6.0 * s;
        if u < b[0] - room || u > b[2] + room || v < b[1] - room || v > b[3] + room {
            return false;
        }
        let Some(at) = self.fraction(u) else { return false };
        self.seeking = Some(at);
        self.show_at(at);
        true
    }

    fn on_drag(&mut self, u: f32) {
        if self.adjusting.is_some() {
            self.set_volume(u);
            return;
        }
        if self.seeking.is_some() {
            if let Some(at) = self.fraction(u) {
                self.seeking = Some(at);
                self.show_at(at);
            }
        }
    }

    fn on_release(&mut self, u: f32) {
        if self.adjusting.is_some() {
            self.set_volume(u);
            self.adjusting = None;
            return;
        }
        let Some(at) = self.seeking.take() else { return };
        let at = self.fraction(u).unwrap_or(at);
        // Jump there now; the app confirms (or corrects) it a moment later.
        self.now.position = at as f64 * self.now.length;
        self.now.at = Some(std::time::Instant::now());
        crate::media::seek(self.now.position);
        self.progress();
    }
}

#[test]
fn volume_drag_stays_in_the_button_strip() {
    let track = [105.0, 35.0, 185.0, 38.0];
    assert_eq!(volume_at(track, 90.0), 0.0);
    assert_eq!(volume_at(track, 145.0), 0.5);
    assert_eq!(volume_at(track, 199.0), 1.0);
}
