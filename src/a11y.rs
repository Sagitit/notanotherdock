//! The keyboard and screen readers (Windows' UI Automation).
//!
//! Each window of the dock describes what's in it as a list of [`Node`]s, in reading order
//! ([`Surface::nodes`]), and can do what's asked of one ([`Surface::act`]). The same list serves
//! both: the keyboard moves a focus ring over it (see [`ring`]), and screen readers read it (see
//! [`uia`]). A window hands its messages to [`message`] first.
//!
//! Nothing here runs until it's used: no list is made, no timer set and no window created before
//! a screen reader asks about a window or a key reaches one.

mod ring;
mod uia;
pub mod win_t;
pub mod words;

use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Do something to a node (posted, so a screen reader isn't held while a menu is up).
const WM_APP_A11Y: u32 = WM_APP + 0x3A0;

/// Posted to the controller: Win+T was pressed.
pub const WM_APP_TO_DOCK: u32 = WM_APP + 0x3A1;

/// What a node is, for a screen reader.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Button,
    /// A switch.
    Toggle,
    Slider,
    /// Opens a list of choices.
    Combo,
    Tab,
    /// One of a set, one of which is picked.
    Choice,
    MenuItem,
    Edit,
    Text,
    /// A meter: read, never announced by itself.
    Meter,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub now: f64,
}

#[derive(Clone, Debug)]
pub struct Node {
    /// Which it is, the same from one reading of the window to the next (see [`id`]).
    pub key: u64,
    pub role: Role,
    pub name: String,
    /// More about it (a description under a title, a line under a name).
    pub help: String,
    /// What it says now (a text box's text, a choice's pick, a meter's reading).
    pub value: String,
    pub range: Option<Range>,
    /// A switch or tick: on or off. A tab or choice: the picked one.
    pub on: Option<bool>,
    pub expanded: Option<bool>,
    pub enabled: bool,
    /// Text that names what follows it.
    pub heading: bool,
    /// Screen pixels.
    pub rect: RECT,
    /// How round its corners are (pixels), for the focus ring.
    pub round: f32,
}

impl Node {
    pub fn new(key: u64, role: Role, name: impl Into<String>, rect: RECT) -> Node {
        Node { key, role, name: name.into(), help: String::new(), value: String::new(), range: None, on: None,
            expanded: None, enabled: true, heading: false, rect, round: 6.0 }
    }
    pub fn help(mut self, help: impl Into<String>) -> Node {
        self.help = help.into();
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Node {
        self.value = value.into();
        self
    }
    pub fn on(mut self, on: bool) -> Node {
        self.on = Some(on);
        self
    }
    pub fn range(mut self, min: f64, max: f64, step: f64, now: f64) -> Node {
        self.range = Some(Range { min, max, step, now });
        self
    }
    pub fn expanded(mut self, open: bool) -> Node {
        self.expanded = Some(open);
        self
    }
    pub fn enabled(mut self, on: bool) -> Node {
        self.enabled = on;
        self
    }
    pub fn round(mut self, r: f32) -> Node {
        self.round = r;
        self
    }
    pub fn heading(mut self) -> Node {
        self.heading = true;
        self
    }
    /// Text is read but never takes the keyboard.
    pub fn focusable(&self) -> bool {
        self.enabled && !matches!(self.role, Role::Text | Role::Meter)
    }
}

/// A node's key from what it is (`kind`) and which one.
pub fn id(kind: u32, which: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    which.hash(&mut h);
    ((kind as u64) << 32) | (h.finish() & 0xffff_ffff)
}

/// Gives nodes that would share a key one each. A screen reader steps from one node to the next
/// by key, so two alike would send it round the same part of the list for ever.
pub fn unique<'a>(nodes: impl Iterator<Item = &'a mut Node>) {
    let mut seen = std::collections::HashMap::<u64, u64>::new();
    for n in nodes {
        let before = seen.entry(n.key).or_default();
        n.key |= *before << 48;
        *before += 1;
    }
}

