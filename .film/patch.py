# Adds a timing log to a source tree (the same for both builds; never committed to the app).
import sys
p = sys.argv[1] + "/src/settings.rs"
s = open(p, encoding="utf-8", newline="").read()
head = "    fn tick(&mut self) {"
assert s.count(head) == 1
s = s.replace(head, head + "\n        let _log = FrameLog(std::time::Instant::now());")
s += '''
struct FrameLog(std::time::Instant);
impl Drop for FrameLog {
    fn drop(&mut self) {
        use std::io::Write;
        let Some(path) = std::env::var_os("HARBOR_FRAME_LOG") else { return };
        let ms = self.0.elapsed().as_secs_f64() * 1000.0;
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{at:.1} {ms:.3}");
        }
    }
}
'''
open(p, "w", encoding="utf-8", newline="").write(s)
