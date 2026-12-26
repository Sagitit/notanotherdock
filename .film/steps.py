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
        click(int(100 * s), int(149 * s), 9)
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
def choose(name):
    pick_file(name)
    if "Server" not in platform.release() and not any(o["name"] == name for o in state().get("own", [])):
        print("STATE typing again", name); key(0x1B); time.sleep(2); front(); pick_file(name)
def pick_file(name):
    for again in range(3):
        if os.path.exists(parts): break
        front(); s = u.GetDpiForWindow(C.c_void_p(u.FindWindowW("HarborDockSettings", None))) / 96
        click(int(100 * s), int(113 * s), 1); click(int(100 * s), int(149 * s), 6)
    if not os.path.exists(parts):
        img = ImageGrab.grab(); send("lost", img.resize((img.width // 2, img.height // 2)))
        for f in glob.glob(cfgd + r"\*.log"): print("LOG", f, open(f, errors="replace").read()[-3000:])
    front(); go(200, 4)
    print("dialog", bool(u.FindWindowW(None, "Choose a wallpaper")))
    for ch in heic + "\\" + name + ".heic": key(0, ord(ch), 4)
    time.sleep(1); key(0x0D); time.sleep(8)
def state():
    if not os.path.exists(store + r"\state.json"): return {}
    return json.load(open(store + r"\state.json"))
def here():
    v = ST(); C.WinDLL("kernel32").GetLocalTime(C.byref(v)); return f"{v.h:02}:{v.mi:02}:{v.s:02}"
def now_up(tag, want=None):
    s = state(); frames = [x["frame"] for x in s["screens"].values()]
    print("STATE", tag, "clock", here(), "frame", frames, "want", want, "paper", os.path.basename(paper())[:40])
def desk(name):
    clear(); h = C.c_void_p(u.FindWindowW("HarborDockSettings", None)); u.ShowWindow(h, 0); time.sleep(2); img = ImageGrab.grab(); send(name, img.resize((img.width // 3, img.height // 3))); u.ShowWindow(h, 5); time.sleep(1.5)
def tell(topic=None):
    r = C.c_size_t()
    if topic: u.SendMessageTimeoutW(C.c_void_p(0xffff), 0x1A, 0, C.c_wchar_p(topic), 2, 2000, C.byref(r))
    else: u.SendMessageTimeoutW(C.c_void_p(0xffff), 0x1E, 0, 0, 2, 2000, C.byref(r))
class ST(C.Structure): _fields_ = [(n, C.c_ushort) for n in ("y", "mo", "dw", "d", "h", "mi", "s", "ms")]
def clock(h, m, s=0, broadcast=True):
    t = datetime.date.today(); v = ST(t.year, t.month, 0, t.day, h, m, s, 0)
    print("clock set", C.WinDLL("kernel32").SetLocalTime(C.byref(v)), h, m, s)
    if broadcast: tell()
# The new machine's own first-run questions would sit over everything.
subprocess.run(r'reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\OOBE" /v DisablePrivacyExperience /t REG_DWORD /d 1 /f', shell=True, capture_output=True)
for n in ("UserOOBEBroker.exe", "WWAHost.exe", "CloudExperienceHostBroker.exe"): print("closing", n, subprocess.run(["taskkill", "/F", "/IM", n], capture_output=True).returncode)
# The virtual machine would put its own time back over the test's.
for service in ("vmictimesync", "w32time"): print("stop", service, subprocess.run(["sc", "stop", service], capture_output=True).returncode)
# (Its console asks about WSL for a minute after it boots: let that pass.)
if "Server" not in platform.release(): time.sleep(90)
config(); print("python", sys.version)
resolution(1920, 1080)
if "Server" in platform.release():
    p = start(); choose("day"); shot("miss-1-heif"); said(); print("STATE heif-missing own", len(state().get("own", [])))
    print(subprocess.run("winget install --id 9PMMSR1CGPWG --source msstore --accept-package-agreements --accept-source-agreements --disable-interactivity", shell=True, capture_output=True, text=True, errors="replace").stdout[-200:])
    time.sleep(5); choose("day"); shot("miss-2-hevc"); print("STATE hevc-missing own", len(state().get("own", []))); end(p)
    sys.exit()
subprocess.run('tzutil /s "Jordan Standard Time"', shell=True)
clock(8, 0)
p = start(); choose("day"); shot("day-1-added")
print("STATE added", [(o["name"], o["plan"], o["size"]) for o in state()["own"]])
go(100, 15); now_up("set at 8", 1); shot("day-2-set"); desk("day-3-desk-morning")
clock(11, 59, 40); time.sleep(5); now_up("before noon", 1); time.sleep(30); now_up("after noon by the timer", 2)
clock(3, 0); time.sleep(8); now_up("clock changed to 3", 0); desk("day-4-desk-night")
go(51, 1); go(100, 12); now_up("fit", 0); desk("day-5-desk-fit")
end(p)
clock(19, 0, broadcast=False); p = start(page=False); now_up("started at 19", 3); end(p)
clock(9, 0, broadcast=False)
p = start(); choose("looks"); go(100, 15); now_up("looks, light", 0)
k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
winreg.SetValueEx(k, "AppsUseLightTheme", 0, winreg.REG_DWORD, 0); tell("ImmersiveColorSet"); time.sleep(8); now_up("looks, dark", 1); desk("looks-desk-dark")
winreg.SetValueEx(k, "AppsUseLightTheme", 0, winreg.REG_DWORD, 1); tell("ImmersiveColorSet"); time.sleep(8); now_up("looks, light again", 0)
clock(12, 30); choose("sun"); go(100, 15); now_up("sun at 12:30", 2); shot("sun-1"); clock(23, 30); time.sleep(8); now_up("sun at 23:30", 0)
files(); print("STATE list", len(json.load(open(store + r"\list.json"))["wallpapers"]) if os.path.exists(store + r"\list.json") else "none"); shot("site-new"); end(p)
