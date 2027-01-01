//! Now playing (see `media`): the album art, the song and the artist (click: go to the app),
//! previous, play/pause and next buttons, and a bar showing how far through the song it is
//! (dragged to jump, in apps that allow it). Shows while something plays.

use super::{Ctx, Drawn, Widget, WidgetId};
use crate::cards::win::rail;
use crate::config::{Edge, WidgetsConfig};
#[cfg(test)]
use crate::config::Config;
use crate::gfx::{color, v2, v3};
use crate::media::Now;
use windows::UI::Composition::*;
use windows::core::*;

#[derive(Default)]
pub struct MusicWidget {
    now: Now,
    highlight: Option<SpriteVisual>,
    zones: Vec<[f32; 2]>,
    masks: [Option<(f32, bool, CompositionMaskBrush)>; 2],
    lit: Option<(usize, bool, [f32; 5])>,
    c: Option<Compositor>,
    sprite: Option<SpriteVisual>,
    /// The bar: its box (clipped round) and the fill inside, stretched by the compositor as
    /// the song plays.
    bar_box: Option<ContainerVisual>,
    fill: Option<SpriteVisual>,
    /// The same two for the picture going while another player slides in, held still.
    old_box: Option<ContainerVisual>,
    old_fill: Option<SpriteVisual>,
    /// The song last drawn (`now` is already the next one when it leaves).
    drawn: Now,
    /// Another player: its fill starts where its song is, instead of gliding there.
    jump: bool,
    /// Where the bar is within the widget: [left, top, right, bottom].
    bar: Option<[f32; 4]>,
    /// The fill's colour (mostly white, or black on light glass).
    fill_is: (u8, u8, u8),
    /// The screen's edge the dock is at. At the side the bars run across the dock, not along it.
    edge: Edge,
    /// There: the middle of previous, play and next, and how far round each reaches.
    buttons: Vec<[f32; 3]>,
    /// How wide it was drawn.
    across: f32,
    last_progress: Option<(Option<std::time::Instant>,bool,f64,f64)>,
    /// Where in the song the bar is being dragged to (0 to 1), while it is.
    seeking: Option<f32>,
    volume_bar: Option<[f32; 4]>,
    adjusting: Option<f32>,
    output: Option<f32>,
    session_checked: Option<std::time::Instant>,
    session: Option<windows::Win32::Media::Audio::ISimpleAudioVolume>,
    volume_tween: Option<(f32, std::time::Instant)>,
    /// The song's name coming in, or going, as there's room for it.
    flow: super::flow::Flow,
}

fn button_mid(h: f32, s: f32, volume: bool) -> f32 {
    h * 0.5 - if volume { 4. * s } else { 0. }
}

fn button_hit(y: f32, h: f32, s: f32, volume: bool) -> bool {
    (y - button_mid(h, s, volume)).abs() <= 14. * s
}

#[test]
fn controls_exclude_padding_and_volume() {
    for scale in [1., 1.25, 2.] {
        for (y, hit) in [(4., false), (31., true), (50., false), (65., false)] {
            assert_eq!(button_hit(y * scale, 70. * scale, scale, true), hit);
        }
    }
}

fn volume_at(b: [f32; 4], x: f32) -> f32 {
    ((x - b[0]) / (b[2] - b[0]).max(1.0)).clamp(0.0, 1.0)
}

