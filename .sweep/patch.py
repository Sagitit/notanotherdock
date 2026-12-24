# TEMPORARY: measures every widget. Changes the sources of a test build only.
import re, sys
def sub(p, *rs):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in rs:
        assert s.count(a) >= 1, (p, a); s = s.replace(a, b, 1)
    open(p, "w", encoding="utf8", newline="\n").write(s)
def add(p, t):
    s = open(p, encoding="utf8").read(); open(p, "w", encoding="utf8", newline="\n").write(s + t)
sub("src/gfx.rs",
 ("off: &mut POINT) -> Result<(ID2D1DeviceContext, Drawing)> {\n    match unsafe", "off: &mut POINT) -> Result<(ID2D1DeviceContext, Drawing)> {\n    #[cfg(test)]\n    if let Some(r) = cap::begin(interop, off) { return r; }\n    match unsafe"),
 ("            Some(i) => unsafe { i.EndDraw() },\n            None => Ok(()),", "            Some(i) => unsafe { i.EndDraw() },\n            #[cfg(test)]\n            None => cap::end(),\n            #[cfg(not(test))]\n            None => Ok(()),"))
add("src/gfx.rs", open(".sweep/cap.rs", encoding="utf8").read())
sub("src/cards.rs",
 ("            self.ctx.DrawText(&wide, &f, &self.px(r), &self.brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP,", "            #[cfg(test)]\n            if a > 0.02 { let f2 = self.dwrite.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size * self.s, w!(\"en-us\"))?; f2.SetTextAlignment(f.GetTextAlignment())?; f2.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?; f2.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?; crate::gfx::cap::words(self.dwrite, if weight >= 600 { \"text600\" } else { \"text\" }, t, &f2, self.px(r), size); }\n            self.ctx.DrawText(&wide, &f, &self.px(r), &self.brush(c, a)?, D2D1_DRAW_TEXT_OPTIONS_CLIP,"),
 ("        let round = round * self.s;\n        unsafe { self.ctx.FillRounded", "        #[cfg(test)]\n        { let q = self.px(r); crate::gfx::cap::note(\"fill\", \"\", [q.left, q.top, q.right, q.bottom], [q.left, q.top, q.right, q.bottom], round); }\n        let round = round * self.s;\n        unsafe { self.ctx.FillRounded"),
 ("        crate::symbols::draw(self.ctx, symbol, self.px(r),", "        #[cfg(test)]\n        { let q = self.px(r); let (x, y, h) = ((q.left + q.right) / 2.0, (q.top + q.bottom) / 2.0, size * self.s / 2.0); crate::gfx::cap::note(\"symbol\", \"\", [x - h, y - h, x + h, y + h], [x - h, y - h, x + h, y + h], size); }\n        crate::symbols::draw(self.ctx, symbol, self.px(r),"))
def PIC():
    t = open("src/cards/win.rs", encoding="utf8").read(); m = re.search(r"    fn picture\(&self,[^{]*\{\n        let Some\(p\) = self\.(?:pen|words\(\)) else \{ return Ok\(\(\)\) \};\n", t); assert m
    t = t[:m.end()] + '        #[cfg(test)]\n        { let q = [x * p.s, (y + self.top) * p.s, (x + side) * p.s, (y + self.top + side) * p.s]; crate::gfx::cap::note("picture", "", q, q, side); }\n' + t[m.end():]
    open("src/cards/win.rs", "w", encoding="utf8", newline="\n").write(t)
W = open("src/cards/win.rs", encoding="utf8").read()
if "fn sign(&self" in W:
    sub("src/cards/win.rs",
     ("            let wide: Vec<u16> = t.encode_utf16().collect();\n            self.ctx.DrawText(", "            let wide: Vec<u16> = t.encode_utf16().collect();\n            #[cfg(test)]\n            crate::gfx::cap::words(self.dwrite, \"icon\", t, &f, self.px(r), size);\n            self.ctx.DrawText("),
     *[])
    PIC()
    g = open("src/cards/signs.rs", encoding="utf8").read()
    m = re.search(r"pub(?:\([a-z]+\))? fn sign\(&self[^{]*\{\n", g); assert m
    g = g[:m.end()] + "        #[cfg(test)]\n        { let q = [(x - k / 2.0) * self.s, (y - k / 2.0) * self.s, (x + k / 2.0) * self.s, (y + k / 2.0) * self.s]; crate::gfx::cap::note(\"sky\", \"\", q, q, k); }\n" + g[m.end():]
    open("src/cards/signs.rs", "w", encoding="utf8", newline="\n").write(g)
