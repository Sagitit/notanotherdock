//! The submenus: what a control holds, shown inside Quick Settings. With liquid glass the
//! control grows into a card of its own as the others go; in the Windows look the panel keeps
//! its place and the submenu slides in over it, with a back arrow (drawn in win_sub.rs).

use super::soft::{NAME, Pen, Type};
use super::sources;
use super::*;
use crate::a11y::{self, Act, Node, Role};
use crate::power::Mode;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Page {
    Wifi,
    Bluetooth,
    Sound,
    Display,
    Power,
    Screens,
    Playing,
}

/// The name of the Wi-Fi network in use (empty: none).
fn wifi_in_use() -> String {
    match &live().network {
        Network::Wifi(name) => name.clone(),
        _ => String::new(),
    }
}

/// The submenu a control opens, if it has one.
pub(super) fn page_of(item: Item) -> Option<Page> {
    Some(match item {
        Item::Playing => Page::Playing,
        Item::Tile(tile) => match tile {
            Tile::Wifi => Page::Wifi,
            Tile::Bluetooth => Page::Bluetooth,
            Tile::Mute => Page::Sound,
            Tile::Hdr | Tile::DarkMode | Tile::NightLight => Page::Display,
            Tile::PowerMode => Page::Power,
            Tile::Project | Tile::Cast => Page::Screens,
            Tile::Snip | Tile::Accessibility | Tile::LiveCaptions => return None,
        },
    })
}

/// Whether a control is a switch (its submenu then opens from beside it).
pub(super) fn switches(item: Item) -> bool {
    matches!(item, Item::Tile(Tile::Wifi | Tile::Bluetooth | Tile::Mute | Tile::Hdr | Tile::DarkMode))
}

/// What choosing a row does.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Do {
    Nothing,
    Join { net: sources::Net, password: bool },
    Device(u64, bool),
    Speaker(String),
    Mic(String),
    Volume,
    MicLevel,
    App(u32),
    Brightness(isize),
    Seek,
    Dark,
    Hdr,
    Mode(usize),
    Project(usize),
    Media(usize),
    NextPlayer,
    Page(&'static str),
    AllowLocation,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    Section,
    Item,
    Switch,
    Level(f32),
    /// Previous, play or pause, next.
    Media { playing: bool },
    Note,
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub look: Look,
    pub symbol: Option<Symbol>,
    pub name: String,
    pub detail: String,
    pub on: bool,
    pub does: Do,
    /// Choosing it goes to a page of Windows' own.
    pub away: bool,
    /// The Windows looks' sign, where `symbol` doesn't say enough, and an app's own icon.
    pub glyph: Option<&'static str>,
    pub icon: Option<sources::Icon>,
    /// How well a network is heard, where only its sign shows it.
    pub bars: Option<u8>,
    /// A heading with a line over it (the Windows looks).
    pub line: bool,
}

impl Row {
    fn new(look: Look, name: impl Into<String>) -> Row {
        Row { look, symbol: None, name: name.into(), detail: String::new(), on: false, does: Do::Nothing, away: false, glyph: None, icon: None, bars: None, line: false }
    }

    fn section(name: &str) -> Row {
        Row::new(Look::Section, name)
    }

    fn note(name: &str) -> Row {
        Row::new(Look::Note, name)
    }

    fn item(symbol: Symbol, name: impl Into<String>, does: Do) -> Row {
        Row { symbol: Some(symbol), does, ..Row::new(Look::Item, name) }
    }

    fn level(symbol: Symbol, name: impl Into<String>, level: f32, does: Do) -> Row {
        Row { symbol: Some(symbol), does, ..Row::new(Look::Level(level.clamp(0.0, 1.0)), name) }
    }

    fn switch(symbol: Symbol, name: &str, on: bool, does: Do) -> Row {
        Row { symbol: Some(symbol), on, does, ..Row::new(Look::Switch, name) }
    }

    /// A page of Windows' own, for what an app can't do itself.
    fn away(symbol: Symbol, name: &str, page: &'static str) -> Row {
        Row { away: true, ..Row::item(symbol, name, Do::Page(page)) }
    }

    fn ticked(mut self, on: bool) -> Row {
        self.on = on;
        self
    }

    fn with(mut self, detail: impl Into<String>) -> Row {
        self.detail = detail.into();
        self
    }

    /// How tall it is (DIPs).
    fn height(&self, soft: bool) -> f32 {
        if !soft {
            return win_sub::height(self);
        }
        match self.look {
            Look::Section => 26.0,
            Look::Item if self.detail.is_empty() => 36.0,
            Look::Item => 44.0,
            Look::Switch => 40.0,
            Look::Level(_) if self.name.is_empty() || self.does == Do::Seek => 34.0,
            // (Its name over it, clear of the line.)
            Look::Level(_) => 44.0,
            Look::Media { .. } => 48.0,
            Look::Note => 40.0,
        }
    }
}

/// The heading and the link along the bottom (DIPs).
const HEAD: f32 = 46.0;
const FOOT: f32 = 42.0;
/// The most of the list shown at once; the rest is scrolled to.
const BODY: f32 = 420.0;
const PAD: f32 = 8.0;
/// (The controls' own ids are 1 to 3.)
const SUB: u32 = 4;

/// A part of the submenu that can be pointed at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum At {
    Back,
    Switch,
    /// Looks for networks again (the Windows looks).
    Again,
    Row(usize),
    Media(usize),
    Foot,
}

pub(super) struct Sub {
    pub page: Page,
    pub rows: Vec<Row>,
    /// The look it's in: liquid glass, or Windows'.
    soft: bool,
    /// How wide the link along the bottom is set (pixels).
    foot: f32,
    /// The heading's switch, if it has one.
    pub switch: Option<bool>,
    /// The control it came from (window pixels, as drawn), and how round that is.
    from: D2D_RECT_F,
    round: f32,
    /// How far it has come (0: still the control, 1: all there), and the movement under way.
    t: f32,
    anim: Option<(Instant, f32)>,
    closing: bool,
    /// How far down the list is scrolled (DIPs).
    pub scroll: f32,
    /// When the wheel last scrolled it.
    scrolled: Option<Instant>,
    pub hover: Option<At>,
    /// The level being dragged.
    pub drag: Option<usize>,
    /// How far the mouse wheel and keys may scroll (DIPs), as last drawn.
    pub beyond: f32,
}

impl Sub {
    fn body(&self) -> f32 {
        self.rows.iter().map(|r| r.height(self.soft)).sum::<f32>() + if self.soft { 0.0 } else { win_sub::INSET }
    }

    /// How tall the whole submenu wants to be (DIPs).
    pub fn height(&self) -> f32 {
        if self.soft { HEAD + self.body().min(BODY) + FOOT + PAD } else { win_sub::HEAD + self.body().min(win_sub::BODY) + win_sub::FOOT }
    }

