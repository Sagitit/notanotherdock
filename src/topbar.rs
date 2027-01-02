//! The bar along the top of the screen that goes with liquid glass: menus for the dock, for the
//! app in front and for the open windows on the left; the weather, network, search, Quick
//! Settings and the clock on the right. It has no background of its own over the wallpaper,
//! frosts over while a window reaches under it, and takes on a maximized window's own look
//! (see [`crate::barmatch`]).
//!
//! Every display with a dock gets one. Windows keeps other windows below it (it reserves its
//! strip, like a taskbar), and it goes away while something is full screen.

use crate::gfx::{Upright as _, Formats as _};
use crate::config::{BarConfig, Config, WidgetsConfig};
use crate::gfx::{Engine, Gfx, color, v2, v3};
use crate::menu::{Entry, Event, Place, Reply};
use crate::power::Action;
use crate::symbols::Symbol;
use crate::widgets::{Brief, NEXT, OPEN, PLAY_PAUSE, PREVIOUS, Widget, WidgetId};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// Sizes in DIPs.
pub(crate) const HEIGHT: f32 = 30.0;
pub(crate) const PILL: f32 = 24.0;
const SIDE: f32 = 8.0;
const FONT: f32 = 13.0;
/// The longest an app's name gets before it's cut short.
const NAME_MOST: f32 = 260.0;
/// The same for a widget's text (a song and its artist).
const WIDGET_MOST: f32 = 210.0;
const WIDGET_MOST_LARGE: f32 = 340.0;
/// How big the symbols are.
const MARK: f32 = 17.0;

/// Open the menu in wparam (posted, so one that's still up can finish first).
const WM_APP_MENU: u32 = WM_APP + 70;
const WM_APP_FRAME: u32 = WM_APP + 71;
/// What was read under the bar is here.
const WM_APP_MATCH: u32 = WM_APP + 72;
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_TICK: usize = 1;
/// It has slid away: it can go for good.
const TIMER_GONE: usize = 2;
/// The weather's capsule is drawn again while its sky moves (see `cards::motion`).
const TIMER_SKY: usize = 3;
/// How often: the whole bar is drawn for it, and a sky moves slowly.
const SKY_MS: u32 = 100;
/// Reads what's under the bar again, once a window that has just come has stopped moving.
const TIMER_MATCH: usize = 4;
/// Windows' own maximize and restore take about this long.
const SETTLE_MS: u32 = 320;
/// The wait when another window was already matched.
const SWITCH_MS: u32 = 120;
/// The fade from one window's colours to the next.
const MATCH_MS: u32 = 250;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Dock,
    App,
    Windows,
    Widget(WidgetId),
    /// One of the tray icons Windows shows next to the clock (its place among them).
    Tray(usize),
    /// The arrow for the other tray icons.
    Hidden,
    /// The keyboard language, once there are two or more.
    Language,
    Network,
    Search,
    Controls,
    /// The computer's own battery: opens quick settings too, below itself.
    Battery,
    /// There are notifications.
    Bell,
    Clock,
}

impl Part {
    /// What the items of a widget are known by all begin with this.
    fn name(self) -> String {
        if let Part::Widget(id) = self { format!("{} ", id.key()) } else { String::new() }
    }

    /// The ones with a menu: with one open, pointing at another opens that instead.
    const MENUS: [Part; 5] = [Part::Dock, Part::App, Part::Windows, Part::Network, Part::Language];

    fn has_menu(self) -> bool {
        Self::MENUS.contains(&self) || matches!(self, Part::Widget(_))
    }

    /// As a number, to send in a message, and back.
    fn code(self) -> usize {
        match self {
            Part::Widget(id) => 10 + WidgetId::ALL.iter().position(|w| *w == id).unwrap_or(0),
            _ => Self::MENUS.iter().position(|p| *p == self).unwrap_or(0),
        }
    }

    fn from_code(code: usize) -> Option<Part> {
        match code {
            10.. => WidgetId::ALL.get(code - 10).map(|id| Part::Widget(*id)),
            _ => Self::MENUS.get(code).copied(),
        }
    }
}

/// What the bar says.
#[derive(Clone, PartialEq, Default)]
struct Words {
    app: String,
    widgets: Vec<(WidgetId, Brief)>,
    tray: Vec<TrayIcon>,
    /// Some tray icons are behind the arrow.
    hidden: bool,
    /// The letters on its badge, and its name if that shows too.
    language: Option<(String, String)>,
    network: Option<Symbol>,
    battery: Option<(u8, bool)>,
    /// How many notifications there are.
    notes: usize,
    clock: String,
    look: BarConfig,
    /// Something is being dragged, and whether it's pulled out. (Where the pointer has it isn't
    /// here: only that one moves along then, see [`Bar::follow`].)
    pulled: Option<bool>,
    /// It has a maximized window's look.
    matched: bool,
    /// Dark letters (for a light wallpaper) instead of white.
    ink: bool,
    /// How strong the shade behind the letters is (percent), where the wallpaper alone would
    /// leave them hard to read.
    shade: u8,
    /// With liquid glass, each widget stands in a capsule like it does on the dock: of its own
    /// colour (Some(true)) or of glass (Some(false)).
    capsules: Option<bool>,
}

#[derive(Clone)]
struct TrayIcon {
    key: String,
    image: Option<Rc<(Vec<u8>, u32, u32)>>,
}

impl PartialEq for TrayIcon {
    fn eq(&self, o: &TrayIcon) -> bool {
        self.key == o.key && self.image.as_ref().map(Rc::as_ptr) == o.image.as_ref().map(Rc::as_ptr)
    }
}

/// A tray icon or a widget pressed: once the pointer moves it's dragged to another place, and let
/// go without moving it's a click.
#[derive(Clone)]
struct Held {
    part: Part,
    /// The tray icon's (its place among them changes as it's dragged).
    key: String,
    from: POINT,
    /// Where on it the pointer is.
    grip: f32,
    /// From there to its middle.
    to_middle: f32,
    x: f32,
    moving: bool,
    /// Pulled down out of the bar: let go there, a tray icon goes behind the arrow.
    out: bool,
    /// Its place among its kind.
    at: usize,
    /// Held by its left edge, a widget is resized instead.
    stretch: Option<Stretch>,
}

/// A widget being dragged bigger or smaller by its left edge. (Everything in the bar is laid out
/// from the right, so that's the one edge that moves.)
#[derive(Clone)]
struct Stretch {
    /// How wide it was, how wide the pointer wants it, and how wide it is in each of [`SIZES`].
    from: f32,
    wide: f32,
    sizes: [f32; 3],
    /// Which of those it had, and has.
    was: usize,
    now: usize,
}

impl Stretch {
    fn to(&mut self, by: f32) {
        self.wide = self.from - by;
        // The nearest one. Two as wide as each other (nothing more to show): the one it had.
        let off = |i: usize| ((self.sizes[i] - self.wide).abs(), i != self.was);
        self.now = (0..3).min_by(|a, b| off(*a).0.total_cmp(&off(*b).0).then(off(*a).1.cmp(&off(*b).1))).unwrap_or(self.was);
    }

    /// The pointer's width, held back more and more past the smallest and the largest.
    fn shown(&self) -> f32 {
        let (least, most) = self.sizes.iter().fold((f32::MAX, 0f32), |(a, b), w| (a.min(*w), b.max(*w)));
        let past = |d: f32| 5.0 * d / (d + 40.0);
        if self.wide < least { least - past(least - self.wide) } else if self.wide > most { most + past(self.wide - most) } else { self.wide }
    }
}

#[test]
fn a_widget_dragged_by_its_edge_takes_the_nearest_size() {
    let mut s = Stretch { from: 70.0, wide: 70.0, sizes: [35.0, 70.0, 180.0], was: 1, now: 1 };
    let mut at = |by: f32| {
        s.to(by);
        (s.now, s.shown().round())
    };
    assert_eq!([at(5.0), at(30.0), at(-80.0)], [(1, 65.0), (0, 40.0), (2, 150.0)]);
    // Past the ends it gives only a little.
    assert_eq!([at(100.0), at(-400.0)], [(0, 32.0), (2, 184.0)]);
    let mut same = Stretch { from: 70.0, wide: 70.0, sizes: [35.0, 70.0, 70.0], was: 2, now: 2 };
    same.to(3.0);
    assert_eq!(same.now, 2);
}

impl Held {
    /// Its middle, in the bar's pixels.
    fn centre(&self) -> i32 {
        (self.x + self.to_middle) as i32
    }

    /// Whether `item` is part of it.
    fn owns(&self, item: &Item) -> bool {
        match self.part {
            Part::Widget(_) => item.name.starts_with(&self.part.name()),
            _ => item.name.strip_prefix("tray ") == Some(&self.key),
        }
    }
}

/// One thing in the bar, laid out: where it is, and what's drawn there (from its left edge).
#[derive(Clone)]
struct Item {
    /// What it's known by from one drawing to the next.
    name: String,
    rect: D2D_RECT_F,
    marks: Vec<Mark>,
    /// Words that fade over when they change, instead of just being others.
    says: String,
    /// How often the wheel has turned it to another item (down: up in number), and how far it's
    /// still off its place because of that, in its own height.
    turn: i32,
    off: f32,
}

#[derive(Clone)]
enum Mark {
    Line(IDWriteTextLayout, f32),
    /// The symbol, the box it's in the middle of, and its size.
    Symbol(Symbol, f32, f32, f32),
    /// Side of the picture and how round its corners are.
    Picture(std::sync::Arc<(Vec<u8>, u32, u32)>, f32, f32, f32),
    Ring(f32, f32, f32),
    /// Letters cut out of a small plate, which fade over like words.
    Badge(String, f32, f32),
    /// The dock's own mark, and Quick Settings' two switches.
    Dock,
    Switches,
    /// Four squares, for Windows.
    Panes,
}

/// The colour of the bar's letters and symbols (red, green, blue, opacity), dark or white.
/// How far a widget's capsule reaches past what it says (at 100% scaling).
pub(crate) const CAPSULE_PAD: f32 = 7.0;

/// An item drawn for widget `id`: they're named after it, one for each of its parts.
fn of_widget(name: &str, id: WidgetId) -> bool {
    name.strip_prefix(id.key()).is_some_and(|rest| rest.starts_with(' '))
}

/// The weather a brief says, as `cards::motion` wants it: its code, and whether it's day.
fn sky_of(brief: &Brief) -> Option<(u32, bool)> {
    use crate::symbols::Symbol;
    Some(match brief.symbol? {
        Symbol::Sun => (0, true),
        Symbol::Moon => (0, false),
        Symbol::CloudSun => (2, true),
        Symbol::Cloud => (3, true),
        Symbol::Fog => (45, true),
        Symbol::Rain => (61, true),
        Symbol::Snow => (71, true),
        Symbol::Storm => (95, true),
        _ => return None,
    })
}

/// What fills a widget's capsule, and its edge. `dark_words`: the bar's letters are dark.
pub(crate) fn capsule(id: WidgetId, coloured: bool, dark_words: bool) -> (D2D1_COLOR_F, D2D1_COLOR_F) {
    let c = |r: f32, g: f32, b: f32, a: f32| D2D1_COLOR_F { r, g, b, a };
    match (coloured, dark_words) {
        // As on the dock: the sky for the weather, graphite for the rest.
        (true, _) if id == WidgetId::Weather => (c(0.15, 0.29, 0.50, 0.92), c(1.0, 1.0, 1.0, 0.14)),
        (true, _) => (c(0.11, 0.12, 0.14, 0.90), c(1.0, 1.0, 1.0, 0.14)),
        (false, false) => (c(1.0, 1.0, 1.0, 0.13), c(1.0, 1.0, 1.0, 0.26)),
        (false, true) => (c(1.0, 1.0, 1.0, 0.45), c(0.0, 0.0, 0.0, 0.12)),
    }
}

fn ink(dark: bool) -> [f32; 4] {
    if dark { [0.05, 0.1, 0.14, 0.95] } else { [1.0; 4] }
}

/// How an item is drawn just now, on its way to its place or out of the bar.
struct Moving {
    item: Item,
    left: (f32, f32),
    /// How much of it there is, and of its words.
    whole: (f32, f32),
    words: (f32, f32),
    /// Only the words (the rest is there already).
    only_words: bool,
    /// The wheel turned it: it (or only its words) slides from here to there, in its own height.
    slide: (f32, f32),
    slides: Slides,
}

#[derive(Clone, Copy, PartialEq)]
enum Slides {
    No,
    Words,
    Whole,
}

/// How far the next item of a widget comes from, in the bar's own height.
const SLIDE: f32 = 0.7;

/// Two items look the same but for their words.
fn same_sign(a: &Item, b: &Item) -> bool {
    let sign = |i: &Item| i.marks.iter().find_map(|m| match m {
        Mark::Symbol(s, ..) => Some((Some(*s), 0)),
        Mark::Picture(p, ..) => Some((None, std::sync::Arc::as_ptr(p) as usize)),
        _ => None,
    });
    sign(a).is_some() && sign(a) == sign(b)
}

/// What shows while the bar changes: `now` is how things stood, `next` what it says from now on.
/// What stays glides, what's new grows in where it belongs, what's gone shrinks away where it was.
fn set_out(now: &[(Item, f32, f32, f32)], next: &[Item], still: impl Fn(&Item) -> bool) -> Vec<Moving> {
    let mut all = Vec::new();
    for (item, left, whole, words) in now {
        match next.iter().find(|n| n.name == item.name) {
            None => all.push(Moving { item: item.clone(), left: (*left, *left), whole: (*whole, 0.0), words: (*words, *words), only_words: false, slide: (0.0, 0.0), slides: Slides::No }),
            // Turned to another: this one slides out as that one slides in.
            Some(n) if n.turn != item.turn => {
                let words = same_sign(n, item);
                let slide = (item.off, -SLIDE * (n.turn - item.turn).signum() as f32);
                all.push(Moving { item: item.clone(), left: (*left, n.rect.left), whole: (1.0, 1.0), words: (1.0 - item.off.abs() / SLIDE, 0.0), only_words: true, slide, slides: if words { Slides::Words } else { Slides::Whole } })
            }
            Some(n) if n.says != item.says => all.push(Moving { item: item.clone(), left: (*left, n.rect.left), whole: (1.0, 1.0), words: (*words, 0.0), only_words: true, slide: (0.0, 0.0), slides: Slides::No }),
            _ => {}
        }
    }
    for item in next {
        let to = item.rect.left;
        let was = now.iter().find(|n| n.0.name == item.name);
        all.push(match was {
            Some((old, left, whole, _)) if old.turn != item.turn => {
                let from = SLIDE * (item.turn - old.turn).signum() as f32;
                Moving { item: item.clone(), left: (*left, to), whole: (*whole, 1.0), words: (0.0, 1.0), only_words: false, slide: (from, 0.0), slides: if same_sign(old, item) { Slides::Words } else { Slides::Whole } }
            }
            // (Still on its way from the last turn, and only its number is another.)
            Some((old, left, whole, _)) if old.off != 0.0 => Moving { item: item.clone(), left: (*left, to), whole: (*whole, 1.0), words: (1.0 - old.off.abs() / SLIDE, 1.0), only_words: false, slide: (old.off, 0.0), slides: Slides::Whole },
            Some((old, left, whole, words)) => Moving { item: item.clone(), left: (if still(item) { to } else { *left }, to), whole: (*whole, 1.0), words: (if old.says == item.says { *words } else { 0.0 }, 1.0), only_words: false, slide: (0.0, 0.0), slides: Slides::No },
            None => Moving { item: item.clone(), left: (to, to), whole: (0.0, 1.0), words: (1.0, 1.0), only_words: false, slide: (0.0, 0.0), slides: Slides::No },
        });
    }
    all
}

/// From where to where a widget's parts reach, resting.
type Reach = (f32, f32);

