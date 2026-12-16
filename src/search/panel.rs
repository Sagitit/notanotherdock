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
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;

use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

use super::{Item, actions, addons, providers};
use crate::{config::Config, morph, textedit::TextEdit};
use std::sync::mpsc::{self, Receiver, Sender};
const ROW: f32 = 48.;
const PAD: f32 = 3.;
/// Space between the results' glass and the dock in dock placement, so they float above it.
const GAP: f32 = 8.;

const COLLAPSE: usize = 5;
const BLINK: usize = 6;
const READY: u32 = WM_APP + 1;
const HIDE: usize = 1;
const QUERY: usize = 2;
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

type Pixels = (Vec<u8>, u32, u32);
enum Update {
    Icon(String, Option<Pixels>),
    Apps(Vec<Item>),
    Files(String, Option<Vec<Item>>),
    Synced(String, Vec<Item>, bool, bool),
}
struct DockSearch {
    hwnd: HWND,
    gfx: Gfx,
    panel: ContainerVisual,
    track: SpriteVisual,
    thumb: SpriteVisual,
    content: SpriteVisual,
    results: ContainerVisual,
    selection: SpriteVisual,
    brush: CompositionSurfaceBrush,
    surface: CompositionDrawingSurface,
    round: crate::gfx::Rounded,
    cut: InsetClip,
    lower: SpriteVisual,
    lower_brush: CompositionSurfaceBrush,
    outgoing: SpriteVisual,
    spare: CompositionDrawingSurface,
    bar_h: f32,
    custom: Vec<addons::Shortcut>,
    advanced: Option<(Item, usize)>,
    execute: Option<(HWND, Item, String)>,
    wheel: i32,
    mouse: Option<isize>,
    popup: bool,
    direction: f32,
    stage: morph::Stage,
    backdrop: ContainerVisual,
    owner: HWND,
    s: f32,
    width: f32,
    visible: usize,
    first: usize,
    selected: usize,
    edit: TextEdit,
    cfg: Config,
    open: bool,
    caret_visible: bool,
    items: Vec<Item>,
    files: Vec<Item>,
    recent: FileHistory,
    sync_tx: Option<Sender<String>>,
    synced: Vec<Item>,
    synced_query: String,
    sync_pending: bool,
    sync_found: Option<bool>,
    partial: bool,
    hits: Vec<Item>,
    rx: Option<Receiver<Update>>,
    tx: Option<Sender<String>>,
    pending: bool,
    loading: bool,
    index_failed: bool,
    high: Option<u16>,
    icons: std::collections::HashMap<String, Option<Pixels>>,
    requests: Option<ArtworkRequests>,
    icon_px: i32,
}
thread_local! {static WIN:RefCell<Option<DockSearch>>=const{RefCell::new(None)};}
thread_local! {static REPLACED:std::cell::Cell<HWND>=std::cell::Cell::default();}
pub(crate) fn replaced(hwnd: HWND) -> bool {
    REPLACED.get() == hwnd
}
pub(crate) fn theme_changed() {
    with(|p| {
        p.round.retint();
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
        let _ = KillTimer(p.hwnd, COLLAPSE);

        p.restore();
        p.cfg = cfg;
        p.custom = if p.cfg.search.custom { addons::load() } else { vec![] };
        p.mouse = None;
        p.wheel = 0;
        p.advanced = None;
        p.direction = 0.;
        let _ = p.outgoing.SetOpacity(0.);
        let _ = p.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        p.owner = dock;
        if !p.cfg.search.floating {
            REPLACED.set(dock);
        }
        let mut affinity = 0;
        let _ = GetWindowDisplayAffinity(dock, &mut affinity);
        let _ = SetWindowDisplayAffinity(p.hwnd, WINDOW_DISPLAY_AFFINITY(affinity));
        p.open = true;
        p.reset_caret();

        p.edit = TextEdit::new("");
        p.high = None;
        p.items = if p.cfg.search.settings { providers::settings() } else { vec![] };
        p.files.clear();
        p.recent.0.clear();
        p.hits.clear();
        p.selected = 0;
        p.first = 0;
        p.index_failed = false;
        p.pending = false;
        p.s = s;
        p.start_workers();
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromRect(&from, MONITOR_DEFAULTTONEAREST), &mut mi);
        let floating = p.cfg.search.floating;
        position(p, from, mi.rcWork, mi.rcMonitor, s);
        if floating {
            p.stage.grow(p.hwnd, &p.gfx.compositor, &p.glass(), true);
        } else {
            p.stage.rest(&p.glass());
            let _ = p.panel.SetOpacity(0.);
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
fn position(p: &mut DockSearch, from: RECT, screen: RECT, monitor: RECT, s: f32) {
    p.s = s;
    let floating = p.cfg.search.floating;
    let align = if floating { 0. } else { 1. };
    let _ = p.brush.SetVerticalAlignmentRatio(align);
    let _ = p.lower_brush.SetVerticalAlignmentRatio(align);
    let _ = p.selection.SetRelativeOffsetAdjustment(crate::gfx::v3(0., align, 0.));
    if floating {
        let _ = p.lower.StopAnimation(&HSTRING::from("Offset"));
        let _ = p.lower.SetOffset(crate::gfx::v3(0., 0., 0.));
    } else if let Ok(ex) = p
        .gfx
        .compositor
        .CreateExpressionAnimationWithExpression(&HSTRING::from("Vector3(0, p.Size.Y - this.Target.Size.Y, 0)"))
    {
        let _ = ex.SetReferenceParameter(&HSTRING::from("p"), &p.panel);
        let _ = p.lower.StartAnimation(&HSTRING::from("Offset"), &ex);
    }
    p.bar_h = (from.bottom - from.top) as f32 / s;
    let width = if floating { (620. * s).round() as i32 } else { from.right - from.left }.clamp(1, (screen.right - screen.left).max(1));
    p.width = width as f32 / s;
    let centre = if floating || p.cfg.search.whole_dock {
        monitor.left + monitor.right
    } else {
        from.left + from.right
    };
    let left = crate::gfx::fit((centre - width) / 2, screen.left, screen.right - width);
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
    p.visible = (((available - 10) as f32 / (ROW * s) - gap / ROW) as usize).clamp(1, p.cfg.search.limit as usize);
    let extent = ((p.visible as f32 * ROW + 2. * PAD + gap) * s).ceil() as i32 + 8;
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
        size.SetReferenceParameter(&HSTRING::from("p"), &p.panel)?;
        // The field and the gap above it: the results' glass stops short of the dock.
        size.SetScalarParameter(&HSTRING::from("field"), if floating { 0. } else { ((p.bar_h + GAP) * s).round() })?;
        p.backdrop.StartAnimation(&HSTRING::from("Size"), &size)?;
        // The glass and hairline already share the antialiased nine-grid.
        // Fade before its caps overlap on the way down to zero height.
        let fade = c.CreateExpressionAnimationWithExpression(&HSTRING::from(
            "Clamp(b.Size.Y / threshold, 0.0, 1.0)"
        ))?;
        fade.SetReferenceParameter(&HSTRING::from("b"), &p.backdrop)?;
        fade.SetScalarParameter(&HSTRING::from("threshold"), ROW * s)?;
        p.backdrop.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        p.panel.SetClip(&c.CreateInsetClip()?)
    })();
    if let Err(error) = binding {
        #[cfg(test)]
        panic!("search clipping: {error}");
        #[cfg(not(test))]
        crate::health::log(&format!("search clipping: {error}"));
    }
    p.stage
        .place(p.hwnd, if floating { origin } else { bar }, p.cfg.layout.corner_radius * s, bar, room, s);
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

        p.tx = None;
        p.sync_tx = None;
        p.synced.clear();
        p.synced_query.clear();
        p.sync_pending = false;
        p.sync_found = None;
        p.rx = None;
        p.requests = None;

        // File paths and thumbnails belong to the current search session only.
        p.icons.retain(|path, image| image.is_some() && path.starts_with(crate::apps::APPS_FOLDER));
        p.pending = false;
        let _ = KillTimer(p.hwnd, QUERY);
        let _ = p.outgoing.SetOpacity(0.);
        let _ = p.results.SetOpacity(0.);
        let old = p.stage.panel();
        let height = (p.bar_h * p.s).round() as i32;
        if p.rows() == 0 {
            p.join_layers();
        }
        if !crate::motion::reduced() && old.bottom - old.top > height {
            // First retract just the results. The field then traces the same path as on entry.
            let field = if p.cfg.search.floating {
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
            let dur = crate::motion::ms(145, crate::motion::Kind::Popup);
            let _ = KillTimer(p.hwnd, morph::TIMER_SETTLE);
            p.stage.set_panel(field);
            p.stage.slide(&p.gfx.compositor, &p.glass(), old, dur);
            if SetTimer(p.hwnd, COLLAPSE, dur, None) != 0 {
                return;
            }
        }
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
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as *const _, 4);
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const _, 4);
        let gfx = Gfx::new(engine, hwnd).ok()?;
        let c = gfx.compositor.clone();
        let panel = c.CreateContainerVisual().ok()?;
        let backdrop = c.CreateContainerVisual().ok()?;
        panel.Children().ok()?.InsertAtTop(&backdrop).ok()?;
        let (dark, _) = crate::settings::theme();
        if let Ok(host) = c.CreateHostBackdropBrush() {
            let blur = c.CreateSpriteVisual().ok()?;
            let _ = blur.SetBrush(&host);
            let _ = blur.SetRelativeSizeAdjustment(v2(1.0, 1.0));
            backdrop.Children().ok()?.InsertAtTop(&blur).ok()?;
        }
        let tint = crate::gfx::panel_tint(dark);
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
        results.Children().ok()?.InsertAtTop(&sprite).ok()?;
        let track = c.CreateSpriteVisual().ok()?;
        let thumb = c.CreateSpriteVisual().ok()?;
        track.Children().ok()?.InsertAtTop(&thumb).ok()?;
        results.Children().ok()?.InsertAtTop(&track).ok()?;
        panel.Children().ok()?.InsertAtTop(&results).ok()?;
        let lower_brush = c.CreateSurfaceBrushWithSurface(&surface).ok()?;
        let _ = lower_brush.SetStretch(CompositionStretch::None);
        let _ = lower_brush.SetHorizontalAlignmentRatio(0.0);
        let _ = lower_brush.SetVerticalAlignmentRatio(1.0);
        let lower = c.CreateSpriteVisual().ok()?;
        let _ = lower.SetBrush(&lower_brush);
        let _ = lower.SetIsVisible(false);
        if let Ok(ex) = c.CreateExpressionAnimationWithExpression(&HSTRING::from("Vector3(0, p.Size.Y - this.Target.Size.Y, 0)")) {
            let _ = ex.SetReferenceParameter(&HSTRING::from("p"), &panel);
            let _ = lower.StartAnimation(&HSTRING::from("Offset"), &ex);
        }
        // It fades with the rest of the contents.
        if let Ok(ex) = c.CreateExpressionAnimationWithExpression(&HSTRING::from("s.Opacity")) {
            let _ = ex.SetReferenceParameter(&HSTRING::from("s"), &sprite);
            let _ = lower.StartAnimation(&HSTRING::from("Opacity"), &ex);
        }
        panel.Children().ok()?.InsertAtTop(&lower).ok()?;

        gfx.root.Children().ok()?.InsertAtTop(&panel).ok()?;
        let mut stage = crate::morph::Stage::new(&c).ok()?;
        stage.dock_search = true;

        let round = crate::gfx::Rounded::new(&backdrop);
        Some(DockSearch {
            hwnd,
            gfx,
            panel,
            track, thumb,
            content: sprite,
            results,
            selection,
            brush,
            surface,
            round,
            cut,
            lower,
            lower_brush,
            outgoing,
            spare,
            bar_h: 56.,
            custom: vec![],
            advanced: None,
            execute: None,
            wheel: 0,
            mouse: None,
            popup: false,
            direction: 0.,
            stage,
            backdrop,
            owner: HWND::default(),
            s: 1.,
            width: 560.,
            visible: 6,
            first: 0,
            selected: 0,
            edit: TextEdit::new(""),
            cfg: Config::default(),
            open: false,
            caret_visible: true,
            items: vec![],
            files: vec![],
            recent: FileHistory::default(),
            sync_tx: None,
            synced: vec![],
            synced_query: String::new(),
            sync_pending: false,
            sync_found: None,
            partial: false,
            hits: vec![],
            rx: None,
            tx: None,
            pending: false,
            loading: false,
            index_failed: false,
            high: None,
            icons: Default::default(),
            requests: None,
            icon_px: 0,
        })
    }
}

