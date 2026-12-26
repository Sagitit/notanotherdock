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
def sh(n, lines):
    by = {}
    for l in lines:
        a = l.split()
        by.setdefault(a[1], []).append(int(float(a[2])) if len(a) > 2 else 0)
    out = []
    for k_, v in sorted(by.items()):
        s = sorted(v)
        if k_ in ("draw", "layout"): out.append(f"{k_} n={len(v)} median={s[len(s)//2]/1000:.1f}ms p95={s[int(len(s)*.95)]/1000:.1f}ms max={s[-1]/1000:.1f}ms")
        else: out.append(f"{k_} n={len(v)}")
    d = [int(l.split()[0]) for l in lines if l.split()[1] == "draw"]
    g = sorted((b - a) / 1000 for a, b in zip(d, d[1:]) if b - a < 200000)
    if g: out.append(f"gap-between-pictures median={g[len(g)//2]:.1f}ms p95={g[int(len(g)*.95)]:.1f}ms max={g[-1]:.1f}ms")
    print("Z STAT", n, "|", " | ".join(out), flush=True)
def perf_lines():
    try: return open(r"D:\perf.txt").read().split("\n")[:-1]
    except FileNotFoundError: return []
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
def glide(a, b, secs, grab):
    n = max(2, int(secs * 125)); t0 = time.time()
    for i in range(1, n + 1):
        move((a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n))
        if grab: rec(.008)
        else:
            while time.time() - t0 < i * secs / n: time.sleep(.001)
def pull(spot_name, path, grab, label=None, measure=None):
    before = len(perf_lines())
    a = spot(spot_name); move(a); time.sleep(.3); down(); at_ = a
    for dx, dy, secs in path:
        to = (a[0] + dx, a[1] + dy); glide(at_, to, secs, grab); at_ = to
        if grab: rec(.15)
        else: time.sleep(.15)
    up()
    if grab: rec(.8)
    else: time.sleep(.8)
    if measure: sh(measure, perf_lines()[before:])
paper()
for f in (r"D:\qs.txt", r"D:\spots.txt", r"D:\perf.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
    if os.path.exists(f): os.remove(f)
open(r"D:\song.txt", "w").write("x")
def run(recording, grab, which):
    global R
    for f in (r"D:\qs.txt", r"D:\spots.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
        if os.path.exists(f): os.remove(f)
    p = start(which, r"D:\out\dock" + which + str(int(recording)), weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False,
        background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=False, show_in_recordings=recording, magnification=1.0, auto_hide=False, show_running_apps=False)
    try:
        spots = read(r"D:\spots.txt")
        for z, at_ in sorted(spots.items()):
            move(at_); time.sleep(.8); click(); time.sleep(2.5)
            if os.path.exists(r"D:\qs.txt"): break
        x = read(r"D:\qs.txt")["edit"][0]; R = (x - 300, 1080 - 900, x + 320, 1080)
        press_("edit", 1.5)
        tag = which + ("-shown" if recording else "-hidden")
        # Back and forth across the point where it changes size, then there and back.
        pull("g:t:Bluetooth", [(0, 50, .6), (3, 62, .4), (0, 30, .4), (0, 62, .4), (0, 0, .5), (0, 90, .5), (0, 0, .5)], grab, measure=tag + "-resize-down")
        if grab: still(tag + "-after-resize-down")
        pull("g:t:Snip", [(80, 0, .5), (30, 0, .4), (55, 0, .4), (30, 0, .4), (80, 80, .5), (0, 0, .7)], grab, measure=tag + "-resize-corner")
        if grab: still(tag + "-after-resize-corner")
        pull("g:t:Wifi", [(0, 90, .6)], grab, measure=tag + "-grow-and-keep")
        if grab: still(tag + "-kept")
        pull("g:t:Wifi", [(-60, -90, .6)], grab, measure=tag + "-shrink-back")
        if grab: still(tag + "-back")
        pull("t:Mute", [(-190, 0, .7), (0, 0, .4), (330, 0, .9), (150, -260, .8), (0, 0, .7)], grab, measure=tag + "-drag-over-edges")
        if grab:
            still(tag + "-after-drag")
            a = spot("t:Mute"); move(a); time.sleep(.3); down(); glide(a, (30, 500), .8, False); time.sleep(.5); send(tag + "-held-far-left", ImageGrab.grab().resize((960, 540)))
            glide((30, 500), (1880, 40), 1.0, False); time.sleep(.5); send(tag + "-held-top-right", ImageGrab.grab().resize((960, 540)))
            glide((1880, 40), a, .8, False); up(); time.sleep(1.0)
        if grab:
            a = spot("t:Mute"); move(a); down(); glide(a, (a[0] - 200, a[1]), .5, False); time.sleep(.5); still("held-left")
            glide((a[0] - 200, a[1]), (a[0] + 260, a[1] - 250), .6, False); time.sleep(.5); still("held-up-right"); glide((a[0] + 260, a[1] - 250), a, .6, False); up(); time.sleep(.8)
    except Exception: traceback.print_exc()
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
def press_(n, secs):
    move(spot(n)); time.sleep(.3); click(); time.sleep(secs)
run(False, False, "after")
scene("drags", lambda: run(True, True, "after"))
# Every button's own movement, in liquid glass and in a Windows look.
open(r"D:\noact.txt", "w").write("x")
NAMES = ["Wifi", "Bluetooth", "Mute", "Hdr", "PowerMode", "DarkMode", "NightLight", "Snip", "Project", "Cast", "Accessibility", "LiveCaptions"]
IDS = ["wifi", "bluetooth", "mute", "hdr", "power-mode", "dark-mode", "night-light", "snip", "project", "cast", "accessibility", "live-captions"]
def icons(look, **more):
    global R
    for f in (r"D:\qs.txt", r"D:\spots.txt", cfgd + r"\quick-layout.txt"):
        if os.path.exists(f): os.remove(f)
    open(cfgd + r"\quick-tiles.txt", "w").write("\n".join(IDS) + "\n")
    p = start("after", r"D:\out\icons-" + look, weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False,
        glass_theme="dark", theme="dark", top_bar=False, show_in_recordings=True, magnification=1.0, auto_hide=False, show_running_apps=False, **more)
    try:
        for z, at_ in sorted(read(r"D:\spots.txt").items()):
            move(at_); time.sleep(.8); click(); time.sleep(2.5)
            if os.path.exists(r"D:\qs.txt"): break
        time.sleep(1)
        s = read(r"D:\qs.txt"); xs = [v[0] for k_, v in s.items()]; ys = [v[1] for k_, v in s.items()]
        R = (max(0, min(xs) - 90), max(0, min(ys) - 70), min(1920, max(xs) + 90), min(1080, max(ys) + 40))
        still(look + "-all")
        for n in NAMES + ["volume"]:
            key = n if n == "volume" else "t:" + n
            if key not in read(r"D:\qs.txt"): print("Z STAT", look, "no", n, flush=True); continue
            x, y = spot(key); move((x, y)); time.sleep(.5); rec(.2); click(); move((x, y)); rec(1.0)
        clip("icons-" + look)
    except Exception: traceback.print_exc()
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
icons("glass", background_color="liquid", liquid_dark=9.0)
icons("windows", background_color="acrylic")
logs(r"D:\out\dockafter1")