    fn eased(&self, soft: bool) -> f32 {
        if soft { spring(self.t) } else { 1.0 - (1.0 - self.t).powi(3) }
    }
}

/// For this long (ms) after the wheel scrolled a list it goes on scrolling it.
const SCROLLING: u128 = 700;

/// By when the tiles have gone for a page of the Windows looks (of 1).
const LEAVES: f32 = 0.2;

/// How long the movement takes (ms).
fn sub_ms() -> f32 {
    crate::motion::msf(300.0, crate::motion::Kind::Popup)
}

pub(super) fn title(page: Page) -> &'static str {
    match page {
        Page::Wifi => crate::lang::t("Wi-Fi"),
        Page::Bluetooth => crate::lang::t("Bluetooth"),
        Page::Sound => crate::lang::t("Sound"),
        Page::Display => crate::lang::t("Display"),
        Page::Power => crate::lang::t("Power mode"),
        Page::Screens => crate::lang::t("Second screen"),
        Page::Playing => crate::lang::t("Now Playing"),
    }
}

/// The link along the bottom: its words and where it goes.
pub(super) fn foot_link(page: Page) -> (&'static str, Option<&'static str>) {
    match page {
        Page::Wifi => (crate::lang::t("Wi-Fi settings"), Some("ms-settings:network-wifi")),
        Page::Bluetooth => (crate::lang::t("Bluetooth settings"), Some("ms-settings:bluetooth")),
        Page::Sound => (crate::lang::t("Sound settings"), Some("ms-settings:sound")),
        Page::Display => (crate::lang::t("Display settings"), Some("ms-settings:display")),
        Page::Power => (crate::lang::t("Power and battery settings"), Some("ms-settings:powersleep")),
        Page::Screens => (crate::lang::t("Display settings"), Some("ms-settings:display")),
        Page::Playing => (crate::lang::t("Open the player"), None),
    }
}

/// What a Bluetooth device is shown as. Its name alone says little: nothing in "WH-1000XM5" tells
/// that it's headphones.
fn device_symbol(d: &sources::Paired) -> Symbol {
    use crate::widgets::battery::Kind;
    match crate::widgets::battery::kind(&d.name) {
        _ if d.audio => Symbol::Headphones,
        _ if d.phone => Symbol::Bluetooth,
        Kind::Mouse => Symbol::Mouse,
        Kind::Keyboard => Symbol::Keyboard,
        Kind::Controller => Symbol::Controller,
        Kind::Headset => Symbol::Headphones,
    }
}

fn bars(n: u8) -> String {
    crate::lang::tf("{} of 4 bars", &[&n.to_string()])
}

impl Quick {
    /// The submenu that's open (not one on its way out).
    pub(super) fn open_sub(&self) -> Option<&Sub> {
        self.sub.as_ref().filter(|s| !s.closing)
    }

