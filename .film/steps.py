exec(open(".film/shots.py").read())
probe = os.environ["TEMP"] + r"\probe.txt"
def report(tag):
    h = u.FindWindowW("HarborDockSettings", None)
    print("STATE", tag, "exists", bool(h), "visible", bool(h) and bool(u.IsWindowVisible(C.c_void_p(h))), "min", bool(h) and bool(u.IsIconic(C.c_void_p(h))), "max", bool(h) and bool(u.IsZoomed(C.c_void_p(h))))
    if os.path.exists(probe):
        lines = open(probe).read().splitlines(); os.remove(probe)
        for l in lines[-40:]: print("PROBE", tag, l)
        print("PROBE", tag, "lines", len(lines), "busy", sum("busy true" in l for l in lines))
for kind in ("liquid", "system"):
    for page in ("Wallpapers", "Appearance"):
        for button in (1, 0, 2):
            import shutil
            p, soft = run(kind, kind, 1920, 1080)
            if page == "Appearance": click(100, 113 if soft else 150, 3)
            report(f"{kind} {page} before{button}")
            x, y = (((51, 73, 29)[button], 27) if soft else ((927, 969, 1011)[button], 14))
            shot(f"{kind}-{page}-{button}-before")
            click(x, y, 3)
            report(f"{kind} {page} click({x},{y})")
            stop(p)
