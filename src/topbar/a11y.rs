//! The top bar for the keyboard and screen readers.

use super::*;
use crate::a11y::{self, Act, Kind, Node, Role, Surface, words};

const PART: u32 = 1;

pub(crate) static SURFACE: Surface = Surface {
    kind: Kind::Toolbar,
    name: |_| crate::lang::t(words::TOP_BAR).into(),
    nodes,
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: a11y::visible,
    back: a11y::stays,
};

fn key_of(part: Part, shown: &Words) -> u64 {
    match part {
        // A tray icon is known by itself, not by its place.
        Part::Tray(i) => a11y::id(PART, ("tray", shown.tray.get(i).map(|t| t.key.as_str()))),
        Part::Widget(id) => a11y::id(PART, ("widget", id.key())),
        _ => a11y::id(PART, ("part", std::mem::discriminant(&part))),
    }
}

impl Bar {
    fn a11y_nodes(&self) -> Vec<Node> {
        let tips = crate::tray::visible();
        let shown = &self.shown;
        let mut parts = self.parts.clone();
        parts.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));
        parts
            .iter()
            .filter_map(|&(part, _)| {
                let rect = self.laid_rect(part)?;
                let (name, value) = match part {
                    Part::Dock => (crate::lang::t(words::DOCK_MENU).to_string(), String::new()),
                    Part::App => (shown.app.clone(), crate::lang::t(words::MENU).to_string()),
                    Part::Windows => ("Windows".to_string(), crate::lang::t(words::MENU).to_string()),
                    Part::Widget(id) => {
                        let text = shown.widgets.iter().find(|w| w.0 == id).map(|(_, b)| {
                            let mut all = vec![b.text.clone()];
                            all.extend(b.more.iter().map(|b| b.text.clone()));
                            all.retain(|t| !t.is_empty());
                            all.join(", ")
                        });
                        (id.title().to_string(), text.unwrap_or_default())
                    }
                    Part::Tray(i) => {
                        let key = &shown.tray.get(i)?.key;
                        (tips.iter().find(|t| &t.key == key).map(|t| t.tip.clone()).unwrap_or_default(), String::new())
                    }
                    Part::Hidden => (crate::lang::t(words::SHOW_HIDDEN_ICONS).to_string(), String::new()),
                    Part::Language => (crate::lang::t(words::LANGUAGE).to_string(), shown.language.as_ref().map(|l| l.0.clone()).unwrap_or_default()),
                    Part::Network => (crate::lang::t(words::NETWORK).to_string(), String::new()),
                    Part::Search => (crate::lang::t(words::SEARCH).to_string(), String::new()),
                    Part::Controls => (crate::lang::t(words::QUICK_SETTINGS).to_string(), String::new()),
                    Part::Battery => (crate::lang::t(words::BATTERY).to_string(), shown.battery.map(|(p, _)| format!("{p}%")).unwrap_or_default()),
                    Part::Bell => (crate::lang::t(words::NOTIFICATIONS).to_string(), shown.notes.to_string()),
                    Part::Clock => (crate::lang::t(words::CLOCK).to_string(), shown.clock.clone()),
                };
                Some(Node::new(key_of(part, shown), Role::Button, name, rect).value(value).round((rect.bottom - rect.top) as f32 / 2.0))
            })
            .collect()
    }
}

fn nodes(hwnd: HWND) -> Option<Vec<Node>> {
    with(hwnd, |b| b.a11y_nodes())
}

fn act(hwnd: HWND, key: u64, act: Act) {
    let Some(part) = with(hwnd, |b| b.parts.iter().map(|p| p.0).find(|&p| key_of(p, &b.shown) == key)).flatten() else { return };
    match act {
        Act::Press => press(hwnd, part),
        Act::Menu => match part {
            Part::Tray(_) => tray_click(hwnd, part, crate::tray::Click::Right),
            Part::Widget(_) => unsafe {
                let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(1));
            },
            _ if part.has_menu() => press(hwnd, part),
            _ => {}
        },
        Act::Move(dx, dy) => {
            if let Part::Widget(id) = part {
                move_widget(hwnd, id, dx + dy);
            }
        }
        _ => {}
    }
}

/// Swaps widget `id` with its neighbour on the bar.
fn move_widget(hwnd: HWND, id: WidgetId, by: i32) {
    let mut shown: Vec<WidgetId> = with(hwnd, |b| b.shown.widgets.iter().map(|w| w.0).collect()).unwrap_or_default();
    let Some(i) = shown.iter().position(|w| *w == id) else { return };
    let to = i as i64 + by as i64;
    if to < 0 || to >= shown.len() as i64 {
        return;
    }
    shown.swap(i, to as usize);
    WIDGETS.with(|w| {
        if let Ok(mut w) = w.try_borrow_mut() {
            w.sort_by_key(|w| shown.iter().position(|s| *s == w.id()).unwrap_or(usize::MAX));
        }
    });
    freshen();
    crate::edit_config(|c| {
        let mut order = crate::widgets::order(c);
        order.sort_by_key(|(_, id)| shown.iter().position(|s| s == id).unwrap_or(usize::MAX));
        c.widgets.widget_order = crate::widgets::merge_order(&c.widgets.widget_order, &order);
    });
    with(hwnd, |b| {
        b.refresh();
        b.light();
    });
    a11y::announce(hwnd, if by < 0 { crate::lang::t(words::MOVED_BACK) } else { crate::lang::t(words::MOVED_ON) });
}

pub(crate) fn keyboard_places() -> Vec<(HWND, &'static Surface)> {
    BARS.with(|b| b.try_borrow().map(|bars| bars.iter().map(|b| (b.hwnd, &SURFACE)).collect()).unwrap_or_default())
}
