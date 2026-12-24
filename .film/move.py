from kit import *
off = {k: False for k in wid if isinstance(wid[k], bool)}
theme = "dark"
def cfg(style, w, **m): return dict(wid, **dict(dict(off, **w), **dict(dict(background_color="system", glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, magnification=1.0, widget_style=style, corner_radius=21.0), **m)))
C.windll.user32.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
def wheel(n): u.mouse_event(0x800, 0, 0, C.c_uint(-120 * n).value, 0)
def film(box, times, t0): 
    v = []
    for t in times:
        while time.time() - t0 < t: time.sleep(.004)
        v.append(ImageGrab.grab(box))
    return v
def row(v): 
    im = Image.new("RGB", (sum(i.width + 6 for i in v), max(i.height for i in v))); x = 0
    for i in v: im.paste(i, (x, 0)); x += i.width + 6
    return im
styles = [("board", {}), ("tiles", {}), ("flyouts", {}), ("soft", dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0))]
for which in ("before", "after"):
    out = rf"D:\out\{which}"; one = dict(stocks=True, battery_hub=True, claude_usage=True, widget_widths=dict(stocks=60.0, battery=40.0, claude_usage=60.0), pinned=base["pinned"][:3], status_area=False)
    p = start(which, out, **cfg("board", one)); time.sleep(8)
    for style, m in styles[1:2]:
        conf(**cfg("board" if style == "soft" else style, one, **dict(m, animation_ms=600, anim_speed=100.0))); time.sleep(4)
        for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
        time.sleep(1); ps = parts(); print("Z STAT", which, style, ps); rows = []
        for n, r in ps.items():
            box = (r[0] - 10, 935, r[2] + 10, 1080); u.SetCursorPos((r[0] + r[2]) // 2, 1035); time.sleep(2)
            t = time.time(); wheel(1); v = film(box, [.05, .15, .25, .4, .6, .85], t); wheel(1); v += film(box, [.95, 1.05, 1.2, 1.4, 1.7, 2.3], t); time.sleep(1); rows.append(row(v))
        stack(f"{which}-roll-{style}", rows); u.SetCursorPos(300, 300)
    # Made wider on a full dock.
    full = dict(claude_usage=True, codex_usage=True, stocks=True, weather=True, battery_hub=True, resources=True, resources_network=True, widget_widths=dict(claude_usage=60.0, stocks=60.0, battery=40.0, resources=60.0), status_area=True, widget_order=["left:weather", "left:battery", "left:stocks", "left:resources", "right:claude_usage", "right:codex_usage"], pinned=(base["pinned"] * 2)[:8])
    full["pinned"] = [dict(q, name=q["name"] + str(i)) for i, q in enumerate(full["pinned"])]
    for style in ("board", "flyouts"):
        conf(**cfg(style, full, animation_ms=100)); time.sleep(4)
        for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
        time.sleep(1); ps = parts(); print("Z STAT", which, "full", style, ps); rows = [ImageGrab.grab((0, 960, 1920, 1080))]
        for n in ("ClaudeUsage", "Stocks"):
            r = parts().get(n)
            if not r: continue
            right_ = r[0] > 960; x = r[2] - 2 if right_ else r[0] + 2; s = 1 if right_ else -1
            u.SetCursorPos(x, 1030); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
            for i in range(1, 41):
                u.SetCursorPos(x + s * 6 * i, 1030); time.sleep(.012)
                if i % 6 == 0: rows.append(ImageGrab.grab((0, 960, 1920, 1080)))
            time.sleep(.6); rows.append(ImageGrab.grab((0, 960, 1920, 1080)))
            for i in range(40, 12, -1):
                u.SetCursorPos(x + s * 6 * i, 1030); time.sleep(.012)
                if i % 9 == 0: rows.append(ImageGrab.grab((0, 960, 1920, 1080)))
            u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.2); u.SetCursorPos(300, 300); time.sleep(1); rows.append(ImageGrab.grab((0, 960, 1920, 1080)))
            for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
        stack(f"{which}-full-{style}", rows); u.SetCursorPos(300, 300)
    stop(p); logs(out)
