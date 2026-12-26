import sys
from kit import *
import subprocess, json
from PIL import ImageDraw
look = sys.argv[1]
out = r"D:\out\rs"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["SONG"] = "1"
off = {k: False for k in wid if isinstance(wid[k], bool)}
L = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0)
def cfg(on, **more):
    m = dict(L, liquid_widgets=look) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    d = dict(off, **{n: True for n in on})
    return dict(wid, **dict(dict(d, **m), **dict(glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=True, pinned=base["pinned"][:5], widget_forms={}, stocks_scroll=False, **more)))
def bottom(): return ImageGrab.grab((0, 990, 1920, 1080))
def label(t, im):
    c = Image.new("RGB", (im.width + 90, im.height), "white"); ImageDraw.Draw(c).text((6, 36), t, fill="black"); c.paste(im, (90, 0)); return c
def hover():
    if os.path.exists(r"D:\parts.txt"): os.remove(r"D:\parts.txt")
    for i in range(34): u.SetCursorPos(150 + 50 * i, 1045); time.sleep(.02)
    time.sleep(.4)
    got = parts() if os.path.exists(r"D:\parts.txt") else {}
    u.SetCursorPos(1700, 500); time.sleep(1.0)
    return got
for which in ("before", "after"):
    # The weather's letters, over a dark and a light wallpaper.
    if look in ("color", "glass"):
        rows = []
        for tone, rgb in (("dark", (20, 22, 40)), ("light", (236, 236, 240))):
            Image.new("RGB", (1920, 1080), rgb).save(rf"D:\{tone}.bmp"); u.SystemParametersInfoW(20, 0, rf"D:\{tone}.bmp", 3); time.sleep(2)
            for width in (100, 260):
                p = start(which, out, **cfg(["weather"], widget_order=["left:weather"], widget_widths={"weather": width})); time.sleep(9)
                r = hover()["Weather"]; rows.append(bottom().crop((max(r[0] - 30, 0), 0, r[2] + 30, 90))); stop(p)
        stack(f"weather-{look}-{which}", rows)
logs(out)
