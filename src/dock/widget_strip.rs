use super::*;

/// The three sizes in a widget's menu.
const SIZE: usize = 500;

impl Dock {
    /// What the widgets show changed (or the settings did): bring the ones that should show,
    /// in their places, and take the rest away.
    pub fn widgets_changed(&mut self) {
        if self.visuals.live.is_some() { return; }
        // Mid-move or mid-resize: only what they show changes now; the rest when let go.
        if matches!(self.strip.held, Some(Held::Move { .. } | Held::Resize { .. })) {
            for i in 0..self.strip.slots.len() {
                self.strip.slots[i].widget.update(&self.cfg.widgets);
                self.redraw_widget(i);
            }
            self.pin_moving();
            return;
        }
        crate::widgets::steam::keep_watching(self.cfg.widgets.steam_downloads, self.cfg.widgets.downloads_browsers);
        crate::widgets::usage_source::use_claude_signin(self.cfg.widgets.claude_usage_signin);
        // A press or a slider drag in progress carries over (by widget, as places may shift).
        let held_id = match &self.strip.held {
            Some(Held::Press { i, .. } | Held::Slider(i)) => self.strip.slots.get(*i).map(|w| w.widget.id()),
            _ => None,
        };
        // With the bar along the top, that's where they are.
        let order = if self.cfg.bar() { Vec::new() } else { crate::widgets::order(&self.cfg) };
        let mut old = std::mem::take(&mut self.strip.slots);
        let mut changed = false;
        for (strip, id) in order {
            let mut slot = match old.iter().position(|w| w.widget.id() == id) {
                Some(i) => {
                    let mut slot = old.remove(i);
                    if !slot.widget.update(&self.cfg.widgets) {
                        self.see_off(slot);
                        changed = true;
                        continue;
                    }
                    slot
                }
                None => {
                    let kept = self.strip.kept.iter().position(|w| w.id() == id).map(|i| self.strip.kept.remove(i));
                    let Some(mut widget) = kept.or_else(|| crate::widgets::make(id)) else { continue };
                    if !widget.update(&self.cfg.widgets) {
                        continue;
                    }
                    let Ok(slot) = self.make_slot(widget, strip, true) else { continue };
                    changed = true;
                    slot
                }
            };
            if slot.strip != strip {
                slot.strip = strip;
                changed = true;
            }
            self.strip.slots.push(slot);
        }
        for slot in old {
            self.see_off(slot);
            changed = true;
        }
        let now = held_id.and_then(|id| self.strip.slots.iter().position(|w| w.widget.id() == id));
        self.strip.held = match (self.strip.held.take(), now) {
            (Some(Held::Press { x0, dx, .. }), Some(i)) => Some(Held::Press { i, x0, dx }),
            (Some(Held::Slider(_)), Some(i)) => Some(Held::Slider(i)),
            (held, _) => {
                if held.is_some() {
                    crate::widgets::set_resize_held(false);
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                None
            }
        };
        for i in 0..self.strip.slots.len() {
            changed |= self.redraw_widget(i);
        }
        // (One squeezed into less room is drawn at that until the room is shared again, so a
        // narrower width set for it wouldn't show.)
        if (changed || self.strip.slots.iter().any(|w| w.squeezed.is_some())) && !self.visuals.assembling {
            self.relayout_islands();
        }
        // (The lit edges of pieces that left go with them. While the dock is built, pieces
        // are still being put in.)
        if !self.visuals.assembling {
            self.visuals.shines.get_mut().retain(|p| p.plate.Parent().is_ok());
            self.visuals.bent.get_mut().retain(|p| p.plate.Parent().is_ok());
        }
    }

    /// A new widget's background or separator, and its picture (they fade in).
    fn make_slot(&mut self, mut widget: Box<dyn crate::widgets::Widget>, strip: crate::widgets::Strip, softly: bool) -> Result<crate::widgets::slot::WidgetSlot> {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let g = self.visuals.g.clone().ok_or_else(|| Error::from(E_FAIL))?;
        let n = self.strip.slot_seq;
        self.strip.slot_seq += 1;
        let mid = self.win_w / 2.0;
        for (k, v) in [("L", mid), ("M", 0.0), ("W", 1.0)] {
            g.InsertScalar(&HSTRING::from(format!("W{n}{k}")), v)?;
        }
        let offset = format!("Vector3({}, g.Top, 0)", crate::widgets::slot::WidgetSlot::left_expr(n));
        let island = if self.cfg.layout.pill_spacing == 0.0 {
            g.InsertScalar(&HSTRING::from(format!("W{n}J")), 0.0)?;
            self.pill_separator(&g, &format!("g.W{n}W * g.W{n}J"))?
        } else {
            self.glass()?
        };
        bind(&c, &island, "Size", &format!("Vector2(g.W{n}W * g.SideScale, g.Height)"), &[("g", &g)])?;
        bind(&c, &island, "Offset", &offset, &[("g", &g)])?;
        let [ground, rim] = [c.CreateSpriteVisual()?, c.CreateSpriteVisual()?];
        // Its picture, and the one before (the ghost) while a new one slides or fades in over it.
        let surface = self.gfx.new_surface(1.0, m.plate_h)?;
        let spare = self.gfx.new_surface(1.0, m.plate_h)?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
        let spare_brush = c.CreateSurfaceBrushWithSurface(&spare)?;
        // Drawn at their own size, centred across (in glass gliding wider or narrower, or
        // stretched past its limits, the picture stays in the middle and isn't squeezed).
        for b in [&brush, &spare_brush] {
            surface_as_drawn(b, self.cfg.layout.dock_edge.side())?;
        }
        // Cut to the glass's rounded shape, so nothing sliding shows outside it.
        let (cut, spare_cut) = (c.CreateMaskBrush()?, c.CreateMaskBrush()?);
        cut.SetSource(&brush)?;
        spare_cut.SetSource(&spare_brush)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&cut)?;
        sprite.SetSize(v2(1.0, m.plate_h))?;
        bind(&c, &sprite, "Offset", &offset, &[("g", &g)])?;
        // As wide as its glass (which glides), so the picture never shows outside it.
        bind(&c, &sprite, "Size", &format!("Vector2(g.W{n}W, {})", m.plate_h), &[("g", &g)])?;
        let ghost = c.CreateSpriteVisual()?;
        ghost.SetBrush(&spare_cut)?;
        ghost.SetSize(v2(1.0, m.plate_h))?;
        bind(&c, &ghost, "Offset", &offset, &[("g", &g)])?;
        bind(&c, &ghost, "Size", &format!("Vector2(g.W{n}W, {})", m.plate_h), &[("g", &g)])?;
        let fx = c.CreatePropertySet()?;
        fx.InsertScalar(&HSTRING::from("P"), 1.0)?;
        fx.InsertScalar(&HSTRING::from("Y"), 0.0)?;
        fx.InsertScalar(&HSTRING::from("T"), 0.0)?;
        fx.InsertScalar(&HSTRING::from("B"), 1.0)?;
        for v in [&ground, &rim] {
            bind(&c, v, "Offset", &offset, &[("g", &g)])?;
            bind(&c, v, "Size", &format!("Vector2(g.W{n}W, {})", m.plate_h), &[("g", &g)])?;
            bind(&c, v, "Opacity", GROUND_IN, &[("f", &fx)])?;
        }
        bind(&c, &sprite, "Opacity", TAKEOVER_IN, &[("f", &fx)])?;
        bind(&c, &ghost, "Opacity", TAKEOVER_OUT, &[("f", &fx)])?;
        bind_takeover(&c, &brush, &spare_brush, &fx,self.cfg.layout.dock_edge.side())?;
        widget.attach(&c, &sprite)?;
        widget.attach_takeover(&c, &ghost, &fx, self.cfg.layout.dock_edge.side())?;
        // The light under the mouse has a place of its own: the pictures slide past it.
        let light = c.CreateContainerVisual()?;
        light.SetSize(v2(1.0, m.plate_h))?;
        bind(&c, &light, "Offset", &offset, &[("g", &g)])?;
        bind(&c, &light, "Size", &format!("Vector2(g.W{n}W, {})", m.plate_h), &[("g", &g)])?;
        let light_on_top = crate::cards::win::chips::lights_blocks(&self.cfg, widget.id());
        if let Some(label) = &self.tooltip.label {
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&island, label)?;
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&ground, label)?;
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&ghost, label)?;
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&sprite, label)?;
            let kids = self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?;
            if light_on_top { kids.InsertAbove(&light, &sprite)? } else { kids.InsertBelow(&light, &ghost)? }
            kids.InsertBelow(&rim, label)?;
        }
        // Comes in softly, once the others have begun to make room for it.
        let mut fx_until = None;
        if softly && !self.visuals.assembling && self.cfg.dock_ms() > 0 {
            let d = self.cfg.dock_ms().max(180) * 8 / 5;
            let fade = c.CreateScalarKeyFrameAnimation()?;
            fade.InsertKeyFrame(0.0, 0.0)?;
            fade.InsertKeyFrame(0.35, 0.0)?;
            fade.InsertKeyFrame(1.0, 1.0)?;
            fade.SetDuration(ms(d))?;
            island.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
            fx.StartAnimation(&HSTRING::from("P"), &fade)?;
            fx.StartAnimation(&HSTRING::from("B"), &fade)?;
            fx_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(d as u64));
        }
        Ok(crate::widgets::slot::WidgetSlot {
            widget,
            strip,
            n,
            island,
            sprite,
            surface,
            drawn: String::new(),
            state: crate::widgets::slot::SlotState { drag_dx: None, w: 0.0, min: 0.0, max: 0.0 },
            zones: Vec::new(),
            hover: None,
            pressed: None,
            rest_l: f32::NAN,
            room: true,
            gw: f32::NAN,
            form: None,
            form_at: None,
            sprung: None,
            page: None,
            ghost,
            ground,
            rim,
            ground_is: None,
            shades: None,
            song: None,
            spare,
            brush,
            spare_brush,
            fx,
            fx_until,
            follow_from: None,
            cut,
            spare_cut,
            cut_to: None,
            light,
            lights: Vec::new(),
            lit: Vec::new(),
            picture_w: 0.0,
            light_on_top,
            scroll_dir: 0,
            stretch: 0.0,
            content_width: 0.0,
            want: (0.0, None),
            squeezed: None,
            swayed: std::time::Instant::now(),
        })
    }

    /// A widget that's no longer on the dock shrinks and fades where it was, while the others
    /// close up, and is let go once it's out of sight.
    fn see_off(&mut self, slot: crate::widgets::slot::WidgetSlot) {
        let dur = self.cfg.dock_ms();
        if dur == 0 || crate::motion::still() || self.visuals.assembling || self.visibility.hidden || self.visibility.tucked {
            return self.drop_slot(&slot);
        }
        let c = self.gfx.compositor.clone();
        let centre = v3(slot.state.w / 2.0, self.metrics().plate_h / 2.0, 0.0);
        // Gone before the others, closing up, reach where it was.
        let lasts = crate::motion::ms_dock(if crate::motion::soft() { 160 } else { 120 }).max(1);
        let curve = if crate::motion::soft() { ((0.3, 0.0), (0.6, 1.0)) } else { ((0.3, 0.0), (1.0, 1.0)) };
        for v in slot.island.cast::<Visual>().into_iter().chain(slot.content()) {
            let run = || -> Result<()> {
                let ease = c.CreateCubicBezierEasingFunction(v2(curve.0.0, curve.0.1), v2(curve.1.0, curve.1.1))?;
                let fade = c.CreateScalarKeyFrameAnimation()?;
                fade.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;
                fade.SetDuration(ms(lasts))?;
                v.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
                if !crate::motion::reduced() {
                    v.SetCenterPoint(centre)?;
                    let shrink = c.CreateVector3KeyFrameAnimation()?;
                    shrink.InsertKeyFrameWithEasingFunction(1.0, v3(0.85, 0.85, 1.0), &ease)?;
                    shrink.SetDuration(ms(lasts))?;
                    v.StartAnimation(&HSTRING::from("Scale"), &shrink)?;
                }
                Ok(())
            };
            let _ = run();
        }
        self.strip.gone.push(slot);
        unsafe { SetTimer(self.hwnd, super::TIMER_GONE, super::return_ms(dur), None); }
    }

    pub(super) fn drop_slot(&self, slot: &crate::widgets::slot::WidgetSlot) {
        if let Ok(children) = self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children() {
            let _ = children.Remove(&slot.island);
            for v in slot.content() {
                let _ = children.Remove(&v);
            }
        }
    }

    /// Draws widget `i` again (only if what it shows changed) and keeps its live parts in
    /// step. True if its width changed (the dock lays itself out again around it).
    pub(super) fn redraw_widget(&mut self, i: usize) -> bool {
        let drawn = self.draw_widget_now(i);
        drawn
    }

    fn draw_widget_now(&mut self, i: usize) -> bool {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        // (By its edge, or by its slider in Settings.)
        let resizing = matches!(self.strip.held, Some(Held::Resize { .. })) || crate::widgets::resize_held();
        let dur = self.cfg.dock_ms();
        // (An app has come or gone, and the row isn't laid out for it yet: as firm as the glass there.)
        let row_changes = self.layout.centers.len() != self.items.len();
        let glide_section = if self.cfg.layout.pill_spacing == 0.0 || row_changes { glide_firm } else { glide };
        let Some(slot) = self.strip.slots.get_mut(i) else { return false };
        let saved = if self.cfg.layout.dock_edge.side() { None } else {
            self.cfg.widgets.widget_widths.get(slot.widget.id().key()).map(|w| crate::widgets::px(*w, m.s))
        };
        // Sharing the room beside the apps, it may get less.
        let width = crate::widgets::slot::width_now(saved, slot.squeezed);
        // No hover highlight while it's being resized.
        let (hover, pressed) = if resizing { (None, None) } else { (slot.hover, slot.pressed) };
        if resizing {
            crate::widgets::mark_resizing();
        }
        let mut ctx = widget_ctx(&self.gfx, &self.cfg, &m, &c, slot.widget.id(), hover, pressed, width);
        if self.cfg.layout.dock_edge.side() {
            ctx.preferred_form = Some(self.cfg.widgets.side_widget_forms.get(slot.widget.id().key()).copied().unwrap_or(1).clamp(1, 3));
        } else if saved.is_some() && slot.squeezed.is_none() && !matches!(self.strip.held, Some(Held::Resize { i: index, .. }) if index == i) {
            ctx.preferred_form = self.cfg.widgets.widget_forms.get(slot.widget.id().key()).copied()
                // (Set to another width since, it shows what fits that one.)
                .or_else(||slot.form.filter(|&f| f > 0 && slot.form_at == saved));
        }
        let on_top = crate::cards::win::chips::lights_blocks(&self.cfg, slot.widget.id());
        if slot.light_on_top != on_top && let Ok(kids) = self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children() {
            slot.light_on_top = on_top;
            let _ = kids.Remove(&slot.light);
            let _ = if on_top { kids.InsertAbove(&slot.light, &slot.sprite) } else { kids.InsertBelow(&slot.light, &slot.ghost) };
        }
        let (inset, round) = crate::cards::win::chips::frame(&ctx);
        let fade = crate::cards::win::chips::fade(&ctx);
        if slot.cut_to != Some((inset, round, fade)) && let Ok(shape) = self.gfx.rounded_fading(round, inset, fade) {
            let _ = slot.cut.SetMask(&shape);
            let _ = slot.spare_cut.SetMask(&shape);
            slot.cut_to = Some((inset, round, fade));
        }
        // (The light under the mouse is no part of the picture.)
        let key = format!("{:?}|{}|{}|{}|{:?}|{:?}|{}", self.cfg.dock_look(), slot.widget.key(&ctx), ctx.h, ctx.s, ctx.width, ctx.preferred_form, ctx.light);
        if key != slot.drawn {
            let now = std::time::Instant::now();
            // Scrolled on, or resized, while the last change is still coming in: finish it at once.
            if resizing && slot.fx_until.is_some_and(|t| t > now) {
                let _ = slot.fx.StopAnimation(&HSTRING::from("P"));
                let _ = slot.fx.InsertScalar(&HSTRING::from("P"), 1.0);
                let _ = still(&slot.fx);
                slot.fx_until = None;
            }
            // Mid-change, the spare surface is still showing the picture going: draw over this one.
            let same_player = slot.widget.id() == crate::widgets::WidgetId::Music
                && slot.page.is_some() && slot.scroll_dir == 0 && !resizing;
            // (Scrolled on once the last is nearly in its place, the next one follows it in.)
            let follows = slot.scroll_dir != 0 && !resizing && slot.follow_from.is_some_and(|t| t <= now);
            // Only its parts are moving: they're drawn where they show.
            let parts = (slot.widget.moving() || slot.widget.lively()) && !slot.widget.rearranging() && slot.scroll_dir == 0 && !resizing;
            let busy = same_player || (!follows && (parts || slot.fx_until.is_some_and(|t| t > now)));
            let target = if busy { slot.surface.clone() } else { slot.spare.clone() };
            if !busy {
                slot.widget.leaving();
            }
            let _shade = crate::cards::Shade::under_words(ctx.cfg, ctx.light);
            if let Ok(drawn) = slot.widget.draw(&ctx, &target) {
                slot.drawn = key;
                // The new picture takes over: it shows on the widget, the last on the ghost.
                if !busy {
                    // Whatever faded before is over (even if the compositor ran late).
                    let _ = slot.fx.StopAnimation(&HSTRING::from("P"));
                    let _ = slot.fx.InsertScalar(&HSTRING::from("P"), 1.0);
                    std::mem::swap(&mut slot.surface, &mut slot.spare);
                    std::mem::swap(&mut slot.brush, &mut slot.spare_brush);
                    std::mem::swap(&mut slot.cut, &mut slot.spare_cut);
                    let _ = slot.sprite.SetBrush(&slot.cut);
                    let _ = slot.ghost.SetBrush(&slot.spare_cut);
                    let _ = bind_takeover(&c, &slot.brush, &slot.spare_brush, &slot.fx,self.cfg.layout.dock_edge.side());
                }
                slot.lit = if drawn.lights.is_empty() { drawn.zones.iter().map(|z| vec![*z]).collect() } else { drawn.lights };
                slot.picture_w = drawn.w;
                slot.song = drawn.ground;
                slot.zones = drawn.zones;
                // Other items on show slide in (up when scrolled on); made wider or narrower, the
                // new layout crossfades rather than popping. Its own contents changing (a price
                // ticking, a battery starting to charge) just draws.
                let motion = if self.cfg.dock_ms() == 0 {
                    crate::widgets::slot::Motion::Off
                } else if crate::motion::reduced() {
                    crate::widgets::slot::Motion::Reduced
                } else {
                    crate::widgets::slot::Motion::Full
                };
                let before = slot.form.zip(slot.page);
                let how = if busy || slot.widget.rearranging() || (resizing && drawn.eases) { crate::widgets::slot::Change::Still } else { crate::widgets::slot::change(before, (drawn.form, drawn.page), resizing, slot.scroll_dir, motion) };
                if slot.page != Some(drawn.page) { slot.scroll_dir = 0; }
                let ease = |a: &ScalarKeyFrameAnimation, to: f32| -> Result<()> {
                    // Quick to leave, settling softly (like a flick coming to rest).
                    a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateCubicBezierEasingFunction(v2(0.22, 0.55), v2(0.28, 1.0))?)
                };
                let fx = &slot.fx;
                let (y, t) = (HSTRING::from("Y"), HSTRING::from("T"));
                match how {
                    crate::widgets::slot::Change::Slide(dir) => {
                        let dur_ms = 330 * self.cfg.dock_ms() / 140;
                        // One behind the other, as far apart as the blocks in a row are.
                        let length = if self.cfg.layout.dock_edge.side() { drawn.w } else { ctx.h };
                        let step = dir as f32 * (length - 2.0 * inset + if inset > 0.0 { (4.0 * ctx.s).round() } else { 0.0 });
                        let go = || -> Result<()> {
                            fx.InsertScalar(&t, step)?;
                            let a = c.CreateScalarKeyFrameAnimation()?;
                            // From wherever the last one is: it carries on out as this comes in.
                            a.InsertExpressionKeyFrame(0.0, &HSTRING::from(format!("this.StartingValue + ({step})")))?;
                            ease(&a, 0.0)?;
                            a.SetDuration(ms(dur_ms))?;
                            fx.StartAnimation(&y, &a)
                        };
                        if go().is_ok() {
                            let after = |part: f32| now + std::time::Duration::from_millis((dur_ms as f32 * part) as u64);
                            slot.fx_until = Some(after(1.0));
                            // (With this curve it's then 0.15 of the way off.)
                            slot.follow_from = Some(after(0.45));
                        }
                    }
                    crate::widgets::slot::Change::Fade => {
                        let dur_ms = if resizing { 160 } else { 260 } * self.cfg.dock_ms() / 140;
                        let go = || -> Result<()> {
                            still(fx)?;
                            let a = c.CreateScalarKeyFrameAnimation()?;
                            a.InsertKeyFrame(0.0, 0.0)?;
                            ease(&a, 1.0)?;
                            a.SetDuration(ms(dur_ms))?;
                            fx.StartAnimation(&HSTRING::from("P"), &a)
                        };
                        if go().is_ok() {
                            slot.fx_until = Some(now + std::time::Duration::from_millis(dur_ms as u64));
                            slot.follow_from = None;
                        }
                    }
                    crate::widgets::slot::Change::Still => {
                        if !busy {
                            let _ = still(fx);
                            slot.follow_from = None;
                        }
                    }
                }
                slot.page = Some(drawn.page);
                slot.form = Some(drawn.form);
                slot.form_at = saved;
                slot.state.min = drawn.min;
                slot.state.max = drawn.max;
                slot.content_width = drawn.w;
                if slot.squeezed.is_none() {
                    slot.want = (drawn.w, saved);
                }
            }
        }
        if lay_ground(&c, slot, &ctx).is_err() {
            // (Tried again the next time it's drawn.)
            slot.ground_is = None;
            slot.shades = None;
        }
        // Pulling past a limit changes only the glass. Keep the existing
        // surface and its transition intact while the compositor resizes it.
        // The rail's content comes in rows. Only the content snaps during a drag.
        let extent = match self.strip.held {
            Some(Held::Resize { i: index, extent, .. }) if i == index && self.cfg.layout.dock_edge.side() => extent,
            _ => slot.content_width,
        };
        let glass_w = crate::widgets::slot::elastic_width(extent, slot.stretch);
        // Blocks with colours of their own stretch with their glass, and spring back with it: their
        // picture is made as wide as it (the shape it's cut to keeps its corners). Liquid glass's
        // fills are drawn past their ends instead.
        if !self.cfg.layout.dock_edge.side() && self.cfg.dock_look().is_some_and(|l| !crate::cards::win::chips::soft(l)) {
            let now = std::time::Instant::now();
            if slot.stretch != 0.0 {
                slot.sprung = Some(now + std::time::Duration::from_millis(2 * dur as u64));
            }
            let fill = slot.sprung.is_some_and(|until| until > now);
            for b in [&slot.brush, &slot.spare_brush] {
                let _ = b.SetStretch(if fill { CompositionStretch::Fill } else { CompositionStretch::None });
            }
        }
        let grew = slot.content_width > 0. && glass_w != slot.state.w;
        if grew {
            slot.state.redrawn(glass_w);
            if let Some(g) = self.visuals.g.as_ref() {
                let name = slot.width_name();
                if slot.gw.is_nan() {
                    snap(g, &name, &mut slot.gw, glass_w);
                } else {
                    glide_section(&c, g, &name, &mut slot.gw, glass_w, dur);
                }
            }
        }
        if slot.widget.id() != crate::widgets::WidgetId::Music {
            let _ = light_up(&c, slot, &ctx, dur);
        }
        slot.widget.sync(&ctx);
        // (What keeps gently moving is drawn in step with the screen too: see `on_flow_frame`.)
        if slot.widget.moving() || slot.fizzes() {
            self.strip.flow_frames.start(self.hwnd, WM_APP_WIDGET_FRAME);
        } else if slot.sways() && !self.strip.lively_on {
            self.strip.lively_on = true;
            unsafe { SetTimer(self.hwnd, TIMER_LIVELY, self.lively_ms(), None) };
        }
        grew
    }

    /// Nothing of the dock is on screen.
    fn away(&self) -> bool {
        self.visibility.hidden || self.visibility.stowed || !unsafe { IsWindowVisible(self.hwnd) }.as_bool()
    }

    /// What only sways gently (see `Widget::lively`) is drawn on a timer. What fizzes (see
    /// `Widget::quick`) goes on the frame clock, which this starts again once the dock is back.
    pub fn on_lively(&mut self) {
        self.strip.lively_on = false;
        if !self.strip.slots.iter().any(|w| w.sways()) {
            return;
        }
        if self.away() {
            self.look_again(AWAY_MS);
        } else if self.strip.slots.iter().any(|w| w.fizzes()) {
            self.strip.flow_frames.start(self.hwnd, WM_APP_WIDGET_FRAME);
        } else {
            // (Every firing ends a timer, so it's set again each time.)
            self.look_again(self.lively_ms());
            let mut grew = false;
            for i in 0..self.strip.slots.len() {
                let w = &self.strip.slots[i];
                if w.sway_due(LIVELY_MS) && !w.widget.moving() {
                    self.strip.slots[i].swayed = std::time::Instant::now();
                    self.strip.slots[i].drawn.clear();
                    grew |= self.redraw_widget(i);
                }
            }
            if grew {
                self.relayout_islands();
            }
        }
    }

    /// How long until the next picture of what gently moves.
    fn lively_ms(&self) -> u32 {
        self.strip.slots.iter().filter(|s| s.sways()).map(|s| s.widget.sway_pace(LIVELY_MS)).min().unwrap_or(LIVELY_MS)
    }

    pub(super) fn look_again(&mut self, ms: u32) {
        self.strip.lively_on = true;
        unsafe { SetTimer(self.hwnd, TIMER_LIVELY, ms, None) };
    }

    /// A frame of widgets' parts moving, or of bubbles fizzing (see `WM_APP_WIDGET_FRAME`).
    pub fn on_flow_frame(&mut self, generation: usize) {
        if !self.strip.flow_frames.arrived(self.hwnd, WM_APP_WIDGET_FRAME, generation) {
            return;
        }
        let quick = self.strip.slots.iter().any(|w| w.fizzes()) && !self.away();
        let due = quick && self.strip.lively_at.elapsed() >= LIVELY_GAP;
        if due {
            self.strip.lively_at = std::time::Instant::now();
        }
        let mut grew = false;
        for i in 0..self.strip.slots.len() {
            let w = &self.strip.slots[i];
            let sways = due && w.sway_due(LIVELY_MS);
            if w.widget.moving() || sways {
                if sways {
                    self.strip.slots[i].swayed = std::time::Instant::now();
                }
                self.strip.slots[i].drawn.clear();
                grew |= self.redraw_widget(i);
            }
        }
        if grew {
            self.relayout_islands();
        }
        if !quick && !self.strip.slots.iter().any(|w| w.widget.moving()) {
            self.strip.flow_frames.stop();
            if !self.strip.lively_on && self.strip.slots.iter().any(|w| w.sways()) {
                self.look_again(if self.away() { AWAY_MS } else { self.lively_ms() });
            }
        }
    }

    /// Makes the widgets on each side of the apps as wide as there's room for with the apps in the
    /// middle of the screen (see `widgets::share`). One being made wider goes before the others.
    pub(super) fn share_room(&mut self) {
        if self.visuals.live.is_some() || self.cfg.layout.dock_edge.side() || self.strip.slots.is_empty() {
            return;
        }
        let s = self.metrics().s;
        let held = match self.strip.held {
            Some(Held::Resize { i, .. }) => self.strip.slots.get(i).map(|w| w.widget.id()),
            _ => None,
        };
        let (room, gap) = self.rooms();
        for (strip, room) in [crate::widgets::Strip::Left, crate::widgets::Strip::Right].into_iter().zip(room) {
            // (Twice: with the room back, one may turn out wider than it was.)
            for _ in 0..2 {
                let (at, items): (Vec<usize>, Vec<_>) = self.strip.slots.iter().enumerate()
                    .filter(|(_, w)| w.strip == strip && w.content_width > 0.0 && self.strip.out != Some(w.n))
                    .map(|(i, w)| {
                        let id = w.widget.id();
                        let set = self.cfg.widgets.widget_widths.get(id.key()).map(|v| crate::widgets::px(*v, s));
                        let want = if w.squeezed.is_none() || set == w.want.1 { w.want.0 } else { set.unwrap_or(w.want.0).clamp(w.state.min, w.state.max.max(w.state.min)) };
                        (i, crate::widgets::StripItem { id, want, min: w.state.min.min(want) })
                    })
                    .unzip();
                // The one being resized is the last to give way; let go, it still is.
                let there: Vec<_> = items.iter().map(|i| i.id).collect();
                let first = held.or_else(|| crate::widgets::sized_last(&self.cfg.widgets.widget_priority, &there));
                let mut changed = false;
                for ((&i, item), w) in at.iter().zip(&items).zip(crate::widgets::share(&items, first, gap, room)) {
                    let squeezed = (w < item.want - 0.5).then(|| w.floor());
                    if self.strip.slots[i].squeezed != squeezed {
                        self.strip.slots[i].squeezed = squeezed;
                        self.redraw_widget(i);
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
    }

    /// Tells Settings how narrow and how wide each widget can be made here.
    fn publish_widths(&self) {
        if self.cfg.layout.dock_edge.side() || self.visuals.live.is_some() {
            return;
        }
        let s = self.metrics().s;
        for (i, w) in self.strip.slots.iter().enumerate().filter(|(_, w)| w.content_width > 0.0) {
            crate::widgets::set_width_range(w.widget.id().key(), w.state.min / s, w.state.max.min(self.widest(i)) / s);
        }
    }

    /// The room on each side of the apps. A side that's too full even with its widgets at their
    /// narrowest pushes the apps over, into the other side's.
    fn rooms(&self) -> ([f32; 2], f32) {
        let (room, gap) = self.widget_room();
        let over = |strip, room: f32| (self.strip.slots.iter().filter(|w| w.strip == strip && w.content_width > 0.0).map(|w| w.state.min + gap).sum::<f32>() - room).max(0.0);
        let (l, r) = (over(crate::widgets::Strip::Left, room[0]), over(crate::widgets::Strip::Right, room[1]));
        ([room[0] - r, room[1] - l], gap)
    }

    /// How wide widget `i` can be made: the others on its side give way down to their narrowest,
    /// and the apps stay where they are.
    fn widest(&self, i: usize) -> f32 {
        let w = &self.strip.slots[i];
        if self.cfg.layout.dock_edge.side() {
            return w.state.max;
        }
        let (room, gap) = self.rooms();
        let others: f32 = self.strip.slots.iter().enumerate()
            .filter(|(k, o)| *k != i && o.strip == w.strip && o.content_width > 0.0)
            .map(|(_, o)| o.state.min + gap)
            .sum();
        (room[(w.strip == crate::widgets::Strip::Right) as usize] - others - gap).floor().max(w.state.min)
    }

    /// An island came, went or changed width: lay the dock out again around it.
    pub(super) fn relayout_islands(&mut self) {
        self.fit_rail();
        self.rest = self.compute(None);
        self.publish_icon_spots();
        self.schedule_desktop_icons();
        let mouse = self.pointer.hovering.then_some(self.pointer.mouse.0);
        self.apply(mouse);
        if !self.pointer.hovering {
            self.set_rest_region();
        } else {
            self.set_hover_region();
        }
        self.sharpen_status();
        self.publish_widths();
    }

    /// The widget and part under (x, y), dock-window pixels.
    pub(super) fn widget_at(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        let m = self.metrics();
        if y < m.win_h - m.plate_h || y > m.win_h {
            return None;
        }
        self.strip.slots.iter().enumerate().find_map(|(i, w)| {
            let left = *self.layout.widget_left.get(i)?;
            (!left.is_nan() && x >= left && x < left + w.state.w).then(|| {
                let s = widget_scale(&self.cfg, &m);
                let v = y - (m.win_h - m.plate_h);
                if let Some(part) = w.widget.part_at(x - left, v) {
                    return (i, part);
                }
                let zone = w.zone_at(x - left).filter(|&z| w.widget.accepts_point(z, v, m.plate_h, s));
                // (With liquid glass a widget has no dead spots beside its buttons.)
                let zone = zone.or((self.sizes() && w.widget.id() == crate::widgets::WidgetId::Music).then_some(0));
                (i, zone)
            })
        })
    }

    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        let under = if self.pointer.hovering { self.widget_at(x, y) } else { None };
        let mut grew = false;
        for i in 0..self.strip.slots.len() {
            let zone = under.filter(|u| u.0 == i).and_then(|u| u.1);
            let w = &mut self.strip.slots[i];
            w.widget.hovered(under.is_some_and(|u| u.0 == i));
            if w.hover != zone {
                w.hover = zone;
                if w.pressed != zone {
                    w.pressed = None;
                }
                grew |= self.redraw_widget(i);
            }
        }
        if grew {
            self.relayout_islands();
        }
    }

    /// Left button pressed on a widget: by its outer edge, resize it; on a slider, let the
    /// widget take the drag; anywhere else, show the part pressed (a click, or a move once the
    /// mouse goes 6 px). False if not on one.
    pub(super) fn widget_press(&mut self, x: f32, y: f32) -> bool {
        // The grip extends past the pill. Use exactly the same hit test as the cursor.
        let grip = self.on_grip(x,y);
        let Some((i, zone)) = grip.map(|(i,_)|(i,None)).or_else(||self.widget_at(x, y)) else { return false };
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let s = widget_ctx(&self.gfx, &self.cfg, &m, &c, crate::widgets::WidgetId::Music, None, None, None).s;
        let left = self.layout.widget_left[i];
        unsafe {
            SetCapture(self.hwnd);
        }
        if let Some((g, left_edge)) = grip {
            if g == i {
                self.strip.held = Some(Held::Resize { i, x0: x * self.rail_scale,
                    w0: self.strip.slots[i].content_width, left: left_edge, scale: self.rail_scale,
                    extent: self.strip.slots[i].content_width,
                    anchor: (left + if left_edge { self.strip.slots[i].state.w } else { 0. }) * self.rail_scale });
                crate::widgets::set_resize_held(true);
                // The hover highlight goes at once.
                if self.redraw_widget(i) {
                    self.relayout_islands();
                }
                if let Some(l) = &self.tooltip.label {
                    let _ = l.SetOpacity(0.0);
                }
                return true;
            }
        }
        if self.strip.slots[i].widget.on_press(x - left, y - (m.win_h - m.plate_h), s) {
            self.strip.held = Some(Held::Slider(i));
            self.redraw_widget(i);
            return true;
        }
        self.strip.held = Some(Held::Press { i, x0: x, dx: x - left });
        self.strip.slots[i].pressed = zone;
        self.knock(i, 0.0, -3.0 * m.s);
        if self.redraw_widget(i) {
            self.relayout_islands();
        }
        true
    }

    /// The widget whose outer edge is under (x, y), give or take 6 px, and whether that's its left
    /// edge: dragging it makes the widget wider or narrower.
    pub(super) fn on_grip(&self, x: f32, y: f32) -> Option<(usize, bool)> {
        let m = self.metrics();
        if self.visibility.tucked || y < m.win_h - m.plate_h || y > m.win_h {
            return None;
        }
        let reach = 6.0 * m.s;
        if self.cfg.layout.dock_edge.side() {
            // Inside the tile wins in narrow gaps where two grips overlap.
            return self.strip.slots.iter().enumerate().filter_map(|(i, w)| {
                let start = *self.layout.widget_left.get(i)?;
                let end = start + w.state.w;
                if !start.is_finite() || w.state.max <= w.state.min { return None; }
                let leading = x < (start + end) * 0.5;
                let distance = (x - if leading { start } else { end }).abs();
                (distance <= reach).then_some((i, leading, distance + if x < start || x >= end { reach } else { 0. }))
            }).min_by(|a,b| a.2.total_cmp(&b.2)).map(|(i, leading, _)| (i, leading));
        }
        self.strip.slots.iter().enumerate().find_map(|(i, w)| {
            let left = *self.layout.widget_left.get(i)?;
            if left.is_nan() || w.state.max <= w.state.min {
                return None;
            }
            // Only its outer edge (away from the apps): the edge you hold follows the mouse. Its
            // inner edge stays by the apps, so pulling it would move the other side instead.
            let outer_left = w.strip == crate::widgets::Strip::Left;
            if outer_left && (x - left).abs() <= reach {
                Some((i, true))
            } else if !outer_left && (x - (left + w.state.w)).abs() <= reach {
                Some((i, false))
            } else {
                None
            }
        })
    }

    /// The mouse moved with a widget held. True while the widget has the mouse (moving,
    /// resizing, or its slider).
    pub(super) fn widget_drag_move(&mut self, x: f32, y: f32) -> bool {
        let m = self.metrics();
        match self.strip.held.clone() {
            None => {
                VERTICAL_GRIP.with(|g| g.set(self.cfg.layout.dock_edge.side()));
                GRIP.with(|g| g.set(self.on_grip(x, y).is_some()));
                false
            }
            Some(Held::Slider(i)) => {
                // Kept up to date: if the drag loses the mouse, it ends here.
                self.pointer.mouse = (x, y);
                let left = self.layout.widget_left.get(i).copied().unwrap_or(0.0);
                if let Some(w) = self.strip.slots.get_mut(i) {
                    w.widget.on_drag(x - left, y - (m.win_h - m.plate_h));
                    self.redraw_widget(i);
                }
                true
            }
            Some(Held::Press { i, x0, dx }) => {
                if (x - x0).abs() < 6.0 * m.s || i >= self.strip.slots.len() {
                    return false;
                }
                // Picked up: it lifts and follows the mouse.
                let before: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
                self.strip.slots[i].pressed = None;
                self.strip.slots[i].hover = None;
                self.redraw_widget(i);
                self.lift_widget(i, true);
                if let Some(l) = &self.tooltip.label {
                    let _ = l.SetOpacity(0.0);
                }
                self.strip.held = Some(Held::Move { n: self.strip.slots[i].n, dx, left: x - dx, before });
                self.set_hover_region();
                self.widget_move_to(x);
                true
            }
            Some(Held::Move { .. }) => {
                if unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } as u16 & 0x8000 != 0 {
                    self.cancel_widget_move();
                    return true;
                }
                // Pulled well away from the dock, it's a card to be let go on the desktop, and
                // its place closes; back near, it's the dock's again. (The line it comes back
                // over is a little lower than the one it left over, so it can't flicker.)
                let Some(Held::Move { n, .. }) = self.strip.held else { return true };
                let Some(id) = self.strip.slots.iter().find(|w| w.n == n).map(|w| w.widget.id()) else { return true };
                let line = m.win_h - (if self.strip.out.is_some() { 1.75 } else { 2.0 }) * m.plate_h;
                let out = y < line && crate::widgets::center_kind(id).is_some();
                if out != self.strip.out.is_some() {
                    self.strip.out = out.then_some(n);
                    self.relayout_islands();
                }
                if out {
                    crate::calendar::desktop::carry(id);
                } else {
                    crate::calendar::desktop::uncarry();
                    self.widget_move_to(x);
                }
                true
            }
            Some(Held::Resize { i, x0, w0, left, scale, .. }) => {
                GRIP.with(|g| g.set(true));
                let Some(w) = self.strip.slots.get(i) else { return true };
                // Keep the starting scale when growing a crowded dock changes its fit.
                let delta = (x * self.rail_scale - x0) / scale;
                let widest = self.widest(i);
                let was = w.content_width;
                let width = crate::widgets::slot::resize_width(w0, delta, left, w.state.min, w.state.max.min(widest));
                // Temporary overshoot never becomes a saved size.
                let give = crate::widgets::slot::stretch(w0, delta, left, w.state.min, w.state.max, 10.0 * m.s).min((widest - width).max(0.0));
                let key = w.widget.id().key().to_string();
                if self.cfg.layout.dock_edge.side() {
                    if let Some(Held::Resize { extent, .. }) = &mut self.strip.held { *extent = width; }
                    self.cfg.widgets.side_widget_forms.insert(key, crate::widgets::slot::side_form(width, w.state.min, w.state.max));
                } else {
                    self.cfg.widgets.widget_widths.insert(key, width / m.s);
                }
                self.strip.slots[i].stretch = give;
                self.strip.slots[i].squeezed = None;
                self.knock(i, (width - was) * if left { -0.5 } else { 0.5 }, 0.0);
                if self.redraw_widget(i) {
                    self.relayout_islands();
                }
                true
            }
        }
    }

    /// Widget `i` was moved: what's loose in it swings (not with animations off).
    pub(super) fn knock(&mut self, i: usize, dx: f32, dy: f32) {
        if self.cfg.dock_ms() == 0 || crate::motion::reduced() {
            return;
        }
        let s = self.metrics().s;
        if let Some(w) = self.strip.slots.get_mut(i) {
            w.widget.knock(dx / s, dy / s);
        }
    }

    /// The widget being moved goes with the mouse; the others make room where it would land.
    fn widget_move_to(&mut self, x: f32) {
        let Some(Held::Move { n, dx, before, .. }) = self.strip.held.clone() else { return };
        let left = x - dx;
        let Some(Held::Move { left: was, .. }) = self.strip.held.replace(Held::Move { n, dx, left, before }) else { return };
        let Some(i) = self.strip.slots.iter().position(|w| w.n == n) else { return };
        self.knock(i, left - was, 0.0);
        self.redraw_widget(i);
        let centres = |strip: crate::widgets::Strip| -> Vec<f32> {
            self.strip.slots
                .iter()
                .enumerate()
                .filter(|(k, w)| *k != i && w.strip == strip)
                .filter_map(|(k, w)| self.layout.widget_left.get(k).filter(|l| !l.is_nan()).map(|l| l + w.state.w / 2.0))
                .collect()
        };
        let (strip, at) = crate::widgets::slot::drop_target(
            &centres(crate::widgets::Strip::Left),
            &centres(crate::widgets::Strip::Right),
            self.rest.left,
            self.rest.right,
            left + self.strip.slots[i].state.w / 2.0,
        );
        // Where it would go in the whole list: after the `at`th of its new side.
        let slot = self.strip.slots.remove(i);
        let same: Vec<usize> = (0..self.strip.slots.len()).filter(|&k| self.strip.slots[k].strip == strip).collect();
        let to = match same.get(at) {
            Some(&k) => k,
            None => same.last().map_or(self.strip.slots.len(), |&k| k + 1),
        };
        let moved = to != i || slot.strip != strip;
        self.strip.slots.insert(to, slot);
        self.strip.slots[to].strip = strip;
        if moved {
            self.relayout_islands();
        } else {
            self.pin_moving();
        }
    }

    /// A card from the desktop or the panel is over the dock: it's one of the dock's widgets
    /// while it is (`what`: the widget, and whether it left or was let go here), and the card
    /// (`card`) is hidden.
    pub fn visit(&mut self, what: usize, card: isize) {
        use crate::calendar::desktop::{VISIT_KEEP, VISIT_LEAVE};
        let card_window = HWND(card as *mut _);
        let Some(&id) = crate::widgets::WidgetId::ALL.get(what & 0xff) else { return };
        if what & (VISIT_LEAVE | VISIT_KEEP) != 0 {
            let Some((n, hidden)) = self.strip.visitor.take() else { return };
            self.strip.held = None;
            if what & VISIT_KEEP != 0 {
                if let Some(i) = self.strip.slots.iter().position(|w| w.n == n) {
                    self.lift_widget(i, false);
                }
                let order: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
                let entries = crate::widgets::merge_order(&self.cfg.widgets.widget_order, &order);
                self.edit_config(|c| c.widgets.widget_order = entries);
            } else {
                if let Some(i) = self.strip.slots.iter().position(|w| w.n == n) {
                    let slot = self.strip.slots.remove(i);
                    self.drop_slot(&slot);
                }
                unsafe {
                    let _ = ShowWindow(HWND(hidden as *mut _), SW_SHOWNA);
                }
            }
            self.widget_landing();
            self.relayout_islands();
            crate::calendar::desktop::dock_resized();
            return;
        }
        let (mut at, mut window) = (POINT::default(), RECT::default());
        if unsafe { GetCursorPos(&mut at) }.is_err() || unsafe { GetWindowRect(self.hwnd, &mut window) }.is_err() {
            return;
        }
        let x = crate::gfx::local_x(self.hwnd, &window, at.x) as f32;
        if self.strip.visitor.is_none() {
            if self.strip.held.is_some() || self.visuals.live.is_some() || self.cfg.layout.dock_edge.side() || self.away() || self.strip.slots.iter().any(|w| w.widget.id() == id) {
                return;
            }
            let Some(kind) = crate::widgets::center_kind(id) else { return };
            let mut there = self.cfg.clone();
            crate::widgets::put(&mut there, kind, Some(crate::widgets::Place::Dock), None);
            let Some(mut widget) = crate::widgets::make(id) else { return };
            if !widget.update(&there.widgets) {
                return;
            }
            let before: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
            let strip = if x < self.win_w / 2.0 { crate::widgets::Strip::Left } else { crate::widgets::Strip::Right };
            // (At once: the card goes as it comes, and a fade would leave neither on show.)
            let Ok(slot) = self.make_slot(widget, strip, false) else { return };
            let (n, dx) = (slot.n, slot.state.w / 2.0);
            self.strip.slots.push(slot);
            self.strip.held = Some(Held::Move { n, dx, left: x - dx, before });
            self.strip.visitor = Some((n, card));
            let last = self.strip.slots.len() - 1;
            self.redraw_widget(last);
            self.lift_widget(last, true);
            self.set_hover_region();
            self.relayout_islands();
            self.widget_move_to(x);
            // (No room for it here: the card stays.)
            let placed = self.strip.slots.iter().position(|w| w.n == n).is_some_and(|i| self.rest.widget_left.get(i).is_some_and(|l| !l.is_nan()));
            if !placed {
                self.visit(VISIT_LEAVE, 0);
                return;
            }
            // (Without a change of the window in front: a card whose menu was used is that window,
            // and hiding it the plain way hands the front to another, which ends the drag.)
            unsafe {
                let _ = SetWindowPos(card_window, None, 0, 0, 0, 0, SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            crate::calendar::desktop::dock_resized();
            return;
        }
        if let Some(Held::Move { n, .. }) = self.strip.held
            && let Some(w) = self.strip.slots.iter().find(|w| w.n == n)
        {
            let dx = w.state.w / 2.0;
            if let Some(Held::Move { dx: was, .. }) = &mut self.strip.held {
                *was = dx;
            }
        }
        self.widget_move_to(x);
    }

    /// Keeps the widget being moved under the mouse (the layout would put it in its place).
    pub(super) fn pin_moving(&mut self) {
        let Some(Held::Move { n, left, .. }) = self.strip.held else { return };
        if self.strip.out == Some(n) {
            return;
        }
        let Some(g) = self.visuals.g.clone() else { return };
        if let Some(w) = self.strip.slots.iter_mut().find(|w| w.n == n) {
            let _ = w.island.SetIsVisible(self.cfg.layout.pill_spacing != 0.0);
            for v in w.content() {
                let _ = v.SetIsVisible(true);
            }
            snap(&g, &w.left_name(), &mut w.rest_l, left.round());
            set(&g, &w.mag_name(), 0.0);
        }
    }

    /// See `widget_wide_until`.
    pub(super) fn widget_wide(&self) -> bool {
        matches!(self.strip.held, Some(Held::Move { .. })) || self.strip.wide_until.is_some_and(|t| std::time::Instant::now() < t)
    }

    /// A widget was let go: it may still be gliding in from past the dock's ends. The window stays
    /// wide until it's there, then fits the dock again.
    fn widget_landing(&mut self) {
        let (_, total) = dock_spring();
        let wait = (total * self.cfg.dock_ms() as f32 / 140.0).round() as u64 + 60;
        self.strip.wide_until = Some(std::time::Instant::now() + std::time::Duration::from_millis(wait));
        unsafe {
            SetTimer(self.hwnd, TIMER_REGION, wait as u32 + 20, None);
        }
    }

    /// Lifts a widget a little (picked up) or puts it back down.
    fn lift_widget(&mut self, i: usize, up: bool) {
        let m = self.metrics();
        let Some(w) = self.strip.slots.get(i) else { return };
        let k = if up { 1.06 } else { 1.0 };
        let centre = v3(w.state.w / 2.0, m.plate_h / 2.0, 0.0);
        let c = self.gfx.compositor.clone();
        // Picked up: it goes above the other widgets, so it passes over them, not under.
        if up {
            if let (Some(label), Ok(kids)) = (&self.tooltip.label, self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()) {
                for v in w.island.cast::<Visual>().into_iter().chain(w.content()) {
                    let _ = kids.Remove(&v);
                    let _ = kids.InsertBelow(&v, label);
                }
            }
        }
        // It grows a little as it lifts and settles back as it's put down, on the dock's spring.
        let (frames, total) = dock_spring();
        let dur = (total * self.cfg.dock_ms() as f32 / 140.0).round().max(1.0) as u32;
        for v in w.island.cast::<Visual>().into_iter().chain(w.content()) {
            let _ = v.SetCenterPoint(centre);
            let run = || -> Result<()> {
                if self.cfg.dock_ms() == 0 || crate::motion::reduced() {
                    return Err(Error::from(E_FAIL));
                }
                let linear = c.CreateLinearEasingFunction()?;
                let a = c.CreateVector3KeyFrameAnimation()?;
                for &(t, x) in frames.iter().skip(1) {
                    a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(format!("this.StartingValue + (Vector3({k}, {k}, 1) - this.StartingValue) * {x:.5}")), &linear)?;
                }
                a.SetDuration(ms(dur))?;
                v.StartAnimation(&HSTRING::from("Scale"), &a)
            };
            if run().is_err() {
                let _ = v.SetScale(v3(k, k, 1.0));
            }
        }
    }

    /// Puts the widgets back as they were before the move began.
    fn cancel_widget_move(&mut self) {
        crate::calendar::desktop::uncarry();
        self.strip.out = None;
        let Some(Held::Move { n, before, .. }) = self.strip.held.take() else { return };
        unsafe {
            let _ = ReleaseCapture();
        }
        self.reorder_widgets(&before);
        if let Some(i) = self.strip.slots.iter().position(|w| w.n == n) {
            self.lift_widget(i, false);
        }
        self.widget_landing();
        self.relayout_islands();
        self.widgets_changed();
    }

    fn reorder_widgets(&mut self, order: &[(crate::widgets::Strip, crate::widgets::WidgetId)]) {
        let mut old = std::mem::take(&mut self.strip.slots);
        for (strip, id) in order {
            if let Some(k) = old.iter().position(|w| w.widget.id() == *id) {
                let mut w = old.remove(k);
                w.strip = *strip;
                self.strip.slots.push(w);
            }
        }
        self.strip.slots.extend(old);
    }

    /// Left button released: a move or a resize ends (and is saved); a click if it's still on
    /// the part it was pressed on.
    pub(super) fn widget_release(&mut self, x: f32, y: f32) -> bool {
        let Some(held) = self.strip.held.take() else { return false };
        crate::widgets::set_resize_held(false);
        unsafe {
            let _ = ReleaseCapture();
        }
        match held {
            Held::Slider(i) => {
                let m = self.metrics();
                let left = self.layout.widget_left.get(i).copied().unwrap_or(0.0);
                if let Some(w) = self.strip.slots.get_mut(i) {
                    w.widget.on_release(x - left, y - (m.win_h - m.plate_h));
                    self.redraw_widget(i);
                }
            }
            Held::Move { n, before, .. } => {
                let m = self.metrics();
                // Let go well away from the dock: it goes where it's let go (the desktop, or the
                // notification center).
                let away = self.strip.out.is_some() || y < m.win_h - 2.0 * m.plate_h;
                let mut gone = false;
                if away && let Some(w) = self.strip.slots.iter().find(|w| w.n == n) {
                    gone = crate::calendar::desktop::drop_widget(w.widget.id());
                }
                if away || x < 0.0 || x > self.win_w {
                    self.strip.held = Some(Held::Move { n, dx: 0.0, left: 0.0, before });
                    self.cancel_widget_move();
                    // Going elsewhere, it doesn't come back for a moment first.
                    if gone {
                        self.strip.out = Some(n);
                        self.relayout_islands();
                    }
                    return true;
                }
                if let Some(i) = self.strip.slots.iter().position(|w| w.n == n) {
                    self.lift_widget(i, false);
                }
                self.widget_landing();
                let order: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
                if order != before {
                    // Widgets switched off keep their places for when they come back.
                    let entries = crate::widgets::merge_order(&self.cfg.widgets.widget_order, &order);
                    self.edit_config(|c| c.widgets.widget_order = entries);
                }
                self.relayout_islands();
                self.widgets_changed();
            }
            Held::Resize { i, w0, .. } => {
                GRIP.with(|g| g.set(false));
                // Let go: any stretch springs back.
                if let Some(w) = self.strip.slots.get_mut(i) {
                    w.stretch = 0.0;
                    if !self.cfg.layout.dock_edge.side() && let Some(form) = w.form {
                        self.cfg.widgets.widget_forms.insert(w.widget.id().key().into(), form);
                    }
                    // (Before it's laid out again, or those that gave way would take the room back.)
                    if !self.cfg.layout.dock_edge.side() && (w.content_width - w0).abs() > 0.5 {
                        crate::widgets::size_first(&mut self.cfg.widgets.widget_priority, w.widget.id().key());
                    }
                }
                if self.redraw_widget(i) || self.cfg.layout.dock_edge.side() {
                    self.relayout_islands();
                }
                if let Some(w) = self.strip.slots.get(i) {
                    // (Those that made room for it aren't saved narrower: they give way again, and
                    // grow back if it's made smaller or there's more room.)
                    let key = w.widget.id().key().to_string();
                    let width = self.cfg.widgets.widget_widths.get(&key).copied();
                    let priority = self.cfg.widgets.widget_priority.clone();
                    let form = w.form;
                    self.edit_config(|c| {
                        if c.layout.dock_edge.side() {
                            if let Some(f) = form { c.widgets.side_widget_forms.insert(key, f); }
                        } else if let Some(v) = width {
                            if let Some(f) = form { c.widgets.widget_forms.insert(key.clone(), f); }
                            c.widgets.widget_widths.insert(key, v);
                            c.widgets.widget_priority = priority;
                        }
                    });
                }
                self.widgets_changed();
            }
            Held::Press { i, .. } => {
                if i >= self.strip.slots.len() {
                    return true;
                }
                let pressed = self.strip.slots[i].pressed.take();
                if self.redraw_widget(i) {
                    self.relayout_islands();
                }
                if let Some(zone) = pressed.filter(|&z| self.widget_at(x, y) == Some((i, Some(z)))) {
                    self.use_widget(i, zone);
                }
            }
        }
        true
    }

    /// What a click on part `zone` of widget `i` does: its panel, its list, or its own action.
    pub(super) fn use_widget(&mut self, i: usize, zone: usize) {
        if self.open_panel(i, zone) {
            return;
        }
        match self.strip.slots[i].widget.list(false) {
            // A small list over the widget (several downloads, say): open the one picked.
            Some(mut entries) => {
                self.colour_panel(i, &mut entries);
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                let centre = crate::gfx::screen_x(self.hwnd, &wr, (self.layout.widget_left[i] + self.strip.slots[i].state.w / 2.0) as i32);
                // Kept up to date while open.
                LIST_WIDGET.with(|l| l.set(Some(i)));
                unsafe {
                    SetTimer(self.hwnd, TIMER_LIST, 1000, None);
                }
                self.lift_from_widget(i, centre);
                let picked = self.run_menu(entries, Some(centre), None);
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_LIST);
                }
                LIST_WIDGET.with(|l| l.set(None));
                if let Some(id) = picked {
                    if let Some(w) = self.strip.slots.get_mut(i) {
                        w.widget.picked(id);
                    }
                }
            }
            None => self.click_widget(i, zone),
        }
    }

    /// Does what a click on widget `i` does: opens its app or page.
    fn click_widget(&mut self, i: usize, zone: usize) {
        let Some(slot) = self.strip.slots.get_mut(i) else { return };
        // Use the same published dock icon as the minimize hook,
        // including when this widget is on another monitor.
        if zone == 0 && slot.widget.id() == crate::widgets::WidgetId::Music
            && let Some(hwnd) = crate::media::current().and_then(|n| crate::apps::player_window(&n.app))
            && unsafe { IsIconic(hwnd).as_bool() }
            && let Some((origin, dock)) = restore_spot(hwnd)
            && crate::minanim::restore(&self.gfx.engine(), hwnd, origin, dock) {
            return;
        }
        slot.widget.click(zone);
    }

    /// What widget `i`'s panel shows now. None: it has none (see `Panel::new`).
    pub(super) fn panel_entries(&self, i: usize) -> Option<Vec<crate::menu::Entry>> {
        let widget = self.strip.slots.get(i)?.widget.as_ref();
        let Some(look) = self.cfg.widget_look() else {
            let mut entries = crate::topbar::details(widget);
            self.colour_panel(i, &mut entries);
            return Some(entries);
        };
        let picked = PANEL_PICK.get().unwrap_or(0);
        crate::cards::win::Panel::new(look, widget, picked).map(crate::menu::Entry::panel)
    }

    /// With widgets in colour, the panel widget `i` opens stands on the widget's own colour too:
    /// a song's, the sky, or the plain dark (or light) one.
    fn colour_panel(&self, i: usize, entries: &mut [crate::menu::Entry]) {
        use crate::cards::win::{chips, darker};
        use crate::config::WidgetStyle::Soft;
        use crate::cards::{Card, sky};
        if self.cfg.dock_look() != Some(Soft) || self.cfg.layout.dock_edge.side() {
            return;
        }
        let Some(slot) = self.strip.slots.get(i) else { return };
        let sky_there = entries.iter_mut().find_map(|e| match e {
            crate::menu::Entry::Card { card: Card::Weather(w), .. } => {
                w.bare = true;
                Some((w.code, w.day))
            }
            _ => None,
        });
        crate::menu::stand_on(if let Some((a, b)) = slot.song {
            crate::gfx::Ground { top: colour(a, 1.0), foot: colour(b, 1.0), across: true, deep: true }
        } else if let Some((code, day)) = sky_there {
            let (top, foot) = sky(code, day);
            crate::gfx::Ground { top: colour(darker(top, 0.88), 1.0), foot: colour(darker(foot, if day { 0.70 } else { 1.0 }), 1.0), across: false, deep: true }
        } else {
            let Some((c, a)) = chips::base(Soft, !crate::settings::theme().0) else { return };
            crate::gfx::Ground { top: colour(c, a), foot: colour(c, a), across: false, deep: false }
        });
    }

    /// The next menu rises from the dock's top edge, as wide as widget `i` (its middle at `centre`
    /// on screen). At the side of the screen it opens beside the dock, as ever.
    fn lift_from_widget(&self, i: usize, centre: i32) {
        if self.cfg.layout.dock_edge.side() {
            return;
        }
        let half = (self.strip.slots[i].state.w / 2.0) as i32;
        crate::menu::grow_from(crate::menu::top_line(centre - half, centre + half, self.glass_rect().top, self.metrics().s));
    }

    /// Opens widget `i`'s panel over it, in the chosen style. False: there's none to open (a widget still to be set up, or a button on it was clicked).
    fn open_panel(&mut self, i: usize, zone: usize) -> bool {
        use crate::widgets::{OPEN, WidgetId};
        let Some(slot) = self.strip.slots.get(i) else { return false };
        let id = slot.widget.id();
        if slot.widget.brief().setup || (id == WidgetId::Music && zone != 0) {
            return false;
        }
        PANEL_PICK.set(Some(slot.widget.item(zone)));
        let Some(entries) = self.panel_entries(i) else {
            PANEL_PICK.set(None);
            return false;
        };
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let centre = crate::gfx::screen_x(self.hwnd, &wr, (self.layout.widget_left[i] + self.strip.slots[i].state.w / 2.0) as i32);
        self.lift_from_widget(i, centre);
        LIST_WIDGET.with(|l| l.set(Some(i)));
        unsafe {
            SetTimer(self.hwnd, TIMER_LIST, 1000, None);
        }
        let picked = self.run_menu(entries, Some(centre), Some(Dock::panel_pressed));
        crate::cards::pick_weather(0);
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_LIST);
        }
        LIST_WIDGET.with(|l| l.set(None));
        PANEL_PICK.set(None);
        if matches!(picked, Some(crate::cards::win::SETTINGS | crate::topbar::WIDGET_SETTINGS)) {
            crate::settings::open_widget(&self.gfx.engine(), id);
            return true;
        }
        // (The widgets may have changed places meanwhile, or this one is gone.)
        let Some(i) = self.strip.slots.iter().position(|s| s.widget.id() == id) else { return true };
        match picked {
            Some(OPEN) => self.click_widget(i, 0),
            Some(k) => self.strip.slots[i].widget.picked(k),
            None => {}
        }
        true
    }

    /// Something in an open panel that keeps it open: play and skip, or another stock.
    fn panel_pressed(&mut self, id: usize) -> Option<Vec<crate::menu::Entry>> {
        use crate::cards::win::{PICK, PICKS, play_part};
        let i = LIST_WIDGET.with(|l| l.get())?;
        let part = play_part(id).or_else(|| crate::topbar::play_part(id).filter(|_| self.cfg.widget_look().is_none()));
        if let Some(part) = part {
            self.strip.slots.get_mut(i)?.widget.click(part);
        } else if (PICK..PICK + PICKS).contains(&id) {
            if self.strip.slots.get(i).is_some_and(|s| s.widget.id() == crate::widgets::WidgetId::Weather) {
                crate::cards::pick_weather(id - PICK);
                PANEL_PICK.set(Some(0));
            } else {
                PANEL_PICK.set(Some(id - PICK));
            }
        } else {
            return None;
        }
        self.panel_entries(i)
    }

    /// The mouse was taken away (another window, a menu): a move is undone, a resize kept.
    pub(super) fn widget_lost_mouse(&mut self) {
        match self.strip.held {
            Some(Held::Move { .. }) => self.cancel_widget_move(),
            // A slider drag ends where the mouse last was, like letting go.
            Some(Held::Resize { .. } | Held::Slider(_)) => {
                let (x, y) = self.pointer.mouse;
                self.widget_release(x, y);
            }
            // A press that lost the mouse is no click (and mustn't turn into a move later).
            Some(Held::Press { i, .. }) => {
                self.strip.held = None;
                if i < self.strip.slots.len() {
                    self.strip.slots[i].pressed = None;
                    self.redraw_widget(i);
                }
            }
            None => {}
        }
    }

    /// Right-click on a widget: its menu. True if there was one under the mouse.
    pub(super) fn widget_menu(&mut self, x: f32, y: f32) -> bool {
        let Some((i, _)) = self.widget_at(x, y) else { return false };
        let id = self.strip.slots[i].widget.id();
        let left = self.layout.widget_left[i];
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let centre = crate::gfx::screen_x(self.hwnd, &wr, (left + self.strip.slots[i].state.w / 2.0) as i32);
        let entries = self.widget_menu_entries(id);
        let strip = self.strip.slots[i].strip;
        MENU_WIDGET.with(|m| m.set(Some(id)));
        self.lift_from_widget(i, centre);
        let picked = self.run_menu(entries, Some(centre), Some(Dock::widget_option_picked));
        MENU_WIDGET.with(|m| m.set(None));
        match picked {
            Some(1) => crate::settings::open_widget(&self.gfx.engine(), id),
            Some(2) => {
                if self.edit_config(|c| crate::widgets::set_enabled(c, id, false)) {
                    self.widgets_changed();
                }
            }
            Some(3) => {
                if self.edit_config(|c| crate::widgets::move_widget(c, id, true)) {
                    self.widgets_changed();
                }
            }
            Some(4) => crate::calendar::desktop::send(id),
            Some(k @ 100..300) => {
                // Ids are 100 + its place in WidgetId::ALL, so a menu refreshed meanwhile still means it.
                let Some(&new) = crate::widgets::WidgetId::ALL.get(k - 100) else { return true };
                if crate::widgets::enabled(&self.cfg, new) {
                    return true;
                }
                let is = |e: &String, w: crate::widgets::WidgetId| e.split_once(':').map_or(e.as_str(), |p| p.1).trim().eq_ignore_ascii_case(w.key());
                let showing: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
                if self.edit_config(|c| {
                    // Switched on elsewhere since the menu opened (the file as it is now): left
                    // where it was put.
                    if crate::widgets::enabled(c, new) || crate::widgets::elsewhere(c, new) {
                        return;
                    }
                    // A widget showing with no saved place (switched on in Settings) gets one,
                    // so "after the one clicked" means where it really is. Places already
                    // saved are kept as the file has them (they may be newer than the dock).
                    if showing.iter().any(|(_, w)| !c.widgets.widget_order.iter().any(|e| is(e, *w))) {
                        let name = |e: &String| e.split_once(':').map_or(e.as_str(), |p| p.1).trim().to_ascii_lowercase();
                        let saved: Vec<String> = c.widgets.widget_order.iter().map(name).collect();
                        let merged = crate::widgets::merge_order(&c.widgets.widget_order, &showing);
                        c.widgets.widget_order.extend(merged.into_iter().filter(|e| !saved.contains(&name(e))));
                    }
                    crate::widgets::set_enabled(c, new, true);
                    c.widgets.widget_order.retain(|e| !is(e, new));
                    // It goes right after the widget clicked, on that widget's side in the file.
                    let at = c.widgets.widget_order.iter().position(|e| is(e, id));
                    let side = match at.and_then(|p| c.widgets.widget_order[p].split_once(':')) {
                        Some((s, _)) if s.trim().eq_ignore_ascii_case("right") => "right",
                        Some(_) => "left",
                        None if strip == crate::widgets::Strip::Right => "right",
                        None => "left",
                    };
                    let at = at.map_or(c.widgets.widget_order.len(), |p| p + 1);
                    c.widgets.widget_order.insert(at, format!("{side}:{}", new.key()));
                }) {
                    self.widgets_changed();
                }
            }
            _ => {}
        }
        true
    }

    /// A right-click offers a widget's three sizes (liquid glass's widgets; dragging its edge works too).
    pub(super) fn sizes(&self) -> bool {
        self.cfg.widget_look().is_none() && !self.cfg.layout.dock_edge.side()
    }

    /// How wide (pixels) each of the three is.
    pub(super) fn sizes_of(&self, slot: &crate::widgets::slot::WidgetSlot) -> [f32; 3] {
        let s = widget_scale(&self.cfg, &self.metrics());
        crate::cards::win::chips::three_sizes(slot.widget.id()).map(|w| (w * s).round().clamp(slot.state.min, slot.state.max.max(slot.state.min)))
    }

    /// Widgets that are off (the menu's "Add widget" list; each id is 100 + its place in
    /// `WidgetId::ALL`).
    fn widgets_off(&self) -> Vec<crate::widgets::WidgetId> {
        crate::widgets::WidgetId::ALL.into_iter().filter(|w| !crate::widgets::enabled(&self.cfg, *w) && !crate::widgets::elsewhere(&self.cfg, *w)).collect()
    }

    /// A widget's right-click menu: its name, its own settings (ids from 300, in the order of
    /// `widgets::options`), then more settings, remove, and widgets to add.
    fn widget_menu_entries(&self, id: crate::widgets::WidgetId) -> Vec<crate::menu::Entry> {
        use crate::menu::Entry;
        use crate::widgets::Opt;
        let mut entries = vec![Entry::Header(if self.cfg.glass().liquid { crate::menu::title_case(id.title()) } else { id.title().to_string() })];
        if let (true, Some(slot)) = (self.sizes(), self.strip.slots.iter().find(|w| w.widget.id() == id)) {
            let to = self.sizes_of(slot);
            // The nearest, as it was asked for: short of room it may be narrower for now.
            let now = (0..3).min_by(|a, b| (to[*a] - slot.want.0).abs().total_cmp(&(to[*b] - slot.want.0).abs()));
            entries.extend([crate::lang::t("Small"), crate::lang::t("Medium"), crate::lang::t("Large")].into_iter().enumerate().map(|(k, name)| Entry::tick(SIZE + k, name, now == Some(k))));
            entries.push(Entry::Separator);
        }
        let opts = crate::widgets::options(id);
        for (k, o) in opts.iter().enumerate() {
            let at = 300 + k;
            entries.push(match *o {
                Opt::Switch { key, label } => Entry::switch(at, crate::lang::t(label), crate::widgets::flag(&self.cfg, key).unwrap_or(false)),
                Opt::Choice { key, label, value } => Entry::tick(at, crate::lang::t(label), crate::widgets::flag(&self.cfg, key) == Some(value)),
                Opt::Text { key, hint, glyph } => Entry::field(at, &crate::widgets::text(&self.cfg, key).unwrap_or_default(), crate::lang::t(hint), Some(glyph)),
            });
        }
        if !opts.is_empty() {
            entries.push(Entry::Separator);
        }
        entries.push(Entry::item(1, crate::lang::t("More settings\u{2026}"), Some('\u{E713}')));
        if self.cfg.glass().liquid && crate::widgets::center_kind(id).is_some() {
            entries.push(Entry::item(3, crate::lang::t("Move to Notification Center"), Some('\u{E7ED}')));
        }
        entries.push(Entry::item(4, crate::lang::t("Move to Desktop"), Some('\u{E7F4}')));
        entries.push(Entry::item(2, crate::lang::t("Remove widget"), Some('\u{E711}')));
        let off = self.widgets_off();
        if !off.is_empty() {
            entries.push(Entry::Separator);
            entries.push(Entry::Group {
                text: crate::lang::t("Add widget").into(),
                glyph: Some('\u{E710}'),
                entries: off.iter().map(|w| Entry::item(100 + crate::widgets::WidgetId::ALL.iter().position(|a| a == w).unwrap_or(0), w.title(), None)).collect(),
            });
        }
        if self.cfg.glass().liquid { crate::menu::titled(entries, |_| true) } else { entries }
    }

    /// One of the open widget menu's own settings was clicked (or a text box's Enter pressed):
    /// saved at once, and the menu stays open showing it.
    fn widget_option_picked(d: &mut Dock, at: usize) -> Option<Vec<crate::menu::Entry>> {
        use crate::widgets::Opt;
        let id = MENU_WIDGET.with(|m| m.get())?;
        if (SIZE..SIZE + 3).contains(&at) {
            d.set_widget_size(id, at - SIZE)?;
            return Some(d.widget_menu_entries(id));
        }
        let opt = *crate::widgets::options(id).get(at.checked_sub(300)?)?;
        let saved = match opt {
            Opt::Switch { key, .. } => {
                let now = crate::widgets::flag(&d.cfg, key).unwrap_or(false);
                d.edit_config(|c| crate::widgets::set_flag(c, key, !now))
            }
            Opt::Choice { key, value, .. } => d.edit_config(|c| crate::widgets::set_flag(c, key, value)),
            Opt::Text { key, .. } => {
                let typed = crate::menu::take_typed()?;
                d.edit_config(|c| crate::widgets::set_text(c, key, &typed))
            }
        };
        if saved {
            d.widgets_changed();
        }
        Some(d.widget_menu_entries(id))
    }

    /// Makes widget `id` small, medium or large (`to`: 0 to 2).
    pub(super) fn set_widget_size(&mut self, id: crate::widgets::WidgetId, to: usize) -> Option<()> {
        let slot = self.strip.slots.iter().find(|w| w.widget.id() == id)?;
        let width = self.sizes_of(slot)[to] / self.metrics().s;
        self.edit_config(|c| {
            c.widgets.widget_widths.insert(id.key().into(), width);
            c.widgets.widget_forms.insert(id.key().into(), 0);
            crate::widgets::size_first(&mut c.widgets.widget_priority, id.key());
        });
        self.widgets_changed();
        Some(())
    }

    /// The label over a widget's part: its identity, its text, and where it goes (centre x).
    pub(super) fn widget_tip(&self, i: usize, zone: usize) -> Option<(String, String, f32)> {
        let w = self.strip.slots.get(i)?;
        let z = w.zones.get(zone)?;
        let tip = w.widget.tip(zone);
        let left = *self.layout.widget_left.get(i)?;
        Some((format!("widget:{}{zone}:{tip}", w.widget.id().key()), tip, left + (z[0] + z[1]) / 2.0))
    }
}

