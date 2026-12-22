# TEMPORARY: a time on every line of the effect's log, and lines for the clicks.
import sys, re
d = sys.argv[1] + "\\src\\"
def edit(f, pairs):
    s = open(d + f, encoding="utf8").read().replace("\r\n", "\n")
    for a, b in pairs:
        if s.count(a) != 1: print("STAMP missed", f, s.count(a), a[:50])
        s = s.replace(a, b, 1)
    open(d + f, "w", encoding="utf8", newline="\n").write(s)
edit("minanim.rs", [('&std::env::temp_dir().join("harbor-lamp.log"), line, true)', '&std::env::temp_dir().join("harbor-lamp.log"), &format!("{} {line}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()), false)'),
    ("        kids.RemoveAll()?;\n        let linear", '        log("pieces: start");\n        kids.RemoveAll()?;\n        let linear'),
    ("        // The restore covers stay under the effects.\n        self.backdrops_under();", '        log("pieces: done");\n        self.backdrops_under();')])
edit("dock.rs", [("    fn activate_or_launch(&mut self, i: usize) {\n", '    fn activate_or_launch(&mut self, i: usize) {\n        crate::minanim::log("icon clicked");\n'),
    ("                crate::snapshot_before_minimize(fg);\n                apps::minimize", '                crate::snapshot_before_minimize(fg);\n                crate::minanim::log("picture taken");\n                apps::minimize')])
