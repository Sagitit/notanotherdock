# Filming only: writes down where the buttons are, and each picture of a pulled one with its time.
p = "src/quick.rs"
s = open(p, encoding="utf8").read().replace("\r\n", "\n")
def sub(a, b):
    global s
    assert s.count(a) == 1, (s.count(a), a); s = s.replace(a, b)
sub("    fn draw(&self) {\n", '''    fn note_places(&self) {
        if !self.open || self.soft { return; }
        let p = self.stage.panel();
        let rtl = crate::gfx::is_mirrored(self.hwnd);
        let lift = self.lift();
        let at = |n: &str, r: D2D_RECT_F| format!("{n}|{}|{}\\n", windows_grid::screen_x(p, (r.left + r.right) / 2.0, rtl) as i32, p.top + ((r.top + r.bottom) / 2.0 + lift) as i32);
        let mut out = at("edit", self.rect(Hit::Edit));
        out += &format!("panel|{}|{}\\nsize|{}|{}\\n", p.left, p.top, p.right - p.left, p.bottom - p.top);
        for (item, r, size) in self.win_grid() {
            if let Item::Tile(t) = item {
                out += &at(&format!("t:{t:?}"), self.scaled(r));
                out += &at(&format!("g:{t:?}"), self.scaled(soft::grip(r)));
                out += &format!("s:{t:?}|{size:?}|0\\n");
            }
        }
        let _ = std::fs::write("D:\\\\qs.txt", out);
    }

    fn draw(&self) {
        self.note_places();
''')
a = "        self.paint_on(&self.held_surface, true, Some((hit, tile, r)))?;\n"
sub(a, "        let t0 = std::time::Instant::now();\n" + a + '''        { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("D:/held.txt") { let _ = writeln!(f, "{} {:.1} {:.1} {} {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis(), (r.right - r.left) / self.s, (r.bottom - r.top) / self.s, t0.elapsed().as_micros(), if self.resizing.is_some() { "pull" } else { "glide" }); } }
''')
open(p, "w", encoding="utf8", newline="\n").write(s)
p = "src/dock/tray.rs"
s = open(p, encoding="utf8").read().replace("\r\n", "\n")
sub("    pub fn on_status_timer(&mut self) {\n", '''    pub fn on_status_timer(&mut self) {
        for i in 0..12 {
            if matches!(self.zone_kind(i), Some(Zone::System)) {
                let (z, top) = self.zone_screen_rect(i);
                let _ = std::fs::write("D:\\\\bar.txt", format!("controls|{}|{}\\n", (z.left + z.right) / 2, (z.top + z.bottom) / 2));
                let _ = std::fs::write("D:\\\\top.txt", format!("{top}"));
            }
        }
''')
open(p, "w", encoding="utf8", newline="\n").write(s)
