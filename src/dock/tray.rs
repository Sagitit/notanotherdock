use super::*;

impl Dock {
    /// A piece of dock glass: blurred backdrop, tint and hairline border, rounded; it follows
    /// its own size. The apps' plate and the clock-and-tray island are both made of it.
    pub(super) fn glass(&self) -> Result<ContainerVisual> {
        self.glass_r(self.corner_px(&self.metrics()), true)
    }

    /// In the joined dock, mark an internal boundary with a short line that fades at both ends.
    pub(super) fn pill_separator(&self, g: &CompositionPropertySet, x: &str) -> Result<ContainerVisual> {
        let m = self.metrics();
        let c = &self.gfx.compositor;
        let container = c.CreateContainerVisual()?;
        let line = c.CreateSpriteVisual()?;
        let (width, height) = (m.s.round().max(1.0), (m.plate_h * 0.62).round());
        let brush = c.CreateLinearGradientBrush()?;
        brush.SetStartPoint(v2(0.5, 0.0))?;
        brush.SetEndPoint(v2(0.5, 1.0))?;
        let (ink, alpha) = if self.cfg.glass().light { (0, 44) } else { (255, 52) };
        for (at, opacity) in [(0.0, 0), (0.28, alpha), (0.72, alpha), (1.0, 0)] {
            brush.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color((ink, ink, ink, opacity)))?)?;
        }
        line.SetBrush(&brush)?;
        line.SetSize(v2(width, height))?;
        let y = ((m.plate_h - height) / 2.0).round();
        bind(c, &line, "Offset", &format!("Vector3({x} - {}, {y}, 0)", (width / 2.0).floor()), &[("g", g)])?;
        container.Children()?.InsertAtTop(&line)?;
        Ok(container)
    }

    /// A piece of dock glass with corners of radius `r`.
    pub(super) fn glass_r(&self, r: f32, shared: bool) -> Result<ContainerVisual> {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let plate = c.CreateContainerVisual()?;
        // Windows draws rounded clips and shapes with jagged corners here, so every layer is
        // cut by a smooth rounded shape drawn by Direct2D and stretched to fit (a nine-grid).
        let mask: CompositionBrush = match &self.visuals.mask {
            Some(brush) if shared => brush.cast()?,
            _ => self.gfx.rounded_brush(r, None)?.cast()?,
        };
        let look = self.cfg.glass();
        if let Some(capture) = self.visuals.liquid.as_ref().filter(|l| l.pending_first_frame()) {
            let fallback = || -> Result<()> {
                let host = c.CreateHostBackdropBrush()?;
                let blur = c.CreateSpriteVisual()?;
                blur.SetBrush(&crate::effects::masked(&c, &host.cast()?, &mask)?)?;
                blur.SetRelativeSizeAdjustment(v2(1., 1.))?;
                plate.Children()?.InsertAtBottom(&blur)?;
                capture.hold_blur(blur);
                Ok(())
            };
            let _ = fallback();
        }
        if look.liquid && self.visuals.liquid.is_some() {
            self.liquid_lens(&plate, &mask, r, m.s)?;
        } else if let (true, Some(mica)) = (look.mica, self.visuals.mica.as_ref()) {
            self.copy_body(&plate, &mask, &mica.cast()?)?;
        } else if look.blur && self.visuals.liquid.is_some() {
            self.steady_body(&plate, &mask)?;
        } else if look.blur || (look.mica && self.cfg.layout.dock_edge.side()) {
            if let Ok(backdrop) = c.CreateHostBackdropBrush() {
                let blur = c.CreateSpriteVisual()?;
                // Bind the live DWM surface directly. The clip follows only
                // the plate bounds, without re-rasterizing the backdrop.
                blur.SetBrush(&backdrop)?;
                let clip = c.CreateRectangleClipWithSidesAndRadius(0.,0.,0.,0.,v2(r,r),v2(r,r),v2(r,r),v2(r,r))?;
                for (prop, expr) in [("Right", "p.Size.X"), ("Bottom", "p.Size.Y")] {
                    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                    ex.SetReferenceParameter(&HSTRING::from("p"), &plate)?;
                    clip.StartAnimation(&HSTRING::from(prop), &ex)?;
                }
                if shared && let Ok(weak) = clip.downgrade() {
                    let mut clips = self.visuals.clips.borrow_mut();
                    clips.retain(|c| c.upgrade().is_some());
                    clips.push(weak);
                }
                blur.SetClip(&clip)?;
                blur.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                plate.Children()?.InsertAtTop(&blur)?;
            }
        }
        let tint = c.CreateSpriteVisual()?;
        let tint_brush = c.CreateMaskBrush()?;
        if let Some(brush) = &self.visuals.tint {
            tint_brush.SetSource(brush)?;
        } else {
            tint_brush.SetSource(&c.CreateColorBrushWithColor(color(look.tint))?)?;
        }
        tint_brush.SetMask(&mask)?;
        tint.SetBrush(&tint_brush)?;
        tint.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        plate.Children()?.InsertAtTop(&tint)?;
        if let Some(grain) = self.visuals.grain.as_ref() {
            let specks = c.CreateSpriteVisual()?;
            let shaped = c.CreateMaskBrush()?;
            shaped.SetSource(grain)?;
            shaped.SetMask(&mask)?;
            specks.SetBrush(&shaped)?;
            specks.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
            plate.Children()?.InsertAtTop(&specks)?;
        }
        if look.liquid {
            // Light glass over a dark wallpaper needs a little white for the dark words on it:
            // the same under every pill, so none is brighter than its neighbour.
            use crate::{cards::win::chips, config::WidgetStyle};
            if look.light && let Some(((red, green, blue), a)) = chips::base(WidgetStyle::SoftGlass, true) {
                let v = |v: f32| (v * 255.0).round() as u8;
                let white = c.CreateColorBrushWithColor(windows::UI::Color { A: v(a), R: v(red), G: v(green), B: v(blue) })?;
                let shaped = c.CreateMaskBrush()?;
                shaped.SetSource(&white)?;
                shaped.SetMask(&mask)?;
                let frost = c.CreateSpriteVisual()?;
                frost.SetBrush(&shaped)?;
                frost.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                plate.Children()?.InsertAtTop(&frost)?;
            }
            self.liquid_shine(&plate, r, m.s, shared)?;
            return Ok(plate);
        }
        Ok(plate)
    }

    /// Liquid glass's body: the live copy of the screen behind this piece of glass, bent near
    /// its edges like thick glass (see `gfx::bend`). The patch follows the piece as it grows and slides, worked out by the
    /// compositor every frame.
    fn liquid_lens(&self, plate: &ContainerVisual, mask: &CompositionBrush, r: f32, s: f32) -> Result<()> {
        let (Some(liquid), Some(g)) = (self.visuals.liquid.as_ref(), self.visuals.g.as_ref()) else { return Ok(()) };
        let c = &self.gfx.compositor;
        // How far in from the edge the glass bends light from, and how wide the bent band is.
        // Preserve an undistorted centre even for short, highly rounded pills.
        let half = self.metrics().plate_h * 0.5;
        let band = (r * 0.8).max(6.0*s).min(half*0.64).max(1.);
        let depth = crate::gfx::bend_depth(band, self.cfg.appearance.liquid_bend * s);
        // On a dock along the bottom: the live copy, flat, fixed to the screen however the piece
        // moves. It's all of the glass but the rim, which the lens draws over it (a plain copy
        // is light work for Windows in every frame; the bend it did itself wasn't).
        if !self.cfg.layout.dock_edge.side() {
            let body = self.copy_body(plate, mask, &liquid.visual.cast()?)?;
            // The bend for while the dock widens or slides: Windows draws it, until the lens's
            // picture is on the piece again. (Beyond the window's edge there's nothing to pull
            // in: the flat copy shows there.)
            let size = plate.Size()?;
            let (band, out) = crate::lens::moving_rim(r, size.X.max(4.0 * r), size.Y.max(4.0 * r), s, self.cfg.appearance.liquid_bend);
            let edge = (|| -> Result<SpriteVisual> {
                let patch = c.CreateVisualSurface()?;
                patch.SetSourceVisual(&liquid.visual)?;
                for (prop, expr) in [
                    ("SourceOffset", format!("Vector2(w.Offset.X + p.Offset.X + p.TransformMatrix._41 - {out} * p.TransformMatrix._11, w.Offset.Y + p.Offset.Y + p.TransformMatrix._42 - {out} * p.TransformMatrix._22)")),
                    ("SourceSize", format!("Vector2((p.Size.X + {0}) * p.TransformMatrix._11, (p.Size.Y + {0}) * p.TransformMatrix._22)", 2.0 * out)),
                ] {
                    let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
                    ex.SetReferenceParameter(&HSTRING::from("p"), plate)?;
                    ex.SetReferenceParameter(&HSTRING::from("w"), &self.gfx.root)?;
                    patch.StartAnimation(&HSTRING::from(prop), &ex)?;
                }
                crate::gfx::rim(c, plate, &patch, band, out, mask)
            })();
            let edge = edge.inspect_err(|e| crate::health::log(&format!("liquid glass: the dock's edge can't bend on the move: {}", e.message()))).ok();
            crate::lens::add(c, self.hwnd, plate, &body, edge, crate::lens::Kind::Dock, r, s, &[&self.gfx.root]);
            return Ok(());
        }
        let patch = c.CreateVisualSurface()?;
        patch.SetSourceVisual(&liquid.visual)?;
        // (A side dock has the bend alone, done by Windows. The picture is for where the dock
        // rests, also while it slides: working the bend out anew in every frame costs too much.)
        for (prop, expr) in [
            ("SourceOffset", format!("Vector2(w.RestX + p.Offset.X + p.TransformMatrix._41 + {depth} * p.TransformMatrix._11, w.RestY + p.Offset.Y + p.TransformMatrix._42 + {depth} * p.TransformMatrix._22)")),
            ("SourceSize", format!("Vector2(Max(p.Size.X - {0}, 1) * p.TransformMatrix._11, Max(p.Size.Y - {0}, 1) * p.TransformMatrix._22)", 2.0 * depth)),
        ] {
            let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
            ex.SetReferenceParameter(&HSTRING::from("p"), plate)?;
            ex.SetReferenceParameter(&HSTRING::from("w"), g)?;
            patch.StartAnimation(&HSTRING::from(prop), &ex)?;
        }
        let body = c.CreateSpriteVisual()?;
        body.SetBrush(&crate::gfx::bend(c, plate, &patch, band, depth, mask)?)?;
        body.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        plate.Children()?.InsertAtTop(&body)?;
        Ok(())
    }

    /// True when the dock draws its blur from its own copy of the screen: liquid glass, or
    /// any blurred look with steady blur on (Windows' blur flickers on some graphics cards).
    pub(super) fn self_blur(&self) -> bool {
        let look = self.cfg.glass();
        !self.cfg.layout.dock_edge.side() && (look.liquid || (look.blur && self.cfg.appearance.steady_blur))
    }

    /// Mica's picture: the display's wallpaper, blurred, placed where the display sits
    /// relative to the dock window.
    pub(super) fn make_mica(&self) -> Result<ContainerVisual> {
        let c = &self.gfx.compositor;
        let (mon, win) = unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
            let mut wr = RECT::default();
            GetWindowRect(self.hwnd, &mut wr)?;
            (mi.rcMonitor, wr)
        };
        let pic = crate::mica::picture(mon).ok_or_else(|| Error::from(E_FAIL))?;
        let surface = self.gfx.image_surface(&pic.pixels, pic.w, pic.h)?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&brush)?;
        sprite.SetSize(v2((mon.right - mon.left) as f32, (mon.bottom - mon.top) as f32))?;
        sprite.SetOffset(v3((mon.left - win.left) as f32, (mon.top - win.top) as f32, 0.0))?;
        let holder = c.CreateContainerVisual()?;
        holder.SetSize(v2((win.right - win.left) as f32, (win.bottom - win.top) as f32))?;
        holder.Children()?.InsertAtTop(&sprite)?;
        Ok(holder)
    }

    /// Acrylic's grain: faint random specks over the whole dock window.
    pub(super) fn make_grain(&self) -> Result<CompositionSurfaceBrush> {
        let c = &self.gfx.compositor;
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr)? };
        let (w, h) = ((wr.right - wr.left).max(1) as u32, (wr.bottom - wr.top).max(1) as u32);
        let mut seed: u32 = 0x9E37_79B9;
        let mut px = vec![0u8; (w * h * 4) as usize];
        let light = self.cfg.glass().light;
        for p in px.chunks_exact_mut(4) {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            // About 1% strength (barely there), premultiplied.
            let a = (seed & 3) as u8;
            let v = if light { 0 } else { a };
            p.copy_from_slice(&[v, v, v, a]);
        }
        let surface = self.gfx.image_surface(&px, w, h)?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        Ok(brush)
    }

    /// Steady blur's body: the blurred copy of the screen behind this piece of glass, flat
    /// (no bending), so it looks like Windows' blur but can't flicker.
    fn steady_body(&self, plate: &ContainerVisual, mask: &CompositionBrush) -> Result<()> {
        let Some(liquid) = self.visuals.liquid.as_ref() else { return Ok(()) };
        self.copy_body(plate, mask, &liquid.visual.cast()?).map(drop)
    }

    /// A piece of glass filled with the part of `source` (laid out like the dock window)
    /// behind it, following the piece as it grows, slides and is squashed (see `squash.rs`).
    fn copy_body(&self, plate: &ContainerVisual, mask: &CompositionBrush, source: &Visual) -> Result<SpriteVisual> {
        let c = &self.gfx.compositor;
        let patch = c.CreateVisualSurface()?;
        patch.SetSourceVisual(source)?;
        for (prop, expr) in [
            ("SourceOffset", "Vector2(w.Offset.X + p.Offset.X + p.TransformMatrix._41, w.Offset.Y + p.Offset.Y + p.TransformMatrix._42)"),
            ("SourceSize", "Vector2(p.Size.X * p.TransformMatrix._11, p.Size.Y * p.TransformMatrix._22)"),
        ] {
            let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(expr))?;
            ex.SetReferenceParameter(&HSTRING::from("p"), plate)?;
            ex.SetReferenceParameter(&HSTRING::from("w"), &self.gfx.root)?;
            patch.StartAnimation(&HSTRING::from(prop), &ex)?;
        }
        let picture = c.CreateSurfaceBrushWithSurface(&patch)?;
        picture.SetStretch(CompositionStretch::Fill)?;
        let body = c.CreateSpriteVisual()?;
        let shaped = c.CreateMaskBrush()?;
        shaped.SetSource(&picture)?;
        shaped.SetMask(mask)?;
        body.SetBrush(&shaped)?;
        body.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        plate.Children()?.InsertAtTop(&body)?;
        Ok(body)
    }

    /// The light on the edge of a piece of liquid glass. On the dock's own pieces (`follow`) it
    /// also gathers near the pointer and moves along with it.
    fn liquid_shine(&self, plate: &ContainerVisual, r: f32, s: f32, follow: bool) -> Result<()> {
        // On a layer of its own, which is lit again when the sliders move (see `relight`).
        let on = self.gfx.compositor.CreateContainerVisual()?;
        on.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        plate.Children()?.InsertAtTop(&on)?;
        self.visuals.shines.borrow_mut().push(Shine { on: on.clone(), plate: plate.clone(), r, s, follow });
        self.light_edge(&on, plate, r, s, follow)
    }

    /// Every lit edge of the dock's glass again, as its sliders are now.
    pub(super) fn relight(&self) {
        for p in self.visuals.shines.borrow().iter() {
            let lit = p.on.Children().and_then(|c| c.RemoveAll()).and_then(|()| self.light_edge(&p.on, &p.plate, p.r, p.s, p.follow));
            if let Err(e) = lit {
                crate::health::log(&format!("the glass's edge couldn't be lit: {}", e.message()));
            }
        }
    }

    fn light_edge(&self, on: &ContainerVisual, plate: &ContainerVisual, r: f32, s: f32, follow: bool) -> Result<()> {
        let material = crate::material::of(crate::material::Part::Dock, &self.cfg);
        let rim = material.rim / 100.0;
        crate::rim::lit_edge(&self.gfx, &on.Children()?, r, s, rim, &|_| {})?;
        let Some(g) = self.visuals.g.as_ref().filter(|_| follow && material.follow && rim > 0.0 && !self.cfg.animation.reduce_motion) else { return Ok(()) };
        let c = &self.gfx.compositor;
        let reach = self.metrics().plate_h;
        let light = c.CreateRadialGradientBrush()?;
        light.SetMappingMode(CompositionMappingMode::Absolute)?;
        light.SetEllipseRadius(v2(reach * 2.2, reach * 1.5))?;
        for (at, a) in [(0.0, 1.0), (0.4, 0.6), (1.0, 0.0)] {
            let a = (a * rim.sqrt() * 255.0).round() as u8;
            light.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color((255, 255, 255, a)))?)?;
        }
        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from("Vector2(g.PX - p.Offset.X, g.PY - p.Offset.Y)"))?;
        ex.SetReferenceParameter(&HSTRING::from("g"), g)?;
        ex.SetReferenceParameter(&HSTRING::from("p"), plate)?;
        light.StartAnimation(&HSTRING::from("EllipseCenter"), &ex)?;
        let brush = c.CreateMaskBrush()?;
        brush.SetSource(&self.gfx.rounded_brush(r, Some(((1.8 * s).max(1.0), color((255, 255, 255, 255)))))?)?;
        brush.SetMask(&light)?;
        let layer = c.CreateSpriteVisual()?;
        layer.SetBrush(&brush)?;
        layer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        // It comes and goes with the magnification.
        bind(c, &layer, "Opacity", "g.H", &[("g", g)])?;
        on.Children()?.InsertAtTop(&layer)?;
        Ok(())
    }

    pub(super) fn make_status(&mut self) -> Result<()> {
        let m = self.metrics();
        let c = self.gfx.compositor.clone();
        let g = self.visuals.g.clone().ok_or_else(|| Error::from(E_FAIL))?;
        let offset = format!("Vector3({STATUS_LEFT}, g.Top, 0)");
        g.InsertScalar(&HSTRING::from("TW"), 1.0)?;
        g.InsertScalar(&HSTRING::from("TX"), 0.0)?;
        // How far the pictures move across the rail to land on whole screen pixels.
        g.InsertScalar(&HSTRING::from("TY"), 0.0)?;
        let picture_offset = format!("Vector3({STATUS_LEFT}, g.Top + g.TY, 0)");
        // The status area keeps its own layout as its content changes width.
        let island = if self.cfg.layout.pill_spacing == 0.0 { self.pill_separator(&g, "0.0")? } else { self.glass()? };
        bind(&c, &island, "Size", "Vector2(g.TW * g.SideScale, g.Height)", &[("g", &g)])?;
        bind(&c, &island, "Offset", &offset, &[("g", &g)])?;
        let surface = self.gfx.new_surface(1.0, m.plate_h)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetBrush(&c.CreateSurfaceBrushWithSurface(&surface)?)?;
        sprite.SetSize(v2(1.0, m.plate_h))?;
        bind(&c, &sprite, "Offset", &picture_offset, &[("g", &g)])?;
        let tail_surface = self.gfx.new_surface(1.0, m.plate_h)?;
        let tail = c.CreateSpriteVisual()?;
        // Drawn at the side rail's scale and stretched back to dock size, which the rail's
        // scale undoes: shown pixel for pixel (see `Gfx::draw_status`).
        let tail_brush = c.CreateSurfaceBrushWithSurface(&tail_surface)?;
        tail_brush.SetStretch(CompositionStretch::Fill)?;
        tail.SetBrush(&tail_brush)?;
        tail.SetSize(v2(1.0, m.plate_h))?;
        bind(&c, &tail, "Offset", &format!("Vector3({STATUS_LEFT} + g.TX * g.SideScale, g.Top + g.TY, 0)"), &[("g", &g)])?;
        let pod = c.CreateContainerVisual()?;
        if let Some(label) = &self.tooltip.label {
            let pod_parts = pod.Children()?;
            pod_parts.InsertAtTop(&sprite)?;
            pod_parts.InsertAtTop(&tail)?;
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&island, label)?;
            self.visuals.scene.as_ref().unwrap_or(&self.gfx.root).Children()?.InsertBelow(&pod, label)?;
        }
        let highlight=c.CreateSpriteVisual()?;
        let value=if self.cfg.glass().light {0}else{255};
        let mask=c.CreateMaskBrush()?;
        mask.SetSource(&c.CreateColorBrushWithColor(windows::UI::Color{A:21,R:value,G:value,B:value})?)?;
        mask.SetMask(&self.gfx.rounded_brush(6.*widget_scale(&self.cfg,&m).max(m.s),None)?)?;
        highlight.SetBrush(&mask)?;
        highlight.SetOpacity(0.)?;
        let fade=self.gfx.implicit_animations(if crate::motion::reduced(){0}else{self.cfg.dock_ms()})?;
        for prop in ["Offset","Size","Scale"]{let _=fade.Remove(&HSTRING::from(prop));}
        highlight.SetImplicitAnimations(&fade)?;
        sprite.Children()?.InsertAtBottom(&highlight)?;
        self.status = Some(StatusArea {
            island,
            pod,
            highlight,
            highlight_r: 6.*widget_scale(&self.cfg,&m).max(m.s),
            sprite,
            surface,
            tail,
            tail_surface,
            tail_drawn: String::new(),
            tx: f32::NAN,
            tw: f32::NAN,
            icons: HashMap::new(),
            tray_gap: None,
            width: 0.0,
            density: 0.0,
            zones: Vec::new(),
            overflow: false,
            tray_keys: Vec::new(),
            tray_tips: Vec::new(),
            language: false,
            hover: None,
            pressed: None,
            tl: f32::NAN,
            promo_countdown: 5,
            dot: false,
            lit: None,
            tray_drag: None,
        });
        self.sys = crate::status::read();
        self.redraw_status();
        unsafe {
            SetTimer(self.hwnd, TIMER_STATUS, 1000, None);
        }
        Ok(())
    }

    /// The status glass's corner radius 4 px in, where the highlights at the pill's ends (the
    /// arrow, the clock) sit: they take it on all their corners.
    pub(super) fn status_end_r(&self) -> f32 {
        let m = self.metrics();
        let s = widget_scale(&self.cfg, &m).max(m.s);
        let glass = (self.cfg.layout.corner_radius * m.s).min(m.plate_h / 2.);
        (glass - 4. * s).max(0.)
    }

    /// Width the status area takes in the row (0 when it's off).
    pub(super) fn status_width(&self) -> f32 {
        self.status.as_ref().map_or(0.0, |s| s.width)
    }

    /// The scale the status area is shown at, which it is drawn at too: below 1 on a crowded
    /// side rail, which the compositor shrinks to fit the screen.
    pub(super) fn status_density(&self) -> f32 {
        if self.cfg.layout.dock_edge.side() { self.rail_scale.clamp(0.05, 1.) } else { 1. }
    }

    /// Draws the status area again if the side rail's scale changed since it was drawn (an app
    /// or widget came, went or changed size): stretched to the new scale, it looks soft.
    pub(super) fn sharpen_status(&mut self) {
        let density = self.status_density();
        if self.status.as_ref().is_some_and(|st| st.density != density) {
            self.redraw_status();
        }
    }

    /// Redraws the status area; if its width changed, the dock re-lays itself out around it.
    pub fn redraw_status(&mut self) {
        self.draw_status_now();
        self.place_lenses();
    }

    fn draw_status_now(&mut self) {
        if self.visuals.live.is_some() { return; }
        let m = self.metrics();
        // Like the taskbar: icons Windows shows next to the clock are here, the rest behind "^".
        let all = crate::tray::visible();
        let overflow = all.iter().any(|t| !t.promoted);
        let tray: Vec<_> = all.into_iter().filter(|t| t.promoted).collect();
        let glyphs = self.sys.glyphs();
        let overflow_open = crate::overflow::is_open();
        let keyboard = self.sys.keyboards.as_ref().filter(|_| self.cfg.status.keyboard_language).map(|k| k.now().clone());
        let lit = self.lit_zone(overflow as usize + tray.len() + keyboard.is_some() as usize);
        let end_r = self.status_end_r();
        // A crowded side rail is shrunk by the compositor: draw at the size it is shown at, so
        // it is shown pixel for pixel (drawing bigger and letting it shrink looks soft).
        let density = self.status_density();
        // The rail is shrunk towards the screen edge, so whole pixels count from there.
        let reach = self.depth() as f32 - (m.win_h - m.plate_h);
        let across = if self.cfg.layout.dock_edge.side() { reach - crate::gfx::whole_pixel(reach, density) } else { 0. };
        let Some(st) = self.status.as_mut() else { return };
        st.lit = lit;
        // ("Thu 24 Dec", like the bar's.)
        let soft = self.cfg.glass().liquid && !self.cfg.layout.dock_edge.side();
        let soft_date = if soft { crate::topbar::short_date() } else { String::new() };
        let look = crate::gfx::StatusLook {
            edge: self.cfg.layout.dock_edge,
            overflow,
            overflow_open,
            tray: tray.iter().map(|t| t.image.as_deref()).collect(),
            glyphs,
            battery: self.sys.battery,
            stack: self.cfg.status.stack_status_icons,
            end_r,
            language: keyboard.as_ref().map(|k| (k.code.as_str(), k.variant.as_str())),
            time: &self.sys.time,
            date: if soft { &soft_date } else { &self.sys.date },
            soft,
            dot: crate::notes::count() > 0,
            hover: st.hover,
            lit,
            ink: self.cfg.glass().light,
        };
        let look_dot = look.dot;
        let language = look.language.is_some();
        // The clock and tray grow and shrink with the dock (sized for the default 52 px icons).
        // Never smaller than Windows' own taskbar draws them, even on a small dock.
        let s = widget_scale(&self.cfg,&m).max(m.s);
        let text_density = density;
        let Ok((w, zones)) = self.gfx.draw_status(&st.surface, &look, m.plate_h, s, text_density) else { return };
        let (sw, sh) = crate::gfx::status_surface_size(w, m.plate_h, text_density);
        let _ = st.sprite.SetSize(v2(sw, sh));
        st.density = density;
        if let Some(i)=st.hover.filter(|&i|i<zones.len()){
            let side=self.cfg.layout.dock_edge.side();
            let h=if side {m.plate_h-8.*s} else {(m.plate_h-14.*s).min(44.*s)};
            let [l,r,radius]=crate::gfx::status_highlight(side,&zones,i,w,end_r,s);
            // Its corners change with the zone: a new mask only then.
            if (st.highlight_r-radius).abs()>0.01 {
                let shaped=||->Result<()> {
                    let mask:CompositionMaskBrush=st.highlight.Brush()?.cast()?;
                    mask.SetMask(&self.gfx.rounded_brush(radius,None)?)
                };
                if shaped().is_ok() {st.highlight_r=radius;}
            }
            let _=st.highlight.SetOffset(v3(l,(m.plate_h-h)*0.5,0.));
            let _=st.highlight.SetSize(v2(r-l,h));
            let _=st.highlight.SetOpacity(if st.pressed==st.hover{0.55}else{1.});
        }else{let _=st.highlight.SetOpacity(0.);}
        // The system icons and the clock: drawn again only when what they show changes.
        let (tail_left, tail_w) = crate::gfx::Gfx::status_tail_span(&look, &zones);
        let tail_zones: Vec<[f32; 2]> = zones.iter().map(|z| [z[0] - tail_left, z[1] - tail_left]).collect();
        let tail_now = format!("{:?}|{}|{}|{:?}|{:?}|{}|{}|{s}|{text_density}|{:?}", look.language, look.time, look.date, look.glyphs, look.battery, look.dot, look.ink, &tail_zones[look.overflow as usize + look.tray.len()..]);
        if tail_now != st.tail_drawn && self.gfx.draw_status_tail(&st.tail_surface, &look, &zones, m.plate_h, s, text_density).is_ok() {
            st.tail_drawn = tail_now;
            let (tw, th) = crate::gfx::status_surface_size(tail_w, m.plate_h, text_density);
            let _ = st.tail.SetSize(v2(tw, th));
        }
        drop(look);
        // The tray icons: a piece each, drawn again only when its picture changes.
        st.icons.retain(|key, p| {
            let keep = tray.iter().any(|t| t.key == *key);
            if !keep {
                if let Ok(children) = st.pod.Children() {
                    let _ = children.Remove(&p.visual);
                }
            }
            keep
        });
        let c = self.gfx.compositor.clone();
        for t in &tray {
            // Taskbar size on every edge (a side dock's used to be 23 px, bigger than the rest).
            let size = crate::gfx::Gfx::tray_icon_px(t.image.as_deref(), s);
            if !st.icons.contains_key(&t.key) {
                let Some(piece) = new_tray_piece(&self.gfx, &c, &st.sprite, self.visuals.g.as_ref(), size) else { continue };
                st.icons.insert(t.key.clone(), piece);
            }
            let Some(p) = st.icons.get_mut(&t.key) else { continue };
            let same = match (&p.img, &t.image) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            // Like the clock, drawn at the size the side rail is shown at.
            let px = (size * density).round().max(1.);
            if !same || (p.size - size).abs() > 0.1 || (p.px - px).abs() > 0.1 {
                if let Some(img) = &t.image {
                    let _ = self.gfx.draw_tray_icon(&p.surface, img, px);
                }
                p.px = px;
                p.img = t.image.clone();
                p.size = size;
            }
            // Shown at exactly the pixels it was drawn at, on whole ones.
            let shown = px / density;
            if (p.shown - shown).abs() > 0.001 || p.plate_h != m.plate_h {
                let _ = p.visual.SetSize(v2(shown, shown));
                let _ = p.visual.SetTransformMatrix(axis_matrix(self.cfg.layout.dock_edge,shown,true));
                set(&p.props, "Y", crate::gfx::whole_pixel((m.plate_h - shown) / 2., density));
                p.shown = shown;
                p.plate_h = m.plate_h;
            }
        }
        st.overflow = overflow;
        st.tray_keys = tray.iter().map(|t| t.key.clone()).collect();
        st.tray_tips = tray.into_iter().map(|t| t.tip).collect();
        st.zones = zones;
        st.dot = look_dot;
        st.language = language;
        // The glass and the clock end slide to their new places with the icons.
        let dur = self.cfg.dock_ms();
        if let Some(g) = self.visuals.g.as_ref() {
            set(g, "TY", across);
            for (name, last, v) in [("TW", &mut st.tw, w), ("TX", &mut st.tx, crate::gfx::whole_pixel(tail_left, density))] {
                if last.is_nan() {
                    snap(g, name, last, v);
                } else {
                    glide(&c, g, name, last, v, dur);
                }
            }
        }
        self.place_tray_icons();
        let Some(st) = self.status.as_mut() else { return };
        if (w - st.width).abs() > 0.5 {
            st.width = w;
            // During a rebuild the apps and widgets aren't in place yet.
            // refresh_windows publishes one region once all three are ready.
            if self.visuals.assembling { return; }
            // The resting layout too: the visible area is cut from it, and an old one would cut
            // the section off (no clock, a square end) until the next full refresh.
            self.fit_rail();
            self.rest = self.compute(None);
            let mouse = self.pointer.hovering.then_some(self.pointer.mouse.0);
            self.apply(mouse);
            if !self.pointer.hovering {
                self.set_rest_region();
            }
            // Its own new width can change the rail's scale. The width is settled now, so this
            // draws at most once more.
            self.sharpen_status();
        }
        self.publish_tray_spots();
    }

    /// Sends each tray icon gliding to its place next to the clock. While one is dragged, the
    /// others make room for it where it would land (`tray_gap`) and it stays hidden; a new
    /// icon, or one let go, fades in where it belongs.
    fn place_tray_icons(&mut self) {
        let dur = if self.visuals.assembling { 0 } else { self.cfg.dock_ms() };
        let c = self.gfx.compositor.clone();
        let density = self.status_density();
        let Some(st) = self.status.as_mut() else { return };
        let first = st.overflow as usize;
        let dragged = st.tray_drag.as_ref().filter(|d| d.2).map(|d| d.0.clone());
        let mut order: Vec<&String> = st.tray_keys.iter().filter(|k| Some(*k) != dragged.as_ref()).collect();
        if let Some(d) = st.tray_keys.iter().find(|k| Some(*k) == dragged.as_ref()) {
            let at = st.tray_gap.unwrap_or(order.len()).min(order.len());
            order.insert(at, d);
        }
        for (j, key) in order.into_iter().enumerate() {
            let (Some(z), Some(p)) = (st.zones.get(first + j), st.icons.get_mut(key)) else { continue };
            let x = crate::gfx::whole_pixel(z[0] + (z[1] - z[0] - p.shown) / 2.0, density);
            if dragged.as_ref() == Some(key) {
                if !p.hidden {
                    let _ = p.visual.StopAnimation(&HSTRING::from("Opacity"));
                    let _ = p.visual.SetOpacity(0.0);
                    p.hidden = true;
                }
            } else if p.fresh || p.hidden {
                snap(&p.props, "X", &mut p.x, x);
                fade_in(&c, &p.visual, dur);
                p.fresh = false;
                p.hidden = false;
            } else {
                glide(&c, &p.props, "X", &mut p.x, x, dur);
            }
        }
    }

    /// While a tray icon is dragged over the island at `x` (dock-window pixels): the place
    /// among the other icons where it would land, as `tray::move_to` will put it (before the
    /// first one whose middle is right of it). Off the island it keeps its own place.
    fn tray_gap_at(&self, x: f32, on_island: bool) -> Option<usize> {
        let st = self.status.as_ref()?;
        let (key, _, true) = st.tray_drag.as_ref()? else { return None };
        let first = st.overflow as usize;
        let own = st.tray_keys.iter().position(|k| k == key)?;
        if !on_island {
            return Some(own);
        }
        let others = st.tray_keys.iter().enumerate().filter(|(i, _)| *i != own);
        let mut at = 0;
        for (i, _) in others {
            let z = st.zones.get(first + i)?;
            if x < self.layout.status_left + (z[0] + z[1]) / 2.0 {
                return Some(at);
            }
            at += 1;
        }
        Some(at)
    }

    /// The screen behind the dock changed (liquid glass), or a pop-up asked for its copy:
    /// refresh the dock's copy, unless the dock is tucked away or hidden.
    pub fn on_liquid_frame(&mut self) {
        let away = self.visibility.stowed || self.visibility.hidden;
        if let Some(l) = self.visuals.liquid.as_mut() {
            l.on_frame(away);
        }
        self.sync_liquid();
        if (self.visibility.reveal_slide || self.visibility.reveal_show) && !self.visuals.liquid.as_ref().is_some_and(|l| l.stale()) {
            self.finish_reveal();
        }
    }

    /// Recover a missing initial capture on the health timer, independently of tray visibility.
    pub fn check_capture(&mut self) {
        self.sync_liquid();
        if self.visibility.stowed || self.visibility.hidden { return; }
        if let Some(capture) = self.visuals.liquid.as_mut().filter(|l| l.pending_first_frame()) {
            // A first notification can be missed while the dock is being created.
            crate::liquid::on_message(self.hwnd);
            capture.on_frame(false);
            if capture.pending_first_frame() {
                capture.set_paused(true);
                capture.set_paused(false);
            }
        }
    }

    /// Starts the copy of the screen over: nothing of the old one is kept.
    pub fn renew_capture(&mut self) {
        if let Some(l) = self.visuals.liquid.as_mut() {
            l.set_paused(true);
        }
        self.sync_liquid();
    }

    pub fn sync_liquid(&mut self) {
        let paused = (self.visibility.stowed || self.visibility.hidden) && !crate::liquid::popups_showing() && !crate::topbar::glass_showing(self.monitor);
        if let Some(l) = self.visuals.liquid.as_mut() {
            l.set_paused(paused);
        }
    }

    /// The zone to show lit: the clock while the calendar is open, the system icons while Quick
    /// Settings is (`after`: how many zones come before the system icons). Only on the dock of
    /// the display the panel is on.
    fn lit_zone(&self, after: usize) -> Option<usize> {
        let m = self.monitor;
        let here = |r: Option<RECT>| {
            r.is_some_and(|r| {
                let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                x >= m.left && x < m.right && y >= m.top && y < m.bottom
            })
        };
        if here(crate::calendar::open_at()) {
            Some(after + 1)
        } else if here(crate::quick::open_at()) {
            Some(after)
        } else {
            None
        }
    }

    pub fn on_status_timer(&mut self) {
        let Some(st) = self.status.as_mut() else { return };
        // Every few seconds: did you change which icons show next to the clock in Windows' Settings?
        st.promo_countdown = st.promo_countdown.saturating_sub(1);
        if st.promo_countdown == 0 {
            st.promo_countdown = 5;
            crate::tray::refresh_promotions_if_changed();
            crate::notes::recount();
        }
        let dot_changed = st.dot != (crate::notes::count() > 0);
        // (A panel closed while the dock was busy, say in a menu: it missed the redraw then.)
        let after = st.overflow as usize + st.tray_keys.len() + st.language as usize;
        let lit_was = st.lit;
        let now = crate::status::read();
        let lit_changed = self.lit_zone(after) != lit_was;
        if self.cfg.widgets.now_playing_volume {
            if let Some(i)=self.strip.slots.iter().position(|w|w.widget.id()==crate::widgets::WidgetId::Music) {
                self.strip.slots[i].widget.update(&self.cfg.widgets);
                self.redraw_widget(i);
            }
        }
        if now != self.sys || dot_changed || lit_changed {
            self.sys = now;
            self.redraw_status();
            self.update_label();
        }
        unsafe {
            SetTimer(self.hwnd, TIMER_STATUS, next_second(), None);
        }
    }

    /// Which zone of the status area is at (x, y) in dock-window pixels.
    pub(super) fn status_zone(&self, x: f32, y: f32) -> Option<usize> {
        let st = self.status.as_ref()?;
        let m = self.metrics();
        if y < m.win_h - m.plate_h {
            return None;
        }
        let u = x - self.layout.status_left;
        st.zones.iter().position(|z| u >= z[0] && u < z[1])
    }

    pub(super) fn zone_kind(&self, i: usize) -> Option<Zone> {
        let st = self.status.as_ref()?;
        let first = st.overflow as usize;
        let n = st.tray_keys.len();
        if i >= st.zones.len() {
            return None;
        }
        Some(if i < first {
            Zone::Overflow
        } else if i < first + n {
            Zone::Tray(st.tray_keys[i - first].clone())
        } else if st.language && i == first + n {
            Zone::Language
        } else if i == first + n + st.language as usize {
            Zone::System
        } else {
            Zone::Clock
        })
    }

    /// A zone's identity, name and reading, for the keyboard and screen readers.
    pub(super) fn a11y_zone(&self, i: usize) -> (String, String, String) {
        use crate::a11y::words;
        let tip = || self.status.as_ref().and_then(|s| s.tray_tips.get(i - s.overflow as usize).cloned()).unwrap_or_default();
        match self.zone_kind(i) {
            Some(Zone::Overflow) => ("overflow".into(), crate::lang::t(words::SHOW_HIDDEN_ICONS).into(), String::new()),
            Some(Zone::Tray(key)) => (format!("tray {key:?}"), tip(), String::new()),
            Some(Zone::Language) => ("language".into(), crate::lang::t(words::LANGUAGE).into(),
                self.sys.keyboards.as_ref().map(crate::language::Keyboards::tip).unwrap_or_default()),
            Some(Zone::System) => ("system".into(), crate::lang::t(words::NETWORK_SOUND_BATTERY).into(), self.sys.system_tip()),
            Some(Zone::Clock) => ("clock".into(), crate::lang::t(words::CLOCK).into(), self.sys.long_date.clone()),
            None => Default::default(),
        }
    }

    /// The tooltip for a zone.
    pub(super) fn zone_tip(&self, i: usize) -> String {
        match self.zone_kind(i) {
            Some(Zone::Overflow) => if crate::overflow::is_open() { String::new() } else { crate::lang::t("Show hidden icons").into() },
            Some(Zone::Tray(_)) => self.status.as_ref().and_then(|s| s.tray_tips.get(i - s.overflow as usize).cloned()).unwrap_or_default(),
            Some(Zone::Language) => self.sys.keyboards.as_ref().map(crate::language::Keyboards::tip).unwrap_or_default(),
            Some(Zone::System) => self.sys.system_tip(),
            Some(Zone::Clock) => self.sys.long_date.clone(),
            None => String::new(),
        }
    }

    /// A zone's centre in dock-window pixels.
    pub(super) fn zone_center(&self, i: usize) -> f32 {
        let z = self.status.as_ref().and_then(|s| s.zones.get(i).copied()).unwrap_or([0.0, 0.0]);
        self.layout.status_left + (z[0] + z[1]) / 2.0
    }

    /// A zone's centre on screen.
    fn zone_point(&self, i: usize) -> POINT {
        if self.cfg.layout.dock_edge.side() {
            let (r,_) = self.zone_screen_rect(i);
            return POINT { x:(r.left+r.right)/2, y:(r.top+r.bottom)/2 };
        }
        let m = self.metrics();
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        POINT { x: crate::gfx::screen_x(self.hwnd, &wr, self.zone_center(i) as i32), y: wr.top + (m.win_h - m.plate_h / 2.0) as i32 }
    }

    /// Screen bounds of the glass replaced by search.
    pub fn search_anchor(&self) -> (RECT, f32, HWND, Config) {
        let m = self.metrics();
        let mut wr = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
        let drift=self.rest_offset();
        let bottom = wr.top + (m.win_h+drift.Y).round() as i32;
        let (l, r) = self.rest.plate_edges(false);
        let (l,r)=(l.round()+drift.X,r.round()+drift.X);
        let (a, b) = (crate::gfx::screen_x(self.hwnd, &wr, l as i32), crate::gfx::screen_x(self.hwnd, &wr, r as i32));
        let plate = RECT { left: a.min(b), right: a.max(b),
            bottom, top: bottom - m.plate_h as i32 };
        if self.cfg.layout.dock_edge.side() {
            let mut cfg=self.cfg.clone();
            cfg.search.floating=true;
            let cx=(self.monitor.left+self.monitor.right)/2;
            let top=self.monitor.top+(self.monitor.bottom-self.monitor.top)/4;
            return (RECT{left:cx-250,right:cx+250,top,bottom:top+m.plate_h as i32},m.s,self.hwnd,cfg);
        }
        (plate, m.s, self.hwnd, self.cfg.clone())
    }

    fn zone_screen_rect(&self, i: usize) -> (RECT, i32) {
        let m = self.metrics();
        let z = self.status.as_ref().and_then(|s| s.zones.get(i).copied()).unwrap_or([0.0, 0.0]);
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        let top = wr.top + (m.win_h - m.plate_h) as i32;
        if self.cfg.layout.dock_edge.side() {
            let zone = self.screen_rect(wr, RECT { left:(self.layout.status_left+z[0]) as i32,
                right:(self.layout.status_left+z[1]) as i32,top:top-wr.top,bottom:m.win_h as i32 });
            return (zone,self.monitor.bottom);
        }
        let (a, b) = (crate::gfx::screen_x(self.hwnd, &wr, (self.layout.status_left + z[0]) as i32), crate::gfx::screen_x(self.hwnd, &wr, (self.layout.status_left + z[1]) as i32));
        let left = a.min(b);
        (RECT { left, top, right: left + (z[1] - z[0]) as i32, bottom: top + m.plate_h as i32 }, top)
    }

    /// Flyouts lift from the top edge of the status pill.
    fn zone_shape(&self, i: usize) -> (RECT, f32) {
        let (zone,top)=self.zone_screen_rect(i);
        if self.cfg.layout.dock_edge.side() {return (zone,6.*self.scale);}
        let line=crate::menu::top_line(zone.left,zone.right,top,self.scale);
        (line,(line.bottom-line.top) as f32/2.)
    }

    /// Mouse moved: highlight the zone under it.
    pub(super) fn update_status_hover(&mut self, x: f32, y: f32) {
        let zone = if self.pointer.hovering { self.status_zone(x, y) } else { None };
        let Some(st) = self.status.as_mut() else { return };
        if st.hover == zone {
            return;
        }
        let slide = self.cfg.animation.hover_glide && !crate::motion::reduced() && st.hover.is_some() && zone.is_some();
        if let Ok(animations) = self.gfx.implicit_animations(if crate::motion::reduced() { 0 } else { self.cfg.dock_ms() }) {
            // Coming or going, it fades in place; only between two zones does it glide.
            if !slide {
                for prop in ["Offset", "Size", "Scale"] {
                    let _ = animations.Remove(&HSTRING::from(prop));
                }
            }
            let _ = st.highlight.SetImplicitAnimations(&animations);
        }
        st.hover = zone;
        if st.pressed != zone {
            st.pressed = None;
        }
        if let Some(i) = zone {
            if let Some(Zone::Tray(key)) = self.zone_kind(i) {
                crate::tray::click(&key, crate::tray::Click::Hover, self.zone_point(i));
            }
        }
        self.redraw_status();
    }

    /// Left button pressed on the status area: show it pressed. Returns false if not on it.
    pub(super) fn status_press(&mut self, x: f32, y: f32) -> bool {
        let zone = self.status_zone(x, y);
        if zone.is_none() {
            return false;
        }
        let tray_key = match zone.and_then(|i| self.zone_kind(i)) {
            Some(Zone::Tray(key)) => Some(key),
            _ => None,
        };
        if let Some(st) = self.status.as_mut() {
            st.pressed = zone;
            // A tray icon can be dragged off the island into the hidden icons.
            st.tray_drag = tray_key.map(|k| (k, (x, y), false));
            if st.tray_drag.is_some() {
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
        }
        self.redraw_status();
        true
    }

    /// Mouse moved with a tray icon held down. Returns true while it's being dragged.
    pub(super) fn tray_drag_move(&mut self, x: f32, y: f32) -> bool {
        let s = self.metrics().s;
        let Some(st) = self.status.as_mut() else { return false };
        let Some((key,start, active)) = st.tray_drag.as_mut() else { return false };
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        if !*active {
            if (x - start.0).hypot(y - start.1) < 6.0 * s {
                return false;
            }
            *active = true;
            if let Some(img) = crate::tray::image(key) {
                // Home is where it was picked up (it glides back there if the drop doesn't count).
                let mut wr = RECT::default();
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut wr);
                }
                let (x,y) = match self.cfg.layout.dock_edge {
                    config::Edge::Left => ((wr.right-wr.left) as f32-start.1,start.0),
                    config::Edge::Right => (start.1,start.0),
                    _ => *start,
                };
                let home = POINT { x: crate::gfx::screen_x(self.hwnd, &wr, x as i32), y: wr.top + y as i32 };
                crate::ghost::show(&img, home, pt);
            }
            st.pressed = None;
            st.hover = None;
            // Its place stays open for it until it moves elsewhere.
            let gap = self.tray_gap_at(x, false);
            if let Some(st) = self.status.as_mut() {
                st.tray_gap = gap;
            }
            self.redraw_status();
            return true;
        }
        crate::ghost::move_to(pt);
        // Over the "^" (hidden icons): it lights up, as dropping there hides the icon.
        let over = self.status_zone(x, y).filter(|&i| matches!(self.zone_kind(i), Some(Zone::Overflow)));
        // Over the island, the other icons make room where it would land.
        let gap = self.tray_gap_at(x, over.is_none() && self.on_island(x, y));
        if let Some(st) = self.status.as_mut() {
            let moved = st.tray_gap != gap;
            st.tray_gap = gap;
            if st.hover != over {
                st.hover = over;
                self.redraw_status();
            } else if moved {
                self.place_tray_icons();
            }
        }
        true
    }

    /// (x, y), in dock-window pixels, is on the clock-and-tray island.
    fn on_island(&self, x: f32, y: f32) -> bool {
        let m = self.metrics();
        x >= self.layout.status_left && x <= self.layout.outer_right && y >= m.win_h - m.plate_h && y <= m.win_h
    }

    /// Button released after dragging a tray icon: dropped off the island, it joins the hidden
    /// icons. Returns false if no icon was being dragged.
    pub(super) fn tray_drag_drop(&mut self, x: f32, y: f32) -> bool {
        let Some((key, _, active)) = self.status.as_mut().and_then(|s| s.tray_drag.take()) else { return false };
        if !active {
            unsafe {
                let _ = ReleaseCapture();
            }
            return false;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        let on_island = self.on_island(x, y);
        let on_chevron = self.status_zone(x, y).is_some_and(|i| matches!(self.zone_kind(i), Some(Zone::Overflow)));
        // Dropped on the island: it moves to where it was dropped. On the "^" or off the
        // island: into the hidden icons (like on Windows' taskbar).
        crate::ghost::drop(true);
        if let Some(st) = self.status.as_mut() {
            st.pressed = None;
            st.hover = None;
            st.tray_gap = None;
        }
        if on_island && !on_chevron {
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.hwnd, &mut wr);
            }
            let side = self.cfg.layout.dock_edge.side();
            let coordinate = if side {wr.top+(x*self.rail_scale) as i32} else {crate::gfx::screen_x(self.hwnd,&wr,x as i32)};
            crate::tray::move_to(&key, coordinate,side);
        } else {
            crate::tray::set_promoted(&key, false);
            self.on_mouse_leave();
        }
        self.redraw_status();
        true
    }

    /// Left button released: a click if it's still on the zone it was pressed on.
    pub(super) fn status_release(&mut self, x: f32, y: f32) -> bool {
        let Some(pressed) = self.status.as_mut().and_then(|s| s.pressed.take()) else { return false };
        self.redraw_status();
        if self.status_zone(x, y) == Some(pressed) {
            self.status_click(x, y, false);
        }
        true
    }

    /// A click on the status area. Returns false if (x, y) isn't on it.
    pub(super) fn status_click(&mut self, x: f32, y: f32, right: bool) -> bool {
        let Some(i) = self.status_zone(x, y) else { return false };
        let at = self.zone_point(i);
        let (zone, dock_top) = self.zone_screen_rect(i);
        match self.zone_kind(i) {
            Some(Zone::Overflow) => {
                self.on_mouse_leave();
                let (from, from_r) = self.zone_shape(i);
                crate::overflow::toggle(&self.gfx.engine(), zone, dock_top, from, from_r);
                self.redraw_status();
            }
            Some(Zone::Tray(key)) if right => {
                self.on_mouse_leave();
                crate::traymenu::right_click(&self.gfx.engine(), self.hwnd, &key, at, (zone.left + zone.right) / 2, dock_top, false);
            }
            Some(Zone::Tray(key)) => crate::tray::click(&key, crate::tray::Click::Left, at),
            Some(Zone::Language) if right => self.small_menu(&[
                (crate::lang::t("Keyboard and language settings"), "ms-settings:regionlanguage"),
                (crate::lang::t("Typing settings"), "ms-settings:typing"),
            ]),
            Some(Zone::Language) => self.language_menu((zone.left + zone.right) / 2),
            Some(Zone::System) if !right => {
                self.on_mouse_leave();
                let (from, from_r) = self.zone_shape(i);
                crate::quick::toggle(&self.gfx.engine(), zone, dock_top, from, from_r);
                self.redraw_status();
            }
            Some(Zone::Clock) if !right => {
                self.on_mouse_leave();
                let (from, from_r) = self.zone_shape(i);
                crate::calendar::toggle(&self.gfx.engine(), zone, dock_top, from, from_r);
                self.redraw_status();
            }
            Some(Zone::System) => self.small_menu(&[
                (crate::lang::t("Sound settings"), "ms-settings:sound"),
                (crate::lang::t("Volume mixer"), "ms-settings:apps-volume"),
                (crate::lang::t("Network and internet settings"), "ms-settings:network"),
                (crate::lang::t("Power and battery settings"), "ms-settings:powersleep"),
            ]),
            Some(Zone::Clock) => self.small_menu(&[
                (crate::lang::t("Adjust date and time"), "ms-settings:dateandtime"),
                (crate::lang::t("Notification settings"), "ms-settings:notifications"),
                (crate::lang::t("Task Manager"), "taskmgr.exe"),
                (crate::lang::t("Show desktop"), "desktop"),
            ]),
            None => return false,
        }
        true
    }

    /// The keyboard languages, to switch to another.
    fn language_menu(&mut self, centre_x: i32) {
        use crate::menu::{Entry, Lead};
        let Some(keyboards) = crate::language::read() else { return };
        self.on_mouse_leave();
        let mut entries: Vec<Entry> = keyboards.all.iter().enumerate().map(|(i, k)| Entry::Source { id: i + 1, lead: Lead::Code(k.code.clone()), title: k.language.clone(), detail: k.keyboard.clone(), on: i == keyboards.at }).collect();
        entries.push(Entry::Footer { id: usize::MAX, text: crate::lang::t("More keyboard settings").into() });
        match self.run_menu(entries, Some(centre_x), None) {
            Some(usize::MAX) => crate::language::open_settings(),
            Some(k) => crate::language::switch(&keyboards.all, k - 1),
            None => {}
        }
        if !self.pointer.hovering {
            self.schedule_tuck();
        }
    }

    /// Another keyboard language is in use, or another app is in front.
    pub fn keyboard_changed(&mut self) {
        if self.status.is_none() {
            return;
        }
        let now = crate::status::read();
        if now.keyboards != self.sys.keyboards {
            self.sys = now;
            self.redraw_status();
            self.update_label();
        }
    }

    /// A short menu of Windows pages to open.
    fn small_menu(&mut self, entries: &[(&str, &str)]) {
        self.on_mouse_leave();
        let chosen = {
            let e = entries.iter().enumerate().map(|(k, (text, _))| crate::menu::Entry::item(k + 1, text, None)).collect();
            self.run_menu(e, None, None).unwrap_or(0)
        };
        if let Some((_, target)) = chosen.checked_sub(1).and_then(|k| entries.get(k)) {
            if *target == "desktop" {
                show_desktop();
            } else {
                crate::tiles::open_page(target);
            }
        }
        if !self.pointer.hovering {
            self.schedule_tuck();
        }
    }

    /// Mouse wheel over the network/sound/battery icons: volume up or down. Over a widget too
    /// narrow for all it has: on to the next of them (rolling the wheel back, the one before).
    pub fn on_wheel(&mut self, x: f32, y: f32, delta: i16) {
        let (x,y) = self.local(x,y);
        if delta != 0 && self.strip.held.is_none() {
            if let Some((i, _)) = self.widget_at(x, y) {
                let (steps, left) = crate::widgets::slot::wheel_steps(self.strip.wheel_acc, delta as i32);
                self.strip.wheel_acc = left;
                // (With everything on show, the wheel does nothing at all.)
                if steps != 0 && self.strip.slots[i].widget.scroll(steps) {
                    let k = self.metrics().s;
                    self.knock(i, 0.0, steps.clamp(-2, 2) as f32 * 16.0 * k);
                    self.strip.slots[i].scroll_dir = steps.signum();
                    if self.redraw_widget(i) {
                        self.relayout_islands();
                    }
                    // Kept: it's the first from now on, and after a restart.
                    let w = &self.strip.slots[i].widget;
                    if let Some(first) = w.first_item() {
                        let key = w.id().key().to_string();
                        self.edit_config(|c| { c.widgets.widget_first.insert(key, first); });
                    }
                    // What's under the mouse now, and its label.
                    self.strip.slots[i].hover = None;
                    self.update_widget_hover(x, y);
                    self.update_label();
                }
                return;
            }
            self.strip.wheel_acc = 0;
        }
        if let Some(i) = self.status_zone(x, y) {
            if self.zone_kind(i) == Some(Zone::System) {
                crate::status::change_volume(delta as f32 / 120.0 * 0.02);
                self.sys = crate::status::read();
                self.redraw_status();
                self.update_label();
            }
        }
    }

    /// Tells the tray where each icon is on screen (apps may ask, to place popups).
    pub(super) fn publish_tray_spots(&self) {
        let Some(st) = self.status.as_ref() else { return };
        let m = self.metrics();
        let mut wr = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut wr) }.is_err() {
            return;
        }
        let top = wr.top + (m.win_h - m.plate_h) as i32;
        let spot = |z: &[f32; 2]| {
            if self.cfg.layout.dock_edge.side() {
                return self.screen_rect(wr,RECT {left:(self.rest.status_left+z[0]) as i32, right:(self.rest.status_left+z[1]) as i32,
                    top:top-wr.top,bottom:m.win_h as i32});
            }
            let (a, b) = (crate::gfx::screen_x(self.hwnd, &wr, (self.rest.status_left + z[0]) as i32), crate::gfx::screen_x(self.hwnd, &wr, (self.rest.status_left + z[1]) as i32));
            let l = a.min(b);
            RECT { left: l, top, right: l + (z[1] - z[0]) as i32, bottom: top + m.plate_h as i32 }
        };
        let first = st.overflow as usize;
        let mut spots: Vec<(String, RECT)> = st.tray_keys.iter().zip(&st.zones[first..]).map(|(k, z)| (k.clone(), spot(z))).collect();
        // Icons in the overflow: apps asking get the "^" button (as with the taskbar).
        if st.overflow {
            let chevron = spot(&st.zones[0]);
            for t in crate::tray::visible().into_iter().filter(|t| !t.promoted) {
                spots.push((t.key, chevron));
            }
        }
        crate::tray::set_spots(spots);
        // On a side, this dock is the taskbar apps should open their flyouts beside.
        let bar = match self.cfg.layout.dock_edge {
            config::Edge::Bottom => None,
            edge => {
                let thick = (m.plate_h + self.margin_px() + 4. * m.s).ceil() as i32;
                let mon = self.monitor;
                Some(if edge == config::Edge::Left {
                    (windows::Win32::UI::Shell::ABE_LEFT, RECT { right: mon.left + thick, ..mon })
                } else {
                    (windows::Win32::UI::Shell::ABE_RIGHT, RECT { left: mon.right - thick, ..mon })
                })
            }
        };
        crate::tray::set_side_bar(bar);
        crate::tray::trace(|| format!("status: edge={:?} dpi_scale={} m.s={} plate_h={} rail_scale={} win={},{},{},{} spots={:?}",
            self.cfg.layout.dock_edge, self.scale, m.s, m.plate_h, self.rail_scale, wr.left, wr.top, wr.right, wr.bottom,
            spots_log(&st.tray_keys, &st.zones)));
    }
}

/// Tray keys and their zones, for the tray log.
fn spots_log(keys: &[String], zones: &[[f32; 2]]) -> String {
    format!("{} keys, zones {:?}", keys.len(), zones)
}
