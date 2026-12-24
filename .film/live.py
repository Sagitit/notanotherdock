# TEMPORARY: the real dock and bar at 125 %, in pictures.
from kit import *
what = sys.argv[1]; out = r"D:\out\after"
C.windll.user32.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
off = {k: False for k in wid if isinstance(wid[k], bool)}
glass = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0)
def wheel(n): u.mouse_event(0x800, 0, 0, C.c_uint(-120 * n).value, 0)
def film(box, times, t0):
    v = []
    for t in times:
        while time.time() - t0 < t: time.sleep(.003)
        v.append(ImageGrab.grab(box))
    return v
def bars():
    got = {}
    for l in open(r"D:\bar.txt"):
        n, *r = l.strip().split("|"); got[n] = tuple(map(int, r))
    return got
def grid(name, rows):
    rows = [r for r in rows if r]
    im = Image.new("RGB", (max(sum(i.width + 6 for i in r) for r in rows), sum(max(i.height for i in r) + 6 for r in rows)), (255, 0, 255)); y = 0
    for r in rows:
        x = 0
        for i in r: im.paste(i, (x, y)); x += i.width + 6
        y += max(i.height for i in r) + 6
    b = io.BytesIO(); im.save(b, "PNG"); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name + ".png", t[i:i + 4000], flush=True)
def wake():
    for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
    time.sleep(.8)
if what in ("dark", "light"):
    names = ("music", "weather", "resources", "stocks", "battery", "claude_usage", "codex_usage", "steam")
    p = start("after", out, **look(what, magnification=1.0, resources_gpu=True, resources_network=True, now_playing=True, steam_downloads=True)); time.sleep(8)
    rows = []
    for size in ("small", "medium", "large"):
        for some in (names[:4], names[4:]):
            keys = dict(music="now_playing", weather="weather", resources="resources", stocks="stocks", battery="battery_hub", claude_usage="claude_usage", codex_usage="codex_usage", steam="steam_downloads")
            conf(**look(what, magnification=1.0, resources_gpu=True, resources_network=True, bar_widgets={n: size for n in names}, **{keys[n]: n in some for n in names})); time.sleep(1.5)
            b = bars(); print("Z STAT", size, some[0], json.dumps(b)); rows.append([ImageGrab.grab((0, 0, 1920, 50))])
            w = [n for n in b if n.startswith("Widget")]
            if w and size == "large": x, y = (b[w[0]][0] + b[w[0]][2]) // 2, (b[w[0]][1] + b[w[0]][3]) // 2; at(x, y); time.sleep(.6); rows.append([ImageGrab.grab((0, 0, 1920, 50))]); u.SetCursorPos(900, 600); time.sleep(.5)
            if size != "large": continue
            for n in w:
                r = bars().get(n)
                if not r: continue
                at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(1); x = (r[0] + r[2]) // 2; l = max(0, min(1920 - 560, x - 280)); grid(f"panel-{n}", [[ImageGrab.grab((l, 0, l + 560, 700))]]); key(27); time.sleep(.7); u.SetCursorPos(900, 600); time.sleep(.3)
    grid("bar", rows); stop(p); logs(out)
else:
    style = what; m = glass if what == "liquid" else dict(background_color="system", widget_style=what)
    def cfg(w, **k): return dict(wid, **dict(dict(off, **w), **dict(dict(m, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], resources_gpu=True, resources_network=True), **k)))
    keys = [("Stocks", dict(stocks=True)), ("Battery", dict(battery_hub=True)), ("ClaudeUsage", dict(claude_usage=True)), ("Resources", dict(resources=True)), ("Weather", dict(weather=True)), ("Music", dict(now_playing=True)), ("Steam", dict(steam_downloads=True))]
    p = start("after", out, **cfg(dict(stocks=True, weather=True))); time.sleep(8)
    for n, w in keys:
        key_ = {"Stocks": "stocks", "Battery": "battery", "ClaudeUsage": "claude_usage", "Resources": "resources", "Weather": "weather", "Music": "music", "Steam": "steam"}[n]
        conf(**cfg(w, widget_widths={key_: 40.0}, widget_forms={})); time.sleep(1.5); wake(); ps = parts(); r = ps.get(n); print("Z STAT", n, ps)
        if not r: continue
        rows = []; u.SetCursorPos(300, 300); time.sleep(.6); rest = ImageGrab.grab((r[0] - 12, 960, r[2] + 12, 1080))
        # Under the mouse, at the left end, the middle and the right end.
        hov = []
        for x in (r[0] + 14, (r[0] + r[2]) // 2, r[2] - 14): u.SetCursorPos(x, 1035); time.sleep(.7); hov.append(ImageGrab.grab((r[0] - 12, 960, r[2] + 12, 1080)))
        rows.append([rest] + hov)
        # Scrolling, slowed down to four times as long.
        if n not in ("Weather", "Steam", "Music"):
            conf(**cfg(w, widget_widths={key_: 40.0}, animation_ms=400)); wake(); r = parts().get(n, r); u.SetCursorPos((r[0] + r[2]) // 2, 1035); time.sleep(1); t = time.time(); wheel(1); rows.append(film((r[0] - 12, 960, r[2] + 12, 1080), [.04, .12, .2, .3, .4, .5, .65, .8, 1.0, 1.3], t))
            conf(**cfg(w, widget_widths={key_: 40.0})); wake()
        # Made wider and narrower by its edge, in small steps.
        r = parts()[n]; right_ = (r[0] + r[2]) / 2 > 960; x = r[2] - 2 if right_ else r[0] + 2; s = 1 if right_ else -1
        u.SetCursorPos(x, 1035); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); v = []; box = (r[0] - (12 if right_ else 330), 960, r[2] + (330 if right_ else 12), 1080)
        for i in range(1, 33):
            u.SetCursorPos(x + s * 9 * i, 1035); time.sleep(.03)
            if i % 2 == 0: v.append(ImageGrab.grab(box))
        time.sleep(.5); v.append(ImageGrab.grab(box))
        for i in range(32, 0, -1):
            u.SetCursorPos(x + s * 9 * i, 1035); time.sleep(.03)
            if i % 4 == 0: v.append(ImageGrab.grab(box))
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(1); v.append(ImageGrab.grab(box)); u.SetCursorPos(300, 300)
        rows += [v[i:i + 4] for i in range(0, len(v), 4)]; grid(f"{style}-{n}", rows)
        if what == "liquid" and n != "Stocks":
            conf(**cfg(w)); wake(); r = parts()[n]; x = (r[0] + r[2]) // 2 if n != "Music" else r[0] + 20; at(x, 1035); down(); time.sleep(1); l = max(0, min(1920 - 560, x - 280)); grid(f"dockpanel-{n}", [[ImageGrab.grab((l, 380, l + 560, 1080))]]); key(27); time.sleep(.5)
    stop(p); logs(out)
