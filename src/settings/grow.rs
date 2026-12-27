//! With liquid glass, the settings window grows out of the place that opened it (an icon in the
//! bar, a menu, a button in a panel) and goes back into it when it's closed. A picture of the
//! window does the moving, in a window of its own that lets every click through, while the real
//! one is there but not shown: the keyboard is with it from the start.

use super::*;
use crate::gfx::{color, ms, v3};
use std::cell::Cell;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Foundation::TypedEventHandler;

/// Windows has shown a movement to its end: which one (as its timer) and whose. The timers of
/// those only make sure the window can't stay hidden if Windows never says so.
const WM_ENDED: u32 = WM_APP + 1;
/// How much later than the movement should have ended its timer comes: Windows may begin it late.
const GRACE_MS: u32 = 1500;
/// The moving's done.
const TIMER_THERE: usize = 1;
/// The picture has given way to the window, or is gone.
const TIMER_OVER: usize = 2;
/// The picture is on the screen: what's under it can go.
const TIMER_LEAVE: usize = 3;
/// How long the picture takes to give way: what shines through the window differs a little.
const FADE_MS: u32 = 110;

pub(super) struct Grow {
    hwnd: HWND,
    window: HWND,
    gfx: Gfx,
    panel: ContainerVisual,
    /// How far the place is from the middle of the window, and how small it is there.
    away: (f32, f32),
    small: f32,
    opening: bool,
    /// Which one this is: a window's handle can be used again.
    id: isize,
    /// What it's waiting for, so that an end is taken once.
    next: Cell<usize>,
}

/// Whether the end that came (`end`, of the one called `id`) is the one being waited for.
fn expected(end: usize, id: isize, next: usize, this: isize) -> bool {
    end == next && id == this
}

thread_local! {
    static GROW: RefCell<Option<Grow>> = const { RefCell::new(None) };
}

fn middle(r: RECT) -> (f32, f32) {
    ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0)
}

/// How small a window of `size` is when it's the size of `place`.
fn smallest(place: RECT, size: (f32, f32)) -> f32 {
    let side = (place.right - place.left).min(place.bottom - place.top) as f32;
    (side / size.0.min(size.1).max(1.0)).clamp(0.03, 0.25)
}

/// Shows or hides `window` at once, without it losing the keyboard.
fn cloak(window: HWND, on: bool) {
    let on = BOOL(on as i32);
    unsafe {
        let _ = DwmSetWindowAttribute(window, DWMWA_CLOAK, &on as *const _ as *const _, 4);
    }
}

/// Starts `window`, that looks like `picture`, off from `place` or back into it. False if it can't.
pub(super) fn start(engine: &Rc<Engine>, window: HWND, picture: &CompositionDrawingSurface, dark: bool, s: f32, place: RECT, opening: bool) -> bool {
    stop();
    let Ok(g) = make(engine, window, picture, dark, s, place, opening) else { return false };
    let hwnd = g.hwnd;
    if opening {
        cloak(window, true);
        if g.go().is_err() {
            // (Not left waiting out of sight: it's just there.)
            GROW.with(|w| *w.borrow_mut() = Some(g));
            stop();
            return false;
        }
    }
    GROW.with(|w| *w.borrow_mut() = Some(g));
    if !opening {
        unsafe { SetTimer(hwnd, TIMER_LEAVE, 34, None) };
    }
    true
}

/// Ends one that's still on its way.
pub(super) fn stop() {
    if let Some(g) = GROW.with(|w| w.borrow_mut().take()) {
        if g.opening {
            cloak(g.window, false);
        }
        unsafe {
            let _ = DestroyWindow(g.hwnd);
        }
    }
}

