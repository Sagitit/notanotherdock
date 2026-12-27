# TEMPORARY: apps that aren't pinned open and close; every picture of the dock is kept with its time.
import ctypes as C, json, os, subprocess, threading, time, traceback
import imageio_ffmpeg
from PIL import Image, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
Image.new("RGB", (1920, 1080), (70, 96, 130)).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
W = os.environ["WINDIR"]
pins = [{"name": n, "path": W + p} for n, p in (("Explorer", r"\explorer.exe"), ("Registry", r"\regedit.exe"), ("Task Manager", r"\System32\Taskmgr.exe"))]
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, resources=False, status_area=True, window_previews=False, show_running_apps=True, magnification=1.35, glass_theme="dark", theme="dark", show_in_recordings=True, pinned=pins)
APPS = {"charmap": W + r"\System32\charmap.exe", "notepad": W + r"\System32\notepad.exe", "wordpad": W + r"\System32\mspaint.exe"}
BOX = (0, 960, 1920, 1080)
def start(which, slow, **more):
    json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\before\\dockhunt.exe\nD:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    u.SetCursorPos(960, 400)
    p = subprocess.Popen([rf"D:\run\{which}\dockhunt.exe"], env=dict(os.environ, HARBOR_LIQUID_TEST="1", ICON_SLOW=str(slow))); time.sleep(12); return p
def pills(im):
    # Every piece of glass in the row: where the plain wallpaper stops and starts again.
    w, h = im.size; px = im.load(); bg = px[2, 8]; y = h - 34; out = []; a = None
    for x in range(w):
        on = sum(abs(p - q) for p, q in zip(px[x, y], bg)) > 24
        if on and a is None: a = x
        if not on and a is not None:
            if x - a > 12: out.append((a, x - 1))
            a = None
    return out
def row(im):
    # The ends of the dock: the first and last columns that aren't plain wallpaper, half way up it.
    w, h = im.size; px = im.load(); bg = px[2, 8]; y = h - 34
    hit = [x for x in range(w) if sum(abs(a - b) for a, b in zip(px[x, y], bg)) > 24]
    return (hit[0], hit[-1]) if hit else (0, 0)
def filmed(name, act, seconds):
    got, on = [], [True]
    def grab():
        while on[0]: got.append((time.perf_counter(), ImageGrab.grab(BOX)))
    t = threading.Thread(target=grab); t.start(); time.sleep(.3)
    t0 = time.perf_counter(); act(); time.sleep(seconds); on[0] = False; t.join()
    keep = [got[0]]
    for g in got[1:]:
        if g[1].tobytes() != keep[-1][1].tobytes(): keep.append(g)
    print(f"== {name}: {len(got)} pictures in {got[-1][0] - got[0][0]:.1f} s, {len(keep)} different")
    last = None
    for t1, im in keep:
        r = pills(im)
        if r != last: print(f"   {int((t1 - t0) * 1000):5d} ms  " + " ".join(f"{p}-{q}" for p, q in r)); last = r
    os.makedirs(rf"D:\film\{name}", exist_ok=True)
    for t1, im in keep: im.save(rf"D:\film\{name}\{int((t1 - t0) * 1000) + 1000:06d}.png")
    # A film at 60 a second, true to time.
    w, h = got[0][1].size
    wr = imageio_ffmpeg.write_frames(rf"D:\film\{name}.mp4", (w, h), fps=60, macro_block_size=8, quality=9); wr.send(None)
    i = 0; end = got[-1][0]; now = got[0][0]
    while now < end:
        while i + 1 < len(got) and got[i + 1][0] <= now: i += 1
        wr.send(got[i][1].convert("RGB").tobytes()); now += 1 / 60
    wr.close()
def launch(n): return subprocess.Popen([APPS[n]], startupinfo=quiet())
def quiet():
    s = subprocess.STARTUPINFO(); s.dwFlags = 1; s.wShowWindow = 4; return s
def close(ps):
    for p in ps: subprocess.run(["taskkill", "/PID", str(p.pid)], capture_output=True)
more_pins = pins + [{"name": n, "path": W + rf"\\System32\\{n}.exe"} for n in ("cmd", "write", "msinfo32", "dfrgui", "cleanmgr", "control", "osk", "magnify", "perfmon", "resmon")]
WIDE = {"resources": 230.0, "stocks": 220.0, "weather": 220.0}
KINDS = {"roomy": dict(pinned=pins, widget_widths={"resources": 93.0, "stocks": 73.0, "weather": 151.0}), "crowded": dict(pinned=more_pins, widget_widths=WIDE)}
for kind, extra in KINDS.items():
    for which in ("after", "before"):
        d = start(which, 0, magnification=1.25, magnify_range=1.75, resources=True, stocks=True, weather=True, weather_city="London", widget_priority=["weather", "resources", "stocks"],
                  widget_order=["left:resources", "left:stocks", "left:weather"], **extra); live = []
        try:
            time.sleep(6); tag = f"{kind}-{which}"
            live.append(launch("charmap")); time.sleep(3)
            filmed(tag + "-1closeaway", lambda: close(live), 2); live.clear()
            live.extend([launch("charmap"), launch("wordpad"), launch("notepad")]); time.sleep(5)
            filmed(tag + "-2threeaway", lambda: close(live), 3); live.clear()
            for spot, x in (("middle", 960), ("left", 830), ("right", 1080)):
                live.append(launch("charmap")); time.sleep(3)
                u.SetCursorPos(x, 1038); u.mouse_event(1, 1, 0, 0, 0); time.sleep(1.2)
                filmed(f"{tag}-3hover{spot}", lambda: close(live), 2); live.clear()
            # The pointer leaves for the window's own cross just as it closes.
            live.append(launch("charmap")); time.sleep(3); u.SetCursorPos(960, 1038); u.mouse_event(1, 1, 0, 0, 0); time.sleep(1.2)
            def off(): close(live); time.sleep(.12); u.SetCursorPos(960, 300)
            filmed(tag + "-4leaving", off, 2); live.clear()
        except Exception: traceback.print_exc()
        close(live); print("alive", d.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(d.pid)], capture_output=True); time.sleep(2)
