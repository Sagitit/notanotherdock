exec(open(".film/shots.py").read())
import shutil, sys, datetime, winreg
parts = os.environ["TEMP"] + r"\parts.txt"
heic = os.path.abspath("assets/test")
import platform
def part(k):
    for line in open(parts):
        a = line.split()
        if int(a[0]) == k: return int(a[1]), int(a[2])
    raise SystemExit(f"no part {k}: " + open(parts).read())
def go(k, wait=1.5): click(*part(k), wait)
def config():
    os.makedirs(cfgd, exist_ok=True)
    json.dump(dict(background_color="liquid", theme="dark", glass_theme="dark", hide_taskbar=True, smart_hide=False, auto_hide=False, top_bar=False), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
def clear():
    # The Windows 11 runner opens its own console windows over everything.
    if "Server" in platform.release(): return
    subprocess.run(["taskkill", "/F", "/IM", "wsl.exe"], capture_output=True)
    for cls in ("ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"):
        h = u.FindWindowW(cls, None)
        if h: u.ShowWindow(C.c_void_p(h), 0)
def front():
    clear()
    h = u.FindWindowW("HarborDockSettings", None)
    u.SetWindowPos(C.c_void_p(h), C.c_void_p(-1), 0, 0, 0, 0, 3); u.SetForegroundWindow(C.c_void_p(h)); time.sleep(1)
def start(page=True):
    if os.path.exists(parts): os.remove(parts)
    p = subprocess.Popen([exe, "--settings"] if page else [exe]); time.sleep(12)
    if page:
        front()
        s = u.GetDpiForWindow(C.c_void_p(u.FindWindowW("HarborDockSettings", None))) / 96
        print("window", window(), "scale", s, "alive", p.poll() is None)
        for again in range(5):
            front(); click(int(100 * s), int(149 * s), 9)
            if os.path.exists(parts): break
    return p
def said():
    for root in (os.environ["TEMP"],):
        for f in glob.glob(root + r"\HarborDock\harbor-dock.log"):
            for line in open(f, errors="replace").read().splitlines():
                if "wallpaper" in line: print("LOG", line)
def end(p): said(); print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(3)
class KI(C.Structure): _fields_ = [("vk", C.c_ushort), ("scan", C.c_ushort), ("flags", C.c_uint), ("time", C.c_uint), ("extra", C.c_size_t)]
class IN(C.Structure):
    class U(C.Union): _fields_ = [("ki", KI), ("pad", C.c_byte * 32)]
    _anonymous_ = ("u",); _fields_ = [("type", C.c_uint), ("u", U)]
def key(vk=0, scan=0, flags=0):
    for up in (0, 2):
        i = IN(type=1); i.ki = KI(vk, scan, flags | up, 0, 0); u.SendInput(1, C.byref(i), C.sizeof(IN))
def state():
    if not os.path.exists(store + r"\state.json"): return {}
    return json.load(open(store + r"\state.json"))
def desk(name):
    clear(); h = C.c_void_p(u.FindWindowW("HarborDockSettings", None)); u.ShowWindow(h, 0); time.sleep(2); img = ImageGrab.grab(); send(name, img.resize((img.width // 3, img.height // 3))); u.ShowWindow(h, 5); time.sleep(1.5); front()
def where(k):
    for line in open(parts):
        a = line.split()
        if a[0] == k: return int(a[1]), int(a[2])
def go(k, wait=1.5):
    p = where(str(k)); assert p, (k, open(parts).read()); click(*p, wait)
def tile(name):
    front()
    for _ in range(12):
        p = where("t:" + name); l, t, r, b = window()
        if p and 120 < p[1] < b - t - 60: click(*p, 3); return
        wheel(3 if not p or p[1] >= b - t - 60 else -3)
    raise SystemExit("no tile " + name + open(parts).read())
def up():
    s = state(); own = {o["id"]: o for o in s.get("own", [])}
    return [(x["id"], own.get(x["id"], {}).get("name"), x["frame"], x["fit"]) for x in s.get("screens", {}).values()]
def put(tag):
    before = up(); front(); t0 = time.time(); go(100, 2)
    shot(tag + "-busy")
    while up() == before and time.time() - t0 < 120: time.sleep(1)
    time.sleep(4); print("STATE", tag, "took", round(time.time() - t0), "s, up", up(), os.path.basename(paper())[:60]); shot(tag + "-set")
subprocess.run(r'reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\OOBE" /v DisablePrivacyExperience /t REG_DWORD /d 1 /f', shell=True, capture_output=True)
for n in ("UserOOBEBroker.exe", "WWAHost.exe", "CloudExperienceHostBroker.exe"): subprocess.run(["taskkill", "/F", "/IM", n], capture_output=True)
r = subprocess.run(["tests.exe", "--ignored", "--nocapture", "opens_in_windows"], capture_output=True, text=True, errors="replace", env=dict(os.environ, LOCALAPPDATA=os.path.abspath("real")))
print("\n".join(l for l in r.stdout.splitlines() if l.startswith("REAL")), r.returncode, r.stderr[-600:], flush=True)
time.sleep(30)
config(); resolution(1920, 1080)
p = start(); shot("a-all"); go(302, 4); shot("b-filter")
for name in ("chroma-coil", "sonic-bloom", "lookout-night", "selvedge"):
    tile(name); shot(name + "-picked"); put(name); desk(name + "-desk")
    for o in state().get("own", []): print("STATE own", o["name"], o["size"], str(o["plan"])[:200])
go(81, 3); shot("still-picked"); put("still"); go(80, 3); shot("moving-again")
files(); end(p)
p = start(); shot("restarted"); print("STATE after restart", up()); end(p)