fn reach(items: impl Iterator<Item = (f32, f32)>) -> Option<Reach> {
    items.map(|(l, w)| (l, l + w)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// A widget showing more or fewer parts than it did: the ones that go, and the ones that come,
/// ride along with the one that stays, so none of them ever lies over another. (The widget's own
/// shape, which changes size with them, covers what's still on its way in or out.)
fn ride(all: &mut [Moving], id: WidgetId) {
    let mine = |m: &Moving| of_widget(&m.item.name, id);
    let Some(by) = all.iter().find(|m| mine(m) && !m.only_words && m.whole.0 > 0.0 && m.whole.1 > 0.0).map(|m| m.left.1 - m.left.0) else { return };
    for m in all.iter_mut().filter(|m| mine(m) && !m.only_words) {
        if m.whole.1 == 0.0 {
            m.left.1 = m.left.0 + by;
        } else if m.whole.0 == 0.0 {
            m.left.0 = m.left.1 - by;
        }
    }
}

/// Off gently as well as in: a sudden start of something this small looks like a jump.
fn eased(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Where a widget's shape is, `t` of the way from how it was to how it will be.
fn between((from, to): (Reach, Reach), t: f32) -> Reach {
    let k = eased(t);
    (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)
}

/// Moves some of the bar's items along by `by`, at once.
fn shift(items: &mut [Moving], which: impl Fn(&Item) -> bool, by: f32) {
    for m in items.iter_mut().filter(|m| which(&m.item)) {
        m.left = (m.left.0 + by, m.left.1 + by);
        m.item.rect.left += by;
        m.item.rect.right += by;
    }
}

impl Moving {
    /// Nothing about it changes.
    fn rests(&self) -> bool {
        (self.left.0 - self.left.1).abs() < 0.5 && self.whole == (1.0, 1.0) && self.words == (1.0, 1.0) && self.slide == (0.0, 0.0)
    }

    /// How far off its place it is up or down, in its own height.
    fn off(&self, t: f32) -> f32 {
        self.slide.0 + (self.slide.1 - self.slide.0) * (1.0 - (1.0 - t).powi(3))
    }

    /// Where it is, how much of it and of its words there is, `t` of the way (0-1).
    fn at(&self, t: f32) -> (f32, f32, f32) {
        let eased = eased(t);
        let go = |(a, b): (f32, f32), t: f32| a + (b - a) * t;
        // What leaves is gone before the rest has closed up; what comes waits for its room.
        let whole = if self.whole.1 < self.whole.0 { go(self.whole, (eased * 1.5).min(1.0)) } else { go(self.whole, ((eased - 0.25) / 0.75).max(0.0)) };
        // A longer name comes in once what's beside it has moved out of its way.
        let words = if self.item.name == "app" && self.words.0 < self.words.1 { ((eased - 0.6) / 0.4).max(0.0) } else { eased };
        (go(self.left, eased), whole, go(self.words, words))
    }
}

#[test]
fn a_widget_changing_size_keeps_its_parts_apart() {
    let item = |k: usize, left: f32| Item { name: format!("stocks {k}"), rect: D2D_RECT_F { left, top: 0.0, right: left + 90.0, bottom: 24.0 }, marks: vec![], says: "a number".into(), turn: 0, off: 0.0 };
    let three = [item(0, 0.0), item(1, 100.0), item(2, 200.0)];
    let standing: Vec<_> = three.iter().map(|i| (i.clone(), i.rect.left, 1.0, 1.0)).collect();
    // Made smaller: the first stays, the others go with it, still a part's width apart.
    for (now, next) in [(standing.clone(), vec![item(0, 200.0)]), (vec![standing[0].clone()], three.to_vec())] {
        let mut all = set_out(&now, &next, |_| false);
        ride(&mut all, WidgetId::Stocks);
        for t in [0.0, 0.3, 0.7, 1.0] {
            let mut lefts: Vec<f32> = all.iter().map(|m| m.at(t).0).collect();
            lefts.sort_by(f32::total_cmp);
            assert!(lefts.windows(2).all(|w| (w[1] - w[0] - 100.0).abs() < 0.01), "{lefts:?} at {t}");
        }
    }
}

#[test]
fn what_leaves_the_bar_shrinks_while_the_rest_glides_over() {
    let item = |name: &str, left: f32, says: &str| Item { name: name.into(), rect: D2D_RECT_F { left, top: 0.0, right: left + 40.0, bottom: 24.0 }, marks: vec![], says: says.into(), turn: 0, off: 0.0 };
    let now = [(item("bell", 100.0, "2"), 100.0, 1.0, 1.0), (item("net", 60.0, ""), 60.0, 1.0, 1.0)];
    // Cleared: the bell goes where it stood, the network moves over.
    let all = set_out(&now, &[item("net", 100.0, "")], |_| false);
    assert_eq!((all[0].item.name.as_str(), all[0].at(1.0)), ("bell", (100.0, 0.0, 1.0)));
    assert_eq!((all[1].at(0.0).0, all[1].at(1.0).0), (60.0, 100.0));
    // One more: only the number fades over.
    let all = set_out(&now, &[item("bell", 100.0, "3"), item("net", 60.0, "")], |_| false);
    assert!(all[0].only_words && all[0].at(1.0) == (100.0, 1.0, 0.0) && all[1].at(0.0) == (100.0, 1.0, 0.0));
    // Dragged along: only that one moves, the others' glide goes on.
    let mut all = set_out(&now, &[item("bell", 100.0, "2"), item("net", 20.0, "")], |i| i.name == "bell");
    shift(&mut all, |i| i.name == "bell", 12.0);
    assert_eq!((all[0].at(0.3).0, all[1].at(0.0).0, all[1].at(1.0).0), (112.0, 60.0, 20.0));
    // Turned to its next item: that one comes up from below as this one leaves at the top.
    let next = Item { turn: 1, ..item("net", 60.0, "") };
    let all = set_out(&now[1..], &[next.clone()], |_| false);
    assert_eq!((all[0].slide, all[1].slide), ((0.0, -SLIDE), (SLIDE, 0.0)));
    assert!(all[0].only_words && all[1].off(1.0) == 0.0 && !all[1].rests());
    // Turned on again halfway: it leaves from where it is.
    let half = Item { off: all[1].off(0.5), ..next.clone() };
    let all = set_out(&[(half.clone(), 60.0, 1.0, 0.5)], &[Item { turn: 2, ..next }], |_| false);
    assert_eq!(all[0].slide.0, half.off);
    // Nothing new: nothing moves.
    assert!(set_out(&now, &[item("bell", 100.0, "2"), item("net", 60.0, "")], |_| false).iter().all(Moving::rests));
}

/// A piece of a widget with its place: a picture `icon` wide at `x`, then its words.
struct Laid {
    bit: Brief,
    x: f32,
    wide: f32,
    icon: f32,
    between: f32,
    text: IDWriteTextLayout,
}

struct Bar {
    hwnd: HWND,
    hmon: HMONITOR,
    monitor: RECT,
    gfx: Gfx,
    reservation: crate::taskbar::Reservation,
    s: f32,
    /// Size in pixels.
    size: (i32, i32),
    surface: CompositionDrawingSurface,
    drawn_size: (i32, i32),
    /// What's drawn, and since when it's been changing (see [`set_out`]).
    items: Vec<Moving>,
    changing: Option<std::time::Instant>,
    /// Each widget's shape: how it was when the change began, and how it will be.
    shapes: Vec<(WidgetId, (Reach, Reach))>,
    frames: crate::frames::FrameClock,
    /// Where the pointer was when what's dragged was last put there.
    held_at: f32,
    /// The text and the pill.
    marks: ContainerVisual,
    /// Under them: the widgets' capsules of Liquid glass, each bending what's behind it.
    under: ContainerVisual,
    capsules: Vec<(Capsule, ContainerVisual, Option<std::rc::Rc<crate::bevel::Edge>>)>,
    /// Behind the text: the pill under the mouse or an open menu, and the frost.
    pill: SpriteVisual,
    pill_brush: CompositionColorBrush,
    glide: ImplicitAnimationCollection,
    /// Windows' blur, the same blur fading out downwards, and the tint over them.
    frost: SpriteVisual,
    fade: SpriteVisual,
    veil: SpriteVisual,
    shade: SpriteVisual,
    held: Option<Held>,
    frost_tint: CompositionColorBrush,
    shown: Words,
    /// The widgets showing everything they have: the wheel leaves those alone.
    whole: Vec<WidgetId>,
    parts: Vec<(Part, D2D_RECT_F)>,
    hover: Option<Part>,
    /// The mouse button is down on what's lit.
    down: bool,
    /// Its menu or panel is open: it stays lit.
    open: Option<Part>,
    tracking: bool,
    /// A window reaches under the bar.
    covered: bool,
    /// OLED care has it dimmed.
    dimmed: bool,
    /// The full-screen window the bar is away for.
    away: HWND,
    wallpaper: std::sync::Arc<std::sync::OnceLock<crate::mica::Picture>>,
    /// The maximized window's colours, over everything else the background has.
    matched: ContainerVisual,
    /// The window they're from, and the colours now showing.
    wanted: Option<isize>,
    colours: Option<crate::barmatch::Colours>,
    /// The last reading they come from: what opens on the window later is told apart by it.
    background: Option<crate::barmatch::Reading>,
    /// Where other windows lie on its top edge.
    hidden_by: Vec<(i32, i32)>,
    /// Waiting for a new window to stop moving.
    settling: bool,
    /// Not read twice yet: its picture may still have been arriving the first time.
    new_window: bool,
    asked: Option<std::time::Instant>,
    reader: crate::barmatch::Reader,
}

mod a11y;
pub(crate) use a11y::keyboard_places;

thread_local! {
    static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
    /// The widgets the bars show (every bar the same), and how they looked when last asked.
    static WIDGETS: RefCell<Vec<Box<dyn Widget>>> = const { RefCell::new(Vec::new()) };
    static CUT: RefCell<Vec<WidgetId>> = RefCell::default();
    static TURNS: RefCell<std::collections::HashMap<WidgetId, i32>> = RefCell::default();
    /// Turns of the wheel too small to count yet (touchpads and fine wheels send many).
    static WHEEL: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static BRIEFS: RefCell<Vec<(WidgetId, Brief)>> = const { RefCell::new(Vec::new()) };
    static WIDGET_CFG: RefCell<WidgetsConfig> = RefCell::default();
    static CAPSULES: Cell<Option<bool>> = const { Cell::new(None) };
    /// Times in a row a display that should have a bar didn't get one.
    static TRIES: Cell<u32> = const { Cell::new(0) };
    static BAR_CFG: RefCell<BarConfig> = RefCell::default();
    /// Their windows, for who can't wait for a bar that's busy.
    static HWNDS: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// Bars on their way out.
    static LEAVING: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
    /// The app window last in front (not one of the dock's own menus or panels), if any.
    static FRONT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Bar) -> R) -> Option<R> {
    BARS.with(|b| b.try_borrow_mut().ok()?.iter_mut().find(|b| b.hwnd == hwnd).map(f))
}

fn each(f: impl FnMut(&mut Bar)) {
    BARS.with(|b| {
        if let Ok(mut bars) = b.try_borrow_mut() {
            bars.iter_mut().for_each(f);
        }
    });
}

/// The windows of all bars.
pub fn windows() -> Vec<HWND> {
    HWNDS.with_borrow_mut(|all| {
        all.retain(|&h| unsafe { IsWindow(HWND(h as *mut _)) }.as_bool());
        all.iter().map(|&h| HWND(h as *mut _)).collect()
    })
}

/// A bar sliding out still shows its glass until it goes.
pub fn glass_showing(monitor: RECT) -> bool {
    [&BARS, &LEAVING].iter().any(|bars| bars.with(|b| {
        b.try_borrow().map_or(true, |b| b.iter().any(|bar| {
            bar.monitor == monitor && !bar.capsules.is_empty() && unsafe { IsWindowVisible(bar.hwnd) }.as_bool()
        }))
    }))
}

pub fn refresh_affinity() {
    for bars in [&BARS, &LEAVING] {
        bars.with(|b| {
            if let Ok(b) = b.try_borrow() {
                for bar in b.iter() {
                    crate::liquid::own_glass(bar.hwnd, bar.shown.capsules == Some(false));
                }
            }
        });
    }
}

/// Where a widget coming to the bar of the screen `mon` is headed (screen pixels): just before
/// the widgets it has, or before Quick Settings' button.
pub fn widget_spot(mon: RECT) -> Option<POINT> {
    BARS.with(|b| {
        let b = b.try_borrow().ok()?;
        let bar = b.iter().find(|b| b.monitor == mon)?;
        let widgets = bar.parts.iter().filter(|(p, _)| matches!(p, Part::Widget(_))).filter_map(|(p, _)| bar.rect_of(*p));
        let r = widgets.min_by_key(|r| r.left).or_else(|| bar.rect_of(Part::Controls))?;
        Some(POINT { x: r.left, y: (r.top + r.bottom) / 2 })
    })
}

/// Where the bar on the screen `mon` ends, while it shows (screen pixels).
pub fn foot(mon: RECT) -> Option<i32> {
    BARS.with(|b| b.try_borrow().ok()?.iter().find(|b| b.monitor == mon && unsafe { IsWindowVisible(b.hwnd) }.as_bool()).map(|b| b.monitor.top + b.size.1))
}

/// `r`, on screen, is a spot on one of the bars.
pub fn holds(r: RECT) -> bool {
    let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let on = |b: &Bar| {
        let mut at = RECT::default();
        unsafe { GetWindowRect(b.hwnd, &mut at) }.is_ok() && x >= at.left && x < at.right && y >= at.top && y < at.bottom
    };
    BARS.with(|b| b.try_borrow().is_ok_and(|b| b.iter().any(on)))
}

/// Makes, moves and removes bars so the displays in `docks` have one while liquid glass is on.
pub fn sync(engine: &Rc<Engine>, cfg: &Config, docks: &[HMONITOR]) {
    let wanted: &[HMONITOR] = if cfg.glass().liquid && cfg.appearance.top_bar { docks } else { &[] };
    BARS.with(|b| {
        let Ok(mut bars) = b.try_borrow_mut() else { return };
        for i in (0..bars.len()).rev().filter(|&i| !wanted.contains(&bars[i].hmon)).collect::<Vec<_>>() {
            let mut bar = bars.remove(i);
            // It slides up and out, unless its display is what's gone.
            if crate::motion::reduced() || !has_info(bar.hmon) || bar.slide(0.0, -(bar.size.1 as f32)).is_err() {
                bar.close();
                continue;
            }
            bar.reservation.release();
            crate::widgets::set_bar_shown(bar.hwnd.0 as isize, false);
            unsafe {
                let _ = KillTimer(bar.hwnd, TIMER_TICK);
                SetTimer(bar.hwnd, TIMER_GONE, crate::gfx::CROSS_FADE_MS + 60, None);
            }
            LEAVING.with(|l| l.borrow_mut().push(bar));
        }
        let there = bars.len();
        for mon in wanted {
            if !bars.iter().any(|b| b.hmon == *mon) {
                match create(engine, *mon) {
                    Ok(bar) => bars.push(bar),
                    Err(e) => {
                        crate::health::log(&format!("top bar couldn't be made: {}", e.message()));
                    }
                }
            }
        }
        // A display still waking up (or one that just went) has no bar yet: look again shortly,
        // for up to a minute.
        let missing = wanted.iter().any(|mon| !bars.iter().any(|b| b.hmon == *mon));
        let tries = if missing { TRIES.get().saturating_add(1) } else { 0 };
        TRIES.set(tries);
        if (1..=60).contains(&tries) {
            crate::sync_soon();
        }
        BAR_CFG.with(|c| *c.borrow_mut() = cfg.top_bar.clone());
        bars.iter_mut().for_each(Bar::place);
        bars.iter().skip(there).for_each(|b| { let _ = b.come(); });
    });
    bring_widgets(cfg);
    look();
}

/// Has the widgets that are switched on, in their order on the dock, while there's a bar.
fn bring_widgets(cfg: &Config) {
    WIDGET_CFG.with(|c| *c.borrow_mut() = cfg.widgets.clone());
    CAPSULES.set(cfg.glass().liquid.then(|| cfg.liquid_colour()));
    let on = BARS.with(|b| b.try_borrow().is_ok_and(|b| !b.is_empty()));
    WIDGETS.with(|w| {
        let Ok(mut w) = w.try_borrow_mut() else { return };
        let mut old = std::mem::take(&mut *w);
        if on {
            for (_, id) in crate::widgets::order(cfg) {
                let kept = old.iter().position(|o| o.id() == id).map(|i| old.remove(i));
                w.extend(kept.or_else(|| crate::widgets::make(id)));
            }
        }
    });
    freshen();
}

/// OLED care, twice a second (`on`: it's switched on; `idle_ms`: how long nobody has touched the
/// mouse or keyboard): the words and pictures drift a step every couple of minutes, and the bar
/// dims while nobody's there, like the dock (`Dock::oled_tick`). True while there's something to do.
pub fn oled_tick(on: bool, idle_ms: u32) -> bool {
    const STEP_EVERY_S: u64 = 120;
    const DIM_AFTER_MS: u32 = 120_000;
    /// Pixels at 100% scaling. (The bar is slim: hardly up or down.)
    const PATH: [(f32, f32); 8] = [(0.0, 0.0), (2.0, 0.0), (3.0, 1.0), (2.0, 1.0), (0.0, 1.0), (-2.0, 1.0), (-3.0, 0.0), (-2.0, 0.0)];
    thread_local! {
        static STATE: Cell<(usize, Option<std::time::Instant>)> = const { Cell::new((0, None)) };
    }
    let (mut step, mut moved) = STATE.get();
    if !on {
        (step, moved) = (0, None);
    } else if moved.get_or_insert_with(std::time::Instant::now).elapsed().as_secs() >= STEP_EVERY_S {
        (step, moved) = ((step + 1) % PATH.len(), Some(std::time::Instant::now()));
    }
    STATE.set((step, moved));
    let mut any = false;
    each(|b| {
        any = true;
        let (x, y) = PATH[step];
        let _ = b.marks.SetOffset(v3((x * b.s).round(), (y * b.s).round(), 0.0));
        let dim = on && idle_ms >= DIM_AFTER_MS && b.open.is_none();
        if dim != b.dimmed {
            b.dimmed = dim;
            // Down slowly, back quickly.
            let _ = b.fade(if dim { 0.3 } else { 1.0 }, if dim { 1500 } else { 250 });
        }
    });
    on && any
}

/// What a widget shows changed (another song, say).
pub fn widgets_changed() {
    freshen();
    each(Bar::refresh);
}

/// Asks the widgets what they show now (those with nothing to show are left out).
fn freshen() {
    let now = WIDGETS.with(|w| {
        let mut w = w.try_borrow_mut().ok()?;
        WIDGET_CFG.with(|c| Some(w.iter_mut().filter_map(|w| w.update(&c.borrow()).then(|| (w.id(), w.brief()))).collect::<Vec<_>>()))
    });
    if let Some(now) = now {
        // (Stocks' words are long: three of them at most.)
        let most = |id| if id == WidgetId::Stocks { 3 } else { 4 };
        // (Those with more than the bar ever shows at once.)
        CUT.with(|c| *c.borrow_mut() = now.iter().filter(|(id, b)| 1 + b.more.len() > most(*id)).map(|(id, _)| *id).collect());
        let now = now.into_iter().map(|(id, b)| {
            let n = 1 + b.more.len() as i32;
            (id, b.turned(turns(id).rem_euclid(n) as usize, most(id)))
        });
        BRIEFS.with(|b| *b.borrow_mut() = now.collect());
    }
}

/// How often the wheel has turned this widget on (or back), since last time too.
fn turns(id: WidgetId) -> i32 {
    TURNS.with(|t| t.borrow().get(&id).copied())
        .unwrap_or_else(|| WIDGET_CFG.with(|c| c.borrow().widget_first.get(&bar_key(id)).map_or(0, |&n| n as i32)))
}

/// Where the settings keep what the bar's copy of a widget was turned to.
fn bar_key(id: WidgetId) -> String {
    format!("bar:{}", id.key())
}

/// Turns a widget to another of its items. False: it has only the one.
fn turn(id: WidgetId, by: i32) -> bool {
    let more = BRIEFS.with(|b| b.borrow().iter().any(|(i, b)| *i == id && !b.more.is_empty()));
    // (What's playing has players rather than items.)
    let turned = more || id == WidgetId::Music && widget(id, |w| w.scroll(by)).unwrap_or(false);
    if turned {
        let now = turns(id) + by;
        TURNS.with(|t| t.borrow_mut().insert(id, now));
    }
    turned
}

fn widget<R>(id: WidgetId, f: impl FnOnce(&mut dyn Widget) -> R) -> Option<R> {
    WIDGETS.with(|w| w.try_borrow_mut().ok()?.iter_mut().find(|w| w.id() == id).map(|w| f(w.as_mut())))
}

/// On the way out: gives the strip back.
pub fn clear() {
    BARS.with(|b| {
        if let Ok(mut bars) = b.try_borrow_mut() {
            bars.drain(..).for_each(|mut bar| bar.close());
            LEAVING.with(|l| l.take()).iter_mut().for_each(Bar::close);
        }
    });
}

/// Windows changed the wallpaper: the letters may need the other colour.
pub fn wallpaper_changed() {
    each(|b| b.wallpaper = crate::mica::preload(b.monitor));
}

pub fn theme_changed() {
    each(|b| {
        b.frosted();
        b.refresh();
    });
}

/// Windows came, went or moved: which app is in front, and whether something is under the bar or
/// full screen over it.
pub fn look() {
    if BARS.with(|b| b.try_borrow().map_or(true, |b| b.is_empty())) {
        return;
    }
    let fg = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    let own = std::process::id();
    let front = FRONT.with(|f| f.get());
    let gone = |w: HWND| unsafe { !IsWindow(w).as_bool() || IsIconic(w).as_bool() || !IsWindowVisible(w).as_bool() };
    let now = if crate::apps::is_app_window(fg, own) {
        fg
    } else if (pid != own && crate::apps::is_desktop(fg)) || gone(front) {
        HWND::default()
    } else {
        // A menu, a tool window or one of the dock's own panels: the app under it is still the one.
        front
    };
    FRONT.with(|f| f.set(now));
    let windows: Vec<(isize, RECT)> = crate::apps::open_windows().into_iter().filter_map(|w| Some((w.0 as isize, crate::apps::visible_bounds(w)?))).collect();
    each(|b| {
        b.make_way(fg);
        b.under_it(&windows);
        b.refresh();
    });
}

fn has_info(mon: HMONITOR) -> bool {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool()
}

fn create(engine: &Rc<Engine>, mon: HMONITOR) -> Result<Bar> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = w!("HarborDockTopBar");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(mon, &mut mi).ok()?;
        let m = mi.rcMonitor;
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, class, w!("Top bar"), WS_POPUP, m.left, m.top, 100, 30, None, None, instance, None)?;
        HWNDS.with_borrow_mut(|all| all.push(hwnd.0 as isize));
        build(engine, hwnd, mon, m).inspect_err(|_| {
            let _ = DestroyWindow(hwnd);
        })
    }
}

