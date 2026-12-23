import re
def sub(p, *rs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        assert s.count(a) >= 1, (p, a); s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
sub("src/health.rs", ("pub fn log(", '''thread_local! { static SUMS: std::cell::RefCell<(Option<std::time::Instant>, std::collections::BTreeMap<&'static str, (u32, f32)>)> = Default::default(); }
pub struct Timed(pub &'static str, pub std::time::Instant);
pub fn timed(n: &'static str) -> Timed { Timed(n, std::time::Instant::now()) }
impl Drop for Timed { fn drop(&mut self) {
    let ms = self.1.elapsed().as_secs_f32() * 1000.0;
    let line = SUMS.with(|s| { let mut s = s.borrow_mut(); let e = s.1.entry(self.0).or_default(); e.0 += 1; e.1 += ms;
        if s.0.is_none_or(|t| t.elapsed().as_secs() >= 2) { s.0 = Some(std::time::Instant::now()); Some(format!("SUM {:?}", std::mem::take(&mut s.1))) } else { None } });
    if let Some(l) = line { log(&l); }
} }
pub fn log('''))
def t(p, sig, n): sub(p, (sig, sig + f'\n        let _t = crate::health::timed("{n}");'))
t("src/settings.rs", "    fn draw(&mut self) {", "settings draw"); t("src/settings.rs", "    fn repaint(&mut self) {", "settings repaint"); t("src/settings.rs", "    fn tick(&mut self) {", "settings tick")
t("src/dock.rs", "    pub fn rebuild(&mut self) {", "dock rebuild"); t("src/dock.rs", "    fn refresh_windows(&mut self, force: bool) {", "dock refresh"); t("src/dock.rs", "    pub fn preview_settings(&mut self, cfg: &Config, key: &str) {", "dock preview")
t("src/dock.rs", "    pub fn update_smart_hide(&mut self) {", "smart hide")
t("src/liquid.rs", "fn paint(f: &Feed, surface: &CompositionDrawingSurface, at: POINT, size: (i32, i32)) -> Result<()> {", "glass paint"); t("src/liquid.rs", "    fn probe(&mut self) -> Vec<isize> {", "glass probe")
t("src/topbar.rs", "    fn refresh(&mut self) {", "bar refresh"); t("src/topbar.rs", "pub fn look() {", "bar look"); t("src/topbar.rs", "pub fn sync(engine: &Rc<Engine>, cfg: &Config, docks: &[HMONITOR]) {", "bar sync")
# Displays that go and come back: every sync, with the file there, starts without any.
sub("src/main.rs", ("    let wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);", '''    let mut wanted: Vec<HMONITOR> = wanted_displays(cfg, &displays);
    if std::path::Path::new("D:\\\\churn.txt").exists() { wanted.clear(); }'''))