impl DockSearch {
    fn glass(&self) -> morph::Glass<'_> {
        morph::Glass {
            panel: &self.panel,
            content: &self.content,
            brush: &self.brush,
            round: &self.round,
        }
    }
    fn return_to_dock(&mut self) {
        if self.cfg.search.floating {
            self.stage.grow(self.hwnd, &self.gfx.compositor, &self.glass(), false);
        } else {
            unsafe {
                let _ = DwmFlush();
            }
            self.restore();
            self.stage.dock_field(self.hwnd, &self.gfx.compositor, &self.glass(), false);
        }
        let delay = morph::search_ms();
        unsafe {
            SetTimer(self.hwnd, HIDE, delay + 16, None);
        }
    }
    fn join_layers(&self) {
        let _ = self.lower.SetIsVisible(false);
        let _ = self.outgoing.SetOpacity(0.);
        let _ = self.results.SetOpacity(1.);
        let _ = self.selection.SetOpacity(0.);
        let _ = self.cut.SetBottomInset(0.);
        let _ = self.cut.SetTopInset(0.);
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
    fn start_workers(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let cached = self.cfg.search.apps.then(providers::cached).flatten();
        self.loading = self.cfg.search.apps && cached.is_none();
        let refresh = self.cfg.search.apps && cached.as_ref().is_none_or(|(_, fresh)| !fresh);
        if let Some((apps, _)) = cached {
            self.items.extend(apps);
        }
        let h = self.hwnd.0 as isize;
        let notify = move || unsafe {
            let _ = PostMessageW(HWND(h as _), READY, WPARAM(0), LPARAM(0));
        };
        if self.cfg.search.app_icons {
            let size = icon_size(self.s);
            if self.icon_px != size || refresh {
                self.icons.clear();
                self.icon_px = size;
            }
            let (wake, requests) = mpsc::sync_channel(1);
            let latest = std::sync::Arc::new(std::sync::Mutex::new(Vec::<ArtworkJob>::new()));
            self.requests = Some(ArtworkRequests { wake, latest: latest.clone() });
            let replies = tx.clone();
            std::thread::spawn(move || {
                providers::com(|| {
                    let mut failed = std::collections::HashMap::<String,std::time::Instant>::new();
                    let take_latest = || {
                        let mut batch = latest.lock().unwrap();
                        let _ = requests.try_recv();
                        std::mem::take(&mut *batch)
                    };
                    let mut jobs = vec![];
                    let mut retries = vec![];
                    loop {
                        if jobs.is_empty() {
                            let next = if retries.is_empty() {
                                if requests.recv().is_err() { break; }
                                true
                            } else {
                                match requests.recv_timeout(std::time::Duration::from_millis(350)) {
                                    Ok(()) => true,
                                    Err(mpsc::RecvTimeoutError::Timeout) => false,
                                    Err(_) => break,
                                }
                            };
                            if next {
                                retries.clear();
                                jobs = take_latest();
                            } else { jobs = std::mem::take(&mut retries); }
                        }
                        let Some((path,kind)) = jobs.pop() else { continue };
                        let retry = failed.get(&path).map(|time|time.elapsed());
                        if retry.is_some_and(|age|age.as_millis() < 300) {
                            retries.push((path,kind));
                        } else {
                            let pixels = crate::apps::search_icon(&path,kind,size);
                            if pixels.is_none() {
                                failed.retain(|_,at| at.elapsed().as_secs() < 3);
                                if retry.is_none() { retries.push((path.clone(),kind)); }
                                failed.insert(path.clone(),std::time::Instant::now());
                            } else {
                                failed.remove(&path);
                                if replies.send(Update::Icon(path,pixels)).is_err() { break; }
                                notify();
                            }
                        }
                        match requests.try_recv() {
                            Ok(()) => {
                                retries.clear();
                                jobs = take_latest();
                            }
                            Err(mpsc::TryRecvError::Disconnected) => break,
                            Err(_) => {}
                        }
                    }
                })
            });
        }
        if refresh {
            let sender = tx.clone();
            std::thread::spawn(move || {
                providers::com(|| {
                    if sender.send(Update::Apps(providers::reload())).is_ok() {
                        notify()
                    }
                })
            });
        }
        let work = self.cfg.search.work;
        let extra = self.cfg.search.sync_folder.clone();
        let shared = std::sync::Arc::new(std::sync::OnceLock::<Vec<String>>::new());
        let limit = (self.cfg.search.limit * 2).clamp(8, 30);
        let (names, contents) = (self.cfg.search.files, self.cfg.search.contents);
        self.sync_tx = None;
        self.synced.clear();
        self.sync_found = None;
        self.partial = false;
        if work {
            let (sender, requests) = mpsc::channel::<String>();
            self.sync_tx = Some(sender);
            let results = tx.clone();
            let extra = extra.clone();
            let shared = shared.clone();
            std::thread::spawn(move || {
                let mut catalog = None;
                while let Ok(mut q) = requests.recv() {
                    for newer in requests.try_iter() { q = newer; }
                    if q.is_empty() { continue; }
                    let roots = shared.get_or_init(|| providers::sync_roots(&extra));
                    if catalog.is_none() {
                        catalog = providers::synced_names(roots, || loop {
                            match requests.try_recv() {
                                Ok(newer) => q = newer,
                                Err(mpsc::TryRecvError::Empty) => return !q.is_empty(),
                                Err(mpsc::TryRecvError::Disconnected) => return false,
                            }
                        });
                    }
                    let Some((items,partial)) = catalog.as_ref() else { continue };
                    if q.is_empty() { continue; }
                    let terms = addons::work_terms(&q, true).unwrap_or(q.trim());
                    let matches = providers::name_matches(items, terms, limit as usize);
                    if results.send(Update::Synced(q, matches, !roots.is_empty(), *partial)).is_err() { break; }
                    notify();
                }
            });
        }
        if names || contents || work {
            let (sender, requests) = mpsc::channel::<String>();
            self.tx = Some(sender);
            std::thread::spawn(move || {
                providers::com(|| {

                    while let Ok(mut q) = requests.recv() {
                        for newer in requests.try_iter() {
                            q = newer;
                        }
                        if q.is_empty() { continue; }
                        let query = if let Some(terms) = addons::work_terms(&q, work) {
                            super::scoped_sql(terms, true, contents, limit, Some(shared.get_or_init(|| providers::sync_roots(&extra))))
                        } else {
                            super::sql(&q, names, contents, limit)
                        };
                        let hits = query
                            .map_or(Some(vec![]), |sql| providers::files(&sql).ok());
                        if tx.send(Update::Files(q, hits)).is_err() {
                            break;
                        }
                        notify();
                    }
                })
            });
        }
    }
    fn receive(&mut self) {
        let mut changed = false;
        let mut artwork_changed = false;
        while let Some(update) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match update {
                Update::Icon(path, image) => {
                    if self.icons.len() >= 128 {
                        self.icons.retain(|key, _| self.hits.iter().any(|i| &i.target == key));
                    }
                    artwork_changed |= image.is_some() && self.hits.iter().any(|i| i.target == path);
                    self.icons.insert(path, image);
                    continue;
                }
                Update::Apps(apps) => {
                    self.items.retain(|i| !matches!(i.kind, "App" | "Tool"));
                    self.loading = false;
                    self.items.extend(apps);
                }
                Update::Synced(q, rows, found, partial) if q == self.edit.text() => {
                    self.sync_found = Some(found);
                    self.partial = partial;
                    self.sync_pending = false;
                    self.synced = rows;
                }
                Update::Files(q, hits) if self.pending && q == self.edit.text() => {
                    self.pending = false;
                    self.index_failed = hits.is_none();
                    self.files = hits.unwrap_or_default();
                    if !self.index_failed {
                        if self.recent.0.len() >= 12 { self.recent.0.pop_front(); }
                        self.recent.0.push_back((q, std::time::Instant::now(), self.files.clone()));
                    }
                }
                _ => continue,
            }
            changed = true;
        }
        if changed && self.advanced.is_none() && !self.edit.text().is_empty() {
            self.refresh()
        } else if artwork_changed {
            let _ = self.paint();
        }
    }
    fn reset_caret(&mut self) {
        self.caret_visible = true;
        unsafe {
            let interval = GetCaretBlinkTime();
            if interval != u32::MAX && interval > 0 {
                SetTimer(self.hwnd,BLINK,interval,None);
            }
        }
    }
    fn changed(&mut self) {
        self.reset_caret();
        self.first = 0;
        self.selected = 0;
        self.advanced = None;
        self.files.clear();
        let query = self.edit.text();
        self.sync_pending = self.search_synced();
        let scoped = addons::work_terms(&query, self.cfg.search.work);
        let old = addons::work_terms(&self.synced_query, self.cfg.search.work);
        if self.sync_pending && scoped.is_some() == old.is_some() {
            self.synced = providers::name_matches(&self.synced, scoped.unwrap_or(&query), 30);
        } else {
            self.synced.clear();
        }
        self.synced_query = query.clone();
        self.index_failed = false;
        self.pending = self.tx.is_some() && !query.trim().is_empty()
            && (addons::work_terms(&query, self.cfg.search.work).is_some()
                || addons::result(&query, &self.cfg.search, &self.custom).is_none());
        if self.pending {
            let (files, exact) = self.recent.lookup(&query, self.cfg.search.work, self.cfg.search.files);
            self.files = files;
            self.pending = !exact;
        }
        unsafe {
            let _ = KillTimer(self.hwnd, QUERY);
            if !self.sync_pending && let Some(tx) = &self.sync_tx { let _ = tx.send(String::new()); }
            if self.pending || self.sync_pending {
                let delay = if query.trim().chars().count() < 3 { 55 } else { 24 };
                SetTimer(self.hwnd, QUERY, delay, None);
            } else if let Some(tx) = &self.tx {
                let _ = tx.send(String::new());
            }
        }
        self.refresh();
    }
    fn search_synced(&self) -> bool {
        if self.sync_tx.is_none() { return false; }
        let q = self.edit.text();
        addons::work_terms(&q, true).is_some() ||
            (q.trim().chars().count() >= 3 && addons::result(&q, &self.cfg.search, &self.custom).is_none())
    }
    fn capacity(&self) -> usize {
        if self.advanced.is_some() { self.visible.min(5) } else { self.visible }
    }
    fn rows(&self) -> usize {
        if self.edit.text().trim().is_empty() {
            0
        } else {
            self.hits.len().max(1).min(self.capacity())
        }
    }
    fn refresh(&mut self) {
        let selected = self.hits.get(self.selected).filter(|_| self.selected > 0).map(|i| i.target.clone());
        let count = self.items.len();
        self.items.append(&mut self.files);
        let indexed_end = self.items.len();
        self.items.extend(self.synced.iter().cloned());
        let query = self.edit.text();
        let next = if let Some(terms) = addons::work_terms(&query, self.cfg.search.work) {
            let mut rows: Vec<Item> = addons::work_link(&query).into_iter().collect();
            if self.partial && let Some(row) = rows.first_mut() {
                row.name = "Partial local results · Search Microsoft 365 online".into();
            } else if self.sync_found == Some(false) && let Some(row) = rows.first_mut() {
                row.name = "No synced folder found · Search Microsoft 365 online".into();
            }
            rows.extend(super::rank(&self.items[count..], terms, self.cfg.search.limit.saturating_sub(1).max(1) as usize));
            rows
        } else if let Some(addon) = addons::result(&query, &self.cfg.search, &self.custom) {
            vec![addon]
        } else {
            super::rank(&self.items, &query, self.cfg.search.limit as usize)
        };
        // Only navigation changes layers. Typing over a fading list doubles the text.
        let transition = self.direction != 0.;
        self.hits = next;
        self.items.truncate(indexed_end);
        self.files = self.items.split_off(count);
        self.selected = selected.and_then(|t| self.hits.iter().position(|i| i.target == t)).unwrap_or(0);
        self.scroll();
        self.layout(transition);
    }
    fn layout(&mut self, transition: bool) {
        let old = self.stage.panel();
        let empty = self.rows() == 0;
        if empty {
            // Drop both layers before the field moves. A lingering selection can
            // otherwise appear in the gap even after the text has gone.
            let _ = self.outgoing.SetOpacity(0.);
            let _ = self.results.SetOpacity(0.);
            let _ = self.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        } else {
            let _ = self.results.SetOpacity(1.);
        }
        let cross = (empty || transition) && !crate::motion::reduced() && old.bottom - old.top > (self.bar_h * self.s).round() as i32;
        if cross {
            std::mem::swap(&mut self.surface, &mut self.spare);
            let _ = self.brush.SetSurface(&self.surface);
            let _ = self.lower_brush.SetSurface(&self.surface);
            let _ = self.transition();
            if empty { let _ = self.results.SetOpacity(0.); }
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
            self.resize();
            // As in Quick Settings, the results travel up with the top of the
            // glass, while the search field stays attached to the bottom.
            let _ = self.lower.SetSize(v2((panel.right - panel.left) as f32, self.bar_h * self.s));
            let _ = self.lower.SetIsVisible(true);
            let _ = if self.cfg.search.floating {
                self.cut.SetTopInset(self.bar_h * self.s)
            } else {
                self.cut.SetBottomInset(self.bar_h * self.s)
            };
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
        } else if cross {
            self.resize();
        }
        self.direction = 0.;
        let _ = self.paint();
    }
    fn transition(&self) -> Result<()> {
        use crate::gfx::{ms, v3};
        let c = &self.gfx.compositor;
        let b = c.CreateSurfaceBrushWithSurface(&self.spare)?;
        b.SetStretch(CompositionStretch::None)?;
        b.SetVerticalAlignmentRatio(if self.cfg.search.floating { 0. } else { 1. })?;
        self.outgoing.SetBrush(&b)?;
        let clip = c.CreateInsetClip()?;
        if self.cfg.search.floating {
            clip.SetTopInset(self.bar_h * self.s)?
        } else {
            clip.SetBottomInset(self.bar_h * self.s)?
        }
        self.outgoing.SetClip(&clip)?;
        let dx = self.direction * (self.width * 0.05).min(22.) * self.s;
        let duration = ms(crate::motion::ms(if dx == 0. { 140 } else { 235 }, crate::motion::Kind::Popup));
        let ease = c.CreateCubicBezierEasingFunction(v2(0.22, 0.75), v2(0.3, 1.))?;
        for (sprite, from, to) in [(&self.outgoing, 0., -dx), (&self.content, dx, 0.)] {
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
        self.outgoing.StartAnimation(&HSTRING::from("Opacity"), &a)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(0., if dx == 0. { 0.42 } else { 0. })?;
        fade.InsertKeyFrameWithEasingFunction(1., 1., &ease)?;
        fade.SetDuration(duration)?;
        self.results.StartAnimation(&HSTRING::from("Opacity"), &fade)?;
        Ok(())
    }
    fn request_icons(&self) {
        if let Some(requests) = &self.requests {
            requests.replace(self.hits.iter().skip(self.first).take(self.capacity()).rev()
                .filter(|item| matches!(item.kind,"App"|"Tool"|"File"|"Folder") && !self.icons.contains_key(&item.target))
                .map(|item|(item.target.clone(),item.kind)).collect());
        }
    }

    fn scroll(&mut self) {
        self.first = self.first.min(self.selected)
            .min(self.hits.len().saturating_sub(self.capacity()))
            .max((self.selected + 1).saturating_sub(self.capacity()));
        self.request_icons();
    }
    fn resize(&mut self) {
        let r = self.stage.panel();
        let _ = self.surface.Resize(SizeInt32 {
            Width: r.right - r.left,
            Height: r.bottom - r.top,
        });
    }
    fn style_results(&mut self) {
        let styled = (|| -> Result<()> {
            let c = &self.gfx.compositor;
            let size = v2(((self.width - 12.) * self.s).max(1.), (ROW - 2. * PAD) * self.s);
            let rounded = |sprite: &SpriteVisual, radius, color| -> Result<()> {
                let mask = c.CreateMaskBrush()?;
                mask.SetSource(&c.CreateColorBrushWithColor(color)?)?;
                mask.SetMask(&self.gfx.rounded_brush(radius, None)?)?;
                sprite.SetBrush(&mask)
            };
            let outer = self.cfg.layout.corner_radius.min(self.bar_h * 0.5);
            let radius = ((outer - 6.) * self.s).clamp(0., size.Y.min(size.X) * 0.5);
            self.selection.SetSize(size)?;
            let v = if crate::settings::theme().0 { 255 } else { 0 };
            for (visual, alpha) in [(&self.track,31),(&self.thumb,166)] {
                rounded(visual,1.5*self.s,Color { A:alpha,R:v,G:v,B:v })?;
            }
            rounded(&self.selection, radius, Color {
                R: v,
                G: v,
                B: v,
                A: if v == 0 { 17 } else { 26 },
            })?;
            let kids = self.selection.Children()?;
            kids.RemoveAll()?;
            let mark = c.CreateSpriteVisual()?;
            let accent = crate::settings::theme().1;
            rounded(&mark, 1.5 * self.s, Color {
                A: 255,
                R: (accent.r * 255.) as u8,
                G: (accent.g * 255.) as u8,
                B: (accent.b * 255.) as u8,
            })?;
            mark.SetSize(v2(3. * self.s, 20. * self.s))?;
            mark.SetOffset(crate::gfx::v3(4. * self.s, (size.Y - 20. * self.s) / 2., 0.))?;
            kids.InsertAtTop(&mark)?;
            self.selection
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
        let _ = self.round.fit_with_config(
            &self.cfg,
            &self.gfx,
            &self.backdrop,
            self.cfg.layout.corner_radius.min(self.bar_h * 0.5) * self.s,
            self.s.round(),
            edge,
        );
    }

    /// The gap between the results and the field, while there are results (dock placement).
    fn lift(&self) -> f32 {
        if self.cfg.search.floating || self.rows() == 0 { 0. } else { GAP }
    }
    fn result_height(&self) -> f32 {
        if self.rows() == 0 { 0. } else { self.rows() as f32 * ROW + 2. * PAD }
    }
    fn highlight(&self) -> Result<()> {
        let s = self.s;
        let field = self.bar_h;
        let floating = self.cfg.search.floating;
        if self.hits.is_empty() {
            self.selection.SetOpacity(0.)?;
        } else {
            let i = self.selected.saturating_sub(self.first) as f32;
            let y = if floating { field + ROW * i + 2. * PAD } else { -field - self.lift() - ROW * (i + 1.) };
            self.selection.SetOffset(crate::gfx::v3(6. * s, y * s, 0.))?;
            self.selection.SetOpacity(1.)?;
        }
        Ok(())
    }
    fn paint(&self) -> Result<()> {
        self.highlight()?;
        let s = self.s;
        let w = self.width;
        let field = self.bar_h;
        let floating = self.cfg.search.floating;
        // Where the field starts, and where the results end (dock placement: the gap between).
        let results = self.result_height();
        let bar = if floating { 0. } else { results + self.lift() };
        let (dark, accent) = crate::settings::theme();
        let ink = if dark { 1. } else { 0. };
        // Only rows move during a scroll. The track shares the fixed viewport.
        let overflow = self.hits.len().saturating_sub(self.capacity());
        self.track.SetIsVisible(overflow > 0 && self.rows() > 0)?;
        if overflow > 0 {
            let length = (results - 24.).max(1.);
            let thumb = (length * self.capacity() as f32 / self.hits.len() as f32).clamp(12_f32.min(length),length);
            let progress = self.first.min(overflow) as f32 / overflow as f32;
            let at = (length-thumb) * if floating {progress} else {1.-progress};
            self.track.SetSize(v2(3.*s,length*s))?;
            self.track.SetOffset(crate::gfx::v3((w-10.)*s,(if floating {field+12.} else {12.})*s,0.))?;
            self.thumb.SetSize(v2(3.*s,thumb*s))?;
            self.thumb.SetOffset(crate::gfx::v3(0.,at*s,0.))?;
        }
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut off = POINT::default();
            let (ctx, drawing) = crate::gfx::begin_draw(&interop, &mut off)?;
            ctx.SetDpi(96. * s, 96. * s);
            ctx.SetTransform(&Matrix3x2::translation(off.x as f32 / s, off.y as f32 / s));
            ctx.Clear(Some(&D2D1_COLOR_F::default()));
            let result = (|| -> Result<()> {
                let dw = self.gfx.dwrite();
                let brush = |a| ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: ink, g: ink, b: ink, a }, None);
                let color = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { a: 1., ..accent }, None)?;
                let rect = |left, top, right, h| D2D_RECT_F {
                    left,
                    top,
                    right,
                    bottom: top + h,
                };
                let format = |size, font, weight| -> Result<IDWriteTextFormat> {
                    let f = dw.CreateTextFormat(
                        font,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("en-us"),
                    )?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    Ok(f)
                };
                let ui = w!("Segoe UI Variable Text");
                let title = format(14., ui, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
                let small = format(12., ui, DWRITE_FONT_WEIGHT_NORMAL)?;
                let icon = format(18., w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL)?;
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
                    ctx.DrawText(
                        &t.encode_utf16().collect::<Vec<_>>(),
                        f,
                        &r,
                        &brush(a)?,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                    Ok(())
                };
                for (i, item) in self.hits.iter().enumerate().skip(self.first).take(self.capacity()) {
                    let y = if floating {
                        field + PAD + ROW * (i - self.first) as f32
                    } else {
                        results - PAD - ROW * (i - self.first + 1) as f32
                    };
                    if actions::available(item) {
                        text("\u{E76C}", &icon, rect(w - 40., y, w - 10., ROW), 0.57)?;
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
                        .icons
                        .get(&item.target)
                        .and_then(Option::as_ref)
                        .filter(|_| self.cfg.search.app_icons && matches!(item.kind, "App" | "Tool" | "File" | "Folder"));
                    if let Some((pixels, iw, ih)) = image {
                        crate::gfx::draw_icon_image(&ctx, pixels, *iw, *ih, (16., y + 10.), 28.)?;
                    } else {
                        text(glyph, &icon, rect(21., y, 50., ROW), 0.83)?;
                    }
                    text(&item.name, &title, rect(56., y + 5., w - 48., 22.), 0.98)?;
                    let detail = match item.kind {
                        "File" | "Folder" => &item.target,
                        "Power" => "Power command · Confirmation required",
                        "Cancel" => "Go back to results",
                        "Confirm" => "Select to confirm",
                        "Tool" => "Windows tool",
                        "Setting" => "Windows Settings",
                        "Calculator" | "Conversion" => "Enter to copy",
                        "Shortcut" if addons::work_terms(&self.edit.text(), self.cfg.search.work).is_some() => "Online search · Opens in your browser",
                        "Shortcut" => "Open in browser",
                        "Action" if item.target == "uninstall" => "Manage in Installed apps",
                        "Action" => self.advanced.as_ref().map_or("", |(app, _)| app.name.as_str()),
                        _ => "Application",
                    };
                    let coverage;
                    let detail = if self.partial && self.search_synced() && self.advanced.is_none()
                        && self.hits.get(self.first).is_some_and(|row| row.target == item.target) && item.kind != "Shortcut" {
                        coverage = format!("Partial synced search · {detail}");
                        &coverage
                    } else { detail };
                    text(detail, &small, rect(56., y + 25., w - 48., 18.), 0.65)?;
                }
                if self.rows() > 0 {
                    if floating {
                        ctx.FillRectangle(&rect(18., field, w - 18., 1.), &brush(0.1)?);
                    }
                    if self.hits.is_empty() {
                        let status = if self.loading || self.pending || self.sync_pending {
                            "Searching…"
                        } else if self.partial && self.search_synced() {
                            "No match in scanned folders · Synced search incomplete"
                        } else if self.index_failed {
                            "Windows Search is unavailable"
                        } else if !(self.cfg.search.apps || self.cfg.search.settings || self.cfg.search.files || self.cfg.search.contents || self.cfg.search.work) {
                            "Choose a search source in Search settings"
                        } else {
                            "No matches"
                        };
                        text(status, &title, rect(22., if floating { field } else { results - ROW }, w - 18., ROW), 0.7)?;
                    }
                }
                text("\u{E721}", &icon, rect(21., bar, 48., field), 0.85)?;
                text("Esc", &small, rect(w - 43., bar, w - 10., field), 0.6)?;
                let q = self.edit.text();
                let measure = |n| -> Result<f32> {
                    if n == 0 {
                        return Ok(0.);
                    }
                    let l = dw.CreateTextLayout(&self.edit.before(n).encode_utf16().collect::<Vec<_>>(), &input, 100000., field)?;
                    let mut m = DWRITE_TEXT_METRICS::default();
                    l.GetMetrics(&mut m)?;
                    Ok(m.widthIncludingTrailingWhitespace)
                };
                let caret = measure(self.edit.caret())?;
                let x = 56. - (caret - (w - 115.)).max(0.);
                let (a, b) = self.edit.selection();
                if a != b {
                    ctx.FillRectangle(
                        &rect((x + measure(a)?).max(56.), bar + field * 0.5 - 13., (x + measure(b)?).min(w - 52.), 26.),
                        &brush(0.21)?,
                    );
                }
                if q.is_empty() {
                    text("Search", &input, rect(59., bar, w - 52., field), 0.55)?
                } else {
                    ctx.PushAxisAlignedClip(&rect(55., bar, w - 52., field), D2D1_ANTIALIAS_MODE_ALIASED);
                    let run = text(&q, &input, rect(x, bar, w - 52., field), 1.);
                    ctx.PopAxisAlignedClip();
                    run?;
                }
                if self.caret_visible && a==b {
                    ctx.FillRectangle(&rect(x + caret, bar + field * 0.5 - 11., x + caret + 1.5, 22.), &color);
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
            crate::power::Action::Sleep => "Put this PC to sleep?",
            _ => "Lock this PC?",
        });
        self.hits = vec![
            Item::new("Cancel", "cancel", "Cancel", ""),
            Item::new(question, "confirm-power", "Confirm", ""),
        ];
        self.advanced = Some((item,index));
        self.selected = 0;
        self.first = 0;
        self.direction = -1.;
        self.layout(true);
    }
    fn more(&mut self, index: usize) {
        let Some(item) = self.hits.get(index).filter(|i| actions::available(i)).cloned() else {
            return;
        };
        self.hits = actions::list(&item, &self.cfg);
        self.advanced = Some((item, index));
        self.first = 0;
        self.selected = 0;
        self.direction = -1.;
        self.layout(true);
    }
    fn back(&mut self) -> bool {
        let Some((item, index)) = self.advanced.take() else { return false };
        self.direction = 1.;
        self.selected = 0;
        self.refresh();
        self.selected = self
            .hits
            .iter()
            .position(|i| i.target == item.target)
            .unwrap_or(index.min(self.hits.len().saturating_sub(1)));
        self.scroll();
        let _ = self.paint();
        true
    }
    fn scrollbar(&self, lp: LPARAM) -> Option<usize> {
        let (x, y) = self.stage.xy(lp);
        if self.hits.len() <= self.capacity() || x / self.s < self.width - 14. { return None; }
        let top = if self.cfg.search.floating { self.bar_h } else { 0. };
        let y = y / self.s - top;
        if !(0. ..self.result_height()).contains(&y) { return None; }
        let fraction = ((y - 12.) / (self.result_height() - 24.)).clamp(0., 1.);
        let position = if self.cfg.search.floating { fraction } else { 1. - fraction };
        Some((position * (self.hits.len() - self.capacity()) as f32).round() as usize)
    }
    fn row(&self, lp: LPARAM) -> Option<usize> {
        if self.scrollbar(lp).is_some() { return None; }
        let (_, y) = self.stage.xy(lp);
        row_at(
            if self.cfg.search.floating {
                y / self.s - self.bar_h - PAD
            } else {
                self.result_height() - PAD - y / self.s
            },
            self.rows(),
        )
        .map(|i| i + self.first)
        .filter(|i| *i < self.hits.len())
    }
    fn scroll_animation(&self, old: usize) -> Result<()> {
        let c = &self.gfx.compositor;
        let direction = if self.cfg.search.floating { 1. } else { -1. };
        let dy = (self.first as f32 - old as f32) * direction * ROW * self.s;
        let a = c.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0., crate::gfx::v3(0., dy, 0.))?;
        let ease = c.CreateCubicBezierEasingFunction(v2(0.2, 0.75), v2(0.25, 1.))?;
        a.InsertKeyFrameWithEasingFunction(1., crate::gfx::v3(0., 0., 0.), &ease)?;
        a.SetDuration(crate::gfx::ms(crate::motion::ms(125, crate::motion::Kind::Popup)))?;
        self.content.StartAnimation(&HSTRING::from("Offset"), &a)
    }
    fn step(&mut self, up: bool) {
        let prev = self.selected;
        self.selected = if up {
            (self.selected + 1).min(self.hits.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
        if prev != self.selected {
            let first = self.first;
            self.scroll();
            if first == self.first {
                let _ = self.highlight();
            } else {
                if !crate::motion::reduced() {
                    let _ = self.scroll_animation(first);
                }
                let _ = self.paint();
            }
        }
    }
    fn insert(&mut self, text: &str) {
        let (a, b) = self.edit.selection();
        let space = 256usize.saturating_sub(self.edit.text().chars().count() - (b - a));
        if space > 0 {
            self.edit.insert(&text.chars().take(space).collect::<String>());
            self.changed();
        }
    }
    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 };
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
        match key {
            VK_UP | VK_DOWN => return self.step((key == VK_UP) != self.cfg.search.floating),
            VK_LEFT if self.advanced.is_some() => {
                self.back();
                return;
            }
            VK_RIGHT if !shift && !ctrl && self.hits.get(self.selected).is_some_and(actions::available) => return self.more(self.selected),
            VK_LEFT => self.edit.left(shift),
            VK_RIGHT => self.edit.right(shift),
            VK_HOME => self.edit.home(shift),
            VK_END => self.edit.end(shift),
            VK_BACK => {
                self.edit.backspace();
                return self.changed();
            }
            VK_DELETE => {
                self.edit.delete();
                return self.changed();
            }
            VK_A if ctrl => self.edit.select_all(),
            VK_C if ctrl => {
                let _ = crate::textedit::set_clipboard(self.hwnd, &self.edit.selected());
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
    if let Some((dock, item, key)) = with(|p| p.execute.take()).flatten() {
        actions::run(dock, item, &key)
    }
}
fn schedule(item: Item, key: String) {
    with(|p| p.execute = Some((p.owner, item, key)));
    close();
}
fn launch(index: Option<usize>) {
    if let Some((item, key)) = with(|p| {
        if !p.open {
            return None;
        }
        let at = index.unwrap_or(p.selected);
        let row = p.hits.get(at)?;
        if row.kind == "Power" {
            p.confirm_power(row.clone(),at);
            return None;
        }
        if row.kind == "Cancel" {
            p.back();
            return None;
        }
        if let Some((source, _)) = &p.advanced {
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
    unsafe {
        match msg {
            WM_TIMER if wp.0 == COLLAPSE => {
                let _ = KillTimer(hwnd, COLLAPSE);
                with(|p| {
                    if !p.open {
                        p.return_to_dock()
                    }
                });
            }
            WM_TIMER if wp.0 == HIDE => {
                let _ = KillTimer(hwnd, HIDE);
                if with(|p| {
                    if p.open {
                        return false;
                    }
                    p.restore();
                    p.edit = TextEdit::new("");
                    p.advanced = None;
                    p.pending = false;
                    p.items.clear();
                    p.files.clear();
                    p.recent.0.clear();
                    p.hits.clear();
                    true
                }) == Some(true)
                {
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
                    p.caret_visible = !p.caret_visible;
                    let _ = p.paint();
                });
            }
            WM_TIMER if wp.0 == QUERY => {
                let _ = KillTimer(hwnd, QUERY);
                with(|p| {
                    if p.sync_pending && let Some(tx) = &p.sync_tx {
                        let _ = tx.send(p.edit.text());
                    }
                    if p.pending && let Some(tx) = &p.tx {
                        let _ = tx.send(p.edit.text());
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
                        p.high = Some(code);
                        return;
                    }
                    let units = [p.high.take().unwrap_or(0), code];
                    if code >= 32 && code != 127 {
                        p.insert(&String::from_utf16_lossy(&units[usize::from(units[0] == 0)..]));
                    }
                });
            }
            WM_MOUSEWHEEL => {
                with(|p| {
                    let (steps, rest) = crate::widgets::slot::wheel_steps(p.wheel, (wp.0 >> 16) as i16 as i32);
                    p.wheel = rest;
                    for _ in 0..steps.unsigned_abs().min(8) {
                        p.step((steps < 0) != p.cfg.search.floating);
                    }
                });
            }
            WM_MOUSEMOVE => {
                with(|p| {
                    if p.open && !p.popup && p.mouse.replace(lp.0) != Some(lp.0) {
                        if let Some(i) = p.row(lp).filter(|i| *i != p.selected) {
                            p.selected = i;
                            let _ = p.highlight();
                        }
                    }
                });
            }
            WM_RBUTTONUP => {
                if let Some((item, rows)) = with(|p| {
                    let i = p.row(lp)?;
                    let item = p.hits.get(i).filter(|i| actions::available(i) && p.open)?.clone();
                    p.popup = true;
                    p.selected = i;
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
                        p.first = first;
                        p.request_icons();
                        p.selected = p.selected.clamp(first, first + p.capacity() - 1);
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
                    if x / p.s > p.width - 52. && actions::available(&p.hits[i]) {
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

#[test]
#[ignore = "Needs interactive Windows composition"]
fn hidden_panel() {
    super::providers::com(|| {
        let engine = Engine::new().unwrap();
        let mut p = create(&engine).unwrap();
        p.open = true;
        p.cfg.search.limit = 2;
        p.items = providers::settings();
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
            assert_eq!(p.hits[0].kind,"Power");
            p.confirm_power(p.hits[0].clone(),0);
            assert_eq!(p.hits[p.selected].kind,"Cancel");
            assert_eq!(p.hits[1].target,"confirm-power");
            assert!(p.back());
            p.edit.select_all();
        }
        // The recording goes steam -> stea -> steam with an index response
        // arriving after the synchronous app results. Never drop a row here.
        let (send, _queries) = mpsc::channel();
        p.tx = Some(send);
        let (send, receive) = mpsc::channel();
        p.rx = Some(receive);
        p.items.push(Item::new("Steam", "steam.exe", "App", ""));
        p.insert("steam");
        send.send(Update::Files("steam".into(), Some(vec![Item::new("steam.txt", "file", "File", "")]))).unwrap();
        p.receive();
        let full = p.stage.panel();
        assert_eq!(p.rows(), 2);
        p.key(VK_BACK);
        assert_eq!(p.edit.text(), "stea");
        assert!(p.pending);
        assert_eq!(p.stage.panel(), full);
        p.insert("m");
        assert!(!p.pending);
        assert_eq!(p.stage.panel(), full);
        p.tx = None;
        p.edit.select_all();
        p.insert("settings");
        assert_eq!(p.hits.len(), 2);
        assert_eq!(p.stage.panel().top, 490);
        p.key(VK_UP);
        assert_eq!(p.selected, 1);
        p.key(VK_DOWN);
        assert_eq!(p.selected, 0);
        p.edit.select_all();
        p.insert("bluetooth");
        assert_eq!(p.hits[0].target, "ms-settings:bluetooth");
        let (tx, rx) = mpsc::channel();
        p.rx = Some(rx);
        tx.send(Update::Files("old".into(), Some(vec![Item::new("bluetooth", "old", "File", "")])))
            .unwrap();
        p.receive();
        assert_eq!(p.hits[0].target, "ms-settings:bluetooth");
        assert!(p.files.is_empty());
        p.paint().unwrap();
        p.edit.select_all();
        p.key(VK_DELETE);
        assert_eq!(p.stage.panel(), bar);
        p.insert("=3*(4+5)");
        assert_eq!(p.hits[0].target, "27");
        p.edit.select_all();
        p.cfg.search.work = true;
        p.insert("work budget");
        assert_eq!(p.hits[0].kind, "Shortcut");
        p.files = vec![Item::new("Budget", "C:/Sync/Budget", "File", "")];
        p.refresh();
        assert_eq!(p.hits[1].kind, "File");
        p.edit.select_all();
        p.insert("1 km to m");
        assert_eq!(p.hits[0].kind, "Conversion");
        p.edit.select_all();
        p.items = providers::apps().unwrap();
        if std::path::Path::new(&crate::apps::system_program("diskmgmt.msc")).is_file() {
            p.insert("disk management");
            assert_eq!(p.hits[0].name,"Disk Management");
            p.edit.select_all();
        }
        let query = p.items.iter().find(|a| a.kind == "App" && a.name.len() > 3).unwrap().name.clone();
        p.insert(&query);
        let path = p.hits[0].target.clone();
        p.key(VK_RIGHT);
        assert_eq!(p.hits[0].kind, "Action");
        assert!(p.hits.iter().any(|i| i.target == "location"));
        p.hits = (0..8).map(|i| Item::new("test", &i.to_string(), "Action", "")).collect();
        p.visible = 7;
        assert_eq!(p.rows(), 5);
        for _ in 0..7 { p.step(true); }
        assert_eq!((p.first, p.selected), (3, 7));
        for floating in [true,false] {
            p.cfg.search.floating = floating;
            for first in [0,1,3] {
                p.first=first;
                p.paint().unwrap();
                let y = p.thumb.Offset().unwrap().Y;
                assert!(y>=0. && y+p.thumb.Size().unwrap().Y<=p.track.Size().unwrap().Y+0.01);
            }
        }
        p.visible = 2;
        p.key(VK_LEFT);
        assert_eq!(p.first, 0);
        assert_eq!(p.hits[0].target, path);
        p.transition().unwrap();
        let image = crate::apps::load_icon(&path, 40);
        p.icons.insert(path, image);
        p.paint().unwrap();
        p.cfg.search.app_icons = false;
        p.paint().unwrap();
        p.edit.select_all();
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
        p.items = providers::settings();
        p.insert("settings");
        assert_eq!(p.stage.panel().top, floating.top);
        assert_eq!(p.stage.panel().bottom, floating.bottom + 102);
        p.key(VK_DOWN);
        assert_eq!(p.selected, 1);
        p.key(VK_UP);
        assert_eq!(p.selected, 0);
        p.edit.select_all();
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
            p.edit.select_all();
            p.insert(q);
            assert!(p.sync_pending);
            p.sync_tx.as_ref().unwrap().send(q.into()).unwrap();
            let now = std::time::Instant::now();
            while p.sync_pending && now.elapsed().as_secs() < 7 {
                p.receive();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(p.hits.iter().any(|item| item.target == fixture.to_string_lossy()), "{q}");
        }
        p.sync_tx = None;
        p.tx = None;
        p.edit.select_all();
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
        p.recent.0.clear();
        p.start_workers();
        for query in ["steam", "stea", "steam"] {
            let start = std::time::Instant::now();
            p.edit.select_all();
            p.insert(query);
            if p.pending { p.tx.as_ref().unwrap().send(query.into()).unwrap(); }
            while p.pending && start.elapsed().as_secs() < 5 {
                p.receive();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(!p.pending && !p.index_failed);
            println!("{} hits, query through paint request {:?}", p.files.len(), start.elapsed());
            p.edit.select_all();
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
