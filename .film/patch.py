def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock.rs", "    fn publish_icon_spots(&self) {\n", '''    fn publish_icon_spots(&self) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let m = self.metrics();
            let y = at.top + (self.rows().0 + m.base / 2.0) as i32;
            let mut out: String = self.items.iter().zip(&self.rest.centers).map(|(it, x)| format!("item|{}|{}|{}\\n", it.name, at.left + *x as i32, y)).collect();
            for i in 0..12 {
                if self.status.as_ref().is_some_and(|s| i < s.zones.len()) {
                    out += &format!("zone|{}|{}|{}\\n", i, at.left + self.zone_center(i) as i32, y);
                }
            }
            for (s, x) in self.strip.slots.iter().zip(&self.layout.widget_left) {
                out += &format!("widget|{:?}|{}|{}\\n", s.widget.id(), at.left + (*x + s.state.w / 2.0) as i32, y);
            }
            let _ = std::fs::write("D:\\\\spots.txt", out);
        }
''')
sub("src/topbar.rs", "    fn draw(&mut self) -> Result<()> {\n", '''    fn draw(&mut self) -> Result<()> {
        {
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; let n = match *p { Part::Clock => "clock", Part::Controls => "controls", Part::Widget(_) => "widget", _ => return None };
                Some(format!("{n}|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\bar.txt", out); }
        }
''')

# Filming only: the notification center opens already being edited when D:\\edit.txt is there.
sub("src/calendar.rs", "        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);\n        c.hwnd\n", "        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);\n        if std::path::Path::new(\"D:\\\\edit.txt\").exists() { c.edit(true); }\n        c.hwnd\n")