impl MusicWidget {
    // Keep a single compositor highlight independent of the artwork and its page animation.
    fn sync_hover(&mut self, ctx: &Ctx) -> Result<()> {
        let Some(fill) = &self.highlight else { return Ok(()) };
        let hovered = ctx.hover.filter(|&i| self.accepts_point(i, ctx.h * 0.5, ctx.h, ctx.s));
        let Some((i, z)) = hovered.and_then(|i| self.zones.get(i).map(|z| (i, z))) else {
            if self.lit.take().is_some() {
                let animations = ctx.gfx.implicit_animations(if ctx.animate() {120} else {0})?;
                fill.SetImplicitAnimations(&animations)?;
                fill.SetScale(v3(1.,1.,1.))?;
                fill.SetOpacity(0.)?;
            }
            return Ok(());
        };
        let s = ctx.s;
        let bounds = if i == 0 && self.edge.side() && ctx.cfg.dock_look().is_some_and(|l| crate::cards::win::chips::backdrop(l, WidgetId::Music, None).is_some()) {
            // (Its colours fill the glass.)
            [0., 0., self.across, ctx.h, ctx.radius]
        } else if i == 0 {
            // (On a block of its own colour, all of the block.)
            let end = if ctx.cfg.dock_look().is_some() && self.across > 0.0 { self.across } else if self.zones.len() == 1 { z[1] + 8. * s } else { z[1] + 4. * s };
            let (gap, radius) = super::paint::hover_shape(ctx.radius, s, ctx.h, end);
            [gap, gap, (end - gap * 2.).max(1.), ctx.h - gap * 2., radius]
        } else if let Some([x, y, r]) = self.buttons.get(i - 1) {
            [x - r, y - r, r * 2., r * 2., *r]
        } else {
            let radius = 14. * s;
            [(z[0] + z[1]) * 0.5 - radius, button_mid(ctx.h, s, self.volume_bar.is_some()) - radius,
             radius * 2., radius * 2., radius]
        };
        let pressed = ctx.pressed == Some(i);
        if self.lit == Some((i, pressed, bounds)) { return Ok(()); }
        let [x, y, width, height, radius] = bounds;
        let glide = self.lit.is_some_and(|(prev, _, _)| prev != i)
            && ctx.cfg.animation.hover_glide && ctx.animate();
        let animations = ctx.gfx.implicit_animations(if glide { ctx.cfg.dock_ms().clamp(125, 210) } else if ctx.animate() {130} else {0})?;
        if !glide {
            for prop in ["Offset","Size","Scale"] { let _ = animations.Remove(&windows::core::HSTRING::from(prop)); }
        }
        fill.SetImplicitAnimations(&animations)?;
        let cached = &mut self.masks[usize::from(i != 0)];
        if cached.as_ref().is_none_or(|(r, light, _)| *r != radius || *light != ctx.light) {
            let mask = ctx.c.CreateMaskBrush()?;
            let ink = if ctx.light { 0 } else { 255 };
            mask.SetSource(&ctx.c.CreateColorBrushWithColor(color((ink, ink, ink, 23)))?)?;
            mask.SetMask(&ctx.gfx.rounded_brush(radius, None)?)?;
            *cached = Some((radius, ctx.light, mask));
        }
        if let Some((_, _, mask)) = cached.as_ref() { fill.SetBrush(mask)?; }
        fill.SetSize(v2(width, height))?;
        fill.SetOffset(v3(x, y, 0.))?;
        fill.SetOpacity(if pressed { 0.55 } else { 1. })?;
        if i==0 && ctx.animate() && self.lit.is_some_and(|(id,down,_)| id==0 && down!=pressed) {
            fill.SetCenterPoint(v3(width*0.5,height*0.5,0.))?;
            let pulse=ctx.c.CreateVector3KeyFrameAnimation()?;
            pulse.InsertExpressionKeyFrame(0.,&HSTRING::from("this.StartingValue"))?;
            if !pressed { pulse.InsertKeyFrame(0.52,v3(1.025,1.045,1.))?; }
            pulse.InsertKeyFrame(1.,if pressed {v3(0.97,0.93,1.)} else {v3(1.,1.,1.)})?;
            pulse.SetDuration(crate::gfx::ms(if pressed {95} else {235}))?;
            fill.StartAnimation(&HSTRING::from("Scale"),&pulse)?;
        }
        self.lit = Some((i, pressed, bounds));
        Ok(())
    }