/// The key `by` places along `list` from `key`.
fn sibling(list: &[Node], key: u64, by: isize) -> Option<u64> {
    let i = list.iter().position(|n| n.key == key)?.checked_add_signed(by)?;
    list.get(i).map(|n| n.key)
}

/// What can be asked of a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Click it.
    Press,
    /// Its right-click menu.
    Menu,
    /// A slider one step down or up.
    Step(i32),
    /// A slider to this value.
    Set(f64),
    /// A text box's whole text.
    Text(String),
    /// Scroll it into view.
    Show,
    /// Move it one step (left or right, up or down): rearranging.
    Move(i32, i32),
    /// Make it narrower or wider.
    Resize(i32),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Window,
    Toolbar,
    Menu,
    /// A panel that opens over the dock and closes with Esc.
    Panel,
    /// A window that draws its own keyboard outline (setup and the installer).
    Dialog,
}

/// How one kind of window takes part.
pub struct Surface {
    pub kind: Kind,
    pub name: fn(HWND) -> String,
    /// What's in it, in reading order. None: busy just now (the last reading stands).
    pub nodes: fn(HWND) -> Option<Vec<Node>>,
    pub act: fn(HWND, u64, Act),
    /// A window that handles its own keys says which node they're on; the others (None) get the
    /// keys here.
    pub own_focus: Option<fn(HWND) -> Option<u64>>,
    /// The keyboard has come to it (a hidden dock comes up, a menu lights its first line).
    pub arrive: fn(HWND),
    pub leave: fn(HWND),
    /// A panel or menu that's still up.
    pub open: fn(HWND) -> bool,
    /// Esc: true if it went back a step and stays.
    pub back: fn(HWND) -> bool,
}

pub fn nothing(_: HWND) {}
pub fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}
pub fn stays(_: HWND) -> bool {
    false
}

struct Win {
    surface: &'static Surface,
    cache: Vec<Node>,
    focus: Option<u64>,
}

#[derive(Default)]
struct State {
    wins: HashMap<isize, Win>,
    /// The keyboard is in use: the focus ring shows.
    keyboard: bool,
    /// The window it's on.
    current: isize,
    /// Where the keyboard was before it came to the dock.
    before: isize,
    /// What was pressed to get to where the keyboard is (window, node), one for each window on
    /// the way, the latest last.
    openers: Vec<(isize, u64)>,
    /// The panel or menu that's closing.
    closing: isize,
    /// A pending value or text for [`Act::Set`] and [`Act::Text`].
    pending: Option<Act>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s)))
}

fn hwnd_of(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn register(hwnd: HWND, surface: &'static Surface) {
    state(|s| {
        s.wins.entry(hwnd.0 as isize).or_insert_with(|| Win { surface, cache: Vec::new(), focus: None }).surface = surface;
    });
}

fn surface(hwnd: HWND) -> Option<&'static Surface> {
    state(|s| s.wins.get(&(hwnd.0 as isize)).map(|w| w.surface)).flatten()
}

/// What's in `hwnd` now (or the last reading, while it's busy).
fn nodes(hwnd: HWND) -> Vec<Node> {
    let Some(surface) = surface(hwnd) else { return Vec::new() };
    let mut fresh = (surface.nodes)(hwnd);
    if let Some(list) = fresh.as_mut() {
        unique(list.iter_mut());
    }
    // (A mirrored window's places are counted from its right edge.)
    if let Some(list) = fresh.as_mut().filter(|_| crate::gfx::is_mirrored(hwnd)) {
        let mut w = windows::Win32::Foundation::RECT::default();
        if unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut w) }.is_ok() {
            for n in list {
                (n.rect.left, n.rect.right) = (w.left + w.right - n.rect.right, w.left + w.right - n.rect.left);
            }
        }
    }
    state(|s| {
        let Some(w) = s.wins.get_mut(&(hwnd.0 as isize)) else { return Vec::new() };
        if let Some(n) = fresh {
            w.cache = n;
        }
        w.cache.clone()
    })
    .unwrap_or_default()
}

