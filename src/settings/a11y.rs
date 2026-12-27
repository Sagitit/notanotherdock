//! Settings for the keyboard and screen readers: everything that can be clicked, in the order
//! it reads, pressed the way a click presses it.

use super::walls::Wall;
use super::*;
use crate::a11y::{self, Act, Kind as Window, Node, Role, Surface, words};

pub(super) static SURFACE: Surface = Surface {
    kind: Window::Window,
    name: |_| crate::lang::t(words::SETTINGS).into(),
    nodes: |hwnd| with(|s| (s.hwnd == hwnd).then(|| s.a11y_nodes().into_iter().map(|x| x.0).collect())).flatten(),
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |hwnd| a11y::visible(hwnd),
    back: a11y::stays,
};

/// What pressing a node does.
#[derive(Clone, Copy)]
enum What {
    Hit(Hit),
    /// A row's text box.
    Type(usize),
    /// Words only.
    Read,
}

/// The key of the `k`th thing on a row. (The title too: cards that open other pages have no
/// setting of their own, and some have no words under them either.)
fn row_key(page: usize, sub: Option<usize>, row: &Row, k: usize) -> u64 {
    a11y::id(4, (page, sub, row.key, row.title.as_str(), row.desc.as_str(), k))
}

impl Settings {
    /// `r` (in the window) on the screen.
    fn a11y_rect(&self, r: D2D_RECT_F) -> RECT {
        // (As if not mirrored: the whole list is turned over afterwards.)
        let o = crate::gfx::origin(self.hwnd);
        let at = POINT { x: o.x + r.left as i32, y: o.y + r.top as i32 };
        RECT { left: at.x, top: at.y, right: at.x + (r.right - r.left) as i32, bottom: at.y + (r.bottom - r.top) as i32 }
    }

