# Start time and processor use at rest of two builds, taken in turns.
import ctypes as C, ctypes.wintypes as W, json, os, statistics, subprocess, sys, time
exes = {"base": os.path.abspath(sys.argv[1]), "new": os.path.abspath(sys.argv[2])}
u = C.WinDLL("user32"); k = C.WinDLL("kernel32"); H = C.c_void_p
u.FindWindowW.restype = H; u.IsWindowVisible.argtypes = [H]
folder = os.path.join(os.environ["APPDATA"], "HarborDock"); os.makedirs(folder, exist_ok=True)
conf = json.load(open(".film/config.json"))
conf.update(background_color="liquid", top_bar=True, hide_taskbar=True, show_in_recordings=True, status_area=True, resources=True, language="en")
def cpu(p):
    t = [W.FILETIME() for _ in range(4)]
    k.GetProcessTimes(W.HANDLE(int(p._handle)), *[C.byref(x) for x in t])
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e4
def one(exe, lang):
    json.dump(dict(conf, language=lang), open(folder + "/config.json", "w"))
    open(folder + "/run-without-installing.txt", "w").write(exe); open(folder + "/setup-done", "w").write("1")
    u.SetCursorPos(960, 400)
    began = time.perf_counter(); p = subprocess.Popen([exe]); dock = bar = None
    while time.perf_counter() - began < 20 and (dock is None or bar is None):
        now = (time.perf_counter() - began) * 1000
        for cls in ("HarborDockWindow", "HarborDockTopBar"):
            h = u.FindWindowW(cls, None)
            if h and u.IsWindowVisible(h):
                if cls == "HarborDockWindow" and dock is None: dock = now
                if cls == "HarborDockTopBar" and bar is None: bar = now
        time.sleep(.005)
    time.sleep(8); spent = cpu(p); time.sleep(15); settling = cpu(p)
    time.sleep(40); rest = cpu(p) - settling
    p.kill(); p.wait(); time.sleep(2)
    return dock or -1, bar or -1, spent, rest / 40000 * 100
got = {}
for i in range(7):
    for name, lang in (("base", "en"), ("new", "en"), ("new", "ar")):
        r = one(exes[name], lang); got.setdefault((name, lang), []).append(r)
        print("RUN", i, name, lang, ["%.2f" % v for v in r], flush=True)
for key, rows in got.items():
    # (The first of each warms the disk up.)
    cols = list(zip(*rows[1:]))
    print("SPEED", key, "dock shown ms %.0f, bar shown ms %.0f, processor ms in first 8 s %.0f, at rest %.3f%% of a core" % tuple(statistics.median(c) for c in cols), flush=True)
