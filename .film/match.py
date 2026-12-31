# TEMPORARY: the top bar over maximized windows.
import ctypes as C, base64, io, json, os, subprocess, sys, time, traceback
from PIL import Image, ImageDraw, ImageGrab
import numpy as np, psutil, faulthandler
sys.stdout.reconfigure(line_buffering=True)
def step(*a): print("STEP", time.strftime("%H:%M:%S"), *a, flush=True)
# Whatever hangs is named, and the run still ends with its log.
faulthandler.dump_traceback_later(360, exit=True, file=sys.stdout)
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4)); dwm = C.WinDLL("dwmapi")
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(2)
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
yy, xx = np.mgrid[:1080, :1920]; k = xx / 1920
wall = np.stack([40 + 60 * k, 35 + 20 * k, 90 + 50 * (1 - k)], -1).astype("uint8")
Image.fromarray(wall).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
def theme(name):
    import winreg
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    for v in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, v, 0, winreg.REG_DWORD, int(name == "light"))
exe, ver = sys.argv[1], sys.argv[2]
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
base.update(hide_taskbar=True, status_area=True, window_previews=False, glass_theme="dark", theme="dark", show_in_recordings=False, move_hint_seen=True, top_bar=True, weather=True, resources=True, weather_city="Amman", background_color="liquid", liquid_widgets="glass")
def config(**more): json.dump({**base, **more}, open(cfgd + r"\config.json", "w"))
config(); theme("dark")
open(cfgd + r"\run-without-installing.txt", "w").write(os.path.abspath(exe)); open(cfgd + r"\setup-done", "w").write("1")
def put(name, im, q=92):
    step("put", name); b = io.BytesIO(); im.convert("RGB").save(b, "JPEG", quality=q, subsampling=0); s = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(s), 4000): print("ZPIC", f"{ver}-{name}", i // 4000, s[i:i + 4000], flush=True)
def top(): return ImageGrab.grab((0, 0, 1920, 130))
def film(name, act, secs=1.2):
    out, t0 = [], time.time(); act()
    while time.time() - t0 < secs: out.append((time.time() - t0, ImageGrab.grab((0, 0, 1920, 70))))
    out = out[:: max(1, len(out) // 14)][:14]
    im = Image.new("RGB", (960, 47 * len(out)), "white"); d = ImageDraw.Draw(im)
    for i, (t, a) in enumerate(out):
        im.paste(a.resize((960, 35), Image.LANCZOS), (0, i * 47 + 12)); d.text((2, i * 47), f"{t * 1000:.0f} ms", fill="black")
    put(name, im)

# A window of our own with any colours along its top: no title bar, but maximizable as apps with their own are.
import tkinter as tk
root = tk.Tk(); root.withdraw()
def hwnd_of(w):
    w.update(); return u.GetAncestor(H(w.winfo_id()), 2)
def own(kind):
    w = tk.Toplevel(root); w.title(kind); c = tk.Canvas(w, highlightthickness=0, bd=0); c.pack(fill="both", expand=True)
    if kind == "solid":   # as a game library's: one dark colour, menus and tabs in it
        c.configure(bg="#1b1f26"); c.create_text(70, 18, text="Store   Library   Community", fill="#c6d4df", anchor="w", font=("Segoe UI", 12))
        c.create_rectangle(1700, 6, 1746, 30, fill="#4c9be8", width=0)
    elif kind == "seethrough":   # as a browser over a blurred backdrop: shades across
        for x in range(0, 1920, 4):
            t = x / 1920; c.create_rectangle(x, 0, x + 4, 1080, width=0, fill="#%02x%02x%02x" % (int(44 + 30 * np.sin(t * 5) ** 2), int(40 + 22 * t), int(92 - 24 * t)))
        c.create_rectangle(240, 12, 1600, 46, fill="#4a4670", width=0); c.create_text(280, 29, text="www.example.com/watch", fill="#e8e6f5", anchor="w", font=("Segoe UI", 11))
    else:
        c.configure(bg="#f3f3f3"); c.create_text(40, 18, text="File   Edit   View", fill="#1b1b1b", anchor="w", font=("Segoe UI", 12))
    w.geometry("900x600+300+200"); h = hwnd_of(w)
    st = u.GetWindowLongW(H(h), -16); u.SetWindowLongW(H(h), -16, (st & ~0x00C00000 & ~0x00040000) | 0x00020000 | 0x00010000)
    u.SetWindowPos(H(h), None, 0, 0, 0, 0, 0x27); return w, h
def pump(secs):
    step("pump", sys._getframe(1).f_lineno); t = time.time()
    while time.time() - t < secs: root.update(); time.sleep(.01)
def front(h):
    u.keybd_event(0xE8, 0, 0, 0); u.keybd_event(0xE8, 0, 2, 0); u.SetForegroundWindow(H(h))

# Such a window maximized would cover the whole screen: instead it's put where apps with their own title bar maximize to.
def fill(h):
    r = (C.c_long * 4)(); u.SystemParametersInfoW(0x30, 0, r, 0); print("work", list(r)); u.ShowWindow(H(h), 9); u.SetWindowPos(H(h), None, r[0], r[1], r[2] - r[0], r[3] - r[1], 0x24)
def unfill(h): u.SetWindowPos(H(h), None, 300, 200, 900, 600, 0x24)
p = subprocess.Popen([exe], env=dict(os.environ, HARBOR_LIQUID_TEST="1")); u.SetCursorPos(960, 500); pump(14)
try:
    put("desktop", top())
    wins = {}
    for kind in ("solid", "seethrough", "light"):
        w, h = own(kind); wins[kind] = (w, h); front(h); pump(.6)
        fill(h); front(h); pump(2.5); put(kind, top())
        put(kind + "-ends", Image.fromarray(np.vstack([np.asarray(top().crop((0, 0, 480, 80))), np.asarray(top().crop((1440, 0, 1920, 80)))])).resize((960, 320), Image.NEAREST))
        unfill(h); pump(1.5); put(kind + "-restored", top()); u.ShowWindow(H(h), 6); pump(.8)
    # Real apps.
    for name, cmd in (("explorer", ["explorer.exe", r"C:\Windows"]), ("edge", [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "--new-window", "--no-first-run", "about:blank"]), ("notepad", ["notepad.exe"])):
        try:
            before = set(); u.EnumWindows(EP(lambda h, _: before.add(h) or True), None)
            subprocess.Popen(cmd); pump(8); h = u.GetForegroundWindow(); u.ShowWindow(H(h), 3); pump(3); put(name, top()); u.ShowWindow(H(h), 6); pump(1)
        except Exception: traceback.print_exc()
    # The changes, as they happen.
    w, h = wins["solid"]; u.ShowWindow(H(h), 9); unfill(h); front(h); pump(1.5)
    film("maximizing", lambda: fill(h))
    film("restoring", lambda: unfill(h))
    fill(h); pump(2)
    # One maximized window to another.
    w2, h2 = wins["light"]; u.ShowWindow(H(h2), 9); front(h2); fill(h2); pump(2)
    film("switching", lambda: front(h))
    # Its colours change while it stays maximized (a tab, a theme).
    pump(1); wins["solid"][0].winfo_children()[0].configure(bg="#5a2430"); pump(2.2); put("changed", top())
    # A small window over it, then one reaching under the bar.
    f, hf = own("light"); front(hf); u.SetWindowPos(H(hf), None, 500, 31, 500, 300, 0x20); pump(2); put("small-window-at-the-top", top())
    u.SetWindowPos(H(hf), None, 500, 8, 500, 300, 0x20); pump(2); put("window-under-the-bar", top()); f.destroy(); pump(1.5)
    # What it costs: a minute of one window maximized, against the bare desktop.
    def cost(label):
        ps = psutil.Process(p.pid); d = [q for q in psutil.process_iter(["name"]) if q.info["name"] == "dwm.exe"]
        a = sum(ps.cpu_times()[:2]); b = sum(sum(q.cpu_times()[:2]) for q in d); pump(30)
        print("COST", ver, label, "dock %.2f%% of a core, dwm %.2f%%" % ((sum(ps.cpu_times()[:2]) - a) / .3, (sum(sum(q.cpu_times()[:2]) for q in d) - b) / .3), flush=True)
    front(h); fill(h); pump(3); cost("maximized"); u.ShowWindow(H(h), 6); pump(3); cost("desktop")
    # Switched off, and light theme.
    fill(h); front(h); config(bar_match=False); pump(3); put("switched-off", top())
    config(); theme("light"); config(theme="light", glass_theme="light"); pump(3); put("light-theme-solid", top()); u.ShowWindow(H(h), 6); pump(2); put("light-theme-desktop", top())
except Exception: traceback.print_exc()
p.kill(); time.sleep(1)
log = os.path.join(os.environ["TEMP"], "HarborDock", "harbor-dock.log"); print(open(log, encoding="utf8", errors="replace").read()[-2500:])
