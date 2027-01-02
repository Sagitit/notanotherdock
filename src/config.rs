//! User settings, stored as JSON in %APPDATA%\HarborDock\config.json.
//! The file is watched while the dock runs: saving it applies changes instantly.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Edge { #[default] Bottom, Left, Right }

/// How the dock's widgets and what they open look. `Soft` and `SoftGlass` are liquid glass's own: in
/// colour, or on the glass (see `Config::dock_look`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetStyle { #[default] Board, Flyouts, Tiles, Soft, SoftGlass }

impl WidgetStyle {
    pub const ALL: [(Self, &'static str, &'static str); 4] = [(Self::Board, "board", crate::lang::nt!("Board")), (Self::Flyouts, "flyouts", crate::lang::nt!("Flyouts")), (Self::Tiles, "tiles", crate::lang::nt!("Tiles")), (Self::Soft, "soft", crate::lang::nt!("Soft"))];
    pub fn key(self) -> &'static str {
        Self::ALL.iter().find(|s| s.0 == self).map_or("board", |s| s.1)
    }
    pub fn from_key(key: &str) -> Self {
        Self::ALL.iter().find(|s| s.1.eq_ignore_ascii_case(key.trim())).map_or(Self::Board, |s| s.0)
    }
}

impl Edge {
    pub fn side(self) -> bool { self != Self::Bottom }
    pub fn key(self) -> &'static str {
        match self { Self::Bottom => "bottom", Self::Left => "left", Self::Right => "right" }
    }
}
use std::io;
use std::path::{Path, PathBuf};

mod groups;
pub use groups::*;

/// Group settings in memory while keeping the original flat config.json keys.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Config {
    #[serde(flatten)]
    pub layout: LayoutConfig,
    #[serde(flatten)]
    pub appearance: AppearanceConfig,
    #[serde(flatten)]
    pub labels: LabelsConfig,
    #[serde(flatten)]
    pub animation: AnimationConfig,
    #[serde(flatten)]
    pub behavior: BehaviorConfig,
    #[serde(flatten)]
    pub search: SearchConfig,
    #[serde(flatten)]
    pub previews: PreviewsConfig,
    #[serde(flatten)]
    pub status: StatusConfig,
    #[serde(flatten)]
    pub widgets: WidgetsConfig,
    #[serde(flatten)]
    pub top_bar: BarConfig,
    #[serde(default)]
    /// Your pinned apps, in order.
    pub pinned: Vec<PinnedApp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recovered_pins: Vec<crate::pin_cleanup::Archived>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep_missing: Vec<String>,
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
    assert_eq!(legacy.layout.spacing, 18.0);
    assert_eq!(legacy.layout.pill_spacing, 10.0);

    let updated: Config = serde_json::from_str(r#"{"spacing":18.0,"pill_spacing":24.0}"#).unwrap();
    assert_eq!(updated.layout.spacing, 18.0);
    assert_eq!(serde_json::to_value(updated).unwrap()["pill_spacing"], 24.0);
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
    fn with_icon_size(icon_size: f32) -> Config {
        Config { layout: LayoutConfig { icon_size, ..Default::default() }, ..Default::default() }
    }

    use super::*;

    #[test]
    fn search_defaults_keep_start_and_bound_result_counts() {
        let mut c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(c.search.shortcut, "off");
        assert_eq!(c.search.limit, 6);
        c.search.limit = 0;
        assert_eq!(c.clone().sanitized().search.limit, 1);
        c.search.limit = u32::MAX;
        assert_eq!(c.sanitized().search.limit, 15);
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
        let first = with_icon_size(64.0);
        let second = with_icon_size(68.0);
        let third = with_icon_size(78.0);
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
        let before = with_icon_size(64.0).save_to(&path, true).unwrap();
        // Quick saves while dragging, then the save on release.
        with_icon_size(70.0).save_to(&path, false).unwrap();
        with_icon_size(76.0).save_to(&path, false).unwrap();
        let after = with_icon_size(80.0).save_with(&path, true, Some(&before)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), before);
        // Let go where the last quick save was: still backed up from before the drag.
        with_icon_size(90.0).save_to(&path, false).unwrap();
        let again = with_icon_size(90.0).save_with(&path, true, Some(&after)).unwrap();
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
        // Emptied by a power cut before the dock started: there's nothing in it to keep.
        assert_eq!(may_save(Some(""), ""), SaveCheck::Ok);
        assert_eq!(may_save(Some("\0\0\0\0"), "\0\0\0\0"), SaveCheck::Ok);
        // Emptied while the dock runs: someone may be in the middle of saving it.
        assert_eq!(may_save(Some(""), "{}"), SaveCheck::Broken);
    }

    #[test]
    fn drag_to_pin_is_on_and_the_recycle_bin_off_unless_chosen() {
        let d = Config::default();
        assert!(d.behavior.drag_to_pin);
        assert!(!d.behavior.recycle_bin);
        let cfg: Config = serde_json::from_str("{\"drag_to_pin\": false, \"recycle_bin\": true}").unwrap();
        assert!(!cfg.behavior.drag_to_pin);
        assert!(cfg.behavior.recycle_bin);
    }

    #[test]
    fn batteryhub_shows_devices_hidden_there_unless_turned_off() {
        assert!(Config::default().widgets.battery_hub_hidden);
        let cfg: Config = serde_json::from_str("{\"battery_hub_hidden\": false}").unwrap();
        assert!(!cfg.widgets.battery_hub_hidden);
    }

    #[test]
    fn choosing_a_tiled_style_replaces_a_legacy_original_shape() {
        let mut cfg = Config { appearance: AppearanceConfig { icon_shape: "original".into(), ..Default::default() }, ..Config::default() };
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Freeform);
        cfg.select_icon_style("mono");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Mono);
        assert_eq!(cfg.appearance.icon_shape, "squircle");
    }

    #[test]
    fn reserved_space_survives_switching_modes() {
        let mut c = Config { behavior: BehaviorConfig { auto_hide: true, ..Default::default() }, layout: LayoutConfig { reserve_space: true, ..Default::default() }, ..Default::default() }.sanitized();
        assert!(c.layout.reserve_space && !c.behavior.auto_hide);
        for _ in 0..3 {
            c.set_auto_hide(true);
            assert!(c.behavior.auto_hide && !c.layout.reserve_space);
            c.set_reserved(true);
            assert!(!c.behavior.auto_hide && c.layout.reserve_space);
        }
    }

    #[test]
    fn freeform_preserves_the_last_tiled_shape() {
        let mut cfg = Config { appearance: AppearanceConfig { icon_shape: "circle".into(), ..Default::default() }, ..Config::default() };
        cfg.select_icon_style("freeform");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Freeform);
        cfg.select_icon_style("glass");
        assert_eq!(cfg.effective_icon_style(), crate::gfx::IconStyle::Glass);
        assert_eq!(cfg.appearance.icon_shape, "circle");
    }
}

