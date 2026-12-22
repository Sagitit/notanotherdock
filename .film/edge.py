# TEMPORARY: follows the light just under a window as it goes and comes back. edge.py name=exe ...
import base64, ctypes as C, ctypes.wintypes as W, glob, io, json, os, subprocess, sys, time
import mss
from PIL import Image
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4)); u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
u.SystemParametersInfoW(0x103F, 0, H(1), 3); u.SystemParametersInfoW(0x1025, 0, H(1), 3)
wall = Image.new("RGB", (1920, 1080), "#c8d2f0"); wall.save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
open("w.py", "w").write('''import sys, tkinter as tk, ctypes as C
name, at, quiet = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
C.windll.user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
r = tk.Tk(); r.title(name); r.geometry(at)
t = tk.Text(r, font=("Segoe UI", 11), bg="#15151f", fg="#dde", bd=0); t.pack(fill="both", expand=True)
t.insert("1.0", "\\n".join(f"Line {n}: every row of this page flows into its icon" for n in range(60))); r.update()
u = C.windll.user32; u.GetAncestor.restype = C.c_void_p; h = u.GetAncestor(C.c_void_p(r.winfo_id()), 2)
v = C.c_int(1); C.windll.dwmapi.DwmSetWindowAttribute(C.c_void_p(h), 20, C.byref(v), 4)
if quiet:
    P = C.WINFUNCTYPE(C.c_ssize_t, C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t)
    u.GetWindowLongPtrW.restype = C.c_void_p; u.SetWindowLongPtrW.argtypes = [C.c_void_p, C.c_int, C.c_void_p]
    u.CallWindowProcW.argtypes = [C.c_void_p, C.c_void_p, C.c_uint, C.c_size_t, C.c_ssize_t]; u.CallWindowProcW.restype = C.c_ssize_t
    old = u.GetWindowLongPtrW(C.c_void_p(h), -4)
    new = P(lambda a, m, w, l: 1 if m == 0x86 else u.CallWindowProcW(old, a, m, w, l)); u.SetWindowLongPtrW(h, -4, C.cast(new, C.c_void_p))
u.SetWindowPos(C.c_void_p(h), None, 0, 0, 0, 0, 0x37)
r.mainloop()''')
def make(n, at, q):
    subprocess.Popen([sys.executable, "w.py", n, at, q], creationflags=0x08000000); h = None
    while not h: time.sleep(.2); h = u.FindWindowW(None, n)
    return h
wins = {"plain": make("EdgePlain", "700x420+100+80", "0"), "quiet": make("EdgeQuiet", "700x420+1000+80", "1")}
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True); base = json.load(open(r".film\config.json"))
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def win_d(): key(0x5B, 0); time.sleep(.05); key(0x44, 0); key(0x44, 1); key(0x5B, 1)
def click(x, y): u.SetCursorPos(x, y); time.sleep(.25); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
def lamp(out): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
def rect(h):
    r = W.RECT(); C.windll.dwmapi.DwmGetWindowAttribute(H(h), 9, C.byref(r), 16); return r
sc = mss.mss()
def follow(name, h, r, act, secs=1.6):
    box = {"left": (r.left + r.right) // 2 - 10, "top": r.bottom, "width": 20, "height": 20}; out = []; t0 = time.perf_counter(); act(); off = time.perf_counter() - t0
    while time.perf_counter() - t0 < secs + off:
        g = sc.grab(box); t = time.perf_counter() - t0 - off; out.append((t, [g.pixel(10, y)[0] for y in (3, 8, 16)]))
    line = []; last = None
    for t, v in out:
        if v != last: line.append(f"{t*1000:.0f}:{'/'.join(map(str, v))}"); last = v
    print("EDGE", name, f"fg={u.GetForegroundWindow() == h}", len(out), "grabs", " ".join(line), flush=True)
for a in sys.argv[1:]:
    name, exe = a.split("=")
    json.dump(dict(base, hide_taskbar=False), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
    out = rf"D:\out\{name}"; os.makedirs(out)
    p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1")); time.sleep(8)
    for kind in ("plain", "quiet"):
        for k, h in wins.items(): u.ShowWindow(H(h), 9 if k == kind else 0)
        h = wins[kind]; u.SetForegroundWindow(H(h)); time.sleep(3); r = rect(h); spot = None
        for x in range(860, 1060, 12):
            click(x, 985); time.sleep(1.2)
            f = u.GetForegroundWindow(); b = C.create_unicode_buffer(99); u.GetClassNameW(H(f), b, 99); print("probe", x, b.value)
            if u.IsIconic(H(h)): spot = x; break
        print("EDGE", name, kind, "icon at", spot)
        if spot is None: continue
        im = sc.grab({"left": 600, "top": 880, "width": 720, "height": 200}); b = io.BytesIO(); Image.frombytes("RGB", im.size, im.rgb).save(b, "JPEG"); print("PIC", name, kind, base64.b64encode(b.getvalue()).decode())
        for i in range(3):
            follow(f"{name} {kind} back{i}", h, r, lambda: click(spot, 985)); time.sleep(2.5)
            follow(f"{name} {kind} away{i}", h, r, lambda: click(spot, 985)); time.sleep(1.5)
        click(spot, 985); time.sleep(2)
    for front in ("plain", "quiet"):
        for k, h in wins.items(): u.ShowWindow(H(h), 9)
        u.SetForegroundWindow(H(wins[front])); time.sleep(3); rs = {k: rect(h) for k, h in wins.items()}
        for k in wins:
            follow(f"{name} win+d front={front} {k} away", wins[k], rs[k], win_d); time.sleep(1.5)
            follow(f"{name} win+d front={front} {k} back", wins[k], rs[k], win_d, 2.2); time.sleep(2.5)
    print("alive", p.poll() is None); print("\n".join(l for l in lamp(out).splitlines() if "shadow is" in l or "early" in l)); p.kill(); time.sleep(2)