    fn a11y_nodes(&self) -> Vec<(Node, What)> {
        let s = self.s;
        let page = self.navigation.page;
        let sub = self.navigation.sub;
        let mut out: Vec<(Node, What)> = Vec::new();
        let node = |key: u64, role: Role, name: &str, r: D2D_RECT_F| Node::new(key, role, name, self.a11y_rect(r)).round(6.0 * s);
        let typed = match &self.input.editing {
            Some((key, t)) => Some((*key, t.text().to_string())),
            None => None,
        };

        // Down the side.
        let search = typed.as_ref().filter(|t| t.0 == "search").map_or_else(|| self.navigation.query.clone(), |t| t.1.clone());
        out.push((node(a11y::id(1, "search"), Role::Edit, crate::lang::t(words::SEARCH), self.search_rect()).value(search), What::Hit(Hit::Search)));
        for &i in NAV_ORDER.iter() {
            let on = i == page && self.navigation.query.is_empty();
            out.push((node(a11y::id(2, i), Role::Tab, crate::lang::t(PAGES[i].1), self.nav_rect(i)).on(on), What::Hit(Hit::Nav(i))));
        }

        // The top of the page.
        let fixed = !self.rows.tabs.is_empty();
        let head = self.entrance(0).0 - if fixed { 0.0 } else { self.navigation.scroll };
        if self.soft() {
            for (hit, there, name) in [(Hit::Past, &self.navigation.past, crate::lang::t(words::PREVIOUS_PAGE)), (Hit::Future, &self.navigation.future, crate::lang::t(words::NEXT_PAGE))] {
                if !there.is_empty() {
                    let r = shifted(&soft::arrow_rect(hit == Hit::Future, self.column().0, s), head);
                    out.push((node(a11y::id(1, name), Role::Button, name, r), What::Hit(hit)));
                }
            }
        }
        if let Some((_, parent_w)) = self.rows.crumb {
            let left = self.column().0 + if self.soft() { soft::ARROWS * s } else { 0.0 };
            let r = shifted(&rect(left, 28.0 * s, left + 48.0 * s + parent_w, 68.0 * s), -self.navigation.scroll + self.entrance(0).0);
            out.push((node(a11y::id(1, "back"), Role::Button, crate::lang::t(words::BACK), r), What::Hit(Hit::Back)));
        }
        if fixed {
            let dy = self.entrance(0).0;
            out.push((node(a11y::id(1, "reset"), Role::Button, crate::lang::t(words::RESET_PAGE), shifted(&self.reset_rect(), dy)), What::Hit(Hit::Reset)));
            for &(index, name, r) in &self.rows.tabs {
                out.push((node(a11y::id(3, (page, index)), Role::Tab, name, shifted(&r, dy)).on(sub == Some(index)), What::Hit(Hit::Tab(index))));
            }
        }

        // The page itself.
        let samples = !self.art.samples.is_empty();
        for (i, p) in self.rows.placed.iter().enumerate() {
            let row = &p.row;
            let down = -self.navigation.scroll + self.entrance(i + 1).0;
            let card = shifted(&p.card, down);
            let ctl = shifted(&p.ctl, down);
            let key = |k: usize| row_key(page, sub, row, k);
            let title = row.title.as_str();
            let help = row.desc.clone();
            match &row.kind {
                Kind::Note => out.push((node(key(0), Role::Text, title, card).help(help), What::Read)),
                Kind::Wall(wall) => self.a11y_wall(i, wall, card, &mut out),
                Kind::Jump { .. } => out.push((node(key(0), Role::Button, title, card).help(help), What::Hit(Hit::Open(i)))),
                Kind::Open { switch, .. } => {
                    out.push((node(key(0), Role::Button, title, card).help(help), What::Hit(Hit::Open(i))));
                    if *switch {
                        let n = node(key(1), Role::Toggle, title, ctl).on(self.get_bool(row.key)).enabled(row.enabled);
                        out.push((n, What::Hit(Hit::Row(i))));
                    }
                }
                Kind::Toggle => {
                    let n = node(key(0), Role::Toggle, title, ctl).on(self.get_bool(row.key)).help(help).enabled(row.enabled);
                    out.push((n, What::Hit(Hit::Row(i))));
                }
                Kind::Slider { min, max, step, unit, decimals } => {
                    let v = self.get_num(row.key);
                    let shown = if row.key.starts_with("width:") && v <= 3.0 {
                        [crate::lang::t("Compact"), crate::lang::t("Standard"), crate::lang::t("Expanded")][(v as usize).clamp(1, 3) - 1].to_string()
                    } else if row.key.starts_with("width:") && v <= width_ends(&row.key[6..]).0 + 0.5 {
                        crate::lang::t("Auto").into()
                    } else {
                        format!("{v:.prec$}{unit}", prec = *decimals)
                    };
                    let n = node(key(0), Role::Slider, title, ctl)
                        .range(*min as f64, *max as f64, *step as f64, v as f64)
                        .value(shown)
                        .help(help)
                        .enabled(row.enabled);
                    out.push((n, What::Hit(Hit::Row(i))));
                }
                Kind::Choice(options) => {
                    let cur = self.get_choice(row.key);
                    if pictured(row) {
                        for (k, option) in options.iter().enumerate() {
                            let r = self.picture_rect(card, options.len(), k);
                            let name = format!("{title}: {}", option.1);
                            let n = node(key(k), Role::Choice, &name, r).on(option.0 == cur).enabled(row.enabled);
                            out.push((n, What::Hit(Hit::Sample(i, k))));
                        }
                    } else if samples && matches!(row.key, "icon_style" | "icon_shape") {
                        let style = row.key == "icon_style";
                        for k in 0..sample_count(style) {
                            let (value, shown) = if style {
                                let x = crate::gfx::IconStyle::ALL[k];
                                (x.1, x.2)
                            } else {
                                let x = crate::gfx::IconShape::ALL[k];
                                (x.1, x.2)
                            };
                            let name = format!("{title}: {shown}");
                            let n = node(key(k), Role::Choice, &name, self.sample_rect(card, style, k)).on(value == cur).enabled(row.enabled);
                            out.push((n, What::Hit(Hit::Sample(i, k))));
                        }
                    } else {
                        let shown = options.iter().find(|o| o.0 == cur).map_or(cur, |o| o.1.clone());
                        let n = node(key(0), Role::Combo, title, ctl).value(shown).help(help).enabled(row.enabled);
                        out.push((n, What::Hit(Hit::Row(i))));
                    }
                }
                Kind::Button(label) => {
                    let name = if title.is_empty() { label.to_string() } else { format!("{title}: {label}") };
                    let n = node(key(0), Role::Button, &name, ctl).help(help).enabled(row.enabled);
                    out.push((n, What::Hit(Hit::Row(i))));
                }
                Kind::Text(hint) => {
                    let now = typed.as_ref().filter(|t| t.0 == row.key).map_or_else(|| self.get_text(row.key), |t| t.1.clone());
                    let name = if title.is_empty() { *hint } else { title };
                    let n = node(key(0), Role::Edit, name, ctl).value(now).help(help).enabled(row.enabled);
                    out.push((n, What::Type(i)));
                }
            }
        }

        // The window's own buttons.
        let zoomed = unsafe { IsZoomed(self.hwnd) }.as_bool();
        for (i, name) in [crate::lang::t(words::MINIMIZE), if zoomed { crate::lang::t(words::RESTORE) } else { crate::lang::t(words::MAXIMIZE) }, crate::lang::t(words::CLOSE)].into_iter().enumerate() {
            out.push((node(a11y::id(5, i), Role::Button, name, self.caption_rect(i)), What::Hit(Hit::Caption(i))));
        }
        a11y::unique(out.iter_mut().map(|x| &mut x.0));
        out
    }

