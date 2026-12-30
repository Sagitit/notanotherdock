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
wall(False); move(960, 300)
p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(18)
try:
  if True:
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=4):
        if c.ProcessId == p.pid and c.Name: print("UIA", c.Name, c.BoundingRectangle, flush=True)
    bin_ = named(p, "Recycle Bin"); print("bin", bin_)
  if tag == "dock":
    box = (460, 960, 1460, 1080)
    cx, cy = (bin_[0] + bin_[2]) // 2, (bin_[1] + bin_[3]) // 2
    rest = np.asarray(ImageGrab.grab(box)); put("rest", Image.fromarray(rest))
    for part, go in (("in", (cx - 14, cy)), ("out", (960, 300))):
        move(*go); f = film(box, 1.4); print(part, len(f), "pictures"); sheet("hover-" + part, f, (0, 20, 1000, 120))
        np.savez_compressed(rf"D:\film\{tag}-{part}.npz", t=[t for t, _ in f], a=np.stack([a for _, a in f]))
        # The glass's own columns: where the picture differs from the bare wallpaper at the plate's middle.
        ref = f[0][1][4, :, 0]
        for t, a in f:
            diff = np.abs(a[58:64, :, 2].astype(int).mean(0) - a[4, :, 2]).astype(int)
            on = np.flatnonzero(np.convolve(diff > 12, np.ones(9), "same") >= 1)
            runs = np.split(on, np.flatnonzero(np.diff(on) > 3) + 1) if len(on) else []
            line = []
            for r in runs:
                if len(r) < 120: continue
                l, e = r[0] + 34, r[-1] - 34
                line.append((int(r[0]), int(r[-1]), [offs(a[y, l:e, 0], ref[l:e]) if e - l > 90 else None for y in (50, 53, 56, 60, 106, 109, 112)]))
            print(part, f"{t * 1000:5.0f}", line, flush=True)
        time.sleep(1.5)
  if tag == "panels":
    wall(True); time.sleep(3); cc = (700, 200, 1400, 1080)
    where = named(p, "Quick Settings", "Control Center", "Ethernet", "Network", "Volume"); print("open at", where)
    click((where[0] + where[2]) // 2, (where[1] + where[3]) // 2); f = film(cc, 1.2); sheet("cc-open", f, (0, 0, 700, 880), .5, 10); time.sleep(2)
    put("cc-rest", ImageGrab.grab(cc))
    for part in ("edit", "done"):
        click(1130, 978); f = film(cc, 1.8); print(part, len(f), "pictures"); sheet("cc-" + part, f[: len(f) // 2], (0, 0, 700, 880), .5, 10)
        moved = [f"{np.abs(b[1].astype(int) - a[1]).mean():.1f}" for a, b in zip(f, f[1:])]; print(part, "changes", " ".join(moved))
        time.sleep(1.5); put("cc-" + part + "-rest", ImageGrab.grab(cc))
    key(27); time.sleep(1.5)
    wall(False)
  if tag == "more":
    wall(True); time.sleep(3)
    put("bar-rest", ImageGrab.grab((960, 0, 1920, 60)).resize((1920, 120)))
    u.keybd_event(0x11, 0, 0, 0); u.keybd_event(32, 0, 0, 0); u.keybd_event(32, 0, 2, 0); u.keybd_event(0x11, 0, 2, 0); f = film((460, 400, 1460, 1080), 1.2); sheet("search-open", f, (0, 0, 1000, 680), .5, 10); time.sleep(1)
    for ch in "SET": key(ord(ch)); time.sleep(.1)
    f = film((460, 400, 1460, 1080), 1.5); sheet("search-grow", f, (0, 0, 1000, 680), .5, 10); time.sleep(1); put("search-rest", ImageGrab.grab((460, 200, 1460, 1080)))
    key(27); time.sleep(.4); key(27); time.sleep(1.5)
    clock = named(p, " PM", " AM", "Clock") or (1850, 4, 1900, 22); print("clock", clock)
    click((clock[0] + clock[2]) // 2, (clock[1] + clock[3]) // 2); f = film((960, 0, 1920, 1080), 1.4); sheet("nc-open", f, (0, 0, 960, 1080), .4, 10); time.sleep(2); put("nc-rest", ImageGrab.grab((960, 0, 1920, 1080)))
    key(27); time.sleep(1.5)
  if tag == "desk":
    wall(True); time.sleep(3)
    put("bar", ImageGrab.grab((960, 0, 1920, 60)).resize((1920, 120))); put("rest", ImageGrab.grab((200, 100, 1200, 700)))
    def pull(name, x, y, dx, dy):
        move(x, y); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.2); out = []
        for i in range(1, 25):
            move(x + dx * i // 24, y + dy * i // 24); time.sleep(.03); out.append((i * .03, np.asarray(ImageGrab.grab((200, 100, 1200, 700)))))
        sheet(name, out, (0, 0, 1000, 600), .5, 6); u.mouse_event(4, 0, 0, 0, 0); f = film((200, 100, 1200, 700), .8); sheet(name + "-end", f, (0, 0, 1000, 600), .5, 6); time.sleep(1); put(name + "-rest", ImageGrab.grab((200, 100, 1200, 700)))
    pull("drag", 400, 250, 120, 60)
    all_ = []
    def each(h, _):
        b = C.create_unicode_buffer(99); u.GetClassNameW(H(h), b, 99); r = (C.c_int * 4)()
        if b.value == "HarborDockDesktopWidget" and u.IsWindowVisible(H(h)): u.GetWindowRect(H(h), r); all_.append(list(r))
        return True
    u.EnumWindows(EP(each), None); r = max(all_, key=lambda r: r[2] - r[0]); print("card", all_)
    pull("size", r[2] - 24, r[3] - 24, 60, 190)
except Exception: traceback.print_exc()
print("alive", p.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True)
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log")
print(open(log, encoding="utf8", errors="replace").read()[-2500:] if os.path.exists(log) else "no log")
