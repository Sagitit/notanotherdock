//! Which build this is, and which effects and widgets are on.

use super::*;

/// The commit this was built from, and `dirty` when the code had changes on top of it.
const COMMIT: &str = env!("DOCK_BUILD_COMMIT");
const DIRTY: &str = env!("DOCK_BUILD_DIRTY");

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Build { version: [u16; 3], commit: [u8; 20], dirty: bool, id: u64, effects: u16, widgets: u16 }

impl Build {
    pub(super) fn current(id: u64, (effects, widgets): (u16, u16)) -> Self {
        let part = |text: &str| text.parse().unwrap_or(0);
        Self {
            version: [part(env!("CARGO_PKG_VERSION_MAJOR")), part(env!("CARGO_PKG_VERSION_MINOR")), part(env!("CARGO_PKG_VERSION_PATCH"))],
            commit: std::array::from_fn(|i| COMMIT.get(i * 2..i * 2 + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).unwrap_or(0)),
            dirty: DIRTY == "1",
            id, effects, widgets,
        }
    }
}

impl std::fmt::Display for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, patch] = self.version;
        write!(f, "build version={major}.{minor}.{patch} git=")?;
        self.commit.iter().try_for_each(|b| write!(f, "{b:02x}"))?;
        write!(f, " dirty={} id={:016x} effects={:04x} widgets={:04x}", u8::from(self.dirty), self.id, self.effects, self.widgets)
    }
}

/// Tells apart two programs built from the same commit (a signed copy differs too): 64-bit
/// FNV-1a of the program file. Reads the whole file: not for the window's thread.
pub(super) fn program_id() -> u64 {
    static ID: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *ID.get_or_init(|| std::env::current_exe().and_then(std::fs::read).map_or(0, |bytes|
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3))))
}

fn bits(on: &[bool]) -> u16 {
    on.iter().enumerate().fold(0, |all, (i, on)| all | u16::from(*on) << i)
}

/// What is switched on, as bits, lowest first. Add new ones at the end: old reports keep
/// their meaning.
pub(super) fn switches(cfg: &crate::config::Config) -> (u16, u16) {
    let (a, b, w, glass) = (&cfg.animation, &cfg.behavior, &cfg.widgets, cfg.glass());
    let effects = [
        cfg.lamp(), a.hover_glide, a.bounce_on_launch, a.reduce_motion,
        glass.blur, glass.liquid, glass.grain, glass.mica,
        b.auto_hide, b.smart_hide, b.hide_taskbar, b.oled_care,
        cfg.previews.window_previews, cfg.status.status_area, cfg.search.whole_dock, cfg.search.floating,
    ];
    let widgets = [
        w.now_playing, w.weather, w.resources, w.stocks, w.battery_hub, w.steam_downloads,
        w.codex_usage, w.claude_usage, b.recycle_bin,
    ];
    (bits(&effects), bits(&widgets))
}

#[test]
fn build_line_holds_only_numbers() {
    let line = Build::current(0xab, (0x3f, 0x1ff)).to_string();
    assert!(line.starts_with(concat!("build version=", env!("CARGO_PKG_VERSION"), " git=")), "{line}");
    assert!(line.ends_with(" id=00000000000000ab effects=003f widgets=01ff"), "{line}");
    let commit = line.split_once("git=").unwrap().1.split(' ').next().unwrap();
    assert!(commit.len() == 40 && commit == COMMIT);
    let mut cfg = crate::config::Config::default();
    cfg.widgets.weather = false;
    let off = switches(&cfg).1;
    cfg.widgets.weather = true;
    assert_eq!(switches(&cfg).1 ^ off, 2);
}
