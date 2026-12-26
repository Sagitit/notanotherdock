import sys
from kit import *
what = sys.argv[1]
out = r"D:\out\try"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 0)
off = {k: False for k in wid if isinstance(wid[k], bool)}
FOUR = "MX mouse:46:1,Keychron keyboard:61:0,Arctis headset:12:0,DualSense:88:1"
REST = "MX mouse:73:0,Keychron keyboard:89:0"
def cfg(look, bar_on=False, only=None, **k):
    m = dict(background_color="liquid", liquid_widgets=look, liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    on = {n: True for n in (only or ("weather", "stocks", "resources", "battery_hub"))}
    return dict(wid, **dict(dict(off, **on), **dict(m, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=bar_on, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], **k)))
def run(which, devs, **c):
    os.environ["DEVS"] = devs
    p = start(which, out, **c); time.sleep(4)
    for i in range(20): u.SetCursorPos(500 + 45 * i, 1040); time.sleep(.05)
    time.sleep(.5); u.SetCursorPos(100, 500); time.sleep(1.5)
    return p, parts()
if what == "bar":
    for look in ("color", "glass", "board"):
        if os.path.exists(r"D:\bar.txt"): os.remove(r"D:\bar.txt")
        p, got = run("after", FOUR, **cfg(look, True))
        names = [l.strip().split("|") for l in open(r"D:\bar.txt")] if os.path.exists(r"D:\bar.txt") else []
        print("Z STAT", look, "bar widgets", names, "dock widgets", list(got))
        for name, x, y in names:
            x, y = int(x), int(y); box = (max(x - 300, 0), 0, min(x + 300, 1920), 700)
            at(x, y); time.sleep(1.0); before = ImageGrab.grab(box); shots = []; t0 = time.time()
            u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
            while time.time() - t0 < .7: shots.append((int((time.time() - t0) * 1000), ImageGrab.grab(box)))
            time.sleep(.8); shots.append((1500, ImageGrab.grab(box)))
            def tall(i):
                b = ImageChops.difference(before, i).convert("L").point(lambda v: 255 if v > 12 else 0).getbbox()
                return 0 if not b else b[3] - b[1]
            print("Z STAT", look, "topbar", name, [(t, tall(i)) for t, i in shots])
            key(0x1B); u.SetCursorPos(100, 800); time.sleep(1.0)
        stop(p)
if what == "battery":
    for look in ("color", "glass", "board", "tiles", "flyouts"):
        p, got = run("after", FOUR, **cfg(look, only=("battery_hub",))); r = got["Battery"]; cx = (r[0] + r[2]) // 2
        at(cx, 1042); down(); time.sleep(.6); box = (max(cx - 260, 0), 500, min(cx + 260, 1920), 1000); v = []
        for i in range(5): v.append(ImageGrab.grab(box)); time.sleep(.13)
        print("Z STAT", look, "panel moving", sum(ImageChops.difference(a, b).getbbox() is not None for a, b in zip(v, v[1:])))
        send(f"batt-{look}", v[-1]); key(0x1B); stop(p)
if what == "panels":
    for look in ("color", "glass", "board", "tiles", "flyouts"):
        for bar_on in (False, True):
            p, got = run("after", FOUR, **cfg(look, bar_on))
            for name, r in got.items():
                cx = (r[0] + r[2]) // 2
                at(cx, 1042); time.sleep(1.2)
                box = (max(cx - 260, 0), 420, min(cx + 260, 1920), 1000)
                before = ImageGrab.grab(box); shots = []; t0 = time.time()
                u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
                while time.time() - t0 < .7: shots.append((int((time.time() - t0) * 1000), ImageGrab.grab(box)))
                time.sleep(.8); shots.append((1500, ImageGrab.grab(box)))
                def tall(i):
                    b = ImageChops.difference(before, i).convert("L").point(lambda v: 255 if v > 12 else 0).getbbox()
                    return 0 if not b else b[3] - b[1]
                hs = [(t, tall(i)) for t, i in shots]
                print("Z STAT", look, "bar" if bar_on else "nobar", name, hs)
                pick = [s[1] for s in shots[:6]] + [shots[-1][1]]
                im = Image.new("RGB", (len(pick) * 266, 290), (255, 0, 255))
                for n, i in enumerate(pick): im.paste(i.resize((260, 290)), (n * 266, 0))
                send(f"{look}-{'bar' if bar_on else 'nobar'}-{name}", im)
                key(0x1B); u.SetCursorPos(100, 500); time.sleep(1.0)
            stop(p)
if what == "stocks":
    for look in ("color", "glass", "board"):
        for which in ("before", "after"):
            rows = []
            for width in (None, 240, 290, 320, 350, 420):
                c = cfg(look, only=("stocks",))
                if width: c["widget_widths"] = {"stocks": float(width)}
                p, got = run(which, REST, **c); r = got["Stocks"]; time.sleep(2)
                rows.append(ImageGrab.grab((r[0] - 6, 1000, r[2] + 6, 1080))); print("Z STAT", look, which, width, r[2] - r[0]); stop(p)
            stack(f"stocks-{look}-{which}", rows)
if what == "cpu":
    k.GetProcessTimes.argtypes = [H] + [C.POINTER(C.c_ulonglong)] * 4
    def cpu(p):
        t = [C.c_ulonglong() for _ in range(4)]; k.GetProcessTimes(H(int(p._handle)), *map(C.byref, t)); return (t[2].value + t[3].value) / 1e7
    def dwm_cpu(): return float(subprocess.run(["powershell", "-NoProfile", "-c", "(Get-Process dwm | Measure-Object CPU -Sum).Sum"], capture_output=True, text=True).stdout.strip() or 0)
    print("Z STAT cores", os.cpu_count(), "hz", dm.rest[-1])
    for look in ("board", "color"):
        for name, devs in (("rest", REST), ("charging", FOUR)):
            for which in ("before", "after", "before", "after"):
                p, got = run(which, devs, **cfg(look, only=("battery_hub",))); time.sleep(5)
                r = got["Battery"]; v = []
                for i in range(24): v.append(ImageGrab.grab((r[0], 1000, r[2], 1080)))
                changed = sum(ImageChops.difference(a, b).getbbox() is not None for a, b in zip(v, v[1:]))
                a, d, t = cpu(p), dwm_cpu(), time.time(); time.sleep(20); s = time.time() - t
                print("Z STAT cpu", look, name, which, "dock %.2f%%" % ((cpu(p) - a) / s * 100), "dwm %.2f%%" % ((dwm_cpu() - d) / s * 100), "changed", changed, flush=True); stop(p)
    # A panel open: the battery behind it keeps moving.
    p, got = run("after", FOUR, **cfg("color", only=("battery_hub",))); r = got["Battery"]
    at((r[0] + r[2]) // 2, 1042); down(); v = []
    for i in range(6): v.append(ImageGrab.grab((r[0], 1005, r[2], 1075))); time.sleep(.2)
    print("Z STAT moving with panel open", sum(ImageChops.difference(a, b).getbbox() is not None for a, b in zip(v, v[1:]))); key(0x1B); stop(p)
logs(out)
