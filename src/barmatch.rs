//! While a window is maximized under the top bar, the bar takes on what's along that window's
//! top edge, so the two read as one piece: a solid window gives its own colour, a see-through one
//! its blur and tint, column by column.
//!
//! Only the window's own background counts. What opens on it up there (a browser's address list,
//! a menu, a tab) has hard ends, which a background doesn't: it's left out, and the background is
//! carried on behind it. Otherwise the bar would look like a mirror of what's below it.
//!
//! What's on screen there is read as a strip a few pixels high, on a thread of its own, and only
//! when something may have changed: a window event, and once a second while a window is
//! maximized (tabs, themes and video change without one). The bar itself only changes when what
//! was read does, and Windows does the fading.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, PostMessageW, WS_EX_TRANSPARENT};

/// How many places across the bar get a colour of their own.
pub const CELLS: usize = 64;
/// The rows read, from just below the bar (the very first may be the window's own edge line).
const FROM: i32 = 1;
const ROWS: i32 = 3;

/// The window's colours from left to right.
pub type Colours = Vec<[u8; 3]>;

/// What's under the bar.
#[derive(Debug, PartialEq)]
pub enum Under {
    /// The wallpaper (or only windows that don't come up to the bar).
    Nothing,
    /// A window reaches in under the bar.
    Over,
    /// A window fills the width right up to the bar. `covered`: the stretches (left and right,
    /// on screen) where other windows lie on its top edge.
    Full { window: isize, covered: Vec<(i32, i32)> },
}

/// What's under a bar at `bar`, from the apps' `windows` (the topmost first) on a display whose
/// room for windows is `work`.
pub fn under(windows: &[(isize, RECT)], bar: RECT, work: RECT) -> Under {
    let mut covered = Vec::new();
    for &(window, w) in windows {
        if w.left >= bar.right || w.right <= bar.left {
            continue;
        }
        let fills = w.left <= work.left + 2 && w.right >= work.right - 2 && (w.top - bar.bottom).abs() <= 2 && w.bottom >= bar.bottom + 100;
        if fills {
            return Under::Full { window, covered };
        }
        if w.bottom > bar.top && w.top < bar.bottom - 2 {
            return Under::Over;
        }
        if w.top < bar.bottom + FROM + ROWS && w.bottom > bar.bottom + FROM {
            covered.push((w.left, w.right));
        }
    }
    Under::Nothing
}

/// A reading of the window's background.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub colours: Colours,
    /// Which places have been seen; the others lie behind something and are made up.
    seen: Vec<bool>,
}

/// How much a colour changes within a few pixels where something begins or ends. (Blurred
/// backdrops change by a fraction of it.)
const EDGE: f32 = 9.0;
/// Two stretches this close are the same background.
const SAME: f32 = 12.0;
/// The same place, still looking the same.
const STILL: f32 = 8.0;

type Column = [f32; 3];

fn off(a: Column, b: Column) -> f32 {
    (0..3).map(|c| (a[c] - b[c]).abs()).fold(0.0, f32::max)
}

/// The stretches between hard ends (from, to), without the columns right at those ends.
fn stretches(columns: &[Option<Column>]) -> Vec<(usize, usize)> {
    const REACH: usize = 2;
    let n = columns.len();
    let whole = |x: usize| match (columns[x.saturating_sub(REACH)], columns[(x + REACH).min(n - 1)]) {
        (Some(a), Some(b)) => columns[x].is_some() && off(a, b) < EDGE,
        _ => false,
    };
    let mut all = Vec::new();
    let mut from = None;
    for x in 0..=n {
        match (from, x < n && whole(x)) {
            (None, true) => from = Some(x),
            (Some(start), false) => {
                all.push((start, x));
                from = None;
            }
            _ => {}
        }
    }
    all
}

