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

const COLLAPSE: usize = 5;
const READY: u32 = WM_APP + 1;
const HIDE: usize = 1;
const QUERY: usize = 2;
type Pixels = (Vec<u8>, u32, u32);
enum Update {
    Icon(String, Option<Pixels>),
    Apps(Vec<Item>),
    Files(String, Option<Vec<Item>>),
}
struct DockSearch {
    hwnd: HWND,
    gfx: Gfx,
    panel: ContainerVisual,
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
    held_rows: usize,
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
    items: Vec<Item>,
    files: Vec<Item>,
    hits: Vec<Item>,
    rx: Option<Receiver<Update>>,
    tx: Option<Sender<String>>,
    pending: bool,
    loading: bool,
    index_failed: bool,
    high: Option<u16>,
    icons: std::collections::HashMap<String, Option<Pixels>>,
    requests: Option<Sender<String>>,
    queued: std::collections::HashSet<String>,
}
thread_local! {static WIN:RefCell<Option<DockSearch>>=const{RefCell::new(None)};}
thread_local! {static REPLACED:std::cell::Cell<HWND>=std::cell::Cell::default();}
pub(crate) fn replaced(hwnd: HWND) -> bool {
    REPLACED.get() == hwnd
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
        p.custom = if p.cfg.search_custom { addons::load() } else { vec![] };
        p.mouse = None;
        p.wheel = 0;
        p.held_rows = 0;
        p.advanced = None;
        p.direction = 0.;
        let _ = p.outgoing.SetOpacity(0.);
        let _ = p.content.SetOffset(crate::gfx::v3(0., 0., 0.));
        p.owner = dock;
        if !p.cfg.search_floating {
            REPLACED.set(dock);
        }
        let mut affinity = 0;
        let _ = GetWindowDisplayAffinity(dock, &mut affinity);
        let _ = SetWindowDisplayAffinity(p.hwnd, WINDOW_DISPLAY_AFFINITY(affinity));
        p.open = true;

        p.edit = TextEdit::new("");
        p.high = None;
        p.items = if p.cfg.search_settings { providers::settings() } else { vec![] };
        p.files.clear();
        p.hits.clear();
        p.selected = 0;
        p.first = 0;
        p.index_failed = false;
        p.pending = false;
        p.start_workers();
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(MonitorFromRect(&from, MONITOR_DEFAULTTONEAREST), &mut mi);
        let floating = p.cfg.search_floating;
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
        if with(|p| p.open && !p.cfg.search_floating) == Some(true) {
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
    let floating = p.cfg.search_floating;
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
    let centre = if floating || p.cfg.search_whole_dock {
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
    p.visible = (((available - 10) as f32 / (ROW * s)) as usize).clamp(1, p.cfg.search_limit as usize);
    let extent = ((p.visible as f32 * ROW + 2. * PAD) * s).ceil() as i32 + 8;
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
        size.SetScalarParameter(&HSTRING::from("field"), if floating { 0. } else { (p.bar_h * s).round() })?;
        p.backdrop.StartAnimation(&HSTRING::from("Size"), &size)?;
        let shape = c.CreateRoundedRectangleGeometry()?;
        let follow = c.CreateExpressionAnimationWithExpression(&HSTRING::from("p.Size"))?;
        follow.SetReferenceParameter(&HSTRING::from("p"), &p.panel)?;
        shape.StartAnimation(&HSTRING::from("Size"), &follow)?;
        let radius = (p.cfg.corner_radius.min(p.bar_h / 2.)) * s;
        shape.SetCornerRadius(v2(radius, radius))?;
        p.panel.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)
    })();
    if let Err(error) = binding {
        #[cfg(test)]
        panic!("search clipping: {error}");
        #[cfg(not(test))]
        crate::health::log(&format!("search clipping: {error}"));
    }
    p.stage
        .place(p.hwnd, if floating { origin } else { bar }, p.cfg.corner_radius * s, bar, room, s);
    p.join_layers();
    p.resize();
    let _ = p.paint();
}
fn close() {
    with(|p| unsafe {
        if !p.open {
            return;
        }
        p.open = false;

        p.tx = None;
        p.rx = None;
        p.requests = None;
        p.queued.clear();
        let _ = KillTimer(p.hwnd, QUERY);
        let old = p.stage.panel();
        let height = (p.bar_h * p.s).round() as i32;
        if !crate::motion::reduced() && old.bottom - old.top > height {
            // First retract just the results. The field then traces the same path as on entry.
            let field = if p.cfg.search_floating {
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
        results.SetRelativeSizeAdjustment(v2(1., 1.)).ok()?;
        let selection = c.CreateSpriteVisual().ok()?;
        selection.SetRelativeOffsetAdjustment(crate::gfx::v3(0., 1., 0.)).ok()?;
        selection.SetOpacity(0.).ok()?;
        results.Children().ok()?.InsertAtTop(&selection).ok()?;
        results.Children().ok()?.InsertAtTop(&sprite).ok()?;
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
            held_rows: 0,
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
            items: vec![],
            files: vec![],
            hits: vec![],
            rx: None,
            tx: None,
            pending: false,
            loading: false,
            index_failed: false,
            high: None,
            icons: Default::default(),
            requests: None,
            queued: Default::default(),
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
        if self.cfg.search_floating {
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
        let cached = self.cfg.search_apps.then(providers::cached).flatten();
        self.loading = self.cfg.search_apps && cached.is_none();
        let refresh = self.cfg.search_apps && cached.as_ref().is_none_or(|(_, fresh)| !fresh);
        if let Some((apps, _)) = cached {
            self.items.extend(apps);
        }
        let h = self.hwnd.0 as isize;
        let notify = move || unsafe {
            let _ = PostMessageW(HWND(h as _), READY, WPARAM(0), LPARAM(0));
        };
        if self.cfg.search_apps && self.cfg.search_app_icons {
            let (ask, requests) = mpsc::channel::<String>();
            self.requests = Some(ask);
            let replies = tx.clone();
            std::thread::spawn(move || {
                providers::com(|| {
                    while let Ok(path) = requests.recv() {
                        let pixels = crate::apps::load_icon_now(&path, 40);
                        if replies.send(Update::Icon(path, pixels)).is_err() {
                            break;
                        }
                        notify();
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
        let (names, contents) = (self.cfg.search_files, self.cfg.search_contents);
        if names || contents {
            let (sender, requests) = mpsc::channel::<String>();
            self.tx = Some(sender);
            std::thread::spawn(move || {
                providers::com(|| {
                    while let Ok(mut q) = requests.recv() {
                        for newer in requests.try_iter() {
                            q = newer;
                        }
                        let hits = super::sql(&q, names, contents).map_or(Some(vec![]), |sql| providers::files(&sql).ok());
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
        while let Some(update) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match update {
                Update::Icon(path, image) => {
                    self.queued.remove(&path);
                    if self.icons.len() >= 128 {
                        self.icons.clear();
                    }
                    self.icons.insert(path, image);
                    let _ = self.paint();
                    continue;
                }
                Update::Apps(apps) => {
                    self.items.retain(|i| i.kind != "App");
                    self.loading = false;
                    self.items.extend(apps);
                }
                Update::Files(q, hits) if q == self.edit.text() => {
                    self.pending = false;
                    self.index_failed = hits.is_none();
                    self.files = hits.unwrap_or_default();
                }
                _ => continue,
            }
            changed = true;
        }
        if changed && self.advanced.is_none() && !self.edit.text().is_empty() {
            self.refresh()
        }
    }
    fn changed(&mut self) {
        self.held_rows = self.hits.len().max(self.held_rows).min(self.visible);
        self.first = 0;
        self.selected = 0;
        self.advanced = None;
        self.files.clear();
        self.index_failed = false;
        self.pending =
            self.tx.is_some() && !self.edit.text().trim().is_empty() && addons::result(&self.edit.text(), &self.cfg, &self.custom).is_none();
        unsafe {
            let _ = KillTimer(self.hwnd, QUERY);
            if self.pending {
                SetTimer(self.hwnd, QUERY, 55, None);
            }
        }
        self.refresh();
    }
    fn rows(&self) -> usize {
        if self.edit.text().trim().is_empty() {
            0
        } else {
            self.hits.len().max(1).max(self.held_rows).min(self.visible)
        }
    }
    fn refresh(&mut self) {
        let selected = self.hits.get(self.selected).filter(|_| self.selected > 0).map(|i| i.target.clone());
        let count = self.items.len();
        self.items.append(&mut self.files);
        let next = if let Some(addon) = addons::result(&self.edit.text(), &self.cfg, &self.custom) {
            vec![addon]
        } else {
            super::rank(&self.items, &self.edit.text(), self.cfg.search_limit as usize)
        };
        let transition = !self
            .hits
            .iter()
            .map(|i| (&i.target, &i.name))
            .eq(next.iter().map(|i| (&i.target, &i.name)));
        self.hits = next;
        self.files = self.items.split_off(count);
        if let Some(tx) = &self.requests {
            for item in self.hits.iter().filter(|i| i.kind == "App") {
                if !self.icons.contains_key(&item.target) && self.queued.insert(item.target.clone()) {
                    let _ = tx.send(item.target.clone());
                }
            }
        }
        self.selected = selected.and_then(|t| self.hits.iter().position(|i| i.target == t)).unwrap_or(0);
        self.scroll();
        self.layout(transition);
    }
    fn layout(&mut self, transition: bool) {
        if !self.pending || self.advanced.is_some() {
            self.held_rows = 0;
        }
        let old = self.stage.panel();
        let cross = transition && !crate::motion::reduced() && old.bottom - old.top > (self.bar_h * self.s).round() as i32;
        if cross {
            std::mem::swap(&mut self.surface, &mut self.spare);
            let _ = self.brush.SetSurface(&self.surface);
            let _ = self.lower_brush.SetSurface(&self.surface);
            let _ = self.transition();
        }
        let height = (self.s * (self.bar_h + self.result_height())).round() as i32;
        if height != old.bottom - old.top {
            let panel = if self.cfg.search_floating {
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
            let _ = if self.cfg.search_floating {
                self.cut.SetTopInset(self.bar_h * self.s)
            } else {
                self.cut.SetBottomInset(self.bar_h * self.s)
            };
            let dur = crate::motion::ms(220, crate::motion::Kind::Popup);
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
        b.SetVerticalAlignmentRatio(if self.cfg.search_floating { 0. } else { 1. })?;
        self.outgoing.SetBrush(&b)?;
        let clip = c.CreateInsetClip()?;
        if self.cfg.search_floating {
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
    fn scroll(&mut self) {
        self.first = self.first.min(self.selected).max((self.selected + 1).saturating_sub(self.visible));
    }
    fn resize(&mut self) {
        let r = self.stage.panel();
        let _ = self.surface.Resize(SizeInt32 {
            Width: r.right - r.left,
            Height: r.bottom - r.top,
        });
        let _ = (|| -> Result<()> {
            let c = &self.gfx.compositor;
            let size = v2(((self.width - 12.) * self.s).max(1.), (ROW - 2. * PAD) * self.s);
            let shape = c.CreateRoundedRectangleGeometry()?;
            shape.SetSize(size)?;
            shape.SetCornerRadius(v2(10. * self.s, 10. * self.s))?;
            self.selection.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
            self.selection.SetSize(size)?;
            let v = if crate::settings::theme().0 { 255 } else { 0 };
            self.selection.SetBrush(&c.CreateColorBrushWithColor(Color {
                R: v,
                G: v,
                B: v,
                A: if v == 0 { 17 } else { 26 },
            })?)?;
            let kids = self.selection.Children()?;
            kids.RemoveAll()?;
            let mark = c.CreateSpriteVisual()?;
            let accent = crate::settings::theme().1;
            mark.SetBrush(&c.CreateColorBrushWithColor(Color {
                A: 255,
                R: (accent.r * 255.) as u8,
                G: (accent.g * 255.) as u8,
                B: (accent.b * 255.) as u8,
            })?)?;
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
        let edge = Color {
            A: 40,
            R: 255,
            G: 255,
            B: 255,
        };
        let _ = self.round.fit(
            &self.gfx,
            &self.backdrop,
            self.cfg.corner_radius.min(self.bar_h * 0.5) * self.s,
            self.s.round(),
            edge,
        );
    }

    fn result_height(&self) -> f32 {
        if self.rows() == 0 { 0. } else { self.rows() as f32 * ROW + 2. * PAD }
    }
    fn highlight(&self) -> Result<()> {
        let s = self.s;
        let field = self.bar_h;
        let floating = self.cfg.search_floating;
        if self.hits.is_empty() {
            self.selection.SetOpacity(0.)?;
        } else {
            let i = self.selected.saturating_sub(self.first) as f32;
            let y = if floating { field + ROW * i + 2. * PAD } else { -field - ROW * (i + 1.) };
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
        let floating = self.cfg.search_floating;
        let bar = if floating { 0. } else { self.result_height() };
        let (dark, accent) = crate::settings::theme();
        let ink = if dark { 1. } else { 0. };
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
                for (i, item) in self.hits.iter().enumerate().skip(self.first).take(self.visible) {
                    let y = if floating {
                        field + PAD + ROW * (i - self.first) as f32
                    } else {
                        bar - PAD - ROW * (i - self.first + 1) as f32
                    };
                    if actions::available(item) {
                        text("\u{E76C}", &icon, rect(w - 40., y, w - 10., ROW), 0.57)?;
                    }
                    let glyph = match item.kind {
                        "Calculator" | "Conversion" => "\u{E8EF}",
                        "Shortcut" => "\u{E774}",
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
                        .filter(|_| self.cfg.search_app_icons && item.kind == "App");
                    if let Some((pixels, iw, ih)) = image {
                        crate::gfx::draw_icon_image(&ctx, pixels, *iw, *ih, (16., y + 10.), 28.)?;
                    } else {
                        text(glyph, &icon, rect(21., y, 50., ROW), 0.83)?;
                    }
                    text(&item.name, &title, rect(56., y + 5., w - 48., 22.), 0.98)?;
                    let detail = match item.kind {
                        "File" | "Folder" => &item.target,
                        "Setting" => "Windows Settings",
                        "Calculator" | "Conversion" => "Enter to copy",
                        "Shortcut" => "Open in browser",
                        "Action" if item.target == "uninstall" => "Manage in Installed apps",
                        "Action" => self.advanced.as_ref().map_or("", |(app, _)| app.name.as_str()),
                        _ => "Application",
                    };
                    text(detail, &small, rect(56., y + 25., w - 48., 18.), 0.65)?;
                }
                if self.rows() > 0 {
                    if floating {
                        ctx.FillRectangle(&rect(18., field, w - 18., 1.), &brush(0.1)?);
                    }
                    if self.hits.is_empty() {
                        let status = if self.loading || self.pending {
                            "Searching…"
                        } else if self.index_failed {
                            "Windows Search is unavailable"
                        } else if !(self.cfg.search_apps || self.cfg.search_settings || self.cfg.search_files || self.cfg.search_contents) {
                            "Choose a search source in Search settings"
                        } else {
                            "No matches"
                        };
                        if !self.pending || self.held_rows == 0 {
                            text(status, &title, rect(22., if floating { field } else { bar - ROW }, w - 18., ROW), 0.7)?;
                        }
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
                ctx.FillRectangle(&rect(x + caret, bar + field * 0.5 - 11., x + caret + 1.5, 22.), &color);
                Ok(())
            })();
            drawing.end()?;
            result
        }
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
    fn row(&self, lp: LPARAM) -> Option<usize> {
        let (_, y) = self.stage.xy(lp);
        row_at(
            if self.cfg.search_floating {
                y / self.s - self.bar_h - PAD
            } else {
                self.result_height() - PAD - y / self.s
            },
            self.rows(),
        )
        .map(|i| i + self.first)
        .filter(|i| *i < self.hits.len())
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
            let _ = if first == self.first { self.highlight() } else { self.paint() };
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
            VK_UP | VK_DOWN => return self.step((key == VK_UP) != self.cfg.search_floating),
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
        let row = p.hits.get(index.unwrap_or(p.selected))?;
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
                    p.items.clear();
                    p.files.clear();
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
                with(|p| p.stage.settle(hwnd));
            }
            WM_TIMER if wp.0 == QUERY => {
                let _ = KillTimer(hwnd, QUERY);
                with(|p| {
                    if let Some(tx) = &p.tx {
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
                VK_RETURN => launch(None),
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
                        p.step((steps < 0) != p.cfg.search_floating);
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
                    let (x, y) = p.stage.xy(lp);
                    if x / p.s > p.width - 52.
                        && (if p.cfg.search_floating {
                            y / p.s < p.bar_h
                        } else {
                            y / p.s >= p.result_height()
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
        p.cfg.search_limit = 2;
        p.items = providers::settings();
        let bar = RECT {
            left: 200,
            right: 760,
            top: 600,
            bottom: 656,
        };
        p.stage.place(p.hwnd, bar, 14., bar, RECT { top: 100, ..bar }, 1.);
        p.resize();
        p.paint().unwrap();
        p.insert("settings");
        assert_eq!(p.hits.len(), 2);
        assert_eq!(p.stage.panel().top, 498);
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
        p.insert("1 km to m");
        assert_eq!(p.hits[0].kind, "Conversion");
        p.edit.select_all();
        p.items = providers::apps().unwrap();
        let query = p.items.iter().find(|a| a.name.len() > 3).unwrap().name.clone();
        p.insert(&query);
        let path = p.hits[0].target.clone();
        p.key(VK_RIGHT);
        assert_eq!(p.hits[0].kind, "Action");
        assert!(p.hits.iter().any(|i| i.target == "location"));
        p.key(VK_LEFT);
        assert_eq!(p.hits[0].target, path);
        p.transition().unwrap();
        let image = crate::apps::load_icon(&path, 40);
        p.icons.insert(path, image);
        p.paint().unwrap();
        p.cfg.search_app_icons = false;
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
        assert!(!p.cfg.search_floating && !p.cfg.search_whole_dock);
        position(&mut p, source, screen, screen, 1.);
        assert_eq!(p.stage.panel(), source);
        p.cfg.search_whole_dock = true;
        position(&mut p, source, screen, screen, 1.);
        let whole = p.stage.panel();
        assert_eq!((whole.left, whole.right, whole.top, whole.bottom), (735, 1185, 980, 1050));
        p.cfg.search_floating = true;
        p.cfg.search_whole_dock = false;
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
        assert!(!unsafe { IsWindowVisible(p.hwnd) }.as_bool());
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    })
}
