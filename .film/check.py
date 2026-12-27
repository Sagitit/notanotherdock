# TEMPORARY: the merged resizing in all four looks, on a tall and a short screen.
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
exec(src[src.index("def qs(n)"):src.index('for theme in ("dark"')])
def where():
    d = {}
    for l in open(r"D:\qs.txt"):
        a = l.strip().split("|")
        if len(a) == 3: d[a[0]] = (int(a[1]), int(a[2]))
    return d
def path(a, b, secs):
    n = max(1, int(secs / .012))
    for i in range(1, n + 1):
        u.SetCursorPos(a[0] + (b[0] - a[0]) * i // n, a[1] + (b[1] - a[1]) * i // n); u.mouse_event(1, 0, 0, 0, 0); time.sleep(.012)
def pulls(tile, legs):
    move(where()["g:" + tile]); g = where()["g:" + tile]
    u.mouse_event(2, 0, 0, 0, 0); at = g
    for dx, dy, secs, hold in legs:
        to = (g[0] + dx, g[1] + dy); path(at, to, secs); at = to; time.sleep(hold)
    u.mouse_event(4, 0, 0, 0, 0)
def twice():
    click(where()["edit"]); time.sleep(.05); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
def panel_report(tag):
    rows = [l.split() for l in open(r"D:\t.txt") if l.startswith("panel ")] if os.path.exists(r"D:\t.txt") else []
    if rows:
        tops = [int(r[2]) for r in rows]
        print("PANEL", tag, "frames", len(rows), "bottoms", sorted({int(r[3]) for r in rows}), "top", min(tops), max(tops), "scales", sorted({r[4] for r in rows})[:6], flush=True)
    if os.path.exists(r"D:\t.txt"): os.remove(r"D:\t.txt")
def run(tag, do):
    try:
        if os.path.exists(r"D:\t.txt"): os.remove(r"D:\t.txt")
        filmed(tag, do, 1.0); panel_report(tag)
    except Exception: traceback.print_exc()
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8)
for W, Hh in ((1920, 1080), (1280, 720)):
    dm.w, dm.h, dm.fields = W, Hh, 0x180000; print("resolution", W, Hh, u.ChangeDisplaySettingsW(C.byref(dm), 1), flush=True); time.sleep(3)
    AREA = (W - 560, 0, W, Hh)
    for look in ("liquid", "board", "flyouts", "tiles"):
        tag = f"{look}{Hh}"
        for f in (r"D:\qs.txt", r"D:\bar.txt", r"D:\t.txt"):
            if os.path.exists(f): os.remove(f)
        p = start("after", top_bar=False, **LOOKS[look])
        try:
            click(spot(r"D:\bar.txt", "controls")); time.sleep(3)
            run(f"{tag}-1edit", lambda: click(qs("edit")))
            grips = [k[2:] for k in where() if k.startswith("g:t:")]
            tile = "t:Mute" if "t:Mute" in grips else grips[-1]
            print("TILE", tag, tile, grips, flush=True)
            run(f"{tag}-2bigger", lambda: pulls(tile, [(130, 130, .9, .4)]))
            run(f"{tag}-3smaller", lambda: pulls(tile, [(-150, -110, .7, .4)]))
            run(f"{tag}-4back", lambda: pulls(tile, [(130, 130, .15, .08), (0, 0, .15, .4)]))
            run(f"{tag}-5twice", twice)
            run(f"{tag}-6done", lambda: click(qs("edit")))
        except Exception: traceback.print_exc()
        stop(p)
