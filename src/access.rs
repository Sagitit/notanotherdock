//! Windows' accessibility switches the dock follows: "Text size", "Transparency effects" and the
//! contrast themes. ("Animation effects" is in [`crate::motion`].) They're read once and again
//! when Windows says a setting changed: asking costs nothing while the dock is at rest.

use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColor};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::{PCWSTR, w};

/// The biggest the dock's panels, menus and bar grow with "Text size": further than this they no
/// longer fit a laptop's screen.
const MOST_TEXT: u32 = 150;

const OPAQUE: u32 = 1;
const CONTRAST: u32 = 2;
const CONTRAST_DARK: u32 = 4;

static TEXT: AtomicU32 = AtomicU32::new(100);
static SWITCHES: AtomicU32 = AtomicU32::new(0);
static READ: Once = Once::new();

fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size)) };
    ok.is_ok().then_some(value)
}

/// Asks Windows again. True if anything changed.
pub fn refresh() -> bool {
    // (Tests see Windows as it comes, whatever the machine they run on has set.)
    if cfg!(test) {
        return false;
    }
    let text = number(w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor")).unwrap_or(100).clamp(100, MOST_TEXT);
    let see_through = number(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("EnableTransparency")) != Some(0);
    let mut high = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, high.cbSize, Some(&mut high as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    let mut switches = 0;
    if !see_through {
        switches |= OPAQUE;
    }
    if asked.is_ok() && high.dwFlags.contains(HCF_HIGHCONTRASTON) {
        // (A COLORREF: red is the low byte.)
        let c = unsafe { GetSysColor(COLOR_WINDOW) };
        let bright = 299 * (c & 255) + 587 * ((c >> 8) & 255) + 114 * ((c >> 16) & 255);
        switches |= OPAQUE | CONTRAST | if bright < 128_000 { CONTRAST_DARK } else { 0 };
    }
    let (was_text, was) = (TEXT.swap(text, Relaxed), SWITCHES.swap(switches, Relaxed));
    was_text != text || was != switches
}

fn switches() -> u32 {
    READ.call_once(|| {
        refresh();
    });
    SWITCHES.load(Relaxed)
}

/// How much bigger Windows' "Text size" asks for things to be (1.0 as it comes).
pub fn text_scale() -> f32 {
    switches();
    TEXT.load(Relaxed) as f32 / 100.0
}

/// Nothing shows through: "Transparency effects" is off, or a contrast theme is on.
pub fn opaque() -> bool {
    switches() & OPAQUE != 0
}

/// With a contrast theme on, whether its background is a dark one.
pub fn contrast() -> Option<bool> {
    let on = switches();
    (on & CONTRAST != 0).then_some(on & CONTRAST_DARK != 0)
}
