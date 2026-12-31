//! Quick settings for the keyboard and screen readers. While its buttons are being chosen,
//! Enter adds or takes one away, Ctrl and the arrows move it, Ctrl+Shift resizes it.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

const ITEM: u32 = 1;
const SPARE: u32 = 2;
const OTHER: u32 = 3;

pub(super) static SURFACE: Surface = Surface {
    kind: Kind::Panel,
    name: |_| crate::lang::t(words::QUICK_SETTINGS).into(),
    nodes: |_| with(|c| c.a11y_nodes()),
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |_| is_open(),
    // (Esc goes back from a submenu first.)
    back: |_| with(|c| {
        let open = c.open_sub().is_some();
        c.hide_sub();
        open
    })
    .unwrap_or(false),
};

impl Quick {
    fn a11y_key(&self, hit: Hit) -> u64 {
        match hit {
            Hit::Tile(_) | Hit::Playing => match self.item_of(hit) {
                Some(Item::Tile(t)) => a11y::id(ITEM, t.label()),
                _ => a11y::id(ITEM, "playing"),
            },
            Hit::Spare(i) => a11y::id(SPARE, self.spare_at(i).map(item_name).unwrap_or_default()),
            other => a11y::id(OTHER, format!("{other:?}")),
        }
    }

    fn spare_at(&self, i: usize) -> Option<Item> {
        if self.soft { self.spare_items().get(i).copied() } else { self.spares().get(i).copied().map(Item::Tile) }
    }

    /// Everything that can be pressed, in reading order.
    fn a11y_hits(&self) -> Vec<Hit> {
        let mut all = Vec::new();
        if self.head() > 0.0 {
            all.push(Hit::Recent);
        }
        // The buttons and the card for what's playing, as they read on screen.
        let mut items: Vec<Hit> = self.visible_tiles().map(|(i, _)| Hit::Tile(i)).collect();
        if self.soft && self.arranged.playing_at.is_some() && (self.editing || self.now.is_some()) {
            items.push(Hit::Playing);
        }
        items.sort_by_key(|&h| {
            let r = self.rect(h);
            (r.top as i32, r.left as i32)
        });
        all.extend(items);
        if let Some(n) = self.now.as_ref().filter(|_| self.soft && !self.editing && self.arranged.playing_at.is_some()) {
            all.extend([n.can_prev, n.can_toggle, n.can_next].into_iter().enumerate().filter(|b| b.1).map(|b| Hit::Media(b.0)));
        }
        if self.editing {
            all.extend((0..if self.soft { self.spare_items().len() } else { self.spares().len() }).map(Hit::Spare));
        }
        for &sl in &self.sliders {
            all.push(Hit::Icon(sl));
            all.push(Hit::Track(sl));
            if self.devices_for(sl) {
                all.push(Hit::Devices(sl));
            }
        }
        if self.battery().is_some() {
            all.push(Hit::Battery);
        }
        all.extend([Hit::Edit, Hit::Settings, Hit::Power]);
        all
    }

    fn screen(&self, r: D2D_RECT_F) -> RECT {
        let p = self.stage.laid();
        let down = self.lift();
        RECT {
            left: p.left + r.left as i32,
            top: p.top + (r.top + down) as i32,
            right: p.left + r.right as i32,
            bottom: p.top + (r.bottom + down) as i32,
        }
    }

    fn slider_name(&self, sl: Slider) -> String {
        match sl {
            Slider::Volume => crate::lang::t(words::VOLUME).into(),
            Slider::Mic => crate::lang::t(words::MICROPHONE).into(),
            Slider::Brightness(_) => {
                let all: Vec<Slider> = self.sliders.iter().copied().filter(|s| matches!(s, Slider::Brightness(_))).collect();
                match all.iter().position(|&s| s == sl) {
                    Some(i) if all.len() > 1 => format!("{} {}", crate::lang::t(words::BRIGHTNESS), i + 1),
                    _ => crate::lang::t(words::BRIGHTNESS).into(),
                }
            }
        }
    }

