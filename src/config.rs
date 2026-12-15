//! User settings, stored as JSON in %APPDATA%\HarborDock\config.json.
//! The file is watched while the dock runs: saving it applies changes instantly.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Edge { #[default] Bottom, Left, Right }

impl Edge {
    pub fn side(self) -> bool { self != Self::Bottom }
    pub fn key(self) -> &'static str {
        match self { Self::Bottom => "bottom", Self::Left => "left", Self::Right => "right" }
    }
}
use std::io;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Icon size at rest, in pixels (at 100% display scaling).
    pub icon_size: f32,
    /// How big the icon under the mouse grows (1.0 = no magnification).
    pub magnification: f32,
    /// How many neighbouring icons are affected by magnification.
    pub magnify_range: f32,
    /// Space between icons.
    pub spacing: f32,
    /// Space between the apps, widgets, and clock and tray pills, at 100% scaling.
    pub pill_spacing: f32,
    /// Space between icons and the edge of the dock background.
    pub padding: f32,
    /// Roundness of the dock background corners.
    pub corner_radius: f32,
    /// Gap between the dock and the bottom of the screen (or taskbar).
    pub bottom_margin: f32,
    pub dock_edge: Edge,
    pub reserve_space: bool,
    pub hover_glide: bool,
    /// Blur whatever is behind the dock (frosted glass look).
    pub background_blur: bool,
    /// Draw the blur with Not Another Dock's own copy of the screen instead of Windows' blur, which
    /// can flicker to see-through on some graphics cards. Hides the dock from screenshots.
    pub steady_blur: bool,
    /// With steady blur or liquid glass: copy the screen just above the dock instead of behind
    /// it, so the dock needn't hide and shows in screenshots and recordings.
    pub show_in_recordings: bool,
    /// Dock background colour as #RRGGBBAA (AA = opacity, 00 to FF).
    pub background_color: String,
    /// Thin outline around the dock, #RRGGBBAA.
    pub border_color: String,
    /// Colour of the "app is running" dot, #RRGGBBAA.
    pub indicator_color: String,
    /// How running apps are marked: "dot" (default), "line" (a short bar) or "none".
    pub indicator_style: String,
    /// Show the app name above the icon under the mouse.
    pub show_labels: bool,
    pub show_widget_labels: bool,
    pub show_status_labels: bool,
    pub app_label_delay_ms: u32,
    pub widget_label_delay_ms: u32,
    /// How long the dock's own icon animations take, in milliseconds (lower = snappier).
    pub animation_ms: u32,
    /// Speed of every animation, in % (200 = twice as fast). Scales the ones below too.
    pub anim_speed: f32,
    /// Speed of pop-ups (Quick Settings, calendar, menus) opening and closing, in %.
    pub popup_speed: f32,
    /// Speed of the magic-lamp minimize, in %.
    pub lamp_speed: f32,
    /// Speed of window previews, in %.
    pub preview_speed: f32,
    /// Short fades instead of big moves: pop-ups fade in place, no magic lamp, no bouncing.
    pub reduce_motion: bool,
    /// Bounce the icon when an app is launching.
    pub bounce_on_launch: bool,
    /// Also show open apps that are not pinned (after a divider).
    pub show_running_apps: bool,
    /// Hide the dock while a full-screen app (game, video) is in front.
    pub hide_in_fullscreen: bool,
    /// Slide the dock off-screen when the mouse isn't on it; push the mouse to the
    /// bottom edge of the screen to bring it back.
    pub auto_hide: bool,
    pub search_shortcut: String,
    pub search_limit: u32,
    pub search_calculator: bool,
    pub search_units: bool,
    pub search_custom: bool,
    pub addon_name: String,
    pub addon_keyword: String,
    pub addon_url: String,
    pub search_apps: bool,
    pub search_app_icons: bool,
    pub search_whole_dock: bool,
    pub search_floating: bool,
    pub search_settings: bool,
    pub search_files: bool,
    pub search_contents: bool,
    pub search_work: bool,
    #[serde(default)]
    pub search_sync_folder: String,
    /// How long the dock waits after the mouse leaves before hiding, in milliseconds.
    pub auto_hide_delay_ms: u32,
    /// With auto_hide on: only hide when a window is in the dock's way (overlaps it).
    /// When nothing covers the dock, it stays visible.
    pub smart_hide: bool,
    /// Give every app icon the same outline: "squircle", "rounded", "square", "circle",
    /// "hexagon", "teardrop", "leaf" or "original".
    pub icon_shape: String,
    /// How icon tiles are drawn: "flat", "glass", "glass-color", "soft", "clay", "mono",
    /// "material" or "freeform".
    pub icon_style: String,
    /// Whose colour the "mono" and "material" icons take: "auto" (plain for mono, the Windows
    /// accent for Material You), "plain", "accent" or "app" (each app's own colour).
    pub icon_tint: String,
    /// Hide the Windows taskbar completely while Not Another Dock runs (it comes back when you quit).
    pub hide_taskbar: bool,
    /// Rest the mouse on an open app to see a live preview of each of its windows.
    pub window_previews: bool,
    pub memory_only_previews: bool,
    /// "End task" in an open app's right-click menu: ends the app straight away, as the taskbar's does.
    pub end_task: bool,
    /// Magic-lamp effect: minimizing windows funnel into their dock icon and pour back out on restore.
    pub magic_lamp: bool,
    /// How the magic lamp looks: "scale" (the window shrinks straight into its icon) or "genie"
    /// (it bends into a funnel and pours in).
    pub lamp_style: String,
    /// OLED care: the dock drifts a few pixels now and then and dims while you're away, so its
    /// still picture doesn't burn into an OLED screen.
    pub oled_care: bool,
    /// Download new versions in the background and switch to them when the PC is idle.
    pub auto_update: bool,
    /// Clock, date, tray icons and network/sound/battery at the dock's right end.
    pub status_area: bool,
    /// Show seconds in the clock.
    pub clock_seconds: bool,
    pub native_tray_menus: bool,
    /// What's playing (any music or video app) on its own glass left of the apps, with the album
    /// art and play/pause, next and previous buttons.
    pub now_playing: bool,
    pub now_playing_art: bool,
    pub now_playing_controls: bool,
    /// A thin bar under the song showing how far through it is.
    pub now_playing_bar: bool,
    pub now_playing_volume: bool,
    /// Keep showing it while paused (off: only while something plays).
    pub now_playing_paused: bool,
    /// The playing app's logo on the corner of the album art.
    pub now_playing_app_icon: bool,
    /// Where the widgets sit: "left:music", "right:weather"… (left or right of the apps).
    pub widget_order: Vec<String>,
    /// Detail level or item count selected by dragging a widget edge.
    pub widget_forms: std::collections::HashMap<String, u8>,
    /// Independent of bottom widths. Both vertical edges share a detail level.
    #[serde(default)]
    pub side_widget_forms: std::collections::HashMap<String, u8>,
    /// Widths the widgets were sized to (100%-scale pixels); a widget not listed fits its content.
    pub widget_widths: std::collections::HashMap<String, f32>,
    /// Weather widget: on, the city, and °F instead of °C.
    pub weather: bool,
    pub weather_city: String,
    pub weather_fahrenheit: bool,
    /// Resources widget: on, and what it shows.
    pub resources: bool,
    pub resources_cpu: bool,
    pub resources_memory: bool,
    pub resources_gpu: bool,
    pub resources_network: bool,
    /// Stocks widget: on, and the symbols it follows ("AAPL, MSFT").
    pub stocks: bool,
    pub stocks_symbols: String,
    /// BatteryHub widget (wireless devices' batteries) and Steam downloads widget.
    pub battery_hub: bool,
    /// The BatteryHub widget also shows devices you hid in BatteryHub (say, to keep them out of
    /// its taskbar widget).
    pub battery_hub_hidden: bool,
    pub steam_downloads: bool,
    /// The downloads widget also shows browser downloads (from the Downloads folder).
    pub downloads_browsers: bool,
    /// Quota widgets for Codex CLI and Claude Code (off until enabled).
    pub codex_usage: bool,
    pub claude_usage: bool,
    /// How long the mouse rests on the clock or a tray icon before its label shows, in ms.
    pub tip_delay_ms: u32,
    /// Icons drawn for "light" or "dark", or "auto" (whatever Windows uses).
    pub icon_theme: String,
    /// What Quick Settings shows: brightness sliders (for every display, or only the one it
    /// opens on), the volume and microphone sliders, the buttons for choosing the speakers and
    /// microphone, and the battery.
    pub qs_brightness: bool,
    pub qs_brightness_all: bool,
    pub qs_volume: bool,
    pub qs_mic: bool,
    pub qs_devices: bool,
    pub qs_battery: bool,
    /// Window titles over the previews: size in points, and bold.
    pub preview_title_size: f32,
    pub preview_title_bold: bool,
    /// Liquid glass: blur (px), colour boost (1 = as is), how far its edges bend (px), rim
    /// brightness and darkness (both 0-100 %).
    pub liquid_blur: f32,
    pub liquid_vivid: f32,
    pub liquid_bend: f32,
    pub liquid_rim: f32,
    pub liquid_dark: f32,
    /// Which display(s) get a dock: "main", "all", or a display number ("1" = leftmost).
    pub display: String,
    /// With docks on several displays: each dock only shows apps whose windows are on its display.
    pub only_this_display_apps: bool,
    /// Drag a file, shortcut or app from Explorer, the desktop or Start onto the dock to pin it.
    pub drag_to_pin: bool,
    /// A Recycle Bin at the end of the dock: click to open it, drop files on it to recycle them.
    pub recycle_bin: bool,
    /// Your pinned apps, in order.
    pub pinned: Vec<PinnedApp>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PinnedApp {
    pub name: String,
    /// A program (.exe), a shortcut (.lnk), or a Store app as "shell:AppsFolder\<AppID>".
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub args: String,
    /// The launchers inside a dock folder, in display order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folder: Vec<PinnedApp>,
}