    /// Everything the open page lists, as it is now.
    fn sub_rows(&self, page: Page) -> (Vec<Row>, Option<bool>) {
        let l = live();
        let lists = sources::lists();
        let looking = || Row::note(crate::lang::t("Looking…"));
        let mut rows = Vec::new();
        let mut switch = None;
        match page {
            Page::Wifi => {
                switch = l.wifi;
                if l.network == Network::Cable {
                    rows.push(Row::item(Symbol::Wired, crate::lang::t("Ethernet"), Do::Nothing).with(crate::lang::t("Connected")).ticked(true));
                }
                if l.wifi == Some(false) {
                    rows.push(Row::note(crate::lang::t("Wi-Fi is off.")));
                } else if l.wifi.is_none() {
                    rows.push(Row::note(crate::lang::t("No Wi-Fi on this PC.")));
                } else if lists.nets_denied {
                    rows.push(Row::note(crate::lang::t("Windows needs location on to list networks.")));
                    rows.push(if lists.nets_ask {
                        Row::item(Symbol::Gear, crate::lang::t("Allow location"), Do::AllowLocation)
                    } else {
                        Row::away(Symbol::Gear, crate::lang::t("Allow location"), "ms-settings:privacy-location")
                    });
                } else if let Some(nets) = &lists.nets {
                    for (heading, known) in [(crate::lang::t("Known networks"), true), (crate::lang::t("Other networks"), false)] {
                        let these: Vec<_> = nets.iter().filter(|n| (n.known || n.connected) == known).take(12).collect();
                        if !these.is_empty() {
                            rows.push(Row::section(heading));
                        }
                        for n in these {
                            let detail = if n.is(&lists.joining) {
                                crate::lang::t("Connecting…").to_string()
                            } else if n.connected {
                                crate::lang::t("Connected").to_string()
                            } else if n.is(&lists.refused) {
                                crate::lang::t("Didn't connect. Click to try again.").to_string()
                            } else if n.guard == sources::Guard::Open {
                                crate::lang::t("Open, no password").to_string()
                            } else if n.known && !self.soft {
                                // (Its sign shows how well it's heard.)
                                crate::lang::t("Secured").to_string()
                            } else if !n.known {
                                crate::lang::t("Password needed").to_string()
                            } else {
                                bars(n.bars)
                            };
                            let password = n.guard != sources::Guard::Open && (!n.known || n.is(&lists.refused));
                            let does = if n.connected { Do::Nothing } else { Do::Join { net: n.clone(), password } };
                            let mut row = Row::item(Symbol::Wifi, n.name.clone(), does).with(detail).ticked(n.connected);
                            if !self.soft {
                                (row.glyph, row.bars) = (Some(win_sub::waves(n.bars)), Some(n.bars));
                            }
                            rows.push(row);
                        }
                    }
                    if nets.is_empty() {
                        rows.push(Row::note(crate::lang::t("No networks found.")));
                    }
                } else {
                    rows.push(looking());
                }
            }
            Page::Bluetooth => {
                switch = l.bluetooth;
                if l.bluetooth == Some(false) {
                    rows.push(Row::note(crate::lang::t("Bluetooth is off.")));
                } else if l.bluetooth.is_none() {
                    rows.push(Row::note(crate::lang::t("No Bluetooth on this PC.")));
                } else if let Some(devices) = &lists.devices {
                    rows.push(Row::section(crate::lang::t("Your devices")));
                    for d in devices.iter().take(16) {
                        let mut detail = if lists.changing == Some(d.address) {
                            crate::lang::t("Working…").to_string()
                        } else if d.connected {
                            crate::lang::t("Connected").to_string()
                        } else if d.audio {
                            crate::lang::t("Click to connect").to_string()
                        } else {
                            crate::lang::t("Connects when you turn it on").to_string()
                        };
                        if let (true, Some(p)) = (d.connected, d.percent) {
                            detail = format!("{detail} · {p}%");
                        }
                        let symbol = device_symbol(d);
                        let does = if d.audio && lists.changing.is_none() { Do::Device(d.address, !d.connected) } else { Do::Nothing };
                        rows.push(Row { glyph: d.phone.then_some("\u{E8EA}"), ..Row::item(symbol, d.name.clone(), does).with(detail).ticked(d.connected) });
                    }
                    if devices.is_empty() {
                        rows.push(Row::note(crate::lang::t("No paired devices.")));
                    }
                    rows.push(Row::away(Symbol::Plus, crate::lang::t("Add a device"), "ms-settings:bluetooth"));
                } else {
                    rows.push(looking());
                }
            }
            Page::Sound => {
                if let Some((v, muted)) = self.volume {
                    rows.push(Row::level(if muted { Symbol::Muted } else { Symbol::Loud }, crate::lang::t("Volume"), v, Do::Volume));
                }
                if !lists.speakers.is_empty() {
                    rows.push(Row { line: !rows.is_empty(), ..Row::section(crate::lang::t("Sound output")) });
                    for d in &lists.speakers {
                        let mut row = Row::item(Symbol::Loud, d.name.clone(), Do::Speaker(d.id.clone())).ticked(lists.speaker.as_deref() == Some(d.id.as_str()));
                        row.glyph = Some(match d.form {
                            crate::audio::Form::Headphones => win_sub::sign(Symbol::Headphones),
                            crate::audio::Form::Screen => win_sub::sign(Symbol::Display),
                            crate::audio::Form::Other => "\u{E7F5}",
                        });
                        rows.push(row);
                    }
                }
                if !lists.apps.is_empty() {
                    rows.push(Row { line: !rows.is_empty(), ..Row::section(crate::lang::t("Apps")) });
                    for a in &lists.apps {
                        rows.push(Row { icon: a.icon.clone(), ..Row::level(Symbol::Music, a.name.clone(), a.level, Do::App(a.pid)) });
                    }
                }
                if let Some((v, muted)) = self.mic {
                    rows.push(Row { line: !rows.is_empty(), ..Row::section(crate::lang::t("Microphone")) });
                    rows.push(Row::level(if muted { Symbol::MicOff } else { Symbol::Mic }, String::new(), v, Do::MicLevel));
                    for d in &lists.mics {
                        rows.push(Row::item(Symbol::Mic, d.name.clone(), Do::Mic(d.id.clone())).ticked(lists.mic.as_deref() == Some(d.id.as_str())));
                    }
                }
                if rows.is_empty() {
                    rows.push(Row::note(crate::lang::t("No speakers found")));
                }
            }
            Page::Display => {
                let screens: Vec<Slider> = self.sliders.iter().copied().filter(|s| matches!(s, Slider::Brightness(_))).collect();
                for &sl in &screens {
                    let Slider::Brightness(h) = sl else { continue };
                    // (The page is called Display already.)
                    let name = if screens.len() == 1 { crate::lang::t("Brightness").into() } else { soft::display_title(&self.sliders, sl) };
                    rows.push(Row::level(Symbol::Sun, name, self.value(sl), Do::Brightness(h)));
                }
                rows.push(Row::switch(Symbol::Contrast, crate::lang::t("Dark mode"), crate::tiles::dark_mode(), Do::Dark));
                if let Some(on) = self.hdr {
                    rows.push(Row::switch(Symbol::Display, "HDR", on, Do::Hdr));
                }
                rows.push(Row::away(Symbol::Night, crate::lang::t("Night light"), "ms-settings:nightlight"));
            }
            Page::Power => {
                if let Some(current) = self.power_mode {
                    rows.push(Row::section(current.supply.label()));
                    rows.extend(Mode::ALL.iter().enumerate().map(|(i, &mode)| Row {
                        // (A dial that turns further, as they go faster.)
                        glyph: Some(["\u{EC48}", "\u{EC49}", "\u{EC4A}"][i.min(2)]),
                        ..Row::item(mode.symbol(), mode.label(), Do::Mode(i)).ticked(mode == current.mode)
                    }));
                } else {
                    rows.push(Row::note(crate::lang::t("Windows offers no power modes here.")));
                }
                rows.push(Row::away(Symbol::Leaf, crate::lang::t("Energy saver"), "ms-settings:batterysaver"));
            }
            Page::Screens => {
                let names = [crate::lang::t("PC screen only"), crate::lang::t("Duplicate"), crate::lang::t("Extend"), crate::lang::t("Second screen only")];
                rows.extend(names.into_iter().enumerate().map(|(i, name)| Row { glyph: Some(win_sub::SCREENS[i]), ..Row::item(Symbol::Display, name, Do::Project(i)).ticked(lists.projection == Some(i)) }));
                rows.push(Row::away(Symbol::Cast, crate::lang::t("Cast to a TV"), "ms-settings-connectabledevices:devicediscovery"));
            }
            Page::Playing => {
                if let Some(n) = &self.now {
                    rows.push(Row::item(Symbol::Music, n.title.clone(), Do::Nothing).with(n.artist.clone()));
                    if let Some((at, _)) = n.progress().filter(|_| n.can_seek) {
                        rows.push(Row::level(Symbol::Music, String::new(), at, Do::Seek));
                    }
                    rows.push(Row { does: Do::Media(1), ..Row::new(Look::Media { playing: n.playing }, crate::lang::t("Play or pause")) });
                    if n.sources > 1 {
                        rows.push(Row::item(Symbol::Forward, crate::lang::t("Another player"), Do::NextPlayer).with(crate::lang::tf("{} of {}", &[&(n.source + 1).to_string(), &n.sources.to_string()])));
                    }
                } else {
                    rows.push(Row::note(crate::lang::t("Not Playing")));
                }
            }
        }
        (rows, switch)
    }

    /// Reads it all again: something in it changed. Whether the panel has to change size.
    pub(super) fn refresh_sub(&mut self) {
        let Some(page) = self.open_sub().map(|s| s.page) else { return };
        let (rows, switch) = self.sub_rows(page);
        let was = self.sub_height();
        if let Some(sub) = &mut self.sub {
            (sub.rows, sub.switch) = (rows, switch);
        }
        self.measure_sub();
        if was != self.sub_height() && self.sub.as_ref().is_some_and(|s| s.anim.is_none()) {
            self.reshape();
        }
        self.draw();
    }

    /// How tall the panel has to be for the submenu (DIPs; 0: none open).
    pub(super) fn sub_height(&self) -> f32 {
        self.sub.as_ref().map_or(0.0, Sub::height)
    }

