//! The buttons Quick Settings can show, which ones you chose, and what each does.
//!
//! Your choice is kept in `quick-tiles.txt` next to the settings file, one name per line.

use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tile {
    Wifi,
    Bluetooth,
    Mute,
    Hdr,
    PowerMode,
    DarkMode,
    NightLight,
    Snip,
    Project,
    Cast,
    Accessibility,
    LiveCaptions,
}

pub const ALL: [Tile; 12] = [
    Tile::Wifi,
    Tile::Bluetooth,
    Tile::Mute,
    Tile::Hdr,
    Tile::PowerMode,
    Tile::DarkMode,
    Tile::NightLight,
    Tile::Snip,
    Tile::Project,
    Tile::Cast,
    Tile::Accessibility,
    Tile::LiveCaptions,
];

const DEFAULT: [Tile; 7] = [Tile::Wifi, Tile::Bluetooth, Tile::Mute, Tile::Hdr, Tile::DarkMode, Tile::Snip, Tile::PowerMode];

impl Tile {
    fn id(self) -> &'static str {
        match self {
            Tile::Wifi => "wifi",
            Tile::Bluetooth => "bluetooth",
            Tile::Mute => "mute",
            Tile::Hdr => "hdr",
            Tile::PowerMode => "power-mode",
            Tile::DarkMode => "dark-mode",
            Tile::NightLight => "night-light",
            Tile::Snip => "snip",
            Tile::Project => "project",
            Tile::Cast => "cast",
            Tile::Accessibility => "accessibility",
            Tile::LiveCaptions => "live-captions",
        }
    }

    /// The Segoe Fluent Icons glyph, or None for a tile that shows a word instead (HDR).
    pub fn glyph(self) -> Option<&'static str> {
        Some(match self {
            Tile::Wifi => "\u{E701}",
            Tile::Bluetooth => "\u{E702}",
            Tile::Mute => "\u{E767}",
            Tile::Hdr => return None,
            Tile::PowerMode => "\u{E945}",
            Tile::DarkMode => "\u{E790}",
            Tile::NightLight => "\u{E708}",
            Tile::Snip => "\u{E8C6}",
            Tile::Project => "\u{E7F4}",
            Tile::Cast => "\u{EC15}",
            Tile::Accessibility => "\u{E776}",
            Tile::LiveCaptions => "\u{ED1E}",
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Tile::Wifi => crate::lang::t("Wi-Fi"),
            Tile::Bluetooth => crate::lang::t("Bluetooth"),
            Tile::Mute => crate::lang::t("Mute"),
            Tile::Hdr => "HDR",
            Tile::PowerMode => crate::lang::t("Power mode"),
            Tile::DarkMode => crate::lang::t("Dark mode"),
            Tile::NightLight => crate::lang::t("Night light"),
            Tile::Snip => crate::lang::t("Screen snip"),
            Tile::Project => crate::lang::t("Project"),
            Tile::Cast => crate::lang::t("Cast"),
            Tile::Accessibility => crate::lang::t("Accessibility"),
            Tile::LiveCaptions => crate::lang::t("Live captions"),
        }
    }

    /// Where a right-click (or a click on a tile that only opens something) goes.
    pub fn page(self) -> &'static str {
        match self {
            Tile::Wifi => "ms-settings:network-wifi",
            Tile::Bluetooth => "ms-settings:bluetooth",
            Tile::Mute => "ms-settings:sound",
            Tile::Hdr => "ms-settings:display-hdr",
            Tile::PowerMode => "ms-settings:powersleep",
            Tile::DarkMode => "ms-settings:colors",
            Tile::NightLight => "ms-settings:nightlight",
            Tile::Snip => "ms-screenclip:",
            Tile::Project => "ms-settings-displays-topology:projection",
            Tile::Cast => "ms-settings-connectabledevices:devicediscovery",
            Tile::Accessibility => "ms-settings:easeofaccess",
            Tile::LiveCaptions => "LiveCaptions.exe",
        }
    }
}

