# TEMPORARY: a desktop card, resized or not, dragged back to the dock. Which drops work?
import base64, ctypes as C, ctypes.wintypes as W, io, json, os, subprocess, time, traceback
from PIL import Image, ImageDraw, ImageGrab
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
u.WindowFromPoint.restype = H; u.WindowFromPoint.argtypes = [W.POINT]; u.GetAncestor.restype = H; u.GetAncestor.argtypes = [H, C.c_uint]
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
im = Image.new("RGB", (1920, 1080), (40, 60, 100)); im.save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
os.environ["DEVS"] = "Keyboard:76:0,MX Master:42:1,AirPods Pro:18:0"
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, smart_hide=False, weather=True, weather_city="London", status_area=True, window_previews=False, show_running_apps=False, magnification=1.0, glass_theme="dark", theme="dark", show_in_recordings=True, battery_hub=True, resources=True, stocks=False, now_playing=False, claude_usage=False, codex_usage=False, move_hint_seen=True)
def send(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=85); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("Z PIC", name, s[i:i + 4000], flush=True)
def move(x, y): u.SetCursorPos(int(x), int(y))
def card_at(x, y):
    h = u.GetAncestor(u.WindowFromPoint(W.POINT(x, y)), 2); b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return b.value, r
def run(which, kind, size, look, bar, how, film=False):
    tag = f"{which}-{look}-{'bar' if bar else 'nobar'}-{kind}-{size}-{how}"
    more = dict(background_color="liquid") if look == "liquid" else dict(background_color="system", widget_style=look)
    cfg = dict(base, top_bar=bar, desktop_widgets=[f"{kind}-{size}@300,160"], **more)
    cfg[{"batteries": "battery_hub", "weather": "weather", "resources": "resources"}[kind]] = False
    json.dump(cfg, open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write("".join(rf"D:\run\{w}\dockhunt.exe" + "\n" for w in ("before", "after"))); open(cfgd + r"\setup-done", "w").write("1")
    move(960, 500)
    p = subprocess.Popen([rf"D:\run\{which}\dockhunt.exe"], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); time.sleep(8)
    try:
        cls, r = card_at(350, 210)
        w, h = r.right - r.left, r.bottom - r.top
        sx, sy = (r.left + r.right) // 2, (r.top + r.bottom) // 2
        dips = dict(small=(164, 164), medium=(344, 164), large=(344, 344))[size]
        # Where the mouse ends up: the card (held by its middle) just covering the dock, on the dock
        # itself, or, for the bar, the card's top against it and the mouse on it.
        tx, ty = dict(cover=(960, 1074 - dips[1] // 2), on=(960, 1045), barcover=(960, dips[1] // 2 + 2), baron=(960, 15), rest=(960, 900 - dips[1] // 2), under=(960, 50 + dips[1] // 2))[how]
        move(sx, sy); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); frames = []
        for i in range(1, 61):
            move(sx + (tx - sx) * i / 60, sy + (ty - sy) * i / 60); time.sleep(.012)
            if film and i % 3 == 0: frames.append(ImageGrab.grab((0, 0, 1920, 1080) if bar and how == "cover" else (420, 640, 1500, 1080) if how in ("cover", "on") else (420, 0, 1500, 440)))
        time.sleep(.8); over = ImageGrab.grab()
        u.mouse_event(4, 0, 0, 0, 0); t0 = time.time()
        while film and time.time() - t0 < 1.0: frames.append(ImageGrab.grab((0, 0, 1920, 1080) if bar and how == "cover" else (420, 640, 1500, 1080) if how in ("cover", "on") else (420, 0, 1500, 440))); time.sleep(.01)
        time.sleep(1.5)
        got = json.load(open(cfgd + r"\config.json"))
        left = got.get("desktop_widgets")
        print("RESULT", tag, "card", cls, w, h, "->", "IN" if not left else "STAYED " + str(left), "enabled", got.get({"batteries": "battery_hub", "weather": "weather", "resources": "resources"}[kind]), flush=True)
        if film:
            send(tag + "-over", over.resize((960, 540)))
            cols = 4; fw, fh = 540, 220; sheet = Image.new("RGB", (fw * cols, fh * ((len(frames) + cols - 1) // cols)))
            for i, f in enumerate(frames):
                t = f.resize((fw, fh)); ImageDraw.Draw(t).text((4, 4), str(i), fill=(255, 255, 0)); sheet.paste(t, (fw * (i % cols), fh * (i // cols)))
            send(tag + "-frames", sheet)
    except Exception: traceback.print_exc(); print("RESULT", tag, "ERROR", flush=True)
    print("alive", p.poll() is None, flush=True); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(1.5)
for bar in (False, True):
    for kind in ("weather", "batteries"):
        for size in ("small", "large"):
            for how in (("cover", "on", "rest") if not bar else ("barcover", "baron", "cover", "on", "rest", "under")):
                if kind != "batteries" and size == "small": continue
                run("after", kind, size, "liquid", bar, how, film=(kind == "batteries" and size == "large" and how in ("cover", "barcover")))
for look in ("board", "flyouts", "tiles"):
    for bar in (False,):
        for how in ("cover", "on"): run("after", "batteries", "large", look, bar, how)
