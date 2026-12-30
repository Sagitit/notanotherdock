use crate::gfx::{Upright as _, Formats as _};
use crate::gfx::{Engine, Gfx, v2};
use std::cell::RefCell;
use std::rc::Rc;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Graphics::SizeInt32;
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;

use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, ScreenToClient};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::{Item, actions, addons, learning, providers};
use crate::{config::Config, morph, textedit::TextEdit};
use std::sync::mpsc::{self, Receiver, Sender};
const ROW: f32 = 48.;
/// The least width of the field and its results: names have about 316 between the icon and the buttons.
const NARROWEST: f32 = 420.;
/// Half the room between the highlight and the results' glass, or the row beside it.
/// The most the results' glass is rounded. The highlight's corners run alongside, in from it by
/// the gap: any rounder and a row's highlight is a pill inside a box.
const ROUND: f32 = 17.;
const PAD: f32 = 2.;
const SOFT_PAD: f32 = 3.;
mod a11y;

/// How round the results' glass is: as the dock, up to [`ROUND`].
fn roundness(cfg: &Config, bar_h: f32) -> f32 {
    cfg.layout.corner_radius.min(bar_h * 0.5).min(ROUND)
}
fn pad(cfg: &Config) -> f32 {
    if cfg.glass().liquid { SOFT_PAD } else { PAD }
}
/// Rows drawn beyond each edge of the visible results, for scrolling. Also the most
/// one wheel event moves, so the slide always starts from the rows it left.
const OVERSCAN: usize = 8;
/// Space between the results' glass and the dock in dock placement, so they float above it.
const GAP: f32 = 8.;

const BLINK: usize = 6;
const READY: u32 = WM_APP + 1;
const HIDE: usize = 1;
const QUERY: usize = 2;
const SHRINK: usize = 9;
/// How long typing has to rest before the list gives up unused height.
const SHRINK_MS: u32 = 600;
/// A search with nothing to show yet opens no empty panel. Still nothing after this long, and
/// it says it's searching.
const SLOW: usize = 10;
const SLOW_MS: u32 = 700;
type ArtworkJob = (String, &'static str);
struct ArtworkRequests {
    wake: mpsc::SyncSender<()>,
    latest: std::sync::Arc<std::sync::Mutex<Vec<ArtworkJob>>>,
}

impl ArtworkRequests {
    fn replace(&self, jobs: Vec<ArtworkJob>) {
        if let Ok(mut batch) = self.latest.lock() {
            *batch = jobs;
            let _ = self.wake.try_send(());
        }
    }
}

fn icon_size(scale: f32) -> i32 { (32. * scale).ceil().clamp(32.,96.) as i32 }

#[test]
fn artwork_queue_keeps_only_latest_visible_batch() {
    let (wake,rx) = mpsc::sync_channel(1);
    let queue = ArtworkRequests { wake, latest: Default::default() };
    for n in 0..100 { queue.replace(vec![(n.to_string(),"App")]); }
    assert_eq!(rx.try_iter().count(),1);
    assert_eq!(queue.latest.lock().unwrap()[0].0,"99");
    assert_ne!(icon_size(1.),icon_size(1.5));
}

/// CSS-style cubic-bezier easing at time `t` (0 to 1), as Composition applies it.
fn cubic_bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let at = |u: f32, a: f32, b: f32| 3. * a * u * (1. - u).powi(2) + 3. * b * u * u * (1. - u) + u.powi(3);
    let (mut lo, mut hi) = (0_f32, 1_f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if at(mid, x1, x2) < t { lo = mid } else { hi = mid }
    }
    at((lo + hi) / 2., y1, y2)
}

#[test]
fn scroll_easing_reaches_its_ends() {
    assert!(cubic_bezier(0., 0.2, 0.75, 0.25, 1.).abs() < 1e-3);
    assert!((cubic_bezier(1., 0.2, 0.75, 0.25, 1.) - 1.).abs() < 1e-3);
    assert!((cubic_bezier(0.5, 0.42, 0., 0.58, 1.) - 0.5).abs() < 1e-3);
    let mid = cubic_bezier(0.5, 0.2, 0.75, 0.25, 1.);
    assert!(mid > 0.8 && mid < 1.);
}

struct RowFormats<'a> {
    title: &'a IDWriteTextFormat,
    small: &'a IDWriteTextFormat,
    icon: &'a IDWriteTextFormat,
    glyph: &'a IDWriteTextFormat,
}

/// Draws one line of text in screen pixels, so it lands on the same ones every time. `r` is
/// in DIPs, `format` is sized in pixels. With a display scale set, Windows rounds the line's
/// height together with the spot in memory it draws at. That spot differs each time, so at
/// 125 % names moved a pixel up or down whenever the list was redrawn.
unsafe fn draw_line(ctx: &ID2D1DeviceContext, dw: &IDWriteFactory, s: f32, text: &str, format: &IDWriteTextFormat, r: D2D_RECT_F, brush: &ID2D1SolidColorBrush) -> Result<()> {
    unsafe {
        let layout = dw.text_layout(&text.encode_utf16().collect::<Vec<_>>(), format, ((r.right - r.left) * s).max(0.), ((r.bottom - r.top) * s).max(0.))?;
        let mut size = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut size)?;
        let mut line = [DWRITE_LINE_METRICS::default()];
        let mut lines = 0;
        layout.GetLineMetrics(Some(&mut line), &mut lines)?;
        // Just past a whole pixel, well away from where rounding could go either way.
        let baseline = size.top + line[0].baseline;
        let top = (r.top * s + baseline - 0.02).round() + 0.25 - baseline;
        let mut place = Matrix3x2::default();
        ctx.GetTransform(&mut place);
        ctx.SetDpi(96., 96.);
        ctx.SetTransform(&Matrix3x2::translation((place.M31 * s).round(), (place.M32 * s).round()));
        ctx.say_layout(D2D_POINT_2F { x: r.left * s, y: top }, &layout, brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
        ctx.SetDpi(96. * s, 96. * s);
        ctx.SetTransform(&place);
        Ok(())
    }
}

type Pixels = (Vec<u8>, u32, u32);
enum Update {
    Icon(String, Option<Pixels>),
    Apps(Vec<Item>),
    LearnedFiles(std::sync::Arc<learning::History>, Vec<Item>),
    /// True while a wider look for typos is still running.
    Files(String, Option<Vec<Item>>, bool),
    Synced(String, Vec<Item>, bool, bool),
}
mod workers;

struct SearchVisuals {
    panel: ContainerVisual,
    track: SpriteVisual,
    thumb: SpriteVisual,
    content: SpriteVisual,
    caret: SpriteVisual,
    results: ContainerVisual,
    selection: SpriteVisual,
    brush: CompositionSurfaceBrush,
    surface: CompositionDrawingSurface,
    round: crate::gfx::Rounded,
    cut: InsetClip,
    /// The results' glass, inside its edge line. Rows are cut to it, corners included.
    shape: CompositionRoundedRectangleGeometry,
    lower: SpriteVisual,
    /// The line under the floating field. It stays put while the rows slide.
    divider: SpriteVisual,
    lower_brush: CompositionSurfaceBrush,
    outgoing: SpriteVisual,
    spare: CompositionDrawingSurface,
    /// The rows just outside the visible ones. They follow the rows' offset, so
    /// a scroll slides real rows into view instead of an empty band.
    overscan: SpriteVisual,
    overscan_clip: InsetClip,
    overscan_surface: CompositionDrawingSurface,
    overscan_size: std::cell::Cell<(i32, i32)>,
    backdrop: ContainerVisual,
}

#[derive(Default)]
struct SearchCatalog {
    frequent_files: Vec<Item>,
    usage: Option<std::sync::Arc<learning::History>>,
    custom: Vec<addons::Shortcut>,
    items: Vec<Item>,
    files: Vec<Item>,
    recent: FileHistory,
    rx: Option<Receiver<Update>>,
    tx: Option<Sender<String>>,
    pending: bool,
    loading: bool,
    index_failed: bool,
}

#[derive(Default)]
struct SyncedFiles {
    partial: bool,
    tx: Option<Sender<String>>,
    files: Vec<Item>,
    query: String,
    pending: bool,
    found: Option<bool>,
}

#[derive(Default)]
struct ResultList {
    advanced: Option<(Item, usize)>,
    wheel: i32,
    mouse: Option<isize>,
    visible: usize,
    /// Rows of height kept while typing. See `DockSearch::slots`.
    tall: usize,
    /// The search has run long enough with nothing to show that it says so.
    waited: bool,
    /// The line saying nothing matches is up: it stays while the next letters are looked up.
    unmatched: bool,
    /// Files of the last query, shown until the ones for this query arrive.
    held: Vec<Item>,
    first: usize,
    selected: usize,
    hits: Vec<Item>,
}

#[derive(Default)]
struct SearchArtwork {
    icons: std::collections::HashMap<String, Option<Pixels>>,
    requests: Option<ArtworkRequests>,
    px: i32,
}

struct SearchInput {
    edit: TextEdit,
    caret_visible: bool,
    high: Option<u16>,
}

impl ResultList {
    fn capacity(&self) -> usize {
        if self.advanced.is_some() { self.visible.min(5) } else { self.visible }
    }

    fn scroll(&mut self) {
        self.first = self.first.min(self.selected)
            .min(self.hits.len().saturating_sub(self.capacity()))
            .max((self.selected + 1).saturating_sub(self.capacity()));
    }

    fn step(&mut self, up: bool) -> bool {
        let prev = self.selected;
        self.selected = if up {
            (self.selected + 1).min(self.hits.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
        if prev == self.selected {
            return false;
        }
        self.scroll();
        true
    }

    /// Scrolls the list itself by `count` rows. The highlight sits on the row under the
    /// pointer (`slot` rows from the first visible one), or stays on its row while in view.
    fn wheel(&mut self, up: bool, count: usize, slot: Option<usize>) -> bool {
        let old = self.first;
        let end = self.hits.len().saturating_sub(self.capacity());
        self.first = if up { (old + count).min(end) } else { old.saturating_sub(count) };
        if self.first == old {
            return false;
        }
        let last = (self.first + self.capacity()).min(self.hits.len()) - 1;
        self.selected = slot.map_or(self.selected, |i| self.first + i).clamp(self.first, last);
        true
    }
}

struct DockSearch {
    hwnd: HWND,
    gfx: Gfx,
    bar_h: f32,
    execute: Option<(HWND, Item, String, Option<learning::Choice>)>,
    popup: bool,
    direction: f32,
    stage: morph::Stage,
    owner: HWND,
    s: f32,
    width: f32,
    cfg: Config,
    open: bool,
    visuals: SearchVisuals,
    catalog: SearchCatalog,
    sync: SyncedFiles,
    list: ResultList,
    art: SearchArtwork,
    input: SearchInput,
    /// When the current scroll slide started and how far it began, in pixels.
    sliding: Option<(std::time::Instant, f32)>,
}
thread_local! {static WIN:RefCell<Option<DockSearch>>=const{RefCell::new(None)};}
thread_local! {static REPLACED:std::cell::Cell<HWND>=std::cell::Cell::default();}
pub(crate) fn replaced(hwnd: HWND) -> bool {
    REPLACED.get() == hwnd
}
pub(crate) fn theme_changed() {
    with(|p| {
        p.visuals.round.retint();
        if p.open {
            p.style_results();
            let _ = p.paint();
        }
    });
}
pub(crate) fn dismiss() {
    close()
}
fn with<T>(f: impl FnOnce(&mut DockSearch) -> T) -> Option<T> {
    WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f))
}
pub(super) fn row_at(distance: f32, count: usize) -> Option<usize> {
    let row = (distance / ROW).ceil() as usize;
    (row > 0 && row <= count).then(|| row - 1)
}
pub(super) fn toggle() {
    if with(|p| p.open) == Some(true) {
        close();
        return;
    }
    execute();
    let Some(engine) = crate::ENGINE.with_borrow(Clone::clone) else { return };
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let monitor = unsafe { windows::Win32::Graphics::Gdi::MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let anchor = crate::DOCKS.with(|ds| {
        let docks = ds.try_borrow().ok()?;
        docks
            .iter()
            .find(|d| d.hmon == monitor)
            .or_else(|| docks.first())
            .map(|d| d.search_anchor())
    });
    let Some((from, s, dock, cfg)) = anchor else { return };
    if WIN.with_borrow(Option::is_none) {
        let search = create(&engine);
        WIN.with_borrow_mut(|w| *w = search);
    }
    let Some(hwnd) = with(|p| unsafe {
        let _ = KillTimer(p.hwnd, HIDE);

        p.restore();
        p.cfg = cfg;
        p.catalog.custom = if p.cfg.search.custom { addons::load() } else { vec![] };
        p.list.mouse = None;
        p.list.wheel = 0;
        p.list.advanced = None;
        p.direction = 0.;
        let _ = p.visuals.outgoing.SetOpacity(0.);
        let _ = p.visuals.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        p.owner = dock;
        if !p.cfg.search.floating {
            REPLACED.set(dock);
        }
        let mut affinity = 0;
        let _ = GetWindowDisplayAffinity(dock, &mut affinity);
        let _ = SetWindowDisplayAffinity(p.hwnd, WINDOW_DISPLAY_AFFINITY(affinity));
        p.open = true;
        p.reset_caret();

        p.input.edit = TextEdit::new("");
        p.input.high = None;
        p.catalog.items = if p.cfg.search.settings { providers::settings() } else { vec![] };
        p.catalog.files.clear();
        p.catalog.recent.0.clear();
        p.list.hits.clear();
        p.list.selected = 0;
        p.list.first = 0;
        p.catalog.index_failed = false;
        p.catalog.pending = false;
        p.s = s;
        p.catalog.frequent_files.clear();
        p.catalog.usage = (p.cfg.search.apps && p.cfg.search.learning).then(learning::snapshot);
        p.start_workers();
        p.list.hits = p.suggestions();
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromRect(&from, MONITOR_DEFAULTTONEAREST), &mut mi);
        let floating = p.cfg.search.floating;
        position(p, from, mi.rcWork, mi.rcMonitor, s);
        p.request_icons();
        if floating {
            p.stage.grow(p.hwnd, &p.gfx.compositor, &p.glass(), true);
        } else {
            // Opened again while still fading out, the field comes back from where it is.
            if IsWindowVisible(p.hwnd).as_bool() {
                p.stage.hold(&p.glass());
            } else {
                p.stage.rest(&p.glass());
                let _ = p.visuals.panel.SetOpacity(0.);
            }
        }
        p.hwnd
    }) else {
        return;
    };
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        if with(|p| p.open && !p.cfg.search.floating) == Some(true) {
            // Wake the compositor before starting both halves of the crossfade on the same frame.
            let _ = DwmFlush();
            with(|p| {
                crate::with_dock(dock, |d| d.search_visible(Some(p.stage.panel())));
                p.stage.dock_field(p.hwnd, &p.gfx.compositor, &p.glass(), true);
            });
        }
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            close();
        }
    }
}
fn field_span(from: RECT, work: RECT, monitor: RECT, s: f32, floating: bool, whole: bool) -> (i32, i32) {
    let width = if floating {
        (620. * s).round() as i32
    } else {
        (from.right - from.left).max((NARROWEST * s).round() as i32)
    }.clamp(1, (work.right - work.left).max(1));
    let anchor = if floating || whole { monitor } else { from };
    let left = crate::gfx::fit((anchor.left + anchor.right - width) / 2, work.left, work.right - width);
    (left, width)
}