#[cfg(test)]
#[test]
fn dock_folder_pins_round_trip_alongside_legacy_pins() {
    let pins = serde_json::json!([
        {"name": "Explorer", "path": "explorer.exe"},
        {"name": "Work", "path": "dock:folder:1", "folder": [
            {"name": "Editor", "path": "editor.exe", "args": "--new-window"},
            {"name": "Terminal", "path": "terminal.exe"}
        ]}
    ]);
    let decoded: Vec<PinnedApp> = serde_json::from_value(pins.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), pins);
}

#[cfg(test)]
#[test]
fn an_existing_single_icon_folder_loads_as_a_regular_pin() {
    let config: Config = serde_json::from_value(serde_json::json!({"pinned": [
        {"name": "Explorer", "path": "explorer.exe"},
        {"name": "Work", "path": "dock:folder:1", "folder": [
            {"name": "Editor", "path": "editor.exe", "args": "--new-window"}
        ]}
    ]})).unwrap();
    let config = config.sanitized();
    assert_eq!(config.pinned[0].path, "explorer.exe");
    assert_eq!(config.pinned[1].name, "Editor");
    assert_eq!(config.pinned[1].path, "editor.exe");
    assert_eq!(config.pinned[1].args, "--new-window");
    assert!(config.pinned[1].folder.is_empty());
}

