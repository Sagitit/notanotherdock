//! The words only the keyboard and screen readers use, in one place (for translation). Names
//! shown on screen are used as they are.

pub const DOCK: &str = "Dock";
pub const DOCK_MENU: &str = "Dock menu";
pub const TOP_BAR: &str = "Top bar";
pub const QUICK_SETTINGS: &str = "Quick settings";
pub const HIDDEN_ICONS: &str = "Hidden icons";
pub const SHOW_HIDDEN_ICONS: &str = "Show hidden icons";
pub const MENU: &str = "Menu";
pub const SETTINGS: &str = "Not Another Dock Settings";
pub const CALENDAR: &str = "Calendar and notifications";
pub const DESKTOP_WIDGET: &str = "Desktop widget";
pub const SEARCH: &str = "Search";
pub const MINIMIZE: &str = "Minimize";
pub const MAXIMIZE: &str = "Maximize";
pub const CLOSE: &str = "Close";
pub const BACK: &str = "Back";
pub const PREVIOUS_PAGE: &str = "Previous page";
pub const NEXT_PAGE: &str = "Next page";
pub const RESET_PAGE: &str = "Reset this page";
pub const RUNNING: &str = "Running";
pub const WANTS_ATTENTION: &str = "Wants your attention";
pub const FOLDER: &str = "Folder";
pub const MOVED_BACK: &str = "Moved back";
pub const MOVED_ON: &str = "Moved forward";
pub const NETWORK_SOUND_BATTERY: &str = "Network, sound and battery";
pub const CLOCK: &str = "Clock and notifications";
pub const LANGUAGE: &str = "Keyboard language";

/// "3 windows".
pub fn windows(n: usize) -> String {
    if n == 1 { "1 window".into() } else { format!("{n} windows") }
}

/// Where something is now: "Position 2 of 7".
pub fn position(at: usize, of: usize) -> String {
    format!("Position {at} of {of}")
}

pub const NETWORK: &str = "Network";
pub const BATTERY: &str = "Battery";
pub const NOTIFICATIONS: &str = "Notifications";

/// A round button that shows only a symbol.
pub fn symbol(s: crate::symbols::Symbol) -> &'static str {
    use crate::symbols::Symbol;
    match s {
        Symbol::Back => "Previous",
        Symbol::Forward => "Next",
        Symbol::Play => "Play",
        Symbol::Pause => "Pause",
        _ => "Button",
    }
}

pub const VOLUME: &str = "Volume";
pub const MICROPHONE: &str = "Microphone";
pub const BRIGHTNESS: &str = "Brightness";
pub const NOW_PLAYING: &str = "Now playing";
pub const PREVIOUS: &str = "Previous";
pub const PLAY_PAUSE: &str = "Play or pause";
pub const NEXT: &str = "Next";
pub const MUTE: &str = "Mute sound";
pub const MUTE_MIC: &str = "Mute microphone";
pub const DISPLAY_SETTINGS: &str = "Display settings";
/// The headings over what can be added to quick settings.
pub const ADD_CONTROL: &str = "Add a Control";
pub const ADD: &str = "Add";
pub const ALL_SHOWN: &str = "Every Control Is Shown";
pub const ALL_TILES: &str = "All tiles are shown";
pub const CHOOSE_MIC: &str = "Choose microphone";
pub const CHOOSE_SPEAKERS: &str = "Choose speakers";
pub const DONE: &str = "Done editing";
pub const EDIT_BUTTONS: &str = "Edit buttons";
pub const EDIT_KEYS: &str = "Enter removes. Control and arrows move. Control, Shift and arrows resize.";
pub const WINDOWS_SETTINGS: &str = "Windows Settings";
pub const POWER: &str = "Power";
pub const CAMERA_USED: &str = "Camera was used";
pub const MIC_USED: &str = "Microphone was used";

pub fn add(name: &str) -> String {
    format!("Add {name}")
}

pub fn take_away(name: &str) -> String {
    format!("Remove {name}")
}

pub fn battery(charge: u8, plugged: bool) -> String {
    if plugged { format!("{charge}%, plugged in") } else { format!("{charge}%") }
}

pub const RESTORE: &str = "Restore";
pub const THROUGH_THE_DAY: &str = "Through the day";
pub const STILL: &str = "Still";
pub const SAVED: &str = "Saved";

pub fn picture(name: &str) -> String {
    format!("{name}. Control and arrows move what shows.")
}

pub const ALL_WIDGETS: &str = "All widgets";
pub const PREVIOUS_MONTH: &str = "Previous month";
pub const NEXT_MONTH: &str = "Next month";
pub const ALL_NOTIFICATIONS: &str = "Open notification center";
pub const DATE_SETTINGS: &str = "Date and time settings";
pub const CLEAR_ALL: &str = "Clear all notifications";
pub const MORE_NOTIFICATIONS: &str = "More notifications";
pub const ALLOW_NOTIFICATIONS: &str = "Allow notifications";
pub const EDIT_WIDGETS: &str = "Edit widgets";
pub const MOVE_KEYS: &str = "Control and arrows move. Control, Shift and arrows resize.";

pub fn dismiss(title: &str) -> String {
    format!("Dismiss {title}")
}

pub fn join(first: &str, second: &str) -> String {
    if first.is_empty() { second.into() } else { format!("{first}. {second}") }
}

pub const SETUP: &str = "Not Another Dock setup";
pub const GET_STARTED: &str = "Get started";
pub const FINISH: &str = "Finish";
pub const SKIP: &str = "Skip for now";
pub const CANCEL: &str = "Cancel";
pub const DELETE_SETTINGS: &str = "Also delete my settings";

pub const USE_WITH_KEYBOARD: &str = "Use with keyboard";
