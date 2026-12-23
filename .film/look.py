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
    p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1" if sys.argv[1] == "look" else "0")); time.sleep(10); return p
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
if sys.argv[1] == "look":
    liquid = dict(background_color="liquid")
    looks = {"liquid": liquid, "strong": dict(liquid, liquid_bend=28.0, liquid_blur=0.6, liquid_rim=80.0, liquid_dark=9.0), "acrylic": dict(background_color="acrylic", status_area=False), "mica": dict(background_color="mica", status_area=False), "system": dict(background_color="system", status_area=False), "winblur": dict(background_color="acrylic", steady_blur=False, status_area=False)}
    for name, more in looks.items():
        got = {}
        for which in ("before", "after"):
            out = rf"D:\out\{name}-{which}"; p = start(which, out, **more); got[which] = shot()
            if "liquid" in more.values():
                send(f"{name}-{which}", got[which]); sweep(960, 1045); send(f"{name}-{which}-hover", shot()); sweep(720, 1045); send(f"{name}-{which}-hover2", shot()); logs(out)
            if name == "strong" and which == "after":
                subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4)
                u.FindWindowW.restype = H; w = u.FindWindowW("HarborDockSettings", None); print("SAME window", w)
                if w:
                    r = W.RECT(); u.GetWindowRect(H(w), C.byref(r)); u.SetForegroundWindow(H(w)); time.sleep(1)
                    def grab(n): send(n, ImageGrab.grab((r.left, r.top, r.right, r.bottom)))
                    def at(x, y): u.SetCursorPos(r.left + x, r.top + y); time.sleep(.3)
                    def press(up=True):
                        u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05)
                        if up: u.mouse_event(4, 0, 0, 0, 0)
                    at(30, 28); grab("real-buttons")
                    at(520, 95); press(); time.sleep(.03); grab("real-slide"); time.sleep(.8); grab("real-background")
                    at(790, 520); press(False); time.sleep(.5); u.SetCursorPos(r.left + 760, r.top + 520); time.sleep(.6); grab("real-hold"); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.6)
                    at(74, 28); press(); time.sleep(1.2); print("SAME maximized", u.IsZoomed(H(w))); at_ = W.RECT(); u.GetWindowRect(H(w), C.byref(at_))
                    u.SetCursorPos(at_.left + 82, at_.top + 35); time.sleep(.3); send("real-max", ImageGrab.grab().resize((1280, 720))); u.ShowWindow(H(w), 9); time.sleep(1)
                    u.SetCursorPos(r.left + 52, r.top + 28); time.sleep(.3); press(); time.sleep(2); print("SAME minimized", u.IsIconic(H(w))); u.ShowWindow(H(w), 9); time.sleep(2)
                    u.SetCursorPos(r.left + 30, r.top + 28); time.sleep(.3); press(); time.sleep(1); print("SAME still there after close", u.IsWindow(H(w)))
            stop(p)
        diff = ImageChops.difference(*got.values()); big = max(b for _, b in diff.getextrema()); hist = diff.convert("L").histogram()
        print(f"SAME {name}: largest difference {big}, pixels off by more than 8: {sum(hist[9:])}", flush=True)
        if name not in ("liquid", "strong"): send(f"{name}-after", got["after"])
else:
    open("w.py", "w").write('''import tkinter as tk, ctypes as C
C.windll.user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
r = tk.Tk(); r.overrideredirect(True); r.geometry("1920x500+0+580"); c = tk.Canvas(r, bg="#245", highlightthickness=0); c.pack(fill="both", expand=True)
for i in range(90): c.create_rectangle(i * 44 - 1000, (i * 37) % 460, i * 44 - 970, (i * 37) % 460 + 40, fill=f"#{(i*53)%200+55:02x}{(i*91)%200+55:02x}{(i*29)%200+55:02x}")
n = 0
def go():
    global n
    n += 1; c.move("all", 3 if n // 200 % 2 == 0 else -3, 0); r.after(8, go)
go(); r.mainloop()''')
    import ctypes.wintypes as W
    def times(pid):
        h = k.OpenProcess(0x1000, 0, pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
    dp = int(subprocess.check_output(["powershell", "-c", "(Get-Process dwm | select -First 1).Id"])); res = {}
    def measure(p, secs, move=False):
        a, b, t0, n = times(dp), times(p.pid), time.perf_counter(), 0
        while (t := time.perf_counter() - t0) < secs:
            if move: u.SetCursorPos(int(960 + 300 * math.sin(t * 2)), 1030)
            dwm.DwmFlush(); n += 1
        return (times(dp) - a) / secs / 10, (times(p.pid) - b) / secs / 10, n / secs
    strong = dict(background_color="liquid", liquid_bend=28.0, liquid_blur=0.6, liquid_rim=80.0, liquid_dark=9.0)
    for turn in range(3):
        for which in (("before", "after") if turn % 2 == 0 else ("after", "before")):
            p = start(which, r"D:\out\cost", **strong); idle = measure(p, 4); hov = measure(p, 6, True); u.SetCursorPos(960, 300); time.sleep(1.5)
            w = subprocess.Popen([sys.executable, "w.py"], creationflags=0x08000000); time.sleep(3); mov = measure(p, 8); w.kill()
            for what, v in (("idle", idle), ("pointer moving", hov), ("moving window behind", mov)): res.setdefault((what, which), []).append(v)
            stop(p)
    logs(r"D:\out\cost")
    for key, v in sorted(res.items()):
        m = [sorted(x)[len(x) // 2] for x in zip(*v)]
        print(f"COST {key}: Windows' drawing {m[0]:.1f}% of a core, dock {m[1]:.1f}%, {m[2]:.0f} frames/s; all {[tuple(round(y, 1) for y in x) for x in v]}", flush=True)
