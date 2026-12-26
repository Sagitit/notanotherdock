# Every Settings page at rest, before against after, in one look and theme; and the page mid-scroll.
import base64, ctypes, io, json, os, shutil, subprocess, sys, time, winreg
import numpy as np
from ctypes import wintypes as wt
from PIL import Image, ImageGrab
style, dark, folder = sys.argv[1], sys.argv[2] == "dark", sys.argv[3]
u = ctypes.windll.user32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
u.FindWindowW.restype = wt.HWND
k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
for n in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, n, 0, winreg.REG_DWORD, 0 if dark else 1)
cfg = os.path.join(os.environ["APPDATA"], "HarborDock"); os.makedirs(cfg, exist_ok=True)
look = {"glass_theme": sys.argv[2], "background_color": "liquid"} if style == "liquid" else {"glass_theme": sys.argv[2], "background_color": "system", "widget_style": "board"}
def wheel(n): u.mouse_event(0x800, 0, 0, ctypes.c_ulong(n * 120 & 0xffffffff), 0)
def run(exe, moving):
    json.dump(look, open(cfg + "/config.json", "w")); open(cfg + "/run-without-installing.txt", "w").write(exe); open(cfg + "/setup-done", "w").write("1")
    for root in ("APPDATA", "LOCALAPPDATA"):
        for d, _, _ in os.walk(os.environ[root]):
            if d.endswith("thumbs") and "HarborDock" in d: print("Z cleared", len(os.listdir(d))); shutil.rmtree(d, ignore_errors=True)
    p = subprocess.Popen([exe, "--settings"]); time.sleep(6)
    h = u.FindWindowW("HarborDockSettings", None); assert h, "no window"
    u.SetForegroundWindow(h); r = wt.RECT(); u.GetWindowRect(h, ctypes.byref(r))
    s = u.GetDpiForWindow(h) / 96
    box = (r.left + 9, r.top + 2, r.right - 9, r.bottom - 9)
    grab = lambda: ImageGrab.grab(box).convert("RGB")
    out, film = {}, []
    stride = 36 if style == "liquid" else max(34, min(44, ((r.bottom - r.top - 8) / s - 190) / 9))
    first = 113 if style == "liquid" else 150
    for i in range(10):
        y = first + i * stride
        u.SetCursorPos(int(r.left + 100 * s), int(r.top + y * s)); time.sleep(.15); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
        over = (int((r.left + r.right) / 2 + 100 * s), int((r.top + r.bottom) / 2)); away = (r.right + 30, r.top + 30)
        time.sleep(4 if i == 1 else 1.1)
        def shot(name):
            u.SetCursorPos(*away); time.sleep(.55); out[i, name] = grab()
        shot("top")
        u.SetCursorPos(*over); time.sleep(.1)
        for _ in range(3): wheel(-1); time.sleep(.03)
        time.sleep(.6); shot("3 down")
        u.SetCursorPos(*over); time.sleep(.1)
        if i == 1 and moving:
            for n in range(40):
                wheel(-1 if n < 24 else 1); time.sleep(.03)
                if n % 5 == 4: film.append(grab())
            time.sleep(.6)
        if i == 1:
            for _ in range(60): wheel(1); time.sleep(.005)
            time.sleep(.8)
            for stop in range(9):
                for _ in range(4): wheel(-1); time.sleep(.02)
                time.sleep(1.2); shot(f"stop {stop}"); u.SetCursorPos(*over); time.sleep(.1)
        for _ in range(40): wheel(-1); time.sleep(.005)
        time.sleep(.8); shot("end")
        u.SetCursorPos(*over); time.sleep(.1)
        for _ in range(2): wheel(1); time.sleep(.03)
        time.sleep(.6); shot("back up")
    assert p.poll() is None, "closed by itself"
    p.kill(); p.wait(); time.sleep(1)
    return out, film
def pic(name, im):
    b = io.BytesIO(); im.save(b, "JPEG", quality=70); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name, t[i:i + 4000])
a, _ = run(os.path.abspath(folder + "/before.exe"), False); b, film = run(os.path.abspath(folder + "/after.exe"), True)
bad = []
for key in a:
    d = np.abs(np.asarray(a[key]).astype(np.int16) - np.asarray(b[key])).max(2)
    ys, xs = np.nonzero(d > 6)
    where = f"{xs.min()},{ys.min()} to {xs.max()},{ys.max()}" if len(xs) else "-"
    print(f"LOOK {style} {'dark' if dark else 'light'} page {key[0]} {key[1]:8} largest {d.max():3} over 6: {len(xs):6} {where}")
    if len(xs): bad.append((len(xs), key))
bad.sort(reverse=True)
small = lambda im, w: im.resize((w, im.height * w // im.width), Image.LANCZOS)
def sheet(ims, across):
    w, h = ims[0].size; o = Image.new("RGB", (w * across, h * -(-len(ims) // across)))
    for i, im in enumerate(ims): o.paste(im, (i % across * w, i // across * h))
    return o
tag = f"{style}-{'dark' if dark else 'light'}"
if bad: pic(tag + "-differ", sheet([small(im, 760) for _, key in bad[:3] for im in (a[key], b[key])], 2))
pic(tag + "-moving", sheet([small(im, 640) for im in film], 2))
