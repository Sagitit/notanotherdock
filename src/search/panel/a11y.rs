//! The dock's search for screen readers. It already works from the keyboard; this says what's
//! in it and which result is picked.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

pub(super) static SURFACE: Surface = Surface {
    kind: Kind::Panel,
    name: |_| crate::lang::t(words::SEARCH).into(),
    nodes: |_| with(|p| p.a11y_nodes()),
    act,
    own_focus: Some(|_| with(|p| (p.open && !p.list.hits.is_empty()).then(|| p.a11y_key(p.list.selected))).flatten()),
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |_| with(|p| p.open) == Some(true),
    back: a11y::stays,
};

impl DockSearch {
    fn a11y_key(&self, i: usize) -> u64 {
        self.list.hits.get(i).map_or(0, |x| a11y::id(2, (x.kind, &x.target, &x.name)))
    }

    fn a11y_nodes(&self) -> Vec<Node> {
        if !self.open {
            return Vec::new();
        }
        let panel = self.stage.panel();
        let s = self.s;
        let rect = |top: f32, height: f32| RECT {
            left: panel.left + (8.0 * s) as i32,
            top: panel.top + (top * s) as i32,
            right: panel.left + ((self.width - 8.0) * s) as i32,
            bottom: panel.top + ((top + height) * s) as i32,
        };
        let field = if self.cfg.search.floating { 0.0 } else { self.result_height() };
        let mut nodes = vec![Node::new(a11y::id(1, "field"), Role::Edit, crate::lang::t(words::SEARCH), rect(field, self.bar_h)).value(self.input.edit.text().to_string())];
        let shown = self.list.first..self.list.hits.len().min(self.list.first + self.list.capacity());
        for i in shown {
            let x = &self.list.hits[i];
            let n = Node::new(self.a11y_key(i), Role::MenuItem, &x.name, rect(self.row_top((i - self.list.first) as f32), ROW))
                .help(words::position(i + 1, self.list.hits.len()))
                .round(8.0 * s);
            nodes.push(n);
        }
        nodes
    }
}

fn act(_: HWND, key: u64, act: Act) {
    match act {
        Act::Press => {
            let found = with(|p| (0..p.list.hits.len()).find(|&i| p.a11y_key(i) == key)).flatten();
            if let Some(i) = found {
                launch(Some(i));
            }
        }
        Act::Text(text) => {
            with(|p| {
                p.input.edit.select_all();
                p.insert(&text);
            });
        }
        _ => {}
    }
}
