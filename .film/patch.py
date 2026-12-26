def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/dock.rs", "    fn publish_icon_spots(&self) {\n", '''    fn publish_icon_spots(&self) {
        {
            let mut at = RECT::default();
            let _ = unsafe { GetWindowRect(self.hwnd, &mut at) };
            let m = self.metrics();
            let y = at.top + (self.rows().0 + m.base / 2.0) as i32;
            let mut out: String = self.items.iter().zip(&self.rest.centers).map(|(it, x)| format!("item|{}|{}|{}\\n", it.name, at.left + *x as i32, y)).collect();
            for i in 0..12 {
                if self.status.as_ref().is_some_and(|s| i < s.zones.len()) {
                    out += &format!("zone|{}|{}|{}\\n", i, at.left + self.zone_center(i) as i32, y);
                }
            }
            for (s, x) in self.strip.slots.iter().zip(&self.layout.widget_left) {
                out += &format!("widget|{:?}|{}|{}\\n", s.widget.id(), at.left + (*x + s.state.w / 2.0) as i32, y);
            }
            let _ = std::fs::write("D:\\\\spots.txt", out);
        }
''')
# TEMPORARY: where the notification center's cards are on screen.
sub("src/calendar/shelf.rs", "        let mut hole = None;\n        for (t, (x, y))", '''        {
            let mut win = windows::Win32::Foundation::RECT::default();
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(at.gfx.hwnd, &mut win) };
            let (ox, oy) = self.origin(at);
            let mut out = String::new();
            for (t, (x, y)) in self.tiles.iter().zip(&spots) {
                let (w, h) = t.size.dips();
                out += &format!("{}|{}|{}\\n", t.words(), win.left + (ox + (x + w / 2.0) * s) as i32, win.top + (oy + (y + h / 2.0) * s) as i32);
            }
            let _ = std::fs::write("D:\\\\cards.txt", out);
        }
        let mut hole = None;
        for (t, (x, y))''')

# TEMPORARY: each dock widget's left and width, and made-up devices, usage, prices and downloads.
sub("src/dock.rs", '''out += &format!("widget|{:?}|{}|{}\\n", s.widget.id(), at.left + (*x + s.state.w / 2.0) as i32, y);''',
    '''out += &format!("widget|{:?}|{}|{}|{}\\n", s.widget.id(), at.left + *x as i32, y, s.state.w as i32);''')
sub("src/widgets/mod.rs", "if tile.kind.widget().is_none_or(|w| !enabled(cfg, w)) && ", "if ")
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {\n", '''fn read_devices() -> Option<Vec<Device>> {
    let d = |id: &str, name: &str, percent, charging, kind| Device { id: id.into(), name: name.into(), percent, charging, kind, hidden: false };
    if true { return Some(vec![d("1", "Redmi Buds 6 Pro", 85, false, Kind::Headset), d("2", "MX Master 3S", 86, false, Kind::Mouse), d("3", "Keychron K8", 42, true, Kind::Keyboard), d("4", "Xbox controller", 16, false, Kind::Controller)]); }
''')
sub("src/widgets/usage.rs", "        self.reading = self.source.lock().unwrap_or_else(|e| e.into_inner()).clone();\n", '''        self.reading = self.source.lock().unwrap_or_else(|e| e.into_inner()).clone();
        {
            let now = unix_now();
            let w = |minutes, used, left| UsageWindow { minutes: Some(minutes), used, resets_at: Some(now + left) };
            self.reading = Reading::Ready(super::usage_data::Snapshot { observed_at: now, windows: vec![w(300, 34.0, 7800), w(10_080, 61.0, 250_000)] });
            if self.logo.is_none() {
                let claude = self.id() == WidgetId::ClaudeUsage;
                let mut px = vec![0u8; 32 * 32 * 4];
                for y in 0..32i32 { for x in 0..32i32 {
                    let (dx, dy) = (x - 16, y - 16);
                    if dx * dx + dy * dy < 196 {
                        let i = ((y * 32 + x) * 4) as usize;
                        px[i..i + 4].copy_from_slice(if claude { &[87, 119, 217, 255] } else { &[127, 163, 16, 255] });
                    }
                } }
                self.logo = Some(Arc::new((px, 32, 32)));
            }
        }
''')
sub("src/widgets/stocks.rs", "        self.turn = TURN.load(Ordering::Relaxed);\n", '''        self.turn = TURN.load(Ordering::Relaxed);
        {
            let q = |symbol: &str, name: &str, price, change_pct, from: f32| Quote { symbol: symbol.into(), name: name.into(), price, change_pct, market_open: true, time: now_secs(), points: (0..60).map(|i| from + 3.0 * (i as f32 * 0.3).sin() + i as f32 * change_pct as f32 * 0.1).collect(), before: from };
            self.quotes = vec![q("MSFT", "Microsoft", 486.12, 1.24, 480.0), q("NVDA", "NVIDIA", 188.05, 2.1, 184.0), q("TSLA", "Tesla", 1421.9, -1.85, 1440.0)];
            self.stale = false;
            self.want = 3;
        }
''')
sub("src/widgets/steam.rs", "    fn update(&mut self, _cfg: &WidgetsConfig) -> bool {\n        if let Ok(d) = DOWNLOADS.lock() {\n            self.downloads = d.clone();\n        }\n", '''    fn update(&mut self, _cfg: &WidgetsConfig) -> bool {
        let d = |id, name: &str, frac: f32| Download { id, name: name.into(), phase: Phase::Downloading, frac, done: (frac * 8e9) as u64, total: 8_000_000_000, icon: None, badge: None, speed: 12_000_000, app: String::new(), folder: None };
        self.downloads = vec![d(1, "Hollow Knight: Silksong Deluxe Edition", 0.4), d(2, "Baldur's Gate 3", 0.86)];
''')

# TEMPORARY: what a picture of the moving card costs, and how far the layered one is from a whole one.
sub("src/calendar/desktop.rs", "        let Some(l) = &mut self.layers else { return Ok(()) };\n        l.draw(canvas, &self.facts, self.s, self.moving, fresh)?;\n", '''        let style = Style::of(cfg);
        let Some(l) = &mut self.layers else { return Ok(()) };
        let t = std::time::Instant::now();
        l.draw(canvas, &self.facts, self.s, self.moving, fresh)?;
        {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 120 == 60 {
                let layered = t.elapsed().as_secs_f32() * 1000.0;
                let room = (SHADOW * self.s).round() as i32;
                let (w, h) = (l.w, l.h);
                let mine = l.pixels.clone();
                let t = std::time::Instant::now();
                if let Some(full) = self.shot(canvas, walls, style) {
                    let whole = t.elapsed().as_secs_f32() * 1000.0;
                    let most = mine.iter().zip(&full.pixels).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                    let off = mine.chunks(4).zip(full.pixels.chunks(4)).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 24)).count();
                    crate::health::log(&format!("LAYER {w}x{h} room {room} layered {layered:.2} ms whole {whole:.2} ms most {most} off {off}"));
                }
            }
        }
        let Some(l) = &mut self.layers else { return Ok(()) };
''')