#[test]
fn search_field_fits_the_work_area() {
    let monitor = RECT { left: -1920, right: 0, ..Default::default() };
    let work = RECT { left: -1870, right: -20, ..monitor };
    let apps = RECT { left: -1320, right: -1240, ..monitor };
    assert_eq!(field_span(apps, work, monitor, 1.5, false, false), (-1595, 630));
    assert_eq!(field_span(apps, work, monitor, 1.5, false, true), (-1275, 630));
    assert_eq!(field_span(apps, work, monitor, 1.5, true, false), (-1425, 930));
    let wide = RECT { right: -619, ..apps };
    assert_eq!(field_span(wide, work, monitor, 1.5, false, false), (-1320, 701));
    let small = RECT { left: -500, ..work };
    for floating in [false, true] {
        assert_eq!(field_span(apps, small, monitor, 2., floating, false), (-500, 480));
    }
    let edge = RECT { left: -80, right: -20, ..work };
    assert_eq!(field_span(edge, work, monitor, 1., false, false), (-440, 420));
}

fn position(p: &mut DockSearch, from: RECT, screen: RECT, monitor: RECT, s: f32) {
    p.s = s;
    let floating = p.cfg.search.floating;
    let (left, width) = field_span(from, screen, monitor, s, floating, p.cfg.search.whole_dock);
    let align = if floating { 0. } else { 1. };
    let _ = p.visuals.brush.SetVerticalAlignmentRatio(align);
    let _ = p.visuals.lower_brush.SetVerticalAlignmentRatio(align);
    let _ = p.visuals.selection.SetRelativeOffsetAdjustment(crate::gfx::v3(0., align, 0.));
    let _ = p.visuals.caret.SetRelativeOffsetAdjustment(crate::gfx::v3(0., align, 0.));
    if floating {
        let _ = p.visuals.lower.StopAnimation(&HSTRING::from("Offset"));
        let _ = p.visuals.lower.SetOffset(crate::gfx::v3(0., 0., 0.));
    } else if let Ok(ex) = p
        .gfx
        .compositor
        .CreateExpressionAnimationWithExpression(&HSTRING::from("Vector3(0, p.Size.Y - this.Target.Size.Y, 0)"))
    {
        let _ = ex.SetReferenceParameter(&HSTRING::from("p"), &p.visuals.panel);
        let _ = p.visuals.lower.StartAnimation(&HSTRING::from("Offset"), &ex);
    }
    p.bar_h = (from.bottom - from.top) as f32 / s;
    p.width = width as f32 / s;
    let mut bar = RECT {
        left,
        right: left + width,
        bottom: from.bottom,
        top: from.top,
    };
    if floating {
        p.bar_h = 60.;
        bar.top = screen.top + (screen.bottom - screen.top) / 3;
        bar.bottom = bar.top + (p.bar_h * s).round() as i32;
    }
    let available = if floating { screen.bottom - bar.bottom } else { bar.top - screen.top };
    let gap = if floating { 0. } else { GAP };
    p.list.visible = (((available - 10) as f32 / (ROW * s) - gap / ROW) as usize).clamp(1, p.cfg.search.limit as usize);
    p.list.tall = p.rows();
    let extent = ((p.list.visible as f32 * ROW + 2. * pad(&p.cfg) + gap) * s).ceil() as i32 + 8;
    let room = if floating {
        RECT {
            bottom: bar.bottom + extent,
            ..bar
        }
    } else {
        RECT {
            top: bar.top - extent,
            ..bar
        }
    };
    let dx = width / 18;
    let dy = (bar.bottom - bar.top) / 6;
    let origin = RECT {
        left: bar.left + dx,
        right: bar.right - dx,
        top: bar.top + if floating { dy } else { dy * 2 },
        bottom: bar.bottom - if floating { dy } else { 0 },
    };
    // Only results need a backdrop in dock mode. The existing dock supplies the field glass.
    let c = &p.gfx.compositor;
    let binding = (|| -> Result<()> {
        let size = c.CreateExpressionAnimationWithExpression(&HSTRING::from("Vector2(p.Size.X, Max(0.0, p.Size.Y - field))"))?;
        size.SetReferenceParameter(&HSTRING::from("p"), &p.visuals.panel)?;
        // The field and the gap above it: the results' glass stops short of the dock.
        size.SetScalarParameter(&HSTRING::from("field"), if floating { 0. } else { ((p.bar_h + GAP) * s).round() })?;
        p.visuals.backdrop.StartAnimation(&HSTRING::from("Size"), &size)?;
        // The glass and hairline already share the antialiased nine-grid.
        // Fade before its caps overlap on the way down to zero height.
        let fade = c.CreateExpressionAnimationWithExpression(&HSTRING::from(
            "Clamp(b.Size.Y / threshold, 0.0, 1.0)"
        ))?;
        fade.SetReferenceParameter(&HSTRING::from("b"), &p.visuals.backdrop)?;
        fade.SetScalarParameter(&HSTRING::from("threshold"), ROW * s)?;
        p.visuals.backdrop.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        p.visuals.panel.SetClip(&c.CreateInsetClip()?)
    })();
    if let Err(error) = binding {
        #[cfg(test)]
        panic!("search clipping: {error}");
        #[cfg(not(test))]
        crate::health::log(&format!("search clipping: {error}"));
    }
    let mut panel = bar;
    let extra = ((p.result_height() + p.lift()) * s).round() as i32;
    if floating { panel.bottom += extra; } else { panel.top -= extra; }
    p.stage
        .place(p.hwnd, if floating { origin } else { bar }, p.cfg.layout.corner_radius * s, panel, room, s);
    p.join_layers();
    p.style_results();
    p.resize();
    let _ = p.paint();
}
fn close() {
    with(|p| unsafe {
        if !p.open {
            return;
        }
        p.open = false;
        let _ = KillTimer(p.hwnd,BLINK);

        p.catalog.tx = None;
        p.sync.tx = None;
        p.sync.files.clear();
        p.sync.query.clear();
        p.sync.pending = false;
        p.sync.found = None;
        p.catalog.rx = None;
        p.art.requests = None;

        // File paths and thumbnails belong to the current search session only.
        p.art.icons.retain(|path, image| image.is_some() && path.starts_with(crate::apps::APPS_FOLDER));
        p.catalog.pending = false;
        p.list.held.clear();
        let _ = KillTimer(p.hwnd, QUERY);
        let _ = KillTimer(p.hwnd, SHRINK);
        let _ = KillTimer(p.hwnd, SLOW);
        p.return_to_dock();
    });
}

fn create(engine: &Rc<Engine>) -> Option<DockSearch> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: w!("HarborDockSearch"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
            w!("HarborDockSearch"),
            w!("Dock search"),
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
        // No frame or shadow from Windows: the panel draws its own glass, which moves as it opens.
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
        let gfx = Gfx::new(engine, hwnd).ok()?;
        let c = gfx.compositor.clone();
        let panel = c.CreateContainerVisual().ok()?;
        let backdrop = c.CreateContainerVisual().ok()?;
        panel.Children().ok()?.InsertAtTop(&backdrop).ok()?;
        let (dark, _) = crate::settings::popup_theme();
        if let Ok(host) = c.CreateHostBackdropBrush() {
            let blur = c.CreateSpriteVisual().ok()?;
            let _ = blur.SetBrush(&host);
            let _ = blur.SetRelativeSizeAdjustment(v2(1.0, 1.0));
            backdrop.Children().ok()?.InsertAtTop(&blur).ok()?;
        }
        let tint = crate::gfx::panel_tint(crate::material::Part::Search, dark);
        let fill = c.CreateSpriteVisual().ok()?;
        let _ = fill.SetBrush(&c.CreateColorBrushWithColor(tint).ok()?);
        let _ = fill.SetRelativeSizeAdjustment(v2(1.0, 1.0));
        backdrop.Children().ok()?.InsertAtTop(&fill).ok()?;
        let surface = gfx.new_surface(1.0, 1.0).ok()?;
        let brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
        let _ = brush.SetStretch(CompositionStretch::None);
        let _ = brush.SetHorizontalAlignmentRatio(0.0);
        let _ = brush.SetVerticalAlignmentRatio(1.0);
        let spare = gfx.new_surface(1., 1.).ok()?;
        let outgoing = c.CreateSpriteVisual().ok()?;
        outgoing.SetRelativeSizeAdjustment(v2(1., 1.)).ok()?;
        outgoing.SetOpacity(0.).ok()?;
        panel.Children().ok()?.InsertAtTop(&outgoing).ok()?;
        let sprite = c.CreateSpriteVisual().ok()?;
        let _ = sprite.SetBrush(&brush);
        let _ = sprite.SetRelativeSizeAdjustment(v2(1.0, 1.0));
        let cut = c.CreateInsetClip().ok()?;
        let _ = sprite.SetClip(&cut);
        let results = c.CreateContainerVisual().ok()?;
        // The sprite's own clip moves with its rows. Keep a second viewport
        // fixed so scrolling can never cover the query field.
        let viewport = c.CreateInsetClip().ok()?;
        for edge in ["TopInset", "BottomInset"] {
            let expression = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("source.{edge}"))).ok()?;
            expression.SetReferenceParameter(&HSTRING::from("source"), &cut).ok()?;
            viewport.StartAnimation(&HSTRING::from(edge), &expression).ok()?;
        }
        results.SetClip(&viewport).ok()?;
        results.SetRelativeSizeAdjustment(v2(1., 1.)).ok()?;
        let selection = c.CreateSpriteVisual().ok()?;
        selection.SetRelativeOffsetAdjustment(crate::gfx::v3(0., 1., 0.)).ok()?;
        selection.SetOpacity(0.).ok()?;
        results.Children().ok()?.InsertAtTop(&selection).ok()?;
        let overscan_surface = gfx.new_surface(1., 1.).ok()?;
        let overscan_brush = c.CreateSurfaceBrushWithSurface(&overscan_surface).ok()?;
        overscan_brush.SetStretch(CompositionStretch::None).ok()?;
        overscan_brush.SetHorizontalAlignmentRatio(0.).ok()?;
        overscan_brush.SetVerticalAlignmentRatio(0.).ok()?;
        let overscan = c.CreateSpriteVisual().ok()?;
        overscan.SetBrush(&overscan_brush).ok()?;
        // Its own view stays still while the rows move, so the extra rows can only
        // appear where results are shown, never over the query field.
        let overscan_view = c.CreateContainerVisual().ok()?;
        overscan_view.SetRelativeSizeAdjustment(v2(1., 1.)).ok()?;
        let overscan_clip = c.CreateInsetClip().ok()?;
        overscan_view.SetClip(&overscan_clip).ok()?;
        overscan_view.Children().ok()?.InsertAtTop(&overscan).ok()?;
        results.Children().ok()?.InsertAtTop(&overscan_view).ok()?;
        results.Children().ok()?.InsertAtTop(&sprite).ok()?;
        let track = c.CreateSpriteVisual().ok()?;
        let thumb = c.CreateSpriteVisual().ok()?;
        track.Children().ok()?.InsertAtTop(&thumb).ok()?;
        results.Children().ok()?.InsertAtTop(&track).ok()?;
        let rounded = c.CreateContainerVisual().ok()?;
        rounded.SetRelativeSizeAdjustment(v2(1., 1.)).ok()?;
        let shape = c.CreateRoundedRectangleGeometry().ok()?;
        rounded.SetClip(&c.CreateGeometricClipWithGeometry(&shape).ok()?).ok()?;
        rounded.Children().ok()?.InsertAtTop(&results).ok()?;
        panel.Children().ok()?.InsertAtTop(&rounded).ok()?;
        let divider = c.CreateSpriteVisual().ok()?;
        divider.SetIsVisible(false).ok()?;
        panel.Children().ok()?.InsertAtTop(&divider).ok()?;
        let lower_brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
        let _ = lower_brush.SetStretch(CompositionStretch::None);
        let _ = lower_brush.SetHorizontalAlignmentRatio(0.0);
        let _ = lower_brush.SetVerticalAlignmentRatio(1.0);
        let lower = c.CreateSpriteVisual().ok()?;
        let _ = lower.SetBrush(&lower_brush);
        let _ = lower.SetIsVisible(false);
        let caret = c.CreateSpriteVisual().ok()?;
        caret.SetIsVisible(false).ok()?;
        if let Ok(ex) = c.CreateExpressionAnimationWithExpression(&HSTRING::from("Vector3(0, p.Size.Y - this.Target.Size.Y, 0)")) {
            let _ = ex.SetReferenceParameter(&HSTRING::from("p"), &panel);
            let _ = lower.StartAnimation(&HSTRING::from("Offset"), &ex);
        }
        // It fades with the rest of the contents.
        if let Ok(ex) = c.CreateExpressionAnimationWithExpression(&HSTRING::from("s.Opacity")) {
            let _ = ex.SetReferenceParameter(&HSTRING::from("s"), &sprite);
            let _ = lower.StartAnimation(&HSTRING::from("Opacity"), &ex);
            let _ = caret.StartAnimation(&HSTRING::from("Opacity"), &ex);
            let _ = divider.StartAnimation(&HSTRING::from("Opacity"), &ex);
        }
        panel.Children().ok()?.InsertAtTop(&lower).ok()?;
        panel.Children().ok()?.InsertAtTop(&caret).ok()?;

        gfx.root.Children().ok()?.InsertAtTop(&panel).ok()?;
        let mut stage = crate::morph::Stage::new(&c).ok()?;
        stage.dock_search = true;

        let mut round = crate::gfx::Rounded::new(&backdrop);
        round.inside = Some(panel.clone());
        Some(DockSearch {
            hwnd,
            gfx,
            bar_h: 56.,
            execute: None,
            popup: false,
            direction: 0.,
            stage,
            owner: HWND::default(),
            s: 1.,
            width: 560.,
            cfg: Config::default(),
            open: false,
            visuals: SearchVisuals {
                panel,
                track,
                thumb,
                content: sprite,
                caret,
                results,
                selection,
                brush,
                surface,
                round,
                cut,
                shape,
                lower,
                divider,
                lower_brush,
                outgoing,
                spare,
                overscan,
                overscan_clip,
                overscan_surface,
                overscan_size: Default::default(),
                backdrop,
            },
            catalog: SearchCatalog::default(),
            sync: SyncedFiles::default(),
            list: ResultList { visible: 6, ..Default::default() },
            art: SearchArtwork::default(),
            input: SearchInput {
                edit: TextEdit::new(""),
                caret_visible: true,
                high: None,
            },
            sliding: None,
        })
    }
}