    fn level(&self, cfg: &WidgetsConfig) -> Option<f32> {
        if cfg.now_playing_controls && cfg.now_playing_volume {
            self.adjusting.or(self.output)
        } else {
            None
        }
    }
    fn display_volume(&mut self, cfg: &WidgetsConfig) -> Option<f32> {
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
    fn set_volume(&mut self, u: f32, v: f32) {
        self.volume_tween = None;
        if let Some(track) = self.volume_bar {
            let level = if self.edge.side() { rail::across(self.edge, track, v) } else { volume_at(track, u) };
            if self.adjusting != Some(level) {
                self.adjusting = Some(level);
                self.output = Some(level);
                if let Some(session) = &self.session {
                    unsafe {
                        if session.SetMasterVolume(level.clamp(0., 1.), std::ptr::null()).is_err() {
                            self.session = None;
                            self.output = None;
                        }
                    }
                }
            }
        }
    }
    /// How far along the bar (u, v) is (0 to 1).
    fn fraction(&self, u: f32, v: f32) -> Option<f32> {
        let b = self.bar?;
        if self.edge.side() {
            return Some(rail::across(self.edge, b, v));
        }
        Some(((u - b[0]) / (b[2] - b[0]).max(1.0)).clamp(0.0, 1.0))
    }

    /// Holds the bar's fill at `at` (0 to 1).
    fn show_at(&self, at: f32) {
        let Some(fill) = &self.fill else { return };
        let _ = fill.StopAnimation(&HSTRING::from(self.way()));
        let _ = fill.SetScale(self.filled(at));
    }

    /// The way the bar fills, before the dock is turned to its edge.
    fn way(&self) -> &'static str {
        if self.edge.side() { "Scale.Y" } else { "Scale.X" }
    }

    fn filled(&self, at: f32) -> windows::Foundation::Numerics::Vector3 {
        if self.edge.side() { v3(1.0, at, 1.0) } else { v3(at, 1.0, 1.0) }
    }

