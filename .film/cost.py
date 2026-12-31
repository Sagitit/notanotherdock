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
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=4):
        if c.ProcessId == p.pid and any(n.lower() in c.Name.lower() for n in names):
            r = c.BoundingRectangle; return (r.left, r.top, r.right, r.bottom)
def offs(a, ref):
    # How far the pattern in row `a` is off from `ref`, in px (the stripes repeat every 74).
    a = a.astype(float); r = ref.astype(float); a -= a.mean(); r -= r.mean(); n = len(a)
    best = max(range(-36, 37), key=lambda k: (np.roll(r, k)[40:n - 40] * a[40:n - 40]).sum()); return best

# How dear the glass is, and whether it gets dearer the longer the dock runs.
import threading
dwm = next(int(l.split('","')[1]) for l in subprocess.run(["tasklist", "/fo", "csv", "/nh", "/fi", "imagename eq dwm.exe"], capture_output=True, text=True).stdout.splitlines() if l.startswith('"dwm'))
import psutil
wall(True); move(960, 300)
p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(18)
D, W = psutil.Process(p.pid), psutil.Process(dwm)
gaps = []
def flush():
    was = time.perf_counter()
    while True:
        C.windll.dwmapi.DwmFlush(); now = time.perf_counter(); gaps.append(now - was); was = now
threading.Thread(target=flush, daemon=True).start()
def cpu(q): t = q.cpu_times(); return t.user + t.system
def cost(name, secs, go=None):
    gaps.clear(); a = cpu(D), cpu(W); t = time.perf_counter()
    if go: go()
    while time.perf_counter() - t < secs: time.sleep(.02)
    took = time.perf_counter() - t; g = list(gaps); b = cpu(D), cpu(W); md, mw = D.memory_info(), W.memory_info()
    print(f"COST {tag} {name:18} pictures/s {len(g) / took:5.1f} longest {max(g or [0]) * 1000:5.0f} ms  dock {100 * (b[0] - a[0]) / took:5.1f}% dwm {100 * (b[1] - a[1]) / took:6.1f}%  private MB dock {md.private / 1e6:6.1f} dwm {mw.private / 1e6:7.1f}  handles {D.num_handles()} {W.num_handles()}", flush=True)
try:
    where = named(p, "Quick Settings", "Control Center", "Ethernet", "Network", "Volume"); at = ((where[0] + where[2]) // 2, (where[1] + where[3]) // 2)
    def toggle():
        u.SetCursorPos(*at); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
    # Something behind the dock that changes all the while, as on a PC in use.
    mover = subprocess.Popen([sys.executable, os.path.abspath(r".film\mover.py")]); time.sleep(3)
    def round_(n):
        cost(f"{n} rest", 5)
        cost(f"{n} open", 1.2, toggle); time.sleep(.5); cost(f"{n} open rest", 3)
        cost(f"{n} edit", 1.5, lambda: click(1130, 978)); cost(f"{n} edit rest", 3)
        if n == 0: put(f"cc", ImageGrab.grab((700, 200, 1400, 1080)))
        cost(f"{n} done", 1.5, lambda: click(1130, 978)); cost(f"{n} close", 1.2, toggle); time.sleep(1)
    cost("mover only", 5); round_(0)
    for block in (1, 2):
        for _ in range(12): toggle(); time.sleep(.9); toggle(); time.sleep(.9)
        round_(12 * block)
        for i in range(40): move(760 + (i * 60) % 400, 1040); time.sleep(.06)
        move(960, 300); time.sleep(1); cost(f"hovered {40 * block}", 5)
    mover.kill(); time.sleep(2); cost("nothing moves", 5)
except Exception: traceback.print_exc()
print("alive", p.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True)
time.sleep(3); mw = W.memory_info(); print(f"COST {tag} after the dock is gone: dwm {mw.private / 1e6:.1f} MB", flush=True)
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log")
print(open(log, encoding="utf8", errors="replace").read()[-1500:] if os.path.exists(log) else "no log")
