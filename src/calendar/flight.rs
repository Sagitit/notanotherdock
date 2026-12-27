//! A notification card swiped out of its place gets a window of its own, so it's whole however
//! far it goes: the panel's picture ends at the panel's edge. Its picture and glass are made
//! once; after that the window only moves and fades.

use super::*;
use crate::gfx::Shard;

pub(super) struct Flight {
    carry: crate::quick::Carry,
    surface: CompositionDrawingSurface,
    /// What's drawn on it: which notification, how big, in which look and theme.
    drawn: Option<(u32, i32, i32, bool, bool)>,
}

impl Calendar {
    /// Puts every card that's out of its place in its own window, and hides the others.
    pub(super) fn fly(&self) {
        let mut flights = self.flights.borrow_mut();
        let mut used = 0;
        if self.open {
            for (i, r, fade) in self.card_layout() {
                let Some(note) = self.notes.get(i) else { continue };
                if fade <= 0.001 || !self.flies(note.id) {
                    continue;
                }
                if used == flights.len() {
                    match self.new_flight() {
                        Ok(f) => flights.push(f),
                        Err(e) => {
                            crate::health::log(&format!("no window for a swiped card: {}", e.message()));
                            break;
                        }
                    }
                }
                if let Err(e) = self.show_flight(&mut flights[used], i, note, r, fade) {
                    crate::health::log(&format!("a swiped card couldn't be drawn: {}", e.message()));
                }
                used += 1;
            }
        }
        for f in flights.iter_mut().skip(used) {
            if f.drawn.take().is_some() {
                f.carry.hide();
            }
        }
    }

    /// Every flying card is put away (the panel is closing).
    pub(super) fn ground(&self) {
        for f in self.flights.borrow_mut().iter_mut() {
            f.drawn = None;
            f.carry.hide();
        }
    }

    fn new_flight(&self) -> Result<Flight> {
        let surface = self.gfx.new_surface(1.0, 1.0)?;
        let carry = crate::quick::Carry::new(&self.gfx.engine, self.hwnd, &surface)?;
        Ok(Flight { carry, surface, drawn: None })
    }

    fn show_flight(&self, f: &mut Flight, i: usize, note: &Note, r: D2D_RECT_F, fade: f32) -> Result<()> {
        let s = self.s;
        let (dark, _) = crate::settings::popup_theme();
        // (Room for the × on its corner and the edge of its glass.)
        let edge = (12.0 * s).ceil();
        let (w, h) = ((r.right - r.left + edge * 2.0).ceil() as i32, (r.bottom - r.top + edge * 2.0).ceil() as i32);
        let key = (note.id, w, h, self.soft, dark);
        if f.drawn != Some(key) {
            f.surface.Resize(SizeInt32 { Width: w, Height: h })?;
            let interop: ICompositionDrawingSurfaceInterop = f.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            unsafe {
                ctx.SetDpi(96.0, 96.0);
                ctx.SetTransform(&Matrix3x2::translation(off.x as f32 - (r.left - edge), off.y as f32 - (r.top - edge)));
                ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            }
            let glass: Result<Vec<Shard>> = if self.soft {
                self.soft_flying(&ctx, i, note, r, dark)
            } else {
                // The panel's own colour under it: there's no panel behind it out there.
                let t = crate::gfx::panel_tint(crate::material::Part::NotificationCenter, dark);
                let back = D2D1_COLOR_F { r: t.R as f32 / 255.0, g: t.G as f32 / 255.0, b: t.B as f32 / 255.0, a: 0.97 };
                unsafe {
                    let brush = ctx.CreateSolidColorBrush(&back, None)?;
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: 6.0 * s, radiusY: 6.0 * s }, &brush);
                }
                self.flat_note(&ctx, i, note, r, 1.0, false, dark).map(|()| Vec::new())
            };
            drawing.end()?;
            let mut glass = glass?;
            for p in &mut glass {
                let (x, y) = (edge - r.left, edge - r.top);
                p.rect = D2D_RECT_F { left: p.rect.left + x, top: p.rect.top + y, right: p.rect.right + x, bottom: p.rect.bottom + y };
            }
            let mut shards = f.carry.shards.borrow_mut();
            if self.soft {
                shards.dress(&f.carry.gfx, &crate::config::Config::load().0, s);
                shards.show(&f.carry.gfx, &f.carry.root, &glass);
            } else {
                shards.clear();
            }
            f.drawn = Some(key);
        }
        f.carry.root.SetOpacity(fade)?;
        let panel = self.stage.panel();
        let left = if crate::gfx::is_mirrored(self.hwnd) { panel.right - (r.right + edge).round() as i32 } else { panel.left + (r.left - edge).round() as i32 };
        f.carry.place((left, panel.top + (r.top + self.shift() - edge).round() as i32), (w, h));
        Ok(())
    }
}
