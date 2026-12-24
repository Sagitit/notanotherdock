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
sub("src/quick/soft.rs", ("        let r = button(Hit::Edit)?;", '        let r = button(Hit::Edit)?;\n        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\edit.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0) as i32));           let mut t = String::new(); let mut say = |n: String, r: D2D_RECT_F| t += &format!("{n}|{}|{}|{}|{}\\n", p.left + r.left as i32, p.top + r.top as i32, p.left + r.right as i32, p.top + r.bottom as i32);           say("Power".into(), self.rect(Hit::Power)); for sl in &self.sliders { say(format!("{sl:?}"), self.line(*sl)); } for (i, x) in self.tiles.iter().enumerate() { say(format!("{x:?}"), self.rect(Hit::Tile(i))); }           let _ = std::fs::write("D:\\\\quick.txt", t); }'))

sub("src/widgets/resources.rs", ("            if let Ok(mut h) = HISTORY.lock() {", """            let mut next = next;
            { static N: AtomicUsize = AtomicUsize::new(0); let n = N.fetch_add(1, Ordering::Relaxed); next.cpu = [2.0, 3.0, 9.0, 12.0, 14.0, 8.0, 4.0, 3.0][n % 8]; next.mem = 17.0; }
            if let Ok(mut h) = HISTORY.lock() {"""))
sub("src/topbar.rs", ("            self.down.push(self.now.0);", "            { let n = self.down.len() as f64; self.now = (246_000.0 + 90_000.0 * (n * 0.9).sin(), 7_700.0); }\n            self.down.push(self.now.0);"))
sub("src/topbar.rs", ("const STEP_EVERY_S: u64 = 120", "const STEP_EVERY_S: u64 = 2"), ("const DIM_AFTER_MS: u32 = 120_000", "const DIM_AFTER_MS: u32 = 6_000"))
