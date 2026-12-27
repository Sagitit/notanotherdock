# Pictures of the dock and its windows in some languages; printed as base64 "Z PIC name data" lines.
import base64, ctypes as C, ctypes.wintypes as W, io, json, os, subprocess, sys, time, traceback, winreg
from PIL import Image, ImageGrab
import uiautomation as auto
auto.uiautomation.SetGlobalSearchTimeout(2)
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
exe = os.path.abspath(sys.argv[1]); job = sys.argv[2]
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(2)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
def theme(light):
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    for n in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, n, 0, winreg.REG_DWORD, int(light))
def words(lang):
    d = {}
    if lang != "en":
        for line in open(f"src/lang/{lang}.tsv", encoding="utf-8").read().split("\n"):
            if "\t" in line: a, b = line.split("\t", 1); d[a] = b
    return lambda s: d.get(s, s)
folder = os.path.join(os.environ["APPDATA"], "HarborDock"); os.makedirs(folder, exist_ok=True)
base = json.load(open(".film/config.json"))
pinned = [dict(name=n, path=p) for n, p in [('Explorer', r'C:\Windows\explorer.exe'), ('Edge', r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'), ('Notepad', r'C:\Windows\System32\notepad.exe'), ('Paint', r'C:\Windows\System32\charmap.exe')]]
base.update(hide_taskbar=True, smart_hide=False, auto_hide=False, clock_seconds=False, resources=True, now_playing=False, weather=True, weather_city="Amman", status_area=True, top_bar=True, window_previews=False, show_running_apps=True, pinned=pinned, show_in_recordings=True)
LOOKS = {"liquid": (False, dict(background_color="liquid")),
         "flyouts": (False, dict(background_color="system", widget_style="flyouts", top_bar=False)),
         "board": (True, dict(background_color="system", widget_style="board", top_bar=False, theme="light", glass_theme="light")),
         "tiles": (False, dict(background_color="system", widget_style="tiles", top_bar=False))}
def pic(name, box=None, width=1280):
    im = ImageGrab.grab(box)
    if im.width > width: im = im.resize((width, im.height * width // im.width), Image.LANCZOS)
    b = io.BytesIO(); im.save(b, "JPEG", quality=80); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name, t[i:i + 4000], flush=True)
def mouse(x, y, right=False, click=True):
    u.SetCursorPos(x, y); time.sleep(.3)
    if click: u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
def esc():
    u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(1.2)
def rect(h):
    r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return (r.left, r.top, r.right, r.bottom)
def walk(c, depth=0):
    for k in c.GetChildren():
        yield k
        if depth < 3: yield from walk(k, depth + 1)
def items(cls):
    h = u.FindWindowW(cls, None)
    return list(walk(auto.ControlFromHandle(h))) if h else []
def mid(c):
    r = c.BoundingRectangle; return ((r.left + r.right) // 2, (r.top + r.bottom) // 2)
def find(cls, name):
    for c in items(cls):
        if name in c.Name: return c
    print("NOT FOUND", cls, name, [c.Name for c in items(cls)][:40], flush=True)
def run(lang, extra, light, args=()):
    theme(light)
    json.dump(dict(base, language=lang, **extra), open(folder + "/config.json", "w"))
    open(folder + "/run-without-installing.txt", "w").write(exe); open(folder + "/setup-done", "w").write("1")
    u.SetCursorPos(960, 400)
    p = subprocess.Popen([exe, *args]); time.sleep(10); return p
def stop(p):
    print("alive", p.poll() is None, flush=True); p.kill(); p.wait(); time.sleep(1.5)
def step(label, f):
    try: f()
    except Exception: print("STEP", label); traceback.print_exc()
def panel(tag, cls_bar, name, windows):
    c = find(cls_bar, name)
    if not c: return
    mouse(*mid(c)); time.sleep(2.5); pic(tag); esc(); mouse(960, 400); time.sleep(.8)
def widgets():
    out = []
    def listed(h, _):
        b = C.create_unicode_buffer(100); u.GetClassNameW(H(h), b, 100)
        if b.value == "HarborDockDesktopWidget" and u.IsWindowVisible(H(h)): out.append(rect(h))
        return True
    u.EnumWindows(EP(listed), None)
    return sorted(out)
DESK = ["clock-small@200,160", "weather-medium@420,160", "resources-medium@760,160", "calendar-small@1100,160"]
def drag(a, b, tag):
    u.SetCursorPos(*a); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.4)
    for i in range(1, 21):
        u.SetCursorPos(a[0] + (b[0] - a[0]) * i // 20, a[1] + (b[1] - a[1]) * i // 20); u.mouse_event(1, 0, 0, 0, 0); time.sleep(.04)
    time.sleep(1); pic(tag, width=960); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.5); pic(tag + "-after", width=960)
def every(tag, cls, limit=14):
    listed = [(c.Name, mid(c)) for c in items(cls)]
    print("NAMES", tag, cls, listed[:40], flush=True)
    seen = []
    for name, at in listed:
        if len(seen) >= limit or at[0] <= 0 or any(abs(at[0] - x) < 12 and abs(at[1] - y) < 12 for x, y in seen): continue
        seen.append(at); i = len(seen)
        def one():
            mouse(*at); time.sleep(2); print("CLICK", f"{tag}-{i}", name, at, flush=True); pic(f"{tag}-{i}", width=960)
            esc(); mouse(960, 500); time.sleep(.8)
        step("click", one)
def panels(lang, look, extra, light, tag, args=()):
    t = words(lang)
    p = run(lang, dict(extra, desktop_widgets=DESK), light)
    pic(tag + "-rest", width=960)
    bar = "HarborDockTopBar" if extra.get("top_bar", True) else "HarborDockWindow"
    step("clock", lambda: panel(tag + "-center", bar, t("Clock and notifications"), None))
    step("quick", lambda: panel(tag + "-quick", bar, t("Quick settings"), None))
    stop(p)
def quiet():
    for n in ("msedge.exe", "notepad.exe", "Taskmgr.exe"): subprocess.run(["taskkill", "/f", "/im", n], capture_output=True)
    time.sleep(1.5)
def named(tag, cls, names):
    for n, name in enumerate(names):
        def one():
            c = find(cls, name)
            if not c: return
            at = mid(c); mouse(*at); time.sleep(2.2); print("CLICK", f"{tag}-{n}", name, at, flush=True); pic(f"{tag}-{n}", width=960)
            esc(); mouse(960, 500); time.sleep(.8)
        step("click", one)
if job == "arabic":
    t = words("ar"); liquid = dict(background_color="liquid")
    quiet()
    status = [t("Weather"), t("Resources"), t("Dock Menu"), t("Show hidden icons")]
    for edge in ("left", "right"):
        p = run("ar", dict(liquid, dock_edge=edge, top_bar=False, desktop_widgets=[]), False)
        print("NAMES", edge, [(c.Name, mid(c)) for c in items("HarborDockWindow")], flush=True)
        def side():
            listed = items("HarborDockWindow")
            apps = [c for c in listed if c.Name in ("Explorer", "Edge", "Notepad", "Paint")]
            mouse(*mid(apps[1]), click=False); time.sleep(1.8); pic(f"{edge}-hover", width=960)
            mouse(*mid(apps[1]), right=True); time.sleep(1.8); pic(f"{edge}-menu", width=960); esc(); mouse(960, 400); time.sleep(.8)
            drag(mid(apps[0]), mid(apps[2]), f"{edge}-drag")
            print("NAMES after", edge, [c.Name for c in items("HarborDockWindow")], flush=True)
        step("side", side)
        step("status", lambda: named(edge, "HarborDockWindow", status))
        stop(p)
    p = run("ar", dict(background_color="system", widget_style="flyouts", top_bar=False), False)
    print("NAMES flyouts", [(c.Name, mid(c)) for c in items("HarborDockWindow")], flush=True)
    step("win", lambda: named("flyouts", "HarborDockWindow", status + [t("Network, sound and battery"), t("Clock and notifications")]))
    stop(p)
    p = run("ar", dict(liquid, desktop_widgets=["clock-small@200,160", "calendar-small@1100,160"]), False)
    def desk():
        before = widgets(); print("WIDGETS before", before, flush=True); pic("desk-before", width=960)
        r = before[0]; a = ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
        drag(a, (a[0] + 300, a[1] + 250), "drag-desk"); print("WIDGETS after", widgets(), flush=True)
    step("drag desk", desk)
    def tiles():
        mouse(*mid(find("HarborDockTopBar", t("Quick settings")))); time.sleep(2.5)
        h = u.GetForegroundWindow(); listed = list(walk(auto.ControlFromHandle(h)))
        print("NAMES quick", [(c.Name, mid(c)) for c in listed], flush=True)
        edit = [c for c in listed if c.Name == t("Edit Controls")]
        assert edit, "no edit button"
        mouse(*mid(edit[0])); time.sleep(2); pic("quick-edit", width=960)
        listed = list(walk(auto.ControlFromHandle(h))); print("NAMES edit", [(c.Name, c.ControlTypeName, mid(c)) for c in listed], flush=True)
        wifi = [mid(c) for c in listed if c.Name.startswith("Wi-Fi")][0]
        cut = [mid(c) for c in listed if t("Screen Snip") in c.Name or t("Snip") in c.Name]
        drag(wifi, cut[0] if cut else (wifi[0] - 150, wifi[1] + 150), "drag-tile")
        esc(); esc(); mouse(960, 400)
    step("drag tile", tiles)
    def center():
        mouse(*mid(find("HarborDockTopBar", t("Clock and notifications")))); time.sleep(2.5); pic("center-open", width=960)
        h = u.GetForegroundWindow(); listed = list(walk(auto.ControlFromHandle(h)))
        print("NAMES center", [(c.Name, mid(c), (c.BoundingRectangle.right - c.BoundingRectangle.left)) for c in listed], flush=True)
        big = [mid(c) for c in listed if c.BoundingRectangle.bottom - c.BoundingRectangle.top > 90 and c.BoundingRectangle.right - c.BoundingRectangle.left > 90]
        if big: drag(big[-1], (900, 400), "drag-center"); print("WIDGETS after centre drag", widgets(), flush=True)
        esc(); mouse(960, 600)
    step("drag center", center)
    stop(p)
if job == "words":
    quiet()
    for lang in ("de", "ru", "es", "fr", "pt", "zh"):
        step("p", lambda: panels(lang, "liquid", dict(background_color="liquid"), False, f"{lang}-liquid"))
