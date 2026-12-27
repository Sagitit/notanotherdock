//! The installer for screen readers. It works from the keyboard by itself.

use super::*;
use crate::a11y::{self, Act, Kind as Window, Node, Role, Surface, words};

pub(super) static SURFACE: Surface = Surface {
    kind: Window::Dialog,
    name: |_| crate::lang::t(words::SETUP).into(),
    nodes: |_| with(|w| w.a11y_nodes()),
    act,
    own_focus: Some(|_| with(|w| w.focus_shown.then(|| key_of(w.focus))).flatten()),
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |hwnd| a11y::visible(hwnd),
    back: a11y::stays,
};

fn key_of(t: Target) -> u64 {
    a11y::id(1, t as u8)
}

impl Win {
    fn a11y_nodes(&self) -> Vec<Node> {
        let mut at = POINT::default();
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut at);
        }
        let screen = |r: D2D_RECT_F| RECT { left: at.x + r.left as i32, top: at.y + r.top as i32, right: at.x + r.right as i32, bottom: at.y + r.bottom as i32 };
        let (title, sub) = self.texts();
        let head = screen(rect(40.0 * self.s, 48.0 * self.s, self.w - 40.0 * self.s, 92.0 * self.s));
        let mut nodes = vec![Node::new(a11y::id(2, 0), Role::Text, &title, head).help(sub)];
        for &(r, t) in self.hits.borrow().iter() {
            let n = |role, name: &str| Node::new(key_of(t), role, name, screen(r)).round(6.0 * self.s);
            nodes.push(match t {
                Target::Primary => n(Role::Button, primary_label(&self.view, self.kind)),
                Target::Secondary => n(Role::Button, secondary_label(self.kind)),
                Target::Tertiary => n(Role::Button, crate::lang::t(words::CANCEL)),
                Target::Check => n(Role::Toggle, crate::lang::t(words::DELETE_SETTINGS)).on(self.delete_settings),
            });
        }
        nodes
    }
}

fn act(hwnd: HWND, key: u64, act: Act) {
    if !matches!(act, Act::Press) {
        return;
    }
    let shut = with(|w| {
        let found = w.hits.borrow().iter().map(|x| x.1).find(|&t| key_of(t) == key);
        let shut = found.is_some_and(|t| w.activate(t));
        w.paint_now();
        shut
    });
    if shut == Some(true) {
        close(hwnd);
    }
}
