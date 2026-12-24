//! The mark at the start of the top bar when it's a picture of the person's own.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::*;

/// Premultiplied BGRA, width, height.
type Pixels = (Vec<u8>, u32, u32);

/// Pictures bigger than this (a side, in pixels) aren't opened.
const MOST: u32 = 4096;

/// The picture at `path`, to fit a square of `side` pixels. One of a single colour takes `ink`
/// (red, green, blue, opacity) like the bar's own symbols; others keep their colours.
pub fn picture(path: &str, side: u32, ink: [f32; 4]) -> Option<Arc<Pixels>> {
    // The last one read, and what it was read for.
    type Last = ((String, u32), Option<(Pixels, bool)>);
    thread_local! {
        static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    }
    if path.is_empty() || side == 0 {
        return None;
    }
    LAST.with(|l| {
        let mut l = l.borrow_mut();
        let key = (path.to_string(), side);
        // (Read once, and not again if that fails: it's the dock's own copy, see `keep`, and
        // looking for a file on a drive that's gone would hold up the bar each time.)
        if l.as_ref().is_none_or(|l| l.0 != key) {
            let read = load(path, side).inspect_err(|e| crate::health::log(&format!("the top bar's picture couldn't be read: {}", e.message()))).ok();
            *l = Some((key, read.map(|p| { let plain = one_colour(&p.0); (p, plain) })));
        }
        let ((pixels, w, h), plain) = l.as_ref()?.1.as_ref()?;
        let mut pixels = pixels.clone();
        if *plain {
            inked(&mut pixels, ink);
        }
        Some(Arc::new((pixels, *w, *h)))
    })
}

/// Copies the picture at `from` to the dock's own folder, instead of the one there, so it stays when
/// the file is moved or its drive goes. Returns where the copy is, or None if it isn't a picture that
/// can be shown.
pub fn keep(from: &Path) -> Option<PathBuf> {
    load(from.to_str()?, 32).ok()?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let to = copy(from, &crate::config::config_dir().join("bar-icon"), now);
    to.inspect_err(|e| crate::health::log(&format!("the top bar's picture couldn't be copied: {e}"))).ok()
}

/// Puts a copy of `from` in `folder` and takes the others there away. Each has a folder of its own:
/// another picture of the same name is another path. It's named after `mark`, or the next number free.
fn copy(from: &Path, folder: &Path, mut mark: u128) -> std::io::Result<PathBuf> {
    let old: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    while folder.join(mark.to_string()).exists() {
        mark += 1;
    }
    let own = folder.join(mark.to_string());
    std::fs::create_dir_all(&own)?;
    let to = own.join(from.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
    std::fs::copy(from, &to)?;
    for old in old {
        let _ = std::fs::remove_dir_all(old);
    }
    Ok(to)
}

fn load(path: &str, side: u32) -> Result<Pixels> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        // An icon file holds several sizes: the biggest.
        let mut best: Option<(u32, IWICBitmapFrameDecode)> = None;
        for i in 0..decoder.GetFrameCount()?.min(32) {
            let frame = decoder.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            if w > MOST || h > MOST {
                return Err(Error::new(windows::Win32::Foundation::E_INVALIDARG, "it's too big"));
            }
            if best.as_ref().is_none_or(|b| w > b.0) {
                best = Some((w, frame));
            }
        }
        let frame = best.ok_or(windows::Win32::Foundation::E_INVALIDARG)?.1;
        let whole = factory.CreateFormatConverter()?;
        whole.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        // Kept in memory: it's read twice.
        let whole = factory.CreateBitmapFromSource(&whole, WICBitmapCacheOnLoad)?;
        let (mut w, mut h) = (0, 0);
        whole.GetSize(&mut w, &mut h)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        whole.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        // Without the empty room around it, so it's as big as the bar's other symbols.
        let (l, t, w, h) = seen(&pixels, w).ok_or(windows::Win32::Foundation::E_INVALIDARG)?;
        let cut = factory.CreateBitmapClipper()?;
        cut.Initialize(&whole, &WICRect { X: l as i32, Y: t as i32, Width: w as i32, Height: h as i32 })?;
        let k = side as f32 / w.max(h) as f32;
        let (w, h) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&cut, w, h, WICBitmapInterpolationModeFant)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        small.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        Ok((pixels, w, h))
    }
}