/// No slide under way: the pictures are in their places.
fn still(fx: &CompositionPropertySet) -> Result<()> {
    for k in ["Y", "T"] {
        fx.StopAnimation(&HSTRING::from(k))?;
        fx.InsertScalar(&HSTRING::from(k), 0.0)?;
    }
    Ok(())
}

fn colour((r, g, b): crate::cards::Rgb, a: f32) -> windows::UI::Color {
    let v = |v: f32| (v * 255.0).round() as u8;
    windows::UI::Color { A: v(a), R: v(r), G: v(g), B: v(b) }
}

/// Gives a widget of liquid glass, or of any look at the side, what it stands on (see
/// `WidgetSlot::ground`), and the others none.
fn lay_ground(c: &Compositor, slot: &mut crate::widgets::slot::WidgetSlot, ctx: &crate::widgets::Ctx) -> Result<()> {
    use crate::cards::win::chips;
    let side = ctx.cfg.layout.dock_edge.side();
    let look = ctx.cfg.dock_look().filter(|l| side || chips::soft(*l));
    let to = look.map(|l| crate::widgets::slot::Ground {
        // (Light glass's frost is under every pill of the dock: see `glass_plate`.)
        colour: chips::base(l, ctx.light).filter(|_| slot.song.is_none() && l != crate::config::WidgetStyle::SoftGlass),
        shaded: slot.song,
        round: ctx.radius,
        rim: chips::rim(l, ctx.id, ctx.light).map(|(a, w)| (a, w * ctx.s)),
    });
    if slot.ground_is == to {
        return Ok(());
    }
    let was = std::mem::replace(&mut slot.ground_is, to);
    let Some(to) = to else {
        slot.shades = None;
        slot.ground.SetBrush(None::<&CompositionBrush>)?;
        return slot.rim.SetBrush(None::<&CompositionBrush>);
    };
    let of = colour;
    // Another song: its colours come in over the last one's.
    if let (Some(was), Some(shades), Some((a, b))) = (was, &slot.shades, to.shaded)
        && was.round == to.round && was.rim == to.rim
    {
        for (stop, to) in shades.iter().zip([a, b]) {
            if !ctx.animate() {
                stop.StopAnimation(&HSTRING::from("Color"))?;
                stop.SetColor(of(to, 1.0))?;
                continue;
            }
            let glide = c.CreateColorKeyFrameAnimation()?;
            glide.InsertKeyFrame(1.0, of(to, 1.0))?;
            glide.SetDuration(ms(400))?;
            stop.StartAnimation(&HSTRING::from("Color"), &glide)?;
        }
        return Ok(());
    }
    slot.shades = None;
    let source: Option<CompositionBrush> = if let Some((a, b)) = to.shaded {
        let brush = c.CreateLinearGradientBrush()?;
        // (At the side from the top down: the dock is turned.)
        brush.SetStartPoint(v2(0.0, if side { 0.5 } else { 0.0 }))?;
        brush.SetEndPoint(v2(1.0, if side { 0.5 } else { 1.0 }))?;
        let shades = [c.CreateColorGradientStopWithOffsetAndColor(0.0, of(a, 1.0))?, c.CreateColorGradientStopWithOffsetAndColor(1.0, of(b, 1.0))?];
        for stop in &shades {
            brush.ColorStops()?.Append(stop)?;
        }
        slot.shades = Some(shades);
        Some(brush.cast()?)
    } else if let Some((colour, a)) = to.colour {
        Some(c.CreateColorBrushWithColor(of(colour, a))?.cast()?)
    } else {
        None
    };
    match source {
        Some(source) => {
            let shape = c.CreateMaskBrush()?;
            shape.SetSource(&source)?;
            shape.SetMask(&ctx.gfx.rounded_brush(to.round, None)?)?;
            slot.ground.SetBrush(&shape)?;
        }
        None => slot.ground.SetBrush(None::<&CompositionBrush>)?,
    }
    match to.rim {
        Some((a, w)) => slot.rim.SetBrush(&ctx.gfx.rounded_brush(to.round, Some((w, of((1.0, 1.0, 1.0), a))))?),
        None => slot.rim.SetBrush(None::<&CompositionBrush>),
    }
}

