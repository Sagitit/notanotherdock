//! Window previews: hover an open app on the dock and a card pops up above it with a live
//! picture of each of its windows. Click a picture to switch to that window, or its × to close it.
//!
//! Look and motion follow WinUI 3 flyouts: an acrylic (frosted, blurred) panel with a hairline
//! border and 8 px corners that scales up and fades in. Moving to another app makes the panel
//! glide and take its new shape, standing on the dock all the while, as the contents cross-fade. Pointing from one picture to
//! the next slides the highlight over and fades the × and the title's brightness.
//!
//! The pictures are DWM thumbnails: Windows itself draws the live window image into our popup
//! (the same thing the taskbar does). They can't ride on our animations: as the popup opens they
//! fade in once the panel has settled, and as it glides both are moved together, frame by frame.

use crate::gfx::{CardTile, Gfx, ms, v2, v3};
use std::time::Instant;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Popup timers.
pub const WM_APP_PREVIEW_FRAME: u32 = WM_APP + 2;
const TIMER_HIDE: usize = 2;
const TIMER_REGION: usize = 3;
/// Shown see-through a frame ago: it starts growing (see `Stage::start` in morph.rs for why).
const TIMER_POP: usize = 4;
pub const TIMER_RESUME_FADE: usize = 5;

/// Motion (ms), close to WinUI's: flyouts open in ~250 ms with a strong ease-out.
fn open_ms() -> u32 {
    if crate::motion::soft() {
        return crate::motion::ms(320, crate::motion::Kind::Preview);
    }
    crate::motion::ms(pop_spring().1.round() as u32, crate::motion::Kind::Preview)
}
fn close_ms() -> u32 {
    if crate::motion::soft() {
        return crate::motion::ms(80, crate::motion::Kind::Preview);
    }
    crate::motion::ms(170, crate::motion::Kind::Preview)
}

/// The spring a preview opens on (worked out once): a little give, then still.
fn pop_spring() -> &'static (Vec<(f32, f32)>, f32) {
    static S: std::sync::OnceLock<(Vec<(f32, f32)>, f32)> = std::sync::OnceLock::new();
    S.get_or_init(|| crate::morph::spring(0.78, 340.0))
}
fn glide_ms() -> u32 {
    crate::motion::ms(300, crate::motion::Kind::Preview)
}
fn fade_ms() -> u32 {
    crate::motion::ms(140, crate::motion::Kind::Preview)
}

/// The highlight sliding to another picture, and what fades with it.
fn hover_ms() -> u32 {
    crate::motion::ms(180, crate::motion::Kind::Preview)
}
/// A title's opacity while its window isn't pointed at.
const TITLE_REST: f32 = 0.786;

/// Does the highlight slide over to the next picture (rather than fade in there)? Only while it
/// can still be seen on the last one: `left_ms` ago the mouse left that one (0 = still on it).
fn slides(left_ms: Option<u32>, fade_ms: u32, glides: bool) -> bool {
    glides && left_ms.is_some_and(|t| t < fade_ms)
}

/// `rect` (left, top, right, bottom) of a panel `full` big, while the panel is `now` big: titles
/// stay along the top, pictures keep their distance to every side.
fn mapped(rect: [f32; 4], full: (f32, f32), now: (f32, f32)) -> [f32; 4] {
    let k = now.0 / full.0.max(1.0);
    [rect[0] * k, rect[1], rect[2] * k, (now.1 - (full.1 - rect[3])).max(rect[1])]
}

/// The tile under (x, y) in the popup, and whether that's its ×, with the panel `now` (x, y,
/// width, height): as it's drawn then, on the way too. `tiles`: each one's place and its ×'s in
/// the panel `full` big.
fn tile_at(tiles: impl Iterator<Item = ([f32; 4], [f32; 4])>, full: (f32, f32), now: [f32; 4], (x, y): (f32, f32)) -> Option<(usize, bool)> {
    let (x, y) = (x - now[0], y - now[1]);
    let inside = |r: [f32; 4]| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
    tiles.enumerate().find_map(|(i, (rect, close))| {
        let tile = mapped(rect, full, (now[2], now[3]));
        // The × keeps its distance to the tile's right edge.
        let dx = tile[2] - rect[2];
        inside(tile).then(|| (i, inside([close[0] + dx, close[1], close[2] + dx, close[3]])))
    })
}

/// How far a glide is after `t` (0 to 1): the panel's way and shape, and the pictures' cross-fade
/// (over a little sooner).
fn glide_steps(t: f32) -> (f32, f32) {
    let way = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    let f = (t / 0.8).clamp(0.0, 1.0);
    (way, f * f * (3.0 - 2.0 * f))
}

fn between(from: [f32; 4], to: [f32; 4], k: f32) -> [f32; 4] {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k)
}

fn picture_fade(elapsed_ms: f32, delay_ms: f32, duration_ms: f32) -> f32 {
    let k = ((elapsed_ms - delay_ms) / duration_ms.max(1.0)).clamp(0.0, 1.0);
    1.0 - (1.0 - k).powi(3)
}

#[cfg(test)]
mod fade_tests {
    use super::{between, glide_steps, mapped, picture_fade, slides, tile_at};

    #[test]
    fn the_mouse_hits_the_tile_drawn_under_it_during_a_glide() {
        // Two windows in a panel 400 wide, gliding in from the right and still 200 wide.
        let tiles = [([8.0, 8.0, 198.0, 192.0], [166.0, 10.0, 194.0, 38.0]), ([202.0, 8.0, 392.0, 192.0], [360.0, 10.0, 388.0, 38.0])];
        let hit = |now, at| tile_at(tiles.into_iter(), (400.0, 200.0), now, at);
        let (settled, moving) = ([100.0, 50.0, 400.0, 200.0], [300.0, 80.0, 200.0, 170.0]);
        assert_eq!(hit(settled, (150.0, 100.0)), Some((0, false)));
        assert_eq!(hit(settled, (475.0, 75.0)), Some((1, true)));
        // The same spot is on the second window once settled, but on the first one now.
        assert_eq!(hit(settled, (350.0, 150.0)), Some((1, false)));
        assert_eq!(hit(moving, (350.0, 150.0)), Some((0, false)));
        assert_eq!(hit(moving, (480.0, 105.0)), Some((1, true)));
        assert_eq!(hit(moving, (150.0, 100.0)), None);
    }

