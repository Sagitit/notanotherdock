//! TEMPORARY: what is drawn how often, and how long it takes.
use std::time::Instant;
type Row = (String, u32, f64);
static ALL: std::sync::Mutex<(Vec<Row>, Option<Instant>)> = std::sync::Mutex::new((Vec::new(), None));
pub fn add(name: String, ms: f64) {
    let Ok(mut all) = ALL.lock() else { return };
    let now = Instant::now();
    let since = *all.1.get_or_insert(now);
    match all.0.iter_mut().find(|r| r.0 == name) {
        Some(r) => { r.1 += 1; r.2 += ms; }
        None => all.0.push((name, 1, ms)),
    }
    if now.duration_since(since).as_millis() >= 1000 {
        let secs = now.duration_since(since).as_secs_f64();
        let mut rows = std::mem::take(&mut all.0);
        all.1 = Some(now);
        drop(all);
        rows.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.1.cmp(&a.1)));
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let line = format!("{at:.2} {secs:.1}s | {}\n", rows.iter().take(14).map(|r| format!("{} x{} {:.1}ms", r.0, r.1, r.2)).collect::<Vec<_>>().join(" | "));
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join("tally.txt")) { let _ = f.write_all(line.as_bytes()); }
    }
}