    fn a11y_nodes(&self) -> Vec<Node> {
        if !self.open {
            return Vec::new();
        }
        if self.sub.is_some() {
            return self.sub_nodes();
        }
        let mut nodes: Vec<Node> = self.a11y_hits()
            .into_iter()
            .map(|hit| {
                let rect = self.screen(self.rect(hit));
                // As it's drawn: circles and pills, less round when two places tall.
                let round = if self.soft { soft::corner(self.rect(hit), self.s) } else { 4.0 * self.s };
                let key = self.a11y_key(hit);
                // (A control with a submenu says how to get at it.)
                let more = !self.editing && matches!(hit, Hit::Tile(_)) && self.item_of(hit).is_some_and(|i| sub::page_of(i).is_some());
                let node = |role, name: String| {
                    let node = Node::new(key, role, name, rect).round(round);
                    if more { node.help(crate::lang::t("The menu key shows more")) } else { node }
                };
                match hit {
                    Hit::Tile(i) => {
                        let Some(&tile) = self.tiles.get(i) else { return node(Role::Button, String::new()) };
                        let shown = self.shown.borrow().iter().any(|x| x.0 == Key::Item(Item::Tile(tile)) && x.2);
                        if self.editing {
                            node(Role::Button, words::take_away(tile.label())).help(crate::lang::t(words::EDIT_KEYS))
                        } else if matches!(tile, Tile::Wifi | Tile::Bluetooth | Tile::Mute | Tile::Hdr | Tile::DarkMode) {
                            node(Role::Toggle, tile.label().into()).on(shown)
                        } else {
                            node(Role::Button, tile.label().into())
                        }
                    }
                    Hit::Playing => {
                        let song = self.now.as_ref().map(|n| format!("{}, {}", n.title, n.artist)).unwrap_or_default();
                        if self.editing {
                            node(Role::Button, words::take_away(crate::lang::t(words::NOW_PLAYING))).help(crate::lang::t(words::EDIT_KEYS))
                        } else {
                            node(Role::Button, crate::lang::t(words::NOW_PLAYING).into()).help(song)
                        }
                    }
                    Hit::Spare(i) => node(Role::Button, words::add(&self.spare_at(i).map(item_name).unwrap_or_default())),
                    Hit::Media(0) => node(Role::Button, crate::lang::t(words::PREVIOUS).into()),
                    Hit::Media(1) => node(Role::Button, crate::lang::t(words::PLAY_PAUSE).into()),
                    Hit::Media(_) => node(Role::Button, crate::lang::t(words::NEXT).into()),
                    Hit::Icon(sl) => match sl {
                        Slider::Volume => node(Role::Toggle, crate::lang::t(words::MUTE).into()).on(self.volume.is_some_and(|v| v.1)),
                        Slider::Mic => node(Role::Toggle, crate::lang::t(words::MUTE_MIC).into()).on(self.mic.is_some_and(|v| v.1)),
                        // (One for each screen: each says whose it is.)
                        Slider::Brightness(_) => node(Role::Button, format!("{}, {}", self.slider_name(sl), crate::lang::t(words::DISPLAY_SETTINGS))),
                    },
                    Hit::Track(sl) => {
                        let now = (self.value(sl) * 100.0).round() as f64;
                        let mut n = node(Role::Slider, self.slider_name(sl))
                            .range(0.0, 100.0, 2.0, now)
                            .value(format!("{now:.0}%"));
                        n.round = 8.0 * self.s;
                        n
                    }
                    Hit::Devices(Slider::Mic) => node(Role::Button, crate::lang::t(words::CHOOSE_MIC).into()),
                    Hit::Devices(Slider::Brightness(_)) => node(Role::Button, crate::lang::t("Display").into()),
                    Hit::Devices(_) => node(Role::Button, crate::lang::t(words::CHOOSE_SPEAKERS).into()),
                    // (Not in the list: a control's menu key opens its submenu.)
                    Hit::Open(_) | Hit::More(_) => node(Role::Button, String::new()),
                    Hit::Battery => {
                        let (charge, plugged) = self.battery().unwrap_or_default();
                        node(Role::Button, crate::lang::t(words::BATTERY).into()).value(words::battery(charge, plugged))
                    }
                    Hit::Edit => node(Role::Button, if self.editing { crate::lang::t(words::DONE) } else { crate::lang::t(words::EDIT_BUTTONS) }.into()),
                    Hit::Settings => node(Role::Button, crate::lang::t(words::WINDOWS_SETTINGS).into()),
                    Hit::Power => node(Role::Button, crate::lang::t(words::POWER).into()),
                    Hit::Recent => {
                        let r = self.recent.as_ref();
                        node(Role::Button, if r.is_some_and(|r| r.camera) { crate::lang::t(words::CAMERA_USED) } else { crate::lang::t(words::MIC_USED) }.into())
                    }
                    Hit::Grip(_) => node(Role::Button, String::new()),
                }
            })
            .collect();
        if self.editing {
            let none = if self.soft { self.spare_items().is_empty() } else { self.spares().is_empty() };
            let name = match (self.soft, none) {
                (true, true) => crate::lang::t(words::ALL_SHOWN),
                (true, false) => crate::lang::t(words::ADD_CONTROL),
                (false, true) => crate::lang::t(words::ALL_TILES),
                (false, false) => crate::lang::t(words::ADD),
            };
            let p = self.stage.panel();
            let top = self.add_y();
            let rect = self.screen(D2D_RECT_F { left: 16.0 * self.s, top, right: (p.right - p.left) as f32 - 16.0 * self.s, bottom: top + 24.0 * self.s });
            // Before the first of the ones it names.
            let first = self.a11y_hits().iter().position(|h| matches!(h, Hit::Spare(_))).unwrap_or_else(|| self.a11y_hits().iter().position(|h| matches!(h, Hit::Icon(_) | Hit::Edit)).unwrap_or(nodes.len()));
            nodes.insert(first.min(nodes.len()), Node::new(a11y::id(OTHER, "add"), Role::Text, name, rect).heading());
        }
        nodes
    }

