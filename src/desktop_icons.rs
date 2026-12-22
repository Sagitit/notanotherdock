//! Leave room for a side dock without reserving space in maximized windows.
use windows::core::{Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

/// One look at Explorer at a time. A request while one runs (an icon dropped during a routine
/// check) is kept and runs right after it.
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AGAIN: std::sync::Mutex<Option<RECT>> = std::sync::Mutex::new(None);

pub fn make_room(rail: RECT) {
    use std::sync::atomic::Ordering;
    if BUSY.swap(true, Ordering::AcqRel) {
        if let Ok(mut again) = AGAIN.lock() { *again = Some(rail); }
        return;
    }
    // Explorer is out of process. Never wait on it from the dock UI.
    std::thread::spawn(move || unsafe {
        // Free for the next request even if a look at Explorer panics; then take any request
        // that came in as this one finished.
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                BUSY.store(false, Ordering::Release);
                if let Some(next) = AGAIN.lock().ok().and_then(|mut a| a.take()) { make_room(next); }
            }
        }
        let _done = Done;
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
            let mut rail = rail;
            loop {
                if let Err(e) = arrange(rail, true) {
                    crate::health::log(&format!("desktop icons: couldn't make room for the dock: {e}"));
                }
                match AGAIN.lock().ok().and_then(|mut a| a.take()) {
                    Some(next) => rail = next,
                    None => break,
                }
            }
            CoUninitialize();
        }
    });
}

struct Item(*mut Common::ITEMIDLIST);

impl Drop for Item {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

fn layout(rail: RECT, work: RECT, step: POINT, size: i32, positions: &[POINT]) -> Vec<(usize, POINT)> {
    let (dx, dy) = (step.x, step.y);
    if size <= 0 || dx < size || dy < size || rail.left >= rail.right || rail.top >= rail.bottom { return vec![]; }
    // Explorer reports the top left of the grid cell, including its label.
    let overlaps = |p: POINT| p.x < rail.right && p.x + dx > rail.left
        && p.y < rail.bottom && p.y + dy > rail.top;
    let inside = |p: POINT| p.x >= work.left && p.x + size <= work.right
        && p.y >= work.top && p.y + size <= work.bottom;
    let mut occupied = positions.to_vec();
    let mut moves = vec![];
    for (i, &p) in positions.iter().enumerate() {
        if !inside(p) || !overlaps(p) { continue; }
        // Keep the original row if possible, using this monitor's existing grid.
        let cols = (work.right - work.left) / dx;
        let rows = (work.bottom - work.top) / dy;
        let mut best = None;
        for y in -rows..=rows {
            for x in -cols..=cols {
                let q = POINT { x: p.x + x * dx, y: p.y + y * dy };
                // A target needs its whole cell (icon and label) on this screen, or the label
                // would be cut off or spill onto the next display.
                if !inside(q) || overlaps(q) || q.y + dy > work.bottom || q.x + dx > work.right { continue; }
                let score = (y.abs(), x.abs());
                if best.is_some_and(|(s, _)| s <= score) { continue; }
                if occupied.iter().any(|r| (r.x-q.x).abs() < dx-1 && (r.y-q.y).abs() < dy-1) { continue; }
                best = Some((score, q));
            }
        }
        if let Some((_, q)) = best {
            occupied[i] = q;
            moves.push((i, q));
        }
    }
    moves
}

/// The side dock's whole column, top to bottom of the screen: its widgets and status sit above
/// and below the icons, and the dock grows as apps open.
fn column(rail: RECT, work: RECT) -> RECT {
    RECT { top: work.top, bottom: work.bottom, ..rail }
}

fn arrange(rail: RECT, apply: bool) -> Result<()> {
    let started = std::time::Instant::now();
    unsafe {
        let desktop = crate::apps::desktop_view()?;
        let view: IFolderView2 = desktop.cast()?;
        let flags = view.GetCurrentFolderFlags()?;
        if apply && flags & (FWF_AUTOARRANGE.0 | FWF_NOICONS.0) as u32 != 0 { return Ok(()); }
        let mut origin = POINT::default();
        ClientToScreen(desktop.GetWindow()?, &mut origin).ok()?;
        let mut step = POINT::default();
        view.GetSpacing(&mut step)?;
        let mut size = 0;
        view.GetViewModeAndIconSize(&mut FOLDERVIEWMODE::default(), &mut size)?;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromRect(&rail, MONITOR_DEFAULTTONULL), &mut mi).ok()?;
        let mut items = vec![];
        let mut positions = vec![];
        for index in 0..view.ItemCount(SVGIO_ALLVIEW)? {
            let item = Item(view.Item(index)?);
            let p = view.GetItemPosition(item.0)?;
            positions.push(POINT { x: p.x + origin.x, y: p.y + origin.y });
            items.push(item);
        }
        let moves = layout(column(rail, mi.rcWork), mi.rcWork, step, size, &positions);
        #[cfg(test)]
        println!("auto-arrange={} spacing={step:?} count={} overlaps to move={}",
            flags & FWF_AUTOARRANGE.0 as u32 != 0, positions.len(), moves.len());
        if apply && !moves.is_empty() {
            let ids: Vec<_> = moves.iter().map(|(i, _)| items[*i].0.cast_const()).collect();
            let points: Vec<_> = moves.iter().map(|(_, p)| POINT { x: p.x-origin.x, y: p.y-origin.y }).collect();
            view.SelectAndPositionItems(ids.len() as u32, ids.as_ptr(), Some(points.as_ptr()),
                (SVSI_POSITIONITEM.0 | SVSI_NOTAKEFOCUS.0) as u32)?;
            crate::health::log(&format!("desktop icons: moved {} out from behind the dock ({} ms)", ids.len(), started.elapsed().as_millis()));
        }
        Ok(())
    }
}

