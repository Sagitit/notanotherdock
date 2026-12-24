from kit import *
out = r"D:\out\panels"; p = start("after", out, **look()); time.sleep(12)
for theme in ("dark", "light"):
    conf(**look(theme)); time.sleep(2)
    for n in [n for n in parts() if n.startswith("Widget")] + ["Bell", "Controls", "Dock", "App", "Windows"]:
        if n not in parts(): print("Z STAT missing", n); continue
        x, y = mid(n); at(x, y); down(); time.sleep(.8)
        l = max(0, min(1920 - 620, x - 310)); pic(f"{n.replace('(', '-').strip(')')}-{theme}", (l, 0, l + 620, 760))
        if n.startswith("Widget"): at(x, y + 150); time.sleep(.2); 
        away(); time.sleep(.3)
    n = "Widget(Weather)"; x, y = mid(n); at(x, y); right(); at(x, y + 60); pic("size-menu-" + theme, (x - 310, 0, x + 310, 420)); away()
stop(p); logs(out)
