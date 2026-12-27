# TEMPORARY, run in CI only: notes every picture of glass the dock draws, to count them.
import pathlib, re
for path, start, what in [("src/lens.rs", "\nfn draw(device", "lens"), ("src/liquid.rs", "\nfn paint(f: &Feed", "copy")]:
    f = pathlib.Path(path); t = f.read_bytes().decode()
    i = t.index(start); j = t.index("{", t.index("-> Result<()>", i)) + 1
    f.write_bytes((t[:j] + f'\n    crate::health::log("Z DRAW {what}");' + t[j:]).encode())
