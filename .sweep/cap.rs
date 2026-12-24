
/// TEMPORARY (measuring): drawings go to a picture in memory, with a note of what was drawn where.
#[cfg(test)]
pub mod cap {
    use super::*;
    use std::cell::{Cell, RefCell};
    thread_local! {
        pub static ON: Cell<bool> = const { Cell::new(false) };
        static CUR: RefCell<Option<(ID2D1DeviceContext, ID2D1Bitmap1, u32, u32)>> = const { RefCell::new(None) };
        pub static LAST: RefCell<Option<(Vec<u8>, u32, u32)>> = const { RefCell::new(None) };
        pub static NOTES: RefCell<Vec<(&'static str, String, [f32; 4], [f32; 4], f32)>> = const { RefCell::new(Vec::new()) };
    }
    fn props(options: D2D1_BITMAP_OPTIONS) -> D2D1_BITMAP_PROPERTIES1 {
        D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: windows::Win32::Graphics::Direct2D::Common::D2D1_PIXEL_FORMAT { format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: windows::Win32::Graphics::Direct2D::Common::D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0, dpiY: 96.0, bitmapOptions: options, colorContext: std::mem::ManuallyDrop::new(None),
        }
    }
    pub fn begin(interop: &ICompositionDrawingSurfaceInterop, off: &mut POINT) -> Option<Result<(ID2D1DeviceContext, Drawing)>> {
        if !ON.get() { return None; }
        Some((|| unsafe {
            let size = interop.cast::<CompositionDrawingSurface>()?.SizeInt32()?;
            let mut o = POINT::default();
            let real: ID2D1DeviceContext = interop.BeginDraw(None, &mut o)?;
            let dev = real.GetDevice()?;
            interop.EndDraw()?;
            let d = dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let (w, h) = (size.Width.max(1) as u32, size.Height.max(1) as u32);
            let b = d.CreateBitmap(windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: w, height: h }, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))?;
            d.SetTarget(&b);
            d.BeginDraw();
            *off = POINT::default();
            NOTES.with_borrow_mut(|n| n.clear());
            CUR.set(Some((d.clone(), b, w, h)));
            Ok((d, Drawing(None)))
        })())
    }
    pub fn end() -> Result<()> {
        let Some((d, b, w, h)) = CUR.take() else { return Ok(()) };
        unsafe {
            d.EndDraw(None, None)?;
            let read = d.CreateBitmap(windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: w, height: h }, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
            read.CopyFromBitmap(None, &b, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut v = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h { v.extend_from_slice(std::slice::from_raw_parts(m.bits.add((y * m.pitch) as usize), (w * 4) as usize)); }
            read.Unmap()?;
            LAST.set(Some((v, w, h)));
        }
        Ok(())
    }
    /// `area`: the box it was given; `ink`: what the letters really cover.
    pub fn note(kind: &'static str, what: &str, area: [f32; 4], ink: [f32; 4], size: f32) {
        if ON.get() { NOTES.with_borrow_mut(|n| n.push((kind, what.into(), area, ink, size))); }
    }
    pub fn words(dw: &IDWriteFactory, kind: &'static str, t: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, size: f32) {
        if !ON.get() { return; }
        let wide: Vec<u16> = t.encode_utf16().collect();
        unsafe {
            let (w, h) = ((r.right - r.left).max(0.0), (r.bottom - r.top).max(0.0));
            let Ok(l) = dw.CreateTextLayout(&wide, f, w, h) else { return };
            let Ok(o) = l.GetOverhangMetrics() else { return };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            note(kind, t, [r.left + m.left, r.top + m.top, r.left + m.left + m.width, r.top + m.top + m.height], [r.left - o.left, r.top - o.top, r.right + o.right, r.bottom + o.bottom], size);
            // How wide it would be uncut.
            f.SetTrimming(&DWRITE_TRIMMING::default(), None).ok();
            if let Ok(l) = dw.CreateTextLayout(&wide, f, 9999.0, h) {
                let _ = l.GetMetrics(&mut m);
                if m.width > w + 0.6 { note("CUT", t, [r.left, r.top, r.right, r.bottom], [r.left, r.top, r.left + m.width, r.bottom], size); }
            }
        }
    }
}
