# TEMPORARY: pictures of each glass type before and after, and what the glass costs to draw.
import base64, ctypes as C, ctypes.wintypes as W, glob, io, json, math, os, subprocess, sys, threading, time
from PIL import Image, ImageDraw, ImageChops, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4)); dwm = C.WinDLL("dwmapi"); k = C.WinDLL("kernel32"); k.OpenProcess.restype = H
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
S = 2; im = Image.new("RGB", (1920 * S, 1080 * S)); d = ImageDraw.Draw(im)
for y in range(1080 * S):
    f = y / (1080 * S); d.line([(0, y), (1920 * S, y)], fill=(int(40 + 180 * f), int(110 + 20 * f), int(190 - 130 * f)))
for i, col in enumerate([(235, 150, 60), (205, 95, 50), (60, 120, 160), (240, 190, 110)]):
    pts = [(x, int((820 + 60 * i + 45 * math.sin(x / S / 210 + i * 1.7)) * S)) for x in range(0, 1920 * S + 8, 8)]
    d.polygon(pts + [(1920 * S, 1080 * S), (0, 1080 * S)], fill=col)
for n in range(26):
    d.line([(x, int((790 + n * 13 + 26 * math.sin(x / S / 150 + n * .22)) * S)) for x in range(0, 1920 * S + 8, 8)], fill=(255, 240, 220), width=3)
for x in range(0, 1920, 96): d.line([(x * S, 760 * S), ((x + 60) * S, 1080 * S)], fill=(30, 60, 90), width=5)
im.resize((1920, 1080), Image.LANCZOS).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True); base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, smart_hide=False, clock_seconds=False, resources=False, now_playing=False, status_area=True, window_previews=False, magnification=1.45, show_running_apps=False, corner_radius=21.0, pinned=[dict(name=n, path=p) for n, p in [('Explorer', r'C:\Windows\explorer.exe'), ('Edge', r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'), ('Notepad', r'C:\Windows\System32\notepad.exe'), ('Paint', r'C:\Windows\System32\charmap.exe'), ('Tasks', r'C:\Windows\System32\Taskmgr.exe'), ('Terminal', r'C:\Windows\System32\cmd.exe'), ('Registry', r'C:\Windows\regedit.exe')]])
def start(which, out, **more):
    exe = rf"D:\run\{which}\dockhunt.exe"; json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\before\\dockhunt.exe\nD:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    os.makedirs(out, exist_ok=True); u.SetCursorPos(960, 300)
    p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(10); return p
def stop(p): 
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
BOX = (300, 850, 1620, 1080)
def shot(): return ImageGrab.grab(BOX)
def send(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=93, subsampling=0); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("PIC", name, t[i:i + 4000], flush=True)
def logs(out):
    for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True): print("LOG", f, open(f, errors="replace").read()[-3500:])
def sweep(x, y): 
    for i in range(12): u.SetCursorPos(x - 60 + 5 * i, y); time.sleep(.02)
    time.sleep(.9)

def pic(n, box=None): send(n, ImageGrab.grab(box))
def at(x, y): u.SetCursorPos(x, y); time.sleep(.35)
def down(): u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.9)
def work():
    r = W.RECT(); u.SystemParametersInfoW(48, 0, C.byref(r), 0); return (r.left, r.top, r.right, r.bottom)
u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
def bar():
    h = u.FindWindowW("HarborDockTopBar", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)) if h else None
    return (bool(h), bool(h and u.IsWindowVisible(H(h))), (r.left, r.top, r.right, r.bottom))
liquid = dict(background_color="liquid", liquid_bend=24.0, liquid_blur=1.0, liquid_rim=65.0, glass_theme="light", weather=False)
print("SAME work before", work()); out = r"D:\out\bar"; p = start("after", out, **liquid); print("SAME bar", bar(), "work", work())
pic("bar-rest", (0, 0, 1920, 130))
n = subprocess.Popen(["notepad.exe"]); time.sleep(3); nw = u.FindWindowW("Notepad", None); print("SAME notepad", nw)
u.ShowWindow(H(nw), 3); time.sleep(1); r = W.RECT(); u.GetWindowRect(H(nw), C.byref(r)); print("SAME maximized top", r.top, "bottom", r.bottom)
u.ShowWindow(H(nw), 9); u.SetWindowPos(H(nw), None, 500, 200, 800, 500, 0x10); u.SetForegroundWindow(H(nw)); time.sleep(1.5); pic("bar-notepad", (0, 0, 1920, 130))
L = (0, 0, 640, 520); R = (1280, 0, 1920, 1000)
at(28, 3); pic("bar-hover", (0, 0, 640, 130)); down(); at(80, 60); at(110, 75); pic("bar-dock", L)
at(28, 12); at(75, 12); time.sleep(.9); at(110, 45); pic("bar-app", L)
at(150, 12); time.sleep(.9); at(180, 80); pic("bar-window", L)
at(150, 12); down(); pic("bar-closed", L)
at(150, 12); down(); at(900, 700); down(); pic("bar-dismissed", L)
at(1850, 12); down(); at(1850, 400); time.sleep(.6); pic("bar-clock", R); at(1850, 12); down(); pic("bar-clock-closed", R)
for x in range(1790, 1600, -4):
    u.SetCursorPos(x, 12)
    time.sleep(.02)