fn build(engine: &Rc<Engine>, hwnd: HWND, hmon: HMONITOR, monitor: RECT) -> Result<Bar> {
    unsafe {
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let square = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &square as *const _ as *const _, 4);
    }
    let gfx = Gfx::new(engine, hwnd)?;
    let c = gfx.compositor.clone();
    let glide = gfx.implicit_animations(if crate::motion::reduced() { 0 } else { 180 })?;

    let frost_tint = c.CreateColorBrush()?;
    // Windows' blur, and the tint over it (strong enough to read on where Windows has no blur).
    let frost_layer = |brush: &CompositionBrush| -> Result<SpriteVisual> {
        let layer = c.CreateSpriteVisual()?;
        layer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        layer.SetBrush(brush)?;
        layer.SetOpacity(0.0)?;
        layer.SetImplicitAnimations(&glide)?;
        Ok(layer)
    };
    let behind = c.CreateHostBackdropBrush()?;
    let frost = frost_layer(&behind.cast()?)?;
    let fade = frost_layer(&crate::effects::masked(&c, &behind.cast()?, &fade_mask(&gfx)?.cast()?)?.cast()?)?;
    let veil = frost_layer(&frost_tint.cast()?)?;

    let pill = c.CreateSpriteVisual()?;
    pill.SetOpacity(0.0)?;
    let pill_brush = c.CreateColorBrush()?;

    let surface = gfx.new_surface(1.0, 1.0)?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetHorizontalAlignmentRatio(0.0)?;
    brush.SetVerticalAlignmentRatio(0.0)?;
    let text = c.CreateSpriteVisual()?;
    text.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    text.SetBrush(&brush)?;
    let shade = c.CreateSpriteVisual()?;
    shade.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    shade.SetOpacity(0.0)?;
    let layers = gfx.root.Children()?;
    let matched = c.CreateContainerVisual()?;
    matched.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    matched.SetOpacity(0.0)?;
    // (The shade, for letters on colours both light and dark, lies over the matched colours.)
    for layer in [&frost, &fade, &veil] {
        layers.InsertAtTop(layer)?;
    }
    layers.InsertAtTop(&matched)?;
    layers.InsertAtTop(&shade)?;
    // What stays in one place all day, together, so OLED care can move it.
    let marks = c.CreateContainerVisual()?;
    marks.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    let under = c.CreateContainerVisual()?;
    marks.Children()?.InsertAtTop(&under)?;
    marks.Children()?.InsertAtTop(&pill)?;
    marks.Children()?.InsertAtTop(&text)?;
    layers.InsertAtTop(&marks)?;

    let bar = Bar {
        hwnd,
        hmon,
        monitor,
        gfx,
        reservation: Default::default(),
        s: 0.0,
        size: (0, 0),
        surface,
        drawn_size: (0, 0),
        items: Vec::new(),
        changing: None,
        shapes: Vec::new(),
        frames: crate::frames::FrameClock::new(),
        held_at: 0.0,
        marks,
        under,
        capsules: Vec::new(),
        pill,
        pill_brush,
        glide,
        frost,
        fade,
        veil,
        shade,
        held: None,
        frost_tint,
        shown: Words::default(),
        whole: Vec::new(),
        parts: Vec::new(),
        hover: None,
        down: false,
        open: None,
        tracking: false,
        covered: false,
        dimmed: false,
        away: HWND::default(),
        wallpaper: crate::mica::preload(monitor),
        matched,
        wanted: None,
        colours: None,
        background: None,
        hidden_by: Vec::new(),
        settling: false,
        new_window: false,
        asked: None,
        reader: Default::default(),
    };
    bar.tint();
    Ok(bar)
}

impl Bar {
    fn fade(&self, to: f32, over_ms: u32) -> Result<()> {
        let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        a.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(crate::gfx::ms(over_ms))?;
        self.gfx.root.StartAnimation(h!("Opacity"), &a)
    }

    /// Slides down into place, as it goes up again in [`sync`].
    fn come(&self) -> Result<()> {
        self.slide(-(self.size.1 as f32), 0.0)
    }