fn node(hwnd: HWND, key: u64) -> Option<Node> {
    nodes(hwnd).into_iter().find(|n| n.key == key)
}

/// The node the keyboard is on in `hwnd`, while the keyboard is in use.
fn focused(hwnd: HWND) -> Option<u64> {
    state(|s| (s.keyboard && s.current == hwnd.0 as isize).then(|| s.wins.get(&s.current).and_then(|w| w.focus)).flatten()).flatten()
}

/// The keyboard is on this window: it mustn't hide itself.
pub fn holding(hwnd: HWND) -> bool {
    state(|s| s.keyboard && s.current == hwnd.0 as isize).unwrap_or(false)
}

/// Posts `act` for the node `key` of `hwnd`.
fn ask(hwnd: HWND, key: u64, act: Act) {
    let code = match act {
        Act::Press => 1,
        Act::Menu => 2,
        Act::Step(by) => if by < 0 { 3 } else { 4 },
        Act::Show => 5,
        Act::Move(x, y) => match (x, y) {
            (-1, _) => 6,
            (1, _) => 7,
            (_, -1) => 11,
            _ => 12,
        },
        Act::Resize(by) => if by < 0 { 8 } else { 9 },
        a @ (Act::Set(_) | Act::Text(_)) => {
            state(|s| s.pending = Some(a));
            10
        }
    };
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_A11Y, WPARAM(code), LPARAM(key as isize));
    }
}

fn do_act(hwnd: HWND, key: u64, act: Act) {
    let Some(surface) = surface(hwnd) else { return };
    let before = node(hwnd, key);
    if matches!(act, Act::Press | Act::Menu) && state(|s| s.keyboard).unwrap_or(false) {
        state(|s| pressed(&mut s.openers, hwnd.0 as isize, key));
    }
    let show = act == Act::Show;
    // (This may show a menu and not return until it's closed.)
    (surface.act)(hwnd, key, act);
    if show || !unsafe { IsWindow(hwnd) }.as_bool() {
        ring::follow();
        return;
    }
    let after = node(hwnd, key);
    if let (Some(a), Some(b)) = (&before, &after) {
        uia::changed(hwnd, a, b);
    } else if before.is_some() {
        uia::layout_changed(hwnd);
        // It's gone: the keyboard goes to what's now in its place.
        if focused(hwnd) == Some(key) {
            let list = nodes(hwnd);
            if let Some(n) = list.iter().find(|n| n.focusable()) {
                set_focus(hwnd, n.key);
            }
        }
    }
    ring::follow();
}

/// `key` of `window` was pressed, and may open something. Only the last press in each window
/// counts, so a panel's own buttons don't replace the one that opened the panel.
fn pressed(openers: &mut Vec<(isize, u64)>, window: isize, key: u64) {
    if let Some(i) = openers.iter().position(|o| o.0 == window) {
        openers.truncate(i);
    }
    openers.push((window, key));
}

/// Which press opened `popup` (its place in `openers`): the latest one outside it.
fn opened(openers: &[(isize, u64)], popup: isize) -> Option<usize> {
    openers.iter().rposition(|o| o.0 != popup)
}

#[test]
fn a_walk_along_the_list_ends_even_when_two_are_alike() {
    let mut list: Vec<Node> = [1, 2, 1, 2, 3].into_iter().map(|k| Node::new(id(4, k), Role::Text, "", RECT::default())).collect();
    unique(list.iter_mut());
    for (from, by, end) in [(0, 1, 4), (4, -1, 0)] {
        let mut at = list[from].key;
        let mut steps = 0;
        while let Some(next) = sibling(&list, at, by) {
            (at, steps) = (next, steps + 1);
            assert!(steps < list.len(), "went round");
        }
        assert_eq!((at, steps), (list[end].key, 4));
    }
}