    /// What had to be given a key of its own, for the tests.
    #[cfg(test)]
    pub(super) fn a11y_names_alike(&self) -> Vec<String> {
        self.a11y_nodes().into_iter().filter(|x| x.0.key >> 48 != 0).map(|x| x.0.name).collect()
    }

    /// The Wallpapers page's own rows: the big picture's buttons, the collections, the pictures.
    fn a11y_wall(&self, i: usize, wall: &Wall, card: D2D_RECT_F, out: &mut Vec<(Node, What)>) {
        let s = self.s;
        let mut push = |k: usize, id: u64, role: Role, name: String, on: Option<bool>| {
            let Some(r) = self.wall_part(wall, card, k) else { return };
            let mut n = Node::new(id, role, &name, self.a11y_rect(r)).round(6.0 * s);
            if let Some(on) = on {
                n = n.on(on);
            }
            out.push((n, What::Hit(Hit::Sample(i, k))));
        };
        match wall {
            Wall::Hero => {
                let Some(hero) = self.rows.hero.as_ref() else { return };
                for (k, name) in hero.screens.iter().enumerate() {
                    push(k, a11y::id(6, ("screen", k)), Role::Choice, name.clone(), Some(k == hero.screen));
                }
                for (k, fit) in hero.fits.iter().enumerate() {
                    push(super::walls::FITS + k, a11y::id(6, ("fit", k)), Role::Choice, fit.name().into(), Some(*fit == hero.fit));
                }
                for (k, name) in [crate::lang::t(words::THROUGH_THE_DAY), crate::lang::t(words::STILL)].into_iter().enumerate() {
                    push(super::walls::MOVES + k, a11y::id(6, ("moves", k)), Role::Choice, name.into(), hero.moving.map(|m| m == (k == 0)));
                }
                push(super::walls::PICTURE, a11y::id(6, "picture"), Role::Button, words::picture(&hero.name), None);
                let set = if hero.can_set { hero.button.to_string() } else { String::new() };
                push(super::walls::SET, a11y::id(6, "set"), Role::Button, set, None);
                push(super::walls::HEART, a11y::id(6, "heart"), Role::Toggle, crate::lang::t(words::SAVED).into(), Some(hero.saved));
            }
            Wall::Chips(chips) => {
                let tab = crate::wallpapers::page().tab;
                for (k, (id, name)) in chips.iter().enumerate() {
                    push(k, a11y::id(7, id), Role::Tab, name.clone(), Some(*id == tab));
                }
            }
            Wall::Tiles(ids) => {
                for (k, id) in ids.iter().enumerate() {
                    push(k, a11y::id(8, id), Role::Button, crate::wallpapers::name_of(id), None);
                }
            }
        }
    }

