# TEMPORARY: the glass before and after over pale, dark and busy wallpapers.
from common import *
def wall(name, shift=0):
    if name == "tahoe":
        import urllib.request
        if not os.path.exists(r"D:\tahoe.bmp"):
            q = urllib.request.Request("https://images.macrumors.com/article-new/2025/05/macos-tahoe-control-center.jpg", headers={"User-Agent": "Mozilla/5.0"})
            src = Image.open(io.BytesIO(urllib.request.urlopen(q, timeout=60).read())).convert("RGB").resize((2000, 1125))
            src.crop((0, 340, 980, 891)).resize((1920, 1080), Image.BICUBIC).save(r"D:\tahoe.bmp")
        u.SystemParametersInfoW(20, 0, r"D:\tahoe.bmp", 3); time.sleep(1.5); return
    if name == "moved":
        ImageChops.offset(Image.open(r"D:\wall.bmp"), shift, 0).save(rf"D:\moved{shift}.bmp"); u.SystemParametersInfoW(20, 0, rf"D:\moved{shift}.bmp", 3); time.sleep(2.5); return
    if name == "busy": u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5); return
    w, h = 960, 540; im = Image.new("RGB", (w, h)); d = ImageDraw.Draw(im)
    for y in range(h):
        f = y / h
        d.line([(0, y), (w, y)], fill=(int(252 - 14 * f), int(246 - 20 * f), int(236 - 10 * f)) if name == "pale" else (int(10 + 22 * f), int(14 + 10 * f), int(34 + 30 * f)))
    for i, c in enumerate([(245, 215, 190), (200, 225, 245), (255, 255, 255)] if name == "pale" else [(60, 30, 90), (20, 70, 100), (120, 50, 60)]):
        d.ellipse((i * 330 - 80, 360 - i * 60, i * 330 + 260, 640 - i * 30), fill=c)
    f = rf"D:\{name}.bmp"; im.resize((1920, 1080), Image.BICUBIC).save(f); u.SystemParametersInfoW(20, 0, f, 3); time.sleep(1.5)
u.FindWindowW.restype = H
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.6)
def panel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): break
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): esc()
    print("Z STAT", cls, x, seen(cls)); u.SetCursorPos(500, 500); time.sleep(1.5)
    g = ImageGrab.grab((1360, 0, 1920, 860)); esc(); return g
got = {}
PAPERS = ("pale", "dark", "busy", "tahoe")
for theme in ("dark", "light"):
    for paper in PAPERS:
        wall(paper)
        for which in ("before", "after"):
            p = start(which, rf"D:\out\{which}{theme}{paper}", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True, search_shortcut="alt_space")
            got[theme, paper, which, "dock"] = shot()
            u.SetCursorPos(960, 1040); time.sleep(1.5); got[theme, paper, which, "hover"] = shot()
            got[theme, paper, which, "quick"] = panel("HarborDockQuickSettings")
            got[theme, paper, which, "center"] = panel("HarborDockCalendar")
            u.SetCursorPos(760, 1040); time.sleep(1); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.5)
            got[theme, paper, which, "menu"] = ImageGrab.grab((480, 600, 1200, 1080)); esc()
            u.keybd_event(18, 0, 0, 0); u.keybd_event(32, 0, 0, 0); u.keybd_event(32, 0, 2, 0); u.keybd_event(18, 0, 2, 0); time.sleep(1); u.keybd_event(78, 0, 0, 0); u.keybd_event(78, 0, 2, 0); time.sleep(1.5)
            got[theme, paper, which, "search"] = ImageGrab.grab((480, 300, 1440, 1080)); esc(); esc(); stop(p)
    for part in ("dock", "hover", "quick", "center", "menu", "search"):
        rows = [[got[theme, paper, w, part] for w in ("before", "after")] for paper in PAPERS]
        a = rows[0][0]; im = Image.new("RGB", (a.width * 2 + 8, a.height * len(PAPERS) + 8 * len(PAPERS)), (255, 0, 255))
        for y, row in enumerate(rows):
            for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
        send(f"{part}-{theme}", im)
# The top bar's widgets as glass, and cards on the desktop.
def sheet(key, rows):
    a = rows[0][0]; im = Image.new("RGB", (a.width * len(rows[0]) + 8, (a.height + 8) * len(rows)), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
    send(key, im)
bars, cards = {}, {}
for paper in PAPERS:
    wall(paper)
    for which in ("before", "after"):
        for widgets in ("glass", "color"):
            p = start(which, rf"D:\out\bar{which}{paper}{widgets}", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, liquid_follow=True, liquid_widgets=widgets)
            g = ImageGrab.grab((0, 0, 1920, 48)); w, h = g.size
            both = Image.new("RGB", (960, h * 2)); both.paste(g.crop((0, 0, 960, h)), (0, 0)); both.paste(g.crop((960, 0, 1920, h)), (0, h))
            bars[paper, which, widgets] = both; stop(p)
        p = start(which, rf"D:\out\cards{which}{paper}", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, liquid_follow=True, liquid_widgets="glass", weather=False, resources=False, now_playing=False, desktop_widgets=["weather-medium@120,120", "batteries-small@520,120", "clock-small@720,120"])
        cards[paper, which] = ImageGrab.grab((80, 80, 960, 340)); stop(p)
for widgets in ("glass", "color"):
    sheet(f"bar-{widgets}", [[bars[paper, w, widgets] for w in ("before", "after")] for paper in PAPERS])
sheet("cards", [[cards[paper, w] for w in ("before", "after")] for paper in PAPERS])
# The control center's editing view: how it looks, and how many lens pictures it takes.
def drew(out):
    return sum(open(f, errors="replace").read().count("lens drew") for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True))