    fn a11y_move(&mut self, item: Item, dx: i32, dy: i32) {
        if self.resizing.is_some() || self.drag.is_some() {
            return;
        }
        if self.soft {
            let Some((_, col, row)) = self.places().into_iter().find(|x| x.0 == item) else { return };
            let to = ((col as i32 + dx).max(0) as usize, (row as i32 + dy).max(0) as usize);
            // As when it's carried there: the others make room.
            self.move_tiles(|q| q.move_now(item, to));
        } else {
            // Among the ones on screen: hidden ones keep their turn.
            let shown: Vec<Item> = self.visible_tiles().map(|(_, t)| Item::Tile(t)).collect();
            let mut order = self.order();
            if !swap_shown(&mut order, &shown, item, dx + dy * 3) {
                return;
            }
            self.move_tiles(|q| q.set_order(order));
        }
        self.keep();
    }

    fn a11y_resize(&mut self, item: Item, by: i32) {
        let (r, now) = self.button(item);
        if r.right <= r.left || self.resizing.is_some() || self.drag.is_some() {
            return;
        }
        let sizes = item.sizes();
        let i = sizes.iter().position(|&s| s == now).unwrap_or(0) as i32;
        let to = sizes[(i + by).clamp(0, sizes.len() as i32 - 1) as usize];
        if to != now {
            self.move_tiles(|q| q.set_size(item, to));
            self.keep();
        }
    }
}

/// Swaps `item` with the one `by` places along among those `shown`. False: nothing moved.
fn swap_shown<T: Copy + PartialEq>(order: &mut [T], shown: &[T], item: T, by: i32) -> bool {
    let Some(i) = shown.iter().position(|&x| x == item) else { return false };
    let other = shown[(i as i32 + by).clamp(0, shown.len() as i32 - 1) as usize];
    let at = |x: T| order.iter().position(|&o| o == x);
    match (at(item), at(other)) {
        (Some(a), Some(b)) if a != b => {
            order.swap(a, b);
            true
        }
        _ => false,
    }
}

#[test]
fn a_move_skips_what_isnt_shown() {
    let mut order = ['p', 'a', 'h', 'b'];
    assert!(swap_shown(&mut order, &['a', 'b'], 'a', 1));
    assert_eq!(order, ['p', 'b', 'h', 'a']);
    assert!(!swap_shown(&mut order, &['b', 'a'], 'b', -1));
}

fn item_name(item: Item) -> String {
    match item {
        Item::Tile(t) => t.label().into(),
        Item::Playing => crate::lang::t(words::NOW_PLAYING).into(),
    }
}

fn act(_: HWND, key: u64, act: Act) {
    if with(|c| c.open_sub().is_some()) == Some(true) {
        if with(|c| c.sub_act(key, act)) == Some(true) {
            follow_up();
        }
        return;
    }
    // (A button's menu key opens its submenu, as a right-click does.)
    let found = with(|c| c.a11y_hits().into_iter().find(|&h| c.a11y_key(h) == key)).flatten();
    let Some(hit) = found else { return };
    // Where its middle is, as a click there would be.
    let middle = || {
        with(|c| {
            let r = c.rect(hit);
            ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0 + c.lift())
        })
    };
    match (hit, act) {
        // A slider is moved, not pressed.
        (Hit::Track(sl), Act::Step(by)) => {
            with(|c| {
                let v = (c.value(sl) + by as f32 * 0.02).clamp(0.0, 1.0);
                c.set(sl, v);
            });
        }
        (Hit::Track(sl), Act::Set(v)) => {
            with(|c| c.set(sl, (v as f32 / 100.0).clamp(0.0, 1.0)));
        }
        (Hit::Track(_), _) => {}
        (_, Act::Press) => {
            if let Some((x, y)) = middle() {
                click(x, y, false);
            }
        }
        // The right-click: a button's settings page, or its sizes while choosing.
        (_, Act::Menu) => {
            if let Some((x, y)) = middle() {
                click(x, y, true);
            }
        }
        (Hit::Tile(_) | Hit::Playing, Act::Move(dx, dy)) => {
            with(|c| {
                if let Some(item) = c.item_of(hit).filter(|_| c.editing) {
                    c.a11y_move(item, dx, dy);
                }
            });
        }
        (Hit::Tile(_) | Hit::Playing, Act::Resize(by)) => {
            with(|c| {
                if let Some(item) = c.item_of(hit).filter(|_| c.editing) {
                    c.a11y_resize(item, by);
                }
            });
        }
        _ => {}
    }
}
