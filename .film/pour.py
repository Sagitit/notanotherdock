import shutil
from common import *
open("page.py", "w").write('''import tkinter as tk
r = tk.Tk(); r.title("Film"); r.geometry("900x560+500+150"); r.configure(bg="#fafafc")
c = tk.Canvas(r, bg="#fafafc", highlightthickness=0); c.pack(fill="both", expand=True)
def draw(e):
    c.delete("all"); w, h = e.width, e.height
    c.create_rectangle(0, 0, w // 5, h, fill="#2f6fde", outline=""); c.create_rectangle(w - w // 4, h // 2, w - 30, h - 30, fill="#e08a3c", outline="")
    for i in range(h // 30): c.create_text(w // 5 + 30, 20 + i * 30, anchor="nw", text="Every row of this page flows into its icon.", font=("Segoe UI", 12), fill="#334")
c.bind("<Configure>", draw); r.mainloop()''')
exe = os.path.join(os.path.dirname(sys.executable), "filmpage.exe"); shutil.copy(sys.executable, exe)
subprocess.Popen([exe, "page.py"], creationflags=0x08000000); win = None
while not win: time.sleep(.2); win = u.FindWindowW(None, "Film")
import common
base.update(clock_seconds=False, resources=False, now_playing=False, weather=False, status_area=True, magnification=1.0, show_running_apps=True, lamp_speed=25, anim_speed=25,
  liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=False)
def grab(peek, box):
    if peek: open(r"D:\peek", "w").close(); time.sleep(.045)
    g = ImageGrab.grab(box, include_layered_windows=True).convert("RGB")
    if peek:
        os.remove(r"D:\peek"); time.sleep(.1)
    return g
def shoot(act, peek, box):
    fr = []; threading.Timer(.1, act).start(); t0 = time.time()
    while time.time() - t0 < SECS: t = time.time() - t0; fr.append((t, grab(peek, box)))
    return fr
SECS = 8.6
B = (560, 740, 1360, 1080)
def run(name, mode, box=B, big=False, **cfg):
    os.environ["POUR"] = mode; common.TEST = "0"; peek = cfg.get("background_color") == "liquid" and not cfg.get("show_in_recordings")
    if os.path.exists(r"D:\peek"): os.remove(r"D:\peek")
    out = rf"D:\out\{name}"; u.ShowWindow(H(win), 9); p = start("after", out, **cfg); rows = []
    u.ShowWindow(H(win), 3 if big else 9)
    if not big: u.MoveWindow(H(win), 520, 120, 900, 560, 1)
    u.SetForegroundWindow(H(win)); u.SetCursorPos(1910, 5); time.sleep(4)
    for way, act in (("min", lambda: u.ShowWindow(H(win), 6)), ("res", lambda: u.ShowWindow(H(win), 9))):
        fr = shoot(act, peek, box); print("Z STAT", name, way, len(fr), "iconic", u.IsIconic(H(win)))
        w, h = (box[2] - box[0]) // 2, (box[3] - box[1]) // 2; ts = [.3, 1.2, 2.2, 3, 3.6, 4.2, 5, 5.8, 6.6, 7.4]
        sh = Image.new("RGB", (5 * (w + 4), 2 * (h + 4))); d = ImageDraw.Draw(sh)
        for i, t in enumerate(ts):
            f = min(fr, key=lambda f: abs(f[0] - t)); x, y = i % 5 * (w + 4), i // 5 * (h + 4); sh.paste(f[1].resize((w, h), Image.LANCZOS), (x, y)); d.text((x + 4, y + 4), f"{f[0]:.2f}", fill=(255, 0, 0))
        send(f"{name}-{way}", sh); time.sleep(2)
    stop(p); [print("LOG", l) for f in glob.glob(out + r"\**\*.log", recursive=True) for l in open(f, errors="replace").read().splitlines()[-6:]]

import imageio_ffmpeg
def film(name, fr):
    ff = imageio_ffmpeg.get_ffmpeg_exe(); w, h = fr[0][1].size; p = subprocess.Popen([ff, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", "12", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "o.mp4"], stdin=subprocess.PIPE)
    n = 0
    for k in range(int(SECS * 12)):
        while n + 1 < len(fr) and fr[n + 1][0] <= k / 12: n += 1
        p.stdin.write(fr[n][1].tobytes())
    p.stdin.close(); p.wait(); t = base64.b64encode(open("o.mp4", "rb").read()).decode()
    for i in range(0, len(t), 4000): print("Z MP4", name, t[i:i + 4000], flush=True)
_s = s0 = shoot
def shoot(*a):
    fr = _s(*a); film(NAME + ("-res" if u.IsIconic(H(win)) == 0 else "-min"), fr); return fr
_r = run
def run(name, *a, **k):
    global NAME; NAME = name; _r(name, *a, **k)
L = dict(background_color="liquid", show_in_recordings=False); R = dict(background_color="liquid", show_in_recordings=True)
run("real-off", "off", **L); run("real-on", "on", **L); run("rec-off", "off", **R); run("rec-on", "on", **R)
run("acrylic-off", "off", show_in_recordings=True); run("acrylic-on", "on", show_in_recordings=True); run("big-on", "on", big=True, **R); run("big-off", "off", big=True, **R)
run("left-on", "on", box=(0, 200, 560, 880), dock_edge="left", **R); run("right-on", "on", box=(1360, 200, 1920, 880), dock_edge="right", **L)
run("hide-on", "on", big=True, smart_hide=True, **R)