#[cfg(test)]
#[test]
fn pill_spacing_preserves_the_default_for_existing_configurations() {
    let legacy: Config = serde_json::from_str(r#"{"spacing":18.0}"#).unwrap();
    assert_eq!(legacy.spacing, 18.0);
    assert_eq!(legacy.pill_spacing, 10.0);

    let updated: Config = serde_json::from_str(r#"{"spacing":18.0,"pill_spacing":24.0}"#).unwrap();
    assert_eq!(updated.spacing, 18.0);
    assert_eq!(serde_json::to_value(updated).unwrap()["pill_spacing"], 24.0);
}

impl Default for Config {
    fn default() -> Self {
        Config {
            icon_size: 52.0,
            magnification: 1.75,
            magnify_range: 2.5,
            spacing: 8.0,
            pill_spacing: 10.0,
            padding: 9.0,
            corner_radius: 20.0,
            dock_edge: Edge::Bottom,
            reserve_space: false,
            hover_glide: true,
            bottom_margin: 8.0,
            background_blur: true,
            steady_blur: true,
            show_in_recordings: false,
            background_color: "#1C1C1E66".into(),
            border_color: "#FFFFFF00".into(),
            indicator_color: "#FFFFFFE0".into(),
            indicator_style: "dot".into(),
            show_labels: true,
            show_widget_labels: true,
            show_status_labels: true,
            app_label_delay_ms: 0,
            widget_label_delay_ms: 500,
            animation_ms: 140,
            anim_speed: 100.0,
            popup_speed: 100.0,
            lamp_speed: 100.0,
            preview_speed: 100.0,
            reduce_motion: false,
            bounce_on_launch: true,
            show_running_apps: true,
            hide_in_fullscreen: true,
            auto_hide: false,
            search_shortcut: "off".into(),
            search_limit: 6,
            search_calculator: true,
            search_units: true,
            search_custom: true,
            addon_name: String::new(),
            addon_keyword: String::new(),
            addon_url: String::new(),
            search_apps: true,
            search_app_icons: true,
            search_whole_dock: false,
            search_floating: false,
            search_settings: true,
            search_files: true,
            search_contents: true,
            search_work: false,
            search_sync_folder: String::new(),
            auto_hide_delay_ms: 400,
            smart_hide: true,
            icon_shape: "squircle".into(),
            icon_style: "flat".into(),
            icon_tint: "auto".into(),
            hide_taskbar: false,
            window_previews: true,
            memory_only_previews: false,
            end_task: true,
            magic_lamp: true,
            lamp_style: "scale".into(),
            oled_care: false,
            auto_update: true,
            status_area: true,
            clock_seconds: false,
            native_tray_menus: false,
            now_playing: true,
            now_playing_art: true,
            now_playing_controls: true,
            now_playing_bar: true,
            now_playing_volume: true,
            now_playing_paused: true,
            now_playing_app_icon: true,
            widget_order: vec!["left:music".into()],
            widget_forms: Default::default(),
            side_widget_forms: Default::default(),
            widget_widths: Default::default(),
            weather: false,
            weather_city: String::new(),
            weather_fahrenheit: false,
            resources: false,
            resources_cpu: true,
            resources_memory: true,
            resources_gpu: false,
            resources_network: false,
            stocks: false,
            stocks_symbols: "AAPL, MSFT".into(),
            battery_hub: false,
            battery_hub_hidden: true,
            steam_downloads: false,
            downloads_browsers: true,
            codex_usage: false,
            claude_usage: false,
            tip_delay_ms: 500,
            icon_theme: "auto".into(),
            qs_brightness: true,
            qs_brightness_all: true,
            qs_volume: true,
            qs_mic: true,
            qs_devices: true,
            qs_battery: true,
            preview_title_size: 14.0,
            preview_title_bold: true,
            liquid_blur: 1.6,
            liquid_vivid: 1.45,
            liquid_bend: 12.0,
            liquid_rim: 43.0,
            liquid_dark: 12.0,
            display: "main".into(),
            only_this_display_apps: false,
            drag_to_pin: true,
            recycle_bin: false,
            pinned: Vec::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    if cfg!(feature = "store") {
        return std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".")).join("HarborDock.Store");
    }
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    Path::new(&base).join("HarborDock")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_defaults_keep_start_and_bound_result_counts() {
        let mut c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.search_shortcut, "off");
        assert_eq!(c.search_limit, 6);
        c.search_limit = 0;
        assert_eq!(c.clone().sanitized().search_limit, 1);
        c.search_limit = u32::MAX;
        assert_eq!(c.sanitized().search_limit, 15);
    }

    #[test]
    fn save_to_reports_a_blocked_settings_directory() {
        let occupied = std::env::temp_dir().join(format!("harbor-config-failure-{}.fixture", std::process::id()));
        std::fs::write(&occupied, b"file").unwrap();
        let path = occupied.join("config.json");
        let result = Config::default().save_to(&path, true);
        std::fs::remove_file(occupied).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn replacement_failure_keeps_the_last_valid_configuration() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("harbor-config-replace-{}", std::process::id()));
        let path = dir.join("config.json");
        let first = Config { icon_size: 64.0, ..Config::default() };
        let second = Config { icon_size: 68.0, ..Config::default() };
        let third = Config { icon_size: 78.0, ..Config::default() };
        let original = first.save_to(&path, true).unwrap();
        let last = second.save_to(&path, true).unwrap();
        let backup = path.with_extension("json.bak");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);
        let open = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert!(third.save_to(&path, true).is_err());
        drop(open);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), last);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(backup).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_slider_drag_backs_up_the_settings_from_before_the_drag() {
        let dir = std::env::temp_dir().join(format!("harbor-config-drag-{}", std::process::id()));
        let path = dir.join("config.json");
        let backup = path.with_extension("json.bak");
        let before = Config { icon_size: 64.0, ..Config::default() }.save_to(&path, true).unwrap();
        // Quick saves while dragging, then the save on release.
        Config { icon_size: 70.0, ..Config::default() }.save_to(&path, false).unwrap();
        Config { icon_size: 76.0, ..Config::default() }.save_to(&path, false).unwrap();
        let after = Config { icon_size: 80.0, ..Config::default() }.save_with(&path, true, Some(&before)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), before);
        // Let go where the last quick save was: still backed up from before the drag.
        Config { icon_size: 90.0, ..Config::default() }.save_to(&path, false).unwrap();
        let again = Config { icon_size: 90.0, ..Config::default() }.save_with(&path, true, Some(&after)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), again);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), after);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(backup).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn the_dock_never_saves_over_a_file_with_a_typo() {
        let good = serde_json::to_string_pretty(&Config::default()).unwrap();
        assert_eq!(may_save(None, ""), SaveCheck::Ok);
        assert_eq!(may_save(Some(&good), &good), SaveCheck::Ok);
        assert_eq!(may_save(Some(&good), "older text"), SaveCheck::ChangedElsewhere);
        // Hand-edited with a mistake: the dock keeps its hands off it.
        assert_eq!(may_save(Some("{ \"icon_size\": 48,, }"), "{ \"icon_size\": 48,, }"), SaveCheck::Broken);
    }

    #[test]
    fn drag_to_pin_is_on_and_the_recycle_bin_off_unless_chosen() {
        let d = Config::default();
        assert!(d.drag_to_pin);
        assert!(!d.recycle_bin);
        let cfg: Config = serde_json::from_str("{\"drag_to_pin\": false, \"recycle_bin\": true}").unwrap();
        assert!(!cfg.drag_to_pin);
        assert!(cfg.recycle_bin);
    }

    #[test]
    fn batteryhub_shows_devices_hidden_there_unless_turned_off() {
        assert!(Config::default().battery_hub_hidden);
        let cfg: Config = serde_json::from_str("{\"battery_hub_hidden\": false}").unwrap();
        assert!(!cfg.battery_hub_hidden);
    }

    #[test]
    fn choosing_a_tiled_style_replaces_a_legacy_original_shape() {
        let mut cfg = Config { icon_shape: "original".into(), ..Config::default() };
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Freeform);
        cfg.select_icon_style("mono");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Mono);
        assert_eq!(cfg.icon_shape, "squircle");
    }

    #[test]
    fn reserved_space_survives_switching_modes() {
        let mut c = Config { auto_hide:true,reserve_space:true,..Default::default() }.sanitized();
        assert!(c.reserve_space && !c.auto_hide);
        for _ in 0..3 {
            c.set_auto_hide(true);
            assert!(c.auto_hide && !c.reserve_space);
            c.set_reserved(true);
            assert!(!c.auto_hide && c.reserve_space);
        }
    }

    #[test]
    fn freeform_preserves_the_last_tiled_shape() {
        let mut cfg = Config { icon_shape: "circle".into(), ..Config::default() };
        cfg.select_icon_style("freeform");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Freeform);
        cfg.select_icon_style("glass");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Glass);
        assert_eq!(cfg.icon_shape, "circle");
    }
}

