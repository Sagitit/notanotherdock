import sys
from kit import *
look = sys.argv[1]
out = r"D:\out\s"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["DEVS"] = "MX mouse:84:0"
off = {k: False for k in wid if isinstance(wid[k], bool)}
def cfg(name):
    m = dict(background_color="liquid", liquid_widgets=look, liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    return dict(wid, **dict(dict(off, **{name: True}), **dict(m, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], widget_widths={}, widget_forms={})))
import json
import ctypes as C
def shot(r): return ImageGrab.grab((max(r[0] - 20, 0), 1005, min(r[2] + 20, 1920), 1080))
def row(ims):
    im = Image.new("RGB", (sum(i.width + 8 for i in ims), ims[0].height), (255, 0, 255)); x = 0
    for i in ims: im.paste(i, (x, 0)); x += i.width + 8
    return im
def sweep():
    for i in range(12): u.SetCursorPos(400 + 80 * i, 1045); time.sleep(.05)
rows = []
for on in (True, False):
    c = dict(cfg("stocks"), widget_widths={"stocks": 120}, stocks_scroll=on)
    p = start("after", out, **c); time.sleep(5); sweep(); r = parts()["Stocks"]; u.SetCursorPos(300, 500)
    shots = []
    for i in range(4): shots.append(shot(r)); time.sleep(5.3)
    rows.append(row(shots))
    if on:
        sweep(); u.SetCursorPos((r[0] + r[2]) // 2, 1045); time.sleep(1)
        shots = []
        for i in range(4): shots.append(shot(r)); time.sleep(5.3)
        rows.append(row(shots))
    stop(p)
stack("scroll-on-hovered-off", rows)
# The top bar: only a widget's left edge resizes it.
class CI(C.Structure): _fields_ = [("size", C.c_uint32), ("flags", C.c_uint32), ("cursor", C.c_void_p), ("x", C.c_long), ("y", C.c_long)]
u.LoadCursorW.restype = C.c_void_p
sizewe = u.LoadCursorW(None, C.c_void_p(32644))
def cursor():
    i = CI(); i.size = C.sizeof(CI); u.GetCursorInfo(C.byref(i)); return "resize" if i.cursor == sizewe else "plain"
def bar():
    got = {}
    for l in open(r"D:\bar.txt"):
        f = l.strip().split("|"); got[f[0]] = (int(f[1]), int(f[2]), int(f[3]))
    return got
c = dict(cfg("stocks"), background_color="liquid", liquid_widgets="color", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0, top_bar=True, stocks=True, weather=True, weather_city="London")
p = start("after", out, **c); time.sleep(8)
for name in bar():
    for side in ("left", "right"):
        l, r_, y = bar()[name]; x = l + 2 if side == "left" else r_ - 3
        u.SetCursorPos(x, y + 1); time.sleep(.2); u.SetCursorPos(x, y); time.sleep(.6); cur = cursor()
        before = (l, r_); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.2)
        for i in range(1, 16): u.SetCursorPos(x - 8 * i, y); time.sleep(.03)
        time.sleep(.6); pic(f"bar-{name}-{side}", (900, 0, 1920, 50)); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.5)
        u.SetCursorPos(300, 500); time.sleep(1)
        saved = {k: v for k, v in json.load(open(cfgd + r"\config.json")).items() if "bar" in k and isinstance(v, dict)}
        print("Z STAT bar", name, side, "cursor", cur, "before", before, "after", bar()[name][:2], "saved", saved)
stop(p)
logs(out)
