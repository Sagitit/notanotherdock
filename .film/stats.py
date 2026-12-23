# TEMPORARY: how often frames come and why the glass redraws.
import re
f = "src/liquid.rs"; s = open(f, encoding="utf8").read().replace("\r\n", "\n")
a = "        f.last = Some(frame);\n        got = true;\n"
assert s.count(a) == 1
s = s.replace(a, """        { static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); static S: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
          let n = N.fetch_add(1, Ordering::Relaxed); let st = S.fetch_add(f.fresh as u32, Ordering::Relaxed);
          if n % 100 < 3 { let r: String = match frame.DirtyRegions() { Ok(v) => v.into_iter().take(6).map(|r| format!("{},{} {}x{}; ", r.X, r.Y, r.Width, r.Height)).collect(), Err(e) => format!("{e}") }; crate::health::log(&format!("STAT frames {n} drawn {st} regions {r} dock {:?}", f.dock_at.get())); } }
""" + a)
open(f, "w", encoding="utf8", newline="\n").write(s)
