import ctypes as C, os, shutil, subprocess, sys, time
import win32com.client
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4)); H = C.c_void_p
for f in ("GetForegroundWindow", "CreateWindowExW", "FindWindowW"): getattr(u, f).restype = C.c_void_p
EP = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
def text(f, h):
    b = C.create_unicode_buffer(256); f(H(h), b, 256); return b.value
def find(t):
    v = []; u.EnumWindows(EP(lambda h, _: v.append(h) or True), None)
    return [h for h in v if u.IsWindowVisible(H(h)) and text(u.GetWindowTextW, h) == t]
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def wind():
    key(0x5B, 0); key(0x44, 0); key(0x44, 1); key(0x5B, 1)
here, py = os.path.dirname(os.path.abspath(__file__)), os.path.dirname(sys.executable); wins = []
for n, w, h, x, y in [("A", 560, 380, 300, 60), ("B", 520, 380, 340, 120), ("C", 600, 440, 320, 90)]:
    p = os.path.join(py, f"stress{n}.exe"); shutil.copy(sys.executable, p)
    subprocess.Popen([p, os.path.join(here, "win.py"), f"Stress {n}", "plain", *map(str, (w, h, x, y))], creationflags=0x08000000)
    while not find(f"Stress {n}"): time.sleep(.1)
    wins.append(find(f"Stress {n}")[0])
u.SetForegroundWindow(H(wins[2])); time.sleep(3)
sh = win32com.client.Dispatch("Shell.Application")
def pump():
    m = (C.c_byte * 64)()
    while u.PeekMessageW(m, None, 0, 0, 1): u.DispatchMessageW(m)
def cover(ex):
    h = u.CreateWindowExW(ex, "STATIC", "cover", 0x90000000, 200, 50, 700, 550, None, None, None, None)
    u.SetWindowPos(H(h), H(-1), 0, 0, 0, 0, 0x53); pump(); return h
tray = lambda n: u.PostMessageW(H(u.FindWindowW("Shell_TrayWnd", None)), 0x111, C.c_void_p(n), None)
methods = {"win+d": wind, "com toggle": sh.ToggleDesktop, "com undo": sh.UndoMinimizeALL, "407": lambda: tray(407), "416": lambda: tray(416)}
state = lambda: [int(u.IsIconic(H(h))) for h in wins]
for cov in (None, 0x08000088, 0x080800A8):
    for name, f in methods.items():
        for wait in (3, .6):
            for h in wins: u.ShowWindow(H(h), 9)
            time.sleep(.5); u.SetForegroundWindow(H(wins[2])); time.sleep(1.5)
            up = state(); wind(); time.sleep(wait); away = state()
            c = cover(cov) if cov else None; time.sleep(.05); pump(); t = time.time(); f(); back = [None] * 3
            while time.time() - t < 1.5:
                pump()
                for i, h in enumerate(wins):
                    if back[i] is None and not u.IsIconic(H(h)): back[i] = round((time.time() - t) * 1000)
                time.sleep(.004)
            print(f"cover {cov and hex(cov)} {name:11} after {wait}s: up {up} away {away} back ms {back} end {state()} front {text(u.GetWindowTextW, u.GetForegroundWindow() or 0)!r}", flush=True)
            if c: u.DestroyWindow(H(c))
