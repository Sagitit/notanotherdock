use super::Edge;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct LayoutConfig {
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
    /// Which display(s) get a dock: "main", "all", or a display number ("1" = leftmost).
    pub display: String,
    /// With docks on several displays: each dock only shows apps whose windows are on its display.
    pub only_this_display_apps: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            icon_size: 52.0,
            magnification: 1.75,
            magnify_range: 2.5,
            spacing: 8.0,
            pill_spacing: 10.0,
            padding: 9.0,
            corner_radius: 20.0,
            bottom_margin: 8.0,
            dock_edge: Edge::Bottom,
            reserve_space: false,
            display: "main".into(),
            only_this_display_apps: false,
        }
    }
}

/// What one part of the dock (menus, search, ...) has of its own for Liquid glass, where it
/// differs from the rest: see `material::of`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PartGlass {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blur: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vivid: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dark: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rim: Option<f32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AppearanceConfig {
    /// Blur whatever is behind the dock (frosted glass look).
    pub background_blur: bool,
    /// Draw the blur with Not Another Dock's own copy of the screen instead of Windows' blur, which
    /// can flicker to see-through on some graphics cards. Hides the dock from screenshots.
    pub steady_blur: bool,
    /// Dock background colour as #RRGGBBAA (AA = opacity, 00 to FF).
    pub background_color: String,
    /// Empty preserves the original preset for older configurations.
    pub glass_theme: String,
    /// Thin outline around the dock, #RRGGBBAA.
    pub border_color: String,
    /// Colour of the "app is running" dot, #RRGGBBAA.
    pub indicator_color: String,
    /// How running apps are marked: "dot" (default), "line" (a short bar) or "none".
    pub indicator_style: String,
    /// Give every app icon the same outline: "squircle", "rounded", "square", "circle",
    /// "hexagon", "teardrop", "leaf" or "original".
    pub icon_shape: String,
    /// How icon tiles are drawn: "flat", "glass", "glass-color", "soft", "clay", "raised",
    /// "mono", "material" or "freeform".
    pub icon_style: String,
    /// Whose colour the "mono" and "material" icons take: "auto" (plain for mono, the Windows
    /// accent for Material You), "plain", "accent" or "app" (each app's own colour).
    pub icon_tint: String,
    /// Icons drawn for "light" or "dark", or "auto" (whatever Windows uses).
    pub icon_theme: String,
    /// Liquid glass: blur (px), colour boost (1 = as is), how far its edges bend (px), rim
    /// brightness and darkness (both 0-100 %).
    pub liquid_blur: f32,
    pub liquid_vivid: f32,
    pub liquid_bend: f32,
    pub liquid_rim: f32,
    pub liquid_dark: f32,
    /// Its bent edge is drawn by a shader (`bevel`). Off, Windows alone bends it (`slab`). Not in
    /// Settings: a way back.
    pub liquid_shader: bool,
    /// The light on the glass's edge gathers near the pointer and follows it along the dock.
    pub liquid_follow: bool,
    /// One Liquid glass for every part of the dock. Off: `liquid_parts` counts.
    pub liquid_same: bool,
    /// The parts whose Liquid glass was changed on its own, by `material::Part::key`.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub liquid_parts: std::collections::BTreeMap<String, PartGlass>,
    /// With liquid glass: a slim bar along the top of the screen, with menus, status and the clock.
    pub top_bar: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            background_blur: true,
            steady_blur: true,
            background_color: "#1C1C1E66".into(),
            glass_theme: String::new(),
            border_color: "#FFFFFF00".into(),
            indicator_color: "#FFFFFFE0".into(),
            indicator_style: "dot".into(),
            icon_shape: "squircle".into(),
            icon_style: "flat".into(),
            icon_tint: "auto".into(),
            icon_theme: "auto".into(),
            liquid_blur: 1.6,
            liquid_vivid: 1.45,
            liquid_bend: 24.0,
            liquid_rim: 65.0,
            liquid_dark: 12.0,
            liquid_shader: true,
            liquid_follow: true,
            liquid_same: true,
            liquid_parts: Default::default(),
            top_bar: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct LabelsConfig {
    /// Show the app name above the icon under the mouse.
    pub show_labels: bool,
    pub show_widget_labels: bool,
    pub show_status_labels: bool,
    pub app_label_delay_ms: u32,
    pub widget_label_delay_ms: u32,
    /// How long the mouse rests on the clock or a tray icon before its label shows, in ms.
    pub tip_delay_ms: u32,
}

