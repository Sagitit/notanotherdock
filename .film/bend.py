# TEMPORARY: the glass with the edge bend at 3 (as set on the person's PC): columns are the dock
# as released, the new one, and the new one at the default bend of 24; rows are wallpapers.
from common import *
def wall(name):
    if name == "tahoe":
        import urllib.request
        if not os.path.exists(r"D:\tahoe.bmp"):
            q = urllib.request.Request("https://images.macrumors.com/article-new/2025/05/macos-tahoe-control-center.jpg", headers={"User-Agent": "Mozilla/5.0"})
            src = Image.open(io.BytesIO(urllib.request.urlopen(q, timeout=60).read())).convert("RGB").resize((2000, 1125))
            src.crop((0, 340, 980, 891)).resize((1920, 1080), Image.BICUBIC).save(r"D:\tahoe.bmp")
        u.SystemParametersInfoW(20, 0, r"D:\tahoe.bmp", 3); time.sleep(1.5); return
    if name == "busy": u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5); return
    w, h = 960, 540; im = Image.new("RGB", (w, h)); d = ImageDraw.Draw(im)
    for y in range(h):
        f = y / h
        d.line([(0, y), (w, y)], fill=(int(252 - 14 * f), int(246 - 20 * f), int(236 - 10 * f)))
    for i, c in enumerate([(245, 215, 190), (200, 225, 245), (255, 255, 255)]):
        d.ellipse((i * 330 - 80, 360 - i * 60, i * 330 + 260, 640 - i * 30), fill=c)
    f = rf"D:\{name}.bmp"; im.resize((1920, 1080), Image.BICUBIC).save(f); u.SystemParametersInfoW(20, 0, f, 3); time.sleep(1.5)
u.FindWindowW.restype = H
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.6)
def key(c): u.keybd_event(c, 0, 0, 0); u.keybd_event(c, 0, 2, 0)
def search(): u.keybd_event(18, 0, 0, 0); key(32); u.keybd_event(18, 0, 2, 0)
def openpanel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): return True
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): esc()
    return False
def panel(cls):
    print("Z STAT", cls, openpanel(cls)); u.SetCursorPos(500, 500); time.sleep(1.5)
    g = ImageGrab.grab((1360, 0, 1920, 860)); esc(); return g
def sheet(k, rows):
    a = rows[0][0]; im = Image.new("RGB", ((a.width + 8) * len(rows[0]) - 8, (a.height + 8) * len(rows)), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
    send(k, im)
FIND = (600, 480, 1320, 1080)
def opts(theme, **more): return dict(background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True, search_shortcut="alt_space", **more)
got = {}
COLUMNS = (("before", 3.0), ("after", 3.0), ("after", 24.0))
PAPERS = ("tahoe", "busy")
for paper in PAPERS:
    wall(paper)
    for which, bend in COLUMNS:
        p = start(which, rf"D:\out\bend{which}{paper}{int(bend)}", **opts("dark", liquid_bend=bend, liquid_widgets="color"))
        got[paper, which, bend, "dock"] = shot()
        got[paper, which, bend, "quick"] = panel("HarborDockQuickSettings")
        got[paper, which, bend, "center"] = panel("HarborDockCalendar")
        search(); time.sleep(2)
        for c in "NOTEP": key(ord(c)); time.sleep(.04)
        time.sleep(1.5); got[paper, which, bend, "search"] = ImageGrab.grab(FIND); esc(); esc()
        stop(p)
for part in ("dock", "quick", "center", "search"):
    sheet("bend-" + part, [[got[paper, w, b, part] for w, b in COLUMNS] for paper in PAPERS])