    /// Opens `page` out of `from` (a control, or what was clicked).
    pub(super) fn show_sub(&mut self, page: Page, from: Hit) {
        if self.editing || self.drag.is_some() || self.resizing.is_some() {
            return;
        }
        sources::listen(tell_panel);
        match page {
            Page::Wifi => {
                sources::look_for_networks(wifi_in_use());
            }
            Page::Bluetooth => sources::look_for_devices(),
            Page::Sound => sources::look_for_sound(),
            Page::Screens => sources::look_at_screens(),
            _ => {}
        }
        // (A whole card for a slider, not only its arrow or symbol.)
        let r = match from {
            Hit::Icon(sl) | Hit::Devices(sl) if self.soft => self.scaled(soft::card(self.sliders.iter().position(|&x| x == sl).unwrap_or(0), self.sliders_y())),
            _ => self.rect(from),
        };
        let round = if self.soft { soft::corner(r, self.s) } else { RADIUS * self.s };
        let (rows, switch) = self.sub_rows(page);
        self.hover = None;
        self.pressed = None;
        self.sub = Some(Sub { page, rows, soft: self.soft, foot: 0.0, switch, from: r, round, t: 0.0, anim: Some((Instant::now(), 0.0)), closing: false, scroll: 0.0, scrolled: None, hover: None, drag: None, beyond: 0.0 });
        self.measure_sub();
        self.reshape();
        // (A panel that grew above the dock has what's drawn in it that much further down.)
        let lift = self.lift();
        if let Some(sub) = &mut self.sub {
            sub.from.top += lift;
            sub.from.bottom += lift;
        }
        if self.skip_glide() {
            self.finish_sub();
        } else {
            self.frames.start(self.hwnd, WM_APP_FRAME);
        }
        self.draw();
    }

    /// Back to the controls.
    pub(super) fn hide_sub(&mut self) {
        let Some(sub) = &mut self.sub else { return };
        if sub.closing {
            return;
        }
        sub.closing = true;
        sub.drag = None;
        sub.hover = None;
        sub.anim = Some((Instant::now(), sub.t));
        if self.skip_glide() {
            self.finish_sub();
        } else {
            self.frames.start(self.hwnd, WM_APP_FRAME);
        }
        self.draw();
    }

    fn finish_sub(&mut self) {
        let Some(sub) = &mut self.sub else { return };
        sub.anim = None;
        sub.t = 1.0;
        if sub.closing {
            self.sub = None;
            self.reshape();
        }
    }

    /// One frame of it coming or going. Whether it's still at it.
    pub(super) fn step_sub(&mut self) -> bool {
        let Some(sub) = &mut self.sub else { return false };
        let Some((since, from)) = sub.anim else { return false };
        let to = if sub.closing { 0.0 } else { 1.0 };
        let done = (since.elapsed().as_secs_f32() * 1000.0 / sub_ms()).min(1.0);
        // (A page of the Windows looks starts leaving at once, rather than lingering.)
        let along = if sub.closing && !sub.soft { 1.0 - (1.0 - done).powi(2) } else { done };
        sub.t = from + (to - from) * along;
        if done >= 1.0 {
            self.finish_sub();
        }
        self.draw();
        self.sub.as_ref().is_some_and(|s| s.anim.is_some())
    }

    /// Where the whole submenu is when it's there (window pixels).
    fn sub_card(&self) -> D2D_RECT_F {
        let s = self.s;
        let Some(sub) = &self.sub else { return D2D_RECT_F::default() };
        let panel = self.height().max(self.hold).max(sub.height()) * s;
        if !self.soft {
            return D2D_RECT_F { left: 0.0, top: 0.0, right: W * s, bottom: panel };
        }
        let (a, b) = (self.scaled(soft::cell((0, 0), Size::Small)), self.scaled(soft::cell((3, 0), Size::Small)));
        let tall = sub.height() * s;
        // Where the control was, as far as there's room.
        let top = sub.from.top.min(panel - tall).max(0.0);
        D2D_RECT_F { left: a.left, top, right: b.right, bottom: top + tall }
    }

    /// The card as it's drawn now, and how round.
    fn sub_shape(&self) -> (D2D_RECT_F, f32) {
        let to = self.sub_card();
        let Some(sub) = &self.sub else { return (to, 0.0) };
        if !self.soft {
            return (to, 0.0);
        }
        let e = sub.eased(true);
        (lerp_rect(sub.from, to, e), sub.round + (26.0 * self.s - sub.round) * e.clamp(0.0, 1.0))
    }

    /// Where each row is (window pixels), scrolled.
    fn sub_places(&self) -> Vec<D2D_RECT_F> {
        let s = self.s;
        let card = self.sub_card();
        let Some(sub) = &self.sub else { return Vec::new() };
        let (head, pad) = if self.soft { (HEAD, PAD) } else { (win_sub::HEAD, win_sub::INSET) };
        let mut y = card.top + (head - sub.scroll) * s;
        sub.rows.iter().map(|row| {
            let r = D2D_RECT_F { left: card.left + pad * s, top: y, right: card.right - pad * s, bottom: y + row.height(self.soft) * s };
            y = r.bottom;
            r
        }).collect()
    }

    /// The part of the card the list shows in.
    fn sub_window(&self) -> D2D_RECT_F {
        let card = self.sub_card();
        if !self.soft {
            return D2D_RECT_F { top: card.top + win_sub::HEAD * self.s, bottom: card.bottom - win_sub::FOOT * self.s, ..card };
        }
        D2D_RECT_F { top: card.top + HEAD * self.s, bottom: card.bottom - (FOOT + PAD) * self.s, ..card }
    }

    pub(super) fn sub_rect(&self, at: At) -> D2D_RECT_F {
        let s = self.s;
        let card = self.sub_card();
        match at {
            At::Back if !self.soft => D2D_RECT_F { left: card.left + 4.0 * s, top: card.top + 4.0 * s, right: card.left + 44.0 * s, bottom: card.top + 44.0 * s },
            At::Switch if !self.soft => win_sub::switch(card, s),
            At::Again => win_sub::again(card, s),
            At::Foot if !self.soft => {
                let (left, mid) = (card.left + win_sub::INSET * s, card.bottom - win_sub::FOOT / 2.0 * s);
                let wide = self.sub.as_ref().map_or(0.0, |sub| sub.foot) + 24.0 * s;
                D2D_RECT_F { left, top: mid - 18.0 * s, right: (left + wide).min(win_sub::again(card, s).left - 4.0 * s), bottom: mid + 18.0 * s }
            }
            At::Back => D2D_RECT_F { left: card.left + PAD * s, top: card.top + 7.0 * s, right: card.left + (PAD + 32.0) * s, bottom: card.top + 39.0 * s },
            At::Switch => D2D_RECT_F { left: card.right - (PAD + 52.0) * s, top: card.top + 10.0 * s, right: card.right - (PAD + 8.0) * s, bottom: card.top + 36.0 * s },
            At::Row(i) => self.sub_places().get(i).copied().unwrap_or_default(),
            At::Media(i) => {
                let row = self.sub.as_ref().and_then(|sub| sub.rows.iter().position(|r| matches!(r.look, Look::Media { .. }))).and_then(|i| self.sub_places().get(i).copied()).unwrap_or_default();
                let mid = (row.left + row.right) / 2.0 + (i as f32 - 1.0) * 64.0 * s;
                D2D_RECT_F { left: mid - 24.0 * s, right: mid + 24.0 * s, ..row }
            }
            At::Foot => D2D_RECT_F { left: card.left + PAD * s, top: card.bottom - (FOOT + PAD - 4.0) * s, right: card.right - PAD * s, bottom: card.bottom - PAD * s },
        }
    }

