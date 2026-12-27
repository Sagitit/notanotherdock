# TEMPORARY: apps that aren't pinned open and close; every picture of the dock is kept with its time.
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
base.update(hide_taskbar=True, status_area=True, window_previews=False, show_running_apps=False, magnification=1.0, glass_theme="dark", theme="dark", show_in_recordings=True, move_hint_seen=True, weather_city="London")
class RECT(C.Structure): _fields_ = [(n, C.c_long) for n in ("l", "t", "r", "b")]
class PT(C.Structure): _fields_ = [("x", C.c_long), ("y", C.c_long)]
class CI(C.Structure): _fields_ = [("size", C.c_uint), ("flags", C.c_uint), ("cursor", H), ("x", C.c_long), ("y", C.c_long)]
u.LoadCursorW.restype = H
def cursor():
    ci = CI(); ci.size = C.sizeof(CI); u.GetCursorInfo(C.byref(ci))
    for name, i in (("arrow", 32512), ("resize", 32642), ("resize-mirrored", 32643)):
        if ci.cursor == u.LoadCursorW(None, H(i)): return name
    return "other"
SH = 14
def cards():
    out = []
    def each(h, _):
        b = C.create_unicode_buffer(100); u.GetClassNameW(H(h), b, 100)
        if b.value == "HarborDockDesktopWidget" and u.IsWindowVisible(H(h)):
            r = RECT(); u.GetWindowRect(H(h), C.byref(r))
            if r.r - r.l > 60: out.append((h, (r.l + SH, r.t + SH, r.r - SH, r.b - SH)))
        return True
    u.EnumWindows(EP(each), None); return out
def rect(h):
    r = RECT(); u.GetWindowRect(H(h), C.byref(r)); return (r.l + SH, r.t + SH, r.r - SH, r.b - SH)
def saved():
    try: return json.load(open(cfgd + r"\config.json", encoding="utf8")).get("desktop_widgets")
    except Exception as e: return repr(e)
def start(**more):
    json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    u.SetCursorPos(960, 900)
    p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(14); return p
def go(a, b, secs):
    t0 = time.perf_counter()
    while True:
        k = min(1, (time.perf_counter() - t0) / secs)
        u.SetCursorPos(int(a[0] + (b[0] - a[0]) * k), int(a[1] + (b[1] - a[1]) * k))
        if k >= 1: return
        time.sleep(.004)
def filmed(name, h, stops, rtl=False, wait=1.4):
    r = rect(h); box = (max(0, r[0] - (440 if rtl else 40)), max(0, r[1] - 40), min(1920, r[2] + (40 if rtl else 440)), min(1080, r[3] + 440))
    got, seen, on = [], [], [True]
    def grab():
        while on[0]: got.append((time.perf_counter(), ImageGrab.grab(box)))
    def watch():
        last = None
        while on[0]:
            q = rect(h); p = PT(); u.GetCursorPos(C.byref(p))
            if q != last: seen.append((time.perf_counter(), q, (p.x, p.y))); last = q
            time.sleep(.001)
    a = (r[0] + 8 if rtl else r[2] - 8, r[3] - 8); u.SetCursorPos(*a); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0); time.sleep(.4)
    print(f"== {name}: from {r}, pointer on the corner: {cursor()}")
    ts = [threading.Thread(target=grab), threading.Thread(target=watch)]; [t.start() for t in ts]; time.sleep(.3)
    t0 = time.perf_counter(); before = saved(); at = a
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for dx, dy, secs in stops:
        to = (a[0] + dx, a[1] + dy); go(at, to, secs); at = to; time.sleep(.15)
        q = rect(h); print(f"   at {dx:+d},{dy:+d}: frame {q[2] - q[0]}x{q[3] - q[1]}, off the mouse by {(q[0] - r[0] if rtl else q[2] - r[2]) - dx:+d},{q[3] - r[3] - dy:+d}, pointer {cursor()}, saved yet: {saved() != before}")
    drop = time.perf_counter(); u.mouse_event(4, 0, 0, 0, 0); time.sleep(wait); on[0] = False; [t.join() for t in ts]
    after = [(int((t - drop) * 1000), q) for t, q, _ in seen if t >= drop - .002]
    print("   after letting go:", " ".join(f"{t}ms:{q[2] - q[0]}x{q[3] - q[1]}@{q[0]},{q[1]}" for t, q in after[:60]))
    during = [t for t, _, _ in seen if t0 < t < drop]; gaps = sorted((b - a) * 1000 for a, b in zip(during, during[1:]))
    if gaps: print(f"   frames while pulling: {len(during)}, middle gap {gaps[len(gaps) // 2]:.1f} ms")
    print(f"   ends {rect(h)}  settings {saved()}")
    keep = [got[0]]
    for g in got[1:]:
        if g[1].tobytes() != keep[-1][1].tobytes(): keep.append(g)
    os.makedirs(rf"D:\film\{name}", exist_ok=True)
    for t1, im in keep: im.save(rf"D:\film\{name}\{int((t1 - t0) * 1000) + 1000:06d}.png")
    w, hh = got[0][1].size; w, hh = w // 8 * 8, hh // 8 * 8
    wr = imageio_ffmpeg.write_frames(rf"D:\film\{name}.mp4", (w, hh), fps=60, macro_block_size=8, quality=9); wr.send(None)
    i = 0; now = got[0][0]
    while now < got[-1][0]:
        while i + 1 < len(got) and got[i + 1][0] <= now: i += 1
        wr.send(got[i][1].convert("RGB").crop((0, 0, w, hh)).tobytes()); now += 1 / 60
    wr.close()
