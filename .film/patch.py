# Filming only: makes reading an icon as slow as asked (ICON_SLOW, in ms), as a busy PC does.
import sys
p = sys.argv[1] + "/src/artwork.rs"
s = open(p, encoding="utf8").read().replace("\r\n", "\n")
a = "fn extract(path: &str, running: bool) -> Option<IconPixels> {\n"
assert s.count(a) == 1
s = s.replace(a, a + '    if let Some(ms) = std::env::var("ICON_SLOW").ok().and_then(|v| v.parse().ok()) { std::thread::sleep(std::time::Duration::from_millis(ms)); }\n')
open(p, "w", encoding="utf8", newline="\n").write(s)