fn make(engine: &Rc<Engine>, window: HWND, picture: &CompositionDrawingSurface, dark: bool, s: f32, place: RECT, opening: bool) -> Result<Grow> {
    crate::liquid::gliding(600);
    let mut at = RECT::default();
    let hwnd = unsafe {
        // (What's drawn: the frame round it to pull at can't be seen, and counts as the window's.
        // Off by that, the page is seen twice while the picture gives way.)
        GetClientRect(window, &mut at)?;
        let mut corners = [POINT { x: at.left, y: at.top }, POINT { x: at.right, y: at.bottom }];
        windows::Win32::Graphics::Gdi::MapWindowPoints(window, None, &mut corners);
        at = RECT { left: corners[0].x, top: corners[0].y, right: corners[1].x, bottom: corners[1].y };
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: HINSTANCE(instance.0), lpszClassName: w!("HarborDockGrow"), ..Default::default() });
        // Room for the shadow, and for both places.
        let m = (60.0 * s) as i32;
        let (l, t) = (at.left.min(place.left) - m, at.top.min(place.top) - m);
        let (r, b) = (at.right.max(place.right) + m, at.bottom.max(place.bottom) + m);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            w!("HarborDockGrow"), w!(""), WS_POPUP, l, t, r - l, b - t, None, None, HINSTANCE(instance.0), None,
        )?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        (hwnd, l, t, r)
    };
    let (hwnd, l, t, r) = hwnd;
    let built = (|| -> Result<Grow> {
        let gfx = Gfx::new(engine, hwnd)?;
        let c = gfx.compositor.clone();
        let (w, h) = ((at.right - at.left) as f32, (at.bottom - at.top) as f32);
        let panel = c.CreateContainerVisual()?;
        panel.SetSize(v2(w, h))?;
        panel.SetCenterPoint(v3(w / 2.0, h / 2.0, 0.0))?;
        // (Mirrored, the window counts across from its right edge.)
        let mirrored = crate::gfx::is_mirrored(hwnd);
        panel.SetOffset(v3(if mirrored { r - at.right } else { at.left - l } as f32, (at.top - t) as f32, 0.0))?;
        let shade = c.CreateSpriteVisual()?;
        shade.SetSize(v2(w, h))?;
        let shadow = c.CreateDropShadow()?;
        shadow.SetBlurRadius(38.0 * s)?;
        shadow.SetOffset(v3(0.0, 12.0 * s, 0.0))?;
        shadow.SetColor(color((0, 0, 0, 255)))?;
        shadow.SetOpacity(if dark { 0.5 } else { 0.3 })?;
        shade.SetShadow(&shadow)?;
        panel.Children()?.InsertAtTop(&shade)?;
        let page = c.CreateSpriteVisual()?;
        page.SetSize(v2(w, h))?;
        let brush = c.CreateSurfaceBrushWithSurface(picture)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        page.SetBrush(&brush)?;
        let round = c.CreateRoundedRectangleGeometry()?;
        round.SetSize(v2(w, h))?;
        // (Over the whole screen the window has square corners.)
        let corner = if unsafe { IsZoomed(window).as_bool() } { 0.0 } else { 8.0 * s };
        round.SetCornerRadius(v2(corner, corner))?;
        page.SetClip(&c.CreateGeometricClipWithGeometry(&round)?)?;
        panel.Children()?.InsertAtTop(&page)?;
        if opening {
            panel.SetOpacity(0.0)?;
        }
        gfx.root.Children()?.InsertAtTop(&panel)?;
        let (from, to) = (middle(place), middle(at));
        static LAST: AtomicIsize = AtomicIsize::new(0);
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let next = Cell::new(if opening { TIMER_THERE } else { TIMER_LEAVE });
        Ok(Grow { id, next, hwnd, window, gfx, panel, away: ((from.0 - to.0) * if mirrored { -1.0 } else { 1.0 }, from.1 - to.1), small: smallest(place, (w, h)), opening })
    })();
    unsafe {
        match &built {
            Ok(_) => {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            Err(_) => {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
    built
}

impl Grow {
    fn lasts(&self) -> u32 {
        crate::motion::ms(if self.opening { 380 } else { 270 }, crate::motion::Kind::Popup).max(1)
    }

    /// Starts what `movement` starts, and has `end` told when Windows has shown all of it. By our
    /// own clock it could be over before it was seen: Windows begins once it gets round to it.
    fn until(&self, end: usize, lasts: u32, movement: impl FnOnce() -> Result<()>) -> Result<()> {
        self.next.set(end);
        unsafe { SetTimer(self.hwnd, end, lasts + GRACE_MS, None) };
        let batch = self.gfx.compositor.CreateScopedBatch(CompositionBatchTypes::Animation);
        if let Ok(batch) = &batch {
            let (h, id) = (self.hwnd.0 as isize, self.id);
            // (Sent on as a message: nothing here may be in use when it's taken.)
            batch.Completed(&TypedEventHandler::new(move |_, _| {
                unsafe { PostMessageW(HWND(h as *mut _), WM_ENDED, WPARAM(end), LPARAM(id)) }
            }))?;
        }
        let started = movement();
        match batch {
            Ok(batch) => batch.End()?,
            Err(_) => unsafe {
                SetTimer(self.hwnd, end, lasts + 20, None);
            },
        }
        started
    }

    fn go(&self) -> Result<()> {
        let (end, lasts) = (if self.opening { TIMER_THERE } else { TIMER_OVER }, self.lasts());
        self.until(end, lasts, || self.travel(lasts))
    }

    fn travel(&self, lasts: u32) -> Result<()> {
        let c = &self.gfx.compositor;
        let whole = self.opening;
        // Off gently, and settling; back, it gathers speed on the way.
        let ease = if whole { c.CreateCubicBezierEasingFunction(v2(0.22, 0.75), v2(0.2, 1.0))? } else { c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.7, 0.6))? };
        let line = c.CreateLinearEasingFunction()?;
        let here = self.panel.Offset()?;
        let there = v3(here.X + self.away.0, here.Y + self.away.1, 0.0);
        let (tiny, full) = (v3(self.small, self.small, 1.0), v3(1.0, 1.0, 1.0));
        for (name, from, to) in [("Offset", there, here), ("Scale", tiny, full)] {
            let (from, to) = if whole { (from, to) } else { (to, from) };
            let a = c.CreateVector3KeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, from)?;
            a.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
            a.SetDuration(ms(lasts))?;
            self.panel.StartAnimation(&HSTRING::from(name), &a)?;
        }
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (at, seen) in if whole { [(0.0, 0.0), (0.22, 1.0), (1.0, 1.0)] } else { [(0.0, 1.0), (0.72, 1.0), (1.0, 0.0)] } {
            a.InsertKeyFrameWithEasingFunction(at, seen, &line)?;
        }
        a.SetDuration(ms(lasts))?;
        self.panel.StartAnimation(&HSTRING::from("Opacity"), &a)
    }

    /// The picture gives way to the window. It lies exactly on it by now, and waits a moment
    /// first: the window is shown again by another road, and has to be there before it goes.
    fn fade(&self) -> Result<()> {
        self.until(TIMER_OVER, 20 + FADE_MS, || self.give_way())
    }

    fn give_way(&self) -> Result<()> {
        let c = &self.gfx.compositor;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &c.CreateLinearEasingFunction()?)?;
        a.SetDuration(ms(FADE_MS))?;
        a.SetDelayTime(ms(20))?;
        self.panel.StartAnimation(&HSTRING::from("Opacity"), &a)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg != WM_TIMER && msg != WM_ENDED {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        let end = wp.0;
        let ours = GROW.with(|g| g.borrow().as_ref().is_some_and(|g| {
            g.hwnd == hwnd && expected(end, if msg == WM_ENDED { lp.0 } else { g.id }, g.next.get(), g.id)
        }));
        if !ours {
            return LRESULT(0);
        }
        let _ = KillTimer(hwnd, end);
        if end == TIMER_OVER {
            stop();
            return LRESULT(0);
        }
        GROW.with(|g| {
            let g = g.borrow();
            let Some(g) = g.as_ref() else { return };
            cloak(g.window, !g.opening);
            // (Failing, it's over at once rather than left lying there.)
            let gone = if g.opening {
                // (The dock lists only what can be seen.)
                crate::refresh_soon();
                g.fade()
            } else {
                g.go()
            };
            if gone.is_err() {
                g.next.set(TIMER_OVER);
                SetTimer(hwnd, TIMER_OVER, 1, None);
            }
        });
        LRESULT(0)
    }
}

#[test]
fn it_starts_as_small_as_the_place_it_comes_from() {
    let icon = |side| RECT { left: 100, top: 10, right: 100 + side, bottom: 10 + side };
    assert_eq!(smallest(icon(40), (1300.0, 800.0)), 0.05);
    // Never too small to see, or so large that it seems to appear there.
    assert_eq!(smallest(icon(1), (1300.0, 800.0)), 0.03);
    assert_eq!(smallest(icon(900), (1300.0, 800.0)), 0.25);
}

#[test]
fn an_end_is_taken_once_and_only_by_the_one_it_belongs_to() {
    assert!(expected(TIMER_THERE, 7, TIMER_THERE, 7));
    // Told twice (by Windows and by the timer), or after the next one began.
    assert!(!expected(TIMER_THERE, 7, TIMER_OVER, 7));
    // From one that was stopped, whose window's handle is used again.
    assert!(!expected(TIMER_OVER, 6, TIMER_OVER, 7));
}
