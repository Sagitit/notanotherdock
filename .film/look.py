# TEMPORARY: the glass before and after over pale, dark and busy wallpapers.
from common import *
def wall(name):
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
for theme in ("dark", "light"):
    for paper in ("pale", "dark", "busy"):
        wall(paper)
        for which in ("before", "after"):
            p = start(which, rf"D:\out\{which}{theme}{paper}", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True)
            got[theme, paper, which, "dock"] = shot()
            stop(p); p = start(which, rf"D:\out\{which}{theme}{paper}pill", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=False, liquid_follow=True)
            got[theme, paper, which, "pill"] = shot(); stop(p)
            p = start(which, rf"D:\out\{which}{theme}{paper}", background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True)
            u.SetCursorPos(960, 1040); time.sleep(1.5); got[theme, paper, which, "hover"] = shot()
            got[theme, paper, which, "quick"] = panel("HarborDockQuickSettings")
            got[theme, paper, which, "center"] = panel("HarborDockCalendar")
            u.SetCursorPos(760, 1040); time.sleep(1); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.5)
            got[theme, paper, which, "menu"] = ImageGrab.grab((480, 600, 1200, 1080)); esc(); stop(p)
    for part in ("dock", "pill", "hover", "quick", "center", "menu"):
        rows = [[got[theme, paper, w, part] for w in ("before", "after")] for paper in ("pale", "dark", "busy")]
        a = rows[0][0]; im = Image.new("RGB", (a.width * 2 + 8, a.height * 3 + 16), (255, 0, 255))
        for y, row in enumerate(rows):
            for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
        send(f"{part}-{theme}", im)
logs(r"D:\out\afterdarkbusy")