impl AppearanceConfig {
    /// Liquid glass's own sliders are where they started.
    pub fn liquid_as_made(&self) -> bool {
        let mut made = self.clone();
        made.reset_liquid();
        made == *self
    }

    /// Puts liquid glass's own sliders back to where they started, and nothing else.
    pub fn reset_liquid(&mut self) {
        let AppearanceConfig { liquid_bend, liquid_blur, liquid_vivid, liquid_dark, liquid_rim, .. } = Self::default();
        *self = AppearanceConfig { liquid_bend, liquid_blur, liquid_vivid, liquid_dark, liquid_rim, ..self.clone() };
    }
}

impl Config {
    pub const MAX_PILL_SPACING: f32 = 40.0;

    pub fn effective_icon_style(&self) -> crate::gfx::IconStyle {
        use crate::gfx::{IconShape, IconStyle};
        if IconShape::from_setting(&self.appearance.icon_shape) == IconShape::Original {
            IconStyle::Freeform
        } else {
            IconStyle::from_setting(&self.appearance.icon_style)
        }
    }

    pub fn select_icon_style(&mut self, style: &str) {
        use crate::gfx::{IconShape, IconStyle};
        if IconShape::from_setting(&self.appearance.icon_shape) == IconShape::Original
            && IconStyle::from_setting(style) != IconStyle::Freeform
        {
            self.appearance.icon_shape = IconShape::Squircle.setting().into();
        }
        self.appearance.icon_style = style.into();
    }

