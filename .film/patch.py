# Filming only: never part of the dock. Makes up notifications and writes down where things are.
import sys
def sub(p, a, b):
    p = sys.argv[1] + "/" + p
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
FAKE = '''(1..=3).map(|i| Note { id: i, app: format!("App {i}"), title: format!("Notification number {i}"), body: "Words that are long enough to run across the whole card".into(), when: "now".into(), ..Default::default() }).collect::<Vec<Note>>()'''
sub("src/calendar.rs", "let Some(result) = crate::notes::take() else { return };", "let _ = crate::notes::take(); let result: Option<Vec<Note>> = Some(" + FAKE + ");")
sub("src/calendar.rs", "            notes: Vec::new(),\n", "            notes: " + FAKE + ",\n")
sub("src/calendar.rs", "    fn draw(&self) {\n", '''    fn draw(&self) {
        if self.open {
            let p = self.stage.panel();
            let out: String = self.card_layout().iter().map(|(i, r, _)| format!("note{i}|{}|{}\\n", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + self.shift()) as i32)).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\cal.txt", out); }
        }
''')
sub("src/dock/tray.rs", "        self.place_lenses();\n    }\n", '''        self.place_lenses();
        let mut out = String::new();
        if let Some(i) = (0..16).find(|&i| matches!(self.zone_kind(i), Some(Zone::Clock))) {
            let (z, _) = self.zone_screen_rect(i);
            out += &format!("clock|{}|{}\\n", (z.left + z.right) / 2, (z.top + z.bottom) / 2);
        }
        let mut w = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut w) };
        let m = self.metrics();
        let y = self.rows().0 + m.base / 2.0;
        let xs: Vec<i32> = (0..self.win_w as i32).step_by(4).filter(|&x| self.hit(x as f32, y) == Some(2)).collect();
        if !xs.is_empty() { out += &format!("app|{}|{}\\n", w.left + xs[xs.len() / 2], w.top + y as i32); }
        let _ = std::fs::write("D:\\\\dock.txt", out);
    }
''')
