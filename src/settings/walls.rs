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
pub(super) const SET: usize = 100;
pub(super) const HEART: usize = 101;
/// The fits, from here (under it: the screens).
pub(super) const FITS: usize = 50;
/// Through the day or still, from here.
pub(super) const MOVES: usize = 80;
pub(super) const PICTURE: usize = 102;

const GAP: f32 = 12.0;
const NAME: f32 = 28.0;
const TILE: f32 = 156.0;
const CHIP: f32 = 30.0;

struct Parts {
    /// The room for the picture.
    frame: D2D_RECT_F,
    name: D2D_RECT_F,
    info: D2D_RECT_F,
    screens: D2D_RECT_F,
    fits: D2D_RECT_F,
    moves: D2D_RECT_F,
    button: D2D_RECT_F,
    heart: D2D_RECT_F,
}

/// A spring: where a value is and how fast it's going.
type Spring = (f32, f32);

/// One screen in the big picture: its frame and where the picture lies (left, top, right, bottom
/// from the room's corner), and how much of it shows.
#[derive(Clone, Copy)]
pub(super) struct Pane {
    frame: [Spring; 4],
    image: [Spring; 4],
    shows: Spring,
}

/// What moves on the page, from how it looked to how it's set now.
pub(super) struct Motion {
    /// The screens' and fits' pills (in places from the left).
    screen: Spring,
    fit: Spring,
    moves: Spring,
    panes: Vec<Pane>,
    /// How much of the hint about dragging shows.
    hint: Spring,
    /// The big pictures on top of each other, the newest last, and how much of each shows.
    pictures: Vec<(String, f32)>,
    /// The collections' pill, from the card's corner: left, top, right, bottom.
    chip: [Spring; 4],
    tab: String,
    /// How much of the small pictures shows, after another collection is picked.
    tiles: f32,
}

