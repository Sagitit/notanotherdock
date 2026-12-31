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
exe, tag, look = sys.argv[1:4]; tag += "-" + look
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

# Everything that opens, in one look: is anything missing, old or in the wrong place?
def nodes(p):
    out = []
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=5):
        if c.ProcessId == p.pid:
            r = c.BoundingRectangle
            if r.right > r.left: out.append((c.Name, ((r.left + r.right) // 2, (r.top + r.bottom) // 2)))
    return out
def find(p, *names, top=None):
    ns = [n for n in nodes(p) if top is None or (n[1][1] > 1020 if win else n[1][1] < 32) == top]
    for x in names:
        for n, at in ns:
            if x.lower() in n.lower(): return at
    raise Exception(f"no {names} in {[n for n, _ in ns]}".encode("unicode_escape").decode())
OUT = None
def later(f, wait=.1): threading.Thread(target=lambda: (time.sleep(wait), f()), daemon=True).start()
def press(at, right=False): u.SetCursorPos(*map(int, at)); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0); time.sleep(.03); u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
BAR, DOCK = (1000, 0, 1920, 760), (420, 480, 1500, 1080)
def still(name, box): im = ImageGrab.grab(box); put(name, im.resize((int(im.width * .7), int(im.height * .7)), Image.LANCZOS), 78)
def roll(name, box, act, secs=1.0, n=9):
    later(act); fr = film(box, secs); step = [fr[round(i * (len(fs := fr) - 1) / (n - 1))] for i in range(n)]
    w, h = int((box[2] - box[0]) * .42), int((box[3] - box[1]) * .42); im = Image.new("RGB", (w * 3, h * 3))
    for i, (t, a) in enumerate(step): im.paste(Image.fromarray(a).resize((w, h), Image.LANCZOS), (i % 3 * w, i // 3 * h))
    put(name, im, 78)
def do(name, f):
    try: f(); print("DONE", name, flush=True)
    except Exception as e: print("MISS", name, repr(e)[:900], flush=True)
import threading
light = look.endswith("light"); kind = look.split("_")[0]; win = kind != "liquid"
OUT = None if win else False
if win: BAR = (560, 180, 1560, 1080)
cfg = {**base, "top_bar": not win, "window_previews": True, "magnification": 1.25, "liquid_bend": 24.0, "liquid_blur": 1.3, "liquid_vivid": 1.3, "liquid_dark": 4.0, "liquid_rim": 65.0, "glass_theme": "light" if light else "dark", "theme": "light" if light else "dark",
    "background_color": "liquid" if kind == "liquid" else "system", "widget_style": "board" if kind == "liquid" else kind, "search_shortcut": "ctrl_space", "dock_search": True, "show_running_apps": True, "stocks": True}
open(cfgd + r"\quick-tiles.txt", "w").write("\n".join("wifi bluetooth power-mode mute dark-mode project cast night-light".split()) + "\n")
wall(True); json.dump(cfg, open(cfgd + r"\config.json", "w"))
np_ = subprocess.Popen(["notepad.exe"]); time.sleep(3)
auto.SetGlobalSearchTimeout(2)
p = subprocess.Popen([exe]); time.sleep(15); print("NODES", str(nodes(p)).encode("unicode_escape").decode()[:3000])
park = lambda: (move(500, 300), time.sleep(.4))
def cc_open(): press(find(p, "Control Center", "Quick Settings", "Network, sound", top=True))
def esc(n=1):
    for _ in range(n): key(27); time.sleep(.7)
try:
    at = find(p, "Control Center", "Quick Settings", "Network, sound", top=True)
    do("cc", lambda: (roll("cc-opening", BAR, lambda: press(at)), park(), still("cc", BAR)))
    for i, (n, names) in enumerate((("wifi", ("Wi-Fi", "Wi\u2011Fi", "Ethernet")), ("bluetooth", ("Bluetooth",)), ("mute", ("Mute", "Sound")), ("power", ("Power Mode", "Power mode")), ("project", ("Project",)))):
        def page():
            to = find(p, *names, top=OUT)
            if i < 2: roll("sub-" + n + "-opening", BAR, lambda: press(to, True))
            else: press(to, True); time.sleep(1)
            park(); still("sub-" + n, BAR); print("SUB", str(nodes(p)).encode("unicode_escape").decode()[-900:])
            if i < 2: roll("sub-" + n + "-back", BAR, lambda: key(27))
            else: key(27); time.sleep(1)
        do("sub-" + n, page)
    do("cc-after-subs", lambda: (park(), still("cc-after-subs", BAR)))
    do("dark", lambda: (lambda d: (roll("dark-click", BAR, lambda: press(d), .8), time.sleep(1.5), park(), still("dark-after", BAR), press(d), time.sleep(2), park(), still("dark-back", BAR)))(find(p, "Dark mode", "Dark Mode", top=OUT)))
    do("edit", lambda: (lambda e: (roll("edit-opening", BAR, lambda: press(e)), park(), still("edit", BAR)))(find(p, "Edit", top=OUT)))
    do("done", lambda: (lambda e: (roll("done-closing", BAR, lambda: press(e)), park(), still("done", BAR)))(find(p, "Done", "Edit", top=OUT)))
    do("cc-close", lambda: (roll("cc-closing", BAR, lambda: press(at)), park()))
    tops = {}
    for n, names in (("clock", ("Clock",)), ("network", ("Ethernet", "Network")), ("weather", ("Weather", "Amman")), ("resources", ("Resources", "CPU", "Processor")), ("stocks", ("Stocks", "AAPL")), ("more", ("hidden", "Show more", "Overflow", "icons"))):
        def menu():
            t = tops[n] = find(p, *names, top=True); box = BAR if t[0] > 1000 else (0, 180, 1000, 1080) if win else (0, 0, 1000, 760)
            roll(n + "-opening", box, lambda: press(t)); park(); still(n, box); press(t); time.sleep(1)
        do(n, menu)
    def across():
        a, b = tops["network"], tops.get("resources") or tops["clock"]
        press(a); time.sleep(1.2); roll("menu-to-menu", BAR, lambda: press(b)); park(); still("menu-to-menu-after", BAR); press(a); time.sleep(1.2); park(); still("menu-back", BAR); esc()
    do("menu to menu", across)
    # From the dock.
    def bin_():
        b = find(p, "Recycle Bin", top=OUT); roll("bin-menu", DOCK, lambda: press(b, True)); still("bin-menu-still", DOCK); esc()
    do("bin", bin_)
    def preview():
        n = find(p, "Notepad", top=OUT); move(960, 700); time.sleep(.5); roll("preview-opening", DOCK, lambda: move(*n), 1.8); still("preview", DOCK); print("PREV", n)
        press(n, True); time.sleep(1.2); still("app-menu", DOCK); esc(); park(); time.sleep(1); still("dock-rest", DOCK)
        move(*n); time.sleep(1.8); still("preview-again", DOCK); park(); time.sleep(1)
    do("preview", preview)
    def seek(): u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0)
    do("search", lambda: (roll("search-opening", (420, 0, 1500, 1080), seek, 1.2), time.sleep(.5), still("search", (420, 0, 1500, 1080)), esc(2)))
    do("cc again", lambda: (press(at), time.sleep(1.3), park(), still("cc-again", BAR)))
except Exception: traceback.print_exc()
print("alive", p.poll() is None, flush=True); p.kill()
subprocess.run(["taskkill", "/F", "/IM", "notepad.exe"], capture_output=True)
for d in (os.environ["TEMP"], os.environ["LOCALAPPDATA"], os.environ["APPDATA"]):
    f = os.path.join(d, "HarborDock", "harbor-dock.log")
    if os.path.exists(f): print("LOG", open(f, encoding="utf8", errors="replace").read()[-2500:])
