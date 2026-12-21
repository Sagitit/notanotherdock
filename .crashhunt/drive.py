# drive.py <dock.exe> <minutes> <mode: pageheap|plain> <outdir>
import ctypes as C, ctypes.wintypes as W, os, random, shutil, subprocess, sys, time, glob
u, k = C.WinDLL("user32"), C.WinDLL("kernel32")
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
for f in ("IsIconic", "IsWindowVisible", "ShowWindow", "GetWindowRect", "PostMessageW", "GetClassNameW", "GetWindowTextW", "SetForegroundWindow"):
    getattr(u, f).argtypes = None
u.GetForegroundWindow.restype = C.c_void_p
EP = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
exe, minutes, mode, out = sys.argv[1], float(sys.argv[2]), sys.argv[3], sys.argv[4]
os.makedirs(out, exist_ok=True)
logf = open(os.path.join(out, "drive.log"), "w", buffering=1)
def log(*a):
    s = time.strftime("%H:%M:%S ") + " ".join(map(str, a)); print(s, flush=True); logf.write(s + "\n")
H = C.c_void_p
def windows():
    v = []
    u.EnumWindows(EP(lambda h, _: v.append(h) or True), None); return v
def text(f, h):
    b = C.create_unicode_buffer(256); f(H(h), b, 256); return b.value
def find(cls=None, title=None, visible=True):
    return [h for h in windows() if (not cls or text(u.GetClassNameW, h) == cls) and (not title or text(u.GetWindowTextW, h) == title) and (not visible or u.IsWindowVisible(H(h)))]
def rect(h):
    r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return r.left, r.top, r.right, r.bottom
def iconic(h): return bool(u.IsIconic(H(h)))
def shot(name):
    try:
        from PIL import ImageGrab
        ImageGrab.grab().save(os.path.join(out, name))
    except Exception as e: log("shot failed", e)
def click(x, y):
    u.SetCursorPos(x, y); time.sleep(random.uniform(.03, .16)); u.SetCursorPos(x + 1, y); time.sleep(.02)
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(random.uniform(.03, .09)); u.mouse_event(4, 0, 0, 0, 0)
def key(*ks):
    for k in ks: u.keybd_event(k, 0, 0, 0)
    for k in reversed(ks): u.keybd_event(k, 0, 2, 0)
def monkey():
    what = random.randrange(5); y = random.choice(list(spots.values()))
    if what == 0:    # a preview
        u.SetCursorPos(41, y); time.sleep(random.uniform(.6, 1.4)); u.SetCursorPos(150, y); time.sleep(.3)
    elif what == 1:  # its menu
        u.SetCursorPos(41, y); time.sleep(.2); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(.5); key(0x1B); time.sleep(.2)
    elif what == 2:  # search
        key(0x5B); time.sleep(.6); [key(ord(c)) for c in random.choice(["NOTE", "SET", "12"])]; time.sleep(.8); key(0x1B); key(0x1B); time.sleep(.3)
    elif what == 3:  # Win+D twice
        key(0x5B, 0x44); time.sleep(random.uniform(.3, 1.5)); key(0x5B, 0x44); time.sleep(.5)
    else:            # up and down the dock
        for q in range(r[1] + 10, min(r[3], 760), 24): u.SetCursorPos(41, q); time.sleep(.012)
    counts[what] = counts.get(what, 0) + 1
counts = {}
def away(): u.SetCursorPos(960, 700)
def wait(p, s):
    t = time.time()
    while time.time() - t < s:
        if p(): return True
        time.sleep(.01)
    return False

py = os.path.dirname(sys.executable); here = os.path.dirname(os.path.abspath(__file__))
specs = [("A", "plain", 560, 380, 300, 60), ("B", "paint", 520, 380, 340, 120), ("C", "plain", 600, 440, 320, 90)]
wins = {}
for n, m, w, h, x, y in specs:
    p = os.path.join(py, f"stress{n}.exe"); shutil.copy(sys.executable, p)
    subprocess.Popen([p, os.path.join(here, "win.py"), f"Stress {n}", m, *map(str, (w, h, x, y))], creationflags=0x08000000)
    if not wait(lambda: find(title=f"Stress {n}"), 30): log("no window", n); sys.exit(9)
    wins[n] = find(title=f"Stress {n}")[0]
log("windows", {n: rect(h) for n, h in wins.items()}, "screen", u.GetSystemMetrics(0), u.GetSystemMetrics(1), "taskbar", bool(find("Shell_TrayWnd", visible=False)))

