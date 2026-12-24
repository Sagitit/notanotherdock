# TEMPORARY: writes when each step of opening a menu happens, and where the dock's widgets are.
import sys
def sub(p, *rs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        assert s.count(a) >= 1, (p, a); s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
sub("src/morph.rs", ("use crate::gfx::{ms, v2, v3};", '''use crate::gfx::{ms, v2, v3};
pub fn mark(what: &str) {
    use std::io::Write;
    static F: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let mut f = F.lock().unwrap();
    if f.is_none() { *f = std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\marks.txt").ok(); }
    if let Some(f) = f.as_mut() { let _ = writeln!(f, "{t} {what}"); }
}'''),
    ("            unsafe { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); }\n            self.grow(hwnd, c, g, true);", '''            mark("timer");
            unsafe { let _ = windows::Win32::Graphics::Dwm::DwmFlush(); }
            mark("flushed");
            self.grow(hwnd, c, g, true);
            mark("growing");'''))
sub("src/dock.rs", ("    pub fn on_left_up(&mut self, x: f32, y: f32) {\n", '    pub fn on_left_up(&mut self, x: f32, y: f32) {\n        crate::morph::mark("up");\n'))
sub("src/dock/widget_strip.rs", ("    pub(super) fn widget_at(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {\n", '''    pub(super) fn widget_at(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        { let mut wr = RECT::default(); unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
          let _ = std::fs::write("D:\\\\slots.txt", self.strip.slots.iter().enumerate().map(|(i, w)| format!("{}|{}|{}|{}\\n", w.widget.id().key(), wr.left + self.layout.widget_left[i] as i32, w.state.w as i32, wr.bottom)).collect::<String>()); }
'''))

def fn(p, head, pairs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); i = s.index(head); t = s[i:]
    for a, b in pairs:
        assert a in t, (p, a); t = t.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s[:i] + t)
fn("src/menu.rs", "pub fn run_with(", [("        if !m.layout() {\n", '        crate::morph::mark("entries");\n        let laid = m.layout();\n        crate::morph::mark("laid out");\n        if !laid {\n'), ("        m.draw();\n", '        m.draw();\n        crate::morph::mark("drawn");\n'), ("    hook(true);\n", '    crate::morph::mark("shown");\n    hook(true);\n')])
for p in ("src/calendar.rs", "src/quick.rs"):
    fn(p, "\nfn open(engine", [("    let hwnd = with(|c| {\n", '    crate::morph::mark("entries");\n    let hwnd = with(|c| {\n'), ("        c.draw();\n", '        crate::morph::mark("laid out");\n        c.draw();\n        crate::morph::mark("drawn");\n'), ("    hook(true);\n", '    crate::morph::mark("shown");\n    hook(true);\n')])
