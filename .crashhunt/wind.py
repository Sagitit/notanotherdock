# wind.py <dock.exe> <outdir>: Win+D over and over, with what the effect did for each press
import base64, io, threading
from PIL import ImageGrab, Image
import ctypes as C, ctypes.wintypes as W, glob, os, shutil, subprocess, sys, time
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4)); u.GetForegroundWindow.restype = C.c_void_p
exe, out = sys.argv[1:3]; os.makedirs(out, exist_ok=True); H = C.c_void_p
EP = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
def text(f, h):
    b = C.create_unicode_buffer(256); f(H(h), b, 256); return b.value
def find(**k):
    v = []; u.EnumWindows(EP(lambda h, _: v.append(h) or True), None)
    return [h for h in v if u.IsWindowVisible(H(h)) and all(text(getattr(u, f), h) == t for f, t in k.items())]
def anim():
    a = (C.c_uint * 2)(8, 0); u.SystemParametersInfoW(0x48, 8, a, 0); return a[1]
a = (C.c_uint * 2)(8, 1); u.SystemParametersInfoW(0x49, 8, a, 0)
here, py = os.path.dirname(os.path.abspath(__file__)), os.path.dirname(sys.executable); wins = []
for n, m, w, h, x, y in [("A", "plain", 560, 380, 300, 60), ("B", "paint", 520, 380, 340, 120), ("C", "plain", 600, 440, 320, 90)]:
    p = os.path.join(py, f"stress{n}.exe"); shutil.copy(sys.executable, p)
    subprocess.Popen([p, os.path.join(here, "win.py"), f"Stress {n}", m, *map(str, (w, h, x, y))], creationflags=0x08000000)
    t = time.time()
    while not find(GetWindowTextW=f"Stress {n}") and time.time() - t < 20: time.sleep(.1)
    wins.append(find(GetWindowTextW=f"Stress {n}")[0])
mons = []
u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, C.c_void_p, C.c_void_p, C.POINTER(W.RECT), C.c_void_p)(lambda m, d, r, l: mons.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0)
print("displays", mons, flush=True)
two = [m for m in mons if m[:2] != (0, 0)]
if two:
    u.MoveWindow(H(wins[1]), two[0][0] + 200, two[0][1] + 150, 900, 600, 1); u.MoveWindow(H(wins[0]), 560, 260, 420, 420, 1)