/// Where the screens picked go in a room `w` x `h`: each one's frame and picture, from its corner.
fn placed(hero: &wp::Hero, w: f32, h: f32) -> Vec<([f32; 4], [f32; 4])> {
    let k = (w / hero.desk.0).min(h / hero.desk.1);
    let (x, y) = ((w - hero.desk.0 * k) / 2.0, (h - hero.desk.1 * k) / 2.0);
    // (A thin gap between screens side by side.)
    let gap = if hero.panes.len() > 1 { 1.5 } else { 0.0 };
    hero.panes
        .iter()
        .map(|(screen, image)| {
            let (l, t) = (x + screen[0] * k, y + screen[1] * k);
            let frame = [l + gap, t + gap, l + screen[2] * k - gap, t + screen[3] * k - gap];
            let (il, it) = (l + image[0] * k, t + image[1] * k);
            (frame, [il, it, il + image[2] * k, it + image[3] * k])
        })
        .collect()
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
        let still = self.wall_still();
        let chip = self.chip_at();
        let (w, h, _) = self.hero_size(self.column().1);
        let Some(hero) = self.rows.hero.as_ref() else { return };
        let targets = placed(hero, w, h);
        let at = |v: [f32; 4]| v.map(|v| (v, 0.0));
        match self.motion.wall.as_mut().filter(|_| !still) {
            Some(m) => {
                turn_to(&mut m.pictures, &hero.id);
                // Another screen comes out of the first.
                while m.panes.len() < targets.len() {
                    let mut pane = m.panes[0];
                    pane.shows = (0.0, 0.0);
                    m.panes.push(pane);
                }
                // (A dragged picture stays under the pointer.)
                if self.input.pan.is_some() {
                    for (pane, to) in m.panes.iter_mut().zip(&targets) {
                        pane.image = at(to.1);
                    }
                }
                if m.tab != self.rows.tab {
                    m.tab.clone_from(&self.rows.tab);
                    m.tiles = 0.0;
                }
                if let Some(chip) = chip
                    && m.chip[2].0 == 0.0
                {
                    m.chip = at(chip);
                }
            }
            None => {
                self.motion.wall = Some(Motion {
                    screen: (hero.screen as f32, 0.0),
                    fit: (hero.fits.iter().position(|f| *f == hero.fit).unwrap_or(0) as f32, 0.0),
                    moves: ((hero.moving == Some(false)) as u8 as f32, 0.0),
                    panes: targets.iter().map(|t| Pane { frame: at(t.0), image: at(t.1), shows: (1.0, 0.0) }).collect(),
                    hint: ((hero.room.0 + hero.room.1 > 1.0) as u8 as f32, 0.0),
                    pictures: vec![(hero.id.clone(), 1.0)],
                    chip: at(chip.unwrap_or_default()),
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
        let mut changed = false;
        let mut go = |v: &mut Spring, to: f32, near: f32| {
            let was = v.0;
            busy |= step(v, to, dt, near);
            changed |= was != v.0;
        };
        go(&mut m.screen, hero.screen as f32, 0.002);
        go(&mut m.fit, hero.fits.iter().position(|f| *f == hero.fit).unwrap_or(0) as f32, 0.002);
        go(&mut m.moves, (hero.moving == Some(false)) as u8 as f32, 0.002);
        go(&mut m.hint, (hero.room.0 + hero.room.1 > 1.0) as u8 as f32, 0.002);
        let targets = placed(hero, w, h);
        for (i, pane) in m.panes.iter_mut().enumerate() {
            go(&mut pane.shows, (i < targets.len()) as u8 as f32, 0.002);
            if let Some((frame, image)) = targets.get(i) {
                for (v, to) in pane.frame.iter_mut().zip(frame) {
                    go(v, *to, 0.3);
                }
                for (v, to) in pane.image.iter_mut().zip(image) {
                    go(v, *to, 0.3);
                }
            }
        }
        // The new picture fades in once it's here (its arrival wakes the page again).
        let key = |id: &str| (id.to_string(), w.round() as u32, (w.round() * hero.aspect).round() as u32);
        if let Some(top) = m.pictures.last_mut()
            && top.1 < 1.0
            && self.art.walls.borrow().contains_key(&key(&top.0))
        {
            top.1 = (top.1 + dt / FADE_MS).min(1.0);
            busy |= top.1 < 1.0;
            changed = true;
        }
        if m.pictures.last().is_some_and(|p| p.1 >= 1.0) {
            m.pictures.drain(..m.pictures.len() - 1);
        }
        if changed {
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

    /// How tall the column beside the picture is.
    fn side_height(&self) -> f32 {
        let many = self.rows.hero.as_ref().is_some_and(|h| h.screens.len() > 1);
        let both = self.rows.hero.as_ref().is_some_and(|h| h.moving.is_some());
        (if many { 178.0 } else { 140.0 } + if both { 38.0 } else { 0.0 }) * self.s
    }

    fn hero_parts(&self, card: D2D_RECT_F) -> Parts {
        let s = self.s;
        let many = self.rows.hero.as_ref().is_some_and(|h| h.screens.len() > 1);
        let (w, h, beside) = self.hero_size(card.right - card.left);
        let (x, y) = (card.left + self.inset(), card.top + 12.0 * s);
        let frame = rect(x, y, x + w, y + h);
        let right = card.right - self.inset();
        let (left, top) = if beside { (frame.right + 18.0 * s, y + 8.0 * s + ((h - self.side_height()) / 2.0).max(0.0)) } else { (x, frame.bottom + 36.0 * s) };
        let screens = rect(left, top + 56.0 * s, right, top + 86.0 * s);
        let fits_top = if many { top + 94.0 * s } else { screens.top };
        let fits = rect(left, fits_top, right, fits_top + 30.0 * s);
        // (Only for a wallpaper that comes both ways.)
        let both = self.rows.hero.as_ref().is_some_and(|h| h.moving.is_some());
        let moves = rect(left, fits.bottom + 8.0 * s, right, fits.bottom + 38.0 * s);
        let under = if both { moves.bottom } else { fits.bottom };
        let button = rect(left, under + 12.0 * s, left + (right - left - 46.0 * s).min(if crate::lang::t("Set as wallpaper") == "Set as wallpaper" { 170.0 } else { 250.0 } * s), under + 46.0 * s);
        Parts {
            frame,
            name: rect(left, top - 8.0 * s, right, top + 30.0 * s),
            info: rect(left, top + 30.0 * s, right, top + 50.0 * s),
            screens,
            fits,
            moves,
            button,
            heart: rect(button.right + 10.0 * s, button.top, button.right + 44.0 * s, button.bottom),
        }
    }

    /// The `k`th of `count` places on a segmented bar.
    fn segment(&self, bar: D2D_RECT_F, k: usize, count: usize) -> D2D_RECT_F {
        let each = (bar.right - bar.left).min(320.0 * self.s) / count.max(1) as f32;
        let x = bar.left + k as f32 * each;
        rect(x, bar.top, x + each, bar.bottom)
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
                // (The hint's line is always kept, so nothing below ever moves.)
                if beside { h.max(self.side_height()) + 44.0 * s } else { h + 56.0 * s + self.side_height() }
            }
            Wall::Chips(chips) => self.chip_rects(card, chips).last().map_or(0.0, |r| r.bottom + 10.0 * s),
            Wall::Tiles(ids) => {
                let (across, _, h) = self.tile_grid(width);
                (ids.len().div_ceil(across) as f32 * (h + NAME * s) + 10.0 * s).round()
            }
        }
    }

    /// The `k`th thing to press on a row drawn at `card`.
    pub(super) fn wall_part(&self, wall: &Wall, card: D2D_RECT_F, k: usize) -> Option<D2D_RECT_F> {
        let s = self.s;
        match wall {
            Wall::Hero => {
                let hero = self.rows.hero.as_ref()?;
                let parts = self.hero_parts(card);
                match k {
                    SET => hero.can_set.then_some(parts.button),
                    HEART => Some(parts.heart),
                    // (Only a picture bigger than its screen has anything to drag to.)
                    PICTURE => (hero.room.0 + hero.room.1 > 1.0).then_some(parts.frame),
                    k if k >= MOVES => (hero.moving.is_some() && k - MOVES < 2).then(|| self.segment(parts.moves, k - MOVES, 2)),
                    k if k >= FITS => (k - FITS < hero.fits.len()).then(|| self.segment(parts.fits, k - FITS, hero.fits.len())),
                    k if k < hero.screens.len() && hero.screens.len() > 1 => Some(self.segment(parts.screens, k, hero.screens.len())),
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
                k if k >= MOVES => wp::set_moving(k == MOVES),
                k if k >= FITS => {
                    if let Some(fit) = self.rows.hero.as_ref().and_then(|h| h.fits.get(k - FITS)) {
                        wp::set_fit(*fit);
                    }
                }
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

    /// The picture dragged from `from` (the pointer and the part shown then) to `x`, `y`.
    pub(super) fn wall_drag(&mut self, from: (f32, f32, f32, f32), x: f32, y: f32) {
        let Some(hero) = self.rows.hero.as_ref() else { return };
        let (w, h, _) = self.hero_size(self.column().1);
        let k = (w / hero.desk.0).min(h / hero.desk.1);
        let moved = |from: f32, by: f32, room: f32| if room > 1.0 { from - by / (room * k) } else { from };
        wp::drag_to(moved(from.2, x - from.0, hero.room.0), moved(from.3, y - from.1, hero.room.1));
        self.draw();
    }

    /// Pictures have arrived: paints only the places that were drawn without theirs, so a page
    /// that fills in while it's scrolled isn't painted whole for each.
    pub(super) fn wall_arrived(&self) {
        // (Not told from `walls`: painting one place touches the edges of those around it, which
        // makes their pictures without showing them.)
        let arrived = |id: &str, r: &D2D_RECT_F| {
            let key = wall_key(id, r);
            wp::has_picture(id, key.1, key.2) && self.art.bare.borrow_mut().remove(&key)
        };
        for p in &self.rows.placed {
            match &p.row.kind {
                Kind::Wall(Wall::Hero) => {
                    let whole = self.hero_parts(p.card).frame;
                    // (Each is asked, so none is left to paint it all again.)
                    if self.motion.wall.as_ref().is_some_and(|m| m.pictures.iter().filter(|(id, _)| arrived(id, &whole)).count() > 0) {
                        let _ = self.paint_drawn(p.card);
                    }
                }
                Kind::Wall(Wall::Tiles(ids)) => {
                    for (k, id) in ids.iter().enumerate() {
                        let r = self.tile_rect(p.card, k);
                        if arrived(id, &r) {
                            let _ = self.paint_drawn(grown(r, 6.0 * self.s));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The small picture of `id` for a box of `r`'s size, once it's here.
    fn wall_bitmap(&self, ctx: &ID2D1DeviceContext, id: &str, r: D2D_RECT_F) -> Option<ID2D1Bitmap1> {
        let key = wall_key(id, &r);
        if let Some(b) = self.art.walls.borrow().get(&key) {
            return Some(b.clone());
        }
        let Some(pixels) = wp::picture(id, key.1, key.2) else {
            self.art.bare.borrow_mut().insert(key);
            return None;
        };
        let size = D2D_SIZE_U { width: pixels.w, height: pixels.h };
        let bitmap = unsafe {
            ctx.CreateBitmap(size, Some(pixels.pixels.as_ptr().cast()), pixels.w * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE)).ok()?
        };
        self.art.walls.borrow_mut().insert(key, bitmap.clone());
        Some(bitmap)
    }

    pub(super) fn wall_paint(&self, ctx: &ID2D1DeviceContext, pen: &soft::Pen, i: usize, wall: &Wall, card: D2D_RECT_F, a: f32, seen: &dyn Fn(D2D_RECT_F) -> bool) -> Result<()> {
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
                ctx.say(&wide(t), fmt, &r, &brush(c, 1.0)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            }
            Ok(())
        };
        let lead = DWRITE_TEXT_ALIGNMENT_LEADING;
        let centre = DWRITE_TEXT_ALIGNMENT_CENTER;
        match wall {
            Wall::Hero => {
                let (Some(hero), Some(moving)) = (self.rows.hero.as_ref(), moving) else { return Ok(()) };
                let parts = self.hero_parts(card);
                let whole = parts.frame;
                let black = rgba(0.0, 0.0, 0.0, 1.0);
                for pane in moving.panes.iter().filter(|p| p.shows.0 > 0.01) {
                    let shows = pane.shows.0.clamp(0.0, 1.0);
                    let on_room = |v: &[Spring; 4]| rect(whole.left + v[0].0, whole.top + v[1].0, whole.left + v[2].0, whole.top + v[3].0);
                    let (p, image) = (on_room(&pane.frame), on_room(&pane.image));
                    let rounded = D2D1_ROUNDED_RECT { rect: p, radiusX: round, radiusY: round };
                    // (What the picture doesn't cover is black, as on the screen.)
                    fill(p, round, black, shows)?;
                    for (id, faded) in &moving.pictures {
                        // (The whole picture, in its own shape.)
                        let shape = rect(0.0, 0.0, (whole.right - whole.left).round(), ((whole.right - whole.left).round() * hero.aspect).round());
                        let Some(bitmap) = self.wall_bitmap(ctx, id, shape) else { continue };
                        unsafe {
                            let size = bitmap.GetPixelSize();
                            let at = Matrix3x2 { M11: (image.right - image.left) / size.width as f32, M12: 0.0, M21: 0.0, M22: (image.bottom - image.top) / size.height as f32, M31: image.left, M32: image.top };
                            let paint = ctx.CreateBitmapBrush(&bitmap, None, Some(&D2D1_BRUSH_PROPERTIES { opacity: a * shows * smooth(*faded), transform: at }))?;
                            ctx.PushAxisAlignedClip(&image, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                            ctx.FillRoundedRectangle(&rounded, &paint);
                            ctx.PopAxisAlignedClip();
                        }
                    }
                    // A little dock, so it looks like the desktop will.
                    let app = ((p.right - p.left) * 0.035).max(5.0 * s).min(15.0 * s);
                    let wide = 4.0 * app + 3.0 * app * 0.35 + app;
                    let x = ((p.left + p.right - wide) / 2.0).round();
                    let dock = rect(x, p.bottom - app * 2.6, x + wide, p.bottom - app * 0.7);
                    fill(dock, app * 0.6, white, 0.28 * shows)?;
                    for (n, c) in [(0.23, 0.63, 1.0), (1.0, 0.7, 0.25), (0.3, 0.82, 0.49), (0.77, 0.48, 1.0)].into_iter().enumerate() {
                        let x = dock.left + app * 0.5 + n as f32 * app * 1.35;
                        fill(rect(x, dock.top + app * 0.45, x + app, dock.top + app * 1.45), app * 0.28, rgba(c.0, c.1, c.2, 1.0), shows)?;
                    }
                }
                // Its room is always kept: it only fades.
                let hint = D2D1_COLOR_F { a: pal.text2.a * moving.hint.0.clamp(0.0, 1.0), ..pal.text2 };
                let line = rect(whole.left, whole.bottom + 4.0 * s, card.right, whole.bottom + 24.0 * s);
                text(crate::lang::t("Drag the picture to choose what shows."), &f.caption, line, hint, lead)?;
                let named = moving.pictures.last().map_or(1.0, |p| smooth(p.1));
                let faded = |c: D2D1_COLOR_F| D2D1_COLOR_F { a: c.a * named, ..c };
                text(&hero.name, &f.title, parts.name, faded(pal.text), lead)?;
                text(&hero.info, &f.caption, parts.info, faded(pal.text2), lead)?;
                let fit_names: Vec<&str> = hero.fits.iter().map(|f| f.name()).collect();
                let screen_names: Vec<&str> = hero.screens.iter().map(String::as_str).collect();
                let ways = if hero.moving.is_some() { vec![crate::lang::t("Through the day"), crate::lang::t("Still")] } else { Vec::new() };
                let bars = [(parts.moves, ways, MOVES, (hero.moving == Some(false)) as usize, moving.moves.0), (parts.screens, screen_names, 0, hero.screen, moving.screen.0), (parts.fits, fit_names, FITS, hero.fits.iter().position(|f| *f == hero.fit).unwrap_or(0), moving.fit.0)];
                for (bar, names, first, on, at) in bars {
                    let count = names.len();
                    if count < 2 {
                        continue;
                    }
                    let all = rect(bar.left, bar.top, self.segment(bar, count - 1, count).right, bar.bottom);
                    fill(all, 15.0 * s, pal.text, 0.08)?;
                    let place = self.segment(bar, 0, count);
                    let by = (place.right - place.left) * at.clamp(0.0, (count - 1) as f32);
                    fill(rect(place.left + by + 2.0 * s, place.top + 2.0 * s, place.right + by - 2.0 * s, place.bottom - 2.0 * s), 13.0 * s, pal.text, 0.2)?;
                    for (k, name) in names.iter().enumerate() {
                        let r = self.segment(bar, k, count);
                        if k != on {
                            fill(rect(r.left + 2.0 * s, r.top + 2.0 * s, r.right - 2.0 * s, r.bottom - 2.0 * s), 13.0 * s, pal.text, 0.06 * self.glow(Hit::Sample(i, first + k)))?;
                        }
                        text(name, &f.caption, r, pal.text, centre)?;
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
                    if !seen(rect(r.left, r.top, r.right, r.bottom + NAME * s)) {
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
                        text(crate::lang::t("New"), &f.caption, tag, white, centre)?;
                    }
                    if wp::changes(id) {
                        // (As wide as its word: longer in some languages.)
                        let wide = (crate::lang::t("Changes").chars().count() as f32 * 7.0 + 12.0).max(60.0) * s;
                        let tag = rect((r.right - 6.0 * s - wide).max(r.left + 2.0 * s), r.bottom - 23.0 * s, r.right - 6.0 * s, r.bottom - 6.0 * s);
                        fill(tag, 8.0 * s, rgba(0.0, 0.0, 0.0, 1.0), 0.55)?;
                        text(crate::lang::t("Changes"), &f.caption, tag, white, centre)?;
                    }
                    text(&wp::name(id), &f.caption, rect(r.left, r.bottom + 5.0 * s, r.right, r.bottom + 24.0 * s), pal.text, lead)?;
                }
            }
        }
        Ok(())
    }
}

/// What the small picture of `id` for a box of `r`'s size is kept under.
fn wall_key(id: &str, r: &D2D_RECT_F) -> (String, u32, u32) {
    (id.to_string(), (r.right - r.left).round() as u32, (r.bottom - r.top).round() as u32)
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
