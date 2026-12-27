# TEMPORARY: resizing in the control center.
import base64, ctypes as C, io, json, math, os, subprocess, time, traceback
from PIL import Image, ImageDraw, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
im = Image.new("RGB", (1920, 1080)); dr = ImageDraw.Draw(im)
for y in range(1080): dr.line((0, y, 1920, y), fill=(40 + y // 14, 55 + y // 12, 100 + y // 12))
dr.ellipse((760, 90, 880, 210), fill=(215, 236, 255))
for i, x in enumerate(range(700, 1900, 170)): dr.polygon([(x, 1080), (x + 60, 420 + i % 3 * 130), (x + 110, 440 + i % 3 * 130), (x + 170, 1080)], fill=(14, 20, 44))
for y in range(640, 1080, 26): dr.line((0, y, 700, y), fill=(170, 195, 240), width=3)
im.save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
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
import threading
AREA = (1400, 0, 1920, 900)
class CI(C.Structure):
    _fields_ = [("size", C.c_uint), ("flags", C.c_uint), ("cursor", C.c_void_p), ("x", C.c_long), ("y", C.c_long)]
u.LoadCursorW.restype = C.c_void_p
def cursor():
    ci = CI(); ci.size = C.sizeof(CI); u.GetCursorInfo(C.byref(ci))
    for name, i in (("arrow", 32512), ("resize", 32642), ("resize-mirrored", 32643)):
        if ci.cursor == u.LoadCursorW(None, C.c_void_p(i)): return name
    return "other"
def move(p):
    u.SetCursorPos(*p); time.sleep(.05); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0); time.sleep(.35)
def filmed(name, act, seconds=1.2):
    got, stop_at = [], [time.time() + 30]
    def grab():
        while time.time() < stop_at[0]:
            got.append((time.time(), ImageGrab.grab(AREA))); time.sleep(.005)
    t = threading.Thread(target=grab); t.start(); time.sleep(.15)
    began = time.time(); act(); time.sleep(seconds); stop_at[0] = 0; t.join()
    keep = [got[0]]
    for g in got[1:]:
        if g[1].crop((0, 40, 520, 650)).tobytes() != keep[-1][1].crop((0, 40, 520, 650)).tobytes(): keep.append(g)
    print(name, "grabbed", len(got), "different", len(keep), [int((g[0] - began) * 1000) for g in keep], flush=True)
    step = max(1, len(keep) // 16); pick = keep[::step][:15] + [keep[-1]]
    sheet = Image.new("RGB", (8 * 300, 2 * 509))
    for i, (_, im) in enumerate(pick): sheet.paste(im.crop((60, 0, 520, 780)).resize((300, 509)), (i % 8 * 300, i // 8 * 509))
    send(name, sheet)
def drag(to_dx, to_dy, start_at):
    u.mouse_event(2, 0, 0, 0, 0)
    for i in range(1, 9): u.SetCursorPos(start_at[0] + to_dx * i // 8, start_at[1] + to_dy * i // 8); time.sleep(.03)
    print("cursor while pulling", cursor(), flush=True)
def release(): u.mouse_event(4, 0, 0, 0, 0)
for theme in ("dark", "light"):
    p = start("after", **dict(LOOKS["liquid"], theme=theme, glass_theme=theme))
    try:
        click(spot(r"D:\bar.txt", "controls")); time.sleep(2.5)
        filmed(f"{theme}-1edit", lambda: click(qs("edit")))
        print("names", [l.split("|")[0] for l in open(r"D:\qs.txt")], flush=True)
        filmed(f"{theme}-2done", lambda: click(qs("edit")))
        click(qs("edit")); time.sleep(1.5)
        for tile in ("t:Wifi",):
            n = tile[2:]
            move((700, 600)); print(n, "away: cursor", cursor()); send(f"{theme}-{n}-3away", ImageGrab.grab(AREA))
            g = qs("g:" + tile); move(g); print(n, "on the corner: cursor", cursor(), flush=True); send(f"{theme}-{n}-4corner", ImageGrab.grab(AREA))
            filmed(f"{theme}-{n}-5bigger", lambda: drag(40, 80, g))
            release(); time.sleep(1.5)
            g = qs("g:" + tile); move(g)
            filmed(f"{theme}-{n}-6smaller", lambda: drag(-260, -90, g))
            release(); time.sleep(1.5)
            g = qs("g:" + tile); move(g)
            filmed(f"{theme}-{n}-7wider", lambda: drag(90, 0, g))
            release(); time.sleep(1.5)
            move((700, 600)); print(n, "after: cursor", cursor(), flush=True)
    except Exception: traceback.print_exc()
    stop(p)