    fn slide(&self, from: f32, to: f32) -> Result<()> {
        if crate::motion::reduced() {
            return Ok(());
        }
        let c = &self.gfx.compositor;
        let a = c.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, crate::gfx::v3(0.0, from, 0.0))?;
        a.InsertKeyFrameWithEasingFunction(1.0, crate::gfx::v3(0.0, to, 0.0), &c.CreateCubicBezierEasingFunction(v2(0.3, 0.0), v2(0.2, 1.0))?)?;
        a.SetDuration(crate::gfx::ms(crate::gfx::CROSS_FADE_MS))?;
        self.gfx.root.StartAnimation(h!("Offset"), &a)
    }

    fn close(&mut self) {
        self.reservation.release();
        crate::widgets::set_bar_shown(self.hwnd.0 as isize, false);
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    /// The bar on screen.
    fn area(&self) -> RECT {
        let m = self.monitor;
        RECT { left: m.left, top: m.top, right: m.left + self.size.0, bottom: m.top + self.size.1 }
    }

    /// Puts it along the top of its display, and keeps other windows below it.
    fn place(&mut self) {
        unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(self.hmon, &mut mi).as_bool() {
                return;
            }
            let m = mi.rcMonitor;
            // On the display first: the scale is that display's.
            if m != self.monitor || self.size == (0, 0) {
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, m.left, m.top, m.right - m.left, 30, SWP_NOACTIVATE);
            }
            let s = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0 * BAR_CFG.with(|c| c.borrow().scale()) * crate::access::text_scale();
            let size = (m.right - m.left, (HEIGHT * s).round() as i32);
            if self.reservation.place_top(m, size.1).is_none() {
                crate::health::log("the top bar couldn't keep windows below it");
            }
            if (m, size, s) != (self.monitor, self.size, self.s) {
                if m != self.monitor {
                    self.wallpaper = crate::mica::preload(m);
                }
                (self.monitor, self.size, self.s) = (m, size, s);
                self.shown = Words::default();
                let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, m.left, m.top, size.0, size.1, SWP_NOACTIVATE);
                let _ = self.round_pill();
            }
            self.frosted();
            self.refresh();
            if self.away.is_invalid() {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                crate::widgets::set_bar_shown(self.hwnd.0 as isize, true);
            }
            SetTimer(self.hwnd, TIMER_TICK, 1000, None);
        }
    }

    fn round_pill(&self) -> Result<()> {
        let brush = self.gfx.compositor.CreateMaskBrush()?;
        brush.SetSource(&self.pill_brush)?;
        brush.SetMask(&self.gfx.rounded_brush((PILL * self.s).round() * 0.5, None)?)?;
        self.pill.SetBrush(&brush)
    }

    /// Goes away while a window fills its display, and comes back after.
    fn make_way(&mut self, fg: HWND) {
        let here = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) } == self.hmon;
        let filled = |w: HWND| !w.is_invalid() && crate::apps::is_fullscreen(w, self.monitor);
        let away = if filled(fg) {
            fg
        } else if !here && filled(self.away) {
            // The full-screen window is still there: only the focus went to another display.
            self.away
        } else {
            HWND::default()
        };
        if away.is_invalid() != self.away.is_invalid() {
            unsafe {
                let _ = ShowWindow(self.hwnd, if away.is_invalid() { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            crate::widgets::set_bar_shown(self.hwnd.0 as isize, away.is_invalid());
            if !self.capsules.is_empty() {
                crate::liquid::nudge();
            }
        }
        self.away = away;
    }

    fn cover(&mut self, covered: bool) {
        if covered != self.covered {
            self.covered = covered;
            self.frosted();
        }
    }

    /// Follows what's under it: the windows, the topmost first.
    fn under_it(&mut self, windows: &[(isize, RECT)]) {
        use crate::barmatch::Under;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !unsafe { GetMonitorInfoW(self.hmon, &mut mi) }.as_bool() {
            return;
        }
        // (A contrast theme, or "Transparency effects" off: the theme's own solid bar.)
        let wanted = BAR_CFG.with(|c| c.borrow().match_window) && !crate::access::opaque();
        match crate::barmatch::under(windows, self.area(), mi.rcWork) {
            Under::Full { window, covered } if wanted && self.away.is_invalid() => {
                self.cover(false);
                self.hidden_by = covered;
                if self.wanted != Some(window) {
                    self.wanted = Some(window);
                    self.background = None;
                    (self.settling, self.new_window) = (true, true);
                    // (From one maximized window to the next, nothing moves: sooner.)
                    let wait = if self.colours.is_some() { SWITCH_MS } else { SETTLE_MS };
                    unsafe { SetTimer(self.hwnd, TIMER_MATCH, wait, None) };
                } else if !self.settling && self.asked.is_none_or(|t| t.elapsed().as_millis() >= 250) {
                    self.read();
                }
            }
            under => {
                self.unmatch();
                // (With matching off, a maximized window leaves the bar as it was.)
                self.cover(under == Under::Over);
            }
        }
    }

    /// Asks what's on screen just below it. Not while one of its own panels lies there.
    fn read(&mut self) {
        let Some(window) = self.wanted else { return };
        if self.open.is_some() || !self.away.is_invalid() {
            return;
        }
        self.asked = Some(std::time::Instant::now());
        // (A title bar's button is 46 wide at 100%.)
        let button = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as usize * 56 / 96;
        self.reader.ask(window, self.area(), self.hidden_by.clone(), self.background.clone(), button, self.hwnd, WM_APP_MATCH);
    }

    /// The reading came back: fades to it if it's a different look.
    fn read_back(&mut self) {
        let Some((window, background)) = self.reader.take() else { return };
        if self.wanted != Some(window) {
            return;
        }
        let mut colours = background.colours.clone();
        self.background = Some(background);
        // (The bar of a right-to-left language is drawn mirrored.)
        if crate::gfx::is_mirrored(self.hwnd) {
            colours.reverse();
        }
        if std::mem::take(&mut self.new_window) {
            unsafe { SetTimer(self.hwnd, TIMER_MATCH, SETTLE_MS, None) };
        }
        if self.colours.as_ref().is_some_and(|now| crate::barmatch::apart(now, &colours) <= 2) {
            return;
        }
        if let Err(e) = self.dress(&colours) {
            crate::health::log(&format!("top bar couldn't match the window: {}", e.message()));
            return;
        }
        self.colours = Some(colours);
        self.frosted();
        self.refresh();
    }

    /// The matched background in `colours`, fading in over the last one.
    fn dress(&self, colours: &[[u8; 3]]) -> Result<()> {
        let c = &self.gfx.compositor;
        let layer = c.CreateSpriteVisual()?;
        layer.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
        let solid = |p: [u8; 3]| color((p[0], p[1], p[2], 255));
        if crate::barmatch::flat(colours) {
            layer.SetBrush(&c.CreateColorBrushWithColor(solid(colours[colours.len() / 2]))?)?;
        } else {
            let across = c.CreateLinearGradientBrush()?;
            across.SetStartPoint(v2(0.0, 0.0))?;
            across.SetEndPoint(v2(1.0, 0.0))?;
            for (i, &p) in colours.iter().enumerate() {
                let at = (i as f32 + 0.5) / colours.len() as f32;
                across.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, solid(p))?)?;
            }
            layer.SetBrush(&across)?;
        }
        let layers = self.matched.Children()?;
        let fade_in = |visual: &Visual| -> Result<()> {
            if crate::motion::reduced() {
                return visual.SetOpacity(1.0);
            }
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            a.InsertKeyFrame(1.0, 1.0)?;
            a.SetDuration(crate::gfx::ms(MATCH_MS))?;
            visual.StartAnimation(h!("Opacity"), &a)
        };
        if self.colours.is_none() {
            // Nothing showing: the whole of it comes.
            layers.RemoveAll()?;
            layers.InsertAtTop(&layer)?;
            fade_in(&self.matched.cast()?)
        } else {
            // (Only the one it fades from stays under it.)
            while layers.Count()? > 1 {
                let oldest = layers.First()?.Current()?;
                layers.Remove(&oldest)?;
            }
            layers.InsertAtTop(&layer)?;
            fade_in(&layer.cast()?)
        }
    }

    /// Back to its own look.
    fn unmatch(&mut self) {
        if self.wanted.take().is_none() {
            return;
        }
        self.settling = false;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_MATCH);
        }
        if self.colours.take().is_none() {
            return;
        }
        let out = || -> Result<()> {
            if crate::motion::reduced() {
                return self.matched.SetOpacity(0.0);
            }
            let a = self.gfx.compositor.CreateScalarKeyFrameAnimation()?;
            a.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
            a.InsertKeyFrame(1.0, 0.0)?;
            a.SetDuration(crate::gfx::ms(MATCH_MS))?;
            self.matched.StartAnimation(h!("Opacity"), &a)
        };
        let _ = out();
        self.frosted();
    }

    /// The background its style asks for. A clear one frosts over while a window reaches under it.
    fn frosted(&self) {
        let style = bar_style();
        let full = matches!(style.as_str(), "blur") || self.covered;
        let progressive = style == "progressive";
        // (A maximized window's colours are opaque: nothing of its own is needed under them.)
        let own = self.colours.is_none();
        let _ = self.frost.SetOpacity(if own && full && !progressive && style != "solid" { 1.0 } else { 0.0 });
        let _ = self.fade.SetOpacity(if own && progressive { 1.0 } else { 0.0 });
        let _ = self.veil.SetOpacity(if own && (full || style != "clear") { 1.0 } else { 0.0 });
        self.tint();
    }

    fn tint(&self) {
        let (r, g, b) = if crate::settings::panel_dark() { (28, 28, 30) } else { (246, 246, 248) };
        let style = bar_style();
        let strength = match style.as_str() {
            "solid" => 255,
            "blur" => 120,
            "progressive" => 150,
            _ => 185,
        };
        let _ = self.frost_tint.SetColor(color((r, g, b, strength)));
        let veil = || -> Result<()> {
            if style != "progressive" {
                return self.veil.SetBrush(&self.frost_tint);
            }
            let c = &self.gfx.compositor;
            let fade = c.CreateLinearGradientBrush()?;
            fade.SetStartPoint(v2(0.0, 0.0))?;
            fade.SetEndPoint(v2(0.0, 1.0))?;
            for i in 0..=4 {
                let at = i as f32 / 4.0;
                fade.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color((r, g, b, (strength as f32 * fading(at)) as u8)))?)?;
            }
            self.veil.SetBrush(&fade)
        };
        let _ = veil();
    }

    /// A soft shade under the letters, dark under white ones and light under dark ones, fading
    /// out at the bar's lower edge. It stands still: drawn only when it changes.
    fn shade_behind(&self, percent: u8, dark_letters: bool) {
        let _ = (|| -> Result<()> {
            if percent == 0 {
                return self.shade.SetOpacity(0.0);
            }
            let c = &self.gfx.compositor;
            let v = if dark_letters { 255 } else { 0 };
            let a = (percent as f32 * 2.55).round() as u8;
            let fade = c.CreateLinearGradientBrush()?;
            fade.SetStartPoint(v2(0.0, 0.0))?;
            fade.SetEndPoint(v2(0.0, 1.0))?;
            for (at, share) in [(0.0, 1.0), (0.72, 1.0), (1.0, 0.0)] {
                fade.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color((v, v, v, (a as f32 * share) as u8)))?)?;
            }
            self.shade.SetBrush(&fade)?;
            self.shade.SetOpacity(1.0)
        })();
    }

    /// Its letters stand on its own background (the theme decides their colour), not on the
    /// wallpaper.
    fn backed(&self) -> bool {
        self.covered || self.shown.matched || self.shown.look.style != "clear"
    }

    fn words(&self) -> Words {
        let now = crate::status::read();
        let icons = crate::tray::visible();
        let mut look = BAR_CFG.with(|c| c.borrow().clone());
        look.style = bar_style();
        if let Some(h) = &self.held && let (Part::Widget(id), Some(stretch)) = (h.part, &h.stretch) {
            look.widgets.insert(id.key().into(), SIZES[stretch.now].0.into());
        }
        let hidden = icons.iter().any(|t| !t.promoted);
        let mut widgets = BRIEFS.with(|b| b.borrow().clone());
        let mut tray: Vec<TrayIcon> = icons.into_iter().filter(|t| t.promoted).map(|t| TrayIcon { key: t.key, image: t.image }).collect();
        // The one being dragged stands where it would land.
        let held = self.held.as_ref().filter(|h| h.moving && h.stretch.is_none());
        if let Some(h) = held {
            match h.part {
                // (Pulled off, it's a card under the mouse: its place closes.)
                Part::Widget(id) if h.out => widgets.retain(|w| w.0 != id),
                Part::Widget(id) => put(&mut widgets, |w| w.0 == id, h.at),
                _ => put(&mut tray, |t| t.key == h.key, h.at),
            }
        }
        let backed = self.covered || look.style != "clear";
        // On a window's colours they decide, on the frost the theme, over the wallpaper what's
        // behind it.
        let (ink, shade) = match &self.colours {
            Some(colours) => crate::barmatch::letters(colours),
            None if backed => (!crate::settings::panel_dark(), 0),
            None => {
                let ink = self.wallpaper.get().is_some_and(light_on_top);
                (ink, self.wallpaper.get().map_or(0, |p| shade_for(p, ink)))
            }
        };
        Words {
            app: front_name(),
            widgets,
            hidden,
            tray,
            notes: crate::notes::count(),
            pulled: held.map(|h| h.out),
            network: Some(match now.net {
                crate::status::Net::Wifi => Symbol::Wifi,
                crate::status::Net::Wired => Symbol::Wired,
                crate::status::Net::Offline => Symbol::WifiOff,
            }),
            language: now.keyboards.filter(|_| look.language).map(|k| (k.now().badge.clone(), if look.language_name { k.now().name.clone() } else { String::new() })),
            battery: now.battery,
            clock: if look.date { format!("{}   {}", short_date(), now.time) } else { now.time },
            look,
            matched: self.colours.is_some(),
            ink,
            shade,
            capsules: CAPSULES.get(),
        }
    }

    /// Draws it again if anything it says has changed.
    fn refresh(&mut self) {
        // The panel it opened may have closed.
        let shut = match self.open {
            Some(Part::Controls | Part::Battery) => !crate::quick::is_open(),
            Some(Part::Clock | Part::Bell) => !crate::calendar::is_open(),
            Some(Part::Hidden) => !crate::overflow::is_open(),
            _ => false,
        };
        if shut {
            self.open = None;
            self.light();
        }
        let words = self.words();
        if words != self.shown && self.size.1 > 0 {
            if (words.shade, words.ink) != (self.shown.shade, self.shown.ink) {
                self.shade_behind(words.shade, words.ink);
            }
            self.shown = words;
            match self.draw() {
                Ok(()) => {
                    self.light();
                    self.tell_spots();
                }
                Err(e) => crate::health::log(&format!("top bar couldn't draw: {}", e.message())),
            }
        }
    }

    fn pushed(&mut self, down: bool) {
        if std::mem::replace(&mut self.down, down) != down {
            self.light();
        }
    }

    /// A press on something that can be dragged is held until it's let go.
    fn hold(&mut self, part: Part) -> bool {
        let (key, at) = match part {
            Part::Tray(i) => (self.shown.tray.get(i).map(|t| t.key.clone()).unwrap_or_default(), i),
            Part::Widget(id) => (String::new(), self.shown.widgets.iter().position(|w| w.0 == id).unwrap_or(0)),
            _ => return false,
        };
        let Some(r) = self.parts.iter().find(|p| p.0 == part).map(|p| p.1) else { return false };
        // (Where it was clicked: a quick pull may have carried the pointer off the edge since.)
        let at_press = unsafe { GetMessagePos() };
        let from = POINT { x: at_press as u16 as i16 as i32, y: (at_press >> 16) as u16 as i16 as i32 };
        unsafe { SetCapture(self.hwnd) };
        let x = crate::gfx::local_x(self.hwnd, &self.monitor, from.x) as f32;
        let stretch = match part {
            Part::Widget(id) if self.edge_at(x) => self.stretch(id, r.right - r.left),
            _ => None,
        };
        self.held = Some(Held { part, key, from, grip: x - r.left - (9.0 * self.s).round(), to_middle: (r.left + r.right) * 0.5 - x, x, moving: false, out: false, at, stretch });
        true
    }

    /// The pointer moved with something held. True: nothing else to do for it.
    fn drag(&mut self) -> bool {
        let Some(mut h) = self.held.clone() else { return false };
        let mut now = POINT::default();
        let _ = unsafe { GetCursorPos(&mut now) };
        let far = ((now.x - h.from.x) as f32).hypot((now.y - h.from.y) as f32);
        if !h.moving && far < if h.stretch.is_some() { 2.0 } else { 5.0 } * self.s {
            return true;
        }
        h.moving = true;
        if let Some(stretch) = &mut h.stretch {
            stretch.to((now.x - h.from.x) as f32);
            self.held = Some(h);
            self.refresh();
            self.light();
            return true;
        }
        // From here on it follows the pointer frame by frame.
        self.frames.start(self.hwnd, WM_APP_FRAME);
        h.x = crate::gfx::local_x(self.hwnd, &self.monitor, now.x) as f32;
        h.out = match h.part {
            Part::Widget(id) => self.pulled_off() && crate::widgets::center_kind(id).is_some(),
            part => matches!(part, Part::Tray(_)) && now.y > self.monitor.top + self.size.1 + (22.0 * self.s) as i32,
        };
        // A widget pulled down off the bar can be let go on the desktop.
        if let Part::Widget(id) = h.part {
            if self.pulled_off() {
                crate::calendar::desktop::carry(id);
            } else {
                crate::calendar::desktop::uncarry();
            }
        }
        // Its place: after the others whose middle it has passed.
        let centre = h.centre() as f32;
        let me = |p: &Part| match (p, h.part) {
            (Part::Tray(i), Part::Tray(_)) => self.shown.tray.get(*i).is_some_and(|t| t.key == h.key),
            (p, part) => *p == part,
        };
        let kin = |p: &Part| matches!((p, h.part), (Part::Tray(_), Part::Tray(_)) | (Part::Widget(_), Part::Widget(_)));
        let at = self.parts.iter().filter(|(p, r)| kin(p) && !me(p) && (r.left + r.right) * 0.5 <= centre).count();
        // The rest is laid out again only when it lands somewhere else.
        let new = self.shown.pulled != Some(h.out) || at != h.at;
        h.at = at;
        self.held = Some(h);
        if new {
            self.hover = None;
            self.refresh();
            self.light();
        }
        true
    }

    /// Whether the pointer is well below the bar.
    fn pulled_off(&self) -> bool {
        let mut now = POINT::default();
        let _ = unsafe { GetCursorPos(&mut now) };
        now.y > self.monitor.top + self.size.1 + (40.0 * self.s) as i32
    }

    /// Whether something is being dragged along the bar.
    fn dragging(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.moving && h.stretch.is_none())
    }

    /// Moves what's dragged to where the pointer is. False if it's there already.
    fn follow(&mut self) -> bool {
        let Some(h) = self.held.as_ref().filter(|h| h.moving && h.stretch.is_none() && h.x != self.held_at) else { return false };
        let by = h.x - self.held_at;
        shift(&mut self.items, |i| h.owns(i), by);
        for s in self.shapes.iter_mut().filter(|s| h.part == Part::Widget(s.0)) {
            s.1 = ((s.1.0.0 + by, s.1.0.1 + by), (s.1.1.0 + by, s.1.1.1 + by));
        }
        self.held_at = h.x;
        true
    }

    fn part_at(&self, x: f32) -> Option<Part> {
        // The whole height counts: the mouse thrown against the top edge still hits.
        self.parts.iter().find(|(_, r)| x >= r.left && x < r.right).map(|(p, _)| *p)
    }

    /// On a widget's left edge, which can be dragged to resize it. (Its right edge stays where it
    /// is whatever its width, so there it's clicked and moved like the rest of it.)
    fn edge_at(&self, x: f32) -> bool {
        self.parts.iter().any(|(p, r)| matches!(p, Part::Widget(_)) && x >= r.left && x < r.right.min(r.left + 5.0 * self.s))
    }

    /// How a widget starts being resized.
    fn stretch(&self, id: WidgetId, from: f32) -> Option<Stretch> {
        let dwrite = self.gfx.dwrite();
        let brief = &self.shown.widgets.iter().find(|w| w.0 == id)?.1;
        let mut sizes = [0.0; 3];
        for (wide, (size, _)) in sizes.iter_mut().zip(SIZES) {
            *wide = self.lay(&dwrite, brief, size).ok()?.1.ceil() + 2.0 * (9.0 * self.s).round();
        }
        let was = SIZES.iter().position(|(key, _)| *key == self.shown.look.widget(id.key()))?;
        Some(Stretch { from, wide: from, sizes, was, now: was })
    }

    /// Tells the tray where its icons are (apps ask, to open their own panels beside them).
    fn tell_spots(&self) {
        let mut spots: Vec<(String, RECT)> = self.shown.tray.iter().enumerate().filter_map(|(i, t)| Some((t.key.clone(), self.rect_of(Part::Tray(i))?))).collect();
        if let Some(arrow) = self.rect_of(Part::Hidden) {
            spots.extend(crate::tray::visible().into_iter().filter(|t| !t.promoted).map(|t| (t.key, arrow)));
        }
        crate::tray::set_spots(spots);
    }

    /// A part's place counted from the window's left corner, mirrored or not (for what is
    /// mirrored again later).
    fn laid_rect(&self, part: Part) -> Option<RECT> {
        let r = self.parts.iter().find(|(p, _)| *p == part)?.1;
        let m = self.monitor;
        Some(RECT { left: m.left + r.left as i32, top: m.top + r.top as i32, right: m.left + r.right as i32, bottom: m.top + r.bottom as i32 })
    }

    fn rect_of(&self, part: Part) -> Option<RECT> {
        let r = self.parts.iter().find(|(p, _)| *p == part)?.1;
        let m = self.monitor;
        // (A mirrored bar counts across from the right.)
        let x = |x: f32| crate::gfx::screen_x(self.hwnd, &m, x as i32);
        let (a, b) = (x(r.left), x(r.right));
        Some(RECT { left: a.min(b), top: m.top + r.top as i32, right: a.max(b), bottom: m.top + r.bottom as i32 })
    }

    /// Puts the pill behind what's open or under the mouse. It glides from one to the next, and
    /// fades in and out in place.
    fn light(&self) {
        let lit = self.hover.or(self.open);
        let mut at = lit.and_then(|p| self.parts.iter().find(|(q, _)| *q == p)).map(|(_, r)| *r);
        // Resized, it goes along with the pointer; the words take the nearest size.
        let stretch = self.held.as_ref().filter(|h| h.moving).and_then(|h| h.stretch.as_ref());
        if let (Some(r), Some(stretch)) = (&mut at, stretch) {
            // (Never narrower than what's still there: that changes at the next size, and glides.)
            let (t, name) = (self.along(), lit.map_or(String::new(), Part::name));
            let first = self.items.iter().filter(|m| m.item.name.starts_with(&name)).map(|m| m.at(t)).filter(|m| m.1 > 0.0).map(|m| m.0).fold(f32::MAX, f32::min);
            // (Wider it only leans over: its neighbours make room at the next size too.)
            let hold = first - (9.0 * self.s).round();
            r.left = (r.right - stretch.shown()).clamp(hold - (6.0 * self.s).round(), hold);
        }
        // A widget in a capsule lights up in that very shape; one in colour hides what's behind it,
        // so the light goes over it.
        let coloured = match lit {
            Some(Part::Widget(id)) => {
                if let (Some(r), None, true, Some((_, (_, to)))) = (&mut at, stretch, self.shown.capsules.is_some(), self.shapes.iter().find(|s| s.0 == id)) {
                    let out = (CAPSULE_PAD * self.s).round();
                    (r.left, r.right) = (to.0 - out, to.1 + out);
                }
                self.shown.capsules == Some(true)
            }
            _ => false,
        };
        if let Ok(kids) = self.marks.Children() {
            let _ = kids.Remove(&self.pill);
            let _ = if coloured { kids.InsertAtTop(&self.pill) } else { kids.InsertAbove(&self.pill, &self.under) };
        }
        let dark = self.shown.ink && self.backed() && !coloured;
        let was = self.pill.Opacity().unwrap_or(0.0) > 0.0;
        let _ = self.pill_brush.SetColor(color(if dark { (0, 0, 0, 255) } else { (255, 255, 255, 255) }));
        if let Some(r) = at {
            if !was || stretch.is_some() {
                let _ = self.pill.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
            }
            let _ = self.pill.SetOffset(v3(r.left, r.top, 0.0));
            let _ = self.pill.SetSize(v2(r.right - r.left, r.bottom - r.top));
        }
        let _ = self.pill.SetImplicitAnimations(&self.glide);
        let strength = match (at.is_some(), self.open.is_some()) {
            (false, _) => 0.0,
            // Held down: liquid glass lights fully at once; Windows' own buttons go fainter.
            _ if self.down && self.hover == lit => if crate::motion::soft() { 0.32 } else { 0.11 },
            (true, false) => 0.18,
            (true, true) => 0.32,
        };
        // On the light frost the pill is black: less of it does the same.
        let _ = self.pill.SetOpacity(if dark { strength * 0.5 } else { strength });
    }

    /// A line of the bar's text, at most `most` DIPs long, and how wide it is.
    fn line(&self, dwrite: &IDWriteFactory, text: &str, weight: DWRITE_FONT_WEIGHT, most: f32) -> Result<(IDWriteTextLayout, f32)> {
        let (s, h) = (self.s, self.size.1);
        let layout = |text: &str, most: f32| -> Result<IDWriteTextLayout> {
            unsafe {
                let f = dwrite.text_format(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, FONT * s, crate::lang::locale())?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dwrite.CreateEllipsisTrimmingSign(&f)?)?;
                dwrite.text_layout(&text.encode_utf16().collect::<Vec<u16>>(), &f, most * s, h as f32)
            }
        };
        let width = |l: &IDWriteTextLayout| -> Result<f32> {
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe { l.GetMetrics(&mut m)? };
            Ok(m.widthIncludingTrailingWhitespace)
        };
        let l = layout(text, most)?;
        // Every digit takes the room of a 0 (a 1 is narrower in this font): a clock counting
        // seconds would push everything beside it to and fro.
        let digits: Vec<(u32, char)> = text.encode_utf16().enumerate().filter_map(|(i, c)| Some((i as u32, char::from_u32(c as u32)?))).filter(|(_, c)| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let zero = width(&layout("0", most)?)?;
            let spaced: IDWriteTextLayout1 = l.cast()?;
            for (i, c) in digits {
                let spare = (zero - width(&layout(&c.to_string(), most)?)?) * 0.5;
                if spare != 0.0 {
                    unsafe { spaced.SetCharacterSpacing(spare, spare, 0.0, DWRITE_TEXT_RANGE { startPosition: i, length: 1 })? };
                }
            }
        }
        let w = width(&l)?.min(most * s);
        Ok((l, w))
    }

    /// How far to move a line `width` wide so that what's seen of it is in the middle of its room (a
    /// letter has its own bit of air on each side). The digits don't matter, so it never shifts
    /// as time goes by.
    fn centring(&self, dwrite: &IDWriteFactory, text: &str, weight: DWRITE_FONT_WEIGHT, most: f32, width: f32) -> f32 {
        let zeros: String = text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        let Ok((l, _)) = self.line(dwrite, &zeros, weight, most) else { return 0.0 };
        let Ok(o) = (unsafe { l.GetOverhangMetrics() }) else { return 0.0 };
        let (left, right) = (-o.left, most * self.s + o.right);
        ((width - right - left) * 0.5).clamp(-3.0 * self.s, 3.0 * self.s)
    }

    /// Where the pieces of a widget go in one of [`SIZES`], from its left, and how wide it gets.
    fn lay(&self, dwrite: &IDWriteFactory, b: &Brief, size: &str) -> Result<(Vec<Laid>, f32)> {
        let s = self.s;
        // Small: only its picture (or its words, if it has none). Large: all it has.
        let most = if size == "large" { WIDGET_MOST_LARGE } else { WIDGET_MOST };
        let bits: Vec<Brief> = match size {
            "small" => vec![if b.pic.is_some() || b.ring.is_some() || b.symbol.is_some() { Brief { text: String::new(), room: "", ..b.clone() } } else { b.clone() }],
            "large" => std::iter::once(b).chain(&b.more).cloned().collect(),
            _ => vec![b.clone()],
        };
        let mut laid: Vec<Laid> = Vec::new();
        // What's there, and the room kept for it.
        let (mut used, mut total) = (0.0, 0.0);
        for bit in bits {
            let icon = if bit.pic.is_some() || bit.ring.is_some() || bit.symbol.is_some() { (MARK * s).round() } else { 0.0 };
            let (text, width) = self.line(dwrite, &bit.text, DWRITE_FONT_WEIGHT_MEDIUM, most)?;
            // Room is kept for a longer number, so the bar stands still as it changes.
            let room = if bit.room.is_empty() { width } else { width.max(self.line(dwrite, bit.room, DWRITE_FONT_WEIGHT_MEDIUM, most)?.1) };
            let between = if icon > 0.0 && !bit.text.is_empty() { (6.0 * s).round() } else { 0.0 };
            let before = if laid.is_empty() { 0.0 } else if icon > 0.0 { (11.0 * s).round() } else { (8.0 * s).round() };
            laid.push(Laid { x: used + before, wide: icon + between + width, bit, icon, between, text });
            used += before + icon + between + width;
            total += before + icon + between + room;
        }
        // What's kept goes between the parts, the gaps the same: the ends stay as near the edges as any
        // other widget's. A part by itself is in the middle.
        let over = total - used;
        let gaps = laid.len() - 1;
        laid.iter_mut().enumerate().for_each(|(i, l)| l.x = (l.x + if gaps > 0 { over * i as f32 / gaps as f32 } else { over * 0.5 }).round());
        Ok((laid, total))
    }

    fn draw(&mut self) -> Result<()> {
        let (s, (w, h)) = (self.s, self.size);
        let dwrite = self.gfx.dwrite();
        let line = |text: &str, weight: DWRITE_FONT_WEIGHT, most: f32| self.line(&dwrite, text, weight, most);
        let top = ((h as f32 - PILL * s) * 0.5).round();
        let pill = |left: f32, width: f32| D2D_RECT_F { left, top, right: left + width, bottom: top + (PILL * s).round() };
        let mut parts = Vec::new();
        let mut items: Vec<Item> = Vec::new();
        // (Everything is laid out in the bar, and kept from its own left edge.)
        let item = |name: &str, r: D2D_RECT_F, marks: Vec<Mark>| Item { name: name.into(), rect: r, marks, says: String::new(), turn: 0, off: 0.0 };
        let middle = |r: &D2D_RECT_F| (r.right - r.left) * 0.5;

        // From the left: the dock's mark, the app's name and the windows.
        let mut x = (SIDE * s).round();
        let mark = pill(x, (38.0 * s).round());
        parts.push((Part::Dock, mark));
        // (A picture that's gone or can't be read: the dock's own mark again.)
        let look = &self.shown.look;
        let side = (17.0 * s).round();
        let own = (look.icon == "picture").then(|| crate::barmark::picture(&look.picture, side as u32, ink(self.shown.ink))).flatten();
        let sign = match own {
            Some(picture) => Mark::Picture(picture, ((mark.right - mark.left - side) * 0.5).round(), side, 0.0),
            None if look.icon == "windows" => Mark::Panes,
            None => Mark::Dock,
        };
        items.push(item("dock", mark, vec![sign]));
        x = mark.right;
        let pad = (10.0 * s).round();
        for (part, text, weight) in [(Part::App, self.shown.app.as_str(), DWRITE_FONT_WEIGHT_BOLD), (Part::Windows, crate::lang::t("Window"), DWRITE_FONT_WEIGHT_MEDIUM)] {
            if part == Part::Windows && !self.shown.look.window_menu {
                continue;
            }
            let (layout, width) = line(text, weight, NAME_MOST)?;
            let r = pill(x, width.ceil() + 2.0 * pad);
            // (Another app's name fades over from the last one's.)
            let says = if part == Part::App { text.to_string() } else { String::new() };
            items.push(Item { says, ..item(if part == Part::App { "app" } else { "window" }, r, vec![Mark::Line(layout, pad + self.centring(&dwrite, text, weight, NAME_MOST, width.ceil()))]) });
            parts.push((part, r));
            x = r.right;
        }
        let left_end = x;

        // From the right: the clock, then the rest. What doesn't fit on a narrow display is left out.
        let x = Cell::new(w as f32 - (SIDE * s).round());
        let pad = (9.0 * s).round();
        let mut from_right = |part: Part, content: f32| -> Option<D2D_RECT_F> {
            let r = pill(x.get() - content.ceil() - 2.0 * pad, content.ceil() + 2.0 * pad);
            if r.left < left_end {
                return None;
            }
            debug_assert!(parts.iter().all(|(p, _)| *p != part), "two places for one part: the second couldn't be told apart");
            parts.push((part, r));
            x.set(r.left);
            Some(r)
        };
        let mark_w = (MARK * s).round();
        let (clock, width) = line(&self.shown.clock, DWRITE_FONT_WEIGHT_MEDIUM, 400.0)?;
        if let Some(r) = from_right(Part::Clock, width) {
            let shift = self.centring(&dwrite, &self.shown.clock, DWRITE_FONT_WEIGHT_MEDIUM, 400.0, r.right - r.left - 2.0 * pad);
            items.push(item("clock", r, vec![Mark::Line(clock, pad + shift)]));
        }
        if self.shown.notes > 0 {
            let says = self.shown.notes.min(99).to_string();
            let (text, width) = line(&says, DWRITE_FONT_WEIGHT_SEMI_BOLD, 40.0)?;
            let bell = mark_w * 0.9;
            if let Some(r) = from_right(Part::Bell, bell + 4.0 * s + width) {
                items.push(Item { says, ..item("bell", r, vec![Mark::Symbol(Symbol::Bell, pad, bell, MARK), Mark::Line(text, r.right - r.left - pad - width)]) });
            }
        }
        if let Some(r) = from_right(Part::Controls, mark_w) {
            items.push(item("controls", r, vec![Mark::Switches]));
        }
        if self.shown.look.search && let Some(r) = from_right(Part::Search, mark_w) {
            items.push(item("search", r, vec![Mark::Symbol(Symbol::Search, pad, mark_w, MARK)]));
        }
        if let Some((percent, plugged)) = self.shown.battery {
            let (text, width) = line(&format!("{percent}%"), DWRITE_FONT_WEIGHT_MEDIUM, 60.0)?;
            if let Some(r) = from_right(Part::Battery, mark_w + 5.0 * s + width) {
                let sign = if plugged { Symbol::Charging } else { Symbol::Battery };
                items.push(item("charge", r, vec![Mark::Symbol(sign, r.right - r.left - pad - mark_w, mark_w, MARK), Mark::Line(text, pad)]));
            }
        }
        if let Some(net) = self.shown.network && let Some(r) = from_right(Part::Network, mark_w) {
            items.push(item("network", r, vec![Mark::Symbol(net, pad, mark_w, MARK)]));
        }
        if let Some((letters, name)) = &self.shown.language {
            let side = (crate::language::BADGE.0 * s).round();
            let (text, width) = line(name, DWRITE_FONT_WEIGHT_MEDIUM, WIDGET_MOST)?;
            let gap = if name.is_empty() { 0.0 } else { (6.0 * s).round() };
            if let Some(r) = from_right(Part::Language, side + gap + width) {
                items.push(Item { says: format!("{letters} {name}"), ..item("language", r, vec![Mark::Badge(letters.clone(), pad, side), Mark::Line(text, pad + side + gap)]) });
            }
        }
        if self.shown.hidden && let Some(r) = from_right(Part::Hidden, (12.0 * s).round()) {
            items.push(item("hidden", r, vec![Mark::Symbol(Symbol::Down, 0.0, middle(&r) * 2.0, 13.0)]));
        }
        // What's dragged is drawn under the pointer, its place kept open.
        let held = self.held.clone().filter(|h| h.moving && h.stretch.is_none());
        let is_held = |part: Part| held.as_ref().is_some_and(|h| match part {
            Part::Tray(i) => self.shown.tray.get(i).is_some_and(|t| t.key == h.key && matches!(h.part, Part::Tray(_))),
            _ => part == h.part,
        });
        let follow = |part: Part, r: D2D_RECT_F| match &held {
            Some(h) if is_held(part) => { let left = h.x - h.grip - pad; D2D_RECT_F { left, right: left + r.right - r.left, ..r } }
            _ => r,
        };
        for (i, icon) in self.shown.tray.iter().enumerate().rev() {
            if let Some(image) = &icon.image && let Some(r) = from_right(Part::Tray(i), (16.0 * s).round()) {
                let r = follow(Part::Tray(i), r);
                items.push(item(&format!("tray {}", icon.key), r, vec![Mark::Picture(std::sync::Arc::new((**image).clone()), pad, (16.0 * s).round(), 0.0)]));
            }
        }
        // Too many large ones for the bar: the widest go down to medium until all fit.
        let mut widgets = Vec::new();
        for (id, b) in self.shown.widgets.iter().rev() {
            let size = self.shown.look.widget(id.key());
            widgets.push((id, b, size == "large", self.lay(&dwrite, b, size)?));
        }
        while widgets.iter().map(|w| w.3.1.ceil() + 2.0 * pad).sum::<f32>() > x.get() - left_end
            && let Some(widest) = widgets.iter_mut().filter(|w| w.2).max_by(|a, b| a.3.1.total_cmp(&b.3.1))
        {
            (widest.2, widest.3) = (false, self.lay(&dwrite, widest.1, "medium")?);
        }
        let (any, mut out) = (!widgets.is_empty(), Vec::new());
        self.whole = widgets.iter().filter(|(id, b, large, _)| (*large || b.more.is_empty()) && !CUT.with(|c| c.borrow().contains(id))).map(|w| *w.0).collect();
        for (id, _, _, (laid, total)) in widgets {
            let Some(r) = from_right(Part::Widget(*id), total) else {
                out.push(*id);
                continue;
            };
            let r = follow(Part::Widget(*id), r);
            // (Each part by itself, so it glides when a number beside it gets longer.)
            for (k, Laid { bit, x, wide, icon, between, text }) in laid.into_iter().enumerate() {
                let left = r.left + pad + x;
                let mut marks = Vec::new();
                match (bit.pic, bit.ring, bit.symbol) {
                    (Some(p), ..) => marks.push(Mark::Picture(p, 0.0, icon, 4.5 * s)),
                    (_, Some(full), _) => marks.push(Mark::Ring(full, 0.0, icon)),
                    (_, _, Some(symbol)) => marks.push(Mark::Symbol(symbol, 0.0, icon, MARK)),
                    _ => {}
                }
                marks.push(Mark::Line(text, icon + between));
                // (A song's name fades over to the next; numbers fade in, and just change from then on.)
                let says = if *id == WidgetId::Music || bit.text.is_empty() { bit.text } else { "a number".into() };
                items.push(Item { says, turn: turns(*id), ..item(&format!("{} {k}", id.key()), D2D_RECT_F { left, right: left + wide, ..r }, marks) });
            }
        }

        crate::widgets::left_out(self.hwnd.0 as isize, any.then_some(out));
        if let Some(h) = &held {
            self.held_at = h.x;
        }
        let now = self.standing();
        // Not the first time, or when the bar itself has changed size.
        let fresh = now.is_empty() || self.drawn_size != (w, h);
        let t = self.along();
        let mut all = set_out(&now, &items, |i| held.as_ref().is_some_and(|h| h.owns(i)));
        let width = |i: &Item| i.rect.right - i.rect.left;
        let shapes = self.shown.widgets.iter().filter_map(|&(id, _)| {
            let to = reach(items.iter().filter(|i| of_widget(&i.name, id)).map(|i| (i.rect.left, width(i))))?;
            let dragged = held.as_ref().is_some_and(|h| h.part == Part::Widget(id));
            // (From where its shape is just now, also halfway through the last change.)
            let from = self.shapes.iter().find(|s| s.0 == id).map(|s| between(s.1, t))
                .or_else(|| reach(now.iter().filter(|n| of_widget(&n.0.name, id)).map(|n| (n.1, width(&n.0)))))
                .filter(|_| !fresh && !dragged);
            if !fresh && !dragged {
                ride(&mut all, id);
            }
            Some((id, (from.unwrap_or(to), to)))
        }).collect();
        (self.items, self.shapes) = (all, shapes);
        self.parts = parts;
        self.changing = if fresh || self.items.iter().all(Moving::rests) && self.shapes.iter().all(|s| s.1.0 == s.1.1) { None } else { Some(std::time::Instant::now()) };
        if self.changing.is_some() {
            self.frames.start(self.hwnd, WM_APP_FRAME);
        } else {
            self.settle();
        }
        self.paint()
    }

    /// How far into a change it is (0-1).
    fn along(&self) -> f32 {
        let lasts = crate::motion::msf(340.0, crate::motion::Kind::Popup).max(1.0);
        self.changing.map_or(1.0, |since| (since.elapsed().as_secs_f32() * 1000.0 / lasts).min(1.0))
    }

    /// What's in the bar just now: where each is, and how much of it and of its words there is.
    fn standing(&self) -> Vec<(Item, f32, f32, f32)> {
        let t = self.along();
        let mut all: Vec<(Item, f32, f32, f32)> = Vec::new();
        for m in self.items.iter().filter(|m| !m.only_words) {
            let (left, whole, words) = m.at(t);
            if whole > 0.0 {
                all.push((Item { off: m.off(t), ..m.item.clone() }, left, whole, words));
            }
        }
        all
    }

    /// The change is over: only what's there now is left.
    fn settle(&mut self) {
        self.changing = None;
        self.items.retain(|m| m.whole.1 > 0.0 && !m.only_words);
        for m in &mut self.items {
            (m.left.0, m.whole, m.words) = (m.left.1, (1.0, 1.0), (1.0, 1.0));
            (m.slide, m.slides) = ((0.0, 0.0), Slides::No);
        }
    }

    /// A frame of a change.
    fn step(&mut self) {
        let (moved, changing, dragging) = (self.follow(), self.changing.is_some(), self.dragging());
        if self.along() >= 1.0 {
            self.settle();
            if !dragging {
                self.frames.stop();
            }
        }
        if dragging && !moved && !changing {
            return;
        }
        let _ = self.paint();
        if self.held.as_ref().is_some_and(|h| h.moving && h.stretch.is_some()) {
            self.light();
        }
    }

    /// From where to where widget `id`'s parts are, `t` of the way to their places, and how
    /// much of it there is.
    fn span(&self, id: WidgetId, t: f32) -> Option<(f32, f32, f32)> {
        self.items.iter().filter(|m| of_widget(&m.item.name, id)).filter_map(|m| {
            let (left, whole, _) = m.at(t);
            (whole > 0.0).then_some((left, left + m.item.rect.right - m.item.rect.left, whole))
        }).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2.max(b.2)))
    }

    fn paint(&mut self) -> Result<()> {
        let (s, (w, h)) = (self.s, self.size);
        let dwrite = self.gfx.dwrite();
        let t = self.along();
        if self.drawn_size != (w, h) {
            self.surface.Resize(SizeInt32 { Width: w, Height: h })?;
            self.drawn_size = (w, h);
        }
        // Where each widget's capsule of glass is, and how much of it there is.
        let lensed = crate::liquid::own_glass(self.hwnd, self.shown.capsules == Some(false) && !self.shown.matched);
        // (On a window's colours there's nothing behind for glass to bend: flat capsules.)
        let mut glass: Vec<(WidgetId, [f32; 4], f32)> = Vec::new();
        let moving = crate::cards::motion::now();
        let mut sky = None;
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96.0, 96.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            crate::gfx::crisp_text(&ctx, &dwrite);
            let result = (|| -> Result<()> {
                let [r, g, b, a] = ink(self.shown.ink);
                let ink = D2D1_COLOR_F { r, g, b, a };
                let brush = ctx.CreateSolidColorBrush(&ink, None)?;
                let any: ID2D1Brush = brush.cast()?;
                let round = |l: f32, t: f32, w: f32, h: f32, r: f32| D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }, radiusX: r, radiusY: r };
                let mid = h as f32 * 0.5;
                if let Some(coloured) = self.shown.capsules {
                    for (id, _) in &self.shown.widgets {
                        let Some((left, right, whole)) = self.span(*id, t) else { continue };
                        let (left, right) = self.shapes.iter().find(|s| s.0 == *id).map_or((left, right), |s| between(s.1, t));
                        let out = (CAPSULE_PAD * s).round();
                        let tall = (PILL * s).round();
                        let top = ((h as f32 - tall) * 0.5).round();
                        let pill = round(left - out, top, right - left + 2.0 * out, tall, tall * 0.5);
                        let (fill, rim) = capsule(*id, coloured, self.shown.ink);
                        if !coloured && lensed {
                            // (Under it, the rim that bends what's behind.)
                            glass.push((*id, [left - out, top, right - left + 2.0 * out, tall], whole));
                        }
                        brush.SetOpacity(whole);
                        brush.SetColor(&fill);
                        ctx.FillRoundedRectangle(&pill, &brush);
                        if *id == WidgetId::Weather && whole > 0.99
                            && let (Some(at), Some((code, day))) = (moving, self.shown.widgets.iter().find(|w| w.0 == *id).and_then(|w| sky_of(&w.1)))
                        {
                            let pen = crate::cards::Pen { ctx: &ctx, dwrite: &dwrite, s, dark: !self.shown.ink, accent: Default::default() };
                            let r = D2D_RECT_F { left: pill.rect.left / s, top: pill.rect.top / s, right: pill.rect.right / s, bottom: pill.rect.bottom / s };
                            let light = !coloured && self.shown.ink;
                            pen.rounded(r, pill.radiusX / s, || crate::cards::motion::weather(&pen, code, day, r, at, light))?;
                            sky = Some(code);
                        }
                        brush.SetColor(&rim);
                        ctx.DrawRoundedRectangle(&crate::gfx::ring(pill.rect, pill.radiusX, 1.0), &brush, 1.0, None);
                    }
                    brush.SetColor(&ink);
                }
                for m in &self.items {
                    let (left, whole, words) = m.at(t);
                    if whole <= 0.0 {
                        continue;
                    }
                    let width = m.item.rect.right - m.item.rect.left;
                    let own = self.shown.capsules == Some(true) && self.shown.widgets.iter().any(|w| of_widget(&m.item.name, w.0));
                    brush.SetColor(&if own { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } } else { ink });
                    // Coming or going it's smaller too, about its middle.
                    let k = 0.6 + 0.4 * whole;
                    let to = Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: off.x as f32 + left + width * 0.5 * (1.0 - k), M32: off.y as f32 + mid * (1.0 - k) };
                    ctx.SetTransform(&to);
                    // On its way in or out it stays inside the widget's own shape.
                    let clip = (m.slides != Slides::No).then(|| D2D_RECT_F { left: -8.0 * s, right: width + 60.0 * s, ..m.item.rect });
                    if let Some(clip) = &clip {
                        ctx.PushAxisAlignedClip(clip, D2D1_ANTIALIAS_MODE_ALIASED);
                    }
                    // While its widget changes size, nothing of it shows outside the widget's shape.
                    let shape = self.changing.and_then(|_| self.shapes.iter().find(|s| of_widget(&m.item.name, s.0) && s.1.0 != s.1.1)).map(|s| between(s.1, t));
                    if let Some((l, r)) = shape {
                        ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
                        let out = (CAPSULE_PAD * 0.5 * s).round();
                        ctx.PushAxisAlignedClip(&D2D_RECT_F { left: l - out, top: 0.0, right: r + out, bottom: h as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
                        ctx.SetTransform(&to);
                    }
                    let slid = Matrix3x2 { M32: to.M32 + m.off(t) * (m.item.rect.bottom - m.item.rect.top), ..to };
                    let drawn = (|| -> Result<()> { for mark in &m.item.marks {
                        let line = matches!(mark, Mark::Line(..) | Mark::Badge(..));
                        if m.only_words && !line && m.slides != Slides::Whole {
                            continue;
                        }
                        let slides = m.slides == Slides::Whole || line && m.slides == Slides::Words;
                        let there = whole * if line || slides { words } else { 1.0 };
                        ctx.SetTransform(if slides { &slid } else { &to });
                        brush.SetOpacity(there);
                        let spot = |x: f32, w: f32| D2D_RECT_F { left: x, right: x + w, ..m.item.rect };
                        match mark {
                            Mark::Line(layout, x) => ctx.say_layout(D2D_POINT_2F { x: *x, y: 0.0 }, layout, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP),
                            Mark::Symbol(symbol, x, w, size) => crate::symbols::draw(&ctx, *symbol, spot(*x, *w), size * s, &any)?,
                            Mark::Picture(pic, x, side, round) => {
                                let side = side.round();
                                let draw = || crate::menu::picture(&ctx, pic, *x, (mid - side * 0.5).round(), side, *round);
                                crate::gfx::faded(&ctx, there, draw)?;
                            }
                            Mark::Ring(full, x, w) => ring(&ctx, *full, &spot(*x, *w), s, &any)?,
                            Mark::Badge(letters, x, w) => crate::language::draw_badge(&ctx, &dwrite, letters, spot(*x, *w), s, D2D1_COLOR_F { a: ink.a * there, ..ink })?,
                            Mark::Dock => {
                                // A dock with three icons, the middle one grown.
                                let k = 17.0 * s / 24.0;
                                let (mx, my) = (width * 0.5 - 12.0 * k, mid - 12.5 * k);
                                for (l, t, w, h, r) in [(2.0, 15.5, 20.0, 4.6, 2.3), (3.4, 9.0, 4.8, 4.8, 1.5), (9.0, 5.0, 6.0, 8.8, 1.8), (15.8, 9.0, 4.8, 4.8, 1.5)] {
                                    ctx.FillRoundedRectangle(&round(mx + l * k, my + t * k, w * k, h * k, r * k), &brush);
                                }
                            }
                            Mark::Panes => {
                                // On whole pixels, so the gaps are sharp.
                                let (one, gap) = ((6.6 * s).round(), s.round().max(1.0));
                                let (l, t) = ((width * 0.5 - one - gap * 0.5).round(), (mid - one - gap * 0.5).round());
                                for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                                    ctx.FillRoundedRectangle(&round(l + x * (one + gap), t + y * (one + gap), one, one, 0.8 * s), &brush);
                                }
                            }
                            Mark::Switches => {
                                // One is off, an outline, the other on, filled.
                                let (w, h_, line) = (17.0 * s, 6.6 * s, 1.4 * s);
                                let l = (width - w) * 0.5;
                                let (off, on) = (mid - h_ - 1.1 * s, mid + 1.1 * s);
                                ctx.DrawRoundedRectangle(&round(l + line * 0.5, off + line * 0.5, w - line, h_ - line, (h_ - line) * 0.5), &brush, line, None);
                                let knob = |x: f32, t: f32, r: f32| D2D1_ELLIPSE { point: D2D_POINT_2F { x, y: t + h_ * 0.5 }, radiusX: r, radiusY: r };
                                ctx.FillEllipse(&knob(l + h_ * 0.5, off, h_ * 0.5), &brush);
                                ctx.DrawRoundedRectangle(&round(l + line * 0.5, on + line * 0.5, w - line, h_ - line, (h_ - line) * 0.5), &brush, line, None);
                                ctx.FillEllipse(&knob(l + w - h_ * 0.5, on, h_ * 0.5), &brush);
                            }
                        }
                    } Ok(()) })();
                    if clip.is_some() {
                        ctx.PopAxisAlignedClip();
                    }
                    if shape.is_some() {
                        ctx.PopAxisAlignedClip();
                    }
                    drawn?;
                }
                Ok(())
            })();
            ctx.SetTransform(&Matrix3x2::identity());
            drawing.end()?;
            result?;
        }
        unsafe {
            if let Some(code) = sky {
                SetTimer(self.hwnd, TIMER_SKY, crate::cards::motion::pace(code, SKY_MS), None);
            } else {
                let _ = KillTimer(self.hwnd, TIMER_SKY);
            }
        }
        self.dress_capsules(&glass)
    }

    /// The next picture of the weather's sky, while the bar can be seen there.
    fn sky(&mut self) {
        let mut r = RECT::default();
        let seen = unsafe { IsWindowVisible(self.hwnd).as_bool() && GetWindowRect(self.hwnd, &mut r).is_ok() && self.items.iter().filter(|m| of_widget(&m.item.name, WidgetId::Weather)).any(|m| {
            let (left, _, _) = m.at(1.0);
            let x = if crate::gfx::is_mirrored(self.hwnd) { r.right - 1 - left as i32 } else { r.left + left as i32 };
            WindowFromPoint(POINT { x, y: (r.top + r.bottom) / 2 }) == self.hwnd
        }) };
        if seen {
            let _ = self.paint();
        }
    }

    /// Puts bent glass under each of `glass`'s capsules (x, y, width, height), and takes away the
    /// ones that have gone.
    fn dress_capsules(&mut self, glass: &[(WidgetId, [f32; 4], f32)]) -> Result<()> {
        let under = self.under.Children()?;
        let bend = crate::lens::look(crate::material::Part::TopBar).bend;
        let key = |id, rect| capsule_key(id, rect, self.s, bend, self.shown.ink);
        self.capsules.retain(|(old, host, _)| {
            let stays = glass.iter().any(|&(id, rect, _)| key(id, rect) == *old);
            if !stays {
                let _ = under.Remove(host);
            }
            stays
        });
        let c = self.gfx.compositor.clone();
        let area = if glass.is_empty() || crate::access::opaque() { None } else { crate::liquid::area(&c, self.hwnd) };
        let Some(area) = area else {
            crate::liquid::leave(self.hwnd);
            self.capsules.clear();
            return under.RemoveAll();
        };
        area.set_light(self.shown.ink);
        for &(id, rect, whole) in glass {
            let key = key(id, rect);
            let host = match self.capsules.iter().find(|h| h.0 == key) {
                Some((_, host, _)) => host.clone(),
                None => {
                    let host = c.CreateContainerVisual()?;
                    let body = c.CreateSpriteVisual()?;
                    host.Children()?.InsertAtTop(&body)?;
                    under.InsertAtTop(&host)?;
                    let place = crate::slab::Place {
                        at: ["X", "Y"].map(|a| format!("q.Offset.{a} + {}", area.pad)),
                        scale: ["1", "1"],
                        with: Vec::new(),
                    };
                    let mask = |part| crate::rim::fading(&self.gfx, key.1, key.2, part)?.cast::<CompositionBrush>();
                    body.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                    let fading = Some((crate::rim::FADING, crate::slab::band(key.1, key.1, key.2)));
                    let edge = crate::bevel::fill(&c, &body, &host, &area.visual, &place, (key.1, (rect[2], rect[3]), key.2), bend, &mask, crate::bevel::Shape { fading, ..Default::default() })?;
                    crate::rim::sheen(&self.gfx, &host.Children()?, &body, (key.1, key.2, self.shown.ink, crate::config::Edge::Bottom), &|_| {})?.SetOpacity(crate::rim::FADING)?;
                    if !self.shown.ink {
                        // Turned down on dark glass, to sit with the bar's own shade.
                        let shade = c.CreateMaskBrush()?;
                        shade.SetSource(&c.CreateColorBrushWithColor(crate::gfx::color((0, 0, 0, 255)))?)?;
                        shade.SetMask(&mask(crate::slab::Part::All)?)?;
                        let over = c.CreateSpriteVisual()?;
                        over.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                        over.SetBrush(&shade)?;
                        over.SetOpacity(0.25)?;
                        host.Children()?.InsertAtTop(&over)?;
                    }
                    self.capsules.push((key, host.clone(), edge));
                    host
                }
            };
            host.SetOffset(v3(rect[0], rect[1], 0.0))?;
            host.SetSize(v2(rect[2], rect[3]))?;
            host.SetOpacity(whole)?;
        }
        Ok(())
    }
}