impl DockSearch {
    fn glass(&self) -> morph::Glass<'_> {
        morph::Glass {
            panel: &self.visuals.panel,
            content: &self.visuals.content,
            brush: &self.visuals.brush,
            round: &self.visuals.round,
        }
    }
    fn return_to_dock(&mut self) {
        // Fade the complete panel in place, even during a category slide or a floating open.
        let offset = HSTRING::from("Offset");
        let _ = self.visuals.outgoing.SetOpacity(0.);
        let _ = self.visuals.content.StopAnimation(&offset);
        let _ = self.visuals.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        self.stop_sliding();
        let _ = self.visuals.panel.StopAnimation(&offset);
        let _ = self.visuals.panel.StopAnimation(&HSTRING::from("Size"));
        let _ = self.visuals.brush.StopAnimation(&offset);
        if !self.cfg.search.floating {
            unsafe { let _ = DwmFlush(); }
            self.restore();
        }
        self.stage.dock_field(self.hwnd, &self.gfx.compositor, &self.glass(), false);
        let delay = morph::search_ms();
        unsafe {
            SetTimer(self.hwnd, HIDE, delay + 16, None);
        }
    }
    fn stop_sliding(&mut self) {
        // Without a scroll, the offset may belong to a category slide. Leave that running.
        if self.sliding.take().is_some() {
            let _ = self.visuals.content.StopAnimation(&HSTRING::from("Offset"));
            let _ = self.visuals.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        }
    }
    /// Shows the field on its own layer and cuts it out of the rows, so the rows can
    /// move without it.
    fn split_layers(&self) {
        let panel = self.stage.panel();
        let field = self.bar_h * self.s;
        let _ = self.visuals.lower.SetSize(v2((panel.right - panel.left) as f32, field));
        let _ = self.visuals.lower.SetIsVisible(true);
        let _ = if self.cfg.search.floating {
            self.visuals.cut.SetTopInset(field)
        } else {
            // The rows end with their glass, not in the gap above the dock.
            self.visuals.cut.SetBottomInset((field + self.lift() * self.s).round())
        };
    }
    fn join_layers(&self) {
        let _ = self.visuals.lower.SetIsVisible(false);
        let _ = self.visuals.outgoing.SetOpacity(0.);
        let _ = self.visuals.results.SetOpacity(1.);
        let _ = self.visuals.selection.SetOpacity(0.);
        let _ = self.visuals.cut.SetBottomInset(0.);
        let _ = self.visuals.cut.SetTopInset(0.);
    }
    fn restore(&mut self) {
        let old = REPLACED.replace(HWND::default());
        if !old.is_invalid()
            && !crate::with_dock(old, |d| {
                d.search_visible(None);
            })
        {
            // A tray flyout can own the dock borrow while our close timer fires.
            unsafe {
                if IsWindow(old).as_bool() {
                    SetTimer(old, crate::dock::TIMER_REGION, 32, None);
                }
            }
        }
    }
    fn receive(&mut self) {
        crate::a11y::follow_later(self.hwnd);
        let mut changed = false;
        let mut artwork_changed = false;
        while let Some(update) = self.catalog.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match update {
                Update::Icon(path, image) => {
                    if self.art.icons.len() >= 128 {
                        self.art.icons.retain(|key, _| self.list.hits.iter().any(|i| &i.target == key));
                    }
                    artwork_changed |= image.is_some() && self.list.hits.iter().any(|i| i.target == path);
                    self.art.icons.insert(path, image);
                    continue;
                }
                Update::LearnedFiles(history, paths) => {
                    if let Some(usage) = &mut self.catalog.usage {
                        std::sync::Arc::make_mut(usage).merge(&history);
                    } else { self.catalog.usage = Some(history); }
                    self.catalog.frequent_files = paths;
                }
                Update::Apps(apps) => {
                    self.catalog.items.retain(|i| !matches!(i.kind, "App" | "Tool"));
                    self.catalog.loading = false;
                    self.catalog.items.extend(apps);
                }
                Update::Synced(q, rows, found, partial) if q == self.input.edit.text() => {
                    self.sync.found = Some(found);
                    self.sync.partial = partial;
                    self.sync.pending = false;
                    self.sync.files = rows;
                }
                Update::Files(q, hits, more) if self.catalog.pending && q == self.input.edit.text() => {
                    self.catalog.pending = more;
                    self.list.held.clear();
                    self.catalog.index_failed = hits.is_none();
                    self.catalog.files = hits.unwrap_or_default();
                    if !self.catalog.index_failed && !more {
                        if self.catalog.recent.0.len() >= 12 { self.catalog.recent.0.pop_front(); }
                        self.catalog.recent.0.push_back((q, std::time::Instant::now(), self.catalog.files.clone()));
                    }
                }
                _ => continue,
            }
            changed = true;
        }
        let suggest = self.catalog.usage.is_some() && self.cfg.search.frequent;
        if changed && self.list.advanced.is_none() && (suggest || !self.input.edit.text().is_empty()) {
            self.refresh()
        } else if artwork_changed {
            let _ = self.paint();
        }
    }
    // Repainting the shared text surface on every blink can shift glyphs by a pixel.
    fn blink(&mut self) -> Result<()> {
        self.input.caret_visible = !self.input.caret_visible;
        self.update_caret_visibility()
    }
    fn update_caret_visibility(&self) -> Result<()> {
        let (a, b) = self.input.edit.selection();
        self.visuals.caret.SetIsVisible(self.input.caret_visible && a == b)
    }
    fn reset_caret(&mut self) {
        self.input.caret_visible = true;
        unsafe {
            let interval = GetCaretBlinkTime();
            if interval != u32::MAX && interval > 0 {
                SetTimer(self.hwnd,BLINK,interval,None);
            }
        }
    }
    fn changed(&mut self) {
        crate::a11y::follow_later(self.hwnd);
        self.reset_caret();
        self.list.first = 0;
        if self.list.selected != 0 {
            self.list.selected = 0;
            // The rows change at once, so the highlight does too instead of gliding over them.
            let glide = self.visuals.selection.ImplicitAnimations().ok();
            let _ = self.visuals.selection.SetImplicitAnimations(None);
            let _ = self.highlight();
            let _ = self.visuals.selection.SetImplicitAnimations(glide.as_ref());
        }
        self.list.advanced = None;
        self.list.waited = false;
        self.catalog.files.clear();
        // Only files that were in view. One from further down would flash up for a moment.
        let shown: Vec<_> = self.list.hits.iter().take(self.list.visible).filter(|i| matches!(i.kind, "File" | "Folder")).cloned().collect();
        self.list.held.clear();
        let query = self.input.edit.text();
        self.sync.pending = self.search_synced();
        let scoped = addons::work_terms(&query, self.cfg.search.work);
        let old = addons::work_terms(&self.sync.query, self.cfg.search.work);
        let same_scope = scoped.is_some() == old.is_some();
        if self.sync.pending && same_scope {
            self.sync.files = providers::name_matches(&self.sync.files, scoped.unwrap_or(&query), 30);
        } else {
            self.sync.files.clear();
        }
        self.sync.query = query.clone();
        self.catalog.index_failed = false;
        self.catalog.pending = self.catalog.tx.is_some() && !query.trim().is_empty()
            && (addons::work_terms(&query, self.cfg.search.work).is_some()
                || addons::result(&query, &self.cfg.search, &self.catalog.custom).is_none());
        if self.catalog.pending {
            let (files, exact) = self.catalog.recent.lookup(&query, self.cfg.search.work, self.cfg.search.files);
            self.catalog.files = files;
            self.catalog.pending = !exact;
        }
        if self.catalog.pending && same_scope { self.list.held = shown; }
        unsafe {
            let _ = KillTimer(self.hwnd, QUERY);
            let _ = KillTimer(self.hwnd, SLOW);
            if self.catalog.pending || self.sync.pending {
                SetTimer(self.hwnd, SLOW, SLOW_MS, None);
            }
            if !self.sync.pending && let Some(tx) = &self.sync.tx { let _ = tx.send(String::new()); }
            if self.catalog.pending || self.sync.pending {
                let delay = if query.trim().chars().count() < 3 { 55 } else { 24 };
                SetTimer(self.hwnd, QUERY, delay, None);
            } else if let Some(tx) = &self.catalog.tx {
                let _ = tx.send(String::new());
            }
        }
        self.refresh();
    }
    fn search_synced(&self) -> bool {
        if self.sync.tx.is_none() { return false; }
        let q = self.input.edit.text();
        addons::work_terms(&q, true).is_some() ||
            (q.trim().chars().count() >= 3 && addons::result(&q, &self.cfg.search, &self.catalog.custom).is_none())
    }
    fn suggestions(&self) -> Vec<Item> {
        if !self.cfg.search.frequent { return vec![]; }
        self.catalog.usage.as_ref().map_or_else(Vec::new, |history| {
            let cfg = &self.cfg.search;
            let apps = if cfg.apps && cfg.learning { &self.catalog.items[..] } else { &[] };
            let paths = if cfg.files && cfg.file_learning { &self.catalog.frequent_files[..] } else { &[] };
            history.suggestions(apps, paths, cfg.limit as usize, learning::hour())
        })
    }
    /// Results are still on their way.
    fn searching(&self) -> bool {
        self.catalog.loading || self.catalog.pending || self.sync.pending
    }
    fn rows(&self) -> usize {
        if self.list.hits.is_empty() && (self.input.edit.text().trim().is_empty() || (self.searching() && !self.list.waited && !self.list.unmatched)) {
            0
        } else {
            self.list.hits.len().max(1).min(self.list.capacity())
        }
    }
    /// Rows of height the list takes. While typing it only grows, so it doesn't jump
    /// with every letter. `settle_height` gives the rest back once typing stops. With nothing
    /// to list (only a line saying so) none is kept: it would be an empty box.
    fn slots(&self) -> usize {
        let rows = self.rows();
        if rows == 0 || self.list.hits.is_empty() || self.list.advanced.is_some() { rows } else { rows.max(self.list.tall.min(self.list.capacity())) }
    }
    fn hold_height(&mut self) {
        let rows = self.rows();
        self.list.tall = if rows == 0 || self.list.hits.is_empty() || self.list.advanced.is_some() { 0 } else { self.list.tall.max(rows) };
        unsafe {
            let _ = KillTimer(self.hwnd, SHRINK);
            if self.list.tall > rows { SetTimer(self.hwnd, SHRINK, SHRINK_MS, None); }
        }
    }
    fn settle_height(&mut self) {
        // While nothing new has turned up, the answer may still come: the timer keeps running.
        // With rows of its own to show, the panel doesn't stand half empty for a slow search.
        if self.open && (self.catalog.pending || self.sync.pending) && !self.list.hits.iter().any(|i| !i.held) { return; }
        unsafe { let _ = KillTimer(self.hwnd, SHRINK); }
        if self.open && self.slots() > self.rows() {
            self.list.tall = self.rows();
            self.layout(false);
        }
    }
    fn refresh(&mut self) {
        let selected = self.list.hits.get(self.list.selected).filter(|_| self.list.selected > 0).map(|i| i.target.clone());
        let count = self.catalog.items.len();
        self.catalog.items.append(&mut self.catalog.files);
        let indexed_end = self.catalog.items.len();
        self.catalog.items.extend(self.sync.files.iter().cloned());
        let query = self.input.edit.text();
        let next = if query.trim().is_empty() {
            self.suggestions()
        } else if let Some(terms) = addons::work_terms(&query, self.cfg.search.work) {
            let mut rows: Vec<Item> = addons::work_link(&query).into_iter().collect();
            if self.sync.partial && let Some(row) = rows.first_mut() {
                row.name = crate::lang::t("Partial local results · Search Microsoft 365 online").into();
            } else if self.sync.found == Some(false) && let Some(row) = rows.first_mut() {
                row.name = crate::lang::t("No synced folder found · Search Microsoft 365 online").into();
            }
            let usage = self.catalog.usage.as_deref().map(|h| (h, learning::hour()));
            rows.extend(super::ranked(&self.catalog.items[count..], terms, super::SCROLLBACK - 1, usage));
            rows
        } else if let Some(addon) = addons::result(&query, &self.cfg.search, &self.catalog.custom) {
            vec![addon]
        } else if let Some(history) = &self.catalog.usage {
            super::personalized(&self.catalog.items, &query, super::SCROLLBACK, history, learning::hour())
        } else {
            super::rank(&self.catalog.items, &query, super::SCROLLBACK)
        };
        // The last files stay until the new ones arrive, so the list doesn't empty on every letter.
        let mut next = next;
        for item in &self.list.held {
            if next.len() >= self.list.visible { break; }
            if !next.iter().any(|i| i.target.eq_ignore_ascii_case(&item.target)) {
                next.push(Item { held: true, fit: super::LEFT_OVER, ..item.clone() });
            }
        }
        // Nothing yet for these letters: what was there stays until the answer, not a blank.
        if next.is_empty() && self.searching() && !query.trim().is_empty() && self.list.advanced.is_none() {
            next = self.list.hits.iter().take(self.list.visible).map(|i| Item { held: true, fit: super::LEFT_OVER, ..i.clone() }).collect();
        }
        let shown: Vec<_> = self.list.hits.iter().take(self.list.visible).map(|i| i.target.clone()).collect();
        super::keep_places(&mut next, &shown);
        // Only navigation changes layers. Typing over a fading list doubles the text.
        let transition = self.direction != 0.;
        self.list.hits = next;
        self.catalog.items.truncate(indexed_end);
        self.catalog.files = self.catalog.items.split_off(count);
        self.list.selected = selected.and_then(|t| self.list.hits.iter().position(|i| i.target == t)).unwrap_or(0);
        self.scroll();
        self.layout(transition);
    }
    fn layout(&mut self, transition: bool) {
        // New results replace the rows a scroll was sliding away.
        self.stop_sliding();
        self.hold_height();
        self.list.unmatched = self.list.hits.is_empty() && self.rows() > 0 && (self.list.unmatched || !self.searching());
        let old = self.stage.panel();
        let empty = self.rows() == 0;
        if empty {
            // Drop both layers before the field moves. A lingering selection can
            // otherwise appear in the gap even after the text has gone.
            let _ = self.visuals.outgoing.SetOpacity(0.);
            let _ = self.visuals.results.SetOpacity(0.);
            let _ = self.visuals.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        } else {
            let _ = self.visuals.results.SetOpacity(1.);
        }
        let cross = (empty || transition) && !crate::motion::reduced() && old.bottom - old.top > (self.bar_h * self.s).round() as i32;
        if cross {
            std::mem::swap(&mut self.visuals.surface, &mut self.visuals.spare);
            let _ = self.visuals.brush.SetSurface(&self.visuals.surface);
            let _ = self.visuals.lower_brush.SetSurface(&self.visuals.surface);
            let _ = self.transition();
            if empty { let _ = self.visuals.results.SetOpacity(0.); }
        }
        let height = (self.s * (self.bar_h + self.lift() + self.result_height())).round() as i32;
        if height != old.bottom - old.top {
            let panel = if self.cfg.search.floating {
                RECT {
                    bottom: old.top + height,
                    ..old
                }
            } else {
                RECT {
                    top: old.bottom - height,
                    ..old
                }
            };
            self.stage.set_panel(panel);
            self.place_lens();
            self.resize();
            // As in Quick Settings, the results travel up with the top of the
            // glass, while the search field stays attached to the bottom.
            self.split_layers();
            let dur = crate::motion::ms(if empty { 225 } else { 185 }, crate::motion::Kind::Popup);
            unsafe {
                let _ = KillTimer(self.hwnd, morph::TIMER_SETTLE);
                SetTimer(self.hwnd, morph::TIMER_SETTLE, dur + 35, None);
            }
            self.stage.clip_to(self.hwnd, self.stage.frame());
            if crate::motion::reduced() {
                self.stage.rest(&self.glass())
            } else {
                self.stage.slide(&self.gfx.compositor, &self.glass(), old, dur);
            }
        } else if empty {
            self.join_layers();
        } else {
            // Search opens with the layers joined. New results can fill the same height.
            self.split_layers();
            if cross { self.resize(); }
        }
        self.direction = 0.;
        let _ = self.paint();
    }
    fn transition(&self) -> Result<()> {
        use crate::gfx::{ms, v3};
        let c = &self.gfx.compositor;
        let b = c.CreateSurfaceBrushWithSurface(&self.visuals.spare)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetVerticalAlignmentRatio(if self.cfg.search.floating { 0. } else { 1. })?;
        self.visuals.outgoing.SetBrush(&b)?;
        let clip = c.CreateInsetClip()?;
        if self.cfg.search.floating {
            clip.SetTopInset(self.bar_h * self.s)?
        } else {
            clip.SetBottomInset(self.bar_h * self.s)?
        }
        self.visuals.outgoing.SetClip(&clip)?;
        let dx = self.direction * (self.width * 0.05).min(22.) * self.s;
        let duration = ms(crate::motion::ms(if dx == 0. { 140 } else { 235 }, crate::motion::Kind::Popup));
        let ease = c.CreateCubicBezierEasingFunction(v2(0.22, 0.75), v2(0.3, 1.))?;
        for (sprite, from, to) in [(&self.visuals.outgoing, 0., -dx), (&self.visuals.content, dx, 0.)] {
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0., v3(from, 0., 0.))?;
            a.InsertKeyFrameWithEasingFunction(1., v3(to, 0., 0.), &ease)?;
            a.SetDuration(duration)?;
            sprite.StartAnimation(&HSTRING::from("Offset"), &a)?;
        }
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0., if dx == 0. { 0.64 } else { 1. })?;
        a.InsertKeyFrameWithEasingFunction(1., 0., &ease)?;
        a.SetDuration(duration)?;
        self.visuals.outgoing.StartAnimation(&HSTRING::from("Opacity"), &a)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0., if dx == 0. { 0.42 } else { 0. })?;
        fade.InsertKeyFrameWithEasingFunction(1., 1., &ease)?;
        fade.SetDuration(duration)?;
        self.visuals.results.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        Ok(())
    }
    fn request_icons(&self) {
        if let Some(requests) = &self.art.requests {
            // The worker takes jobs from the end: visible rows first, then the rows a scroll reveals next.
            let (first, last) = (self.list.first, self.list.first + self.list.capacity());
            let near = (first.saturating_sub(OVERSCAN)..first).chain(last..last + OVERSCAN);
            let order = near.chain((first..last).rev());
            requests.replace(order.filter_map(|i| self.list.hits.get(i))
                .filter(|item| matches!(item.kind,"App"|"Tool"|"File"|"Folder") && !self.art.icons.contains_key(&item.target))
                .map(|item|(item.target.clone(),item.kind)).collect());
        }
    }

    fn scroll(&mut self) {
        self.list.scroll();
        self.request_icons();
    }
    fn resize(&mut self) {
        let r = self.stage.panel();
        let _ = self.visuals.surface.Resize(SizeInt32 {
            Width: r.right - r.left,
            Height: r.bottom - r.top,
        });
    }
    fn style_results(&mut self) {
        let styled = (|| -> Result<()> {
            let c = &self.gfx.compositor;
            let edge = 2. * pad(&self.cfg);
            let size = v2(((self.width - 2. * edge) * self.s).max(1.), (ROW - edge) * self.s);
            let rounded = |sprite: &SpriteVisual, radius, color| -> Result<()> {
                let mask = c.CreateMaskBrush()?;
                mask.SetSource(&c.CreateColorBrushWithColor(color)?)?;
                mask.SetMask(&self.gfx.rounded_brush(radius, None)?)?;
                sprite.SetBrush(&mask)
            };
            let outer = roundness(&self.cfg, self.bar_h);
            // Follows the panel as it grows, and stops above the field once that is split off.
            let line = self.s.round();
            let inside = c.CreateExpressionAnimationWithExpression(&HSTRING::from(
                "Vector2(Max(0.0, p.Size.X - 2.0 * line), Max(0.0, p.Size.Y - cut.BottomInset - 2.0 * line))"
            ))?;
            inside.SetReferenceParameter(&HSTRING::from("p"), &self.visuals.panel)?;
            inside.SetReferenceParameter(&HSTRING::from("cut"), &self.visuals.cut)?;
            inside.SetScalarParameter(&HSTRING::from("line"), line)?;
            let shape = &self.visuals.shape;
            shape.SetOffset(v2(line, line))?;
            shape.SetCornerRadius(v2(1., 1.) * (outer * self.s - line).max(0.))?;
            shape.StartAnimation(&HSTRING::from("Size"), &inside)?;
            let radius = ((outer - edge) * self.s).clamp(0., size.Y.min(size.X) * 0.5);
            self.visuals.selection.SetSize(size)?;
            let v = if crate::settings::popup_theme().0 { 255 } else { 0 };
            for (visual, alpha) in [(&self.visuals.track,31),(&self.visuals.thumb,166)] {
                rounded(visual,1.5*self.s,Color { A:alpha,R:v,G:v,B:v })?;
            }
            rounded(&self.visuals.selection, radius, Color {
                R: v,
                G: v,
                B: v,
                A: if v == 0 { 28 } else { 38 },
            })?;
            let kids = self.visuals.selection.Children()?;
            kids.RemoveAll()?;
            let mark = c.CreateSpriteVisual()?;
            let accent = crate::settings::popup_theme().1;
            let accent = Color {
                A: 255,
                R: (accent.r * 255.) as u8,
                G: (accent.g * 255.) as u8,
                B: (accent.b * 255.) as u8,
            };
            rounded(&mark, 1.5 * self.s, accent)?;
            mark.SetSize(v2(3. * self.s, 20. * self.s))?;
            self.visuals.caret.SetBrush(&c.CreateColorBrushWithColor(accent)?)?;
            self.visuals.caret.SetSize(v2(1.5 * self.s, 22. * self.s))?;
            mark.SetOffset(crate::gfx::v3(4. * self.s, (size.Y - 20. * self.s) / 2., 0.))?;
            kids.InsertAtTop(&mark)?;
            self.visuals.selection
                .SetImplicitAnimations(&self.gfx.implicit_animations(if crate::motion::reduced() {
                    0
                } else {
                    crate::motion::ms(115, crate::motion::Kind::Popup)
                })?)
        })();
        if let Err(error) = styled {
            crate::health::log(&format!("search selection: {error}"));
        }
        let edge = Color {
            A: 40,
            R: 255,
            G: 255,
            B: 255,
        };
        let _ = self.visuals.round.fit_with_config(
            &self.cfg,
            &self.gfx,
            &self.visuals.backdrop,
            roundness(&self.cfg, self.bar_h) * self.s,
            self.s.round(),
            edge,
        );
        self.place_lens();
    }

    /// In the dock, the results' glass stops short of the field: where its lens is.
    fn place_lens(&self) {
        if self.cfg.search.floating {
            return;
        }
        let (x, y) = self.stage.base();
        let p = self.stage.panel();
        let h = (p.bottom - p.top) as f32 - ((self.bar_h + GAP) * self.s).round();
        crate::lens::place(&self.visuals.backdrop, [x, y, (p.right - p.left) as f32, h.max(0.0)]);
    }

    /// The gap between the results and the field, while there are results (dock placement).
    fn lift(&self) -> f32 {
        if self.cfg.search.floating || self.rows() == 0 { 0. } else { GAP }
    }
    fn result_height(&self) -> f32 {
        if self.rows() == 0 { 0. } else { self.slots() as f32 * ROW + 2. * pad(&self.cfg) }
    }
    fn highlight(&self) -> Result<()> {
        let s = self.s;
        let field = self.bar_h;
        let floating = self.cfg.search.floating;
        if self.list.hits.is_empty() {
            self.visuals.selection.SetOpacity(0.)?;
        } else {
            let i = self.list.selected.saturating_sub(self.list.first) as f32;
            let edge = 2. * pad(&self.cfg);
            let y = if floating { field + ROW * i + edge } else { -field - self.lift() - ROW * (i + 1.) };
            // It stays inside the glass; only the rows slide. With more results
            // than rows, it stops short of the scrollbar instead of running under it.
            let scrollbar = self.list.hits.len() > self.list.capacity();
            let width = self.width - edge - if scrollbar { 20. } else { edge };
            self.visuals.selection.SetSize(v2((width * s).max(1.), (ROW - edge) * s))?;
            self.visuals.selection.SetOffset(crate::gfx::v3(edge * s, y * s, 0.))?;
            self.visuals.selection.SetOpacity(1.)?;
        }
        Ok(())
    }
    fn paint(&self) -> Result<()> {
        self.highlight()?;
        let line = self.cfg.search.floating && self.rows() > 0;
        self.visuals.divider.SetIsVisible(line)?;
        if line {
            let ink = if crate::settings::popup_theme().0 { 255 } else { 0 };
            let color = Color { A: 26, R: ink, G: ink, B: ink };
            self.visuals.divider.SetBrush(&self.gfx.compositor.CreateColorBrushWithColor(color)?)?;
            self.visuals.divider.SetSize(v2((self.width - 36.) * self.s, self.s.round().max(1.)))?;
            self.visuals.divider.SetOffset(crate::gfx::v3(18. * self.s, self.bar_h * self.s, 0.))?;
        }
        let s = self.s;
        let w = self.width;
        let field = self.bar_h;
        let floating = self.cfg.search.floating;
        // Where the field starts, and where the results end (dock placement: the gap between).
        let results = self.result_height();
        let bar = if floating { 0. } else { results + self.lift() };
        let dark = crate::settings::popup_theme().0;
        let ink = if dark { 1. } else { 0. };
        // Only rows move during a scroll. The track shares the fixed viewport.
        let overflow = self.list.hits.len().saturating_sub(self.list.capacity());
        self.visuals.track.SetIsVisible(overflow > 0 && self.rows() > 0)?;
        if overflow > 0 {
            let length = (results - 24.).max(1.);
            let thumb = (length * self.list.capacity() as f32 / self.list.hits.len() as f32).clamp(12_f32.min(length),length);
            let progress = self.list.first.min(overflow) as f32 / overflow as f32;
            let at = (length-thumb) * if floating {progress} else {1.-progress};
            self.visuals.track.SetSize(v2(3.*s,length*s))?;
            self.visuals.track.SetOffset(crate::gfx::v3((w-10.)*s,(if floating {field+12.} else {12.})*s,0.))?;
            self.visuals.thumb.SetSize(v2(3.*s,thumb*s))?;
            self.visuals.thumb.SetOffset(crate::gfx::v3(0.,at*s,0.))?;
        }
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.visuals.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96. * s, 96. * s);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 / s, off.y as f32 / s));
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
            let result = (|| -> Result<()> {
                let dw = self.gfx.dwrite();
                let brush = |a| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a }, None);
                let rect = |left, top, right, h| D2D_RECT_F {
                    left,
                    top,
                    right,
                    bottom: top + h,
                };
                let format = |size, font, weight| -> Result<IDWriteTextFormat> {
                    let f = dw.text_format(
                        font,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size * s,
                        crate::lang::locale(),
                    )?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    Ok(f)
                };
                let ui = w!("Segoe UI Variable Text");
                let title = format(14., ui, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
                let small = format(12., ui, DWRITE_FONT_WEIGHT_NORMAL)?;
                let icon = format(18., w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL)?;
                let result_icon = format(24., w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL)?;
                result_icon.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                let input = format(18., ui, DWRITE_FONT_WEIGHT_NORMAL)?;
                for f in [&title, &small] {
                    f.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &dw.CreateEllipsisTrimmingSign(f)?,
                    )?;
                }
                let text = |t: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, a: f32| -> Result<()> {
                    draw_line(&ctx, &dw, s, t, f, r, &brush(a)?)?;
                    Ok(())
                };
                let q = self.input.edit.text();
                let formats = RowFormats { title: &title, small: &small, icon: &icon, glyph: &result_icon };
                for i in self.list.first..(self.list.first + self.list.capacity()).min(self.list.hits.len()) {
                    self.draw_row(&ctx, &formats, i, self.row_top(i as f32 - self.list.first as f32), ink)?;
                }
                if self.rows() > 0 {
                    if self.list.hits.is_empty() {
                        let status = if self.searching() && !self.list.unmatched {
                            crate::lang::t("Searching…")
                        } else if self.sync.partial && self.search_synced() {
                            crate::lang::t("No match in scanned folders · Synced search incomplete")
                        } else if self.catalog.index_failed {
                            crate::lang::t("Windows Search is unavailable")
                        } else if !(self.cfg.search.apps || self.cfg.search.settings || self.cfg.search.files || self.cfg.search.contents || self.cfg.search.work) {
                            crate::lang::t("Choose a search source in Search settings")
                        } else {
                            crate::lang::t("No matches")
                        };
                        text(status, &title, rect(22., if floating { field } else { results - ROW }, w - 18., ROW), 0.7)?;
                    }
                }
                // In the dock the field stands on the dock's own glass, which is light over a pale
                // backdrop whatever the theme: its words follow that glass.
                let ink = if !floating && self.cfg.glass().liquid { if self.cfg.glass().light { 0. } else { 1. } } else { ink };
                let brush = |a| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a }, None);
                let text = |t: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, a: f32| -> Result<()> {
                    draw_line(&ctx, &dw, s, t, f, r, &brush(a)?)?;
                    Ok(())
                };
                text("\u{E721}", &icon, rect(21., bar, 48., field), 0.85)?;
                text("Esc", &small, rect(w - 43., bar, w - 10., field), 0.6)?;
                let measure = |n| -> Result<f32> {
                    if n == 0 {
                        return Ok(0.);
                    }
                    let l = dw.CreateTextLayout(&self.input.edit.before(n).encode_utf16().collect::<Vec<_>>(), &input, 100000., field * s)?;
                    let mut m = DWRITE_TEXT_METRICS::default();
                    l.GetMetrics(&mut m)?;
                    Ok(m.widthIncludingTrailingWhitespace / s)
                };
                let caret = measure(self.input.edit.caret())?;
                let x = 56. - (caret - (w - 115.)).max(0.);
                let (a, b) = self.input.edit.selection();
                if a != b {
                    ctx.FillRectangle(
                        &rect((x + measure(a)?).max(56.), bar + field * 0.5 - 13., (x + measure(b)?).min(w - 52.), 26.),
                        &brush(0.21)?,
                    );
                }
                if q.is_empty() {
                    text(crate::lang::t("Search"), &input, rect(59., bar, w - 52., field), 0.55)?
                } else {
                    ctx.PushAxisAlignedClip(&rect(55., bar, w - 52., field), D2D1_ANTIALIAS_MODE_ALIASED);
                    let run = text(&q, &input, rect(x, bar, w - 52., field), 1.);
                    ctx.PopAxisAlignedClip();
                    run?;
                }
                let center = if floating { field * 0.5 } else { -field * 0.5 };
                self.visuals.caret.SetOffset(crate::gfx::v3((x + caret) * s, (center - 11.) * s, 0.))?;
                self.update_caret_visibility()
            })();
            drawing.end()?;
            result?;
        }
        self.paint_overscan(ink)
    }
    /// The top of the row drawn `offset` rows past the first visible one, in DIPs.
    fn row_top(&self, offset: f32) -> f32 {
        if self.cfg.search.floating {
            self.bar_h + pad(&self.cfg) + ROW * offset
        } else {
            self.result_height() - pad(&self.cfg) - ROW * (offset + 1.)
        }
    }
    fn row_formats(&self) -> Result<(IDWriteTextFormat, IDWriteTextFormat, IDWriteTextFormat, IDWriteTextFormat)> {
        let dw = self.gfx.dwrite();
        let format = |size, font, weight| -> Result<IDWriteTextFormat> {
            let f = unsafe { dw.text_format(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * self.s, crate::lang::locale())? };
            unsafe {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            Ok(f)
        };
        let ui = w!("Segoe UI Variable Text");
        let title = format(14., ui, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let small = format(12., ui, DWRITE_FONT_WEIGHT_NORMAL)?;
        let icon = format(18., w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL)?;
        let glyph = format(24., w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL)?;
        unsafe {
            glyph.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            for f in [&title, &small] {
                f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dw.CreateEllipsisTrimmingSign(f)?)?;
            }
        }
        Ok((title, small, icon, glyph))
    }
    /// Draws result row `i` with its top at `y`.
    fn draw_row(&self, ctx: &ID2D1DeviceContext, f: &RowFormats, i: usize, y: f32, ink: f32) -> Result<()> {
        let Some(item) = self.list.hits.get(i) else { return Ok(()) };
        let w = self.width;
        let q = self.input.edit.text();
        let rect = |left, top, right, h| D2D_RECT_F { left, top, right, bottom: top + h };
        let text = |t: &str, format: &IDWriteTextFormat, r: D2D_RECT_F, a: f32| -> Result<()> {
            unsafe {
                let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a }, None)?;
                draw_line(ctx, &self.gfx.dwrite(), self.s, t, format, r, &brush)
            }
        };
    if actions::available(item) {
        text(crate::lang::more(), f.icon, rect(w - 40., y, w - 10., ROW), 0.57)?;
    }
    let glyph = match item.kind {
        "Calculator" | "Conversion" => "\u{E8EF}",
        "Shortcut" => "\u{E774}",
        "Power" | "Confirm" => "\u{E7E8}",
        "Cancel" => "\u{E72B}",
        "Tool" => "\u{E912}",
        "Action" => "\u{E76B}",
        "App" => "\u{E71D}",
        "Setting" => "\u{E713}",
        "Folder" => "\u{E8B7}",
        _ => "\u{E8A5}",
    };
    let image = self
        .art.icons
        .get(&item.target)
        .and_then(Option::as_ref)
        .filter(|_| self.cfg.search.app_icons && matches!(item.kind, "App" | "Tool" | "File" | "Folder"));
    if let Some((pixels, iw, ih)) = image {
        crate::gfx::draw_icon_image(ctx, pixels, *iw, *ih, (16., y + 10.), 28.)?;
    } else {
        text(glyph, f.glyph, rect(16., y, 44., ROW), 0.83)?;
    }
    text(&item.name, f.title, rect(56., y + 5., w - 48., 22.), 0.98)?;
    let detail = match item.kind {
        "App" | "Tool" if q.trim().is_empty() => crate::lang::t("Frequently used"),
        "File" | "Folder" => &item.target,
        "Power" => crate::lang::t("Power command · Confirmation required"),
        "Cancel" => crate::lang::t("Go back to results"),
        "Confirm" => crate::lang::t("Select to confirm"),
        "Tool" => crate::lang::t("Windows tool"),
        "Setting" => crate::lang::t("Windows Settings"),
        "Calculator" | "Conversion" => crate::lang::t("Enter to copy"),
        "Shortcut" if addons::work_terms(&q, self.cfg.search.work).is_some() => crate::lang::t("Online search · Opens in your browser"),
        "Shortcut" => crate::lang::t("Open in browser"),
        "Action" if item.target == "uninstall" => crate::lang::t("Manage in Installed apps"),
        "Action" => self.list.advanced.as_ref().map_or("", |(app, _)| app.name.as_str()),
        _ => crate::lang::t("Application"),
    };
    let coverage;
    let detail = if self.sync.partial && self.search_synced() && self.list.advanced.is_none()
        && self.list.hits.get(self.list.first).is_some_and(|row| row.target == item.target) && item.kind != "Shortcut" {
        coverage = crate::lang::tf("Partial synced search · {detail}", &[&(detail)]);
        &coverage
    } else { detail };
    text(detail, f.small, rect(56., y + 25., w - 48., 18.), 0.65)?;
        Ok(())
    }
    /// Draws the rows just beyond each visible edge onto their own layer, and lines
    /// that layer up with the rows wherever they slide.
    fn paint_overscan(&self, ink: f32) -> Result<()> {
        let s = self.s;
        let v = &self.visuals;
        let panel = self.stage.panel();
        let rows = self.rows();
        let reach = OVERSCAN as f32 * ROW;
        let width = (panel.right - panel.left).max(1);
        let content = self.bar_h + self.lift() + self.result_height();
        let height = ((content + 2. * reach) * s).ceil() as i32;
        if v.overscan_size.get() != (width, height) {
            v.overscan_surface.Resize(SizeInt32 { Width: width, Height: height })?;
            v.overscan_size.set((width, height));
        }
        v.overscan.SetSize(v2(width as f32, height as f32))?;
        // Like the rows, the layer hangs from the field's edge of the panel, so it
        // stays lined up while the panel grows or shrinks.
        let floating = self.cfg.search.floating;
        let (anchor, top) = if floating { (0., -reach) } else { (1., -(content + reach)) };
        v.overscan.SetRelativeOffsetAdjustment(crate::gfx::v3(0., anchor, 0.))?;
        let follow = self.gfx.compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("c.Offset + Vector3(0, {}, 0)", top * s)))?;
        follow.SetReferenceParameter(&HSTRING::from("c"), &v.content)?;
        v.overscan.StartAnimation(&HSTRING::from("Offset"), &follow)?;
        // Only the band where rows show, fixed while the rows move.
        if floating {
            v.overscan_clip.SetTopInset(self.bar_h * s)?;
            v.overscan_clip.SetBottomInset(0.)?;
        } else {
            v.overscan_clip.SetTopInset(0.)?;
            v.overscan_clip.SetBottomInset((self.bar_h + self.lift()) * s)?;
        }
        let (title, small, icon, glyph) = self.row_formats()?;
        let formats = RowFormats { title: &title, small: &small, icon: &icon, glyph: &glyph };
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = v.overscan_surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off, crate::lang::rtl())?;
            ctx.SetDpi(96. * s, 96. * s);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 / s, off.y as f32 / s + reach));
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
            let result = (|| -> Result<()> {
                if rows == 0 { return Ok(()); }
                let first = self.list.first;
                let last = first + self.list.capacity();
                for i in first.saturating_sub(OVERSCAN)..first {
                    self.draw_row(&ctx, &formats, i, self.row_top(i as f32 - first as f32), ink)?;
                }
                for i in last..last + OVERSCAN {
                    self.draw_row(&ctx, &formats, i, self.row_top(i as f32 - first as f32), ink)?;
                }
                Ok(())
            })();
            drawing.end()?;
            result
        }
    }
    fn confirm_power(&mut self, item: Item, index: usize) {
        let Some(command) = actions::power_command(&item) else { return };
        let question = command.question().unwrap_or(match command {
            crate::power::Action::Sleep => crate::lang::t("Put this PC to sleep?"),
            _ => crate::lang::t("Lock this PC?"),
        });
        self.list.hits = vec![
            Item::new(crate::lang::t("Cancel"), "cancel", "Cancel", ""),
            Item::new(question, "confirm-power", "Confirm", ""),
        ];
        self.list.advanced = Some((item,index));
        self.list.selected = 0;
        self.list.first = 0;
        self.direction = -1.;
        self.layout(true);
    }
    fn more(&mut self, index: usize) {
        let Some(item) = self.list.hits.get(index).filter(|i| !i.held && actions::available(i)).cloned() else {
            return;
        };
        self.list.hits = actions::list(&item, &self.cfg);
        self.list.advanced = Some((item, index));
        self.list.first = 0;
        self.list.selected = 0;
        self.direction = -1.;
        self.layout(true);
    }
    fn back(&mut self) -> bool {
        let Some((item, index)) = self.list.advanced.take() else { return false };
        self.direction = 1.;
        self.list.selected = 0;
        self.refresh();
        self.list.selected = self
            .list.hits
            .iter()
            .position(|i| i.target == item.target)
            .unwrap_or(index.min(self.list.hits.len().saturating_sub(1)));
        self.scroll();
        let _ = self.paint();
        true
    }
    fn scrollbar(&self, lp: LPARAM) -> Option<usize> {
        let (x, y) = self.stage.xy(lp);
        if self.list.hits.len() <= self.list.capacity() || x / self.s < self.width - 14. { return None; }
        let top = if self.cfg.search.floating { self.bar_h } else { 0. };
        let y = y / self.s - top;
        if !(0. ..self.result_height()).contains(&y) { return None; }
        let fraction = ((y - 12.) / (self.result_height() - 24.)).clamp(0., 1.);
        let position = if self.cfg.search.floating { fraction } else { 1. - fraction };
        Some((position * (self.list.hits.len() - self.list.capacity()) as f32).round() as usize)
    }
    fn row(&self, lp: LPARAM) -> Option<usize> {
        if self.scrollbar(lp).is_some() { return None; }
        let (_, y) = self.stage.xy(lp);
        row_at(
            if self.cfg.search.floating {
                y / self.s - self.bar_h - pad(&self.cfg)
            } else {
                self.result_height() - pad(&self.cfg) - y / self.s
            },
            self.rows(),
        )
        .map(|i| i + self.list.first)
        .filter(|i| *i < self.list.hits.len())
    }
    /// Slides the rows from where `old` left them. The rows around the visible
    /// ones are drawn too, so whatever slides into view is a real row.
    fn scroll_animation(&mut self, old: usize) -> Result<()> {
        const MS: u32 = 150;
        let (x1, y1, x2, y2) = (0.2, 0.75, 0.25, 1.);
        let direction = if self.cfg.search.floating { 1. } else { -1. };
        let shift = (self.list.first as f32 - old as f32) * direction * ROW * self.s;
        let duration = crate::motion::ms(MS, crate::motion::Kind::Popup).max(1);
        // A wheel that keeps turning continues from where the rows are now.
        let carried = self.sliding.map_or(0., |(start, from)| {
            let t = start.elapsed().as_secs_f32() * 1000. / duration as f32;
            from * (1. - cubic_bezier(t, x1, y1, x2, y2))
        });
        let reach = OVERSCAN as f32 * ROW * self.s;
        let from = (shift + carried).clamp(-reach, reach);
        // Nothing has changed the list yet if it scrolls right after opening.
        self.split_layers();
        self.paint()?;
        let c = &self.gfx.compositor;
        let ease = c.CreateCubicBezierEasingFunction(v2(x1, y1), v2(x2, y2))?;
        let a = c.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0., crate::gfx::v3(0., from, 0.))?;
        a.InsertKeyFrameWithEasingFunction(1., crate::gfx::v3(0., 0., 0.), &ease)?;
        a.SetDuration(crate::gfx::ms(duration))?;
        self.visuals.content.StartAnimation(&HSTRING::from("Offset"), &a)?;
        self.sliding = Some((std::time::Instant::now(), from));
        Ok(())
    }
    fn step(&mut self, up: bool) {
        let first = self.list.first;
        if self.list.step(up) {
            self.moved(first);
        }
    }
    /// Scrolls the results with the wheel, wherever the pointer or highlight is.
    fn wheel(&mut self, up: bool, count: usize, pointer: LPARAM) {
        let first = self.list.first;
        let inside = (0. ..self.width).contains(&(self.stage.xy(pointer).0 / self.s));
        let slot = self.row(pointer).filter(|_| inside).map(|i| i - first);
        if self.list.wheel(up, count, slot) {
            self.moved(first);
        }
    }
    /// Shows a new selection, with a slide if the list left row `first`.
    fn moved(&mut self, first: usize) {
        self.request_icons();
        if first == self.list.first {
            let _ = self.highlight();
        } else if crate::motion::reduced() || self.scroll_animation(first).is_err() {
            let _ = self.paint();
        }
    }
    fn insert(&mut self, text: &str) {
        let (a, b) = self.input.edit.selection();
        let space = 256usize.saturating_sub(self.input.edit.text().chars().count() - (b - a));
        if space > 0 {
            self.input.edit.insert(&text.chars().take(space).collect::<String>());
            self.changed();
        }
    }
    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 };
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
        match key {
            VK_UP | VK_DOWN => return self.step((key == VK_UP) != self.cfg.search.floating),
            VK_LEFT if self.list.advanced.is_some() => {
                self.back();
                return;
            }
            VK_RIGHT if !shift && !ctrl && self.list.hits.get(self.list.selected).is_some_and(actions::available) => return self.more(self.list.selected),
            VK_LEFT => self.input.edit.left(shift),
            VK_RIGHT => self.input.edit.right(shift),
            VK_HOME => self.input.edit.home(shift),
            VK_END => self.input.edit.end(shift),
            VK_BACK => {
                self.input.edit.backspace();
                return self.changed();
            }
            VK_DELETE => {
                self.input.edit.delete();
                return self.changed();
            }
            VK_A if ctrl => self.input.edit.select_all(),
            VK_C if ctrl => {
                self.input.edit.copy_selection(|s| { let _ = crate::textedit::set_clipboard(self.hwnd, s); });
            }
            VK_V if ctrl => {
                if let Some(t) = crate::textedit::clipboard_text() {
                    self.insert(&t)
                }
                return;
            }
            _ => return,
        }
        let _ = self.paint();
    }
}
fn execute() {
    if let Some((dock, item, key, choice)) = with(|p| p.execute.take()).flatten() {
        actions::run(dock, item, &key, choice)
    }
}
fn schedule(item: Item, key: String) {
    with(|p| {
        let choice = (learning::enabled(&item, &p.cfg.search) && matches!(key.as_str(), "open" | "admin"))
            .then(|| learning::Choice::new(&item, &p.input.edit.text()));
        p.execute = Some((p.owner, item, key, choice));
    });
    close();
}
fn launch(index: Option<usize>) {
    if let Some((item, key)) = with(|p| {
        if !p.open {
            return None;
        }
        let at = index.unwrap_or(p.list.selected);
        let row = p.list.hits.get(at)?;
        // Nothing for this query yet: Enter must not open the last query's file.
        if row.held && index.is_none() && at == 0 { return None; }
        if row.kind == "Power" {
            p.confirm_power(row.clone(),at);
            return None;
        }
        if row.kind == "Cancel" {
            p.back();
            return None;
        }
        if let Some((source, _)) = &p.list.advanced {
            return Some((source.clone(), row.target.clone()));
        }
        if matches!(row.kind, "Calculator" | "Conversion") {
            let _ = crate::textedit::set_clipboard(p.hwnd, &row.target);
            return None;
        }
        Some((row.clone(), "open".into()))
    })
    .flatten()
    {
        schedule(item, key)
    }
}
extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = crate::a11y::message(hwnd, &a11y::SURFACE, msg, wp, lp) {
        return done;
    }
    unsafe {
        match msg {
            WM_TIMER if wp.0 == HIDE => {
                let _ = KillTimer(hwnd, HIDE);
                if with(|p| {
                    if p.open {
                        return false;
                    }
                    p.restore();
                    p.input.edit = TextEdit::new("");
                    p.list.advanced = None;
                    p.catalog.pending = false;
                    p.catalog.items.clear();
                    p.catalog.files.clear();
                    p.catalog.recent.0.clear();
                    p.list.hits.clear();
                    true
                }) == Some(true)
                {
                    // Windows next brings up whatever is behind search. With no app open, that's
                    // the taskbar if Windows has shown it again, and it would cover the dock.
                    if GetForegroundWindow() == hwnd {
                        crate::taskbar::rehide();
                    }
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    execute();
                }
            }
            WM_TIMER if wp.0 == morph::TIMER_START => {
                with(|p| p.stage.start(hwnd, &p.gfx.compositor, &p.glass()));
            }
            WM_TIMER if wp.0 == morph::TIMER_SETTLE => {
                with(|p| {
                    p.stage.settle(hwnd);
                    if p.rows() == 0 {
                        // The results have shrunk away: back to the layers search opens with,
                        // so closing fades exactly what opening showed.
                        p.join_layers();
                    }
                });
            }
            WM_TIMER if wp.0 == BLINK => {
                with(|p| if p.open {
                    let _ = p.blink();
                });
            }
            WM_TIMER if wp.0 == SLOW => {
                let _ = KillTimer(hwnd, SLOW);
                with(|p| if p.open && p.searching() && p.list.hits.is_empty() {
                    p.list.waited = true;
                    p.list.unmatched = false;
                    p.layout(false);
                    let _ = p.paint();
                });
            }
            WM_TIMER if wp.0 == SHRINK => {
                with(|p| p.settle_height());
            }
            WM_TIMER if wp.0 == QUERY => {
                let _ = KillTimer(hwnd, QUERY);
                with(|p| {
                    if p.sync.pending && let Some(tx) = &p.sync.tx {
                        let _ = tx.send(p.input.edit.text());
                    }
                    if p.catalog.pending && let Some(tx) = &p.catalog.tx {
                        let _ = tx.send(p.input.edit.text());
                    }
                });
            }
            READY => {
                with(|p| p.receive());
            }
            WM_NCHITTEST => {
                return with(|p| p.stage.hit_test(lp))
                    .flatten()
                    .unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp));
            }
            WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE && with(|p| p.popup) != Some(true) => close(),
            WM_CLOSE => close(),
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => {
                    if with(|p| p.back()) != Some(true) {
                        close()
                    }
                }
                VK_RETURN if lp.0 & (1<<30) == 0 => launch(None),
                VK_RETURN => {},
                k => {
                    with(|p| {
                        if p.open {
                            p.key(k)
                        }
                    });
                }
            },
            WM_CHAR => {
                with(|p| {
                    if !p.open {
                        return;
                    }
                    let code = wp.0 as u16;
                    if (0xd800..=0xdbff).contains(&code) {
                        p.input.high = Some(code);
                        return;
                    }
                    let units = [p.input.high.take().unwrap_or(0), code];
                    if code >= 32 && code != 127 {
                        p.insert(&String::from_utf16_lossy(&units[usize::from(units[0] == 0)..]));
                    }
                });
            }
            WM_MOUSEWHEEL => {
                // Wheel messages carry screen coordinates, unlike the other mouse messages.
                let mut at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut at);
                let pointer = LPARAM(((at.y as u16 as isize) << 16) | at.x as u16 as isize);
                with(|p| {
                    if !p.open || p.popup { return; }
                    let (steps, rest) = crate::widgets::slot::wheel_steps(p.list.wheel, (wp.0 >> 16) as i16 as i32);
                    p.list.wheel = rest;
                    p.wheel((steps < 0) != p.cfg.search.floating, (steps.unsigned_abs() as usize).min(OVERSCAN), pointer);
                });
            }
            WM_MOUSEMOVE => {
                with(|p| {
                    if p.open && !p.popup && p.list.mouse.replace(lp.0) != Some(lp.0) {
                        if let Some(i) = p.row(lp).filter(|i| *i != p.list.selected) {
                            p.list.selected = i;
                            let _ = p.highlight();
                        }
                    }
                });
            }
            WM_RBUTTONUP => {
                if let Some((item, rows)) = with(|p| {
                    let i = p.row(lp)?;
                    let item = p.list.hits.get(i).filter(|i| actions::available(i) && p.open)?.clone();
                    p.popup = true;
                    p.list.selected = i;
                    let _ = p.highlight();
                    Some((item.clone(), actions::list(&item, &p.cfg)))
                })
                .flatten()
                {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let choice = crate::ENGINE.with_borrow(Clone::clone).and_then(|e| {
                        crate::menu::grow_from(RECT {
                            left: pt.x - 9,
                            right: pt.x + 9,
                            top: pt.y - 4,
                            bottom: pt.y + 4,
                        });
                        crate::menu::run(
                            &e,
                            hwnd,
                            rows.iter()
                                .enumerate()
                                .map(|(i, r)| crate::menu::Entry::item(i + 1, &r.name, None))
                                .collect(),
                            pt.x,
                            pt.y,
                        )
                    });
                    with(|p| p.popup = false);
                    if let Some(row) = choice.and_then(|i| i.checked_sub(1)).and_then(|i| rows.get(i)) {
                        schedule(item, row.target.clone());
                    } else if GetForegroundWindow() != hwnd {
                        close()
                    }
                }
            }
            WM_LBUTTONUP => {
                if let Some(i) = with(|p| {
                    if !p.open { return None; }
                    if let Some(first) = p.scrollbar(lp) {
                        p.list.first = first;
                        p.request_icons();
                        p.list.selected = p.list.selected.clamp(first, first + p.list.capacity() - 1);
                        let _ = p.paint();
                        return None;
                    }
                    let (x, y) = p.stage.xy(lp);
                    if x / p.s > p.width - 52.
                        && (if p.cfg.search.floating {
                            y / p.s < p.bar_h
                        } else {
                            y / p.s >= p.result_height() + p.lift()
                        })
                    {
                        return Some(usize::MAX);
                    }
                    let i = p.row(lp)?;
                    if x / p.s > p.width - 52. && actions::available(&p.list.hits[i]) {
                        p.more(i);
                        return None;
                    }
                    Some(i)
                })
                .flatten()
                {
                    if i == usize::MAX { close() } else { launch(Some(i)) }
                }
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

#[cfg(test)]
fn assert_two_rows(p: &DockSearch, field: RECT) {
    let panel = p.stage.panel();
    let inset = pad(&p.cfg);
    let rows = (2. * ROW + 2. * inset) as i32;
    if p.cfg.search.floating {
        assert_eq!((panel.top, panel.bottom), (field.top, field.bottom + rows));
        assert_eq!(p.row_top(0.), (field.bottom - field.top) as f32 + inset);
        assert_eq!(p.row_top(1.) + ROW + inset, (panel.bottom - panel.top) as f32);
    } else {
        assert_eq!((panel.top, panel.bottom), (field.top - GAP as i32 - rows, field.bottom));
        assert_eq!(p.row_top(1.), inset);
        assert_eq!(p.row_top(0.) + ROW + inset + GAP, (field.top - panel.top) as f32);
    }
}

#[test]
#[ignore = "Needs interactive Windows composition"]
fn hidden_panel() {
    super::providers::com(|| {
        let engine = Engine::new().unwrap();
        let mut p = create(&engine).unwrap();
        p.open = true;
        p.cfg.search.limit = 2;
        // `position` sets this from the limit when search opens.
        p.list.visible = 2;
        p.catalog.items = providers::settings();
        let bar = RECT {
            left: 200,
            right: 760,
            top: 600,
            bottom: 656,
        };
        p.stage.place(p.hwnd, bar, 14., bar, RECT { top: 100, ..bar }, 1.);
        p.style_results();
        p.resize();
        p.paint().unwrap();
        for query in ["shutdown","restart"] {
            p.insert(query);
            assert_eq!(p.list.hits[0].kind,"Power");
            p.confirm_power(p.list.hits[0].clone(),0);
            assert_eq!(p.list.hits[p.list.selected].kind,"Cancel");
            assert_eq!(p.list.hits[1].target,"confirm-power");
            assert!(p.back());
            p.input.edit.select_all();
        }
        // The recording goes steam -> stea -> steam with an index response
        // arriving after the synchronous app results. Never drop a row here.
        let (send, _queries) = mpsc::channel();
        p.catalog.tx = Some(send);
        let (send, receive) = mpsc::channel();
        p.catalog.rx = Some(receive);
        p.catalog.items.push(Item::new("Steam", "steam.exe", "App", ""));
        p.insert("steam");
        send.send(Update::Files("steam".into(), Some(vec![Item::new("steam.txt", "file", "File", "")]), false)).unwrap();
        p.receive();
        let full = p.stage.panel();
        assert_eq!(p.rows(), 2);
        p.key(VK_BACK);
        assert_eq!(p.input.edit.text(), "stea");
        assert!(p.catalog.pending);
        assert_eq!(p.stage.panel(), full);
        p.insert("m");
        assert!(!p.catalog.pending);
        assert_eq!(p.stage.panel(), full);
        // A typo shows the app at once, and it stays first when files arrive.
        p.catalog.items.push(Item::new("Excel", "excel.exe", "App", ""));
        p.input.edit.select_all();
        p.insert("exel");
        assert_eq!(p.list.hits[0].name, "Excel");
        send.send(Update::Files("exel".into(), Some(vec![Item::new("notes.txt", "notes", "File", "")]), true)).unwrap();
        p.receive();
        assert!(p.catalog.pending);
        assert_eq!(p.list.hits.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Excel", "notes.txt"]);
        assert_eq!(p.list.selected, 0);
        p.input.edit.select_all();
        p.insert("exel");
        send.send(Update::Files("exel".into(), Some(vec![Item::new("exel.txt", "file", "File", "")]), false)).unwrap();
        p.receive();
        assert!(!p.catalog.pending);
        assert_eq!((p.list.hits[0].name.as_str(), p.list.hits[1].name.as_str(), p.list.selected), ("Excel", "exel.txt", 0));
        p.catalog.tx = None;
        p.input.edit.select_all();
        p.insert("settings");
        // The limit sets the visible rows. More matches stay reachable by scrolling.
        assert!(p.list.hits.len() > 2);
        assert_eq!(p.rows(), 2);
        assert_two_rows(&p, bar);
        p.key(VK_UP);
        assert_eq!(p.list.selected, 1);
        p.key(VK_DOWN);
        assert_eq!(p.list.selected, 0);
        p.input.edit.select_all();
        p.insert("bluetooth");
        assert_eq!(p.list.hits[0].target, "ms-settings:bluetooth");
        let (tx, rx) = mpsc::channel();
        p.catalog.rx = Some(rx);
        tx.send(Update::Files("old".into(), Some(vec![Item::new("bluetooth", "old", "File", "")]), false))
            .unwrap();
        p.receive();
        assert_eq!(p.list.hits[0].target, "ms-settings:bluetooth");
        assert!(p.catalog.files.is_empty());
        p.paint().unwrap();
        p.input.edit.select_all();
        p.key(VK_DELETE);
        assert_eq!(p.stage.panel(), bar);
        p.insert("=3*(4+5)");
        assert_eq!(p.list.hits[0].target, "27");
        p.input.edit.select_all();
        p.cfg.search.work = true;
        p.insert("work budget");
        assert_eq!(p.list.hits[0].kind, "Shortcut");
        p.catalog.files = vec![Item::new("Budget", "C:/Sync/Budget", "File", "")];
        p.refresh();
        assert_eq!(p.list.hits[1].kind, "File");
        p.input.edit.select_all();
        p.insert("1 km to m");
        assert_eq!(p.list.hits[0].kind, "Conversion");
        p.input.edit.select_all();
        p.catalog.items = providers::apps().unwrap();
        if std::path::Path::new(&crate::apps::system_program("diskmgmt.msc")).is_file() {
            p.insert("disk management");
            assert_eq!(p.list.hits[0].name,"Disk Management");
            p.input.edit.select_all();
        }
        let query = p.catalog.items.iter().find(|a| a.kind == "App" && a.name.len() > 3).unwrap().name.clone();
        p.insert(&query);
        let path = p.list.hits[0].target.clone();
        p.key(VK_RIGHT);
        assert_eq!(p.list.hits[0].kind, "Action");
        assert!(p.list.hits.iter().any(|i| i.target == "location"));
        p.list.hits = (0..8).map(|i| Item::new("test", &i.to_string(), "Action", "")).collect();
        p.list.visible = 7;
        assert_eq!(p.rows(), 5);
        for _ in 0..7 { p.step(true); }
        assert_eq!((p.list.first, p.list.selected), (3, 7));
        for floating in [true,false] {
            p.cfg.search.floating = floating;
            for first in [0,1,3] {
                p.list.first=first;
                p.paint().unwrap();
                let y = p.visuals.thumb.Offset().unwrap().Y;
                assert!(y>=0. && y+p.visuals.thumb.Size().unwrap().Y<=p.visuals.track.Size().unwrap().Y+0.01);
            }
        }
        p.list.visible = 2;
        p.key(VK_LEFT);
        assert_eq!(p.list.first, 0);
        assert_eq!(p.list.hits[0].target, path);
        p.transition().unwrap();
        let image = crate::apps::load_icon(&path, 40);
        p.art.icons.insert(path, image);
        p.paint().unwrap();
        p.cfg.search.app_icons = false;
        p.paint().unwrap();
        p.input.edit.select_all();
        p.key(VK_DELETE);
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let source = RECT {
            left: 480,
            top: 980,
            right: 930,
            bottom: 1050,
        };
        assert!(!p.cfg.search.floating && !p.cfg.search.whole_dock);
        position(&mut p, source, screen, screen, 1.);
        assert_eq!(p.stage.panel(), source);
        p.cfg.search.whole_dock = true;
        position(&mut p, source, screen, screen, 1.);
        let whole = p.stage.panel();
        assert_eq!((whole.left, whole.right, whole.top, whole.bottom), (735, 1185, 980, 1050));
        p.cfg.search.floating = true;
        p.cfg.search.whole_dock = false;
        position(&mut p, source, screen, screen, 1.);
        let floating = p.stage.panel();
        assert_eq!((floating.left, floating.top, floating.right, floating.bottom), (650, 360, 1270, 420));
        p.catalog.items = providers::settings();
        p.insert("settings");
        assert_eq!(p.stage.panel().top, floating.top);
        assert_two_rows(&p, floating);
        p.key(VK_DOWN);
        assert_eq!(p.list.selected, 1);
        p.key(VK_UP);
        assert_eq!(p.list.selected, 0);
        p.input.edit.select_all();
        p.key(VK_DELETE);
        assert_eq!(p.stage.panel(), floating);
        p.paint().unwrap();
        // A synced library can be visible in Explorer but absent from SystemIndex.
        let sync = std::env::temp_dir().join(format!("nad-sync-test-{}", std::process::id()));
        std::fs::create_dir(&sync).unwrap();
        let library = sync.join("Shared Documents");
        std::fs::create_dir(&library).unwrap();
        let fixture = library.join("NadFixtureBudget.xlsx");
        std::fs::write(&fixture, []).unwrap();
        p.cfg.search.sync_folder = sync.to_string_lossy().into_owned();
        p.cfg.search.work = true;
        p.cfg.search.files = false;
        p.cfg.search.contents = false;
        p.start_workers();
        for q in ["NadFixtureBudget", "work NadFixtureBudget", "onedrive NadFixtureBudget", "sharepoint NadFixtureBudget"] {
            p.input.edit.select_all();
            p.insert(q);
            assert!(p.sync.pending);
            p.sync.tx.as_ref().unwrap().send(q.into()).unwrap();
            let now = std::time::Instant::now();
            while p.sync.pending && now.elapsed().as_secs() < 7 {
                p.receive();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(p.list.hits.iter().any(|item| item.target == fixture.to_string_lossy()), "{q}");
        }
        p.sync.tx = None;
        p.catalog.tx = None;
        p.input.edit.select_all();
        p.key(VK_DELETE);
        std::fs::remove_file(fixture).unwrap();
        std::fs::remove_dir(library).unwrap();
        std::fs::remove_dir(sync).unwrap();
        p.cfg.search.work = false;
        p.cfg.search.sync_folder.clear();
        p.cfg.search.files = true;
        p.cfg.search.contents = true;
        p.cfg.search.apps = false;
        p.cfg.search.limit = 5;
        // The synthetic Steam row above must not satisfy the Windows index test.
        p.catalog.recent.0.clear();
        p.start_workers();
        for query in ["steam", "stea", "steam"] {
            let start = std::time::Instant::now();
            p.input.edit.select_all();
            p.insert(query);
            if p.catalog.pending { p.catalog.tx.as_ref().unwrap().send(query.into()).unwrap(); }
            while p.catalog.pending && start.elapsed().as_secs() < 5 {
                p.receive();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(!p.catalog.pending && !p.catalog.index_failed);
            println!("{} hits, query through paint request {:?}", p.catalog.files.len(), start.elapsed());
            p.input.edit.select_all();
            p.key(VK_DELETE);
            assert_eq!(p.rows(), 0);
        }
        assert!(!unsafe { IsWindowVisible(p.hwnd) }.as_bool());
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    })
}

// Look up previous queries before layout, without a worker round trip. Windows Search
// uses word prefixes, so deleting a suffix preserves existing matches.
// Never mix local and work results or infer a new content match.
#[derive(Default)]
struct FileHistory(std::collections::VecDeque<(String, std::time::Instant, Vec<Item>)>);

impl FileHistory {
    fn lookup(&mut self, query: &str, work: bool, names: bool) -> (Vec<Item>, bool) {
        self.0.retain(|(_, time, _)| time.elapsed().as_secs() < 10);
        if let Some((_, _, hits)) = self.0.iter().rev().find(|(q, _, _)| q == query) {
            return (hits.clone(), true);
        }
        let scoped = addons::work_terms(query, work);
        let term = scoped.unwrap_or(query).trim().to_lowercase();
        if !term.chars().any(char::is_alphanumeric) { return (vec![], false); }
        let mut rows = vec![];
        for (q, _, hits) in self.0.iter().rev() {
            let old = addons::work_terms(q, work);
            if old.is_some() != scoped.is_some() { continue; }
            let prev = old.unwrap_or(q).trim().to_lowercase();
            let broader = prev.starts_with(&term);
            if !(broader || names && term.starts_with(&prev)) { continue; }
            let matches: Vec<_> = hits.iter()
                .filter(|i| broader || i.name.to_lowercase().contains(&term)).cloned().collect();
            if matches.len() > rows.len() { rows = matches; }
        }
        (rows, false)
    }
}

#[test]
fn backspace_reuses_matching_files_without_crossing_scopes() {
    let mut history = FileHistory::default();
    let now = std::time::Instant::now();
    history.0.push_back(("steam".into(), now, vec![Item::new("steam.txt","a","File",""), Item::new("notes","b","File","")]));
    assert_eq!(history.lookup("steam", true, true).0.len(), 2);
    let (rows, exact) = history.lookup("stea", true, true);
    assert_eq!(rows.len(), 2);
    assert!(history.lookup("steam.t", true, false).0.is_empty());
    assert!(!exact);
    assert!(history.lookup("work stea", true, true).0.is_empty());
    assert!(history.lookup("stee", true, true).0.is_empty());
}

#[test]
fn empty_selection_keeps_clipboard_formats() {
    let mut edit = TextEdit::new("hello");
    let mut old = ("text".to_owned(), Some(vec![1, 2, 3]));
    edit.copy_selection(|s| old = (s.into(), None));
    assert_eq!(old, ("text".into(), Some(vec![1, 2, 3])));
    edit.select_all();
    edit.copy_selection(|s| old = (s.into(), None));
    assert_eq!(old, ("hello".into(), None));
}

#[test]
fn wheel_scrolls_the_list_and_keeps_the_highlight_under_the_pointer() {
    let mut list = ResultList {
        visible: 5,
        hits: (0..12).map(|i| Item::new("app", &i.to_string(), "App", "")).collect(),
        ..Default::default()
    };
    // The first notch scrolls, though the highlight is nowhere near the edge.
    list.selected = 1;
    assert!(list.wheel(true, 1, Some(1)));
    assert_eq!((list.first, list.selected), (1, 2));
    assert!(list.wheel(true, 3, Some(1)));
    assert_eq!((list.first, list.selected), (4, 5));
    // Away from the rows, it keeps its row until that row scrolls out of view.
    assert!(list.wheel(false, 1, None));
    assert_eq!((list.first, list.selected), (3, 5));
    assert!(list.wheel(true, 8, None));
    assert_eq!((list.first, list.selected), (7, 7));
    assert!(!list.wheel(true, 1, Some(0)));
    assert_eq!((list.first, list.selected), (7, 7));
    list.hits.truncate(3);
    list.first = 0;
    assert!(!list.wheel(true, 1, Some(0)));
    list.hits.clear();
    assert!(!list.wheel(true, 1, None));
}

#[test]
fn result_selection_stays_visible_and_actions_use_five_rows() {
    let mut list = ResultList {
        visible: 7,
        hits: (0..9).map(|i| Item::new("app", &i.to_string(), "App", "")).collect(),
        ..Default::default()
    };
    assert_eq!(list.capacity(), 7);
    for _ in 0..12 { list.step(true); }
    assert_eq!((list.first, list.selected), (2, 8));
    list.advanced = Some((list.hits[0].clone(), 0));
    list.scroll();
    assert_eq!(list.capacity(), 5);
    assert_eq!((list.first, list.selected), (4, 8));
    for _ in 0..12 { list.step(false); }
    assert_eq!((list.first, list.selected), (0, 0));
    list.hits.clear();
    assert!(!list.step(true));
}

#[test]
#[ignore = "Uses the Windows compositor without showing the panel"]
fn hidden_scroll_keeps_the_field_still() {
    super::providers::com(|| {
        let engine = Engine::new().unwrap();
        let mut p = create(&engine).unwrap();
        p.open = true;
        p.cfg.search.limit = 2;
        let source = RECT { left: 480, top: 980, right: 930, bottom: 1050 };
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let items: Vec<_> = (0..6).map(|i| Item::new(&format!("Test {i}"), &format!("test{i}"), "App", "")).collect();
        for floating in [false, true] {
            for typed in [false, true] {
                p.cfg.search.floating = floating;
                p.input.edit = TextEdit::new("");
                p.list.first = 0;
                p.list.selected = 0;
                p.catalog.items = items.clone();
                // Opens with a full list. The results typed next fill the same height.
                p.list.hits = if typed { items[..2].to_vec() } else { items.clone() };
                position(&mut p, source, screen, screen, 1.);
                let panel = p.stage.panel();
                if typed { p.insert("test"); }
                assert_eq!(p.stage.panel(), panel);
                assert!(p.list.hits.len() > 2);
                assert!(p.list.wheel(true, 1, None));
                p.scroll_animation(0).unwrap();
                let cut = &p.visuals.cut;
                let (field, other) = if floating {
                    (cut.TopInset().unwrap(), cut.BottomInset().unwrap())
                } else {
                    (cut.BottomInset().unwrap(), cut.TopInset().unwrap())
                };
                assert_eq!((field, other), (p.bar_h + p.lift(), 0.));
                assert!(p.visuals.lower.IsVisible().unwrap());
                assert_eq!(p.visuals.lower.Size().unwrap().Y, p.bar_h);
            }
        }
    });
}

#[test]
#[ignore = "Draws with Direct2D"]
fn hidden_text_stays_on_its_pixels() {
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    unsafe {
        let dxgi: IDXGIDevice = crate::gfx::create_d3d_device().unwrap().cast().unwrap();
        let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let ctx = factory.CreateDevice(&dxgi).unwrap().CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap();
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
        let size = D2D_SIZE_U { width: 128, height: 1200 };
        let bitmap = |options| {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.,
                dpiY: 96.,
                bitmapOptions: options,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            ctx.CreateBitmap(size, None, 0, &props).unwrap()
        };
        let target = bitmap(D2D1_BITMAP_OPTIONS_TARGET);
        let copy = bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW);
        ctx.SetTarget(&target);
        let mut moved = vec![];
        for (points, weight, box_top, box_height) in [(14., DWRITE_FONT_WEIGHT_SEMI_BOLD, 5., 22.), (12., DWRITE_FONT_WEIGHT_NORMAL, 25., 18.)] {
            for s in [1., 1.25, 1.5, 1.75, 2.] {
                let format = dw.text_format(w!("Segoe UI Variable Text"), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, points * s, crate::lang::locale()).unwrap();
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).unwrap();
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).unwrap();
                ctx.SetDpi(96. * s, 96. * s);
                // Where the text's top pixel row is in each result row, for every spot Windows may draw at.
                let mut first: Option<Vec<usize>> = None;
                for spot in (0..600).step_by(7) {
                    ctx.BeginDraw();
                    ctx.SetTransform(&Matrix3x2::translation(0., spot as f32 / s));
                    ctx.Clear(Some(&D2D1_COLOR_F::default()));
                    let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1., g: 1., b: 1., a: 1. }, None).unwrap();
                    for row in 0..5 {
                        let top = PAD + ROW * row as f32 + box_top;
                        draw_line(&ctx, &dw, s, "Start", &format, D2D_RECT_F { left: 4., top, right: 60., bottom: top + box_height }, &brush).unwrap();
                    }
                    ctx.EndDraw(None, None).unwrap();
                    copy.CopyFromBitmap(None, &target, None).unwrap();
                    let map = copy.Map(D2D1_MAP_OPTIONS_READ).unwrap();
                    let inked = |y: usize| std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), 512).iter().any(|v| *v > 40);
                    let tops: Vec<_> = (spot..1200).filter(|y| inked(*y) && (*y == 0 || !inked(*y - 1))).map(|y| y - spot).collect();
                    copy.Unmap().unwrap();
                    assert!(tops.len() >= 5);
                    if *first.get_or_insert_with(|| tops.clone()) != tops { moved.push((points, s, spot)); }
                }
            }
        }
        assert!(moved.is_empty(), "text moved: {moved:?}");
    }
}

