# TEMPORARY: notes how long each step of a change takes, into %TEMP%\t.log. Applied to a tree on the runner only.
import re, sys, pathlib
root = pathlib.Path(sys.argv[1]) / "src"
health = root / "health.rs"
health.write_text(health.read_text(encoding="utf-8") + '''
pub fn mark(name: &'static str) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("t.log")) {
        let _ = std::io::Write::write_all(&mut f, format!("{at:.4} {name} 0\\n").as_bytes());
    }
}
pub struct Took(&'static str, std::time::Instant);
pub fn took(name: &'static str) -> Took { Took(name, std::time::Instant::now()) }
impl Drop for Took {
    fn drop(&mut self) {
        let ms = self.1.elapsed().as_secs_f64() * 1000.0;
        if ms < 0.5 && self.0 != "on_frame" { return; }
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("t.log")) {
            let _ = std::io::Write::write_all(&mut f, format!("{at:.4} {} {ms:.1}\\n", self.0).as_bytes());
        }
    }
}
''', encoding="utf-8")
PROBES = {
    "quick.rs": ["toggle_editing", "layout_from", "draw", "render", "paint", "paint_held", "paint_gliding", "edit_step", "on_frame", "wndproc", "keep", "freeze_sizes", "paint_on", "note"],
    "quick/soft.rs": ["paint_soft", "plate", "symbol", "recent_words"],
    "quick/fx.rs": ["posed"],
    "gfx.rs": ["make", "show", "fit_with_config", "rounded_brush", "patch_of", "rim", "area", "begin_draw", "begin_draw_part", "end"],
    "rim.rs": ["lit_edge"],
    "lens.rs": ["paint", "draw", "add"],
    "liquid.rs": ["on_message", "redraw", "area"],
    "config.rs": ["load"],
}
for file, names in PROBES.items():
    p = root / file; s = p.read_text(encoding="utf-8")
    for name in names:
        found = 0
        for m in reversed(list(re.finditer(rf"^[ \t]*(?:pub(?:\([a-z]+\))? )?(?:unsafe )?(?:extern \"system\" )?fn {name}[(<]", s, re.M))):
            body = re.compile(r"\{[ \t]*\r?\n").search(s, m.end())
            # (A one-line body, or a signature with no body here, is left alone.)
            if not body or re.search(r"[;}]\s*\n", s[m.end():body.start()]): continue
            s = s[:body.end()] + f'    let _took = crate::health::took("{file[:-3]}.{name}");\n' + s[body.end():]
            found += 1
        print("probe", file, name, found)
    p.write_text(s, encoding="utf-8")

def sub(file, a, b):
    p = root / file; s = p.read_text(encoding="utf-8")
    print("edit", file, a[:40], s.count(a))
    p.write_text(s.replace(a, b), encoding="utf-8")
sub("quick.rs", "if self.skip_glide() {\n            self.relayout();", "if self.skip_glide() {\n            crate::health::mark(\"mark.skip_glide\");\n            self.relayout();")
sub("quick.rs", "if c.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {", "crate::health::mark(\"mark.frame_message\");\n                    if c.frames.arrived(hwnd, WM_APP_FRAME, wp.0) {")
if sys.argv[2:] == ["norim"]:
    sub("gfx.rs", "crate::lens::add(c, gfx.hwnd, &holder, &body, edge,", "crate::lens::add(c, gfx.hwnd, &holder, &body, { drop(edge); None },")
if sys.argv[2:] == ["nolens"]:
    # No bent rim is made at all; the flat copy and everything else stay.
    sub("lens.rs", 'let _took = crate::health::took("lens.draw");', 'let _took = crate::health::took("lens.draw");\n    if _took_nothing() { return Ok(()); }')
    p = root / "lens.rs"
    p.write_text(p.read_text(encoding="utf-8") + "\nfn _took_nothing() -> bool { std::hint::black_box(true) }\n", encoding="utf-8")