/// The part of a picture `w` wide that isn't see-through: left, top, width, height.
fn seen(pixels: &[u8], w: u32) -> Option<(u32, u32, u32, u32)> {
    let mut at: Option<(u32, u32, u32, u32)> = None;
    for (i, _) in pixels.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 8) {
        let (x, y) = (i as u32 % w, i as u32 / w);
        at = Some(at.map_or((x, y, x, y), |(l, t, r, b)| (l.min(x), t.min(y), r.max(x), b.max(y))));
    }
    at.map(|(l, t, r, b)| (l, t, r - l + 1, b - t + 1))
}

/// Whether it's a shape in one colour, on a see-through background.
fn one_colour(pixels: &[u8]) -> bool {
    let (mut low, mut high, mut clear) = ([255u8; 3], [0u8; 3], false);
    for p in pixels.chunks_exact(4) {
        clear |= p[3] < 32;
        // (Fainter ones, along the edges, say too little about their colour.)
        if p[3] > 64 {
            for c in 0..3 {
                let v = (p[c] as u32 * 255 / p[3] as u32).min(255) as u8;
                (low[c], high[c]) = (low[c].min(v), high[c].max(v));
            }
        }
    }
    clear && (0..3).all(|c| high[c].saturating_sub(low[c]) < 40)
}

fn inked(pixels: &mut [u8], [r, g, b, a]: [f32; 4]) {
    for p in pixels.chunks_exact_mut(4) {
        let a = p[3] as f32 * a;
        for (p, v) in p.iter_mut().zip([b, g, r, 1.0]) {
            *p = (v * a).round() as u8;
        }
    }
}

#[test]
fn a_shape_in_one_colour_takes_the_bars() {
    let (clear, black, faint, red) = ([0, 0, 0, 0], [0, 0, 0, 255], [0, 0, 0, 128], [0, 0, 255, 255]);
    let all = |p: &[[u8; 4]]| p.concat();
    assert!(one_colour(&all(&[clear, black, black, faint])));
    // Several colours, or a filled square (a photo), stay as they are.
    assert!(!one_colour(&all(&[clear, black, red])) && !one_colour(&all(&[black, black])));
    // Also when they're all half see-through.
    assert!(!one_colour(&all(&[clear, [0, 0, 128, 128], [128, 0, 0, 128]])) && one_colour(&all(&[clear, [0, 0, 128, 128], red])));
    let mut p = all(&[clear, black]);
    inked(&mut p, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(p, all(&[clear, [255; 4]]));
    assert_eq!(seen(&all(&[clear, clear, clear, clear, black, black]), 3), Some((1, 1, 2, 1)));
    assert_eq!(seen(&all(&[clear, clear]), 2), None);
}

#[test]
fn the_bars_picture_is_kept_as_a_copy() {
    let at = std::env::temp_dir().join(format!("dock-bar-icon-{}", std::process::id()));
    let (from, folder) = (at.join("leaf.png"), at.join("kept"));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(&from, "one").unwrap();
    let first = copy(&from, &folder, 7).unwrap();
    std::fs::write(&from, "two").unwrap();
    // Chosen again at the same moment, also from where it's kept: only the newest stays.
    let second = copy(&from, &folder, 7).unwrap();
    let third = copy(&second, &folder, 7).unwrap();
    std::fs::remove_file(&from).unwrap();
    assert!(first != second && second != third && std::fs::read_dir(&folder).unwrap().count() == 1);
    assert_eq!((std::fs::read_to_string(&third).unwrap().as_str(), third.file_name().unwrap().to_str()), ("two", Some("leaf.png")));
    std::fs::remove_dir_all(&at).unwrap();
}
