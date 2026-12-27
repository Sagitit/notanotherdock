# Filming only: notes how long each picture of a resize takes to make.
p = "src/calendar/desktop.rs"
s = open(p, encoding="utf8").read().replace("\r\n", "\n")
a = "    if let Err(e) = pull.draw(&d.canvas, c, r) {\n"
assert s.count(a) == 1
s = s.replace(a, "    let t0 = std::time::Instant::now();\n    let drawn = pull.draw(&d.canvas, c, r);\n    { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(\"D:/draws.txt\") { let _ = writeln!(f, \"{} {}\", r.right - r.left, t0.elapsed().as_micros()); } }\n    if let Err(e) = drawn {\n")
open(p, "w", encoding="utf8", newline="\n").write(s)
