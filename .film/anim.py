# TEMPORARY: films the changed movements before and after, in every look, and counts processor time.
from common import *
from common import u, H
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
k.GetProcessTimes.argtypes = [H] + [C.c_void_p] * 4
def cpu(p):
    t = [C.c_ulonglong() for _ in range(4)]; k.GetProcessTimes(H(int(p._handle)), *[C.byref(x) for x in t]); return (t[2].value + t[3].value) / 1e7
frames = []; R = (0, 0, 10, 10)
def rec(secs):
    t0 = time.time()
    while time.time() - t0 < secs:
        frames.append((time.time(), ImageGrab.grab(R))); time.sleep(.004)
def clip(name):
    global frames
    if not frames: return
    t0 = frames[0][0]; kept, last = [], -1
    for t, f in frames:
        if t - t0 >= last + .0333: kept.append((t - t0, f)); last = t - t0
    imgs = [f for _, f in kept]
    d = [max(20, int((kept[i + 1][0] - kept[i][0]) * 1000)) for i in range(len(kept) - 1)] + [300]
    b = io.BytesIO(); imgs[0].save(b, "WEBP", save_all=True, append_images=imgs[1:], duration=d, quality=70, method=2)
    s = base64.b64encode(b.getvalue()).decode()
    print("Z STAT", name, "grabbed", len(frames), "kept", len(kept), len(s), flush=True)
    for i in range(0, len(s), 4000): print("Z CLIP", name, s[i:i + 4000], flush=True)
    frames = []
def spots(f):
    out = {}
    try:
        for l in open(f, errors="replace"):
            a = l.strip().split("|")
            if len(a) == 3: out[a[0]] = (int(a[1]), int(a[2]))
    except FileNotFoundError: pass
    return out
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
L = dict(background_color="liquid", liquid_dark=9.0)
LOOKS = {"liquid": L, "flyouts": dict(background_color="system", widget_style="flyouts"), "board": dict(background_color="system", widget_style="board"), "tiles": dict(background_color="system", widget_style="tiles")}
pins = base["pinned"][:5]
common_ = dict(glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, auto_hide=False, show_running_apps=True, pinned=pins, weather=True, resources=True, now_playing=False, stocks=False, battery_hub=False, claude_usage=False, codex_usage=False, desktop_widgets=[], status_area=True)
cfgf = cfgd + r"\config.json"
def write(c): json.dump(c, open(cfgf, "w"))
for which in ("before", "after"):
    for look, more in LOOKS.items():
        cfg = dict(base, **common_); cfg.update(more)
        for f in (r"D:\icons.txt", r"D:\bar.txt"):
            if os.path.exists(f): os.remove(f)
        p = start(which, rf"D:\out\{which}-{look}", **dict(common_, **more))
        try:
            time.sleep(4)
            a = cpu(p); time.sleep(8); print("Z STAT", which, look, "rest cpu %", round((cpu(p) - a) / 8 * 100, 2), flush=True)
            icons = spots(r"D:\icons.txt"); print("Z STAT icons", icons, flush=True)
            x, y = icons["Notepad"]; R = (x - 330, y - 110, x + 450, y + 45)
            used = cpu(p)
            # press and hold, let go (Notepad opens: bounce, running mark)
            u.SetCursorPos(x, y); time.sleep(.9); rec(.2); down(); rec(.6); up(); rec(1.6); clip(f"{which}-{look}-press")
            os.system("taskkill /F /IM notepad.exe >NUL 2>&1"); u.SetCursorPos(960, 300); time.sleep(2)
            # an app taken off the dock, and put back
            x, y = spots(r"D:\icons.txt")["Paint"]; R = (x - 420, y - 60, x + 420, y + 45)
            rec(.2); write(dict(cfg, pinned=pins[:3] + pins[4:])); rec(1.8); write(cfg); rec(1.6); clip(f"{which}-{look}-app")
            # a widget taken off, and put back
            W = ImageGrab.grab((0, 960, 1920, 1080)); send(f"{which}-{look}-dock", W)
            R = (200, 985, 1720, 1080); rec(.2); write(dict(cfg, weather=False)); rec(1.8); write(cfg); rec(1.6); clip(f"{which}-{look}-widget")
            # a desktop card comes and goes, and is pressed
            R = (150, 150, 700, 520); u.SetCursorPos(1200, 300)
            rec(.2); write(dict(cfg, desktop_widgets=["clock-small@250,230", "batteries-small@460,230"])); rec(2.0)
            write(dict(cfg, desktop_widgets=["clock-small@250,230"])); rec(1.6); write(cfg); rec(1.4); clip(f"{which}-{look}-card")
            print("Z STAT", which, look, "actions cpu s", round(cpu(p) - used, 2), flush=True)
        except Exception as e:
            import traceback; traceback.print_exc(); frames.clear()
        stop(p)
        # the top bar: a press on the quick settings button
        p = start(which, rf"D:\out\{which}-{look}-bar", **dict(common_, **dict(more, top_bar=True)))
        try:
            time.sleep(4); bar = spots(r"D:\bar.txt"); print("Z STAT bar", bar, flush=True)
            n = next(n for n in bar if "ontrol" in n or "uick" in n)
            x, y = bar[n]; R = (x - 260, 0, min(1920, x + 160), 44)
            u.SetCursorPos(x, 300); rec(.2); u.SetCursorPos(x, y); rec(.5); down(); rec(.5); up(); rec(.6); clip(f"{which}-{look}-bar")
        except Exception:
            import traceback; traceback.print_exc(); frames.clear()
        stop(p)
    logs(rf"D:\out\{which}-liquid")
