//! Menus and widgets' panels for the keyboard and screen readers. A menu moves its own
//! highlight (arrows, Tab, Enter, Esc); this reads it out and shows where it is.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

const ROW: u32 = 1;
const PANEL: u32 = 2;

pub(super) static SURFACE: Surface = Surface {
    kind: Kind::Menu,
    name: |_| crate::lang::t(words::MENU).into(),
    nodes: |_| with(|m| m.a11y_nodes()),
    act,
    own_focus: Some(|_| with(|m| m.hover.and_then(|h| m.rows.get(h)).map(|r| a11y::id(ROW, r.at))).flatten()),
    arrive: |_| {
        with(|m| {
            if m.hover.is_none() {
                m.step(1);
                m.draw();
            }
        });
    },
    leave: a11y::nothing,
    open: |_| is_open(),
    back: a11y::stays,
};

impl Menu {
    fn a11y_nodes(&self) -> Vec<Node> {
        if !self.open {
            return Vec::new();
        }
        let s = self.s;
        // (Where the menu is laid out, which its window can be larger than.)
        // (As the window counts it: what's mirrored is turned over afterwards.)
        let f = self.stage.frame();
        let window_left = if crate::gfx::is_mirrored(self.hwnd) { f.left + f.right - (self.win.0 + self.win.2) } else { self.win.0 };
        let window_top = self.win.1;
        let (placed, _) = self.placed(true);
        let top = self.panel_top();
        let pad = self.steps().pad;
        let panel = self.entries.iter().find_map(|e| match e {
            Entry::Panel(p) => Some(p.clone()),
            _ => None,
        });
        let mut nodes = Vec::new();
        for (r, p) in self.rows.iter().zip(&placed) {
            let Some(entry) = self.entry(r.at) else { continue };
            let (left, right) = r.bounds(self.w, pad);
            let y = p.top - self.scroll + top;
            let rect = RECT {
                left: window_left + (left * s).round() as i32,
                top: window_top + (y * s).round() as i32,
                right: window_left + (right * s).round() as i32,
                bottom: window_top + ((y + r.h) * s).round() as i32,
            };
            let key = a11y::id(ROW, r.at);
            let node = |role, name: &str| Node::new(key, role, name, rect).round(6.0 * s);
            let n = match entry {
                Entry::Item { text, mark, enabled, .. } => match mark {
                    Mark::Switch(on) | Mark::Tick(on) => node(Role::Toggle, text).on(*on),
                    _ => node(Role::MenuItem, text),
                }
                .enabled(*enabled),
                Entry::Group { text, .. } => node(Role::MenuItem, text).expanded(self.unfolded == Some(r.at.0)),
                Entry::Header(text) | Entry::FolderTitle(text) | Entry::Label(text) => node(Role::Text, text),
                Entry::Separator | Entry::Spot(_) | Entry::Panel(_) => match entry {
                    Entry::Spot(spot) => {
                        let name = panel.as_ref().map(|p| p.spot_name(spot)).unwrap_or_default();
                        node(Role::Button, &name)
                    }
                    Entry::Panel(panel) => Node::new(a11y::id(PANEL, 0), Role::Text, &panel.spoken(), rect),
                    _ => continue,
                },
                Entry::Field { text, hint, secret, .. } => {
                    let now = self.editing.as_ref().map(|e| e.1.text().to_string()).unwrap_or_else(|| text.clone());
                    // (A password isn't read out.)
                    let now = if *secret { "\u{2022}".repeat(now.chars().count()) } else { now };
                    node(Role::Edit, hint).value(now)
                }
                Entry::Rich { title, detail, .. } => node(Role::MenuItem, title).help(detail.clone()),
                Entry::Meter { title, detail, fraction } => {
                    node(Role::Meter, title).value(format!("{:.0}%", fraction * 100.0)).help(detail.clone())
                }
                Entry::Card { id, card } => {
                    node(if id.is_some() { Role::MenuItem } else { Role::Text }, &card.spoken())
                }
                Entry::Source { title, detail, on, .. } => node(Role::Choice, title).help(detail.clone()).on(*on),
                Entry::Footer { text, .. } => node(Role::MenuItem, text),
                Entry::Button { symbol, enabled, .. } => node(Role::Button, words::symbol(*symbol)).enabled(*enabled),
                Entry::Tile { name, .. } => node(Role::Button, name),
            };
            nodes.push(n);
        }
        nodes
    }
}

fn act(_: HWND, key: u64, act: Act) {
    match act {
        Act::Press => {
            let picked = with(|m| {
                let i = m.rows.iter().position(|r| a11y::id(ROW, r.at) == key).filter(|&i| m.active(i))?;
                m.hover = Some(i);
                m.scroll_to(i);
                let p = m.press(i);
                m.draw();
                p
            })
            .flatten();
            picked_row(picked);
        }
        Act::Text(text) => {
            let id = with(|m| {
                m.rows.iter().find(|r| a11y::id(ROW, r.at) == key).and_then(|r| match m.entry(r.at) {
                    Some(Entry::Field { id, .. }) => Some(*id),
                    _ => None,
                })
            })
            .flatten();
            if let Some(id) = id {
                TYPED.with(|x| *x.borrow_mut() = Some(text));
                TOGGLED.with(|x| x.set(Some(id)));
            }
        }
        _ => {}
    }
}
