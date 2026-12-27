# TEMPORARY, measuring only: made-up prices, weather and batteries that keep changing.
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a)
    open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/widgets/stocks.rs", "fn fetch(want: &[String]) {\n", '''fn fetch(want: &[String]) {
    if !cfg!(test) {
        let n = now_secs();
        with_state(|st| {
            st.fetched = Some(Instant::now()); st.asked = want.to_vec(); st.failed = false;
            st.quotes = want.iter().enumerate().map(|(i, s)| Quote { symbol: s.clone(), name: format!("{s} Inc."), price: 100.0 + ((n / 7 + i as i64 * 13) % 400) as f64 / 3.0, change_pct: ((n / 11 + i as i64) % 9) as f64 - 4.0, market_open: true, time: n, before: 99.0,
                points: (0..26).map(|k| 100.0 + ((k * (i + 3) + (n / 60) as usize) % 7) as f32).collect() }).collect();
        });
        return;
    }
''')
sub("src/widgets/weather.rs", "const EVERY: Duration = Duration::from_secs(15 * 60);", "const EVERY: Duration = Duration::from_secs(60);")
sub("src/widgets/weather.rs", "fn fetch(city: &str, fahrenheit: bool, known: Option<(f64, f64, String)>) {\n", '''fn fetch(city: &str, fahrenheit: bool, known: Option<(f64, f64, String)>) {
    if !cfg!(test) {
        let _ = known;
        let n = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 60) as usize;
        with_state(|st| {
            st.fetched = Some(Instant::now()); st.failed = false; st.unknown = false; st.got_for = (city.to_string(), fahrenheit);
            st.place = Some((51.5, -0.1, "London".into()));
            st.now = Some(Weather { temp: 10.0 + (n % 15) as f32, code: [0, 2, 3, 61, 71, 95, 45][n % 7], is_day: n % 14 < 7, high: 26.0, low: 9.0 });
        });
        return;
    }
''')
sub("src/widgets/battery.rs", "fn read_devices() -> Option<Vec<Device>> {", '''fn read_devices() -> Option<Vec<Device>> {
    if !cfg!(test) {
        let n = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 60) as u32;
        return Some([("Keyboard", 76u32, false), ("MX Master", 40 + n % 55, n / 20 % 2 == 0), ("AirPods Pro", 18, false)].into_iter()
            .map(|(name, p, c)| Device { id: name.into(), name: name.into(), percent: p as _, charging: c, kind: kind(name), hidden: false }).collect());
    }''')
