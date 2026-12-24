//! TEMPORARY: draws every widget in every look and at every width, and writes down where everything went.
use super::*;
use crate::config::Config;
use crate::gfx::cap;
use crate::widgets::Ctx;
use std::io::Write;

#[test]
#[ignore = "Needs a Windows compositor"]
fn sweep() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    let engine = crate::gfx::Engine::new().unwrap();
    let hwnd = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap() };
    let gfx = crate::gfx::Gfx::new(&engine, hwnd).unwrap();
    let c = &gfx.compositor;
    let surface = gfx.new_surface(1.0, 1.0).unwrap();
    let mut out = std::io::BufWriter::new(std::fs::File::create("D:\\out\\notes.jsonl").unwrap());
    cap::ON.set(true);
    let mut n = 0;
    let mut write = |head: String| {
        let (px, w, h) = cap::LAST.take().unwrap_or_default();
        let notes = cap::NOTES.with_borrow(|v| v.iter().map(|(k, t, a, i, s)| serde_json::json!([k, t, a, i, s])).collect::<Vec<_>>());
        std::fs::write(format!("D:\\out\\{n}.raw"), &px).unwrap();
        writeln!(out, "{{\"n\":{n},\"pw\":{w},\"ph\":{h},{head},\"notes\":{}}}", serde_json::to_string(&notes).unwrap()).unwrap();
        n += 1;
    };
    for scale in [1.25f32, 1.0] {
        for look in ["flyouts", "board", "tiles", "liquid"] {
            for light in [false, true] {
                if scale == 1.0 && light { continue; }
                let mut cfg = Config::default();
                cfg.appearance.background_color = if look == "liquid" { "liquid" } else { "system" }.into();
                cfg.appearance.glass_theme = if light { "light" } else { "dark" }.into();
                cfg.widgets.widget_style = look.into();
                cfg.animation.animation_ms = 0;
                cfg.widgets.resources_gpu = true;
                cfg.widgets.resources_network = true;
                cfg.widgets.now_playing_controls = true;
                cfg.widgets.now_playing_bar = true;
                cfg.widgets.now_playing_art = true;
                let l = &cfg.layout;
                let h = (l.icon_size * scale).round() + 2.0 * (l.padding * scale).round();
                let (s, radius) = (scale * ((l.icon_size + 2.0 * l.padding) / 70.0).clamp(0.6, 1.4), (l.corner_radius * scale).min(h / 2.0));
                for (name, mut w) in crate::widgets::demos() {
                    let id = w.id();
                    if name == "resources" { w.update(&cfg.widgets); }
                    let dark = !(cfg.glass().light && !chips::on_colour(&cfg, id));
                    let mut ctx = Ctx { gfx: &gfx, c, cfg: &cfg, id, h, s, radius, light: !dark, hover: None, pressed: None, width: None, preferred_form: None };
                    let free = match w.draw(&ctx, &surface) { Ok(d) => d, Err(e) => { println!("FAIL {look} {name} {e}"); continue } };
                    let (min, max) = (free.min, free.max.max(free.min));
                    let mut at = vec![free.w];
                    let mut x = min;
                    while x < max { at.push(x); x += 4.0; }
                    at.push(max);
                    // Scrolled on by one, at its narrowest.
                    for (step, width) in at.iter().copied().map(|x| (0, x)).chain([(1, min), (2, min)]) {
                        if step > 0 && !w.scroll(1) { continue; }
                        ctx.width = if step == 0 && width == free.w { None } else { Some(width) };
                        let Ok(d) = w.draw(&ctx, &surface) else { continue };
                        write(format!("\"look\":\"{look}\",\"light\":{light},\"scale\":{scale},\"name\":\"{name}\",\"asked\":{width},\"step\":{step},\"w\":{},\"h\":{h},\"s\":{s},\"radius\":{radius},\"min\":{min},\"max\":{max},\"free\":{},\"form\":{},\"page\":{},\"zones\":{},\"lights\":{}",
                            d.w, free.w, d.form, d.page, serde_json::to_string(&d.zones).unwrap(), serde_json::to_string(&d.lights).unwrap()));
                    }
                    // Its panel.
                    if let Some(style) = cfg.widget_look() && let Some(p) = Panel::new(style, w.as_ref(), 0) {
                        let (ph, spots) = p.plan();
                        let (pw, off) = (p.width(), &mut windows::Win32::Foundation::POINT::default());
                        surface.Resize(windows::Graphics::SizeInt32 { Width: (pw * scale) as i32, Height: (ph * scale) as i32 }).unwrap();
                        let interop: windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop = surface.cast().unwrap();
                        let (dc, drawing) = crate::gfx::begin_draw(&interop, off).unwrap();
                        let dw = gfx.dwrite();
                        let r = p.draw(&Pen { ctx: &dc, dwrite: &dw, s: scale, dark: !light, accent: crate::settings::theme().1 }, 0.0, ph, 9.0);
                        drawing.end().unwrap();
                        if let Err(e) = r { println!("PANEL {look} {name} {e}"); }
                        let spots: Vec<[f32; 4]> = spots.iter().map(|s| [s.area.left, s.area.top, s.area.right, s.area.bottom]).collect();
                        write(format!("\"look\":\"{look}\",\"light\":{light},\"scale\":{scale},\"name\":\"{name}\",\"panel\":true,\"w\":{},\"h\":{},\"s\":{scale},\"spots\":{}", pw * scale, ph * scale, serde_json::to_string(&spots).unwrap()));
                    }
                }
            }
        }
    }
    println!("DREW {n}");
}