#[test]
#[ignore = "Uses the Windows compositor without showing the panel"]
fn hidden_typing_keeps_the_list_still() {
    super::providers::com(|| {
        let engine = Engine::new().unwrap();
        let mut p = create(&engine).unwrap();
        p.open = true;
        p.cfg.search.limit = 5;
        p.catalog.items = ["Task Manager", "Task Scheduler"].map(|n| Item::new(n, n, "App", "")).into();
        let files = |from: u32| Some((from..from + 5).map(|i| Item::new(&format!("code{i}.js"), &format!("C:/code{i}.js"), "File", "")).collect());
        for floating in [false, true] {
            p.cfg.search.floating = floating;
            p.input.edit = TextEdit::new("");
            p.list.hits.clear();
            p.catalog.files.clear();
            p.catalog.recent.0.clear();
            let (send, _queries) = mpsc::channel();
            p.catalog.tx = Some(send);
            let (send, receive) = mpsc::channel();
            p.catalog.rx = Some(receive);
            let source = RECT { left: 480, top: 980, right: 930, bottom: 1050 };
            let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
            position(&mut p, source, screen, screen, 1.);
            p.insert("tak");
            send.send(Update::Files("tak".into(), files(0), false)).unwrap();
            p.receive();
            let full = p.stage.panel();
            assert_eq!((p.rows(), p.slots()), (5, 5));
            // The last files fill in until the new ones are here, under the same first row.
            p.insert(" man");
            assert_eq!((p.list.hits[0].name.as_str(), p.rows(), p.stage.panel()), ("Task Manager", 4, full));
            assert!(p.list.hits[1..].iter().all(|i| i.held));
            send.send(Update::Files("tak man".into(), files(10).map(|f: Vec<Item>| f[..1].to_vec()), false)).unwrap();
            p.receive();
            assert_eq!((p.list.hits[0].name.as_str(), p.rows(), p.stage.panel()), ("Task Manager", 2, full));
            assert!(p.list.hits.iter().all(|i| !i.held));
            p.settle_height();
            assert_eq!(p.slots(), 2);
            assert_ne!(p.stage.panel(), full);
            // Nothing fits any more: no row to open by accident, and no shrinking before the answer.
            let before = p.stage.panel();
            p.insert("xyz");
            assert!(p.catalog.pending && p.list.hits.iter().all(|i| i.held));
            p.settle_height();
            assert_eq!(p.stage.panel(), before);
            send.send(Update::Files("tak manxyz".into(), Some(vec![]), false)).unwrap();
            p.receive();
            // The answer is nothing: no tall empty box while waiting to shrink.
            assert_eq!((p.list.hits.len(), p.slots()), (0, 1));
            assert_ne!(p.stage.panel(), before);
            // Another letter: the line stays as it is while that's looked up.
            let said = p.stage.panel();
            p.insert("q");
            assert_eq!((p.rows(), p.stage.panel()), (1, said));
            p.input.edit.select_all();
            p.key(VK_DELETE);
            assert_eq!((p.rows(), p.slots()), (0, 0));
            // Nothing to show yet: no empty panel, until the wait is long enough to say so.
            p.insert("qqzz");
            assert!(p.catalog.pending && p.list.hits.is_empty());
            assert_eq!((p.rows(), p.slots()), (0, 0));
            p.list.waited = true;
            assert_eq!(p.rows(), 1);
            p.input.edit.select_all();
            p.key(VK_DELETE);
        }
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    });
}

