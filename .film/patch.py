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
# TEMPORARY: where the notification center's cards are on screen.
sub("src/calendar/shelf.rs", "        let mut hole = None;\n        for (t, (x, y))", '''        {
            let mut win = windows::Win32::Foundation::RECT::default();
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(at.gfx.hwnd, &mut win) };
            let (ox, oy) = self.origin(at);
            let mut out = String::new();
            for (t, (x, y)) in self.tiles.iter().zip(&spots) {
                let (w, h) = t.size.dips();
                out += &format!("{}|{}|{}\\n", t.words(), win.left + (ox + (x + w / 2.0) * s) as i32, win.top + (oy + (y + h / 2.0) * s) as i32);
            }
            let _ = std::fs::write("D:\\\\cards.txt", out);
        }
        let mut hole = None;
        for (t, (x, y))''')
