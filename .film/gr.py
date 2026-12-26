import sys
from kit import *
import subprocess
from PIL import ImageDraw
look = sys.argv[1]
out = r"D:\out\sm"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["DEVS"] = "MX mouse:84:0,MX keys:62:0,Headset:35:0"
off = {k: False for k in wid if isinstance(wid[k], bool)}
names = [k for k in off]
L = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0)
def cfg(on, width=None, **more):
    lk = "color" if look == "bar" else look
    m = dict(L, liquid_widgets=lk) if lk in ("color", "glass") else dict(background_color="system", widget_style=lk)
    d = dict(off, **{n: True for n in on})
    return dict(wid, **dict(dict(d, **m), **dict(glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], widget_widths={n: width for n in on} if width else {}, widget_forms={}, **more)))
def hover():
    if os.path.exists(r"D:\parts.txt"): os.remove(r"D:\parts.txt")
    for i in range(16): u.SetCursorPos(200 + 100 * i, 1045); time.sleep(.04)
    time.sleep(.4)
    got = parts() if os.path.exists(r"D:\parts.txt") else {}
    u.SetCursorPos(300, 500); time.sleep(1.0)
    return got
def grab(r):
    c = (r[0] + r[2]) // 2
    return ImageGrab.grab((max(c - 150, 0), 1005, min(c + 150, 1920), 1080))
def label(text, w=130):
    im = Image.new("RGB", (w, 75), "white"); ImageDraw.Draw(im).text((8, 32), text, fill="black"); return im
def row(ims):
    im = Image.new("RGB", (sum(i.width + 6 for i in ims), max(i.height for i in ims)), (255, 0, 255)); x = 0
    for i in ims: im.paste(i, (x, 0)); x += i.width + 6
    return im
if look == "set":
    for bg in ("liquid", "system"):
        look = "color" if bg == "liquid" else "board"
        rows = {}
        for which in ("before", "after"):
            for page in ("5", "0:0", "0:2"):
                os.environ["PAGE"] = page
                c = cfg(["weather"])
                p = start(which, out, **c); subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(6)
                for big in (False, True):
                    h = u.FindWindowW("HarborDockSettings", None)
                    if not h: continue
                    if big: u.ShowWindow(H(h), 3)
                    else: u.SetWindowPos(H(h), H(0), 60, 20, 900, 860, 0x14)
                    time.sleep(2.5); r = rect("HarborDockSettings")
                    rows[page, big, which] = ImageGrab.grab((max(r[0], 0), max(r[1], 0), min(r[2], 1920), min(r[3], 1040)))
                u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1); stop(p)
        for (page, big, which), im in rows.items():
            pic(f"set-{bg}-{page.replace(':', '')}-{'wide' if big else 'narrow'}-{which}", None) if False else send(f"set-{bg}-{page.replace(':', '')}-{'wide' if big else 'narrow'}-{which}", im)
else:
    import json
    def widths(): return {k: round((v[2] - v[0]) / 1.25) for k, v in hover().items()}
    def outer(n):
        r = hover()[n]; left = (r[0] + r[2]) / 2 < 960
        return (r[0] + 2 if left else r[2] - 3), (-1 if left else 1), r
    KEY = {"battery_hub": "battery"}
    def one(n, width):
        c = cfg([n]); c["widget_widths"] = {KEY.get(n, n): width}; return c
    KEY = {"battery_hub": "battery"}
    def one(n, width):
        c = cfg([n]); c["widget_widths"] = {KEY.get(n, n): width}; return c
    three = "MX mouse:84:1,MX keys:62:0,PlayStation controller:15:0"
    cases = (("weather", "weather", None, (20, 180, 260, 900)), ("three", "battery_hub", three, (20, 180, 320, 900)), ("one", "battery_hub", "PlayStation controller:84:1", (20, 140, 180, 900)))
    got = {}
    for which in ("before", "after"):
        for tag, n, devs, ws in cases:
            os.environ["DEVS"] = devs or three
            p = start(which, out, **one(n, ws[0])); time.sleep(6)
            for width in ws:
                conf(**one(n, width)); time.sleep(3)
                r = hover()
                if r:
                    r = list(r.values())[0]; c = (r[0] + r[2]) // 2
                    got[which, tag, width] = ImageGrab.grab((max(c - 300, 0), 990, min(c + 300, 1920), 1080))
                    print("Z STAT grow", look, which, tag, width, round((r[2] - r[0]) / 1.25))
                else: got[which, tag, width] = Image.new("RGB", (600, 90))
            stop(p)
    for tag, n, devs, ws in cases:
        stack(f"more-{look}-{tag}", [row([label(f"{tag} {wh}")] + [got[wh, tag, w] for w in ws]) for wh in ("before", "after")])
logs(out)
