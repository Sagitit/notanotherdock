# Pictures of the dock and its windows in some languages; printed as base64 "Z PIC name data" lines.
import base64, ctypes, io, json, os, subprocess, sys, time, winreg
from ctypes import wintypes as wt
from PIL import Image, ImageGrab
exe = os.path.abspath(sys.argv[1])
u = ctypes.windll.user32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
u.FindWindowW.restype = wt.HWND
k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
for n in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, n, 0, winreg.REG_DWORD, 0)
folder = os.path.join(os.environ["APPDATA"], "HarborDock"); os.makedirs(folder, exist_ok=True)
def pic(name, im, width=1200):
    if im.width > width: im = im.resize((width, im.height * width // im.width), Image.LANCZOS)
    b = io.BytesIO(); im.save(b, "JPEG", quality=72); t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print("Z PIC", name, t[i:i + 4000], flush=True)
def click(x, y, right=False):
    u.SetCursorPos(x, y); time.sleep(.2)
    u.mouse_event(8 if right else 2, 0, 0, 0, 0); u.mouse_event(16 if right else 4, 0, 0, 0, 0)
for lang in sys.argv[2:]:
    json.dump({"language": lang, "background_color": "liquid"}, open(folder + "/config.json", "w"))
    open(folder + "/run-without-installing.txt", "w").write(exe); open(folder + "/setup-done", "w").write("1")
    p = subprocess.Popen([exe, "--settings"]); time.sleep(8)
    h = u.FindWindowW("HarborDockSettings", None); assert h, "no settings window"
    u.SetForegroundWindow(h); time.sleep(1)
    r = wt.RECT(); u.GetWindowRect(h, ctypes.byref(r))
    u.SetCursorPos(r.right + 40, r.top); time.sleep(1)
    print("Z window", lang, r.left, r.top, r.right, r.bottom, hex(u.GetWindowLongPtrW(h, -20)))
    pic(lang + "-screen", ImageGrab.grab(), 1400)
    pic(lang + "-settings", ImageGrab.grab((r.left, r.top, r.right, r.bottom)))
    assert p.poll() is None, "closed by itself"
    p.kill(); p.wait(); time.sleep(1)