impl Config {
    pub const MAX_PILL_SPACING: f32 = 40.0;

    pub fn effective_icon_style(&self) -> crate::gfx::IconStyle {
        use crate::gfx::{IconShape, IconStyle};
        if IconShape::from_setting(&self.icon_shape) == IconShape::Original {
            IconStyle::Freeform
        } else {
            IconStyle::from_setting(&self.icon_style)
        }
    }

    pub fn select_icon_style(&mut self, style: &str) {
        use crate::gfx::{IconShape, IconStyle};
        if IconShape::from_setting(&self.icon_shape) == IconShape::Original
            && IconStyle::from_setting(style) != IconStyle::Freeform
        {
            self.icon_shape = IconShape::Squircle.setting().into();
        }
        self.icon_style = style.into();
    }

    /// Loads the config, creating a default one (seeded from the taskbar's pins) on first run.
    /// Returns the config and the raw text it was loaded from.
    pub fn load() -> (Config, String) {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            // Some editors put an invisible byte-order mark at the start; JSON readers reject it.
            Ok(text) => match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(cfg) => (cfg.sanitized(), text),
                // A typo in the file must not kill the dock: keep defaults but don't overwrite the file.
                // Damaged (say, by a power cut): the copy from the save before, else defaults.
                Err(_) => match backup() {
                    Some(cfg) => (cfg.sanitized(), text),
                    None => (Config { pinned: default_pins(), ..Config::default() }.sanitized(), text),
                },
            },
            Err(error) => {
                let cfg = backup().map(Config::sanitized).unwrap_or_else(|| Config { pinned: default_pins(), ..Config::default() }.sanitized());
                let text = if error.kind() == io::ErrorKind::NotFound {
                    cfg.save_checked("", true, None).ok().inspect(|_| write_help_file()).unwrap_or_default()
                } else {
                    String::new()
                };
                (cfg, text)
            }
        }
    }

    pub fn save_checked(&self, revision: &str, durable: bool, committed: Option<&str>) -> io::Result<String> {
        self.checked_at(&config_path(), revision, durable, committed)
    }

    fn checked_at(&self, path: &Path, revision: &str, durable: bool, committed: Option<&str>) -> io::Result<String> {
        static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = WRITE.lock().map_err(|_| io::Error::other("Settings writer unavailable"))?;
        let disk = match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound && revision.is_empty() => None,
            Err(e) => return Err(e),
        };
        match may_save(disk.as_deref(), revision) {
            SaveCheck::ChangedElsewhere => Err(io::Error::other("Settings changed elsewhere. Reloaded the file. Please repeat your change.")),
            SaveCheck::Broken => Err(io::Error::other("Fix config.json before saving. The file has been preserved.")),
            SaveCheck::Ok => self.save_with(path, durable, committed),
        }
    }

    #[cfg(test)]
    fn save_to(&self, path: &Path, durable: bool) -> io::Result<String> {
        self.save_with(path, durable, None)
    }

    fn save_with(&self, path: &Path, durable: bool, committed: Option<&str>) -> io::Result<String> {
        let result: io::Result<String> = (|| {
            if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            let text = serde_json::to_string_pretty(self)?;
            if durable {
                write_safely(path, &text, committed)?;
            } else {
                write_atomic(path, &text, false)?;
            }
            Ok(text)
        })();
        if let Err(error) = &result {
            use crate::diagnostics::{self, Operation, Outcome};
            let outcome = error.raw_os_error().map_or(Outcome::Failed, |code| Outcome::WindowsError(code as u32));
            diagnostics::record_operation(Operation::Settings, outcome);
        }
        result
    }

    pub fn set_auto_hide(&mut self, on: bool) {
        self.auto_hide = on;
        if on { self.reserve_space = false; }
    }

    pub fn set_reserved(&mut self, on: bool) {
        self.reserve_space = on;
        if on { self.auto_hide = false; }
    }

    fn sanitized(mut self) -> Config {
        // Earlier menus allowed both flags and silently ignored the reservation.
        self.set_reserved(self.reserve_space);
        // Older builds could leave a single launcher wrapped in a dock folder.
        for pin in &mut self.pinned {
            while let [member] = pin.folder.as_mut_slice() {
                *pin = std::mem::take(member);
            }
        }
        self.icon_size = self.icon_size.clamp(16.0, 256.0);
        self.preview_title_size = self.preview_title_size.clamp(9.0, 20.0);
        self.liquid_blur = self.liquid_blur.clamp(0.0, 12.0);
        self.liquid_vivid = self.liquid_vivid.clamp(0.5, 2.5);
        self.liquid_bend = self.liquid_bend.clamp(0.0, 40.0);
        self.liquid_rim = self.liquid_rim.clamp(0.0, 100.0);
        self.liquid_dark = self.liquid_dark.clamp(0.0, 80.0);
        self.magnification = self.magnification.clamp(1.0, 4.0);
        self.magnify_range = self.magnify_range.clamp(0.5, 10.0);
        self.spacing = self.spacing.clamp(0.0, 100.0);
        self.pill_spacing = self.pill_spacing.clamp(0.0, Config::MAX_PILL_SPACING);
        self.padding = self.padding.clamp(0.0, 100.0);
        self.corner_radius = self.corner_radius.max(0.0);
        self.bottom_margin = self.bottom_margin.clamp(0.0, 500.0);
        self.animation_ms = self.animation_ms.clamp(0, 2000);
        self.search_limit = self.search_limit.clamp(1, 15);
        self.auto_hide_delay_ms = self.auto_hide_delay_ms.clamp(0, 10_000);
        for speed in [&mut self.anim_speed, &mut self.popup_speed, &mut self.lamp_speed, &mut self.preview_speed] {
            *speed = if speed.is_finite() { speed.clamp(25.0, 400.0) } else { 100.0 };
        }
        self.app_label_delay_ms=self.app_label_delay_ms.min(3000);
        self.widget_label_delay_ms=self.widget_label_delay_ms.min(3000);
        self.tip_delay_ms = self.tip_delay_ms.min(3000);
        crate::motion::apply(&self);
        crate::settings::set_icon_theme(&self.icon_theme);
        self
    }

    /// How long the dock's icon animations take, with the overall speed (0 = none).
    pub fn dock_ms(&self) -> u32 {
        crate::motion::scaled(self.animation_ms as f32, self.anim_speed, 100.0).round() as u32
    }

    /// Whether app icons bounce on launch.
    pub fn bounces(&self) -> bool {
        self.bounce_on_launch && !self.reduce_motion
    }

    /// The magic-lamp minimize (off with Reduce motion: windows just shrink into their icon).
    pub fn lamp(&self) -> bool {
        self.magic_lamp && !self.reduce_motion
    }
}

