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
json.dump({"name": "t", "main": "main.js"}, open("package.json", "w"))
open("main.js", "w").write("""const {app, BrowserWindow, ipcMain} = require('electron');
app.whenReady().then(() => { const w = new BrowserWindow({x: 440, y: 120, width: 900, height: 590, frame: false, backgroundColor: '#000000', title: 'Unnamed', webPreferences: {nodeIntegration: true, contextIsolation: false}});
w.loadFile('u.html'); ipcMain.on('min', () => w.minimize()); ipcMain.on('max', () => w.isMaximized() ? w.unmaximize() : w.maximize()); });""")
open("u.html", "w").write("""<title>Unnamed</title><body style='margin:0;overflow:hidden;background:#171a21;color:#dde;font:16px Segoe UI'>
<div style='display:flex;height:40px;background:#000'><div style='flex:1;-webkit-app-region:drag'>Unnamed</div>
<button style='width:32px' onclick="require('electron').ipcRenderer.send('min')">_</button><button style='width:32px' onclick="require('electron').ipcRenderer.send('max')">O</button><button style='width:32px'>X</button></div>""" + "<p>Rows of a page</p>" * 60)
subprocess.run("npm i electron@43 --no-audit --no-fund", shell=True)
subprocess.Popen(r"node_modules\.bin\electron.cmd .", shell=True)
h = None; t0 = time.time()
while not h and time.time() - t0 < 60: time.sleep(.5); h = u.FindWindowW(None, "Unnamed")
wins = {"plain": make("EdgePlain", "900x560+440+120", "0"), "own": h}
print("DELAY own button window", h)
class AI(C.Structure): _fields_ = [("n", C.c_uint), ("v", C.c_int)]
def anim(on):
    a = AI(8, on); u.SystemParametersInfoW(0x49, 8, C.byref(a), 3)
def animated():
    a = AI(8, 0); u.SystemParametersInfoW(0x48, 8, C.byref(a), 0); return a.v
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
    out = rf"D:\out\{name}"; os.makedirs(out); anim(1)
    p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1")); time.sleep(12)
    for kind in ("own", "plain"):
        for k, w in wins.items(): u.ShowWindow(H(w), 9 if k == kind else 0)
        h = wins[kind]; u.SetForegroundWindow(H(h)); time.sleep(4); r = rect(h); spot = None
        for x in range(860, 1000, 12):
            u.SetForegroundWindow(H(h)); time.sleep(.6); click(x, 985); time.sleep(1.5)
            if iconic(h): spot = x; break
        print("DELAY", name, kind, "icon at", spot, (r.left, r.top, r.right, r.bottom), "animation", animated(), flush=True)
        if spot is None: continue
        def tidy(w, _):
            b = C.create_unicode_buffer(200); u.GetClassNameW(H(w), b, 200)
            if w not in wins.values() and u.IsWindowVisible(H(w)) and b.value in ("CabinetWClass", "Chrome_WidgetWin_1", "ApplicationFrameWindow", "Notepad", "MozillaWindowClass"): print("DELAY hid", b.value); u.ShowWindow(H(w), 0)
            return True
        u.EnumWindows(EP(tidy), None)
        def over(w, _):
            q = W.RECT(); u.GetWindowRect(H(w), C.byref(q)); b = C.create_unicode_buffer(200); u.GetClassNameW(H(w), b, 200); c = C.c_int(); C.windll.dwmapi.DwmGetWindowAttribute(H(w), 14, C.byref(c), 4)
            if u.IsWindowVisible(H(w)) and not c.value and q.left <= r.left - 2 < q.right and q.top <= 400 < q.bottom: print("DELAY over", kind, w == h, b.value, (q.left, q.top, q.right, q.bottom), hex(u.GetWindowLongW(H(w), -20) & 0xffffffff))
            return True
        u.EnumWindows(EP(over), None)
        u.SendMessageW.argtypes = [H, C.c_uint, C.c_size_t, C.c_ssize_t]; u.SendMessageW.restype = C.c_ssize_t
        print("DELAY", kind, "style", hex(u.GetWindowLongW(H(h), -16) & 0xffffffff), "hits", {d: u.SendMessageW(H(h), 0x84, 0, ((r.top + 20) << 16) | (r.right - d)) for d in range(10, 200, 12)}, flush=True)
        L = r.left; left = None
        for i in range(5):
            time.sleep(1); u.SetCursorPos(spot, 985); time.sleep(.6); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.07); u.mouse_event(4, 0, 0, 0, 0); t0 = time.time(); fr = []
            while time.time() - t0 < 1.3:
                g = sc.grab({"left": L - 4, "top": 400, "width": 16, "height": 1}); b = g.bgra; fr.append((round((time.time() - t0) * 1000), [b[k * 4 + 1] for k in range(16)]))
            last = fr[-1][1]; j = 4
            print("LINE", name, kind, i, "pixel", j, "settled", last, "seq", " ".join(f"{t}:{v[j]}" for t, v in fr if t > 350), flush=True)
            time.sleep(1.2 if i % 2 else 0); u.SetForegroundWindow(H(h)); time.sleep(1.5 if i % 2 else .05)
            bx, by = (r.right - 78, r.top + 20) if kind == "own" else (r.right - 115, r.top + 15)
            u.SetCursorPos(bx, by); time.sleep(.6); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.07); u.mouse_event(4, 0, 0, 0, 0); t0 = time.time(); fun = []
            while time.time() - t0 < .8:
                g = sc.grab({"left": X - 60, "top": 800, "width": 120, "height": 90}); b = g.bgra; fun.append((round((time.time() - t0) * 1000), sum(abs(b[k * 4] - b[k * 4 + 1]) < 25 and b[k * 4] < 90 for k in range(0, 120 * 90, 7))))
            print("AWAY", name, kind, i, "gone", iconic(h), "animation", animated(), "below", " ".join(f"{t}:{v}" for t, v in fun), flush=True)
        if kind == "own":
            for i in range(3):
                u.SetForegroundWindow(H(h)); time.sleep(2.5); q = rect(h); u.SetCursorPos(q.right - 48, q.top + 20); time.sleep(.5); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.07); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.1); a = animated(); time.sleep(.8); q = rect(h)
                print("AWAY", name, "maximize button: animation", a, "size now", q.right - q.left, "iconic", iconic(h), flush=True)
        for l in lamp(out).splitlines()[-60:]: print("LOG", name, kind, l[:150])
        # The mouse goes down and up where a likely button isn't one: nothing may cover the window.
    print("alive", p.poll() is None); p.kill(); time.sleep(2)
anim(0)