    /// Loads the config, creating a default one (seeded from the taskbar's pins) on first run.
    /// Returns the config and the raw text it was loaded from.
    pub fn load() -> (Config, String) {
        let mut read = std::fs::read_to_string(config_path());
        // It's there but can't be read: the settings from before stay.
        if let Some(last) = read.as_ref().is_err_and(|e| e.kind() != io::ErrorKind::NotFound).then(last_good).flatten() {
            // (In use for a moment is no fault: it's read again soon.)
            if !read.as_ref().is_err_and(held_up) {
                crate::diagnostics::fault(crate::diagnostics::Fault::SettingsRead);
            }
            return last;
        }
        if read.as_ref().is_err_and(held_up) {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                read = std::fs::read_to_string(config_path());
                if !read.as_ref().is_err_and(held_up) {
                    break;
                }
            }
        }
        Self::loaded(read)
    }

    fn loaded(read: io::Result<String>) -> (Config, String) {
        match read {
            // Some editors put an invisible byte-order mark at the start; JSON readers reject it.
            Ok(text) => match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(cfg) => {
                    let cfg = cfg.sanitized();
                    keep_good(&cfg, &text);
                    (cfg, text)
                }
                // A typo in the file must not kill the dock: keep defaults but don't overwrite the file.
                // Damaged (say, by a power cut): the copy from the save before, else defaults.
                Err(_) => {
                    crate::diagnostics::fault(crate::diagnostics::Fault::SettingsInvalid);
                    let cfg = backup().unwrap_or_else(|| Config { pinned: default_pins(), ..Config::default() });
                    (cfg.sanitized(), text)
                }
            },
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound { crate::diagnostics::fault(crate::diagnostics::Fault::SettingsRead); }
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
            .inspect(|text| keep_good(self, text))
            .inspect_err(|_| { crate::diagnostics::fault(crate::diagnostics::Fault::SettingsSave); })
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
            SaveCheck::ChangedElsewhere => {
                crate::diagnostics::fault(crate::diagnostics::Fault::SettingsConflict);
                Err(io::Error::other(crate::lang::t("Settings changed elsewhere. Reloaded the file. Please repeat your change.")))
            }
            SaveCheck::Broken => Err(io::Error::other(crate::lang::t("config.json has a mistake in it, so the change wasn't saved over it. Fix the mistake (or undo your edit) and try again."))),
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
        self.behavior.auto_hide = on;
        if on { self.layout.reserve_space = false; }
    }

    pub fn set_reserved(&mut self, on: bool) {
        self.layout.reserve_space = on;
        if on { self.behavior.auto_hide = false; }
    }

    fn sanitized(self) -> Config {
        let cfg = self.normalized();
        crate::motion::apply(&cfg.animation);
        crate::motion::set_soft(cfg.glass().liquid);
        crate::settings::set_icon_theme(&cfg.appearance.icon_theme);
        cfg
    }

    // Validating a file in the picker must not apply it before confirmation.
    pub(crate) fn normalized(mut self) -> Config {
        // "Clear glass" is no longer offered: its dock gets the plain glass.
        let background = self.appearance.background_color.trim().to_ascii_lowercase();
        if background.starts_with("#ffffff") && parse_color(&background, DARK_GLASS).3 < 96 {
            self.appearance.background_color = "system".into();
        }
        // Earlier menus allowed both flags and silently ignored the reservation.
        self.set_reserved(self.layout.reserve_space);
        // Older builds could leave a single launcher wrapped in a dock folder.
        for pin in &mut self.pinned {
            while let [member] = pin.folder.as_mut_slice() {
                *pin = std::mem::take(member);
            }
        }
        self.layout.icon_size = self.layout.icon_size.clamp(16.0, 256.0);
        self.previews.preview_title_size = self.previews.preview_title_size.clamp(9.0, 20.0);
        self.appearance.liquid_blur = self.appearance.liquid_blur.clamp(0.0, 12.0);
        self.appearance.liquid_vivid = self.appearance.liquid_vivid.clamp(0.5, 2.5);
        self.appearance.liquid_bend = self.appearance.liquid_bend.clamp(0.0, 40.0);
        self.appearance.liquid_rim = self.appearance.liquid_rim.clamp(0.0, 100.0);
        self.appearance.liquid_dark = self.appearance.liquid_dark.clamp(0.0, 80.0);
        for part in self.appearance.liquid_parts.values_mut() {
            part.bend = part.bend.map(|v| v.clamp(0.0, 40.0));
            part.blur = part.blur.map(|v| v.clamp(0.0, 12.0));
            part.vivid = part.vivid.map(|v| v.clamp(0.5, 2.5));
            part.dark = part.dark.map(|v| v.clamp(0.0, 80.0));
            part.rim = part.rim.map(|v| v.clamp(0.0, 100.0));
        }
        self.layout.magnification = self.layout.magnification.clamp(1.0, 4.0);
        self.layout.magnify_range = self.layout.magnify_range.clamp(0.5, 10.0);
        self.layout.spacing = self.layout.spacing.clamp(0.0, 100.0);
        self.layout.pill_spacing = self.layout.pill_spacing.clamp(0.0, Config::MAX_PILL_SPACING);
        self.layout.padding = self.layout.padding.clamp(0.0, 100.0);
        self.layout.corner_radius = self.layout.corner_radius.max(0.0);
        self.layout.bottom_margin = self.layout.bottom_margin.clamp(0.0, 500.0);
        self.animation.animation_ms = self.animation.animation_ms.clamp(0, 2000);
        self.search.limit = self.search.limit.clamp(1, 15);
        self.behavior.auto_hide_delay_ms = self.behavior.auto_hide_delay_ms.clamp(0, 10_000);
        for speed in [&mut self.animation.anim_speed, &mut self.animation.popup_speed, &mut self.animation.lamp_speed, &mut self.animation.preview_speed] {
            *speed = if speed.is_finite() { speed.clamp(25.0, 400.0) } else { 100.0 };
        }
        self.labels.app_label_delay_ms=self.labels.app_label_delay_ms.min(3000);
        self.labels.widget_label_delay_ms=self.labels.widget_label_delay_ms.min(3000);
        self.labels.tip_delay_ms = self.labels.tip_delay_ms.min(3000);
        self
    }

    /// How long the dock's icon animations take, with the overall speed (0 = none).
    pub fn dock_ms(&self) -> u32 {
        if crate::motion::still() {
            return 0;
        }
        crate::motion::scaled(self.animation.animation_ms as f32, self.animation.anim_speed, 100.0).round() as u32
    }

    /// Whether app icons bounce on launch.
    pub fn bounces(&self) -> bool {
        self.animation.bounce_on_launch && !self.animation.reduce_motion && !crate::motion::still()
    }

    /// The magic-lamp minimize (off with Reduce motion: windows just shrink into their icon).
    pub fn lamp(&self) -> bool {
        self.animation.magic_lamp && !self.animation.reduce_motion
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
        // Nothing in it, the way a power cut can leave a file, and the dock started from the backup:
        // there's nobody's edit to lose, and refusing would mean no setting could be changed again.
        Some(text) if text == loaded && text.chars().all(|c| c == '\0' || c.is_whitespace()) => SaveCheck::Ok,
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
    write_atomic_bytes(path, text.as_bytes(), durable)
}