cdb = next(iter(glob.glob(r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe")), None)
log("cdb", cdb)
end = time.time() + minutes * 60; session = cycles = restored = missed = 0; crashed = False
base = os.path.basename(exe)
while time.time() < end and not crashed:
    tmp = os.path.join(out, f"s{session:02}"); os.makedirs(tmp, exist_ok=True)
    env = dict(os.environ, TEMP=tmp, TMP=tmp, HARBOR_LAMP_LOG="1")
    for h in wins.values(): u.ShowWindow(H(h), 7)   # all without a cached picture
    time.sleep(.5)
    if mode == "pageheap" and cdb:
        dump = os.path.join(out, "crash.dmp").replace("\\", "/"); act = f'.lastevent; .exr -1; r; kv 60; ~*k 40; lm; .dump /ma /o {dump}; q'
        cmds = os.path.join(tmp, "cdb.txt")
        open(cmds, "w").write("\n".join([f'sxe -c "{act}" -c2 "{act}" {c}' for c in ("av", "c0000374", "c0000409", "c0000421")] + ["!gflag", "sxd eh", "g"]) + "\n")
        proc = subprocess.Popen([cdb, "-logo", os.path.join(tmp, "cdb.log"), "-cf", cmds, exe], env=env, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, creationflags=0x08000000)
    else:
        proc = subprocess.Popen([exe], env=env)
    if not wait(lambda: find("HarborDockWindow"), 60):
        log("dock did not appear, exit", proc.poll()); shot("nodock.png")
        for f in glob.glob(tmp + "/**/*.log", recursive=True): log(f, open(f, errors="replace").read()[-3000:])
        crashed = proc.poll() is not None; break
    time.sleep(4); dock = find("HarborDockWindow")[0]; r = rect(dock)
    if session == 0: log("dock", r, "all", [rect(h) for h in find("HarborDockWindow")]); shot("start.png")
    spots = {}
    def gone(): return proc.poll() is not None
    def sweep(n):
        h = wins[n]; u.ShowWindow(H(h), 7) if not iconic(h) else None; time.sleep(.5)
        for y in range(max(r[1], 0) + 10, min(r[3], u.GetSystemMetrics(1)) - 5, 18):
            if any(abs(y - s) < 30 for s in spots.values()): continue
            click(41, y)
            if wait(lambda: not iconic(h), .7) or gone():
                spots[n] = y; time.sleep(.6); return True
        return False
    for n in wins:
        if not sweep(n): log("no icon found for", n)
        if gone(): break
    away()
    if session == 0: log("spots", spots); shot("swept.png")
    if not spots and not gone(): log("nothing to click"); sys.exit(8)
    for _ in range(random.randint(8, 25)):
        if gone() or time.time() > end: break
        n = random.choice(list(spots)); h = wins[n]; cycles += 1
        if iconic(h): u.ShowWindow(H(h), 9); time.sleep(random.uniform(.15, .6))
        how = random.randrange(4)
        if how == 0: u.ShowWindow(H(h), 6)
        elif how == 1: u.PostMessageW(H(h), 0x112, 0xF020, 0)
        elif how == 2:   # its own minimize button
            u.SetForegroundWindow(H(h)); L, T, R, B = rect(h); click(R - 115, T + 14)
        else: u.SetForegroundWindow(H(h)); time.sleep(.1); click(41, spots[n])
        if not wait(lambda: iconic(h), 1.5): u.ShowWindow(H(h), 6)
        away(); time.sleep(random.uniform(.15, 2))
        click(41, spots[n]); odd = random.random()
        if odd < .2: time.sleep(random.uniform(.1, .4)); click(41, spots[n])
        elif odd < .4:
            o = [m for m in spots if m != n and iconic(wins[m])]
            if o: click(41, spots[o[0]])
        if wait(lambda: not iconic(h), 2): restored += 1
        elif odd >= .4: missed += 1
        away(); time.sleep(random.uniform(.1, 1))
        if os.environ.get("HARD") and random.random() < .6: monkey(); away()
    lamp = "".join(open(f, errors="replace").read() for f in glob.glob(tmp + "/**/harbor-lamp.log", recursive=True))
    log(f"session {session}: cycles {cycles} restored {restored} missed {missed}; new-capture restores {lamp.count('animated new window capture')}, ready restores {lamp.count('restore: effect ready')}, unavailable {lamp.count('fresh capture unavailable')}")
    if gone():
        crashed = True; log("!!! dock gone, code", hex((proc.returncode or 0) & 0xffffffff)); break
    subprocess.run(["taskkill", "/f", "/im", base], capture_output=True)
    try: proc.wait(10)
    except Exception: proc.kill()
    time.sleep(1); session += 1
log("monkey", counts, "handled by the dock:", session, "restarts")
for f in glob.glob(os.path.join(out, "s00", "cdb.log")): log("cdb said", [l for l in open(f, errors="replace").read().splitlines() if "gflag" in l.lower() or "heap" in l.lower() or "Nt" in l][:6])
for f in glob.glob(os.path.join(out, "s00", "**", "harbor-dock.log"), recursive=True): log("dock log", open(f, errors="replace").read()[-1500:])
log("RESULT", "CRASHED" if crashed else "no crash", "cycles", cycles, "restored", restored, "missed", missed)
if crashed:
    for f in sorted(glob.glob(os.path.join(out, f"s{session:02}", "*.log")), key=os.path.getsize): print("=====", f); print(open(f, errors="replace").read()[-16000:])
for n in wins: subprocess.run(["taskkill", "/f", "/im", f"stress{n}.exe"], capture_output=True)
sys.exit(3 if crashed else 0)