    /// Scrolls so that `r` (screen) can be seen.
    fn a11y_show(&mut self, r: RECT) {
        let s = self.s;
        let window = self.a11y_rect(rect(0.0, 0.0, self.w, self.h));
        let top = window.top as f32 + if self.rows.tabs.is_empty() { 32.0 } else { 120.0 } * s;
        let bottom = window.bottom as f32 - 15.0 * s;
        let by = if (r.bottom as f32) > bottom { (r.bottom as f32 - bottom).min(r.top as f32 - top) } else if (r.top as f32) < top { r.top as f32 - top } else { 0.0 };
        if by != 0.0 {
            let y = (self.navigation.scroll + by).clamp(0.0, self.navigation.max_scroll);
            self.navigation.scroll = y;
            self.navigation.scroll_to = y;
            self.draw();
        }
    }
}

fn act(hwnd: HWND, key: u64, act: Act) {
    let found = with(|s| s.a11y_nodes().into_iter().find(|x| x.0.key == key)).flatten();
    let Some((node, what)) = found else { return };
    let action = with(|s| {
        match (what, act) {
            (What::Hit(Hit::Search), Act::Press) => s.click_search(s.search_rect().right),
            (What::Hit(Hit::Search), Act::Text(text)) => {
                s.input.editing = None;
                s.navigation.query = text;
                s.navigation.scroll = 0.0;
                s.navigation.scroll_to = 0.0;
            }
            (What::Type(i), Act::Press) => {
                let right = s.rows.placed.get(i)?.ctl.right;
                s.click_text(i, right);
            }
            (What::Type(i), Act::Text(text)) => {
                let k = s.rows.placed.get(i)?.row.key;
                s.input.editing = None;
                s.set_text(k, &text);
            }
            (What::Hit(Hit::Row(i)), Act::Step(by)) => {
                let p = s.rows.placed.get(i)?;
                let (k, Kind::Slider { min, max, step, .. }) = (p.row.key, p.row.kind.clone()) else { return None };
                s.set_num(k, (s.get_num(k) + by as f32 * step).clamp(min, max), step);
                s.save();
            }
            (What::Hit(Hit::Row(i)), Act::Set(v)) => {
                let p = s.rows.placed.get(i)?;
                let (k, Kind::Slider { min, max, step, .. }) = (p.row.key, p.row.kind.clone()) else { return None };
                s.set_num(k, ((v as f32 / step).round() * step).clamp(min, max), step);
                s.save();
            }
            // The arrows with Control move what shows of the big picture.
            (What::Hit(Hit::Sample(_, super::walls::PICTURE)), Act::Move(x, y)) => {
                let pan = s.rows.hero.as_ref()?.pan;
                crate::wallpapers::drag_to(pan.0 + x as f32 * 0.05, pan.1 + y as f32 * 0.05);
            }
            (What::Hit(Hit::Row(i)), Act::Press) if matches!(s.rows.placed.get(i)?.row.kind, Kind::Slider { .. }) => {}
            (What::Hit(hit), Act::Press) => {
                let was = (s.navigation.page, s.navigation.sub);
                let action = s.activate(Some(hit));
                // Back from a card's page: the keyboard goes back to the card.
                if matches!(hit, Hit::Back) && let (page, Some(card)) = was {
                    s.layout();
                    let from = s.rows.placed.iter().find(|p| matches!(p.row.kind, Kind::Open { card: c, .. } if c == card));
                    if let Some(p) = from {
                        a11y::focus_on(s.hwnd, row_key(page, None, &p.row, 0));
                    }
                }
                return action;
            }
            (_, Act::Show) => {
                // (The side and the tabs stay put.)
                if matches!(what, What::Type(_) | What::Read | What::Hit(Hit::Row(_) | Hit::Sample(..) | Hit::Open(_))) {
                    s.a11y_show(node.rect);
                }
                return None;
            }
            _ => return None,
        }
        s.draw();
        None
    })
    .flatten();
    if let Some(action) = action {
        run(hwnd, action);
    }
}
