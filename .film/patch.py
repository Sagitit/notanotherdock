# For the pictures only: the app says where its buttons are. Never committed to the app.
def sub(f, a, b):
    s = open(f, encoding="utf-8", newline="").read(); a = a.replace("\n", "\r\n") if "\r\n" in s else a
    assert s.count(a) == 1, (f, a, s.count(a)); open(f, "w", encoding="utf-8", newline="").write(s.replace(a, b))
sub("src/settings.rs", "        self.wall_follow();", "        self.wall_follow();\n        self.wall_tell();")
open("src/settings/walls.rs", "a", encoding="utf-8").write('''
impl Settings {
    pub(super) fn wall_tell(&self) {
        let mut out = String::new();
        for p in &self.rows.placed {
            if let Kind::Wall(wall @ Wall::Hero) = &p.row.kind {
                for k in 0..=PICTURE {
                    if let Some(r) = self.wall_part(wall, shifted(&p.card, -self.navigation.scroll), k) {
                        out += &format!("{k} {:.0} {:.0}\\n", (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                    }
                }
            }
            let id = match p.row.key { "wp_own" => 200, "wp_store" => 201, _ => continue };
            let r = shifted(&p.ctl, -self.navigation.scroll);
            out += &format!("{id} {:.0} {:.0}\\n", (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        }
        if !out.is_empty() {
            let _ = std::fs::write(std::env::temp_dir().join("parts.txt"), &out);
        }
    }
}
''')
