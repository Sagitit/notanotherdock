from kit import *
exec(open(r".film\move.py").read().split("styles = [")[0].split("from kit import *")[1])
def go(which, out):
    one = dict(battery_hub=True, weather=True, widget_widths=dict(battery=40.0), pinned=base["pinned"][:3], status_area=False)
    p = start(which, out, **cfg("board", one, animation_ms=140)); time.sleep(8)
    for style in ("board", "tiles"):
        for w in ((40.0, 94.0, 200.0) if style == "board" else (94.0,)):
            conf(**cfg(style, dict(one, widget_widths=dict(battery=w)), animation_ms=140)); time.sleep(2)
            for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
            time.sleep(.8); r = parts()["Battery"]; print("Z STAT", which, style, w, parts()); x = (r[0] + r[2]) // 2; box = (r[0] - 60, 935, r[2] + 60, 1080)
            u.SetCursorPos(x, 1035); time.sleep(1.5); t = time.time(); wheel(1); v = film(box, [.0, .05, .1, .16, .22, .3, .4, .55, .75, 1.1, 1.8], t)
            time.sleep(1); a = film(box, [0, .3], time.time()); print("Z STAT still", ImageChops.difference(*a).crop((60, 40, a[0].width - 60, 140)).getbbox())
            u.SetCursorPos(x, 1035); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.08); d = []
            for i in range(24):
                u.SetCursorPos(x + int(46 * math.sin(i / 3)), 1035); time.sleep(.016)
                if i % 4 == 3: d.append(ImageGrab.grab(box))
            u.SetCursorPos(x, 1035); u.mouse_event(4, 0, 0, 0, 0); t = time.time(); d += film(box, [.1, .25, .5, 1.6], t); time.sleep(.5)
            stack(f"{which}-wave-{style}-{int(w)}", [row(v), row(d)]); u.SetCursorPos(300, 300)
        # A short film of it, for the video.
        if style == "board" and which == "after":
            conf(**cfg(style, dict(one, widget_widths=dict(battery=94.0)), animation_ms=140)); time.sleep(2)
            for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
            time.sleep(.8); r = parts()["Battery"]; x = (r[0] + r[2]) // 2; box = (r[0] - 110, 955, r[2] + 70, 1080); fr = []; t0 = time.time(); did = set()
            u.SetCursorPos(x, 1035); time.sleep(.5); t0 = time.time()
            def once(n, f):
                if n not in did: did.add(n); f()
            while (t := time.time() - t0) < 7:
                if t > .4: once(1, lambda: wheel(1))
                if t > 1.7: once(2, lambda: wheel(1))
                if t > 2.0: once(3, lambda: wheel(1))
                if 3.4 < t < 5.2: once(4, lambda: u.mouse_event(2, 0, 0, 0, 0)); u.SetCursorPos(x + int(38 * math.sin((t - 3.4) * 7)), 1035)
                if t > 5.2: once(5, lambda: u.mouse_event(4, 0, 0, 0, 0))
                fr.append((t, ImageGrab.grab(box)))
            print("Z STAT frames", len(fr)); keep = [min(fr, key=lambda f: abs(f[0] - i / 20)) [1] for i in range(140)]
            for k in range(0, 140, 28): stack(f"film{k // 28}", keep[k:k + 28])
    # At the side.
    for style in ("board", "flyouts"):
        side = dict(battery_hub=True, stocks=True, claude_usage=True, weather=True, pinned=base["pinned"][:3], status_area=True)
        conf(**cfg(style, side, dock_edge="left", animation_ms=900)); time.sleep(6)
        for i in range(8): u.SetCursorPos(50, 500 + 4 * i); time.sleep(.05)
        time.sleep(1); rows = [ImageGrab.grab((0, 0, 200, 1080))]
        for y in (120, 230, 340, 450): u.SetCursorPos(50, y); time.sleep(1.5); t = time.time(); wheel(1); rows += film((0, 0, 200, 1080), [.35, .7], t)
        time.sleep(3); send(f"{which}-side-{style}", row(rows).resize((sum(i.width + 6 for i in rows), 1080))); u.SetCursorPos(960, 300)
    stop(p); logs(out)
for which in ("before", "after"): go(which, rf"D:\out\{which}")
