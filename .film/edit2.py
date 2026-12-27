# TEMPORARY: the control center while it's edited, before and after, and the Colour/Glass row.
import base64, ctypes as C, io, json, math, os, subprocess, time, traceback
from PIL import Image, ImageDraw, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
im = Image.new("RGB", (480, 270)); px = im.load()
for y in range(270):
    for x in range(480):
        v = (.5 + .5 * math.sin((x * .8 + y) / 90 + 1.6 * math.sin(x / 95 - y / 60))) ** 1.6
        px[x, y] = (int(60 + 150 * v), int(80 + 120 * v), int(130 + 60 * v))
im.resize((1920, 1080), Image.BICUBIC).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, smart_hide=False, resources=True, weather=True, weather_city="London", status_area=True, window_previews=False, show_running_apps=False, magnification=1.0, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=True)
def spot(f, n):
    for _ in range(100):
        try:
            for l in open(f):
                a = l.strip().split("|")
                if len(a) == 3 and a[0] == n: return (int(a[1]), int(a[2]))
        except FileNotFoundError: pass
        time.sleep(.1)
    raise RuntimeError(f"no {n} in {f}")
def click(p):
    u.SetCursorPos(*p); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.06); u.mouse_event(4, 0, 0, 0, 0)
def send(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=90, subsampling=0); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("Z PIC", name, s[i:i + 4000], flush=True)
def start(which, args=(), **more):
    exe = rf"D:\run\{which}\dockhunt.exe"
    for f in (r"D:\qs.txt", r"D:\bar.txt", r"D:\set.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
        if os.path.exists(f): os.remove(f)
    json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\before\\dockhunt.exe\nD:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    u.SetCursorPos(960, 600)
    p = subprocess.Popen([exe, *args], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(10); return p
def stop(p):
    print("alive", p.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
LOOKS = {"liquid": dict(background_color="liquid", liquid_widgets="color"), "board": dict(background_color="system", widget_style="board"),
         "flyouts": dict(background_color="system", widget_style="flyouts"), "tiles": dict(background_color="system", widget_style="tiles")}
def pull(a, dx, dy):
    u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0)
    for i in range(1, 31): u.SetCursorPos(a[0] + dx * i // 30, a[1] + dy * i // 30); time.sleep(.016)
    time.sleep(.4); u.mouse_event(4, 0, 0, 0, 0)
def qs(n): return spot(r"D:\qs.txt", n)
def names():
    return [l.split("|")[0] for l in open(r"D:\qs.txt")]
def shot(n):
    time.sleep(1.5); send(n, ImageGrab.grab((1400, 0, 1920, 900)))
def tour(theme):
    p = start("after", r"D:\out", theme=theme, glass_theme=theme) if False else start("after", **dict(LOOKS["liquid"], theme=theme, glass_theme=theme))
    try:
        def open_():
            click(spot(r"D:\bar.txt", "controls")); time.sleep(2.5)
        def step(n, f):
            try: f(); shot(f"{theme}-{n}"); print("saved", n, names(), flush=True)
            except Exception: traceback.print_exc()
        open_()
        step("1edit", lambda: click(qs("edit")))
        step("2moved", lambda: pull(qs("t:Bluetooth"), 0, 180))
        step("3resized", lambda: pull(qs("g:t:Wifi"), 0, 70))
        step("4added", lambda: click(qs("spare0")))
        step("5removed", lambda: click((qs("t:Wifi")[0] - 45, qs("t:Wifi")[1] - 15)))
        step("6done", lambda: click(qs("edit")))
        step("7again", lambda: click(qs("edit")))
        def reopen():
            click((700, 600)); time.sleep(1.5); open_(); click(qs("edit"))
        step("8reopened", reopen)
        def quick():
            click(qs("edit")); time.sleep(.12); click(qs("edit")); time.sleep(.12); click(qs("edit"))
        step("9quick", quick)
    except Exception: traceback.print_exc()
    stop(p)
for theme in ("dark", "light"): tour(theme)
