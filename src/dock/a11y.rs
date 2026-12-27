//! The dock for the keyboard and screen readers: its apps, widgets and clock-and-tray parts.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};
use crate::widgets::Strip;

const APP: u32 = 1;
const WIDGET: u32 = 2;
const STATUS: u32 = 3;
const DOCK: u32 = 4;

pub(crate) static SURFACE: Surface = Surface {
    kind: Kind::Toolbar,
    name: |_| crate::lang::t(words::DOCK).into(),
    nodes,
    act,
    own_focus: None,
    arrive,
    leave,
    open: a11y::visible,
    back: a11y::stays,
};

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Dock) -> R) -> Option<R> {
    crate::DOCKS.with(|d| d.try_borrow_mut().ok()?.iter_mut().find(|d| d.hwnd == hwnd).map(f))
}

fn nodes(hwnd: HWND) -> Option<Vec<Node>> {
    with(hwnd, |d| d.a11y_nodes())
}

fn act(hwnd: HWND, key: u64, act: Act) {
    with(hwnd, |d| d.a11y_act(key, act));
}

fn arrive(hwnd: HWND) {
    with(hwnd, |d| d.untuck());
}

fn leave(hwnd: HWND) {
    with(hwnd, |d| {
        if !d.pointer.hovering {
            d.schedule_tuck();
        }
    });
}

/// What a node stands for.
enum Part {
    App(usize),
    Widget(usize, usize),
    Status(usize),
    Menu,
}

