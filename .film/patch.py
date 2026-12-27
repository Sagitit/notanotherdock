# TEMPORARY, measuring only: never part of the dock. Run from a source tree's root.
import os, re
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
def add(p, t): open(p, "a", encoding="utf8", newline="\n").write(t)
def timed(p, sig, label, missing_ok=False):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    i = s.find(sig)
    if i < 0:
        assert missing_ok, (p, sig); return
    j = s.index("{\n", i) + 2
    s = s[:j] + f'        let _t = crate::health::Timed("{label}", std::time::Instant::now());\n' + s[j:]
    open(p, "w", encoding="utf8", newline="\n").write(s)
add("src/health.rs", r"""
pub fn perf(line: std::fmt::Arguments) {
    use std::io::Write;
    static F: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    if cfg!(test) { return; }
    let t = T.get_or_init(std::time::Instant::now).elapsed().as_micros();
    let mut f = F.lock().unwrap();
    if f.is_none() { *f = std::fs::OpenOptions::new().create(true).append(true).open("D:\\perf.txt").ok(); }
    if let Some(f) = f.as_mut() { let _ = writeln!(f, "{t} {line}"); }
}
pub struct Timed(pub &'static str, pub std::time::Instant);
impl Drop for Timed { fn drop(&mut self) { perf(format_args!("{} {}", self.0, self.1.elapsed().as_micros())); } }
""")
W = "src/dock/widget_strip.rs"
for sig, label in [("pub(super) fn redraw_widget(", "redraw"), ("fn lay_ground(", "ground"), ("fn light_up(", "light"),
                   ("pub(super) fn relayout_islands(", "relayout"), ("pub(super) fn share_room(", "share"),
                   ("pub(super) fn widget_drag_move(", "dragmove"), ("fn publish_widths(", "widths")]:
    timed(W, sig, label)
for sig, label in [("fn apply(&mut self, mouse", "apply"), ("fn compute(&self", "compute"), ("fn set_rest_region_over(", "region"),
                   ("fn set_hover_region_with(", "hregion"), ("fn sharpen_status(", "sharpen"), ("fn publish_icon_spots(", "spots")]:
    timed("src/dock.rs", sig, label, True)