/// A capsule's widget, corners, scale and bend, whether its glass is light, and who bends it.
type Capsule = (WidgetId, f32, f32, f32, bool, bool);

/// Placement and width can change in place. The glass is made with its radius, scale
/// and bend.
fn capsule_key(id: WidgetId, rect: [f32; 4], s: f32, bend: f32, light: bool) -> Capsule {
    (id, rect[3] * 0.5, s, bend, light, crate::bevel::on())
}

#[test]
fn a_capsule_keeps_its_glass_only_at_the_same_radius_and_scale() {
    let key = |rect, s| capsule_key(WidgetId::Weather, rect, s, 40.0, false);
    let first = key([0.0, 0.0, 80.0, 24.0], 1.0);
    assert_eq!(first, key([5.0, 1.0, 90.0, 24.0], 1.0));
    assert_ne!(first, key([0.0, 0.0, 80.0, 24.0], 1.01));
    assert_ne!(first, key([0.0, 0.0, 80.0, 26.0], 1.0));
}

/// How strong the progressive blur is at `t` of the bar's height: whole at the top, gone at the bottom.
fn fading(t: f32) -> f32 {
    1.0 - t * t
}

/// A picture as opaque as the progressive blur is strong, stretched over the bar. (One smooth mask:
/// strips of blur leave lines where their edges fall between pixels.)
fn fade_mask(gfx: &Gfx) -> Result<CompositionSurfaceBrush> {
    const ROWS: f32 = 64.0;
    let surface = gfx.new_surface(ROWS, ROWS)?;
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
        ctx.SetDpi(96.0, 96.0);
        let (x, y) = (off.x as f32, off.y as f32);
        let result = (|| -> Result<()> {
            let stops: Vec<D2D1_GRADIENT_STOP> = (0..=16)
                .map(|i| i as f32 / 16.0)
                .map(|t| D2D1_GRADIENT_STOP { position: t, color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: fading(t) } })
                .collect();
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x, y }, endPoint: D2D_POINT_2F { x, y: y + ROWS } };
            let brush = ctx.CreateLinearGradientBrush(&line, None, &ctx.CreateGradientStopCollection(&stops, D2D1_COLOR_SPACE_SRGB, D2D1_COLOR_SPACE_SRGB, D2D1_BUFFER_PRECISION_8BPC_UNORM, D2D1_EXTEND_MODE_CLAMP, D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED)?)?;
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            ctx.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + ROWS, bottom: y + ROWS }, &brush);
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            Ok(())
        })();
        drawing.end()?;
        result?;
    }
    let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    Ok(brush)
}