#[test]
fn closing_goes_back_to_what_opened_it_whatever_was_pressed_inside() {
    let mut all = Vec::new();
    pressed(&mut all, 1, 10); // the bar opens a panel
    pressed(&mut all, 2, 20); // Edit, in the panel
    pressed(&mut all, 2, 21); // Done
    assert_eq!(opened(&all, 2).map(|i| all[i]), Some((1, 10)));
    pressed(&mut all, 2, 22); // a list from the panel
    pressed(&mut all, 3, 30); // picked in it
    assert_eq!(opened(&all, 3).map(|i| all[i]), Some((2, 22)));
    pressed(&mut all, 1, 11);
    assert_eq!(all, [(1, 11)]);
}

/// Puts the keyboard on `key` of `hwnd`.
fn set_focus(hwnd: HWND, key: u64) {
    state(|s| {
        s.current = hwnd.0 as isize;
        if let Some(w) = s.wins.get_mut(&(hwnd.0 as isize)) {
            w.focus = Some(key);
        }
    });
    uia::focus_moved(hwnd, key);
    ring::follow();
}

/// Puts the keyboard's place on `key`, if it's in use.
pub fn focus_on(hwnd: HWND, key: u64) {
    if state(|s| s.keyboard && s.current == hwnd.0 as isize).unwrap_or(false) {
        set_focus(hwnd, key);
    }
}

/// The keyboard is no longer in use (the mouse was, or another program has it).
pub fn rest() {
    if state(|s| std::mem::replace(&mut s.keyboard, false)) != Some(true) {
        return;
    }
    ring::hide();
    let current = state(|s| s.current).unwrap_or(0);
    if let Some(surface) = surface(hwnd_of(current)) {
        (surface.leave)(hwnd_of(current));
    }
}

/// Brings the keyboard to `hwnd` (a dock, the top bar, a widget on the desktop).
pub fn take(hwnd: HWND, surface: &'static Surface) {
    register(hwnd, surface);
    let before = unsafe { GetForegroundWindow() };
    state(|s| {
        // (Moving between the dock's own windows keeps where it first came from.)
        if !(s.keyboard && s.wins.contains_key(&(before.0 as isize))) {
            s.before = before.0 as isize;
            s.openers.clear();
        }
        s.keyboard = true;
        s.current = hwnd.0 as isize;
    });
    (surface.arrive)(hwnd);
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
    let list = nodes(hwnd);
    let last = state(|s| s.wins.get(&(hwnd.0 as isize)).and_then(|w| w.focus)).flatten();
    if let Some(n) = list.iter().find(|n| Some(n.key) == last && n.focusable()).or_else(|| list.iter().find(|n| n.focusable())) {
        set_focus(hwnd, n.key);
    }
}

/// Esc with nothing left to go back from: the keyboard returns to where it came from.
fn give_back(hwnd: HWND) {
    let before = state(|s| s.before).unwrap_or(0);
    rest();
    let to = hwnd_of(before);
    unsafe {
        if before != 0 && to != hwnd && IsWindow(to).as_bool() {
            let _ = SetForegroundWindow(to);
        }
    }
}