else:
    sub("src/cards/win.rs",
     ("        let wide: Vec<u16> = t.encode_utf16().collect();\n        unsafe { self.ctx.DrawText(", "        let wide: Vec<u16> = t.encode_utf16().collect();\n        #[cfg(test)]\n        crate::gfx::cap::words(self.dwrite, \"icon\", t, &centred(self.dwrite, w!(\"Segoe Fluent Icons\"), size * self.s)?, self.px(r), size);\n        unsafe { self.ctx.DrawText("),
     ("    fn picture(&self, pic: Option<&Pic>, x: f32, y: f32, side: f32, round: f32, c: Rgb) -> Result<()> {\n        let Some(p) = self.pen else { return Ok(()) };", "    fn picture(&self, pic: Option<&Pic>, x: f32, y: f32, side: f32, round: f32, c: Rgb) -> Result<()> {\n        let Some(p) = self.pen else { return Ok(()) };\n        #[cfg(test)]\n        { let q = [x * p.s, (y + self.top) * p.s, (x + side) * p.s, (y + self.top + side) * p.s]; crate::gfx::cap::note(\"picture\", \"\", q, q, side); }"),
     ("    fn sky(&self, code: u32, day: bool, x: f32, y: f32, k: f32, moves: bool) -> Result<()> {", "    fn sky(&self, code: u32, day: bool, x: f32, y: f32, k: f32, moves: bool) -> Result<()> {\n        #[cfg(test)]\n        if let Some(p) = self.pen { let q = [(x - k / 2.0) * p.s, (y + self.top - k / 2.0) * p.s, (x + k / 2.0) * p.s, (y + self.top + k / 2.0) * p.s]; crate::gfx::cap::note(\"sky\", \"\", q, q, k); }"),
    )
s = open("src/cards/win.rs", encoding="utf8").read()
if "fn emoji(&self, code: u32, day: bool, x: f32, y: f32, size: f32) -> Result<()> {" in s:
    sub("src/cards/win.rs", ("    fn emoji(&self, code: u32, day: bool, x: f32, y: f32, size: f32) -> Result<()> {", "    fn emoji(&self, code: u32, day: bool, x: f32, y: f32, size: f32) -> Result<()> {\n        #[cfg(test)]\n        if let Some(p) = self.pen { let k = size * 1.2; let q = [(x - k / 2.0) * p.s, (y + self.top - k / 2.0) * p.s, (x + k / 2.0) * p.s, (y + self.top + k / 2.0) * p.s]; crate::gfx::cap::note(\"emoji\", \"\", q, q, size); }"))
sub("src/widgets/paint.rs",
 ("            let clip = D2D_RECT_F { left: self.ox + x, top:", "            #[cfg(test)]\n            crate::gfx::cap::words(&self.dwrite, \"text\", t, &format(&self.dwrite, face, size)?, D2D_RECT_F { left: self.ox + x, top: self.oy + mid - size, right: self.ox + right, bottom: self.oy + mid + size }, size / self.s);\n            let clip = D2D_RECT_F { left: self.ox + x, top:"),
 ("        unsafe { self.d.FillRoundedRectangle(&rect, &self.brush(colour, a)?) };\n        Ok(())", "        #[cfg(test)]\n        crate::gfx::cap::note(\"fill\", \"\", [self.ox + l, self.oy + t, self.ox + r, self.oy + b], [self.ox + l, self.oy + t, self.ox + r, self.oy + b], radius);\n        unsafe { self.d.FillRoundedRectangle(&rect, &self.brush(colour, a)?) };\n        Ok(())"),
 ("            let k = side / (*iw).max(*ih) as f32;", "            let k = side / (*iw).max(*ih) as f32;\n            #[cfg(test)]\n            crate::gfx::cap::note(\"picture\", \"\", [self.ox + x, self.oy + y, self.ox + x + side, self.oy + y + side], [self.ox + x, self.oy + y, self.ox + x + side, self.oy + y + side], side / self.s);"))