#[test]
fn desktop_moves_only_overlaps_into_free_cells_on_this_screen() {
    let work = RECT { left: -304, top: 0, right: 0, bottom: 196 };
    let rail = RECT { left: -296, top: 8, right: -239, bottom: 94 };
    let grid = POINT { x: 76, y: 98 };
    let row = |x| POINT { x, y: 0 };
    let positions = [row(-304), row(-228), POINT { x: -304, y: 98 }, row(0)];
    assert_eq!(layout(rail, work, grid, 48, &positions), vec![(0, row(-152))]);
    let right = RECT { left: -68, right: -8, ..rail };
    assert_eq!(layout(right, work, grid, 48, &[row(-76)]), vec![(0, row(-152))]);
    // The icon would fit in the last column, but its label cell would cross the screen's edge.
    // (The rail is the whole column, as in use: a short one would leave the row below free.)
    let wide = column(RECT { left: -296, right: -100, ..rail }, work);
    assert_eq!(layout(wide, work, grid, 48, &[row(-304)]), vec![(0, row(-76))]);
    assert!(layout(wide, RECT { right: -20, ..work }, grid, 48, &[row(-304)]).is_empty());
    let full = RECT { bottom: 98, ..work };
    assert!(layout(rail, full, grid, 48, &[row(-304), row(-228), row(-152), row(-76)]).is_empty());
}

#[test]
fn nothing_may_sit_anywhere_in_the_docks_column() {
    let work = RECT { left: 0, top: 0, right: 760, bottom: 980 };
    let grid = POINT { x: 76, y: 98 };
    // A short dock in the middle of a left edge; icons above and below it are in its column.
    let rail = column(RECT { left: 8, top: 400, right: 74, bottom: 600 }, work);
    assert_eq!((rail.top, rail.bottom, rail.left, rail.right), (0, 980, 8, 74));
    let moves = layout(rail, work, grid, 48, &[POINT { x: 0, y: 0 }, POINT { x: 0, y: 882 }, POINT { x: 76, y: 0 }]);
    // The second column is clear of the glass: left alone, and the first row's icon goes past it.
    assert_eq!(moves, vec![(0, POINT { x: 152, y: 0 }), (1, POINT { x: 76, y: 882 })]);
}

#[test]
#[ignore = "Read-only Explorer grid inspection"]
fn desktop_grid() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        arrange(RECT { left: 8, top: 28, right: 74, bottom: 1052 }, false).unwrap();
    }
}
