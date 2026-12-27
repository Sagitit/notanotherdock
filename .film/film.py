# TEMPORARY: control center buttons being resized in the Windows styles.
import ctypes as C, json, os, subprocess, threading, time, traceback
import imageio_ffmpeg
from PIL import Image, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
import math
im = Image.new("RGB", (480, 270)); px = im.load()
for y in range(270):
    for x in range(480):
        v = (.5 + .5 * math.sin((x * .8 + y) / 60 + 1.6 * math.sin(x / 95 - y / 60))) ** 1.6
        px[x, y] = (int(60 + 150 * v), int(80 + 120 * v), int(130 + 60 * v))
im.resize((1920, 1080), Image.BICUBIC).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)

base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, show_running_apps=False, magnification=1.0, glass_theme="dark", theme="dark", show_in_recordings=True, move_hint_seen=True, now_playing=False, weather=False, weather_city="London")
class RECT(C.Structure): _fields_ = [(n, C.c_long) for n in ("l", "t", "r", "b")]
class PT(C.Structure): _fields_ = [("x", C.c_long), ("y", C.c_long)]
class CI(C.Structure): _fields_ = [("size", C.c_uint), ("flags", C.c_uint), ("cursor", H), ("x", C.c_long), ("y", C.c_long)]
u.LoadCursorW.restype = H
def cursor():
    ci = CI(); ci.size = C.sizeof(CI); u.GetCursorInfo(C.byref(ci))
    for name, i in (("arrow", 32512), ("resize", 32642), ("resize-mirrored", 32643)):
        if ci.cursor == u.LoadCursorW(None, H(i)): return name
    return "other"

def spots(f=r"D:\qs.txt"):
    d = {}
    for l in open(f, encoding="utf8"):
        x = l.strip().split("|")
        if len(x) == 3: d[x[0]] = (int(x[1]) if x[1].lstrip("-").isdigit() else x[1], int(x[2]))
    return d
def saved():
    try: return open(cfgd + r"\quick-windows-sizes.txt").read().split("\n")[:-1]
    except FileNotFoundError: return []
def start(keep=False, **more):
    for f in [r"D:\qs.txt", r"D:\bar.txt"] + ([] if keep else [cfgd + r"\quick-windows-sizes.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"]):
        if os.path.exists(f): os.remove(f)
    json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    u.SetCursorPos(960, 900)
    p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(12); return p
def click(p, right=False):
    u.SetCursorPos(*p); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0); time.sleep(.3)
    u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.06); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
def go(a, b, secs):
    t0 = time.perf_counter()
    while True:
        k = min(1, (time.perf_counter() - t0) / secs)
        u.SetCursorPos(int(a[0] + (b[0] - a[0]) * k), int(a[1] + (b[1] - a[1]) * k))
        if k >= 1: return
        time.sleep(.004)
def shot(name):
    d = spots(); x, y = d["panel"]; w, h = d["size"]
    ImageGrab.grab((max(0, x - 30), max(0, y - 20), min(1920, x + w + 30), 1080)).save(rf"D:\film\{name}.png")
def film(name, act, wait=1.2, box=None):
    """Films the panel while `act` runs. Returns nothing: prints what the held button did."""
    d = spots(); x, y = d["panel"]; w, h = d["size"]
    box = box or (max(0, x - 60), max(0, y - 240), min(1920, x + w + 60), 1080)
    held0 = os.path.getsize(r"D:\held.txt") if os.path.exists(r"D:\held.txt") else 0
    got, on = [], [True]
    def grab():
        while on[0]: got.append((time.time(), ImageGrab.grab(box)))
    t = threading.Thread(target=grab); t.start(); time.sleep(.3)
    t0 = time.time(); act(); time.sleep(wait); on[0] = False; t.join()
    lines = []
    if os.path.exists(r"D:\held.txt"):
        f = open(r"D:\held.txt"); f.seek(held0); lines = [l.split() for l in f.read().splitlines()]
    pulls = [int(l[3]) for l in lines if l[4] == "pull"]; ts = [int(l[0]) for l in lines if l[4] == "pull"]
    if len(pulls) > 3:
        g = sorted(b - a for a, b in zip(ts, ts[1:])); q = sorted(pulls)
        print(f"   pictures while pulling {len(pulls)}, middle gap {g[len(g) // 2]} ms, drawing middle {q[len(q) // 2] / 1000:.1f} ms, slowest tenth from {q[len(q) * 9 // 10] / 1000:.1f} ms")
    gl = [l for l in lines if l[4] == "glide"]
    if gl: print("   gliding:", " ".join(f"{int(l[0]) - int(gl[0][0])}ms:{l[1]}x{l[2]}" for l in gl[:40]))
    keep = [got[0]]
    for g in got[1:]:
        if g[1].tobytes() != keep[-1][1].tobytes(): keep.append(g)
    print(f"   {len(got)} grabbed, {len(keep)} different", flush=True)
    os.makedirs(rf"D:\film\{name}", exist_ok=True)
    for t1, im in keep: im.save(rf"D:\film\{name}\{int((t1 - t0) * 1000) + 1000:06d}.png")
    w, hh = got[0][1].size; w, hh = w // 8 * 8, hh // 8 * 8
    wr = imageio_ffmpeg.write_frames(rf"D:\film\{name}.mp4", (w, hh), fps=60, macro_block_size=8, quality=9); wr.send(None)
    i = 0; now = got[0][0]
    while now < got[-1][0]:
        while i + 1 < len(got) and got[i + 1][0] <= now: i += 1
        wr.send(got[i][1].convert("RGB").crop((0, 0, w, hh)).tobytes()); now += 1 / 60
    wr.close()
