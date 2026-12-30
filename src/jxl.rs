//! JPEG XL pictures, turned into BMPs that Windows always opens (it only reads JPEG XL with an
//! add-on from the Store).
//!
//! A downloaded file is untrusted, and the release build stops the whole process on a panic, so
//! the decoding is done by a second copy of the dock: the file goes in, the BMP comes out. A file
//! that crashes it, fills its memory or keeps it going for ever only takes that copy with it.

use std::io::{Read, Write};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Instant;

use jxl::api::{Event, JxlColorType, JxlDataFormat, JxlDecoder, JxlDecoderOptions, JxlOutputBuffer, JxlPixelFormat};

/// The dock started with this only decodes: the file on standard input, the BMP on standard output.
pub const ARG: &str = "--decode-jxl";
/// The longest side taken, and the most pixels (an 8K screen has 33 million).
const SIDE: usize = 16_384;
const PIXELS: usize = 50_000_000;
/// A BMP's two headers.
const HEAD: usize = 54;
/// The biggest file taken in.
const INPUT: u64 = 256 * 1024 * 1024;
/// The most memory the decoding copy may have, and how long it may take.
const MEMORY: usize = 1536 * 1024 * 1024;
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether the file is JPEG XL: the bare picture, or the picture in its box.
pub fn is(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n")
}

