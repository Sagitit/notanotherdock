//! What Liquid glass is made of. Every part of the dock that's glass asks here for its own set
//! of values: one material, unless "Same glass everywhere" is off and the part was changed on its
//! own. The dock's values are the settings' own, and what isn't changed for a part follows them.

use crate::config::Config;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetClassNameW, GetWindow};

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

    /// Its name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Part::Dock => "dock",
            Part::Menu => "menu",
            Part::Search => "search",
            Part::ControlCenter => "control_center",
            Part::NotificationCenter => "notification_center",
            Part::Panel => "panel",
            Part::TopBar => "top_bar",
            Part::Desktop => "desktop",
        }
    }

    fn of_class(class: &str) -> Part {
        match class {
            "HarborDockWindow" => Part::Dock,
            "HarborDockMenu" => Part::Menu,
            "HarborDockSearch" => Part::Search,
            "HarborDockQuickSettings" => Part::ControlCenter,
            "HarborDockCalendar" | "HarborDockPopup" => Part::NotificationCenter,
            "HarborDockTopBar" => Part::TopBar,
            "HarborDockDesktopWidget" => Part::Desktop,
            _ => Part::Panel,
        }
    }

    /// The part window `hwnd` is.
    pub fn of(hwnd: HWND) -> Part {
        let class = |hwnd: HWND| {
            let mut name = [0u16; 40];
            let n = unsafe { GetClassNameW(hwnd, &mut name) }.max(0) as usize;
            String::from_utf16_lossy(&name[..n])
        };
        let mut name = class(hwnd);
        // (A control carried out of its panel has a plain window of the panel's own.)
        if name.eq_ignore_ascii_case("static")
            && let Ok(owner) = unsafe { GetWindow(hwnd, GW_OWNER) }
        {
            name = class(owner);
        }
        Part::of_class(&name)
    }
}

/// How soft the glass is for each step of the Blur slider (Gaussian sigma, px at 100%).
const FROST: f32 = 2.0;
/// How much of what's behind, when bright, dark glass takes off so white words and pictures read,
/// and from how bright on. All the rest stays as bright as it is: glass darker than what's round it
/// looks like smoked plastic.
pub const DIM: f32 = 0.3;
pub const DIM_FROM: f32 = 0.62;
/// How much soft grey dark glass mixes into what's behind: a touch, so that it has a body of its
/// own over black. (More of it, and the glass turns to frosted plastic: the colours go.)
const MIST: f32 = 0.05;
/// How milky light glass is, under dark words: white enough to stand out as bright glass, clear enough
/// to keep the colours behind it.
const MILK: f32 = 0.17;
/// How much stronger the colours are in light glass: the white in it takes that much off again.
pub const LIGHT_VIVID: f32 = 1.2;
/// What small words add to the dock's tint (of 255) on pop-ups: a touch of dark, about a tenth of white.
pub const WORDS_DARK: u8 = 5;
pub const WORDS_LIGHT: u8 = 26;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Material {
    /// How soft what's behind shows (Gaussian sigma, px at 100%).
    pub blur: f32,
    /// Colour strength (1: as it is).
    pub vivid: f32,
    /// How far the edge bends, in the Settings slider's units.
    pub bend: f32,
    pub dim: f32,
    pub mist: f32,
    pub milk: f32,
    /// How strong the dark tint is (%).
    pub tint: f32,
    /// How bright the edge's highlight is (%), and whether it follows the mouse.
    pub rim: f32,
    pub follow: bool,
    /// Whether small words stand on it: a little more of the dock's tint.
    pub words: bool,
}

/// `part`'s glass as the settings have it.
pub fn of(part: Part, cfg: &Config) -> Material {
    let a = &cfg.appearance;
    let own = (!a.liquid_same && part != Part::Dock).then(|| a.liquid_parts.get(part.key()).copied()).flatten().unwrap_or_default();
    let words = !matches!(part, Part::Dock | Part::TopBar | Part::Desktop);
    Material {
        // (The frost the dock has had at rest: twice the slider's number.)
        blur: own.blur.unwrap_or(a.liquid_blur) * FROST,
        // (The calmer colours: a little livelier than what's behind, no more.)
        vivid: own.vivid.unwrap_or(a.liquid_vivid) * 1.12,
        bend: own.bend.unwrap_or(a.liquid_bend),
        dim: DIM,
        mist: MIST,
        milk: MILK,
        tint: own.dark.unwrap_or(a.liquid_dark),
        rim: own.rim.unwrap_or(a.liquid_rim),
        follow: a.liquid_follow,
        words,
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
            assert_eq!(Material { words: false, ..m }, dock, "{part:?}");
        }
        assert_eq!(Part::of_class("HarborDockMenu"), Part::Menu);
        assert_eq!(Part::of_class("HarborDockWindow"), Part::Dock);
        assert_eq!(Part::of_class("Static"), Part::Panel);
    }

    #[test]
    fn a_part_with_values_of_its_own_leaves_the_others_as_they_were() {
        let mut cfg = Config::default();
        let before = Part::ALL.map(|p| of(p, &cfg));
        cfg.appearance.liquid_parts.insert(Part::Menu.key().into(), crate::config::PartGlass { bend: Some(7.0), dark: Some(30.0), ..Default::default() });
        // (Not while it's the same glass everywhere.)
        assert_eq!(Part::ALL.map(|p| of(p, &cfg)), before);
        cfg.appearance.liquid_same = false;
        for (part, was) in Part::ALL.into_iter().zip(before) {
            let now = of(part, &cfg);
            assert_eq!(now, if part == Part::Menu { Material { bend: 7.0, tint: 30.0, ..was } } else { was }, "{part:?}");
        }
        // What isn't its own still follows the rest, and it survives the settings file.
        cfg.appearance.liquid_blur = 5.0;
        assert_eq!(of(Part::Menu, &cfg).blur, of(Part::Dock, &cfg).blur);
        let saved: Config = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(saved.appearance, cfg.appearance);
    }
}