impl Dock {
    /// The dock's parts in the order they stand, each with its node.
    fn a11y_parts(&self) -> Vec<(Node, Part)> {
        let m = self.metrics();
        let mut wr = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut wr);
        }
        // (A dock that slid away is still where it comes back to.)
        let at = |l: f32, t: f32, r: f32, b: f32| {
            // (Counted from the window's left corner: a mirrored window's places are turned over later.)
            let p = self.physical(RECT { left: l.round() as i32, top: t.round() as i32, right: r.round() as i32, bottom: b.round() as i32 });
            RECT { left: wr.left + p.left, top: wr.top + p.top, right: wr.left + p.right, bottom: wr.top + p.bottom }
        };
        let plate = m.win_h - m.plate_h;
        let round = 8.0 * m.s;
        // What stands on the dock's pills follows their corners.
        let pill = ((self.cfg.layout.corner_radius * m.s).min(m.plate_h / 2.0) - 4.0 * m.s).max(round);
        let mut parts: Vec<(f32, Node, Part)> = Vec::new();
        for (i, it) in self.items.iter().enumerate() {
            let (Some(&c), Some(&s)) = (self.layout.centers.get(i), self.layout.scales.get(i)) else { continue };
            let size = m.base * s;
            let mut help = Vec::new();
            if self.folder_at(i).is_some() {
                help.push(crate::lang::t(words::FOLDER).to_string());
            }
            if !it.windows.is_empty() {
                help.push(format!("{}, {}", crate::lang::t(words::RUNNING), words::windows(it.windows.len())));
            }
            if it.alert != crate::notes::Alert::default() {
                help.push(crate::lang::t(words::WANTS_ATTENTION).into());
            }
            let rect = at(c - size / 2.0, m.win_h - m.pad - size, c + size / 2.0, m.win_h - m.pad);
            let node = Node::new(a11y::id(APP, &it.key), Role::Button, it.name.clone(), rect).help(help.join(". ")).round(round);
            parts.push((c, node, Part::App(i)));
        }
        for (i, w) in self.strip.slots.iter().enumerate() {
            let Some(&left) = self.layout.widget_left.get(i).filter(|l| !l.is_nan()) else { continue };
            let id = w.widget.id();
            let title = id.title();
            let brief = w.widget.brief();
            let mut reading = vec![brief.text.clone()];
            reading.extend(brief.more.iter().map(|b| b.text.clone()));
            reading.retain(|t| !t.is_empty());
            let top = plate + 4.0 * m.s;
            let bottom = m.win_h - 4.0 * m.s;
            let zones = w.zones.len();
            for z in 0..zones.max(1) {
                let (l, r) = w.zones.get(z).filter(|_| zones > 1).map_or((0.0, w.state.w), |z| (z[0], z[1]));
                let tip = if z < zones { w.widget.tip(z) } else { String::new() };
                // A widget with several parts (play, skip; each battery) names each.
                let (name, value) = if zones > 1 && !tip.is_empty() {
                    (format!("{title}: {tip}"), String::new())
                } else {
                    (title.to_string(), if tip.is_empty() { reading.join(", ") } else { tip })
                };
                let node = Node::new(a11y::id(WIDGET, (id.key(), z)), Role::Button, name, at(left + l, top, left + r, bottom))
                    .value(value).round(if zones > 1 { round } else { pill });
                parts.push((left + l, node, Part::Widget(i, z)));
            }
        }
        if let Some(st) = self.status.as_ref() {
            for (i, z) in st.zones.iter().enumerate() {
                let (l, r) = (self.layout.status_left + z[0], self.layout.status_left + z[1]);
                let (key, name, value) = self.a11y_zone(i);
                let node = Node::new(a11y::id(STATUS, key), Role::Button, name, at(l, plate + 4.0 * m.s, r, m.win_h - 4.0 * m.s))
                    .value(value).round(pill);
                parts.push((l, node, Part::Status(i)));
            }
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut parts: Vec<_> = parts.into_iter().map(|(_, n, p)| (n, p)).collect();
        // The dock's own menu, on the sliver at its end.
        let end = self.layout.outer_right.max(self.layout.right);
        let node = Node::new(a11y::id(DOCK, 0), Role::Button, crate::lang::t(words::DOCK_MENU), at(end - m.pad, plate, end, m.win_h)).round(round);
        parts.push((node, Part::Menu));
        parts
    }

    fn a11y_nodes(&self) -> Vec<Node> {
        self.a11y_parts().into_iter().map(|p| p.0).collect()
    }

    fn a11y_act(&mut self, key: u64, act: Act) {
        let Some((_, part)) = self.a11y_parts().into_iter().find(|p| p.0.key == key) else { return };
        let m = self.metrics();
        match (part, act) {
            (Part::App(i), Act::Press) => self.activate_or_launch(i),
            (Part::App(i), Act::Menu) => self.show_menu(Some(i)),
            (Part::App(i), Act::Move(x, y)) => self.a11y_move_app(i, x + y),
            (Part::Widget(i, z), Act::Press) => self.use_widget(i, z),
            (Part::Widget(i, _), Act::Menu) => {
                let x = self.layout.widget_left[i] + self.strip.slots[i].state.w / 2.0;
                self.widget_menu(x, m.win_h - m.plate_h / 2.0);
            }
            (Part::Widget(i, _), Act::Move(x, y)) => self.a11y_move_widget(i, x + y),
            (Part::Widget(i, _), Act::Resize(by)) => self.a11y_resize_widget(i, by),
            (Part::Status(i), how @ (Act::Press | Act::Menu)) => {
                let z = self.status.as_ref().and_then(|s| s.zones.get(i).copied()).unwrap_or_default();
                let x = self.layout.status_left + (z[0] + z[1]) / 2.0;
                self.status_click(x, m.win_h - m.plate_h / 2.0, how == Act::Menu);
            }
            (Part::Menu, Act::Press | Act::Menu) => self.show_menu(None),
            _ => {}
        }
    }

    fn a11y_move_app(&mut self, i: usize, by: i32) {
        let Some(p) = self.items.get(i).and_then(|it| it.pin_index) else { return };
        let mut pinned = self.cfg.pinned.clone();
        let to = p as i64 + by as i64;
        if p >= pinned.len() || to < 0 || to >= pinned.len() as i64 {
            return;
        }
        pinned.swap(p, to as usize);
        let of = pinned.len();
        if self.edit_config(|cfg| cfg.pinned = pinned) {
            self.refresh();
            let words = if by < 0 { crate::lang::t(words::MOVED_BACK) } else { crate::lang::t(words::MOVED_ON) };
            a11y::announce(self.hwnd, &format!("{words}. {}", words::position(to as usize + 1, of)));
        }
    }

    fn a11y_move_widget(&mut self, i: usize, by: i32) {
        let mut order: Vec<_> = self.strip.slots.iter().map(|w| (w.strip, w.widget.id())).collect();
        if i >= order.len() {
            return;
        }
        if !step_widget(&mut order, i, by) {
            return;
        }
        let entries = crate::widgets::merge_order(&self.cfg.widgets.widget_order, &order);
        if self.edit_config(|c| c.widgets.widget_order = entries) {
            self.widgets_changed();
            // (Only their order changed, which alone doesn't lay them out again.)
            self.relayout_islands();
            a11y::announce(self.hwnd, if by < 0 { crate::lang::t(words::MOVED_BACK) } else { crate::lang::t(words::MOVED_ON) });
        }
    }

    fn a11y_resize_widget(&mut self, i: usize, by: i32) {
        if !self.sizes() {
            return;
        }
        let Some(slot) = self.strip.slots.get(i) else { return };
        let id = slot.widget.id();
        let to = self.sizes_of(slot);
        let now = (0..3).min_by(|a, b| (to[*a] - slot.want.0).abs().total_cmp(&(to[*b] - slot.want.0).abs())).unwrap_or(1);
        let next = (now as i32 + by).clamp(0, 2) as usize;
        if next != now && self.set_widget_size(id, next).is_some() {
            a11y::announce(self.hwnd, [crate::lang::t("Small"), crate::lang::t("Medium"), crate::lang::t("Large")][next]);
        }
    }
}

