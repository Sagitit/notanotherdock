from kit import *
theme = sys.argv[1]
off = {k: False for k in wid if isinstance(wid[k], bool)}
A = dict(off, now_playing=True, weather=True, resources=True, resources_gpu=True, resources_network=True, claude_usage=True)
B = dict(off, steam_downloads=True, stocks=True, battery_hub=True, codex_usage=True)
few = base["pinned"][2:4]
def cfg(style, w): return dict(wid, **dict(w, background_color="system", glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, magnification=1.0, widget_style=style, pinned=few))
def dock(n): r = rect("HarborDock") or rect("HarborDockWindow"); print("Z STAT", n, r, parts()); pic(n, (0, 940, 1920, 1080))
for which in (("before", "after") if theme == "dark" else ("after",)):
    out = rf"D:\out\{which}{theme}"; p = start(which, out, **cfg("board", A)); time.sleep(8)
    for style in (("board", "flyouts", "tiles") if which == "after" else ("old",)):
        for s, w in (("a", A), ("b", B)):
            conf(**cfg(style, w)); u.SetCursorPos(300, 300); time.sleep(3); [(u.SetCursorPos(1200 + 4 * i, 1040), time.sleep(.05)) for i in range(8)]; time.sleep(.5); u.SetCursorPos(300, 300); time.sleep(1); dock(f"{which}-{style}-{s}-{theme}")
            if which == "after" and s == "b" and "Stocks" in parts():
                r = parts()["Stocks"]; u.SetCursorPos(r[0] + 40, 1040); time.sleep(1.5); pic(f"hover-{style}-{theme}", (0, 940, 1920, 1080)); u.SetCursorPos(300, 300); time.sleep(.6)
            for n, r in list(parts().items()):
                x, y = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
                if n == "Music": x = r[0] + 24
                at(x, y)
                if which == "before": time.sleep(1.2)
                else: down(); u.SetCursorPos(x, 300); time.sleep(.8)
                l = max(0, min(1920 - 620, x - 310)); pic(f"{which}-{style}-{n}-{theme}", (l, 380, l + 620, 1080))
                if which == "after": key(27); time.sleep(.5); print("Z STAT menu gone", rect("HarborDockMenu"))
                u.SetCursorPos(300, 300); time.sleep(.6)
        if which == "after":
            conf(**dict(cfg(style, dict(A, battery_hub=True, stocks=True)), dock_edge="left")); time.sleep(3); pic(f"side-{style}-{theme}", (0, 0, 260, 1080))
    stop(p); logs(out)