def pull(tile, stops, rtl=False, hold=.15):
    k = -1 if rtl else 1
    def act():
        a = spots()["g:" + tile]; u.SetCursorPos(*a); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0); time.sleep(.3)
        print(f"   corner of {tile} at {a}, pointer {cursor()}"); before = saved()
        u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); at = a
        for dx, dy, secs in stops:
            to = (a[0] + dx * k, a[1] + dy); go(at, to, secs); at = to; time.sleep(hold)
            l = open(r"D:\held.txt").read().splitlines()[-1].split(); d = spots()
            print(f"   at {dx:+d},{dy:+d}: button {l[1]}x{l[2]}, panel {d['panel']} {d['size']}, pointer {cursor()}, saved yet {saved() != before}")
        u.mouse_event(4, 0, 0, 0, 0)
    return act
def after(name, tile):
    time.sleep(.3); d = spots(); print(f"   ends {tile} {d.get('s:' + tile)}, panel {d['panel']} {d['size']}, saved {saved()}", flush=True); shot(name)
LOOKS = {"board": dict(widget_style="board"), "tiles": dict(widget_style="tiles"), "flyouts": dict(widget_style="flyouts"), "board-light": dict(widget_style="board", theme="light", glass_theme="light"), "flyouts-arabic": dict(widget_style="flyouts", language="ar")}
for look, more in LOOKS.items():
    rtl = "arabic" in look
    d = start(background_color="system", **more)
    try:
        click(spots(r"D:\bar.txt")["controls"]); time.sleep(2.5); print("#####", look, spots(), "dock top", open(r"D:\\top.txt").read(), flush=True); shot(look + "-0closed")
        e = spots()["edit"]; film(look + "-0open", lambda: click(e)); time.sleep(.5); shot(look + "-0edit")
        names = [k[2:] for k in spots() if k.startswith("t:")]; first, second, third = names[0], names[1], names[2]
        for name, tile, stops in [
            ("1wide", first, [(54, 0, .5), (108, 0, .5)]),
            ("2large", first, [(0, 50, .5), (0, 96, .5), (60, 160, .4), (0, 96, .3)]),
            ("3back", first, [(-60, -50, .6), (-108, -96, .5), (-180, -150, .4)]),
            ("4last", third, [(60, 0, .5), (108, 60, .5), (108, 96, .4)]),
            ("5cancel", second, [(108, 40, .4), (0, 0, .4)])]:
            print("==", look, name, tile, spots()["g:" + tile]); film(f"{look}-{name}", pull(tile, stops, rtl)); after(f"{look}-{name}", tile)
        if look == "board":
            def carry():
                a, b = spots()["t:" + third], spots()["t:" + first]; u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); go(a, b, .8); time.sleep(.4); u.mouse_event(4, 0, 0, 0, 0)
            print("== board carry"); film("board-6carry", carry); after("board-6carry", third)
            click(spots()["t:" + second], True); time.sleep(1); ImageGrab.grab().save(r"D:\film\board-7menu.png"); u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.5)
        e = spots()["edit"]; film(look + "-8done", lambda: click(e)); time.sleep(.3); shot(look + "-8done")
    except Exception: traceback.print_exc()
    print("alive", d.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(d.pid)], capture_output=True); time.sleep(2)
