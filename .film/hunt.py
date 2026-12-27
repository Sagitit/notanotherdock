# TEMPORARY: drives the dock like a user on a runner, looking for faults. Removed before this is done.
import base64, ctypes as C, ctypes.wintypes as W, glob, io, json, math, os, random, subprocess, sys, time, traceback
from PIL import Image, ImageDraw, ImageGrab
import uiautomation as auto
PART_EARLY = sys.argv[1]
auto.uiautomation.SetGlobalSearchTimeout(1)
u = C.WinDLL("user32"); k = C.WinDLL("kernel32"); H = C.c_void_p
u.SetProcessDpiAwarenessContext(H(-4))
k.OpenProcess.restype = H; u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
u.SendMessageTimeoutW.argtypes = [H, C.c_uint, C.c_size_t, C.c_size_t, C.c_uint, C.c_uint, C.c_void_p]
u.PostMessageW.argtypes = [H, C.c_uint, C.c_size_t, C.c_size_t]
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000
print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
im = Image.new("RGB", (1920, 1080)); d = ImageDraw.Draw(im)
for y in range(1080):
    f = y / 1080; d.line([(0, y), (1920, y)], fill=(int(40 + 180 * f), int(110 + 20 * f), int(190 - 130 * f)))
for i, col in enumerate([(235, 150, 60), (205, 95, 50), (60, 120, 160), (240, 190, 110)]):
    pts = [(x, int(820 + 60 * i + 45 * math.sin(x / 210 + i * 1.7))) for x in range(0, 1928, 8)]
    d.polygon(pts + [(1920, 1080), (0, 1080)], fill=col)
im.save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def cls(h):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200); return b.value
def hide(h, _):
    if "CASCADIA" in cls(h) or "Console" in cls(h) or cls(h) == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
if PART_EARLY.startswith("s125"):
    u.GetDpiForSystem.restype = C.c_uint
    print("scale set", u.SystemParametersInfoW(0x9F, 1, None, 1)); time.sleep(5)
    u.GetDC.restype = H; g = C.WinDLL("gdi32"); g.GetDeviceCaps.argtypes = [H, C.c_int]
    shc = C.WinDLL("shcore"); dx = C.c_uint(); dy = C.c_uint(); u.MonitorFromPoint.restype = H; u.MonitorFromPoint.argtypes = [W.POINT, W.DWORD]
    shc.GetDpiForMonitor.argtypes = [H, C.c_int, C.c_void_p, C.c_void_p]; shc.GetDpiForMonitor(u.MonitorFromPoint(W.POINT(0, 0), 1), 0, C.byref(dx), C.byref(dy)); print("DPI", dx.value)
EXE = r"D:\run\dockhunt.exe"; OLD = r"D:\run\old\dockhunt.exe"
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, smart_hide=False, window_previews=True, status_area=True, show_running_apps=True, auto_update=False,
    weather=True, weather_city="London", resources=True, resources_gpu=True, resources_network=True, now_playing=True, stocks=True, battery_hub=True,
    steam_downloads=True, codex_usage=True, claude_usage=True, clock_seconds=False, show_in_recordings=True,
    pinned=[dict(name=n, path=p) for n, p in [("Explorer", r"C:\Windows\explorer.exe"), ("Notepad", r"C:\Windows\System32\notepad.exe"), ("Registry", r"C:\Windows\regedit.exe")]]
        + [dict(name="Tools", path="dock:folder:1", folder=[dict(name="Charmap", path=r"C:\Windows\System32\charmap.exe"), dict(name="Tasks", path=r"C:\Windows\System32\Taskmgr.exe")])])
FOUND = []; SHOTS = []; PART = sys.argv[1]; OUT = r"D:\out\%s" % PART; os.makedirs(OUT, exist_ok=True)
def say(*a): print(*a, flush=True)
def fault(msg):
    if msg not in FOUND: FOUND.append(msg); say("FAULT", msg)