    /// Puts the bar's fill where the song is and, while it plays, lets the compositor move it
    /// along to the end by itself (nothing to do here every second).
    fn progress(&mut self) {
        if self.seeking.is_some() || self.bar.is_none() {
            return;
        }
        let (Some(c), Some(fill)) = (&self.c, &self.fill) else { return };
        let Some((at, left)) = self.now.progress() else { return };
        let stamp=(self.now.at,self.now.playing,self.now.position,self.now.length);
        if self.last_progress == Some(stamp) { return; }
        self.last_progress=Some(stamp);
        let playing = self.now.playing && left > 0.05;
        let blend = if std::mem::take(&mut self.jump) || crate::motion::reduced() { 0. } else { 0.16_f32.min(left * 0.5) };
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
            fill.StartAnimation(&HSTRING::from(self.way()), &a)
        })();
        if result.is_err() {
            self.show_at(at)
        }
    }

    /// Puts the bar's box where the picture has its track.
    fn place_bar(&mut self, c: &Compositor, bar: Option<[f32; 4]>, fill_is: (u8, u8, u8)) -> Result<()> {
        if self.bar == bar && self.fill_is == fill_is {
            return Ok(());
        }
        self.last_progress=None;
        self.bar = bar;
        self.fill_is = fill_is;
        let (Some(bar_box), Some(fill)) = (&self.bar_box, &self.fill) else {
            return Ok(());
        };
        Self::lay_bar(c, bar_box, fill, bar, fill_is, self.edge)
    }

    fn lay_bar(c: &Compositor, bar_box: &ContainerVisual, fill: &SpriteVisual, bar: Option<[f32; 4]>, (red, green, blue): (u8, u8, u8), edge: Edge) -> Result<()> {
        let Some(b) = bar else { return bar_box.SetIsVisible(false) };
        let size = v2(b[2] - b[0], b[3] - b[1]);
        bar_box.SetOffset(v3(b[0], b[1], 0.0))?;
        bar_box.SetSize(size)?;
        let round = c.CreateRoundedRectangleGeometry()?;
        round.SetSize(size)?;
        let corner = size.X.min(size.Y) / 2.0;
        round.SetCornerRadius(v2(corner, corner))?;
        bar_box.SetClip(&c.CreateGeometricClipWithGeometry(&round)?)?;
        fill.SetSize(size)?;
        // (It fills from the left of the screen: at the left edge that's the far end here.)
        fill.SetCenterPoint(v3(0.0, if edge == Edge::Left { size.Y } else { 0.0 }, 0.0))?;
        fill.SetBrush(&c.CreateColorBrushWithColor(color((red, green, blue, 235)))?)?;
        bar_box.SetIsVisible(true)
    }

    /// A box for the bar on `parent`, moving with its picture. Cut off where the picture is.
    fn sliding_bar(c: &Compositor, parent: &SpriteVisual, fx: &CompositionPropertySet, shift: &str, side: bool) -> Result<(ContainerVisual, SpriteVisual)> {
        let view = c.CreateContainerVisual()?;
        view.SetRelativeSizeAdjustment(v2(1., 1.))?;
        view.SetClip(&c.CreateInsetClip()?)?;
        let slide = c.CreateContainerVisual()?;
        let offset = if side { format!("Vector3({shift}, 0, 0)") } else { format!("Vector3(0, {shift}, 0)") };
        let a = c.CreateExpressionAnimationWithExpression(&HSTRING::from(offset))?;
        a.SetReferenceParameter(&HSTRING::from("f"), fx)?;
        slide.StartAnimation(&HSTRING::from("Offset"), &a)?;
        let bar_box = c.CreateContainerVisual()?;
        let fill = c.CreateSpriteVisual()?;
        bar_box.Children()?.InsertAtTop(&fill)?;
        bar_box.SetIsVisible(false)?;
        slide.Children()?.InsertAtTop(&bar_box)?;
        view.Children()?.InsertAtTop(&slide)?;
        parent.Children()?.InsertAtTop(&view)?;
        Ok((bar_box, fill))
    }

    fn shows_bar(&self, cfg: &WidgetsConfig) -> bool {
        cfg.now_playing_bar && self.now.length >= 1.0
    }

    /// The button in `zone` does something now.
    fn works(&self, zone: usize) -> bool {
        let enabled = [self.now.can_prev, self.now.can_toggle, self.now.can_next];
        zone.checked_sub(1).and_then(|i| enabled.get(i)) == Some(&true)
    }

    /// On a dock at the side: one under another (see `rail::song`).
    fn draw_beside(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface, volume: Option<f32>) -> Result<Drawn> {
        use crate::cards::win::{chips, tint};
        let cfg = &ctx.cfg.widgets;
        let n = &self.now;
        // Made taller, it also says how long the song is, and which player has it.
        let form = ctx.preferred_form.unwrap_or(1).clamp(1, 3);
        let mut lines = Vec::new();
        if form >= 2 {
            let secs = n.length as u64;
            lines.push(if secs > 0 { format!("{}:{:02}", secs / 60, secs % 60) }
                else if n.playing { crate::lang::t("Playing").into() } else { crate::lang::t("Paused").into() });
        }
        if form >= 3 {
            let app = n.app.split('!').next().unwrap_or("").split('_').next().unwrap_or("");
            let name = app.trim_end_matches(".exe").rsplit('.').next().unwrap_or("");
            lines.push(if n.sources > 1 { crate::lang::tf("{} of {}", &[&(n.source + 1), &(n.sources)]) }
                else if name.is_empty() { crate::lang::t("1 player").into() } else { name.into() });
        }
        let look = ctx.cfg.dock_look().unwrap_or_default();
        let ground = chips::backdrop(look, WidgetId::Music, n.art.as_deref().map(tint));
        let title = super::names::tidy(&n.title);
        let place = rail::song(ctx, surface, look, &rail::Song {
            title: &title,
            artist: &n.artist,
            lines: &lines,
            playing: n.playing,
            art: n.art.as_ref(),
            show_art: cfg.now_playing_art,
            badge: if cfg.now_playing_app_icon { n.app_icon.as_ref() } else { None },
            controls: cfg.now_playing_controls,
            has_volume: cfg.now_playing_volume,
            volume,
            enabled: [n.can_prev, n.can_toggle, n.can_next],
            bar: self.shows_bar(cfg),
            ground,
        })?;
        let (edge, w) = (self.edge, place.tall);
        let laid = |r: [f32; 4]| rail::laid(edge, ctx.h, r);
        let buttons = place.buttons.map_or(vec![], |b| b.map(|[x, y, r]| {
            let [l, t, ..] = laid([x, y, x, y]);
            [l, t, r]
        }).to_vec());
        let zones: Vec<[f32; 2]> = std::iter::once([0., w]).chain(buttons.iter().map(|b| [b[0] - b[2], b[0] + b[2]])).collect();
        let bar = self.shows_bar(cfg).then(|| laid(place.bar));
        let fill = if look == crate::config::WidgetStyle::Flyouts {
            let c = crate::settings::accent_on(!ctx.light);
            let v = |v: f32| (v * 255.).round() as u8;
            (v(c.r), v(c.g), v(c.b))
        } else if ctx.light { (0, 0, 0) } else { (255, 255, 255) };
        self.volume_bar = place.volume.filter(|_| volume.is_some()).map(laid);
        self.buttons = buttons;
        self.zones.clone_from(&zones);
        self.across = w;
        let _ = self.place_bar(ctx.c, bar, fill);
        if let Some(bar) = &self.bar_box {
            let _ = bar.SetOpacity(1.);
        }
        self.jump |= self.drawn.session != self.now.session;
        self.drawn = self.now.clone();
        let line = rail::LINE * ctx.h / rail::ACROSS;
        let min = (w - lines.len() as f32 * line).round();
        Ok(Drawn { w, zones, min, max: (min + 2. * line).round(), form, page: self.now.source as u32, ground, ..Default::default() })
    }
}