add("src/cards/win.rs", "\n#[cfg(test)]\nmod sweep;\n")
import os, shutil
os.makedirs("src/cards/win", exist_ok=True); shutil.copy(".sweep/sweep.rs", "src/cards/win/sweep.rs")
# Example data for each widget.
add("src/widgets/weather.rs", '''
#[cfg(test)]
pub(crate) fn demo(code: u32, is_day: bool, temp: f32) -> WeatherWidget {
    STARTED.store(true, Ordering::Relaxed);
    let a = |n: &str, code, day, low, high| Ahead { name: n.into(), code, day, low, high };
    let mut w = WeatherWidget::default();
    w.look = Look { city: "London".into(), now: Some(Weather { temp, code, is_day, high: 13.0, low: 7.0 }), ahead: Forecast {
        hours: vec![a("1 PM", code, true, 11.0, 11.0), a("2 PM", 3, true, 12.0, 12.0), a("3 PM", 61, true, 13.0, 13.0), a("4 PM", 45, true, 12.0, 12.0), a("5 PM", 1, false, 10.0, 10.0), a("6 PM", 0, false, -9.0, -9.0)],
        days: vec![a("Today", code, true, 7.0, 13.0), a("Fri", 61, true, 6.0, 11.0), a("Sat", 45, true, 4.0, 10.0), a("Sun", 71, true, -11.0, 3.0), a("Mon", 95, true, 3.0, 8.0)] }, ..Default::default() };
    w
}
''')
RES = '''
#[cfg(test)]
pub(crate) fn demo(cpu: f32) -> ResourcesWidget {
    STARTED.store(true, Ordering::Relaxed);
    *USAGE.lock().unwrap() = Some(Usage { cpu, mem: 42.0, mem_used_gb: 13.4, mem_total_gb: 32.0, gpu: Some(18.0), down_bps: 888e3, up_bps: 61e3 });
    let wave = |i: usize, k: f32| ((i as f32 * k).sin() + (i as f32 * k * 2.7).sin() * 0.6) * 0.1;
    *HISTORY.lock().unwrap() = (0..60).map(|i| [0.3 + wave(i, 0.5), 0.42 + wave(i, 0.2) * 0.1, 0.2 + wave(i, 0.4)]).collect();
    *TRAFFIC.lock().unwrap() = (0..60).map(|i| 6e5 + 2e6 * wave(i, 0.7)).collect();
    ResourcesWidget::default()
}
'''
if "[f32; 4]>> =" in open("src/widgets/resources.rs", encoding="utf8").read():
    RES = re.sub(r"    \*TRAFFIC.*\n", "", RES).replace("0.2 + wave(i, 0.4)]", "0.2 + wave(i, 0.4), 0.6 + 2.0 * wave(i, 0.7)]")
add("src/widgets/resources.rs", RES)

