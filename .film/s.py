import base64, ctypes as C, ctypes.wintypes as W, io, json, os, subprocess, time
from PIL import Image, ImageDraw, ImageGrab
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(2)
im = Image.new("RGB", (1920, 1080)); d = ImageDraw.Draw(im)
for y in range(1080): d.line([(0, y), (1920, y)], fill=(40 + y // 6, 110, 190 - y // 9))
im.save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(C.c_void_p(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(C.c_void_p(h), 0)
    return True
u.EnumWindows(EP(hide), None)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
hubd = os.environ["LOCALAPPDATA"] + r"\WirelessBattery"; os.makedirs(hubd, exist_ok=True)
base = dict(top_bar=False, move_hint_seen=True, battery_hub=True, hide_taskbar=True, smart_hide=False, auto_hide=False, show_in_recordings=True, show_running_apps=False, status_area=False, window_previews=False, magnification=1.0, auto_update=False, recycle_bin=False, pinned=[dict(name="Explorer", path=r"C:\Windows\explorer.exe"), dict(name="Notepad", path=r"C:\Windows\System32\notepad.exe")])
def look(name, theme):
    m = dict(background_color="liquid") if name == "liquid" else dict(background_color="system", widget_style=name)
    return dict(m, theme=theme, glass_theme=theme)
def start(cfg, hub=True, **env):
    if hub:
        json.dump(dict(version=1, devices=[dict(key="dualsense", name="DualSense", percent=15, kind="gamepad", charging=False), dict(key="kb", name="Keychron K2", percent=82, kind="keyboard", charging=True)]), open(hubd + r"\status.json", "w"))
    elif os.path.exists(hubd + r"\status.json"): os.remove(hubd + r"\status.json")
    json.dump(dict(base, **cfg), open(cfgd + r"\config.json", "w"))
    exe = r"D:\run\after\dockhunt.exe"
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
    u.SetCursorPos(960, 300)
    p = subprocess.Popen([exe] + (["--settings"] if "PAGE" in env else []), env=dict(os.environ, **env)); time.sleep(9); return p
def stop(p):
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(1.5)
def click():
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.5)
def send(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=88); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name, t[i:i + 4000], flush=True)
def panel(name, theme, hub=True, bt=True):
    p = start(look(name, theme), hub, **({"BT": "1"} if bt else {}))
    for y in (1030, 1045, 1060):
        for x in range(300, 1640, 20): u.SetCursorPos(x, y); time.sleep(.03)
        if os.path.exists(r"D:\parts.txt"): break
    time.sleep(1)
    if not os.path.exists(r"D:\parts.txt"):
        print("no parts, alive", p.poll() is None); send("fail", ImageGrab.grab().resize((960, 540))); raise SystemExit(1)
    r = None
    for l in open(r"D:\parts.txt"):
        n, *v = l.strip().split("|"); r = tuple(map(int, v)) if n == "Battery" else r
    print(name, theme, r, open(r"D:\parts.txt").read(), flush=True)
    if r is None:
        send("fail", ImageGrab.grab().resize((960, 540))); raise SystemExit(1)
    x = (r[0] + r[2]) // 2; u.SetCursorPos(x, (r[1] + r[3]) // 2 + 10); time.sleep(.4); click()
    shot = ImageGrab.grab((max(x - 260, 0), 560, max(x - 260, 0) + 520, 1080)); stop(p); return shot
shots = [panel(n, t) for t in ("dark", "light") for n in ("liquid", "flyouts", "board", "tiles")]
shots.append(panel("flyouts", "dark", hub=False, bt=False))
p = start(look("liquid", "dark"), PAGE="1", BT="1")
u.GetForegroundWindow.restype = C.c_void_p
def window():
    r = W.RECT(); u.GetWindowRect(C.c_void_p(u.GetForegroundWindow()), C.byref(r)); return r
r = window(); settings = [ImageGrab.grab((r.left, r.top, r.right, r.bottom))]
u.SetCursorPos((r.left + r.right) * 6 // 10, (r.top + r.bottom) // 2)
for i in range(12): u.mouse_event(0x800, 0, 0, C.c_ulong(-120 & 0xffffffff), 0); time.sleep(.08)
time.sleep(1.5); settings.append(ImageGrab.grab((r.left, r.top, r.right, r.bottom))); stop(p)
grid = Image.new("RGB", (4 * 528, 3 * 528), (255, 255, 255))
for i, s in enumerate(shots): grid.paste(s, (i % 4 * 528, i // 4 * 528))
send("panels", grid)
w = sum(s.width + 8 for s in settings); g = Image.new("RGB", (w, settings[0].height), (255, 255, 255)); x = 0
for s in settings: g.paste(s, (x, 0)); x += s.width + 8
send("settings", g)