    /// What can be pressed, in reading order.
    pub(super) fn sub_parts(&self) -> Vec<At> {
        let Some(sub) = self.open_sub() else { return Vec::new() };
        let mut all = vec![At::Back];
        if sub.switch.is_some() {
            all.push(At::Switch);
        }
        for (i, row) in sub.rows.iter().enumerate() {
            match row.look {
                Look::Media { .. } => all.extend((0..3).map(At::Media)),
                _ => all.push(At::Row(i)),
            }
        }
        all.push(At::Foot);
        if !self.soft && sub.page == Page::Wifi && sub.switch == Some(true) {
            all.push(At::Again);
        }
        all
    }

    pub(super) fn sub_hit(&self, x: f32, y: f32) -> Option<At> {
        let inside = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let list = self.sub_window();
        self.sub_parts().into_iter().find(|&at| {
            (!matches!(at, At::Row(_) | At::Media(_)) || inside(list)) && inside(self.sub_rect(at))
        })
    }

    pub(super) fn on_sub_card(&self, x: f32, y: f32) -> bool {
        let c = self.sub_card();
        x >= c.left && x < c.right && y >= c.top && y < c.bottom
    }

    /// The line of a level row (window pixels).
    fn sub_line(&self, row: D2D_RECT_F) -> D2D_RECT_F {
        let s = self.s;
        if !self.soft {
            return win_sub::line(row, s);
        }
        let mid = row.bottom - 17.0 * s;
        D2D_RECT_F { left: row.left + 40.0 * s, top: mid - 3.0 * s, right: row.right - 12.0 * s, bottom: mid + 3.0 * s }
    }

    /// Sets the level in row `i` to where the mouse is (or to `v`).
    pub(super) fn set_sub_level(&mut self, i: usize, v: f32) {
        let v = v.clamp(0.0, 1.0);
        let Some(row) = self.sub.as_ref().and_then(|s| s.rows.get(i)) else { return };
        let does = row.does.clone();
        match does {
            Do::Volume => self.set(Slider::Volume, v),
            Do::MicLevel => self.set(Slider::Mic, v),
            Do::Brightness(h) => self.set(Slider::Brightness(h), v),
            Do::App(pid) => sources::set_app_volume(pid, v),
            Do::Seek => {
                if let Some(n) = &mut self.now {
                    n.position = n.length * v as f64;
                    n.at = Some(Instant::now());
                }
            }
            _ => return,
        }
        if let Some(sub) = &mut self.sub
            && let Some(row) = sub.rows.get_mut(i)
        {
            row.look = Look::Level(v);
        }
        self.draw();
    }

    fn sub_level_at(&self, i: usize, x: f32) -> f32 {
        let line = self.sub_line(self.sub_rect(At::Row(i)));
        (x - line.left) / (line.right - line.left).max(1.0)
    }

    pub(super) fn sub_down(&mut self, x: f32, y: f32) -> bool {
        if let Some(At::Row(i)) = self.sub_hit(x, y)
            && matches!(self.sub.as_ref().and_then(|s| s.rows.get(i)).map(|r| r.look), Some(Look::Level(_)))
        {
            if let Some(sub) = &mut self.sub {
                sub.drag = Some(i);
            }
            let v = self.sub_level_at(i, x);
            self.set_sub_level(i, v);
            return true;
        }
        false
    }

    pub(super) fn sub_move(&mut self, x: f32, y: f32) {
        if let Some(i) = self.sub.as_ref().and_then(|s| s.drag) {
            let v = self.sub_level_at(i, x);
            self.set_sub_level(i, v);
            return;
        }
        let at = self.sub_hit(x, y);
        if let Some(sub) = &mut self.sub
            && sub.hover != at
        {
            sub.hover = at;
            self.draw();
        }
    }

    /// The mouse let go of a level.
    pub(super) fn sub_let_go(&mut self) -> bool {
        let Some(i) = self.sub.as_mut().and_then(|s| s.drag.take()) else { return false };
        // (The song jumps once, where it was let go.)
        if self.sub.as_ref().and_then(|s| s.rows.get(i)).is_some_and(|r| r.does == Do::Seek)
            && let Some(n) = &self.now
        {
            crate::media::seek(n);
        }
        self.draw();
        true
    }

    pub(super) fn sub_wheel(&mut self, x: f32, y: f32, up: bool) {
        // Over a level the wheel moves it, as on the controls: unless it was scrolling the list,
        // and the level only came under the mouse on the way.
        let scrolling = self.sub.as_ref().and_then(|s| s.scrolled).is_some_and(|at| at.elapsed().as_millis() < SCROLLING);
        if !scrolling && let Some(At::Row(i)) = self.sub_hit(x, y)
            && let Some(Look::Level(v)) = self.sub.as_ref().and_then(|s| s.rows.get(i)).map(|r| r.look)
        {
            self.set_sub_level(i, v + if up { 0.02 } else { -0.02 });
            if self.sub.as_ref().and_then(|s| s.rows.get(i)).is_some_and(|r| r.does == Do::Seek)
                && let Some(n) = &self.now
            {
                crate::media::seek(n);
            }
            return;
        }
        if let Some(sub) = &mut self.sub {
            sub.scrolled = (sub.beyond > 0.0).then(Instant::now);
            sub.scroll = (sub.scroll + if up { -48.0 } else { 48.0 }).clamp(0.0, sub.beyond);
            self.draw();
        }
    }

    /// Scrolls so that row `i` shows (the keyboard is on it).
    pub(super) fn sub_reveal(&mut self, i: usize) {
        let (row, list) = (self.sub_rect(At::Row(i)), self.sub_window());
        let s = self.s;
        if let Some(sub) = &mut self.sub {
            let by = (row.top - list.top).min(0.0) + (row.bottom - list.bottom).max(0.0);
            if by != 0.0 {
                sub.scroll = (sub.scroll + by / s).clamp(0.0, sub.beyond);
                self.draw();
            }
        }
    }

