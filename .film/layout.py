from kit import *
what = sys.argv[1]; theme = "light" if what == "light" else "dark"
off = {k: False for k in wid if isinstance(wid[k], bool)}
A = dict(off, claude_usage=True, codex_usage=True, stocks=True, weather=True)
B = dict(off, resources=True, resources_network=True, battery_hub=True, steam_downloads=True, now_playing=True)
def cfg(style, w, **m): return dict(wid, **dict(dict(w, background_color="system", glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, magnification=1.0, widget_style=style, pinned=base["pinned"][2:3], status_area=False, corner_radius=21.0), **m))
# 125 %, like the screen it was seen on.
C.windll.user32.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
for which in ("before", "after"):
    out = rf"D:\out\{which}"; p = start(which, out, **cfg("board", A)); time.sleep(10)
    for style in ("board", "tiles", "flyouts"):
        for s, w in (("a", A), ("b", B)):
            for round_ in (21.0, 40.0):
                if round_ == 40.0 and style == "flyouts": continue
                conf(**cfg(style, w, corner_radius=round_)); time.sleep(3); [(u.SetCursorPos(900 + 4 * i, 1030), time.sleep(.05)) for i in range(8)]; time.sleep(.6)
                ps = parts(); u.SetCursorPos(300, 300); time.sleep(1); n0 = f"{which}-{style}-{s}-{int(round_)}"; print("Z STAT", n0, ps)
                Y = (930, 1080); L, R = max(0, min(r[0] for r in ps.values()) - 16), min(1920, max(r[2] for r in ps.values()) + 16)
                rows = [ImageGrab.grab((L, Y[0], R, Y[1]))]
                for n, r in ps.items():
                    u.SetCursorPos(r[0] + (r[2] - r[0]) // 4, 1030); time.sleep(1.1); rows.append(ImageGrab.grab((max(0, r[0] - 12), Y[0], min(1920, r[2] + 12), Y[1])))
                u.SetCursorPos(300, 300); W_ = max(rows[0].width, sum(r.width + 6 for r in rows[1:])); im = Image.new("RGB", (W_, 306)); im.paste(rows[0], (0, 0)); x = 0
                for r in rows[1:]: im.paste(r, (x, 156)); x += r.width + 6
                send(n0, im)
        if which == "after" and style == "board": 
            subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4); h = u.FindWindowW("HarborDockSettings", None); u.SetForegroundWindow(H(h))
            for i in range(5): u.keybd_event(0x11, 0, 0, 0); key(0x22); u.keybd_event(0x11, 0, 2, 0)
            time.sleep(1.5); pic(f"settings", rect("HarborDockSettings")); u.PostMessageW(H(h), 0x10, 0, 0); time.sleep(1)
    stop(p); logs(out)