/// A moment after a key closed a panel or menu: back to what opened it.
unsafe extern "system" fn back_to_opener(_: HWND, _: u32, timer: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, timer);
    }
    let popup = hwnd_of(state(|s| s.closing).unwrap_or(0));
    // (It's still up: the key did something else in it.)
    if surface(popup).is_some_and(|s| (s.open)(popup)) {
        return;
    }
    let Some(Some((at, (from, key)))) = state(|s| opened(&s.openers, popup.0 as isize).filter(|_| s.keyboard).map(|i| (i, s.openers[i]))) else { return };
    let from = hwnd_of(from);
    if from == popup || !visible(from) {
        return;
    }
    let front = unsafe { GetForegroundWindow() };
    // Not from a window the person, or what they picked, has gone to meanwhile.
    if !front.is_invalid() && front != popup && front != from && visible(front) {
        return;
    }
    state(|s| s.openers.truncate(at));
    if let Some(surface) = surface(from) {
        (surface.arrive)(from);
    }
    unsafe {
        let _ = SetForegroundWindow(from);
        let _ = SetFocus(from);
    }
    if node(from, key).is_some() {
        set_focus(from, key);
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// The nearest node in the direction of an arrow from `from`.
fn toward(list: &[Node], from: &Node, arrow: VIRTUAL_KEY) -> Option<u64> {
    let mid = |r: &RECT| ((r.left + r.right) as i64 / 2, (r.top + r.bottom) as i64 / 2);
    let (x, y) = mid(&from.rect);
    list.iter()
        .filter(|n| n.focusable() && n.key != from.key)
        .filter_map(|n| {
            let (a, b) = mid(&n.rect);
            let (ahead, aside) = match arrow {
                VK_LEFT => (x - a, (y - b).abs()),
                VK_RIGHT => (a - x, (y - b).abs()),
                VK_UP => (y - b, (x - a).abs()),
                _ => (b - y, (x - a).abs()),
            };
            (ahead > 0 && aside <= ahead * 6 + 8).then_some((ahead + aside * 3, n.key))
        })
        .min()
        .map(|(_, k)| k)
}

/// Whether a key moves about in a window that moves its own highlight, rather than types.
fn moves(vk: VIRTUAL_KEY, kind: Kind) -> bool {
    matches!(vk, VK_UP | VK_DOWN | VK_TAB | VK_PRIOR | VK_NEXT) || (kind != Kind::Panel && matches!(vk, VK_LEFT | VK_RIGHT))
}

#[test]
fn typing_is_not_moving_about() {
    for kind in [Kind::Panel, Kind::Menu] {
        for vk in [VK_A, VK_SPACE, VK_RETURN, VK_ESCAPE, VK_BACK, VK_SHIFT, VK_CONTROL, VK_HOME, VK_END] {
            assert!(!moves(vk, kind), "{vk:?}");
        }
        assert!(moves(VK_DOWN, kind) && moves(VK_TAB, kind));
    }
    assert!(!moves(VK_LEFT, Kind::Panel) && moves(VK_LEFT, Kind::Menu));
}

/// A key in a window that leaves its keys to us. True if it was used.
fn key(hwnd: HWND, surface: &'static Surface, vk: VIRTUAL_KEY, again: bool) -> bool {
    let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
    let used = matches!(vk, VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_RETURN | VK_SPACE | VK_APPS | VK_ESCAPE)
        || (vk == VK_F10 && shift)
        || (vk == VK_F6 && matches!(surface.kind, Kind::Toolbar));
    if !used || (ctrl && vk == VK_TAB) {
        return false;
    }
    if vk == VK_ESCAPE {
        if (surface.back)(hwnd) {
            return true;
        }
        match surface.kind {
            // Its own Esc closes it; then back to what opened it.
            Kind::Panel | Kind::Menu => {
                after_close(hwnd);
                return false;
            }
            Kind::Toolbar => {
                give_back(hwnd);
                return true;
            }
            Kind::Window | Kind::Dialog => return false,
        }
    }
    let was = state(|s| std::mem::replace(&mut s.keyboard, true)).unwrap_or(false);
    let list = nodes(hwnd);
    let now = state(|s| s.wins.get(&(hwnd.0 as isize)).and_then(|w| w.focus)).flatten();
    let here = list.iter().find(|n| Some(n.key) == now && n.focusable()).cloned();
    let order: Vec<&Node> = list.iter().filter(|n| n.focusable()).collect();
    if order.is_empty() {
        return false;
    }
    let at = here.as_ref().and_then(|h| order.iter().position(|n| n.key == h.key));
    let step = |by: isize| {
        let n = order.len() as isize;
        match at {
            Some(i) => order[((i as isize + by).rem_euclid(n)) as usize].key,
            None => order[if by < 0 { order.len() - 1 } else { 0 }].key,
        }
    };
    let go = |to: u64| {
        set_focus(hwnd, to);
        ask(hwnd, to, Act::Show);
    };
    match vk {
        VK_F6 => {
            next_bar(hwnd, shift);
            return true;
        }
        VK_TAB => go(step(if shift { -1 } else { 1 })),
        VK_HOME => go(order[0].key),
        VK_END => go(order[order.len() - 1].key),
        _ => {
            // The first press only shows where the keyboard is.
            let Some(here) = here.filter(|_| was && at.is_some()) else {
                go(step(1));
                return true;
            };
            match vk {
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                    let by = if matches!(vk, VK_LEFT | VK_UP) { -1 } else { 1 };
                    if ctrl {
                        let flat = matches!(vk, VK_LEFT | VK_RIGHT);
                        let act = if shift { Act::Resize(by) } else if flat { Act::Move(by, 0) } else { Act::Move(0, by) };
                        ask(hwnd, here.key, act);
                    } else if here.role == Role::Slider && matches!(vk, VK_LEFT | VK_RIGHT) {
                        ask(hwnd, here.key, Act::Step(by));
                    } else if let Some(to) = toward(&list, &here, vk) {
                        go(to);
                    } else if surface.kind != Kind::Toolbar {
                        go(step(by as isize));
                    }
                }
                VK_RETURN | VK_SPACE if !again => {
                    if matches!(surface.kind, Kind::Menu | Kind::Panel) {
                        after_close(hwnd);
                    }
                    ask(hwnd, here.key, Act::Press)
                }
                VK_APPS | VK_F10 => ask(hwnd, here.key, Act::Menu),
                _ => {}
            }
        }
    }
    ring::follow();
    true
}

