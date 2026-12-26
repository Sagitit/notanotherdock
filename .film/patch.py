# Filming only: never part of the dock.
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/topbar.rs", "    fn draw(&mut self) -> Result<()> {\n", '''    fn draw(&mut self) -> Result<()> {
        {
            let out: String = self.parts.iter().filter_map(|(p, _)| { let r = self.rect_of(*p)?; if *p != Part::Controls { return None; }
                Some(format!("controls|{}|{}\\n", (r.left + r.right) / 2, (r.top + r.bottom) / 2)) }).collect();
            if !out.is_empty() { let _ = std::fs::write("D:\\\\bar.txt", out); }
        }
''')
# (The picture is made in render() where controls have their own pictures, else in draw().)
NEW = "    fn render(&self) {\n" in open("src/quick.rs", encoding="utf8").read()
HEAD = "    fn render(&self) {\n" if NEW else "    fn draw(&self) {\n"
sub("src/quick.rs", HEAD, HEAD + '''        let _timer = Timed("draw", std::time::Instant::now());
''' + '''        if self.open {
            let p = self.stage.panel();
            let lift = self.lift();
            let at = |n: String, r: D2D_RECT_F| format!("{n}|{}|{}\\n", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + lift) as i32);
            let mut out = at("edit".into(), self.rect(Hit::Edit));
            out += &at("volume".into(), self.rect(Hit::Icon(Slider::Volume)));
            if self.soft {
                for (item, r, _) in self.placed() {
                    let n = match item { Item::Playing => "playing".to_string(), Item::Tile(t) => format!("t:{t:?}") };
                    out += &at(n.clone(), self.scaled(r));
                    out += &at(format!("g:{n}"), self.rect(Hit::Grip(item)));
                }
                for i in 0..3 { out += &at(format!("media{i}"), self.rect(Hit::Media(i))); }
                if self.editing { for i in 0..self.spare_items().len() { out += &at(format!("spare{i}"), self.rect(Hit::Spare(i))); } }
            } else {
                for (i, t) in self.visible_tiles() { out += &at(format!("t:{t:?}"), self.rect(Hit::Tile(i))); }
                out += &at("settings".into(), self.rect(Hit::Settings));
            }
            let _ = std::fs::write("D:\\\\qs.txt", out);
        }
