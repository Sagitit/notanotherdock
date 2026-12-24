import re
def sub(p, *rs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        assert s.count(a) >= 1, (p, a); s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
sub("src/dock/widget_strip.rs", ("    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        let mut at = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
        let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
'''))
sub("src/widgets/battery.rs", ("fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) { return Some([("MX Master 3S", 78, false, Kind::Mouse), ("Keychron K2", 41, false, Kind::Keyboard), ("Arctis Nova 7", 12, false, Kind::Headset), ("DualSense", 63, true, Kind::Controller)].into_iter().map(|(n, p, c, k)| Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: k, hidden: false }).collect()); }'''))
sub("src/widgets/usage.rs", ("        self.reading = self.source.lock().unwrap_or_else(|e| e.into_inner()).clone();", '''        self.reading = Reading::Ready(super::usage_data::Snapshot { observed_at: unix_now() - 60, windows: vec![UsageWindow { minutes: Some(300), used: 34.0, resets_at: Some(unix_now() + 7300) }, UsageWindow { minutes: Some(10080), used: 81.0, resets_at: Some(unix_now() + 250000) }] });'''))
sub("src/widgets/usage.rs", ("    // The Windows shell supplies app artwork from installed packages. No logo files are bundled.", """    if !cfg!(test) {
        let c: [f32; 3] = if matches!(provider, Provider::Claude) { [60.0, 130.0, 235.0] } else { [235.0, 235.0, 235.0] };
        return Some(((0..64 * 64).flat_map(|i| { let (x, y) = ((i % 64) as f32 - 31.5, (i / 64) as f32 - 31.5);
            let (r, w) = (x.hypot(y), y.atan2(x)); let a = (28.0 + 3.0 * (w * 8.0).cos() - r).clamp(0.0, 1.0) * (r - 9.0).clamp(0.0, 1.0);
            [(c[0] * a) as u8, (c[1] * a) as u8, (c[2] * a) as u8, (255.0 * a) as u8] }).collect(), 64, 64));
    }
    // The Windows shell supplies app artwork from installed packages. No logo files are bundled."""))
sub("src/widgets/music.rs", ("        let Some(now) = crate::media::current() else { return false };", '''        static AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let art = (0..96 * 96).flat_map(|i| { let (x, y) = (i % 96, i / 96); [(60 + y) as u8, (40 + x / 2) as u8, (230 - y) as u8, 255u8] }).collect::<Vec<u8>>();
        let mut now = Now::default(); now.title = "Midnight Drive Along the Northern Coast".into(); now.artist = "The Quiet Hours".into(); now.playing = true; now.can_prev = true; now.can_next = true; now.can_toggle = true; now.position = 63.0; now.length = 214.0; now.at = Some(*AT.get_or_init(std::time::Instant::now)); now.art = Some(std::sync::Arc::new((art, 96u32, 96u32)));'''))

sub("src/widgets/steam.rs", ("            self.downloads = d.clone();", '''            self.downloads = d.clone();
            if !cfg!(test) { self.downloads = [("Northlight Valley", 0.62f32, 48u64), ("Paper Boats", 0.2, 0)].into_iter().enumerate().map(|(i, (n, f, v))| Download {
                id: i as u32 + 1, name: n.into(), phase: Phase::Downloading, frac: f, done: (f * 24e9) as u64, total: 24_000_000_000, speed: v * 1_000_000, app: String::new(), folder: None, badge: None,
                icon: Some(std::sync::Arc::new(((0..64 * 64).flat_map(|k| { let (x, y) = (k % 64, k / 64); [(90 + y) as u8, (120 + x) as u8, (30 + y / 2) as u8, 255u8] }).collect::<Vec<u8>>(), 64u32, 64u32))),
            }).collect(); }'''))

sub("src/topbar.rs", ("        self.parts = parts;\n", '''        self.parts = parts;
        let _ = std::fs::write("D:\\\\bar.txt", self.parts.iter().map(|(p, _)| { let r = self.rect_of(*p).unwrap_or_default(); format!("{p:?}|{}|{}|{}|{}\\n", r.left, r.top, r.right, r.bottom) }).collect::<String>());
'''))
sub("src/notes.rs", ("fn read() -> Result<Option<Vec<Note>>> {", '''fn read() -> Result<Option<Vec<Note>>> {
    let ago = |m: i64| { let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() }; (((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64) - m * 600_000_000 };
    let there = |n: &Note| !DBG_GONE.lock().unwrap().contains(&n.id);
    if !cfg!(test) { return Ok(Some(vec![
        Note { id: 1, app: "Messages".into(), aumid: "a".into(), title: "Lina".into(), body: "Are we still on for dinner at eight? I can book the place by the river.".into(), when: "4:44 PM".into(), time: ago(32), icon: None },
        Note { id: 2, app: "Messages".into(), aumid: "a".into(), title: "Omar".into(), body: "Sent you the photos".into(), when: "4:02 PM".into(), time: ago(74), icon: None },
        Note { id: 3, app: "Calendar".into(), aumid: "b".into(), title: "Team call in 15 minutes".into(), body: "Room 2, or join online".into(), when: "3:45 PM".into(), time: ago(190), icon: None }].into_iter().filter(there).collect())); }'''),
    ("pub fn count() -> usize {", "pub fn count() -> usize {\n    if !cfg!(test) { return 3 - DBG_GONE.lock().unwrap().len(); }"), ("pub fn count() -> usize {", "static DBG_GONE: Mutex<Vec<u32>> = Mutex::new(Vec::new());\npub fn count() -> usize {"),
 ("    enqueue(CalendarJob::Remove(ids.to_vec()));", "    DBG_GONE.lock().unwrap().extend(ids);\n    enqueue(CalendarJob::Remove(ids.to_vec()));"))


sub("src/status.rs", ("    battery()\n}", "    Some((75, false))\n}"))
sub("src/quick.rs", ("                let er = self.rect(Hit::Edit);\n", """                let er = self.rect(Hit::Edit);
                { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\edit.txt", format!("{} {}", p.left + ((er.left + er.right) / 2.0) as i32, p.top + ((er.top + er.bottom) / 2.0) as i32)); }
"""))
sub("src/quick/soft.rs", ("        let r = button(Hit::Edit)?;", '        let r = button(Hit::Edit)?;\n        { let p = self.stage.panel(); let _ = std::fs::write("D:\\\\edit.txt", format!("{} {}", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0) as i32)); }'))


# What opening a panel costs, step by step.
sub("src/main.rs", ("fn make_ready() -> bool {", '''pub(crate) fn perf(what: &str, since: std::time::Instant) {
    use std::io::Write;
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let t0 = *T0.get_or_init(std::time::Instant::now);
    static F: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let mut f = F.lock().unwrap();
    let f = f.get_or_insert_with(|| std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\perf.txt").unwrap());
    let _ = writeln!(f, "{:.1} {what} {:.2}", t0.elapsed().as_secs_f64() * 1e3, since.elapsed().as_secs_f64() * 1e3);
}
fn make_ready() -> bool {'''))
s = open("src/dock/widget_strip.rs", encoding="utf8").read()
sub("src/dock/widget_strip.rs",
 ("        PANEL_PICK.set(Some(slot.widget.item(zone)));", "        let t_ = std::time::Instant::now(); crate::perf(&format!(\"CLICK {id:?}\"), t_);\n        PANEL_PICK.set(Some(slot.widget.item(zone)));"),
 ("        let mut wr = RECT::default();\n        unsafe {\n            let _ = GetWindowRect(self.hwnd, &mut wr);\n        }\n        let centre = wr.left + (self.layout.widget_left[i] + self.strip.slots[i].state.w / 2.0) as i32;\n        LIST_WIDGET", "        crate::perf(\"entries\", t_);\n        let mut wr = RECT::default();\n        unsafe {\n            let _ = GetWindowRect(self.hwnd, &mut wr);\n        }\n        let centre = wr.left + (self.layout.widget_left[i] + self.strip.slots[i].state.w / 2.0) as i32;\n        LIST_WIDGET"))
sub("src/menu.rs",
 ("        if self.open && !self.entries.is_empty() { let _ = self.paint(); }", "        if self.open && !self.entries.is_empty() { let t = std::time::Instant::now(); let _ = self.paint(); crate::perf(\"paint\", t); }"),
 ("        if !m.layout() {\n            unsafe {", "        let t_ = std::time::Instant::now(); let ok_ = m.layout(); crate::perf(\"layout\", t_);\n        if !ok_ {\n            unsafe {"),
 ("        let _ = ShowWindow(hwnd, SW_SHOW);\n        let _ = SetForegroundWindow(hwnd);\n    }\n    hook(true);", "        let t = std::time::Instant::now();\n        let _ = ShowWindow(hwnd, SW_SHOW);\n        let _ = SetForegroundWindow(hwnd);\n        crate::perf(\"shown\", t);\n    }\n    hook(true);"))
if "if colour" in open("src/cards/win.rs", encoding="utf8").read():
    sub("src/cards/win.rs", ("        unsafe {\n            let family = if colour", "        unsafe {\n            let t_ = std::time::Instant::now(); if colour { let _ = self.ctx.Flush(None, None); }\n            let t0_ = std::time::Instant::now(); let _ = t_;\n            let family = if colour"),
 ("DWRITE_MEASURING_MODE_NATURAL);\n        }\n        Ok(())\n    }\n\n    fn outline(&self, r: D2D_RECT_F, round", "DWRITE_MEASURING_MODE_NATURAL);\n            if colour { let _ = self.ctx.Flush(None, None); crate::perf(\"emoji\", t0_); }\n        }\n        Ok(())\n    }\n\n    fn outline(&self, r: D2D_RECT_F, round"))
# The same weather each time, without the internet.
sub("src/widgets/weather.rs", ("fn fetch(city: &str, fahrenheit: bool, known: Option<(f64, f64, String)>) {", '''fn fetch(city: &str, fahrenheit: bool, known: Option<(f64, f64, String)>) {
    if !cfg!(test) {
        let a = |n: &str, code, day, low, high| Ahead { name: n.into(), code, day, low, high };
        with_state(|st| {
            st.fetched = Some(Instant::now()); st.got_for = (city.to_string(), fahrenheit); st.place = Some((0.0, 0.0, city.to_string()));
            st.now = Some(Weather { temp: 11.0, code: 2, is_day: true, high: 13.0, low: 7.0 });
            st.ahead = Forecast { hours: vec![a("1 PM", 0, true, 11.0, 11.0), a("2 PM", 1, true, 12.0, 12.0), a("3 PM", 3, true, 13.0, 13.0), a("4 PM", 45, true, 12.0, 12.0), a("5 PM", 2, false, 10.0, 10.0), a("6 PM", 0, false, 9.0, 9.0)],
                days: vec![a("Today", 53, true, 7.0, 13.0), a("Fri", 63, true, 6.0, 11.0), a("Sat", 48, true, 4.0, 10.0), a("Sun", 73, true, -1.0, 3.0), a("Mon", 95, true, 3.0, 8.0)] };
        });
        let _ = &known; return;
    }'''))