    /// Does what was chosen. Returns something the window has to do next (open a page, ask for
    /// a password).
    pub(super) fn choose_sub(&mut self, at: At) -> Option<Chosen> {
        let sub = self.open_sub()?;
        let page = sub.page;
        match at {
            At::Back => self.hide_sub(),
            At::Switch => {
                let wifi = page == Page::Wifi;
                if let Some(on) = sub.switch {
                    switch_radio(wifi, !on);
                    self.refresh_sub();
                }
            }
            At::Again => {
                sources::look_for_networks(wifi_in_use());
            }
            At::Media(i) => {
                use crate::media::Button;
                if let Some(n) = &self.now {
                    crate::media::press(n, [Button::Previous, Button::PlayPause, Button::Next][i.min(2)]);
                }
            }
            At::Foot => match foot_link(page).1 {
                Some(uri) => return Some(Chosen::Page(uri)),
                None => {
                    if let Some(n) = &self.now {
                        crate::media::open_player(n);
                    }
                }
            },
            At::Row(i) => {
                let does = sub.rows.get(i)?.does.clone();
                match does {
                    Do::AllowLocation => sources::ask_for_location(wifi_in_use()),
                    Do::Join { net, password: true } => return Some(Chosen::Password(net)),
                    Do::Join { net, password: false } => sources::join(net, None),
                    Do::Device(address, on) => sources::connect(address, on),
                    Do::Speaker(id) => sources::use_device(&id, false),
                    Do::Mic(id) => sources::use_device(&id, true),
                    Do::Dark => crate::tiles::set_dark_mode(!crate::tiles::dark_mode()),
                    Do::Hdr => {
                        if let Some(on) = self.hdr {
                            self.hdr = Some(!on);
                            crate::tiles::set_hdr(!on);
                            // The screen blinks while it switches; read back what really happened.
                            refresh_async(self.displays(), self.opts.brightness_scope());
                        }
                    }
                    Do::Mode(m) => return Some(Chosen::Mode(m)),
                    Do::Project(to) => sources::project(to),
                    Do::NextPlayer => crate::media::scroll(1),
                    Do::Page(uri) => return Some(Chosen::Page(uri)),
                    Do::Volume | Do::MicLevel => {
                        let mic = does == Do::MicLevel;
                        let muted = if mic { self.mic } else { self.volume }.is_some_and(|v| v.1);
                        if mic {
                            crate::audio::set_mic_mute(!muted);
                            self.mic = crate::audio::mic();
                        } else {
                            crate::status::set_mute(!muted);
                            self.volume = crate::status::volume();
                        }
                    }
                    _ => {}
                }
                self.refresh_sub();
            }
        }
        None
    }

    /// The submenu as the keyboard and a screen reader have it.
    pub(super) fn sub_nodes(&self) -> Vec<Node> {
        let p = self.stage.laid();
        let at_screen = |r: D2D_RECT_F| RECT { left: p.left + r.left as i32, top: p.top + r.top as i32, right: p.left + r.right as i32, bottom: p.top + r.bottom as i32 };
        self.sub_parts().into_iter().map(|at| {
            let (name, detail, on, level, rect) = self.sub_spoken(at);
            let row = match at {
                At::Row(i) => self.sub.as_ref().and_then(|s| s.rows.get(i)),
                _ => None,
            };
            let role = match (at, row.map(|r| r.look)) {
                (At::Switch, _) | (_, Some(Look::Switch)) => Role::Toggle,
                (_, Some(Look::Level(_))) => Role::Slider,
                (_, Some(Look::Section | Look::Note)) => Role::Text,
                _ if on.is_some() => Role::Choice,
                _ => Role::Button,
            };
            let mut node = Node::new(self.sub_key(at), role, name, at_screen(rect)).help(detail).round(if self.soft { 12.0 * self.s } else { 4.0 * self.s });
            if let Some(on) = on {
                node = node.on(on);
            }
            if let Some(v) = level {
                let now = (v * 100.0).round() as f64;
                node = node.range(0.0, 100.0, 2.0, now).value(format!("{now:.0}%"));
            }
            if row.is_some_and(|r| r.look == Look::Section) {
                node = node.heading();
            }
            node
        }).collect()
    }

    fn sub_key(&self, at: At) -> u64 {
        let page = self.sub.as_ref().map(|s| s.page);
        a11y::id(SUB, format!("{page:?}{at:?}"))
    }

    /// What a screen reader asked of part `key`. True: there's more for the window to do.
    pub(super) fn sub_act(&mut self, key: u64, act: Act) -> bool {
        let Some(at) = self.sub_parts().into_iter().find(|&at| self.sub_key(at) == key) else { return false };
        if let At::Row(i) = at {
            if let Some(Look::Level(v)) = self.sub.as_ref().and_then(|s| s.rows.get(i)).map(|r| r.look) {
                let to = match act {
                    Act::Step(by) => Some(v + by as f32 * 0.02),
                    Act::Set(to) => Some(to as f32 / 100.0),
                    Act::Show => {
                        self.sub_reveal(i);
                        None
                    }
                    // (Enter on a volume mutes it, as on the controls.)
                    Act::Press => {
                        self.chosen = self.choose_sub(at);
                        None
                    }
                    _ => None,
                };
                if let Some(to) = to {
                    self.set_sub_level(i, to);
                    if self.sub.as_ref().and_then(|s| s.rows.get(i)).is_some_and(|r| r.does == Do::Seek)
                        && let Some(n) = &self.now
                    {
                        crate::media::seek(n);
                    }
                }
                return self.chosen.is_some();
            }
            if act == Act::Show {
                self.sub_reveal(i);
            }
        }
        if act == Act::Press {
            self.chosen = self.choose_sub(at);
        }
        self.chosen.is_some()
    }

    /// What a screen reader is told about a part: its name, more about it, and whether it's on.
    fn sub_spoken(&self, at: At) -> (String, String, Option<bool>, Option<f32>, D2D_RECT_F) {
        let rect = self.sub_rect(at);
        let Some(sub) = self.open_sub() else { return (String::new(), String::new(), None, None, rect) };
        match at {
            At::Back => (crate::lang::t("Back").into(), title(sub.page).into(), None, None, rect),
            At::Switch => (title(sub.page).into(), String::new(), sub.switch, None, rect),
            At::Again => (crate::lang::t("Refresh").into(), String::new(), None, None, rect),
            At::Foot => (foot_link(sub.page).0.into(), String::new(), None, None, rect),
            At::Media(i) => ([crate::lang::t("Previous track"), crate::lang::t("Play or pause"), crate::lang::t("Next track")][i.min(2)].into(), String::new(), None, None, rect),
            At::Row(i) => {
                let Some(row) = sub.rows.get(i) else { return (String::new(), String::new(), None, None, rect) };
                let name = match (&row.does, row.name.is_empty()) {
                    (Do::MicLevel, _) => crate::lang::t("Microphone").into(),
                    (Do::Seek, _) => crate::lang::t("Place in the song").into(),
                    _ => row.name.clone(),
                };
                let detail = match row.bars {
                    Some(n) => format!("{}, {}", row.detail, bars(n)),
                    None => row.detail.clone(),
                };
                match row.look {
                    Look::Level(v) => (name, row.detail.clone(), None, Some(v), rect),
                    Look::Switch => (name, row.detail.clone(), Some(row.on), None, rect),
                    Look::Item if row.does != Do::Nothing && !row.away => (name, detail, Some(row.on), None, rect),
                    _ => (name, detail, None, None, rect),
                }
            }
        }
    }

