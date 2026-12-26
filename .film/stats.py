import re
def sub(p, *rs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        assert s.count(a) >= 1, (p, a); s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
# Displays that go and come back: every sync, with the file there, starts without any.
sub("src/main.rs", ("    let wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);", '''    let mut wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);
    if std::path::Path::new("D:\\\\churn.txt").exists() { wanted.clear(); }'''))
# Something to show, and where the bar's parts are.
sub("src/topbar.rs", ("        self.parts = parts;\n", '''        self.parts = parts;
        let _ = std::fs::write("D:\\\\parts.txt", self.parts.iter().map(|(p, _)| { let r = self.rect_of(*p).unwrap_or_default(); format!("{p:?}|{}|{}|{}|{}\\n", r.left, r.top, r.right, r.bottom) }).collect::<String>());
'''))
sub("src/widgets/battery.rs", ("fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) { return Some([("MX Master 3S", 78, false, Kind::Mouse), ("Keychron K2", 41, false, Kind::Keyboard), ("Arctis Nova 7", 12, false, Kind::Headset), ("DualSense", 63, true, Kind::Controller)].into_iter().take(if std::path::Path::new("D:/one.txt").exists() { 1 } else { 9 }).map(|(n, p, c, k)| Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: k, hidden: false }).collect()); }'''))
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
sub("src/quick/soft.rs", ("        let r = button(Hit::Edit)?;", '        let r = button(Hit::Edit)?;\n        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\edit.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0) as i32));           let mut t = String::new(); let mut say = |n: String, r: D2D_RECT_F| t += &format!("{n}|{}|{}|{}|{}\\n", p.left + r.left as i32, p.top + r.top as i32, p.left + r.right as i32, p.top + r.bottom as i32);           say("Power".into(), self.rect(Hit::Power)); for sl in &self.sliders { say(format!("{sl:?}"), self.line(*sl)); } for (i, x) in self.tiles.iter().enumerate() { say(format!("{x:?}"), self.rect(Hit::Tile(i))); }           let _ = std::fs::write("D:\\\\quick.txt", t); }'))

sub("src/widgets/resources.rs", ("            if let Ok(mut h) = HISTORY.lock() {", """            let mut next = next;
            { static N: AtomicUsize = AtomicUsize::new(0); let n = N.fetch_add(1, Ordering::Relaxed); next.cpu = [2.0, 3.0, 9.0, 12.0, 14.0, 8.0, 4.0, 3.0][n % 8]; next.mem = 17.0; }
            if let Ok(mut h) = HISTORY.lock() {"""))
sub("src/topbar.rs", ("            self.down.push(self.now.0);", "            { let n = self.down.len() as f64; self.now = (246_000.0 + 90_000.0 * (n * 0.9).sin(), 7_700.0); }\n            self.down.push(self.now.0);"))
sub("src/topbar.rs", ("const STEP_EVERY_S: u64 = 120", "const STEP_EVERY_S: u64 = 2"), ("const DIM_AFTER_MS: u32 = 120_000", "const DIM_AFTER_MS: u32 = 6_000"))

# Where the notification center's widgets are, on screen.
sub("src/calendar/shelf.rs", ("    pub fn tick(&mut self, at: &At, most: f32) -> bool {\n", """    pub fn tick(&mut self, at: &At, most: f32) -> bool {
        self.dbg(at);
"""), ("    pub fn holding(&self) -> bool {", """    pub fn dbg(&self, at: &At) {
        let (ox, oy) = self.origin(at); let mut f = RECT::default(); unsafe { let _ = GetWindowRect(at.gfx.hwnd, &mut f); }
        let mut t = String::new(); let mut say = |n: String, x: f32, y: f32, w: f32, h: f32| t += &format!("{n}|{}|{}|{}|{}\\n", f.left + x as i32, f.top + y as i32, f.left + (x + w * at.s) as i32, f.top + (y + h * at.s) as i32);
        for (t, (x, y)) in self.tiles.iter().zip(tile::pack(self.tiles.iter().map(|t| t.size)).0) { let (w, h) = t.size.dips(); say(t.words(), ox + x * at.s, oy + y * at.s, w, h); }
        if let Some(s) = &self.sheet { for k in Kind::ALL { for z in k.sizes() { if let Some((x, y)) = s.place(at, k, *z) { let (w, h) = z.dips(); say(format!("show {}", Tile { id: 0, kind: k, size: *z }.words()), x, y, w * super::sheet::SMALL, h * super::sheet::SMALL); } } }
            s.dbg(&mut |n, x, y, w, h| say(n, x, y, w, h)); }
        let _ = std::fs::write("D:\\\\nc.txt", t);
    }

    pub fn holding(&self) -> bool {"""))
sub("src/calendar/sheet.rs", ("    fn done(&self) -> [f32; 4] {", """    pub fn dbg(&self, say: &mut dyn FnMut(String, f32, f32, f32, f32)) {
        let s = self.frame.Size().map(|z| z.X).unwrap_or(0.0); let _ = s;
        let k = (self.panel.Size().map(|z| z.X).unwrap_or(1.0)) / self.size.0; let d = self.done();
        say("done".into(), self.place.0 + d[0] * k, self.place.1 + d[1] * k, d[2], d[3]); say("sheet".into(), self.place.0, self.place.1, self.size.0, self.size.1);
    }

    fn done(&self) -> [f32; 4] {"""))
sub("src/calendar/soft.rs", ("            let r = self.button(Hit::Edit);\n", """            let r = self.button(Hit::Edit);
            { let k = self.shift(); let _ = std::fs::write("D:\\\\nce.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + k) as i32)); }
"""))

LOG = """
pub fn dbg(what: &str) { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\calls.txt") { let t = unsafe { GetLocalTime() }; let _ = writeln!(f, "{:02}:{:02}.{:03} {what}", t.wMinute, t.wSecond, t.wMilliseconds); } }
"""
s = open("src/calendar.rs", encoding="utf8").read().replace("\r\n", "\n"); i = s.index("fn hook(on: bool) {"); s = s[:i] + LOG.strip() + "\n\n" + s[i:]
for a, b in [("            WM_ACTIVATE => {\n", '            WM_ACTIVATE => {\n                dbg(&format!("activate {}", wp.0 & 0xffff));\n'), ("            WM_CHAR => {\n", '            WM_CHAR => {\n                dbg("char");\n'), ("                if !in_zone && !in_panel {\n", '                dbg(&format!("press {pt:?} zone {in_zone} panel {in_panel}"));\n                if !in_zone && !in_panel {\n')]:
    assert a in s, a; s = s.replace(a, b, 1)
open("src/calendar.rs", "w", encoding="utf8", newline="\n").write(s)
sub("src/calendar/soft.rs", ("        if self.through.replace(on) == on {\n            return;\n        }", '        if self.through.replace(on) == on {\n            return;\n        }\n        super::dbg(&format!("through {on}"));'), ("pub(super) fn widget_menu(lp: LPARAM) {\n", 'pub(super) fn widget_menu(lp: LPARAM) {\n    super::dbg("widget menu");\n'), ("    let picked = crate::menu::drop_down(&engine, hwnd, entries, anchor, 190.0);", '    let picked = crate::menu::drop_down(&engine, hwnd, entries, anchor, 190.0); super::dbg(&format!("picked {picked:?}"));'), ("pub(super) fn answer(ask: Ask) {\n", 'pub(super) fn answer(ask: Ask) {\n    super::dbg(&format!("{ask:?}"));\n'))

sub("src/dock/widget_strip.rs", ("        self.apply(mouse);\n", """        self.apply(mouse);
        { let mut wr = RECT::default(); unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); } let g = self.glass_rect();
          let t: String = self.strip.slots.iter().enumerate().map(|(i, w)| { let l = self.layout.widget_left.get(i).copied().unwrap_or(0.0); format!("{}|{}|{}|{}|{}|{:.0}|{:.0}\\n", w.widget.id().key(), wr.left + l as i32, g.top, wr.left + (l + w.state.w) as i32, g.bottom, w.state.min, w.state.max) }).collect();
          if wr.right > 0 { let _ = std::fs::write("D:\\\\slots.txt", t); } }
"""))
sub("src/widgets/steam.rs", ("        !self.downloads.is_empty()", """        if !cfg!(test) { self.downloads = vec![Download { id: 1, name: "Ubuntu 24.04 desktop.iso".into(), phase: Phase::Downloading, frac: 0.64, done: 3_700_000_000, total: 5_800_000_000, icon: None, badge: None, speed: 12_400_000, app: String::new(), folder: None }]; }
        !self.downloads.is_empty()"""))