LOOKS = {"glass": dict(background_color="liquid", liquid_widgets="glass"), "colour": dict(background_color="liquid", liquid_widgets="color"),
         "board": dict(background_color="system", widget_style="board"), "tiles": dict(background_color="system", widget_style="tiles"), "flyouts": dict(background_color="system", widget_style="flyouts"),
         "glass-arabic": dict(background_color="liquid", liquid_widgets="glass", language="ar"), "board-light": dict(background_color="system", widget_style="board", theme="light", glass_theme="light")}
for look, more in LOOKS.items():
    rtl = look == "glass-arabic"; x = 700 if rtl else 200
    d = start(**dict(more, desktop_widgets=[f"weather-small@{x},120", "clock-small@1200,560", "usage-small@1200,120"]))
    try:
        c = {}
        for h, r in cards():
            if abs(r[0] - x) < 40: c["weather"] = h
            elif r[1] > 400: c["clock"] = h
            else: c["usage"] = h
        print("#####", look, {k: rect(h) for k, h in c.items()}, flush=True)
        ImageGrab.grab().save(rf"D:\film\{look}-start.png")
        k = -1 if rtl else 1; w = c["weather"]
        filmed(look + "-1grow", w, [(k * 90, 0, .4), (k * 180, 0, .4), (k * 180, 180, .6), (k * 330, 330, .6), (k * 170, 160, .4)], rtl)
        filmed(look + "-2shrink", w, [(k * -90, -90, .5), (k * -330, -330, .7)], rtl)
        if look in ("glass", "board"):
            filmed(look + "-3back", w, [(60, 60, .3), (0, 0, .3)])
            filmed(look + "-4tall", w, [(0, 180, .6)])
            filmed(look + "-5clock", c["clock"], [(150, 40, .5)])
            filmed(look + "-6usage", c["usage"], [(150, 150, .15)])
        print("clean end, drop areas left:", len(cards()) - 3)
        ImageGrab.grab().save(rf"D:\film\{look}-end.png")
    except Exception: traceback.print_exc()
    print("alive", d.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(d.pid)], capture_output=True); time.sleep(2)

try:
    t = sorted(int(l.split()[1]) for l in open(r"D:\\draws.txt"))
    print(f"== drawing: {len(t)} pictures, middle {t[len(t) // 2] / 1000:.1f} ms, slowest tenth from {t[len(t) * 9 // 10] / 1000:.1f} ms")
except Exception: traceback.print_exc()