    /// Draws the controls on their way out (`main` draws the Windows look's) and the submenu
    /// on its way in.
    pub(super) fn paint_coming(&self, ctx: &ID2D1DeviceContext, sub: &Sub, controls: bool, main: &mut dyn FnMut() -> Result<()>) -> Result<()> {
        let mut base = Matrix3x2::identity();
        unsafe { ctx.GetTransform(&mut base) };
        let e = sub.eased(self.soft).clamp(0.0, 1.0);
        // The glass of what's still there of the controls.
        let mut left = Vec::new();
        if self.soft {
            let shows = (1.0 - sub.t * 2.2).clamp(0.0, 1.0);
            self.held_at.set(None);
            if shows > 0.0 {
                let done = crate::gfx::faded(ctx, shows, || self.paint_soft(ctx, 0.0, 1.0, controls, None));
                unsafe { ctx.SetTransform(&base) };
                done?;
                left = self.pieces.take();
                left.iter_mut().for_each(|p| p.alpha *= shows);
            }
        } else if sub.t < LEAVES {
            // Gone before the page is there: two lots of words never lie over each other.
            let mut moved = base;
            moved.M31 -= 0.12 * e * W * self.s;
            moved.M32 += self.lift();
            unsafe { ctx.SetTransform(&moved) };
            let done = crate::gfx::faded(ctx, 1.0 - sub.t / LEAVES, main);
            unsafe { ctx.SetTransform(&base) };
            done?;
        }
        let pen = self.pen(ctx, 0.0);
        self.paint_sub(&pen)?;
        if self.soft {
            left.append(&mut pen.pieces.borrow_mut());
            *self.pieces.borrow_mut() = left;
        }
        Ok(())
    }

    /// The submenu, over whatever of the controls still shows.
    pub(super) fn paint_sub(&self, pen: &Pen) -> Result<()> {
        let Some(sub) = &self.sub else { return Ok(()) };
        let s = self.s;
        let e = sub.eased(self.soft).clamp(0.0, 1.0);
        let (shape, round) = self.sub_shape();
        let card = self.sub_card();
        let ctx = pen.ctx;
        if !self.soft {
            let shows = ((sub.t - LEAVES) / 0.45).clamp(0.0, 1.0);
            return unsafe {
                let mut m = Matrix3x2::identity();
                ctx.GetTransform(&mut m);
                let mut moved = m;
                moved.M31 += (1.0 - e) * 0.4 * W * s;
                ctx.SetTransform(&moved);
                let done = crate::gfx::faded(ctx, shows, || win_sub::paint(self, pen, sub, card, self.sub_window(), &self.sub_places()));
                ctx.SetTransform(&m);
                done
            };
        }
        let (dark, _) = crate::settings::popup_theme();
        let accent = D2D1_COLOR_F { r: 0.04, g: 0.52, b: 1.0, a: 1.0 };
        let on_accent = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let shade = |a: f32| if dark { D2D1_COLOR_F { r: 0.07, g: 0.07, b: 0.09, a } } else { D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a } };
        let item_round = 12.0 * s;