/// Lights up the part of a widget under the mouse, and puts out the others, each fading by itself.
fn light_up(c: &Compositor, slot: &mut crate::widgets::slot::WidgetSlot, ctx: &crate::widgets::Ctx, dur: u32) -> Result<()> {
    for i in 0..slot.lights.len().max(ctx.hover.map_or(0, |h| h + 1)) {
        let on = ctx.hover == Some(i) && i < slot.lit.len();
        if i >= slot.lights.len() {
            let surface = ctx.gfx.new_surface(1.0, 1.0)?;
            let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
            surface_as_drawn(&brush, ctx.cfg.layout.dock_edge.side())?;
            let sprite = c.CreateSpriteVisual()?;
            sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            sprite.SetBrush(&brush)?;
            sprite.SetOpacity(0.0)?;
            slot.light.Children()?.InsertAtTop(&sprite)?;
            slot.lights.push(crate::widgets::slot::Light { sprite, surface, alpha: 0.0, drawn: String::new() });
        }
        let light = &mut slot.lights[i];
        // With an edge held, the widget changes shape under the light: it goes at once, or it
        // would fade out at its old size, past the widget's end.
        if crate::widgets::resize_held() {
            let _ = light.sprite.StopAnimation(&HSTRING::from("Opacity"));
            light.sprite.SetOpacity(0.0)?;
            light.alpha = 0.0;
            continue;
        }
        if on {
            let key = format!("{:?}|{}|{}|{:?}|{}|{}|{}", slot.lit[i], slot.picture_w, ctx.h, ctx.cfg.dock_look(), ctx.radius, ctx.s, ctx.light);
            if light.drawn != key {
                crate::widgets::paint::light(ctx, &light.surface, slot.picture_w, &slot.lit[i])?;
                light.drawn = key;
            }
        }
        let alpha = if !on { 0.0 } else if ctx.hover == ctx.pressed { 0.55 } else { 1.0 };
        if light.alpha == alpha {
            continue;
        }
        light.alpha = alpha;
        if !ctx.animate() {
            let _ = light.sprite.StopAnimation(&HSTRING::from("Opacity"));
            light.sprite.SetOpacity(alpha)?;
            continue;
        }
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, &HSTRING::from("this.StartingValue"))?;
        a.InsertKeyFrameWithEasingFunction(1.0, alpha, &c.CreateCubicBezierEasingFunction(v2(0.32, 0.05), v2(0.28, 1.0))?)?;
        a.SetDuration(ms((dur * 2).clamp(180, 500)))?;
        light.sprite.StartAnimation(&HSTRING::from("Opacity"), &a)?;
    }
    Ok(())
}

/// A widget's picture at the size it was drawn, centred across.
/// (On a side dock it's drawn twice as big.)
fn surface_as_drawn(b: &CompositionSurfaceBrush, side: bool) -> Result<()> {
    b.SetStretch(CompositionStretch::None)?;
    if side {
        b.SetScale(v2(0.5, 0.5))?;
        b.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear)?;
    }
    b.SetHorizontalAlignmentRatio(if side { 0.0 } else { 0.5 })?;
    b.SetVerticalAlignmentRatio(0.0)
}
