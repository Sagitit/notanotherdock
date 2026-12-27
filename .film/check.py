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
def filmed(name, act, seconds=1.0):
    got, stop_at = [], [time.time() + 30]
    def grab():
        while time.time() < stop_at[0]:
            got.append((time.time(), ImageGrab.grab(AREA))); time.sleep(.005)
    t = threading.Thread(target=grab); t.start(); time.sleep(.15)
    began = time.time(); act(); time.sleep(seconds); stop_at[0] = 0; t.join()
    keep = [got[0]]
    for g in got[1:]:
        if g[1].tobytes() != keep[-1][1].tobytes(): keep.append(g)
    print(name, "grabbed", len(got), "different", len(keep), flush=True)
    step = max(1, len(keep) // 16); pick = keep[::step][:15] + [keep[-1]]
    k = 420 / (AREA[3] - AREA[1]); w, h = int((AREA[2] - AREA[0]) * k), 420
    sheet = Image.new("RGB", (8 * w, 2 * h))
    for i, (_, im) in enumerate(pick): sheet.paste(im.resize((w, h), Image.LANCZOS), (i % 8 * w, i // 8 * h))
    send(name, sheet)
def state(tag):
    d = [l.strip() for l in open(r"D:\qs.txt") if l.startswith("state|")]
    print("STATE", tag, d, flush=True)
def panel_report(tag):
    rows = [l.split() for l in open(r"D:\t.txt") if l.startswith("panel ")] if os.path.exists(r"D:\t.txt") else []
    if rows:
        tops = [int(r[2]) for r in rows]
        print("MODES", tag, sorted({(r[2], r[5], r[6]) for r in rows}), flush=True)
        print("PANEL", tag, "frames", len(rows), "bottoms", sorted({int(r[3]) for r in rows}), "top", min(tops), max(tops), "scales", sorted({r[4] for r in rows})[:6], flush=True)
    if os.path.exists(r"D:\t.txt"): os.remove(r"D:\t.txt")
def events(tag):
    if os.path.exists(r"D:\t.txt"):
        print("EVENTS", tag, int(time.time() * 1000) % 1000000, [(l.split()[0], int(l.split()[1]) % 1000000) for l in open(r"D:\t.txt") if l.split()[0] in ("toggle", "open", "close", "clicked-edit")], flush=True)
def editing():
    return any(l.startswith("state|1|") for l in open(r"D:\qs.txt"))
def run(tag, do, edit=False):
    try:
        events("before " + tag); state("before " + tag)
        if os.path.exists(r"D:\t.txt"): os.remove(r"D:\t.txt")
        if edit and not editing():
            print("REOPENED EDIT", tag, flush=True); click(qs("edit")); time.sleep(1.5); os.remove(r"D:\t.txt")
        filmed(tag, do, 1.0); events(tag); panel_report(tag); state(tag)
    except Exception:
        traceback.print_exc(); u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(.8)
for W, Hh in ((1920, 1080), (1280, 720)):
    AREA = (0, 0, W, Hh)
    dm.w, dm.h, dm.fields = W, Hh, 0x180000; print("resolution", W, Hh, u.ChangeDisplaySettingsW(C.byref(dm), 1), flush=True); time.sleep(3)
    for look in ("liquid", "board", "flyouts", "tiles"):
        tag = f"{look}{Hh}"
        for f in (r"D:\qs.txt", r"D:\bar.txt", r"D:\t.txt"):
            if os.path.exists(f): os.remove(f)
        p = start("after", top_bar=False, **LOOKS[look])
        try:
            click(spot(r"D:\bar.txt", "controls")); time.sleep(3)
            e = qs("edit"); AREA = (max(0, e[0] - 400), 0, min(W, e[0] + 170), Hh)
            run(f"{tag}-1edit", lambda: click(qs("edit")))
            grips = [k[2:] for k in where() if k.startswith("g:t:")]
            tile = "t:Mute" if "t:Mute" in grips else grips[-1]
            print("TILE", tag, tile, grips, flush=True)
            run(f"{tag}-2bigger", lambda: pulls(tile, [(130, 130, .9, .4)]), True)
            run(f"{tag}-3smaller", lambda: pulls(tile, [(-150, -110, .7, .4)]), True)
            run(f"{tag}-4back", lambda: pulls(tile, [(130, 130, .15, .08), (0, 0, .15, .4)]), True)
            run(f"{tag}-5twice", twice)
            run(f"{tag}-6done", lambda: click(qs("edit")))
        except Exception: traceback.print_exc()
        stop(p)
