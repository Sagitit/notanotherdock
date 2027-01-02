//! The settings window, in the style of Windows 11's own Settings app (WinUI 3): a window with a live backdrop
//! with a navigation pane, pages of setting cards, toggle switches, sliders and drop-downs, in
//! the system's light or dark theme and accent colour. It is drawn with the same composition
//! engine as the dock. Every change is saved to config.json at once and the dock applies it live.

use crate::gfx::{Upright as _, Formats as _};
use crate::config::Config;
mod a11y;
mod auto;
mod grow;
mod library;
mod sheet;
mod walls;
pub(crate) mod soft;
use crate::gfx::{Engine, Gfx, v2};
use sheet::{Area, Canvas, Layer};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Composition::*;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;


/// Posted once per frame of the display while something moves.
const WM_APP_FRAME: u32 = WM_APP + 43;
/// The wallpaper for the pictures of the glass types has been read.
const WM_APP_PICTURES: u32 = WM_APP + 44;
const WM_APP_WALLPAPERS: u32 = WM_APP + 45;
/// A city looked up for the clock was found (or not).
const WM_APP_CITIES: u32 = WM_APP + 46;
const CITY_ROWS: [&str; 4] = ["clock_city_0", "clock_city_1", "clock_city_2", "clock_city_3"];
const CITY_HITS: [&str; 6] = ["clock_hit_0", "clock_hit_1", "clock_hit_2", "clock_hit_3", "clock_hit_4", "clock_hit_5"];
const WM_MOUSELEAVE: u32 = 0x02A3;
const NAV_W: f32 = 214.0;
/// A choice shown as pictures side by side.
fn pictured(r: &Row) -> bool {
    matches!(r.key, "background" | "widget_style" | "liquid_widgets") && matches!(r.kind, Kind::Choice(_))
}

/// Between the pictures of the glass types, and the room for the name under each.
const PICTURE_GAP: f32 = 12.0;
const PICTURE_NAME: f32 = 32.0;
/// A page coming in: how long each card takes to slide up and fade in, and how much later each
/// card starts than the one above it.
const ENTER_MS: f32 = 340.0;
const ENTER_STAGGER_MS: f32 = 24.0;
/// The last card that starts later than the one above it: all below it come in together with it.
const ENTER_LAST: usize = 12;
/// How long another tab's rows take to fade in, all at once.
const TAB_FADE_MS: f32 = 150.0;

/// How long a page with this many rows takes to come in: until the last of them is there.
fn entrance_ms(rows: usize, tab_fade: bool) -> f32 {
    if tab_fade { TAB_FADE_MS } else { ENTER_MS + rows.min(ENTER_LAST) as f32 * ENTER_STAGGER_MS }
}

/// How many of a page's title and rows, from the top, are all in after `ms`.
fn settled_after(ms: f32, tab_fade: bool) -> usize {
    if tab_fade {
        return if ms >= TAB_FADE_MS { usize::MAX } else { 0 };
    }
    let done = ((ms - ENTER_MS) / ENTER_STAGGER_MS).floor();
    if done >= ENTER_LAST as f32 { usize::MAX } else { (done + 1.0).max(0.0) as usize }
}

#[test]
fn a_page_is_painted_until_its_last_row_is_in_and_no_longer() {
    assert_eq!(entrance_ms(0, false), 340.0);
    assert_eq!(entrance_ms(3, false), 412.0);
    assert_eq!(entrance_ms(12, false), 628.0);
    assert_eq!(entrance_ms(40, false), 628.0);
    assert_eq!(entrance_ms(40, true), 150.0);
    assert_eq!(settled_after(0.0, false), 0);
    assert_eq!(settled_after(339.9, false), 0);
    assert_eq!(settled_after(340.0, false), 1);
    assert_eq!(settled_after(412.0, false), 4);
    for rows in 0..30 {
        // At the end everything is in, and just before it the last row isn't.
        let end = entrance_ms(rows, false);
        assert!(settled_after(end, false) > rows, "{rows}");
        assert!(settled_after(end - 0.5, false) <= rows, "{rows}");
    }
    assert_eq!((settled_after(149.0, true), settled_after(150.0, true)), (0, usize::MAX));
}
/// How long a setting found by search stays lit (it fades over the second half).
const FLASH_MS: f32 = 1600.0;
/// Further down than any page goes.
const PAST_THE_END: f32 = 1.0e6;

const PAGES: [(&str, &str); 10] = [
    ("\u{E771}", crate::lang::nt!("Appearance")),
    ("\u{E713}", crate::lang::nt!("Behaviour")),
    ("\u{E945}", crate::lang::nt!("Animations")),
    ("\u{E823}", crate::lang::nt!("Clock & tray")),
    ("\u{E9E9}", crate::lang::nt!("Quick Settings")),
    ("\u{ECA5}", crate::lang::nt!("Widgets")),
    ("\u{E721}", crate::lang::nt!("Search")),
    ("\u{E8B7}", crate::lang::nt!("Profiles")),
    ("\u{E946}", crate::lang::nt!("About")),
    ("\u{E91B}", crate::lang::nt!("Wallpapers")),
];

/// The pages in the order the sidebar lists them (a page's number is its place in `PAGES`).
const NAV_ORDER: [usize; PAGES.len()] = [0, 9, 1, 2, 3, 4, 5, 6, 7, 8];
const WALLPAPERS_PAGE: usize = 9;

/// Dock background presets: id, name, colour, blur.
pub(crate) const BACKGROUNDS: [(&str, &str, &str, bool); 7] = [
    ("system", crate::lang::nt!("Glass"), "system", true),
    ("liquid", crate::lang::nt!("Liquid glass"), "liquid", true),
    ("acrylic", crate::lang::nt!("Acrylic"), "acrylic", true),
    ("mica", crate::lang::nt!("Mica"), "mica", false),
    ("dark", crate::lang::nt!("Dark glass"), "#1C1C1E66", true),
    ("light", crate::lang::nt!("Light glass"), "#F2F2F799", true),
    ("black", crate::lang::nt!("Solid"), "#000000FF", false),
];


/// Colours for the running-app mark: (choice, label, setting).
const MARK_COLORS: [(&str, &str, &str); 7] = [
    ("white", crate::lang::nt!("White"), "#FFFFFFE0"),
    ("blue", crate::lang::nt!("Blue"), "#0A84FFFF"),
    ("green", crate::lang::nt!("Green"), "#30D158FF"),
    ("orange", crate::lang::nt!("Orange"), "#FF9F0AFF"),
    ("pink", crate::lang::nt!("Pink"), "#FF375FFF"),
    ("purple", crate::lang::nt!("Purple"), "#BF5AF2FF"),
    ("yellow", crate::lang::nt!("Yellow"), "#FFD60AFF"),
];

/// The dock's outline: (choice, label, setting).

/// Which of `presets` the setting `value` is ("custom" when none).
fn preset(presets: &[(&str, &str, &str)], value: &str) -> String {
    presets.iter().find(|p| p.2.eq_ignore_ascii_case(value.trim())).map_or("custom".into(), |p| p.0.to_string())
}

/// The dropdown entries for `presets`, plus "Custom" while the settings file holds another value.
fn choices(presets: &[(&str, &str, &str)], current: &str) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = presets.iter().map(|p| (p.0.to_string(), crate::lang::t(p.1).to_string())).collect();
    if current == "custom" {
        v.push(("custom".into(), crate::lang::t("Custom").into()));
    }
    v
}

