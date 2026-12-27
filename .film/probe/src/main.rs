//! Read-only: what Windows hands a screen copy on this PC. For each screen, a few seconds of
//! frames (as the dock takes them), how many came, how many said nothing changed, and how much
//! of what did change lies outside the parts Windows said had changed (the dock only looks at
//! those parts). Prints numbers only; no picture leaves the graphics card's copy or is saved.

use std::time::{Duration, Instant};
use windows::core::{Interface, Result};
use windows::Foundation::TimeSpan;
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{BOOL, HMODULE, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

const STEP: usize = 8;

unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<isize>)).push(m.0 as isize) };
    true.into()
}

fn look(d3d: &ID3D11Device, winrt: &IDirect3DDevice, monitor: HMONITOR, throttled: bool) -> Result<String> {
    let interop: IGraphicsCaptureItemInterop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetIsBorderRequired(false);
    let mut interval = "not asked";
    if throttled {
        interval = if session.SetMinUpdateInterval(TimeSpan { Duration: 150_000 }).is_ok() { "15 ms" } else { "refused" };
    }
    session.StartCapture()?;
    let ctx = unsafe { d3d.GetImmediateContext()? };
    let (mut frames, mut none, mut unknown, mut changed_frames, mut blind, mut changed, mut missed) = (0, 0, 0, 0, 0, 0u64, 0u64);
    let mut before: Vec<u32> = Vec::new();
    let mut staging: Option<(ID3D11Texture2D, u32, u32)> = None;
    let mut size = (0, 0);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        let Ok(frame) = pool.TryGetNextFrame() else {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        };
        frames += 1;
        let regions: Option<Vec<(i32, i32, i32, i32)>> = frame.DirtyRegions().ok().map(|d| d.into_iter().map(|r| (r.X, r.Y, r.X + r.Width, r.Y + r.Height)).collect());
        match &regions {
            None => unknown += 1,
            Some(r) if r.is_empty() => none += 1,
            _ => {}
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        size = (desc.Width, desc.Height);
        if staging.as_ref().is_none_or(|s| (s.1, s.2) != size) {
            let d = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..desc };
            let mut t = None;
            unsafe { d3d.CreateTexture2D(&d, None, Some(&mut t))? };
            staging = t.map(|t| (t, desc.Width, desc.Height));
            before.clear();
        }
        let Some((copy, w, h)) = &staging else { continue };
        let now = unsafe {
            ctx.CopyResource(copy, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let mut now = Vec::with_capacity((*w as usize / STEP + 1) * (*h as usize / STEP + 1));
            for y in (0..*h as usize).step_by(STEP) {
                let row = (map.pData as *const u8).add(y * map.RowPitch as usize) as *const u32;
                for x in (0..*w as usize).step_by(STEP) {
                    now.push(row.add(x).read_unaligned());
                }
            }
            ctx.Unmap(copy, 0);
            now
        };
        if before.len() == now.len() {
            let across = (*w as usize).div_ceil(STEP);
            let (mut here, mut out) = (0u64, 0u64);
            for (i, (a, b)) in before.iter().zip(&now).enumerate() {
                if a != b {
                    here += 1;
                    let (x, y) = (((i % across) * STEP) as i32, ((i / across) * STEP) as i32);
                    if let Some(r) = &regions {
                        out += u64::from(!r.iter().any(|r| x >= r.0 && y >= r.1 && x < r.2 && y < r.3));
                    }
                }
            }
            changed += here;
            missed += out;
            changed_frames += u32::from(here > 0);
            blind += u32::from(here > 0 && out == here);
        }
        before = now;
    }
    let _ = session.Close();
    let _ = pool.Close();
    Ok(format!("  asked for {interval}: {frames} frames in 4 s of {}x{}; {none} listed no changed part, {unknown} couldn't say; {changed_frames} really differed, {blind} of those entirely outside the listed parts; {changed} samples changed, {missed} outside", size.0, size.1))
}

fn main() -> Result<()> {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
    }
    let mut d3d = None;
    unsafe { D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)? };
    let Some(d3d) = d3d else { return Ok(()) };
    let dxgi: IDXGIDevice = d3d.cast()?;
    let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    let mut monitors: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut monitors as *mut _ as isize));
    }
    for m in monitors {
        let m = HMONITOR(m as *mut _);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(m, &mut info) };
        let r = info.rcMonitor;
        println!("screen at {},{} size {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top);
        for throttled in [true, false] {
            match look(&d3d, &winrt, m, throttled) {
                Ok(line) => println!("{line}"),
                Err(e) => println!("  the screen couldn't be copied: {} ({:#010x})", e.message(), e.code().0),
            }
        }
    }
    Ok(())
}