/// Moves the one `is` picks out to place `at` among the others.
fn put<T>(list: &mut Vec<T>, is: impl Fn(&T) -> bool, at: usize) {
    if let Some(i) = list.iter().position(is) {
        let one = list.remove(i);
        list.insert(at.min(list.len()), one);
    }
}

/// A ring in the middle of `r`, `full` of it (0-1) solid and the rest faint.
fn ring(ctx: &ID2D1DeviceContext, full: f32, r: &D2D_RECT_F, s: f32, ink: &ID2D1Brush) -> Result<()> {
    let (x, y, radius, line) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5, 6.4 * s, 2.6 * s);
    unsafe {
        ink.SetOpacity(0.32);
        ctx.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius }, ink, line, None);
        ink.SetOpacity(1.0);
        if full >= 0.995 {
            ctx.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius }, ink, line, None);
        } else if full > 0.005 {
            let shape = ctx.GetFactory()?.CreatePathGeometry()?;
            let sink = shape.Open()?;
            let (sin, cos) = (full * std::f32::consts::TAU).sin_cos();
            sink.BeginFigure(D2D_POINT_2F { x, y: y - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + radius * sin, y: y - radius * cos },
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if full > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            ctx.DrawGeometry(&shape, ink, line, None);
        }
    }
    Ok(())
}

/// Whether the top of the wallpaper is so light that white letters would be hard to read.
fn light_on_top(p: &crate::mica::Picture) -> bool {
    light_at(p, [0.0, 0.0, 1.0, 1.0 / 24.0])
}

/// The bar's background: as chosen, or solid when nothing may show through ("Transparency
/// effects" off, or a contrast theme).
fn bar_style() -> String {
    if crate::access::opaque() { "solid".into() } else { BAR_CFG.with(|c| c.borrow().style.clone()) }
}

/// The least contrast small letters should have with what's behind them.
const READABLE: f32 = 4.5;
/// The most the shade may cover, so the wallpaper stays the wallpaper.
const MOST_SHADE: f32 = 0.4;

/// How strong (percent) a shade the bar's letters need over the top of this wallpaper: measured
/// against its hardest parts (the brightest under white letters, the darkest under dark ones).
fn shade_for(p: &crate::mica::Picture, dark_letters: bool) -> u8 {
    let rows = ((p.h as usize) / 24).max(1).min(p.h as usize);
    let mut greys: Vec<u8> = p.pixels.chunks_exact(4).take(rows * p.w as usize).map(|c| (0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32) as u8).collect();
    if greys.is_empty() {
        return 0;
    }
    greys.sort_unstable();
    let hardest = greys[(greys.len() - 1) * if dark_letters { 1 } else { 9 } / 10] as f32;
    // The grey the letters read on, from the contrast formula.
    let linear = if dark_letters { READABLE * 0.05 - 0.05 } else { 1.05 / READABLE - 0.05 };
    let wanted = 255.0 * (1.055 * linear.powf(1.0 / 2.4) - 0.055);
    let needed = if dark_letters { (wanted - hardest) / (255.0 - hardest).max(1.0) } else { (hardest - wanted) / hardest.max(1.0) };
    (needed.clamp(0.0, MOST_SHADE) * 100.0).round() as u8
}

/// The same for a part of it: left, top, right and bottom, as shares (0-1) of the display.
fn light_at(p: &crate::mica::Picture, [l, t, r, b]: [f32; 4]) -> bool {
    let (w, h) = (p.w as usize, p.h as usize);
    let span = |from: f32, to: f32, all: usize| {
        let a = ((from * all as f32) as usize).min(all.saturating_sub(1));
        a..((to * all as f32) as usize).clamp(a + 1, all.max(a + 1))
    };
    let (mut sum, mut n) = (0.0, 0.0f32);
    for y in span(t, b, h) {
        for x in span(l, r, w) {
            if let Some(c) = p.pixels.get((y * w + x) * 4..(y * w + x) * 4 + 3) {
                sum += 0.0722 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.2126 * c[2] as f32;
                n += 1.0;
            }
        }
    }
    sum / n.max(1.0) > 135.0
}

/// Words standing on the desktop itself at `r` (on screen) should be dark: the wallpaper is light
/// there, and no window is known to cover it.
pub fn dark_words(r: RECT) -> bool {
    BARS.with(|b| {
        let Ok(bars) = b.try_borrow() else { return false };
        let Some(b) = bars.iter().find(|b| r.left < b.monitor.right && r.right > b.monitor.left && r.top < b.monitor.bottom && r.bottom > b.monitor.top) else { return false };
        let (m, w, h) = (b.monitor, (b.monitor.right - b.monitor.left).max(1) as f32, (b.monitor.bottom - b.monitor.top).max(1) as f32);
        let part = [(r.left - m.left) as f32 / w, (r.top - m.top) as f32 / h, (r.right - m.left) as f32 / w, (r.bottom - m.top) as f32 / h].map(|v| v.clamp(0.0, 1.0));
        !b.covered && b.wallpaper.get().is_some_and(|p| light_at(p, part))
    })
}

/// "Wed 23 Dec", in Windows' own language and order.
pub fn short_date() -> String {
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetDateFormatEx(PCWSTR::null(), windows::Win32::Globalization::ENUM_DATE_FORMATS_FLAGS(0), None, w!("ddd d MMM"), Some(&mut buf), PCWSTR::null());
        if n > 1 {
            return String::from_utf16_lossy(&buf[..n as usize - 1]);
        }
        let n = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, None, PCWSTR::null(), Some(&mut buf), PCWSTR::null());
        String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
    }
}

/// The name of the app in front; the desktop belongs to File Explorer.
fn front_name() -> String {
    let front = FRONT.with(|f| f.get());
    if front.is_invalid() {
        return "File Explorer".into();
    }
    app_name(front)
}

fn app_name(w: HWND) -> String {
    if crate::apps::is_dock_settings(w) {
        return "Not Another Dock".into();
    }
    if let Some(name) = crate::app_on_dock(w).map(|a| a.0) {
        return name;
    }
    name_of(&crate::apps::window_exe(w), || title(w), crate::apps::friendly_name)
}

/// The name of the program at `exe`, or its window's title now for Store apps (they share one
/// program). A program's name is looked up once: the bar asks every second. A title can change
/// and Windows gives a closed window's handle to a new one, so neither is kept.
fn name_of(exe: &str, title: impl FnOnce() -> String, look_up: impl FnOnce(&str) -> String) -> String {
    thread_local! {
        static NAMES: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }
    if exe.is_empty() || exe.to_ascii_lowercase().ends_with("applicationframehost.exe") {
        return title();
    }
    if let Some(name) = NAMES.with(|n| n.borrow().iter().find(|(e, _)| e == exe).map(|(_, n)| n.clone())) {
        return name;
    }
    let name = look_up(exe);
    NAMES.with(|n| {
        let mut n = n.borrow_mut();
        n.truncate(15);
        n.insert(0, (exe.to_string(), name.clone()));
    });
    name
}

