# TEMPORARY: films the genie. film.py <old.exe> <new.exe>
import base64, ctypes as C, ctypes.wintypes as W, glob, io, json, os, shutil, subprocess, sys, threading, time
from PIL import Image, ImageDraw, ImageFont, ImageGrab
import imageio_ffmpeg
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4)); H = C.c_void_p
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); print("was", dm.w, dm.h)
dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
SW, SH = u.GetSystemMetrics(0), u.GetSystemMetrics(1); print("screen", SW, SH, flush=True)
def font(s, b=False): return ImageFont.truetype(r"C:\Windows\Fonts\segoeui%s.ttf" % ("b" if b else ""), s)
wall = Image.linear_gradient("L").resize((SW, SH)); a = Image.new("RGB", (SW, SH), "#3b62c4"); b = Image.new("RGB", (SW, SH), "#7a5a8c")
Image.composite(b, a, wall).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
def page(w, h):
    im = Image.new("RGB", (w, h), "#fafafc"); d = ImageDraw.Draw(im); d.rectangle((0, 0, w // 5, h), fill="#e4e8f1")
    for i in range(h // 38): d.text((18, 20 + i * 38), f"Section {i + 1}", font=font(17), fill="#334")
    x = w // 5 + 34; d.text((x, 20), "Quarterly plan", font=font(32, True), fill="#223")
    d.rectangle((x, 80, w - 34, 86), fill="#2b579a")
    for i in range((h - 120) // 30): d.text((x, 104 + i * 30), ("Every row of this page flows into its icon. " * 5)[i % 9:][:int((w * .8 - 70) / 8.4)], font=font(17), fill="#445")
    d.rectangle((w - w // 4, h // 2, w - 34, h - 40), fill="#e08a3c"); return im
if not os.path.exists("page.png"): page(1920, 1080).save("page.png")
open("page.py", "w").write('''import sys, tkinter as tk
r = tk.Tk(); r.title("Film"); r.geometry("900x600+500+150")
from PIL import Image, ImageTk
im = Image.open("page.png"); l = tk.Label(r, bd=0); l.pack(fill="both", expand=True); last = [None]
def fit(e):
    if (e.width, e.height) != last[0]:
        last[0] = (e.width, e.height); l.im = ImageTk.PhotoImage(im.resize(last[0], Image.LANCZOS)); l.config(image=l.im)
l.bind("<Configure>", fit); r.mainloop()''')
exe = os.path.join(os.path.dirname(sys.executable), "filmpage.exe"); shutil.copy(sys.executable, exe)
subprocess.Popen([exe, "page.py"], creationflags=0x08000000)
u.FindWindowW.restype = H
def found(t):
    h = None
    while not h: time.sleep(.2); h = u.FindWindowW(None, t)
    return h
win = found("Film"); more = []
src = open("page.py").read()
for i, at in ((2, "700x460+80+60"), (3, "760x520+1100+90")):
    open(f"page{i}.py", "w").write(src.replace('title("Film")', f'title("Film{i}")').replace("900x600+500+150", at)); subprocess.Popen([exe, f"page{i}.py"], creationflags=0x08000000); more.append(found(f"Film{i}"))
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def windows():
    v = []; u.EnumWindows(EP(lambda h, _: v.append(h) or True), None); r = []
    for h in v:
        b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200); w = W.RECT(); u.GetWindowRect(H(h), C.byref(w))
        if u.IsWindowVisible(H(h)): r.append((h, b.value, (w.left, w.top, w.right, w.bottom)))
    return r
for h, c, r in windows():
    if "CASCADIA" in c or "Console" in c: u.ShowWindow(H(h), 0)
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def win_d(): key(0x5B, 0); time.sleep(.06); key(0x44, 0); key(0x44, 1); key(0x5B, 1)
def lamp(out): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
def shoot(name, secs):
    fr = []; t0 = time.time(); threading.Timer(.15, win_d).start()
    while time.time() - t0 < secs: fr.append((time.time() - t0, ImageGrab.grab(include_layered_windows=True).convert("RGB")))
    f = imageio_ffmpeg.get_ffmpeg_exe(); p = subprocess.Popen([f, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "1920x1080", "-r", "30", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "25", "o.mp4"], stdin=subprocess.PIPE)
    [p.stdin.write(i.tobytes()) for _, i in fr]; p.stdin.close(); p.wait()
    print(f"FILM {name} " + " ".join(f"{t*1000:.0f}" for t, _ in fr)); d = base64.b64encode(open("o.mp4", "rb").read()).decode()
    for i in range(0, len(d), 6000): print(f"B64 {name} {d[i:i+6000]}")
    print(name, "minimized", u.IsIconic(H(win)), flush=True)
only = os.environ.get("ONLY", "").split()
for tag, dock in (("new", sys.argv[1]),):
    for edge in ("bottom",):
        for speed in (25,):
            json.dump(dict(base, dock_edge=edge, hide_taskbar=False, lamp_speed=speed, anim_speed=speed), open(cfgd + r"\config.json", "w"))
            open(cfgd + r"\run-without-installing.txt", "w").write(dock); open(cfgd + r"\setup-done", "w").write("1")
            out = rf"D:\out\{tag}{edge}{speed}"; os.makedirs(out); u.ShowWindow(H(win), 9)
            p = subprocess.Popen([dock], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1")); time.sleep(8); print("windows", [w[1:] for w in windows()], flush=True)
            for sc, box in {"normal": (560, 150, 940, 640), "max": None}.items():
                if edge != "bottom" and sc != "normal": continue
                u.ShowWindow(H(win), 9); time.sleep(.5)
                if box: u.MoveWindow(H(win), *box, 1)
                else: u.ShowWindow(H(win), 3)
                u.SetCursorPos(SW - 5, 5); u.SetForegroundWindow(H(win)); time.sleep(4)
                for way in ("min", "res"):
                    if speed == 25: shoot(f"{tag}-{edge}-{sc}-{way}", 9.5)
                    else: win_d()
                    time.sleep(3)
            print(f"== {tag} {edge} {speed}, alive {p.poll() is None}"); print(lamp(out), flush=True); p.kill(); time.sleep(2)
