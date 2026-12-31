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
exe, ver, per = sys.argv[1], sys.argv[2], int(sys.argv[3]); tag = f"{ver}{per}"

def set_scale(per):
    # The main screen's scale, as Windows' own Settings sets it.
    class Src(C.Structure): _fields_ = [("luid", C.c_uint * 2), ("id", C.c_uint), ("mode", C.c_uint), ("st", C.c_uint)]
    class Tgt(C.Structure): _fields_ = [("luid", C.c_uint * 2), ("id", C.c_uint), ("rest", C.c_uint * 9)]
    class Path(C.Structure): _fields_ = [("s", Src), ("t", Tgt), ("f", C.c_uint)]
    n, m = C.c_uint(), C.c_uint(); print("sizes", u.GetDisplayConfigBufferSizes(2, C.byref(n), C.byref(m)), n.value, m.value)
    paths, modes = (Path * n.value)(), (C.c_ubyte * (64 * m.value))(); print("query", u.QueryDisplayConfig(2, C.byref(n), paths, C.byref(m), modes, None))
    s = paths[0].s
    class Get(C.Structure): _fields_ = [("type", C.c_int), ("size", C.c_uint), ("luid", C.c_uint * 2), ("id", C.c_uint), ("lo", C.c_int), ("cur", C.c_int), ("hi", C.c_int)]
    class Set(C.Structure): _fields_ = [("type", C.c_int), ("size", C.c_uint), ("luid", C.c_uint * 2), ("id", C.c_uint), ("rel", C.c_int)]
    g = Get(-3, C.sizeof(Get), s.luid, s.id); print("get", u.DisplayConfigGetDeviceInfo(C.byref(g)), g.lo, g.cur, g.hi)
    steps = [100, 125, 150, 175, 200, 225, 250]; rel = steps.index(per) + g.lo
    q = Set(-4, C.sizeof(Set), s.luid, s.id, rel); print("set", rel, u.DisplayConfigSetDeviceInfo(C.byref(q))); time.sleep(3)
    print("dpi now", u.GetDpiForSystem(), u.GetDpiForWindow(H(u.GetDesktopWindow())), flush=True)
try: set_scale(per)
except Exception: traceback.print_exc()
S = per / 100
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, magnification=2.2, animation_ms=500, glass_theme="dark", theme="dark", show_in_recordings=True, move_hint_seen=True, top_bar=False, weather=True, resources=True, weather_city="Amman",
    background_color="liquid", liquid_bend=40.0, liquid_blur=1.0, liquid_vivid=1.6, liquid_dark=0.0, liquid_rim=0.0, show_labels=False, show_widget_labels=False, show_status_labels=False)
if False: base.update(top_bar=True, liquid_widgets='glass', stocks=False, now_playing=False, desktop_widgets=['stocks-medium@300,200'])
if False: base.update(top_bar=True, search_shortcut='ctrl_space', dock_search=True)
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

# How the glass looks with the settings at home: menu, control center and dock over a page, a dark app and a photo.
import glob, random
from PIL import ImageFont
def page(dark):
    random.seed(4); im = Image.new("RGB", (1920, 1080), (24, 28, 36) if dark else (250, 250, 250)); d = ImageDraw.Draw(im)
    f = ImageFont.truetype(r"C:\Windows\Fonts\segoeui.ttf", 22); words = "The quick look at what is behind shows text cards and pictures as they are in every open window today".split()
    for y in range(20, 1080, 34): d.text((40, y), " ".join(random.choice(words) for _ in range(40)), font=f, fill=(200, 205, 215) if dark else (40, 40, 45))
    for i, c in enumerate(((190, 60, 50), (60, 130, 200), (240, 180, 60), (80, 160, 90), (150, 80, 180), (230, 120, 60))): d.rounded_rectangle((520 + i * 160, 640 + (i % 2) * 150, 660 + i * 160, 860 + (i % 2) * 150), 12, fill=c)
    return im

from PIL import ImageFilter
def silk():
    # Soft folds in greys and browns, dark to light, as smooth wallpapers have them.
    yy, xx = np.mgrid[:1080, :1920].astype(float); t = np.clip((xx - 900) / 700 + (yy - 500) / 1500, 0, 1)[..., None]
    a = np.array([78, 70, 66]) * (1 - t) + np.array([206, 203, 197]) * t; d = (yy + .75 * xx) % 330
    fold = np.clip(1 - np.abs(d - 60) / 45, 0, 1)[..., None]; a = a * (1 - .75 * fold) + np.array([122, 106, 86]) * .75 * fold
    line = np.clip(1 - np.abs(d - 125) / 12, 0, 1)[..., None]; a = a + 35 * line
    return Image.fromarray(np.clip(a, 0, 255).astype("uint8")).filter(ImageFilter.GaussianBlur(2))
def dusk():
    # Clouds with sharp edges before a violet sky, as on the home screen.
    im = Image.new("RGB", (1920, 1080), (72, 50, 124)); d = ImageDraw.Draw(im); random.seed(9)
    for band, c in ((520, (226, 150, 140)), (640, (228, 178, 158)), (760, (150, 110, 140)), (860, (80, 56, 130)), (930, (214, 168, 160))):
        for i in range(60): x, r = random.randrange(-50, 1970), random.randrange(25, 75); d.ellipse((x - r, band + 20 - r * .7, x + r, band + 20 + r * .7), fill=c)
        d.rectangle((0, band + 20, 1920, 1080), fill=c)
    return im
