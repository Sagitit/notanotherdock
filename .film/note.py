# TEMPORARY: in the build that's filmed, note each lens's first picture in the log.
p = "src/lens.rs"
s = open(p, encoding="utf-8").read()
s = s.replace("piece.painted.set(Some((under, look)));", 'if piece.painted.get().is_none() { crate::health::log(&format!("lens painted {:?} {:?}", piece.kind, under)); }\n        if std::env::var_os("HARBOR_LENS_TRACE").is_some() { crate::health::log(&format!("lens drew {:?} {:?}", piece.kind, under)); }\n        piece.painted.set(Some((under, look)));')
s = s.replace("if let Err(e) = draw(device, screen.texture, &piece, under, mirrored, look) {", "let t0 = Instant::now();\n        let drawn = draw(device, screen.texture, &piece, under, mirrored, look);\n        { thread_local! { static N: Cell<(u32, f32)> = const { Cell::new((0, 0.0)) }; } let (n, sum) = N.get(); let (n, sum) = (n + 1, sum + t0.elapsed().as_secs_f32() * 1000.0); if n == 100 { crate::health::log(&format!(\"lens draws take {:.2} ms\", sum / 100.0)); N.set((0, 0.0)); } else { N.set((n, sum)); } }\n        if let Err(e) = drawn {")
open(p, "w", encoding="utf-8").write(s)
