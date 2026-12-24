# Other kinds of glass must look as they did before the dock's new widgets.
from dw import *
got = {}
combos = [("acrylic", "dark", "board"), ("acrylic", "light", "flyouts"), ("#FFFFFF14", "dark", "tiles"), ("#FFFFFF14", "light", "board"), ("system", "dark", "flyouts"), ("mica", "light", "tiles")]
for which in ("before", "after"):
    p = None
    for bg, th, wl in combos:
        c = dict(cfg(["battery", "claude_usage", "steam"], "color", th), background_color=bg, widget_style=wl)
        if p is None: p = start(which, rf"D:\out\ot{which}", **c); time.sleep(8)
        conf(**c); u.SetCursorPos(960, 300); time.sleep(2.5); s = slots(); got[which, bg, th, wl] = (s, ImageGrab.grab((0, sh - 110, sw, sh)))
    stop(p)
for k in combos:
    (s, a), (t, b) = got[("before",) + k], got[("after",) + k]; d = 0
    for n in ("battery", "claude_usage", "steam"):
        if n in s:
            r = (s[n][0], s[n][1] - (sh - 110), s[n][2], s[n][3] - (sh - 110)); d += sum(ImageChops.difference(a.crop(r), b.crop(r)).convert("L").histogram()[9:])
    print("Z STAT", k, "same places", {n: v[:4] for n, v in s.items()} == {n: v[:4] for n, v in t.items()}, "pixels that differ", d)
    stack("ot-" + "-".join(k).replace("#", ""), [a, b])
logs(r"D:\out\otafter")
