from kit import *
which = sys.argv[1]; out = rf"D:\out\{which}"; paper()
def ns():
    f = W.FILETIME(); k.GetSystemTimePreciseAsFileTime(C.byref(f)); return (((f.dwHighDateTime << 32) | f.dwLowDateTime) - 116444736000000000) * 100
def marks(since): return [(round((int(t) - since) / 1e6, 1), w) for t, w in (l.strip().split(" ", 1) for l in open(r"D:\marks.txt")) if int(t) >= since]
def one(name, xy, box, look, keep):
    u.SetCursorPos(xy[0] - 3, xy[1]); time.sleep(.2); u.SetCursorPos(*xy); time.sleep(.9)
    a = ImageGrab.grab(box); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); t0 = ns(); u.mouse_event(4, 0, 0, 0, 0); fr = []
    while ns() - t0 < 8e8: g = ImageGrab.grab(box); fr.append((round((ns() - t0) / 1e6), g))
    end = fr[-1][1]; full = sum(ImageChops.difference(a, end).convert("L").histogram()[24:]) or 1
    got = [(t, round(1 - sum(ImageChops.difference(g, end).convert("L").histogram()[24:]) / full, 2)) for t, g in fr]
    m = {}
    for t, w in marks(t0): m.setdefault(w, t)
    seen = next((t for t, g in fr if sum(ImageChops.difference(a, g).convert("L").histogram()[14:]) > 300), None); ready = next((t for t, d in got if d > .9), None)
    print("Z STAT", look, name, "seen", seen, "ready", ready, m, "steps", [d for t, d in got][:12])
    if keep:
        sh = Image.new("RGB", (10 * 204, 224))
        for i, (t, g) in enumerate(fr[:10]): sh.paste(g.resize((200, 220)), (i * 204, 0)); ImageDraw.Draw(sh).text((i * 204 + 6, 205), str(t), fill=(255, 60, 60))
        send(f"{which}-{look}-{name}", sh)
    key(0x1B); time.sleep(.6)
for look_ in ("windows", "liquid"):
    if look_ == "windows": cfg = dict(wid, background_color="system", theme="dark", glass_theme="dark", show_in_recordings=True)
    else: cfg = look("dark")
    p = start(which, out + look_, **cfg); time.sleep(12)
    u.SetCursorPos(960, 1040); time.sleep(.4); u.SetCursorPos(700, 1042); time.sleep(.4); u.SetCursorPos(500, 1042); time.sleep(.4)
    if look_ == "windows":
        s = {l.split("|")[0]: (int(l.split("|")[1]) + int(l.split("|")[2]) // 2, 1046) for l in open(r"D:\slots.txt")}
        spots = [("weather", s["weather"]), ("stocks", s["stocks"]), ("resources", s["resources"]), ("quick", (1760, 1050)), ("calendar", (1860, 1050))]
        full = lambda x: (max(0, min(1520, x - 200)), 480, max(400, min(1920, x + 200)), 1000)
    else:
        print("Z STAT parts", list(parts())); spots = [(n, mid(n)) for n in ("Bell", "Controls", "Widget(Weather)", "Widget(Stocks)", "App") if n in parts()]; full = lambda x: (max(0, min(1520, x - 200)), 40, max(400, min(1920, x + 200)), 560)
        pic("bar", (900, 0, 1920, 60))
    if look_ == "windows": pic("dock", (900, 960, 1920, 1080))
    for turn in ("first", "second", "third"):
        for n, xy in spots: one(n.replace("Widget(", "").replace(")", "").lower() + "-" + turn, xy, full(xy[0]), look_, turn == "first")
    stop(p); logs(out + look_); time.sleep(1)