pub(crate) fn write_atomic_bytes(path: &Path, bytes: &[u8], durable: bool) -> io::Result<()> {
    use std::io::Write;
    let mut staging = path.as_os_str().to_os_string();
    static NEXT_FILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = NEXT_FILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    staging.push(format!(".{}.{sequence}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&staging)?;
    let written = (|| {
        file.write_all(bytes)?;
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
    let message = HSTRING::from(crate::lang::tf("Not Another Dock couldn't save the settings.\n\n{}\n{error}", &[&(config_path().display()), &(error)]));
    unsafe {
        MessageBoxW(owner, &message, w!("Not Another Dock"), MB_ICONERROR);
    }
}

/// Another program (a backup, a sync) has the settings file open: it can be read again soon.
fn held_up(error: &io::Error) -> bool {
    use windows::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    error.raw_os_error().is_some_and(|code| [ERROR_SHARING_VIOLATION.0, ERROR_LOCK_VIOLATION.0].contains(&(code as u32)))
}

/// The settings file can't be read just now: whoever follows it should look again shortly.
pub fn busy() -> bool {
    std::fs::File::open(config_path()).is_err_and(|e| held_up(&e))
}

/// The settings last read, and the text they came from.
static LAST_GOOD: std::sync::Mutex<Option<(Config, String)>> = std::sync::Mutex::new(None);

fn last_good() -> Option<(Config, String)> {
    LAST_GOOD.lock().ok()?.clone()
}

fn keep_good(cfg: &Config, text: &str) {
    if let Ok(mut last) = LAST_GOOD.lock() {
        if last.as_ref().is_none_or(|l| l.1 != text) {
            *last = Some((cfg.clone(), text.to_string()));
        }
    }
}

#[test]
fn a_file_in_use_is_not_a_missing_or_damaged_one() {
    use std::os::windows::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!("hd-config-in-use-{}", std::process::id()));
    std::fs::write(&path, "{}").unwrap();
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    assert!(held_up(&std::fs::read_to_string(&path).unwrap_err()));
    drop(held);
    std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    assert!(!held_up(&std::fs::read_to_string(&path).unwrap_err()));
    std::fs::remove_file(&path).unwrap();
    assert!(!held_up(&std::fs::read_to_string(&path).unwrap_err()));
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

impl Glass {
    /// Nothing shows through it. `colour`: in place of its own.
    fn opaque(self, colour: Option<(u8, u8, u8)>, light: bool) -> Glass {
        let (r, g, b) = colour.unwrap_or((self.tint.0, self.tint.1, self.tint.2));
        Glass { tint: (r, g, b, 255), blur: false, grain: false, mica: false, light, ..self }
    }
}

#[test]
fn opaque_glass_keeps_its_look_and_hides_whats_behind() {
    let mut cfg = Config::default();
    cfg.appearance.background_color = "liquid".into();
    let (clear, again) = (cfg.glass(), cfg.glass());
    let light = clear.light;
    let solid = clear.opaque(None, light);
    assert_eq!((solid.tint.3, solid.blur, solid.liquid), (255, false, true));
    assert_eq!(again.opaque(Some((0, 0, 0)), false).tint, (0, 0, 0, 255));
}

#[test]
fn glass_modes_are_independent_of_material_and_icons() {
    let mut cfg = Config::default();
    cfg.appearance.icon_theme = "dark".into();
    for material in ["system", "acrylic", "mica", "liquid", "#FFFFFF14", "#000000FF"] {
        cfg.appearance.background_color = material.into();
        for mode in ["light", "dark", "auto"] {
            cfg.appearance.glass_theme = mode.into();
            let g = cfg.glass();
            assert_eq!(g.light, mode == "light" || (mode == "auto" && !crate::tiles::dark_mode()), "{material} {mode}");
            assert_eq!((g.grain, g.mica, g.liquid), (material == "acrylic", material == "mica", material == "liquid"));
            assert_eq!(cfg.appearance.icon_theme, "dark");
        }
    }
}

#[test]
fn clear_glass_becomes_the_plain_glass() {
    let with = |c: &str| {
        let mut cfg = Config::default();
        cfg.appearance.background_color = c.into();
        cfg.normalized().appearance.background_color
    };
    assert_eq!(with("#FFFFFF14"), "system");
    for kept in ["#F2F2F799", "#1C1C1E66", "#000000FF", "liquid", "acrylic", "#FFFFFFC0"] {
        assert_eq!(with(kept), kept);
    }
}

pub const DARK_GLASS: (u8, u8, u8, u8) = (28, 28, 30, 102);
pub const LIGHT_GLASS: (u8, u8, u8, u8) = (242, 242, 247, 153);

impl Config {
    pub fn glass_mode(&self) -> &'static str {
        match self.appearance.glass_theme.trim().to_ascii_lowercase().as_str() {
            "light" => "light",
            "dark" => "dark",
            "auto" => "auto",
            _ => match self.appearance.background_color.trim().to_ascii_lowercase().as_str() {
                "system" | "acrylic" | "mica" => "auto",
                s if s.starts_with("#f2f2f7") || (s.starts_with("#ffffff") && parse_color(s, DARK_GLASS).3 >= 96) => "light",
                _ => "dark",
            },
        }
    }

    /// The bar along the top is on. It shows the widgets, the clock and the tray icons, so the
    /// dock doesn't.
    pub fn bar(&self) -> bool {
        self.appearance.top_bar && self.glass().liquid
    }

    /// The tray icons show somewhere: in the dock or in the bar along the top.
    pub fn shows_tray(&self) -> bool {
        self.status.status_area || self.bar()
    }

    /// The style of the dock's widgets. None: liquid glass's own, which liquid glass always has and
    /// the other backgrounds can choose (`soft`).
    pub fn widget_look(&self) -> Option<WidgetStyle> {
        (!self.glass().liquid).then(|| WidgetStyle::from_key(&self.widgets.widget_style)).filter(|s| *s != WidgetStyle::Soft)
    }

    /// The same for the widgets themselves, which with liquid glass have looks of their own in the dock.
    pub fn dock_look(&self) -> Option<WidgetStyle> {
        self.widget_look().or(Some(if self.liquid_colour() { WidgetStyle::Soft } else { WidgetStyle::SoftGlass }))
    }

    /// Liquid glass's widgets have a colour of their own, instead of standing on the glass.
    pub fn liquid_colour(&self) -> bool {
        // (Chosen on another background, they're always in colour: there's no glass to stand on.)
        !self.widgets.liquid_widgets.trim().eq_ignore_ascii_case("glass") || (!self.glass().liquid && WidgetStyle::from_key(&self.widgets.widget_style) == WidgetStyle::Soft)
    }

    /// Which background it has, whatever its colour's opacity: going to another one is a big
    /// change, that fades over.
    pub fn background_kind(&self) -> String {
        let kind = self.appearance.background_color.trim().to_ascii_lowercase();
        if kind.starts_with('#') { kind.chars().take(7).collect() } else { kind }
    }

    /// The dock's glass as it is now: over a very pale backdrop Liquid glass turns light, under
    /// dark words, whatever the colour mode.
    pub fn glass(&self) -> Glass {
        self.glass_over(crate::lens::pale())
    }

    /// The same for the pop-ups, which look at what's behind them as they open.
    pub fn glass_themed(&self) -> Glass {
        self.glass_over(crate::lens::popup_pale())
    }

    fn glass_over(&self, pale: bool) -> Glass {
        let pale = pale && self.appearance.background_color.trim().eq_ignore_ascii_case("liquid");
        let dark = crate::access::contrast().unwrap_or_else(|| match self.glass_mode() {
            "light" => false,
            "dark" => !pale,
            _ => crate::tiles::dark_mode() && !pale,
        });
        let border = parse_color(&self.appearance.border_color, (255, 255, 255, 46));
        let kind = self.appearance.background_color.trim().to_ascii_lowercase();
        let (tint, liquid) = match kind.as_str() {
            "system" => (if dark { DARK_GLASS } else { LIGHT_GLASS }, false),
            "liquid" => {
                let a = (self.appearance.liquid_dark * 2.55).round() as u8;
                (if dark { (16, 16, 20, a) } else { (242, 242, 247, a) }, true)
            }
            "acrylic" => (if dark { (44, 44, 44, 140) } else { (249, 249, 249, 150) }, false),
            "mica" => (if dark { (32, 32, 32, 215) } else { (243, 243, 243, 210) }, false),
            c => {
                let original = parse_color(c, DARK_GLASS);
                let a = original.3;
                let tint = match c.get(..7).unwrap_or(c) {
                    "#1c1c1e" | "#f2f2f7" => if dark { (28, 28, 30, a) } else { (242, 242, 247, a) },
                    "#000000" if !dark => (255, 255, 255, a),
                    "#ffffff" if dark && !self.appearance.glass_theme.is_empty() => (0, 0, 0, a),
                    _ => original,
                };
                (tint, false)
            }
        };
        let (r, g, b, a) = tint;
        let light = a >= 96 && 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 160.0;
        let (grain, mica) = (kind == "acrylic", kind == "mica");
        let preset = matches!(kind.get(..7), Some("#ffffff" | "#000000" | "#1c1c1e" | "#f2f2f7"));
        let light = if liquid || (preset && !self.appearance.glass_theme.is_empty()) { !dark } else { light };
        let glass = Glass { tint, border, blur: (self.appearance.background_blur || liquid || grain) && !mica, liquid, grain, mica, light };
        // Windows' "Transparency effects" off, or a contrast theme: the same look, nothing through it.
        match crate::access::contrast() {
            Some(dark) => glass.opaque(Some(if dark { (0, 0, 0) } else { (255, 255, 255) }), !dark),
            None if crate::access::opaque() => glass.opaque(None, light),
            None => glass,
        }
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
  show_in_recordings true = With Steady blur or Liquid glass, show the dock in screenshots and
                     recordings by using the wallpaper instead of live screen capture.
  background_color   Colour as #RRGGBBAA. The last two digits are opacity (00 clear, FF solid).
                     Dark glass: #1C1C1E66   Light glass: #F2F2F799   Solid black: #000000FF
                     Or a word: "system" (dark or light glass, following Windows) or "liquid".
                     Liquid glass bends the live view behind the dock unless show_in_recordings is
                     on. The live view hides the dock from screenshots and recordings.
                     "acrylic" = strong blur, grey tint and fine grain. "mica" = blurred wallpaper.
  glass_theme        "auto" follows Windows app mode. "light" and "dark" set the dock independently.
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
  search_learning    Learn app rankings from successful Search launches on this PC.
  search_file_learning    Learn from files and folders opened in Search (off by default).
  search_frequent    Show up to five frequent items before typing.
  search_limit       Search results visible at once, 1 to 15 (default 6); more scroll.
  search_whole_dock  Hide the side pills during dock search (default false).
  search_floating    Float search above the desktop and leave the dock intact (default false).
  search_app_icons   Show app and file icons and cached photo previews (default true).
  search_work        Search synced filenames; work, onedrive or sharepoint followed by a query scopes the results.
  search_sync_folder Optional absolute path to an additional local sync folder.
  search_excluded_folders  List of folder paths to omit from dock search, including their contents.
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
                       "raised"    chunky tiles with a thick lower edge, raised logos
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
  memory_only_previews  Keep window images in RAM only and clear disk previews (default true).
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
  own_popups         true/false (default false): the dock shows new notifications itself, in its
                     own look. Turn on "Do not disturb" in Windows, or each one shows twice.
  keyboard_language  true/false (default true): with two or more keyboard languages, show the
                     one in use next to the clock. Click it to switch.
  stack_status_icons true/false (default true): on a side dock, stack the network, sound and
                     battery icons one above the other, bigger, instead of in one row.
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
  widget_priority    The widgets you sized, the last first: when there isn't room for them all,
                     the others give way to it.
  widget_first       Which of its items each widget starts with: the one you scrolled to.
  clock_cities       the Clock card's cities (1-4), as "Name|Windows time zone"; clock_small_city
                     the small clock's (empty: the time here)
  weather            true/false (default false): weather widget. weather_city = your city,
                     weather_fahrenheit = true for °F.
  resources          true/false (default false): CPU and memory widget. resources_cpu,
                     resources_memory, resources_gpu, resources_network choose what it shows.
  stocks             true/false (default false): stocks widget. stocks_symbols = "AAPL, MSFT".
  stocks_scroll      true/false (default false): when the stocks don't all fit, move on to the
                     next by itself (not with animations off).
  battery_hub        true/false (default false): Batteries widget (your wireless devices'
                     batteries: Bluetooth ones, others from the BatteryHub app).
  battery_names      names given to devices, by id.
  battery_shown      devices shown (true) or left out (false), by id.
  battery_hub_hidden true/false (default true): also show devices you hid in BatteryHub.
  battery_motion     true/false (default true): bubbles while charging and the levels' gentle
                     movement. Also still with Windows' "Animation effects" off.
  steam_downloads    true/false (default false): downloads widget (shows while a game
                     downloads or updates, or a browser downloads a file).
  downloads_browsers true/false (default true): browser downloads in it too.
  claude_usage_signin true/false (default true): the Claude usage widget asks Anthropic for
                     your plan's usage with the Claude Code sign-in on this PC.
  center_widgets     The widgets in the notification center (liquid glass), in order, with their
                     size, e.g. ["calendar-medium", "clock-small"]. Easier: Edit Widgets there.
                     One that's on the dock or the top bar isn't shown there as well.
  desktop_widgets    The widgets on the desktop, each with its place on the screens, e.g.
                     ["clock-small@1600,60"]. Easier: drag one there.
  move_hint_seen     true once the note about moving widgets has been closed.
  calendar_links     Private calendar links (iCal addresses) its calendar shows events from,
                     separated by commas. Whoever has such a link can read that calendar.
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
        self.layout.icon_size != next.layout.icon_size
            || self.layout.magnification != next.layout.magnification
            || self.layout.spacing != next.layout.spacing
            || self.layout.pill_spacing != next.layout.pill_spacing
            || self.layout.padding != next.layout.padding
            || self.layout.corner_radius != next.layout.corner_radius
            || self.layout.dock_edge != next.layout.dock_edge
            || self.layout.reserve_space != next.layout.reserve_space
            || self.layout.bottom_margin != next.layout.bottom_margin
            || self.scene_look() != next.scene_look()
            // (Light or dark words and lines: a see-through colour turns from one to the other.)
            || self.glass().light != next.glass().light
            || self.behavior.show_in_recordings != next.behavior.show_in_recordings
            || self.animation.animation_ms != next.animation.animation_ms
            || self.animation.anim_speed != next.animation.anim_speed
            || self.animation.reduce_motion != next.animation.reduce_motion
            || self.animation.bounce_on_launch != next.animation.bounce_on_launch
            || self.status.status_area != next.status.status_area
            || self.behavior.auto_hide != next.behavior.auto_hide
            || self.behavior.hide_taskbar != next.behavior.hide_taskbar
    }
    /// The looks the scene is made from: without the sliders that the glass already there
    /// can take on (see `glass_differs`).
    fn scene_look(&self)->AppearanceConfig {
        AppearanceConfig {
            liquid_bend: 0.0, liquid_blur: 0.0, liquid_vivid: 0.0, liquid_rim: 0.0,
            liquid_dark: 0.0, liquid_follow: false, liquid_same: true, liquid_parts: Default::default(),
            // The colour without its opacity, which is only the tint.
            background_color: self.background_kind(),
            ..self.appearance.clone()
        }
    }
    /// The glass is to look different, on the pieces it already has.
    pub fn glass_differs(&self, next:&Self)->bool {
        let (a, b) = (&self.appearance, &next.appearance);
        (a.liquid_bend, a.liquid_blur, a.liquid_vivid, a.liquid_rim, a.liquid_dark, a.liquid_follow)
            != (b.liquid_bend, b.liquid_blur, b.liquid_vivid, b.liquid_rim, b.liquid_dark, b.liquid_follow)
            || a.background_color != b.background_color
            || (a.liquid_same, &a.liquid_parts) != (b.liquid_same, &b.liquid_parts)
    }
    /// The icons are to look different.
    pub fn icons_differ(&self, next:&Self)->bool {
        let (a, b) = (&self.appearance, &next.appearance);
        (&a.icon_shape, &a.icon_style, &a.icon_tint, &a.icon_theme) != (&b.icon_shape, &b.icon_style, &b.icon_tint, &b.icon_theme)
    }
    pub fn widgets_differ(&self, next:&Self)->bool {
        self.widgets != next.widgets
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


#[cfg(test)]
mod compatibility {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn previews_default_to_memory_and_preserve_explicit_disk_choice() {
        assert!(Config::default().previews.memory_only_previews);
        assert!(serde_json::from_str::<Config>("{}").unwrap().previews.memory_only_previews);
        let saved = r#"{"memory_only_previews":false}"#;
        assert!(!serde_json::from_str::<Config>(saved).unwrap().previews.memory_only_previews);
    }

    #[test]
    fn missing_keys_keep_legacy_defaults() {
        let old: Value = serde_json::from_str(include_str!("config/defaults-1.4.4.json")).unwrap();
        let sparse: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(sparse, Config::default());
        let saved: Value = serde_json::from_str(&serde_json::to_string(&sparse).unwrap()).unwrap();
        for (key, value) in old.as_object().unwrap() {
            if key == "memory_only_previews" { continue; } // Deliberate privacy default change.
            if key.starts_with("liquid_") { continue; } // Liquid glass was redrawn: its defaults changed on purpose.
            assert_eq!(saved.get(key), Some(value), "{key}");
        }
    }

    #[test]
    fn legacy_customizations_round_trip_without_nesting() {
        let old = json!({
            "icon_size": 44.0, "dock_edge": "left", "auto_hide": true,
            "background_color": "liquid", "show_labels": false, "anim_speed": 125.0,
            "search_limit": 5, "search_shortcut": "win", "search_sync_folder": "D:\\Docs",
            "window_previews": false, "weather_city": "Amman", "side_widget_forms": {"weather": 2},
            "qs_volume": false, "display": "second", "liquid_blur": 2.0,
            "pinned": [{"name":"Tools","path":"","folder":[
                {"name":"One","path":"one.exe","args":"--test"},{"name":"Two","path":"two.exe"}
            ]}]
        });
        let cfg: Config = serde_json::from_str(&old.to_string()).unwrap();
        let saved = serde_json::to_value(&cfg).unwrap();
        for (key, value) in old.as_object().unwrap() {
            assert_eq!(saved.get(key), Some(value), "{key}");
        }
        assert_eq!(serde_json::from_value::<Config>(saved).unwrap(), cfg);
        assert!(serde_json::from_str::<Config>(r#"{"search_limit":"bad"}"#).is_err());
        assert!(serde_json::from_str::<Config>(r#"{"search_limit":2,"search_limit":3}"#).is_err());
    }
}
