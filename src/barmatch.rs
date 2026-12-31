//! While a window is maximized under the top bar, the bar takes on what's along that window's
//! top edge, so the two read as one piece: a solid window gives its own colour, a see-through one
//! its blur and tint, column by column.
//!
//! What's on screen there is read as a strip a few pixels high, on a thread of its own, and only
//! when something may have changed: a window event, and once a second while a window is
//! maximized (tabs, themes and video change without one). The bar itself only changes when what
//! was read does, and Windows does the fading.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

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

/// The colour in each of [`CELLS`] places across a strip of `width` by `rows` pixels (blue,
/// green, red, unused), leaving out the columns in `covered`. Each is the middle value of what's
/// around it, so a button or a few letters don't count. `None`: nothing of it can be seen.
pub fn colours(pixels: &[u8], width: usize, rows: usize, covered: &[(i32, i32)]) -> Option<Colours> {
    if width == 0 || rows == 0 || pixels.len() < width * rows * 4 {
        return None;
    }
    let hidden = |x: usize| covered.iter().any(|&(l, r)| (x as i32) >= l && (x as i32) < r);
    let wide = width as f32 / CELLS as f32;
    let mut values: [Vec<u8>; 3] = Default::default();
    let cells: Vec<Option<[u8; 3]>> = (0..CELLS)
        .map(|i| {
            let middle = (i as f32 + 0.5) * wide;
            let (from, to) = ((middle - wide).max(0.0) as usize, ((middle + wide) as usize).min(width));
            values.iter_mut().for_each(Vec::clear);
            for x in (from..to).filter(|&x| !hidden(x)) {
                for y in 0..rows {
                    let at = (y * width + x) * 4;
                    for (c, list) in values.iter_mut().enumerate() {
                        list.push(pixels[at + 2 - c]);
                    }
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
    // Where another window lies, the nearest that can be seen.
    (0..CELLS)
        .map(|i| (0..CELLS).find_map(|d| i.checked_sub(d).and_then(|j| cells[j]).or_else(|| cells.get(i + d).copied().flatten())))
        .collect()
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
    back: std::sync::Arc<std::sync::Mutex<Option<(isize, Colours)>>>,
}

impl Reader {
    /// Reads the strip under `bar` off the drawing thread, and posts `message` to `hwnd` once
    /// it's there. Nothing while the last one is still on its way.
    pub fn ask(&self, window: isize, bar: RECT, covered: Vec<(i32, i32)>, hwnd: HWND, message: u32) {
        use std::sync::atomic::Ordering;
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let (busy, back, hwnd) = (self.busy.clone(), self.back.clone(), hwnd.0 as isize);
        let spawned = std::thread::Builder::new().name("bar-match".into()).spawn(move || {
            let covered: Vec<(i32, i32)> = covered.iter().map(|&(l, r)| (l - bar.left, r - bar.left)).collect();
            let read = grab(bar).and_then(|p| colours(&p, (bar.right - bar.left) as usize, ROWS as usize, &covered));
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

    pub fn take(&self) -> Option<(isize, Colours)> {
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

    #[test]
    fn a_solid_window_gives_its_colour_and_small_things_dont_count() {
        let pixels = strip(1920, |x| if (500..512).contains(&x) { [255, 255, 255] } else { [27, 31, 38] });
        let read = colours(&pixels, 1920, ROWS as usize, &[]).unwrap();
        assert_eq!(read.len(), CELLS);
        assert!(read.iter().all(|&c| c == [27, 31, 38]));
        assert!(flat(&read));
    }

    #[test]
    fn what_covers_it_is_left_out() {
        let pixels = strip(1920, |x| if x < 960 { [200, 0, 0] } else { [10, 20, 30] });
        let read = colours(&pixels, 1920, ROWS as usize, &[(0, 1000)]).unwrap();
        assert!(read.iter().all(|&c| c == [10, 20, 30]), "{read:?}");
        assert_eq!(colours(&pixels, 1920, ROWS as usize, &[(0, 1920)]), None);
    }

    #[test]
    fn a_see_through_window_keeps_its_shades_across() {
        let read = colours(&strip(1920, |x| [(x / 20) as u8, 40, 80]), 1920, ROWS as usize, &[]).unwrap();
        assert!(!flat(&read));
        assert!(read.windows(2).all(|w| w[0][0] <= w[1][0]));
    }

    #[test]
    fn letters_stay_readable() {
        assert_eq!(letters(&[[27, 31, 38]]), (false, 0));
        assert_eq!(letters(&[[245, 245, 245]]), (true, 0));
        assert_eq!(letters(&[[0, 95, 184]]), (false, 0), "white on a blue title bar");
        assert_eq!(letters(&[[255, 255, 255], [0, 0, 0]]).1, 35);
    }
}
