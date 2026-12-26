import sys
from kit import *
import subprocess, json
from ctypes import wintypes as W
from PIL import ImageDraw
look = sys.argv[1]
out = r"D:\out\sl"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["SONG"] = "1"
off = {k: False for k in wid if isinstance(wid[k], bool)}
L = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0)
def cfg(on, **more):
    m = dict(L, liquid_widgets=look) if look == "color" else dict(background_color="system", widget_style=look)
    d = dict(off, **{n: True for n in on})
    return dict(wid, **dict(dict(d, **m), **dict(glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=True, pinned=base["pinned"][:5], widget_forms={}, stocks_scroll=False, **more)))
def bottom(): return ImageGrab.grab((0, 990, 1920, 1080))
def label(t, im):
    c = Image.new("RGB", (im.width + 90, im.height), "white"); ImageDraw.Draw(c).text((6, 36), t, fill="black"); c.paste(im, (90, 0)); return c
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
def hover():
    if os.path.exists(r"D:\parts.txt"): os.remove(r"D:\parts.txt")
    for i in range(34): u.SetCursorPos(150 + 50 * i, 1045); time.sleep(.02)
    time.sleep(.4)
    got = parts() if os.path.exists(r"D:\parts.txt") else {}
    u.SetCursorPos(1700, 500); time.sleep(1.0)
    return got
pair = dict(widget_order=["left:weather", "right:music"])
# The width slider in Settings, to its widest and back.
for which in ("before", "after"):
    os.environ["PAGE"] = "5:0"
    p = start(which, out, **cfg(["now_playing", "weather"], **pair)); time.sleep(3)
    s = subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(6)
    h = u.FindWindowW("HarborDockSettings", None)
    u.SetWindowPos(H(h), H(0), 60, 10, 1000, 900, 0x14); time.sleep(2)
    def where():
        k_, l, t, r, b = open(r"D:\slider.txt").read().split()
        pt = W.POINT(0, 0); u.ClientToScreen(H(h), C.byref(pt))
        return pt.x, pt.y, float(l), float(t), float(r), float(b)
    u.SetCursorPos(560, 500)
    for _ in range(8): u.mouse_event(0x800, 0, 0, -600, 0); time.sleep(.1)
    time.sleep(1.5); x0, y0, l, t, r, b = where()
    print("Z STAT slider", which, x0, y0, l, t, r, b)
    send(f"settings-{look}-{which}", ImageGrab.grab((60, 10, 1060, 910)))
    left, right, y = int(x0 + l) + 6, int(x0 + r) - 6, int(y0 + (t + b) / 2)
    frames = []
    u.SetCursorPos(left + 4, y); time.sleep(.5); down(); time.sleep(.8)
    for a, z in ((left + 4, right - 4), (right - 4, left + 4)):
        for i in range(1, 25):
            u.SetCursorPos(a + (z - a) * i // 24, y); time.sleep(.02); frames.append(bottom())
        time.sleep(.8); frames.append(bottom())
    up(); time.sleep(1.5); frames.append(bottom())
    print("Z STAT config", which, json.load(open(cfgd + r"\config.json")).get("widget_widths"))
    stack(f"slide-{look}-{which}", [label(f"{which} {i}", frames[i].crop((300, 0, 1900, 90))) for i in range(0, len(frames), 2)])
    u.PostMessageW(H(h), 0x10, 0, 0); time.sleep(1); stop(p)
logs(out)