/// The first picture of the file, decoded here and now.
fn decode(mut input: &[u8]) -> Result<Vec<u8>, String> {
    let mut options = JxlDecoderOptions::default();
    options.sample_limit = Some(PIXELS * 4);
    let mut decoder = JxlDecoder::new(options);
    let cut_off = || "the picture is cut off".to_string();
    let next = |decoder: &mut JxlDecoder, input: &mut &[u8], out: Option<&mut [JxlOutputBuffer]>| decoder.process(input, out, None).map_err(|e| e.to_string());
    if next(&mut decoder, &mut input, None)? != Event::BasicInfo {
        return Err(cut_off());
    }
    let info = decoder.basic_info().ok_or_else(cut_off)?;
    let ((w, h), extra) = (info.size, info.extra_channels.len());
    if w < 1 || h < 1 || w > SIDE || h > SIDE || w * h > PIXELS {
        return Err(format!("the picture is {w} x {h}"));
    }
    let gray = matches!(decoder.current_pixel_format().ok_or_else(cut_off)?.color_type, JxlColorType::Grayscale | JxlColorType::GrayscaleAlpha);
    let (color_type, each) = if gray { (JxlColorType::Grayscale, 1) } else { (JxlColorType::Bgra, 4) };
    decoder
        .set_pixel_format(JxlPixelFormat { color_type, color_data_format: Some(JxlDataFormat::U8 { bit_depth: 8 }), extra_channel_format: vec![None; extra] })
        .map_err(|e| e.to_string())?;
    if next(&mut decoder, &mut input, None)? != Event::FrameHeader {
        return Err(cut_off());
    }
    let mut bmp = vec![0; HEAD + w * h * 4];
    let pixels = &mut bmp[HEAD..];
    // (Gray is decoded into the front of the buffer and spread out from the back.)
    let out = JxlOutputBuffer::new(&mut pixels[..w * h * each], h, w * each);
    if !matches!(next(&mut decoder, &mut input, Some(&mut [out]))?, Event::FrameComplete { .. }) {
        return Err(cut_off());
    }
    if gray {
        for i in (0..w * h).rev() {
            let v = pixels[i];
            pixels[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    header(&mut bmp, w, h);
    Ok(bmp)
}

/// Writes the headers of a 32-bit BMP whose rows run from the top.
fn header(bmp: &mut [u8], w: usize, h: usize) {
    let size = bmp.len() as u32;
    bmp[..2].copy_from_slice(b"BM");
    for (at, value) in [(2, size), (10, HEAD as u32), (14, 40), (18, w as u32), (22, (h as u32).wrapping_neg()), (34, size - HEAD as u32)] {
        bmp[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    bmp[26] = 1;
    bmp[28] = 32;
}

/// What the dock does when started with `ARG`. The number it ends with: 0 for a picture made.
pub fn run_helper() -> i32 {
    limit_memory();
    let mut bytes = Vec::new();
    if std::io::stdin().take(INPUT).read_to_end(&mut bytes).is_err() {
        return 1;
    }
    match decode(&bytes) {
        Ok(bmp) => i32::from(std::io::stdout().write_all(&bmp).and_then(|()| std::io::stdout().flush()).is_err()),
        Err(why) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            1
        }
    }
}

/// Caps this process's memory, and keeps Windows from showing a box if it crashes.
fn limit_memory() {
    use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        let Ok(job) = CreateJobObjectW(None, None) else { return };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        limits.ProcessMemoryLimit = MEMORY;
        // (The handle stays open: the limit lasts as long as the process.)
        if SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&limits).cast(), std::mem::size_of_val(&limits) as u32).is_ok() {
            let _ = AssignProcessToJobObject(job, GetCurrentProcess());
        }
    }
}

/// The file as a BMP, decoded by a copy of the dock that can be lost. Not for the window's thread.
pub fn to_bmp(bytes: &[u8]) -> Result<Vec<u8>, String> {
    // (The test runner is not the dock: it has no such copy to start.)
    if cfg!(test) {
        return decode(bytes);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    apart(&exe, bytes)
}

fn apart(exe: &std::path::Path, bytes: &[u8]) -> Result<Vec<u8>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(exe).arg(ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn().map_err(|e| e.to_string())?;
    let (input, output) = (child.stdin.take(), child.stdout.take());
    let (send, receive) = std::sync::mpsc::channel();
    let owned = bytes.to_vec();
    let until = Instant::now() + PATIENCE;
    let talking = std::thread::Builder::new().name("jpeg xl".into()).spawn(move || {
        // (The copy reads the whole file before it says anything.)
        if let Some(mut input) = input {
            let _ = input.write_all(&owned);
        }
        let mut bmp = Vec::new();
        let read = output.map(|o| o.take((HEAD + PIXELS * 4) as u64).read_to_end(&mut bmp));
        let _ = send.send(matches!(read, Some(Ok(_))).then_some(bmp));
    });
    let answer = talking.is_ok().then(|| receive.recv_timeout(PATIENCE));
    // (One that has said its piece and doesn't leave is ended too, when the time is up.)
    let ended = loop {
        if let Some(ended) = child.try_wait().map_err(|e| e.to_string())? {
            break ended;
        }
        if !matches!(answer, Some(Ok(_))) || Instant::now() >= until {
            let _ = child.kill();
            break child.wait().map_err(|e| e.to_string())?;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    match answer {
        Some(Ok(Some(bmp))) if ended.success() && bmp.len() > HEAD => Ok(bmp),
        Some(Err(RecvTimeoutError::Timeout)) => Err("the picture took too long to open".into()),
        _ => Err(format!("the picture couldn't be opened ({ended})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: &[u8] = include_bytes!("../assets/test/corners.jxl");

    #[test]
    fn a_jpeg_xl_becomes_a_bmp_of_the_same_picture() {
        assert!(is(PICTURE));
        assert!(!is(b"\x89PNG"));
        let bmp = decode(PICTURE).unwrap();
        assert_eq!(bmp.len(), HEAD + 64 * 32 * 4);
        let at = |x: usize, y: usize| bmp[HEAD + (y * 64 + x) * 4..][..4].to_vec();
        // Blue, green, red, alpha: red top left, green top right, blue bottom left, white.
        assert_eq!(at(3, 3), [0, 0, 255, 255]);
        assert_eq!(at(60, 3), [0, 255, 0, 255]);
        assert_eq!(at(3, 28), [255, 0, 0, 255]);
        assert_eq!(at(60, 28), [255, 255, 255, 255]);
    }

    #[test]
    fn broken_files_are_refused_without_a_crash() {
        for end in 0..PICTURE.len() {
            let _ = decode(&PICTURE[..end]);
        }
        assert!(decode(&PICTURE[..PICTURE.len() / 2]).is_err());
        assert!(decode(b"\xff\x0a").is_err());
        assert!(decode(b"not a picture").is_err());
    }
}