/// Opens what [`Tile::page`] names: a Windows page, or a program that comes with Windows
/// (from the system folder, never by bare name).
pub fn open_page(page: &str) {
    if page.ends_with(".exe") {
        crate::apps::launch(&crate::apps::system_program(page), "");
    } else {
        crate::status::open(page);
    }
}

/// How big a control is in the liquid glass Quick Settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    /// One place: a round button.
    Small,
    /// Two side by side: the name beside it.
    Medium,
    /// Two by two.
    Large,
    /// The whole width, two places tall (only what's playing).
    Wide,
}

impl Size {
    pub const TILE: [Size; 3] = [Size::Small, Size::Medium, Size::Large];
    pub const PLAYING: [Size; 3] = [Size::Medium, Size::Large, Size::Wide];

    /// How many places across and down it takes.
    pub fn cells(self) -> (usize, usize) {
        match self {
            Size::Small => (1, 1),
            Size::Medium => (2, 1),
            Size::Large => (2, 2),
            Size::Wide => (4, 2),
        }
    }

    /// What it's called in the layout file: the same in every language.
    fn key(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Large => "large",
            Size::Wide => "full",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::Small => crate::lang::t("Small"),
            Size::Medium => crate::lang::t("Medium"),
            Size::Large => crate::lang::t("Large"),
            Size::Wide => crate::lang::t("Full width"),
        }
    }
}

/// A control in the liquid glass Quick Settings: one of the buttons, or what's playing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Tile(Tile),
    Playing,
}

impl Item {
    pub fn sizes(self) -> [Size; 3] {
        match self {
            Item::Tile(_) => Size::TILE,
            Item::Playing => Size::PLAYING,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Item::Tile(t) => t.id(),
            Item::Playing => "playing",
        }
    }
}

/// The sizes you chose, and where what's playing sits among the buttons. (Kept apart from the
/// list of buttons, which the other looks and earlier versions read.)
#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// Buttons with a size of their own (none until you resize or move something).
    pub sizes: Vec<(Tile, Size)>,
    /// How many of your buttons come before what's playing; None: you took it away.
    pub playing_at: Option<usize>,
    pub playing: Size,
    /// Where each was last shown, as (column, row): it stays there unless something else needs
    /// the room, so resizing one control doesn't shuffle the rest.
    pub places: Vec<(Item, usize, usize)>,
}

impl Default for Layout {
    fn default() -> Layout {
        Layout { sizes: Vec::new(), playing_at: Some(1), playing: Size::Large, places: Vec::new() }
    }
}

impl Layout {
    pub fn size(&self, tile: Tile) -> Option<Size> {
        self.sizes.iter().find(|x| x.0 == tile).map(|x| x.1)
    }

    pub fn place(&self, item: Item) -> Option<(usize, usize)> {
        self.places.iter().find(|x| x.0 == item).map(|x| (x.1, x.2))
    }

    pub fn set(&mut self, item: Item, size: Size) {
        match item {
            Item::Playing => self.playing = size,
            Item::Tile(t) => match self.sizes.iter_mut().find(|x| x.0 == t) {
                Some(x) => x.1 = size,
                None => self.sizes.push((t, size)),
            },
        }
    }

    fn parse(text: &str) -> Layout {
        let mut out = Layout::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(id), Some(what)) = (words.next(), words.next()) else { continue };
            let size = [Size::Small, Size::Medium, Size::Large, Size::Wide].into_iter().find(|s| s.key().eq_ignore_ascii_case(what));
            if id == "playing-at" {
                out.playing_at = what.parse().ok();
            } else if let Some(item) = ALL.iter().map(|&t| Item::Tile(t)).chain([Item::Playing]).find(|i| i.id() == id)
                && let Some(size) = size.filter(|s| item.sizes().contains(s))
            {
                out.set(item, size);
                if let (Some(Ok(col)), Some(Ok(row))) = (words.next().map(str::parse), words.next().map(str::parse))
                    && col < 4 && row < 64
                {
                    out.places.push((item, col, row));
                }
            }
        }
        out
    }

    fn text(&self) -> String {
        let line = |item: Item, size: Size| {
            let at = self.place(item).map(|(col, row)| format!(" {col} {row}")).unwrap_or_default();
            format!("{} {}{at}\n", item.id(), size.key())
        };
        let at = self.playing_at.map_or_else(|| "off".to_string(), |i| i.to_string());
        let mut out = format!("playing-at {at}\n{}", line(Item::Playing, self.playing));
        out.extend(self.sizes.iter().map(|&(t, s)| line(Item::Tile(t), s)));
        out
    }

    pub fn load() -> Layout {
        std::fs::read_to_string(layout_file()).map_or_else(|_| Layout::default(), |t| Layout::parse(&t))
    }

    pub fn save(&self) {
        crate::config::write_if_changed(&layout_file(), &self.text());
    }
}