X0, Y0 = min(m[0] for m in mons), min(m[1] for m in mons); X1, Y1 = max(m[2] for m in mons), max(m[3] for m in mons); FW = 256 * (X1 - X0) // 1024 if not two else 420; FH = FW * (Y1 - Y0) // (X1 - X0)
dock = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1")); time.sleep(6)
u.SetCursorPos(900, 700); u.mouse_event(0, 1, 1, 0, 0)
u.SetForegroundWindow(H(wins[2])); time.sleep(4)
def lamp(): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def film(name):
    fr = []; t0 = time.time()
    while time.time() - t0 < 1.1: fr.append((time.time() - t0, ImageGrab.grab(all_screens=True).resize((FW, FH))))
    pick = fr[:24]; sheet = Image.new("RGB", (FW * 6, FH * 4))
    for i, (t, f) in enumerate(pick): sheet.paste(f, (i % 6 * FW, i // 6 * FH))
    b = io.BytesIO(); sheet.save(b, "JPEG", quality=60)
    print(f"FILM {name} " + " ".join(f"{t*1000:.0f}" for t, _ in pick)); d = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(d), 4000): print(f"B64 {name} {d[i:i+4000]}")
    sys.stdout.flush()
QUICK = .1
for name in ("away", "back", "burst2", "burst3", "back3"):
    if name == "straddle": u.MoveWindow(H(wins[2]), 700, 60, 616, 479, 1); time.sleep(4)
    if name == "away3": u.MoveWindow(H(wins[2]), 320, 90, 616, 479, 1); time.sleep(4)
    if name == "lback": time.sleep(13)
    if name == "awaymax": [u.ShowWindow(H(w), 3) for w in wins[1:]]; u.SetForegroundWindow(H(wins[2])); time.sleep(4)
    if name == "away2": u.ShowWindow(H(wins[2]), 9); time.sleep(4)
    th = threading.Thread(target=film, args=(name,)); th.start(); time.sleep(.05)
    key(0x5B, 0); time.sleep(.08); [(key(0x44, 0), key(0x44, 1), time.sleep(.13)) for _ in range(int(name[5:] or 1) if name[:5] == 'burst' else 1)]; key(0x5B, 1); th.join(); time.sleep(QUICK if two else 2.5 if "2" not in name else 6); print(name, [u.IsIconic(H(h)) for h in wins]); print('\n'.join('     ' + l for l in lamp().splitlines()[-34:] if 'shadow' not in l), flush=True)

import random
random.seed(8); state = 0; bad = 0
print("######## bursts", flush=True)
for i in range(12):
    n = random.randint(1, 9); g = random.choice([.03, .07, .13, .2, .3]); before = len(lamp()); seen = set(); hid = 0
    for _ in range(n):
        key(0x5B, 0); key(0x44, 0); key(0x44, 1); key(0x5B, 1); t = time.time()
        while time.time() - t < g: seen.add(anim()); time.sleep(.01)
    t = time.time(); want = (state + n) % 2; done = None
    while time.time() - t < 2.2:
        seen.add(anim()); now = [u.IsIconic(H(h)) for h in wins]
        if now == [want] * 3 and done is None: done = time.time() - t
        if now != [want] * 3: done = None
        time.sleep(.01)
    ok = done is not None; bad += not ok
    state = want if ok else int(all(u.IsIconic(H(h)) for h in wins))
    print(f"-- burst {i}: {n} presses every {g} s, wanted {want}, {'ok, settled after %.2f s' % done if ok else 'WRONG ' + str(now)}, windows animation {sorted(seen)}, effect left {bool(find(GetWindowTextW='Not Another Dock restore cover'))}, dock alive {dock.poll() is None}")
    if not ok: print("\n".join("     " + l for l in lamp()[before:].splitlines() if "shadow" not in l), flush=True)
print("BURSTS WRONG", bad, flush=True)
if state: key(0x5B, 0); key(0x44, 0); key(0x44, 1); key(0x5B, 1); time.sleep(2)
for round in range(3):
    u.SetForegroundWindow(H(wins[2])); time.sleep(4); before = len(lamp())
    r = W.RECT(); u.GetWindowRect(H(wins[0]), C.byref(r)); u.MoveWindow(H(wins[0]), 700, 380, 420, 300, 1); time.sleep(3)
    u.GetWindowRect(H(wins[0]), C.byref(r)); u.SetCursorPos(r.right - 120, r.top + 16); time.sleep(.3)
    th = threading.Thread(target=film, args=(f"click{round}",)); th.start(); time.sleep(.1)
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(.03); u.mouse_event(4, 0, 0, 0, 0); th.join()
    print(f"-- background click {round}: minimized {u.IsIconic(H(wins[0]))}"); print("\n".join("     " + l for l in lamp()[before:].splitlines() if "shadow" not in l), flush=True)
    u.ShowWindow(H(wins[0]), 9); time.sleep(1)

for round in range(3):
    u.SetForegroundWindow(H(wins[2])); time.sleep(6); before = len(lamp())
    a = (C.c_uint * 2)(8, 0); u.SystemParametersInfoW(0x49, 8, a, 0)
    th = threading.Thread(target=film, args=(f"old{round}",)); th.start(); time.sleep(.1)
    u.ShowWindowAsync(H(wins[0]), 6); th.join()
    print(f"-- old picture {round}: minimized {u.IsIconic(H(wins[0]))}"); print("\n".join("     " + l for l in lamp()[before:].splitlines() if "shadow" not in l), flush=True)
    u.ShowWindow(H(wins[0]), 9); time.sleep(1)