#[derive(Clone)]
enum Kind {
    Toggle,
    Slider { min: f32, max: f32, step: f32, unit: &'static str, decimals: usize },
    Choice(Vec<(String, String)>),
    Button(&'static str),
    /// A card that opens its own page (`card` of the page's cards); `switch`: the card carries
    /// its feature's on/off switch (the row's key).
    Open { card: usize, switch: bool },
    /// A search result: opens the page (and card) the setting is on, and shows it.
    Jump { page: usize, card: Option<usize> },
    /// A one-line text box (what it shows while empty).
    Text(&'static str),
    Note,
    /// Part of the Wallpapers page, drawn in its own way.
    Wall(walls::Wall),
}

/// A widget width slider at its left end: "Auto" (fits what it shows).
const WIDTH_AUTO: f32 = 90.0;

/// A width slider's ends for the widget `key`: "Auto", just short of the narrowest it can be on
/// the dock, and the widest.
fn width_ends(key: &str) -> (f32, f32) {
    crate::widgets::width_range(key).map_or((WIDTH_AUTO, 520.0), |(narrowest, widest)| (narrowest - 2.0, widest.max(narrowest)))
}

#[derive(Clone)]
struct Row {
    key: &'static str,
    icon: &'static str,
    title: String,
    desc: String,
    kind: Kind,
    enabled: bool,
}

fn row(key: &'static str, icon: &'static str, title: &str, desc: &str, kind: Kind) -> Row {
    Row { key, icon, title: title.into(), desc: desc.into(), kind, enabled: true }
}

/// The row key for one device's setting ("battery_name:<id>"): kept for good, once per device.
fn device_key(setting: &str, id: &str) -> &'static str {
    static KEYS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let key = format!("{setting}:{id}");
    let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = keys.iter().find(|k| ***k == *key) {
        return k;
    }
    let k: &'static str = key.leak();
    keys.push(k);
    k
}

struct Section {
    header: Option<&'static str>,
    rows: Vec<Row>,
}

/// A card on a page: it opens a page of its own.
struct Card {
    icon: &'static str,
    title: &'static str,
    /// The setting that switches its feature on or off, shown on the card itself.
    switch: Option<&'static str>,
    /// How it's set now, in a few words.
    summary: String,
    sections: Vec<Section>,
}

/// A page: its cards, then what's on the page itself.
struct Page {
    cards: Vec<Card>,
    sections: Vec<Section>,
}

/// A card on the page, where it was laid out (unscrolled pixels).
#[derive(Clone)]
struct Placed {
    row: Row,
    card: D2D_RECT_F,
    ctl: D2D_RECT_F,
    title_h: f32,
    desc_h: f32,
    /// First and last of its group of rows.
    ends: (bool, bool),
}

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Caption(usize),
    Nav(usize),
    Tab(usize),
    Reset,
    Sample(usize, usize),
    Row(usize),
    /// A card (anywhere but its switch): opens its own page.
    Open(usize),
    /// The back arrow or the page's name in the title, on a card's own page.
    Back,
    /// The soft look's two arrows beside the title: the page before this one, and the one after.
    Past,
    Future,
    /// The search box.
    Search,
}

/// What a click asks for that must happen outside the window's own state (menus run their own loop).
enum Action {
    Choose { key: &'static str, options: Vec<(String, String)>, current: String, anchor: RECT, min_w: f32 },
    Button(&'static str),
    /// Minimize, maximize or close, as a `WM_SYSCOMMAND`.
    Window(u32),
}

struct Fonts {
    scale: f32,
    /// Made for liquid glass's look (see `soft`).
    soft: bool,
    body: IDWriteTextFormat,
    caption: IDWriteTextFormat,
    title: IDWriteTextFormat,
    section: IDWriteTextFormat,
    nav_icon: IDWriteTextFormat,
    card_icon: IDWriteTextFormat,
    chevron: IDWriteTextFormat,
}

/// WinUI 3's theme colours.
pub(crate) struct Pal {
    pub(crate) text: D2D1_COLOR_F,
    pub(crate) text2: D2D1_COLOR_F,
    pub(crate) card: D2D1_COLOR_F,
    pub(crate) card_stroke: D2D1_COLOR_F,
    pub(crate) layer: D2D1_COLOR_F,
    pub(crate) layer_stroke: D2D1_COLOR_F,
    pub(crate) subtle: D2D1_COLOR_F,
    pub(crate) subtle_press: D2D1_COLOR_F,
    pub(crate) ctl: D2D1_COLOR_F,
    pub(crate) ctl_hover: D2D1_COLOR_F,
    pub(crate) ctl_press: D2D1_COLOR_F,
    pub(crate) ctl_stroke: D2D1_COLOR_F,
    pub(crate) strong: D2D1_COLOR_F,
    pub(crate) knob_off: D2D1_COLOR_F,
    pub(crate) knob_on: D2D1_COLOR_F,
    pub(crate) thumb_stroke: D2D1_COLOR_F,
    pub(crate) accent: D2D1_COLOR_F,
}

pub(crate) fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

pub(crate) fn palette(dark: bool, accent: D2D1_COLOR_F) -> Pal {
    if dark {
        Pal {
            text: rgba(1.0, 1.0, 1.0, 1.0),
            text2: rgba(1.0, 1.0, 1.0, 0.786),
            card: rgba(1.0, 1.0, 1.0, 0.051),
            card_stroke: rgba(0.0, 0.0, 0.0, 0.10),
            layer: rgba(0.227, 0.227, 0.227, 0.30),
            layer_stroke: rgba(0.0, 0.0, 0.0, 0.10),
            subtle: rgba(1.0, 1.0, 1.0, 0.061),
            subtle_press: rgba(1.0, 1.0, 1.0, 0.042),
            ctl: rgba(1.0, 1.0, 1.0, 0.061),
            ctl_hover: rgba(1.0, 1.0, 1.0, 0.084),
            ctl_press: rgba(1.0, 1.0, 1.0, 0.033),
            ctl_stroke: rgba(1.0, 1.0, 1.0, 0.07),
            strong: rgba(1.0, 1.0, 1.0, 0.545),
            knob_off: rgba(1.0, 1.0, 1.0, 0.786),
            knob_on: rgba(0.0, 0.0, 0.0, 1.0),
            thumb_stroke: rgba(1.0, 1.0, 1.0, 0.094),
            accent,
        }
    } else {
        Pal {
            text: rgba(0.0, 0.0, 0.0, 0.894),
            text2: rgba(0.0, 0.0, 0.0, 0.62),
            card: rgba(1.0, 1.0, 1.0, 0.70),
            card_stroke: rgba(0.0, 0.0, 0.0, 0.059),
            layer: rgba(1.0, 1.0, 1.0, 0.5),
            layer_stroke: rgba(0.0, 0.0, 0.0, 0.059),
            subtle: rgba(0.0, 0.0, 0.0, 0.037),
            subtle_press: rgba(0.0, 0.0, 0.0, 0.024),
            ctl: rgba(1.0, 1.0, 1.0, 0.70),
            ctl_hover: rgba(0.976, 0.976, 0.976, 0.5),
            ctl_press: rgba(0.976, 0.976, 0.976, 0.3),
            ctl_stroke: rgba(0.0, 0.0, 0.0, 0.08),
            strong: rgba(0.0, 0.0, 0.0, 0.447),
            knob_off: rgba(0.0, 0.0, 0.0, 0.62),
            knob_on: rgba(1.0, 1.0, 1.0, 1.0),
            thumb_stroke: rgba(0.0, 0.0, 0.0, 0.06),
            accent,
        }
    }
}

/// The pages whose cards are tabs along the top.
fn has_tabs(page: usize) -> bool {
    matches!(page, 0..=2 | 6)
}

fn sample_count(style: bool) -> usize {
    if style { crate::gfx::IconStyle::ALL.len() } else { crate::gfx::IconShape::ALL.len() }
}

// Only the live configuration changes UI colors. Profile reads have no side effects.
thread_local! {
    static PANEL_DARK: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

pub fn set_panel_mode(mode: &str) -> bool {
    let next = match mode { "light" => Some(false), "dark" => Some(true), _ => None };
    PANEL_DARK.replace(next) != next
}

pub fn panel_dark() -> bool {
    crate::access::contrast().or(PANEL_DARK.get()).unwrap_or_else(crate::tiles::dark_mode)
}

/// [`panel_dark`] for a pop-up: over a pale backdrop Liquid glass's pop-ups are light, like its
/// dock (see `lens::popup_over`).
pub fn popup_dark() -> bool {
    crate::access::contrast().unwrap_or_else(|| panel_dark() && !crate::lens::popup_pale())
}

pub fn popup_theme() -> (bool, D2D1_COLOR_F) {
    let dark = popup_dark();
    (dark, accent_on(dark))
}

pub fn theme() -> (bool, D2D1_COLOR_F) {
    let ui = UISettings::new().ok();
    let dark = panel_dark();
    (dark, accent_for(ui.as_ref(), dark))
}

/// The accent on something dark or light, whatever Windows' own theme.
pub fn accent_on(dark: bool) -> D2D1_COLOR_F {
    accent_for(UISettings::new().ok().as_ref(), dark)
}

fn accent_for(ui: Option<&UISettings>, dark: bool) -> D2D1_COLOR_F {
    let kind = if dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
    ui.and_then(|u| u.GetColorValue(kind).ok())
        .map(|c| rgba(c.R as f32 / 255.0, c.G as f32 / 255.0, c.B as f32 / 255.0, 1.0))
        .unwrap_or(if dark { rgba(0.6, 0.85, 1.0, 1.0) } else { rgba(0.0, 0.37, 0.72, 1.0) })
}

/// The "icon_theme" setting: 0 = follow Windows, 1 = light, 2 = dark.
static ICON_THEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_icon_theme(v: &str) {
    let n = match v.trim().to_ascii_lowercase().as_str() {
        "light" => 1,
        "dark" => 2,
        _ => 0,
    };
    ICON_THEME.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// Like [`theme`], for drawing the dock's icons: light or dark as the "icon_theme" setting says.
pub fn icon_theme() -> (bool, D2D1_COLOR_F) {
    match ICON_THEME.load(std::sync::atomic::Ordering::Relaxed) {
        0 => {
            let dark = crate::tiles::dark_mode();
            (dark, accent_for(UISettings::new().ok().as_ref(), dark))
        }
        n => (n == 2, accent_for(UISettings::new().ok().as_ref(), n == 2)),
    }
}

pub(crate) fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

pub(crate) fn inside(r: &D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn shifted(r: &D2D_RECT_F, dy: f32) -> D2D_RECT_F {
    rect(r.left, r.top + dy, r.right, r.bottom + dy)
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

struct SettingsDocument {
    cfg: Config,
    saved_cfg: Config,
    revision: String,
}

impl SettingsDocument {
    fn new(cfg: Config, revision: String) -> Self {
        Self { saved_cfg: cfg.clone(), cfg, revision }
    }

    fn save(&mut self) -> std::io::Result<()> {
        if self.cfg != self.saved_cfg {
            match self.cfg.save_checked(&self.revision, true, None) {
                Ok(revision) => self.revision = revision,
                Err(error) => {
                    let (cfg, revision) = Config::load();
                    *self = Self::new(cfg, revision);
                    return Err(error);
                }
            }
            self.saved_cfg = self.cfg.clone();
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct SliderMotion {
    key: &'static str,
    value: f32,
    target: f32,
    step: f32,
}

impl SliderMotion {
    fn advance(&mut self, dt_ms: f32, reduced: bool) -> bool {
        let delta = self.target - self.value;
        if reduced || delta.abs() <= self.step * 0.1 {
            self.value = self.target;
            return false;
        }
        self.value += delta * (1.0 - (-dt_ms / 24.0).exp());
        true
    }
}

#[test]
fn slider_follows_drag_reverses_and_settles_exactly() {
    let mut slider = SliderMotion { key: "icon_size", value: 32., target: 80., step: 1. };
    assert!(slider.advance(16., false));
    let middle = slider.value;
    assert!(middle > 32. && middle < 80.);
    slider.target = 40.;
    assert!(slider.advance(16., false));
    assert!(slider.value < middle && slider.value > 40.);
    for _ in 0..24 { slider.advance(8., false); }
    assert_eq!(slider.value, 40.);
    slider.target = 56.;
    assert!(!slider.advance(1., true));
    assert_eq!(slider.value, 56.);
}

struct Navigation {
    page: usize,
    /// The card whose own page is open (of the page's cards), and where the page was
    /// scrolled to before it opened.
    sub: Option<usize>,
    parent_scroll: f32,
    /// Which way the page on show came in: 1 from the right (a card opened), -1 from the left
    /// (back from one), 0 from below.
    slide: f32,
    /// Where the page is (whole pixels), and where it's going.
    scroll: f32,
    scroll_to: f32,
    max_scroll: f32,
    content_h: f32,
    /// The pages (and cards) shown before this one, and those gone back from.
    past: Vec<(usize, Option<usize>)>,
    future: Vec<(usize, Option<usize>)>,
    /// What's typed in the search box (the page shows what it finds while there's any).
    query: String,
    /// A setting just found by search, lit up for a moment: its key and since when.
    flash: Option<(&'static str, Instant)>,
}

#[derive(Default)]
struct SettingsInput {
    hover: Option<Hit>,
    pressed: Option<Hit>,
    dragging: Option<usize>,
    /// The soft look's switch or tab pill held, to be dragged.
    toggle_drag: Option<Drag>,
    tab_drag: Option<Drag>,
    /// The scroll bar: held (where on the bar it was grabbed), and the mouse over it.
    bar_drag: Option<f32>,
    bar_hover: bool,
    tracking: bool,
    /// The text box being typed in: its setting and what's in it so far.
    editing: Option<(&'static str, crate::textedit::TextEdit)>,
    /// A tall screen's picture held: where the pointer was, and the part shown then.
    /// The wallpaper's picture held: the pointer and the part shown when it was.
    pan: Option<(f32, f32, f32, f32)>,
    /// Scrolling with the middle button (see `auto`).
    auto: Option<auto::Auto>,
}

/// A switch or the tabs' pill pressed in the soft look: it follows the pointer once that moves.
/// Pressed somewhere else (another tab, the switch's empty end) it's a click, and the pill is on
/// its way there from the press.
struct Drag {
    /// The switch's row.
    row: usize,
    key: &'static str,
    start: f32,
    /// Where the pointer is.
    x: f32,
    moved: bool,
    /// Pressed on the pill or the knob itself: only then is it lifted before it's dragged.
    on_knob: bool,
}

impl Drag {
    fn new(row: usize, key: &'static str, x: f32) -> Drag {
        Drag { row, key, start: x, x, moved: false, on_knob: false }
    }

    /// The pointer is at `x` now. A press becomes a drag once it has gone `slack` away.
    fn to(&mut self, x: f32, slack: f32) {
        self.x = x;
        self.moved |= (x - self.start).abs() > slack;
    }

    /// Whether the glass is lifted under the pointer.
    fn lifted(&self) -> bool {
        self.moved || self.on_knob
    }
}

/// How stiff the tabs' pill's spring is, a millisecond.
const GLIDE: f32 = 0.024;

/// One step of that spring, which starts gently and doesn't overshoot: `x` short of (or past) where
/// it's going at speed `v`, `dt` milliseconds later.
fn glide(x: f32, v: f32, dt: f32) -> (f32, f32) {
    let (b, e) = (v + GLIDE * x, (-GLIDE * dt).exp());
    ((x + b * dt) * e, (v - GLIDE * b * dt) * e)
}

/// How far from off (0) to on (1) the pointer at `x` puts a switch whose knob runs from `left`
/// for `travel`.
fn switch_at(x: f32, left: f32, travel: f32) -> f32 {
    ((x - left) / travel).clamp(0.0, 1.0)
}

/// Where the pill is (in tabs from the left) with its middle under the pointer at `x`, on a bar
/// from `left` with `count` tabs `each` wide.
fn tab_under(x: f32, left: f32, each: f32, count: usize) -> f32 {
    ((x - left) / each - 0.5).clamp(0.0, count.saturating_sub(1) as f32)
}

/// The smallest rectangle holding both.
fn join(a: Option<D2D_RECT_F>, b: D2D_RECT_F) -> D2D_RECT_F {
    a.map_or(b, |a| rect(a.left.min(b.left), a.top.min(b.top), a.right.max(b.right), a.bottom.max(b.bottom)))
}

/// Drawing cut to a rectangle for as long as this lives.
struct Clipped<'a>(&'a ID2D1DeviceContext);

impl<'a> Clipped<'a> {
    fn new(ctx: &'a ID2D1DeviceContext, to: D2D_RECT_F) -> Self {
        unsafe { ctx.PushAxisAlignedClip(&to, D2D1_ANTIALIAS_MODE_ALIASED) };
        Clipped(ctx)
    }
}

impl Drop for Clipped<'_> {
    fn drop(&mut self) {
        unsafe { self.0.PopAxisAlignedClip() };
    }
}

fn grown(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    rect(r.left - by, r.top - by, r.right + by, r.bottom + by)
}

fn meets(a: &D2D_RECT_F, b: &D2D_RECT_F) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// What moved between two frames: what's in one list only, or has another value.
fn changed<K: PartialEq + Copy>(before: &[(K, f32)], after: &[(K, f32)]) -> Vec<K> {
    let differs = |from: &[(K, f32)], to: &[(K, f32)]| -> Vec<K> {
        from.iter().filter(|a| to.iter().find(|b| b.0 == a.0).is_none_or(|b| b.1 != a.1)).map(|a| a.0).collect()
    };
    let mut out = differs(after, before);
    for k in differs(before, after) {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

#[test]
fn a_held_switch_and_pill_follow_the_pointer() {
    let mut drag = Drag::new(0, "tabs", 100.0);
    drag.to(103.0, 4.0);
    assert!(!drag.moved);
    drag.to(110.0, 4.0);
    drag.to(100.0, 4.0);
    assert!(drag.moved, "coming back doesn't make it a click again");
    // A click's slide starts gently, only goes forwards and arrives in about a quarter second.
    let (mut x, mut v, mut steps) = (-1.0f32, 0.0, Vec::new());
    for _ in 0..50 {
        let was = x;
        (x, v) = glide(x, v, 1000.0 / 144.0);
        assert!(x >= was && x <= 0.0);
        steps.push(x - was);
    }
    assert!(steps[0] < steps[5] && x > -0.01);
    assert_eq!([0.0, 17.0, 90.0].map(|x| switch_at(x, 10.0, 14.0)), [0.0, 0.5, 1.0]);
    assert_eq!([0.0, 150.0, 250.0, 900.0].map(|x| tab_under(x, 100.0, 100.0, 4)), [0.0, 0.0, 1.0, 3.0]);
}

#[test]
fn only_what_changed_is_painted_again() {
    assert_eq!(changed(&[(1, 0.5), (2, 1.0), (3, 0.2)], &[(1, 0.5), (2, 0.9), (4, 0.1)]), [2, 4, 3]);
    let all = join(Some(rect(0.0, 0.0, 10.0, 10.0)), rect(20.0, 5.0, 30.0, 8.0));
    assert_eq!((all.left, all.top, all.right, all.bottom), (0.0, 0.0, 30.0, 10.0));
    assert!(meets(&all, &rect(29.0, 9.0, 40.0, 40.0)) && !meets(&all, &rect(30.0, 0.0, 40.0, 10.0)));
}

struct Shift {
    since: Instant,
    /// Each row on the move: its key, how far below its place it starts, and whether it's new.
    rows: Vec<(&'static str, f32, bool)>,
    /// Rows that are gone, where they were, each with the row that now closes over it.
    gone: Vec<(Placed, Option<&'static str>)>,
    /// Rows of a group that lost one: the group's background is drawn whole, round all the way.
    lost: Vec<&'static str>,
    /// Rows that are now first in a group whose head is gone.
    headless: Vec<&'static str>,
    /// Gone rows whose group is still there (it draws their background).
    covered: Vec<&'static str>,
    /// How much lower the page ended before.
    grew: f32,
}

/// How much of the way a gone row takes to fade.
const GONE: f32 = 0.6;

/// How long rows take to glide to their places.
const SHIFT_MS: f32 = 220.0;

struct SettingsMotion {
    slider: Option<SliderMotion>,
    /// Toggle knobs mid-slide: key and position 0 (off) .. 1 (on).
    knobs: Vec<(&'static str, f32)>,
    /// Hover highlights fading in or out: what, and how lit (0..1).
    glows: Vec<(Hit, f32)>,
    /// Knobs swelling while held and settling after: the row's key, and how far (0..1).
    holds: Vec<(&'static str, f32)>,
    /// Where the raised part of the tabs' bar is, sliding to the tab on show (in tabs from the
    /// left), and on which page.
    tab: (usize, f32),
    /// What's moving on the Wallpapers page; None until it's been laid out.
    wall: Option<walls::Motion>,
    /// The pill's speed on its way, in tabs a millisecond.
    tab_speed: f32,
    /// When the page on show started coming in (its title and cards slide up and fade in, one
    /// after another); None once they're all in.
    entered: Option<Instant>,
    tab_fade: bool,
    /// How many of them, from the title down, were all in when the page was last painted: those
    /// aren't painted again while the rest come in.
    settled: usize,
    /// Rows that came or went: since when the others have been gliding to their new places.
    shift: Option<Shift>,
    /// Drives the animations at the display's refresh rate, and when the last frame was.
    frames: crate::frames::FrameClock,
    anim_last: Option<Instant>,
    /// Only what moved is painted: what's waiting to be, on the window and on the page, and when
    /// something last was.
    dirty: [Option<D2D_RECT_F>; 2],
    painted: Instant,
}

#[derive(Default)]
struct PageLayout {
    /// The Wallpapers page's big picture and the collection on show, as last laid out.
    hero: Option<crate::wallpapers::Hero>,
    tab: String,
    tabs: Vec<(usize, &'static str, D2D_RECT_F)>,
    placed: Vec<Placed>,
    /// Which page and card `placed` is of; None while it shows what a search found.
    page: Option<(usize, Option<usize>)>,
    /// On a card's own page: see [`Settings::find_breadcrumb`].
    crumb: Option<(&'static str, f32)>,
    headers: Vec<(&'static str, f32)>,
}

/// The app whose icon the icon style and shape previews show: one of the dock's pinned apps.
#[derive(Default)]
struct Example {
    pins: Vec<ExamplePin>,
    /// The chosen app and the revision of its icon. None: the dock's own icon.
    shown: Option<(String, u64)>,
    /// See [`Example::first_apps`], as last seen.
    pictured: Vec<(String, u64)>,
}

struct ExamplePin {
    path: String,
    /// The same icon the docks draw, kept up to date while this window is open.
    ticket: Option<crate::artwork::Ticket>,
    /// 0 until the icon is loaded.
    revision: u64,
    score: Option<f32>,
}

/// The apps to choose the previews' icon from: the pinned ones, or the ones in the dock's
/// folders if there are no others.
fn example_paths(pins: &[crate::config::PinnedApp]) -> Vec<String> {
    let apps = |pins: &[crate::config::PinnedApp]| -> Vec<String> {
        pins.iter().filter(|p| !crate::folders::is_folder(p) && !p.path.is_empty()).map(|p| p.path.clone()).collect()
    };
    let top = apps(pins);
    if top.is_empty() { pins.iter().flat_map(|p| apps(&p.folder)).collect() } else { top }
}

/// The icon to preview on, out of (revision, score) in the dock's order: the best one, the first
/// of equals. While some are still loading, `current` stays.
fn choose_example(pins: &[(u64, Option<f32>)], current: Option<usize>) -> Option<usize> {
    if pins.iter().any(|p| p.0 == 0) { return current.filter(|&i| pins[i].1.is_some()); }
    let mut best: Option<(usize, f32)> = None;
    for (i, score) in pins.iter().enumerate().filter_map(|(i, p)| Some((i, p.1?))) {
        if best.is_none_or(|b| score > b.1) { best = Some((i, score)); }
    }
    best.map(|b| b.0)
}

impl Example {
    /// Follows the dock's pinned apps and their icons. True if the previews need drawing again.
    fn update(&mut self, pinned: &[crate::config::PinnedApp]) -> bool {
        let paths = example_paths(pinned);
        if !self.pins.iter().map(|p| &p.path).eq(paths.iter()) {
            let mut old = std::mem::take(&mut self.pins);
            self.pins = paths.into_iter().map(|path| match old.iter().position(|p| p.path == path) {
                Some(i) => old.swap_remove(i),
                None => ExamplePin { path, ticket: None, revision: 0, score: None },
            }).collect();
        }
        for pin in &mut self.pins {
            if pin.ticket.is_none() { pin.ticket = crate::artwork::request(&pin.path, false); }
            let Some((revision, image)) = pin.ticket.as_ref().map(|t| t.read()) else { continue };
            if revision != pin.revision {
                pin.revision = revision;
                pin.score = image.and_then(|i| crate::gfx::example_score(&crate::gfx::shrink_to(&i, 128)));
            }
        }
        // The first few are also in the pictures of the glass types.
        let first = self.first_apps();
        let pictured = first != self.pictured;
        self.pictured = first;
        let current = self.shown.as_ref().and_then(|(path, _)| self.pins.iter().position(|p| p.path == *path));
        let list: Vec<_> = self.pins.iter().map(|p| (p.revision, p.score)).collect();
        let shown = choose_example(&list, current).map(|i| (self.pins[i].path.clone(), self.pins[i].revision));
        let changed = shown != self.shown || pictured;
        self.shown = shown;
        changed
    }

    /// The first four pinned apps and the revisions of their icons.
    fn first_apps(&self) -> Vec<(String, u64)> {
        self.pins.iter().take(4).map(|p| (p.path.clone(), p.revision)).collect()
    }

    fn image(&self) -> Option<crate::apps::IconPixels> {
        let (path, _) = self.shown.as_ref()?;
        let image = self.pins.iter().find(|p| p.path == *path)?.ticket.as_ref()?.read().1?;
        Some(crate::gfx::shrink_to(&image, 128))
    }
}

#[test]
fn style_previews_use_the_best_icon_in_the_dock() {
    use crate::config::PinnedApp;
    let app = |path: &str| PinnedApp { path: path.into(), ..PinnedApp::default() };
    let folder = PinnedApp { path: "dock:folder:1".into(), folder: vec![app("c.exe")], ..PinnedApp::default() };
    assert_eq!(example_paths(&[app("a.exe"), folder.clone(), app("b.exe")]), ["a.exe", "b.exe"]);
    assert_eq!(example_paths(&[folder]), ["c.exe"]);
    assert!(example_paths(&[]).is_empty());
    // The best one, the first of equals, never one without an icon.
    assert_eq!(choose_example(&[(1, Some(1.0)), (2, Some(3.0)), (3, Some(3.0)), (4, None)], None), Some(1));
    // It doesn't jump about while icons load.
    assert_eq!(choose_example(&[(1, Some(1.0)), (0, None)], None), None);
    assert_eq!(choose_example(&[(1, Some(1.0)), (0, None)], Some(0)), Some(0));
    // An empty dock keeps the dock's own icon.
    assert_eq!(choose_example(&[], None), None);
    assert_eq!(choose_example(&[(1, None)], Some(0)), None);
}

/// What the pictures of the glass types were made from: they're made again when it changes.
#[derive(PartialEq)]
struct PictureKey {
    size: (u32, u32),
    apps: Vec<(String, u64)>,
    /// Icon style, shape, tint and theme.
    icons: (u8, String, String, bool, f32),
    /// Each type and its colour.
    kinds: Vec<(String, (u8, u8, u8, u8))>,
}

#[derive(Default)]
struct Pictures {
    /// The wallpaper being read (or read), and for which display.
    wall: Option<(RECT, std::sync::Arc<std::sync::OnceLock<crate::mica::Picture>>)>,
    made: Option<(PictureKey, Vec<ID2D1Bitmap1>)>,
    /// The widget styles: their size, scale, light or dark and accent, and the pictures.
    styles: Option<((u32, u32, f32, bool, [u8; 3], bool, bool), Vec<ID2D1Bitmap1>)>,
}

struct SettingsArtwork {
    pictures: Pictures,
    /// The Wallpapers page's small pictures.
    walls: RefCell<std::collections::HashMap<(String, u32, u32), ID2D1Bitmap1>>,
    /// The small pictures whose places were drawn empty, still on their way.
    bare: RefCell<std::collections::HashSet<(String, u32, u32)>>,
    /// What the tabs' pill keeps while it's held, as glass.
    drop: RefCell<soft::TabDrop>,
    /// How wide each collection's name is (by name, look and scale): measuring is slow, and
    /// every movement of the mouse asks.
    names: RefCell<std::collections::HashMap<(String, bool, u32), f32>>,
    logo: Option<ID2D1Bitmap1>,
    samples: Vec<ID2D1Bitmap1>,
    sample_dark: bool,
    example: Example,
    canvas: Canvas,
    /// The background it was last painted for, and the window as it was before, fading out.
    kind: String,
    leaving: Option<Canvas>,
    dwrite: IDWriteFactory,
    fonts: Option<Fonts>,
}

struct Settings {
    hwnd: HWND,
    gfx: Gfx,
    startup: bool,
    displays: Vec<String>,
    /// Client dimensions in physical pixels.
    w: f32,
    h: f32,
    /// How far that lies inside the window's edges (see `borders`).
    inset: (i32, i32, i32, i32),
    /// The one colour Windows showed behind it when last looked, if it didn't blur (see `one_colour`).
    flat: Option<[f32; 3]>,
    s: f32,
    dark: bool,
    backdrop: SettingsBackdrop,
    wallpaper: Option<(RECT, std::sync::Arc<std::sync::OnceLock<crate::mica::Picture>>)>,
    accent: D2D1_COLOR_F,
    document: SettingsDocument,
    navigation: Navigation,
    input: SettingsInput,
    motion: SettingsMotion,
    rows: PageLayout,
    art: SettingsArtwork,
}

thread_local! {
    static WIN: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

pub fn snapshot(hwnd: HWND) -> Option<crate::snapshot::Snap> {
    with(|s| if s.hwnd == hwnd { s.snapshot().ok() } else { None }).flatten()
}

/// `look` is how the screen shows `hwnd`: what it draws of itself is to look the same.
pub fn on_screen(hwnd: HWND, look: &crate::snapshot::Snap) {
    with(|s| if s.hwnd == hwnd {
        s.flat = one_colour(look, s.s, (sidebar_rgb(s.dark), s.backdrop.sidebar_alpha));
    });
}

fn with<R>(f: impl FnOnce(&mut Settings) -> R) -> Option<R> {
    WIN.with(|w| {
        let mut b = w.try_borrow_mut().ok()?;
        b.as_mut().map(f)
    })
}

/// The card a page with tabs opens on: the first tab. (Behaviour opens on Hiding; Language, its
/// card 0, is the last tab.)
fn first_tab(page: usize) -> usize {
    match page {
        0 => 2,
        1 => 1,
        _ => 0,
    }
}

/// A tabbed page's cards, in the order of their tabs. Every card has to be here.
fn tab_order(page: usize, soft: bool, cards: usize) -> &'static [usize] {
    match page {
        // It starts with the pictures of each glass type.
        0 if soft && cards > 4 => &[2, 4, 0, 3, 1],
        0 => &[2, 0, 3, 1],
        1 => &[1, 2, 3, 4, 5, 0],
        6 => &[0, 1, 2, 3, 4],
        _ => &[0, 1],
    }
}

/// Puts what's on one card of the Appearance page back to how it started.
fn reset_look(c: &mut Config, d: Config, card: &str) {
    match card {
        c_ if c_ == crate::lang::t("Icons") => {
            c.labels.show_labels = d.labels.show_labels;
            c.labels.show_widget_labels = d.labels.show_widget_labels;
            c.labels.app_label_delay_ms = d.labels.app_label_delay_ms;
            c.labels.widget_label_delay_ms = d.labels.widget_label_delay_ms;
            c.layout.icon_size = d.layout.icon_size;
            c.layout.magnification = d.layout.magnification;
            c.layout.magnify_range = d.layout.magnify_range;
            c.appearance.icon_style = d.appearance.icon_style;
            c.appearance.icon_theme = d.appearance.icon_theme;
            c.appearance.icon_tint = d.appearance.icon_tint;
            c.appearance.icon_shape = d.appearance.icon_shape;
        }
        c_ if c_ == crate::lang::t("Running app mark") => {
            c.appearance.indicator_style = d.appearance.indicator_style;
            c.appearance.indicator_color = d.appearance.indicator_color;
        }
        c_ if c_ == crate::lang::t("Background") => {
            c.appearance.glass_theme = d.appearance.glass_theme;
            c.appearance.background_color = d.appearance.background_color;
            c.appearance.background_blur = d.appearance.background_blur;
            c.appearance.steady_blur = d.appearance.steady_blur;
            c.behavior.show_in_recordings = d.behavior.show_in_recordings;
            c.appearance.reset_liquid();
            c.appearance.liquid_follow = d.appearance.liquid_follow;
            c.appearance.liquid_same = d.appearance.liquid_same;
            c.appearance.liquid_parts.clear();
            c.appearance.top_bar = d.appearance.top_bar;
        }
        c_ if c_ == crate::lang::t("Shape & spacing") => {
            c.layout.corner_radius = d.layout.corner_radius;
            c.layout.spacing = d.layout.spacing;
            c.layout.pill_spacing = d.layout.pill_spacing;
            c.layout.padding = d.layout.padding;
            c.layout.dock_edge = d.layout.dock_edge;
            c.layout.bottom_margin = d.layout.bottom_margin;
        }
        c_ if c_ == crate::lang::t("Top bar") => c.top_bar = d.top_bar.clone(),
        _ => {}
    }
}

/// The Widgets page.
pub const WIDGETS_PAGE: usize = 5;

/// The accent of what's drawn in the soft look that goes with liquid glass.
pub fn soft_accent(dark: bool) -> D2D1_COLOR_F {
    soft::accent(dark)
}

/// How round the corners of a panel that opens from the dock are: `usual`, or rounder while the
/// dock is liquid glass.
pub fn panel_round(usual: f32) -> f32 {
    if soft_look() { 22.0 } else { usual }
}

/// The dock is liquid glass: panels that open from it have the soft look too.
pub fn soft_look() -> bool {
    Config::load().0.glass().liquid
}

/// The About page.
pub const ABOUT_PAGE: usize = 8;

/// Opens the settings window on page `page`, or on the own page of its card `card`.
pub fn open_on(engine: &Rc<Engine>, page: usize, card: Option<usize>) {
    open(engine);
    with(|s| {
        if (s.navigation.page != page || s.navigation.sub != card || !s.query_now().is_empty()) && page < PAGES.len() {
            s.go(page, card, 0.0);
            s.draw();
        }
    });
}

/// Opens the settings window on widget `id`'s own page.
pub fn open_widget(engine: &Rc<Engine>, id: crate::widgets::WidgetId) {
    let card = crate::widgets::WidgetId::ALL.iter().position(|w| *w == id);
    open_on(engine, WIDGETS_PAGE, card);
}

/// Opens it on the Clock card's cities.
pub fn open_clock(engine: &Rc<Engine>) {
    let cfg = crate::config::Config::load().0;
    crate::calendar::cities::change(None);
    crate::calendar::cities::search("", || {});
    // (After the widgets, and the calendar where there is one.)
    let card = crate::widgets::WidgetId::ALL.len() + usize::from(calendar_card(&cfg));
    open_on(engine, WIDGETS_PAGE, Some(card));
}

/// The Widgets page has a Calendar card (it takes the calendar link): wherever a calendar can be.
fn calendar_card(c: &Config) -> bool {
    c.glass().liquid || crate::widgets::on_desktop(c, crate::cards::tile::Kind::Calendar)
}

/// Opens it on that calendar.
pub fn open_calendar(engine: &Rc<Engine>) {
    open_on(engine, WIDGETS_PAGE, Some(crate::widgets::WidgetId::ALL.len()));
}

thread_local! {
    /// What the place it's opened from belongs to (the button of a panel that closes): see
    /// [`belongs_to`].
    static BUTTON: std::cell::Cell<Option<(RECT, Instant)>> = const { std::cell::Cell::new(None) };
    /// Where the window goes back to when it's closed.
    static HOME: std::cell::Cell<Option<RECT>> = const { std::cell::Cell::new(None) };
    /// What it comes out of.
    static PLACE: std::cell::Cell<Option<RECT>> = const { std::cell::Cell::new(None) };
}

/// If the settings are opened now, it's from something that closes and that came from `button`,
/// on screen: that's where the window goes back to.
pub fn belongs_to(button: RECT) {
    BUTTON.set(Some((button, Instant::now())));
}

/// Opens it for the dock being started a second time: from nowhere on the screen.
pub fn open_by_itself(engine: &Rc<Engine>) {
    open_from(engine, None);
}

/// Opens the settings window, or brings it to the front if it's already open.
pub fn open(engine: &Rc<Engine>) {
    // Out of what the menu it was chosen in came out of, or else out of what was clicked.
    let clicked = || {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok().map(|_| RECT { left: pt.x - 14, top: pt.y - 14, right: pt.x + 14, bottom: pt.y + 14 })
    };
    open_from(engine, crate::menu::chosen_from().or_else(clicked));
}

fn open_from(engine: &Rc<Engine>, place: Option<RECT>) {
    let button = BUTTON.take().filter(|(_, at)| at.elapsed().as_millis() < 1000).map(|(r, _)| r);
    let found = WIN.with(|w| w.try_borrow().map(|w| w.as_ref().map(|s| s.hwnd)));
    // Busy: a question of its own is open (it holds the window), so that comes to the front.
    let Ok(found) = found else {
        unsafe {
            if let Ok(h) = FindWindowW(w!("HarborDockSettings"), None) {
                let _ = SetForegroundWindow(GetLastActivePopup(h));
            }
        }
        return;
    };
    // One on its way out is let go: a new one opens.
    let found = found.filter(|&h| !LEAVING.replace(false) || unsafe { DestroyWindow(h).is_err() });
    if let Some(h) = found {
        unsafe {
            if IsIconic(h).as_bool() {
                // Out of its icon, like any other window.
                crate::apps::bring_back(engine, h);
                return;
            }
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let Some(s) = create(engine) else { return };
    let hwnd = s.hwnd;
    PLACE.set(place);
    HOME.set(button.or(place));
    WIN.with(|w| *w.borrow_mut() = Some(s));
    with(|s| {
        s.resize();
        s.enter_page();
        s.draw();
    });
    // The page only reaches the screen once this is done: shown now, the window would be empty at
    // first.
    unsafe { SetTimer(hwnd, TIMER_SHOW, 10, None) };
}

/// The window has just come, and Windows is done animating it.
const TIMER_SHOWN: usize = 1;
/// The window has gone from the screen: it can go for good.
const TIMER_GONE: usize = 2;
/// Its first page is painted: it can come.
const TIMER_SHOW: usize = 3;
/// The page as it was has faded out.
const TIMER_FADED: usize = 4;

thread_local! {
    /// The window is hidden, and about to be gone.
    static LEAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Windows only animates a window coming and going if it has a title bar. This one draws its own,
/// so it gets Windows' for just that moment (without its menu, or Windows' buttons would show
/// through the page).
fn animated(hwnd: HWND, on: bool) {
    if on && crate::motion::reduced() {
        return;
    }
    unsafe {
        let was = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let (bar, menu) = (WS_CAPTION.0 as isize, WS_SYSMENU.0 as isize);
        let style = if on { (was | bar) & !menu } else { (was & !bar) | menu };
        if style != was {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

/// Sends a picture of the window off from `place`, or back into it. Only with liquid glass; False
/// if it doesn't.
fn moves(hwnd: HWND, place: Option<RECT>, opening: bool) -> bool {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
    let Some(place) = place.filter(|r| !crate::motion::reduced() && soft_look() && unsafe { !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_invalid() }) else { return false };
    let Some((engine, picture, dark, s)) = with(|s| {
        // It's the window that comes in, so its page is there already.
        if s.motion.entered.take().is_some() {
            s.draw();
        }
        s.picture().ok().map(|p| (s.gfx.engine(), p, s.dark, s.s))
    }).flatten() else { return false };
    grow::start(&engine, hwnd, &picture, dark, s, place, opening)
}

/// Maximizes the window or puts it back (`command`) with a picture of it doing the moving. False if
/// it can't.
fn zooms(hwnd: HWND, command: usize) -> bool {
    grow::stop();
    let dock = crate::dock::restore_spot(hwnd).map_or(HWND::default(), |(_, dock)| dock);
    // As the screen shows it, glass and all. Something over it: as it draws itself.
    let seen = crate::snapshot::screen_frame(hwnd, dock);
    if let Some(look) = &seen { on_screen(hwnd, look); }
    let Some((engine, picture, at, dark, s)) = with(|s| {
        let mut client = RECT::default();
        let mut whole = RECT::default();
        unsafe {
            GetClientRect(hwnd, &mut client).ok()?;
            GetWindowRect(hwnd, &mut whole).ok()?;
        }
        let copy = seen.and_then(|f| s.gfx.image_surface(&f.pixels, f.w, f.h).ok().map(|p| (p, f.inset)));
        let (picture, (l, t, r, b)) = copy.or_else(|| s.picture().ok().map(|p| (p, borders(hwnd, client))))?;
        let at = RECT { left: whole.left + l, top: whole.top + t, right: whole.right - r, bottom: whole.bottom - b };
        Some((s.gfx.engine(), picture, at, s.dark, s.s))
    }).flatten() else { return false };
    grow::zoom(&engine, hwnd, &picture, at, dark, s, command)
}

pub fn diagnostics_changed() {
    with(|s| s.draw());
}

/// The config file changed (from here, the dock's menu, or an editor): show the new values.
/// Another language: the letters are set up anew (the next drawing measures them again).
pub fn language_changed() {
    with(|s| s.art.fonts = None);
}

pub fn theme_changed() {
    crate::snapshot::forget_own_look();
    with(|s| {
        s.flat = None;
        (s.dark, s.accent) = theme();
        let _ = s.prepare_samples();
        apply_window_theme(s.hwnd, s.dark);
        s.draw();
    });
}

/// An app's icon may have loaded or changed: the previews show one of them.
pub fn icons_changed() {
    with(|s| {
        if s.art.example.update(&s.document.cfg.pinned) {
            let _ = s.prepare_samples();
            s.draw();
        }
    });
}

pub fn preview_active() -> bool {
    WIN.with(|w| w.try_borrow().map_or(true, |w| w.as_ref().is_some_and(|s|
        s.input.dragging.is_some() || s.motion.slider.is_some())))
}

pub fn config_changed() {
    with(|s| {
        if s.input.dragging.is_some() || s.motion.slider.is_some() {
            return;
        }
        let was = std::mem::take(&mut s.document.cfg.appearance);
        (s.document.cfg, s.document.revision) = Config::load();
        if s.document.cfg.appearance != was {
            crate::snapshot::forget_own_look();
            s.flat = None;
        }
        s.document.saved_cfg = s.document.cfg.clone();
        (s.dark, s.accent) = theme();
        apply_window_theme(s.hwnd, s.dark);
        if s.art.example.update(&s.document.cfg.pinned) || s.art.sample_dark != icon_theme().0 { let _ = s.prepare_samples(); }
        s.startup = crate::dock::startup_enabled();
        s.displays = display_names();
        s.draw();
        s.start_anim();
    });
}

/// How far `client`, what the window draws on, lies inside the window's edges: left, top, right
/// and bottom.
fn borders(hwnd: HWND, client: RECT) -> (i32, i32, i32, i32) {
    let mut at = [POINT { x: client.left, y: client.top }, POINT { x: client.right, y: client.bottom }];
    let mut whole = RECT::default();
    unsafe {
        windows::Win32::Graphics::Gdi::MapWindowPoints(hwnd, None, &mut at);
        if GetWindowRect(hwnd, &mut whole).is_err() { return (0, 0, 0, 0); }
    }
    // (A mirrored window counts across from the right.)
    let (left, right) = (at[0].x.min(at[1].x), at[0].x.max(at[1].x));
    (left - whole.left, at[0].y - whole.top, whole.right - right, whole.bottom - at[1].y)
}

fn display_names() -> Vec<String> {
    crate::dock::list_displays()
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let main = if d.primary { crate::lang::t(", main") } else { "" };
            crate::lang::tf("Display {} ({} x {}{main})", &[&(i + 1), &(d.rect.right - d.rect.left), &(d.rect.bottom - d.rect.top), &(main)])
        })
        .collect()
}

fn create(engine: &Rc<Engine>) -> Option<Settings> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockSettings"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // The app's icon, built into the program (see build.rs), for the title bar and taskbar.
            hIcon: LoadIconW(HINSTANCE(instance.0), PCWSTR(1 as *const u16)).unwrap_or_default(),
            ..Default::default()
        });
        let dpi = GetDpiForSystem() as f32 / 96.0;
        let mut wa = RECT::default();
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut wa as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        let (w, h) = (((1040.0 * dpi) as i32).min(wa.right - wa.left), ((720.0 * dpi) as i32).min(wa.bottom - wa.top));
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            w!("HarborDockSettings"),
            w!("Not Another Dock Settings"),
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            wa.left + (wa.right - wa.left - w) / 2,
            wa.top + (wa.bottom - wa.top - h) / 2,
            w,
            h,
            None,
            None,
            HINSTANCE(instance.0),
            None,
        )
        .ok()?;
        let (dark, accent) = theme();
        let (cfg, revision) = Config::load();
        let backdrop = SettingsBackdrop::apply(hwnd, &cfg, dark);
        apply_window_theme(hwnd, dark);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let gfx = Gfx::new(engine, hwnd).ok()?;
        let canvas = Canvas::new(&gfx, 1.0, 1.0).ok()?;
        gfx.root.Children().ok()?.InsertAtTop(&canvas.stage).ok()?;
        let dwrite = gfx.dwrite();
        Some(Settings {
            backdrop,
            wallpaper: None,
            hwnd,
            gfx,
            startup: crate::dock::startup_enabled(),
            displays: display_names(),
            w: 0.0,
            h: 0.0,
            inset: (0, 0, 0, 0),
            flat: None,
            s: dpi,
            dark,
            accent,
            document: SettingsDocument::new(cfg, revision),
            navigation: Navigation {
                page: 0,
                sub: Some(first_tab(0)),
                parent_scroll: 0.0,
                slide: 0.0,
                scroll: 0.0,
                scroll_to: 0.0,
                max_scroll: 0.0,
                content_h: 0.0,
                past: Vec::new(),
                future: Vec::new(),
                query: String::new(),
                flash: None,
            },
            input: SettingsInput::default(),
            motion: SettingsMotion {
                slider: None,
                knobs: Vec::new(),
                glows: Vec::new(),
                holds: Vec::new(),
                tab: (usize::MAX, 0.0),
                wall: None,
                tab_speed: 0.0,
                entered: None,
                tab_fade: false,
                settled: 0,
                shift: None,
                frames: crate::frames::FrameClock::new(),
                anim_last: None,
                dirty: [None; 2],
                painted: Instant::now(),
            },
            rows: PageLayout::default(),
            art: SettingsArtwork {
                pictures: Pictures::default(),
                drop: Default::default(),
                walls: RefCell::default(),
                bare: RefCell::default(),
                names: RefCell::default(),
                logo: None,
                samples: Vec::new(),
                sample_dark: false,
                example: Example::default(),
                canvas,
                kind: String::new(),
                leaving: None,
                dwrite,
                fonts: None,
            },
        })
    }
}

/// What Windows' dark acrylic makes of what's behind it (blurred, BGRA): the colours stay, and
/// everything gets the same lightness. Measured off the screen.
fn dark_acrylic(behind: &[u8]) -> Vec<u8> {
    const LIGHT: f32 = 65.0;
    let mut out = behind.to_vec();
    for p in out.chunks_exact_mut(4) {
        let [b, g, r] = [p[0], p[1], p[2]].map(f32::from);
        let light = 0.11 * b + 0.59 * g + 0.30 * r;
        let tones = [b - light, g - light, r - light];
        // (A strong colour is toned down rather than cut off.)
        let least = tones.iter().copied().fold(0.0, f32::min);
        let keep = if LIGHT + least < 0.0 { LIGHT / -least } else { 1.0 };
        for (to, tone) in p.iter_mut().zip(tones) {
            *to = (LIGHT + tone * keep).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

#[test]
fn dark_acrylic_keeps_the_colour_and_evens_out_the_light() {
    let light = |p: &[u8]| 0.11 * p[0] as f32 + 0.59 * p[1] as f32 + 0.30 * p[2] as f32;
    let out = dark_acrylic(&[88, 31, 46, 255, 255, 255, 255, 255, 200, 40, 250, 255, 0, 0, 0, 255]);
    for p in out.chunks_exact(4) {
        assert!((light(p) - 65.0).abs() < 2.0 && p[3] == 255, "{p:?}");
    }
    assert!(out[0] > out[2] && out[2] > out[1], "purple stays purple");
    assert_eq!(out[4..7], [65, 65, 65]);
}

/// The one colour behind the sidebar in `look`, a copy of the window off the screen with `over`
/// (and how much of it) laid on it: what Windows shows where it can't blur, or has been told not
/// to. None: there's more than one colour, so it's what's behind the window.
fn one_colour(look: &crate::snapshot::Snap, s: f32, over: ([u8; 3], f32)) -> Option<[f32; 3]> {
    let (w, h) = (look.w as usize, look.h as usize);
    // (Down the sidebar's edge, past its rows, and clear of the window's round corners.)
    let (x, top, bottom) = ((4.0 * s) as usize, (16.0 * s) as usize, h.saturating_sub((16.0 * s) as usize));
    if x >= w || top >= bottom || over.1 > 0.95 { return None; }
    let (mut low, mut high, mut sum) = ([255u8; 3], [0u8; 3], [0f32; 3]);
    for y in top..bottom {
        let p = look.pixels.get((y * w + x) * 4..)?.first_chunk::<3>()?;
        for i in 0..3 {
            (low[i], high[i]) = (low[i].min(p[i]), high[i].max(p[i]));
            sum[i] += p[i] as f32;
        }
    }
    let even = (0..3).all(|i| high[i] - low[i] <= 4);
    let n = (bottom - top) as f32;
    even.then(|| std::array::from_fn(|i| ((sum[2 - i] / n - over.0[i] as f32 * over.1) / (1.0 - over.1) / 255.0).clamp(0.0, 1.0)))
}

#[test]
fn a_window_without_blur_is_told_by_its_one_colour() {
    let look = |f: fn(usize) -> u8| crate::snapshot::Snap {
        pixels: (0..100 * 200).flat_map(|i| [f(i / 100), 40, 60, 255]).collect(),
        w: 100, h: 200, taken: Instant::now(), inset: (0, 0, 0, 0), dark: true, no_border: true, shadow: true,
    };
    let [r, g, b] = one_colour(&look(|_| 20), 1.0, ([60, 40, 20], 0.5)).unwrap();
    assert!((r * 255.0 - 60.0).abs() < 0.6 && (g * 255.0 - 40.0).abs() < 0.6 && (b * 255.0 - 20.0).abs() < 0.6);
    assert!(one_colour(&look(|y| y as u8), 1.0, ([0; 3], 0.5)).is_none());
}

struct SettingsBackdrop {
    material: DWM_SYSTEMBACKDROP_TYPE,
    available: bool,
    surface: D2D1_COLOR_F,
    sidebar_alpha: f32,
}

impl SettingsBackdrop {
    fn new(cfg: &Config, dark: bool) -> Self {
        let glass = cfg.glass();
        let material = if glass.mica { DWMSBT_MAINWINDOW }
            else if glass.blur { DWMSBT_TRANSIENTWINDOW }
            else { DWMSBT_NONE };
        let (r, g, b, a) = glass.tint;
        // A fixed dock tint must not invert the Windows app palette. Retain
        // its opacity and use a neutral surface when the two disagree.
        let rgb = if glass.light == dark {
            if dark { [0.10, 0.10, 0.12] } else { [0.96, 0.96, 0.97] }
        } else { [r, g, b].map(|v| v as f32 / 255.0) };
        let opacity = if material == DWMSBT_NONE { 1.0 }
            else if glass.mica { 0.08 }
            else if glass.grain { 0.04 }
            else { (a as f32 / 255.0).clamp(0.12, 0.90) };
        if glass.liquid {
            let (surface, sidebar_alpha) = soft::surface(dark);
            return Self { material, available: true, surface, sidebar_alpha };
        }
        Self { material, available: true, surface: rgba(rgb[0], rgb[1], rgb[2], opacity),
            sidebar_alpha: if material == DWMSBT_NONE { 1.0 } else { opacity * 0.75 } }
    }

    fn apply(hwnd: HWND, cfg: &Config, dark: bool) -> Self {
        let mut next = Self::new(cfg, dark);
        unsafe {
            let margins = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            next.available = DwmExtendFrameIntoClientArea(hwnd, &margins).is_ok()
                && DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &next.material as *const _ as *const _, 4).is_ok();
        }
        next
    }
}

fn sidebar_rgb(dark: bool) -> [u8; 3] {
    if dark { [36, 29, 39] } else { [242, 239, 244] }
}

pub(crate) fn apply_window_theme(hwnd: HWND, dark: bool) {
    let v = BOOL(dark as i32);
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as *const _, 4);
    }
}

/// What the pages are built from: the settings, plus what Windows says (start with Windows,
/// the displays). Kept apart from the window so the pages can be checked in tests.
struct View<'a> {
    cfg: &'a Config,
    startup: bool,
    displays: &'a [String],
}

impl View<'_> {
    fn get_bool(&self, key: &str) -> bool {
        let c = &self.cfg;
        match key {
            "wp_daily" => crate::wallpapers::daily(),
            "show_widget_labels" => c.labels.show_widget_labels,
            "show_status_labels" => c.labels.show_status_labels,
            "show_labels" => c.labels.show_labels,
            "search_calculator" => c.search.calculator,
            "search_units" => c.search.units,
            "search_custom" => c.search.custom,
            "search_learning" => c.search.learning,
            "search_file_learning" => c.search.file_learning,
            "search_frequent" => c.search.frequent,
            "search_apps" => c.search.apps,
            "search_app_icons" => c.search.app_icons,

            "search_settings" => c.search.settings,
            "search_files" => c.search.files,
            "search_work" => c.search.work,
            "search_contents" => c.search.contents,
            "reserve_space" => c.layout.reserve_space,
            "hover_glide" => c.animation.hover_glide,
            "auto_hide" => c.behavior.auto_hide,
            "smart_hide" => c.behavior.smart_hide,
            "hide_in_fullscreen" => c.behavior.hide_in_fullscreen,
            "show_running_apps" => c.behavior.show_running_apps,
            "drag_to_pin" => c.behavior.drag_to_pin,
            "recycle_bin" => c.behavior.recycle_bin,
            "memory_only_previews" => c.previews.memory_only_previews,
            "window_previews" => c.previews.window_previews,
            "end_task" => c.previews.end_task,
            "startup" => self.startup,
            "status_area" => c.status.status_area,
            "clock_seconds" => c.status.clock_seconds,
            "bar_search" => c.top_bar.search,
            "bar_window_menu" => c.top_bar.window_menu,
            "bar_match" => c.top_bar.match_window,
            "bar_date" => c.top_bar.date,
            "bar_language" => c.top_bar.language,
            "keyboard_language" => c.status.keyboard_language,
            "stack_status_icons" => c.status.stack_status_icons,
            "native_tray_menus" => c.status.native_tray_menus,
            "own_popups" => c.status.own_popups,
            "now_playing" => c.widgets.now_playing,
            "now_playing_art" => c.widgets.now_playing_art,
            "now_playing_controls" => c.widgets.now_playing_controls,
            "now_playing_bar" => c.widgets.now_playing_bar,
            "now_playing_volume" => c.widgets.now_playing_volume,
            "steady_blur" => c.appearance.steady_blur,
            "top_bar" => c.appearance.top_bar,
            "show_in_recordings" => c.behavior.show_in_recordings,
            "now_playing_paused" => c.widgets.now_playing_paused,
            "now_playing_app_icon" => c.widgets.now_playing_app_icon,
            "weather" => c.widgets.weather,
            "weather_fahrenheit" => c.widgets.weather_fahrenheit,
            "resources" => c.widgets.resources,
            "resources_cpu" => c.widgets.resources_cpu,
            "resources_memory" => c.widgets.resources_memory,
            "resources_gpu" => c.widgets.resources_gpu,
            "resources_network" => c.widgets.resources_network,
            "stocks" => c.widgets.stocks,
            "battery_hub" => c.widgets.battery_hub,
            k if k.starts_with("battery_show:") => crate::widgets::battery::seen().iter().any(|d| k[13..] == d.id && crate::widgets::battery::shown(d, &c.widgets)),
            "battery_hub_hidden" => c.widgets.battery_hub_hidden,
            "battery_motion" => c.widgets.battery_motion,
            "stocks_scroll" => c.widgets.stocks_scroll,
            "steam_downloads" => c.widgets.steam_downloads,
            "downloads_browsers" => c.widgets.downloads_browsers,
            "codex_usage" => c.widgets.codex_usage,
            "claude_usage" => c.widgets.claude_usage,
            "claude_usage_signin" => c.widgets.claude_usage_signin,
            "preview_title_bold" => c.previews.preview_title_bold,
            "hide_taskbar" => c.behavior.hide_taskbar,
            "magic_lamp" => c.animation.magic_lamp,
            "liquid_follow" => c.appearance.liquid_follow,
            "liquid_same" => c.appearance.liquid_same,
            "oled_care" => c.behavior.oled_care,
            "auto_update" => c.behavior.auto_update,
            "bounce_on_launch" => c.animation.bounce_on_launch,
            "only_this_display_apps" => c.layout.only_this_display_apps,
            "qs_brightness" => c.status.qs_brightness,
            "qs_brightness_all" => c.status.qs_brightness_all,
            "qs_volume" => c.status.qs_volume,
            "qs_mic" => c.status.qs_mic,
            "qs_devices" => c.status.qs_devices,
            "qs_battery" => c.status.qs_battery,
            "reduce_motion" => c.animation.reduce_motion,
            _ => false,
        }
    }

    fn get_num(&self, key: &str) -> f32 {
        let c = &self.cfg;
        match key {
            "icon_size" => c.layout.icon_size,
            "preview_title_size" => c.previews.preview_title_size,
            // (A slider of one part's: what it has of its own, or the dock's.)
            k if k.starts_with("liquid_") && k.contains(':') => {
                let (setting, part) = k.split_once(':').unwrap_or((k, ""));
                let part = if part == "widgets" { "panel" } else { part };
                let own = c.appearance.liquid_parts.get(part).copied().unwrap_or_default();
                match setting {
                    "liquid_bend" => own.bend.unwrap_or(c.appearance.liquid_bend),
                    "liquid_blur" => own.blur.unwrap_or(c.appearance.liquid_blur),
                    "liquid_vivid" => own.vivid.unwrap_or(c.appearance.liquid_vivid),
                    "liquid_rim" => own.rim.unwrap_or(c.appearance.liquid_rim),
                    _ => own.dark.unwrap_or(c.appearance.liquid_dark),
                }
            }
            "liquid_blur" => c.appearance.liquid_blur,
            "liquid_vivid" => c.appearance.liquid_vivid,
            "liquid_bend" => c.appearance.liquid_bend,
            "liquid_rim" => c.appearance.liquid_rim,
            "liquid_dark" => c.appearance.liquid_dark,
            "magnification" => c.layout.magnification,
            "magnify_range" => c.layout.magnify_range,
            "corner_radius" => c.layout.corner_radius,
            "spacing" => c.layout.spacing,
            "pill_spacing" => c.layout.pill_spacing,
            "bottom_margin" => c.layout.bottom_margin,
            "animation_ms" => c.animation.animation_ms as f32,
            "search_limit" => c.search.limit as f32,
            "auto_hide_delay_ms" => c.behavior.auto_hide_delay_ms as f32,
            "app_label_delay_ms" => c.labels.app_label_delay_ms as f32,
            "widget_label_delay_ms" => c.labels.widget_label_delay_ms as f32,
            "tip_delay_ms" => c.labels.tip_delay_ms as f32,
            "anim_speed" => c.animation.anim_speed,
            "popup_speed" => c.animation.popup_speed,
            "lamp_speed" => c.animation.lamp_speed,
            "preview_speed" => c.animation.preview_speed,
            "padding" => c.layout.padding,
            "background_opacity" => (c.glass().tint.3 as f32 * 100.0 / 255.0).round(),
            k if k.starts_with("width:") && c.layout.dock_edge.side() => c.widgets.side_widget_forms.get(&k[6..]).copied().unwrap_or(1).clamp(1, 3) as f32,
            k if k.starts_with("width:") => {
                let (auto, widest) = width_ends(&k[6..]);
                c.widgets.widget_widths.get(&k[6..]).map_or(auto, |w| w.clamp(auto + 2.0, widest.max(auto + 2.0)))
            }
            _ => 0.0,
        }
    }

    fn get_text(&self, key: &str) -> String {
        match key {
            "addon_name" => self.cfg.search.addon_name.clone(),
            "addon_keyword" => self.cfg.search.addon_keyword.clone(),
            "addon_url" => self.cfg.search.addon_url.clone(),
            "search_sync_folder" => self.cfg.search.sync_folder.clone(),
            "weather_city" => self.cfg.widgets.weather_city.clone(),
            "clock_search" => crate::calendar::cities::search_now().words,
            "stocks_symbols" => self.cfg.widgets.stocks_symbols.clone(),
            "calendar_links" => self.cfg.widgets.calendar_links.clone(),
            k if k.starts_with("battery_name:") => self.cfg.widgets.battery_names.get(&k[13..]).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn get_choice(&self, key: &str) -> String {
        let c = &self.cfg;
        match key {
            "clock_small" => c.widgets.clock_small_city.clone(),
            "liquid_part" => pages::glass_part().into(),
            k if k.starts_with("clock_city_") => "keep".into(),
            "wp_from" => if crate::wallpapers::page().from_saved { "saved" } else { "all" }.into(),
            "search_mode" => if c.search.floating {"floating"} else if c.search.whole_dock {"whole"} else {"dock"}.into(),
            "dock_edge" => c.layout.dock_edge.key().into(),
            "search_shortcut" => c.search.shortcut.clone(),
            "language" => if c.behavior.language.is_empty() { "system".into() } else { c.behavior.language.clone() },
            "icon_shape" => crate::gfx::IconShape::from_setting(&c.appearance.icon_shape).setting().into(),
            "icon_style" => {
                let st = c.effective_icon_style();
                crate::gfx::IconStyle::ALL.iter().find(|s| s.0 == st).map_or("flat", |s| s.1).into()
            }
            "icon_tint" => crate::gfx::IconTint::from_setting(&c.appearance.icon_tint).setting().into(),
            "indicator_color" => preset(&MARK_COLORS, &c.appearance.indicator_color),
            "bar_style" => c.top_bar.style.clone(),
            "bar_size" => c.top_bar.size.clone(),
            "bar_icon" => c.top_bar.icon.clone(),
            _ if key.starts_with("bar:") => c.top_bar.widget(&key[4..]).into(),
            "lamp_style" => if c.animation.lamp_style.trim().eq_ignore_ascii_case("genie") { "genie".into() } else { "scale".into() },
            "indicator_style" => match c.appearance.indicator_style.trim().to_lowercase().as_str() {
                "line" | "bar" => "line".into(),
                "none" | "off" | "hidden" => "none".into(),
                _ => "dot".into(),
            },
            // A colour preset is still that preset at another opacity.
            "background" => {
                let rgb = |v: &str| {
                    let v = v.trim();
                    if v.starts_with('#') { v.get(..7).unwrap_or(v).to_ascii_uppercase() } else { v.to_ascii_lowercase() }
                };
                match BACKGROUNDS.iter().find(|b| rgb(b.2) == rgb(&c.appearance.background_color)).map(|b| b.0) {
                    Some("dark" | "light") => "system",
                    Some(id) => id,
                    None => "custom",
                }.into()
            }
            "widget_style" => crate::config::WidgetStyle::from_key(&c.widgets.widget_style).key().into(),
            "liquid_widgets" => if c.liquid_colour() { "color" } else { "glass" }.into(),
            "startup_mode" => crate::startup::mode(),
            "glass_theme" => c.glass_mode().into(),
            "icon_theme" => match c.appearance.icon_theme.trim().to_ascii_lowercase().as_str() {
                "light" => "light".into(),
                "dark" => "dark".into(),
                _ => "auto".into(),
            },
            "display" => {
                let d = c.layout.display.trim().to_lowercase();
                if d == "all" || d.parse::<usize>().is_ok_and(|n| n >= 1 && n <= self.displays.len()) { d } else { "main".into() }
            }
            _ => String::new(),
        }
    }

    /// How setting `key` is set now, as its row shows it: a drop-down's choice, a slider's value.
    fn shown(&self, sections: &[Section], key: &str) -> String {
        let Some(r) = sections.iter().flat_map(|s| s.rows.iter()).find(|r| r.key == key) else { return String::new() };
        match &r.kind {
            Kind::Choice(options) => {
                let cur = self.get_choice(key);
                options.iter().find(|o| o.0 == cur).map_or(cur, |o| o.1.clone())
            }
            Kind::Slider { unit, decimals, .. } => {
                let v = self.get_num(key);
                if key.starts_with("width:") && v <= 3. { [crate::lang::t("Compact"), crate::lang::t("Standard"), crate::lang::t("Expanded")][(v as usize).clamp(1, 3)-1].to_string() } else if key.starts_with("width:") && v <= width_ends(&key[6..]).0 + 0.5 { crate::lang::t("Auto").into() } else { format!("{v:.prec$}{unit}", prec = *decimals) }
            }
            Kind::Toggle => if self.get_bool(key) { crate::lang::t("On") } else { crate::lang::t("Off") }.into(),
            Kind::Text(_) => self.get_text(key),
            _ => String::new(),
        }
    }

    /// The parts of `parts` that are switched on, joined with " · " (or `none` if none is).
    fn list(parts: &[(bool, &str)], none: &str) -> String {
        let on: Vec<&str> = parts.iter().filter(|p| p.0).map(|p| p.1).collect();
        if on.is_empty() { none.into() } else { on.join(" · ") }
    }
}

mod pages;

/// A setting found by the search box: where it lives, and its row.
struct Found {
    page: usize,
    card: Option<usize>,
    key: &'static str,
    icon: &'static str,
    title: String,
    /// "Page › Card".
    place: String,
}

/// The settings whose name (or, after those, description) has every word of `query`.
fn search(v: &View, query: &str) -> Vec<Found> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let has_all = |t: &str| {
        let t = t.to_lowercase();
        words.iter().all(|w| t.contains(w.as_str()))
    };
    let mut found: Vec<(u8, Found)> = Vec::new();
    for p in 0..PAGES.len() {
        let page = v.page(p);
        let mut groups: Vec<(Option<usize>, String, Vec<Section>)> = vec![(None, crate::lang::t(PAGES[p].1).to_string(), page.sections)];
        for (k, c) in page.cards.into_iter().enumerate() {
            groups.push((Some(k), format!("{} › {}", crate::lang::t(PAGES[p].1), c.title), c.sections));
        }
        for (card, place, sections) in groups {
            for r in sections.into_iter().flat_map(|s| s.rows) {
                if matches!(r.kind, Kind::Note | Kind::Wall(_)) {
                    continue;
                }
                let exact = r.title.trim().eq_ignore_ascii_case(query.trim());
                let rank = if exact {
                    0
                } else if has_all(&r.title) {
                    2
                } else if has_all(&format!("{} {}", r.title, r.desc)) {
                    4
                } else {
                    continue;
                };
                found.push((rank + !r.enabled as u8, Found { page: p, card, key: r.key, icon: r.icon, title: r.title, place: place.clone() }));
            }
        }
    }
    // Stable: in page order within each rank (an exact name first, then names, then
    // descriptions; greyed-out settings after the ones you can change).
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}

impl Settings {
    // ------------------------------------------------------------------ values

    fn view(&self) -> View<'_> {
        View { cfg: &self.document.cfg, startup: self.startup, displays: &self.displays }
    }

    fn get_bool(&self, key: &str) -> bool {
        self.view().get_bool(key)
    }

    fn get_num(&self, key: &str) -> f32 {
        self.view().get_num(key)
    }

    fn get_text(&self, key: &str) -> String {
        if key == "search" {
            return self.navigation.query.clone();
        }
        self.view().get_text(key)
    }

    fn get_choice(&self, key: &str) -> String {
        self.view().get_choice(key)
    }

    fn set_bool(&mut self, key: &str, v: bool) {
        if key == "wp_daily" {
            crate::wallpapers::set_daily(v);
            return;
        }
        let c = &mut self.document.cfg;
        match key {
            "show_widget_labels" => c.labels.show_widget_labels = v,
            "show_status_labels" => c.labels.show_status_labels = v,
            "show_labels" => c.labels.show_labels = v,
            "search_calculator" => c.search.calculator = v,
            "search_units" => c.search.units = v,
            "search_custom" => c.search.custom = v,
            "search_learning" => c.search.learning = v,
            "search_file_learning" => c.search.file_learning = v,
            "search_frequent" => c.search.frequent = v,
            "search_apps" => c.search.apps = v,
            "search_app_icons" => c.search.app_icons = v,

            "search_settings" => c.search.settings = v,
            "search_files" => c.search.files = v,
            "search_work" => c.search.work = v,
            "search_contents" => c.search.contents = v,
            "reserve_space" => c.set_reserved(v),
            "hover_glide" => c.animation.hover_glide = v,
            "auto_hide" => c.set_auto_hide(v),
            "smart_hide" => c.behavior.smart_hide = v,
            "hide_in_fullscreen" => c.behavior.hide_in_fullscreen = v,
            "show_running_apps" => c.behavior.show_running_apps = v,
            "drag_to_pin" => c.behavior.drag_to_pin = v,
            "recycle_bin" => c.behavior.recycle_bin = v,
            "memory_only_previews" => c.previews.memory_only_previews = v,
            "window_previews" => c.previews.window_previews = v,
            "end_task" => c.previews.end_task = v,
            "status_area" => c.status.status_area = v,
            "clock_seconds" => c.status.clock_seconds = v,
            "bar_search" => c.top_bar.search = v,
            "bar_window_menu" => c.top_bar.window_menu = v,
            "bar_match" => c.top_bar.match_window = v,
            "bar_date" => c.top_bar.date = v,
            "bar_language" => c.top_bar.language = v,
            "keyboard_language" => c.status.keyboard_language = v,
            "stack_status_icons" => c.status.stack_status_icons = v,
            "native_tray_menus" => c.status.native_tray_menus = v,
            "own_popups" => c.status.own_popups = v,
            "now_playing" => c.widgets.now_playing = v,
            "now_playing_art" => c.widgets.now_playing_art = v,
            "now_playing_controls" => c.widgets.now_playing_controls = v,
            "now_playing_bar" => c.widgets.now_playing_bar = v,
            "now_playing_volume" => c.widgets.now_playing_volume = v,
            "steady_blur" => c.appearance.steady_blur = v,
            "top_bar" => c.appearance.top_bar = v,
            "show_in_recordings" => c.behavior.show_in_recordings = v,
            "now_playing_paused" => c.widgets.now_playing_paused = v,
            "now_playing_app_icon" => c.widgets.now_playing_app_icon = v,
            "weather" => c.widgets.weather = v,
            "weather_fahrenheit" => c.widgets.weather_fahrenheit = v,
            "resources" => c.widgets.resources = v,
            "resources_cpu" => c.widgets.resources_cpu = v,
            "resources_memory" => c.widgets.resources_memory = v,
            "resources_gpu" => c.widgets.resources_gpu = v,
            "resources_network" => c.widgets.resources_network = v,
            "stocks" => c.widgets.stocks = v,
            "battery_hub" => c.widgets.battery_hub = v,
            k if k.starts_with("battery_show:") => { c.widgets.battery_shown.insert(k[13..].to_string(), v); }
            "battery_hub_hidden" => c.widgets.battery_hub_hidden = v,
            "battery_motion" => c.widgets.battery_motion = v,
            "stocks_scroll" => c.widgets.stocks_scroll = v,
            "steam_downloads" => c.widgets.steam_downloads = v,
            "downloads_browsers" => c.widgets.downloads_browsers = v,
            "codex_usage" => c.widgets.codex_usage = v,
            "claude_usage" => c.widgets.claude_usage = v,
            "claude_usage_signin" => c.widgets.claude_usage_signin = v,
            "preview_title_bold" => c.previews.preview_title_bold = v,
            "hide_taskbar" => c.behavior.hide_taskbar = v,
            "magic_lamp" => c.animation.magic_lamp = v,
            "liquid_follow" => c.appearance.liquid_follow = v,
            "liquid_same" => c.appearance.liquid_same = v,
            "oled_care" => c.behavior.oled_care = v,
            "auto_update" => c.behavior.auto_update = v,
            "bounce_on_launch" => c.animation.bounce_on_launch = v,
            "only_this_display_apps" => c.layout.only_this_display_apps = v,
            "reduce_motion" => c.animation.reduce_motion = v,
            "qs_brightness" => c.status.qs_brightness = v,
            "qs_brightness_all" => c.status.qs_brightness_all = v,
            "qs_volume" => c.status.qs_volume = v,
            "qs_mic" => c.status.qs_mic = v,
            "qs_devices" => c.status.qs_devices = v,
            "qs_battery" => c.status.qs_battery = v,
            "startup" => {
                crate::dock::set_startup(v);
                // As it is now (unchanged if the last change is still being made).
                self.startup = crate::dock::startup_enabled();
                return;
            }
            _ => return,
        }
        self.save();
    }

    fn set_num(&mut self, key: &'static str, target: f32, step: f32) {
        let value = self.slider_value(key);
        Self::write_num(&mut self.document.cfg, key, target);
        self.motion.slider = Some(SliderMotion { key, value, target, step });
        self.start_anim();
    }

    fn slider_value(&self, key: &str) -> f32 {
        self.motion.slider.filter(|s| s.key == key).map_or_else(|| self.get_num(key), |s| s.value)
    }

    fn write_num(c: &mut Config, key: &str, v: f32) {
        match key {
            // A widget's width (dock pixels at 100%); at the left end, back to fitting what it shows.
            k if k.starts_with("width:") => {
                if c.layout.dock_edge.side() {
                    c.widgets.side_widget_forms.insert(k[6..].to_string(), v.round().clamp(1., 3.) as u8);
                } else {
                c.widgets.widget_forms.remove(&k[6..]);
                if v <= width_ends(&k[6..]).0 + 0.5 {
                    c.widgets.widget_widths.remove(&k[6..]);
                } else {
                    c.widgets.widget_widths.insert(k[6..].to_string(), v);
                    crate::widgets::size_first(&mut c.widgets.widget_priority, &k[6..]);
                }
                }
            }
            "icon_size" => c.layout.icon_size = v,
            "preview_title_size" => c.previews.preview_title_size = v,
            k if k.starts_with("liquid_") && k.contains(':') => {
                let (setting, part) = k.split_once(':').unwrap_or((k, ""));
                let keys: &[&str] = if part == "widgets" { &["panel", "top_bar", "desktop"] } else { std::slice::from_ref(&part) };
                for key in keys {
                    let own = c.appearance.liquid_parts.entry(key.to_string()).or_default();
                    *match setting {
                        "liquid_bend" => &mut own.bend,
                        "liquid_blur" => &mut own.blur,
                        "liquid_vivid" => &mut own.vivid,
                        "liquid_rim" => &mut own.rim,
                        _ => &mut own.dark,
                    } = Some(v);
                }
            }
            "liquid_blur" => c.appearance.liquid_blur = v,
            "liquid_vivid" => c.appearance.liquid_vivid = v,
            "liquid_bend" => c.appearance.liquid_bend = v,
            "liquid_rim" => c.appearance.liquid_rim = v,
            "liquid_dark" => c.appearance.liquid_dark = v,
            "magnification" => c.layout.magnification = v,
            "magnify_range" => c.layout.magnify_range = v,
            "corner_radius" => c.layout.corner_radius = v,
            "spacing" => c.layout.spacing = v,
            "pill_spacing" => c.layout.pill_spacing = v,
            "bottom_margin" => c.layout.bottom_margin = v,
            "animation_ms" => c.animation.animation_ms = v as u32,
            "search_limit" => c.search.limit = v as u32,
            "auto_hide_delay_ms" => c.behavior.auto_hide_delay_ms = v as u32,
            "app_label_delay_ms" => c.labels.app_label_delay_ms = v as u32,
            "widget_label_delay_ms" => c.labels.widget_label_delay_ms = v as u32,
            "tip_delay_ms" => c.labels.tip_delay_ms = v as u32,
            "anim_speed" => c.animation.anim_speed = v,
            "popup_speed" => c.animation.popup_speed = v,
            "lamp_speed" => c.animation.lamp_speed = v,
            "preview_speed" => c.animation.preview_speed = v,
            "padding" => c.layout.padding = v,
            "background_opacity" => {
                if c.appearance.background_color.eq_ignore_ascii_case("system") {
                    c.appearance.glass_theme = c.glass_mode().into();
                    c.appearance.background_color = "#1C1C1E66".into();
                }
                let (r, g, b, _) = crate::config::parse_color(&c.appearance.background_color, (0x1C, 0x1C, 0x1E, 0x66));
                if c.appearance.background_color.trim().starts_with('#') {
                    c.appearance.background_color = format!("#{r:02X}{g:02X}{b:02X}{:02X}", (v.clamp(0.0, 100.0) * 2.55).round() as u8);
                }
            }
            _ => {}
        }
    }

    fn set_text(&mut self, key: &str, v: &str) {
        if key == "search" {
            self.navigation.query = v.to_string();
            return;
        }
        let v = v.trim().to_string();
        match key {
            "addon_name" => self.document.cfg.search.addon_name = v,
            "addon_keyword" => self.document.cfg.search.addon_keyword = v,
            "addon_url" => self.document.cfg.search.addon_url = v,
            "search_sync_folder" => self.document.cfg.search.sync_folder = v.trim_matches('"').to_string(),
            "weather_city" => self.document.cfg.widgets.weather_city = v,
            "clock_search" => {
                // (Looked up, not saved: it's picked from what's found.)
                let hwnd = self.hwnd.0 as isize;
                crate::calendar::cities::search(&v, move || unsafe {
                    let _ = PostMessageW(HWND(hwnd as *mut _), WM_APP_CITIES, WPARAM(0), LPARAM(0));
                });
                return;
            }
            "stocks_symbols" => self.document.cfg.widgets.stocks_symbols = v,
            "calendar_links" => self.document.cfg.widgets.calendar_links = v,
            k if k.starts_with("battery_name:") => {
                let names = &mut self.document.cfg.widgets.battery_names;
                if v.is_empty() { names.remove(&k[13..]); } else { names.insert(k[13..].to_string(), v); }
            }
            _ => return,
        }
        self.save();
    }

    fn set_choice(&mut self, key: &str, v: &str) {
        if key == "wp_from" {
            crate::wallpapers::set_from_saved(v == "saved");
            return;
        }
        // (Which part the glass sliders set: the page's own, nothing to save.)
        if key == "liquid_part" {
            pages::set_glass_part(v);
            return;
        }
        match key {
            "search_mode" => {
                self.document.cfg.search.floating = v == "floating";
                self.document.cfg.search.whole_dock = v == "whole";
            }
            "dock_edge" => self.document.cfg.layout.dock_edge = match v {
                "left" => crate::config::Edge::Left, "right" => crate::config::Edge::Right,
                _ => crate::config::Edge::Bottom,
            },
            "search_shortcut" => self.document.cfg.search.shortcut = v.into(),
            "language" => self.document.cfg.behavior.language = if v == "system" { String::new() } else { v.into() },
            "icon_shape" => self.document.cfg.appearance.icon_shape = v.into(),
            "icon_style" => self.document.cfg.select_icon_style(v),
            "icon_tint" => self.document.cfg.appearance.icon_tint = v.into(),
            "indicator_style" => self.document.cfg.appearance.indicator_style = v.into(),
            "lamp_style" => self.document.cfg.animation.lamp_style = v.into(),
            "bar_style" => self.document.cfg.top_bar.style = v.into(),
            "bar_size" => self.document.cfg.top_bar.size = v.into(),
            "bar_icon" => self.document.cfg.top_bar.icon = v.into(),
            _ if key.starts_with("bar:") => {
                self.document.cfg.top_bar.widgets.insert(key[4..].into(), v.into());
            }
            "indicator_color" => {
                let Some(t) = MARK_COLORS.iter().find(|t| t.0 == v) else { return };
                self.document.cfg.appearance.indicator_color = t.2.into();
            }
            "background" => {
                let Some(b) = BACKGROUNDS.iter().find(|b| b.0 == v) else { return };
                self.document.cfg.appearance.glass_theme = self.document.cfg.glass_mode().into();
                self.document.cfg.appearance.background_color = b.2.into();
                self.document.cfg.appearance.background_blur = b.3;
            }
            "clock_small" => self.document.cfg.widgets.clock_small_city = v.into(),
            _ if key.starts_with("clock_city_") => {
                let Some(i) = CITY_ROWS.iter().position(|k| *k == key) else { return };
                if v == "change" {
                    crate::calendar::cities::change(Some(i));
                    return;
                }
                crate::calendar::cities::change(None);
                crate::calendar::cities::edit(&mut self.document.cfg.widgets, i, v);
            }
            "widget_style" => self.document.cfg.widgets.widget_style = v.into(),
            "liquid_widgets" => self.document.cfg.widgets.liquid_widgets = v.into(),
            "display" => self.document.cfg.layout.display = v.into(),
            "glass_theme" => self.document.cfg.appearance.glass_theme = v.into(),
            "icon_theme" => self.document.cfg.appearance.icon_theme = v.into(),
            "startup_mode" => {
                // Not in the settings file: it's how Windows starts the dock (see `startup`).
                crate::startup::set_mode(v);
                return;
            }
            _ => return,
        }
        self.save();
    }

    fn save(&mut self) {
        if let Err(error) = self.document.save() {
            self.motion.slider = None;
            crate::config::report_save_error(self.hwnd, &error);
        }
        crate::apply_settings_soon();
    }

    // ------------------------------------------------------------------ pages

    /// The search box's text as it is now (while typing in it too).
    fn query_now(&self) -> String {
        match &self.input.editing {
            Some(("search", t)) => t.text(),
            _ => self.navigation.query.clone(),
        }
    }

    fn sections(&self) -> Vec<Section> {
        // Searching: what's found, instead of the page.
        let query = self.query_now();
        if !query.trim().is_empty() {
            let rows: Vec<Row> = search(&self.view(), &query)
                .into_iter()
                .map(|f| row(f.key, f.icon, &f.title, &f.place, Kind::Jump { page: f.page, card: f.card }))
                .collect();
            if rows.is_empty() {
                return vec![Section { header: None, rows: vec![row("none", "\u{E721}", crate::lang::t("Nothing found"), crate::lang::t("Try another word, like \"blur\" or \"weather\""), Kind::Note)] }];
            }
            return vec![Section { header: None, rows }];
        }
        let page = self.view().page(self.navigation.page);
        // A card's own page.
        if let Some(k) = self.navigation.sub.filter(|k| *k < page.cards.len()) {
            return page.cards.into_iter().nth(k).map(|c| c.sections).unwrap_or_default();
        }
        let mut sections = Vec::new();
        if !page.cards.is_empty() {
            let rows = page
                .cards
                .iter()
                .enumerate()
                .map(|(k, c)| row(c.switch.unwrap_or("card"), c.icon, c.title, &c.summary, Kind::Open { card: k, switch: c.switch.is_some() }))
                .collect();
            sections.push(Section { header: None, rows });
        }
        sections.extend(page.sections);
        // How they all look comes before each widget.
        if let Some(k) = sections.iter().position(|s| s.rows.first().is_some_and(|r| matches!(r.key, "widget_style" | "liquid_widgets"))) {
            let style = sections.remove(k);
            sections.insert(0, style);
        }
        // Every page of settings ends with a way back to how they started.
        if self.navigation.page < 7 {
            sections.push(Section {
                header: None,
                rows: vec![row("reset", "\u{E777}", crate::lang::t("Reset this page"), crate::lang::t("Put the settings on this page back to how they started"), Kind::Button(crate::lang::t("Reset")))],
            });
        }
        sections
    }

    /// Puts the settings on the open page back to how they started (asking first).
    fn reset_page(&mut self) {
        let name = if self.navigation.page == 0 {
            let cards = self.view().page(0).cards;
            let Some(card) = cards.get(self.navigation.sub.unwrap_or(0)) else { return };
            card.title
        } else {
            crate::lang::t(PAGES[self.navigation.page].1)
        };
        let ask = HSTRING::from(crate::lang::tf("Put the {name} settings back to how they started?", &[&(name)]));
        if unsafe { MessageBoxW(self.hwnd, &ask, w!("Not Another Dock"), MB_YESNO | MB_ICONQUESTION) } != IDYES {
            return;
        }
        let d = Config::default();
        let c = &mut self.document.cfg;
        match self.navigation.page {
            0 => reset_look(c, d, name),
            6 => c.search = d.search,
            1 => {
                c.layout.reserve_space = d.layout.reserve_space;
                c.behavior.auto_hide = d.behavior.auto_hide;
                c.behavior.smart_hide = d.behavior.smart_hide;
                c.behavior.auto_hide_delay_ms = d.behavior.auto_hide_delay_ms;
                c.behavior.hide_in_fullscreen = d.behavior.hide_in_fullscreen;
                c.behavior.show_running_apps = d.behavior.show_running_apps;
                c.behavior.drag_to_pin = d.behavior.drag_to_pin;
                c.behavior.recycle_bin = d.behavior.recycle_bin;
                c.previews.window_previews = d.previews.window_previews;
                c.previews.memory_only_previews = d.previews.memory_only_previews;
                c.previews.end_task = d.previews.end_task;
                c.previews.preview_title_size = d.previews.preview_title_size;
                c.previews.preview_title_bold = d.previews.preview_title_bold;
                c.behavior.oled_care = d.behavior.oled_care;
                c.layout.display = d.layout.display.clone();
                c.layout.only_this_display_apps = d.layout.only_this_display_apps;
            }
            3 => {
                c.status.status_area = d.status.status_area;
                c.status.clock_seconds = d.status.clock_seconds;
                c.status.stack_status_icons = d.status.stack_status_icons;
                c.status.keyboard_language = d.status.keyboard_language;
                c.status.native_tray_menus = d.status.native_tray_menus;
                c.status.own_popups = d.status.own_popups;
                c.labels.show_status_labels=d.labels.show_status_labels;
                c.labels.tip_delay_ms = d.labels.tip_delay_ms;
                c.behavior.hide_taskbar = d.behavior.hide_taskbar;
            }
            2 => {
                c.animation.magic_lamp = d.animation.magic_lamp;
                c.animation.lamp_style = d.animation.lamp_style.clone();
                c.animation.bounce_on_launch = d.animation.bounce_on_launch;
                c.animation.hover_glide = d.animation.hover_glide;
                c.animation.reduce_motion = d.animation.reduce_motion;
                c.animation.animation_ms = d.animation.animation_ms;
                c.animation.anim_speed = d.animation.anim_speed;
                c.animation.popup_speed = d.animation.popup_speed;
                c.animation.lamp_speed = d.animation.lamp_speed;
                c.animation.preview_speed = d.animation.preview_speed;
            }
            4 => {
                c.status.qs_brightness = d.status.qs_brightness;
                c.status.qs_brightness_all = d.status.qs_brightness_all;
                c.status.qs_volume = d.status.qs_volume;
                c.status.qs_mic = d.status.qs_mic;
                c.status.qs_devices = d.status.qs_devices;
                c.status.qs_battery = d.status.qs_battery;
            }
            5 => {
                c.widgets.widget_style = d.widgets.widget_style.clone();
                c.widgets.liquid_widgets = d.widgets.liquid_widgets.clone();
                c.widgets.now_playing = d.widgets.now_playing;
                c.widgets.now_playing_art = d.widgets.now_playing_art;
                c.widgets.now_playing_controls = d.widgets.now_playing_controls;
                c.widgets.now_playing_bar = d.widgets.now_playing_bar;
                c.widgets.now_playing_volume = d.widgets.now_playing_volume;
                c.widgets.now_playing_paused = d.widgets.now_playing_paused;
                c.widgets.now_playing_app_icon = d.widgets.now_playing_app_icon;
                c.widgets.weather = d.widgets.weather;
                c.widgets.weather_city = d.widgets.weather_city.clone();
                c.widgets.weather_fahrenheit = d.widgets.weather_fahrenheit;
                c.widgets.resources = d.widgets.resources;
                c.widgets.resources_cpu = d.widgets.resources_cpu;
                c.widgets.resources_memory = d.widgets.resources_memory;
                c.widgets.resources_gpu = d.widgets.resources_gpu;
                c.widgets.resources_network = d.widgets.resources_network;
                c.widgets.stocks = d.widgets.stocks;
                c.widgets.stocks_symbols = d.widgets.stocks_symbols.clone();
                c.widgets.battery_hub = d.widgets.battery_hub;
                c.widgets.battery_hub_hidden = d.widgets.battery_hub_hidden;
                c.widgets.battery_names = d.widgets.battery_names.clone();
                c.widgets.battery_shown = d.widgets.battery_shown.clone();
                c.widgets.battery_motion = d.widgets.battery_motion;
                c.widgets.stocks_scroll = d.widgets.stocks_scroll;
                c.widgets.steam_downloads = d.widgets.steam_downloads;
                c.widgets.downloads_browsers = d.widgets.downloads_browsers;
                c.widgets.codex_usage = d.widgets.codex_usage;
                c.widgets.claude_usage = d.widgets.claude_usage;
                c.widgets.claude_usage_signin = d.widgets.claude_usage_signin;
                c.widgets.widget_widths = d.widgets.widget_widths.clone();
                c.widgets.widget_priority = d.widgets.widget_priority.clone();
                c.widgets.widget_first = d.widgets.widget_first.clone();
                c.widgets.widget_forms = d.widgets.widget_forms.clone();
                c.widgets.side_widget_forms = d.widgets.side_widget_forms.clone();
                c.widgets.widget_order = d.widgets.widget_order.clone();
                c.widgets.center_widgets = d.widgets.center_widgets.clone();
                c.widgets.desktop_widgets = d.widgets.desktop_widgets.clone();
                c.widgets.clock_cities = d.widgets.clock_cities.clone();
                c.widgets.clock_small_city = d.widgets.clock_small_city.clone();
                c.widgets.calendar_links = d.widgets.calendar_links.clone();
                self.input.editing = None;
            }
            _ => return,
        }
        self.save();
        self.enter_page();
    }

    // ------------------------------------------------------------------ layout

    /// The dock is liquid glass: this window has its softer look (see `soft`).
    /// The dock is liquid glass. (Asked many times for every move of the mouse: just the
    /// setting itself, not everything [`Config::glass`] works out from it.)
    fn soft(&self) -> bool {
        self.document.cfg.appearance.background_color.trim().eq_ignore_ascii_case("liquid")
    }

    /// The search box, above the pages.
    fn search_rect(&self) -> D2D_RECT_F {
        let s = self.s;
        if self.soft() {
            return rect(12.0 * s, 52.0 * s, (NAV_W - 12.0) * s, 82.0 * s);
        }
        rect(14.0 * s, 80.0 * s, (NAV_W - 14.0) * s, 114.0 * s)
    }

    fn caption_rect(&self, index: usize) -> D2D_RECT_F {
        if self.soft() {
            return soft::caption_rect(index, self.s);
        }
        let right = self.w - (2 - index) as f32 * 42.0 * self.s;
        rect(right - 42.0 * self.s, 0.0, right, 28.0 * self.s)
    }

    fn nav_rect(&self, i: usize) -> D2D_RECT_F {
        let s = self.s;
        // (`i`: the page; where it is in the list.)
        let i = NAV_ORDER.iter().position(|&p| p == i).unwrap_or(i);
        if self.soft() {
            let top = (96.0 + i as f32 * 36.0) * s;
            return rect(12.0 * s, top, (NAV_W - 12.0) * s, top + 34.0 * s);
        }
        let stride = ((self.h / s - 190.0) / (PAGES.len() - 1) as f32).clamp(34.0, 44.0);
        let mut top = (130.0 + i as f32 * stride) * s;
        if i == PAGES.len() - 1 { top = top.max(self.h - 58.0 * s); }
        rect(14.0 * s, top, (NAV_W - 14.0) * s, top + 40.0_f32.min(stride-1.) * s)
    }

    fn warm_wallpaper(&mut self) {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        unsafe {
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool()
                && self.wallpaper.as_ref().is_none_or(|(r, _)| *r != info.rcMonitor) {
                self.wallpaper = Some((info.rcMonitor, crate::mica::preload(info.rcMonitor)));
            }
        }
    }

    fn resize(&mut self) {
        self.warm_wallpaper();
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
            self.s = layout_scale(GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0, rc.right, rc.bottom);
        }
        self.inset = borders(self.hwnd, rc);
        self.w = (rc.right - rc.left).max(1) as f32;
        self.h = (rc.bottom - rc.top).max(1) as f32;
        let _ = self.art.canvas.still.Resize(SizeInt32 { Width: self.w as i32, Height: self.h as i32 });
    }

    fn ensure_fonts(&mut self) -> Result<()> {
        let soft = self.soft();
        if self.art.fonts.as_ref().is_some_and(|f| f.scale == self.s && f.soft == soft) {
            return Ok(());
        }
        let s = self.s;
        self.art.samples.clear();
        let _ = self.prepare_samples();
        let mk = |family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32| unsafe {
            self.art.dwrite.text_format(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * s, crate::lang::locale())
        };
        let text = w!("Segoe UI Variable Text");
        let icons = w!("Segoe Fluent Icons");
        self.art.fonts = Some(Fonts {
            scale: s,
            soft,
            body: mk(text, DWRITE_FONT_WEIGHT_NORMAL, if soft { 14.5 } else { 14.0 })?,
            caption: mk(text, DWRITE_FONT_WEIGHT_NORMAL, if soft { 12.5 } else { 12.0 })?,
            title: mk(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, if soft { 20.0 } else { 28.0 })?,
            section: mk(text, DWRITE_FONT_WEIGHT_SEMI_BOLD, if soft { 14.5 } else { 14.0 })?,
            nav_icon: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 16.0)?,
            card_icon: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 20.0)?,
            chevron: mk(icons, DWRITE_FONT_WEIGHT_NORMAL, 12.0)?,
        });
        Ok(())
    }

    fn measure(&self, text: &str, f: &IDWriteTextFormat, width: f32) -> f32 {
        unsafe {
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            let Ok(layout) = self.art.dwrite.text_layout(&wide(text), f, width.max(1.0), 10_000.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            m.height
        }
    }

    /// Where the rows sit: their left edge and width. In a wide window the soft look keeps them centred.
    fn column(&self) -> (f32, f32) {
        let s = self.s;
        let left = NAV_W * s + 40.0 * s;
        let room = self.w - left - 40.0 * s;
        if !self.soft() {
            return (left, room.clamp(240.0 * s, 1000.0 * s));
        }
        let width = room.clamp(240.0 * s, 760.0 * s);
        (left + ((room - width) * 0.5).max(0.0).round(), width)
    }

    fn reset_rect(&self) -> D2D_RECT_F {
        let s = self.s;
        let (left, width) = self.column();
        let right = left + width;
        if self.soft() {
            return rect(right - 124.0 * s, 30.0 * s, right, 66.0 * s);
        }
        // Its words end on the column's edge.
        let words = self.art.fonts.as_ref().map_or(84.0 * s, |f| self.text_width(self.reset_label(), &f.caption));
        rect(right - words - 28.0 * s, 30.0 * s, right + 8.0 * s, 66.0 * s)
    }

    fn reset_label(&self) -> &'static str {
        if self.navigation.page == 0 { crate::lang::t("Reset section") } else { crate::lang::t("Reset page") }
    }

    fn sample_rect(&self, card: D2D_RECT_F, style: bool, index: usize) -> D2D_RECT_F {
        let s = self.s;
        let inset = if self.soft() { soft::INSET * s } else { 0.0 };
        let left = if style { card.left + inset } else { card.right - 304.0 * s - inset };
        // (Without a card, the last one ends on the column's edge.)
        let over = if self.soft() { 0.0 } else { 4.0 * s };
        let width = (card.right - inset - left + over) / sample_count(style) as f32;
        let x = left + index as f32 * width;
        let y = if style { card.top + if self.soft() { 38.0 } else { 30.0 } * s } else { (card.top + card.bottom) * 0.5 - 18.0 * s };
        rect(x, y, x + width - 4.0 * s, y + if style { 94.0 } else { 36.0 } * s)
    }

    /// The pictures of the glass types on a card `width` wide: how many side by side,
    /// how high each is, and how many rows of them.
    fn picture_grid(&self, width: f32, count: usize) -> (usize, f32, usize) {
        let s = self.s;
        let across = if width < 600.0 * s || count <= 3 { 3 } else { count.max(4) };
        let w = (width - 2.0 * self.picture_inset() + PICTURE_GAP * s) / across as f32 - PICTURE_GAP * s;
        (across, (w * 0.62).round(), count.div_ceil(across))
    }

    /// How far in from their card's sides the pictures are: with no card drawn round them, not
    /// at all (the ring round the one that's on goes outside).
    fn picture_inset(&self) -> f32 {
        if self.soft() { 12.0 * self.s } else { 0.0 }
    }

    /// Picture `k` of `count` on `card` (its name goes below it).
    fn picture_rect(&self, card: D2D_RECT_F, count: usize, k: usize) -> D2D_RECT_F {
        let s = self.s;
        let (across, h, _) = self.picture_grid(card.right - card.left, count);
        let step = (card.right - card.left - 2.0 * self.picture_inset() + PICTURE_GAP * s) / across as f32;
        // (A row that isn't full sits in the middle.)
        let here = (count - k / across * across).min(across);
        let x = card.left + self.picture_inset() + ((k % across) as f32 * step + (across - here) as f32 * step / 2.0).round();
        let y = card.top + 12.0 * s + (k / across) as f32 * (h + PICTURE_NAME * s);
        rect(x, y, x + step - PICTURE_GAP * s, y + h)
    }

    /// Makes the pictures of the glass types from the wallpaper and the dock's first apps, once
    /// for as long as none of that (or their size, the colours, the icons' look) changes.
    fn prepare_pictures(&mut self) -> Result<()> {
        use crate::gfx::IconAppearance;
        let Some((card, kinds)) = self.rows.placed.iter().find_map(|p| match &p.row.kind {
            Kind::Choice(options) if p.row.key == "background" => Some((p.card, options.iter().map(|o| o.0.clone()).collect::<Vec<_>>())),
            _ => None,
        }) else { return Ok(()) };
        let Some(monitor) = self.wallpaper.as_ref().map(|w| w.0) else { return Ok(()) };
        if self.art.pictures.wall.as_ref().is_none_or(|w| w.0 != monitor) {
            self.art.pictures.wall = Some((monitor, soft::read_wallpaper(monitor, self.hwnd, WM_APP_PICTURES)));
            self.art.pictures.made = None;
        }
        let Some(wall) = self.art.pictures.wall.as_ref().map(|w| w.1.clone()) else { return Ok(()) };
        let Some(wall) = wall.get() else { return Ok(()) };
        let r = self.picture_rect(card, kinds.len(), 0);
        let size = ((r.right - r.left).round().max(1.0) as u32, (r.bottom - r.top).round().max(1.0) as u32);
        let cfg = &self.document.cfg;
        let kinds: Vec<_> = kinds.into_iter().map(|kind| {
            // The colour this type would give the dock, light or dark as things are.
            let mut as_kind = cfg.clone();
            as_kind.appearance.glass_theme = cfg.glass_mode().into();
            if let Some(b) = BACKGROUNDS.iter().find(|b| b.0 == kind) {
                as_kind.appearance.background_color = b.2.into();
            }
            let tint = as_kind.glass().tint;
            (kind, tint)
        }).collect();
        let key = PictureKey {
            size,
            apps: self.art.example.first_apps(),
            icons: (cfg.effective_icon_style() as u8, cfg.appearance.icon_shape.clone(), cfg.appearance.icon_tint.clone(), icon_theme().0, self.s),
            kinds,
        };
        if self.art.pictures.made.as_ref().is_some_and(|m| m.0 == key) {
            return Ok(());
        }
        let ctx = self.gfx.new_icon_context()?;
        let small = soft::cover(wall, size.0, size.1);
        let (dock, app, gap) = soft::mini_dock(size.0 as f32, size.1 as f32);
        let look = IconAppearance::from_config(cfg);
        let icons: Vec<Option<ID2D1Bitmap1>> = (0..4).map(|k| {
            let image = self.art.example.pins.get(k)?.ticket.as_ref()?.read().1?;
            look.bitmap(&ctx, &crate::gfx::shrink_to(&image, 128), app).ok()
        }).collect();
        let pad = (dock[3] - dock[1] - app) / 2.0;
        let mut made = Vec::new();
        for (kind, tint) in &key.kinds {
            let pixels = soft::scene(&small, soft::Look::of(kind), *tint, self.s);
            let size = D2D_SIZE_U { width: size.0, height: size.1 };
            unsafe {
                let under = ctx.CreateBitmap(size, Some(pixels.as_ptr().cast()), size.width * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))?;
                let picture = ctx.CreateBitmap(size, None, 0, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET))?;
                ctx.SetTarget(&picture);
                ctx.SetDpi(96.0, 96.0);
                ctx.BeginDraw();
                ctx.show_bitmap(&under, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
                let drawn = icons.iter().enumerate().try_for_each(|(k, icon)| -> Result<()> {
                    let (x, y) = (dock[0] + pad + k as f32 * (app + gap), dock[1] + pad);
                    match icon {
                        Some(icon) => {
                            // The icon's picture may have room around it for its shadow.
                            let spill = (icon.GetPixelSize().width as f32 - app) / 2.0;
                            let to = rect(x - spill, y - spill, x + app + spill, y + app + spill);
                            ctx.show_bitmap(icon, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None);
                        }
                        None => {
                            let white = ctx.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 0.92), None)?;
                            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, x + app, y + app), radiusX: app * 0.28, radiusY: app * 0.28 }, &white);
                        }
                    }
                    Ok(())
                });
                let ended = ctx.EndDraw(None, None);
                ctx.SetTarget(None::<&ID2D1Image>);
                drawn?;
                ended?;
                made.push(picture);
            }
        }
        self.art.pictures.made = Some((key, made));
        Ok(())
    }

    /// Makes the pictures of the widget styles: the real widgets and one of their panels, with
    /// example readings, over the wallpaper.
    fn prepare_styles(&mut self) -> Result<()> {
        let Some((card, liquid)) = self.rows.placed.iter().find(|p| matches!(p.row.key, "widget_style" | "liquid_widgets") && pictured(&p.row)).map(|p| (p.card, p.row.key == "liquid_widgets")) else { return Ok(()) };
        let Some(monitor) = self.wallpaper.as_ref().map(|w| w.0) else { return Ok(()) };
        if self.art.pictures.wall.as_ref().is_none_or(|w| w.0 != monitor) {
            self.art.pictures.wall = Some((monitor, soft::read_wallpaper(monitor, self.hwnd, WM_APP_PICTURES)));
            self.art.pictures.made = None;
            self.art.pictures.styles = None;
        }
        let Some(wall) = self.art.pictures.wall.as_ref().map(|w| w.1.clone()) else { return Ok(()) };
        let Some(wall) = wall.get() else { return Ok(()) };
        use crate::config::WidgetStyle;
        // (In the order of the row's choices.)
        let styles: Vec<WidgetStyle> = if liquid { vec![WidgetStyle::Soft, WidgetStyle::SoftGlass] } else { WidgetStyle::ALL.iter().map(|s| s.0).collect() };
        let r = self.picture_rect(card, styles.len(), 0);
        let (w, h) = ((r.right - r.left).round().max(1.0) as u32, (r.bottom - r.top).round().max(1.0) as u32);
        let (_, accent) = theme();
        let light = self.document.cfg.glass().light;
        // (With the bar on, the widgets the pictures show are the bar's.)
        let bar = self.document.cfg.bar();
        let key = (w, h, self.s, light, [accent.r, accent.g, accent.b].map(|v| (v * 255.0) as u8), liquid, bar);
        if self.art.pictures.styles.as_ref().is_some_and(|m| m.0 == key) {
            return Ok(());
        }
        let ctx = self.gfx.new_icon_context()?;
        let small = soft::cover(wall, w, h);
        let mut made = Vec::new();
        for style in styles {
            unsafe {
                let size = D2D_SIZE_U { width: w, height: h };
                let under = ctx.CreateBitmap(size, Some(small.pixels.as_ptr().cast()), w * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))?;
                let picture = ctx.CreateBitmap(size, None, 0, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET))?;
                ctx.SetTarget(&picture);
                ctx.SetDpi(96.0, 96.0);
                ctx.BeginDraw();
                ctx.show_bitmap(&under, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
                let drawn = crate::cards::win::chips::example(&ctx, &self.art.dwrite, style, (w as f32, h as f32), self.s, !light, accent, bar);
                let ended = ctx.EndDraw(None, None);
                ctx.SetTarget(None::<&ID2D1Image>);
                drawn?;
                ended?;
                made.push(picture);
            }
        }
        self.art.pictures.styles = Some((key, made));
        Ok(())
    }

    fn prepare_samples(&mut self) -> Result<()> {
        use crate::gfx::{IconAppearance, IconShape, IconStyle};
        let ctx = self.gfx.new_icon_context()?;
        let Some(path) = std::env::current_exe().ok() else { return Ok(()) };
        let Some(image) = crate::apps::load_icon(&path.to_string_lossy(), 128) else { return Ok(()) };
        let mut cfg = Config::default();
        cfg.select_icon_style("freeform");
        self.art.logo = Some(IconAppearance::from_config(&cfg).bitmap(&ctx, &image, 28.0 * self.s)?);
        // The previews show an app from the dock, so they look like the real thing.
        self.art.example.update(&self.document.cfg.pinned);
        let image = self.art.example.image().unwrap_or(image);
        let mut samples = Vec::new();
        for (_, style, _) in IconStyle::ALL {
            cfg.select_icon_style(style);
            samples.push(IconAppearance::from_config(&cfg).bitmap(&ctx, &image, 40.0 * self.s)?);
        }
        cfg.select_icon_style("flat");
        for (_, shape, _) in IconShape::ALL {
            cfg.appearance.icon_shape = shape.into();
            samples.push(IconAppearance::from_config(&cfg).bitmap(&ctx, &image, 22.0 * self.s)?);
        }
        self.art.sample_dark = icon_theme().0;
        self.art.samples = samples;
        Ok(())
    }

    fn layout(&mut self) {
        let s = self.s;
        let soft = self.soft();
        // Its tab may have gone (the top bar's, with the bar switched off).
        let page = self.navigation.page;
        if has_tabs(page) && self.navigation.sub.is_some_and(|k| k >= self.view().page(page).cards.len()) {
            self.navigation.sub = Some(first_tab(page));
        }
        if self.navigation.page == WALLPAPERS_PAGE {
            self.rows.hero = crate::wallpapers::hero();
            self.rows.tab = crate::wallpapers::page().tab;
        }
        let sections = self.sections();
        let (left, card_w) = self.column();
        let mut y = 28.0 * s + 40.0 * s + 20.0 * s;
        let mut placed = Vec::new();
        let mut headers = Vec::new();
        let Some(fonts) = self.art.fonts.as_ref() else { return };
        self.rows.tabs.clear();
        if has_tabs(self.navigation.page) && self.query_now().trim().is_empty() {
            let cards = self.view().page(self.navigation.page).cards;
            let order = tab_order(self.navigation.page, soft, cards.len());
            let mut x = left;
            let total: f32 = order.iter().map(|&i| self.text_width(cards[i].title, &fonts.body) + 4.0*s).sum();
            let gap = ((card_w - total) / (order.len()-1) as f32).clamp(6.0*s, if soft { 22.0 } else { 24.0 } * s);
            for &index in order {
                let title = match (self.navigation.page, index) {
                    (0, 1) => crate::lang::t("Running apps"),
                    (0, 3) if soft => crate::lang::t("Shape"),
                    _ => cards[index].title,
                };
                let width = self.text_width(title, &fonts.body) + 4.0 * s;
                self.rows.tabs.push((index, title, rect(x, 76.0 * s, x + width, 116.0 * s)));
                x += width + gap;
            }
            if soft {
                // One bar, shared equally.
                let each = card_w / self.rows.tabs.len() as f32;
                for (i, tab) in self.rows.tabs.iter_mut().enumerate() {
                    tab.2 = rect(left + i as f32 * each, soft::TABS.0 * s, left + (i + 1) as f32 * each, soft::TABS.1 * s);
                }
            }
            y = 134.0 * s;
        }
        if self.motion.tab.0 != self.navigation.page && let Some(t) = self.tab_on() {
            self.motion.tab = (self.navigation.page, t);
            self.motion.tab_speed = 0.0;
        }
        for (k, sec) in sections.into_iter().enumerate() {
            if let Some(hd) = sec.header {
                if k > 0 {
                    y += if soft { 4.0 } else { 20.0 } * s;
                }
                headers.push((hd, y));
                y += 28.0 * s;
            }
            let count = sec.rows.len();
            for (n, r) in sec.rows.into_iter().enumerate() {
                let ctl_w = match r.kind {
                    Kind::Toggle => 110.0,
                    Kind::Slider { .. } => 300.0,
                    Kind::Choice(_) => 240.0,
                    Kind::Button(_) => 140.0,
                    Kind::Text(_) => 240.0,
                    Kind::Note | Kind::Wall(_) => 0.0,
                    Kind::Open { switch, .. } => if switch { 110.0 + 28.0 } else { 28.0 },
                    Kind::Jump { .. } => 28.0,
                } * s;
                let picker = !self.art.samples.is_empty() && matches!(r.kind, Kind::Choice(_));
                let ctl_w = if picker && r.key == "icon_shape" { 304.0 * s } else if let (true, Kind::Choice(options)) = (soft, &r.kind) {
                    // As wide as what's picked needs.
                    let picked = self.get_choice(r.key);
                    let label = options.iter().find(|o| o.0 == picked).map_or(&picked, |o| &o.1);
                    (self.text_width(label, &fonts.body) + 46.0 * s).clamp(84.0 * s, 240.0 * s).ceil()
                } else { ctl_w };
                let inset = if matches!(r.kind, Kind::Jump { .. } | Kind::Open { .. }) { 58.0 } else if soft { soft::INSET + 4.0 } else { 0.0 };
                // On the right too, rows with no card round them reach the column's edge.
                let end = if soft || inset > 0.0 { 16.0 * s } else { 0.0 };
                let text_w = card_w - inset * s - end - ctl_w - if ctl_w > 0.0 { 24.0 * s } else { 0.0 };
                let title_h = self.measure(&r.title, &fonts.body, text_w);
                let desc_h = if r.desc.is_empty() { 0.0 } else { self.measure(&r.desc, &fonts.caption, text_w) };
                let text_h = title_h + if desc_h > 0.0 { desc_h + s } else { 0.0 };
                let pictures = pictured(&r);
                let card_h = if let Kind::Wall(wall) = &r.kind {
                    self.wall_height(wall, card_w)
                } else if let (true, Kind::Choice(options)) = (pictures, &r.kind) {
                    let (_, pic, rows) = self.picture_grid(card_w, options.len());
                    (rows as f32 * (pic + PICTURE_NAME * s) + 12.0 * s).round()
                } else if picker && r.key == "icon_style" { (if soft { 148.0 } else { 138.0 }) * s } else { (text_h + if soft { 24.0 } else { 20.0 } * s).max(if soft { 52.0 } else { 56.0 } * s).round() };
                let card = rect(left, y, left + card_w, y + card_h);
                let (cy, xr) = (y + card_h / 2.0, card.right - end);
                let ctl = match r.kind {
                    Kind::Choice(_) if pictures => rect(card.left + inset * s, card.top, xr, card.bottom),
                    Kind::Toggle => rect(xr - 110.0 * s, cy - 16.0 * s, xr, cy + 16.0 * s),
                    Kind::Slider { .. } => rect(xr - 300.0 * s, cy - 16.0 * s, xr - 90.0 * s, cy + 16.0 * s),
                    Kind::Choice(_) if soft => rect((xr - ctl_w).round(), cy - 14.0 * s, xr, cy + 14.0 * s),
                    Kind::Choice(_) => rect(xr - 240.0 * s, cy - 16.0 * s, xr, cy + 16.0 * s),
                    Kind::Text(_) => rect(xr - 240.0 * s, cy - 16.0 * s, xr, cy + 16.0 * s),
                    Kind::Button(_) => rect(xr - 120.0 * s, cy - 16.0 * s, xr, cy + 16.0 * s),
                    Kind::Note | Kind::Wall(_) => rect(0.0, 0.0, 0.0, 0.0),
                    Kind::Open { switch, .. } => if switch { rect(xr - 138.0 * s, cy - 16.0 * s, xr - 28.0 * s, cy + 16.0 * s) } else { rect(xr - 28.0 * s, cy, xr - 28.0 * s, cy) },
                    Kind::Jump { .. } => rect(xr - 28.0 * s, cy, xr - 28.0 * s, cy),
                };
                placed.push(Placed { row: r, card, ctl, title_h, desc_h, ends: (n == 0, n + 1 == count) });
                y += card_h + if !soft { 4.0 } else if n + 1 == count { soft::GROUP_GAP } else { 0.0 } * s;
            }
        }
        self.shift_rows(&placed);
        self.rows.placed = placed;
        self.rows.crumb = self.find_breadcrumb();
        self.rows.headers = headers;
        self.navigation.content_h = y + 36.0 * s;
        let most = (self.navigation.content_h - self.h).max(0.0).ceil();
        if std::mem::replace(&mut self.navigation.max_scroll, most) != most && self.input.auto.is_some() {
            // (Waiting at the page's end, which may have moved.)
            self.start_anim();
        }
        self.navigation.scroll_to = self.navigation.scroll_to.clamp(0.0, self.navigation.max_scroll);
        // (A shorter collection of wallpapers: the page eases up to its new end, without a jump.)
        let eased = self.navigation.page == WALLPAPERS_PAGE && !self.wall_still();
        let end = if eased { self.navigation.max_scroll.max(self.navigation.scroll) } else { self.navigation.max_scroll };
        self.navigation.scroll = self.navigation.scroll.clamp(0.0, end);
        self.wall_follow();
    }

    /// The page was laid out again. If it's the same page with rows more or fewer, the rows
    /// that stay glide from where they were and the new ones fade in.
    fn shift_rows(&mut self, placed: &[Placed]) {
        let searching = !self.query_now().trim().is_empty();
        let page = (!searching).then_some((self.navigation.page, self.navigation.sub));
        if std::mem::replace(&mut self.rows.page, page) != page || page.is_none() {
            self.motion.shift = None;
            return;
        }
        let old = &self.rows.placed;
        let same = old.len() == placed.len() && old.iter().zip(placed).all(|(a, b)| a.row.key == b.row.key);
        let still = self.document.cfg.animation.animation_ms == 0 || self.document.cfg.animation.reduce_motion;
        if same || still || old.is_empty() || self.motion.entered.is_some() {
            return;
        }
        // (A new one doesn't move: it's uncovered as the rows under it make room.)
        let rows = placed.iter().filter_map(|p| match old.iter().find(|o| o.row.key == p.row.key) {
            Some(o) => (o.card.top != p.card.top).then_some((p.row.key, o.card.top - p.card.top, false)),
            None => Some((p.row.key, 0.0, true)),
        }).collect();
        let stays = |key| placed.iter().any(|p| p.row.key == key);
        let mut gone = Vec::new();
        let (mut lost, mut headless, mut covered) = (Vec::new(), Vec::new(), Vec::new());
        for (i, o) in old.iter().enumerate() {
            if stays(o.row.key) || matches!(o.row.kind, Kind::Wall(_)) {
                continue;
            }
            gone.push((o.clone(), old[i + 1..].iter().map(|n| n.row.key).find(|&k| stays(k))));
            let head = old[..=i].iter().rposition(|x| x.ends.0).unwrap_or(0);
            let foot = old[i..].iter().position(|x| x.ends.1).map_or(old.len() - 1, |n| i + n);
            let kept: Vec<_> = old[head..=foot].iter().map(|x| x.row.key).filter(|&k| stays(k)).collect();
            if let Some(&first) = kept.first() {
                covered.push(o.row.key);
                if !stays(old[head].row.key) {
                    headless.push(first);
                }
                lost.extend(kept);
            }
        }
        let end = |rows: &[Placed]| rows.last().map_or(0.0, |p| p.card.bottom);
        let grew = end(old) - end(placed);
        self.motion.shift = Some(Shift { since: Instant::now(), rows, gone, lost, headless, covered, grew });
        self.start_anim();
    }

    /// How far down row `key` begins now (unscrolled pixels): its place, and what it has still
    /// to glide.
    fn top_now(&self, key: &str) -> Option<f32> {
        let (i, p) = self.rows.placed.iter().enumerate().find(|(_, p)| p.row.key == key)?;
        Some(p.card.top + self.entrance(i + 1).0)
    }

    /// While rows come or go: each group they belong to, as one background from where it begins
    /// now to where it ends now, so its corners are round the whole way. (Its key: its first
    /// row's; with the rect, unscrolled, and how much of it there is.)
    fn moving_groups(&self) -> Vec<(Vec<&'static str>, D2D_RECT_F, f32)> {
        let Some(shift) = &self.motion.shift else { return Vec::new() };
        let t = (self.passed(shift.since) / SHIFT_MS).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        let placed = &self.rows.placed;
        let new = |key| shift.rows.iter().any(|r| r.0 == key && r.2);
        // How far a row that was already there still has to go.
        let offset = |i: usize| self.entrance(i + 1).0;
        let mut groups = Vec::new();
        let mut a = 0;
        while a < placed.len() {
            let b = placed[a..].iter().position(|p| p.ends.1).map_or(placed.len() - 1, |n| a + n);
            let keys: Vec<_> = placed[a..=b].iter().map(|p| p.row.key).collect();
            let bare = matches!(placed[a].row.kind, Kind::Wall(walls::Wall::Chips(_) | walls::Wall::Tiles(_)));
            if !bare && keys.iter().any(|&k| new(k) || shift.lost.contains(&k)) {
                let fixed_top = new(keys[0]) || shift.headless.contains(&keys[0]);
                let above = if fixed_top { (0..a).rev().find(|&i| !new(placed[i].row.key)).map_or(0.0, offset) } else { offset(a) };
                let below = (b + 1..placed.len()).find(|&i| !new(placed[i].row.key)).map_or(shift.grew * (1.0 - e), offset);
                let (first, last) = (placed[a].card, placed[b].card);
                let top = first.top + above;
                let alpha = if keys.iter().all(|&k| new(k)) { t } else { 1.0 };
                groups.push((keys, rect(first.left, top, first.right, (last.bottom + below).max(top)), alpha));
            }
            a = b + 1;
        }
        groups
    }

    /// The scroll bar: its top, its length, and the track's length (None: the page fits).
    fn bar(&self) -> Option<(f32, f32, f32)> {
        if self.navigation.max_scroll <= 0.0 || self.navigation.content_h <= 0.0 {
            return None;
        }
        let s = self.s;
        let track = self.h - 8.0 * s;
        let bar = (track * self.h / self.navigation.content_h).max(24.0 * s).min(track);
        let y = 4.0 * s + (track - bar) * (self.navigation.scroll / self.navigation.max_scroll);
        Some((y, bar, track))
    }

    /// Over the scroll bar's strip, at the window's right edge.
    fn on_bar_strip(&self, x: f32) -> bool {
        self.bar().is_some() && x >= self.w - 14.0 * self.s
    }

    /// Scrolls so the bar's top is at `top`.
    fn bar_to(&mut self, top: f32) {
        let Some((_, bar, track)) = self.bar() else { return };
        let room = (track - bar).max(1.0);
        let v = ((top - 4.0 * self.s) / room * self.navigation.max_scroll).round().clamp(0.0, self.navigation.max_scroll);
        self.navigation.scroll = v;
        self.navigation.scroll_to = v;
    }

    /// On a card's own page: the card's name, and how wide the page's name before it is.
    fn find_breadcrumb(&self) -> Option<(&'static str, f32)> {
        if !self.query_now().trim().is_empty() {
            return None;
        }
        if has_tabs(self.navigation.page) { return None; }
        let k = self.navigation.sub?;
        let title = self.view().page(self.navigation.page).cards.get(k)?.title;
        let f = self.art.fonts.as_ref()?;
        Some((title, self.text_width(crate::lang::t(PAGES[self.navigation.page].1), &f.title)))
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let s = self.s;
        if self.soft() {
            if let Some(i) = (0..3).find(|&i| inside(&self.caption_rect(i), x, y)) {
                return Some(Hit::Caption(i));
            }
        } else if y < 28.0 * s {
            return (0..3).find(|&i| inside(&self.caption_rect(i), x, y)).map(Hit::Caption);
        }
        if x < NAV_W * s {
            if inside(&self.search_rect(), x, y) {
                return Some(Hit::Search);
            }
            return (0..PAGES.len()).find(|&i| inside(&self.nav_rect(i), x, y)).map(Hit::Nav);
        }
        if !self.rows.tabs.is_empty() {
            let dy = self.entrance(0).0;
            if inside(&shifted(&self.reset_rect(), dy), x, y) { return Some(Hit::Reset); }
            for &(index, _, tab) in &self.rows.tabs {
                if inside(&shifted(&tab, dy), x, y) { return Some(Hit::Tab(index)); }
            }
            if y < 117.0 * s && !(self.soft() && y < 70.0 * s) { return None; }
        }
        if self.soft() {
            let dy = self.entrance(0).0 - if self.rows.tabs.is_empty() { self.navigation.scroll } else { 0.0 };
            for (hit, there) in [(Hit::Past, &self.navigation.past), (Hit::Future, &self.navigation.future)] {
                if !there.is_empty() && inside(&shifted(&soft::arrow_rect(hit == Hit::Future, self.column().0, s), dy), x, y) {
                    return Some(hit);
                }
            }
        }
        if let Some((_, parent_w)) = self.rows.crumb {
            let left = self.column().0 + if self.soft() { soft::ARROWS * s } else { 0.0 };
            let back = shifted(&rect(left, 28.0 * s, left + 48.0 * s + parent_w, 68.0 * s), -self.navigation.scroll + self.entrance(0).0);
            if inside(&back, x, y) && self.entrance_x(0).abs() < 1.0 {
                return Some(Hit::Back);
            }
        }
        self.rows.placed.iter().enumerate().find_map(|(i, p)| {
            let (entrance_y, opacity) = self.entrance(i + 1);
            if opacity <= 0.0 || !p.row.enabled || matches!(p.row.kind, Kind::Note) || self.entrance_x(i + 1).abs() >= 1.0 {
                return None;
            }
            if let Kind::Wall(wall) = &p.row.kind {
                return self.wall_hit(i, wall, shifted(&p.card, -self.navigation.scroll + entrance_y), x, y);
            }
            if matches!(p.row.kind, Kind::Jump { .. }) {
                return inside(&shifted(&p.card, -self.navigation.scroll + entrance_y), x, y).then_some(Hit::Open(i));
            }
            // A card: its switch switches, anywhere else on it opens its page.
            if let Kind::Open { switch, .. } = p.row.kind {
                if switch && inside(&shifted(&p.ctl, -self.navigation.scroll + entrance_y), x, y) {
                    return Some(Hit::Row(i));
                }
                return inside(&shifted(&p.card, -self.navigation.scroll + entrance_y), x, y).then_some(Hit::Open(i));
            }
            if let (true, Kind::Choice(options)) = (pictured(&p.row), &p.row.kind) {
                let card = shifted(&p.card, -self.navigation.scroll + entrance_y);
                return (0..options.len()).find(|&k| {
                    let r = self.picture_rect(card, options.len(), k);
                    inside(&rect(r.left, r.top, r.right, r.bottom + (PICTURE_NAME - 6.0) * s), x, y)
                }).map(|k| Hit::Sample(i, k));
            }
            if !self.art.samples.is_empty() && matches!(p.row.key, "icon_style" | "icon_shape") {
                let card = shifted(&p.card, -self.navigation.scroll + entrance_y);
                return (0..sample_count(p.row.key == "icon_style")).find(|&k| inside(&self.sample_rect(card, p.row.key == "icon_style", k), x, y))
                    .map(|k| Hit::Sample(i, k));
            }
            let mut r = shifted(&p.ctl, -self.navigation.scroll + entrance_y);
            if matches!(p.row.kind, Kind::Slider { .. }) {
                r.left -= 8.0 * s;
                r.right += 8.0 * s;
            }
            inside(&r, x, y).then_some(Hit::Row(i))
        })
    }

    // ------------------------------------------------------------------ input

    fn on_move(&mut self, x: f32, y: f32) {
        if !self.input.tracking {
            self.input.tracking = true;
            let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        }
        if let Some(from) = self.input.pan {
            self.wall_drag(from, x, y);
            return;
        }
        if let Some(i) = self.input.dragging {
            self.slide_to(i, x);
            return;
        }
        let slack = 4.0 * self.s;
        if let Some(drag) = self.input.toggle_drag.as_mut().or(self.input.tab_drag.as_mut()) {
            drag.to(x, slack);
            if drag.moved {
                self.start_anim();
            }
            return;
        }
        if let Some(grab) = self.input.bar_drag {
            self.bar_to(y - grab);
            self.steer();
            return;
        }
        let over_bar = self.on_bar_strip(x);
        if over_bar != self.input.bar_hover {
            self.input.bar_hover = over_bar;
            let _ = self.paint_bar();
        }
        let h = self.hit(x, y);
        if h != self.input.hover {
            self.input.hover = h;
            // (What that changes is painted with the next frame.)
            self.start_anim();
        }
    }

    fn on_leave(&mut self) {
        self.input.tracking = false;
        if self.input.bar_drag.is_none() && self.input.bar_hover {
            self.input.bar_hover = false;
            let _ = self.paint_bar();
        }
        if self.input.dragging.is_none() && self.input.hover.is_some() {
            self.input.hover = None;
            self.start_anim();
        }
    }

    /// Shows page `page`, or its card `sub`'s own page, coming in from `slide` (see
    /// [`Settings::slide`]). Back from a card's page, the page is scrolled where it was.
    fn go(&mut self, page: usize, sub: Option<usize>, slide: f32) {
        let from = (self.navigation.page, self.navigation.sub);
        self.show(page, sub, slide);
        // (The tabs of one page count as one place.)
        if from.0 != page || (!has_tabs(page) && from.1 != self.navigation.sub) {
            self.navigation.past.push(from);
            self.navigation.future.clear();
        }
    }

    /// To the page before this one, or (`forward`) back again. False if there's none.
    fn travel(&mut self, forward: bool) -> bool {
        let n = &mut self.navigation;
        let here = (n.page, n.sub);
        let Some((page, sub)) = (if forward { n.future.pop() } else { n.past.pop() }) else { return false };
        if forward { n.past.push(here) } else { n.future.push(here) }
        self.show(page, sub, if forward { 1.0 } else { -1.0 });
        self.draw();
        true
    }

    fn show(&mut self, page: usize, sub: Option<usize>, slide: f32) {
        self.commit_text();
        // A slider or the scroll bar held: let go of it first (its row is about to go).
        let pulled = self.input.toggle_drag.take().is_some() | self.input.tab_drag.take().is_some();
        if pulled {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        if self.input.dragging.take().is_some() || self.input.bar_drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.save();
        }
        // From search results there's no page scroll to come back to.
        let searched = !self.navigation.query.is_empty();
        self.navigation.query.clear();
        let same = page == self.navigation.page;
        if page == WALLPAPERS_PAGE {
            crate::wallpapers::open(self.hwnd, WM_APP_WALLPAPERS);
        } else if self.navigation.page == WALLPAPERS_PAGE {
            crate::wallpapers::close();
            self.art.walls.borrow_mut().clear();
            self.art.bare.borrow_mut().clear();
        }
        let y = if same && sub.is_none() && self.navigation.sub.is_some() { self.navigation.parent_scroll } else { 0.0 };
        self.navigation.parent_scroll = if same && sub.is_some() && self.navigation.sub.is_none() && !searched { self.navigation.scroll_to } else if searched { 0.0 } else if sub.is_some() { self.navigation.parent_scroll } else { 0.0 };
        self.navigation.page = page;
        self.navigation.sub = if has_tabs(page) { Some(sub.unwrap_or(first_tab(page))) } else { sub };
        self.navigation.slide = slide;
        self.navigation.scroll = y;
        self.navigation.scroll_to = y;
        self.input.hover = None;
        self.input.pressed = None;
        self.motion.glows.retain(|g| matches!(g.0, Hit::Nav(_)));
        self.enter_page();
        self.start_anim();
    }

    /// A search result was clicked: show setting `key` where it lives, lit up for a moment.
    fn jump(&mut self, page: usize, card: Option<usize>, key: &'static str) {
        self.go(page, card, 0.0);
        self.draw();
        if let Some(p) = self.rows.placed.iter().find(|p| p.row.key == key) {
            // Only as far as it takes to show it (the title and back arrow stay in view if they can).
            let y = (p.card.bottom + 24.0 * self.s - self.h).clamp(0.0, self.navigation.max_scroll);
            self.navigation.scroll = y;
            self.navigation.scroll_to = y;
        }
        self.navigation.flash = Some((key, Instant::now()));
        self.start_anim();
    }

    /// Empties the search box (the page shows again). False if it was empty.
    fn clear_search(&mut self) -> bool {
        if self.navigation.query.is_empty() {
            return false;
        }
        self.input.pressed = None;
        self.navigation.query.clear();
        self.navigation.scroll = 0.0;
        self.navigation.scroll_to = 0.0;
        self.input.hover = None;
        self.draw();
        true
    }

    /// Back from a card's own page to the page it's on.
    fn back(&mut self) -> bool {
        if self.navigation.sub.is_none() || has_tabs(self.navigation.page) {
            return false;
        }
        self.go(self.navigation.page, None, -1.0);
        self.draw();
        true
    }

    /// The page on show comes in: its title and cards slide up and fade in, one after another.
    fn enter_page(&mut self) {
        self.motion.tab_fade = false;
        self.motion.entered = None;
        self.motion.settled = 0;
        if self.document.cfg.animation.animation_ms > 0 && !self.document.cfg.animation.reduce_motion {
            self.motion.entered = Some(Instant::now());
            self.start_anim();
        }
    }

    /// How long it has been since `t`, in milliseconds at normal speed ("Overall speed").
    fn passed(&self, t: Instant) -> f32 {
        t.elapsed().as_secs_f32() * 1000.0 / crate::motion::scaled(1.0, self.document.cfg.animation.anim_speed, 100.0)
    }

    /// How many of the title and the rows, from the top, are all in.
    fn settled(&self) -> usize {
        self.motion.entered.map_or(usize::MAX, |t| settled_after(self.passed(t), self.motion.tab_fade))
    }

    /// How far card `i` (0 = the page title) has come in: (how far below its place it still
    /// is, in pixels; how opaque it is).
    fn entrance(&self, i: usize) -> (f32, f32) {
        if let Some(shift) = &self.motion.shift
            && let Some(p) = i.checked_sub(1).and_then(|i| self.rows.placed.get(i))
            && let Some(&(_, from, new)) = shift.rows.iter().find(|r| r.0 == p.row.key)
        {
            let t = (self.passed(shift.since) / SHIFT_MS).min(1.0);
            let e = 1.0 - (1.0 - t).powi(3);
            return (from * (1.0 - e), if new { e } else { 1.0 });
        }
        let e = self.entered_by(i);
        if self.motion.tab_fade { return (0.0, if i == 0 { 1.0 } else { e }); }
        // Sideways pages come in level.
        let rise = if self.navigation.slide == 0.0 { (1.0 - e) * 28.0 * self.s } else { 0.0 };
        (rise, e)
    }

    /// How far card `i` still is to the side of its place, sliding in (pixels).
    fn entrance_x(&self, i: usize) -> f32 {
        (1.0 - self.entered_by(i)) * 48.0 * self.s * self.navigation.slide
    }

    /// How far card `i` has come in, eased (0..1).
    fn entered_by(&self, i: usize) -> f32 {
        let Some(t0) = self.motion.entered else { return 1.0 };
        if self.motion.tab_fade {
            let p = (self.passed(t0) / TAB_FADE_MS).min(1.0);
            return p * p * (3.0 - 2.0 * p);
        }
        let ms = self.passed(t0) - i.min(ENTER_LAST) as f32 * ENTER_STAGGER_MS;
        let p = (ms / ENTER_MS).clamp(0.0, 1.0);
        1.0 - (1.0 - p).powi(3)
    }

    /// How lit the hover highlight of `hit` is (0..1), fading in and out.
    fn glow(&self, hit: Hit) -> f32 {
        self.motion.glows.iter().find(|g| g.0 == hit).map_or(if self.input.hover == Some(hit) { 1.0 } else { 0.0 }, |g| g.1)
    }

    /// How wide `t` is on one line.
    fn text_width(&self, t: &str, f: &IDWriteTextFormat) -> f32 {
        unsafe {
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let Ok(layout) = self.art.dwrite.text_layout(&wide(t), f, 10_000.0, 100.0) else { return 0.0 };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = layout.GetMetrics(&mut m);
            m.widthIncludingTrailingWhitespace
        }
    }

    /// Text box `i`: where its text starts (window pixels, as drawn now) and how far it's
    /// scrolled left (so the caret stays in view).
    /// (The row is handed in: one on its way out is drawn too, and isn't among `rows.placed`.)
    fn text_view(&self, i: usize, p: &Placed) -> (f32, f32) {
        let s = self.s;
        let (entrance_y, _) = self.entrance(i + 1);
        let ctl = shifted(&p.ctl, -self.navigation.scroll + entrance_y);
        let (left, room) = (ctl.left + 10.0 * s, ctl.right - ctl.left - 22.0 * s);
        let shift = match (&self.input.editing, self.art.fonts.as_ref()) {
            (Some((key, t)), Some(f)) if *key == p.row.key => (self.text_width(&t.before(t.caret()), &f.body) - room).max(0.0),
            _ => 0.0,
        };
        (left, shift)
    }

    /// Typing finished (Enter, a click elsewhere, the window losing focus): keep what's typed.
    fn commit_text(&mut self) {
        if let Some((key, t)) = self.input.editing.take() {
            self.set_text(key, &t.text());
            self.draw();
        }
    }

    /// A click in text box `i` at `x`: start typing there, the caret where it was clicked.
    fn click_text(&mut self, i: usize, x: f32) {
        let key = self.rows.placed[i].row.key;
        if self.input.editing.as_ref().map(|e| e.0) != Some(key) {
            self.commit_text();
            self.input.editing = Some((key, crate::textedit::TextEdit::new(&self.get_text(key))));
            unsafe {
                let _ = SetFocus(self.hwnd);
            }
        }
        let (left, shift) = self.text_view(i, &self.rows.placed[i]);
        let Some(f) = self.art.fonts.as_ref() else { return };
        let Some((_, t)) = self.input.editing.as_ref() else { return };
        let n = t.text().chars().count();
        // The text gets wider with each character: find the place by halving (a long text
        // would otherwise be measured once per character).
        let x_of = |a: usize| left - shift + self.text_width(&t.before(a), &f.body);
        let (mut lo, mut hi) = (0usize, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if x_of(mid) < x {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        // `lo` is the first place at or past the click: it, or the one before, is nearer.
        let at = Some(if lo > 0 && (x - x_of(lo - 1)).abs() <= (x_of(lo) - x).abs() { lo - 1 } else { lo });
        let extend = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if let (Some(at), Some((_, t))) = (at, self.input.editing.as_mut()) {
            t.place(at, extend);
        }
    }

    /// A click in the search box: type there, the caret at the end.
    fn click_search(&mut self, x: f32) {
        if !matches!(self.input.editing, Some(("search", _))) {
            self.commit_text();
            let mut t = crate::textedit::TextEdit::new(&self.navigation.query);
            t.end(false);
            self.input.editing = Some(("search", t));
            unsafe {
                let _ = SetFocus(self.hwnd);
            }
        }
        // Already typing there: the caret goes where it was clicked (as the box draws it).
        let s = self.s;
        let r = self.search_rect();
        let Some(f) = self.art.fonts.as_ref() else { return };
        let Some(("search", t)) = self.input.editing.as_ref() else { return };
        let room = r.right - r.left - 48.0 * s;
        let shift = (self.text_width(&t.before(t.caret()), &f.body) - room).max(0.0);
        let x_of = |a: usize| r.left + 34.0 * s - shift + self.text_width(&t.before(a), &f.body);
        // The first place at or past the click, by halving (each place is measured once).
        let (mut lo, mut hi) = (0usize, t.text().chars().count());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if x_of(mid) < x {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let at = if lo > 0 && (x - x_of(lo - 1)).abs() <= (x_of(lo) - x).abs() { lo - 1 } else { lo };
        let extend = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if let Some((_, t)) = self.input.editing.as_mut() {
            t.place(at, extend);
        }
    }

    /// A typed character (WM_CHAR) while a text box has the caret. False if none has it.
    fn on_char(&mut self, c: u32) -> bool {
        let hwnd = self.hwnd;
        let Some((key, t)) = self.input.editing.as_mut() else { return false };
        let searching = *key == "search";
        match c {
            0x08 => t.backspace(),
            0x0D if searching => {
                // Enter in the search box: go to the best match (nothing found: keep typing).
                let q = t.text();
                if let Some(f) = search(&self.view(), &q).into_iter().next() {
                    self.commit_text();
                    self.jump(f.page, f.card, f.key);
                }
                self.draw();
                return true;
            }
            0x0D => {
                self.commit_text();
                return true;
            }
            0x1B => {
                // Esc: leave it as it was (the search box: empty it).
                self.input.editing = None;
                if searching {
                    self.navigation.query.clear();
                    self.navigation.scroll = 0.0;
                    self.navigation.scroll_to = 0.0;
                }
            }
            0x01 => t.select_all(),
            0x03 => {
                let s = t.selected();
                if !s.is_empty() {
                    crate::textedit::set_clipboard(hwnd, &s);
                }
            }
            0x18 => {
                // Taken out only once it's safely on the clipboard.
                let s = t.selected();
                if !s.is_empty() && crate::textedit::set_clipboard(hwnd, &s) {
                    t.cut();
                }
            }
            0x16 => {
                if let Some(s) = crate::textedit::clipboard_text() {
                    t.insert(&s);
                }
            }
            c if c >= 0x20 => {
                if let Some(ch) = char::from_u32(c) {
                    t.insert(&ch.to_string());
                }
            }
            _ => return true,
        }
        // What's found changes as you type: start from the top.
        if searching {
            self.navigation.scroll = 0.0;
            self.navigation.scroll_to = 0.0;
            self.input.hover = None;
        }
        self.draw();
        true
    }

    fn on_key(&mut self, vk: u16) -> bool {
        let extend = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 {
            match VIRTUAL_KEY(vk) {
                VK_F => {
                    self.click_search(self.search_rect().right);
                    if let Some((_, t)) = &mut self.input.editing { t.select_all(); }
                    self.draw();
                    return true;
                }
                VK_NEXT | VK_PRIOR => {
                    let delta = if vk == VK_NEXT.0 { 1 } else { PAGES.len() - 1 };
                    self.commit_text();
                    self.go((self.navigation.page + delta) % PAGES.len(), None, 0.);
                    self.draw();
                    return true;
                }
                VK_TAB if !self.rows.tabs.is_empty() => {
                    let tabs = &self.rows.tabs;
                    let i = tabs.iter().position(|(n,_,_)| Some(*n)==self.navigation.sub).unwrap_or(0);
                    let next = (i + if extend {tabs.len()-1} else {1}) % tabs.len();
                    self.go(self.navigation.page, Some(tabs[next].0), 0.);
                    self.draw();
                    return true;
                }
                _ => {}
            }
        }
        let Some((key, t)) = self.input.editing.as_mut() else { return false };
        let searching = *key == "search";
        match VIRTUAL_KEY(vk) {
            VK_LEFT => t.left(extend),
            VK_RIGHT => t.right(extend),
            VK_HOME => t.home(extend),
            VK_END => t.end(extend),
            VK_DELETE => {
                t.delete();
                // What's found changes: start from the top.
                if searching {
                    self.navigation.scroll = 0.0;
                    self.navigation.scroll_to = 0.0;
                    self.input.hover = None;
                }
            }
            _ => return false,
        }
        self.draw();
        true
    }

    fn on_down(&mut self, x: f32, y: f32) {
        // The scroll bar: grab it where it was pressed, or (on the track) jump there.
        if y >= 28.0 * self.s && self.on_bar_strip(x) {
            if let Some((top, bar, _)) = self.bar() {
                let grab = if y >= top && y <= top + bar { y - top } else { bar / 2.0 };
                self.input.bar_drag = Some(grab);
                self.bar_to(y - grab);
                self.commit_text();
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.draw();
                return;
            }
        }
        self.input.pressed = self.hit(x, y);
        self.start_anim();
        match self.input.pressed {
            Some(Hit::Row(i)) if matches!(self.rows.placed[i].row.kind, Kind::Text(_)) => self.click_text(i, x),
            Some(Hit::Search) => self.click_search(x),
            _ => self.commit_text(),
        }
        if self.soft() {
            match self.input.pressed {
                Some(Hit::Row(i)) if matches!(self.rows.placed[i].row.kind, Kind::Toggle | Kind::Open { switch: true, .. }) => {
                    let p = &self.rows.placed[i];
                    let knob = p.ctl.right - (soft::SWITCH_OFF - soft::SWITCH_TRAVEL * self.knob(p.row.key)) * self.s;
                    let mut drag = Drag::new(i, p.row.key, x);
                    drag.on_knob = (x - knob).abs() <= 15.0 * self.s;
                    self.input.toggle_drag = Some(drag);
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
                Some(Hit::Tab(index)) => {
                    let mut drag = Drag::new(0, "tabs", x);
                    drag.on_knob = self.navigation.sub == Some(index);
                    self.input.tab_drag = Some(drag);
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                }
                _ => {}
            }
        }
        if let Some(Hit::Sample(i, walls::PICTURE)) = self.input.pressed
            && matches!(self.rows.placed[i].row.kind, Kind::Wall(walls::Wall::Hero))
            && let Some(hero) = &self.rows.hero
        {
            self.input.pan = Some((x, y, hero.pan.0, hero.pan.1));
            unsafe {
                SetCapture(self.hwnd);
            }
        }
        if let Some(Hit::Row(i)) = self.input.pressed {
            if matches!(self.rows.placed[i].row.kind, Kind::Slider { .. }) {
                self.input.dragging = Some(i);
                unsafe {
                    SetCapture(self.hwnd);
                }
                self.slide_to(i, x);
            }
        }
        self.draw();
    }

    fn on_up(&mut self, x: f32, y: f32) -> Option<Action> {
        if self.input.bar_drag.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.input.bar_hover = self.on_bar_strip(x);
            self.draw();
            return None;
        }
        let pressed = self.input.pressed.take();
        self.start_anim();
        if self.input.pan.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.draw();
            return None;
        }
        let toggle = self.input.toggle_drag.take();
        let tab = self.input.tab_drag.take();
        if toggle.is_some() || tab.is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        // Dragged: the switch goes by the half it's let go in, the pill to the nearest tab.
        if let Some(drag) = toggle.filter(|d| d.moved) {
            if let Some(p) = self.rows.placed.get(drag.row).filter(|p| p.row.key == drag.key) {
                let t = switch_at(x, p.ctl.right - soft::SWITCH_OFF * self.s, soft::SWITCH_TRAVEL * self.s);
                self.motion.knobs.retain(|k| k.0 != drag.key);
                self.motion.knobs.push((drag.key, t));
                if (t >= 0.5) != self.get_bool(drag.key) {
                    self.set_bool(drag.key, t >= 0.5);
                }
            }
            self.input.hover = self.hit(x, y);
            self.draw();
            return None;
        }
        if tab.is_some_and(|d| d.moved) {
            if let Some((_, _, first)) = self.rows.tabs.first() {
                let k = tab_under(x, first.left, first.right - first.left, self.rows.tabs.len()).round() as usize;
                if let Some(index) = self.rows.tabs.get(k).map(|t| t.0).filter(|index| Some(*index) != self.navigation.sub) {
                    self.go(self.navigation.page, Some(index), 0.0);
                    self.motion.tab_fade = true;
                }
            }
            self.input.hover = self.hit(x, y);
            self.draw();
            return None;
        }
        if self.input.dragging.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
            self.save();
            self.input.hover = self.hit(x, y);
            self.draw();
            return None;
        }
        self.activate(pressed.filter(|v| Some(*v) == self.hit(x, y)))
    }

    fn activate(&mut self, pressed: Option<Hit>) -> Option<Action> {
        let mut action = None;
        if pressed.is_some() {
            match pressed {
                Some(Hit::Caption(index)) => unsafe {
                    let command = match index {
                        0 => SC_MINIMIZE,
                        1 if IsZoomed(self.hwnd).as_bool() => SC_RESTORE,
                        1 => SC_MAXIMIZE,
                        _ => SC_CLOSE,
                    };
                    // Sent once the page has drawn: anything it waits for while drawing
                    // (another program's answer) would swallow the command.
                    action = Some(Action::Window(command));
                },
                Some(Hit::Nav(i)) if i != self.navigation.page || self.navigation.sub.is_some() || !self.navigation.query.is_empty() => {
                    self.go(i, None, 0.0);
                    self.input.hover = Some(Hit::Nav(i));
                }
                Some(Hit::Tab(index)) => {
                    if self.navigation.sub != Some(index) {
                        self.go(self.navigation.page, Some(index), 0.0);
                        self.motion.tab_fade = true;
                    }
                }
                Some(Hit::Reset) => action = Some(Action::Button("reset")),
                Some(Hit::Sample(i, index)) => {
                    let key = self.rows.placed[i].row.key;
                    if let Kind::Wall(wall) = self.rows.placed[i].row.kind.clone() {
                        self.wall_press(&wall, index);
                        return None;
                    }
                    if let (true, Kind::Choice(options)) = (pictured(&self.rows.placed[i].row), &self.rows.placed[i].row.kind) {
                        if let Some(value) = options.get(index).map(|o| o.0.clone()) {
                            self.set_choice(key, &value);
                        }
                        self.draw();
                        return None;
                    }
                    let value = if key == "icon_style" { crate::gfx::IconStyle::ALL[index].1 } else { crate::gfx::IconShape::ALL[index].1 };
                    self.set_choice(key, value);
                }
                Some(Hit::Open(i)) => match self.rows.placed[i].row.kind {
                    Kind::Open { card, .. } => self.go(self.navigation.page, Some(card), 1.0),
                    Kind::Jump { page, card } => self.jump(page, card, self.rows.placed[i].row.key),
                    _ => {}
                },
                Some(Hit::Search) => {}
                Some(hit @ (Hit::Past | Hit::Future)) => {
                    self.travel(hit == Hit::Future);
                }
                Some(Hit::Back) => {
                    self.back();
                }
                Some(Hit::Row(i)) => {
                    let (key, kind, ctl) = (self.rows.placed[i].row.key, self.rows.placed[i].row.kind.clone(), self.rows.placed[i].ctl);
                    match kind {
                        Kind::Toggle | Kind::Open { switch: true, .. } => {
                            let was = self.get_bool(key);
                            if !self.motion.knobs.iter().any(|k| k.0 == key) {
                                self.motion.knobs.push((key, was as u8 as f32));
                            }
                            self.set_bool(key, !was);
                            self.start_anim();
                        }
                        Kind::Choice(options) => {
                            let (entrance_y, _) = self.entrance(i + 1);
                            let r = shifted(&ctl, -self.navigation.scroll + entrance_y);
                            let mut bottom_right = POINT { x: r.right as i32, y: r.bottom as i32 };
                            let mut top_left = POINT { x: r.left as i32, y: r.top as i32 };
                            unsafe {
                                let _ = ClientToScreen(self.hwnd, &mut bottom_right);
                                let _ = ClientToScreen(self.hwnd, &mut top_left);
                            }
                            // A click on the box while its menu shows closes the menu (the
                            // press already did): don't open it again.
                            // (A mirrored window's left is on the screen's right.)
                            let screen_box = RECT { left: top_left.x.min(bottom_right.x), top: top_left.y, right: top_left.x.max(bottom_right.x), bottom: bottom_right.y };
                            if !crate::menu::just_closed_by_press_in(screen_box) {
                                let min_w = (r.right - r.left) / self.s;
                                action = Some(Action::Choose { key, options, current: self.get_choice(key), anchor: screen_box, min_w });
                            }
                        }
                        Kind::Button(_) if key == "remove_exclusion" => {
                            let path = &self.rows.placed[i].row.desc;
                            self.document.cfg.search.excluded_folders.retain(|folder| folder != path);
                            self.save();
                        }
                        Kind::Button(_) if key.starts_with("clock_hit_") => {
                            let found = crate::calendar::cities::search_now().found.unwrap_or_default();
                            let picked = CITY_HITS.iter().position(|k| *k == key).and_then(|i| found.get(i));
                            if let Some(f) = picked && crate::calendar::cities::put(&mut self.document.cfg.widgets, &f.city) {
                                crate::calendar::cities::change(None);
                                crate::calendar::cities::search("", || {});
                                self.save();
                            }
                        }
                        Kind::Button(_) => action = Some(Action::Button(key)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.draw();
        action
    }

    fn slide_to(&mut self, i: usize, x: f32) {
        let p = &self.rows.placed[i];
        let Kind::Slider { min, max, step, .. } = p.row.kind else { return };
        let (x0, x1) = (p.ctl.left + 10.0 * self.s, p.ctl.right - 10.0 * self.s);
        let frac = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        let v = ((min + frac * (max - min)) / step).round() * step;
        let key = p.row.key;
        self.set_num(key, v.clamp(min, max), step);
    }

    fn on_wheel(&mut self, delta: i16) {
        self.navigation.scroll_to = (self.navigation.scroll_to - delta as f32 / 120.0 * 96.0 * self.s).clamp(0.0, self.navigation.max_scroll);
        self.steer();
        self.start_anim();
    }

    fn start_anim(&self) {
        self.motion.frames.start(self.hwnd, WM_APP_FRAME);
    }

    /// One animation frame: knobs slide and scrolling eases.
    fn tick(&mut self) {
        // Eases by time, not frames, so it feels the same at any refresh rate: each 1/64 s
        // closes 28% of the gap.
        let now = Instant::now();
        let dt = self.motion.anim_last.map_or(1000.0 / 240.0, |t| now.duration_since(t).as_secs_f32() * 1000.0);
        self.motion.anim_last = Some(now);
        let k = if self.document.cfg.animation.reduce_motion { 1.0 } else { 1.0 - (1.0f32 - 0.28).powf(dt / 15.625) };
        let mut busy = false;
        // Only what moved is painted, so it notes how things were.
        let (glows, holds, knobs, tab) = (self.motion.glows.clone(), self.motion.holds.clone(), self.motion.knobs.clone(), self.motion.tab.1);
        let shifting = self.motion.shift.is_some();
        let entering = self.motion.entered.is_some() || shifting;
        let flashed = self.navigation.flash.map(|f| f.0);
        let slid = self.motion.slider.map(|s| s.key);
        if let Some(mut slider) = self.motion.slider {
            busy = slider.advance(dt, self.document.cfg.animation.reduce_motion);
            self.motion.slider = busy.then_some(slider);
            if busy || self.input.dragging.is_some() {
                let mut preview = self.document.cfg.clone();
                Self::write_num(&mut preview, slider.key, slider.value);
                crate::for_each_dock(|dock| dock.preview_settings(&preview, slider.key));
            } else {
                crate::apply_settings_soon();
            }
        }
        let (walls_moved, walls_busy) = self.wall_tick(dt);
        busy |= walls_busy;
        // The tabs' pill: close behind the pointer while dragged, else on a spring, which a page
        // that's slow to build can't make jump.
        if let Some(to) = self.pill_at() {
            let dragged = self.input.tab_drag.as_ref().is_some_and(|d| d.moved);
            let (short, speed) = match (self.document.cfg.animation.reduce_motion, dragged) {
                (true, _) => (0.0, 0.0),
                (_, true) => ((self.motion.tab.1 - to) * (1.0 - k), 0.0),
                _ => glide(self.motion.tab.1 - to, self.motion.tab_speed, dt.min(20.0)),
            };
            if short.abs() < 0.002 && speed.abs() < 0.0002 {
                (self.motion.tab.1, self.motion.tab_speed) = (to, 0.0);
            } else {
                (self.motion.tab.1, self.motion.tab_speed) = (to + short, speed);
                busy = true;
            }
        }
        let mut ease = |v: &mut f32, target: f32, snap: f32| {
            let d = target - *v;
            if d.abs() < snap {
                *v = target;
            } else {
                *v += d * k;
                busy = true;
            }
        };
        // A switch being dragged is where the pointer puts it.
        let dragged = self.input.toggle_drag.as_ref().filter(|d| d.moved).and_then(|d| {
            let p = self.rows.placed.get(d.row)?;
            Some((d.key, switch_at(d.x, p.ctl.right - soft::SWITCH_OFF * self.s, soft::SWITCH_TRAVEL * self.s)))
        });
        if let Some((key, t)) = dragged {
            match self.motion.knobs.iter_mut().find(|k| k.0 == key) {
                Some(k) => k.1 = t,
                None => self.motion.knobs.push((key, t)),
            }
        }
        // A switch pressed away from its knob: the knob is on its way over already.
        let ahead = self.input.toggle_drag.as_ref().filter(|d| !d.lifted()).map(|d| d.key);
        if let Some(key) = ahead.filter(|key| !self.motion.knobs.iter().any(|k| k.0 == *key)) {
            self.motion.knobs.push((key, self.get_bool(key) as u8 as f32));
        }
        let targets: Vec<f32> = self.motion.knobs.iter().map(|k| (self.get_bool(k.0) != (ahead == Some(k.0))) as u8 as f32).collect();
        for (k, t) in self.motion.knobs.iter_mut().zip(targets) {
            if dragged.is_none_or(|d| d.0 != k.0) {
                ease(&mut k.1, t, 0.01);
            }
        }
        let held = self.held();
        if let Some(key) = held.filter(|key| !self.motion.holds.iter().any(|h| h.0 == *key)) {
            self.motion.holds.push((key, 0.0));
        }
        for h in self.motion.holds.iter_mut() {
            ease(&mut h.1, if held == Some(h.0) { 1.0 } else { 0.0 }, 0.01);
        }
        self.motion.holds.retain(|h| h.1 > 0.0 || held == Some(h.0));
        self.motion.knobs.retain(|k| (k.1 != 0.0 && k.1 != 1.0) || dragged.is_some_and(|d| d.0 == k.0) || ahead == Some(k.0));
        // Hover highlights fade in and out (a little quicker than the rest).
        if let Some(h) = self.input.hover {
            if !self.motion.glows.iter().any(|g| g.0 == h) {
                self.motion.glows.push((h, 0.0));
            }
        }
        let quick = 1.0 - (1.0f32 - 0.40).powf(dt / 15.625);
        for g in self.motion.glows.iter_mut() {
            let target = if self.input.hover == Some(g.0) { 1.0 } else { 0.0 };
            let d = target - g.1;
            if d.abs() < 0.01 {
                g.1 = target;
            } else {
                g.1 += d * quick;
                busy = true;
            }
        }
        let hover = self.input.hover;
        self.motion.glows.retain(|g| g.1 > 0.0 || Some(g.0) == hover);
        // Something held and pulled: the clock keeps going until it's let go, instead of starting
        // over with every move of the mouse.
        busy |= self.input.toggle_drag.as_ref().or(self.input.tab_drag.as_ref()).is_some_and(|d| d.moved);
        // A setting found by search, lit up.
        if let Some((_, t0)) = self.navigation.flash {
            if t0.elapsed().as_secs_f32() * 1000.0 >= FLASH_MS {
                self.navigation.flash = None;
            } else {
                busy = true;
            }
        }
        busy |= self.auto_tick(dt);
        // The page scrolls by itself (see `sheet`): this only keeps up with where it is.
        busy |= self.steer();
        if let Some(shift) = &self.motion.shift {
            if self.passed(shift.since) >= SHIFT_MS {
                self.motion.shift = None;
            } else {
                busy = true;
            }
        }
        // The page coming in.
        if let Some(t0) = self.motion.entered {
            if self.passed(t0) >= entrance_ms(self.rows.placed.len(), self.motion.tab_fade) {
                self.motion.entered = None;
            } else {
                busy = true;
            }
        }
        let keys = changed(&knobs, &self.motion.knobs);
        let moved = tab != self.motion.tab.1;
        // What follows the pointer or slides is painted on every frame of the display; what only
        // fades, about 60 times a second in the soft look.
        let urgent = !self.soft() || slid.is_some() || moved || !keys.is_empty() || !walls_moved.is_empty();
        let mut areas: Vec<Option<Area>> = changed(&glows, &self.motion.glows).into_iter().map(|hit| self.lit_area(hit)).collect();
        for key in changed(&holds, &self.motion.holds).into_iter().chain(keys).chain(slid).chain(walls_moved).chain(flashed) {
            areas.push(if key == "tabs" { self.tabs_area() } else { self.row_area(key) });
        }
        if moved {
            areas.push(self.tabs_area());
        }
        for area in areas.into_iter().flatten() {
            let (layer, r) = match area {
                Area::Still(r) => (0, r),
                Area::Page(r) => (1, r),
            };
            self.motion.dirty[layer] = Some(join(self.motion.dirty[layer], r));
        }
        if self.rows.placed.is_empty() {
            // Nothing laid out yet: the whole window.
            self.motion.painted = now;
            self.repaint();
        } else if entering {
            self.motion.painted = now;
            let _ = self.paint_coming(shifting);
        } else if self.motion.dirty.iter().any(Option::is_some) && (!busy || urgent || now.duration_since(self.motion.painted).as_secs_f32() >= 0.015) {
            self.motion.painted = now;
            let [still, page] = std::mem::take(&mut self.motion.dirty);
            if let Some(part) = still {
                let _ = self.paint_still(Some(part));
            }
            if let Some(part) = page {
                let _ = self.paint_page(part);
            }
        }
        if !busy {
            self.motion.frames.stop();
            self.motion.anim_last = None;
        }
    }

    /// The part of the window the page shows in: right of the sidebar, and under whatever stays put.
    fn page_area(&self) -> RECT {
        let s = self.s;
        let top = if !self.rows.tabs.is_empty() { 117.0 * s } else if self.soft() { 0.0 } else { 28.0 * s };
        RECT { left: (NAV_W * s + 1.0).round() as i32, top: top.round() as i32, right: self.w as i32, bottom: self.h as i32 }
    }

    /// Keeps the page going where it's scrolled to, or puts it where something else has moved it.
    /// True while it's on its way.
    fn steer(&mut self) -> bool {
        let was = self.art.canvas.shown;
        let (mut y, _) = self.art.canvas.look();
        // Moved at once: the bar dragged, another page, a setting that was searched for.
        if self.navigation.scroll != was {
            y = self.navigation.scroll;
            self.cover(y, y);
            self.art.canvas.put(y);
        }
        self.navigation.scroll = y;
        let to = self.navigation.scroll_to.round();
        if self.art.canvas.heading() != to {
            if self.document.cfg.animation.reduce_motion {
                self.cover(to, to);
                self.art.canvas.put(to);
                self.navigation.scroll = to;
            } else if !self.art.canvas.just_left() {
                self.cover(y, to);
                self.art.canvas.glide(to);
            }
        }
        let going = self.art.canvas.look().1 || self.art.canvas.heading() != to;
        if !going {
            self.art.canvas.tidy(self.h as i32);
        }
        going
    }

    /// Draws what isn't there yet of what the page shows on its way from `a` to `b`.
    fn cover(&mut self, a: f32, b: f32) {
        let h = self.h as i32;
        let (from, to) = (a.min(b).floor() as i32, a.max(b).ceil() as i32 + h);
        // (A little more than needed, so not every turn of the wheel draws.)
        let (above, below) = ((from - h / 3).max(0), (to + h / 3).min(self.navigation.content_h.ceil() as i32).max(to));
        let missing = match self.art.canvas.drawn {
            Some((top, bottom)) if from <= bottom && to >= top => [(from < top).then_some((above, top)), (to > bottom).then_some((bottom, below))],
            _ => {
                self.art.canvas.drawn = None;
                [Some((from, to)), None]
            }
        };
        for (top, bottom) in missing.into_iter().flatten() {
            self.draw_page(top, bottom);
        }
    }

    /// Draws the page from `top` to `bottom`, next to what's drawn of it already.
    fn draw_page(&mut self, top: i32, bottom: i32) {
        let area = RECT { top, bottom, ..self.page_area() };
        let part = rect(area.left as f32, top as f32, area.right as f32, bottom as f32);
        if let Ok(page) = self.art.canvas.page.cast()
            && self.paint_on(&page, Layer::Page, Some(part), area, area.left).is_ok()
        {
            self.art.canvas.painted(top, bottom);
        }
    }

    /// Where the tabs' bar and its swollen pill are drawn.
    fn tabs_area(&self) -> Option<Area> {
        let (a, b) = (self.rows.tabs.first()?.2, self.rows.tabs.last()?.2);
        let s = self.s;
        Some(Area::Still(rect(a.left - 20.0 * s, (soft::TABS.0 - 16.0) * s, b.right + 20.0 * s, (soft::TABS.1 + 16.0) * s)))
    }

    /// Where row `key` is drawn.
    fn row_area(&self, key: &str) -> Option<Area> {
        Some(self.card_area(self.rows.placed.iter().find(|p| p.row.key == key)?.card))
    }

    /// Where a card is drawn: the Windows look lights it up a little past its edges.
    fn card_area(&self, card: D2D_RECT_F) -> Area {
        Area::Page(if self.soft() { card } else { grown(card, 10.0 * self.s) })
    }

    /// What's drawn differently while the mouse is over `hit` (None: nothing).
    fn lit_area(&self, hit: Hit) -> Option<Area> {
        let s = self.s;
        let card = |i: usize| self.rows.placed.get(i).map(|p| self.card_area(p.card));
        match hit {
            Hit::Caption(_) => Some(Area::Still((0..3).fold(self.caption_rect(0), |all, i| join(Some(all), self.caption_rect(i))))),
            Hit::Nav(i) => Some(Area::Still(self.nav_rect(i))),
            Hit::Tab(_) => self.tabs_area(),
            Hit::Reset => Some(Area::Still(grown(self.reset_rect(), 2.0 * s))),
            Hit::Past | Hit::Future | Hit::Back => {
                let r = rect(NAV_W * s, 20.0 * s, self.w, 76.0 * s);
                Some(if self.rows.tabs.is_empty() { Area::Page(r) } else { Area::Still(r) })
            }
            Hit::Search => (!self.soft()).then(|| Area::Still(self.search_rect())),
            // In the soft look, switches and sliders are the same under the mouse.
            Hit::Row(i) if !self.soft() || matches!(self.rows.placed.get(i)?.row.kind, Kind::Choice(_) | Kind::Button(_)) => card(i),
            Hit::Row(_) => None,
            Hit::Open(i) => card(i),
            Hit::Sample(i, k) => {
                let p = self.rows.placed.get(i)?;
                match &p.row.kind {
                    Kind::Wall(wall) => self.wall_part(wall, p.card, k).map(|r| Area::Page(grown(r, 8.0 * s))),
                    Kind::Choice(options) if pictured(&p.row) => {
                        let r = self.picture_rect(p.card, options.len(), k);
                        Some(Area::Page(grown(rect(r.left, r.top, r.right, r.bottom + PICTURE_NAME * s), 7.0 * s)))
                    }
                    _ => card(i),
                }
            }
        }
    }

    /// The row whose switch or slider is held down.
    fn held(&self) -> Option<&'static str> {
        if let Some(drag) = self.input.tab_drag.as_ref().or(self.input.toggle_drag.as_ref()) {
            // (A click elsewhere: nothing's lifted while the pill or knob slides there.)
            return drag.lifted().then_some(drag.key);
        }
        let i = match (self.input.dragging, self.input.pressed) {
            (Some(i), _) | (None, Some(Hit::Row(i))) => i,
            _ => return None,
        };
        self.rows.placed.get(i).map(|p| p.row.key)
    }

    /// How far row `key`'s knob has swollen.
    fn swell(&self, key: &str) -> f32 {
        self.motion.holds.iter().find(|h| h.0 == key).map_or(0.0, |h| h.1)
    }

    /// The place of the tab on show, from the left.
    fn tab_on(&self) -> Option<f32> {
        self.rows.tabs.iter().position(|t| Some(t.0) == self.navigation.sub).map(|i| i as f32)
    }

    /// Where the pill is going: under the pointer while it's dragged, to a tab while that's
    /// pressed, else to the tab on show.
    fn pill_at(&self) -> Option<f32> {
        match (self.input.tab_drag.as_ref().filter(|d| d.moved), self.rows.tabs.first()) {
            (Some(d), Some((_, _, first))) => Some(tab_under(d.x, first.left, first.right - first.left, self.rows.tabs.len())),
            _ => match self.input.pressed {
                Some(Hit::Tab(index)) => self.rows.tabs.iter().position(|t| t.0 == index).map(|i| i as f32),
                _ => self.tab_on(),
            },
        }
    }

    fn knob(&self, key: &str) -> f32 {
        self.motion.knobs.iter().find(|k| k.0 == key).map_or(self.get_bool(key) as u8 as f32, |k| k.1)
    }

    // ------------------------------------------------------------------ drawing

    /// Another kind of background: the page as it was stays on top and fades out, over the new one.
    fn fade_over(&mut self) -> Result<()> {
        let kind = self.document.cfg.background_kind();
        let was = std::mem::replace(&mut self.art.kind, kind);
        if was.is_empty() || was == self.art.kind || crate::motion::reduced() {
            return Ok(());
        }
        let next = Canvas::new(&self.gfx, self.w, self.h)?;
        self.faded();
        let all = self.gfx.root.Children()?;
        all.InsertBelow(&next.stage, &self.art.canvas.stage)?;
        self.gfx.cross_fade(&self.art.canvas.stage.cast()?, &[&next.stage.cast()?])?;
        self.art.leaving = Some(std::mem::replace(&mut self.art.canvas, next));
        unsafe { SetTimer(self.hwnd, TIMER_FADED, crate::gfx::CROSS_FADE_MS + 60, None) };
        Ok(())
    }

    fn faded(&mut self) {
        if let Some(old) = self.art.leaving.take() {
            let _ = self.gfx.root.Children().and_then(|c| c.Remove(&old.stage));
        }
    }

    fn draw(&mut self) {
        let _ = self.fade_over();
        let next = SettingsBackdrop::new(&self.document.cfg, self.dark);
        if next.material != self.backdrop.material {
            self.backdrop = SettingsBackdrop::apply(self.hwnd, &self.document.cfg, self.dark);
        } else {
            self.backdrop = SettingsBackdrop { available: self.backdrop.available, ..next };
        }
        if !self.backdrop.available {
            self.backdrop.surface.a = 1.0;
            self.backdrop.sidebar_alpha = 1.0;
        }
        if self.ensure_fonts().is_err() {
            return;
        }
        self.layout();
        let _ = self.prepare_pictures();
        let _ = self.prepare_styles();
        let _ = self.paint();
    }

    /// Nothing changed its place: paint again without measuring every row's text again.
    fn repaint(&mut self) {
        if self.rows.placed.is_empty() {
            self.draw();
        } else {
            let _ = self.paint();
        }
    }

    // Render locally. PrintWindow cannot service a synchronous request from its own UI thread.
    fn snapshot(&self) -> Result<crate::snapshot::Snap> {
        let (w,h) = (self.w.round() as u32,self.h.round() as u32);
        if w == 0 || h == 0 || w.saturating_mul(h) > 10_000_000 { return Err(Error::from(E_FAIL)); }
        unsafe {
            let size = D2D_SIZE_U { width:w, height:h };
            let ctx = self.gfx.new_icon_context()?;
            let bitmap = ctx.CreateBitmap(size,None,0,&crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET))?;
            ctx.SetTarget(&bitmap);
            ctx.BeginDraw();
            let result = self.paint_into(ctx.clone(), POINT::default(), true, Layer::All, None);
            ctx.EndDraw(None,None)?;
            ctx.SetTarget(None::<&ID2D1Image>);
            result?;
            let cpu = ctx.CreateBitmap(size,None,0,&crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
            cpu.CopyFromBitmap(None,&bitmap,None)?;
            let map = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut pixels = Vec::with_capacity((w*h*4) as usize);
            for y in 0..h {
                pixels.extend_from_slice(std::slice::from_raw_parts(map.bits.add(y as usize * map.pitch as usize),(w*4) as usize));
            }
            cpu.Unmap()?;
            Ok(crate::snapshot::Snap { pixels,w,h,taken:Instant::now(),inset:self.inset,dark:self.dark,no_border:true,shadow:true })
        }
    }

    /// The whole window as it looks now, to move in its place.
    fn picture(&self) -> Result<CompositionDrawingSurface> {
        let surface = self.gfx.new_surface(self.w, self.h)?;
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw(&surface.cast()?, &mut off, crate::lang::rtl())?;
        let result = self.paint_into(ctx.clone(), off, true, Layer::All, None);
        drawing.end()?;
        result.map(|_| surface)
    }

    /// Paints the window: what stays put, and as much of the page as shows (the rest once it's
    /// scrolled to).
    fn paint(&mut self) -> Result<()> {
        self.motion.dirty = [None; 2];
        self.motion.settled = self.settled();
        self.art.canvas.frame(self.page_area())?;
        let still = self.paint_still(None);
        self.art.canvas.drawn = None;
        let (top, bottom) = self.showing();
        self.draw_page(top, bottom);
        self.paint_bar()?;
        self.steer();
        still
    }

    /// A frame of a page coming in, or of rows that come and go: only what still moves, and what
    /// was to be painted anyway. (`shifting`: rows came or went, up to this very frame.)
    fn paint_coming(&mut self, shifting: bool) -> Result<()> {
        let [mut still, page] = std::mem::take(&mut self.motion.dirty);
        let now = self.settled();
        let settled = std::mem::replace(&mut self.motion.settled, now);
        // With tabs the title stays put with them, apart from the page: it comes in all the same.
        if settled == 0 && !self.rows.tabs.is_empty() && !self.motion.tab_fade && !shifting {
            still = Some(join(still, rect((NAV_W * self.s).floor(), 0.0, self.w, 160.0 * self.s)));
        }
        if let Some(part) = still {
            self.paint_still(Some(part))?;
        }
        if self.art.canvas.drawn.is_none() {
            let (top, bottom) = self.showing();
            self.draw_page(top, bottom);
        } else {
            let from = if shifting { Some(0.0) } else { self.unsettled_from(settled) };
            let area = self.page_area();
            let moving = from.map(|y| rect(area.left as f32, y, area.right as f32, PAST_THE_END));
            if let Some(part) = moving.map_or(page, |m| Some(join(page, m))) {
                self.paint_page(part)?;
            }
        }
        self.paint_bar()
    }

    /// From where down the page things still come in when the first `settled` of its title and rows
    /// are there. None: everything is.
    fn unsettled_from(&self, settled: usize) -> Option<f32> {
        match settled {
            0 | 1 => Some(0.0),
            // (From the row above it: its header, and the edge of its card.)
            n => self.rows.placed.get(n - 1).map(|_| self.rows.placed[n - 2].card.bottom - 10.0 * self.s),
        }
    }

    /// From where to where the page shows, until it's where it's going.
    fn showing(&self) -> (i32, i32) {
        let (a, b) = (self.navigation.scroll, self.navigation.scroll_to);
        (a.min(b).floor() as i32, a.max(b).ceil() as i32 + self.h as i32)
    }

    fn paint_bar(&mut self) -> Result<()> {
        let bar = self.bar().map(|(_, bar, track)| (bar, track));
        let wide = self.input.bar_hover || self.input.bar_drag.is_some();
        let top = if self.soft() { 0.0 } else { (28.0 * self.s).round() };
        let color = palette(self.dark, self.accent).strong;
        self.art.canvas.scroll_bar(bar, self.navigation.max_scroll, (self.w, self.h), top, self.s, color, wide)
    }

    /// Paints what stays put, or only `part` of it.
    fn paint_still(&self, part: Option<D2D_RECT_F>) -> Result<()> {
        let all = RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 };
        self.paint_on(&self.art.canvas.still.cast()?, Layer::Still, part, all, 0)
    }

    /// Paints `part` of the (unscrolled) page where it shows.
    fn paint_page(&mut self, part: D2D_RECT_F) -> Result<()> {
        let Some(drawn) = self.art.canvas.drawn else { return Ok(()) };
        let (top, bottom) = self.showing();
        if (part.top < top as f32 && drawn.0 < top) || (part.bottom > bottom as f32 && drawn.1 > bottom) {
            // It goes on out of sight: that's drawn again once it's scrolled to.
            let drawn = (drawn.0.max(top), drawn.1.min(bottom));
            self.art.canvas.drawn = (drawn.0 < drawn.1).then_some(drawn);
        }
        self.paint_drawn(part)
    }

    /// Paints `part` of the page, wherever it's drawn already.
    fn paint_drawn(&self, part: D2D_RECT_F) -> Result<()> {
        let Some((top, bottom)) = self.art.canvas.drawn else { return Ok(()) };
        let area = RECT { top, bottom, ..self.page_area() };
        self.paint_on(&self.art.canvas.page.cast()?, Layer::Page, Some(part), area, area.left)
    }

    /// Paints `part` of a layer, inside `all`, on a picture that starts `left` pixels in.
    fn paint_on(&self, interop: &ICompositionDrawingSurfaceInterop, layer: Layer, part: Option<D2D_RECT_F>, all: RECT, left: i32) -> Result<()> {
        let r = part.map_or(all, |r| RECT {
            left: (r.left.floor() as i32).max(all.left),
            top: (r.top.floor() as i32).max(all.top),
            right: (r.right.ceil() as i32).min(all.right),
            bottom: (r.bottom.ceil() as i32).min(all.bottom),
        });
        if r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let on = RECT { left: r.left - left, right: r.right - left, ..r };
        let mut off = POINT::default();
        let (ctx, drawing) = crate::gfx::begin_draw_part(interop, part.map(|_| &on), &mut off, crate::lang::rtl())?;
        let off = POINT { x: off.x - r.left, y: off.y - r.top };
        let clip = rect(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32);
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = self.paint_into(ctx.clone(), off, false, layer, Some(clip));
        unsafe { ctx.PopAxisAlignedClip() };
        drawing.end()?;
        result
    }

    /// Draws the window, or one layer of it. With `part`, only what reaches into it needs drawing
    /// (the caller keeps the drawing inside it).
    fn paint_into(&self, ctx: ID2D1DeviceContext, off: POINT, opaque: bool, layer: Layer, part: Option<D2D_RECT_F>) -> Result<()> {
        let s = self.s;
        let part = part.unwrap_or(rect(0.0, 0.0, self.w, self.h));
        let soft = self.soft();
        let accent = if soft { soft::accent(self.dark) } else if self.dark { rgba(0.94, 0.74, 0.87, 1.0) } else { self.accent };
        let pal = palette(self.dark, accent);
        let Some(f) = self.art.fonts.as_ref() else { return Ok(()) };
        unsafe {
            ctx.SetDpi(96.0, 96.0);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
            let bg = if self.dark { 0.12 } else { 0.96 };
            ctx.Clear(Some(&rgba(bg,bg,bg,if opaque {1.0} else {0.0})));
            // DWM supplies the live material outside the drawing surface. Approximate
            // it in the animation from wallpaper only, never other windows' pixels.
            if let Some([r, g, b]) = self.flat.filter(|_| opaque) {
                ctx.Clear(Some(&rgba(r, g, b, 1.0)));
            } else if opaque && self.backdrop.available && self.backdrop.material != DWMSBT_NONE
                && let Some((monitor, ready)) = &self.wallpaper
                && let Some(pic) = ready.get()
                && let acrylic = self.dark && self.backdrop.material == DWMSBT_TRANSIENTWINDOW
                && let pixels = if acrylic { std::borrow::Cow::Owned(dark_acrylic(&pic.pixels)) } else { std::borrow::Cow::Borrowed(&pic.pixels[..]) }
                && let Ok(bitmap) = ctx.CreateBitmap(D2D_SIZE_U { width: pic.w, height: pic.h },
                    Some(pixels.as_ptr().cast()), pic.w * 4, &crate::gfx::icon_bitmap_properties(D2D1_BITMAP_OPTIONS_NONE))
            {
                let origin = crate::gfx::origin(self.hwnd);
                {
                    let area = rect((monitor.left-origin.x) as f32, (monitor.top-origin.y) as f32,
                        (monitor.right-origin.x) as f32, (monitor.bottom-origin.y) as f32);
                    // (Behind a mirrored window, the same place counted from its right edge.)
                    let area = if self.gfx.mirrored() { rect(self.w - area.right, area.top, self.w - area.left, area.bottom) } else { area };
                    let amount = if acrylic { 1.0 } else if self.backdrop.material == DWMSBT_MAINWINDOW { 0.16 } else { 0.40 };
                    ctx.show_bitmap(&bitmap, Some(&area), amount, D2D1_INTERPOLATION_MODE_LINEAR, None);
                }
            }
            let result = (|| -> Result<()> {
                let brush = |c: D2D1_COLOR_F, a: f32| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: c.a * a, ..c }, None);
                let fill_rr = |r: D2D_RECT_F, rad: f32, c: D2D1_COLOR_F, a: f32| -> Result<()> {
                    ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, &brush(c, a)?);
                    Ok(())
                };
                let stroke_rr = |r: D2D_RECT_F, rad: f32, c: D2D1_COLOR_F, a: f32| -> Result<()> {
                    ctx.DrawRoundedRectangle(&crate::gfx::ring(r, rad, s.max(1.0).round()), &brush(c, a)?, s.max(1.0).round(), None);
                    Ok(())
                };
                let circle = |x: f32, y: f32, r: f32, c: D2D1_COLOR_F, a: f32| -> Result<()> {
                    ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: r, radiusY: r }, &brush(c, a)?);
                    Ok(())
                };
                let text = |t: &str, fmt: &IDWriteTextFormat, r: D2D_RECT_F, c: D2D1_COLOR_F, a: f32, align: DWRITE_TEXT_ALIGNMENT, centre_v: bool| -> Result<()> {
                    fmt.SetTextAlignment(align)?;
                    fmt.SetParagraphAlignment(if centre_v { DWRITE_PARAGRAPH_ALIGNMENT_CENTER } else { DWRITE_PARAGRAPH_ALIGNMENT_NEAR })?;
                    fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                    ctx.say(&wide(t), fmt, &r, &brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                    Ok(())
                };
                let pen = soft::Pen { ctx: &ctx, s, dark: self.dark, pal: &pal };
                let seen = |r: D2D_RECT_F| meets(&part, &grown(r, 6.0 * s));
                let white = rgba(1.0, 1.0, 1.0, 1.0);
                let lead = DWRITE_TEXT_ALIGNMENT_LEADING;
                let centre = DWRITE_TEXT_ALIGNMENT_CENTER;
                let trail = DWRITE_TEXT_ALIGNMENT_TRAILING;

                let nav_w = NAV_W * s;
                if layer != Layer::Page {
                    let [r, g, b] = sidebar_rgb(self.dark).map(|channel| channel as f32 / 255.0);
                    fill_rr(rect(0.0, 0.0, NAV_W * s, self.h), 0.0, rgba(r, g, b, self.backdrop.sidebar_alpha), 1.0)?;
                    if let Some(logo) = self.art.logo.as_ref().filter(|_| !soft) {
                        let dest = rect(20.0 * s, 27.0 * s, 48.0 * s, 55.0 * s);
                        ctx.show_bitmap(logo, Some(&dest), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None);
                    }
                    if !soft {
                        text(crate::lang::t("Not Another Dock"), &f.section, rect(58.0 * s, 20.0 * s, 212.0 * s, 62.0 * s), pal.text, 1.0, lead, true)?;
                    }
                    // The search box, like Windows Settings' "Find a setting".
                    if seen(self.search_rect()) {
                        let r = self.search_rect();
                        let typing = match &self.input.editing {
                            Some(("search", t)) => Some(t),
                            _ => None,
                        };
                        if soft {
                            pen.field(r, 15.0 * s, typing.is_some(), 1.0)?;
                        } else {
                            let field = if self.dark { rgba(0.0, 0.0, 0.0, 0.16) } else { pal.ctl };
                            fill_rr(r, 7.0 * s, field, 1.0)?;
                            if typing.is_none() {
                                fill_rr(r, 4.0 * s, pal.subtle, self.glow(Hit::Search) * 0.6)?;
                            }
                            stroke_rr(r, 7.0 * s, pal.ctl_stroke, 1.0)?;
                            if typing.is_some() {
                                fill_rr(rect(r.left + 1.0 * s, r.bottom - 2.0 * s, r.right - 1.0 * s, r.bottom), 1.0 * s, pal.accent, 1.0)?;
                            }
                        }
                        text("\u{E721}", &f.chevron, rect(r.left, r.top, r.left + 34.0 * s, r.bottom), pal.text2, 1.0, centre, true)?;
                        let inner = rect(r.left + 32.0 * s, r.top + 2.0 * s, r.right - 12.0 * s, r.bottom - 2.0 * s);
                        let fmt = &f.body;
                        let room = inner.right - inner.left - 4.0 * s;
                        let shift = typing.map_or(0.0, |t| (self.text_width(&t.before(t.caret()), fmt) - room).max(0.0));
                        let x0 = r.left + 34.0 * s - shift;
                        let cy = (r.top + r.bottom) / 2.0;
                        ctx.PushAxisAlignedClip(&inner, D2D1_ANTIALIAS_MODE_ALIASED);
                        if let Some(t) = typing {
                            let (sa, sb) = t.selection();
                            if sa != sb {
                                let (xa, xb) = (x0 + self.text_width(&t.before(sa), fmt), x0 + self.text_width(&t.before(sb), fmt));
                                fill_rr(rect(xa, cy - 10.0 * s, xb, cy + 10.0 * s), 2.0 * s, pal.accent, 0.45)?;
                            }
                        }
                        let value = self.query_now();
                        let (shown, colour) = if value.is_empty() && typing.is_none() { (if soft { crate::lang::t("Search") } else { crate::lang::t("Find  ·  Ctrl+F") }.to_string(), pal.text2) } else { (value, pal.text) };
                        fmt.SetTextAlignment(lead)?;
                        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                        ctx.say(&wide(&shown), fmt, &rect(x0, r.top, x0 + 10_000.0, r.bottom), &brush(colour, 1.0)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                        if let Some(t) = typing {
                            let cx = (x0 + self.text_width(&t.before(t.caret()), fmt)).round();
                            fill_rr(rect(cx, cy - 9.0 * s, cx + (1.5 * s).max(1.0), cy + 9.0 * s), 0.0, pal.text, 1.0)?;
                        }
                        ctx.PopAxisAlignedClip();
                    }
                    // Navigation pane, straight on the Mica.
                    for (i, (icon, name)) in PAGES.iter().enumerate() {
                        let name = crate::lang::t(name);
                        let r = self.nav_rect(i);
                        if !seen(r) {
                            continue;
                        }
                        let new = if i == WALLPAPERS_PAGE { crate::wallpapers::new_count() } else { 0 };
                        let badge = || -> Result<()> {
                            if new > 0 {
                                let cy = (r.top + r.bottom) / 2.0;
                                let b = rect(r.right - 30.0 * s, cy - 9.0 * s, r.right - 8.0 * s, cy + 9.0 * s);
                                fill_rr(b, 9.0 * s, rgba(1.0, 0.27, 0.23, 1.0), 1.0)?;
                                text(&new.min(99).to_string(), &f.caption, b, white, 1.0, centre, true)?;
                            }
                            Ok(())
                        };
                        if soft {
                            let active = self.navigation.page == i;
                            let tile = pen.page(i, r, active, self.glow(Hit::Nav(i)))?;
                            text(icon, &f.chevron, tile, white, 1.0, centre, true)?;
                            text(name, &f.body, rect(r.left + 38.0 * s, r.top, r.right, r.bottom), if active { white } else { pal.text }, 1.0, lead, true)?;
                            badge()?;
                            continue;
                        }
                        // The hover highlight fades in and out; the page on show keeps it.
                        let lit = if i == self.navigation.page { 1.0 } else { self.glow(Hit::Nav(i)) };
                        if lit > 0.0 {
                            let c = if self.input.pressed == Some(Hit::Nav(i)) { pal.subtle_press } else { pal.subtle };
                            fill_rr(r, 7.0 * s, c, lit)?;
                        }
                        // Pressed: the icon nudges in, like WinUI's.
                        let nudge = if self.input.pressed == Some(Hit::Nav(i)) { 2.0 * s } else { 0.0 };
                        let active = self.navigation.page == i;
                        let tint = if active { pal.accent } else { pal.text2 };
                        text(icon, &f.nav_icon, rect(r.left + nudge, r.top, r.left + 42.0*s, r.bottom), tint, 1.0, centre, true)?;
                        let font = if active { &f.section } else { &f.body };
                        text(name, font, rect(r.left + 44.0*s, r.top, r.right, r.bottom), pal.text, 1.0, lead, true)?;
                        badge()?;
                    }
                    // Main settings surface.
                    let layer = rect(nav_w, 0.0, self.w + 16.0 * s, self.h + 16.0 * s);
                    let surface = self.backdrop.surface;
                    fill_rr(layer, 0.0, surface, 1.0)?;
                    if soft {
                        pen.sidebar_edge(nav_w, self.h)?;
                    } else {
                        fill_rr(rect(nav_w, 0.0, nav_w + s, self.h), 0.0, pal.text, 0.09)?;
                    }
                    let maximize = if IsZoomed(self.hwnd).as_bool() { "\u{E923}" } else { "\u{E922}" };
                    for (index, glyph) in ["\u{E921}", maximize, "\u{E8BB}"].iter().enumerate() {
                        if soft {
                            // The mouse over one shows the signs on all three.
                            let lit = (0..3).map(|i| self.glow(Hit::Caption(i))).fold(0.0, f32::max);
                            pen.caption(index, self.input.pressed == Some(Hit::Caption(index)), lit, IsZoomed(self.hwnd).as_bool())?;
                            continue;
                        }
                        let bounds = self.caption_rect(index);
                        let hover = self.glow(Hit::Caption(index));
                        let bg = if index == 2 { rgba(0.78, 0.13, 0.2, 1.0) } else { pal.subtle };
                        fill_rr(bounds, 0.0, bg, hover)?;
                        let ink = if index == 2 && hover > 0.5 { rgba(1.0, 1.0, 1.0, 1.0) } else { pal.text2 };
                        text(glyph, &f.chevron, bounds, ink, 1.0, centre, true)?;
                    }
                }
                // (The page's own layer isn't scrolled, and is cut off where it shows.)
                let below = |top: f32| if layer == Layer::Page { part } else { rect(nav_w + 1.0, top, self.w, self.h) };
                ctx.PushAxisAlignedClip(&below(if soft { 0.0 } else { 28.0 * s }), D2D1_ANTIALIAS_MODE_ALIASED);
                let dy = if layer == Layer::Page { 0.0 } else { -self.navigation.scroll };
                let left = self.column().0;
                let (ty0, ta) = self.entrance(0);
                // Sliding in sideways (a card's page opening, or back from one).
                let slide_to = |i: usize| ctx.SetTransform(&Matrix3x2::translation(off.x as f32 + self.entrance_x(i), off.y as f32));
                slide_to(0);
                let title_y = ty0 + if self.rows.tabs.is_empty() { dy } else { 0.0 };
                let (t0, t1) = (28.0 * s + title_y, 68.0 * s + title_y);
                // (With tabs under it, the title stays put.)
                let mine = layer == Layer::All || (layer == Layer::Still) != self.rows.tabs.is_empty();
                let title_seen = mine && seen(rect(nav_w, t0, self.w, t1));
                if soft && title_seen {
                    let arrow = |forward: bool, there: bool, hit: Hit| {
                        let lit = if self.input.pressed == Some(hit) { 2.0 } else { self.glow(hit) };
                        pen.arrow(shifted(&soft::arrow_rect(forward, left, s), title_y), forward, there, lit, ta)
                    };
                    let (a, b) = (soft::arrow_rect(false, left, s), soft::arrow_rect(true, left, s));
                    pen.raised(shifted(&rect(a.left, a.top, b.right, b.bottom), title_y), 0.0, false, ta)?;
                    arrow(false, !self.navigation.past.is_empty(), Hit::Past)?;
                    arrow(true, !self.navigation.future.is_empty(), Hit::Future)?;
                }
                let title_left = left + if soft { soft::ARROWS * s } else { 0.0 };
                match self.rows.crumb.filter(|_| title_seen) {
                    // On a card's own page: a back arrow, then "Page › Card".
                    Some((child, parent_w)) => {
                        let lit = self.glow(Hit::Back);
                        let arrow = rect(left, t0 + 2.0 * s, left + 36.0 * s, t1 - 2.0 * s);
                        if soft {
                            // (The two arrows are there already.)
                        } else if lit > 0.0 {
                            let c = if self.input.pressed == Some(Hit::Back) { pal.subtle_press } else { pal.subtle };
                            fill_rr(arrow, 4.0 * s, c, lit * ta)?;
                        }
                        if !soft {
                            text(if crate::lang::rtl() { "\u{E72A}" } else { "\u{E72B}" }, &f.nav_icon, arrow, pal.text, ta, centre, true)?;
                        }
                        let x = if soft { title_left } else { left + 48.0 * s };
                        text(crate::lang::t(PAGES[self.navigation.page].1), &f.title, rect(x, t0, x + parent_w + 4.0 * s, t1), if lit > 0.5 { pal.text } else { pal.text2 }, ta, lead, true)?;
                        let x = x + parent_w;
                        text(crate::lang::more(), &f.nav_icon, rect(x + 6.0 * s, t0 + 4.0 * s, x + 34.0 * s, t1), pal.text2, ta, centre, true)?;
                        text(child, &f.title, rect(x + 40.0 * s, t0, self.w, t1), pal.text, ta, lead, true)?;
                    }
                    None if title_seen => {
                        let title = if self.query_now().trim().is_empty() { crate::lang::t(PAGES[self.navigation.page].1) } else { crate::lang::t("Search results") };
                        text(title, &f.title, rect(title_left, t0, self.w, t1), pal.text, ta, lead, true)?;
                        if self.navigation.page == WALLPAPERS_PAGE && self.query_now().trim().is_empty() {
                            let (column, width) = self.column();
                            text(&crate::wallpapers::status(), &f.caption, rect(title_left, t0, column + width, t1), pal.text2, ta, DWRITE_TEXT_ALIGNMENT_TRAILING, true)?;
                        }
                    }
                    None => {}
                }
                if layer != Layer::Page && !self.rows.tabs.is_empty() && seen(rect(nav_w, 28.0 * s + ty0, self.w, 126.0 * s + ty0)) {
                    let offset = ty0;
                    let reset = shifted(&self.reset_rect(), offset);
                    fill_rr(reset, 6.0*s, pal.subtle, self.glow(Hit::Reset)*ta)?;
                    let sign = if soft { 32.0 } else { 28.0 } * s;
                    text("\u{E72C}", &f.chevron, rect(reset.left, reset.top, reset.left + sign, reset.bottom), pal.text2, ta, centre, true)?;
                    text(self.reset_label(), &f.caption, rect(reset.left + sign, reset.top, reset.right, reset.bottom), pal.text2, ta, lead, true)?;
                    let base = 116.0*s + offset;
                    let names = || -> Result<()> {
                        for &(index, title, tab) in &self.rows.tabs {
                            let tab = shifted(&tab, offset);
                            // In the soft look the name under the pill is the lit one, as it passes.
                            let under = self.rows.tabs.get(self.motion.tab.1.round().max(0.0) as usize).map(|t| t.0);
                            let active = if soft { Some(index) == under } else { Some(index) == self.navigation.sub };
                            let tint = if active { pal.accent } else if self.input.hover == Some(Hit::Tab(index)) { pal.text } else { pal.text2 };
                            if soft {
                                text(title, &f.body, tab, if active { pal.text } else { tint }, ta, centre, true)?;
                                continue;
                            }
                            text(title, &f.body, tab, tint, ta, lead, true)?;
                            if active {
                                fill_rr(rect(tab.left, base-2.0*s, tab.right, base), s, pal.accent, ta)?;
                            }
                        }
                        Ok(())
                    };
                    match (soft, self.rows.tabs.first(), self.rows.tabs.last()) {
                        (true, Some(a), Some(b)) => {
                            let x = self.motion.tab.1 * (a.2.right - a.2.left);
                            let on = shifted(&rect(a.2.left + x, a.2.top, a.2.right + x, a.2.bottom), offset);
                            let bar = shifted(&rect(a.2.left, a.2.top, b.2.right, a.2.bottom), offset);
                            // Glass only while the pill itself is held or dragged: a click just
                            // slides it over.
                            let glass = self.swell("tabs");
                            pen.tab_bar(bar, ta)?;
                            if glass <= 0.0 {
                                pen.tab_pill(on, ta)?;
                                self.art.drop.borrow_mut().rest();
                            }
                            names()?;
                            if glass > 0.0 {
                                // The words under the glass bend with the rest: it needs them as a
                                // picture, made once for as long as it's held.
                                let mut held = self.art.drop.borrow_mut();
                                let size = (bar.right - bar.left + 1.0, bar.bottom - bar.top + 1.0);
                                let key = [self.navigation.page as u32, size.0.to_bits(), size.1.to_bits(), self.dark as u32];
                                if held.words.as_ref().is_none_or(|w| w.0 != key) {
                                    let words = soft::Words::new(&ctx, size.0, size.1, self.rows.tabs.len(), &|to, bright| {
                                        let brush = to.CreateSolidColorBrush(if bright { &pal.text } else { &pal.text2 }, None)?;
                                        f.body.SetTextAlignment(centre)?;
                                        f.body.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                                        f.body.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                                        for (_, title, tab) in &self.rows.tabs {
                                            let at = shifted(tab, offset);
                                            // (Pixel for pixel where the page has them, so they stay as sharp.)
                                            let (x, y) = (bar.left.floor(), bar.top.floor());
                                            let at = rect(at.left - x, at.top - y, at.right - x, at.bottom - y);
                                            to.cast::<ID2D1DeviceContext>()?.say(&wide(title), &f.body, &at, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                                        }
                                        Ok(())
                                    })?;
                                    held.words = Some((key, words));
                                }
                                let lag = (self.pill_at().unwrap_or(self.motion.tab.1) - self.motion.tab.1).abs();
                                let lit = self.motion.tab.1.round().max(0.0) as usize;
                                pen.tab_drop(on, bar, &mut held, lit, glass, lag, ta)?;
                            }
                        }
                        _ => {
                            fill_rr(rect(left, base-s, left+self.column().1, base), 0.0, pal.text, 0.10*ta)?;
                            names()?;
                        }
                    }
                }
                if !self.rows.tabs.is_empty() {
                    ctx.PushAxisAlignedClip(&below(117.0 * s), D2D1_ANTIALIAS_MODE_ALIASED);
                }
                let headers = if layer == Layer::Still { &[][..] } else { &self.rows.headers[..] };
                let placed = if layer == Layer::Still { &[][..] } else { &self.rows.placed[..] };
                for (hd, y) in headers {
                    // A section header comes in with the card under it.
                    let below = self.rows.placed.iter().position(|p| p.card.top > *y).unwrap_or(self.rows.placed.len());
                    slide_to(below + 1);
                    let (hy, ha) = self.entrance(below + 1);
                    if !seen(rect(left, y + dy + hy, self.w, y + 20.0 * s + dy + hy)) {
                        continue;
                    }
                    text(hd, &f.section, rect(left + if soft { soft::INSET * s } else { 0.0 }, y + dy + hy, self.w, y + 20.0 * s + dy + hy), pal.text, ha, lead, false)?;
                }
                // (And those on their way out, fading where they were while the rest close up.)
                let shift = self.motion.shift.as_ref().filter(|_| layer != Layer::Still);
                let t = shift.map_or(1.0, |sh| (self.passed(sh.since) / SHIFT_MS).min(1.0));
                let gone = shift.map_or(&[][..], |sh| &sh.gone[..]);
                let groups = if soft && shift.is_some() { self.moving_groups() } else { Vec::new() };
                for (keys, group, a) in &groups {
                    let first = self.rows.placed.iter().position(|p| p.row.key == keys[0]).unwrap_or(0);
                    slide_to(first + 1);
                    pen.row(shifted(group, dy), true, true, 0.0, *a)?;
                }
                let all = placed.iter().map(|p| (p, None)).chain(gone.iter().filter(|_| t < GONE).map(|(p, after)| (p, Some(*after))));
                for (i, (p, leaving)) in all.enumerate() {
                    let (ey, mut ea) = if leaving.is_some() { (0.0, 1.0 - t / GONE) } else { self.entrance(i + 1) };
                    slide_to(i + 1);
                    let card = shifted(&p.card, dy + ey);
                    if !seen(card) {
                        continue;
                    }
                    // A row coming or going shows only in the room there is for it.
                    let new = shift.is_some_and(|sh| sh.rows.iter().any(|r| r.0 == p.row.key && r.2));
                    let room = match leaving {
                        Some(after) => after.and_then(|k| self.top_now(k)),
                        None if new => placed.iter().skip(i + 1).find(|n| !shift.is_some_and(|sh| sh.rows.iter().any(|r| r.0 == n.row.key && r.2))).and_then(|n| self.top_now(n.row.key)),
                        None => None,
                    };
                    let _room = room.map(|to| Clipped::new(&ctx, rect(card.left - 8.0 * s, card.top, card.right + 8.0 * s, (to + dy).clamp(card.top, card.bottom))));
                    if new {
                        ea = ea.min(t);
                    }
                    let a = if p.row.enabled { 1.0 } else { 0.4 } * ea;
                    let link = matches!(p.row.kind, Kind::Open { .. } | Kind::Jump { .. });
                    // The collections and small pictures sit straight on the page.
                    let bare = matches!(p.row.kind, Kind::Wall(walls::Wall::Chips(_) | walls::Wall::Tiles(_)));
                    if bare {
                    } else if soft {
                        let lit = if link { self.glow(Hit::Open(i)) + if self.input.pressed == Some(Hit::Open(i)) { 0.8 } else { 0.0 } } else { 0.0 };
                        let drawn = match leaving {
                            Some(_) => shift.is_some_and(|sh| sh.covered.contains(&p.row.key)),
                            None => groups.iter().any(|g| g.0.contains(&p.row.key)),
                        };
                        if !drawn {
                            // (A group on its way out ends where the room does, still round.)
                            let cut = leaving.and(room).map(|to| (to + dy).clamp(card.top, card.bottom));
                            let body = rect(card.left, card.top, card.right, cut.unwrap_or(card.bottom));
                            pen.row(body, p.ends.0, p.ends.1 || cut.is_some_and(|c| c < card.bottom), lit, ea)?;
                        }
                    } else if link {
                        fill_rr(card, 7.0 * s, pal.card, ea)?;
                    } else if i > 0 {
                        fill_rr(rect(card.left, card.top, card.right, card.top + s), 0.0, pal.text, 0.09 * ea)?;
                    }
                    // (Round a row with no card of its own: the words start at the column's edge.)
                    let lit_r = if soft || link { card } else { rect(card.left - 8.0 * s, card.top, card.right + 8.0 * s, card.bottom) };
                    if let Kind::Wall(wall) = &p.row.kind {
                        self.wall_paint(&ctx, &pen, i, wall, card, a, &seen)?;
                        continue;
                    }
                    // Cards you can use light up softly under the mouse.
                    let g = if p.row.enabled && !matches!(p.row.kind, Kind::Note) { self.glow(Hit::Row(i)).max(self.glow(Hit::Open(i))) } else { 0.0 };
                    if soft {
                        // (Lit with its background, above.)
                    } else if self.input.pressed == Some(Hit::Open(i)) {
                        fill_rr(lit_r, 4.0 * s, pal.subtle_press, ea)?;
                    } else if g > 0.0 {
                        fill_rr(lit_r, 4.0 * s, pal.subtle, g * 0.7 * ea)?;
                    }
                    if link && !soft { stroke_rr(card, 7.0 * s, pal.card_stroke, ea)?; }
                    // Just found by search: lit up in the accent colour, then fading.
                    if let Some(lit) = self.navigation.flash.filter(|f| f.0 == p.row.key).map(|f| 1.0 - ((f.1.elapsed().as_secs_f32() * 1000.0 - FLASH_MS / 2.0) / (FLASH_MS / 2.0)).clamp(0.0, 1.0)) {
                        fill_rr(lit_r, 4.0 * s, pal.accent, 0.14 * lit * ea)?;
                        stroke_rr(lit_r, 4.0 * s, pal.accent, lit * ea)?;
                    }
                    if link {
                        text(p.row.icon, &f.card_icon, rect(card.left + 14.0*s, card.top, card.left + 44.0*s, card.bottom), pal.text, a, centre, true)?;
                    }
                    if let (true, Kind::Choice(options)) = (pictured(&p.row), &p.row.kind) {
                        let current = self.get_choice(p.row.key);
                        for (k, (value, name)) in options.iter().enumerate() {
                            let r = self.picture_rect(card, options.len(), k);
                            if !seen(rect(r.left, r.top, r.right, r.bottom + PICTURE_NAME * s)) {
                                continue;
                            }
                            let held = self.input.pressed == Some(Hit::Sample(i, k));
                            let real = if p.row.key == "background" { self.art.pictures.made.as_ref().and_then(|m| m.1.get(k)) } else { self.art.pictures.styles.as_ref().and_then(|m| m.1.get(k)) };
                            pen.glass_picture(value, real, r, *value == current, self.glow(Hit::Sample(i, k)), held, if soft { 10.0 } else { 6.0 }, a)?;
                            text(name, &f.caption, rect(r.left - 6.0 * s, r.bottom + 5.0 * s, r.right + 6.0 * s, r.bottom + 24.0 * s), pal.text, a, centre, true)?;
                        }
                        continue;
                    }
                    let text_left = card.left + if link { 58.0 } else if soft { soft::INSET } else { 0.0 } * s;
                    if !self.art.samples.is_empty() && matches!(p.row.kind, Kind::Choice(_)) && matches!(p.row.key, "icon_style" | "icon_shape") {
                        let style = p.row.key == "icon_style";
                        let top = card.top + if soft { 10.0 * s } else { 0.0 };
                        let title = if style { rect(text_left, top, card.right, top + 22.0*s) }
                            else { rect(text_left, card.top, card.right - 310.0*s, card.bottom) };
                        text(&p.row.title, &f.body, title, pal.text, a, lead, true)?;
                        let current = self.get_choice(p.row.key);
                        for k in 0..sample_count(style) {
                            let r = self.sample_rect(card, style, k);
                            let key = if style { crate::gfx::IconStyle::ALL[k].1 } else { crate::gfx::IconShape::ALL[k].1 };
                            let selected = key == current;
                            let tint = if selected { pal.accent } else { pal.text2 };
                            let hover = self.glow(Hit::Sample(i, k));
                            fill_rr(r, 7.0*s, tint, (if selected { 0.12 } else { 0.04 } + 0.08*hover)*a)?;
                            stroke_rr(r, 7.0*s, tint, if selected { a } else { 0.1*a })?;
                            let bitmap = &self.art.samples[if style { k } else { k+sample_count(true) }];
                            let half = bitmap.GetPixelSize().width as f32 / 2.0;
                            let cx = (r.left + r.right) / 2.0;
                            let cy = r.top + if style { 35.0 } else { 18.0 } * s;
                            let dst = rect(cx-half, cy-half, cx+half, cy+half);
                            ctx.show_bitmap(bitmap, Some(&dst), a, D2D1_INTERPOLATION_MODE_LINEAR, None);
                            if style {
                                text(crate::lang::t(crate::gfx::IconStyle::ALL[k].2), &f.caption, rect(r.left, r.bottom-32.0*s, r.right, r.bottom-4.0*s), tint, a, centre, true)?;
                            }
                        }
                        continue;
                    }
                    let ctl = shifted(&p.ctl, dy + ey);
                    let text_right = if matches!(p.row.kind, Kind::Note) { card.right - if soft { 16.0 } else { 0.0 } * s } else { ctl.left - 24.0 * s };
                    let text_h = p.title_h + if p.desc_h > 0.0 { p.desc_h + s } else { 0.0 };
                    let ty = card.top + ((card.bottom - card.top) - text_h) / 2.0;
                    text(&p.row.title, &f.body, rect(text_left, ty, text_right, ty + p.title_h + 2.0), pal.text, a, lead, false)?;
                    if p.desc_h > 0.0 {
                        let dy2 = ty + p.title_h + s;
                        text(&p.row.desc, &f.caption, rect(text_left, dy2, text_right, dy2 + p.desc_h + 2.0), pal.text2, a, lead, false)?;
                    }
                    let pressed = self.input.pressed == Some(Hit::Row(i));
                    let cy = (ctl.top + ctl.bottom) / 2.0;
                    // A card that opens its own page: an arrow at its right end.
                    if matches!(p.row.kind, Kind::Open { .. } | Kind::Jump { .. }) {
                        text(crate::lang::more(), &f.chevron, rect(card.right - 40.0 * s, card.top, card.right - 16.0 * s, card.bottom), pal.text2, a, centre, true)?;
                    }
                    match &p.row.kind {
                        Kind::Toggle | Kind::Open { switch: true, .. } if soft => {
                            pen.switch(ctl, self.knob(p.row.key), self.swell(p.row.key), a)?;
                        }
                        Kind::Toggle | Kind::Open { switch: true, .. } => {
                            let on = self.get_bool(p.row.key);
                            let t = self.knob(p.row.key);
                            let sw = rect(ctl.right - 40.0 * s, cy - 10.0 * s, ctl.right, cy + 10.0 * s);
                            text(if on { crate::lang::t("On") } else { crate::lang::t("Off") }, &f.body, rect(ctl.left, ctl.top, sw.left - 12.0 * s, ctl.bottom), pal.text, a, trail, true)?;
                            // The track's colour blends from off to on as the knob slides over.
                            if t < 1.0 {
                                fill_rr(sw, 10.0 * s, pal.subtle, g * a * (1.0 - t))?;
                                stroke_rr(sw, 10.0 * s, pal.strong, a * (1.0 - t))?;
                            }
                            if t > 0.0 {
                                fill_rr(sw, 10.0 * s, pal.accent, a * t)?;
                            }
                            // The knob swells a little under the mouse, and stretches while pressed.
                            let r = (6.0 + g) * s + if pressed { 0.5 * s } else { 0.0 };
                            let kx = sw.left + 10.0 * s + t * 20.0 * s;
                            let knob = if t > 0.5 { pal.knob_on } else { pal.knob_off };
                            if pressed {
                                let stretch = 3.0 * s;
                                fill_rr(rect(kx - r - stretch * (1.0 - t), cy - r, kx + r + stretch * t, cy + r), r, knob, a)?;
                            } else {
                                circle(kx, cy, r, knob, a)?;
                            }
                        }
                        Kind::Slider { min, max, unit, decimals, .. } => {
                            let v = self.slider_value(p.row.key);
                            let label = if p.row.key.starts_with("width:") && v <= 3. { [crate::lang::t("Compact"), crate::lang::t("Standard"), crate::lang::t("Expanded")][(v as usize).clamp(1, 3)-1].to_string() } else if p.row.key.starts_with("width:") && v <= width_ends(&p.row.key[6..]).0 + 0.5 { crate::lang::t("Auto").to_string() } else { format!("{v:.prec$}{unit}", prec = *decimals) };
                            text(&label, &f.body, rect(ctl.right + 4.0 * s, ctl.top, ctl.right + 90.0 * s, ctl.bottom), pal.text2, a, trail, true)?;
                            let (x0, x1) = (ctl.left + 10.0 * s, ctl.right - 10.0 * s);
                            let frac = ((v - min) / (max - min)).clamp(0.0, 1.0);
                            let tx = x0 + frac * (x1 - x0);
                            if soft {
                                pen.slider(x0, x1, cy, frac, self.swell(p.row.key), a)?;
                                continue;
                            }
                            fill_rr(rect(x0, cy - 2.0 * s, x1, cy + 2.0 * s), 2.0 * s, pal.strong, a)?;
                            fill_rr(rect(x0, cy - 2.0 * s, tx, cy + 2.0 * s), 2.0 * s, pal.accent, a)?;
                            let radius = (7.5 + g) * s;
                            circle(tx, cy, radius + s, pal.thumb_stroke, a)?;
                            circle(tx, cy, radius, pal.text, a)?;
                        }
                        Kind::Choice(options) => {
                            if soft {
                                pen.list_box(ctl, g, pressed, a)?;
                            } else {
                                if pressed {
                                    fill_rr(ctl, 4.0 * s, pal.ctl_press, a)?;
                                } else {
                                    fill_rr(ctl, 4.0 * s, pal.ctl, a)?;
                                    fill_rr(ctl, 4.0 * s, pal.subtle, g * 0.6 * a)?;
                                }
                                stroke_rr(ctl, 4.0 * s, pal.ctl_stroke, a)?;
                            }
                            let cur = self.get_choice(p.row.key);
                            let label = options.iter().find(|o| o.0 == cur).map_or(cur.clone(), |o| o.1.clone());
                            // On one line, cut short with "…" if it doesn't fit.
                            let fmt = &f.body;
                            fmt.SetTextAlignment(lead)?;
                            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                            let sign = self.art.dwrite.CreateEllipsisTrimmingSign(fmt).ok();
                            let cut = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                            fmt.SetTrimming(&cut, sign.as_ref())?;
                            ctx.say(&wide(&label), fmt, &rect(ctl.left + 12.0 * s, ctl.top, ctl.right - if soft { 26.0 } else { 36.0 } * s, ctl.bottom), &brush(pal.text, a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                            let none = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_NONE, delimiter: 0, delimiterCount: 0 };
                            fmt.SetTrimming(&none, None::<&IDWriteInlineObject>)?;
                            if soft {
                                continue;
                            }
                            // The chevron dips while pressed, as if the list is about to drop.
                            let dip = if pressed { 2.0 * s } else { 0.0 };
                            text("\u{E70D}", &f.chevron, rect(ctl.right - 36.0 * s, ctl.top + dip, ctl.right - 8.0 * s, ctl.bottom + dip), pal.text2, a, centre, true)?;
                        }
                        Kind::Text(placeholder) => {
                            let editing = self.input.editing.as_ref().filter(|e| e.0 == p.row.key).map(|e| &e.1);
                            if soft {
                                pen.field(ctl, 8.0 * s, editing.is_some(), a)?;
                            } else {
                                fill_rr(ctl, 4.0 * s, pal.ctl, a)?;
                                if editing.is_none() {
                                    fill_rr(ctl, 4.0 * s, pal.subtle, g * 0.6 * a)?;
                                }
                                stroke_rr(ctl, 4.0 * s, pal.ctl_stroke, a)?;
                            }
                            // Typing in it: an accent line along the bottom, like Windows' own boxes.
                            if editing.is_some() && !soft {
                                fill_rr(rect(ctl.left + 1.0 * s, ctl.bottom - 2.0 * s, ctl.right - 1.0 * s, ctl.bottom), 1.0 * s, pal.accent, a)?;
                            }
                            let (_, shift) = self.text_view(i, p);
                            let inner = rect(ctl.left + 8.0 * s, ctl.top + 2.0 * s, ctl.right - 8.0 * s, ctl.bottom - 2.0 * s);
                            ctx.PushAxisAlignedClip(&inner, D2D1_ANTIALIAS_MODE_ALIASED);
                            let fmt = &f.body;
                            let x0 = ctl.left + 10.0 * s - shift;
                            let value = editing.map_or_else(|| self.get_text(p.row.key), |t| t.text());
                            if let Some(t) = editing {
                                let (sa, sb) = t.selection();
                                if sa != sb {
                                    let (xa, xb) = (x0 + self.text_width(&t.before(sa), fmt), x0 + self.text_width(&t.before(sb), fmt));
                                    fill_rr(rect(xa, cy - 10.0 * s, xb, cy + 10.0 * s), 2.0 * s, pal.accent, 0.45 * a)?;
                                }
                            }
                            let (shown, colour) = if value.is_empty() && editing.is_none() { (placeholder.to_string(), pal.text2) } else { (value, pal.text) };
                            fmt.SetTextAlignment(lead)?;
                            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                            ctx.say(&wide(&shown), fmt, &rect(x0, ctl.top, x0 + 10_000.0, ctl.bottom), &brush(colour, a)?, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                            if let Some(t) = editing {
                                let cx = (x0 + self.text_width(&t.before(t.caret()), fmt)).round();
                                fill_rr(rect(cx, cy - 9.0 * s, cx + (1.5 * s).max(1.0), cy + 9.0 * s), 0.0, pal.text, a)?;
                            }
                            ctx.PopAxisAlignedClip();
                        }
                        Kind::Button(label) => {
                            if soft {
                                pen.raised(ctl, g, pressed, a)?;
                                text(label, &f.body, ctl, pal.text, a, centre, true)?;
                                continue;
                            }
                            if pressed {
                                fill_rr(ctl, 4.0 * s, pal.ctl_press, a)?;
                            } else {
                                fill_rr(ctl, 4.0 * s, pal.ctl, a)?;
                                fill_rr(ctl, 4.0 * s, pal.subtle, g * 0.6 * a)?;
                            }
                            stroke_rr(ctl, 4.0 * s, pal.ctl_stroke, a)?;
                            text(label, &f.body, ctl, if pressed { pal.text2 } else { pal.text }, a, centre, true)?;
                        }
                        Kind::Note | Kind::Open { .. } | Kind::Jump { .. } | Kind::Wall(_) => {}
                    }
                }
                ctx.SetTransform(&Matrix3x2::translation(off.x as f32, off.y as f32));
                if !self.rows.tabs.is_empty() {
                    ctx.PopAxisAlignedClip();
                }
                // A slim scroll bar when the page is taller than the window.
                // Thin until the mouse is near it, then wide enough to grab (like Windows 11's).
                if let Some((y, bar, _)) = self.bar().filter(|_| layer == Layer::All) {
                    let wide = self.input.bar_hover || self.input.bar_drag.is_some();
                    let bw = if wide { 6.0 } else { 2.0 } * s;
                    let right = self.w - 4.0 * s;
                    fill_rr(rect(right - bw, y, right, y + bar), bw / 2.0, pal.strong, if wide { 0.9 } else { 0.8 })?;
                }
                ctx.PopAxisAlignedClip();
                Ok(())
            })();
            result
        }
    }
}

thread_local! {
    /// One of this window's own menus is showing.
    static OWN_MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Shows a drop-down's choices in the dock's own glass menu, dropping down from the box;
/// returns the one picked.
fn choose(hwnd: HWND, options: &[(String, String)], current: &str, anchor: RECT, min_w: f32) -> Option<String> {
    let engine = with(|s| s.gfx.engine())?;
    let entries = options.iter().enumerate().map(|(k, (value, label))| crate::menu::Entry::tick(k + 1, label, value == current)).collect();
    // The menu takes the keyboard, but it's part of this window: the window goes on looking
    // like the one in use. (Gone to another app instead, it's told so afterwards.)
    OWN_MENU.with(|m| m.set(true));
    let picked = crate::menu::drop_down(&engine, hwnd, entries, anchor, min_w);
    OWN_MENU.with(|m| m.set(false));
    unsafe {
        if GetForegroundWindow() != hwnd {
            SendMessageW(hwnd, WM_NCACTIVATE, WPARAM(0), LPARAM(0));
        }
    }
    picked?.checked_sub(1).and_then(|k| options.get(k)).map(|o| o.0.clone())
}

fn run(hwnd: HWND, action: Action) {
    match action {
        Action::Window(command) => unsafe {
            let _ = PostMessageW(hwnd, WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
        },
        Action::Choose { key, options, current, anchor, min_w } => {
            if let Some(v) = choose(hwnd, &options, &current, anchor, min_w) {
                with(|s| {
                    s.set_choice(key, &v);
                    s.draw();
                });
            }
        }
        Action::Button("search_excluded_folders") => match library::excluded_folder(hwnd) {
            Ok(Some(folder)) if folder.is_absolute() => {
                with(|s| {
                    let path = folder.to_string_lossy();
                    let folders = &mut s.document.cfg.search.excluded_folders;
                    if !folders.iter().any(|p| p.to_lowercase() == path.to_lowercase()) {
                        folders.push(path.into_owned());
                        s.save();
                        s.draw();
                    }
                });
            }
            Err(error) => unsafe {
                MessageBoxW(hwnd, &HSTRING::from(error.to_string()), &windows::core::HSTRING::from(crate::lang::t("Excluded folders")), MB_OK | MB_ICONWARNING);
            },
            _ => {}
        },
        Action::Button("wp_clear") => {
            crate::wallpapers::remove_unused();
            with(|s| s.draw());
        }
        Action::Button("wp_own") => {
            if let Ok(Some(file)) = library::wallpaper_file(hwnd) {
                crate::wallpapers::add_file(file);
                with(|s| s.draw());
            }
        }
        Action::Button("wp_store") => {
            if let Some(missing) = crate::wallpapers::adding().1 {
                crate::apps::launch(missing.store(), "");
            }
        }
        Action::Button("bar_picture") => match library::bar_picture(hwnd) {
            Ok(Some(file)) => {
                match crate::barmark::keep(&file) {
                    Ok(copy) => {
                        with(|s| {
                            s.document.cfg.top_bar.icon = "picture".into();
                            s.document.cfg.top_bar.picture = copy.to_string_lossy().into_owned();
                            s.save();
                            s.draw();
                        });
                    }
                    Err(why) => unsafe {
                        MessageBoxW(hwnd, &HSTRING::from(why), &windows::core::HSTRING::from(crate::lang::t("Your own icon")), MB_OK | MB_ICONWARNING);
                    },
                }
            }
            Err(error) => unsafe {
                MessageBoxW(hwnd, &HSTRING::from(error.to_string()), &windows::core::HSTRING::from(crate::lang::t("Your own icon")), MB_OK | MB_ICONWARNING);
            },
            _ => {}
        },
        Action::Button("search_index") => crate::apps::launch(&crate::apps::system_program("control.exe"),"/name Microsoft.IndexingOptions"),
        Action::Button(key @ ("search_reset_learning" | "search_reset_files")) => {
            let files = key == "search_reset_files";
            let question = if files { &windows::core::HSTRING::from(crate::lang::t("Clear file and folder history on this PC? Your files will stay untouched.")) }
                else { &windows::core::HSTRING::from(crate::lang::t("Clear frequently used apps and reset learned app rankings on this PC?")) };
            if unsafe { MessageBoxW(hwnd, question, &windows::core::HSTRING::from(crate::lang::t("Search")), MB_YESNO | MB_ICONQUESTION) } == IDYES
                && let Err(error) = crate::search::learning::reset(files) {
                let message = HSTRING::from(crate::lang::tf("Could not clear search usage.\n\n{error}", &[&(error)]));
                unsafe { MessageBoxW(hwnd, &message, &windows::core::HSTRING::from(crate::lang::t("Search")), MB_OK | MB_ICONWARNING); }
            }
        }
        Action::Button("search_catalog") => crate::search::warm(),
        Action::Button("addon_folder") => crate::search::addons::folder(),
        Action::Button("addon_create") => {
            if let Some(cfg)=with(|s|{s.commit_text(); s.document.cfg.search.clone()}) {crate::search::addons::create(hwnd,&cfg);}
        }
        Action::Button("open_file") => crate::apps::launch(&crate::apps::system_program("notepad.exe"), &format!("\"{}\"", crate::config::config_path().display())),
        Action::Button(key @ ("save_profile" | "load_profile" | "preset_compact" | "preset_focus" |
            "preset_side" | "back_up" | "recover_backup" | "export_settings" | "import_settings")) => library::run(hwnd, key),
        Action::Button("setup") => crate::open_setup(),
        Action::Button("check_update") => crate::update::check_now(),
        Action::Button("battery_hub_open") => crate::widgets::battery::open_hub(),
        Action::Button("codex_usage_setup") => crate::widgets::usage::open_setup(crate::widgets::WidgetId::CodexUsage),
        Action::Button("claude_usage_setup") => crate::widgets::usage::open_setup(crate::widgets::WidgetId::ClaudeUsage),
        Action::Button("store_startup") => crate::apps::launch("ms-settings:startupapps", ""),
        Action::Button("diagnostics_record") => {
            if let Err(error) = crate::diagnostics::toggle() {
                let message = HSTRING::from(crate::lang::tf("Couldn't change the diagnostics setting.\n\n{error}", &[&(error)]));
                unsafe { MessageBoxW(hwnd, &message, w!("Not Another Dock Diagnostics"), MB_OK | MB_ICONWARNING) };
            } else {
                crate::sample_diagnostic_capabilities();
            }
            diagnostics_changed();
        }
        Action::Button("diagnostics_discard") => {
            crate::diagnostics::discard();
            diagnostics_changed();
        }
        Action::Button("diagnostics_copy") => {
            if let Some(report) = crate::diagnostics::report() {
                let copied = crate::textedit::set_local_clipboard(hwnd, &report);
                let (message, flags) = if copied {
                    (&windows::core::HSTRING::from(crate::lang::t("Support log copied. Review it before sharing.")), MB_OK | MB_ICONINFORMATION)
                } else {
                    (&windows::core::HSTRING::from(crate::lang::t("Couldn't copy the support log. Try again when the clipboard is free.")), MB_OK | MB_ICONWARNING)
                };
                unsafe { MessageBoxW(hwnd, message, w!("Not Another Dock Diagnostics"), flags) };
            }
        }
        Action::Button("liquid_reset") => {
            with(|s| {
                s.document.cfg.appearance.reset_liquid();
                s.save();
                s.draw();
            });
        }
        Action::Button("liquid_match") => {
            with(|s| {
                for part in pages::part_keys(pages::glass_part()) {
                    s.document.cfg.appearance.liquid_parts.remove(part);
                }
                s.save();
                s.draw();
            });
        }
        Action::Button("quit") => unsafe { PostQuitMessage(0) },
        Action::Button("reset") => {
            with(|s| {
                s.reset_page();
                s.draw();
            });
        }
        Action::Button(_) => {}
    }
}

// Keep the sidebar, caption and widest control reachable on short work areas.
fn layout_scale(dpi: f32, width: i32, height: i32) -> f32 {
    (dpi * crate::access::text_scale()).min(width.max(1) as f32 / 760.).min(height.max(1) as f32 / 480.).max(0.1)
}

#[test]
fn settings_fits_short_work_areas() {
    for (w,h,dpi) in [(1366,688,2.), (1024,620,1.75), (1920,1040,1.5)] {
        let scale = layout_scale(dpi,w,h);
        assert!(scale <= dpi && 760.*scale <= w as f32+0.01 && 480.*scale <= h as f32+0.01);
    }
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // While typing in a box the keys are the box's, but for Tab, which moves on.
    let typing = matches!(msg, WM_KEYDOWN | WM_CHAR) && with(|s| s.input.editing.is_some()) == Some(true);
    let leaving = typing && msg == WM_KEYDOWN && wp.0 as u16 == VK_TAB.0 && unsafe { GetKeyState(VK_CONTROL.0 as i32) } >= 0;
    if leaving {
        with(Settings::commit_text);
    }
    if (!typing || leaving)
        && let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp)
    {
        return done;
    }
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp.0 != 0 => {
                // Keep the system resize frame but give the caption area to the client.
                let params = lp.0 as *mut NCCALCSIZE_PARAMS;
                let top = (*params).rgrc[0].top;
                DefWindowProcW(hwnd, msg, wp, lp);
                let client = &mut (*params).rgrc[0];
                let frame = if IsZoomed(hwnd).as_bool() {
                    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
                    let dpi = GetDpiForWindow(hwnd);
                    GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
                } else { 0 };
                client.top = top + frame;
                LRESULT(0)
            }
            WM_NCHITTEST => {
                let (x, y) = xy(lp);
                let mut point = POINT { x: x as i32, y: y as i32 };
                let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                if point.x < 0 || point.x >= client.right || point.y < 0 || point.y >= client.bottom {
                    return DefWindowProcW(hwnd, msg, wp, lp);
                }
                let scale = layout_scale(GetDpiForWindow(hwnd).max(96) as f32 / 96.0, client.right, client.bottom);
                let x = point.x as f32 / scale;
                let y = point.y as f32 / scale;
                let right = client.right as f32 / scale;
                let hit = if y < 5.0 && !IsZoomed(hwnd).as_bool() {
                    if x < 8.0 { HTTOPLEFT } else if x > right - 8.0 { HTTOPRIGHT } else { HTTOP }
                } else if with(|s| s.soft()) == Some(true) {
                    let button = (0..3).any(|i| inside(&soft::caption_rect(i, 1.0), x, y));
                    if !button && ((x < NAV_W && y < 50.0) || y < 28.0) { HTCAPTION } else { HTCLIENT }
                } else if (x < NAV_W && y < 76.0) || (y < 28.0 && x < right - 126.0) {
                    HTCAPTION
                } else {
                    HTCLIENT
                };
                LRESULT(hit as isize)
            }
            WM_SYSCOMMAND if wp.0 as u32 & 0xfff0 == SC_MINIMIZE => {
                grow::stop();
                if let Some(engine) = crate::ENGINE.with_borrow(Clone::clone) {
                    crate::for_each_dock(|dock| dock.prepare_settings_minimize(hwnd));
                    crate::snapshot_before_minimize(hwnd);
                    crate::apps::minimize(&engine, hwnd);
                    crate::refresh_soon();
                    LRESULT(0)
                } else { DefWindowProcW(hwnd, msg, wp, lp) }
            }
            WM_SYSCOMMAND if wp.0 as u32 & 0xfff0 == SC_MAXIMIZE || (wp.0 as u32 & 0xfff0 == SC_RESTORE && IsZoomed(hwnd).as_bool()) => {
                if !IsIconic(hwnd).as_bool() && zooms(hwnd, wp.0) { LRESULT(0) } else { DefWindowProcW(hwnd, msg, wp, lp) }
            }
            WM_EXITSIZEMOVE => {
                with(|s| s.warm_wallpaper());
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DWMCOMPOSITIONCHANGED | WM_ACTIVATE if msg != WM_ACTIVATE || wp.0 & 0xffff != 0 => {
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                if !IsIconic(hwnd).as_bool() {
                    with(|s| {
                        s.backdrop.material = DWMSBT_AUTO;
                        s.draw();
                    });
                }
                result
            }
            // Its own menu taking the keyboard doesn't make it the window left behind.
            WM_NCACTIVATE if wp.0 == 0 && OWN_MENU.with(std::cell::Cell::get) => DefWindowProcW(hwnd, msg, WPARAM(1), lp),
            WM_SIZE => {
                with(|s| {
                    if wp.0==SIZE_MINIMIZED as usize {
                        // DWM can drop the frame while minimized. Force reapplication on restore.
                        s.backdrop.material = DWMSBT_AUTO;
                        let _=s.gfx.root.SetScale(crate::gfx::v3(1.,1.,1.));
                        let _=s.gfx.root.SetOpacity(1.);
                        return;
                    }
                    s.resize();
                    s.draw();
                });
                // Minimized or back: the dock shows it.
                crate::refresh_soon();
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy(lp);
                with(|s| {
                    if !s.auto_move(y) {
                        s.on_move(x, y);
                    }
                });
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with(|s| s.on_leave());
                LRESULT(0)
            }
            WM_MBUTTONDOWN => {
                let (x, y) = xy(lp);
                with(|s| s.auto_start(x, y));
                LRESULT(0)
            }
            WM_MBUTTONUP => {
                with(Settings::auto_release);
                LRESULT(0)
            }
            // Any other button ends it, and does nothing else.
            WM_RBUTTONDOWN if with(Settings::auto_stop) == Some(true) => LRESULT(0),
            WM_LBUTTONDOWN => {
                let (x, y) = xy(lp);
                with(|s| {
                    if !s.auto_stop() {
                        s.on_down(x, y);
                    }
                });
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with(|s| {
                    s.auto_stop();
                    s.input.bar_drag = None;
                    s.input.pan = None;
                    // A switch or the pill taken away mid-drag goes back to where it was.
                    if s.input.toggle_drag.take().is_some() | s.input.tab_drag.take().is_some() {
                        s.input.pressed = None;
                        s.draw();
                        s.start_anim();
                    }
                    if s.input.dragging.take().is_some() {
                        s.input.pressed = None;
                        s.save();
                        s.draw();
                        s.start_anim();
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = xy(lp);
                if let Some(action) = with(|s| s.on_up(x, y)).flatten() {
                    run(hwnd, action);
                }
                LRESULT(0)
            }
            WM_CHAR => {
                if with(|s| s.on_char(wp.0 as u32)) == Some(true) {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_KEYDOWN => {
                if with(Settings::auto_stop) == Some(true) {
                    return LRESULT(0);
                }
                if with(|s| s.on_key(wp.0 as u16)) == Some(true) {
                    return LRESULT(0);
                }
                // Esc (when not typing) or the keyboard's Back key: back from a card's page.
                let vk = VIRTUAL_KEY(wp.0 as u16);
                if (vk == VK_ESCAPE || vk == VK_BROWSER_BACK) && with(|s| s.input.editing.is_none() && (s.clear_search() || s.back())) == Some(true) {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // A screen came, went or changed: the wallpaper page's list of them is old.
            WM_DISPLAYCHANGE => {
                if with(|s| s.navigation.page) == Some(WALLPAPERS_PAGE) {
                    crate::wallpapers::look_at_screens();
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // Alt+Left: back, like a browser.
            WM_SYSKEYDOWN if VIRTUAL_KEY(wp.0 as u16) == VK_LEFT => {
                if with(|s| s.back()) == Some(true) {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // The mouse's back button.
            WM_XBUTTONUP => {
                if ((wp.0 >> 16) & 0xFFFF) as u16 == XBUTTON1 {
                    with(|s| if s.soft() { s.travel(false) } else { s.back() });
                } else {
                    with(|s| s.soft() && s.travel(true));
                }
                LRESULT(1)
            }
            // Another window took the keyboard: keep what was typed.
            WM_KILLFOCUS => {
                with(|s| {
                    s.auto_stop();
                    s.commit_text();
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
                with(|s| {
                    s.auto_stop();
                    s.on_wheel(delta);
                });
                LRESULT(0)
            }
            WM_APP_CITIES => {
                with(|s| s.draw());
                LRESULT(0)
            }
            WM_APP_WALLPAPERS => {
                if wp.0 == 1 {
                    crate::wallpapers::pictures_taken();
                }
                with(|s| {
                    if s.navigation.page == WALLPAPERS_PAGE {
                        // (Small pictures change nothing's place: painting is enough.)
                        if wp.0 == 1 {
                            s.wall_arrived();
                            // (A big picture on its way in can start now.)
                            s.start_anim();
                        } else {
                            s.draw();
                        }
                    }
                });
                LRESULT(0)
            }
            WM_APP_PICTURES => {
                with(|s| s.draw());
                LRESULT(0)
            }
            WM_APP_FRAME => {
                with(|s| {
                    if s.motion.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {
                        s.tick();
                    }
                });
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                // Light/dark theme or accent colour changed.
                crate::tiles::colours_changed();
                with(|s| {
                    // A new wallpaper: read it again for the pictures of the glass types.
                    if msg == WM_SETTINGCHANGE && wp.0 == SPI_SETDESKWALLPAPER.0 as usize {
                        s.art.pictures = Pictures::default();
                    }
                    let (dark, accent) = theme();
                    s.dark = dark;
                    s.accent = accent;
                    apply_window_theme(hwnd, dark);
                    s.draw();
                });
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let mmi = &mut *(lp.0 as *mut MINMAXINFO);
                let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITOR_DEFAULTTONEAREST, MONITORINFO};
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let scale = if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                    let r = mi.rcWork;
                    layout_scale(s, r.right-r.left, r.bottom-r.top)
                } else { s };
                mmi.ptMinTrackSize = POINT { x: (760.0 * scale) as i32, y: (480.0 * scale) as i32 };
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_CLOSE => {
                grow::stop();
                LEAVING.set(true);
                if !IsIconic(hwnd).as_bool() && moves(hwnd, HOME.take(), false) {
                    // (It's gone from the screen once its picture is there.)
                    let _ = KillTimer(hwnd, TIMER_SHOW);
                    SetTimer(hwnd, TIMER_GONE, 60, None);
                    crate::refresh_soon();
                    return LRESULT(0);
                }
                // Hidden first: the window has to be there for Windows to fade it out.
                animated(hwnd, true);
                let _ = KillTimer(hwnd, TIMER_SHOW);
                let _ = ShowWindow(hwnd, SW_HIDE);
                SetTimer(hwnd, TIMER_GONE, 300, None);
                crate::refresh_soon();
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_SHOW => {
                let _ = KillTimer(hwnd, TIMER_SHOW);
                if !moves(hwnd, PLACE.take(), true) {
                    animated(hwnd, true);
                    SetTimer(hwnd, TIMER_SHOWN, 400, None);
                }
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                crate::refresh_soon();
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_SHOWN => {
                let _ = KillTimer(hwnd, TIMER_SHOWN);
                if IsWindowVisible(hwnd).as_bool() {
                    animated(hwnd, false);
                }
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_FADED => {
                let _ = KillTimer(hwnd, TIMER_FADED);
                with(|s| s.faded());
                LRESULT(0)
            }
            WM_TIMER if wp.0 == TIMER_GONE => {
                let _ = KillTimer(hwnd, TIMER_GONE);
                LEAVING.set(false);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                with(|s| {
                    s.commit_text();
                    if s.input.dragging.take().is_some() { s.save(); }
                });
                if with(|s| s.navigation.page) == Some(WALLPAPERS_PAGE) {
                    crate::wallpapers::close();
                }
                crate::apply_settings_soon();
                crate::refresh_soon();
                let old = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.take()));
                drop(old);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every setting the window had before the pages were split into cards.
    const ALL_KEYS: &[&str] = &[
        "wp_daily", "wp_from", "wp_clear", "wp_own", "wp_store",
        "save_profile", "load_profile", "preset_compact", "preset_focus", "preset_side",
        "back_up", "recover_backup", "export_settings", "import_settings",
        "icon_size", "magnification", "magnify_range", "icon_style", "icon_theme", "icon_tint", "icon_shape", "indicator_style", "indicator_color",
        "background", "glass_theme", "steady_blur", "show_in_recordings", "background_opacity", "corner_radius", "padding", "spacing", "pill_spacing", "bottom_margin", "dock_edge", "reserve_space", "hover_glide", "show_labels", "show_widget_labels", "show_status_labels", "app_label_delay_ms", "widget_label_delay_ms", "liquid_bend",
        "liquid_blur", "liquid_vivid", "liquid_dark", "liquid_rim", "liquid_same", "liquid_follow", "liquid_reset", "top_bar", "bar_style", "bar_match", "bar_size", "bar_icon", "bar_picture", "bar_window_menu", "bar_search", "bar_date", "bar_language", "bar_tips", "search_calculator", "search_units", "search_custom", "addon_name", "addon_keyword", "addon_url", "addon_create", "addon_folder",
        "search_learning", "search_file_learning", "search_frequent", "search_reset_learning", "search_reset_files", "search_excluded_folders",
        "search_apps", "search_app_icons", "search_mode", "search_index", "search_catalog", "search_settings", "search_files", "search_contents", "search_work", "search_sync_folder", "search_limit", "search_shortcut",
        "language",
        "auto_hide", "smart_hide", "auto_hide_delay_ms", "hide_in_fullscreen", "show_running_apps", "drag_to_pin", "recycle_bin",
        "window_previews", "memory_only_previews", "preview_title_size", "preview_title_bold", "end_task", "startup", "startup_mode", "startup_tips", "oled_care", "status_area", "clock_seconds", "clock_city_0", "clock_city_1", "clock_city_2", "clock_city_3", "clock_search", "clock_small", "keyboard_language", "stack_status_icons", "native_tray_menus", "own_popups",
        "tip_delay_ms", "hide_taskbar", "tips", "magic_lamp", "lamp_style", "bounce_on_launch", "reduce_motion", "anim_speed", "animation_ms", "popup_speed", "lamp_speed",
        "preview_speed", "display", "only_this_display_apps", "qs_brightness", "qs_brightness_all", "qs_volume", "qs_mic", "qs_devices", "qs_battery", "qs_tips",
        "widget_style", "liquid_widgets", "now_playing", "now_playing_art", "now_playing_app_icon", "now_playing_controls", "now_playing_bar", "now_playing_volume", "now_playing_paused", "bar:music", "weather",
        "weather_city", "weather_fahrenheit", "bar:weather", "resources", "resources_cpu", "resources_memory", "resources_gpu", "resources_network",
        "bar:resources", "stocks", "stocks_symbols", "stocks_scroll", "bar:stocks", "battery_hub", "battery_hub_open", "battery_hub_hidden", "battery_motion", "bar:battery", "steam_downloads", "downloads_browsers", "bar:steam", "codex_usage",
        "codex_usage_setup", "bar:codex_usage", "claude_usage", "claude_usage_signin", "claude_usage_setup", "bar:claude_usage", "calendar_links", "widgets_tips", "widgets_tips2", "about", "auto_update", "check_update", "diagnostics_record",
        "diagnostics_copy", "diagnostics_discard", "setup", "open_file", "quit",
    ];

    fn liquid() -> Config {
        Config { appearance: crate::config::AppearanceConfig { background_color: "liquid".into(), ..Default::default() }, ..Config::default() }
    }

    #[test]
    fn old_glass_presets_keep_their_mode_and_opacity() {
        for (color, mode, alpha) in [("#1C1C1E66", "dark", 102), ("#F2F2F799", "light", 153)] {
            let mut cfg = Config::default();
            cfg.appearance.background_color = color.into();
            let v = View { cfg: &cfg, startup: false, displays: &[] };
            assert_eq!(v.get_choice("background"), "system");
            assert_eq!(v.get_choice("glass_theme"), mode);
            assert_eq!(cfg.glass().tint.3, alpha);
            cfg.appearance.glass_theme = "auto".into();
            assert_eq!(cfg.glass().tint.3, alpha);
            assert_eq!(cfg.glass().light, !crate::tiles::dark_mode());
        }
    }

    #[test]
    fn every_setting_is_on_exactly_one_page_or_card() {
        let cfg = liquid();
        let v = View { cfg: &cfg, startup: true, displays: &["Display 1".into(), "Display 2".into()] };
        let mut seen: Vec<&str> = Vec::new();
        for p in 0..PAGES.len() {
            let page = v.page(p);
            seen.extend(page.sections.iter().flat_map(|s| s.rows.iter().map(|r| r.key)));
            for card in &page.cards {
                seen.extend(card.sections.iter().flat_map(|s| s.rows.iter().map(|r| r.key)));
            }
        }
        // (The pictures' rows come and go with what the site has.)
        // ("Pick from" is there only while the daily change is on.)
        seen.retain(|key| !matches!(*key, "wp_hero" | "wp_chips" | "wp_new" | "wp_all" | "wp_from" | "wp_store"));
        let mut sorted = seen.clone();
        sorted.sort();
        let mut want = ALL_KEYS.to_vec();
        // (These three are for the other glass types.)
        want.retain(|key| !matches!(*key, "steady_blur" | "background_opacity" | "widget_style" | "wp_from" | "wp_store"));
        // Colour or glass: for liquid glass's widgets in a dock at the bottom or in the bar, not
        // for a dock on a side by itself (its widgets have one look).
        for (bar, edge, there) in [(true, crate::config::Edge::Bottom, true), (true, crate::config::Edge::Left, true), (false, crate::config::Edge::Bottom, true), (false, crate::config::Edge::Left, false)] {
            let mut c = liquid();
            (c.appearance.top_bar, c.layout.dock_edge) = (bar, edge);
            let page = View { cfg: &c, startup: true, displays: &[] }.page(WIDGETS_PAGE);
            assert_eq!(page.sections[0].rows[0].key == "liquid_widgets", there, "{bar} {edge:?}");
        }
        let other = Config::default();
        assert!(View { cfg: &other, startup: true, displays: &[] }.page(WIDGETS_PAGE).sections[0].rows[0].key == "widget_style");
        let background = View { cfg: &other, startup: true, displays: &[] }.page(0).cards.swap_remove(2);
        assert!(["steady_blur", "background_opacity"].iter().all(|key| background.sections[0].rows.iter().any(|r| r.key == *key)));
        if cfg!(feature = "store") {
            want.retain(|key| !matches!(*key, "startup" | "startup_mode" | "startup_tips" | "auto_update" | "check_update"));
            want.extend(["store_startup", "store_updates"]);
        }
        if crate::diagnostics::delivery_available() {
            want.retain(|key| *key != "diagnostics_discard");
        }
        want.sort();
        assert_eq!(sorted, want);
    }

    #[test]
    fn a_cards_switch_is_also_its_first_row() {
        let cfg = liquid();
        let v = View { cfg: &cfg, startup: true, displays: &[] };
        for p in 0..PAGES.len() {
            for card in v.page(p).cards {
                if let Some(key) = card.switch {
                    assert_eq!(card.sections[0].rows[0].key, key, "{}", card.title);
                    assert!(matches!(card.sections[0].rows[0].kind, Kind::Toggle));
                }
            }
        }
    }

    #[test]
    fn each_card_of_the_look_resets_itself_only() {
        let (d, start) = (Config::default(), liquid());
        let titles: Vec<_> = View { cfg: &start, startup: true, displays: &[] }.page(0).cards.iter().map(|c| c.title).collect();
        let mut changed = liquid();
        changed.layout.icon_size += 9.0;
        changed.appearance.indicator_style = "none".into();
        changed.behavior.show_in_recordings = !d.behavior.show_in_recordings;
        changed.layout.spacing += 3.0;
        changed.top_bar.size = "large".into();
        for title in &titles {
            let mut c = changed.clone();
            reset_look(&mut c, d.clone(), title);
            let back = [
                c.layout.icon_size == d.layout.icon_size,
                c.appearance.indicator_style == d.appearance.indicator_style,
                c.behavior.show_in_recordings == d.behavior.show_in_recordings,
                c.layout.spacing == d.layout.spacing,
                c.top_bar == d.top_bar,
            ];
            assert_eq!(back.iter().filter(|b| **b).count(), 1, "{title}");
        }
    }

    #[test]
    fn every_card_of_a_tabbed_page_has_its_tab() {
        let cfg = liquid();
        let v = View { cfg: &cfg, startup: true, displays: &[] };
        for p in (0..PAGES.len()).filter(|&p| has_tabs(p)) {
            let cards = v.page(p).cards.len();
            for soft in [false, true] {
                let mut order = tab_order(p, soft, cards).to_vec();
                // (Without the Windows look, Appearance has no tab for the top bar.)
                let shown = if p == 0 && !soft { cards.min(4) } else { cards };
                order.sort_unstable();
                assert_eq!(order, (0..shown).collect::<Vec<_>>(), "page {p}");
                assert!(order.contains(&first_tab(p)), "page {p}");
            }
        }
    }

    #[test]
    fn long_pages_are_cards_and_short_ones_stay_flat() {
        let cfg = liquid();
        let v = View { cfg: &cfg, startup: true, displays: &[] };
        let titles = |p: usize| v.page(p).cards.iter().map(|c| c.title).collect::<Vec<_>>();
        assert_eq!(titles(0), ["Icons", "Running app mark", "Background", "Shape & spacing", "Top bar"]);
        assert_eq!(titles(1), ["Language", "Hiding", "Apps & previews", "Starting", "Displays", "OLED care"]);
        assert_eq!(titles(2), ["Effects", "Speed"]);
        assert!(titles(3).is_empty() && titles(4).is_empty());
        assert_eq!(titles(6), ["General", "Sources", "Excluded folders", "Add-ons", "Shortcuts"]);
        // One card per widget, in the dock's own order, each with its switch.
        let widgets = v.page(WIDGETS_PAGE).cards;
        // (And the notification center's calendar and clock after them.)
        assert_eq!(widgets.len(), crate::widgets::WidgetId::ALL.len() + 2);
        for (card, id) in widgets.iter().zip(crate::widgets::WidgetId::ALL) {
            assert_eq!(card.title, id.title());
            assert!(card.switch.is_some());
        }
    }

    #[test]
    fn search_finds_titles_first_then_descriptions_and_skips_tips() {
        let cfg = liquid();
        let v = View { cfg: &cfg, startup: true, displays: &[] };
        // Found in a card, with where it lives.
        let hits = search(&v, "Corner");
        assert_eq!((hits[0].key, hits[0].page, hits[0].card), ("corner_radius", 0, Some(3)));
        // Descriptions count too, whatever the case.
        assert!(search(&v, "cpu").iter().any(|h| h.key == "resources_cpu"));
        // Every title match comes before any description-only match.
        let hits = search(&v, "windows");
        let in_title: Vec<bool> = hits.iter().map(|h| h.title.to_lowercase().contains("windows")).collect();
        assert!(in_title.contains(&true) && in_title.contains(&false));
        assert!(in_title.windows(2).all(|w| w[0] || !w[1]), "{in_title:?}");
        // Tips are not settings.
        assert!(search(&v, "using the clock").is_empty());
        // Every word has to be there, in any order.
        assert!(search(&v, "speed overall").iter().any(|h| h.key == "anim_speed"));
        assert!(search(&v, "   ").is_empty());
        // An exact name wins, and settings you can change come before greyed-out ones.
        assert_eq!(search(&v, "blur")[0].key, "liquid_blur");
    }
}

#[test]
#[ignore="Uses the Windows compositor without showing Settings"]
fn hidden_behaviour_tabs() {
    unsafe {
        use windows::Win32::System::Com::*;
        let _=CoInitializeEx(None,COINIT_APARTMENTTHREADED);
        let engine=Engine::new().unwrap();
        let mut page=create(&engine).unwrap();
        assert_eq!(page.dark, crate::tiles::dark_mode(), "Settings must open in Windows app mode");
        let original = page.document.cfg.appearance.clone();
        for (preset, expected) in [("acrylic", DWMSBT_TRANSIENTWINDOW), ("mica", DWMSBT_MAINWINDOW), ("black", DWMSBT_NONE)] {
            let b = BACKGROUNDS.iter().find(|b| b.0 == preset).unwrap();
            page.document.cfg.appearance.background_color = b.2.into();
            page.document.cfg.appearance.background_blur = b.3;
            page.draw();
            let mut actual = DWMSBT_AUTO;
            DwmGetWindowAttribute(page.hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &mut actual as *mut _ as *mut _, 4).unwrap();
            assert_eq!(actual, expected, "{preset}");
            assert_eq!(page.dark, crate::tiles::dark_mode());
        }
        page.document.cfg.appearance = original;
        page.resize();
        page.ensure_fonts().unwrap();
        page.layout();
        let original_cfg = page.document.cfg.clone();
        let original_revision = page.document.revision.clone();
        page.document.cfg.animation.reduce_motion = false;
        page.document.cfg.layout.icon_size = 32.;
        page.set_num("icon_size", 80., 1.);
        page.tick();
        let first = page.slider_value("icon_size");
        assert!(first > 32. && first < 80.);
        page.set_num("icon_size", 64., 1.);
        assert_eq!(page.slider_value("icon_size"), first);
        assert_eq!(page.get_num("icon_size"), 64.);
        page.document.cfg.animation.reduce_motion = true;
        page.tick();
        assert_eq!(page.slider_value("icon_size"), 64.);
        assert_eq!(page.document.revision, original_revision);
        assert!(page.document.saved_cfg == original_cfg);
        page.document.cfg = original_cfg;
        let snap = page.snapshot().unwrap();
        assert_eq!(snap.pixels.len(), (snap.w*snap.h*4) as usize);
        assert!(snap.pixels.chunks_exact(4).all(|p|p[3]==255));
        assert!(crate::apps::is_dock_settings(page.hwnd));
        page.navigation.page=6;
        page.navigation.sub=None;
        for width in [760.0,1040.0] {
            page.w=width*page.s;
            page.layout();
            assert_eq!(page.rows.tabs.len(), 5);
            assert_eq!(PAGES[6].1,"Search");
            for (index, key) in ["search_shortcut", "search_work", "search_excluded_folders", "search_units", "addon_create"].iter().enumerate() {
                page.navigation.sub = Some(index);
                page.layout();
                assert!(page.rows.placed.iter().any(|p|p.row.key==*key));
            }
            page.navigation.sub = None;
        }
        page.navigation.page = 7;
        page.layout();
        assert!(page.rows.placed.iter().any(|p|p.row.key=="save_profile"));
        assert!(page.rows.placed.iter().any(|p|p.row.key=="import_settings"));
        for key in ["save_profile", "import_settings"] {
            let i = page.rows.placed.iter().position(|p| p.row.key == key).unwrap();
            assert!(matches!(page.activate(Some(Hit::Row(i))), Some(Action::Button(k)) if k == key));
        }
        for pair in NAV_ORDER.windows(2) {assert!(page.nav_rect(pair[0]).bottom <= page.nav_rect(pair[1]).top);}
        // On every page the three window buttons hand their command back to be sent after the
        // page has drawn, never from inside it.
        for p in 0..PAGES.len() {
            page.go(p, None, 0.0);
            page.layout();
            for (button, command) in [(0, SC_MINIMIZE), (1, SC_MAXIMIZE), (2, SC_CLOSE)] {
                assert!(matches!(page.activate(Some(Hit::Caption(button))), Some(Action::Window(c)) if c == command), "{}", PAGES[p].1);
            }
        }
        // A screen reader can walk every page: no two things on one share a key (a key with
        // anything in its top bits had to be told apart from another).
        let mut shared = Vec::new();
        for p in 0..PAGES.len() {
            page.go(p, None, 0.0);
            page.layout();
            for sub in std::iter::once(None).chain((0..page.rows.tabs.len()).map(Some)) {
                page.navigation.sub = sub;
                page.layout();
                let alike: Vec<String> = page.a11y_names_alike();
                if !alike.is_empty() {
                    shared.push(format!("{} {sub:?}: {alike:?}", PAGES[p].1));
                }
            }
        }
        assert!(shared.is_empty(), "{shared:?}");
        page.navigation.sub = None;
        page.navigation.page = 8;
        page.layout();
        let row = page.rows.placed.iter().find(|p|p.row.key=="diagnostics_record").unwrap();
        let expected = if crate::diagnostics::delivery_available() {
            crate::lang::t("Send diagnostics automatically")
        } else { crate::lang::t("Record diagnostics") };
        assert_eq!(row.row.title, expected);
        println!("Diagnostics setting: {expected}");
        assert!(!IsWindowVisible(page.hwnd).as_bool());
        let hwnd = page.hwnd;
        let _ = SetWindowPos(hwnd, HWND_BOTTOM, -30000,-30000,0,0,SWP_NOSIZE|SWP_NOACTIVATE);
        WIN.with(|w| *w.borrow_mut() = Some(page));
        let icon_dark = icon_theme().0;
        for (mode, dark) in [("light", false), ("dark", true), ("auto", crate::tiles::dark_mode())] {
            set_panel_mode(mode);
            theme_changed();
            with(|s| assert_eq!(s.dark, dark)).unwrap();
            assert_eq!(icon_theme().0, icon_dark);
        }
        let expected = with(|s| s.backdrop.material).unwrap();
        let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        assert!(IsIconic(hwnd).as_bool());
        let none = DWMSBT_NONE;
        DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &none as *const _ as *const _, 4).unwrap();
        let _ = SendMessageW(hwnd, WM_SIZE, WPARAM(SIZE_RESTORED as usize), LPARAM(0));
        let mut actual = DWMSBT_AUTO;
        DwmGetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &mut actual as *mut _ as *mut _, 4).unwrap();
        assert_eq!(actual, expected, "restored backdrop");
        assert!(crate::apps::WindowScanner::default().scan_now().iter().any(|w| w.hwnd == hwnd));
        let _ = DestroyWindow(hwnd);
    }
}
