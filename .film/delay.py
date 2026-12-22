# TEMPORARY: from the click to the first movement. delay.py name=exe ...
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
X = 890
wins = {"plain": make("EdgePlain", "900x560+440+120", "0"), "big": make("EdgeBig", "1500x760+200+20", "0")}
open("p.html", "w").write("<title>EdgeWeb</title><body style='background:#15151f;color:#dde;font:16px Segoe UI'>" + "<p>Every row of this page flows into its icon, and there are many of them.</p>" * 200)
edge = next(p for p in (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe") if os.path.exists(p))
subprocess.Popen([edge, "--app=file:///" + os.path.abspath("p.html").replace("\\", "/"), "--no-first-run", r"--user-data-dir=D:\edge", "--window-position=440,120", "--window-size=900,590"])
def web():
    v = []; u.EnumWindows(EP(lambda h, _: v.append(h) or True), None)
    for h in v:
        b = C.create_unicode_buffer(200); u.GetWindowTextW(H(h), b, 200)
        if "EdgeWeb" in b.value and u.IsWindowVisible(H(h)): return h
t0 = time.time()
while not web() and time.time() - t0 < 40: time.sleep(.5)
wins["web"] = web(); print("DELAY web window", wins["web"])
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True); base = json.load(open(r".film\config.json"))
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def win_d(): key(0x5B, 0); time.sleep(.05); key(0x44, 0); key(0x44, 1); key(0x5B, 1)
def click(x, y): u.SetCursorPos(x, y); time.sleep(.25); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0)
def lamp(out): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
def rect(h):
    r = W.RECT(); C.windll.dwmapi.DwmGetWindowAttribute(H(h), 9, C.byref(r), 16); return r
sc = mss.mss()

def watch(r, secs=1.0):
    top, low = r.top - 10, 885
    box = {"left": X - 4, "top": top, "width": 8, "height": low - top}; out = []; end = time.time() + secs
    while time.time() < end:
        g = sc.grab(box); t = time.time(); b = g.bgra; w = g.width * 4
        out.append((t, [b[y * w + 16] for y in range(g.height)]))
    return out
import threading
def one(h, r, press):
    x = (r.top + 10) - (r.top - 10); mid = (r.top + r.bottom) // 2 - r.top + 10; under = r.bottom - r.top + 10 + 45
    was = watch(r, .12)[-1][1]; stamp = [0]
    def act():
        time.sleep(.1); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.07); u.mouse_event(4, 0, 0, 0, 0); stamp[0] = time.time()
    if press == "none": return
    t = threading.Thread(target=act); t.start(); fr = watch(r, 1.5); t.join(); t0 = stamp[0]
    first = lambda f: next((round((a - t0) * 1000) for a, v in fr if f(v)), None)
    moved = lambda a, b, n=6: (lambda v: sum(abs(v[y] - was[y]) > 45 for y in range(a, b)) >= n)
    return dict(any=first(moved(0, len(was))), under=first(moved(under, len(was))), top=first(moved(10, 40, 12)), mid=first(moved(mid - 10, mid + 10)), end=round(fr[-1][0] * 0) ), t0
def film(name, x):
    from PIL import Image
    import base64, io
    u.SetCursorPos(x, 985); time.sleep(.9); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.07); u.mouse_event(4, 0, 0, 0, 0); t0 = time.time(); f = []
    while time.time() - t0 < .85:
        g = sc.grab({"left": 160, "top": 0, "width": 1600, "height": 1060}); f.append((time.time() - t0, g))
    time.sleep(1.5); f = f[:24]; m = Image.new("RGB", (4 * 480, 6 * 318))
    for i, (t, g) in enumerate(f): m.paste(Image.frombytes("RGB", g.size, g.bgra, "raw", "BGRX").resize((480, 318)), (i % 4 * 480, i // 4 * 318))
    b = io.BytesIO(); m.save(b, "JPEG", quality=70); d = base64.b64encode(b.getvalue()).decode()
    print("FILMT", name, [round(t * 1000) for t, _ in f])
    for i in range(0, len(d), 3000): print("FILM", name, d[i:i + 3000], flush=True)
def iconic(h): return bool(u.IsIconic(H(h)))
med = lambda v: sorted(v)[len(v) // 2] if v else None
def show(name, rows):
    for k in ("any", "under", "mid", "top"):
        v = [x[k] for x in rows]; w = [y for y in v[1:] if y is not None]
        print(f"DELAY {name:34s} {k:6s} first {v[0]}  later median {med(w)}  all {v}", flush=True)
for a in sys.argv[1:]:
    name, exe = a.split("=")
    json.dump(dict(base, hide_taskbar=False, window_previews=False), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
    out = rf"D:\out\{name}"; os.makedirs(out)
    p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1")); time.sleep(12)
    for kind in ("web", "big"):
        for k, h in wins.items(): u.ShowWindow(H(h), 9 if k == kind or (kind == 'big' and k == 'web') else 0)
        u.SetWindowPos(H(wins['web']), 0, *((200, 20, 1500, 790) if kind == 'big' else (440, 120, 900, 590)), 4)
        h = wins[kind]; u.SetForegroundWindow(H(h)); time.sleep(4); r = rect(h); spot = None; marks = []
        for x in range(860, 1000, 12):
            u.SetForegroundWindow(H(h)); time.sleep(.6)
            click(x, 985); time.sleep(1.5)
            if iconic(h): spot = x; break
        print("DELAY", name, kind, "icon at", spot, (r.left, r.top, r.right, r.bottom), flush=True)
        if spot is None: continue
        res = {"icon away": [], "icon back": [], "button away": []}; bad = 0
        def go(what, x, y):
            global bad
            u.SetCursorPos(x, y); time.sleep(.9); got = one(h, r, "x"); marks.append((what, got[1])); res[what].append(got[0]); time.sleep(1.6)
        for i in range(8):
            go("icon back", spot, 985)
            if iconic(h): print("not back", i); u.ShowWindow(H(h), 9); time.sleep(1)
            time.sleep(.5 if i % 2 else 2.5)
            go("icon away", spot, 985)
            if not iconic(h): print("not away", i)
        if kind == "big":
            time.sleep(2.5); film(f"{name}-back", spot)
        else: go("icon back", spot, 985)
        for i in range(8):
            time.sleep(1); u.SetForegroundWindow(H(h)); go("button away", r.right - 115, r.top + 15)
            if not iconic(h): print("not away by its button", i); continue
            go("icon back", spot, 985)
        for k, v in res.items(): show(f"{name} {kind} {k}", v)
        log = [l.split(" ", 1) for l in lamp(out).splitlines()]
        for what, t0 in marks[2:6] + marks[-4:]:
            print(f"STEPS {name} {kind} {what}: " + " | ".join(f"{int(s) - t0 * 1000:.0f} {l[:70]}" for s, l in log if s.isdigit() and -150 < int(s) - t0 * 1000 < 700), flush=True)
    print("alive", p.poll() is None); p.kill(); time.sleep(2)