# ---- pictures: collected as sheets of six ----
def send(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=80); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("ZPIC", name, t[i:i + 4000], flush=True)
NSHEET = [0]
def flush():
    if not SHOTS: return
    s = Image.new("RGB", (1920, 1620), (0, 0, 0)); dr = ImageDraw.Draw(s)
    for i, (label, img) in enumerate(SHOTS):
        x, y = (i % 2) * 960, (i // 2) * 540; s.paste(img, (x, y)); dr.rectangle([x, y, x + 8 * len(label) + 8, y + 14], fill=(0, 0, 0)); dr.text((x + 3, y + 2), label.encode("ascii", "replace").decode(), fill=(255, 255, 0))
    NSHEET[0] += 1; send("%s-%02d" % (PART, NSHEET[0]), s); SHOTS.clear()
def pic(label):
    SHOTS.append((label, ImageGrab.grab().resize((960, 540), Image.LANCZOS)))
    if len(SHOTS) == 6: flush()
def crop(label, box):
    g = ImageGrab.grab(box); g.thumbnail((960, 540)); c = Image.new("RGB", (960, 540), (40, 40, 40)); c.paste(g, (0, 0)); SHOTS.append((label, c))
    if len(SHOTS) == 6: flush()

# ---- input ----
def move(x, y, wait=.15): u.SetCursorPos(int(x), int(y)); time.sleep(wait)
def click(x, y, right=False, wait=1.0):
    move(x, y); a, b = (8, 16) if right else (2, 4)
    u.mouse_event(a, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(b, 0, 0, 0, 0); time.sleep(wait)
def drag(x0, y0, x1, y1, steps=14, back=False, wait=1.0):
    move(x0, y0, .3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.15)
    for i in range(1, steps + 1): move(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps, .03)
    if back:
        for i in range(steps - 1, -1, -1): move(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps, .02)
    time.sleep(.3); u.mouse_event(4, 0, 0, 0, 0); time.sleep(wait)
def wheel(n): u.mouse_event(0x800, 0, 0, C.c_uint(120 * n).value, 0); time.sleep(.25)
KEYS = dict(win=0x5B, shift=0x10, ctrl=0x11, alt=0x12, tab=9, enter=13, space=32, esc=27, left=37, up=38, right=39, down=40, home=36, end=35, f6=0x75, f10=0x79, t=0x54, m=0x4D, d=0x44, apps=0x5D, back=8, delete=46)
EXT = {"left", "up", "right", "down", "home", "end", "win", "apps", "delete"}
def key(*n, wait=.4):
    for x in n: u.keybd_event(KEYS[x], u.MapVirtualKeyW(KEYS[x], 0), 1 if x in EXT else 0, 0); time.sleep(.03)
    for x in reversed(n): u.keybd_event(KEYS[x], u.MapVirtualKeyW(KEYS[x], 0), (1 if x in EXT else 0) | 2, 0); time.sleep(.03)
    time.sleep(wait)
def typ(text):
    for ch in text:
        u.keybd_event(0, ord(ch), 4, 0); u.keybd_event(0, ord(ch), 6, 0); time.sleep(.05)
    time.sleep(.5)

# ---- the dock's process and windows ----
PROC = [None]
def wins(all_=False):
    out = []
    pid = PROC[0].pid if PROC[0] else -1
    def f(h, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(H(h), C.byref(p))
        if p.value == pid and (all_ or u.IsWindowVisible(H(h))):
            r = W.RECT(); u.GetWindowRect(H(h), C.byref(r))
            if all_ or (r.right - r.left > 2 and r.bottom - r.top > 2): out.append((h, cls(h), (r.left, r.top, r.right, r.bottom)))
        return True
    u.EnumWindows(EP(f), None); return out
def find(name, all_=False): return [w for w in wins(all_) if w[1] == name]
def counts():
    h = k.OpenProcess(0x1000 | 0x0400, False, PROC[0].pid)
    if not h: return None
    n = W.DWORD(); k.GetProcessHandleCount(H(h), C.byref(n))
    class PMC(C.Structure): _fields_ = [("cb", W.DWORD), ("pf", W.DWORD)] + [(x, C.c_size_t) for x in "a b c d e f g h private".split()]
    m = PMC(); m.cb = C.sizeof(m); C.WinDLL("psapi").GetProcessMemoryInfo(H(h), C.byref(m), m.cb)
    r = dict(handles=n.value, gdi=u.GetGuiResources(H(h), 0), user=u.GetGuiResources(H(h), 1), mb=round(m.private / 1048576))
    k.CloseHandle(H(h)); return r
def health(where):
    p = PROC[0]
    if p.poll() is not None:
        fault("DIED (%s) exit=%s after: %s | stderr: %s" % (PART, hex(p.returncode & 0xffffffff), where, stderr_tail())); return False
    for h, c, r in wins():
        res = C.c_size_t()
        if not u.SendMessageTimeoutW(H(h), 0, 0, 0, 2, 8000, C.byref(res)) and u.IsWindow(H(h)):
            fault("HUNG %s after: %s" % (c, where))
    return True
def stderr_tail():
    try: return open(OUT + r"\stderr.txt", errors="replace").read()[-1500:]
    except OSError: return ""
def start(cfg=None, exe=EXE, args=(), wait=9, keep=False):
    for f in ("quick-layout.txt", "quick-tiles.txt"):
        if not keep:
            try: os.remove(cfgd + "\\" + f)
            except OSError: pass
    if cfg is not None: json.dump(cfg, open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(EXE + "\n" + OLD); open(cfgd + r"\setup-done", "w").write("1")
    move(960, 300)
    PROC[0] = subprocess.Popen([exe, *args], stderr=open(OUT + r"\stderr.txt", "a"), env=dict(os.environ, HARBOR_LIQUID_TEST="1", HARBOR_POWER_TEST="1", RUST_BACKTRACE="1")); time.sleep(wait)
    health("start")
def stop(where="stop", gentle=True):
    p = PROC[0]
    if p is None: return
    health(where)
    if p.poll() is None:
        c = counts(); say("counts at end", where, c)
        if gentle:
            subprocess.run(["taskkill", "/PID", str(p.pid)], capture_output=True)
            try: p.wait(8)
            except subprocess.TimeoutExpired: say("did not close by itself", where)
        if p.poll() is None: subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
        elif p.returncode not in (0, 1): fault("EXIT %s on quit after: %s | %s" % (hex(p.returncode & 0xffffffff), where, stderr_tail()))
    PROC[0] = None
def cfg_now():
    try: return json.load(open(cfgd + r"\config.json", encoding="utf-8-sig"))
    except Exception as e: fault("config.json unreadable: %s" % e); return {}

# ---- what a window offers (the same list Narrator reads) ----
def elements(hwnd, depth=4):
    out = []
    def walk(c, d):
        for ch in c.GetChildren():
            r = ch.BoundingRectangle
            out.append((ch.ControlTypeName.replace("Control", ""), ch.Name, (r.left, r.top, r.right, r.bottom)))
            if d > 1 and len(out) < 300: walk(ch, d - 1)
    try: walk(auto.ControlFromHandle(hwnd), depth)
    except Exception as e: say("uia error", e)
    return out
def inspect(hwnd, c, wr, where, lang="en"):
    els = elements(hwnd)
    say("TREE %s %s %s: %s" % (where, c, wr, "; ".join("%s '%s' %s" % (t, n, r) for t, n, r in els[:60])))
    named = [e for e in els if e[0] not in ("Pane", "Group", "Window")]
    for t, n, r in named:
        w, h = r[2] - r[0], r[3] - r[1]
        if t in ("Button", "CheckBox", "Slider", "ListItem", "MenuItem", "TabItem") and not n.strip(): fault("unnamed %s in %s (%s) %s" % (t, c, where, r))
        if w > 0 and h > 0 and (r[0] < -2 or r[1] < -2 or r[2] > 1922 or r[3] > 1082): fault("%s '%s' in %s reaches off screen %s (%s)" % (t, n, c, r, where))
    for i, a in enumerate(named):
        for b in named[i + 1:]:
            x = min(a[2][2], b[2][2]) - max(a[2][0], b[2][0]); y = min(a[2][3], b[2][3]) - max(a[2][1], b[2][1])
            if x > 3 and y > 3 and a[0] == b[0] == "Button":
                small = min((e[2][2] - e[2][0]) * (e[2][3] - e[2][1]) for e in (a, b))
                if small and x * y / small > .25 and (a[2] != b[2]): fault("buttons overlap in %s (%s): '%s' %s and '%s' %s" % (c, where, a[1], a[2], b[1], b[2]))
    return named
DANGER = ("wi-fi", "wifi", "network", "ethernet", "bluetooth", "airplane", "power", "shut", "restart", "sleep", "sign out", "lock", "quit", "uninstall", "update", "end task", "exit", "off", "hibernate", "vpn", "hotspot", "mobile", "remove", "reset", "delete", "empty", "get batteryhub", "windows settings", "open", "report", "check")
def safe(name): return not any(w in name.lower() for w in DANGER)
def close_popups(where):
    for _ in range(3):
        extra = [w for w in wins() if w[1] in ("HarborDockMenu", "HarborDockQuickSettings", "HarborDockCalendar", "HarborDockSearch", "HarborDockTrayOverflow", "HarborDockPreview")]
        if not extra: return
        key("esc", wait=.6); move(960, 400)
    click(960, 420, wait=1.0)
    left = [w[1] for w in wins() if w[1] in ("HarborDockMenu", "HarborDockQuickSettings", "HarborDockCalendar", "HarborDockSearch", "HarborDockTrayOverflow")]
    if left: fault("stays open after Esc and a click away: %s (%s)" % (left, where))
def surfaces():
    return [w for w in wins() if w[1] in ("HarborDockWindow", "HarborDockTopBar", "HarborDockDesktopWidget")]
def crawl(tag, limit=40, sub=True, lang="en"):
    done = 0
    before_cfg = None
    for h, c, wr in surfaces():
        named = inspect(h, c, wr, tag, lang)
        seen_kinds = set()
        for t, n, r in named:
            if done >= limit or r[2] <= r[0]: break
            x, y = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
            move(x, y, .5)
            for right in (False, True):
                if not right and not safe(n): continue
                if not right and ("File Explorer" == n or n in ("Notepad", "Registry", "Explorer")): continue
                click(x, y, right=right, wait=1.3)
                if not health("%s %s-click '%s'" % (tag, "right" if right else "left", n)): return
                opened = [w for w in wins() if w[1] not in ("HarborDockWindow", "HarborDockTopBar", "HarborDockDesktopWidget", "HarborDockFocusRing", "HarborDockReservedStrip", "HarborDockController", "HarborDockLamp", "HarborDockDragGhost")]
                if opened:
                    pic("%s %s %s" % (tag, "R" if right else "L", n[:40]))
                    for oh, oc, orc in opened:
                        if oc in ("HarborDockMenu", "HarborDockQuickSettings", "HarborDockCalendar", "HarborDockSearch", "HarborDockTrayOverflow"):
                            inner = inspect(oh, oc, orc, "%s '%s'" % (tag, n), lang)
                            if sub and not right and oc not in seen_kinds:
                                seen_kinds.add(oc)
                                for t2, n2, r2 in inner[:14]:
                                    if safe(n2) and t2 in ("Button", "TabItem", "ListItem") and r2[2] > r2[0]:
                                        click((r2[0] + r2[2]) // 2, (r2[1] + r2[3]) // 2, wait=.9)
                                        if not health("%s in '%s' clicked '%s'" % (tag, n, n2)): return
                                        if not u.IsWindow(H(oh)) or not u.IsWindowVisible(H(oh)): break
                                pic("%s after clicks in %s" % (tag, n[:30]))
                close_popups("%s '%s'" % (tag, n))
                for sh, sc, sr in find("HarborDockSettings"): u.PostMessageW(H(sh), 0x10, 0, 0); time.sleep(.8)
                done += .5
def keyboard(tag):
    move(960, 300); click(960, 300, wait=.3); key("win", "t", wait=1.2); pic(tag + " keyboard ring")
    for i in range(14):
        key("tab", wait=.25)
    pic(tag + " after 14 tabs")
    key("enter", wait=1.5); pic(tag + " enter"); health(tag + " keyboard enter")
    for n in ("tab", "tab", "down", "right"): key(n, wait=.3)
    key("esc", wait=.8); key("f6", wait=.8); pic(tag + " F6"); key("apps", wait=1.2); pic(tag + " menu key"); key("esc"); key("esc"); key("esc")
    health(tag + " keyboard")
def search(tag):
    for h, c, wr in find("HarborDockWindow"):
        for t, n, r in elements(h):
            pass
    u.keybd_event(0x12, 0, 0, 0); u.keybd_event(32, 0, 0, 0); u.keybd_event(32, 0, 2, 0); u.keybd_event(0x12, 0, 2, 0); time.sleep(1.8)
    if not find("HarborDockSearch") and not [w for w in wins() if w[1] == "HarborDockWindow"]: fault("search did not open (%s)" % tag)
    for text in ("note", "12*4+1", "10 km in miles", "zzzzqqq"):
        typ(text); pic("%s search %s" % (tag, text))
        for _ in text: key("back", wait=.02)
    typ("s"); key("down"); key("down"); key("up"); health(tag + " search typing"); key("esc", wait=1); key("esc", wait=.6); close_popups(tag + " search")
def windows_genie(tag):
    ps = [subprocess.Popen([r"C:\Windows\System32\notepad.exe"]), subprocess.Popen([r"C:\Windows\System32\charmap.exe"])]; time.sleep(4)
    pic(tag + " two apps open")
    for i in range(6):
        h = u.GetForegroundWindow()
        if h and not cls(h).startswith("HarborDock") and cls(h) not in ("Progman", "WorkerW"):
            u.ShowWindow(H(h), 6); time.sleep(random.choice((.05, .2, 1.0)))
            if i % 2: u.ShowWindow(H(h), 9); time.sleep(.3)
        key("win", "d", wait=random.choice((.1, .8)))
    pic(tag + " after genie")
    for h, c, wr in find("HarborDockWindow"):
        for t, n, r in elements(h):
            if "Notepad" in n or "Character" in n:
                move((r[0] + r[2]) // 2, (r[1] + r[3]) // 2, 1.5); pic(tag + " preview " + n[:30]); break
    health(tag + " genie")
    for p in ps: p.kill()
    time.sleep(1); close_popups(tag + " genie")

# ---- the parts ----
LOOKS = {
  "liquid":  dict(background_color="liquid", liquid_widgets="color", top_bar=True, glass_theme="dark"),
  "glass":   dict(background_color="liquid", liquid_widgets="glass", top_bar=True, glass_theme="light"),
  "liquidnobar": dict(background_color="liquid", liquid_widgets="glass", top_bar=False, glass_theme="dark"),
  "flyouts": dict(background_color="system", widget_style="flyouts", top_bar=False, glass_theme="light"),
  "board":   dict(background_color="acrylic", widget_style="board", top_bar=True, glass_theme="dark"),
  "tiles":   dict(background_color="mica", widget_style="tiles", top_bar=False, glass_theme="dark"),
}
DESK = ["clock-medium@60,80", "weather-large@440,80", "batteries-small@840,80", "usage-medium@1040,80", "music-medium@1440,80", "stocks-large@60,460", "codex-small@440,460", "claude-medium@620,460", "downloads-small@1000,460", "calendar-medium@1200,460"]
def session(tag, look, extra, lang="en", full=True, limit=40):
    say("=====", tag, look, lang, extra)
    cfg = dict(base, **LOOKS[look]); cfg.update(language=lang, search_shortcut="alt_space"); cfg.update(extra)
    try:
        start(cfg); pic(tag + " start")
        crawl(tag, limit=limit, lang=lang)
        if full and PROC[0].poll() is None:
            search(tag); keyboard(tag)
        if PROC[0].poll() is None: pic(tag + " end")
        stop(tag)
    except Exception:
        traceback.print_exc(); stop(tag)
    dumps(tag); flush()
def dumps(tag):
    for f in glob.glob(r"D:\dumps\*.dmp"):
        cdb = r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe"
        r = subprocess.run([cdb, "-z", f, "-y", r"D:\run", "-lines", "-c", ".lastevent; .ecxr; kP 40; q"], capture_output=True, text=True, errors="replace", timeout=300)
        out = r.stdout[r.stdout.find("Last event"):][:6000]; fault("DUMP (%s) %s" % (tag, out)); os.remove(f)

if PART == "liquid":
    session("liq", "liquid", {})
    session("liq-32-left", "liquid", dict(icon_size=32.0, dock_edge="left"), full=False)
    session("liq-96-desk", "liquid", dict(icon_size=96.0, desktop_widgets=DESK, show_running_apps=False), full=False)
    session("glass", "glass", dict(desktop_widgets=DESK[:5]))
    session("glass-right", "glass", dict(icon_size=16.0, padding=0.0, dock_edge="right"), full=False)
    session("glass-nobar", "liquidnobar", dict(icon_size=64.0))
elif PART == "windows":
    session("fly", "flyouts", {})
    session("fly-left", "flyouts", dict(icon_size=32.0, padding=0.0, dock_edge="left"), full=False)
    session("board", "board", dict(desktop_widgets=DESK))
    session("board-right-96", "board", dict(icon_size=96.0, dock_edge="right", top_bar=False), full=False)
    session("tiles", "tiles", dict(desktop_widgets=DESK[:4]))
    session("tiles-16", "tiles", dict(icon_size=16.0, padding=0.0), full=False)
elif PART == "langs":
    session("ar-liq", "liquid", dict(desktop_widgets=DESK[:6]), lang="ar")
    session("ar-board-left", "board", dict(top_bar=False, dock_edge="left"), lang="ar", full=False)
    session("de-liq", "glass", dict(desktop_widgets=DESK[4:]), lang="de", full=False)
    session("ru-fly", "flyouts", dict(desktop_widgets=DESK[:5]), lang="ru", full=False)
    session("ja-tiles", "tiles", {}, lang="ja", full=False)
    session("hi-board", "board", {}, lang="hi", full=False)
elif PART.startswith("settings") or PART == "s125-set":
    lang = {"settings-en": "en", "settings-ar": "ar", "settings-de": "de", "s125-set": "en"}[PART]
    look = {"en": "liquid", "ar": "liquid", "de": "board"}[lang]
    cfg = dict(base, **LOOKS[look]); cfg.update(language=lang)
    start(cfg, args=("--settings",), wait=10)
    def S():
        w = find("HarborDockSettings")
        return w[0] if w else None
    def reopen():
        if PROC[0].poll() is not None: start(None, args=("--settings",), wait=10)
        if not S():
            subprocess.Popen([EXE, "--settings"]); time.sleep(4)
        return S()
    if not reopen(): fault("settings did not open")
    else:
        h, c, wr = S()
        nav = [(t, n, r) for t, n, r in elements(h) if r[2] - r[0] > 60 and (r[0] + r[2]) / 2 < wr[0] + 240 if lang != "ar"] or []
        if lang == "ar": nav = [(t, n, r) for t, n, r in elements(h) if r[2] - r[0] > 60 and (r[0] + r[2]) / 2 > wr[2] - 240]
        say("NAV", [n for t, n, r in nav])
        for index, (t, name, r) in enumerate([e for e in nav if e[0] in ("ListItem", "TabItem", "Button")][:12]):
            if not reopen(): break
            h, c, wr = S()
            click((r[0] + r[2]) // 2, (r[1] + r[3]) // 2, wait=2.0)
            if not health("settings nav " + name): break
            pic("set %s %s" % (lang, name))
            say("PAGE", name)
            tried = set()
            for screen in range(9):
                if not S(): break
                h, c, wr = S()
                named = inspect(h, c, wr, "set %s %s #%d" % (lang, name, screen), lang)
                for t2, n2, r2 in named:
                    if (t2, n2) in tried or (t2, n2, r2) in nav or r2[2] <= r2[0] or r2[3] > wr[3] or r2[1] < wr[1] + 40 or not safe(n2): continue
                    if any(x in n2.lower() for x in ("close", "minim", "maxim", "import", "export", "browse", "choose", "picture", "setup", "github", "website", "sign", "install", "restore", "tray", "taskbar", "start", "add", "folder", "link", "privacy", "licen", "guide")): continue
                    tried.add((t2, n2)); x, y = (r2[0] + r2[2]) // 2, (r2[1] + r2[3]) // 2
                    if t2 == "CheckBox": click(x, y, wait=.5); click(x, y, wait=.5)
                    elif t2 == "Slider":
                        drag(x, y, r2[0] - 30, y, 6, wait=.4); drag(r2[0] + 2, y, r2[2] + 40, y, 6, wait=.4); click(x, y, wait=.3)
                    elif t2 == "ComboBox": click(x, y, wait=.8); pic("set %s menu %s" % (lang, n2[:30])); key("down"); key("enter", wait=.8); key("esc", wait=.4)
                    else: continue
                    if not health("settings %s %s used '%s'" % (name, t2, n2)): break
                    if not S(): fault("settings closed after using %s '%s' on %s (%s)" % (t2, n2, name, lang)); break
                if PROC[0].poll() is not None or not S(): break
                move((wr[0] + wr[2]) // 2, (wr[1] + wr[3]) // 2)
                before = ImageGrab.grab((wr[0], wr[1] + 60, wr[2], wr[3])).tobytes()
                for _ in range(4): wheel(-1)
                time.sleep(.8)
                if ImageGrab.grab((wr[0], wr[1] + 60, wr[2], wr[3])).tobytes() == before: break
                pic("set %s %s scrolled %d" % (lang, name, screen + 1))
            say("config after", name, len(json.dumps(cfg_now())))
        # A narrow and a short window.
        if reopen():
            h = S()[0]; u.MoveWindow(H(h), 100, 100, 640, 480, True); time.sleep(2); pic("set %s small window" % lang); inspect(h, "HarborDockSettings", S()[2], "small window", lang)
            u.ShowWindow(H(h), 3); time.sleep(2); pic("set %s maximised" % lang)
    stop("settings"); dumps("settings"); flush()
elif PART.startswith("monkey"):
    random.seed(int(PART[-1]))
    rect = lambda: random.choice(wins() or [(0, "", (0, 0, 1920, 1080))])
    def rand_cfg():
        look = "liquid" if PART == "monkey1" else "board"; cfg = dict(base, **LOOKS[look])
        cfg.update(language="en", icon_size=random.choice([16., 32., 46., 64., 128., 256.]), dock_edge=random.choice(["bottom", "bottom", "left", "right"]),
            padding=random.choice([0., 9., 40.]), spacing=random.choice([0., 8., 60.]), pill_spacing=random.choice([0., 10., 40.]), corner_radius=random.choice([0., 21., 99.]), magnification=random.choice([1., 1.45, 3.]),
            auto_hide=random.random() < .15, reserve_space=random.random() < .15, show_running_apps=random.random() < .6, clock_seconds=random.random() < .4, keyboard_language=random.random() < .4,
            desktop_widgets=random.sample(DESK, random.choice([0, 0, 3, 10])), bottom_margin=random.choice([0., 8., 200.]), reduce_motion=random.random() < .2,
            now_playing=random.random() < .8, weather=random.random() < .8, resources=random.random() < .8, stocks=random.random() < .8, battery_hub=random.random() < .7,
            search_shortcut="alt_space", search_whole_dock=random.random() < .5, search_floating=random.random() < .5, anim_speed=random.choice([25., 100., 400.]))
        return cfg
    start(rand_cfg()); say("counts at start", counts()); log = []; end = time.time() + 60 * 32; n = 0; deaths = 0; first = None
    import faulthandler, threading
    beat = [time.time(), 0]
    def watch():
        while True:
            time.sleep(10)
            if time.time() - beat[0] < 120: continue
            say("FAULT STALL at step", beat[1], "last:", log[-12:]); faulthandler.dump_traceback(all_threads=True); sys.stderr.flush()
            p = PROC[0]
            if p and p.poll() is None:
                for h, c, r in wins(): say("window", c, r, "hung", bool(u.IsHungAppWindow(H(h))))
                try:
                    cdb = r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe"
                    q = subprocess.run([cdb, "-pv", "-p", str(p.pid), "-y", r"D:\run", "-lines", "-c", "~*kn 30; qd"], capture_output=True, text=True, errors="replace", timeout=200); say(q.stdout[-14000:])
                except Exception as e: say("cdb", e)
            pic("stall"); flush(); say("SUMMARY", PART, "stalled"); sys.stdout.flush(); os._exit(1)
    u.IsHungAppWindow.argtypes = [H]; threading.Thread(target=watch, daemon=True).start()
    while time.time() < end and deaths < 4:
        beat[0], beat[1] = time.time(), n
        u.EnumWindows(EP(hide), None)
        if n % 20 == 0: subprocess.run("taskkill /F /IM Taskmgr.exe", shell=True, capture_output=True)
        n += 1; h, c, r = rect(); x = random.randint(r[0], max(r[0], r[2] - 1)); y = random.randint(r[1], max(r[1], r[3] - 1))
        x = min(max(x, 0), 1919); y = min(max(y, 0), 1079)
        op = random.choices(["click", "right", "drag", "wheel", "key", "cfg", "hover", "search", "esc", "genie", "away", "apps", "shift"], [30, 9, 14, 8, 12, 4, 8, 3, 8, 2, 4, 2, 2])[0]
        names = []
        if op in ("click", "right") and c.startswith("HarborDock"):
            els = [e for e in elements(h) if e[2][2] > e[2][0]]
            if els and random.random() < .7:
                t, nm, er = random.choice(els); x, y = (er[0] + er[2]) // 2, (er[1] + er[3]) // 2; names = [nm]
                if not safe(nm): op = "hover"
            elif c in ("HarborDockMenu", "HarborDockQuickSettings"): op = "hover"
        log.append("%s %s (%d,%d) %s" % (op, c, x, y, names))
        try:
            if op == "click": click(x, y, wait=random.choice([.02, .1, .4, 1.0]))
            elif op == "right": click(x, y, right=True, wait=random.choice([.1, .6]))
            elif op == "drag": drag(x, y, random.randint(0, 1919), random.randint(0, 1079), random.choice([2, 6, 14]), back=random.random() < .3, wait=random.choice([.05, .5]))
            elif op == "wheel": move(x, y); wheel(random.choice([-3, -1, 1, 3]))
            elif op == "key": key(*random.choice([("tab",), ("enter",), ("space",), ("left",), ("right",), ("up",), ("down",), ("f6",), ("win", "t"), ("ctrl", "right"), ("ctrl", "shift", "right"), ("ctrl", "shift", "left"), ("home",), ("end",), ("apps",)]), wait=.15)
            elif op == "cfg": json.dump(rand_cfg(), open(cfgd + r"\config.json", "w")); time.sleep(random.choice([.05, .5, 2.0]))
            elif op == "hover": move(x, y, random.choice([.05, .8]))
            elif op == "search": u.keybd_event(0x12, 0, 0, 0); u.keybd_event(32, 0, 0, 0); u.keybd_event(32, 0, 2, 0); u.keybd_event(0x12, 0, 2, 0); time.sleep(.4); typ(random.choice(["a", "no", "1+1", "set", "حس"]))
            elif op == "esc": key("esc", wait=.15)
            elif op == "genie":
                q = subprocess.Popen([r"C:\Windows\System32\charmap.exe"]); time.sleep(random.choice([.5, 2])); f = u.GetForegroundWindow()
                if f and not cls(f).startswith("HarborDock") and cls(f) not in ("Progman", "WorkerW"): u.ShowWindow(H(f), 6); time.sleep(random.choice([.05, .6]))
                q.kill()
            elif op == "away": click(random.randint(300, 1600), random.randint(200, 500), wait=.2)
            elif op == "apps": subprocess.run("taskkill /F /IM notepad.exe /IM regedit.exe /IM mspaint.exe /IM msedge.exe /IM Taskmgr.exe /IM SystemSettings.exe", shell=True, capture_output=True)
            elif op == "shift": move(x, y); u.keybd_event(0x10, 0, 0, 0); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); u.keybd_event(0x10, 0, 2, 0); time.sleep(.3)
        except Exception as e: say("op error", e)
        if n % 25 == 0:
            c_ = counts()
            if n % 250 == 0: pic("monkey %d" % n); say("counts", n, c_); flush()
        if PROC[0].poll() is not None or (n % 10 == 0 and not health("monkey step %d" % n)):
            fault("monkey %s step %d: exit %s; last: %s" % (PART, n, PROC[0].poll(), log[-12:])); say("stderr", stderr_tail()); dumps("monkey"); deaths += 1
            try: stop("monkey")
            except Exception: pass
            subprocess.run("taskkill /F /IM dockhunt.exe", shell=True, capture_output=True); start(rand_cfg())
    say("steps", n, "counts", counts()); stop("monkey end"); dumps("monkey"); flush()
elif PART == "s125":
    session("liq125", "liquid", {}, limit=14)
    session("liq125-left", "liquid", dict(dock_edge="left", desktop_widgets=DESK[:4]), full=False, limit=6)
    session("board125", "board", dict(desktop_widgets=DESK[:4]), limit=14)
    session("tiles125-right", "tiles", dict(dock_edge="right", top_bar=False), full=False, limit=6)
elif PART == "edit":
    def mid(r): return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
    def els_of(cls_):
        w = find(cls_)
        return (w[0], elements(w[0][0])) if w else (None, [])
    def named(cls_, *words, types=None):
        w, els = els_of(cls_)
        return [(t, n, r) for t, n, r in els if r[2] > r[0] and any(x in n.lower() for x in words) and (not types or t in types)]
    def dump(cls_, where):
        w, els = els_of(cls_)
        if not w: say("NOWINDOW", cls_, where); return []
        say("TREE %s %s %s: %s" % (where, cls_, w[2], "; ".join("%s '%s' %s" % e for e in els[:70])))
        return [e for e in els if e[2][2] > e[2][0]]
    for look in ("liquid", "board"):
        start(dict(base, **LOOKS[look], language="en", desktop_widgets=["clock-medium@60,80"]))
        dump("HarborDockTopBar", look + " bar"); dump("HarborDockWindow", look + " dock")
        # Control center: open, edit, drag, take out, add, done.
        for attempt in range(1):
            b = named("HarborDockTopBar", "quick settings", "control") or named("HarborDockWindow", "quick settings", "network, sound", "network")
            if not b: fault("no control center button (%s)" % look); break
            click(*mid(b[0][2]), wait=2); pic(look + " cc open"); dump("HarborDockQuickSettings", look + " cc")
            e = named("HarborDockQuickSettings", "edit")
            if not e: fault("no edit button in control center (%s)" % look); break
            click(*mid(e[0][2]), wait=1.5); pic(look + " cc editing"); els = dump("HarborDockQuickSettings", look + " cc edit")
            tiles = [x for x in els if x[0] in ("Button", "ListItem", "Slider") and x[2][3] - x[2][1] > 30]
            if len(tiles) > 2:
                drag(*mid(tiles[0][2]), *mid(tiles[2][2])); pic(look + " cc dragged tile onto tile"); health(look + " cc drag")
                x0, y0 = mid(tiles[1][2]); drag(x0, y0, 400, 300); pic(look + " cc dragged tile far out")
                drag(*mid(tiles[-1][2]), x0, y0, back=True); pic(look + " cc dragged there and back")
                move(*mid(tiles[0][2]), .2); u.mouse_event(2, 0, 0, 0, 0); move(500, 500, .2); key("esc", wait=.3); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1); pic(look + " cc esc during drag"); health(look + " cc esc drag")
                if not find("HarborDockQuickSettings"): b and click(*mid(b[0][2]), wait=2)
                for x in named("HarborDockQuickSettings", "remove")[:2]: click(*mid(x[2]), wait=1); 
                pic(look + " cc removed two"); dump("HarborDockQuickSettings", look + " cc removed")
                for x in named("HarborDockQuickSettings", "add")[:1]: click(*mid(x[2]), wait=1.5)
                pic(look + " cc add"); els = dump("HarborDockQuickSettings", look + " cc add list")
                extra = [x for x in els if x[0] in ("Button", "ListItem", "MenuItem") and x[1] and safe(x[1]) and "done" not in x[1].lower()]
                if extra: click(*mid(extra[-1][2]), wait=1.5); pic(look + " cc added " + extra[-1][1][:30])
                for x in named("HarborDockQuickSettings", "done")[:1]: click(*mid(x[2]), wait=1.5)
                pic(look + " cc done"); health(look + " cc done")
            key("esc", wait=.6); click(960, 420, wait=.8)
            b and click(*mid(b[0][2]), wait=2); pic(look + " cc reopened")
            for i in range(8):
                click(*mid(b[0][2]), wait=random.choice([.03, .08, .2]))
            health(look + " cc toggled fast"); key("esc", wait=1); pic(look + " cc after fast toggling")
        # Notification center / calendar.
        c = named("HarborDockTopBar", "clock", "notification", ":") or named("HarborDockWindow", "clock and notifications", "clock")
        if not c: fault("no clock to open the notification center (%s)" % look)
        else:
            click(*mid(c[-1][2]), wait=2.5); pic(look + " nc open"); els = dump("HarborDockCalendar", look + " nc")
            e = named("HarborDockCalendar", "edit")
            if e: click(*mid(e[0][2]), wait=1.5); pic(look + " nc editing"); els = dump("HarborDockCalendar", look + " nc edit")
            cards = [x for x in els if x[2][3] - x[2][1] > 60 and x[2][2] - x[2][0] > 100]
            if cards:
                drag(*mid(cards[0][2]), 500, 500); pic(look + " nc card dragged to desktop"); health(look + " nc drag")
            if not find("HarborDockCalendar"): click(*mid(c[-1][2]), wait=2)
            pic(look + " nc after drag")
            for x in named("HarborDockCalendar", "add")[:1]: click(*mid(x[2]), wait=1.5); pic(look + " nc add")
            for i in range(8): click(*mid(c[-1][2]), wait=random.choice([.03, .08, .2]))
            health(look + " nc toggled fast"); key("esc", wait=.5); key("esc", wait=.5); click(960, 420, wait=1); pic(look + " nc closed")
        # Folders: one icon onto another, open it, take one out; reorder; pull off the dock.
        def icons(): return {n: r for t, n, r in dump("HarborDockWindow", look + " icons") if t in ("Button", "ListItem")}
        ic = icons()
        if "Notepad" in ic and "Registry" in ic:
            drag(*mid(ic["Notepad"]), *mid(ic["Registry"]), steps=20); pic(look + " notepad onto registry"); health(look + " make folder"); ic = icons()
            f = [r for n, r in ic.items() if "folder" in n.lower() and "tools" not in n.lower()]
            say("FOLDERS", [n for n in ic])
            if f:
                click(*mid(f[0]), wait=1.5); pic(look + " new folder open")
                items = named("HarborDockMenu", "notepad", "registry") or named("HarborDockWindow", "notepad", "registry")
                if items: drag(*mid(items[0][2]), 300, mid(f[0])[1], steps=20); pic(look + " item dragged out of folder"); health(look + " drag out")
                key("esc", wait=.6)
        ic = icons()
        if "Explorer" in ic:
            x, y = mid(ic["Explorer"]); last = max(r[2] for r in ic.values())
            drag(x, y, last - 10, y, steps=20); pic(look + " explorer moved to the end"); ic = icons()
            if "Explorer" in ic:
                drag(*mid(ic["Explorer"]), 500, 400, steps=20, wait=1.5); pic(look + " explorer pulled off"); health(look + " pull off")
        # Widgets: from where they are to the desktop and back, and quitting mid way.
        for src in ("HarborDockTopBar", "HarborDockWindow"):
            w = named(src, "weather", "stocks", "resources", "claude", "battery", "batteries")
            if not w: continue
            x, y = mid(w[0][2]); drag(x, y, 600, 500, steps=20, wait=2); pic(look + " %s widget to desktop" % src[10:]); health(look + " widget to desktop")
            d = find("HarborDockDesktopWidget")
            say("DESKTOP", d)
            if d:
                r = d[-1][2]; drag(*mid(r), x, y, steps=20, wait=2); pic(look + " widget back"); health(look + " widget back")
                for i in range(3):
                    r = find("HarborDockDesktopWidget")
                    if not r: break
                    r = r[0][2]; drag(*mid(r), random.randint(0, 1900), random.randint(0, 1070), steps=3, wait=.05)
                pic(look + " desktop widgets thrown about"); health(look + " thrown")
        dump("HarborDockTopBar", look + " bar after"); dump("HarborDockWindow", look + " dock after")
        say("CFG", json.dumps({k_: v for k_, v in cfg_now().items() if k_ in ("pinned", "desktop_widgets", "widget_order", "weather", "stocks", "resources")})[:1500])
        stop(look + " edit"); start(None, keep=True); pic(look + " after restart"); stop(look + " restart"); dumps(look); flush()
elif PART == "upgrade":
    old = dict(base); old.update(background_color="liquid", liquid_widgets="glass", widget_style="board", top_bar=True, icon_size=52.0, dock_edge="bottom", desktop_widgets=["clock-small@300,200", "weather-medium@600,200"], stocks_symbols="NVDA", widget_order=["left:music", "right:weather", "right:stocks"])
    for old_bg in (None, "#FFFFFF20", "#F2F2F799"):
        if old_bg: old["background_color"] = old_bg
        for f in ("config.json.bak",):
            try: os.remove(cfgd + "\\" + f)
            except OSError: pass
        start(old, exe=OLD); click(960, 300); stop("old quit"); before = cfg_now()
        start(None, keep=True); pic("upgraded from 1.5.0 %s" % old_bg); crawl("upgraded", limit=8, sub=False); stop("new quit"); after = cfg_now()
        for key_ in before:
            if before[key_] != after.get(key_): say("UPGRADE changed", old_bg, key_, json.dumps(before[key_])[:300], "->", json.dumps(after.get(key_))[:300])
        start(None, keep=True); stop("second start"); again = cfg_now()
        if again != after: fault("settings change again on the second start: %s" % [x for x in again if again[x] != after.get(x)])
    # Quit and start again and again, sometimes while things are moving.
    for i in range(12):
        start(None, keep=True, wait=random.choice([.3, 1, 3, 6])); 
        if i % 3 == 0:
            for h, c, r in find("HarborDockWindow"): click((r[0] + r[2]) // 2, r[3] - 40, right=True, wait=.1)
        stop("restart %d" % i, gentle=i % 2 == 0)
    # Damaged, empty and odd settings files.
    for label, text in [("empty", ""), ("half", '{"icon_size": 4'), ("bom", "\ufeff" + json.dumps(base)), ("huge numbers", json.dumps(dict(base, icon_size=1e30, magnification=-5, spacing=1e9, bottom_margin=1e9, corner_radius=1e9, search_limit=4000000000))), ("odd words", json.dumps(dict(base, language="xx", widget_order=["nowhere:nothing", "left:music", "left:music"], desktop_widgets=["clock-huge@99999999,-99999999", "x@y", "weather-medium@-5000,9000"], stocks_symbols="," * 500 + "A" * 5000, clock_cities=["Nowhere"] * 50, background_color="#zzzz", dock_edge="bottom")))]:
        open(cfgd + r"\config.json", "w", encoding="utf-8").write(text); start(None, keep=True, wait=8); pic("settings file " + label)
        if PROC[0].poll() is None:
            for h, c, r in wins(): say(label, c, r)
        stop("settings file " + label)
    start(dict(base, **LOOKS["liquid"])); windows_genie("liq"); stop("genie liq")
    start(dict(base, **LOOKS["board"], dock_edge="left")); windows_genie("board-left"); stop("genie board")
    dumps("upgrade"); flush()
elif PART == "walls":
    for lang, look in (("en", "liquid"), ("ar", "board")):
        start(dict(base, language=lang, **LOOKS[look]), args=("--settings",), wait=10)
        w = find("HarborDockSettings")
        if w:
            h, c, wr = w[0]
            navx = wr[0] + 110 if lang == "en" else wr[2] - 110
            items = [(t, n, r) for t, n, r in elements(h) if t in ("ListItem", "TabItem", "Button") and abs((r[0] + r[2]) / 2 - navx) < 110]
            say("NAV", [n for t, n, r in items])
            if len(items) > 1:
                t, n, r = items[1]; click((r[0] + r[2]) // 2, (r[1] + r[3]) // 2, wait=12); pic("walls %s" % lang)
                named = inspect(h, c, wr, "walls", lang)
                tried = set()
                for screen in range(6):
                    for t2, n2, r2 in named:
                        if n2 in tried or r2[2] <= r2[0] or r2[3] > wr[3] or r2[1] < wr[1] + 40 or abs((r2[0] + r2[2]) / 2 - navx) < 110: continue
                        if len(tried) > 30 or any(x in n2.lower() for x in ("close", "minim", "maxim", "own", "your", "browse", "website", "add-on", "store", "get ")): continue
                        tried.add(n2); click((r2[0] + r2[2]) // 2, (r2[1] + r2[3]) // 2, wait=2.5); key("esc", wait=.4)
                        if not health("walls used '%s'" % n2): break
                        if len(tried) % 5 == 0: pic("walls %s used %s" % (lang, n2[:30]))
                    for _ in range(5): wheel(-1)
                    time.sleep(3); pic("walls %s scrolled %d" % (lang, screen)); named = inspect(h, c, wr, "walls scrolled", lang)
                    if PROC[0].poll() is not None: break
                # Leave the page and close the window while pictures are still coming.
                for i in range(6):
                    t, n, r = items[i % 2]; click((r[0] + r[2]) // 2, (r[1] + r[3]) // 2, wait=.2)
                u.PostMessageW(H(h), 0x10, 0, 0); time.sleep(2); health("walls closed while loading")
                subprocess.Popen([EXE, "--settings"]); time.sleep(5); pic("walls %s reopened" % lang)
        stop("walls " + lang)
    say("wall files", [(os.path.relpath(f, cfgd), os.path.getsize(f)) for f in glob.glob(cfgd + r"\**\*", recursive=True) if os.path.isfile(f)][:80])
    dumps("walls"); flush()
for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(cfgd + r"\diagnostics\**\*", recursive=True):
    if os.path.isfile(f): say("LOG", f, open(f, errors="replace").read()[-3000:])
say("STDERR", stderr_tail())
say("SUMMARY", PART, len(FOUND))
for f in FOUND: say("FOUND", f[:3000])