/// Windows shares the button list, but never reads or writes the glass layout.
#[derive(Default, Debug, PartialEq)]
pub struct WindowsSizes(Vec<(Tile, Size)>);

impl WindowsSizes {
    pub fn get(&self, tile: Tile) -> Size {
        self.0.iter().find(|x| x.0 == tile).map_or(Size::Small, |x| x.1)
    }

    pub fn set(&mut self, tile: Tile, size: Size) {
        self.0.retain(|x| x.0 != tile);
        if size != Size::Small && Item::Tile(tile).sizes().contains(&size) {
            self.0.push((tile, size));
        }
    }

    fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(id) = words.next() else { continue };
            let Some(&tile) = ALL.iter().find(|t| t.id() == id) else { continue };
            let key = words.next();
            let size = Item::Tile(tile).sizes().into_iter().find(|s| Some(s.key()) == key);
            out.set(tile, size.filter(|_| words.next().is_none()).unwrap_or(Size::Small));
        }
        out
    }

    fn text(&self) -> String {
        self.0.iter().map(|(t, s)| format!("{} {}\n", t.id(), s.key())).collect()
    }

    fn file() -> std::path::PathBuf {
        crate::config::config_dir().join("quick-windows-sizes.txt")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::file()).map_or_else(|_| Self::default(), |text| Self::parse(&text))
    }

    pub fn save(&self) {
        crate::config::write_if_changed(&Self::file(), &self.text());
    }
}

#[test]
fn windows_sizes_round_trip_and_ignore_broken_lines() {
    let mut sizes = WindowsSizes::default();
    sizes.set(Tile::Wifi, Size::Medium);
    sizes.set(Tile::Hdr, Size::Large);
    assert_eq!(WindowsSizes::parse(&sizes.text()), sizes);
    let damaged = WindowsSizes::parse("wifi large\nwifi full\nhdr medium bad\nmute\nplaying large\nunknown medium\nbluetooth huge");
    assert_eq!(damaged, WindowsSizes::default());
    assert!(ALL.iter().all(|&tile| damaged.get(tile) == Size::Small));
}

fn layout_file() -> std::path::PathBuf {
    crate::config::config_dir().join("quick-layout.txt")
}

fn file() -> std::path::PathBuf {
    crate::config::config_dir().join("quick-tiles.txt")
}

/// The tiles you chose, in order.
pub fn chosen() -> Vec<Tile> {
    let Ok(text) = std::fs::read_to_string(file()) else { return DEFAULT.to_vec() };
    parse(&text)
}

