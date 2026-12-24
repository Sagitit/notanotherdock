from nc import *
all_ = dict(top_bar=False, clock=True, status_area=True, weather=True, stocks=True, battery_hub=True, resources=True, now_playing=True)
for th in ("dark", "light"):
    for name, more in (("a", dict(claude_usage=True, codex_usage=False, now_playing=False)), ("b", dict(weather=False, stocks=False, battery_hub=False, codex_usage=True))):
        p, c = begin(name + th, **dict(all_, theme=th, glass_theme=th, **more)); u.SetCursorPos(960, 300); time.sleep(3); shot_(f"dock-{name}-{th}", (0, 900, sw, sh))
        if th == "dark" or name == "a":
            rows = []; last = None
            for x in range(40, 1900, 75):
                nudge(x, 1034); time.sleep(.5)
                if 0.36 * sw < x < 0.66 * sw: continue
                a = ImageGrab.grab((0, 0, sw, 900)); down(); time.sleep(1.3); b = ImageGrab.grab((0, 0, sw, 900)); bb = ImageChops.difference(a.convert("RGB"), b.convert("RGB")).point(lambda v: 255 if v > 12 else 0).getbbox()
                if bb and bb[2] - bb[0] > 80 and bb[3] - bb[1] > 60:
                    g = b.crop((max(0, bb[0] - 20), max(0, bb[1] - 20), min(sw, bb[2] + 20), 900))
                    if last is None or last.size != g.size or ImageChops.difference(last, g).point(lambda v: 255 if v > 40 else 0).getbbox(): rows.append(g); last = g
                key(0x1B); time.sleep(.7); u.SetCursorPos(960, 300); subprocess.run(["taskkill", "/F", "/IM", "msedge.exe"], capture_output=True); time.sleep(.3)
            print("Z STAT", name, th, len(rows), [r.size for r in rows])
            w = sum(r.width + 8 for r in rows[:14]); h = max([r.height for r in rows] or [1]); im = Image.new("RGB", (max(w, 1), h)); X = 0
            for r in rows[:14]: im.paste(r, (X, h - r.height)); X += r.width + 8
            send(f"panels-{name}-{th}", im)
        stop(p)
