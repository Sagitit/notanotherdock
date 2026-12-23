from kit import *
S = {}
for which in ("before", "after"):
    for theme in ("dark", "light"):
        out = rf"D:\out\same{which}{theme}"; p = start(which, out, **dict(wid, background_color="acrylic", glass_theme=theme, show_in_recordings=True, clock_seconds=False, now_playing=False, weather=False, stocks=False, resources=False, battery_hub=False, codex_usage=False, claude_usage=False, weather_city="", magnification=1.0)); time.sleep(3)
        def snap(n, box=None): S[which, theme, n] = ImageGrab.grab(box)
        snap("dock", (0, 940, 1920, 1080))
        subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4); r = rect("HarborDockSettings"); X, Y = r[:2]
        print("Z STAT", which, r); snap("settings", r)
        h = r[3] - r[1]
        for i in range(9): at(X + 95, Y + 110 + 40 * i); down(); at(X + 500, Y + 20); time.sleep(.5); snap(f"page{i}", r)
        for i in range(3): u.SetCursorPos(X + 600, Y + 200 + 90 * i); time.sleep(.6); snap(f"hover{i}", r)
        u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
        d = rect("HarborDockWindow") or rect("HarborDock"); print("Z STAT dock", d)
        at(820, 1040); right(); at(820, 960); snap("iconmenu", (500, 600, 1200, 1000)); key(27); away()
        x1 = max(x for x in range(960, 1919) if True)
        im = ImageGrab.grab((0, 1000, 1920, 1080)); send(f"strip-{which}-{theme}", im)
        for n, x in (("clock", 1230), ("quick", 1200), ("tray", 1150)): at(x, 1040); down(); time.sleep(.8); snap(n, (700, 100, 1900, 990)); key(27); away(); time.sleep(.5)
        stop(p)
for (w, t, n), a in S.items():
    if w == "before":
        b = S["after", t, n]; print("Z STAT SAME", t, n, a.size == b.size, ImageChops.difference(a.convert("RGB"), b.convert("RGB")).getbbox() if a.size == b.size else (a.size, b.size))
        if a.size == b.size and (bb := ImageChops.difference(a.convert("RGB"), b.convert("RGB")).getbbox()):
            c = Image.new("RGB", (a.width * 2, a.height)); c.paste(a, (0, 0)); c.paste(b, (a.width, 0)); send(f"diff-{t}-{n}", c)
