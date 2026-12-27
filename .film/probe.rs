
// TEMPORARY: does the editing look arrive when frames don't?
#[cfg(test)]
mod edit_probe {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use std::sync::atomic::{AtomicU32, AtomicUsize};

    static LAST: AtomicU32 = AtomicU32::new(0);
    static SEEN: AtomicUsize = AtomicUsize::new(0);
    static STEP: AtomicUsize = AtomicUsize::new(0);

    fn step(n: usize, what: &str) {
        STEP.store(n, Ordering::Relaxed);
        println!("PROBE step {n} {what}");
    }

    /// Runs the message loop; `keep` says how many of the next frame messages are thrown away.
    fn pump(ms: u64, lose: &mut u32) -> (u32, u32) {
        let (mut frames, mut lost) = (0, 0);
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < ms as u128 {
            let mut m = MSG::default();
            // (A slow runner can draw for longer than a frame, so the queue never empties.)
            while start.elapsed().as_millis() < ms as u128 && unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                LAST.store(m.message, Ordering::Relaxed);
                SEEN.fetch_add(1, Ordering::Relaxed);
                if m.message == WM_APP_FRAME {
                    if *lose > 0 {
                        *lose -= 1;
                        lost += 1;
                        continue;
                    }
                    frames += 1;
                }
                unsafe { DispatchMessageW(&m) };
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        (frames, lost)
    }

    #[test]
    #[ignore = "temporary probe"]
    fn editing_look_probe() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(90));
            println!("PROBE STUCK at step {}: {} messages, last {:#x}", STEP.load(Ordering::Relaxed), SEEN.load(Ordering::Relaxed), LAST.load(Ordering::Relaxed));
            std::process::exit(9);
        });
        let engine = Engine::new().unwrap();
        let mut bad = Vec::new();
        for case in ["plain", "reduce motion", "while opening", "right after a tile move", "another clock stops", "one frame lost just before", "every frame lost"] {
            let mut cfg = crate::config::Config::load().0.animation.clone();
            cfg.reduce_motion = case == "reduce motion";
            crate::motion::apply(&cfg);
            let mut panel = create(&engine).unwrap();
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let monitor = unsafe { MonitorFromRect(&RECT::default(), MONITOR_DEFAULTTONEAREST) };
            assert!(unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool());
            let screen = mi.rcMonitor;
            let x = (screen.left + screen.right) / 2;
            panel.dock_top = screen.bottom - 60;
            panel.zone = RECT { left: x - 10, top: panel.dock_top, right: x + 10, bottom: panel.dock_top + 20 };
            panel.from = panel.zone;
            panel.open = true;
            panel.tiles = crate::tiles::chosen();
            panel.layout();
            panel.draw();
            let hwnd = panel.hwnd;
            WIN.with(|w| *w.borrow_mut() = Some(panel));
            step(1, case);
            let mut lose = if case == "every frame lost" { u32::MAX } else { 0 };
            let other = crate::frames::FrameClock::new();
            match case {
                "while opening" => {
                    with(|c| c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true));
                    pump(30, &mut lose);
                }
                "right after a tile move" => {
                    with(|c| {
                        c.move_anim = Some(std::time::Instant::now());
                        c.frames.start(c.hwnd, WM_APP_FRAME);
                    });
                    pump(60, &mut lose);
                }
                "another clock stops" => other.start(hwnd, WM_APP + 9),
                "one frame lost just before" => {
                    pump(100, &mut lose);
                    // A knob or an icon had the clock running, and its frame never got through.
                    with(|c| c.frames.start(c.hwnd, WM_APP_FRAME));
                    lose = 1;
                    let start = std::time::Instant::now();
                    while lose > 0 && start.elapsed().as_millis() < 500 {
                        pump(2, &mut lose);
                    }
                }
                _ => {
                    pump(100, &mut lose);
                }
            }
            step(2, "press Edit");
            let soft = with(|c| {
                c.toggle_editing();
                c.soft
            })
            .unwrap();
            step(3, "wait");
            other.stop();
            let (frames, lost) = pump(1500, &mut lose);
            let (running, t, add, editing) = with(|c| (c.edit_anim.is_some(), c.edit_t, c.add_open, c.editing)).unwrap();
            let shows = editing && !running && t == 1.0 && add == 1.0;
            println!("PROBE liquid={soft} {case}: shows={shows} edit_t={t} add_open={add} still_changing={running} frames={frames} lost={lost}");
            // And back out again.
            step(4, "press Done");
            with(|c| c.toggle_editing());
            pump(1500, &mut lose);
            let left = with(|c| !c.editing && c.edit_anim.is_none() && c.edit_t == 0.0).unwrap();
            println!("PROBE liquid={soft} {case}: leaves={left}");
            if !shows || !left {
                bad.push(case);
            }
            let panel = WIN.with(|w| w.borrow_mut().take()).unwrap();
            let _ = unsafe { DestroyWindow(panel.hwnd) };
            drop(panel);
        }
        assert!(bad.is_empty(), "editing look missing: {bad:?}");
    }

}
