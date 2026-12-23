#[test]
fn film_bend() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let engine = Engine::new().unwrap();
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 900, 700, None, None, None, None).unwrap();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let gfx = Gfx::new(&engine, hwnd).unwrap();
        let c = &gfx.compositor;
        let (w, h) = (300u32, 100u32);
        let mut px = Vec::new();
        for y in 0..h { for x in 0..w { px.extend([128u8, (y * 2 + 20) as u8, (x * 4 / 5 + 5) as u8, 255]); } }
        let surface = gfx.image_surface(&px, w, h).unwrap();
        let source = c.CreateSpriteVisual().unwrap();
        source.SetBrush(&c.CreateSurfaceBrushWithSurface(&surface).unwrap()).unwrap();
        source.SetSize(v2(w as f32, h as f32)).unwrap();
        let back = c.CreateSpriteVisual().unwrap();
        back.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 }).unwrap()).unwrap();
        back.SetSize(v2(900.0, 700.0)).unwrap();
        gfx.root.Children().unwrap().InsertAtBottom(&back).unwrap();
        let mask: CompositionBrush = gfx.rounded_brush(4.0, None).unwrap().cast().unwrap();
        let (band, depth) = (21.0f32, bend_depth(21.0, 28.75));
        for mode in 0..10 {
            let piece = c.CreateContainerVisual().unwrap();
            piece.SetSize(v2(240.0, 66.0)).unwrap();
            piece.SetOffset(v3(20.0 + 300.0 * (mode % 3) as f32, 20.0 + 100.0 * (mode / 3) as f32, 0.0)).unwrap();
            let patch = c.CreateVisualSurface().unwrap();
            patch.SetSourceVisual(&source).unwrap();
            patch.SetSourceOffset(v2(20.0 + depth, 10.0 + depth)).unwrap();
            patch.SetSourceSize(v2(240.0 - 2.0 * depth, 66.0 - 2.0 * depth)).unwrap();
            let [first, second, rim] = bend_steps(band, depth);
            // stat: sizes set, not animated; keep: the steps' sprites are in the tree (off the window).
            let step = |from: &CompositionVisualSurface, depth: f32, inside: f32, band: f32, stat: bool, keep: bool, direct: bool| {
                let sprite = c.CreateSpriteVisual().unwrap();
                sprite.SetBrush(&stretched(c, &piece, from, depth, inside - 1.0, band).unwrap()).unwrap();
                let next = c.CreateVisualSurface().unwrap();
                next.SetSourceVisual(&sprite).unwrap();
                next.SetSourceOffset(v2(1.0, 1.0)).unwrap();
                let size = |i: f32| v2(240.0 - 2.0 * i, 66.0 - 2.0 * i);
                if stat {
                    sprite.SetSize(size(inside - 1.0)).unwrap();
                    next.SetSourceSize(size(inside)).unwrap();
                } else {
                    for (target, prop, inside) in [(sprite.cast::<CompositionObject>().unwrap(), "Size", inside - 1.0), (next.cast().unwrap(), "SourceSize", inside)] {
                        let ex = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector2(Max(p.Size.X - {0}, 1), Max(p.Size.Y - {0}, 1))", 2.0 * inside))).unwrap();
                        ex.SetReferenceParameter(&HSTRING::from("p"), &piece).unwrap();
                        target.StartAnimation(&HSTRING::from(prop), &ex).unwrap();
                    }
                }
                if keep {
                    sprite.SetOffset(v3(0.0, 2000.0, 0.0)).unwrap();
                    gfx.root.Children().unwrap().InsertAtTop(&sprite).unwrap();
                }
                if direct {
                    sprite.SetOffset(v3(piece.Offset().unwrap().X, 400.0 + piece.Offset().unwrap().Y * 0.5, 0.0)).unwrap();
                    gfx.root.Children().unwrap().InsertAtTop(&sprite).unwrap();
                }
                next
            };
            let single = |k: f32| -> CompositionBrush { stretched(c, &piece, &patch, depth, 0.0, band * k).unwrap().cast().unwrap() };
            let chain = |stat, keep, direct| {
                let half = step(&patch, depth, first.0, first.1, stat, keep, false);
                step(&half, first.0, second.0, second.1, stat, keep, direct)
            };
            let brush: CompositionBrush = match mode {
                0 => bent(c, &piece, &patch, band, depth, &mask).unwrap(),
                1 => single(1.0),
                2 => crate::effects::split_masked(c, &[single(1.2), single(1.0), single(0.8)], &mask).unwrap().cast().unwrap(),
                3 => { let h = step(&patch, depth, 0.0, band, true, false, false); let b = c.CreateSurfaceBrushWithSurface(&h).unwrap(); b.SetStretch(CompositionStretch::Fill).unwrap(); b.cast().unwrap() }
                4 => { let h = step(&patch, depth, first.0, first.1, true, false, false); stretched(c, &piece, &h, first.0, 0.0, second.1).unwrap().cast().unwrap() }
                5 => stretched(c, &piece, &chain(true, false, false), second.0, 0.0, rim.1).unwrap().cast().unwrap(),
                6 => stretched(c, &piece, &chain(false, false, false), second.0, 0.0, rim.1).unwrap().cast().unwrap(),
                7 => stretched(c, &piece, &chain(true, true, false), second.0, 0.0, rim.1).unwrap().cast().unwrap(),
                8 => stretched(c, &piece, &chain(true, false, true), second.0, 0.0, rim.1).unwrap().cast().unwrap(),
                _ => { let b = c.CreateSurfaceBrushWithSurface(&chain(true, false, false)).unwrap(); b.SetStretch(CompositionStretch::None).unwrap(); b.cast().unwrap() }
            };
            let body = c.CreateSpriteVisual().unwrap();
            body.SetBrush(&brush).unwrap();
            body.SetRelativeSizeAdjustment(v2(1.0, 1.0)).unwrap();
            piece.Children().unwrap().InsertAtTop(&body).unwrap();
            gfx.root.Children().unwrap().InsertAtTop(&piece).unwrap();
        }
        println!("LOG steps {first:?} depth {depth}", first = bend_steps(band, depth));
        let t = std::time::Instant::now();
        let mut shot = false;
        while t.elapsed().as_secs() < 8 {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            std::thread::sleep(std::time::Duration::from_millis(10));
            if t.elapsed().as_secs() >= 4 && !shot { shot = true; std::process::Command::new("python").args([r".film\bend.py"]).status().unwrap(); }
        }
    }
}