    #[test]
    fn a_changing_panel_stays_on_the_dock_and_holds_its_pictures() {
        // A wide window's preview (x, y, width, height) to a tall one's; both end at y = 316.
        let (wide, tall) = ([40.0, 110.0, 272.0, 206.0], [130.0, 0.0, 152.0, 316.0]);
        let picture = [16.0, 40.0, 256.0, 190.0];
        assert_eq!(mapped(picture, (272.0, 206.0), (272.0, 206.0)), picture);
        for i in 0..=20 {
            let (k, _) = glide_steps(i as f32 / 20.0);
            let [_, y, w, h] = between(wide, tall, k);
            assert!((y + h - 316.0).abs() < 0.01);
            let [l, t, r, b] = mapped(picture, (272.0, 206.0), (w, h));
            assert!(l > 0.0 && r > l && r < w && t == 40.0 && (h - b - 16.0).abs() < 0.01);
        }
    }

    #[test]
    fn a_glide_starts_and_ends_exactly() {
        assert_eq!(glide_steps(0.0), (0.0, 0.0));
        assert_eq!(glide_steps(1.0), (1.0, 1.0));
        assert_eq!(glide_steps(2.0), (1.0, 1.0));
        assert_eq!(between([1.0; 4], [3.0; 4], 1.0), [3.0; 4]);
    }

    #[test]
    fn highlight_slides_only_while_still_seen_and_when_allowed() {
        assert!(slides(Some(0), 180, true));
        // Over the gap between two pictures and on to the next.
        assert!(slides(Some(30), 180, true));
        assert!(!slides(Some(180), 180, true));
        assert!(!slides(None, 180, true));
        assert!(!slides(Some(0), 180, false));
    }

    #[test]
    fn picture_fade_uses_elapsed_time_at_each_refresh_rate() {
        let expected = picture_fade(100.0, 20.0, 140.0);
        for hz in [60, 90, 120, 144, 165, 240] {
            let frame = (0.1 * hz as f32).round() as u32;
            let elapsed = frame as f32 * 1000.0 / hz as f32;
            // Some rates cannot sample exactly at 100 ms; allow half a frame.
            let tolerance = 3.0 * (500.0 / hz as f32) / 140.0;
            assert!((picture_fade(elapsed, 20.0, 140.0) - expected).abs() <= tolerance);
            assert_eq!(picture_fade(0.0, 20.0, 140.0), 0.0);
            assert_eq!(picture_fade(160.0, 20.0, 140.0), 1.0);
        }
    }
}

struct Tile {
    hwnd: HWND,
    title: String,
    /// The whole tile (title row + picture), in panel pixels: [left, top, right, bottom].
    rect: [f32; 4],
    /// The × button.
    close: [f32; 4],
    /// Where the live picture goes, in panel pixels.
    picture: [f32; 4],
    thumb: Option<isize>,
    /// Stands in for the live picture of a minimized window, and its full size.
    still: Option<(SpriteVisual, f32, f32)>,
    look: Option<TileLook>,
}

/// The parts of a tile that change as the mouse comes and goes; they fade by themselves.
struct TileLook {
    title: SpriteVisual,
    /// In the soft look: the title as it shows while pointed at.
    title_lit: Option<SpriteVisual>,
    close: SpriteVisual,
    /// The × on red, while the mouse is on it.
    close_red: SpriteVisual,
}

/// One set of contents (titles, highlight, icons). Two of them take turns so that switching
/// apps can cross-fade.
struct Layer {
    root: ContainerVisual,
    /// Behind the window pointed at.
    highlight: SpriteVisual,
    highlight_mask: CompositionMaskBrush,
    highlight_color: CompositionColorBrush,
    /// All the titles, each shown by its tile's own visual.
    titles: CompositionDrawingSurface,
    /// The same in white, for the title on the soft look's coloured highlight.
    titles_lit: CompositionDrawingSurface,
    /// The × as it is, and on red.
    close: [CompositionDrawingSurface; 2],
}

/// How visible a set of contents is, 0 to 1.
#[derive(Clone, Copy)]
struct Shown {
    live: f32,
    still: f32,
    /// The titles, × and highlight.
    text: f32,
}

/// The last app's contents, fading out as the panel glides to the next one's.
struct Outgoing {
    tiles: Vec<Tile>,
    size: (f32, f32),
    layer: usize,
    shown: Shown,
}

/// The panel on its way from an older place (x, y, width, height).
struct Glide {
    from: [f32; 4],
    start: Instant,
    ms: f32,
}

pub struct Preview {
    pub hwnd: HWND,
    gfx: Gfx,
    panel: ContainerVisual,
    round: crate::gfx::Rounded,
    layers: [Layer; 2],
    /// The minimized windows' pictures.
    stills: ContainerVisual,
    current: usize,
    tiles: Vec<Tile>,
    shown: Shown,
    outgoing: Option<Outgoing>,
    glide: Option<Glide>,
    scale: f32,
    /// The soft look that goes with liquid glass: rounder, with a coloured highlight that's
    /// under the mouse at once.
    soft: bool,
    /// Where the panel goes (within the popup) and its size.
    panel_at: (f32, f32),
    panel_size: (f32, f32),
    /// Where it is now: x, y, width, height.
    now: [f32; 4],
    /// The point it grows from and shrinks back to, within the panel.
    centre: (f32, f32),
    /// The popup window's corner. It has room for the panel wherever it glides; only the panel
    /// takes the mouse.
    win: (i32, i32),
    /// Which dock item the popup belongs to (None = hidden or closing).
    pub key: Option<String>,
    /// The windows it shows, to notice when they change.
    pub windows: Vec<HWND>,
    hover: Option<usize>,
    hover_close: bool,
    /// When the mouse left the last picture it was on.
    unhovered: Option<Instant>,
    tracking: bool,
    /// Where it last was in the popup.
    mouse: (f32, f32),
    /// Pictures fade in from this moment (after a delay while the panel moves).
    fade_from: Option<Instant>,
    fade_delay_ms: u32,
    frames: crate::frames::FrameClock,
    /// Still growing until then: clicks wait (what's drawn isn't where it will be).
    growing_until: Option<Instant>,
    /// Still shrinking away until then: opened again before, it turns round from there.
    closing_until: Option<Instant>,
}