#[test]
#[ignore = "Uses the Windows compositor without showing the panel"]
fn hidden_frequent_apps() {
    super::providers::com(|| {
        let engine = Engine::new().unwrap();
        let mut p = create(&engine).unwrap();
        p.open = true;
        p.cfg.search.limit = 2;
        let source = RECT { left: 480, top: 980, right: 930, bottom: 1050 };
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        p.catalog.items = ["Teams", "Terminal", "Text editor"].map(|n| Item::new(n, n, "App", "")).to_vec();
        let mut h = learning::History::default();
        for i in [0, 1, 2, 1] { h.record(&p.catalog.items[i], 2, learning::hour()); }
        p.catalog.usage = Some(std::sync::Arc::new(h));
        for floating in [false, true] {
            p.cfg.search.floating = floating;
            p.list.hits = p.suggestions();
            position(&mut p, source, screen, screen, 1.);
            let initial = p.stage.panel();
            assert_eq!(p.rows(), 2);
            assert_eq!(p.list.hits[0].name, "Terminal");
            let top = screen.top + (screen.bottom - screen.top) / 3;
            let field = if floating { RECT { top, bottom: top + 60, ..source } } else { source };
            assert_two_rows(&p, field);
            p.paint().unwrap();
            assert!(p.visuals.caret.IsVisible().unwrap());
            assert_eq!(p.visuals.caret.Offset().unwrap().Y, if floating { 19. } else { -46. });
            // A full paint would reset the scrollbar visibility.
            let visible = p.visuals.track.IsVisible().unwrap();
            p.visuals.track.SetIsVisible(!visible).unwrap();
            p.blink().unwrap();
            assert!(!p.visuals.caret.IsVisible().unwrap());
            assert_eq!(p.visuals.track.IsVisible().unwrap(), !visible);
            p.visuals.track.SetIsVisible(visible).unwrap();
            p.blink().unwrap();
            assert!(p.visuals.caret.IsVisible().unwrap());
            p.more(0);
            assert!(p.back());
            p.insert("team");
            assert_eq!(p.list.hits[0].name, "Teams");
            p.input.edit.select_all();
            p.paint().unwrap();
            for _ in 0..2 {
                p.blink().unwrap();
                assert!(!p.visuals.caret.IsVisible().unwrap());
            }
            p.key(VK_DELETE);
            assert_eq!(p.stage.panel(), initial);
            assert_eq!(p.list.hits[0].name, "Terminal");
            p.cfg.search.frequent = false;
            p.refresh();
            assert_eq!(p.rows(), 0);
            p.cfg.search.frequent = true;
        }
        p.cfg.search.apps = false;
        assert!(p.suggestions().is_empty());
        p.cfg.search.learning = false;
        p.cfg.search.file_learning = true;
        let root = std::env::current_dir().unwrap();
        let folder = Item::new("Project", root.to_str().unwrap(), "Folder", "");
        let mut h = learning::History::default();
        h.record(&folder, 0, learning::hour());
        p.catalog.usage = Some(std::sync::Arc::new(h));
        p.catalog.frequent_files = vec![folder];
        for floating in [false, true] {
            p.cfg.search.floating = floating;
            p.list.hits = p.suggestions();
            position(&mut p, source, screen, screen, 1.);
            assert_eq!(p.rows(), 1);
            assert_eq!(p.list.hits[0].kind, "Folder");
            p.paint().unwrap();
            let before = p.stage.panel();
            p.stage.rest(&p.glass());
            p.direction = 1.;
            p.transition().unwrap();
            p.open = false;
            p.return_to_dock();
            assert_eq!(p.stage.panel(), before);
            assert_eq!(p.visuals.content.Offset().unwrap().X, 0.);
            assert_eq!(p.visuals.panel.Offset().unwrap().X, p.stage.base().0);
            unsafe { let _ = KillTimer(p.hwnd, HIDE); }
            p.open = true;
        }
        p.cfg.search.files = false;
        assert!(p.suggestions().is_empty());
        assert!(!unsafe { IsWindowVisible(p.hwnd) }.as_bool());
        unsafe { let _ = DestroyWindow(p.hwnd); }
    });
}
