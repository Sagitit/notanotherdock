//! The hidden icons for the keyboard and screen readers. Enter clicks one, Apps (or
//! Shift+F10) opens its menu, Ctrl and an arrow shows it next to the clock.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

pub(super) static SURFACE: Surface = Surface {
    kind: Kind::Panel,
    name: |_| crate::lang::t(words::HIDDEN_ICONS).into(),
    nodes: |_| with(|o| o.a11y_nodes()),
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |_| is_open(),
    back: a11y::stays,
};

impl Overflow {
    fn a11y_nodes(&self) -> Vec<Node> {
        if !self.open {
            return Vec::new();
        }
        let (w, _) = self.size();
        let panel = self.stage.panel();
        self.icons
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let r = self.cell_rect(i, w);
                let rect = RECT { left: panel.left + r.left as i32, top: panel.top + r.top as i32, right: panel.left + r.right as i32, bottom: panel.top + r.bottom as i32 };
                Node::new(a11y::id(1, &t.key), Role::Button, &t.tip.replace(['\r', '\n'], " "), rect).round(6.0 * self.s)
            })
            .collect()
    }
}

fn act(_: HWND, key: u64, act: Act) {
    let found = with(|o| {
        let i = o.icons.iter().position(|t| a11y::id(1, &t.key) == key)?;
        Some((o.icons[i].key.clone(), o.cell_screen(i)))
    })
    .flatten();
    let Some((icon, at)) = found else { return };
    match act {
        Act::Press => press(icon, at, false),
        Act::Menu => press(icon, at, true),
        Act::Move(..) => crate::tray::set_promoted(&icon, true),
        _ => {}
    }
}