        unsafe {
            let mut m = Matrix3x2::identity();
            ctx.GetTransform(&mut m);
            let done = (|| -> Result<()> {
                pen.alpha.set((e * 5.0).min(1.0));
                pen.glass(shape, round, false, false)?;
                // A little more body than a button, so a list reads over anything.
                pen.fill(shape, round, shade(0.30 * e))?;
                ctx.PushAxisAlignedClip(&shape, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                // The words come once the card has mostly opened.
                let words = ((sub.t - 0.3) / 0.6).clamp(0.0, 1.0);
                let drawn = crate::gfx::faded(ctx, words, || {
                    let lit = |at: At| sub.hover == Some(at);
                    let hover = |at: At, round: f32| -> Result<()> {
                        if lit(at) { pen.fill(self.sub_rect(at), round, pen.wash(0.10)) } else { Ok(()) }
                    };
                    let symbol_in = |symbol: Symbol, r: D2D_RECT_F, size: f32, c: D2D1_COLOR_F| pen.symbol(symbol, r, size, c);
                    // The heading.
                    hover(At::Back, item_round)?;
                    symbol_in(Symbol::Left, self.sub_rect(At::Back), 16.0, pen.ink(0.95))?;
                    let name = D2D_RECT_F { left: card.left + (PAD + 40.0) * s, top: card.top + 9.0 * s, right: card.right - (PAD + 60.0) * s, bottom: card.top + 37.0 * s };
                    pen.text(title(sub.page), name, Type { size: 15.0, bold: true, centred: false }, pen.ink(0.97))?;
                    let switch = |r: D2D_RECT_F, on: bool| -> Result<()> {
                        let h = 20.0 * s;
                        let mid = (r.top + r.bottom) / 2.0;
                        let track = D2D_RECT_F { left: r.right - 40.0 * s, right: r.right, top: mid - h / 2.0, bottom: mid + h / 2.0 };
                        pen.fill(track, h, if on { accent } else { pen.wash(0.24) })?;
                        let x = if on { track.right - 10.0 * s } else { track.left + 10.0 * s };
                        let knob = D2D_RECT_F { left: x - 7.0 * s, right: x + 7.0 * s, top: mid - 7.0 * s, bottom: mid + 7.0 * s };
                        pen.fill(knob, h, if on { on_accent } else { pen.ink(0.95) })
                    };
                    if let Some(on) = sub.switch {
                        switch(self.sub_rect(At::Switch), on)?;
                    }
                    // The list.
                    let list = self.sub_window();
                    ctx.PushAxisAlignedClip(&list, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let listed = (|| -> Result<()> {
                        for (i, (row, r)) in sub.rows.iter().zip(self.sub_places()).enumerate() {
                            if r.bottom < list.top || r.top > list.bottom {
                                continue;
                            }
                            let inner = D2D_RECT_F { left: r.left + 8.0 * s, right: r.right - 8.0 * s, ..r };
                            match row.look {
                                Look::Section => pen.text(&row.name, D2D_RECT_F { top: r.top + 6.0 * s, ..inner }, Type { size: 12.0, bold: true, centred: false }, pen.ink(0.6))?,
                                Look::Note => pen.text(&row.name, inner, Type { size: 12.0, bold: false, centred: false }, pen.ink(0.7))?,
                                Look::Switch => {
                                    hover(At::Row(i), item_round)?;
                                    pen.text(&row.name, D2D_RECT_F { right: inner.right - 48.0 * s, ..inner }, NAME, pen.ink(0.95))?;
                                    switch(inner, row.on)?;
                                }
                                Look::Item => {
                                    // (The one in use has a blue circle.)
                                    if row.does != Do::Nothing {
                                        hover(At::Row(i), item_round)?;
                                    }
                                    let mid = (r.top + r.bottom) / 2.0;
                                    let dot = D2D_RECT_F { left: inner.left, right: inner.left + 28.0 * s, top: mid - 14.0 * s, bottom: mid + 14.0 * s };
                                    let mut ink = pen.ink(0.92);
                                    pen.fill(dot, 99.0 * s, if row.on { accent } else { pen.wash(0.14) })?;
                                    if row.on {
                                        ink = on_accent;
                                    }
                                    if let Some(symbol) = row.symbol {
                                        symbol_in(symbol, dot, 15.0, ink)?;
                                    }
                                    let words = D2D_RECT_F { left: dot.right + 10.0 * s, right: inner.right - if row.away { 20.0 * s } else { 0.0 }, ..r };
                                    if row.detail.is_empty() {
                                        pen.text(&row.name, words, NAME, pen.ink(0.96))?;
                                    } else {
                                        pen.text(&row.name, D2D_RECT_F { top: mid - 17.0 * s, bottom: mid, ..words }, NAME, pen.ink(0.96))?;
                                        pen.text(&row.detail, D2D_RECT_F { top: mid, bottom: mid + 16.0 * s, ..words }, Type { size: 12.0, bold: false, centred: false }, pen.ink(0.66))?;
                                    }
                                    if row.away {
                                        symbol_in(Symbol::Right, D2D_RECT_F { left: inner.right - 16.0 * s, right: inner.right, ..dot }, 12.0, pen.ink(0.55))?;
                                    }
                                }
                                Look::Level(v) => {
                                    let line = self.sub_line(r);
                                    let mid = (line.top + line.bottom) / 2.0;
                                    if !row.name.is_empty() && row.does != Do::Seek {
                                        // Its name sits over the line, in the room above it.
                                        pen.text(&row.name, D2D_RECT_F { left: line.left, right: inner.right, top: r.top, bottom: mid - 5.0 * s }, Type { size: 11.0, bold: false, centred: false }, pen.ink(0.7))?;
                                    }
                                    if let Some(symbol) = row.symbol {
                                        symbol_in(symbol, D2D_RECT_F { left: inner.left, right: inner.left + 28.0 * s, top: mid - 14.0 * s, bottom: mid + 14.0 * s }, 15.0, pen.ink(0.9))?;
                                    }
                                    pen.fill(line, 99.0 * s, pen.wash(0.24))?;
                                    let end = line.left + (line.right - line.left) * v;
                                    pen.fill(D2D_RECT_F { right: end.max(line.left + 6.0 * s), ..line }, 99.0 * s, on_accent)?;
                                    if sub.drag == Some(i) || lit(At::Row(i)) {
                                        let x = end.clamp(line.left + 6.0 * s, line.right - 6.0 * s);
                                        let knob = D2D_RECT_F { left: x - 7.0 * s, right: x + 7.0 * s, top: mid - 7.0 * s, bottom: mid + 7.0 * s };
                                        pen.fill(knob, 99.0 * s, D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })?;
                                    }
                                }
                                Look::Media { playing } => {
                                    for (b, symbol) in [Symbol::Back, if playing { Symbol::Pause } else { Symbol::Play }, Symbol::Forward].into_iter().enumerate() {
                                        hover(At::Media(b), item_round)?;
                                        symbol_in(symbol, self.sub_rect(At::Media(b)), 22.0, pen.ink(0.96))?;
                                    }
                                }
                            }
                        }
                        Ok(())
                    })();
                    ctx.PopAxisAlignedClip();
                    listed?;
                    // The link along the bottom.
                    let foot = self.sub_rect(At::Foot);
                    pen.fill(D2D_RECT_F { top: foot.top - 3.0 * s, bottom: foot.top - 3.0 * s + 1.0, ..foot }, 0.0, pen.wash(0.16))?;
                    hover(At::Foot, item_round)?;
                    pen.text(foot_link(sub.page).0, D2D_RECT_F { left: foot.left + 8.0 * s, right: foot.right - 24.0 * s, ..foot }, NAME, pen.ink(0.95))?;
                    Ok(())
                });
                ctx.PopAxisAlignedClip();
                drawn
            })();
            ctx.SetTransform(&m);
            done
        }
    }

    /// Reads how far the list can scroll, for the wheel and the keyboard.
    fn measure_sub(&mut self) {
        // (The Windows looks' page fills the panel, which may be taller than it needs.)
        let list = self.sub_window();
        let shown = (list.bottom - list.top) / self.s;
        let foot = self.sub.as_ref().filter(|sub| !sub.soft).map_or(0.0, |sub| self.measured(foot_link(sub.page).0, win_sub::CAPTION));
        if let Some(sub) = &mut self.sub {
            sub.beyond = (sub.body() - if sub.soft { BODY } else { shown }).max(0.0);
            sub.scroll = sub.scroll.min(sub.beyond);
            sub.foot = foot;
        }
    }

    /// The mode in row `i` of the power page was chosen.
    pub(super) fn choose_mode(&mut self, i: usize) -> bool {
        let Some(current) = self.power_mode else { return true };
        let Some(&mode) = Mode::ALL.get(i) else { return true };
        if mode == current.mode {
            return true;
        }
        let applied = current.supply.set_mode(mode);
        diagnostics::record_operation(Operation::PowerMode, Outcome::result(applied));
        self.power_mode = ConfiguredMode::read();
        applied
    }
}

/// What the window has to do about a choice, once the panel is let go of.
pub(super) enum Chosen {
    Page(&'static str),
    Password(sources::Net),
    Mode(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headphones_and_phones_are_never_shown_as_a_mouse() {
        let device = |name: &str, audio, phone| sources::Paired { address: 1, name: name.into(), connected: true, percent: None, audio, phone };
        assert_eq!(device_symbol(&device("WH-1000XM5", true, false)), Symbol::Headphones);
        assert_eq!(device_symbol(&device("Pixel 9", false, true)), Symbol::Bluetooth);
        assert_eq!(device_symbol(&device("MX Master 3S", false, false)), Symbol::Mouse);
        assert_eq!(device_symbol(&device("Xbox Wireless Controller", false, false)), Symbol::Controller);
    }
}
