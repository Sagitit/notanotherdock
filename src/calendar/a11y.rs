//! The notification center and calendar for the keyboard and screen readers. Apps (or
//! Shift+F10) on a widget opens its menu; while widgets are edited, Ctrl and the arrows move
//! one and Ctrl+Shift resizes it.

use super::sheet::Spot;
use super::soft::{answer, widget_menu_at};
use super::*;
use crate::a11y::{self, Act, Kind as Window, Node, Role, Surface, words};
use crate::cards::tile::{self, Kind};

pub(super) static SURFACE: Surface = Surface {
    kind: Window::Panel,
    name: |_| crate::lang::t(words::CALENDAR).into(),
    nodes: |_| with(|c| c.a11y_nodes().into_iter().map(|x| x.0).collect()),
    act,
    own_focus: None,
    arrive: a11y::nothing,
    leave: a11y::nothing,
    open: |_| is_open(),
    back: a11y::stays,
};

#[derive(Clone, Copy)]
enum What {
    Hit(Hit),
    Card(u32),
    Sheet(Spot),
}

impl Calendar {
    /// A place in the window on the screen.
    fn a11y_rect(&self, r: D2D_RECT_F) -> RECT {
        let f = self.stage.frame();
        RECT { left: f.left + r.left as i32, top: f.top + r.top as i32, right: f.left + r.right as i32, bottom: f.top + r.bottom as i32 }
    }

    /// What a widget's card shows, in words.
    fn card_says(&self, kind: Kind) -> String {
        let facts = &self.shelf.facts;
        let cards = |list: &[crate::cards::Card]| list.iter().map(|c| c.spoken()).collect::<Vec<_>>().join(". ");
        match kind {
            Kind::Weather => facts.weather.as_ref().map_or_else(Clone::clone, |w| crate::cards::Card::Weather(w.clone()).spoken()),
            Kind::Stocks => facts.quotes.as_ref().map_or_else(Clone::clone, |q| cards(q)),
            Kind::Batteries => facts.rings.as_ref().map_or_else(Clone::clone, |r| crate::cards::Card::Rings(r.clone()).spoken()),
            // (No time of day: it would be said over and over.)
            Kind::Clock | Kind::Calendar => String::new(),
            other => facts.other_of(other).map_or_else(String::new, |o| o.as_ref().map_or_else(Clone::clone, |c| cards(c))),
        }
    }

    fn a11y_nodes(&self) -> Vec<(Node, What)> {
        if !self.open {
            return Vec::new();
        }
        let s = self.s;
        let (bx, by) = self.stage.base();
        let down = by + self.shift();
        let mut top: Vec<(Node, What)> = Vec::new();
        for hit in self.hits() {
            let b = self.button(hit);
            let r = self.a11y_rect(D2D_RECT_F { left: b.left + bx, top: b.top + down, right: b.right + bx, bottom: b.bottom + down });
            let node = |role, name: &str| Node::new(a11y::id(1, format!("{hit:?}")), role, name, r).round(8.0 * s);
            let note = |i: usize| self.notes.get(i);
            let n = match hit {
                Hit::Prev => node(Role::Button, crate::lang::t(words::PREVIOUS_MONTH)),
                Hit::Next => node(Role::Button, crate::lang::t(words::NEXT_MONTH)),
                Hit::Notifications => node(Role::Button, crate::lang::t(words::ALL_NOTIFICATIONS)),
                Hit::Settings => node(Role::Button, crate::lang::t(words::DATE_SETTINGS)),
                Hit::ClearAll => node(Role::Button, crate::lang::t(words::CLEAR_ALL)),
                Hit::More => node(Role::Button, if self.notes_allowed { crate::lang::t(words::MORE_NOTIFICATIONS) } else { crate::lang::t(words::ALLOW_NOTIFICATIONS) }),
                Hit::Edit => node(Role::Button, crate::lang::t(words::EDIT_WIDGETS)),
                Hit::Close => node(Role::Button, crate::lang::t(words::CLOSE)),
                Hit::Dismiss(i) => {
                    let Some(x) = note(i) else { continue };
                    let mut n = node(Role::Button, &words::dismiss(&x.title));
                    n.key = a11y::id(2, (x.id, 1));
                    n
                }
                Hit::Note(i) => {
                    let Some(x) = note(i) else { continue };
                    let said: Vec<&str> = [&x.app, &x.title, &x.body, &x.when].into_iter().map(String::as_str).filter(|t| !t.is_empty()).collect();
                    let mut n = node(Role::Button, &said.join(". "));
                    n.key = a11y::id(2, (x.id, 0));
                    n
                }
                Hit::Day(i) => {
                    let d = grid(self.year, self.month)[i];
                    let on = self.selected.is_some_and(|x| (x.y, x.m, x.d) == (d.y, d.m, d.d));
                    node(Role::Choice, &format(d, "dddd, d MMMM yyyy")).on(on)
                }
            };
            top.push((n, What::Hit(hit)));
        }
        top.sort_by_key(|x| (x.0.rect.top, x.0.rect.left));
        if self.soft {
            let at = self.at();
            for (t, r) in self.shelf.places(&at) {
                let says = self.card_says(t.kind);
                let n = Node::new(a11y::id(3, t.id), Role::Button, &format!("{}, {}", t.kind.name(), t.size.name()), self.a11y_rect(r))
                    .help(if self.shelf.editing { words::join(&says, crate::lang::t(words::MOVE_KEYS)) } else { says })
                    .round(tile::SHADOW.min(16.0) * s);
                top.push((n, What::Card(t.id)));
            }
            if let Some(sheet) = self.shelf.sheet.as_ref().filter(|_| self.shelf.editing) {
                for (spot, r, name) in sheet.spots(&at) {
                    let role = match spot {
                        Spot::Search => Role::Edit,
                        Spot::Group(_) => Role::Tab,
                        _ => Role::Button,
                    };
                    let mut n = Node::new(a11y::id(4, format!("{spot:?}")), role, &name, self.a11y_rect(r)).round(8.0 * s);
                    if let Spot::Group(g) = spot {
                        n = n.on(sheet.group == g && sheet.query.is_empty());
                    }
                    if spot == Spot::Search {
                        n.name = crate::lang::t(words::SEARCH).into();
                        n = n.value(sheet.query.clone());
                    }
                    top.push((n, What::Sheet(spot)));
                }
            }
        }
        top
    }
}

