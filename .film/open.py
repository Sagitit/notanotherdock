from kit import *
which = sys.argv[1]; out = rf"D:\out\{which}"; paper()
def ns():
    f = W.FILETIME(); k.GetSystemTimePreciseAsFileTime(C.byref(f)); return (((f.dwHighDateTime << 32) | f.dwLowDateTime) - 116444736000000000) * 100
p = start(which, out, **dict(wid, background_color="system", theme="dark", glass_theme="dark", show_in_recordings=True, widget_style="board")); time.sleep(14)
u.SetCursorPos(960, 1040); time.sleep(.5); u.SetCursorPos(940, 1042); time.sleep(.5); u.SetCursorPos(700, 1042); time.sleep(.5); u.SetCursorPos(500, 1042); time.sleep(.5)
slots = [l.strip().split("|") for l in open(r"D:\slots.txt")]; print("Z STAT slots", slots); pic("dock", (0, 900, 1920, 1080))
def marks(since):
    return [(round((int(t) - since) / 1e6, 1), w) for t, w in (l.strip().split(" ", 1) for l in open(r"D:\marks.txt")) if int(t) >= since]
res = {}
for turn in range(4):
    for key, l, w_, b in slots:
        x, y = int(l) + int(w_) // 2, 1046; u.SetCursorPos(x - 3, y); time.sleep(.2); u.SetCursorPos(x, y); time.sleep(1.2 if turn % 2 else .5)
        u.mouse_event(2, 0, 0, 0, 0); time.sleep(.06); box = (max(0, x - 200), 560, min(1920, x + 200), 1000); a = ImageGrab.grab(box); t0 = ns(); u.mouse_event(4, 0, 0, 0, 0); fr = []
        while ns() - t0 < 9e8: g = ImageGrab.grab(box); fr.append(((ns() - t0) / 1e6, g))
        m = marks(t0); first = {}
        for t, w in m: first.setdefault(w, t)
        ticks = [t for t, w in m if w == "tick"]
        end = fr[-1][1]; full = sum(ImageChops.difference(a, end).convert("L").histogram()[20:]) or 1
        got = [(round(t), round(sum(ImageChops.difference(g, end).convert("L").histogram()[24:]) / full, 2)) for t, g in fr]
        seen = next((round(t) for t, g in fr if sum(ImageChops.difference(a, g).convert("L").histogram()[12:]) > 300), None); ready = next((t for t, d in got if d < .12), None)
        print("Z STAT", turn, key, "seen", seen, "ready", ready, {w: t for w, t in first.items() if w != "tick"}, "ticks", len(ticks), ticks[:4], "grabs", len(fr))
        if turn in (0, 2) and key in ("weather", "stocks", "battery"): 
            sh = Image.new("RGB", (8 * 204, 224)); 
            for i, (t, g) in enumerate(fr[:8]): sh.paste(g.resize((200, 220)), (i * 204, 0))
            send(f"{which}-{key}-{turn}", sh)
        key_ = 0x1B; u.keybd_event(key_, 0, 0, 0); u.keybd_event(key_, 0, 2, 0); time.sleep(.6)
stop(p); logs(out)
