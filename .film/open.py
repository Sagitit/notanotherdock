# TEMPORARY: is what shows in the glass really what's behind it, in every picture of a movement?
import ctypes as C, base64, io, json, os, subprocess, sys, time, traceback
from PIL import Image, ImageDraw, ImageGrab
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
def wall(slant):
    yy, xx = np.mgrid[:1080, :1920]; k = ((xx + (yy // 2 if slant else 0)) // 37) % 2
    a = np.where(k[..., None] == 1, np.array([235, 150, 60]), np.array([40, 80, 170])).astype("uint8")
    Image.fromarray(a).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); return a
exe, tag = sys.argv[1], sys.argv[2]
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, magnification=2.2, animation_ms=500, glass_theme="dark", theme="dark", show_in_recordings=True, move_hint_seen=True, top_bar=False, weather=True, resources=True, weather_city="Amman",
    background_color="liquid", liquid_bend=40.0, liquid_blur=1.0, liquid_vivid=1.6, liquid_dark=0.0, liquid_rim=0.0, show_labels=False, show_widget_labels=False, show_status_labels=False)
if tag == 'desk': base.update(top_bar=True, liquid_widgets='glass', stocks=False, now_playing=False, desktop_widgets=['stocks-medium@300,200'])
if tag == 'more': base.update(top_bar=True, search_shortcut='ctrl_space', dock_search=True)
json.dump(base, open(cfgd + r"\config.json", "w"))
open(cfgd + r"\run-without-installing.txt", "w").write(os.path.abspath(exe)); open(cfgd + r"\setup-done", "w").write("1")
def put(name, im, q=80):
    b = io.BytesIO(); im.convert("RGB").save(b, "JPEG", quality=q); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("ZPIC", f"{tag}-{name}", i // 4000, s[i:i + 4000], flush=True)
def move(x, y):
    u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0)
def click(x, y, right=False):
    move(x, y); time.sleep(.3); u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
def key(k):
    u.keybd_event(k, 0, 0, 0); u.keybd_event(k, 0, 2, 0)
def film(box, secs):
    out, t0 = [], time.time()
    while time.time() - t0 < secs: out.append((time.time() - t0, np.asarray(ImageGrab.grab(box))))
    return out
def sheet(name, frames, crop, scale=1, most=16):
    x0, y0, x1, y1 = crop; frames = [f for f in frames][:: max(1, len(frames) // most)][:most]
    w, h = int((x1 - x0) * scale), int((y1 - y0) * scale) + 12
    im = Image.new("RGB", (w, h * len(frames)), "white"); d = ImageDraw.Draw(im)
    for i, (t, a) in enumerate(frames):
        im.paste(Image.fromarray(a[y0:y1, x0:x1]).resize((w, h - 12), Image.LANCZOS), (0, h * i + 12)); d.text((2, h * i), f"{t * 1000:.0f} ms", fill="black")
    put(name, im)
def named(p, *names):
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=6):
        if c.ProcessId == p.pid and any(n.lower() in c.Name.lower() for n in names):
            r = c.BoundingRectangle; return (r.left, r.top, r.right, r.bottom)
def offs(a, ref):
    # How far the pattern in row `a` is off from `ref`, in px (the stripes repeat every 74).
    a = a.astype(float); r = ref.astype(float); a -= a.mean(); r -= r.mean(); n = len(a)
    best = max(range(-36, 37), key=lambda k: (np.roll(r, k)[40:n - 40] * a[40:n - 40]).sum()); return best


# What the dock itself does while its control center is open, thread by thread.
import psutil, threading
k32 = C.WinDLL("kernel32"); k32.OpenThread.restype = H; k32.GetThreadDescription.argtypes = [H, C.POINTER(C.c_wchar_p)]
def called(t):
    h = k32.OpenThread(0x800, 0, t); s = C.c_wchar_p()
    if h: k32.GetThreadDescription(H(h), C.byref(s)); k32.CloseHandle(H(h))
    return (s.value or "?")[:22]
wall(True); gaps = []
def flush():
    was = time.perf_counter()
    while True:
        C.windll.dwmapi.DwmFlush(); now = time.perf_counter(); gaps.append(now - was); was = now
threading.Thread(target=flush, daemon=True).start()
def threads(P): return {t.id: t.user_time + t.system_time for t in P.threads()}
move_src = r"""
import tkinter as tk, time, sys
x0, y0, w, h = map(int, sys.argv[1:5]); r = tk.Tk(); r.overrideredirect(True); r.geometry(f"{w}x{h}+{x0}+{y0}"); c = tk.Canvas(r, bg="#335577", highlightthickness=0); c.pack(fill="both", expand=True); b = c.create_rectangle(0, 0, 60, h, fill="#ffcc44")
def go():
    x = int(time.time() * 300) % (w - 60); c.coords(b, x, 0, x + 60, h); r.after(15, go)
go(); r.mainloop()
"""
open(r"D:\mv.py", "w").write(move_src)
tally = os.path.join(os.environ["TEMP"], "tally.txt")
def run(name, edit, **cfg):
    json.dump({**base, 'show_in_recordings': False, 'liquid_bend': 24.0, 'liquid_blur': 1.3, 'liquid_vivid': 1.3, 'liquid_rim': 65.0, **cfg}, open(cfgd + r"\config.json", "w"))
    move(960, 300); p = subprocess.Popen([exe]); time.sleep(12); D = psutil.Process(p.pid); main = None
    def cost(what, secs=5, go=None):
        a = threads(D); t = time.perf_counter(); gaps.clear(); w0 = time.time()
        while time.perf_counter() - t < secs:
            if go: go()
            else: time.sleep(.02)
        took = time.perf_counter() - t; b = threads(D); n = len(gaps); by = sorted(((v - a.get(k, 0), k) for k, v in b.items()), reverse=True)
        print(f"OPEN {tag:4} {name:8} {what:24} pictures/s {n / took:5.1f} dock {100 * sum(v for v, _ in by) / took:5.1f}%  threads " + "  ".join(f"{k}{'*' if k == main else ''}:{called(k)} {100 * v / took:.0f}" for v, k in by[:3] if v > 0), flush=True)
        try:
            L = [l for l in open(tally, encoding="utf8", errors="replace").read().splitlines() if w0 + 1 < float(l.split()[0]) < time.time()]
            for l in L[1:4]: print("   TALLY", l[14:900], flush=True)
        except Exception as e: print("   no tally", e)
    def mover(*r): m = subprocess.Popen([sys.executable, r"D:\mv.py", *map(str, r)]); time.sleep(2.5); return m
    try:
        main = min(D.threads(), key=lambda t: t.id).id
        def spot(*n): r = named(p, *n); print(n, r); return r and ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
        def toggle(at): click(*at); move(300, 700); time.sleep(2.2)
        def glide(): k = time.perf_counter(); move(edit[0] - 150 + (k * 200) % 320, edit[1] - 380 + (k * 90) % 330)
        cc = spot("Control Center", "Quick Settings") or ((1750, 15) if cfg else (1121, 1040)); cost("closed still")
        if cfg:
            net = spot("Ethernet", "Network"); toggle(net); cost("network menu, still"); toggle(net)
        m = mover(700, 200, 700, 880); toggle(cc); cost("open, moving behind"); toggle(cc); m.kill(); time.sleep(1)
        toggle(cc); f = spot("Edit Controls"); edit = f or edit; put("open" + name.replace(" ", ""), ImageGrab.grab())
        cost("open still"); cost("open, pointer over it", 5, lambda: (glide(), time.sleep(.008)))
        ways = [edit, (edit[0], edit[1] + 216)] if cfg else [edit, edit]
        def flip(): ways.reverse(); click(*ways[1]); time.sleep(.75)
        cost("edit on, off, on, off", 6, flip); move(300, 700); time.sleep(1); cost("open still again", 3)
        if cfg: cost("dark mode clicks", 5, lambda: (click(1800, 222), time.sleep(.9)))
    except Exception: traceback.print_exc()
    print("alive", p.poll() is None, flush=True); p.kill(); time.sleep(2)
run("bar off", (1130, 978))
run("bar on", (1730, 434), top_bar=True)
# How it looks as it opens, over the stripes.
json.dump({**base, 'show_in_recordings': True, 'top_bar': True, 'liquid_bend': 24.0, 'liquid_blur': .3, 'liquid_vivid': 1.3, 'liquid_rim': 65.0}, open(cfgd + r"\config.json", "w"))
move(960, 300); p = subprocess.Popen([exe]); time.sleep(12)
try:
    for what, names in (("cc", ("Control Center", "Quick Settings")), ("net", ("Ethernet", "Network"))):
        r = named(p, *names); at = ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); move(*at); time.sleep(.5); out = []
        threading.Thread(target=lambda: (time.sleep(.15), click(*at)), daemon=True).start()
        fr = film((1320, 0, 1920, 620), 1.6); sheet(what + "opening", fr[len(fr) // 5:], (0, 0, 600, 620), .5, 10)
        if what == "cc":
            def soon(at): threading.Thread(target=lambda: (time.sleep(.1), click(*at)), daemon=True).start()
            soon((1800, 222)); fr = film((1590, 0, 1920, 460), 1.0); sheet("ccdark", fr[len(fr) // 10:], (0, 0, 330, 460), 1, 8); time.sleep(1)
            put("ccafter", ImageGrab.grab((1120, 0, 1920, 900))); soon((1800, 222)); time.sleep(2)
            soon((1730, 434)); fr = film((1590, 0, 1920, 700), 1.0); sheet("ccedit", fr[len(fr) // 10:], (0, 0, 330, 700), .7, 8); time.sleep(.6); put("ccediting", ImageGrab.grab((1120, 0, 1920, 900)))
            soon((1730, 650)); fr = film((1590, 0, 1920, 700), 1.0); sheet("ccdone", fr[len(fr) // 10:], (0, 0, 330, 700), .7, 8); time.sleep(.6)
        put(what + "still", ImageGrab.grab((1120, 0, 1920, 900))); click(*at); time.sleep(1.5)
except Exception: traceback.print_exc()
p.kill()
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log"); print(open(log, encoding="utf8", errors="replace").read()[-1500:] if os.path.exists(log) else "no log")