/// The background of a window whose top edge is a strip of `width` by `rows` pixels (blue, green,
/// red, unused), leaving out the columns in `covered` and whatever lies on it. `before`: the last
/// reading of the same window. `button`: how wide a title bar's button is, which can light up
/// right in the corner. `None`: nothing of it can be seen.
pub fn background(pixels: &[u8], width: usize, rows: usize, covered: &[(i32, i32)], before: Option<&Reading>, button: usize) -> Option<Reading> {
    if width == 0 || rows == 0 || pixels.len() < width * rows * 4 {
        return None;
    }
    let hidden = |x: usize| covered.iter().any(|&(l, r)| (x as i32) >= l && (x as i32) < r);
    let columns: Vec<Option<Column>> = (0..width)
        .map(|x| (!hidden(x)).then(|| std::array::from_fn(|c| (0..rows).map(|y| pixels[(y * width + x) * 4 + 2 - c] as f32).sum::<f32>() / rows as f32)))
        .collect();
    let all = stretches(&columns);
    let wide = width as f32 / CELLS as f32;
    let cell = |x: usize| ((x as f32 / wide) as usize).min(CELLS - 1);
    // A stretch that still looks as it did. Anything else that has come since lies on top.
    let still = |&(from, to): &(usize, usize)| {
        let Some(before) = before else { return false };
        let (mut sum, mut count) = (0.0, 0);
        for x in from..to {
            if let (Some(now), true) = (columns[x], before.seen[cell(x)]) {
                sum += off(now, before.colours[cell(x)].map(f32::from));
                count += 1;
            }
        }
        count > 0 && count * 2 >= to - from && sum / count as f32 <= STILL
    };
    let kept: Vec<bool> = all.iter().map(still).collect();
    let known = all.len() > 1 && all.iter().zip(&kept).filter(|(_, k)| **k).map(|(s, _)| s.1 - s.0).sum::<usize>() >= button / 2;
    let own = if known { kept } else { backgrounds(&columns, &all, button) };

    let mut values: [Vec<u8>; 3] = Default::default();
    let cells: Vec<Option<[u8; 3]>> = (0..CELLS)
        .map(|i| {
            let (from, to) = ((i as f32 * wide) as usize, (((i + 1) as f32 * wide).ceil() as usize).min(width));
            values.iter_mut().for_each(Vec::clear);
            for (&(a, b), _) in all.iter().zip(&own).filter(|(_, own)| **own) {
                for column in columns.iter().take(b.min(to)).skip(a.max(from)).flatten() {
                    (0..3).for_each(|c| values[c].push(column[c].round() as u8));
                }
            }
            (!values[0].is_empty()).then(|| {
                std::array::from_fn(|c| {
                    let middle = values[c].len() / 2;
                    *values[c].select_nth_unstable(middle).1
                })
            })
        })
        .collect();
    let mut seen: Vec<bool> = cells.iter().map(Option::is_some).collect();
    let remembered: Vec<Option<[u8; 3]>> = (0..CELLS).map(|i| cells[i].or_else(|| before.filter(|b| known && b.seen[i]).map(|b| b.colours[i]))).collect();
    (0..CELLS).filter(|&i| remembered[i].is_some()).for_each(|i| seen[i] = true);
    // Behind what was never seen otherwise, from one side to the other.
    let colours = (0..CELLS)
        .map(|i| {
            let left = (0..=i).rev().find_map(|j| Some((j, remembered[j]?)));
            let right = (i..CELLS).find_map(|j| Some((j, remembered[j]?)));
            match (left, right) {
                (Some((a, l)), Some((b, r))) if b > a => {
                    let t = (i - a) as f32 / (b - a) as f32;
                    Some(std::array::from_fn(|c| (l[c] as f32 + (r[c] as f32 - l[c] as f32) * t).round() as u8))
                }
                (Some((_, one)), _) | (_, Some((_, one))) => Some(one),
                _ => None,
            }
        })
        .collect::<Option<Colours>>()?;
    Some(Reading { colours, seen })
}

