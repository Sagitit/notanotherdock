
#[test]
fn film_settings() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let out = std::env::var("FILM_OUT").unwrap();
        let engine = Engine::new().unwrap();
        let mut page = create(&engine).unwrap();
        page.document.cfg.pinned = vec![crate::config::PinnedApp { name: "Explorer".into(), path: r"C:\Windows\explorer.exe".into(), ..Default::default() }];
        page.document.cfg.animation.reduce_motion = true;
        for look in ["liquid", "acrylic", "mica", "system", "black"] {
            let b = BACKGROUNDS.iter().find(|b| b.0 == look).unwrap();
            page.document.cfg.appearance.background_color = b.2.into();
            page.document.cfg.appearance.background_blur = b.3;
            for dark in [false, true] {
                page.dark = dark;
                for (n, sub) in [(0, Some(0)), (0, Some(2)), (1, Some(0)), (3, None), (4, None), (5, None), (6, Some(4)), (7, None), (8, None)] {
                    page.navigation.page = n; page.navigation.sub = sub; page.navigation.scroll = 0.0;
                    page.motion.entered = None; page.input.hover = None; page.motion.glows.clear();
                    page.resize(); page.draw(); page.draw();
                    let s = page.snapshot().unwrap();
                    std::fs::write(format!("{out}\\{look}-{}-{n}-{}.bin", if dark { "dark" } else { "light" }, sub.unwrap_or(9)), [&s.w.to_le_bytes()[..], &s.h.to_le_bytes()[..], &s.pixels[..]].concat()).unwrap();
                }
            }
        }
    }
}
