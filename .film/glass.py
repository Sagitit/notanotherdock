# TEMPORARY: one material, the same from the first picture, over stripes with the bend at 3.
from common import *
u.FindWindowW.restype = H
import common; common.TEST = "1"
im = Image.new("RGB", (1920, 1080), (24, 40, 90)); d = ImageDraw.Draw(im)
cols = [(230, 60, 60), (245, 200, 40), (50, 180, 90), (60, 130, 240), (240, 240, 240), (150, 60, 200)]
for i in range(-60, 100):
    d.polygon([(i * 44, 0), (i * 44 + 20, 0), (i * 44 + 20 - 620, 1080), (i * 44 - 620, 1080)], fill=cols[i % len(cols)])
im.save(r"D:\stripes.bmp")
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def key(c): u.keybd_event(c, 0, 0, 0); u.keybd_event(c, 0, 2, 0)
def esc(): key(27); time.sleep(.8)
def openpanel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): return True
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): esc()
    return False
def film(box, act, secs=1.3):
    frames = []; done = threading.Event()
    def watch():
        while not done.is_set():
            frames.append((time.time(), ImageGrab.grab(box).convert("RGB")))
    t = threading.Thread(target=watch); t.start(); time.sleep(.25)
    t0 = time.time(); act(); time.sleep(secs); done.set(); t.join()
    return t0, frames
def strip(name, t0, frames, cols=4, n=16, scale=.5):
    # The first pictures that differ from the one before the action, then the last.
    before = frames[0][1]
    changed = [i for i, (_, f) in enumerate(frames) if ImageChops.difference(f, before).getbbox()]
    if not changed: print("Z STAT", name, "nothing changed"); return
    pick = [f for f in frames[max(changed[0] - 1, 0):]][:n - 1] + [frames[-1]]
    w, h = frames[0][1].size
    sheet = Image.new("RGB", (cols * (w + 6), ((len(pick) + cols - 1) // cols) * (h + 6)), (255, 0, 255))
    for i, (tm, f) in enumerate(pick): sheet.paste(f, ((i % cols) * (w + 6), (i // cols) * (h + 6)))
    print("Z STAT", name, "frames", len(pick), "ms", [int((tm - t0) * 1000) for tm, _ in pick])
    send(name, sheet.resize((int(sheet.width * scale), int(sheet.height * scale))))
DOCK = (300, 900, 1620, 1080)
MENU = (560, 640, 1040, 1000)
# The sliders as in the person's last video (2.0 blur, no tint, no edge highlight, colour 1.6).
HIS = dict(liquid_blur=2.0, liquid_dark=0.0, liquid_rim=0.0, liquid_vivid=1.6)
def opts(**more):
    return dict(dict(HIS, background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, liquid_follow=False, liquid_bend=40.0, search_shortcut="alt_space", liquid_widgets="glass", show_running_apps=True), **more)
def menu():
    u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0)
def search():
    u.keybd_event(18, 0, 0, 0); key(32); u.keybd_event(18, 0, 2, 0)
# (The last: over an ordinary wallpaper, for the side by side picture.)
runs = [r for r in (("before", 40.0, "stripes"), ("full", 40.0, "stripes"), ("full", 3.0, "stripes"), ("full", 24.0, "stripes"), ("full", 40.0, "wall")) if os.path.exists(rf"D:\run\{r[0]}\dockhunt.exe")]
for which, bend, paper in runs:
    u.SystemParametersInfoW(20, 0, rf"D:\{paper}.bmp", 3); time.sleep(1.5)
    p = start(which, rf"D:\out\gl{which}", **opts(liquid_bend=bend))
    tag = f"{which}{int(bend)}" + ("wall" if paper == "wall" else "")
    u.SetCursorPos(960, 300); time.sleep(1.5)
    dock = ImageGrab.grab(DOCK).convert("RGB"); send(f"rest-{tag}", dock)
    # An app that isn't pinned opens: the dock widens.
    cmd = "import tkinter as t; r=t.Tk(); r.geometry('300x200+200+100'); r.title('Stripes'); r.mainloop()"
    w = []
    t0, fr = film(DOCK, lambda: w.append(subprocess.Popen(["python", "-c", cmd])), 3.0)
    strip(f"open-{tag}", t0, fr, cols=2, n=20)
    time.sleep(1); w[0].kill(); time.sleep(2)
    # A right-click menu opening, picture by picture.
    u.SetCursorPos(760, 1040); time.sleep(1.2)
    t0, fr = film(MENU, menu)
    strip(f"menu-{tag}", t0, fr)
    shot_menu = ImageGrab.grab((480, 560, 1120, 1080)).convert("RGB"); esc(); esc()
    search(); time.sleep(2.0); shot_search = ImageGrab.grab((600, 480, 1320, 1080)).convert("RGB"); print("Z STAT", which, "search", seen("HarborDockSearch")); esc(); esc()
    u.SetCursorPos(960, 300); time.sleep(1)
    ok = openpanel("HarborDockQuickSettings"); u.SetCursorPos(500, 400); time.sleep(2)
    print("Z STAT", which, "control center", ok); shot_quick = ImageGrab.grab((1400, 40, 1920, 800)).convert("RGB"); esc()
    ok = openpanel("HarborDockCalendar"); u.SetCursorPos(500, 400); time.sleep(2)
    print("Z STAT", which, "notification center", ok); shot_note = ImageGrab.grab((1400, 40, 1920, 800)).convert("RGB"); esc()
    all_ = Image.new("RGB", (640 + 720 + 520 + 520 + 18, 1080 - 320), (255, 0, 255))
    x = 0
    for s in (shot_menu, shot_search, shot_quick, shot_note): all_.paste(s, (x, 0)); x += s.width + 6
    send(f"four-{tag}", all_ if paper == "wall" else all_.resize((all_.width * 2 // 3, all_.height * 2 // 3)))
    if bend == 40.0:
        r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r".film\measure-glass.ps1", "-Seconds", "6", "-Name", "dockhunt"], capture_output=True, text=True, errors="replace")
        for line in (r.stdout + r.stderr).splitlines()[:20]: print("Z STAT cost", which, line)
    logs(rf"D:\out\gl{which}"); stop(p)