#[test]
fn what_is_dragged_counts_by_its_middle() {
    // A wide widget at 100 to 300, held near its left edge and moved along by 50.
    let held = Held { part: Part::Widget(WidgetId::Music), key: String::new(), from: POINT::default(), grip: 1.0, to_middle: 90.0, x: 110.0 + 50.0, moving: true, out: false, at: 0, stretch: None };
    assert_eq!(held.centre(), 250);
}

#[test]
fn what_is_dragged_lands_between_the_others() {
    let moved = |c: char, at: usize| {
        let mut l: Vec<char> = "abcd".chars().collect();
        put(&mut l, |x| *x == c, at);
        l.into_iter().collect::<String>()
    };
    assert_eq!(moved('a', 0), "abcd");
    assert_eq!(moved('a', 2), "bcad");
    assert_eq!(moved('d', 0), "dabc");
    assert_eq!(moved('b', 9), "acdb");
}

#[test]
fn a_store_apps_name_follows_its_title() {
    let store = r"C:\Windows\System32\ApplicationFrameHost.exe";
    let named = |exe: &str, title: &str| name_of(exe, || title.into(), |e| format!("name of {e}"));
    assert_eq!(named(store, "Calculator"), "Calculator");
    assert_eq!(named(store, "Photos"), "Photos");
    assert_eq!(named("a.exe", "One - A"), "name of a.exe");
    // Kept from the first time, and per program.
    assert_eq!(name_of("a.exe", String::new, |_| unreachable!()), "name of a.exe");
    assert_eq!(named("b.exe", "One - A"), "name of b.exe");
}

fn title(w: HWND) -> String {
    let mut buf = [0u16; 300];
    let n = unsafe { GetWindowTextW(w, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// `text` cut to about `most` letters.
fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most - 1).collect::<String>().trim_end().to_string() + "…"
}

const ABOUT: usize = 1;
const SETTINGS: usize = 2;
const AUTO_HIDE: usize = 3;
const RESTART_DOCK: usize = 4;
const QUIT_DOCK: usize = 5;
const NEW_WINDOW: usize = 6;
const PIN: usize = 7;
const UNPIN: usize = 8;
const CLOSE: usize = 9;
const CLOSE_ALL: usize = 10;
const MINIMIZE: usize = 11;
const ZOOM: usize = 12;
const WIFI: usize = 13;
const WIFI_PICK: usize = 14;
const NETWORK_SETTINGS: usize = 15;
const EMOJI: usize = 16;
const SCREEN_KEYBOARD: usize = 17;
const LANGUAGE_NAME: usize = 18;
const KEYBOARD_SETTINGS: usize = 19;
const POWER: usize = 100;
const WINDOW: usize = 1000;
pub const WIDGET_SETTINGS: usize = usize::MAX - 1;
const WIDGET_OFF: usize = usize::MAX - 2;
const WIDGET_TO_CENTER: usize = usize::MAX - 20;
const WIDGET_TO_DESKTOP: usize = usize::MAX - 21;
/// The three sizes of a widget.
const SIZE: usize = usize::MAX - 9;
const SIZES: [(&str, &str); 3] = [("small", crate::lang::nt!("Small")), ("medium", crate::lang::nt!("Medium")), ("large", crate::lang::nt!("Large"))];

/// A right-click on a widget: how much of it shows in the bar.
fn size_menu(id: WidgetId) -> Vec<Entry> {
    let now = BAR_CFG.with(|c| c.borrow().widget(id.key()).to_string());
    let mut e = vec![Entry::Header(crate::menu::title_case(id.title()))];
    e.extend(SIZES.iter().enumerate().map(|(i, (key, name))| Entry::tick(SIZE + i, crate::lang::t(name), *key == now)));
    e.push(Entry::Separator);
    if crate::widgets::center_kind(id).is_some() {
        e.push(Entry::item(WIDGET_TO_CENTER, crate::lang::t("Move to Notification Center"), None));
    }
    e.push(Entry::item(WIDGET_TO_DESKTOP, crate::lang::t("Move to Desktop"), None));
    e.push(Entry::item(WIDGET_OFF, crate::lang::t("Remove from the Bar"), None));
    e.push(Entry::item(WIDGET_SETTINGS, &crate::menu::title_case(&crate::lang::tf("{} settings…", &[&(id.title())])), None));
    e
}

/// What a widget knows, and what can be done with it.
fn widget_menu(id: WidgetId) -> Vec<Entry> {
    widget(id, |w| details(w)).unwrap_or_default()
}

/// The player's buttons as the widget's parts (see `Widget::click`).
pub fn play_part(id: usize) -> Option<usize> {
    [PREVIOUS, PLAY_PAUSE, NEXT].iter().position(|k| *k == id).map(|k| k + 1)
}

/// `widget_menu` of a widget, wherever it is.
pub fn details(w: &dyn crate::widgets::Widget) -> Vec<Entry> {
    let (id, (mut e, open)) = (w.id(), w.details());
    e.push(Entry::Separator);
    if let Some(open) = open {
        e.push(Entry::item(OPEN, &crate::menu::title_case(open), None));
    }
    e.push(Entry::item(WIDGET_SETTINGS, &crate::menu::title_case(&crate::lang::tf("{} settings…", &[&(id.title())])), None));
    e
}

/// What's been downloaded and uploaded while the network's panel is open.
#[derive(Default)]
struct Traffic {
    last: Option<(u64, u64, std::time::Instant)>,
    /// Now, in bytes a second: down, up.
    now: (f64, f64),
    down: Vec<f64>,
}

impl Traffic {
    /// Reads the counters again (at most about twice a second: other things ask too).
    fn read(&mut self) {
        let Some((down, up)) = crate::widgets::resources::network_bytes() else { return };
        if let Some((d, u, at)) = self.last {
            let gone = at.elapsed().as_secs_f64();
            if gone < 0.4 {
                return;
            }
            self.now = (down.saturating_sub(d) as f64 / gone, up.saturating_sub(u) as f64 / gone);
            self.down.push(self.now.0);
            if self.down.len() > 60 {
                self.down.remove(0);
            }
        }
        self.last = Some((down, up, std::time::Instant::now()));
    }
}

/// "1 Gbps", "866 Mbps".
fn link_words(bits: u64) -> String {
    let mbps = bits as f64 / 1e6;
    if mbps < 1000.0 {
        return format!("{mbps:.0} Mbps");
    }
    let gbps = format!("{:.1}", mbps / 1000.0);
    format!("{} Gbps", gbps.strip_suffix(".0").unwrap_or(&gbps))
}

/// The network's panel: how you're online, how busy it is, Wi-Fi if the PC has it.
fn network_menu(traffic: &mut Traffic) -> Vec<Entry> {
    use crate::cards::Card;
    use crate::status::Net;
    use crate::widgets::resources::speed;
    let net = crate::status::read().net;
    let (wifi, name) = crate::quick::network_state();
    let title = match net {
        Net::Wifi if !name.is_empty() => name,
        Net::Wifi => "Wi-Fi".into(),
        Net::Wired => crate::lang::t("Ethernet cable").into(),
        Net::Offline => crate::lang::t("No internet").into(),
    };
    let detail = match (net, crate::status::link_speed()) {
        (Net::Offline, _) => crate::lang::t("Not connected to a network").into(),
        (_, Some(bits)) => crate::lang::tf("Connected  \u{B7}  {}", &[&(link_words(bits))]),
        _ => crate::lang::t("Connected").into(),
    };
    let symbol = match net {
        Net::Wifi => Symbol::Wifi,
        Net::Wired => Symbol::Wired,
        Net::Offline => Symbol::WifiOff,
    };
    let mut e = vec![Entry::Card { id: None, card: Card::Link { symbol, title, detail, on: net != Net::Offline } }];
    if net != Net::Offline {
        traffic.read();
        // (Never so tall that a trickle looks like a flood.)
        let most = traffic.down.iter().copied().fold(0.0, f64::max);
        let top = (most * 1.25).max(100_000.0);
        e.push(Entry::Card {
            id: None,
            card: Card::Graph {
                symbol: Symbol::Download,
                title: crate::lang::t("Download").into(),
                value: speed(traffic.now.0),
                detail: crate::lang::tf("Upload {}", &[&(speed(traffic.now.1))]),
                room: "999 KB/s",
                // (In MB a second, so the scale can glide.)
                points: traffic.down.iter().map(|v| (v / 1e6) as f32).collect(),
                top: (top / 1e6) as f32,
                shown: (top / 1e6) as f32,
                color: crate::cards::green(crate::settings::panel_dark()),
            },
        });
    }
    e.push(Entry::Separator);
    if let Some(on) = wifi {
        e.push(Entry::switch(WIFI, "Wi-Fi", on));
        if on {
            e.push(Entry::item(WIFI_PICK, crate::lang::t("Choose a Wi-Fi network…"), None));
        }
    }
    e.push(Entry::item(NETWORK_SETTINGS, crate::lang::t("Network settings…"), None));
    e
}

/// The keyboard languages, and what else there is to type with.
fn language_menu(keyboards: &crate::language::Keyboards) -> Vec<Entry> {
    use crate::menu::Lead;
    let named = BAR_CFG.with(|c| c.borrow().language_name);
    let mut e: Vec<Entry> = keyboards.all.iter().enumerate().map(|(i, k)| Entry::Source { id: WINDOW + i, lead: Lead::Badge(k.badge.clone()), title: k.name.clone(), detail: String::new(), on: i == keyboards.at }).collect();
    let extra = |id, symbol, title: &str| Entry::Source { id, lead: Lead::Symbol(symbol), title: title.into(), detail: String::new(), on: false };
    e.extend([
        Entry::Separator,
        extra(EMOJI, Symbol::Smiley, crate::lang::t("Show Emoji & Symbols")),
        extra(SCREEN_KEYBOARD, Symbol::Keyboard, crate::lang::t("Show On-Screen Keyboard")),
        Entry::Separator,
        Entry::item(LANGUAGE_NAME, if named { crate::lang::t("Hide language name") } else { crate::lang::t("Show language name") }, None),
        Entry::Separator,
        Entry::item(KEYBOARD_SETTINGS, crate::lang::t("Keyboard settings…"), None),
    ]);
    e
}

fn dock_menu() -> Vec<Entry> {
    let mut e = vec![
        Entry::item(ABOUT, crate::lang::t("About Not Another Dock"), None),
        Entry::Separator,
        Entry::item(SETTINGS, crate::lang::t("Dock settings…"), None),
        Entry::Separator,
        Entry::switch(AUTO_HIDE, crate::lang::t("Hide the dock automatically"), Config::load().0.behavior.auto_hide),
        Entry::Separator,
    ];
    for a in Action::ALL {
        // The ones that ask first say so with the dots.
        let text = match a {
            Action::Restart => crate::lang::t("Restart PC…").to_string(),
            _ => format!("{}{}", a.label(), if a.question().is_some() { "…" } else { "" }),
        };
        e.push(Entry::item(POWER + a.id(), &text, None));
    }
    e.push(Entry::Separator);
    e.push(Entry::item(RESTART_DOCK, crate::lang::t("Restart Not Another Dock"), None));
    e.push(Entry::item(QUIT_DOCK, crate::lang::t("Quit Not Another Dock"), None));
    e
}

fn app_menu(front: HWND) -> Vec<Entry> {
    if front.is_invalid() {
        return vec![Entry::item(NEW_WINDOW, crate::lang::t("New window"), None)];
    }
    let name = app_name(front);
    if crate::apps::is_dock_settings(front) {
        return vec![Entry::item(ABOUT, crate::lang::t("About Not Another Dock"), None), Entry::Separator, Entry::item(CLOSE, crate::lang::t("Close window"), None)];
    }
    let mut e = vec![Entry::item(NEW_WINDOW, crate::lang::t("New window"), None)];
    let open = match crate::app_on_dock(front) {
        Some((_, pinned, windows)) => {
            e.push(if pinned { Entry::item(UNPIN, crate::lang::t("Remove from the dock"), None) } else { Entry::item(PIN, crate::lang::t("Keep in the dock"), None) });
            windows.len()
        }
        None => 1,
    };
    e.push(Entry::Separator);
    e.push(Entry::item(CLOSE, crate::lang::t("Close window"), None));
    if open > 1 {
        e.push(Entry::item(CLOSE_ALL, &crate::lang::tf("Close all {open} {} windows", &[&(open), &(shorten(&name, 24))]), None));
    }
    e
}

fn windows_menu(front: HWND) -> (Vec<Entry>, Vec<HWND>) {
    let any = !front.is_invalid();
    let zoomed = any && unsafe { IsZoomed(front) }.as_bool();
    let style = if any { unsafe { GetWindowLongPtrW(front, GWL_STYLE) as u32 } } else { 0 };
    let mut e = vec![
        Entry::item(MINIMIZE, crate::lang::t("Minimize"), None).enabled(style & WS_MINIMIZEBOX.0 != 0),
        Entry::item(ZOOM, if zoomed { crate::lang::t("Restore Size") } else { crate::lang::t("Maximize") }, None).enabled(style & WS_MAXIMIZEBOX.0 != 0),
    ];
    let mut list = crate::apps::open_windows();
    list.truncate(14);
    let open = list.len();
    // The minimized ones after them, to bring them back.
    list.extend(crate::apps::minimized_windows().into_iter().take(10));
    for (i, w) in list.iter().enumerate() {
        if i == 0 || i == open {
            e.push(Entry::Separator);
        }
        e.push(Entry::tick(WINDOW + i, &shorten(&title(*w), 48), *w == front));
    }
    (e, list)
}

/// The bar's own menu items as titles, like the rest of what it shows. (Not the names of your open
/// windows.)
fn titled(part: Part, entries: Vec<Entry>) -> Vec<Entry> {
    crate::menu::titled(entries, |_| part != Part::Windows)
}

/// What `picked` asks of the PC. Only the dock's own menu has these: the panels of widgets number
/// their rows as they like.
fn power_action(part: Part, picked: usize) -> Option<Action> {
    if part != Part::Dock || picked >= WINDOW {
        return None;
    }
    picked.checked_sub(POWER).and_then(Action::from_id)
}

#[test]
fn only_the_docks_menu_turns_the_pc_off() {
    for a in Action::ALL {
        let id = POWER + a.id();
        assert!(power_action(Part::Dock, id) == Some(a));
        for part in WidgetId::ALL.iter().map(|w| Part::Widget(*w)).chain([Part::App, Part::Windows, Part::Network, Part::Language]) {
            assert!(power_action(part, id).is_none());
        }
    }
    assert!([ABOUT, POWER, WINDOW + 1, WIDGET_OFF].iter().all(|id| power_action(Part::Dock, *id).is_none()));
}

/// Shows `part`'s menu and does what's picked. Waits meanwhile, so nothing here may be borrowed.
fn run_menu(hwnd: HWND, part: Part, second: bool) {
    if crate::menu::is_running() {
        // One is still up: this comes back round once it has let go.
        crate::menu::hand_over();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(second as isize));
        }
        return;
    }
    let Some((engine, anchor)) = with(hwnd, |b| {
        b.open = Some(part);
        b.light();
        b.rect_of(part).map(|r| (b.gfx.engine(), r))
    })
    .flatten() else {
        crate::menu::let_go();
        with(hwnd, |b| {
            b.open = None;
            b.light();
        });
        return;
    };
    let front = FRONT.with(|f| f.get());
    // (Each panel opens with nothing clicked.)
    crate::cards::pick_weather(0);
    let mut traffic = Traffic::default();
    let keyboards = if part == Part::Language { crate::language::read() } else { None };
    let (entries, list) = match part {
        Part::Network => {
            crate::quick::read_network_for(hwnd, TIMER_TICK);
            (network_menu(&mut traffic), vec![])
        }
        Part::Language => (keyboards.as_ref().map(language_menu).unwrap_or_default(), vec![]),
        Part::Dock => (dock_menu(), vec![]),
        Part::App => (app_menu(front), vec![]),
        Part::Widget(id) if second => (size_menu(id), vec![]),
        Part::Widget(id) => (widget_menu(id), vec![]),
        _ => windows_menu(front),
    };
    // A widget's panel hangs centred under it, a menu from its title's left edge.
    let place = match part {
        Part::Widget(_) | Part::Network => Place::Below { centre_x: (anchor.left + anchor.right) / 2, top: anchor.bottom + (anchor.bottom - anchor.top) / 3 },
        Part::Language => Place::Dropdown { anchor, min_w: 180.0 },
        _ => Place::Dropdown { anchor, min_w: 210.0 },
    };
    let mut resized = None;
    // It belongs to its button in the bar (which is how the next one knows to glide on from it).
    crate::menu::grow_from(anchor);
    let mut answer = |ev: Event| match ev {
        Event::Toggled(AUTO_HIDE) => {
            crate::toggle_auto_hide();
            Reply::Keep(dock_menu())
        }
        Event::Toggled(k) if part == Part::Widget(WidgetId::Music) && let Some(zone) = play_part(k) => {
            widget(WidgetId::Music, |w| w.click(zone));
            Reply::Keep(widget_menu(WidgetId::Music))
        }
        // The song moves on and the numbers change while their menu is open.
        // (Ticks: the panel stays while the widget changes size beside it.)
        Event::Toggled(k) if second && let Part::Widget(id) = part && let Some((size, _)) = k.checked_sub(SIZE).and_then(|i| SIZES.get(i)) => {
            BAR_CFG.with(|c| c.borrow_mut().widgets.insert(id.key().into(), (*size).into()));
            with(hwnd, Bar::refresh);
            resized = Some(*size);
            Reply::Keep(size_menu(id))
        }
        Event::Toggled(k) if part == Part::Widget(WidgetId::Weather) && (crate::cards::win::PICK..crate::cards::win::PICK + crate::cards::win::PICKS).contains(&k) => {
            crate::cards::pick_weather(k - crate::cards::win::PICK);
            Reply::Keep(widget_menu(WidgetId::Weather))
        }
        Event::Toggled(WIFI) if part == Part::Network => {
            crate::quick::set_wifi(!crate::quick::network_state().0.unwrap_or(false));
            Reply::Keep(network_menu(&mut traffic))
        }
        Event::Timer(TIMER_TICK) if part == Part::Network => {
            tick(hwnd);
            Reply::Keep(network_menu(&mut traffic))
        }
        Event::Timer(TIMER_TICK) if let Part::Widget(id) = part => {
            tick(hwnd);
            Reply::Keep(if second { size_menu(id) } else { widget_menu(id) })
        }
        _ => Reply::Pass,
    };
    let picked = crate::menu::run_with(&engine, hwnd, titled(part, entries), place, &mut |ev| match answer(ev) {
        Reply::Keep(e) => Reply::Keep(titled(part, e)),
        other => other,
    });
    if let Some(a) = picked.and_then(|k| power_action(part, k)) {
        // The ones that close your apps ask once more, and only a fresh click answers.
        let sure = a.question().is_none_or(|q| {
            crate::menu::careful();
            crate::menu::grow_from(anchor);
            let ask = titled(part, vec![Entry::Header(q.into()), Entry::item(1, a.label(), None), Entry::item(2, crate::lang::t("Cancel"), None)]);
            crate::menu::run_with(&engine, hwnd, ask, place, &mut |_| Reply::Pass) == Some(1)
        });
        if sure {
            a.run();
        }
    }
    // (Handed over, the next one lights its own part in a moment.)
    if !crate::menu::handed_over() {
        with(hwnd, |b| {
            b.open = None;
            b.light();
        });
    }
    if let Part::Widget(id) = part {
        if let Some(size) = resized {
            crate::edit_config(|c| {
                c.top_bar.widgets.insert(id.key().into(), size.into());
            });
        }
        match picked {
            Some(WIDGET_OFF) => crate::edit_config(|c| crate::widgets::set_enabled(c, id, false)),
            Some(WIDGET_TO_CENTER) => crate::edit_config(|c| crate::widgets::move_widget(c, id, true)),
            Some(WIDGET_TO_DESKTOP) => crate::calendar::desktop::send(id),
            Some(OPEN) => {
                widget(id, |w| w.click(0));
            }
            Some(WIDGET_SETTINGS) => crate::settings::open_widget(&engine, id),
            Some(k) => {
                widget(id, |w| w.picked(k));
            }
            None => {}
        }
        return;
    }
    if let Some(keyboards) = keyboards {
        match picked {
            Some(EMOJI) => crate::language::emoji(),
            Some(SCREEN_KEYBOARD) => crate::language::on_screen_keyboard(),
            Some(LANGUAGE_NAME) => {
                let named = BAR_CFG.with(|c| {
                    let mut c = c.borrow_mut();
                    c.language_name = !c.language_name;
                    c.language_name
                });
                each(Bar::refresh);
                crate::edit_config(|c| c.top_bar.language_name = named);
            }
            Some(KEYBOARD_SETTINGS) => crate::language::open_settings(),
            Some(k) => crate::language::switch(&keyboards.all, k - WINDOW),
            None => {}
        }
        return;
    }
    match picked {
        Some(ABOUT) => crate::settings::open_on(&engine, crate::settings::ABOUT_PAGE, None),
        Some(SETTINGS) => crate::settings::open(&engine),
        Some(RESTART_DOCK) => unsafe {
            crate::RESTART.store(true, std::sync::atomic::Ordering::Relaxed);
            PostQuitMessage(0)
        },
        Some(WIFI_PICK) => crate::tiles::open_page("ms-availablenetworks:"),
        Some(NETWORK_SETTINGS) => crate::tiles::open_page("ms-settings:network-status"),
        Some(QUIT_DOCK) => unsafe { PostQuitMessage(0) },
        Some(NEW_WINDOW) if front.is_invalid() => crate::apps::launch("explorer.exe", ""),
        Some(NEW_WINDOW) => {
            if !crate::open_on_dock(front) {
                crate::apps::launch(&crate::apps::window_exe(front), "");
            }
        }
        Some(k @ (PIN | UNPIN)) => crate::keep_on_dock(front, k == PIN),
        Some(CLOSE) => crate::apps::close(front),
        Some(CLOSE_ALL) => {
            if let Some((_, _, windows)) = crate::app_on_dock(front) {
                windows.into_iter().for_each(crate::apps::close);
            }
        }
        Some(MINIMIZE) => crate::apps::minimize(&engine, front),
        Some(ZOOM) => unsafe {
            let what = if IsZoomed(front).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
            let _ = PostMessageW(front, WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
            crate::apps::activate(front);
        },
        Some(k) if k >= WINDOW => {
            if let Some(w) = list.get(k - WINDOW) {
                crate::apps::bring_back(&engine, *w);
            }
        }
        _ => {}
    }
}

