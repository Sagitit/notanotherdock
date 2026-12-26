import sys
from kit import *
look = sys.argv[1]
out = r"D:\out\d"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["DEVS"] = "MX mouse:84:0,MX keys:62:0,Headset:35:0"
off = {k: False for k in wid if isinstance(wid[k], bool)}
def cfg(name):
    m = dict(background_color="liquid", liquid_widgets=look, liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    return dict(wid, **dict(dict(off, **{name: True}), **dict(m, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], widget_widths={}, widget_forms={})))
for name, key_ in (("weather", "Weather"), ("battery_hub", "Battery"), ("stocks", "Stocks")):
    rows = []
    for which in ("before", "after"):
        p = start(which, out, **cfg(name)); time.sleep(5)
        for i in range(12): u.SetCursorPos(400 + 80 * i, 1045); time.sleep(.05)
        time.sleep(.6); r = parts()[key_]; y = 1045
        left = (r[0] + r[2]) / 2 < 960
        edge = r[0] + 2 if left else r[2] - 3
        out_ = -1 if left else 1
        box = (max(r[0] - 160, 0), 1005, min(r[2] + 160, 1920), 1080)
        shots = []
        for dist in (500, -500):
            u.SetCursorPos(edge, y); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.15)
            for i in range(1, 21): u.SetCursorPos(int(edge + out_ * dist * i / 20), y); time.sleep(.03)
            time.sleep(.6); shots.append(ImageGrab.grab(box)); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.07); shots.append(ImageGrab.grab(box)); time.sleep(1.5); shots.append(ImageGrab.grab(box))
            u.SetCursorPos(300, 500); time.sleep(.5)
            for i in range(12): u.SetCursorPos(400 + 80 * i, 1045); time.sleep(.05)
            time.sleep(.4); r = parts()[key_]; edge = r[0] + 2 if left else r[2] - 3
        im = Image.new("RGB", (sum(i.width + 8 for i in shots), shots[0].height), (255, 0, 255)); x = 0
        for i in shots: im.paste(i, (x, 0)); x += i.width + 8
        rows.append(im); stop(p)
    stack(f"drag-{look}-{name}", rows)
import subprocess, json
def clear():
    if os.path.exists(r"D:\draws.txt"): os.remove(r"D:\draws.txt")
def notes():
    d = {}
    if os.path.exists(r"D:\draws.txt"):
        for l in open(r"D:\draws.txt"):
            f = l.split()
            if f and f[0] == "D": d[f[1]] = (float(f[2]) / 1.25, int(f[3]))
    return d, {}
# The Width slider in Settings, dragged from end to end.
if look == "board":
    for which in ("before", "after"):
        for sub_ in range(0, 9):
            if os.path.exists(r"D:\slider.txt"): os.remove(r"D:\slider.txt")
            os.environ["PAGE"] = f"5:{sub_}"
            c = cfg("stocks")
            p = start(which, out, **c); subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(5)
            hit = os.path.exists(r"D:\slider.txt") and open(r"D:\slider.txt").read().split()
            if hit and hit[0] == "width:stocks": break
            u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1); stop(p)
        else:
            print("Z STAT slider not found", which); continue
        r = rect("HarborDockSettings"); l, t, rr, b = [float(v) for v in hit[1:]]; y = r[1] + int((t + b) / 2)
        x0, x1 = r[0] + int(l) + 12, r[0] + int(rr) - 12
        u.SetCursorPos(x0, y); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.3)
        got = []
        for i in range(13):
            clear(); u.SetCursorPos(int(x0 + (x1 - x0) * i / 12), y); time.sleep(.9)
            d, _ = notes(); saved = json.load(open(cfgd + r"\config.json")).get("widget_widths", {}).get("stocks")
            got.append((i, saved and round(saved), d.get("stocks") and round(d["stocks"][0])))
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5)
        print("Z STAT slider", which, "(step, saved, drawn)", got)
        pic(f"slider-{which}", r); stop(p)
logs(out)
