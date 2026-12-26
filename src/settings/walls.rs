//! The Wallpapers page: the big picture with its buttons, the collections and the small pictures.

use super::*;
use crate::wallpapers as wp;

/// What a row of the page draws instead of words.
#[derive(Clone)]
pub(super) enum Wall {
    Hero,
    /// The collections to show: id and name.
    Chips(Vec<(String, String)>),
    /// Wallpapers by id.
    Tiles(Vec<String>),
}

// The big picture's parts, as `Hit::Sample`s (under them: the screens).
const SET: usize = 100;
const HEART: usize = 101;
pub(super) const PICTURE: usize = 102;

const GAP: f32 = 12.0;
const NAME: f32 = 28.0;
const TILE: f32 = 156.0;
const CHIP: f32 = 30.0;

struct Parts {
    /// The room for the picture, and the picture in it (narrower for a tall screen).
    frame: D2D_RECT_F,
    picture: D2D_RECT_F,
    name: D2D_RECT_F,
    info: D2D_RECT_F,
    screens: D2D_RECT_F,
    button: D2D_RECT_F,
    heart: D2D_RECT_F,
}

/// What moves on the page, from how it looked to how it's set now.
pub(super) struct Motion {
    /// The screens' pill (in screens from the left), the picture's shape and the part of it on
    /// show: each where it is and how fast it's going.
    screen: (f32, f32),
    shape: (f32, f32),
    pan: (f32, f32),
    /// The big pictures on top of each other, the newest last, and how much of each shows.
    pictures: Vec<(String, f32)>,
    /// The collections' pill, from the card's corner: left, top, right, bottom.
    chip: [(f32, f32); 4],
    tab: String,
    /// How much of the small pictures shows, after another collection is picked.
    tiles: f32,
}

/// How long one picture takes to fade into the next, and the small pictures to come in (ms).
const FADE_MS: f32 = 200.0;

