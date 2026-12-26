# TEMPORARY: films resizing and the click movements in Quick Settings.
from common import *
import traceback
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
def read(f):
    out = {}
    try:
        for l in open(f, errors="replace"):
            a = l.strip().split("|")
            if len(a) == 3: out[a[0]] = (int(a[1]), int(a[2]))
    except FileNotFoundError: pass
    return out
def spot(n):
    s = read(r"D:\qs.txt")
    if n not in s: raise RuntimeError(f"{n} not in {list(s)}")
    return s[n]
def move(p): u.SetCursorPos(int(p[0]), int(p[1]))
def click(): u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
def rclick(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0)
R = (1920 - 340, 0, 1920, 760)
frames = []
def rec(secs):
    t0 = time.time()
    while time.time() - t0 < secs:
        frames.append((time.time(), ImageGrab.grab(R))); time.sleep(.004)
def press(n, secs=1.0, label=None):
    move(spot(n)); rec(.25); click(); rec(secs)
def pull(n, to, secs=.6):
    a = spot(n); move(a); rec(.25); u.mouse_event(2, 0, 0, 0, 0)
    b = (a[0] + to[0], a[1] + to[1])
    for i in range(1, 16):
        move((a[0] + to[0] * i / 15, a[1] + to[1] * i / 15)); rec(.035)
    rec(.5); u.mouse_event(4, 0, 0, 0, 0); rec(secs)
def still(n):
    img = ImageGrab.grab(R); send(n, img)
    print("Z STAT", n, {k_: v for k_, v in read(r"D:\qs.txt").items()}, flush=True)
    try: print("Z STAT", n, "layout", open(cfgd + r"\quick-layout.txt").read().replace("\n", "; "), "tiles", open(cfgd + r"\quick-tiles.txt").read().replace("\n", " "), flush=True)
    except FileNotFoundError: print("Z STAT", n, "nothing saved yet", flush=True)
def clip(name):
    global frames
    if not frames: return
    t0 = frames[0][0]; kept, last = [], -1
    for t, f in frames:
        if t - t0 >= last + .0333: kept.append((t - t0, f)); last = t - t0
    small_ = [f for _, f in kept]
    durations = [max(20, int((kept[i + 1][0] - kept[i][0]) * 1000)) for i in range(len(kept) - 1)] + [400]
    b = io.BytesIO(); small_[0].save(b, "WEBP", save_all=True, append_images=small_[1:], duration=durations, quality=72, method=3)
    s = base64.b64encode(b.getvalue()).decode()
    print("Z STAT", name, len(frames), "grabbed", len(kept), "kept", len(s), "chars", flush=True)
    for i in range(0, len(s), 4000): print("Z CLIP", name, s[i:i + 4000], flush=True)
    frames = []
def paper():
    # A warm, softly folded wallpaper like the one in the reference pictures.
    import math
    w, h = 480, 270; im = Image.new("RGB", (w, h)); px = im.load()
    for y in range(h):
        for x in range(w):
            t = (x * .8 + y) / 90; v = .5 + .5 * math.sin(t + 1.6 * math.sin(x / 95 - y / 60)); v = v ** 1.6
            px[x, y] = (int(78 + 130 * v), int(68 + 132 * v), int(62 + 128 * v))
    im = im.resize((1920, 1080), Image.BICUBIC); f = r"D:\paper.bmp"; im.save(f)
    u.SystemParametersInfoW(20, 0, f, 3); time.sleep(1.5)
def scene(name, fn):
    try: fn()
    except Exception: traceback.print_exc()
    clip(name)