impl Default for LabelsConfig {
    fn default() -> Self {
        Self {
            show_labels: true,
            show_widget_labels: true,
            show_status_labels: true,
            app_label_delay_ms: 0,
            widget_label_delay_ms: 500,
            tip_delay_ms: 500,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AnimationConfig {
    pub hover_glide: bool,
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
    /// Magic-lamp effect: minimizing windows funnel into their dock icon and pour back out on restore.
    pub magic_lamp: bool,
    /// How the magic lamp looks: "scale" (the window shrinks straight into its icon) or "genie"
    /// (it bends into a funnel and pours in).
    pub lamp_style: String,
}

impl Default for AnimationConfig {
    fn default() -> Self {
        Self {
            hover_glide: true,
            animation_ms: 140,
            anim_speed: 100.0,
            popup_speed: 100.0,
            lamp_speed: 100.0,
            preview_speed: 100.0,
            reduce_motion: false,
            bounce_on_launch: true,
            magic_lamp: true,
            lamp_style: "scale".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BehaviorConfig {
    /// The dock's language ("en", "ar" …); empty: the one Windows shows itself in.
    pub language: String,
    /// With Steady blur or Liquid glass, show the dock in screenshots and
    /// recordings by using the wallpaper instead of live screen capture.
    pub show_in_recordings: bool,
    /// Also show open apps that are not pinned (after a divider).
    pub show_running_apps: bool,
    /// Hide the dock while a full-screen app (game, video) is in front.
    pub hide_in_fullscreen: bool,
    /// Slide the dock off-screen when the mouse isn't on it; push the mouse to the
    /// bottom edge of the screen to bring it back.
    pub auto_hide: bool,
    /// How long the dock waits after the mouse leaves before hiding, in milliseconds.
    pub auto_hide_delay_ms: u32,
    /// With auto_hide on: only hide when a window is in the dock's way (overlaps it).
    /// When nothing covers the dock, it stays visible.
    pub smart_hide: bool,
    /// Hide the Windows taskbar completely while Not Another Dock runs (it comes back when you quit).
    pub hide_taskbar: bool,
    /// OLED care: the dock drifts a few pixels now and then and dims while you're away, so its
    /// still picture doesn't burn into an OLED screen.
    pub oled_care: bool,
    /// Download new versions in the background and switch to them when the PC is idle.
    pub auto_update: bool,
    /// Drag a file, shortcut or app from Explorer, the desktop or Start onto the dock to pin it.
    pub drag_to_pin: bool,
    /// A Recycle Bin at the end of the dock: click to open it, drop files on it to recycle them.
    pub recycle_bin: bool,
}

impl Default for BehaviorConfig {
    fn default() -> Self {
        Self {
            language: String::new(),
            show_in_recordings: false,
            show_running_apps: true,
            hide_in_fullscreen: true,
            auto_hide: false,
            auto_hide_delay_ms: 400,
            smart_hide: true,
            hide_taskbar: false,
            oled_care: false,
            auto_update: true,
            drag_to_pin: true,
            recycle_bin: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SearchConfig {
    #[serde(rename = "search_shortcut")]
    pub shortcut: String,
    #[serde(rename = "search_learning")]
    pub learning: bool,
    #[serde(rename = "search_file_learning")]
    pub file_learning: bool,
    #[serde(rename = "search_frequent")]
    pub frequent: bool,
    #[serde(rename = "search_limit")]
    pub limit: u32,
    #[serde(rename = "search_calculator")]
    pub calculator: bool,
    #[serde(rename = "search_units")]
    pub units: bool,
    #[serde(rename = "search_custom")]
    pub custom: bool,
    pub addon_name: String,
    pub addon_keyword: String,
    pub addon_url: String,
    #[serde(rename = "search_apps")]
    pub apps: bool,
    #[serde(rename = "search_app_icons")]
    pub app_icons: bool,
    #[serde(rename = "search_whole_dock")]
    pub whole_dock: bool,
    #[serde(rename = "search_floating")]
    pub floating: bool,
    #[serde(rename = "search_settings")]
    pub settings: bool,
    #[serde(rename = "search_files")]
    pub files: bool,
    #[serde(rename = "search_contents")]
    pub contents: bool,
    #[serde(rename = "search_work")]
    pub work: bool,
    #[serde(default)]
    #[serde(rename = "search_sync_folder")]
    pub sync_folder: String,
    #[serde(rename = "search_excluded_folders")]
    pub excluded_folders: Vec<String>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            shortcut: "off".into(),
            learning: true,
            file_learning: false,
            frequent: true,
            limit: 6,
            calculator: true,
            units: true,
            custom: true,
            addon_name: String::new(),
            addon_keyword: String::new(),
            addon_url: String::new(),
            apps: true,
            app_icons: true,
            whole_dock: false,
            floating: false,
            settings: true,
            files: true,
            contents: true,
            work: false,
            sync_folder: String::new(),
            excluded_folders: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PreviewsConfig {
    /// Rest the mouse on an open app to see a live preview of each of its windows.
    pub window_previews: bool,
    pub memory_only_previews: bool,
    /// "End task" in an open app's right-click menu: ends the app straight away, as the taskbar's does.
    pub end_task: bool,
    /// Window titles over the previews: size in points, and bold.
    pub preview_title_size: f32,
    pub preview_title_bold: bool,
}

impl Default for PreviewsConfig {
    fn default() -> Self {
        Self {
            window_previews: true,
            memory_only_previews: true,
            end_task: true,
            preview_title_size: 14.0,
            preview_title_bold: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct StatusConfig {
    /// Clock, date, tray icons and network/sound/battery at the dock's right end.
    pub status_area: bool,
    /// Show seconds in the clock.
    pub clock_seconds: bool,
    /// The keyboard language, once there are two or more.
    pub keyboard_language: bool,
    /// On a side dock, stack the network, sound and battery icons one above the other
    /// (bigger) instead of side by side in one row.
    pub stack_status_icons: bool,
    pub native_tray_menus: bool,
    /// The dock shows new notifications itself (Windows' own stay on unless "Do not disturb" is).
    pub own_popups: bool,
    /// What Quick Settings shows: brightness sliders (for every display, or only the one it
    /// opens on), the volume and microphone sliders, the buttons for choosing the speakers and
    /// microphone, and the battery.
    pub qs_brightness: bool,
    pub qs_brightness_all: bool,
    pub qs_volume: bool,
    pub qs_mic: bool,
    pub qs_devices: bool,
    pub qs_battery: bool,
}

impl Default for StatusConfig {
    fn default() -> Self {
        Self {
            status_area: true,
            clock_seconds: false,
            keyboard_language: true,
            stack_status_icons: true,
            native_tray_menus: false,
            own_popups: false,
            qs_brightness: true,
            qs_brightness_all: true,
            qs_volume: true,
            qs_mic: true,
            qs_devices: true,
            qs_battery: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct WidgetsConfig {
    /// How the widgets look: "board", "flyouts" or "tiles".
    pub widget_style: String,
    /// How they look with liquid glass: "color" (each on its own) or "glass".
    pub liquid_widgets: String,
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
    /// The widgets you sized, the last one first: short of room, it's the last to give way.
    pub widget_priority: Vec<String>,
    /// For those showing several things: which you scrolled to, shown first.
    pub widget_first: std::collections::HashMap<String, usize>,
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
    /// Names given to devices here, and whether each is shown (by the device's id). BatteryHub's
    /// own settings are left alone.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub battery_names: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub battery_shown: std::collections::BTreeMap<String, bool>,
    /// Bubbles while charging and the levels' gentle movement. (Windows' "Animation effects"
    /// switched off stills them too.)
    pub battery_motion: bool,
    pub stocks_scroll: bool,
    pub steam_downloads: bool,
    /// The downloads widget also shows browser downloads (from the Downloads folder).
    pub downloads_browsers: bool,
    /// Quota widgets for Codex CLI and Claude Code (off until enabled).
    pub codex_usage: bool,
    pub claude_usage: bool,
    /// The Claude widget asks Claude for the plan's usage with Claude Code's sign-in on this PC.
    pub claude_usage_signin: bool,
    /// The widgets in the notification center (with liquid glass), in order: "weather-medium",
    /// "clock-small"… None until it's first opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center_widgets: Option<Vec<String>>,
    /// The widgets on the desktop, each with where it is: "weather-medium@1200,80".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub desktop_widgets: Vec<String>,
    /// The wide clock's cities, one to four: "Amman|Jordan Standard Time" (the name, then
    /// Windows' name for its time zone).
    pub clock_cities: Vec<String>,
    /// The small clock's city, written the same way (empty: the time here).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub clock_small_city: String,
    /// The note that widgets can be moved has been seen.
    pub move_hint_seen: bool,
    /// Private calendar links (iCalendar) its calendar shows events from, separated by commas.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub calendar_links: String,
}

impl Default for WidgetsConfig {
    fn default() -> Self {
        Self {
            widget_style: "board".into(),
            liquid_widgets: "color".into(),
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
            widget_priority: Default::default(),
            widget_first: Default::default(),
            weather: false,
            weather_city: String::new(),
            clock_cities: crate::calendar::cities::usual(),
            clock_small_city: String::new(),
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
            battery_names: Default::default(),
            battery_shown: Default::default(),
            battery_motion: true,
            stocks_scroll: false,
            steam_downloads: false,
            downloads_browsers: true,
            codex_usage: false,
            claude_usage: false,
            claude_usage_signin: true,
            center_widgets: None,
            desktop_widgets: Vec::new(),
            move_hint_seen: false,
            calendar_links: String::new(),
        }
    }
}

/// The bar along the top (with liquid glass).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BarConfig {
    /// Its background: "clear", "blur", "progressive" (fading out towards its lower edge) or "solid".
    #[serde(rename = "bar_style")]
    pub style: String,
    /// "small", "medium" or "large".
    #[serde(rename = "bar_size")]
    pub size: String,
    /// What's at its start and opens the dock's menu: "dock", "windows" or "picture".
    #[serde(rename = "bar_icon")]
    pub icon: String,
    /// The dock's copy of the person's own picture for it.
    #[serde(rename = "bar_picture")]
    pub picture: String,
    /// Takes on a maximized window's own look.
    #[serde(rename = "bar_match")]
    pub match_window: bool,
    #[serde(rename = "bar_search")]
    pub search: bool,
    #[serde(rename = "bar_window_menu")]
    pub window_menu: bool,
    #[serde(rename = "bar_date")]
    pub date: bool,
    /// The keyboard language, once there are two or more, and its name beside its letters.
    #[serde(rename = "bar_language")]
    pub language: bool,
    #[serde(rename = "bar_language_name")]
    pub language_name: bool,
    /// How much each widget shows in it, by the widget's name: "small", "medium" or "large".
    #[serde(rename = "bar_widgets")]
    pub widgets: std::collections::BTreeMap<String, String>,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self { style: "clear".into(), size: "medium".into(), icon: "dock".into(), picture: String::new(), match_window: true, search: true, window_menu: true, date: true, language: true, language_name: false, widgets: Default::default() }
    }
}

impl BarConfig {
    /// How much the widget called `name` shows. Batteries and resources start with all of theirs.
    pub fn widget(&self, name: &str) -> &str {
        match self.widgets.get(name).map(String::as_str) {
            Some(size @ ("small" | "medium" | "large")) => size,
            _ if matches!(name, "battery" | "resources") => "large",
            _ => "medium",
        }
    }

    /// How much bigger or smaller than usual everything in it is.
    pub fn scale(&self) -> f32 {
        match self.size.as_str() {
            "small" => 0.88,
            "large" => 1.2,
            _ => 1.0,
        }
    }
}