add("src/widgets/stocks.rs", '''
#[cfg(test)]
pub(crate) fn demo(n: usize) -> StocksWidget {
    STARTED.store(true, Ordering::Relaxed);
    let q = |s: &str, name: &str, price, change_pct| Quote { symbol: s.into(), name: name.into(), price, change_pct, market_open: true, time: now_secs(), points: (0..60).map(|i| 100.0 + change_pct as f32 * i as f32 / 60.0 + (i as f32 * 0.6).sin() * 0.3).collect(), before: 100.0 };
    let mut w = StocksWidget::default(); w.want = n;
    w.quotes = vec![q("MSFT", "Microsoft Corporation", 512.34, 0.28), q("AAPL", "Apple Inc.", 332.67, -1.77), q("NVDA", "NVIDIA Corporation", 1204.5, 12.41), q("V", "Visa Inc.", 9.1, -0.02)][..n].to_vec();
    w
}
''')
add("src/widgets/battery.rs", '''
#[cfg(test)]
pub(crate) fn demo(n: usize) -> BatteryWidget {
    STARTED.store(true, Ordering::Relaxed);
    let d = [("MX Master 3S", 46, false, Kind::Mouse), ("Keychron K2", 100, false, Kind::Keyboard), ("Arctis Nova 7", 12, false, Kind::Headset), ("DualSense", 63, true, Kind::Controller)];
    let mut w = BatteryWidget::default();
    w.devices = Some(d[..n].iter().map(|&(n, p, c, k)| Device { id: n.into(), name: n.into(), percent: p, charging: c, kind: k, hidden: false }).collect());
    w
}
''')
add("src/widgets/steam.rs", '''
#[cfg(test)]
pub(crate) fn demo(n: usize) -> SteamWidget {
    SteamWidget { downloads: [("Northlight Valley", 0.62f32, 48u64), ("Paper Boats", 0.2, 0)][..n].iter().enumerate().map(|(i, &(n, f, v))| Download {
        id: i as u32 + 1, name: n.into(), phase: Phase::Downloading, frac: f, done: (f * 24e9) as u64, total: 24_000_000_000, speed: v * 1_000_000, app: String::new(), folder: None, badge: None,
        icon: Some(super::demo_pic()) }).collect() }
}
''')
add("src/widgets/usage.rs", '''
#[cfg(test)]
pub(crate) fn demo(claude: bool, logo: bool) -> UsageWidget {
    let now = unix_now();
    UsageWidget { provider: if claude { Provider::Claude } else { Provider::Codex }, source: Default::default(), logo: logo.then(super::demo_pic), page: None, wide: false, flow: Default::default(), drawn_first: 0,
        reading: Reading::Ready(super::usage_data::Snapshot { observed_at: now - 60, windows: vec![UsageWindow { minutes: Some(300), used: 28.0, resets_at: Some(now + 9000) }, UsageWindow { minutes: Some(10_080), used: 87.0, resets_at: Some(now + 200_000) }] }) }
}
''')
if "    flow: " in open("src/widgets/steam.rs", encoding="utf8").read(): sub("src/widgets/steam.rs", ("SteamWidget { downloads: [(\"Northlight", "SteamWidget { flow: Default::default(), downloads: [(\"Northlight"))
s = open("src/widgets/usage_source.rs", encoding="utf8").read()
sub("src/widgets/usage.rs", ("source: Default::default(), logo: logo.then", "source: Arc::new(Mutex::new(Reading::Loading)), logo: logo.then"))
add("src/widgets/music.rs", '''
#[cfg(test)]
pub(crate) fn demo(title: &str) -> MusicWidget {
    let mut m = MusicWidget::default();
    m.now.title = title.into();
    m.now.artist = "The Quiet Hours".into();
    m.now.playing = true;
    m.now.can_prev = true;
    m.now.can_next = true;
    m.now.can_toggle = true;
    m.now.position = 63.0;
    m.now.length = 214.0;
    m.now.art = Some(super::demo_pic());
    m.output = Some(0.6);
    m
}
''')
add("src/widgets/mod.rs", '''
/// A picture with the same margin all round.
#[cfg(test)]
pub(crate) fn demo_pic() -> std::sync::Arc<(Vec<u8>, u32, u32)> {
    std::sync::Arc::new(((0..64 * 64).flat_map(|k: u32| { let (x, y) = (k % 64, k / 64); [(90 + y) as u8, (120 + x) as u8, (230 - y) as u8, 255u8] }).collect(), 64, 64))
}
#[cfg(test)]
pub(crate) fn demos() -> Vec<(&'static str, Box<dyn Widget>)> {
    vec![
        ("weather-cloudy", Box::new(weather::demo(2, true, 14.0))), ("weather-fog", Box::new(weather::demo(45, true, -11.0))), ("weather-night", Box::new(weather::demo(0, false, 3.0))),
        ("weather-rain", Box::new(weather::demo(61, true, 9.0))), ("weather-snow", Box::new(weather::demo(71, true, -2.0))), ("weather-storm", Box::new(weather::demo(95, true, 28.0))), ("weather-sun", Box::new(weather::demo(0, true, 31.0))),
        ("resources", Box::new(resources::demo(29.0))),
        ("stocks-1", Box::new(stocks::demo(1))), ("stocks-3", Box::new(stocks::demo(3))), ("stocks-4", Box::new(stocks::demo(4))),
        ("battery-1", Box::new(battery::demo(1))), ("battery-4", Box::new(battery::demo(4))),
        ("downloads-1", Box::new(steam::demo(1))), ("downloads-2", Box::new(steam::demo(2))),
        ("claude", Box::new(usage::demo(true, true))), ("codex", Box::new(usage::demo(false, true))), ("codex-nologo", Box::new(usage::demo(false, false))),
        ("music", Box::new(music::demo("Midnight Drive"))), ("music-long", Box::new(music::demo("A Very Long Song Title That Goes On"))),
    ]
}
''')