/// A key is about to close a panel or menu (`popup`), or may.
fn after_close(popup: HWND) {
    state(|s| s.closing = popup.0 as isize);
    unsafe {
        SetTimer(None, 0, 350, Some(back_to_opener));
    }
}

/// F6: on to the next of the dock's bars and desktop widgets.
fn next_bar(from: HWND, back: bool) {
    let all = crate::keyboard_places();
    let n = all.len();
    if n < 2 {
        return;
    }
    let i = all.iter().position(|(h, _)| *h == from).unwrap_or(0);
    let (to, surface) = all[(i + if back { n - 1 } else { 1 }) % n];
    take(to, surface);
}

/// Every window of ours hands its messages here first. `Some`: dealt with.
pub fn message(hwnd: HWND, surface: &'static Surface, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_GETOBJECT => {
            register(hwnd, surface);
            uia::answer(hwnd, wp, lp)
        }
        WM_APP_A11Y => {
            let key = lp.0 as u64;
            let act = match wp.0 {
                0 => {
                    sync(hwnd);
                    return Some(LRESULT(0));
                }
                1 => Act::Press,
                2 => Act::Menu,
                3 => Act::Step(-1),
                4 => Act::Step(1),
                5 => Act::Show,
                6 => Act::Move(-1, 0),
                7 => Act::Move(1, 0),
                11 => Act::Move(0, -1),
                12 => Act::Move(0, 1),
                8 => Act::Resize(-1),
                9 => Act::Resize(1),
                _ => state(|s| s.pending.take()).flatten()?,
            };
            do_act(hwnd, key, act);
            Some(LRESULT(0))
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            register(hwnd, surface);
            let vk = VIRTUAL_KEY(wp.0 as u16);
            if msg == WM_SYSKEYDOWN && vk != VK_F10 {
                return None;
            }
            if surface.own_focus.is_some() {
                // It moves its own highlight: follow it once it has.
                let moving = moves(vk, surface.kind);
                state(|s| {
                    // Typing isn't moving about: it never brings the outline up.
                    s.keyboard |= moving;
                    s.current = hwnd.0 as isize;
                });
                // (The search shows its pick by itself: no outline there, ever.)
                if surface.kind == Kind::Panel {
                    ring::hide();
                }
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_A11Y, WPARAM(0), LPARAM(0));
                }
                // (Enter in the search goes to what was found, so only its Esc comes back.)
                if (vk == VK_ESCAPE && matches!(surface.kind, Kind::Menu | Kind::Panel))
                    || (matches!(vk, VK_RETURN | VK_SPACE) && surface.kind == Kind::Menu)
                {
                    after_close(hwnd);
                }
                return None;
            }
            key(hwnd, surface, vk, lp.0 & (1 << 30) != 0).then_some(LRESULT(0))
        }
        // (The characters those keys also send.)
        WM_CHAR if matches!(wp.0, 9 | 13 | 32) && surface.own_focus.is_none() && focused(hwnd).is_some() => Some(LRESULT(0)),
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN => {
            rest();
            None
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xffff) as u32 == WA_INACTIVE {
                // To another program: done. (Our own panels carry it on.)
                let to = HWND(lp.0 as *mut _);
                let mut process = 0;
                unsafe { GetWindowThreadProcessId(to, Some(&mut process)) };
                if holding(hwnd) && !to.is_invalid() && process != std::process::id() {
                    rest();
                } else if holding(hwnd) {
                    ring::hide();
                }
            } else if matches!(surface.kind, Kind::Panel | Kind::Menu) {
                register(hwnd, surface);
                // Opened from the keyboard: it starts inside.
                if state(|s| s.keyboard).unwrap_or(false) {
                    state(|s| {
                        s.current = hwnd.0 as isize;
                        if let Some(w) = s.wins.get_mut(&(hwnd.0 as isize)) {
                            w.focus = None;
                        }
                    });
                    unsafe {
                        SetTimer(hwnd, TIMER_ARRIVE, 60, Some(arrived));
                    }
                }
            }
            None
        }
        WM_SHOWWINDOW if wp.0 == 0 => {
            if holding(hwnd) {
                ring::hide();
            }
            None
        }
        WM_NCDESTROY => {
            if holding(hwnd) {
                ring::hide();
            }
            uia::gone(hwnd);
            state(|s| s.wins.remove(&(hwnd.0 as isize)));
            None
        }
        _ => None,
    }
}

