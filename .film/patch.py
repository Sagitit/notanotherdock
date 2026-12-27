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
HEAD = "    fn render(&self) {\n"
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
            } else {
                for (i, t) in self.visible_tiles() {
                    out += &at(&format!("t:{t:?}"), self.rect(Hit::Tile(i)));
                    out += &at(&format!("g:t:{t:?}"), self.rect(Hit::Grip(Item::Tile(t))));
                }
            }
            out += &format!("state|{}|{}\n", self.editing as u8, p.top);
            let _ = std::fs::write("D:\\\\qs.txt", out);
        }
''')


def note(expr):
    return 'let _ = std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\t.txt").and_then(|mut f| std::io::Write::write_fmt(&mut f, format_args!(' + expr + ')));'
NOW = 'std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()'
# Two more sliders, as tall as the two brightness sliders of a PC with two displays.
sub("src/quick.rs", "        if self.opts.volume {\n", "        v.push(Slider::Volume);\n        v.push(Slider::Volume);\n        if self.opts.volume {\n")
sub("src/quick.rs", "    fn on_frame(&mut self) {\n", "    fn on_frame(&mut self) {\n        let t0 = std::time::Instant::now();\n        let busy = (self.edit_anim.is_some(), self.move_anim.is_some());\n        self.on_frame_();\n        if self.open { let p = self.stage.panel(); " + note('"panel {} {} {} {} e{} r{}\\n", ' + NOW + ', p.top, p.bottom, self.s, self.editing as u8, self.resizing.is_some() as u8') + " }\n        if busy.0 || busy.1 { " + note('"frame {} edit={} move={} took={}\\n", ' + NOW + ', busy.0 as u8, busy.1 as u8, t0.elapsed().as_millis()') + " }\n    }\n\n    fn on_frame_(&mut self) {\n")
sub("src/quick.rs", "    fn toggle_editing(&mut self) {\n", "    fn toggle_editing(&mut self) {\n        " + note('"toggle {}\\n", ' + NOW) + "\n")
sub("src/gfx.rs", "        let c = &gfx.compositor;\n        let s = f32::from_bits(self.look.3);\n        let r = piece.round;\n", "        " + note('"make {} {}\\n", ' + NOW + ', piece.round') + "\n        let c = &gfx.compositor;\n        let s = f32::from_bits(self.look.3);\n        let r = piece.round;\n")
# Where the dock's network and sound pill is, which opens the control center.
sub("src/dock/tray.rs", "        self.draw_status_now();\n        self.place_lenses();\n", """        self.draw_status_now();
        self.place_lenses();
        for i in 0..self.status.as_ref().map_or(0, |s| s.zones.len()) {
            if let Some(Zone::System) = self.zone_kind(i) {
                let r = self.zone_screen_rect(i).0;
                let _ = std::fs::write("D:\\\\bar.txt", format!("controls|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2));
            }
        }
""")

sub("src/quick.rs", "pub fn close() {\n", "pub fn close() {\n    " + note('"close {}\\n", ' + NOW) + "\n")
sub("src/quick.rs", "        c.editing = false;\n", "        " + note('"open {}\\n", ' + NOW) + "\n        c.editing = false;\n")
sub("src/quick.rs", "                self.toggle_editing();\n", "                " + note('"clicked-edit {} {:?}\\n", ' + NOW + ', std::backtrace::Backtrace::disabled().status()') + "\n                self.toggle_editing();\n")