import itertools
# Quick Settings: found by trying along the bar.
quick = None
for x in (1752, 1745, 1760, 1738, 1768):
    at(x, 12); down(); time.sleep(.5); h = u.FindWindowW("HarborDockQuickSettings", None)
    if h and u.IsWindowVisible(H(h)): quick = x; break
    at(900, 700); down()
print("SAME quick at", quick); pic("bar-quick", R)
q = W.RECT(); u.GetWindowRect(H(u.FindWindowW("HarborDockQuickSettings", None)), C.byref(q)); print("SAME quick window", q.left, q.top, q.right, q.bottom)
at(1732, 159); pic("quick-hover", R); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.3); pic("quick-held", R); u.SetCursorPos(1732, 700); time.sleep(.2); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.3)
if not u.IsWindowVisible(H(u.FindWindowW("HarborDockQuickSettings", None))): at(quick or 1752, 12); down()
at(1804, 298); pic("quick-pencil", R)
at(900, 700); down(); time.sleep(.5)
u.SetWindowPos(H(nw), None, 500, 8, 800, 500, 0x10); time.sleep(1.5); pic("bar-frost", (0, 0, 1920, 130))
u.SetWindowPos(H(nw), None, 500, 200, 800, 500, 0x10); time.sleep(1.5); pic("bar-frost-gone", (0, 0, 1920, 130))
open("full.py", "w").write("import tkinter as tk\nr = tk.Tk(); r.attributes('-fullscreen', True); r.configure(bg='#223'); r.after(5000, r.destroy); r.focus_force(); r.mainloop()")
f = subprocess.Popen([sys.executable, "full.py"], creationflags=0x08000000); time.sleep(3.2); print("SAME bar in full screen", bar()); pic("bar-full", (0, 0, 1920, 130)); f.wait(); time.sleep(2); print("SAME bar after", bar())
u.ShowWindow(H(nw), 6); time.sleep(2); pic("bar-desktop", (0, 0, 640, 130))
pic("bar-all")
for r_ in range(4):
    u.ShowWindow(H(nw), 9); u.SetForegroundWindow(H(nw)); time.sleep(1); at(quick or 1752, 12); down(); at(900, 700); down(); u.ShowWindow(H(nw), 6); time.sleep(2); pic("again%d" % r_, (300, 960, 1620, 1080))
json.dump(dict(base, **dict(liquid, glass_theme="dark")), open(cfgd + r"\config.json", "w")); time.sleep(3); at(28, 12); down(); at(80, 60); pic("bar-dark", L); at(900, 700); down(); u.ShowWindow(H(nw), 9); u.SetWindowPos(H(nw), None, 500, 8, 800, 500, 0x10); time.sleep(1.5); pic("bar-frost-dark", (0, 0, 1920, 130)); u.ShowWindow(H(nw), 6); time.sleep(1); at(900, 700); down()
at(quick or 1752, 12); down(); time.sleep(.6); pic("bar-quick-dark", R); at(1850, 12); time.sleep(.2); down(); at(1800, 400); pic("bar-clock-dark", R); at(900, 700); down()
# The dock's own menu and panels in the same look.
u.SetCursorPos(560, 1040); time.sleep(.6); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.2); pic("dock-menu", (200, 500, 1000, 1080)); at(900, 300); down()
json.dump(dict(base, **dict(liquid, background_color="acrylic")), open(cfgd + r"\config.json", "w")); time.sleep(4); print("SAME acrylic: bar", bar(), "work", work())
json.dump(dict(base, **liquid), open(cfgd + r"\config.json", "w")); time.sleep(4); print("SAME liquid again: bar", bar(), "work", work())
def times(pid):
    h = k.OpenProcess(0x1000, 0, pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
a = times(p.pid); time.sleep(5); print("SAME dock at rest %", (times(p.pid) - a) / 50)
stop(p); print("SAME work after", work()); logs(out)
