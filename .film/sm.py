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
            for page in ("5:0", "0:0", "0:1"):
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
elif look != "bar":
    got = {}
    for which in ("before", "after"):
        p = start(which, out, **cfg(["stocks"], 20)); time.sleep(6)
        for n in names:
            for width in (20, 110, 160):
                conf(**cfg([n], width)); time.sleep(1.2)
                r = hover()
                got[which, n, width] = grab(list(r.values())[0]) if r else Image.new("RGB", (300, 75))
            # Moved to the dock from the bar along the top: how it looks at once.
            conf(**dict(cfg([n], 20), top_bar=True, background_color="liquid", liquid_widgets="color", **{k: v for k, v in L.items() if k != "background_color"})); time.sleep(1)
            conf(**cfg([n], 20)); r = hover()
            got[which, n, "moved"] = grab(list(r.values())[0]) if r else Image.new("RGB", (300, 75))
        stop(p)
    for i, group in enumerate((names[:4], names[4:])):
        if group:
            stack(f"small-{look}-{i}", [row([label(f"{n} {wh}")] + [got[wh, n, w] for w in (20, 110, 160, "moved")]) for n in group for wh in ("before", "after")])
else:
    rows = []
    for which in ("before", "after"):
        p = start(which, out, **dict(cfg(names), top_bar=True)); time.sleep(8)
        for size in ("small", "large"):
            conf(**dict(cfg(names), top_bar=True, bar_widgets={n.replace("_hub", "").replace("_usage", ""): size for n in names} | {n: size for n in names})); time.sleep(2)
            rows.append(row([label(f"{which} {size}"), ImageGrab.grab((520, 0, 1920, 40))]))
        stop(p)
    stack("small-bar", rows)
logs(out)
