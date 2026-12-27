# Filming only: never part of the dock. Writes down where things are, so the film script can click.
import sys
os_root = sys.argv[1]
def sub(p, a, b):
    p = os_root + "/" + p
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/topbar.rs", "    fn draw(&mut self) -> Result<()> {\n", '''    fn draw(&mut self) -> Result<()> {
        {
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; let n = match *p { Part::Controls => "controls", Part::Widget(WidgetId::Stocks) => "stocks", _ => return None };
                Some(format!("{n}|{}|{}\\n{n}-left|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2, r.left, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\bar.txt", out); }
        }
''')
HEAD = "    fn draw(&self) {\n"
sub("src/quick.rs", HEAD, HEAD + '''        if self.open {
            let p = self.stage.panel();
            let lift = self.lift();
            let at = |n: &str, r: D2D_RECT_F| format!("{n}|{}|{}\\n", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + lift) as i32);
            let mut out = at("edit", self.rect(Hit::Edit));
            if self.soft {
                for (item, r, _) in self.placed() {
                    let n = match item { Item::Playing => "playing".to_string(), Item::Tile(t) => format!("t:{t:?}") };
                    out += &at(&n, self.scaled(r));
                    out += &at(&format!("g:{n}"), self.rect(Hit::Grip(item)));
                }
                if self.editing { for i in 0..self.spare_items().len() { out += &at(&format!("spare{i}"), self.rect(Hit::Spare(i))); } }
            }
            let _ = std::fs::write("D:\\\\qs.txt", out);
        }
''')
sub("src/settings.rs", "        self.layout();\n        let _ = self.prepare_pictures();\n", '''        self.layout();
        {
            let mut o = windows::Win32::Foundation::POINT::default();
            let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut o) };
            let at = |n: String, r: D2D_RECT_F, dy: f32| format!("{n}|{}|{}\\n", o.x + ((r.left + r.right) / 2.0) as i32, o.y + ((r.top + r.bottom) / 2.0 + dy) as i32);
            let mut out = String::new();
            for i in 0..PAGES.len() { out += &at(format!("nav{i}"), self.nav_rect(i), 0.0); }
            for p in &self.rows.placed {
                out += &at(p.row.key.to_string(), p.ctl, -self.navigation.scroll);
                if p.row.key == "liquid_widgets" { for k in 0..2 { out += &at(format!("pic{k}"), self.picture_rect(p.card, 2, k), -self.navigation.scroll); } }
            }
            let _ = std::fs::write("D:\\\\set.txt", out);
        }
        let _ = self.prepare_pictures();
''')

def opt(p, a, b):
    try: sub(p, a, b)
    except AssertionError: print("not patched", p, a)
opt("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let set = std::env::var("DEVS").unwrap_or_default();
        return Some(set.split(',').filter_map(|d| { let mut f = d.split(':'); let (n, p, c) = (f.next()?, f.next()?.parse().ok()?, f.next()? == "1");
            Some(Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: kind(n), hidden: false }) }).collect());
    }''')
