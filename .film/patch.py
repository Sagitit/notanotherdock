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
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; let n = match *p { Part::Clock => "clock".to_string(), Part::Controls => "controls".to_string(), Part::Widget(id) => format!("widget:{id:?}"), _ => return None };
                Some(format!("{n}|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\bar.txt", out); }
        }
''')

# Filming only: the notification center opens already being edited when D:\\edit.txt is there.
sub("src/calendar.rs", "        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);\n        c.hwnd\n", "        c.stage.grow(c.hwnd, &c.gfx.compositor, &c.glass(), true);\n        if std::path::Path::new(\"D:\\\\edit.txt\").exists() { c.edit(true); }\n        c.hwnd\n")

# Filming only: where a menu's items and the notification center's cards are on screen.
sub("src/menu.rs", "    fn draw(&self) {\n", """    fn draw(&self) {
        {
            let (placed, _) = self.placed(false);
            let (f, b) = (self.stage.frame(), self.stage.base());
            let x = f.left + (b.0 + self.w / 2.0 * self.s) as i32;
            let out: String = placed.iter().zip(&self.rows).filter_map(|(p, r)| match entry_at(&self.entries, r.at) {
                Some(Entry::Item { text, .. }) => Some(format!("{text}|{x}|{}\\n", f.top + (b.1 + (self.panel_top() + p.top - self.scroll + r.h / 2.0) * self.s) as i32)),
                _ => None,
            }).collect();
            let _ = std::fs::write("D:\\\\menu.txt", out);
        }
""")
sub("src/calendar/soft.rs", "        let at = at(&self.gfx, &self.dwrite, &self.stage, self.s, self.win_h, self.under);\n        f(&mut self.shelf, &at)\n", """        let at = at(&self.gfx, &self.dwrite, &self.stage, self.s, self.win_h, self.under);
        let done = f(&mut self.shelf, &at);
        let fr = self.stage.frame();
        let _ = std::fs::write("D:\\\\cards.txt", self.shelf.film(&at, fr.left, fr.top));
        done
""")
sub("src/calendar/shelf.rs", "    fn origin(&self, at: &At) -> (f32, f32) {\n", """    pub fn film(&self, at: &At, left: i32, top: i32) -> String {
        let (ox, oy) = self.origin(at);
        let spots = tile::pack(self.tiles.iter().map(|t| t.size)).0;
        self.tiles.iter().zip(&spots).map(|(t, (l, u))| { let (w, h) = t.size.dips(); format!("{}|{}|{}\\n", t.words(), left + (ox + (l + w / 2.0) * at.s) as i32, top + (oy + (u + h / 2.0) * at.s) as i32) }).collect()
    }

    fn origin(&self, at: &At) -> (f32, f32) {
""")

# Filming only: what a dock widget's menu answered, and what became of the save.
sub("src/dock/widget_strip.rs", "        MENU_WIDGET.with(|m| m.set(None));\n        match picked {\n", "        MENU_WIDGET.with(|m| m.set(None));\n        { let disk = std::fs::read_to_string(crate::config::config_path()).ok(); println!(\"picked {picked:?} same {}\", disk.as_deref() == Some(self.cfg_text.as_str())); let _ = std::fs::write(\"D:\\\\picked.txt\", format!(\"picked {picked:?} disk_is_mine {}\", disk.as_deref() == Some(self.cfg_text.as_str()))); }\n        match picked {\n")
sub("src/dock/widget_strip.rs", "                if self.edit_config(|c| crate::widgets::move_widget(c, id, true)) {\n", "                let moved = self.edit_config(|c| crate::widgets::move_widget(c, id, true));\n                let _ = std::fs::write(\"D:\\\\moved.txt\", format!(\"moved {moved} enabled {}\", crate::widgets::enabled(&self.cfg, id)));\n                if moved {\n")
