//! The setup screens for screen readers. They work from the keyboard by themselves.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

pub(super) static SURFACE: Surface = Surface {
    kind: Kind::Dialog,
    name: |_| crate::lang::t(words::SETUP).into(),
    nodes: |_| with(|s| s.a11y_nodes()),
    act,
    own_focus: Some(|_| with(|s| s.focus.map(|t| s.a11y_key(t))).flatten()),
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |hwnd| a11y::visible(hwnd),
    back: a11y::stays,
};

impl Setup {
    /// The same for a thing however often it's painted.
    fn a11y_key(&self, t: Target) -> u64 {
        let which = match t {
            Target::Next => "next".to_string(),
            Target::Back => "back".into(),
            Target::Skip => "skip".into(),
            Target::Look(i) => format!("look {i}"),
            Target::Position(p) => format!("edge {}", p.key()),
            Target::Toggle(k) => k.into(),
            Target::Dot(i) => format!("page {i}"),
            Target::Mode(i) => format!("mode {i}"),
        };
        a11y::id(1, (self.page, which))
    }

    fn a11y_nodes(&self) -> Vec<Node> {
        let mut at = POINT::default();
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut at);
        }
        let screen = |r: D2D_RECT_F| RECT { left: at.x + r.left as i32, top: at.y + r.top as i32, right: at.x + r.right as i32, bottom: at.y + r.bottom as i32 };
        let (title, sub) = page_words(self.page);
        let mut nodes = vec![Node::new(a11y::id(2, self.page), Role::Text, title, screen(rect(40.0 * self.s, 56.0 * self.s, self.w - 40.0 * self.s, 104.0 * self.s))).help(sub.to_string())];
        for &(r, t) in self.hits.borrow().iter() {
            let n = |role, name: &str| Node::new(self.a11y_key(t), role, name, screen(r)).round(6.0 * self.s);
            nodes.push(match t {
                Target::Next => n(Role::Button, if self.page == 0 { crate::lang::t(words::GET_STARTED) } else if self.page + 1 == PAGES { crate::lang::t(words::FINISH) } else { crate::lang::t(words::NEXT) }),
                Target::Back => n(Role::Button, crate::lang::t(words::BACK)),
                Target::Skip => n(Role::Button, crate::lang::t(words::SKIP)),
                Target::Look(i) => n(Role::Choice, crate::lang::t(LOOKS[i].1)).on(self.look() == Some(i)),
                Target::Position(p) => n(Role::Choice, crate::lang::t(match p { crate::config::Edge::Left => crate::lang::nt!("Left"), crate::config::Edge::Right => crate::lang::nt!("Right"), _ => crate::lang::nt!("Bottom") })).on(self.cfg.layout.dock_edge == p),
                Target::Toggle(k) => {
                    let card = TASKBAR_CARDS.iter().chain(&FINAL_CARDS).chain(&PLACE_CARDS).find(|c| c.0 == k);
                    n(Role::Toggle, card.map_or(k, |c| crate::lang::t(c.2))).help(card.map_or("", |c| crate::lang::t(c.3)).to_string()).on(self.get_bool(k))
                }
                Target::Dot(i) => n(Role::Tab, &words::position(i + 1, PAGES)).on(i == self.page),
                Target::Mode(i) => {
                    let m = crate::startup::MODES[i];
                    n(Role::Choice, crate::lang::t(m.1)).help(crate::lang::t(m.3).to_string()).on(crate::startup::mode() == m.0)
                }
            });
        }
        nodes
    }
}

fn act(hwnd: HWND, key: u64, act: Act) {
    if !matches!(act, Act::Press) {
        return;
    }
    let done = with(|s| {
        let found = s.hits.borrow().iter().find(|(_, t)| s.a11y_key(*t) == key).copied();
        let Some((r, t)) = found else { return false };
        s.pressed = Some(t);
        s.on_up((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0)
    });
    if done == Some(true) {
        finish(hwnd);
    }
}
