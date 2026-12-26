def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock/widget_strip.rs", "    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        let mut at = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
        let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
''')
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let set = std::env::var("DEVS").unwrap_or_default();
        return Some(set.split(',').filter_map(|d| { let mut f = d.split(':'); let (n, p, c) = (f.next()?, f.next()?.parse().ok()?, f.next()? == "1");
            Some(Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: kind(n), hidden: false }) }).collect());
    }''')

sub("src/topbar.rs", "        self.parts = parts;\n", """        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let _ = std::fs::write("D:\\\\bar.txt", parts.iter().filter_map(|p| if let Part::Widget(id) = p.0 { Some(format!("{:?}|{}|{}|{}|{}\\n", id, at.left + p.1.left as i32, at.left + p.1.right as i32, (at.top + at.bottom) / 2, 0)) } else { None }).collect::<String>());
        }
        self.parts = parts;
""")
def add(p, text):
    open(p, "a", encoding="utf8").write(text)
sub("src/dock/widget_strip.rs", "slot.form = Some(drawn.form);", 'slot.form = Some(drawn.form);\n                crate::film_note(format!("D {} {} {}", slot.widget.id().key(), drawn.w.round(), drawn.form));')
sub("src/cards/win/soft.rs", "let both = ease(1, others > 0.0 && room + 0.5 >= whole + others);", 'let both = ease(1, others > 0.0 && room + 0.5 >= whole + others);\n            crate::film_note(format!("B {} {}", name.to_lowercase(), (others > 0.0 && room + 0.5 >= whole + others) as u8));')
sub("src/widgets/usage.rs", "        self.reading = self.source.lock().unwrap_or_else(|e| e.into_inner()).clone();\n        true\n", '''        let now = unix_now();
        self.reading = Reading::Ready(super::usage_data::Snapshot { observed_at: now, windows: vec![UsageWindow { minutes: Some(300), used: 72.0, resets_at: Some(now + 5640) }, UsageWindow { minutes: Some(10_080), used: 11.0, resets_at: Some(now + 6 * 86400 + 72000) }] });
        true
''')
add("src/main.rs", '''
pub fn film_note(line: String) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open("D:\\\\draws.txt") { let _ = writeln!(f, "{line}"); }
}
''')
import re
s = open("src/settings.rs", encoding="utf8").read()
m = re.search(r'\n( *)let label = if p\.row\.key\.starts_with\("width:"\)', s)
if m:
    s = s[:m.start()] + '\n' + m[1] + 'if p.row.key.starts_with("width:") { let _ = std::fs::write("D:\\\\slider.txt", format!("{} {} {} {} {}", p.row.key, p.ctl.left, p.ctl.top, p.ctl.right, p.ctl.bottom)); }' + s[m.start():]
    open("src/settings.rs", "w", encoding="utf8", newline="\n").write(s)
sub("src/settings.rs", "            navigation: Navigation {\n                page: 0,\n                sub: Some(first_tab(0)),", """            navigation: Navigation {
                page: std::env::var("PAGE").ok().and_then(|p| p.split(':').next()?.parse().ok()).unwrap_or(0),
                sub: match std::env::var("PAGE") { Ok(p) => p.split(':').nth(1).and_then(|c| c.parse().ok()), Err(_) => Some(first_tab(0)) },""")

sub("src/media.rs", "pub fn current() -> Option<Now> {\n", '''pub fn current() -> Option<Now> {
    if !cfg!(test) && std::env::var("SONG").is_ok() {
        return Some(Now { sources: 1, title: "Not guilty".into(), artist: "Icegergert, A-THIS 52".into(), app: "Spotify.exe".into(), playing: true, can_prev: true, can_next: true, can_toggle: true, position: 20.0, length: 200.0, ..Default::default() });
    }
''')

# How long each picture of a resize takes.
for name, args in (("redraw_widget(&mut self, i: usize) -> bool", "i"), ("relayout_islands(&mut self)", "")):
    fn = name.split("(")[0]
    ret = " -> bool" if "bool" in name else ""
    sub("src/dock/widget_strip.rs", "pub(super) fn " + name + " {\n", "pub(super) fn " + name + " {\n        let t = std::time::Instant::now();\n        let v = self." + fn + "_timed(" + args + ");\n        if matches!(self.strip.held, Some(Held::Resize { .. })) {\n            use std::io::Write;\n            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(r\"D:\\t.txt\") {\n                let _ = writeln!(f, \"" + fn + " {}\", t.elapsed().as_micros());\n            }\n        }\n        v\n    }\n\n    fn " + fn + "_timed(&mut self" + (", i: usize" if args else "") + ")" + ret + " {\n")