const TIMER_ARRIVE: usize = 0x3A01;

unsafe extern "system" fn arrived(hwnd: HWND, _: u32, timer: usize, _: u32) {
    unsafe {
        let _ = KillTimer(hwnd, timer);
    }
    let Some(surface) = surface(hwnd) else { return };
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() || !holding(hwnd) {
        return;
    }
    (surface.arrive)(hwnd);
    if surface.own_focus.is_some() {
        sync(hwnd);
    } else if let Some(n) = nodes(hwnd).iter().find(|n| n.focusable()) {
        set_focus(hwnd, n.key);
    }
}

/// A window that moves its own highlight has moved it.
fn sync(hwnd: HWND) {
    let Some(surface) = surface(hwnd) else { return };
    let Some(own) = surface.own_focus else { return };
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return;
    }
    let Some(now) = own(hwnd) else { return };
    let was = focused(hwnd);
    if was != Some(now) {
        set_focus(hwnd, now);
    } else {
        ring::follow();
    }
}

/// What a window highlights itself changed (not from a key): read it out once it's settled.
pub fn follow_later(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_A11Y, WPARAM(0), LPARAM(0));
    }
}

/// Says something a screen reader wouldn't otherwise notice ("Moved left").
pub fn announce(hwnd: HWND, words: &str) {
    uia::announce(hwnd, words);
}