fn act(_: HWND, key: u64, act: Act) {
    let found = with(|c| c.a11y_nodes().into_iter().find(|x| x.0.key == key).map(|x| x.1)).flatten();
    let Some(what) = found else { return };
    let cfg = || crate::config::Config::load().0;
    match (what, act) {
        (What::Hit(hit), Act::Press) => {
            let asked = with(|c| {
                let b = c.button(hit);
                c.on_click((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0 + c.shift())
            })
            .flatten();
            if let Some(uri) = asked {
                close();
                if !uri.is_empty() {
                    crate::status::open(uri);
                }
            }
        }
        (What::Card(id), act @ (Act::Press | Act::Menu)) => {
            let editing = with(|c| c.shelf.editing) == Some(true);
            if matches!(act, Act::Menu) || editing {
                let middle = with(|c| {
                    let at = c.at();
                    c.shelf.places(&at).into_iter().find(|x| x.0.id == id).map(|(_, r)| ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0))
                })
                .flatten();
                if let Some((x, y)) = middle {
                    widget_menu_at(x, y);
                }
            } else if let Some(ask) = with(|c| {
                let cfg = cfg();
                c.shelf_do(|b, at| b.pressed(at, &cfg, id))
            }) {
                answer(ask);
            }
        }
        (What::Card(id), Act::Move(x, y)) => {
            with(|c| {
                if c.shelf.editing {
                    c.shelf_do(|b, at| b.shift_card(at, id, x + y * 2));
                    c.wake();
                }
            });
        }
        (What::Card(id), Act::Resize(by)) => {
            with(|c| {
                if !c.shelf.editing {
                    return;
                }
                let Some(t) = c.shelf.tiles.iter().find(|t| t.id == id).copied() else { return };
                let sizes = t.kind.sizes();
                let i = sizes.iter().position(|&s| s == t.size).unwrap_or(0) as i32;
                let to = sizes[(i + by).clamp(0, sizes.len() as i32 - 1) as usize];
                if to != t.size {
                    c.shelf_do(|b, at| b.resize(at, id, to));
                    c.wake();
                }
            });
        }
        (What::Card(id), Act::Show) => {
            with(|c| {
                let at = c.at();
                let Some((_, r)) = c.shelf.places(&at).into_iter().find(|x| x.0.id == id) else { return };
                let over = r.bottom - (at.base.1 + c.win_h - at.under * c.s);
                let under = at.base.1 - r.top;
                if over > 0.0 {
                    c.shelf.scroll_to += over / c.s;
                } else if under > 0.0 {
                    c.shelf.scroll_to -= under / c.s;
                }
                c.wake();
            });
        }
        (What::Sheet(spot), Act::Press) => {
            with(|c| {
                let cfg = cfg();
                match spot {
                    Spot::Show(kind, size) => c.shelf_do(|b, at| b.add(at, kind, size)),
                    Spot::Done => c.edit(false),
                    Spot::Group(group) => {
                        if let Some(sheet) = &mut c.shelf.sheet {
                            (sheet.group, sheet.query) = (group, String::new());
                        }
                        c.shelf_do(|b, at| b.fill_sheet(at, &cfg));
                    }
                    Spot::Search | Spot::Nothing => {}
                }
                c.wake();
            });
        }
        (What::Sheet(Spot::Search), Act::Text(text)) => {
            with(|c| {
                if let Some(sheet) = &mut c.shelf.sheet {
                    sheet.query = text;
                }
                let cfg = cfg();
                c.shelf_do(|b, at| b.fill_sheet(at, &cfg));
            });
        }
        (What::Sheet(Spot::Show(kind, size)), Act::Show) => {
            with(|c| {
                if let Some(sheet) = &mut c.shelf.sheet {
                    sheet.reveal_show(kind, size);
                }
                c.wake();
            });
        }
        _ => {}
    }
}