/// Whether the dock may save its change over the settings file as it is on disk (`on_disk`;
/// None: no file), given the text the dock last read (`loaded`).
#[derive(Debug, PartialEq)]
pub enum SaveCheck {
    Ok,
    /// Settings (or another dock) saved since: the change was worked out from an older copy.
    ChangedElsewhere,
    /// The file has a mistake in it (edited by hand): saving would throw the person's edits away.
    Broken,
}

pub fn may_save(on_disk: Option<&str>, loaded: &str) -> SaveCheck {
    match on_disk {
        None => SaveCheck::Ok,
        Some(text) if serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')).is_err() => SaveCheck::Broken,
        Some(text) if text != loaded => SaveCheck::ChangedElsewhere,
        Some(_) => SaveCheck::Ok,
    }
}

/// Writes the settings so a power cut can't lose or damage them: to a new file, forced onto
/// the disk, then swapped in. The copy it replaces (or `committed`, the last real save before
/// some quick ones) is kept as config.json.bak.
fn write_safely(path: &Path, text: &str, committed: Option<&str>) -> io::Result<()> {
    let on_disk = std::fs::read_to_string(path).ok();
    // Only a file that reads back as settings becomes the backup.
    if let Some(previous) = committed.or(on_disk.as_deref()) {
        if previous != text && serde_json::from_str::<Config>(previous.trim_start_matches('\u{feff}')).is_ok() {
            write_atomic(&path.with_extension("json.bak"), previous, true)?;
        }
    }
    if on_disk.as_deref() == Some(text) {
        // Already saved (a quick save may not have reached the disk yet: make sure it has).
        return std::fs::OpenOptions::new().write(true).open(path)?.sync_all();
    }
    write_atomic(path, text, true)
}