def warm():
    # A sunset: pink above, orange below, thin pale clouds and a dark tree, as on the home screen.
    yy, xx = np.mgrid[:1080, :1920].astype(float); t = np.clip(yy / 700, 0, 1)[..., None]
    a = np.where(t < .45, np.array([228, 200, 214]) * (1 - t / .45) + np.array([255, 216, 190]) * t / .45, np.array([255, 216, 190]) * (1 - (t - .45) / .55) + np.array([255, 184, 112]) * (t - .45) / .55)
    im = Image.fromarray(np.clip(a, 0, 255).astype("uint8")); d = ImageDraw.Draw(im)
    for y, x, w in ((130, 1300, 420), (300, 1500, 400), (470, 1350, 500), (610, 1650, 260)): d.polygon([(x, y + 9), (x + w, y - 6), (x + w, y + 10)], fill=(255, 226, 205))
    d.polygon([(1835, 540), (1800, 1080), (1870, 1080)], fill=(26, 26, 66)); d.rectangle((1828, 560, 1842, 700), fill=(26, 26, 66))
    for i in range(12): d.ellipse((1200 + i * 50, 720 + (i % 3) * 14, 1280 + i * 50, 800), fill=(240, 160, 150))
    d.rectangle((0, 770, 1920, 1080), fill=(240, 160, 150)); return im
def sweep():
    # Sweeping folds of blue, teal and sand, soft and sharp in turn.
    yy, xx = np.mgrid[:1080, :1920].astype(float); r = np.hypot(xx - 2050, (yy - 1350) * 1.05); b = np.arctan2(1350 - yy, 2050 - xx)
    stops = [(300, (70, 160, 225)), (620, (90, 175, 230)), (700, (20, 60, 205)), (800, (0, 70, 215)), (860, (0, 165, 200)), (960, (120, 170, 160)), (1060, (45, 135, 205)), (1150, (150, 185, 170)), (1230, (20, 120, 200)), (1330, (200, 215, 225)), (1345, (150, 175, 215)), (1900, (200, 190, 200))]
    k = r + 60 * np.sin(b * 5 + r / 300)
    a = np.stack([np.interp(k, [s for s, _ in stops], [c[i] for _, c in stops]) for i in range(3)], -1)
    a += (14 * np.sin(k / 9 + b * 3) * np.clip((k - 850) / 200, 0, 1) * np.clip((1320 - k) / 100, 0, 1))[..., None]
    return Image.fromarray(np.clip(a, 0, 255).astype("uint8")).filter(ImageFilter.GaussianBlur(1.5))
walls = {"warm": warm(), "silk": silk(), "dusk": dusk(), "page": page(False)}
BASE = dict(liquid_bend=24.0, liquid_blur=3.5, liquid_vivid=1.2, liquid_dark=10.0, liquid_rim=60.0, magnification=1.25)

def names(p):
    out = []
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=4):
        if c.ProcessId == p.pid:
            r = c.BoundingRectangle; out.append((c.Name, r.left, r.top, r.right, r.bottom))
    return out
big = lambda box, k=3: (lambda i: i.resize((i.width * k, i.height * k), Image.NEAREST))(ImageGrab.grab(box))
H1 = int(34 * S)
OWN = dict(liquid_bend=24.0, liquid_blur=1.0, liquid_vivid=1.55, liquid_dark=0.0, liquid_rim=0.0)
CLEAR = dict(liquid_bend=24.0, liquid_blur=1.3, liquid_vivid=1.3, liquid_dark=4.0, liquid_rim=65.0)
walls["sweep"] = sweep()
walls["night"] = page(True)
for wn, theme, sn, st in (("sweep", "dark", "clear", CLEAR), ("sweep", "light", "clear2", CLEAR), ("night", "dark", "clear", CLEAR), ("page", "light", "clear", CLEAR), ("warm", "light", "clear", CLEAR), ("sweep", "dark", "own", OWN)):
    walls[wn].save(r"D:\w.bmp"); u.SystemParametersInfoW(20, 0, r"D:\w.bmp", 3); time.sleep(1)
    import winreg
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    for v in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, v, 0, winreg.REG_DWORD, int(theme == "light"))
    json.dump({**base, **st, "top_bar": True, "liquid_widgets": "glass", "theme": theme, "glass_theme": theme, "stocks": True, "stocks_symbols": "AAPL, MSFT", "resources": True, "magnification": 1.25, "pinned": []}, open(cfgd + r"\config.json", "w")); move(960, 300)
    p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(15); w = f"{wn}-{sn}"
    try:
        put(f"{w}-bar", big((1080, 0, 1500, H1), 3), 95)
        b = named(p, "Recycle Bin"); x = (b[0] + b[2]) // 2; put(f"{w}-dock", big((x - 220, 960, x + 220, 1080), 2), 93)
        click(x, (b[1] + b[3]) // 2, True); time.sleep(1.5); put(f"{w}-menu", ImageGrab.grab((x - 300, 640, x + 300, 1080)), 93); key(27); time.sleep(.8)
        top = [n for n in names(p) if n[4] <= H1 + 4 and n[2] >= 0 and 20 < n[3] - n[1] < 500]
        q = [n for n in top if any(s in n[0].lower() for s in ("quick settings", "control center", "controls"))]
        a, b, c, d = q[0][1:]; click((a + c) // 2, (b + d) // 2); time.sleep(2); put(f"{w}-cc", ImageGrab.grab((1920 - int(420 * S), 0, 1920, int(600 * S))), 95)
        key(27); time.sleep(.8)
    except Exception: traceback.print_exc()
    p.kill(); time.sleep(2)
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log"); print(open(log, encoding="utf8", errors="replace").read()[-1500:])