fn press(hwnd: HWND, part: Part) {
    let Some((zone, r)) = with(hwnd, |b| b.rect_of(part).map(|z| (z, PILL * b.s * 0.5))).flatten() else { return };
    let Some(engine) = with(hwnd, |b| b.gfx.engine()) else { return };
    match part {
        // Not set up yet (no city chosen): straight to where that's done.
        Part::Widget(id) if BRIEFS.with(|b| b.borrow().iter().any(|(w, b)| *w == id && b.setup)) => crate::settings::open_widget(&engine, id),
        Part::Dock | Part::App | Part::Windows | Part::Network | Part::Language | Part::Widget(_) => {
            let same = with(hwnd, |b| b.open == Some(part)).unwrap_or(false);
            if same && crate::menu::is_open() {
                crate::menu::dismiss();
            } else if !crate::menu::just_closed_by_press_in(zone) {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(0));
                }
            }
        }
        Part::Search => crate::search::toggle(),
        Part::Controls | Part::Battery => {
            crate::quick::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::quick::is_open());
        }
        Part::Clock | Part::Bell => {
            crate::calendar::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::calendar::is_open());
        }
        Part::Hidden => {
            crate::overflow::toggle(&engine, zone, zone.bottom, zone, r);
            lit_while(hwnd, part, crate::overflow::is_open());
        }
        Part::Tray(_) => tray_click(hwnd, part, crate::tray::Click::Left),
    }
}

/// Passes a click on a tray icon to its app.
fn tray_click(hwnd: HWND, part: Part, click: crate::tray::Click) {
    let Part::Tray(i) = part else { return };
    let Some((key, zone, engine)) = with(hwnd, |b| Some((b.shown.tray.get(i)?.key.clone(), b.rect_of(part)?, b.gfx.engine()))).flatten() else { return };
    let at = POINT { x: (zone.left + zone.right) / 2, y: (zone.top + zone.bottom) / 2 };
    if click == crate::tray::Click::Right {
        crate::tray::from_button(&key, zone);
        crate::traymenu::right_click(&engine, hwnd, &key, at, at.x, zone.bottom, true);
    } else {
        crate::tray::from_button(&key, zone);
        crate::tray::click(&key, click, at);
    }
}

/// The wheel over a widget goes to its next item, elsewhere on the right it's the volume.
fn wheel(hwnd: HWND, part: Part, delta: i32) {
    match part {
        Part::Widget(id) => {
            let sum = WHEEL.with(|w| {
                // (The other way: from nothing again.)
                let sum = if w.get().signum() == -delta.signum() { delta } else { w.get() + delta };
                w.set(sum % 120);
                sum / 120
            });
            // (With everything on show, the wheel does nothing. Music switches players.)
            let there = id != WidgetId::Music && with(hwnd, |b| b.whole.contains(&id)).unwrap_or(false);
            if sum != 0 && !there && turn(id, -sum.signum()) {
                widgets_changed();
                // Kept for the next start. (Any number of items up to 16 divides this.)
                if id != WidgetId::Music {
                    let kept = turns(id).rem_euclid(720_720) as usize;
                    crate::edit_config(|c| { c.widgets.widget_first.insert(bar_key(id), kept); });
                }
            }
        }
        Part::Controls | Part::Battery | Part::Network => {
            crate::status::change_volume(delta as f32 / 120.0 * 0.02);
            with(hwnd, Bar::refresh);
        }
        _ => {}
    }
}

/// Once a second, just after the clock moves on.
fn tick(hwnd: HWND) {
    unsafe { SetTimer(hwnd, TIMER_TICK, crate::dock::next_second(), None) };
    freshen();
    move_on();
    look();
}

/// Stocks that don't all fit move on by themselves, as the dock's do (see `stocks_scroll`):
/// every 5 s, and not while the mouse is on them.
fn move_on() {
    thread_local! {
        static SINCE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    }
    let id = WidgetId::Stocks;
    let wanted = WIDGET_CFG.with(|c| c.borrow().stocks_scroll) && !crate::motion::reduced() && CUT.with(|c| c.borrow().contains(&id));
    let pointed = BARS.with(|b| b.try_borrow().is_ok_and(|bars| bars.iter().any(|b| b.hover == Some(Part::Widget(id)))));
    let due = SINCE.get().is_some_and(|t| t.elapsed().as_secs_f32() >= 4.9);
    if !wanted || pointed || due || SINCE.get().is_none() {
        SINCE.set(Some(std::time::Instant::now()));
    }
    if wanted && !pointed && due && turn(id, 1) {
        widgets_changed();
    }
}

/// A held tray icon or widget was let go: a click if it wasn't moved, otherwise it stays where it is.
fn let_go(hwnd: HWND, held: Held) {
    if !held.moving {
        press(hwnd, held.part);
        return;
    }
    if let (Part::Widget(id), Some(stretch)) = (held.part, &held.stretch) {
        if stretch.now != stretch.was {
            let size = SIZES[stretch.now].0;
            BAR_CFG.with(|c| c.borrow_mut().widgets.insert(id.key().into(), size.into()));
            crate::edit_config(|c| {
                c.top_bar.widgets.insert(id.key().into(), size.into());
            });
        }
        with(hwnd, |b| {
            b.refresh();
            b.light();
        });
        return;
    }
    // A widget let go well below the bar goes where it's let go.
    if let Part::Widget(id) = held.part && with(hwnd, |b| b.pulled_off()).unwrap_or(false) {
        crate::calendar::desktop::drop_widget(id);
        with(hwnd, |b| {
            b.refresh();
            b.light();
        });
        return;
    }
    match held.part {
        Part::Widget(_) => {
            let shown: Vec<WidgetId> = with(hwnd, |b| b.shown.widgets.iter().map(|w| w.0).collect()).unwrap_or_default();
            // At once, before the settings are read again.
            WIDGETS.with(|w| {
                if let Ok(mut w) = w.try_borrow_mut() {
                    w.sort_by_key(|w| shown.iter().position(|s| *s == w.id()).unwrap_or(usize::MAX));
                }
            });
            freshen();
            crate::edit_config(|c| {
                let mut order = crate::widgets::order(c);
                // (Those with nothing to show just now come last.)
                order.sort_by_key(|(_, id)| shown.iter().position(|s| s == id).unwrap_or(usize::MAX));
                c.widgets.widget_order = crate::widgets::merge_order(&c.widgets.widget_order, &order);
            });
        }
        _ if held.out => crate::tray::set_promoted(&held.key, false),
        _ => {
            let m = with(hwnd, |b| b.monitor).unwrap_or_default();
            crate::tray::move_to(&held.key, crate::gfx::screen_x(hwnd, &m, held.centre()), false);
        }
    }
    with(hwnd, |b| {
        b.refresh();
        b.light();
    });
}

fn lit_while(hwnd: HWND, part: Part, open: bool) {
    with(hwnd, |b| {
        b.open = open.then_some(part);
        b.light();
    });
}

fn hovered(hwnd: HWND, part: Option<Part>) {
    let mut entered = None;
    let switch = with(hwnd, |b| {
        if b.hover == part {
            return false;
        }
        b.hover = part;
        b.down = false;
        entered = part;
        // With a menu open, pointing at another title opens that one.
        let other = part.is_some_and(|p| p.has_menu() && b.open.is_some_and(|o| o.has_menu() && o != p));
        b.light();
        other
    })
    .unwrap_or(false);
    if let Some(part @ Part::Tray(_)) = entered {
        tray_click(hwnd, part, crate::tray::Click::Hover);
    }
    if switch && crate::menu::is_open() && let Some(p) = part {
        crate::menu::hand_over();
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(p.code()), LPARAM(0));
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp) {
        return done;
    }
    let at = || with(hwnd, |b| b.part_at((lp.0 & 0xFFFF) as u16 as i16 as f32)).flatten();
    match msg {
        WM_MOUSEMOVE => {
            if with(hwnd, |b| !std::mem::replace(&mut b.tracking, true)).unwrap_or(false) {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
            }
            if let Some(monitor) = with(hwnd, |b| b.monitor) {
                crate::liquid::expect(monitor);
            }
            if !with(hwnd, Bar::drag).unwrap_or(false) {
                hovered(hwnd, at());
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with(hwnd, |b| {
                b.tracking = false;
                b.pushed(false);
            });
            hovered(hwnd, None);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some(part) = at() {
                with(hwnd, |b| b.pushed(true));
                if !with(hwnd, |b| b.hold(part)).unwrap_or(false) {
                    press(hwnd, part);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            with(hwnd, |b| b.pushed(false));
            if let Some(held) = with(hwnd, |b| b.held.take()).flatten() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let_go(hwnd, held);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with(hwnd, |b| {
                b.pushed(false);
                if b.held.take().is_some_and(|h| h.moving) {
                    crate::calendar::desktop::uncarry();
                    b.refresh();
                }
            });
            LRESULT(0)
        }
        WM_APP_FRAME => {
            with(hwnd, |b| {
                if b.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                    b.step();
                }
            });
            LRESULT(0)
        }
        WM_APP_MENU => {
            if let Some(part) = Part::from_code(wp.0) {
                run_menu(hwnd, part, lp.0 != 0);
            }
            LRESULT(0)
        }
        // On a widget's left edge the pointer says that it can be resized.
        WM_SETCURSOR
            if with(hwnd, |b| {
                let mut at = POINT::default();
                let _ = unsafe { GetCursorPos(&mut at) };
                match &b.held {
                    Some(h) => h.stretch.is_some(),
                    None => b.edge_at(crate::gfx::local_x(b.hwnd, &b.monitor, at.x) as f32),
                }
            })
            .unwrap_or(false) =>
        {
            unsafe {
                if let Ok(c) = LoadCursorW(None, IDC_SIZEWE) {
                    SetCursor(c);
                }
            }
            LRESULT(1)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP => {
            match at() {
                Some(part @ Part::Tray(_)) => tray_click(hwnd, part, crate::tray::Click::Right),
                Some(part @ Part::Widget(_)) => unsafe {
                    let _ = PostMessageW(hwnd, WM_APP_MENU, WPARAM(part.code()), LPARAM(1));
                },
                Some(part) if part.has_menu() => press(hwnd, part),
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            // (The wheel's place is on the screen, not in the window.)
            let x = (lp.0 & 0xFFFF) as u16 as i16 as i32;
            if let Some(part) = with(hwnd, |b| b.part_at(crate::gfx::local_x(hwnd, &b.monitor, x) as f32)).flatten() {
                wheel(hwnd, part, ((wp.0 >> 16) & 0xFFFF) as u16 as i16 as i32);
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_GONE => {
            let bar = LEAVING.with(|l| { let mut l = l.borrow_mut(); let i = l.iter().position(|b| b.hwnd == hwnd)?; Some(l.remove(i)) });
            if let Some(mut bar) = bar {
                bar.close();
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_MATCH => {
            unsafe {
                let _ = KillTimer(hwnd, TIMER_MATCH);
            }
            with(hwnd, |b| {
                b.settling = false;
                b.read();
            });
            LRESULT(0)
        }
        WM_APP_MATCH => {
            with(hwnd, |b| b.read_back());
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_SKY => {
            with(hwnd, |b| b.sky());
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_TICK => {
            tick(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[test]
fn a_shade_only_where_the_letters_are_hard_to_read() {
    let of = |v: u8| crate::mica::Picture { pixels: [v, v, v, 255].repeat(160 * 90), w: 160, h: 90 };
    assert_eq!(shade_for(&of(40), false), 0);
    assert_eq!(shade_for(&of(230), true), 0);
    // A beige wallpaper: white letters need some help, not much more than a quarter.
    assert!((25..=32).contains(&shade_for(&of(167), false)), "{}", shade_for(&of(167), false));
    assert_eq!(shade_for(&of(255), false), 40);
}

#[test]
fn letters_are_dark_only_on_a_light_wallpaper() {
    let of = |top: u8, rest: u8| {
        let (w, h) = (160usize, 90usize);
        let pixels = (0..w * h).flat_map(|i| { let v = if i < w * 6 { top } else { rest }; [v, v, v, 255] }).collect();
        crate::mica::Picture { pixels, w: w as u32, h: h as u32 }
    };
    assert!(light_on_top(&of(230, 20)));
    assert!(!light_on_top(&of(40, 250)));
    // Further down it's what's there that counts.
    assert!(light_at(&of(40, 250), [0.5, 0.5, 0.9, 0.6]) && !light_at(&of(230, 20), [0.5, 0.5, 0.9, 0.6]));
}

#[test]
fn long_window_titles_are_cut_short() {
    assert_eq!(shorten("Notes", 10), "Notes");
    assert_eq!(shorten("A rather long title", 9), "A rather…");
}

#[cfg(test)]
mod capsule_tests {
    use super::{WidgetId, of_widget};

    #[test]
    fn a_widgets_parts_are_told_from_the_rest_of_the_bar() {
        let key = WidgetId::Weather.key();
        assert!(of_widget(&format!("{key} 0"), WidgetId::Weather));
        assert!(!of_widget(key, WidgetId::Weather) && !of_widget("clock", WidgetId::Weather) && !of_widget(&format!("{key}er 0"), WidgetId::Weather));
    }
}