os.environ["HARBOR_LENS_TRACE"] = "1"
wall("tahoe"); edits = {}
for which in ("before", "after"):
    out = rf"D:\out\edit{which}"
    p = start(which, out, background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, liquid_follow=True)
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen("HarborDockQuickSettings"): break
        if seen("HarborDockCalendar"): esc()
    u.SetCursorPos(500, 500); time.sleep(2)
    n0 = drew(out); at(1731, 435); down(); time.sleep(2); n1 = drew(out)
    u.SetCursorPos(500, 500); time.sleep(1); edits[which] = ImageGrab.grab((1360, 0, 1920, 1080))
    print("Z STAT editing", which, "lens draws while it opened", n1 - n0, "seen", seen("HarborDockQuickSettings"))
    time.sleep(2); esc(); esc(); stop(p)
del os.environ["HARBOR_LENS_TRACE"]
sheet("editing", [[edits["before"], edits["after"]]])
# In Arabic the windows are mirrored: the glass must still show what is right behind it.
for paper in ("busy", "tahoe"):
    wall(paper)
    for which in ("before", "after"):
        p = start(which, rf"D:\out\arabic{which}{paper}", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, language="ar", liquid_widgets="glass")
        got["arabic", paper, which] = shot()
        bars["ar", paper, which] = ImageGrab.grab((960, 0, 1920, 48))
        for x in range(30, 620, 14):
            at(x, 14); down()
            if seen("HarborDockQuickSettings"): break
            if seen("HarborDockCalendar"): esc()
        u.SetCursorPos(900, 500); time.sleep(1.5); got["arabic", paper, which, "quick"] = ImageGrab.grab((0, 0, 560, 860)); esc(); stop(p)
for key, parts in (("arabic-dock", ()), ("arabic-quick", ("quick",))):
    rows = [[got[("arabic", paper, w) + parts] for w in ("before", "after")] for paper in ("busy", "tahoe")]
    a = rows[0][0]; im = Image.new("RGB", (a.width * 2 + 8, a.height * 2 + 8), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
    send(key, im)
sheet("arabic-bar", [[bars["ar", paper, w] for w in ("before", "after")] for paper in ("busy", "tahoe")])
wall("pale")
for which in ("before", "after"):
    p = start(which, rf"D:\out\clock{which}", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=False); got["clock", which] = shot(); stop(p)
im = Image.new("RGB", (got["clock", "before"].width, got["clock", "before"].height * 2 + 8), (255, 0, 255))
for y, which in enumerate(("before", "after")): im.paste(got["clock", which], (0, y * (got["clock", which].height + 8)))
send("clock-pale", im)
# The film: the glass while what's behind it moves (the wallpaper is what shows through here),
# then the pointer sweeping the dock and a panel opening, grabbed as fast as they come.
p = start("after", r"D:\out\moving", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True)
wall("busy")
for i in range(36):
    wall("moved", 12 * i); send(f"move{i:02d}", ImageGrab.grab((300, 780, 1620, 1080)))
wall("busy"); time.sleep(1)
frames = []; t0 = time.perf_counter()
while (t := time.perf_counter() - t0) < 3.0:
    u.SetCursorPos(int(960 - 420 * math.cos(t * 2.1)), 1040); frames.append((t, ImageGrab.grab((300, 780, 1620, 1080))))
u.SetCursorPos(500, 500); time.sleep(1.5)
print("Z STAT hover frames", len(frames))
for i, (t, g) in enumerate(frames[:: max(1, len(frames) // 45)]): send(f"hover{i:02d}", g)
x = 1890
for x in range(1890, 1300, -14):
    at(x, 14); down()
    if seen("HarborDockQuickSettings"): break
    if seen("HarborDockCalendar"): esc()
esc(); time.sleep(1.5); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
frames = []; t0 = time.perf_counter()
while time.perf_counter() - t0 < 1.4: frames.append(ImageGrab.grab((1360, 0, 1920, 860)))
print("Z STAT open frames", len(frames))
for i, g in enumerate(frames[:: max(1, len(frames) // 30)]): send(f"open{i:02d}", g)
esc(); stop(p)
logs(r"D:\out\moving")
