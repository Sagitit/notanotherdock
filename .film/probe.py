import sys
def sub(f, a, b):
    s = open(f, encoding="utf-8").read(); assert s.count(a) == 1, (f, a); open(f, "w", encoding="utf-8", newline="").write(s.replace(a, b))
log = 'fn probe(t: String) { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("probe.txt")) { let _ = writeln!(f, "{t}"); } }\n'
s = "old/src/settings.rs"
sub(s, 'extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {\n', log + 'extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {\n    if matches!(msg, 0x84 | 0x201 | 0x202 | 0x112 | 0x10) { let busy = WIN.with(|w| w.try_borrow_mut().is_err()); if msg != 0x84 || busy { probe(format!("msg {msg:#x} wp {:#x} busy {busy}", wp.0)); } }\n')
w = "old/src/wallpapers.rs"
sub(w, "fn monitors() -> Vec<(String, RECT)> {\n", log + "fn monitors() -> Vec<(String, RECT)> {\n    let t = Instant::now();\n")
sub(w, "    found.sort_by_key(|(_, r)| (r.left, r.top));\n", '    probe(format!("monitors {:?}", t.elapsed()));\n    found.sort_by_key(|(_, r)| (r.left, r.top));\n')