''')
# A song, and radios the runner doesn't have.
sub("src/media.rs", "pub fn current() -> Option<Now> {", '''pub fn current() -> Option<Now> {
    if !cfg!(test) && std::path::Path::new("D:\\\\song.txt").exists() {
        let art = (0..96 * 96).flat_map(|i| { let (x, y) = (i % 96, i / 96); [(60 + y) as u8, (40 + x / 2) as u8, (230 - y) as u8, 255u8] }).collect::<Vec<u8>>();
        let mut now = Now::default(); now.title = "Midnight Drive".into(); now.artist = "The Quiet Hours".into(); now.playing = !PAUSED.load(std::sync::atomic::Ordering::Relaxed); now.can_prev = true; now.can_next = true; now.can_toggle = true; now.art = Some(Arc::new((art, 96u32, 96u32)));
        return Some(now);
    }''')
sub("src/media.rs", "pub fn current() -> Option<Now> {", 'pub static PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);\npub fn current() -> Option<Now> {')
sub("src/quick.rs", "                use crate::media::Button;\n", '''                use crate::media::Button;
                if i == 1 { crate::media::PAUSED.fetch_xor(true, Ordering::Relaxed); crate::quick::PENDING.store(true, Ordering::Relaxed); }
''')
sub("src/quick.rs", "static OPENING: AtomicUsize", "static PENDING: AtomicBool = AtomicBool::new(false);\nstatic OPENING: AtomicUsize")
sub("src/quick.rs", "    let h = PANEL.load(Ordering::Relaxed);\n", "    let h = PANEL.load(Ordering::Relaxed);\n")
sub("src/quick.rs", "        self.draw();\n        None\n    }\n\n    fn on_wheel", '''        if PENDING.swap(false, Ordering::Relaxed) { self.now = crate::media::current(); }
        self.draw();
        None
    }

    fn on_wheel''')
sub("src/quick.rs", "fn switch_radio(wifi: bool, on: bool) {\n", '''fn switch_radio(wifi: bool, on: bool) {
    if !cfg!(test) {
        if let Ok(mut l) = LIVE.lock() { if wifi { l.wifi = Some(on) } else { l.bluetooth = Some(on) } }
        return;
    }
''')
sub("src/quick.rs", "fn read_radios() -> (Option<bool>, Option<bool>) {\n", '''fn read_radios() -> (Option<bool>, Option<bool>) {
    if !cfg!(test) { let l = live(); return (l.wifi.or(Some(true)), l.bluetooth.or(Some(true))); }
''')
sub("src/dock.rs", "    fn publish_icon_spots(&self) {\n", '''    fn publish_icon_spots(&self) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let y = at.top + (self.rows().0 + self.metrics().base / 2.0) as i32;
            let out: String = (0..12).filter(|&i| self.status.as_ref().is_some_and(|s| i < s.zones.len()) && matches!(self.zone_kind(i), Some(Zone::System))).map(|i| format!("zone{}|{}|{}\\n", i, at.left + self.zone_center(i) as i32, y)).collect();
            let _ = std::fs::write("D:\\\\spots.txt", out);
        }
''')
sub("src/dock/tray.rs", "    fn zone_kind(", "    pub(super) fn zone_kind(")


# Filming the click movements: a click moves its symbol and does nothing else.
if NEW:
    sub("src/quick.rs", "        if !right && !self.editing {\n            self.clicked(hit);\n        }\n", '''        if !right && !self.editing {
            self.clicked(hit);
        }
        if std::path::Path::new("D:\\\\noact.txt").exists() { self.draw(); return None; }
''')

# Measuring: every picture's cost, every piece of glass made, every layout and screen copy.
add = lambda p, t: open(p, "a", encoding="utf8", newline="\n").write(t)
add("src/health.rs", """
pub fn perf(line: std::fmt::Arguments) {
    use std::io::Write;
    static F: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    if cfg!(test) { return; }
    let t = T.get_or_init(std::time::Instant::now).elapsed().as_micros();
    let mut f = F.lock().unwrap();
    if f.is_none() { *f = std::fs::OpenOptions::new().create(true).append(true).open("D:\\\\perf.txt").ok(); }
    if let Some(f) = f.as_mut() { let _ = writeln!(f, "{t} {line}"); }
}
""")
add("src/quick.rs", """
pub(crate) struct Timed(pub &'static str, pub std::time::Instant);
impl Drop for Timed { fn drop(&mut self) { crate::health::perf(format_args!("{} {}", self.0, self.1.elapsed().as_micros())); } }
""")
sub("src/quick.rs", "    fn layout(&mut self) -> bool {\n", "    fn layout(&mut self) -> bool {\n        let _timer = Timed(\"layout\", std::time::Instant::now());\n")
sub("src/gfx.rs", "    fn make(&self, gfx: &Gfx, piece: &Shard, at: [&str; 2], with: &[(&str, &CompositionObject)]) -> Result<MadeShard> {\n", "    fn make(&self, gfx: &Gfx, piece: &Shard, at: [&str; 2], with: &[(&str, &CompositionObject)]) -> Result<MadeShard> {\n        crate::health::perf(format_args!(\"glass-made {}\", piece.round));\n")
# Where a gliding frame's time goes.
sub("src/quick/soft.rs", "            self.paint(false)?;\n", "            let _main = crate::quick::Timed(\"main\", std::time::Instant::now());\n            self.paint(false)?;\n            drop(_main);\n")
sub("src/quick/soft.rs", "                if pic.drawn != Some(now) {\n", "                if pic.drawn != Some(now) {\n                    let _cell = crate::quick::Timed(\"cell\", std::time::Instant::now());\n")
sub("src/quick/soft.rs", "        *self.pieces.borrow_mut() = under;\n        self.shards", "        *self.pieces.borrow_mut() = under;\n        let _shards = crate::quick::Timed(\"shards\", std::time::Instant::now());\n        self.shards")
sub("src/quick.rs", "    fn on_move(&mut self, x: f32, y: f32) {\n", "    fn on_move(&mut self, x: f32, y: f32) {\n        if self.drag.is_some() || self.resizing.is_some() { crate::health::perf(format_args!(\"mouse 0\")); }\n")

# The widgets on the dock and where they are; batteries the runner doesn't have.
sub("src/dock/widget_strip.rs", "    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let zones: String = (0..12).filter(|&i| self.status.as_ref().is_some_and(|s| i < s.zones.len()) && matches!(self.zone_kind(i), Some(Zone::System))).map(|i| format!("zone{}|{}|{}\\n", i, at.left + self.zone_center(i) as i32, at.top + (self.rows().0 + self.metrics().base / 2.0) as i32)).collect();
            if !zones.is_empty() { let _ = std::fs::write("D:\\\\spots.txt", zones); }
            let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
        }
''')
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let set = std::env::var("DEVS").unwrap_or_default();
        return Some(set.split(',').filter_map(|d| { let mut f = d.split(':'); let (n, p, c) = (f.next()?, f.next()?.parse().ok()?, f.next()? == "1");
            Some(Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: kind(n), hidden: false }) }).collect());
    }''')

# A chosen sky, whatever London's is like today.
sub("src/widgets/weather.rs", "pub fn parse_now(json: &[u8]) -> Option<Weather> {\n", '''pub fn parse_now(json: &[u8]) -> Option<Weather> {
    if !cfg!(test) {
        if let Some((c, d)) = std::env::var("WX").ok().as_deref().and_then(|w| w.split_once(',')) {
            return Some(Weather { temp: 7.0, code: c.parse().ok()?, is_day: d == "1", high: 13.0, low: 6.0 });
        }
    }
''')
# Where Settings' pages and controls are.
sub("src/settings.rs", "        self.layout();\n        let _ = self.prepare_pictures();\n", '''        self.layout();
        {
            let mut o = windows::Win32::Foundation::POINT::default();
            let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut o) };
            let at = |n: String, r: D2D_RECT_F, dy: f32| format!("{n}|{}|{}\\n", o.x + ((r.left + r.right) / 2.0) as i32, o.y + ((r.top + r.bottom) / 2.0 + dy) as i32);
            let mut out = String::new();
            for i in 0..PAGES.len() { out += &at(format!("nav{i}"), self.nav_rect(i), 0.0); }
            for p in &self.rows.placed { out += &at(p.row.key.to_string(), p.ctl, -self.navigation.scroll); }
            let _ = std::fs::write("D:\\\\set.txt", out);
        }
        let _ = self.prepare_pictures();
''')

sub("src/morph.rs", "        let (alpha, scale, done) = step.at(since.elapsed().as_secs_f32() * 1000.0);\n", "        let (alpha, scale, done) = step.at(since.elapsed().as_secs_f32() * 1000.0);\n        crate::health::perf(format_args!(\"step {:.2}/{:.2}\", alpha, scale));\n")

sub("src/quick/soft.rs", "        if part.drawn != Some(shows) {\n", "        if part.drawn != Some(shows) {\n            let _part = crate::quick::Timed(\"part\", std::time::Instant::now());\n")