/// Another big picture to show: it fades in over what's there. Going back to the one just left
/// turns the fade around from where it is.
fn turn_to(pictures: &mut Vec<(String, f32)>, id: &str) {
    match pictures.as_slice() {
        [.., (top, _)] if top == id => {}
        [(under, _), (top, shows)] if under == id => {
            *pictures = vec![(top.clone(), 1.0), (id.into(), 1.0 - shows)];
        }
        _ => {
            pictures.push((id.into(), 0.0));
            if pictures.len() > 3 {
                pictures.remove(1);
            }
        }
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// One step of a value on its way to `to` on the tabs' spring. True while it's still moving.
fn step(v: &mut (f32, f32), to: f32, dt: f32, near: f32) -> bool {
    let (short, speed) = glide(v.0 - to, v.1, dt.min(20.0));
    if short.abs() < near && speed.abs() < near / 10.0 {
        *v = (to, 0.0);
        false
    } else {
        *v = (to + short, speed);
        true
    }
}

impl Settings {
    /// Nothing slides: Windows' animations are off, or the dock's own are reduced.
    pub(super) fn wall_still(&self) -> bool {
        self.document.cfg.animation.reduce_motion || !crate::motion::windows_animates()
    }

    /// Where the collections' pill belongs, from its card's corner.
    fn chip_at(&self) -> Option<[f32; 4]> {
        let p = self.rows.placed.iter().find(|p| p.row.key == "wp_chips")?;
        let Kind::Wall(Wall::Chips(chips)) = &p.row.kind else { return None };
        let k = chips.iter().position(|c| c.0 == self.rows.tab)?;
        let r = *self.chip_rects(p.card, chips).get(k)?;
        Some([r.left - p.card.left, r.top - p.card.top, r.right - p.card.left, r.bottom - p.card.top])
    }

    /// The page has just been laid out: takes note of what changed, and sets it moving.
    pub(super) fn wall_follow(&mut self) {
        if self.navigation.page != WALLPAPERS_PAGE {
            self.motion.wall = None;
            return;
        }
        let Some(hero) = self.rows.hero.as_ref() else { return };
        let chip = self.chip_at();
        let still = self.wall_still();
        match self.motion.wall.as_mut().filter(|_| !still) {
            Some(m) => {
                turn_to(&mut m.pictures, &hero.id);
                // (A dragged picture stays under the pointer.)
                if self.input.pan.is_some() {
                    m.pan = (hero.pan, 0.0);
                }
                if m.tab != self.rows.tab {
                    m.tab.clone_from(&self.rows.tab);
                    m.tiles = 0.0;
                }
                if let Some(chip) = chip
                    && m.chip[2].0 == 0.0
                {
                    m.chip = chip.map(|v| (v, 0.0));
                }
            }
            None => {
                self.motion.wall = Some(Motion {
                    screen: (hero.screen as f32, 0.0),
                    shape: (hero.shape, 0.0),
                    pan: (hero.pan, 0.0),
                    pictures: vec![(hero.id.clone(), 1.0)],
                    chip: chip.unwrap_or_default().map(|v| (v, 0.0)),
                    tab: self.rows.tab.clone(),
                    tiles: 1.0,
                });
            }
        }
        if !still {
            self.start_anim();
        }
    }

    /// One frame of it: the rows to paint again, and whether there's more to come.
    pub(super) fn wall_tick(&mut self, dt: f32) -> (Vec<&'static str>, bool) {
        let mut moved = Vec::new();
        let (w, h, _) = self.hero_size(self.column().1);
        let chip = self.chip_at();
        let Some(hero) = self.rows.hero.as_ref() else { return (moved, false) };
        let Some(m) = self.motion.wall.as_mut() else { return (moved, false) };
        let mut busy = false;
        let before = (m.screen.0, m.shape.0, m.pan.0, m.pictures.last().map_or(1.0, |p| p.1));
        busy |= step(&mut m.screen, hero.screen as f32, dt, 0.002);
        busy |= step(&mut m.shape, hero.shape, dt, 0.002);
        busy |= step(&mut m.pan, hero.pan, dt, 0.002);
        // The new picture fades in once it's here (its arrival wakes the page again).
        let key = |id: &str| (id.to_string(), w.round() as u32, h.round() as u32);
        if let Some(top) = m.pictures.last_mut()
            && top.1 < 1.0
            && self.art.walls.borrow().contains_key(&key(&top.0))
        {
            top.1 = (top.1 + dt / FADE_MS).min(1.0);
            busy |= top.1 < 1.0;
        }
        if m.pictures.last().is_some_and(|p| p.1 >= 1.0) {
            m.pictures.drain(..m.pictures.len() - 1);
        }
        if before != (m.screen.0, m.shape.0, m.pan.0, m.pictures.last().map_or(1.0, |p| p.1)) {
            moved.push("wp_hero");
        }
        if let Some(chip) = chip {
            let was = m.chip;
            for (v, to) in m.chip.iter_mut().zip(chip) {
                busy |= step(v, to, dt, 0.3);
            }
            if was != m.chip {
                moved.push("wp_chips");
            }
        }
        if m.tiles < 1.0 {
            m.tiles = (m.tiles + dt / FADE_MS).min(1.0);
            busy |= m.tiles < 1.0;
            moved.extend(["wp_new", "wp_all"]);
        }
        (moved, busy)
    }

    fn inset(&self) -> f32 {
        if self.soft() { soft::INSET * self.s } else { 0.0 }
    }

    /// The big picture's box and height on a card `width` wide.
    fn hero_size(&self, width: f32) -> (f32, f32, bool) {
        let s = self.s;
        let room = width - 2.0 * self.inset();
        let beside = room >= 520.0 * s;
        let w = if beside { (room * 0.58).round() } else { room };
        (w, (w * 9.0 / 16.0).round(), beside)
    }

    fn hero_parts(&self, card: D2D_RECT_F, shape: f32) -> Parts {
        let s = self.s;
        let (w, h, beside) = self.hero_size(card.right - card.left);
        let (x, y) = (card.left + self.inset(), card.top + 12.0 * s);
        let frame = rect(x, y, x + w, y + h);
        let narrow = (h * shape).round().min(w);
        let picture = rect(x + ((w - narrow) / 2.0).round(), y, x + ((w - narrow) / 2.0).round() + narrow, y + h);
        let right = card.right - self.inset();
        let (left, top) = if beside { (frame.right + 18.0 * s, y + (h / 2.0 - 78.0 * s).max(0.0)) } else { (x, frame.bottom + 14.0 * s) };
        let screens = rect(left, top + 56.0 * s, right, top + 86.0 * s);
        let button = rect(left, top + 98.0 * s, left + (right - left - 46.0 * s).min(170.0 * s), top + 132.0 * s);
        Parts {
            frame,
            picture,
            name: rect(left, top - 8.0 * s, right, top + 30.0 * s),
            info: rect(left, top + 30.0 * s, right, top + 50.0 * s),
            screens,
            button,
            heart: rect(button.right + 10.0 * s, button.top, button.right + 44.0 * s, button.bottom),
        }
    }

    /// Where each collection's button sits, wrapping like words.
    fn chip_rects(&self, card: D2D_RECT_F, chips: &[(String, String)]) -> Vec<D2D_RECT_F> {
        let s = self.s;
        let Some(f) = self.art.fonts.as_ref() else { return Vec::new() };
        let (left, right) = (card.left + self.inset(), card.right - self.inset());
        let (mut x, mut y) = (left, card.top + 6.0 * s);
        chips
            .iter()
            .map(|(_, name)| {
                let key = (name.clone(), self.soft(), s.to_bits());
                let measured = *self.art.names.borrow_mut().entry(key).or_insert_with(|| self.text_width(name, &f.body));
                let w = (measured + 28.0 * s).ceil();
                if x > left && x + w > right {
                    x = left;
                    y += (CHIP + 6.0) * s;
                }
                let r = rect(x, y, x + w, y + CHIP * s);
                x += w + 6.0 * s;
                r
            })
            .collect()
    }

    /// How many small pictures go side by side on a card `width` wide, and each one's size.
    fn tile_grid(&self, width: f32) -> (usize, f32, f32) {
        let s = self.s;
        let room = width - 2.0 * self.inset();
        let across = (((room + GAP * s) / ((TILE + GAP) * s)) as usize).max(2);
        let w = ((room + GAP * s) / across as f32 - GAP * s).floor();
        (across, w, (w * 9.0 / 16.0).round())
    }

    fn tile_rect(&self, card: D2D_RECT_F, k: usize) -> D2D_RECT_F {
        let s = self.s;
        let (across, w, h) = self.tile_grid(card.right - card.left);
        let x = card.left + self.inset() + (k % across) as f32 * (w + GAP * s);
        let y = card.top + 8.0 * s + (k / across) as f32 * (h + NAME * s);
        rect(x, y, x + w, y + h)
    }

    pub(super) fn wall_height(&self, wall: &Wall, width: f32) -> f32 {
        let s = self.s;
        let card = rect(0.0, 0.0, width, 0.0);
        match wall {
            Wall::Hero => {
                let (_, h, beside) = self.hero_size(width);
                let tall = self.rows.hero.as_ref().is_some_and(|h| h.tallest < 1.7);
                h + if beside { 24.0 } else { 172.0 } * s + if tall { 20.0 * s } else { 0.0 }
            }
            Wall::Chips(chips) => self.chip_rects(card, chips).last().map_or(0.0, |r| r.bottom + 10.0 * s),
            Wall::Tiles(ids) => {
                let (across, _, h) = self.tile_grid(width);
                (ids.len().div_ceil(across) as f32 * (h + NAME * s) + 10.0 * s).round()
            }
        }
    }

    /// The `k`th thing to press on a row drawn at `card`.
    fn wall_part(&self, wall: &Wall, card: D2D_RECT_F, k: usize) -> Option<D2D_RECT_F> {
        let s = self.s;
        match wall {
            Wall::Hero => {
                let hero = self.rows.hero.as_ref()?;
                let parts = self.hero_parts(card, hero.shape);
                match k {
                    SET => hero.can_set.then_some(parts.button),
                    HEART => Some(parts.heart),
                    // (Only a picture wider than the screen has anything to drag to.)
                    PICTURE => (hero.shape < 1.7).then_some(parts.picture),
                    k if k < hero.screens.len() && hero.screens.len() > 1 => {
                        let each = (parts.screens.right - parts.screens.left).min(300.0 * s) / hero.screens.len() as f32;
                        let x = parts.screens.left + k as f32 * each;
                        Some(rect(x, parts.screens.top, x + each, parts.screens.bottom))
                    }
                    _ => None,
                }
            }
            Wall::Chips(chips) => self.chip_rects(card, chips).get(k).copied(),
            Wall::Tiles(ids) => (k < ids.len()).then(|| {
                let r = self.tile_rect(card, k);
                rect(r.left, r.top, r.right, r.bottom + (NAME - 6.0) * s)
            }),
        }
    }

    pub(super) fn wall_hit(&self, i: usize, wall: &Wall, card: D2D_RECT_F, x: f32, y: f32) -> Option<Hit> {
        let count = match wall {
            Wall::Hero => PICTURE + 1,
            Wall::Chips(c) => c.len(),
            Wall::Tiles(t) => t.len(),
        };
        // (Each collection's place depends on those before it: laid out once, not once each.)
        if let Wall::Chips(chips) = wall {
            return self.chip_rects(card, chips).iter().position(|r| inside(r, x, y)).map(|k| Hit::Sample(i, k));
        }
        (0..count).find(|&k| self.wall_part(wall, card, k).is_some_and(|r| inside(&r, x, y))).map(|k| Hit::Sample(i, k))
    }

    pub(super) fn wall_press(&mut self, wall: &Wall, k: usize) {
        match wall {
            Wall::Hero => match k {
                SET => wp::set_picked(),
                HEART => wp::toggle_saved(),
                PICTURE => {}
                k => wp::set_screen(k),
            },
            Wall::Chips(chips) => {
                if let Some((id, _)) = chips.get(k) {
                    wp::set_tab(id);
                }
            }
            Wall::Tiles(ids) => {
                if let Some(id) = ids.get(k) {
                    wp::pick(id);
                    // Up to where it's shown large.
                    self.navigation.scroll_to = 0.0;
                    self.start_anim();
                }
            }
        }
        self.draw();
    }

    /// A tall screen's picture dragged from `from` (the pointer and the part shown then) to `x`.
    pub(super) fn wall_drag(&mut self, from: (f32, f32), x: f32) {
        let Some(hero) = self.rows.hero.as_ref() else { return };
        let (_, h, _) = self.hero_size(self.column().1);
        // What the screen doesn't show, at the big picture's size.
        let spare = (h * 16.0 / 9.0 - h * hero.shape).max(1.0);
        wp::drag_to(from.1 - (x - from.0) / spare);
        self.draw();
    }

    /// The small picture of `id` for a box of `r`'s size, once it's here.
    fn wall_bitmap(&self, ctx: &ID2D1DeviceContext, id: &str, r: D2D_RECT_F) -> Option<ID2D1Bitmap1> {
        let (w, h) = ((r.right - r.left).round() as u32, (r.bottom - r.top).round() as u32);
        let key = (id.to_string(), w, h);
        if let Some(b) = self.art.walls.borrow().get(&key) {
            return Some(b.clone());
        }
        let pixels = wp::picture(id, w, h)?;
        let size = D2D_SIZE_U { width: pixels.w, height: pixels.h };
        let bitmap = unsafe {
            ctx.CreateBitmap(size, Some(pixels.pixels.as_ptr().cast()), pixels.w * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE)).ok()?
        };
        self.art.walls.borrow_mut().insert(key, bitmap.clone());
        Some(bitmap)
    }

    pub(super) fn wall_paint(&self, ctx: &ID2D1DeviceContext, pen: &soft::Pen, i: usize, wall: &Wall, card: D2D_RECT_F, a: f32) -> Result<()> {
        let s = self.s;
        let Some(f) = self.art.fonts.as_ref() else { return Ok(()) };
        let pal = pen.pal;
        let moving = self.motion.wall.as_ref();
        // Another collection's small pictures come in softly.
        let a = match wall {
            Wall::Tiles(_) => a * moving.map_or(1.0, |m| smooth(m.tiles)),
            _ => a,
        };
        let round = if self.soft() { 10.0 } else { 6.0 } * s;
        let white = rgba(1.0, 1.0, 1.0, 1.0);
        let on_accent = if !self.soft() && self.dark { rgba(0.0, 0.0, 0.0, 1.0) } else { white };
        let brush = |c: D2D1_COLOR_F, by: f32| unsafe { ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: c.a * by * a, ..c }, None) };
        let fill = |r: D2D_RECT_F, rad: f32, c: D2D1_COLOR_F, by: f32| -> Result<()> {
            unsafe { ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &brush(c, by)?) };
            Ok(())
        };
        let text = |t: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, align: DWRITE_TEXT_ALIGNMENT| -> Result<()> {
            unsafe {
                fmt.SetTextAlignment(align)?;
                fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                ctx.DrawText(&wide(t), fmt, &r, &brush(c, 1.0)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            }
            Ok(())
        };
        let lead = DWRITE_TEXT_ALIGNMENT_LEADING;
        let centre = DWRITE_TEXT_ALIGNMENT_CENTER;
        match wall {
            Wall::Hero => {
                let Some(hero) = self.rows.hero.as_ref() else { return Ok(()) };
                let (shape, pan) = moving.map_or((hero.shape, hero.pan), |m| (m.shape.0, m.pan.0.clamp(0.0, 1.0)));
                let parts = self.hero_parts(card, shape);
                let p = parts.picture;
                fill(p, round, pal.text, 0.07)?;
                // (A tall screen's is the whole wide picture, moved along behind its frame.)
                let whole = parts.frame;
                let shown = [(hero.id.clone(), 1.0)];
                for (id, shows) in moving.map_or(&shown[..], |m| &m.pictures) {
                    let Some(bitmap) = self.wall_bitmap(ctx, id, whole) else { continue };
                    // The picture fills the screen's shape; what's cut off depends on where it was dragged.
                    let (w, h) = (p.right - p.left, p.bottom - p.top);
                    let k = (w / (whole.right - whole.left)).max(h / (whole.bottom - whole.top));
                    let (bw, bh) = ((whole.right - whole.left) * k, (whole.bottom - whole.top) * k);
                    let at = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: p.left - (bw - w) * pan, M32: p.top - (bh - h) / 2.0 };
                    unsafe {
                        let paint = ctx.CreateBitmapBrush(&bitmap, None, Some(&D2D1_BRUSH_PROPERTIES { opacity: a * smooth(*shows), transform: at }))?;
                        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: p, radiusX: round, radiusY: round }, &paint);
                    }
                }
                // A little dock, so it looks like the desktop will.
                let app = ((p.right - p.left) * 0.035).max(7.0 * s).min(15.0 * s);
                let wide = 4.0 * app + 3.0 * app * 0.35 + app;
                let x = ((p.left + p.right - wide) / 2.0).round();
                let dock = rect(x, p.bottom - app * 2.6, x + wide, p.bottom - app * 0.7);
                fill(dock, app * 0.6, white, 0.28)?;
                for (n, c) in [(0.23, 0.63, 1.0), (1.0, 0.7, 0.25), (0.3, 0.82, 0.49), (0.77, 0.48, 1.0)].into_iter().enumerate() {
                    let x = dock.left + app * 0.5 + n as f32 * app * 1.35;
                    fill(rect(x, dock.top + app * 0.45, x + app, dock.top + app * 1.45), app * 0.28, rgba(c.0, c.1, c.2, 1.0), 1.0)?;
                }
                // Its room is kept while any screen is tall: it only fades.
                if hero.tallest < 1.7 {
                    let shows = ((16.0 / 9.0 - shape) / (16.0 / 9.0 - hero.tallest)).clamp(0.0, 1.0);
                    let r = rect(parts.frame.left, parts.frame.bottom + 2.0 * s, card.right, parts.frame.bottom + 22.0 * s);
                    let ink = D2D1_COLOR_F { a: pal.text2.a * shows, ..pal.text2 };
                    text("Drag the picture to choose what the screen shows.", &f.caption, r, ink, lead)?;
                }
                let named = moving.and_then(|m| m.pictures.last()).map_or(1.0, |p| smooth(p.1));
                let faded = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: c.a * named, ..c };
                text(&hero.name, &f.title, parts.name, faded(pal.text), lead)?;
                text(&hero.info, &f.caption, parts.info, faded(pal.text2), lead)?;
                if hero.screens.len() > 1 {
                    let all = (0..hero.screens.len()).filter_map(|k| self.wall_part(wall, card, k)).fold(None, |all, r| Some(join(all, r)));
                    if let Some(all) = all {
                        fill(all, 15.0 * s, pal.text, 0.08)?;
                    }
                    if let (Some(first), Some(second)) = (self.wall_part(wall, card, 0), self.wall_part(wall, card, 1)) {
                        let by = (second.left - first.left) * moving.map_or(hero.screen as f32, |m| m.screen.0);
                        fill(rect(first.left + by + 2.0 * s, first.top + 2.0 * s, first.right + by - 2.0 * s, first.bottom - 2.0 * s), 13.0 * s, pal.text, 0.2)?;
                    }
                    for (k, name) in hero.screens.iter().enumerate() {
                        let Some(r) = self.wall_part(wall, card, k) else { continue };
                        let pill = rect(r.left + 2.0 * s, r.top + 2.0 * s, r.right - 2.0 * s, r.bottom - 2.0 * s);
                        if k != hero.screen {
                            fill(pill, 13.0 * s, pal.text, 0.06 * self.glow(Hit::Sample(i, k)))?;
                        }
                        text(name, &f.caption, pill, pal.text, centre)?;
                    }
                }
                let held = self.input.pressed == Some(Hit::Sample(i, SET));
                let button = if self.soft() { 17.0 * s } else { 5.0 * s };
                if hero.can_set {
                    fill(parts.button, button, pal.accent, if held { 0.8 } else { 1.0 - 0.1 * self.glow(Hit::Sample(i, SET)) })?;
                    text(hero.button, &f.section, parts.button, on_accent, centre)?;
                } else {
                    fill(parts.button, button, pal.text, 0.14)?;
                    text(hero.button, &f.section, parts.button, pal.text2, centre)?;
                }
                fill(parts.heart, 17.0 * s, pal.text, 0.08 + 0.08 * self.glow(Hit::Sample(i, HEART)))?;
                let (glyph, ink) = if hero.saved { ("\u{EB52}", rgba(1.0, 0.36, 0.48, 1.0)) } else { ("\u{EB51}", pal.text) };
                text(glyph, &f.nav_icon, parts.heart, ink, centre)?;
            }
            Wall::Chips(chips) => {
                let tab = self.rows.tab.as_str();
                let rects = self.chip_rects(card, chips);
                let rad = if self.soft() { CHIP * s / 2.0 } else { 5.0 * s };
                for (k, r) in rects.iter().enumerate() {
                    fill(*r, rad, pal.text, 0.08 + 0.07 * self.glow(Hit::Sample(i, k)))?;
                }
                // The accent slides to the collection picked.
                let on = chips.iter().position(|c| c.0 == tab).and_then(|k| rects.get(k).copied());
                let pill = on.map(|r| match moving.filter(|m| m.chip[2].0 != 0.0) {
                    Some(m) => rect(card.left + m.chip[0].0, card.top + m.chip[1].0, card.left + m.chip[2].0, card.top + m.chip[3].0),
                    None => r,
                });
                if let Some(pill) = pill {
                    fill(pill, rad, pal.accent, 1.0)?;
                }
                for (k, r) in rects.iter().enumerate() {
                    // (Its word turns as the accent gets under it.)
                    let under = pill.map_or(0.0, |p| {
                        let across = (r.right.min(p.right) - r.left.max(p.left)).max(0.0) / (r.right - r.left);
                        let down = (r.bottom.min(p.bottom) - r.top.max(p.top)).max(0.0) / (r.bottom - r.top);
                        (across * down).clamp(0.0, 1.0)
                    });
                    let mix = |a: f32, b: f32| a + (b - a) * under;
                    let ink = rgba(mix(pal.text.r, on_accent.r), mix(pal.text.g, on_accent.g), mix(pal.text.b, on_accent.b), mix(pal.text.a, on_accent.a));
                    text(&chips[k].1, &f.body, *r, ink, centre)?;
                }
            }
            Wall::Tiles(ids) => {
                let picked = self.rows.hero.as_ref().map_or("", |h| h.id.as_str());
                for (k, id) in ids.iter().enumerate() {
                    let r = self.tile_rect(card, k);
                    if r.bottom + NAME * s < 0.0 || r.top > self.h {
                        continue;
                    }
                    let held = self.input.pressed == Some(Hit::Sample(i, k));
                    match self.wall_bitmap(ctx, id, r) {
                        Some(bitmap) => pen.glass_picture("", Some(&bitmap), r, id == picked, self.glow(Hit::Sample(i, k)), held, if self.soft() { 10.0 } else { 6.0 }, a)?,
                        None => fill(r, round, pal.text, 0.07)?,
                    }
                    if wp::is_new(id) {
                        let tag = rect(r.left + 6.0 * s, r.top + 6.0 * s, r.left + 44.0 * s, r.top + 23.0 * s);
                        fill(tag, 8.0 * s, rgba(1.0, 0.27, 0.23, 1.0), 1.0)?;
                        text("New", &f.caption, tag, white, centre)?;
                    }
                    text(&wp::name(id), &f.caption, rect(r.left, r.bottom + 5.0 * s, r.right, r.bottom + 24.0 * s), pal.text, lead)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_back_turns_the_fade_around_from_where_it_is() {
        let mut shown = vec![("a".to_string(), 1.0)];
        turn_to(&mut shown, "b");
        shown[1].1 = 0.25;
        turn_to(&mut shown, "a");
        assert_eq!(shown, [("b".to_string(), 1.0), ("a".to_string(), 0.75)]);
        turn_to(&mut shown, "a");
        assert_eq!(shown.len(), 2);
    }

    #[test]
    fn a_slide_turns_around_and_arrives() {
        let mut v = (0.0, 0.0);
        for _ in 0..8 {
            step(&mut v, 1.0, 8.0, 0.002);
        }
        let middle = v.0;
        assert!(middle > 0.1 && middle < 1.0);
        step(&mut v, 0.0, 1.0, 0.002);
        assert!((v.0 - middle).abs() < 0.05, "no jump");
        for _ in 0..200 {
            step(&mut v, 0.0, 8.0, 0.002);
        }
        assert_eq!(v, (0.0, 0.0));
    }
}
