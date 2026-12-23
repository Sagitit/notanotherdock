#[test]
fn film_settings() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let out = std::env::var("FILM_OUT").unwrap();
        let engine = Engine::new().unwrap();
        let mut page = create(&engine).unwrap();
        page.document.cfg.pinned.clear();
        page.document.cfg.animation.reduce_motion = true;
        for look in ["liquid", "acrylic", "system"] {
            let b = BACKGROUNDS.iter().find(|b| b.0 == look).unwrap();
            page.document.cfg.appearance.background_color = b.2.into();
            page.document.cfg.appearance.background_blur = b.3;
            for dark in [false, true] {
                page.dark = dark;
                for (n, sub) in [(0, Some(2)), (0, Some(0)), (0, Some(3)), (1, Some(0)), (5, Some(1)), (5, None), (8, None)] {
                    page.navigation.page = n; page.navigation.sub = sub; page.navigation.scroll = 0.0;
                    if n == 5 { page.navigation.past = vec![(0, Some(2))]; }
                    page.motion.entered = None; page.input.hover = None; page.motion.glows.clear(); page.motion.tab = (usize::MAX, 0.0);
                    page.resize(); page.draw(); page.draw();
                    let s = page.snapshot().unwrap();
                    std::fs::write(format!("{out}\\{look}-{}-{n}-{}.bin", if dark { "dark" } else { "light" }, sub.unwrap_or(9)), [&s.w.to_le_bytes()[..], &s.h.to_le_bytes()[..], &s.pixels[..]].concat()).unwrap();
                }
            }
        }
    }
}
