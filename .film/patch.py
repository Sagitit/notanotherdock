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

