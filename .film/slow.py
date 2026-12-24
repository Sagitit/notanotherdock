# Everything filmed takes six times as long (see video.py).
import re
def sub(p, a, b):
    s = open(p, encoding="utf8").read().replace("\r\n", "\n"); assert a in s, (p, a); open(p, "w", encoding="utf8", newline="\n").write(s.replace(a, b, 1))
sub("src/settings.rs", "t.elapsed", "t.elapsed") if False else None
sub("src/settings.rs", "let dt = self.motion.anim_last.map_or(1000.0 / 240.0, |t| now.duration_since(t).as_secs_f32() * 1000.0);", "let dt = self.motion.anim_last.map_or(1000.0 / 240.0, |t| now.duration_since(t).as_secs_f32() * 1000.0) / 6.0;")
sub("src/gfx.rs", "pub const CROSS_FADE_MS: u32 = 340;", "pub const CROSS_FADE_MS: u32 = 2040;")
sub("src/topbar.rs", "crate::motion::msf(340.0", "crate::motion::msf(2040.0")