/// Which stretches are the window's background, going by this strip alone: it comes out at the
/// window's own two ends, and where it looks the same again in between.
fn backgrounds(columns: &[Option<Column>], all: &[(usize, usize)], button: usize) -> Vec<bool> {
    let n = all.len();
    let mut own = vec![false; n];
    if n == 0 {
        return own;
    }
    let long = |i: usize| all[i].1 - all[i].0 > button;
    // (A button lit up in the corner isn't the end. With nothing longer, any will do.)
    let first = (0..n).find(|&i| long(i)).unwrap_or(0);
    let last = (0..n).rev().find(|&i| long(i)).unwrap_or(n - 1);
    // The colour `i` starts (or ends) with.
    let at = |i: usize, end: bool| columns[if end { all[i].1 - 1 } else { all[i].0 }].unwrap_or_default();
    (own[first], own[last]) = (true, true);
    let mut near = first;
    for i in first + 1..n {
        if !own[i] && off(at(near, true), at(i, false)) <= SAME {
            own[i] = true;
        }
        if own[i] {
            near = i;
        }
    }
    near = last;
    for i in (0..last).rev() {
        if !own[i] && off(at(i, true), at(near, false)) <= SAME {
            own[i] = true;
        }
        if own[i] {
            near = i;
        }
    }
    own
}

/// The largest difference between two sets, in any place and channel.
pub fn apart(a: &[[u8; 3]], b: &[[u8; 3]]) -> u8 {
    if a.len() != b.len() {
        return u8::MAX;
    }
    a.iter().zip(b).flat_map(|(a, b)| (0..3).map(move |c| a[c].abs_diff(b[c]))).max().unwrap_or(0)
}

/// Every place the same, to the eye.
pub fn flat(colours: &[[u8; 3]]) -> bool {
    colours.first().is_some_and(|first| colours.iter().all(|c| (0..3).all(|k| c[k].abs_diff(first[k]) <= 2)))
}

