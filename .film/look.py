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
            p = start(which, rf"D:\out\{which}{theme}{paper}", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True)
            got[theme, paper, which, "dock"] = shot()
            u.SetCursorPos(960, 1040); time.sleep(1.5); got[theme, paper, which, "hover"] = shot()
            got[theme, paper, which, "quick"] = panel("HarborDockQuickSettings")
            got[theme, paper, which, "center"] = panel("HarborDockCalendar")
            u.SetCursorPos(760, 1040); time.sleep(1); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.5)
            got[theme, paper, which, "menu"] = ImageGrab.grab((480, 600, 1200, 1080)); esc(); stop(p)
    for part in ("dock", "hover", "quick", "center", "menu"):
        rows = [[got[theme, paper, w, part] for w in ("before", "after")] for paper in PAPERS]
        a = rows[0][0]; im = Image.new("RGB", (a.width * 2 + 8, a.height * len(PAPERS) + 8 * len(PAPERS)), (255, 0, 255))
        for y, row in enumerate(rows):
            for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
        send(f"{part}-{theme}", im)
for theme in ("dark",):
    rows = []
    for paper in PAPERS:
        wall(paper); row = []
        for which in ("before", "after"):
            p = start(which, rf"D:\out\clock{which}", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=False); row.append(shot()); stop(p)
        rows.append(row)
    im = Image.new("RGB", (rows[0][0].width * 2 + 8, rows[0][0].height * len(rows) + 8 * len(rows)), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (g.width + 8), y * (g.height + 8)))
    send("clock-dark", im)
strip = []
p = start("after", r"D:\out\moving", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True)
wall("busy")
for shift in (0, 24, 48, 72):
    wall("moved", shift); strip.append(shot())
stop(p)
im = Image.new("RGB", (strip[0].width, strip[0].height * 4 + 24), (255, 0, 255))
for i, g in enumerate(strip): im.paste(g, (0, i * (g.height + 8)))
send("moving", im)
logs(r"D:\out\moving")
