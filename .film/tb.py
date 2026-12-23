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

u.FindWindowExW.restype = H
def bars():
    out = []; h = None
    while True:
        h = u.FindWindowExW(None, H(h) if h else None, "Shell_TrayWnd", None)
        if not h: return out
        pid = W.DWORD(); u.GetWindowThreadProcessId(H(h), C.byref(pid)); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); out.append((pid.value, bool(u.IsWindowVisible(H(h))), r.top))
def up(pid): return any(p != pid and v and top < 1060 for p, v, top in bars())
def state(pid): return [(v, top) for p, v, top in bars() if p != pid]
open("full.py", "w").write("import tkinter as tk\nr = tk.Tk(); r.attributes('-fullscreen', True); r.configure(bg='#223'); r.after(3000, r.destroy); r.focus_force(); r.mainloop()")
n = subprocess.Popen(["notepad.exe"]); time.sleep(3); nw = u.FindWindowW("Notepad", None)
cases = [("main", "before", {}, None), ("nobar", "after", dict(top_bar=False), "1"), ("bar", "after", {}, "1"), ("bar+fix", "after", {}, None)]
tally = {}
for round in range(4):
    for name, which, more, nofix in cases:
        os.environ.pop("NOFIX", None)
        if nofix: os.environ["NOFIX"] = nofix
        p = start(which, r"D:\out\tb", **dict(liquid, **more)); res = []
        for full in (False, True, False):
            u.ShowWindow(H(nw), 9); u.SetForegroundWindow(H(nw)); time.sleep(1.2)
            if full: f = subprocess.Popen([sys.executable, "full.py"], creationflags=0x08000000); f.wait(); time.sleep(1.5); u.SetForegroundWindow(H(nw)); time.sleep(.5)
            b = state(p.pid); u.ShowWindow(H(nw), 6); seen = []
            for t_ in range(40): time.sleep(.1); seen.append(up(p.pid))
            res.append((sum(seen), seen[-1])); print("SAME", round, name, "full" if full else "plain", "before", b, "tenths up", sum(seen), "end", seen[-1], state(p.pid), flush=True)
        stop(p); tally.setdefault(name, []).append([r[0] for r in res])
print("SAME tally", tally)
