# Filming only: never part of the dock. Says where the icons and the bar's parts are.
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock.rs", "    fn publish_icon_spots(&self) {\n", r'''    fn publish_icon_spots(&self) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let y = (self.rows().0 + self.metrics().base / 2.0) as i32;
            let out: String = self.items.iter().enumerate().map(|(i, it)| { let cx = self.rest.centers.get(i).copied().unwrap_or(0.0); let r = self.screen_rect(at, RECT { left: cx as i32 - 2, top: y - 2, right: cx as i32 + 2, bottom: y + 2 }); format!("{}|{}|{}\n", it.name, (r.left + r.right) / 2, (r.top + r.bottom) / 2) }).collect();
            let _ = std::fs::write("D:\\icons.txt", out);
        }
''')
sub("src/topbar.rs", "    fn draw(&mut self) -> Result<()> {\n", r'''    fn draw(&mut self) -> Result<()> {
        {
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; Some(format!("{}|{}|{}\n", p.name(), (r.left + r.right) / 2, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\bar.txt", out); }
        }
''')