fn parse(text: &str) -> Vec<Tile> {
    let mut out: Vec<Tile> = Vec::new();
    for line in text.lines() {
        if let Some(t) = ALL.iter().copied().find(|t| t.id() == line.trim()) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

pub fn save(tiles: &[Tile]) {
    let text: String = tiles.iter().map(|t| format!("{}\n", t.id())).collect();
    crate::config::write_if_changed(&file(), &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_the_place_of_whats_playing_are_read_back() {
        let mut layout = Layout::default();
        assert_eq!(Layout::parse(&layout.text()), layout);
        layout.playing_at = None;
        layout.playing = Size::Wide;
        layout.set(Item::Tile(Tile::Wifi), Size::Large);
        layout.set(Item::Tile(Tile::Mute), Size::Small);
        assert_eq!(Layout::parse(&layout.text()), layout);
        // Where they were is kept too.
        layout.places = vec![(Item::Playing, 2, 0), (Item::Tile(Tile::Wifi), 0, 3)];
        assert_eq!(Layout::parse(&layout.text()), layout);
        // A size the control can't be, or nonsense, is left out.
        assert_eq!(Layout::parse("wifi full\nplaying small\nmute huge\n\n"), Layout::default());
    }

    #[test]
    fn power_mode_is_a_regular_tile_with_a_stable_saved_id() {
        assert!(DEFAULT.contains(&Tile::PowerMode));
        assert_eq!(parse("wifi\npower-mode\nmute\npower-mode\n"), [Tile::Wifi, Tile::PowerMode, Tile::Mute]);
        assert_eq!(parse("wifi\nmute\n"), [Tile::Wifi, Tile::Mute]);
    }

    #[test]
    fn wide_color_support_does_not_make_an_hdr_tile() {
        let active = |flags, mode| reported_hdr(flags, mode).map(|state| state.active);
        assert_eq!(active(0b0100_0011, Some(1)), None);
        assert_eq!(active(0b0001_0001, Some(0)), Some(false));
        assert_eq!(active(0b0001_0011, Some(2)), Some(true));
        assert_eq!(active(0b0111, None), None);
        assert_eq!(active(0b0001, None), Some(false));
        assert_eq!(active(0b0011, None), Some(true));
    }

    #[test]
    fn hdr_preference_survives_a_temporary_sdr_signal() {
        let state = reported_hdr(0b0011_0001, Some(0)).unwrap();
        assert!(!state.active);
        assert_eq!(state.configured, Some(true));
        assert_eq!(state.setter, SET_HDR_STATE);
        assert_eq!(reported_hdr(0b0001, None).unwrap().configured, None);
    }
}

// ---------------------------------------------------------------- HDR

// The pinned windows crate predates the HDR-specific Windows 11 display configuration packets.
const GET_ADVANCED_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);
const SET_HDR_STATE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(16);

#[repr(C)]
#[derive(Default)]
struct AdvancedColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    color_encoding: u32,
    bits_per_channel: u32,
    active_color_mode: u32,
}

struct HdrState {
    active: bool,
    configured: Option<bool>,
    setter: DISPLAYCONFIG_DEVICE_INFO_TYPE,
}

fn reported_hdr(flags: u32, active_color_mode: Option<u32>) -> Option<HdrState> {
    const HDR_SUPPORTED: u32 = 1 << 4;
    const HDR_USER_ENABLED: u32 = 1 << 5;
    const HDR_MODE: u32 = 2;
    const ADVANCED_COLOR_SUPPORTED: u32 = 1;
    const ADVANCED_COLOR_ENABLED: u32 = 1 << 1;
    const WIDE_COLOR_ENFORCED: u32 = 1 << 2;
    match active_color_mode {
        Some(mode) => (flags & HDR_SUPPORTED != 0).then_some(HdrState {
            active: mode == HDR_MODE,
            configured: Some(flags & HDR_USER_ENABLED != 0),
            setter: SET_HDR_STATE,
        }),
        None => (flags & (ADVANCED_COLOR_SUPPORTED | WIDE_COLOR_ENFORCED) == ADVANCED_COLOR_SUPPORTED)
            .then_some(HdrState {
                active: flags & ADVANCED_COLOR_ENABLED != 0,
                configured: None,
                setter: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
            }),
    }
}

/// Every screen that's on, as (adapter, target), from Windows' display setup.
fn targets() -> Vec<(LUID, u32)> {
    // Displays can change between the size query and the actual enumeration.
    for _ in 0..3 {
        let (mut np, mut nm) = (0u32, 0u32);
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) }.is_err()
            || np == 0 || nm == 0 {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let status = unsafe { QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(),
            &mut nm, modes.as_mut_ptr(), None) };
        if status == ERROR_INSUFFICIENT_BUFFER { continue; }
        if status.is_err() { return Vec::new(); }
        paths.truncate(np as usize);
        return paths.iter().filter(|p| p.targetInfo.targetAvailable.as_bool()).map(|p| (p.targetInfo.adapterId, p.targetInfo.id)).collect();
    }
    Vec::new()
}

