# TEMPORARY: in the build that's filmed, note each lens's first picture in the log.
p = "src/lens.rs"
s = open(p, encoding="utf-8").read()
s = s.replace("piece.painted.set(Some((under, look)));", 'if piece.painted.get().is_none() { crate::health::log(&format!("lens painted {:?} {:?}", piece.kind, under)); }\n        piece.painted.set(Some((under, look)));')
open(p, "w", encoding="utf-8").write(s)