/// Moves widget `i` one place on screen (`by`: -1 left, 1 right). The ones before the apps are
/// listed from the apps outwards, so their places run the other way. False: nothing moved.
fn step_widget<T: Copy + PartialEq>(order: &mut Vec<(Strip, T)>, i: usize, by: i32) -> bool {
    let (side, item) = order[i];
    let same: Vec<usize> = (0..order.len()).filter(|&k| order[k].0 == side).collect();
    let Some(at) = same.iter().position(|&k| k == i) else { return false };
    let along = if side == Strip::Left { -by } else { by };
    let to = at as i32 + along.signum();
    if to >= same.len() as i32 {
        return false;
    }
    if to >= 0 {
        order.swap(i, same[to as usize]);
        return true;
    }
    // Past the apps: next to them on their other side.
    let other = if side == Strip::Left { Strip::Right } else { Strip::Left };
    order.remove(i);
    let first = order.iter().position(|x| x.0 == other).unwrap_or(order.len());
    order.insert(first, (other, item));
    true
}

#[test]
fn a_widget_moves_the_way_the_arrow_points() {
    use Strip::{Left, Right};
    // On screen: b a | apps | c d
    let mut order = vec![(Left, 'a'), (Left, 'b'), (Right, 'c'), (Right, 'd')];
    assert!(step_widget(&mut order, 1, 1));
    assert_eq!(order, [(Left, 'b'), (Left, 'a'), (Right, 'c'), (Right, 'd')]);
    assert!(step_widget(&mut order, 0, 1));
    assert_eq!(order, [(Left, 'a'), (Right, 'b'), (Right, 'c'), (Right, 'd')]);
    assert!(step_widget(&mut order, 1, -1));
    assert_eq!(order, [(Left, 'b'), (Left, 'a'), (Right, 'c'), (Right, 'd')]);
    assert!(!step_widget(&mut order, 1, -1));
    assert!(!step_widget(&mut order, 3, 1));
}