paper()
for f in (r"D:\qs.txt", r"D:\bar.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
    if os.path.exists(f): os.remove(f)
open(r"D:\song.txt", "w").write("x")
p = start("after", r"D:\out\qs", weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False,
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=True, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=False)
def open_panel():
    move(read(r"D:\bar.txt")["controls"]); time.sleep(.6); click(); time.sleep(2)
def clicks():
    open_panel(); still("closed-look")
    press("t:Wifi"); press("t:Wifi", 1.3); press("t:Bluetooth"); press("t:Bluetooth"); press("t:Mute"); press("t:Mute")
    press("media1"); press("media1"); press("media2"); press("media0"); press("volume"); press("volume")
    press("t:DarkMode", 1.4); press("t:DarkMode", 1.4)
def on():
    if "spare0" not in read(r"D:\qs.txt"): press("edit", 1.0)
def editmode():
    open_panel()
    for n in (1.0, 1.0, 1.0, .16, .16, .16, .16, 1.0): press("edit", n)
    on(); press("t:Snip", 1.0); press("spare0", 1.0); press("edit", 1.2)
    try: print("Z STAT edit-frames", open(r"D:\edit.txt").read().replace("\n", "; "), flush=True)
    except FileNotFoundError: print("Z STAT edit-frames none")
    move((900, 500)); click(); time.sleep(1.5)
def resizing():
    press("edit", 1.2); still("editing")
    pull("g:t:Snip", (76, 0)); still("snip-medium")
    pull("g:t:Snip", (0, 76)); still("snip-large")
    pull("g:t:Snip", (-76, -76)); still("snip-small")
    pull("g:t:Wifi", (0, 76)); still("wifi-large")
    pull("g:t:Wifi", (-76, -76)); still("wifi-small")
    pull("g:t:Wifi", (80, 0)); still("wifi-medium")
    pull("g:playing", (30, 0)); still("playing-wide")
    pull("g:playing", (-90, 0)); still("playing-large")
    pull("g:playing", (0, -76)); still("playing-medium")
    pull("g:playing", (0, 76)); still("playing-back")
def arranging():
    move(spot("t:DarkMode")); rec(.2); rclick(); rec(1.2); still("size-menu")
    u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); rec(.8)
    press("playing", 1.0); still("playing-removed"); press("spare0", 1.0); still("playing-added")
    a, b = spot("t:Bluetooth"), spot("t:Mute"); pull("t:Bluetooth", (b[0] - a[0], b[1] - a[1])); still("moved")
    pull("g:t:Bluetooth", (0, 76)); still("kept-large")
    press("edit", 1.2); still("done")
    move((900, 500)); click(); time.sleep(1.5); open_panel(); still("reopened")
for n, fn in [("editmode", editmode), ("clicks", clicks), ("resizing", resizing), ("arranging", arranging)]: scene(n, fn)
print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True)
# The Windows look: the same clicks.
time.sleep(2)
for f in (r"D:\qs.txt", r"D:\spots.txt"):
    if os.path.exists(f): os.remove(f)
p = start("after", r"D:\out\win", weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False,
    background_color="acrylic", theme="dark", top_bar=False, show_in_recordings=True, magnification=1.0, auto_hide=False, show_running_apps=False)
def windows():
    global R
    spots = read(r"D:\spots.txt"); print("Z STAT spots", spots, flush=True)
    for z, at_ in sorted(spots.items()):
        move(at_); time.sleep(.8); click(); time.sleep(2.5)
        if os.path.exists(r"D:\qs.txt"): break
    if not os.path.exists(r"D:\qs.txt"):
        send("windows-fail", ImageGrab.grab()); return
    q = rect_of()
    R = (q[0] - 10, q[1] - 10, q[2] + 10, q[3] + 10); still("windows-look")
    press("t:Wifi"); press("t:Wifi"); press("t:Mute"); press("t:Mute"); press("volume"); press("volume"); press("t:DarkMode", 1.4); press("t:DarkMode", 1.4)
    press("edit", 1.0); press("edit", 1.0); press("edit", .16); press("edit", 1.0)
def rect_of():
    u.FindWindowW.restype = H; h = u.FindWindowW("HarborDockQuickSettings", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return r.left, r.top, r.right, r.bottom
scene("windows", windows)
print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True)
logs(r"D:\out\qs")
# Liquid glass again, grown up from the dock (no bar at the top): Edit Controls, adding, removing.
time.sleep(2)
for f in (r"D:\qs.txt", r"D:\spots.txt", r"D:\edit.txt"):
    if os.path.exists(f): os.remove(f)
p = start("after", r"D:\out\dock", weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False,
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=False, show_in_recordings=True, magnification=1.0, auto_hide=False, show_running_apps=False)
def docked():
    global R
    spots = read(r"D:\spots.txt")
    for z, at_ in sorted(spots.items()):
        move(at_); time.sleep(.8); click(); time.sleep(2.5)
        if os.path.exists(r"D:\qs.txt"): break
    if not os.path.exists(r"D:\qs.txt"):
        send("docked-fail", ImageGrab.grab()); return
    x = read(r"D:\qs.txt")["edit"][0]; R = (x - 230, 1080 - 900, x + 250, 1080); still("docked")
    for n in (1.0, 1.0, .16, .16, .16, 1.0): press("edit", n)
    still("docked-editing")
    on(); press("t:Snip", 1.0); press("spare0", 1.0); press("t:Wifi", 1.0); press("spare0", 1.0); press("edit", 1.2)
    print("Z STAT docked-frames", open(r"D:\edit.txt").read().replace("\n", "; "), flush=True)
scene("docked", docked)
print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True)
