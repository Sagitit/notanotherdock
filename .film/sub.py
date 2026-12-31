# TEMPORARY: films the control center's submenus.
import ctypes as C, base64, io, json, os, subprocess, sys, time, traceback
from PIL import Image, ImageGrab
import numpy as np, uiautomation as auto
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(2)
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
class AI(C.Structure): _fields_ = [("cbSize", C.c_uint), ("iMinAnimate", C.c_int)]
ai = AI(8, 1); u.SystemParametersInfoW(0x49, 8, C.byref(ai), 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
yy, xx = np.mgrid[:1080, :1920]
a = np.stack([90 + 110 * yy / 1080, 70 + 60 * yy / 1080, 140 + 30 * np.sin((xx + yy) / 90)], -1).astype("uint8")
Image.fromarray(a).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
exe, look, theme = sys.argv[1], sys.argv[2], sys.argv[3]
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, glass_theme=theme, theme=theme, show_in_recordings=True, move_hint_seen=True, top_bar=False,
    background_color="acrylic" if look == "win" else "liquid")
ar = look == "ar"
if ar: base["language"] = "ar"
json.dump(base, open(cfgd + r"\config.json", "w", encoding="utf-8"))
open(cfgd + r"\run-without-installing.txt", "w").write(os.path.abspath(exe)); open(cfgd + r"\setup-done", "w").write("1")
open(cfgd + r"\quick-tiles.txt", "w").write("\n".join("wifi bluetooth power-mode mute dark-mode project cast night-light".split()) + "\n")
if os.path.exists(cfgd + r"\quick-layout.txt"): os.remove(cfgd + r"\quick-layout.txt")
def put(name, im, q=70):
    b = io.BytesIO(); im.convert("RGB").save(b, "JPEG", quality=q); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("ZPIC", f"{look}-{theme}-{name}", i // 4000, s[i:i + 4000], flush=True)
def esc(s): return s.encode("unicode_escape").decode()
def nodes(p):
    out = []
    for c, _ in auto.WalkControl(auto.GetRootControl(), maxDepth=4):
        if c.ProcessId == p.pid:
            r = c.BoundingRectangle; out.append((c.Name, (r.left, r.top, r.right, r.bottom)))
    return out
def find(p, *names):
    ns = nodes(p)
    for exact in (True, False):
        for x in names:
            for n, r in ns:
                if (x == n if exact else x.lower() in n.lower()) and r[2] > r[0]: return r
    raise Exception(f"no {esc(str(names))} in {esc(str([n for n, _ in ns]))}")
def move(x, y):
    u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0)
def click(r, right=False):
    move((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(.3)
    u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
def key(vk): u.keybd_event(vk, 0, 0, 0); time.sleep(.04); u.keybd_event(vk, 0, 2, 0); time.sleep(.25)
box = None
def snap(): return ImageGrab.grab(box)
def film(tag, secs=.6):
    s = time.time(); fs = []
    while time.time() - s < secs: fs.append((time.time() - s, snap())); time.sleep(.01)
    n = 7
    print("frames", tag, len(fs))
    for i in range(n):
        t, im = fs[round(i * (len(fs) - 1) / (n - 1))]
        put(f"{tag}-{i}-{int(t * 1000):04d}", im.resize((im.width // 2, im.height // 2)), 65)
p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(14)
try:
    click(find(p, "Quick Settings", "Control Center", "Ethernet", "Network", "Volume", "الإعدادات السريعة", "الشبكة", "مستوى الصوت")); time.sleep(2.5)
    ns = nodes(p); print("panel", esc(str(ns)))
    wifi = find(p, "Wi-Fi", "Wi‑Fi", "واي فاي")
    left = wifi[2] - 420 if ar else wifi[0] - 70
    box = (max(0, min(left, 1920 - 520)), 260, max(0, min(left, 1920 - 520)) + 520, 1080)
    move(960, 100); time.sleep(.5); put("main", snap())
    pages = [("wifi", ("Wi-Fi", "واي فاي")), ("bluetooth", ("Bluetooth", "بلوتوث")), ("sound", ("Mute", "كتم")), ("display", ("Dark mode", "الوضع الداكن")), ("power", ("Power mode", "وضع الطاقة")), ("screens", ("Project", "عرض"))]
    for i, (name, labels) in enumerate(pages):
        try:
            r = find(p, *labels)
            click(r, right=True)
            if i == 0: film("open-" + name)
            else: time.sleep(.9)
            move(960, 100); time.sleep(.6); put(name, snap())
            print("nodes", name, esc(str(nodes(p))))
            key(0x1B)
            if i == 0: film("back-" + name)
            else: time.sleep(.9)
        except Exception: traceback.print_exc()
    if look != "ar":
        try:
            # By keyboard only: walk to a tile, open with the menu key, move, go back.
            for _ in range(2): key(0x09)
            put("keys-1", snap())
            key(0x5D); time.sleep(.8); put("keys-2-menukey", snap())
            key(0x28); key(0x28); put("keys-3-down", snap())
            key(0x1B); time.sleep(.8); put("keys-4-back", snap())
        except Exception: traceback.print_exc()
        try:
            click(find(p, "Edit buttons", "Edit Controls", "Edit")); time.sleep(1.5); move(960, 100); time.sleep(.3); put("edit", snap())
            click(find(p, "Done", "Edit buttons", "Edit")); time.sleep(1)
        except Exception: traceback.print_exc()
except Exception: traceback.print_exc()
print("alive", p.poll() is None)
p.kill()
log = os.environ["LOCALAPPDATA"] + r"\HarborDock\harbor-dock.log"
for f in (log, cfgd + r"\harbor-dock.log"):
    if os.path.exists(f): print(open(f, encoding="utf-8", errors="replace").read()[-2500:])
