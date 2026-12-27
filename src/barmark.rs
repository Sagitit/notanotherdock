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

/// Pictures with more pixels than this aren't opened: they could take too much memory.
const MOST: u64 = 110_000_000;
/// Bigger ones than this (a side, in pixels) are made smaller while they're read.
const ENOUGH: u32 = 1024;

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
/// the file is moved or its drive goes. Returns where the copy is, or what to tell the person.
pub fn keep(from: &Path) -> std::result::Result<PathBuf, &'static str> {
    const BROKEN: &str = crate::lang::nt!("This file couldn't be opened as a picture. Try a PNG, JPG or ICO file.");
    let path = from.to_str().ok_or(crate::lang::t(BROKEN))?;
    let factory = wic().map_err(|_| crate::lang::t(BROKEN))?;
    let (_, w, h) = biggest(&factory, path).map_err(|_| crate::lang::t(BROKEN))?;
    if too_big(w, h) {
        return Err(crate::lang::t("This picture is too big. It can have up to 110 megapixels."));
    }
    load(path, 32).map_err(|_| crate::lang::t(BROKEN))?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let folder = crate::config::config_dir().join("bar-icon");
    // Of a big one a smaller copy is enough, and quicker to read each time.
    let small = w.max(h) > ENOUGH;
    let name = if small { from.with_extension("png") } else { from.to_path_buf() };
    copy(&name, &folder, now, |to| if small { shrink(path, to).map_err(std::io::Error::other) } else { std::fs::copy(from, to).map(|_| ()) }).map_err(|e| {
        crate::health::log(&format!("the top bar's picture couldn't be copied: {e}"));
        crate::lang::t("The picture couldn't be copied to the dock's folder.")
    })
}

/// Has `write` put a copy of `from` in `folder` and takes the others there away. Each has a folder of its own:
/// another picture of the same name is another path. It's named after `mark`, or the next number free.
fn copy(from: &Path, folder: &Path, mut mark: u128, write: impl Fn(&Path) -> std::io::Result<()>) -> std::io::Result<PathBuf> {
    let old: Vec<PathBuf> = std::fs::read_dir(folder).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    while folder.join(mark.to_string()).exists() {
        mark += 1;
    }
    let own = folder.join(mark.to_string());
    std::fs::create_dir_all(&own)?;
    let to = own.join(from.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
    write(&to)?;
    for old in old {
        let _ = std::fs::remove_dir_all(old);
    }
    Ok(to)
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn too_big(w: u32, h: u32) -> bool {
    w as u64 * h as u64 > MOST
}

/// The picture in the file at `path`, and its size. An icon file holds several: the biggest.
fn biggest(factory: &IWICImagingFactory, path: &str) -> Result<(IWICBitmapFrameDecode, u32, u32)> {
    unsafe {
        let decoder = factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let mut best: Option<(IWICBitmapFrameDecode, u32, u32)> = None;
        for i in 0..decoder.GetFrameCount()?.min(32) {
            let frame = decoder.GetFrame(i)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            if best.as_ref().is_none_or(|b| w > b.1) {
                best = Some((frame, w, h));
            }
        }
        best.ok_or(windows::Win32::Foundation::E_INVALIDARG.into())
    }
}

/// The picture at `path` in memory, the right way up and no bigger than `ENOUGH`.
fn opened(factory: &IWICImagingFactory, path: &str) -> Result<IWICBitmap> {
    unsafe {
        let (frame, w, h) = biggest(factory, path)?;
        if too_big(w, h) {
            return Err(Error::new(windows::Win32::Foundation::E_INVALIDARG, crate::lang::t("it's too big")));
        }
        // Which way a phone was held is only noted in its photos.
        let turned = frame.GetMetadataQueryReader().and_then(|m| {
            let mut v = PROPVARIANT::default();
            m.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)?;
            u16::try_from(&v)
        });
        let mut source: IWICBitmapSource = frame.cast()?;
        if w.max(h) > ENOUGH {
            let k = ENOUGH as f32 / w.max(h) as f32;
            let small = factory.CreateBitmapScaler()?;
            small.Initialize(&source, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), WICBitmapInterpolationModeFant)?;
            source = small.cast()?;
        }
        let whole = factory.CreateFormatConverter()?;
        whole.Initialize(&source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        // Kept in memory: it's read more than once.
        let whole = factory.CreateBitmapFromSource(&whole, WICBitmapCacheOnLoad)?;
        let turn = match turned.unwrap_or(1) {
            3 => WICBitmapTransformRotate180,
            6 => WICBitmapTransformRotate90,
            8 => WICBitmapTransformRotate270,
            _ => return Ok(whole),
        };
        let upright = factory.CreateBitmapFlipRotator()?;
        upright.Initialize(&whole, turn)?;
        factory.CreateBitmapFromSource(&upright, WICBitmapCacheOnLoad)
    }
}

/// Writes the picture at `path` to `to` as a PNG no bigger than `ENOUGH`.
fn shrink(path: &str, to: &Path) -> Result<()> {
    unsafe {
        let factory = wic()?;
        let picture = opened(&factory, path)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(to), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(windows::Win32::Foundation::E_FAIL)?;
        frame.Initialize(None)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&picture, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

fn load(path: &str, side: u32) -> Result<Pixels> {
    unsafe {
        let factory = wic()?;
        let whole = opened(&factory, path)?;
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
    let copy = |from: &Path| copy(from, &folder, 7, |to| std::fs::copy(from, to).map(|_| ())).unwrap();
    let first = copy(&from);
    std::fs::write(&from, "two").unwrap();
    // Chosen again at the same moment, also from where it's kept: only the newest stays.
    let second = copy(&from);
    let third = copy(&second);
    std::fs::remove_file(&from).unwrap();
    assert!(first != second && second != third && std::fs::read_dir(&folder).unwrap().count() == 1);
    assert_eq!((std::fs::read_to_string(&third).unwrap().as_str(), third.file_name().unwrap().to_str()), ("two", Some("leaf.png")));
    std::fs::remove_dir_all(&at).unwrap();
}

#[test]
fn a_big_photo_is_kept_smaller() {
    let at = std::env::temp_dir().join(format!("dock-bar-photo-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let (from, to) = (at.join("photo.bmp"), at.join("photo.png"));
    // 5000 x 2500, the left half red and the right half blue.
    let (w, h) = (5000u32, 2500u32);
    let mut file = b"BM".to_vec();
    for v in [54 + w * h * 3, 0, 54, 40, w, h, 24 << 16 | 1, 0, 0, 0, 0, 0, 0] {
        file.extend(v.to_le_bytes());
    }
    for _ in 0..h {
        file.extend((0..w).flat_map(|x| if x < w / 2 { [0, 0, 255] } else { [255, 0, 0] }));
    }
    std::fs::write(&from, file).unwrap();
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    shrink(from.to_str().unwrap(), &to).unwrap();
    let (_, w, h) = biggest(&wic().unwrap(), to.to_str().unwrap()).unwrap();
    assert_eq!((w, h), (1024, 512));
    let (pixels, w, h) = load(to.to_str().unwrap(), 32).unwrap();
    assert_eq!((w, h, &pixels[..4], &pixels[pixels.len() - 4..]), (32, 16, &[0, 0, 255, 255][..], &[255, 0, 0, 255][..]));
    assert!(too_big(12_000, 12_000) && !too_big(12_000, 9_000));
    std::fs::remove_dir_all(&at).unwrap();
}
