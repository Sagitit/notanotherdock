# TEMPORARY: films resizing and moving in the control center.
import ctypes as C, base64, io, json, os, subprocess, sys, time, traceback
from PIL import Image, ImageGrab
import numpy as np, uiautomation as auto
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(2)
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
yy, xx = np.mgrid[:1080, :1920]
a = np.stack([90 + 110 * yy / 1080, 70 + 60 * yy / 1080, 140 + 30 * np.sin((xx + yy) / 90)], -1).astype("uint8")
Image.fromarray(a).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
exe, look = sys.argv[1], sys.argv[2]
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, magnification=1.25, animation_ms=500, glass_theme="dark", theme="dark", show_in_recordings=True, move_hint_seen=True, top_bar=look == "bar",
    background_color="acrylic" if look == "win" else "liquid", liquid_bend=24.0, liquid_blur=1.0, liquid_vivid=1.55, liquid_dark=0.0, liquid_rim=0.0)
if look == "rtl": base["language"] = "ar"
json.dump(base, open(cfgd + r"\config.json", "w", encoding="utf-8"))
open(cfgd + r"\run-without-installing.txt", "w").write(os.path.abspath(exe)); open(cfgd + r"\setup-done", "w").write("1")
full = look == "full"
tiles = "wifi bluetooth power-mode night-light mute dark-mode".split() + ("snip project cast accessibility live-captions".split() if full else [])
open(cfgd + r"\quick-tiles.txt", "w").write("\n".join(tiles) + "\n")
if look != "full": open(cfgd + r"\quick-layout.txt", "w").write("playing-at 1\nplaying large 2 0\nwifi medium 0 0\nbluetooth medium 0 1\npower-mode small 0 2\nnight-light small 1 2\nmute small 2 2\ndark-mode small 3 2\n")
def put(name, im, q=72):
    b = io.BytesIO(); im.convert("RGB").save(b, "JPEG", quality=q); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("ZPIC", name, i // 4000, s[i:i + 4000], flush=True)
def nodes(p):
    out = {}
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=4):
        if c.ProcessId == p.pid:
            r = c.BoundingRectangle; out[c.Name] = (r.left, r.top, r.right, r.bottom)
    return out
def find(p, *names):
    for n, r in nodes(p).items():
        if any(x.lower() in n.lower() for x in names) and r[2] > r[0]: return r
    raise Exception(f"no {names} in {list(nodes(p))}")
pos = [960, 200]
def move(x, y):
    pos[:] = [x, y]; u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0)
down = lambda: u.mouse_event(2, 0, 0, 0, 0)
up = lambda: u.mouse_event(4, 0, 0, 0, 0)
def click(r):
    move((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(.3); down(); time.sleep(.05); up()
frames, box, t0 = [], None, 0
def snap(tag):
    im = ImageGrab.grab(box); frames.append((tag, time.time() - t0, im))
def go(tag, x, y, secs):
    sx, sy = pos; s = time.time()
    while (k := (time.time() - s) / secs) < 1: move(sx + (x - sx) * k, sy + (y - sy) * k); snap(tag)
    move(x, y); snap(tag)
def wait(tag, secs):
    s = time.time()
    while time.time() - s < secs: snap(tag); time.sleep(.02)
p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(14)
try:
    ar = look == "rtl"
    if ar: print("NODES", {k.encode("unicode_escape").decode(): v for k, v in nodes(p).items()})
    n = nodes(p); print("dock", [k.encode("ascii", "replace").decode() for k in n])
    click(find(p, *(["Quick Settings"] if look == "bar" else []), *([] if look == "bar" else ["Volume"]), *[] if look == "bar" else ["Quick Settings", "Control Center", "Network, sound", "Ethernet", "Network", "Volume", "الإعدادات السريعة", "الشبكة", "مستوى الصوت"])); time.sleep(2)
    click(find(p, "Edit buttons", "تعديل", "تحرير")); time.sleep(1.5); move(960, 100); time.sleep(.4)
    n = {k: v for k, v in nodes(p).items() if not ar}; print("panel", n)
    power = lambda: find(p, "Remove Power mode", "إزالة وضع الطاقة")
    night = lambda: find(p, "Remove Night light", "إزالة الإضاءة الليلية")
    r = power(); print("power", r, "night", night())
    box = (max(0, r[0] - (215 if ar else 290 if look == "win" else 60)), 0, 0, 1080); box = (box[0], 0, min(1920, box[0] + 440), 1080); t0 = time.time()
    cell = r[2] - r[0]; step = night()[0] - r[0]; print("cell", cell, step)
    step = 108 if look == "win" else step; down_by = 96 if look == "win" else abs(step)
    # Grow by the corner.
    def corner():
        r = power(); return (r[0] + 7 if ar else r[2] - 7, r[3] - 7)
    c = corner(); move(*c); time.sleep(.3); wait("a-rest", .1); down()
    go("b-grow", c[0] + step, c[1] + down_by, .9); wait("c-held-big", .5); print("held big", night())
    # Back and out again while held.
    go("d-back", c[0], c[1], .6); wait("e-held-small", .5); print("held small", night())
    go("f-grow", c[0] + step, c[1] + down_by, .6); wait("g-held-big", .4); up(); wait("h-let-go", .7); print("let go big", power(), night())
    c = corner(); move(*c); time.sleep(.2); down(); go("i-shrink", c[0] - step, c[1] - down_by, .9); wait("j-held-small", .5); print("held small", power(), night()); up(); wait("k-let-go", .7)
    print("let go small", power(), night())
    # Carry night light to the end of a new row, then beside something else.
    def carry(tag, to):
        r = night(); a = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); move(*a); time.sleep(.2); down()
        go(tag + "-1carry", *to(a), .7); wait(tag + "-2held", .5); up(); wait(tag + "-3let-go", .7); print(tag, night(), power())
    carry("l-down", lambda a: (a[0] + step * 2, a[1] + down_by)); carry("m-gap", lambda a: (a[0] - step * 2, a[1] - down_by))
    mute = find(p, "Remove Mute", "إزالة كتم"); carry("o-swap", lambda a: ((mute[0] + mute[2]) / 2, (mute[1] + mute[3]) / 2))
    n = nodes(p)
    if not ar: print("end", {k: v for k, v in n.items() if "Remove" in k})
    print(open(cfgd + r"\quick-layout.txt").read() if os.path.exists(cfgd + r"\quick-layout.txt") else "no layout")
    # Take one away.
    r = find(p, "Remove Mute", "إزالة كتم"); move((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(.2); down(); up(); wait("p-remove", .7)
except Exception: traceback.print_exc()
p.kill()
tags = {}
for t in frames: tags.setdefault(t[0], []).append(t)
for tag, fs in tags.items():
    print("frames", tag, len(fs)); most = 9 if fs[-1][1] - fs[0][1] > .3 else 3
    keep = [fs[round(i * (len(fs) - 1) / max(1, most - 1))] for i in range(min(most, len(fs)))]
    for i, (_, t, im) in enumerate(keep): put(f"{tag}-{i:02d}-{int(t * 1000):06d}", im)
log = os.environ["LOCALAPPDATA"] + r"\HarborDock\harbor-dock.log"
for f in (log, cfgd + r"\harbor-dock.log"):
    if os.path.exists(f): print(open(f, encoding="utf-8", errors="replace").read()[-3000:])
