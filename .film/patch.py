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
            if let Kind::Wall(wall @ Wall::Chips(chips)) = &p.row.kind {
                for k in 0..chips.len() {
                    if let Some(r) = self.wall_part(wall, shifted(&p.card, -self.navigation.scroll), k) {
                        out += &format!("{} {:.0} {:.0}\\n", 300 + k, (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                    }
                }
            }
            if let Kind::Wall(wall @ Wall::Tiles(ids)) = &p.row.kind {
                for (k, id) in ids.iter().enumerate() {
                    if let Some(r) = self.wall_part(wall, shifted(&p.card, -self.navigation.scroll), k) {
                        out += &format!("t:{id} {:.0} {:.0}\\n", (r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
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
sub("src/settings.rs", "        let by = from - self.navigation.scroll;\n", "        self.wall_tell();\n        let by = from - self.navigation.scroll;\n")
open("src/wallpapers.rs", "a", encoding="utf-8").write('''
#[cfg(test)]
mod every_real_file {
    use super::*;
    #[test]
    #[ignore]
    fn opens_in_windows() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let items = fetch_list().unwrap();
        let mut seen = std::collections::BTreeSet::new();
        let mut bad = 0;
        for url in items.iter().filter_map(|i| i.days.clone()).filter(|u| seen.insert(u.clone())) {
            let started = Instant::now();
            let bytes = match crate::days::download(&url) { Ok(b) => b, Err(e) => { println!("REAL FAIL {url} {e}"); bad += 1; continue } };
            let got = started.elapsed().as_millis();
            let started = Instant::now();
            match keep(&bytes, "x".into()) {
                Ok(own) => {
                    let count = open_picture(&bytes).unwrap().FrameCount().unwrap();
                    let frames = (0..count).filter(|&f| cut(&bytes, f, 320, 180, |_| [0.0, 0.0, 320.0, 180.0]).is_ok()).count();
                    let opened = started.elapsed().as_millis();
                    let started = Instant::now();
                    cut(&bytes, 0, 1920, 1080, |_| [0.0, 0.0, 1920.0, 1080.0]).unwrap();
                    println!("REAL {url} {} bytes, got {got} ms, {count} pictures, {frames} open, checked {opened} ms, one screen {} ms, {:?} {:?}", bytes.len(), started.elapsed().as_millis(), own.size, own.plan);
                }
                Err(_) => { println!("REAL FAIL {url} not opened"); bad += 1; }
            }
        }
        println!("REAL total {} of {} items, {} files, {bad} failed", items.iter().filter(|i| i.days.is_some()).count(), items.len(), seen.len());
        assert_eq!(bad, 0);
    }
}
''')
