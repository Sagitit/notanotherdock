# TEMPORARY: pictures of the Wallpapers page on a real Windows desktop.
import base64, ctypes as C, ctypes.wintypes as W, glob, io, json, os, subprocess, time
from PIL import Image, ImageGrab
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4)); u.FindWindowW.restype = C.c_void_p
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
def resolution(w, h):
    dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = w, h, 0x180000
    print("resolution", w, h, u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(3)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; store = os.environ["LOCALAPPDATA"] + r"\HarborDock\wallpapers"
exe = os.path.abspath("dock.exe")
def send(name, img):
    b = io.BytesIO(); img.convert("RGB").save(b, "JPEG", quality=90); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name, t[i:i + 4000], flush=True)
def window():
    h = u.FindWindowW("HarborDockSettings", None); r = W.RECT(); u.GetWindowRect(C.c_void_p(h), C.byref(r)); return (r.left, r.top, r.right, r.bottom)
def shot(name): send(name, ImageGrab.grab(window()))
def click(x, y, wait=1.0):
    l, t = window()[:2]; u.SetCursorPos(l + x, t + y); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(wait)
def wheel(n, wait=2.5):
    l, t, r, b = window(); u.SetCursorPos((l + r) // 2 + 100, (t + b) // 2)
    for _ in range(abs(n)): u.mouse_event(0x800, 0, 0, C.c_uint(-120 & 0xFFFFFFFF if n > 0 else 120).value, 0); time.sleep(.05)
    time.sleep(wait)
def paper():
    b = C.create_unicode_buffer(600); u.SystemParametersInfoW(0x73, 600, b, 0); return b.value
def files():
    for f in sorted(glob.glob(store + r"\**\*", recursive=True)):
        if "thumbs" not in f and os.path.isfile(f): print("FILE", f[len(store):], os.path.getsize(f))
    print("thumbs", len(glob.glob(store + r"\thumbs\*")))
def run(tag, kind, w, h):
    resolution(w, h)
    os.makedirs(cfgd, exist_ok=True)
    json.dump(dict(background_color=kind, theme="dark", glass_theme="dark", hide_taskbar=True, smart_hide=False, auto_hide=False, top_bar=False), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
    p = subprocess.Popen([exe, "--settings"]); time.sleep(9)
    soft = kind == "liquid"
    print("window", tag, window())
    click(100, 149 if soft else 194, 0.15); shot(tag + "-1-first"); time.sleep(8); shot(tag + "-2-loaded")
    return p, soft
def stop(p):
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
    for f in glob.glob(cfgd + r"\*.log"): print("LOG", f, open(f, errors="replace").read()[-4000:])
