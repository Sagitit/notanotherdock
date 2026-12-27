//! What Liquid glass is made of. Every part of the dock that's glass asks here for its own set
//! of values. Today they're all the same, one material; settings of their own for a part would
//! be read here and nowhere else.

use crate::config::Config;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

/// A part of the dock made of glass, each in a window of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Part {
    /// The dock and the widgets in it.
    #[default]
    Dock,
    Menu,
    Search,
    ControlCenter,
    NotificationCenter,
    /// Widgets' panels, window previews and the other pop-ups.
    Panel,
    /// The top bar and the widgets on it.
    TopBar,
    /// Widgets on the desktop.
    Desktop,
}

pub const PARTS: usize = 8;

impl Part {
    pub const ALL: [Part; PARTS] = [Part::Dock, Part::Menu, Part::Search, Part::ControlCenter, Part::NotificationCenter, Part::Panel, Part::TopBar, Part::Desktop];

    fn of_class(class: &str) -> Part {
        match class {
            "HarborDockWindow" => Part::Dock,
            "HarborDockMenu" => Part::Menu,
            "HarborDockSearch" => Part::Search,
            "HarborDockQuickSettings" => Part::ControlCenter,
            "HarborDockCalendar" => Part::NotificationCenter,
            "HarborDockTopBar" => Part::TopBar,
            "HarborDockDesktopWidget" => Part::Desktop,
            _ => Part::Panel,
        }
    }

    /// The part window `hwnd` is.
    pub fn of(hwnd: HWND) -> Part {
        let mut name = [0u16; 40];
        let n = unsafe { GetClassNameW(hwnd, &mut name) }.max(0) as usize;
        Part::of_class(&String::from_utf16_lossy(&name[..n]))
    }
}

/// How soft the glass is for each step of the Blur slider (Gaussian sigma, px at 100%).
const FROST: f32 = 2.0;
/// How much of what's behind, when bright, dark glass takes off so white words and pictures read.
const DIM: f32 = 0.24;
/// How milky light glass is, under dark words.
const MILK: f32 = 0.18;
/// What small words add to the dock's tint (of 255) on pop-ups: about a tenth.
const WORDS_TINT: u8 = 26;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Material {
    /// How soft what's behind shows (Gaussian sigma, px at 100%).
    pub blur: f32,
    /// Colour strength (1: as it is).
    pub vivid: f32,
    /// How far the edge bends, in the Settings slider's units.
    pub bend: f32,
    pub dim: f32,
    pub milk: f32,
    /// How strong the dark tint is (%).
    pub tint: f32,
    /// How bright the edge's highlight is (%), and whether it follows the mouse.
    pub rim: f32,
    pub follow: bool,
    /// Added to the dock's tint (of 255).
    pub extra_tint: u8,
}

/// `part`'s glass as the settings have it.
pub fn of(part: Part, cfg: &Config) -> Material {
    let a = &cfg.appearance;
    let words = !matches!(part, Part::Dock | Part::TopBar | Part::Desktop);
    Material {
        // (The frost the dock has had at rest: twice the slider's number.)
        blur: a.liquid_blur * FROST,
        // (The calmer colours: a little livelier than what's behind, no more.)
        vivid: a.liquid_vivid * 1.12,
        bend: a.liquid_bend,
        dim: DIM,
        milk: MILK,
        tint: a.liquid_dark,
        rim: a.liquid_rim,
        follow: a.liquid_follow,
        extra_tint: if words { WORDS_TINT } else { 0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_the_same_glass_but_for_a_little_more_tint_under_words() {
        let cfg = Config::default();
        let dock = of(Part::Dock, &cfg);
        for part in Part::ALL {
            let m = of(part, &cfg);
            assert_eq!(Material { extra_tint: 0, ..m }, dock, "{part:?}");
            assert!(m.extra_tint <= 26, "{part:?}");
        }
        assert_eq!(Part::of_class("HarborDockMenu"), Part::Menu);
        assert_eq!(Part::of_class("HarborDockWindow"), Part::Dock);
        assert_eq!(Part::of_class("Static"), Part::Panel);
    }
}