impl Widget for MusicWidget {
    fn id(&self) -> WidgetId {
        WidgetId::Music
    }

    fn update(&mut self, cfg: &WidgetsConfig) -> bool {
        let Some(now) = crate::media::current() else { return false };
        if now.title.trim().is_empty() || !(now.playing || cfg.now_playing_paused) {
            return false;
        }
        if self.now.session != now.session || self.now.title != now.title { self.seeking = None; }
        if self.now.app != now.app || self.now.session != now.session {
            self.session_checked = None;
            self.session = None;
            self.adjusting = None;
            self.output = None;
            self.volume_tween = None;
        }
        self.now = now;
        if cfg.now_playing_volume && cfg.now_playing_controls {
            if self.adjusting.is_none() && self.session_checked.is_none_or(|t| t.elapsed().as_millis() >= 1500) {
                self.session_checked = Some(std::time::Instant::now());
                self.session = crate::audio::player_session(&self.now.app);
            }
            let level = self.session.as_ref().and_then(|v| unsafe { v.GetMasterVolume().ok() });
            if level != self.output && self.adjusting.is_none() {
                self.volume_tween = self.display_volume(cfg).map(|v| (v, std::time::Instant::now()));
                self.output = level;
            }
        }
        true
    }

    fn key(&self, ctx: &Ctx) -> String {
        let cfg = &ctx.cfg.widgets;
        let icon = cfg.now_playing_app_icon && self.now.app_icon.is_some();
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{:?}",
            self.now.key(),
            cfg.now_playing_art,
            cfg.now_playing_controls,
            self.shows_bar(cfg),
            icon,
            self.now.app,
            format_args!("{}-{}-{}", self.now.source, self.now.sources, self.now.length as u64),
            self.level(cfg)
        )
    }

    fn draw(&mut self, ctx: &Ctx, surface: &CompositionDrawingSurface) -> Result<Drawn> {
        let volume = self.display_volume(&ctx.cfg.widgets);
        self.edge = ctx.cfg.layout.dock_edge;
        if self.edge.side() {
            return self.draw_beside(ctx, surface, volume);
        }
        self.buttons.clear();
        let n = &self.now;
        // Without the extras ("- Remastered 2009", "(feat. …)"); the tip has it in full.
        let title = super::names::tidy(&n.title);
        let behind = ctx.cfg.dock_look().and_then(|l| crate::cards::win::chips::backdrop(l, WidgetId::Music, n.art.as_deref().map(crate::cards::win::tint)));
        let soft = ctx.cfg.dock_look().filter(|l| crate::cards::win::chips::soft(*l)).map(|_| ctx.radius);
        let mut look = crate::gfx::MusicLook {
            title: &title,
            artist: &n.artist,
            playing: n.playing,
            art: n.art.as_deref(),
            show_art: ctx.cfg.widgets.now_playing_art,
            app_icon: if ctx.cfg.widgets.now_playing_app_icon { n.app_icon.as_deref() } else { None },
            controls: ctx.cfg.widgets.now_playing_controls,
            volume,
            enabled: [n.can_prev, n.can_toggle, n.can_next],
            bar: self.shows_bar(&ctx.cfg.widgets),
            width: ctx.width,
            ink: ctx.light,
            behind: behind.filter(|_| soft.is_none()).map(|c| (c, ctx.radius)),
            symbols: ctx.cfg.widget_look().is_some(),
            named: 1.0,
            soft,
            others: [1.0; 2],
        };
        let place = ctx.gfx.music_layout(&look, ctx.h, ctx.s);
        let now = std::time::Instant::now();
        // (Liquid glass: the cover alone, then the song beside it, then one more button at a time.)
        if look.soft.is_some() {
            look.named = self.flow.ease(0, place.fits[0], now, ctx.animate());
            look.others = [1, 2].map(|k| self.flow.ease(k as u32, place.fits[k], now, ctx.animate()));
        } else {
            look.named = self.flow.ease(0, place.roomy, now, ctx.animate());
        }
        let place = ctx.gfx.draw_music(surface, &look, ctx.h, ctx.s)?;
        self.volume_bar = place.volume_bar;
        self.zones.clone_from(&place.zones);
        self.across = place.w;
        let _ = self.place_bar(ctx.c, place.bar, if ctx.light { (0, 0, 0) } else { (255, 255, 255) });
        if let Some(bar) = &self.bar_box {
            let _ = bar.SetOpacity(place.bar_a);
        }
        self.jump |= self.drawn.session != self.now.session;
        self.drawn = self.now.clone();
        Ok(Drawn {
            w: place.w,
            zones: place.zones,
            min: place.min,
            max: place.max,
            form: 0,
            page: self.now.source as u32,
            eases: true,
            // (The dock lays it, so it stands still as one player's song scrolls to another's.)
            ground: behind.filter(|_| soft.is_some()),
            ..Default::default()
        })
    }

    fn attach(&mut self, c: &Compositor, sprite: &SpriteVisual) -> Result<()> {
        let hover = c.CreateSpriteVisual()?;
        hover.SetOpacity(0.)?;
        sprite.Children()?.InsertAtBottom(&hover)?;
        self.masks = Default::default();
        self.highlight = Some(hover);
        self.lit = None;
        self.c = Some(c.clone());
        self.sprite = Some(sprite.clone());
        self.bar = None;
        Ok(())
    }

    fn attach_takeover(&mut self, c: &Compositor, ghost: &SpriteVisual, fx: &CompositionPropertySet, side: bool) -> Result<()> {
        let Some(sprite) = &self.sprite else { return Ok(()) };
        // The same moves as the pictures' (see `dock::bind_takeover`).
        let (bar_box, fill) = Self::sliding_bar(c, sprite, fx, crate::dock::SLIDE_IN, side)?;
        let (old_box, old_fill) = Self::sliding_bar(c, ghost, fx, crate::dock::SLIDE_OUT, side)?;
        (self.bar_box, self.fill) = (Some(bar_box), Some(fill));
        (self.old_box, self.old_fill) = (Some(old_box), Some(old_fill));
        self.bar = None;
        Ok(())
    }

    fn leaving(&mut self) {
        let (Some(c), Some(old_box), Some(old_fill)) = (&self.c, &self.old_box, &self.old_fill) else { return };
        let at = self.seeking.or(self.drawn.progress().map(|(at, _)| at)).unwrap_or(0.);
        let _ = Self::lay_bar(c, old_box, old_fill, self.bar, self.fill_is, self.edge);
        let _ = old_fill.SetScale(self.filled(at));
    }

    fn moving(&self) -> bool {
        self.volume_tween.is_some() || self.flow.moving(std::time::Instant::now())
    }

    fn part_at(&self, u: f32, v: f32) -> Option<Option<usize>> {
        if !self.edge.side() {
            return None;
        }
        let on = self.buttons.iter().position(|[x, y, r]| (u - x).hypot(v - y) <= *r);
        Some(on.map_or(Some(0), |i| Some(i + 1).filter(|&zone| self.works(zone))))
    }

    fn accepts_point(&self, zone: usize, v: f32, h: f32, s: f32) -> bool {
        if zone == 0 { return true; }
        self.works(zone) && (self.edge.side() || button_hit(v, h, s, self.volume_bar.is_some()))
    }

    fn sync(&mut self, ctx: &Ctx) {
        let _ = self.sync_hover(ctx);
        self.progress();
    }

    fn scroll(&mut self, steps: i32) -> bool {
        if self.now.sources < 2 {
            return false;
        }
        crate::media::scroll(steps);
        true
    }

    fn brief(&self) -> super::Brief {
        let n = &self.now;
        let text = if n.artist.is_empty() { n.title.clone() } else { format!("{} \u{2013} {}", n.title, n.artist) };
        super::Brief { symbol: Some(crate::symbols::Symbol::Music), pic: n.art.clone().or_else(|| n.app_icon.clone()), text, ..Default::default() }
    }

    fn details(&self) -> (Vec<crate::menu::Entry>, Option<&'static str>) {
        use crate::menu::Entry;
        use crate::symbols::Symbol;
        let n = &self.now;
        let words = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
        let at = n.progress().map(|(full, left)| (full, words((n.length - left as f64).max(0.0)), format!("\u{2212}{}", words(left as f64))));
        let song = Entry::Card { id: Some(super::OPEN), card: crate::cards::Card::Song { pic: n.art.clone().or_else(|| n.app_icon.clone()), title: n.title.clone(), badge: None, artist: n.artist.clone(), at } };
        let play = if n.playing { Symbol::Pause } else { Symbol::Play };
        let buttons = [(super::PREVIOUS, Symbol::Back, n.can_prev), (super::PLAY_PAUSE, play, n.can_toggle), (super::NEXT, Symbol::Forward, n.can_next)];
        let mut buttons = buttons;
        if crate::lang::rtl() {
            buttons.reverse();
        }
        (std::iter::once(song).chain(buttons.map(|(id, symbol, enabled)| Entry::Button { id, symbol, enabled })).collect(), None)
    }

    fn click(&mut self, zone: usize) {
        use crate::media::Button;
        let n = &self.now;
        match zone {
            0 => crate::media::open_player(n),
            1 if n.can_prev => crate::media::press(n, Button::Previous),
            2 if n.can_toggle => crate::media::press(n, Button::PlayPause),
            3 if n.can_next => crate::media::press(n, Button::Next),
            _ => {}
        }
    }

    fn tip(&self, zone: usize) -> String {
        let n = &self.now;
        match zone {
            0 if n.sources > 1 => crate::lang::tf("{} · {} of {} · Scroll to switch players", &[&(n.title), &(n.source + 1), &(n.sources)]),
            0 if n.artist.is_empty() => n.title.clone(),
            0 => format!("{} – {}", n.title, n.artist),
            1 => crate::lang::t("Previous").into(),
            2 => (if n.playing { crate::lang::t("Pause") } else { crate::lang::t("Play") }).into(),
            _ => crate::lang::t("Next").into(),
        }
    }

    /// On the bar (with some room around it: it's thin), in an app that can jump: drag to seek.
    fn on_press(&mut self, u: f32, v: f32, s: f32) -> bool {
        if let Some(b) = self.volume_bar {
            if u >= b[0] - 5.0 * s && u <= b[2] + 5.0 * s && v >= b[1] - 5.0 * s && v <= b[3] + 5.0 * s {
                self.set_volume(u, v);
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
        let Some(at) = self.fraction(u, v) else { return false };
        self.seeking = Some(at);
        self.show_at(at);
        true
    }

    fn on_drag(&mut self, u: f32, v: f32) {
        if self.adjusting.is_some() {
            self.set_volume(u, v);
            return;
        }
        if self.seeking.is_some() {
            if let Some(at) = self.fraction(u, v) {
                self.seeking = Some(at);
                self.show_at(at);
            }
        }
    }

    fn on_release(&mut self, u: f32, v: f32) {
        if self.adjusting.is_some() {
            self.set_volume(u, v);
            self.adjusting = None;
            return;
        }
        let Some(at) = self.seeking.take() else { return };
        let at = self.fraction(u, v).unwrap_or(at);
        // Jump there now; the app confirms (or corrects) it a moment later.
        self.now.position = at as f64 * self.now.length;
        self.now.at = Some(std::time::Instant::now());
        crate::media::seek(&self.now);
        self.progress();
    }
}

#[test]
#[ignore = "Needs a Windows compositor"]
fn hidden_music_hover() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        use windows::Win32::System::Com::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let engine = crate::gfx::Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""),
            WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
        let gfx = crate::gfx::Gfx::new(&engine, hwnd).unwrap();
        let c = &gfx.compositor;
        let mut music = MusicWidget::default();
        music.now.title = "The Red".into();
        music.now.artist = "Chevelle".into();
        music.now.can_toggle = true;
        music.now.can_next = true;
        music.now.length=180.;
        let cfg = Config { widgets: WidgetsConfig { now_playing_controls: true, now_playing_bar:true, now_playing_art: true, ..Default::default() }, ..Default::default() };
        let sprite = c.CreateSpriteVisual().unwrap();
        music.attach(c, &sprite).unwrap();
        let surface = gfx.new_surface(1., 1.).unwrap();
        for s in [1., 1.25, 2.] {
            let mut ctx = Ctx { gfx: &gfx, c, cfg: &cfg, id: WidgetId::Music, h: 70.*s, s, radius: 22.*s,
                light: false, hover: None, pressed: None, width: Some(520.*s), preferred_form: None };
            let drawn = music.draw(&ctx, &surface).unwrap();
            assert!(drawn.w <= drawn.max && drawn.w < 320.*s);
            assert!(!music.accepts_point(1, 35.*s, ctx.h, s));
            assert!(music.accepts_point(2, 35.*s, ctx.h, s));
            let key = music.key(&ctx);
            let mut centers = vec![];
            for i in [0, 2, 3, 2, 0] {
                ctx.hover = Some(i);
                music.sync_hover(&ctx).unwrap();
                let (id, _, [x, _, w, _, r]) = music.lit.unwrap();
                assert_eq!(id, i);
                if i == 0 {
                    assert_eq!(r, ctx.radius - (5.*s).round());
                    let bar = music.bar.unwrap();
                    assert!(bar[2] < x+w-6.*s && bar[3] < ctx.h-8.*s);
                }
                centers.push(x + w * 0.5);
                assert_eq!(music.key(&ctx), key);
            }
            assert!(centers[0] < centers[1] && centers[1] < centers[2]);
            assert_eq!(centers[1], centers[3]);
            ctx.hover = Some(1);
            music.sync_hover(&ctx).unwrap();
            assert!(music.lit.is_none());
            ctx.hover = None;
            music.sync_hover(&ctx).unwrap();
            assert!(music.lit.is_none());
        }
        for edge in [crate::config::Edge::Left, crate::config::Edge::Right] {
            let side_cfg = Config { layout: crate::config::LayoutConfig { dock_edge: edge, ..cfg.layout.clone() }, ..cfg.clone() };
            for s in [1., 1.25, 2.] {
                let mut ctx = Ctx { gfx: &gfx, c, cfg: &side_cfg, id: WidgetId::Music, h: 70.*s, s, radius: 22.*s,
                    light: false, hover: Some(2), pressed: None, width: None, preferred_form: None };
                let drawn = music.draw(&ctx, &surface).unwrap();
                assert_eq!(drawn.zones.len(), 4);
                assert_eq!(music.part_at(1., 1.), Some(Some(0)));
                for (i, [x, y, r]) in music.buttons.clone().into_iter().enumerate() {
                    assert!(y - r >= 0. && y + r <= ctx.h && x + r <= drawn.w);
                    // (Only play and next work here.)
                    assert_eq!(music.part_at(x, y), Some(Some(i + 1).filter(|&z| z > 1)));
                }
                for level in [2, 3, 1] {
                    ctx.preferred_form = Some(level);
                    let resized = music.draw(&ctx, &surface).unwrap();
                    assert_eq!(resized.form, level);
                    assert_eq!(resized.zones.len(), 4);
                    let line = crate::cards::win::rail::LINE * ctx.h / crate::cards::win::rail::ACROSS;
                    assert!((resized.w - drawn.w - (level - 1) as f32 * line).abs() <= 1.);
                    assert!((resized.min - drawn.w).abs() <= 1. && resized.w <= resized.max + 1.);
                    // The song's bar is where its picture has it: across the dock, thin along it.
                    let bar = music.bar.unwrap();
                    assert!(bar[3] - bar[1] > 40. * s && bar[2] - bar[0] < 5. * s);
                }
                music.sync_hover(&ctx).unwrap();
                assert_eq!(music.lit.unwrap().0, 2);
            }
        }
        assert!(!IsWindowVisible(hwnd).as_bool());
        let _ = DestroyWindow(hwnd);
    }
}

#[test]
fn volume_drag_stays_in_the_button_strip() {
    let track = [105.0, 35.0, 185.0, 38.0];
    assert_eq!(volume_at(track, 90.0), 0.0);
    assert_eq!(volume_at(track, 145.0), 0.5);
    assert_eq!(volume_at(track, 199.0), 1.0);
}
