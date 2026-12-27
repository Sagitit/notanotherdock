//! The words only the keyboard and screen readers use, in one place (for translation). Names
//! shown on screen are used as they are.

pub const DOCK: &str = crate::lang::nt!("Dock");
pub const DOCK_MENU: &str = crate::lang::nt!("Dock menu");
pub const TOP_BAR: &str = crate::lang::nt!("Top bar");
pub const QUICK_SETTINGS: &str = crate::lang::nt!("Quick settings");
pub const HIDDEN_ICONS: &str = crate::lang::nt!("Hidden icons");
pub const SHOW_HIDDEN_ICONS: &str = crate::lang::nt!("Show hidden icons");
pub const MENU: &str = crate::lang::nt!("Menu");
pub const SETTINGS: &str = crate::lang::nt!("Not Another Dock Settings");
pub const CALENDAR: &str = crate::lang::nt!("Calendar and notifications");
pub const DESKTOP_WIDGET: &str = crate::lang::nt!("Desktop widget");
pub const SEARCH: &str = crate::lang::nt!("Search");
pub const MINIMIZE: &str = crate::lang::nt!("Minimize");
pub const MAXIMIZE: &str = crate::lang::nt!("Maximize");
pub const CLOSE: &str = crate::lang::nt!("Close");
pub const BACK: &str = crate::lang::nt!("Back");
pub const PREVIOUS_PAGE: &str = crate::lang::nt!("Previous page");
pub const NEXT_PAGE: &str = crate::lang::nt!("Next page");
pub const RESET_PAGE: &str = crate::lang::nt!("Reset this page");
pub const RUNNING: &str = crate::lang::nt!("Running");
pub const WANTS_ATTENTION: &str = crate::lang::nt!("Wants your attention");
pub const FOLDER: &str = crate::lang::nt!("Folder");
pub const MOVED_BACK: &str = crate::lang::nt!("Moved back");
pub const MOVED_ON: &str = crate::lang::nt!("Moved forward");
pub const NETWORK_SOUND_BATTERY: &str = crate::lang::nt!("Network, sound and battery");
pub const CLOCK: &str = crate::lang::nt!("Clock and notifications");
pub const LANGUAGE: &str = crate::lang::nt!("Keyboard language");

/// "3 windows".
pub fn windows(n: usize) -> String {
    crate::lang::plural(n, "1 window|{n} windows")
}

/// Where something is now: "Position 2 of 7".
pub fn position(at: usize, of: usize) -> String {
    crate::lang::tf("Position {at} of {of}", &[&(at), &(of)])
}

pub const NETWORK: &str = crate::lang::nt!("Network");
pub const BATTERY: &str = crate::lang::nt!("Battery");
pub const NOTIFICATIONS: &str = crate::lang::nt!("Notifications");

/// A round button that shows only a symbol.
pub fn symbol(s: crate::symbols::Symbol) -> &'static str {
    use crate::symbols::Symbol;
    match s {
        Symbol::Back => crate::lang::t("Previous"),
        Symbol::Forward => crate::lang::t("Next"),
        Symbol::Play => crate::lang::t("Play"),
        Symbol::Pause => crate::lang::t("Pause"),
        _ => crate::lang::t("Button"),
    }
}

pub const VOLUME: &str = crate::lang::nt!("Volume");
pub const MICROPHONE: &str = crate::lang::nt!("Microphone");
pub const BRIGHTNESS: &str = crate::lang::nt!("Brightness");
pub const NOW_PLAYING: &str = crate::lang::nt!("Now playing");
pub const PREVIOUS: &str = crate::lang::nt!("Previous");
pub const PLAY_PAUSE: &str = crate::lang::nt!("Play or pause");
pub const NEXT: &str = crate::lang::nt!("Next");
pub const MUTE: &str = crate::lang::nt!("Mute sound");
pub const MUTE_MIC: &str = crate::lang::nt!("Mute microphone");
pub const DISPLAY_SETTINGS: &str = crate::lang::nt!("Display settings");
/// The headings over what can be added to quick settings.
pub const ADD_CONTROL: &str = crate::lang::nt!("Add a Control");
pub const ADD: &str = crate::lang::nt!("Add");
pub const ALL_SHOWN: &str = crate::lang::nt!("Every Control Is Shown");
pub const ALL_TILES: &str = crate::lang::nt!("All tiles are shown");
pub const CHOOSE_MIC: &str = crate::lang::nt!("Choose microphone");
pub const CHOOSE_SPEAKERS: &str = crate::lang::nt!("Choose speakers");
pub const DONE: &str = crate::lang::nt!("Done editing");
pub const EDIT_BUTTONS: &str = crate::lang::nt!("Edit buttons");
pub const EDIT_KEYS: &str = crate::lang::nt!("Enter removes. Control and arrows move. Control, Shift and arrows resize.");
pub const WINDOWS_SETTINGS: &str = crate::lang::nt!("Windows Settings");
pub const POWER: &str = crate::lang::nt!("Power");
pub const CAMERA_USED: &str = crate::lang::nt!("Camera was used");
pub const MIC_USED: &str = crate::lang::nt!("Microphone was used");

pub fn add(name: &str) -> String {
    crate::lang::tf("Add {name}", &[&(name)])
}

pub fn take_away(name: &str) -> String {
    crate::lang::tf("Remove {name}", &[&(name)])
}

pub fn battery(charge: u8, plugged: bool) -> String {
    if plugged { crate::lang::tf("{charge}%, plugged in", &[&(charge)]) } else { format!("{charge}%") }
}

pub const RESTORE: &str = crate::lang::nt!("Restore");
pub const THROUGH_THE_DAY: &str = crate::lang::nt!("Through the day");
pub const STILL: &str = crate::lang::nt!("Still");
pub const SAVED: &str = crate::lang::nt!("Saved");

pub fn picture(name: &str) -> String {
    crate::lang::tf("{name}. Control and arrows move what shows.", &[&(name)])
}

pub const ALL_WIDGETS: &str = crate::lang::nt!("All widgets");
pub const PREVIOUS_MONTH: &str = crate::lang::nt!("Previous month");
pub const NEXT_MONTH: &str = crate::lang::nt!("Next month");
pub const ALL_NOTIFICATIONS: &str = crate::lang::nt!("Open notification center");
pub const DATE_SETTINGS: &str = crate::lang::nt!("Date and time settings");
pub const CLEAR_ALL: &str = crate::lang::nt!("Clear all notifications");
pub const MORE_NOTIFICATIONS: &str = crate::lang::nt!("More notifications");
pub const ALLOW_NOTIFICATIONS: &str = crate::lang::nt!("Allow notifications");
pub const EDIT_WIDGETS: &str = crate::lang::nt!("Edit widgets");
pub const MOVE_KEYS: &str = crate::lang::nt!("Control and arrows move. Control, Shift and arrows resize.");

pub fn dismiss(title: &str) -> String {
    crate::lang::tf("Dismiss {title}", &[&(title)])
}

pub fn join(first: &str, second: &str) -> String {
    if first.is_empty() { second.into() } else { format!("{first}. {second}") }
}

pub const SETUP: &str = crate::lang::nt!("Not Another Dock setup");
pub const GET_STARTED: &str = crate::lang::nt!("Get started");
pub const FINISH: &str = crate::lang::nt!("Finish");
pub const SKIP: &str = crate::lang::nt!("Skip for now");
pub const CANCEL: &str = crate::lang::nt!("Cancel");
pub const DELETE_SETTINGS: &str = crate::lang::nt!("Also delete my settings");

pub const USE_WITH_KEYBOARD: &str = crate::lang::nt!("Use with keyboard");