fn luminance(c: [u8; 3]) -> f32 {
    let linear = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

/// The letters for these colours: dark ones or not, and how strong (percent) a shade they need
/// on top, which only colours both very light and very dark across one bar do. White wherever it
/// reads well enough, as on the window itself.
pub fn letters(colours: &[[u8; 3]]) -> (bool, u8) {
    let (mut white, mut black) = (f32::MAX, f32::MAX);
    for &c in colours {
        let l = luminance(c);
        white = white.min(1.05 / (l + 0.05));
        black = black.min((l + 0.05) / 0.05);
    }
    let dark = white < 4.5 && black > white;
    let shade = if (if dark { black } else { white }) < 3.0 { 35 } else { 0 };
    (dark, shade)
}

/// Where other windows (menus and lists of their own, tooltips) lie over `window` in the strip
/// below `bar`, whatever kind they are.
fn lying_on(window: isize, bar: RECT) -> Vec<(i32, i32)> {
    let mut found = Vec::new();
    let mut at = HWND(window as *mut _);
    // (Bounded: the order may change meanwhile.)
    for _ in 0..500 {
        let Ok(above) = (unsafe { GetWindow(at, GW_HWNDPREV) }) else { break };
        at = above;
        let mut r = RECT::default();
        let (top, bottom) = (bar.bottom + FROM, bar.bottom + FROM + ROWS);
        // (First what rules out most of them without asking anyone.)
        let there = unsafe { IsWindowVisible(above).as_bool() && GetWindowRect(above, &mut r).is_ok() } && r.top < bottom && r.bottom > top && r.left < bar.right && r.right > bar.left;
        // What clicks go through, and what spans it all, is an overlay that shows what's under it.
        let overlay = unsafe { GetWindowLongPtrW(above, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 != 0;
        if !there || overlay || (r.right - r.left) * 20 >= (bar.right - bar.left) * 19 {
            continue;
        }
        if let Some(r) = crate::apps::visible_bounds(above).filter(|r| r.top < bottom && r.bottom > top) {
            found.push((r.left - 2, r.right + 2));
        }
    }
    found
}

/// Reads the strip just below `bar` (on screen, across its width).
fn grab(bar: RECT) -> Option<Vec<u8>> {
    let (w, h) = (bar.right - bar.left, ROWS);
    if w <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(HWND::default());
        if screen.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let picture = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = picture.ok().and_then(|picture| {
            let before = SelectObject(memory, picture);
            let copied = BitBlt(memory, 0, 0, w, h, screen, bar.left, bar.bottom + FROM, SRCCOPY).is_ok();
            let _ = GdiFlush();
            let pixels = (copied && !bits.is_null()).then(|| std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec());
            SelectObject(memory, before);
            let _ = DeleteObject(picture);
            pixels
        });
        let _ = DeleteDC(memory);
        ReleaseDC(HWND::default(), screen);
        pixels
    }
}

/// One bar's reading: what was asked for last and what came back.
#[derive(Default)]
pub struct Reader {
    busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    back: std::sync::Arc<std::sync::Mutex<Option<(isize, Reading)>>>,
}

impl Reader {
    /// Reads the strip under `bar` off the drawing thread, and posts `message` to `hwnd` once
    /// it's there. Nothing while the last one is still on its way. `before` and `button`: see
    /// [`background`].
    pub fn ask(&self, window: isize, bar: RECT, covered: Vec<(i32, i32)>, before: Option<Reading>, button: usize, hwnd: HWND, message: u32) {
        use std::sync::atomic::Ordering;
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let (busy, back, hwnd) = (self.busy.clone(), self.back.clone(), hwnd.0 as isize);
        let spawned = std::thread::Builder::new().name("bar-match".into()).spawn(move || {
            let covered: Vec<(i32, i32)> = covered.into_iter().chain(lying_on(window, bar)).map(|(l, r)| (l - bar.left, r - bar.left)).collect();
            let read = grab(bar).and_then(|p| background(&p, (bar.right - bar.left) as usize, ROWS as usize, &covered, before.as_ref(), button));
            if let (Some(read), Ok(mut back)) = (read, back.lock()) {
                *back = Some((window, read));
            }
            busy.store(false, Ordering::Release);
            unsafe {
                let _ = PostMessageW(HWND(hwnd as *mut _), message, WPARAM(0), LPARAM(0));
            }
        });
        if spawned.is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }

    pub fn take(&self) -> Option<(isize, Reading)> {
        self.back.lock().ok()?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 30 };
    const WORK: RECT = RECT { left: 0, top: 30, right: 1920, bottom: 1032 };

    fn at(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn a_maximized_window_is_matched() {
        assert_eq!(under(&[(1, WORK)], BAR, WORK), Under::Full { window: 1, covered: vec![] });
        assert_eq!(under(&[(1, at(300, 200, 900, 700))], BAR, WORK), Under::Nothing);
        assert_eq!(under(&[(1, at(1920, 30, 3840, 1080))], BAR, WORK), Under::Nothing, "one on the next display");
        assert_eq!(under(&[(1, at(0, 30, 960, 1032))], BAR, WORK), Under::Nothing, "half the screen");
    }

    #[test]
    fn what_lies_on_top_counts_first() {
        let over = (2, at(300, 10, 900, 700));
        assert_eq!(under(&[over, (1, WORK)], BAR, WORK), Under::Over);
        assert_eq!(under(&[(1, WORK), over], BAR, WORK), Under::Full { window: 1, covered: vec![] }, "behind it, it can't be seen");
        assert_eq!(under(&[(2, at(100, 31, 500, 400)), (1, WORK)], BAR, WORK), Under::Full { window: 1, covered: vec![(100, 500)] });
    }

    fn strip(width: usize, of: impl Fn(usize) -> [u8; 3]) -> Vec<u8> {
        (0..ROWS as usize).flat_map(|_| 0..width).flat_map(|x| { let [r, g, b] = of(x); [b, g, r, 0] }).collect()
    }

    fn read(of: impl Fn(usize) -> [u8; 3], covered: &[(i32, i32)], before: Option<&Reading>) -> Option<Reading> {
        background(&strip(1920, of), 1920, ROWS as usize, covered, before, 56)
    }

    /// A blurred wallpaper: blue on the left, brown on the right.
    fn blurred(x: usize) -> [u8; 3] {
        let t = x as f32 / 1920.0;
        [(20.0 + 80.0 * t) as u8, (41.0 + 32.0 * t) as u8, (56.0 - 16.0 * t) as u8]
    }

    #[test]
    fn a_solid_window_gives_its_colour_and_small_things_dont_count() {
        let read = read(|x| if (500..512).contains(&x) { [255, 255, 255] } else { [27, 31, 38] }, &[], None).unwrap();
        assert_eq!(read.colours.len(), CELLS);
        assert!(read.colours.iter().all(|&c| c == [27, 31, 38]));
        assert!(flat(&read.colours));
    }

    #[test]
    fn what_covers_it_is_left_out() {
        let of = |x| if x < 960 { [200, 0, 0] } else { [10, 20, 30] };
        let some = read(of, &[(0, 1000)], None).unwrap();
        assert!(some.colours.iter().all(|&c| c == [10, 20, 30]), "{some:?}");
        assert_eq!(read(of, &[(0, 1920)], None), None);
    }

    #[test]
    fn a_see_through_window_keeps_its_shades_across() {
        let read = read(blurred, &[], None).unwrap();
        assert!(!flat(&read.colours));
        assert!(read.colours.windows(2).all(|w| w[0][0] <= w[1][0]));
    }

    /// As wide as an address list opens, over the blur.
    fn list(x: usize) -> [u8; 3] {
        if (105..1815).contains(&x) { [23, 23, 23] } else { blurred(x) }
    }

    #[test]
    fn a_list_opening_on_it_changes_nothing() {
        let before = read(blurred, &[], None).unwrap();
        let open = read(list, &[], Some(&before)).unwrap();
        assert!(apart(&before.colours, &open.colours) <= 2, "{open:?}");
        // However long it stays, and once it's gone.
        let later = read(list, &[], Some(&open)).unwrap();
        assert!(apart(&before.colours, &later.colours) <= 2);
        assert!(apart(&before.colours, &read(blurred, &[], Some(&later)).unwrap().colours) <= 2);
    }

    #[test]
    fn a_list_already_open_is_passed_over() {
        let first = read(list, &[], None).unwrap();
        assert!(apart(&first.colours, &read(blurred, &[], None).unwrap().colours) <= 8, "{first:?}");
        // What was made up doesn't hold against what's really there.
        let closed = read(blurred, &[], Some(&first)).unwrap();
        assert!(closed.seen.iter().all(|s| *s));
    }

    #[test]
    fn a_menu_in_the_corner_and_a_lit_button_dont_show() {
        let plain = |_| [32, 32, 32];
        let before = read(plain, &[], None).unwrap();
        let menu = |x| if x < 400 { [60, 60, 64] } else { [32, 32, 32] };
        assert!(flat(&read(menu, &[], Some(&before)).unwrap().colours));
        let close = |x| if x >= 1874 { [196, 43, 28] } else { [32, 32, 32] };
        assert!(flat(&read(close, &[], None).unwrap().colours));
    }

    #[test]
    fn tabs_up_to_the_edge_dont_show() {
        let tabs = |x| if (200..440).contains(&x) || (450..690).contains(&x) { [90, 90, 96] } else { [30, 30, 34] };
        assert!(flat(&read(tabs, &[], None).unwrap().colours));
    }

    #[test]
    fn a_new_look_is_taken_on_whole() {
        let before = read(|_| [32, 32, 32], &[], None).unwrap();
        let light = read(|x| if (800..900).contains(&x) { [0, 90, 200] } else { [243, 243, 243] }, &[], Some(&before)).unwrap();
        assert!(light.colours.iter().all(|&c| c == [243, 243, 243]));
    }

    #[test]
    fn letters_stay_readable() {
        assert_eq!(letters(&[[27, 31, 38]]), (false, 0));
        assert_eq!(letters(&[[245, 245, 245]]), (true, 0));
        assert_eq!(letters(&[[0, 95, 184]]), (false, 0), "white on a blue title bar");
        assert_eq!(letters(&[[255, 255, 255], [0, 0, 0]]).1, 35);
    }
}
