import os
def sub(p, *rs):
    if os.environ.get("OLD") and p not in ("src/widgets/battery.rs", "src/widgets/usage.rs", "src/widgets/music.rs"): return
    if not os.path.exists(p): print("STATS no file", p); return
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        if s.count(a) < 1:
            if os.environ.get("OLD"): print("STATS skipped", p, a[:60]); continue
            raise SystemExit(f"not found {p}: {a}")
        s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
# Displays that go and come back: every sync, with the file there, starts without any.
sub("src/main.rs", ("    let wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);", '''    let mut wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);
    if std::path::Path::new("D:\\\\churn.txt").exists() { wanted.clear(); }'''))
# Something to show, and where the bar's parts are.
sub("src/topbar.rs", ("        self.parts = parts;\n", '''        self.parts = parts;
        let _ = std::fs::write("D:\\\\parts.txt", self.parts.iter().map(|(p, _)| { let r = self.rect_of(*p).unwrap_or_default(); format!("{p:?}|{}|{}|{}|{}\\n", r.left, r.top, r.right, r.bottom) }).collect::<String>());
'''))
sub("src/widgets/battery.rs", ("fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) { return Some([("MX Master 3S", 78, false, Kind::Mouse), ("Keychron K2", 41, false, Kind::Keyboard), ("Arctis Nova 7", 12, false, Kind::Headset), ("DualSense", 63, true, Kind::Controller)].into_iter().map(|(n, p, c, k)| Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: k, hidden: false }).collect()); }'''))
sub("src/widgets/usage.rs", ("        self.reading = self.source.lock().unwrap_or_else(|e| e.into_inner()).clone();", '''        self.reading = Reading::Ready(super::usage_data::Snapshot { observed_at: unix_now() - 60, windows: vec![UsageWindow { minutes: Some(300), used: 34.0, resets_at: Some(unix_now() + 7300) }, UsageWindow { minutes: Some(10080), used: 81.0, resets_at: Some(unix_now() + 250000) }] });'''))
sub("src/widgets/music.rs", ("        let Some(now) = crate::media::current() else { return false };", '''        static AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let art = (0..96 * 96).flat_map(|i| { let (x, y) = (i % 96, i / 96); [(60 + y) as u8, (40 + x / 2) as u8, (230 - y) as u8, 255u8] }).collect::<Vec<u8>>();
        let mut now = Now::default(); now.title = "Midnight Drive".into(); now.artist = "The Quiet Hours".into(); now.playing = true; now.can_prev = true; now.can_next = true; now.can_toggle = true; now.position = 63.0; now.length = 214.0; now.at = Some(*AT.get_or_init(std::time::Instant::now)); now.art = Some(std::sync::Arc::new((art, 96u32, 96u32)));'''))
sub("src/notes.rs", ("fn read() -> Result<Option<Vec<Note>>> {", '''fn read() -> Result<Option<Vec<Note>>> {
    let ago = |m: i64| { let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() }; (((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64) - m * 600_000_000 };
    let there = |n: &Note| !DBG_GONE.lock().unwrap().contains(&n.id);
    if !cfg!(test) { return Ok(Some(vec![
        Note { id: 1, app: "Messages".into(), aumid: "a".into(), title: "Lina".into(), body: "Are we still on for dinner at eight? I can book the place by the river.".into(), when: "4:44 PM".into(), time: ago(32), icon: None },
        Note { id: 2, app: "Messages".into(), aumid: "a".into(), title: "Omar".into(), body: "Sent you the photos".into(), when: "4:02 PM".into(), time: ago(74), icon: None },
        Note { id: 3, app: "Calendar".into(), aumid: "b".into(), title: "Team call in 15 minutes".into(), body: "Room 2, or join online".into(), when: "3:45 PM".into(), time: ago(190), icon: None }].into_iter().filter(there).collect())); }'''),
    ("pub fn count() -> usize {", "pub fn count() -> usize {\n    if !cfg!(test) { return 3 - DBG_GONE.lock().unwrap().len(); }"), ("pub fn count() -> usize {", "static DBG_GONE: Mutex<Vec<u32>> = Mutex::new(Vec::new());\npub fn count() -> usize {"),
 ("    enqueue(CalendarJob::Remove(ids.to_vec()));", "    DBG_GONE.lock().unwrap().extend(ids);\n    enqueue(CalendarJob::Remove(ids.to_vec()));"))

sub("src/media.rs", ("pub fn current() -> Option<Now> {", "pub fn current() -> Option<Now> {\n    if !cfg!(test) && std::path::Path::new(\"D:\\\\song.txt\").exists() { let art = (0..96 * 96).flat_map(|i| { let (x, y) = (i % 96, i / 96); [(60 + y) as u8, (40 + x / 2) as u8, (230 - y) as u8, 255u8] }).collect::<Vec<u8>>(); let mut now = Now::default(); now.title = \"Midnight Drive\".into(); now.artist = \"The Quiet Hours\".into(); now.playing = true; now.can_prev = true; now.can_next = true; now.can_toggle = true; now.art = Some(Arc::new((art, 96u32, 96u32))); return Some(now); }"))
sub("src/quick/soft.rs", ("        let r = button(Hit::Edit)?;", '        let r = button(Hit::Edit)?;\n        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\edit.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0) as i32)); }'))

sub("src/widgets/resources.rs", ("            if let Ok(mut h) = HISTORY.lock() {", """            let mut next = next;
            { static N: AtomicUsize = AtomicUsize::new(0); let n = N.fetch_add(1, Ordering::Relaxed); next.cpu = [2.0, 3.0, 9.0, 12.0, 14.0, 8.0, 4.0, 3.0][n % 8]; next.mem = 17.0; }
            if let Ok(mut h) = HISTORY.lock() {"""))
sub("src/topbar.rs", ("            self.down.push(self.now.0);", "            { let n = self.down.len() as f64; self.now = (246_000.0 + 90_000.0 * (n * 0.9).sin(), 7_700.0); }\n            self.down.push(self.now.0);"))
sub("src/topbar.rs", ("const STEP_EVERY_S: u64 = 120", "const STEP_EVERY_S: u64 = 2"), ("const DIM_AFTER_MS: u32 = 120_000", "const DIM_AFTER_MS: u32 = 6_000"))

# ---- The tester's probes: where things are on screen, so a script can find them like a person does.
sub("src/topbar.rs", ('        let _ = std::fs::write("D:\\\\parts.txt"', '        let _ = std::fs::write(format!("D:\\\\parts_{}.txt", self.monitor.left), self.parts.iter().map(|(p, _)| { let r = self.rect_of(*p).unwrap_or_default(); format!("{p:?}|{}|{}|{}|{}\\n", r.left, r.top, r.right, r.bottom) }).collect::<String>());\n        let _ = std::fs::write("D:\\\\parts.txt"'))
sub("src/settings.rs", ("    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {\n", '''    fn paint(&self, part: Option<D2D_RECT_F>) -> Result<()> {
        {
            let mut t = String::new();
            let y = self.navigation.scroll;
            for i in 0..PAGES.len() { let r = self.nav_rect(i); t += &format!("nav|{i}|{}|{}|{}|{}|\\n", r.left, r.top, r.right, r.bottom); }
            for (i, n, r) in &self.rows.tabs { t += &format!("tab|{n}|{}|{}|{}|{}|{i}\\n", r.left, r.top - y, r.right, r.bottom - y); }
            for p in &self.rows.placed {
                let k = match &p.row.kind { Kind::Toggle => "toggle".into(), Kind::Slider { .. } => "slider".into(), Kind::Choice(o) => format!("choice:{}", o.iter().map(|o| o.0.as_str()).collect::<Vec<_>>().join(",")), Kind::Button(_) => "button".into(), Kind::Text(_) => "text".into(), Kind::Note => "note".into(), Kind::Open { .. } => "open".into(), Kind::Jump { .. } => "jump".into() };
                t += &format!("row|{}|{}|{}|{}|{}|{k}|{}\\n", p.row.key, p.ctl.left, p.ctl.top - y, p.ctl.right, p.ctl.bottom - y, p.row.enabled);
            }
            let _ = std::fs::write("D:\\\\set.txt", t);
        }
'''))
sub("src/menu.rs", ("    fn paint(&self) -> Result<()> {\n", '''    fn paint(&self) -> Result<()> {
        {
            let mut t = String::new();
            let (placed, _) = self.placed(true);
            for (r, p) in self.rows.iter().zip(&placed) {
                let (l, rr) = r.bounds(self.w, self.steps().pad);
                let name = match self.entry(r.at) { Some(Entry::Item { text, enabled, .. }) => format!("item:{text}:{enabled}"), Some(Entry::Source { title, on, .. }) => format!("source:{title}:{on}"), Some(Entry::Footer { text, .. }) => format!("footer:{text}"), Some(Entry::Header(h)) => format!("header:{h}"), Some(Entry::Group { text, .. }) => format!("group:{text}"), Some(Entry::Card { id, .. }) => format!("card:{id:?}"), Some(Entry::Button { id, .. }) => format!("button:{id}"), Some(Entry::Spot(_)) => "spot".into(), Some(Entry::Separator) => "sep".into(), Some(Entry::Panel(_)) => "panel".into(), Some(Entry::Rich { title, .. }) => format!("rich:{title}"), Some(_) => "other".into(), None => "?".into() };
                let (x, y) = (self.win.0 as f32, self.win.1 as f32 + self.shown_px.0.max(0) as f32);
                t += &format!("{name}|{}|{}|{}|{}\\n", x + l * self.s, y + (p.top - self.scroll) * self.s, x + rr * self.s, y + (p.top + r.h - self.scroll) * self.s);
            }
            let _ = std::fs::write("D:\\\\menu.txt", t);
        }
'''))
sub("src/dock/tray.rs", ("        self.publish_tray_spots();\n    }\n", '''        self.publish_tray_spots();
        {
            let mut t = String::new();
            for i in 0..self.status.as_ref().map_or(0, |s| s.zones.len()) {
                let r = self.zone_screen_rect(i).0;
                let k = match self.zone_kind(i) { Some(Zone::Overflow) => "Hidden".into(), Some(Zone::Tray(k)) => format!("Tray {k}"), Some(Zone::Language) => "Language".into(), Some(Zone::System) => "System".into(), Some(Zone::Clock) => "Clock".to_string(), None => "?".into() };
                t += &format!("{}|{}|{}|{}|{}\\n", k.replace('|', "/"), r.left, r.top, r.right, r.bottom);
            }
            let mut wr = RECT::default();
            unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
            for (w, l) in self.strip.slots.iter().zip(&self.rest.widget_left) { let r = if l.is_finite() { l + w.state.w } else { 0.0 }; t += &format!("Widget {}|{}|{}|{}|{}\\n", w.widget.id().key(), wr.left + *l as i32, wr.bottom - 60, wr.left + r as i32, wr.bottom); }
            t += &format!("Apps|{}|{}|{}|{}\\n", wr.left + self.rest.left as i32, wr.bottom - 60, wr.left + self.rest.right as i32, wr.bottom);
            let _ = std::fs::write("D:\\\\zones.txt", t);
        }
    }
'''))
sub("src/quick.rs", ("        all.into_iter().find(|&h| inside(self.rect(h)))", '''        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\hits.txt", all.iter().map(|h| { let r = self.rect(*h); format!("{h:?}|{}|{}|{}|{}\\n", p.left + r.left as i32, p.top + r.top as i32, p.left + r.right as i32, p.top + r.bottom as i32) }).collect::<String>() + &format!("panel|{}|{}|{}|{}\\n", p.left, p.top, p.right, p.bottom)); }
        all.into_iter().find(|&h| inside(self.rect(h)))'''))
sub("src/calendar.rs", ("        self.hits().into_iter().find(|&h| inside(self.button(h)))", '''        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\hits.txt", self.hits().iter().map(|h| { let r = self.button(*h); format!("{h:?}|{}|{}|{}|{}\\n", p.left + r.left as i32, p.top + r.top as i32, p.left + r.right as i32, p.top + r.bottom as i32) }).collect::<String>() + &format!("panel|{}|{}|{}|{}\\n", p.left, p.top, p.right, p.bottom)); }
        self.hits().into_iter().find(|&h| inside(self.button(h)))'''))
import re, glob
for f_ in glob.glob('src/dock/*.rs') + ['src/dock.rs']:
    t_ = open(f_, encoding='utf-8').read(); m_ = re.search(r'fn on_status_timer\(&mut self\)[^{]*\{\n', t_)
    if m_ and not os.environ.get('OLD'): open(f_, 'w', encoding='utf-8', newline='').write(t_[:m_.end()] + '        self.publish_tray_spots();\n' + t_[m_.end():])
if not os.environ.get("OLD"): sub("src/dock/widget_strip.rs", ("            self.set_hover_region();\n        }\n        self.sharpen_status();\n", "            self.set_hover_region();\n        }\n        self.sharpen_status();\n        self.publish_tray_spots();\n"))

if not os.environ.get("OLD"):
    sub("src/net.rs", ('cfg!(feature = "update-test")', 'true'))
    sub("src/calendar/shelf.rs", ("    pub fn tick(&mut self, at: &At, most: f32) -> bool {\n", """    pub fn tick(&mut self, at: &At, most: f32) -> bool {
        self.dbg(at);
"""), ("    pub fn holding(&self) -> bool {", """    pub fn dbg(&self, at: &At) {
        let (ox, oy) = self.origin(at); let mut f = RECT::default(); unsafe { let _ = GetWindowRect(at.gfx.hwnd, &mut f); }
        let mut t = String::new(); let mut say = |n: String, x: f32, y: f32, w: f32, h: f32| t += &format!("{n}|{}|{}|{}|{}\\n", f.left + x as i32, f.top + y as i32, f.left + (x + w * at.s) as i32, f.top + (y + h * at.s) as i32);
        for (t, (x, y)) in self.tiles.iter().zip(tile::pack(self.tiles.iter().map(|t| t.size)).0) { let (w, h) = t.size.dips(); say(format!("card {}", t.words()), ox + x * at.s, oy + y * at.s, w, h); }
        if let Some(s) = &self.sheet { for k in Kind::ALL { for z in k.sizes() { if let Some((x, y)) = s.place(at, k, *z) { let (w, h) = z.dips(); say(format!("show {}", Tile { id: 0, kind: k, size: *z }.words()), x, y, w * super::sheet::SMALL, h * super::sheet::SMALL); } } }
            s.dbg(&mut |n, x, y, w, h| say(n, x, y, w, h)); }
        say("panel".into(), at.base.0, at.base.1, (at.win.0 - at.base.0) / at.s, (at.foot - at.base.1) / at.s);
        let _ = std::fs::write("D:\\\\nc.txt", t);
        let mut t = String::new();
        if let Some(a) = &self.facts.agenda { t += &format!("why|{:?}\\n", a.why); for (d, l) in [("today", &a.today), ("tomorrow", &a.tomorrow)] { for p in l { t += &format!("{d}|{}|{}\\n", p.title, p.time); } } }
        let _ = std::fs::write("D:\\\\agenda.txt", t);
    }

    pub fn holding(&self) -> bool {"""))
    sub("src/calendar/sheet.rs", ("    fn done(&self) -> [f32; 4] {", """    pub fn dbg(&self, say: &mut dyn FnMut(String, f32, f32, f32, f32)) {
        let k = (self.panel.Size().map(|z| z.X).unwrap_or(1.0)) / self.size.0; let d = self.done();
        say("done".into(), self.place.0 + d[0] * k, self.place.1 + d[1] * k, d[2], d[3]); say("sheet".into(), self.place.0, self.place.1, self.size.0, self.size.1);
    }

    fn done(&self) -> [f32; 4] {"""))
    sub("src/calendar/soft.rs", ("            let r = self.button(Hit::Edit);\n", """            let r = self.button(Hit::Edit);
            { let k = self.shift(); let _ = std::fs::write("D:\\\\nce.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + k) as i32)); }
"""))
