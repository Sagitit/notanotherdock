//! The desktop's widgets for the keyboard and screen readers: each card is one stop.

use super::*;
use crate::a11y::{self, Act, Kind as Window, Node, Role, Surface, words};

const CARD: u32 = 1;

pub(crate) static SURFACE: Surface = Surface {
    kind: Window::Toolbar,
    name: |_| crate::lang::t(words::DESKTOP_WIDGET).into(),
    nodes,
    act,
    own_focus: None,
    // (Under the windows like the desktop's icons, it comes up while the keyboard is on it.)
    arrive: |hwnd| unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    },
    leave: order,
    open: a11y::visible,
    back: a11y::stays,
};

fn nodes(hwnd: HWND) -> Option<Vec<Node>> {
    with(|d| {
        let c = d.cards.iter().find(|c| c.hwnd == hwnd)?;
        let (w, h) = pixels_of(c.size, c.s);
        let rect = RECT { left: c.at.0, top: c.at.1, right: c.at.0 + w, bottom: c.at.1 + h };
        let node = Node::new(a11y::id(CARD, c.kind.name()), Role::Button, c.kind.name(), rect)
            .help(c.size.name())
            .round(if Style::of(&d.cfg).look.is_some() { crate::cards::win::desk::CORNER } else { ROUND } * c.s);
        Some(vec![node])
    })?
}

fn act(hwnd: HWND, _: u64, act: Act) {
    let Some(Some((kind, size, at, saved, s))) = with(|d| d.cards.iter().find(|c| c.hwnd == hwnd).map(|c| (c.kind, c.size, c.at, c.saved, c.s))) else { return };
    match act {
        Act::Press => {
            let (w, h) = size.dips();
            click(hwnd, w / 2.0, h / 2.0);
        }
        Act::Menu => menu(hwnd),
        Act::Move(dx, dy) => {
            let step = (GAP * s).round() as i32;
            let (w, h) = pixels_of(size, s);
            let (work, _) = room_at(POINT { x: at.0, y: at.1 });
            let x = (at.0 + dx * step).clamp(work.left, (work.right - w).max(work.left));
            let y = (at.1 + dy * step).clamp(work.top, (work.bottom - h).max(work.top));
            later(kind, Some(Place::Desktop(x, y)), Some(size));
        }
        Act::Resize(by) => {
            let sizes = kind.sizes();
            let Some(i) = sizes.iter().position(|x| *x == size) else { return };
            let next = sizes[(i as i32 + by).clamp(0, sizes.len() as i32 - 1) as usize];
            if next != size {
                later(kind, Some(Place::Desktop(saved.0, saved.1)), Some(next));
                a11y::announce(hwnd, next.name());
            }
        }
        _ => {}
    }
}

pub(crate) fn keyboard_places() -> Vec<(HWND, &'static Surface)> {
    with(|d| {
        let mut cards: Vec<_> = d.cards.iter().map(|c| (c.at, c.hwnd)).collect();
        cards.sort_by_key(|(at, _)| (at.0, at.1));
        cards.into_iter().map(|(_, h)| (h, &SURFACE)).collect()
    })
    .unwrap_or_default()
}