/// The current HDR state and the matching setter, if this screen supports HDR.
fn hdr_of(adapter: LUID, id: u32) -> Option<HdrState> {
    unsafe {
        let mut info2 = AdvancedColorInfo2 {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: GET_ADVANCED_COLOR_INFO_2,
                size: std::mem::size_of::<AdvancedColorInfo2>() as u32,
                adapterId: adapter,
                id,
            },
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo(&mut info2.header) == 0 {
            return reported_hdr(info2.flags, Some(info2.active_color_mode));
        }

        let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info.header.adapterId = adapter;
        info.header.id = id;
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        reported_hdr(info.Anonymous.value, None)
    }
}

/// None if no screen can do HDR; otherwise whether it's on (on any screen that can).
pub fn hdr() -> Option<bool> {
    let mut states = targets().into_iter().filter_map(|(a, i)| hdr_of(a, i).map(|state| state.active));
    let first = states.next()?;
    Some(first || states.any(|on| on))
}

/// Turns HDR on or off on every screen that can do it.
pub fn set_hdr(on: bool) {
    for (adapter, id) in targets() {
        let Some(state) = hdr_of(adapter, id) else { continue };
        // Battery policy can suspend the signal while the user's HDR setting stays on.
        if state.configured == Some(on) {
            continue;
        }
        // The HDR-specific and legacy setters have the same header and one-bit payload.
        let mut set = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
        set.header.r#type = state.setter;
        set.header.size = std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32;
        set.header.adapterId = adapter;
        set.header.id = id;
        set.Anonymous.value = on as u32;
        let code = unsafe { DisplayConfigSetDeviceInfo(&set.header) };
        use crate::diagnostics::{self, Operation, Outcome};
        let outcome = if code == 0 { Outcome::Succeeded } else { Outcome::WindowsError(code as u32) };
        diagnostics::record_operation(Operation::Hdr, outcome);
    }
}

// ---------------------------------------------------------------- dark mode

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

/// What [`dark_mode`] last read, and when. It's asked many times for one picture, and with every
/// move of the mouse.
static DARK: std::sync::Mutex<Option<(bool, std::time::Instant)>> = std::sync::Mutex::new(None);
/// It's read again after this long in any case, should Windows not have said that it changed.
const DARK_KEPT: std::time::Duration = std::time::Duration::from_millis(250);

/// Windows said that its colours changed: dark or light is read again.
pub fn colours_changed() {
    *DARK.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn kept_for(kept: Option<(bool, std::time::Instant)>, now: std::time::Instant) -> Option<bool> {
    kept.filter(|k| now.saturating_duration_since(k.1) < DARK_KEPT).map(|k| k.0)
}

/// Apps are dark.
pub fn dark_mode() -> bool {
    let now = std::time::Instant::now();
    let mut kept = DARK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dark) = kept_for(*kept, now) {
        return dark;
    }
    let dark = read_dark_mode();
    *kept = Some((dark, now));
    dark
}

fn read_dark_mode() -> bool {
    unsafe {
        let mut v = 1u32;
        let mut size = 4u32;
        let ok = RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut size));
        ok.is_ok() && v == 0
    }
}

/// Switches apps and Windows itself to dark (or light), as Settings > Colours does.
pub fn set_dark_mode(dark: bool) {
    unsafe {
        let v = (!dark) as u32;
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, name, REG_DWORD.0, Some(&v as *const _ as *const _), 4);
        }
    }
    crate::request_theme_refresh();
    // Tell every window the colours changed: away from the UI, since each window may take a
    // while to answer (the panel shows the new state straight away meanwhile).
    std::thread::spawn(|| unsafe {
        colours_changed();
        let topic = w!("ImmersiveColorSet");
        let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(topic.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None);
    });
}

#[test]
fn dark_mode_is_kept_only_for_a_moment() {
    let now = std::time::Instant::now();
    assert_eq!(kept_for(None, now), None);
    assert_eq!(kept_for(Some((true, now)), now + DARK_KEPT / 2), Some(true));
    assert_eq!(kept_for(Some((true, now)), now + DARK_KEPT), None);
}
