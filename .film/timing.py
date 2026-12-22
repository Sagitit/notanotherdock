# TEMPORARY: log how long the strips take to set up
import sys
p = sys.argv[1] + r"\src\minanim.rs"; s = open(p, encoding="utf8").read()
a = "        kids.RemoveAll()?;\n        let linear"; b = "        // The restore covers stay under the effects."
s = s.replace("\r\n", "\n"); assert s.count(a) == 1 and s.count(b) == 1
s = s.replace(a, "        let film_t = Instant::now();\n" + a).replace(b, '        log(&format!("film: strips set up in {:?}", film_t.elapsed()));\n' + b)
s = s.replace('.min(most / windows.max(1))', '.min(most * std::env::var("FILM_MOST").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(100) / 100 / windows.max(1))')
open(p, "w", encoding="utf8", newline="\n").write(s)
