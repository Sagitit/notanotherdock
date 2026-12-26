# Adds a measuring log to a source tree (the same for both builds; never in the app).
# HARBOR_FRAME_LOG: one line per step of the page's clock. While HARBOR_SEEN_LOG + ".on" exists,
# every picture of the window that Windows really shows is noted with its time.
import sys
p = sys.argv[1] + "/src/settings.rs"
s = open(p, encoding="utf-8", newline="").read().replace("\r\n", "\n")
head = "    fn tick(&mut self) {"
assert s.count(head) == 1
s = s.replace(head, head + "\n        let _log = FrameLog(std::time::Instant::now());")
made = "    let hwnd = s.hwnd;\n    PLACE.set(place);"
assert s.count(made) == 1
s = s.replace(made, "    let hwnd = s.hwnd;\n    watch(hwnd);\n    PLACE.set(place);")
s += '''
struct FrameLog(std::time::Instant);
impl Drop for FrameLog {
    fn drop(&mut self) {
        use std::io::Write;
        let Some(path) = std::env::var_os("HARBOR_FRAME_LOG") else { return };
        let ms = self.0.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "0 {ms:.3}");
        }
    }
}
fn watch(hwnd: HWND) {
    let Ok(path) = std::env::var("HARBOR_SEEN_LOG") else { return };
    let h = hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        let on = format!("{path}.on");
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if std::path::Path::new(&on).exists() {
                let times = seen(HWND(h as *mut _), &on);
                let text = match times { Ok(t) => t.iter().map(|t| format!("{t}\\n")).collect::<String>(), Err(e) => format!("error {e}\\n") };
                let _ = std::fs::write(&path, text);
                while std::path::Path::new(&on).exists() { std::thread::sleep(std::time::Duration::from_millis(20)); }
            }
        }
    });
}
fn seen(hwnd: HWND, on: &str) -> Result<Vec<i64>> {
    use windows::Graphics::Capture::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    unsafe {
        let mut d3d = None;
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            if D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() { break; }
        }
        let d3d: ID3D11Device = d3d.ok_or_else(|| Error::from(E_FAIL))?;
        let dxgi: windows::Win32::Graphics::Dxgi::IDXGIDevice = d3d.cast()?;
        let device: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?;
        let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, windows::Graphics::DirectX::DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, item.Size()?)?;
        let times = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let to = times.clone();
        pool.FrameArrived(&windows::Foundation::TypedEventHandler::new(move |p: &Option<Direct3D11CaptureFramePool>, _| {
            if let Some(p) = p { while let Ok(f) = p.TryGetNextFrame() { to.lock().unwrap().push(f.SystemRelativeTime()?.Duration); let _ = f.Close(); } }
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: 10_000 });
        session.StartCapture()?;
        while std::path::Path::new(on).exists() { std::thread::sleep(std::time::Duration::from_millis(20)); }
        let _ = session.Close();
        let _ = pool.Close();
        let out = times.lock().unwrap().clone();
        Ok(out)
    }
}
'''
open(p, "w", encoding="utf-8", newline="").write(s)

p = sys.argv[1] + "/src/gfx.rs"
s = open(p, encoding="utf-8", newline="").read().replace("\r\n", "\n")
head = "    match unsafe { interop.BeginDraw(part.map(|p| p as *const RECT), off) } {"
assert s.count(head) == 1
s = s.replace(head, """    if let Some(path) = std::env::var_os("HARBOR_FRAME_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "P {}", part.map_or(-1, |r| (r.right - r.left) as i64 * (r.bottom - r.top) as i64));
        }
    }
""" + head)
open(p, "w", encoding="utf-8", newline="").write(s)
