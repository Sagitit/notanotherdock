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

wall(True)
gaps = []
def flush():
    was = time.perf_counter()
    while True:
        C.windll.dwmapi.DwmFlush(); now = time.perf_counter(); gaps.append(now - was); was = now
threading.Thread(target=flush, daemon=True).start()
W = psutil.Process(dwm)
def cpu(q): t = q.cpu_times(); return t.user + t.system
def threads(): return {t.id: t.user_time + t.system_time for t in W.threads()}
def run(way, live, moving):
    json.dump(dict(base, show_in_recordings=not live), open(cfgd + r"\config.json", "w"))
    move(960, 300); p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1", HARBOR_SLAB=str(way))); time.sleep(14); D = psutil.Process(p.pid)
    name = f"{tag}{way} {'live' if live else 'wall'}{' moving' if moving else ''}"
    mover = subprocess.Popen([sys.executable, os.path.abspath(r".film\mover.py")]) if moving else None; time.sleep(2)
    def cost(what, secs, go=None, n=1):
        d = w = took = 0; g = []; by = {}
        for _ in range(n):
            gaps.clear(); a = cpu(D), cpu(W); ta = threads(); t = time.perf_counter()
            if go: go()
            while time.perf_counter() - t < secs: time.sleep(.02)
            took += time.perf_counter() - t; g += list(gaps); d += cpu(D) - a[0]; w += cpu(W) - a[1]
            for k, v in threads().items(): by[k] = by.get(k, 0) + v - ta.get(k, 0)
        top = " ".join(f"{100 * v / took:.0f}" for v in sorted(by.values(), reverse=True)[:5])
        print(f"COST {name:16} {what:10} pictures/s {len(g) / took:5.1f} longest {max(g or [0]) * 1000:4.0f} ms  dock {100 * d / took:5.1f}% dwm {100 * w / took:6.1f}% (threads {top})  dwm ms a picture {1000 * w / max(1, len(g)):5.2f}  MB dock {D.memory_info().private / 1e6:.0f} dwm {W.memory_info().private / 1e6:.0f}", flush=True)
    try:
        where = named(p, "Quick Settings", "Control Center", "Ethernet", "Network", "Volume") or (1140, 1030, 1160, 1050); at = ((where[0] + where[2]) // 2, (where[1] + where[3]) // 2)
        def toggle():
            u.SetCursorPos(*at); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
        def hover():
            for i in range(60): move(700 + (i * 25) % 500, 1040); time.sleep(.015)
        cost("rest", 4); cost("hover", 1.2, hover, 3); 
        if not live and not moving: put(f"dock{way}", ImageGrab.grab((560, 960, 1460, 1080)).resize((1800, 240)))
        move(960, 300); time.sleep(1); toggle(); time.sleep(2); cost("open rest", 4)
        def both(): click(1130, 978); time.sleep(.9); click(1130, 978)
        both(); time.sleep(1.5)
        cost("edit+done", 2.4, both, 4)
        if not live and not moving: put(f"cc{way}", ImageGrab.grab((960, 480, 1320, 1010)).resize((1080, 1590)))
    except Exception: traceback.print_exc()
    if mover: mover.kill()
    lines = open(os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log"), encoding="utf8", errors="replace").read().splitlines(); print("\n".join(l for l in lines if "TIMED" in l or "couldn" in l)); open(os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log"), "w").close()
    print("alive", p.poll() is None, flush=True); p.kill(); time.sleep(3)
for way in ([0]):
    for live, moving in ((False, False), (True, False), (True, True)): run(way, live, moving)

# How it looks with the settings at home, over a photo.
import glob
photos = sorted(glob.glob(r"C:\Windows\Web\**\*.jpg", recursive=True), key=os.path.getsize); print("photos", photos)
if photos:
    Image.open(photos[-1]).convert("RGB").resize((1920, 1080)).save(r"D:\photo.bmp"); u.SystemParametersInfoW(20, 0, r"D:\photo.bmp", 3); time.sleep(2)
    base.update(liquid_bend=24.0, liquid_blur=1.0, liquid_vivid=1.55); run("photo", False, False)
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log")
print(open(log, encoding="utf8", errors="replace").read()[-1500:] if os.path.exists(log) else "no log")
