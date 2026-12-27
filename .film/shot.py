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
if job == "arabic":
    subprocess.Popen(["notepad.exe"]); time.sleep(3)
    liquid = dict(background_color="liquid", window_previews=True)
    for lang in ("ar",):
        p = run(lang, dict(liquid, desktop_widgets=DESK), False)
        pic("top-rest")
        step("bar", lambda: every("bar", "HarborDockTopBar"))
        def hover():
            for n, c in enumerate([c for c in items("HarborDockWindow")][:5]):
                mouse(*mid(c), click=False); time.sleep(1.8); pic(f"hover-{n}", width=960)
            mouse(960, 400)
        step("hover", hover)
        def rights():
            listed = items("HarborDockWindow"); print("NAMES dock", [(c.Name, mid(c)) for c in listed], flush=True)
            for n, c in enumerate(listed[:4]):
                mouse(*mid(c), right=True); time.sleep(1.8); pic(f"right-{n}", width=960); esc(); mouse(960, 400); time.sleep(.8)
        step("rights", rights)
        def icons():
            listed = items("HarborDockWindow"); at = [mid(c) for c in listed]
            drag(at[1], at[3], "drag-icon"); print("NAMES after drag", [c.Name for c in items("HarborDockWindow")], flush=True)
        step("drag icon", icons)
        def desk():
            before = widgets(); print("WIDGETS before", before, flush=True)
            r = before[1]; a = ((r[0] + r[2]) // 2 + 30, (r[1] + r[3]) // 2)
            drag(a, (a[0] + 250, a[1] + 200), "drag-desk"); print("WIDGETS after", widgets(), flush=True)
        step("drag desk", desk)
        def tiles():
            t = words(lang); c = find("HarborDockTopBar", t("Quick settings")); mouse(*mid(c)); time.sleep(2.5)
            h = u.GetForegroundWindow(); listed = []
            for cls in ("HarborDockQuick", "HarborDockQuickSettings"):
                listed = listed or items(cls)
            if not listed: listed = list(walk(auto.ControlFromHandle(h)))
            print("NAMES quick", [(c.Name, mid(c)) for c in listed], flush=True)
            edit = [c for c in listed if t("Edit Controls") in c.Name or c.Name == t("Edit")]
            if edit:
                mouse(*mid(edit[0])); time.sleep(2); pic("quick-edit", width=960)
                listed = list(walk(auto.ControlFromHandle(h))); print("NAMES edit", [(c.Name, mid(c)) for c in listed], flush=True)
                at = [mid(c) for c in listed if c.ControlTypeName == "ButtonControl"]
                if len(at) > 3: drag(at[1], (at[1][0] - 140, at[1][1] + 90), "drag-tile")
            esc(); esc(); mouse(960, 400)
        step("drag tile", tiles)
        stop(p)
        for edge in ("left", "right"):
            p = run(lang, dict(liquid, dock_edge=edge, top_bar=False, desktop_widgets=[]), False)
            pic(f"{edge}-rest", width=960)
            step("side", lambda: every(edge, "HarborDockWindow", 10))
            def side():
                listed = items("HarborDockWindow")
                mouse(*mid(listed[1]), click=False); time.sleep(1.8); pic(f"{edge}-hover", width=960)
                mouse(*mid(listed[1]), right=True); time.sleep(1.8); pic(f"{edge}-menu", width=960); esc(); mouse(960, 400)
                drag(mid(listed[1]), mid(listed[3]), f"{edge}-drag")
            step("side drag", side)
            stop(p)
    # (The dock at the bottom without a top bar, in a Windows look.)
    p = run("ar", dict(background_color="system", widget_style="flyouts", top_bar=False), False)
    step("win", lambda: every("flyouts", "HarborDockWindow", 14))
    stop(p)
if job == "words":
    for lang in ("de", "ru"):
        for mode in ("light", "dark"):
            light = mode == "light"
            for kind in ("colour", "glass"):
                step("p", lambda: panels(lang, "liquid", dict(background_color="liquid", liquid_widgets=kind, glass_theme=mode, theme=mode), light, f"{lang}-liquid-{kind}-{mode}"))
            for style in ("flyouts", "board", "tiles"):
                step("p", lambda: panels(lang, style, dict(background_color="system", widget_style=style, top_bar=False, glass_theme=mode, theme=mode), light, f"{lang}-{style}-{mode}"))
if job == "pages":
    for lang in ("zh", "es", "fr", "pt", "ru"):
        step("p", lambda: panels(lang, "liquid", dict(background_color="liquid"), False, f"{lang}-liquid"))
        p = run(lang, dict(background_color="liquid"), False, ["--settings"])
        h = u.FindWindowW("HarborDockSettings", None); assert h, "no settings window"
        u.SetForegroundWindow(H(h)); time.sleep(1); box = rect(h)
        tabs = [mid(c) for c in items("HarborDockSettings") if c.ControlTypeName == "TabItemControl"]
        side = tabs[0][0]
        tabs = [at for at in tabs if abs(at[0] - side) < 8]
        print("TABS", lang, len(tabs), flush=True)
        for i, c in enumerate(tabs):
            def one():
                mouse(*c); mouse(box[2] + 30, box[1] + 300, click=False); time.sleep(2); pic(f"{lang}-page{i}", box, 800)
                mouse((box[0] + box[2]) // 2, (box[1] + box[3]) // 2, click=False)
                for _ in range(8): u.mouse_event(0x800, 0, 0, C.c_uint(-120 & 0xffffffff), 0); time.sleep(.05)
                time.sleep(1.2); pic(f"{lang}-page{i}b", box, 800)
            step("page", one)
        stop(p)
