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
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; let n = match *p { Part::Clock => "clock".to_string(), Part::Hidden => "hidden".to_string(), Part::Controls => "controls".to_string(), Part::Widget(id) => format!("widget:{id:?}"), _ => return None };
                Some(format!("{n}|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\bar.txt", out); }
        }
''')

sub("src/settings.rs", "    fn hit(&self, x: f32, y: f32) -> Option<Hit> {\n", '''    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        {
            let mut out: String = self.rows.tabs.iter().map(|t| format!("tab|{}|{}|{}|{}|{}\\n", t.1, t.2.left, t.2.top, t.2.right, t.2.bottom)).collect();
            for p in &self.rows.placed {
                if matches!(p.row.kind, Kind::Slider { .. }) { out += &format!("slider|{}|{}|{}|{}|{}\\n", p.row.key, p.ctl.left, p.ctl.top - self.navigation.scroll, p.ctl.right, p.ctl.bottom - self.navigation.scroll); }
                if matches!(p.row.kind, Kind::Toggle) { out += &format!("toggle|{}|{}|{}|{}|{}\\n", p.row.key, p.ctl.left, p.ctl.top - self.navigation.scroll, p.ctl.right, p.ctl.bottom - self.navigation.scroll); }
            }
            let _ = std::fs::write("D:\\\\tabs.txt", out);
        }
''')
sub("src/calendar/soft.rs", "    pub(super) fn soft_button(&self, hit: Hit) -> D2D_RECT_F {\n", '''    pub(super) fn soft_button(&self, hit: Hit) -> D2D_RECT_F {
        if matches!(hit, Hit::Note(0)) {
            let e = self.soft_button(Hit::Edit);
            let (bx, by) = self.stage.base();
            let mut w = RECT::default();
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut w) };
            let _ = std::fs::write("D:\\\\edit.txt", format!("{}|{}\\n", w.left + (bx + (e.left + e.right) / 2.0) as i32, w.top + (by + (e.top + e.bottom) / 2.0) as i32));
        }
''')
sub("src/settings.rs", "    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {\n", '''    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {
        let t = Instant::now();
        let done = self.paint_timed(part);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\paint.txt") { let _ = writeln!(f, "{:.3}|{}", t.elapsed().as_secs_f64() * 1000.0, self.motion.tab.1); }
        done
    }

    fn paint_timed(&self, part: Option<D2D_RECT_F>) -> Result<()> {
''')