/// Writes `text` to a new file of its own (never one someone else made), then swaps it in.
/// `durable`: wait until it is on the disk first.
pub fn write_atomic(path: &Path, text: &str, durable: bool) -> io::Result<()> {
    use std::io::Write;
    let mut staging = path.as_os_str().to_os_string();
    static NEXT_FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    staging.push(format!(".{}.{sequence}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&staging)?;
    let written = (|| {
        file.write_all(text.as_bytes())?;
        if durable { file.sync_all() } else { Ok(()) }
    })();
    drop(file);
    let result = written.and_then(|()| std::fs::rename(&staging, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&staging);
    }
    result
}

pub fn report_save_error(owner: windows::Win32::Foundation::HWND, error: &io::Error) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    use windows::core::{HSTRING, w};
    let message = HSTRING::from(format!("Not Another Dock couldn't save the settings.\n\n{}\n{error}", config_path().display()));
    unsafe {
        MessageBoxW(owner, &message, w!("Not Another Dock"), MB_ICONERROR);
    }
}

fn backup() -> Option<Config> {
    let text = std::fs::read_to_string(config_path().with_extension("json.bak")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Parses "#RRGGBB" or "#RRGGBBAA" into (r, g, b, a).
pub fn parse_color(s: &str, fallback: (u8, u8, u8, u8)) -> (u8, u8, u8, u8) {
    let h = s.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => (|| Some((byte(0)?, byte(2)?, byte(4)?, 255)))().unwrap_or(fallback),
        8 => (|| Some((byte(0)?, byte(2)?, byte(4)?, byte(6)?)))().unwrap_or(fallback),
        _ => fallback,
    }
}

/// How the dock's glass looks, worked out from `background_color`, which is a colour or one of
/// the words "system" (dark or light glass, following Windows' theme) and "liquid".
pub struct Glass {
    pub tint: (u8, u8, u8, u8),
    pub border: (u8, u8, u8, u8),
    pub blur: bool,
    /// Liquid glass: nearly clear, with a bright rim and a shine across the top.
    pub liquid: bool,
    /// Acrylic: a strong blur with a grey tint and a fine grain, like Windows' menus.
    pub grain: bool,
    /// Mica: a heavily blurred copy of the desktop wallpaper, like Windows' apps.
    pub mica: bool,
    /// A light glass: text and dots on it are drawn dark.
    pub light: bool,
}

pub const DARK_GLASS: (u8, u8, u8, u8) = (28, 28, 30, 102);
pub const LIGHT_GLASS: (u8, u8, u8, u8) = (242, 242, 247, 153);

impl Config {
    pub fn glass(&self) -> Glass {
        let border = parse_color(&self.border_color, (255, 255, 255, 46));
        let (tint, liquid) = match self.background_color.trim().to_lowercase().as_str() {
            "system" => (if crate::tiles::dark_mode() { DARK_GLASS } else { LIGHT_GLASS }, false),
            "liquid" => ((16, 16, 20, (self.liquid_dark * 2.55).round() as u8), true),
            "acrylic" => (if crate::tiles::dark_mode() { (44, 44, 44, 190) } else { (249, 249, 249, 185) }, false),
            "mica" => (if crate::tiles::dark_mode() { (32, 32, 32, 190) } else { (243, 243, 243, 140) }, false),
            c => (parse_color(c, DARK_GLASS), false),
        };
        let (r, g, b, a) = tint;
        let light = a >= 96 && 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 160.0;
        let kind = self.background_color.trim().to_lowercase();
        let (grain, mica) = (kind == "acrylic", kind == "mica");
        Glass { tint, border, blur: (self.background_blur || liquid || grain) && !mica, liquid, grain, mica, light }
    }
}

/// First-run pins: File Explorer, whatever is pinned on the Windows taskbar, and Settings.
fn default_pins() -> Vec<PinnedApp> {
    let mut pins = vec![PinnedApp {
        name: "File Explorer".into(),
        path: r"C:\Windows\explorer.exe".into(),
        ..PinnedApp::default()
    }];
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = Path::new(&appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut links: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
                .collect();
            links.sort();
            for p in links {
                let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case("File Explorer") {
                    continue;
                }
                pins.push(PinnedApp { name, path: p.to_string_lossy().to_string(), ..PinnedApp::default() });
            }
        }
    }
    pins.push(PinnedApp {
        name: "Settings".into(),
        path: r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
        ..PinnedApp::default()
    });
    pins
}

pub fn write_help_file() {
    let help = r##"NOT ANOTHER DOCK - HOW TO CUSTOMIZE
================================

Right-click the dock and choose "Settings..." for the settings window, or edit this file (config.json).
Change a value, save the file, and the dock updates instantly.
If you make a typo the dock keeps working with default settings until you fix it.

SETTINGS
  icon_size          Icon size in pixels. Try 40 (small) to 72 (large).
  magnification      How much icons grow under the mouse. 1.0 = off, 1.75 = default, 2.5 = big.
  magnify_range      How many neighbouring icons grow too. 1.5 = tight, 2.5 = default, 4 = wide wave.
  spacing            Gap between icons.
  pill_spacing       Gap between dock pills in pixels at 100% scaling. 10 = default.
  padding            Gap between icons and the edge of the dock.
  corner_radius      Roundness of the dock corners. 0 = square.
  bottom_margin      Gap between the dock and the bottom of the screen.
  background_blur    true = frosted glass, false = plain colour.
  steady_blur        true = Not Another Dock draws the blur itself (no flicker, hidden from screenshots).
  show_in_recordings true = with steady blur or liquid glass the dock still shows in screenshots
                     and recordings (the glass shows what's just above the dock instead).
  background_color   Colour as #RRGGBBAA. The last two digits are opacity (00 clear, FF solid).
                     Dark glass: #1C1C1E66   Light glass: #F2F2F799   Solid black: #000000FF
                     Or a word: "system" (dark or light glass, following Windows) or "liquid".
                     Liquid glass copies the screen behind the dock live, so it bends what's
                     behind it; while it's on, the dock doesn't show in screenshots/recordings.
                     "acrylic" = strong blur, grey tint and fine grain. "mica" = blurred wallpaper.
                     Both follow Windows' dark or light mode.
  border_color       Separator colour on dark backgrounds (#RRGGBBAA).
  indicator_color    Colour of the mark under running apps, e.g. "#FFFFFFE0" (white),
                     "#0A84FFFF" (blue), "#30D158FF" (green), "#FF9F0AFF" (orange).
  indicator_style    How running apps are marked: "dot" (default), "line" (a short bar)
                     or "none".
  show_labels        Show app names when hovering.
  show_widget_labels Show widget labels.
  show_status_labels Show clock, tray and Quick Settings labels.
  app_label_delay_ms, widget_label_delay_ms
                     Wait before showing an app or widget label (0 to 3000 ms).
  animation_ms       Dock icon animation length. 80 = snappy, 140 = default, 250 = floaty. 0 = none.
  anim_speed         Speed of every animation in %. 100 = default, 200 = twice as fast, 50 = half.
  popup_speed        Speed of Quick Settings, the calendar and menus opening and closing, in %.
  lamp_speed         Speed of the magic-lamp minimize, in %.
  preview_speed      Speed of window previews, in %.
  reduce_motion      true/false: short fades instead of big moves (no growing pop-ups, no magic
                     lamp, no bouncing icons).
  bounce_on_launch   true/false: bounce icons when starting an app.
  show_running_apps  true/false: show open apps that are not pinned.
  hide_in_fullscreen true/false: hide the dock while a game or video is full screen.
  search_shortcut    off (default), win, alt_space, ctrl_space or ctrl_alt_space.
  search_limit       Maximum search results, 1 to 15 (default 6).
  search_whole_dock  Hide the side pills during dock search (default false).
  search_floating    Float search above the desktop and leave the dock intact (default false).
  search_app_icons   Show app and file icons and cached photo previews (default true).
  search_work        Search synced filenames; work, onedrive or sharepoint followed by a query scopes the results.
  search_sync_folder Optional absolute path to an additional local sync folder.
  search_apps, search_settings, search_files, search_contents
                     true/false: include apps, Windows settings, indexed names and document text.
  dock_edge          bottom (default), left or right. Side docks stack apps, compact widgets and the tray.
  reserve_space      Keep maximized windows above a visible dock (default false).
  hover_glide        Slide highlights between controls and apps (default true).
  auto_hide          true/false: slide the dock away when you're not using it. Push the mouse
                     to the bottom edge of the screen to bring it back.
                     (Also in the right-click menu: "Auto-hide dock".)
  auto_hide_delay_ms How long to wait before hiding after the mouse leaves. 400 = default.
  smart_hide         true/false (default true). With auto_hide on, only hide when a window is
                     in the dock's way, e.g. a maximized app. When nothing covers the dock it
                     stays visible. false = always hide when the mouse leaves.
                     (Also in the right-click menu: "Only hide when a window is in the way".)
  icon_shape         Give every app icon the same outline:
                       "squircle"  smooth rounded square (default)
                       "rounded"   classic rounded square
                       "square"    square with slightly soft corners
                       "circle"    round tiles
                       "hexagon"   rounded hexagon
                       "teardrop"  round, with one square-ish corner (bottom right)
                       "leaf"      big round corners top-left and bottom-right
                       "original"  each app's own icon, untouched
  icon_style         How the icon tiles are drawn (they follow Windows' light or dark mode):
                       "flat"      Filled tiles in each app's colour (default)
                       "glass"     Clear, with white logos on see-through tiles
                       "glass-color" Glass, with app colours and shiny edges
                       "clay"      cushion tiles in each app's colour, puffy logos
                       "mono"      every icon as a glyph on a dark or white tile, its detail kept
                                   as lighter and fainter ink
                       "material"  Material You: flat two-tone glyphs on tiles in tones of the
                                   Windows accent colour (like Android's themed icons)
                       "freeform"  each app's own shape, no tile
  icon_theme         "auto" follows Windows for icons without their own background.
                     "light" or "dark": always that way.
  icon_tint         The colour of "mono" and "material" icons (they follow light or dark mode):
                       "auto"      the style's own: plain for mono, Windows accent for material
                       "plain"     no colour: white, black and greys
                       "accent"    tones of the Windows accent colour (like tinted phone icons)
                       "app"       each app in tones of its own colour
                     (Also in Settings, Appearance: "Glyph colour".)
  hide_taskbar       true/false: hide the Windows taskbar while the dock runs. It comes back
                     when you quit the dock or turn this off.
                     (Also in the right-click menu: "Hide Windows taskbar".)
  memory_only_previews  Keep window images in RAM only and clear disk previews (default false).
  window_previews    true/false (default true): rest the mouse on an open app to see a live
                     picture of each of its windows. Click one to switch to it, or its x to
                     close it. (Also in the right-click menu: "Show window previews".)
  end_task           true/false (default true): "End task" in an open app's right-click menu,
                     which ends the app straight away (unsaved work is lost), like the
                     Windows taskbar's.
  magic_lamp         true/false (default true): minimizing a window bends it into a funnel that
                     pours into its dock icon, and restoring pours it back out (like Compiz's
                     magic lamp). Off: windows shrink straight into the icon instead.
                     (Also in the right-click menu: "Magic-lamp minimize effect".)
  lamp_style         How it looks: "scale" (default; the window shrinks straight into its icon)
                     or "genie" (it bends into a funnel and pours in).
  oled_care          true/false (default false): for OLED screens. The dock (with the clock and
                     tray) drifts by a few pixels every couple of minutes, and dims after two
                     minutes without the mouse or keyboard, so nothing stays lit in one place.
  auto_update        true/false (default true): check GitHub for new releases in the background.
                     Automatic installation requires a build with a trusted signing certificate.
  status_area       true/false (default true): the clock and date, tray icons, and network,
                     sound and battery icons at the right end of the dock. Click the clock for
                     notifications and the calendar, the network/sound/battery icons for Quick
                     Settings, and tray icons as on the taskbar. Scroll on them to change volume.
                     (Also in the right-click menu: "Show clock and tray".)
  native_tray_menus  Keep apps' original tray commands and submenus instead of glass menus
                     (default false).
  clock_seconds      true/false (default false): show seconds in the clock.
  now_playing        true/false (default true): what's playing in any music or video app
                     (Spotify, a browser, Apple Music…) on its own glass left of the apps.
                     Click the song to go to the app.
  now_playing_art    true/false (default true): with the album art.
  now_playing_controls  true/false (default true): with previous, play/pause and next buttons.
  now_playing_volume Show the player’s audio session slider when available (default true).
  now_playing_bar    true/false (default true): a thin bar showing how far through the song it is.
  now_playing_paused true/false (default true): keep showing it while paused (false: only
                     while something plays).
  now_playing_app_icon true/false (default true): the playing app's logo on the album art.
  widget_order       Where the widgets sit and in what order, e.g. ["left:music", "right:weather"].
                     left = left of the apps, right = right of them (before the clock).
                     Easier: drag widgets on the dock.
  side_widget_forms  Side dock detail levels: 1 compact, 2 standard, 3 expanded.
  widget_forms       The detail level or number of values selected with a resize grip.
  widget_widths      Widths you sized widgets to, e.g. {"music": 260}. Leave a widget out to fit
                     its content. Easier: drag a widget's outer edge.
  weather            true/false (default false): weather widget. weather_city = your city,
                     weather_fahrenheit = true for °F.
  resources          true/false (default false): CPU and memory widget. resources_cpu,
                     resources_memory, resources_gpu, resources_network choose what it shows.
  stocks             true/false (default false): stocks widget. stocks_symbols = "AAPL, MSFT".
  battery_hub        true/false (default false): BatteryHub widget (your wireless devices'
                     batteries, from the BatteryHub app).
  battery_hub_hidden true/false (default true): also show devices you hid in BatteryHub.
  steam_downloads    true/false (default false): downloads widget (shows while a game
                     downloads or updates, or a browser downloads a file).
  downloads_browsers true/false (default true): browser downloads in it too.
  tip_delay_ms      How long to rest the mouse on the clock or a tray icon before its label
                     shows, in ms. 500 = default, 0 = straight away.
  qs_brightness      true/false: brightness sliders in Quick Settings (for screens that allow it).
  qs_brightness_all  true/false: one brightness slider for every display (false: only the
                     display Quick Settings opens on).
  qs_volume          true/false: the volume slider in Quick Settings.
  qs_mic             true/false: the microphone slider in Quick Settings.
  qs_devices         true/false: buttons by the volume and microphone sliders to choose the
                     speakers or headphones and the microphone.
  qs_battery         true/false: the battery in Quick Settings' bottom bar.
  preview_title_size Size of the window titles over the previews (9 to 20, default 14).
  preview_title_bold true/false (default true): bold window titles over the previews.
  display            Which screen(s) get a dock: "main", "all", or a display number such as "2"
                     (displays are numbered left to right). Easier: right-click the dock and use
                     "Show dock on".
  only_this_display_apps
                     true/false: with a dock on every display, each dock only shows apps whose
                     windows are on that display (pinned apps always show).
  drag_to_pin        true/false (default true): drag a file, shortcut or app from Explorer,
                     the desktop or Start onto the dock to pin it where you let go.
  recycle_bin        true/false (default false): a Recycle Bin at the end of the dock. Click it
                     to open it, right-click to empty it, drop files on it to recycle them.

PINNED APPS
  Easiest: right-click any open app on the dock and choose "Keep in dock", or drag a
  file, shortcut or app from Explorer, the desktop or Start onto the dock.
  Or edit the "pinned" list. Each entry has a "name" and a "path":
    {"name": "Notepad", "path": "C:\\Windows\\notepad.exe"}
  Note the double backslashes. Paths can be a program (.exe), a shortcut (.lnk),
  or a Store app as shell:AppsFolder\<AppID>.
  Change the order of the entries to change the order on the dock.
"##;
    write_if_changed(&config_dir().join("HOW-TO-CUSTOMIZE.txt"), help);
}

/// Writes a small file only when it doesn't already hold `text` (each dock asks at start).
pub fn write_if_changed(path: &Path, text: &str) {
    if std::fs::read(path).is_ok_and(|old| old == text.as_bytes()) {
        return;
    }
    let _ = write_atomic(path, text, false);
}
impl Config {
    /// Only geometry, rendering resources and structural dock changes need a new scene.
    pub fn needs_rebuild(&self, next:&Self)->bool {
        self.icon_size != next.icon_size
            || self.magnification != next.magnification
            || self.spacing != next.spacing
            || self.pill_spacing != next.pill_spacing
            || self.padding != next.padding
            || self.corner_radius != next.corner_radius
            || self.dock_edge != next.dock_edge
            || self.reserve_space != next.reserve_space
            || self.bottom_margin != next.bottom_margin
            || self.background_blur != next.background_blur
            || self.steady_blur != next.steady_blur
            || self.show_in_recordings != next.show_in_recordings
            || self.background_color != next.background_color
            || self.border_color != next.border_color
            || self.indicator_color != next.indicator_color
            || self.indicator_style != next.indicator_style
            || self.icon_shape != next.icon_shape
            || self.icon_style != next.icon_style
            || self.icon_tint != next.icon_tint
            || self.icon_theme != next.icon_theme
            || self.liquid_blur != next.liquid_blur
            || self.liquid_vivid != next.liquid_vivid
            || self.liquid_bend != next.liquid_bend
            || self.liquid_rim != next.liquid_rim
            || self.liquid_dark != next.liquid_dark
            || self.animation_ms != next.animation_ms
            || self.anim_speed != next.anim_speed
            || self.reduce_motion != next.reduce_motion
            || self.bounce_on_launch != next.bounce_on_launch
            || self.status_area != next.status_area
            || self.auto_hide != next.auto_hide
            || self.hide_taskbar != next.hide_taskbar
    }
    pub fn widgets_differ(&self, next:&Self)->bool {
        self.now_playing != next.now_playing
            || self.now_playing_art != next.now_playing_art
            || self.now_playing_controls != next.now_playing_controls
            || self.now_playing_bar != next.now_playing_bar
            || self.now_playing_volume != next.now_playing_volume
            || self.now_playing_paused != next.now_playing_paused
            || self.now_playing_app_icon != next.now_playing_app_icon
            || self.widget_order != next.widget_order
            || self.side_widget_forms != next.side_widget_forms
            || self.widget_forms != next.widget_forms
            || self.widget_widths != next.widget_widths
            || self.weather != next.weather
            || self.weather_city != next.weather_city
            || self.weather_fahrenheit != next.weather_fahrenheit
            || self.resources != next.resources
            || self.resources_cpu != next.resources_cpu
            || self.resources_memory != next.resources_memory
            || self.resources_gpu != next.resources_gpu
            || self.resources_network != next.resources_network
            || self.stocks != next.stocks
            || self.stocks_symbols != next.stocks_symbols
            || self.battery_hub != next.battery_hub
            || self.battery_hub_hidden != next.battery_hub_hidden
            || self.steam_downloads != next.steam_downloads
            || self.downloads_browsers != next.downloads_browsers
            || self.codex_usage != next.codex_usage
            || self.claude_usage != next.claude_usage
    }
}

#[test]
fn concurrent_or_broken_settings_are_preserved() {
    let path = std::env::temp_dir().join(format!("dock-conflict-{}.json",std::process::id()));
    let cfg = Config::default();
    let old = cfg.checked_at(&path, "", false, None).unwrap();
    for changed in ["{}", "{broken"] {
        std::fs::write(&path, changed).unwrap();
        for durable in [false,true] {
            assert!(cfg.checked_at(&path,&old,durable,Some(&old)).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(),changed);
        }
    }
    std::fs::remove_file(path).unwrap();
}