impl Preview {
    pub fn new(dock_gfx: &Gfx) -> Option<Preview> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("HarborDockPreview"),
                w!("Not Another Dock preview"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                HINSTANCE(instance.0),
                None,
            )
            .ok()?;
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
            let no_round = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
            let gfx = Gfx::new(&dock_gfx.engine(), hwnd).ok()?;
            gfx.never_mirrored();
            let c = gfx.compositor.clone();
            let build = || -> Result<(ContainerVisual, crate::gfx::Rounded, [Layer; 2], ContainerVisual)> {
                // The panel: acrylic = blurred backdrop + tint, rounded, with a hairline border.
                let panel = c.CreateContainerVisual()?;
                panel.SetOpacity(0.0)?;
                let r = 8.0 * dock_gfx_scale();
                if let Ok(backdrop) = c.CreateHostBackdropBrush() {
                    let blur = c.CreateSpriteVisual()?;
                    blur.SetBrush(&backdrop)?;
                    blur.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                    panel.Children()?.InsertAtTop(&blur)?;
                }
                // Keep the tint in sync with the title and button colors.
                let tint = c.CreateSpriteVisual()?;
                tint.SetBrush(&c.CreateColorBrushWithColor(crate::gfx::panel_tint(crate::material::Part::Panel, crate::settings::popup_dark()))?)?;
                tint.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                panel.Children()?.InsertAtTop(&tint)?;
                // Contents of another size than the panel's now are cut at its edges.
                let contents = c.CreateContainerVisual()?;
                contents.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                contents.SetClip(&c.CreateInsetClip()?)?;
                panel.Children()?.InsertAtTop(&contents)?;
                let mut layers = Vec::new();
                for _ in 0..2 {
                    let root = c.CreateContainerVisual()?;
                    root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
                    root.SetOpacity(0.0)?;
                    let highlight = c.CreateSpriteVisual()?;
                    let highlight_color = c.CreateColorBrush()?;
                    let highlight_mask = c.CreateMaskBrush()?;
                    highlight_mask.SetSource(&highlight_color)?;
                    highlight.SetBrush(&highlight_mask)?;
                    highlight.SetOpacity(0.0)?;
                    root.Children()?.InsertAtTop(&highlight)?;
                    contents.Children()?.InsertAtTop(&root)?;
                    let titles = gfx.new_surface(10.0, 10.0)?;
                    let titles_lit = gfx.new_surface(10.0, 10.0)?;
                    let close = [gfx.new_surface(10.0, 10.0)?, gfx.new_surface(10.0, 10.0)?];
                    layers.push(Layer { root, highlight, highlight_mask, highlight_color, titles, titles_lit, close });
                }
                let stills = c.CreateContainerVisual()?;
                contents.Children()?.InsertAtTop(&stills)?;
                // Smooth rounded corners and a hairline border on top of everything.
                let mut round = crate::gfx::Rounded::new(&panel);
                round.fit(&gfx, &panel, r, 1.0, windows::UI::Color { A: 0x2A, R: 255, G: 255, B: 255 })?;
                gfx.root.Children()?.InsertAtTop(&panel)?;
                let mut it = layers.into_iter();
                Ok((panel, round, [it.next().unwrap(), it.next().unwrap()], stills))
            };
            let (panel, round, layers, stills) = build().ok()?;
            Some(Preview {
                hwnd,
                gfx,
                panel,
                round,
                layers,
                stills,
                current: 0,
                tiles: Vec::new(),
                shown: Shown { live: 0.0, still: 0.0, text: 0.0 },
                outgoing: None,
                glide: None,
                scale: 0.0,
                soft: false,
                panel_at: (0.0, 0.0),
                panel_size: (0.0, 0.0),
                now: [0.0; 4],
                centre: (0.0, 0.0),
                win: (0, 0),
                key: None,
                windows: Vec::new(),
                hover: None,
                hover_close: false,
                unhovered: None,
                tracking: false,
                mouse: (0.0, 0.0),
                fade_from: None,
                fade_delay_ms: 0,
                frames: crate::frames::FrameClock::new(),
                growing_until: None,
                closing_until: None,
            })
        }
    }

    pub fn visible(&self) -> bool {
        self.key.is_some()
    }

    /// Shows the popup for one app's windows, centred above `anchor_x` with its bottom at
    /// `bottom` (screen pixels), kept inside `screen`. If it's already open for another app,
    /// it glides over. `icon` stands in for minimized windows, which have no live picture.
    pub fn show(&mut self, key: &str, windows: &[HWND], icon: Option<CompositionBrush>, anchor_x: f32, bottom: f32, from_y: Option<f32>, screen: RECT, scale: f32) {
        let was_open = self.visible();
        // Already open: what it showed fades out as the panel glides over.
        self.drop_outgoing();
        let outgoing = was_open.then(|| Outgoing { tiles: std::mem::take(&mut self.tiles), size: self.panel_size, layer: self.current, shown: self.shown });
        self.clear_thumbs();
        self.outgoing = outgoing;
        if !was_open {
            // (Opened again before it was gone: its last pictures are still there.)
            let _ = self.stills.Children().map(|k| k.RemoveAll());
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_HIDE);
        }
        let s = scale;
        let soft = crate::settings::soft_look();
        let restyle = soft != self.soft;
        self.soft = soft;
        if s != self.scale || restyle {
            for layer in &self.layers {
                if let Ok(mask) = self.gfx.rounded_brush(if soft { 13.0 } else { 6.0 } * s, None) {
                    let _ = layer.highlight_mask.SetMask(&mask);
                }
            }
        }
        self.scale = s;
        let n = windows.len().max(1) as f32;
        // Sizes at 100% scaling. Every picture is the same height and as wide as its window's
        // shape needs (a tall window gets a narrow tile, a wide one a wide tile); all of it
        // shrinks together if the panel wouldn't fit across the screen.
        let (pad, gap, title_h, inner) = (8.0 * s, 4.0 * s, 32.0 * s, 8.0 * s);
        let aspects: Vec<f32> = windows
            .iter()
            .map(|&hwnd| {
                let snapshot_size = if unsafe { IsIconic(hwnd).as_bool() } { crate::snapshot::preview_dimensions(hwnd) } else { None };
                let (w, h) = match snapshot_size {
                    Some((w, h)) => (w as f32, h as f32),
                    None => {
                        let mut r = RECT::default();
                        let live = !unsafe { IsIconic(hwnd).as_bool() } && unsafe { GetWindowRect(hwnd, &mut r) }.is_ok();
                        if live { ((r.right - r.left) as f32, (r.bottom - r.top) as f32) } else { (16.0, 10.0) }
                    }
                };
                // Very tall or very wide windows stay readable.
                (w / h.max(1.0)).clamp(0.5, 2.4)
            })
            .collect();
        let room = (screen.right - screen.left) as f32 - 24.0 * s;
        // Narrowest a tile gets, so its title and × button fit.
        let min_box = 120.0 * s;
        // Pictures are taller for tall windows, so a narrow window still fills its tile's width
        // instead of sitting small in the middle of it.
        let narrowest = aspects.iter().copied().fold(f32::MAX, f32::min);
        let mut box_h = (150.0 * s).max((min_box / narrowest).min(260.0 * s));
        let widths = |bh: f32| -> Vec<f32> { aspects.iter().map(|a| (bh * a).max(min_box)).collect() };
        let needed = |ws: &[f32]| ws.iter().map(|bw| bw + inner * 2.0).sum::<f32>() + (n - 1.0) * gap + pad * 2.0;
        let mut box_ws = widths(box_h);
        let full = needed(&box_ws);
        if full > room {
            box_h = (box_h * room / full).max(60.0 * s);
            box_ws = widths(box_h).into_iter().map(|bw| bw * (room / full).max(0.4)).collect();
        }
        let box_ws: Vec<f32> = box_ws.into_iter().map(|bw| bw.round()).collect();
        let box_h = box_h.round();
        let tile_h = title_h + box_h + inner;
        let w = needed(&box_ws).min(room.max(box_ws.first().copied().unwrap_or(min_box) + inner * 2.0 + pad * 2.0)).ceil();
        let h = (tile_h + pad * 2.0).ceil();

        // The popup spans the display's width so the panel can glide along it, and is as tall as
        // any panel gets (beside a side dock: as the display), so it can grow and glide upwards.
        let (win_x, win_w) = (screen.left, screen.right - screen.left);
        let panel_top = ((bottom - h).round() as i32).max(screen.top+(8.*s) as i32);
        let tallest = (title_h + 260.0 * s + inner + pad * 2.0).ceil();
        let (win_y, win_end) = if from_y.is_some() { (screen.top, screen.bottom) } else { (((bottom - tallest).round() as i32).max(screen.top), 0) };
        let win_y = win_y.min(panel_top);
        let win_h = win_end.max(panel_top + h as i32) - win_y;
        let y = (panel_top - win_y) as f32;
        let x = crate::gfx::fit(anchor_x - w / 2.0, screen.left as f32 + 8.0 * s, screen.right as f32 - w - 8.0 * s) - win_x as f32;
        let x = x.round();
        if !was_open {
            let left = win_x + x as i32;
            crate::lens::popup_over(RECT { left, top: panel_top, right: left + w as i32, bottom: panel_top + h as i32 });
            self.round.retint();
        }

        let c = self.gfx.compositor.clone();
        let old = self.current;
        let new = if was_open { 1 - old } else { old };
        let layer = &self.layers[new];
        self.clear_layer(new);
        let _ = layer.highlight.SetImplicitAnimations(None::<&ImplicitAnimationCollection>);
        let _ = layer.highlight.StopAnimation(&HSTRING::from("Opacity"));
        let _ = layer.highlight.SetOpacity(0.0);
        let fades = if soft { None } else { self.hover_animations(false) };
        let mut left = pad;
        for (i, &hwnd) in windows.iter().enumerate() {
            let box_w = box_ws[i];
            let tile_w = box_w + inner * 2.0;
            let rect = [left, pad, left + tile_w, pad + tile_h];
            let cs = 28.0 * s;
            // The × sits centred in the title band (above the picture), like the title.
            let close = [rect[2] - 4.0 * s - cs, pad + (title_h - cs) / 2.0, rect[2] - 4.0 * s, pad + (title_h + cs) / 2.0];
            let picture = [left + inner, pad + title_h, left + inner + box_w, pad + title_h + box_h];
            let snap = if unsafe { IsIconic(hwnd).as_bool() } { crate::snapshot::get_preview(hwnd) } else { None };
            let mut still = None;
            if let Some(snap) = snap {
                // Minimized: Windows has no live picture, so show how it looked last.
                if let (Ok(surface), Ok(sprite)) = (self.gfx.image_surface(&snap.pixels, snap.w, snap.h), c.CreateSpriteVisual()) {
                    let (sw, sh) = (snap.w as f32, snap.h as f32);
                    let k = (box_w / sw).min(box_h / sh);
                    let (dw, dh) = ((sw * k).round(), (sh * k).round());
                    if let Ok(brush) = c.CreateSurfaceBrushWithSurface(&surface) {
                        let _ = brush.SetStretch(CompositionStretch::Fill);
                        let _ = sprite.SetBrush(&brush);
                    }
                    still = Some((sprite, dw, dh));
                }
            } else if unsafe { IsIconic(hwnd).as_bool() } {
                // Minimized and never seen: show the app's icon instead of a picture.
                if let (Some(brush), Ok(sprite)) = (icon.as_ref(), c.CreateSpriteVisual()) {
                    let sz = (box_h * 0.45).min(64.0 * s);
                    let _ = sprite.SetBrush(brush);
                    still = Some((sprite, sz, sz));
                }
            }
            if let Some((sprite, ..)) = &still {
                let _ = sprite.SetOpacity(0.0);
                let _ = self.stills.Children().map(|k| k.InsertAtTop(sprite));
            }
            let look = self.tile_look(layer, (w, h), rect, close, fades.as_ref()).ok();
            self.tiles.push(Tile { hwnd, title: window_title(hwnd), rect, close, picture, thumb: None, still, look });
            left += tile_w + gap;
        }

        self.hover = None;
        self.hover_close = false;
        self.unhovered = None;
        self.key = Some(key.to_string());
        self.windows = windows.to_vec();
        self.panel_at = (x, y);
        self.panel_size = (w, h);
        // The icon: below the panel, or beside it for a side dock.
        self.centre = match from_y {
            Some(y) => ((anchor_x - win_x as f32 - x).clamp(0.0, w), (y - panel_top as f32).clamp(0.0, h)),
            None => (w / 2.0, h),
        };
        self.current = new;
        self.redraw();

        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, win_x, win_y, win_w, win_h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            crate::liquid::refresh();
        }
        if restyle {
            let r = if soft { 18.0 } else { 8.0 } * dock_gfx_scale();
            let _ = self.round.fit(&self.gfx, &self.panel, r, 1.0, windows::UI::Color { A: 0x2A, R: 255, G: 255, B: 255 });
        }
        let old_win = std::mem::replace(&mut self.win, (win_x, win_y));
        self.fade_from = None;

        if was_open {
            // Glide from where it is to the new spot and shape; the contents cross-fade. (Reduce
            // motion: only the fade, in the new spot.)
            let [ox, oy, ow, oh] = self.now;
            let from = [ox + (old_win.0 - win_x) as f32, oy + (old_win.1 - win_y) as f32, ow, oh];
            // Mouse area: both spots while moving, then just the new one.
            self.set_region([from[0].min(x), from[1].min(y), (from[0] + ow).max(x + w), (from[1] + oh).max(y + h)]);
            self.register_pictures();
            let ms = glide_ms();
            unsafe {
                SetTimer(self.hwnd, TIMER_REGION, ms + 20, None);
            }
            self.glide = Some(Glide { from: if crate::motion::reduced() { [x, y, w, h] } else { from }, start: Instant::now(), ms: ms as f32 });
            self.step_glide(0.0);
            self.frames.start(self.hwnd, WM_APP_PREVIEW_FRAME);
        } else {
            // Open: appear in place, growing from just below the icon and fading in.
            self.place_panel([x, y, w, h]);
            let _ = self.panel.SetCenterPoint(v3(self.centre.0, self.centre.1, 0.0));
            let _ = self.layers[1 - new].root.SetOpacity(0.0);
            self.shown = Shown { live: 0.0, still: 1.0, text: 1.0 };
            self.show_layer(new, 1.0);
            // (Still going away: it turns round from where it is. Reduce motion: no growing.)
            let closing = self.closing_until.is_some_and(|t| Instant::now() < t);
            if !closing {
                let k = if self.fade_only() { 1.0 } else if crate::motion::soft() { 0.6 } else { 0.35 };
                let _ = self.panel.SetScale(v3(k, k, 1.0));
                let _ = self.panel.SetOpacity(0.0);
            }
            self.closing_until = None;
            self.growing_until = Some(Instant::now() + std::time::Duration::from_millis(25 + open_ms() as u64 * 3 / 5));
            if closing {
                self.pop(true);
            } else {
                // From nothing: a frame see-through first, or after a quiet spell it would just appear.
                unsafe {
                    SetTimer(self.hwnd, TIMER_POP, 25, None);
                }
            }
            // (A little wider while it springs: it gives a touch past its size.)
            let give = (w * 0.03).ceil();
            self.set_region([x - give, y, x + w + give, y + h]);
            unsafe {
                SetTimer(self.hwnd, TIMER_REGION, open_ms() + 20, None);
            }
            // The live pictures once it has nearly finished growing (they don't shrink with it).
            self.register_pictures();
            self.fade_from = Some(Instant::now());
            self.fade_delay_ms = open_ms() * 3 / 5;
            self.place(&self.tiles, self.panel_size, self.shown);
            self.frames.start(self.hwnd, WM_APP_PREVIEW_FRAME);
        }
    }

    /// Closes the popup with a quick fade.
    pub fn hide(&mut self) {
        if self.key.take().is_none() {
            return;
        }
        self.clear_thumbs();
        self.windows.clear();
        self.hover = None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_POP);
        }
        self.growing_until = None;
        self.closing_until = Some(Instant::now() + std::time::Duration::from_millis(close_ms() as u64));
        self.pop(false);
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_REGION);
            SetTimer(self.hwnd, TIMER_HIDE, close_ms() + 10, None);
        }
    }

    /// Popup timers (sent to the popup window).
    pub fn on_timer(&mut self, id: usize) {
        match id {
            TIMER_RESUME_FADE => {
                unsafe { let _ = KillTimer(self.hwnd, id); }
                if self.fade_from.is_some() || self.glide.is_some() {
                    self.frames.stop();
                    self.frames.start(self.hwnd, WM_APP_PREVIEW_FRAME);
                }
            }
            TIMER_POP => {
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_POP);
                }
                if self.key.is_some() {
                    // Clicks wait until it has grown most of the way, counted from now it starts.
                    self.growing_until = Some(Instant::now() + std::time::Duration::from_millis(open_ms() as u64 * 3 / 5));
                    self.pop(true);
                }
            }
            TIMER_HIDE => unsafe {
                let _ = KillTimer(self.hwnd, TIMER_HIDE);
                if self.key.is_none() {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                    // Let go of the minimized windows' pictures until it opens again.
                    self.clear_layer(0);
                    self.clear_layer(1);
                    let _ = self.stills.Children().map(|k| k.RemoveAll());
                }
            },
            TIMER_REGION => {
                unsafe {
                    let _ = KillTimer(self.hwnd, TIMER_REGION);
                }
                if self.visible() {
                    self.step_glide(1.0);
                    let ((x, y), (w, h)) = (self.panel_at, self.panel_size);
                    self.set_region([x, y, x + w, y + h]);
                    // The layer that faded out is done: let go of its pictures.
                    self.clear_layer(1 - self.current);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ live pictures

    /// Asks Windows for the live pictures (they show once placed).
    fn register_pictures(&mut self) {
        for t in &mut self.tiles {
            if unsafe { IsIconic(t.hwnd).as_bool() } {
                continue;
            }
            if let Ok(id) = unsafe { DwmRegisterThumbnail(self.hwnd, t.hwnd) } {
                t.thumb = Some(id);
            }
        }
    }

    pub fn on_frame(&mut self, generation: usize) {
        if !self.frames.arrived(self.hwnd, WM_APP_PREVIEW_FRAME, generation) { return; }
        if let Some(g) = &self.glide {
            let t = g.start.elapsed().as_secs_f32() * 1000.0 / g.ms.max(1.0);
            self.step_glide(t);
        } else if let Some(t0) = self.fade_from {
            let k = picture_fade(t0.elapsed().as_secs_f32() * 1000.0, self.fade_delay_ms as f32, fade_ms() as f32);
            self.shown.live = k;
            self.place(&self.tiles, self.panel_size, self.shown);
            if k >= 1.0 {
                self.fade_from = None;
            }
        }
        if self.glide.is_none() && self.fade_from.is_none() {
            self.frames.stop();
        }
    }

    /// Moves the panel and everything in it to `t` (0 to 1) of its glide; at 1 it's over.
    fn step_glide(&mut self, t: f32) {
        let Some(g) = &self.glide else { return };
        let ((x, y), (w, h)) = (self.panel_at, self.panel_size);
        let (way, k) = glide_steps(t);
        self.place_panel(between(g.from, [x, y, w, h], way));
        // One title goes before the other comes: two over each other can't be read.
        self.shown = Shown { live: k, still: k, text: (k * 2.0 - 1.0).max(0.0) };
        self.show_layer(self.current, self.shown.text);
        self.place(&self.tiles, self.panel_size, self.shown);
        if t >= 1.0 {
            self.glide = None;
            self.drop_outgoing();
            let _ = self.panel.SetCenterPoint(v3(self.centre.0, self.centre.1, 0.0));
            // The pictures may have moved under a mouse that lies still.
            if self.tracking {
                self.hover_under_mouse();
            }
        } else if let Some(out) = &self.outgoing {
            // (The old pictures stay a little longer, so the panel never looks empty.)
            let left = 1.0 - k * k;
            let shown = Shown { live: out.shown.live * left, still: out.shown.still * left, text: out.shown.text * (1.0 - k * 2.0).max(0.0) };
            self.show_layer(out.layer, shown.text);
            self.place(&out.tiles, out.size, shown);
        }
    }

    fn place_panel(&mut self, now: [f32; 4]) {
        self.now = now;
        crate::lens::panel_at(self.hwnd, now);
        let _ = self.panel.SetOffset(v3(now[0], now[1], 0.0));
        let _ = self.panel.SetSize(v2(now[2], now[3]));
    }

    fn show_layer(&self, i: usize, opacity: f32) {
        let _ = self.layers[i].root.SetOpacity(opacity);
    }

    /// Puts the titles and pictures of a panel `full` big where they are in the panel as it is now.
    fn place(&self, tiles: &[Tile], full: (f32, f32), shown: Shown) {
        let [px, py, pw, ph] = self.now;
        for t in tiles {
            let tile = mapped(t.rect, full, (pw, ph));
            if let Some(look) = &t.look {
                let shift = (tile[0] + tile[2] - t.rect[0] - t.rect[2]) / 2.0;
                for v in std::iter::once(&look.title).chain(&look.title_lit) {
                    let _ = v.SetOffset(v3(shift, 0.0, 0.0));
                }
                for v in [&look.close, &look.close_red] {
                    let _ = v.SetOffset(v3(t.close[0].round() + tile[2] - t.rect[2], t.close[1].round(), 0.0));
                }
            }
            let [l, top, r, b] = mapped(t.picture, full, (pw, ph));
            let (bw, bh) = (r - l, b - top);
            // As big as fits, in the middle.
            let fit = |w: f32, h: f32| {
                let k = (bw / w).min(bh / h).min(1.0);
                (l + (bw - w * k) / 2.0, top + (bh - h * k) / 2.0, w * k, h * k)
            };
            if let Some((sprite, w, h)) = &t.still {
                let (x, y, w, h) = fit(*w, *h);
                let still = self.glide.is_none();
                let (x, y) = if still { (x.round(), y.round()) } else { (x, y) };
                let _ = sprite.SetOffset(v3(x, y, 0.0));
                let _ = sprite.SetSize(v2(w, h));
                let _ = sprite.SetOpacity(shown.still);
            }
            let Some(id) = t.thumb else { continue };
            let src = unsafe { DwmQueryThumbnailSourceSize(id) }.unwrap_or(SIZE { cx: 16, cy: 10 });
            // Just the window as you see it: without the invisible resize borders around it.
            let visible = visible_part(t.hwnd, src);
            let (x, y, w, h) = fit((visible.right - visible.left).max(1) as f32, (visible.bottom - visible.top).max(1) as f32);
            // Slide up a few pixels as it fades in (gliding, it moves with the panel).
            let rise = if self.glide.is_some() { 0.0 } else { (1.0 - shown.live) * 6.0 * self.scale };
            let (x, y) = (px + x, py + y + rise);
            let opacity = (shown.live * 255.0).round() as u8;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: RECT { left: x.round() as i32, top: y.round() as i32, right: (x + w).round() as i32, bottom: (y + h).round() as i32 },
                rcSource: visible,
                opacity,
                fVisible: if opacity > 0 { TRUE } else { FALSE },
                fSourceClientAreaOnly: FALSE,
                ..Default::default()
            };
            let _ = unsafe { DwmUpdateThumbnailProperties(id, &props) };
        }
    }

    /// Empties a layer (but for its highlight) so the pictures it held are freed.
    fn clear_layer(&self, i: usize) {
        let layer = &self.layers[i];
        let _ = layer.root.Children().map(|k| {
            let _ = k.RemoveAll();
            let _ = k.InsertAtTop(&layer.highlight);
        });
    }

    fn clear_thumbs(&mut self) {
        unsafe { let _ = KillTimer(self.hwnd, TIMER_RESUME_FADE); }
        self.fade_from = None;
        self.glide = None;
        self.frames.stop();
        self.drop_outgoing();
        let tiles = std::mem::take(&mut self.tiles);
        // (The minimized windows' pictures stay while the popup fades away; see TIMER_HIDE.)
        Self::unregister(&tiles);
    }

    fn unregister(tiles: &[Tile]) {
        for id in tiles.iter().filter_map(|t| t.thumb) {
            let _ = unsafe { DwmUnregisterThumbnail(id) };
        }
    }

    /// Lets go of the last app's contents.
    fn drop_outgoing(&mut self) {
        let Some(out) = self.outgoing.take() else { return };
        self.show_layer(out.layer, 0.0);
        Self::unregister(&out.tiles);
        for (sprite, ..) in out.tiles.iter().filter_map(|t| t.still.as_ref()) {
            let _ = self.stills.Children().map(|k| k.Remove(sprite));
        }
    }

    // ------------------------------------------------------------ drawing & motion

    pub fn theme_changed(&self) {
        self.round.retint();
        if self.visible() { self.redraw(); }
    }

    /// Draws the titles and × buttons, and colours the highlight.
    fn redraw(&self) {
        let tiles: Vec<CardTile> = self.tiles.iter().map(|t| CardTile { rect: t.rect, close: t.close, title: t.title.clone() }).collect();
        let layer = &self.layers[self.current];
        let dark = crate::settings::popup_dark();
        let color = if self.soft {
            let c = crate::settings::soft_accent(dark);
            let byte = |v: f32| (v * 255.0).round() as u8;
            windows::UI::Color { A: 255, R: byte(c.r), G: byte(c.g), B: byte(c.b) }
        } else {
            // SubtleFillColorSecondary.
            let ink = if dark { 255 } else { 0 };
            windows::UI::Color { A: 15, R: ink, G: ink, B: ink }
        };
        let _ = layer.highlight_color.SetColor(color);
        let _ = self.gfx.draw_preview_titles(&layer.titles, self.panel_size.0, self.panel_size.1, self.scale, &tiles, false);
        if self.soft {
            let _ = self.gfx.draw_preview_titles(&layer.titles_lit, self.panel_size.0, self.panel_size.1, self.scale, &tiles, true);
        }
        for (surface, red) in layer.close.iter().zip([false, true]) {
            let _ = self.gfx.draw_preview_close(surface, self.scale, red, self.soft);
        }
    }

    /// How things move as the mouse goes over the pictures: fading, and `slide`: gliding too.
    fn hover_animations(&self, slide: bool) -> Option<ImplicitAnimationCollection> {
        let animations = self.gfx.implicit_animations(hover_ms()).ok()?;
        if !slide {
            for key in ["Offset", "Size", "Scale"] {
                let _ = animations.Remove(&HSTRING::from(key));
            }
        }
        Some(animations)
    }

    /// A tile's title and × buttons, added to `layer` (`panel` big), not pointed at yet.
    fn tile_look(&self, layer: &Layer, panel: (f32, f32), rect: [f32; 4], close: [f32; 4], fades: Option<&ImplicitAnimationCollection>) -> Result<TileLook> {
        let c = &self.gfx.compositor;
        let add = |surface: &CompositionDrawingSurface, opacity: f32| -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetBrush(&c.CreateSurfaceBrushWithSurface(surface)?)?;
            v.SetOpacity(opacity)?;
            v.SetImplicitAnimations(fades)?;
            layer.root.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        // The whole panel's titles, cut down to this one: each letter stays on its own pixel.
        let words = |surface: &CompositionDrawingSurface, opacity: f32| -> Result<SpriteVisual> {
            let v = add(surface, opacity)?;
            v.SetSize(v2(panel.0, panel.1))?;
            v.SetClip(&c.CreateInsetClipWithInsets(rect[0], rect[1], panel.0 - rect[2], panel.1 - rect[3])?)?;
            Ok(v)
        };
        let title = words(&layer.titles, TITLE_REST)?;
        let title_lit = if self.soft { Some(words(&layer.titles_lit, 0.0)?) } else { None };
        let button = |surface: &CompositionDrawingSurface| -> Result<SpriteVisual> {
            let v = add(surface, 0.0)?;
            let side = crate::gfx::preview_close_px(self.scale) as f32;
            v.SetSize(v2(side, side))?;
            v.SetOffset(v3(close[0].round(), close[1].round(), 0.0))?;
            Ok(v)
        };
        Ok(TileLook { title, title_lit, close: button(&layer.close[0])?, close_red: button(&layer.close[1])? })
    }

    /// The mouse is on window `hover` now (and on its ×), or on none.
    fn set_hover(&mut self, hover: Option<usize>, close: bool) {
        let was = self.hover;
        if hover == was && close == self.hover_close {
            return;
        }
        self.hover = hover;
        self.hover_close = close;
        for (i, t) in self.tiles.iter().enumerate() {
            let Some(look) = &t.look else { continue };
            let on = hover == Some(i);
            let _ = look.title.SetOpacity(if !on { TITLE_REST } else if look.title_lit.is_some() { 0.0 } else { 1.0 });
            if let Some(lit) = &look.title_lit {
                let _ = lit.SetOpacity(if on { 1.0 } else { 0.0 });
            }
            let _ = look.close.SetOpacity(if on && !close { 1.0 } else { 0.0 });
            let _ = look.close_red.SetOpacity(if on && close { 1.0 } else { 0.0 });
        }
        if hover == was {
            return;
        }
        let left_ms = if was.is_some() { Some(0) } else { self.unhovered.map(|t| t.elapsed().as_millis() as u32) };
        self.unhovered = was.map(|_| Instant::now());
        let highlight = &self.layers[self.current].highlight;
        // In the soft look it's under the mouse in the same frame, leaving nothing behind.
        let glides = if self.soft { None } else { self.hover_animations(slides(left_ms, hover_ms(), crate::motion::hover_glides())) };
        let _ = highlight.SetImplicitAnimations(glides.as_ref());
        if let Some(t) = hover.and_then(|i| self.tiles.get(i)) {
            let [l, top, r, b] = t.rect.map(f32::round);
            let _ = highlight.SetOffset(v3(l, top, 0.0));
            let _ = highlight.SetSize(v2(r - l, b - top));
        }
        let _ = highlight.SetOpacity(if hover.is_some() { 1.0 } else { 0.0 });
    }

    fn fade_only(&self) -> bool {
        // Minimized windows' pictures spring open with the rest: their text is only
        // resampled while the panel grows, and lands sharp at full size.
        crate::motion::reduced()
    }

    /// Springs out of the icon or shrinks back towards it as it fades.
    fn pop(&self, open: bool) {
        let c = &self.gfx.compositor;
        let run = || -> Result<()> {
            let (frames, total) = pop_spring();
            let a = c.CreateVector3KeyFrameAnimation()?;
            let fade = c.CreateScalarKeyFrameAnimation()?;
            // Reduce motion: it only fades, where it is.
            let still = self.fade_only();
            if open && still {
                a.InsertKeyFrame(1.0, v3(1.0, 1.0, 1.0))?;
                a.SetDuration(ms(1))?;
                fade.InsertKeyFrame(1.0, 1.0)?;
                fade.SetDuration(ms(crate::motion::ms(160, crate::motion::Kind::Preview)))?;
            } else if open && crate::motion::soft() {
                // To a touch past its width, and back.
                let soft = c.CreateCubicBezierEasingFunction(v2(0.2, 0.7), v2(0.3, 1.0))?;
                a.InsertKeyFrameWithEasingFunction(0.52, v3(1.019, 1.0, 1.0), &soft)?;
                a.InsertKeyFrameWithEasingFunction(1.0, v3(1.0, 1.0, 1.0), &soft)?;
                a.SetDuration(ms(open_ms()))?;
                fade.InsertKeyFrame(1.0, 1.0)?;
                fade.SetDuration(ms(crate::motion::ms(100, crate::motion::Kind::Preview)))?;
            } else if open {
                let linear = c.CreateLinearEasingFunction()?;
                for &(t, k) in frames.iter().skip(1) {
                    // Gives a little past full width, but not upwards: the window ends there.
                    let e = format!("this.StartingValue + (Vector3(1, 1, 1) - this.StartingValue) * {k:.5}");
                    let e = if k > 1.0 { format!("Vector3(({e}).X, 1, 1)") } else { e };
                    a.InsertExpressionKeyFrameWithEasingFunction(t, &HSTRING::from(e), &linear)?;
                }
                a.SetDuration(ms(crate::motion::ms(total.round() as u32, crate::motion::Kind::Preview)))?;
                fade.InsertKeyFrame(1.0, 1.0)?;
                fade.SetDuration(ms(crate::motion::ms(80, crate::motion::Kind::Preview)))?;
            } else {
                let ease = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.9, 0.5))?;
                let k = if still || crate::motion::soft() { 1.0 } else { 0.4 };
                a.InsertKeyFrameWithEasingFunction(1.0, v3(k, k, 1.0), &ease)?;
                a.SetDuration(ms(close_ms()))?;
                fade.InsertKeyFrame(1.0, 0.0)?;
                fade.SetDuration(ms(close_ms()))?;
            }
            self.panel.StartAnimation(&HSTRING::from("Scale"), &a)?;
            self.panel.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
            Ok(())
        };
        if run().is_err() {
            let k = if open { 1.0 } else { 0.4 };
            let _ = self.panel.SetScale(v3(k, k, 1.0));
            let _ = self.panel.SetOpacity(if open { 1.0 } else { 0.0 });
        }
    }

    /// Only the panel (`area`: left, top, right, bottom in the popup) takes the mouse.
    fn set_region(&self, area: [f32; 4]) {
        unsafe {
            let rgn = CreateRectRgn(area[0].floor() as i32, area[1].floor() as i32, area[2].ceil() as i32, area[3].ceil() as i32);
            SetWindowRgn(self.hwnd, rgn, true);
        }
    }

    // ------------------------------------------------------------ mouse

    /// Mouse moved inside the popup (popup pixels).
    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        if !self.tracking {
            self.tracking = true;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
        }
        self.mouse = (x, y);
        self.hover_under_mouse();
    }

    fn hit(&self, at: (f32, f32)) -> Option<(usize, bool)> {
        tile_at(self.tiles.iter().map(|t| (t.rect, t.close)), self.panel_size, self.now, at)
    }

    fn hover_under_mouse(&mut self) {
        let hit = self.hit(self.mouse);
        self.set_hover(hit.map(|h| h.0), hit.is_some_and(|h| h.1));
    }

    pub fn on_mouse_leave(&mut self) {
        self.tracking = false;
        self.set_hover(None, false);
    }

    /// What a click at (x, y) means.
    pub fn click(&self, x: f32, y: f32) -> PreviewClick {
        if self.growing_until.is_some_and(|t| Instant::now() < t) {
            return PreviewClick::Nothing;
        }
        // Gliding to another app: the last app's pictures are still the ones to be seen.
        if self.glide.is_some() && self.shown.live < 0.5 {
            return PreviewClick::Nothing;
        }
        match self.hit((x, y)).map(|(i, close)| (self.tiles[i].hwnd, close)) {
            Some((hwnd, true)) => PreviewClick::Close(hwnd),
            Some((hwnd, false)) => PreviewClick::Open(hwnd),
            None => PreviewClick::Nothing,
        }
    }

    /// Is the mouse pointer over the panel right now?
    pub fn under_mouse(&self) -> bool {
        if !self.visible() {
            return false;
        }
        unsafe {
            let mut p = POINT::default();
            let mut r = RECT::default();
            if GetCursorPos(&mut p).is_err() || GetWindowRect(self.hwnd, &mut r).is_err() {
                return false;
            }
            let (l, t) = (r.left + self.panel_at.0 as i32, r.top + self.panel_at.1 as i32);
            p.x >= l && p.x < l + self.panel_size.0 as i32 && p.y >= t && p.y < t + self.panel_size.1 as i32
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.clear_thumbs();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub enum PreviewClick {
    Open(HWND),
    Close(HWND),
    Nothing,
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

/// Corner radius is set once when the popup is made; use the main display's scaling.
fn dock_gfx_scale() -> f32 {
    use windows::Win32::UI::HiDpi::GetDpiForSystem;
    unsafe { GetDpiForSystem() as f32 / 96.0 }
}

/// The part of a window's thumbnail (`src`, its full size) that is actually seen: Windows 11
/// windows have invisible resize borders around them, which would shrink the picture.
fn visible_part(hwnd: HWND, src: SIZE) -> RECT {
    let full = RECT { left: 0, top: 0, right: src.cx, bottom: src.cy };
    unsafe {
        let (mut wr, mut fr) = (RECT::default(), RECT::default());
        if GetWindowRect(hwnd, &mut wr).is_err()
            || DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut fr as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_err()
        {
            return full;
        }
        let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
        if ww <= 0 || wh <= 0 {
            return full;
        }
        // Thumbnail pixels per screen pixel (they match unless the window is DPI-scaled).
        let (kx, ky) = (src.cx as f32 / ww as f32, src.cy as f32 / wh as f32);
        let r = RECT {
            left: ((fr.left - wr.left).max(0) as f32 * kx).round() as i32,
            top: ((fr.top - wr.top).max(0) as f32 * ky).round() as i32,
            right: (src.cx as f32 - (wr.right - fr.right).max(0) as f32 * kx).round() as i32,
            bottom: (src.cy as f32 - (wr.bottom - fr.bottom).max(0) as f32 * ky).round() as i32,
        };
        if r.right - r.left < 8 || r.bottom - r.top < 8 { full } else { r }
    }
}

/// The window titles' look (size in points, bold), from the settings.
static TITLE_PT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static TITLE_BOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_title_style(pt: f32, bold: bool) {
    TITLE_PT.store(pt.to_bits(), std::sync::atomic::Ordering::Relaxed);
    TITLE_BOLD.store(bold, std::sync::atomic::Ordering::Relaxed);
}

pub fn title_style() -> (f32, bool) {
    let pt = f32::from_bits(TITLE_PT.load(std::sync::atomic::Ordering::Relaxed));
    (if pt > 0.0 { pt } else { 14.0 }, TITLE_BOLD.load(std::sync::atomic::Ordering::Relaxed))
}