sub(W, "if let Ok(drawn) = slot.widget.draw(&ctx, &target) {", 'let drawn_ = { let _t = crate::health::Timed("widgetdraw", std::time::Instant::now()); slot.widget.draw(&ctx, &target) };\n            if let Ok(drawn) = drawn_ {')
timed("src/quick.rs", "    fn draw(&self) {", "draw")
timed("src/quick.rs", "    fn layout(&mut self) -> bool {", "layout")
timed("src/quick.rs", "    fn on_frame(&mut self) {", "qframe")
timed("src/quick.rs", "    fn paint_on(&self", "paint")
timed("src/gfx.rs", "    pub fn show(&mut self, gfx: &Gfx, panel: &ContainerVisual, pieces: &[Shard])", "shards")
timed("src/topbar.rs", "    fn draw(&mut self) -> Result<()> {", "bardraw")
# Where the widgets and the tray are.
sub(W, "    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {\n", '''    pub(super) fn update_widget_hover(&mut self, x: f32, y: f32) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let zones: String = (0..12).filter(|&i| self.status.as_ref().is_some_and(|s| i < s.zones.len()) && matches!(self.zone_kind(i), Some(Zone::System))).map(|i| format!("zone{}|{}|{}\\n", i, at.left + self.zone_center(i) as i32, at.top + (self.rows().0 + self.metrics().base / 2.0) as i32)).collect();
            if !zones.is_empty() { let _ = std::fs::write("D:\\\\spots.txt", zones); }
            let _ = std::fs::write("D:\\\\parts.txt", self.strip.slots.iter().zip(&self.layout.widget_left).map(|(s, x)| format!("{:?}|{}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, at.top, at.left + (*x + s.state.w) as i32, at.bottom)).collect::<String>());
        }
''')
# Made-up prices: the runner may not reach the price service.
sub("src/widgets/stocks.rs", "fn fetch(want: &[String]) {\n", '''fn fetch(want: &[String]) {
    if !cfg!(test) {
        with_state(|st| {
            st.fetched = Some(Instant::now()); st.asked = want.to_vec(); st.failed = false;
            st.quotes = want.iter().enumerate().map(|(i, s)| Quote { symbol: s.clone(), name: format!("{s} Inc."), price: 100.0 + 37.5 * i as f64, change_pct: if i % 2 == 0 { 1.25 } else { -0.8 }, market_open: true, time: now_secs(), before: 99.0,
                points: (0..26).map(|k| 100.0 + ((k * (i + 3)) % 7) as f32).collect() }).collect();
        });
        return;
    }
''')
# Quick settings: where its buttons are.
NEW = "    fn render(&self) {\n" in open("src/quick.rs", encoding="utf8").read()
sub("src/quick.rs", "    fn render(&self) {\n", '''    fn render(&self) {
        if self.open {
            let p = self.stage.panel();
            let lift = self.lift();
            let r = self.rect(Hit::Edit);
            let _ = std::fs::write("D:\\\\qs.txt", format!("edit|{}|{}\\n", p.left + ((r.left + r.right) / 2.0) as i32, p.top + ((r.top + r.bottom) / 2.0 + lift) as i32));
        }
''')
# Every timer and frame message a dock window gets.
sub("src/main.rs", "        WM_TIMER => {\n            let id = wp.0;\n            if id != TIMER_REGION {", '        WM_TIMER => {\n            let id = wp.0;\n            crate::health::perf(format_args!("timer{id} 0"));\n            if id != TIMER_REGION {')
print("patched")
sub("src/topbar.rs", "        self.parts = parts;\n", '''        self.parts = parts;
        {
            let m = self.monitor;
            let _ = std::fs::write("D:\\\\bar.txt", self.parts.iter().filter_map(|(p, r)| if let Part::Widget(id) = p { Some(format!("{id:?}|{}|{}|{}|{}\\n", m.left + r.left as i32, m.top + r.top as i32, m.left + r.right as i32, m.top + r.bottom as i32)) } else { None }).collect::<String>());
        }
''')
# What keeps Settings' frame clock going.
sub("src/settings.rs", "        if !busy {\n            self.motion.frames.stop();", '''        crate::health::perf(format_args!("stick-{}{}{}{}{} {}", if walls_busy { "walls" } else { "" }, if self.navigation.flash.is_some() { "flash" } else { "" }, if self.motion.entered.is_some() { "entered" } else { "" }, if self.motion.shift.is_some() { "shift" } else { "" }, if self.input.auto.is_some() { "auto" } else { "" }, busy as u8));
        if !busy {
            self.motion.frames.stop();''')
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let set = std::env::var("DEVS").unwrap_or_default();
        return Some(set.split(',').filter_map(|d| { let mut f = d.split(':'); let (n, p, c) = (f.next()?, f.next()?.parse().ok()?, f.next()? == "1");
            Some(Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: kind(n), hidden: false }) }).collect());
    }''')
sub("src/topbar.rs", "        self.held = Some(Held { part, key, from, grip:", '''        let _ = std::fs::write("D:\\\\hold.txt", format!("x={x} l={} r={} stretch={} sizes={:?}", r.left, r.right, stretch.is_some(), stretch.as_ref().map(|s| s.sizes)));
        self.held = Some(Held { part, key, from, grip:''')
# Where to log (the home PC sets its own), and the steps that could stall on a real graphics card.
sub("src/health.rs", '.open("D:\\\\perf.txt")', '.open(std::env::var("HARBOR_PERF_LOG").unwrap_or_else(|_| "D:\\\\perf.txt".into()))')
P = "src/widgets/paint.rs"
sub(P, "        surface.Resize(SizeInt32 { Width: (w*density).ceil().max(1.0) as i32, Height: (ctx.h*density).ceil() as i32 })?;\n", '        { let _t = crate::health::Timed("resize", std::time::Instant::now());\n        surface.Resize(SizeInt32 { Width: (w*density).ceil().max(1.0) as i32, Height: (ctx.h*density).ceil() as i32 })?; }\n')
q = open(P, encoding="utf8").read().replace("\r\n", "\n")
q, n = re.subn(r"let \(d, drawing\) = (crate::gfx::begin_draw\(.*?\)\?);\n", lambda m: 'let (d, drawing) = { let _t = crate::health::Timed("begindraw", std::time::Instant::now()); ' + m[1] + ' };\n', q, count=1)
assert n == 1, "begin_draw"; open(P, "w", encoding="utf8", newline="\n").write(q)
sub(P, "        drawing.end()?;\n        result\n", '        { let _t = crate::health::Timed("enddraw", std::time::Instant::now()); drawing.end()?; }\n        result\n')
sub("src/dock.rs", "SetWindowRgn(self.hwnd, region, false) == 0", '{ let _t = crate::health::Timed("setrgn", std::time::Instant::now()); SetWindowRgn(self.hwnd, region, false) == 0 }')
