import sys
def sub(f, a, b):
    s = open(f, encoding="utf-8", newline="").read(); a = a.replace("\n", "\r\n") if "\r\n" in s else a
    assert s.count(a) == 1, (f, a, s.count(a)); open(f, "w", encoding="utf-8", newline="").write(s.replace(a, b))
root, new = sys.argv[1], len(sys.argv) > 2
s = root + "/src/settings.rs"
for name, head in [("layout", "    fn layout(&mut self) {"), ("draw", "    fn draw(&mut self) {"), ("tick", "    fn tick(&mut self) {"), ("hit", "    fn hit(&self, x: f32, y: f32) -> Option<Hit> {")]:
    sub(s, head + "\n", head + '\n        let _t = Timed("' + name + '", std::time::Instant::now());\n')
sub(s, "    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {", '    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {\n        let _t = Timed("paint", std::time::Instant::now());')
text = open(s, encoding="utf-8", newline="").read()
text += '''
struct Timed(&'static str, std::time::Instant);
impl Drop for Timed {
    fn drop(&mut self) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("times.txt")) {
            let _ = writeln!(f, "{} {:.2}", self.0, self.1.elapsed().as_secs_f64() * 1000.0);
        }
    }
}
'''
open(s, "w", encoding="utf-8", newline="").write(text)
if new:
    # Where the big picture's parts are, for clicking; and two made-up screens when asked.
    sub(s, "        self.wall_follow();", "        self.wall_follow();\n        self.wall_tell();")
    w = root + "/src/settings/walls.rs"
    open(w, "a", encoding="utf-8").write('''
impl Settings {
    pub(super) fn wall_tell(&self) {
        let mut out = String::new();
        for p in &self.rows.placed {
            if let Kind::Wall(wall @ Wall::Hero) = &p.row.kind {
                for k in 0..=PICTURE {
                    if let Some(r) = self.wall_part(wall, shifted(&p.card, -self.navigation.scroll), k) {
                        out += &format!("{k} {:.0} {:.0}\\n", (r.left + r.right) / 2.0 * self.s / self.s, (r.top + r.bottom) / 2.0);
                    }
                }
                let _ = std::fs::write(std::env::temp_dir().join("parts.txt"), &out);
            }
        }
    }
}
''')
    f = root + "/src/wallpapers.rs"
    sub(f, "    let names = screens();\n    let displays: Vec<Area> = crate::dock::list_displays().iter().map(|d| area(&d.rect)).collect();\n",
        '    let mut names = screens();\n    let mut displays: Vec<Area> = crate::dock::list_displays().iter().map(|d| area(&d.rect)).collect();\n    if std::env::var_os("FAKE_SCREENS").is_some() {\n        displays = vec![[0.0, 0.0, 1080.0, 1920.0], [1080.0, 420.0, 1920.0, 1080.0]];\n        names = vec![Screen { name: "Screen 1 (tall)".into() }, Screen { name: "Screen 2".into() }];\n    }\n')
