# TEMPORARY: films control center resizing and Settings rows.
from common import *
import traceback
exec(open(r".film\lib.py").read())
os.environ["DEVS"] = "Keyboard:76:0,MX Master:42:1,AirPods Pro:18:0"
L = dict(background_color="liquid", liquid_dark=9.0)
def look_of(n): return dict(L, liquid_widgets=n) if n in ("color", "glass") else dict(background_color="system", widget_style=n)
OFF = dict(weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False, now_playing=False)
def common_(**more): return dict(OFF, **dict(dict(glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, auto_hide=False, show_running_apps=False, stocks_scroll=False, widget_forms={}), **more))
def parts():
    try: return {a[0]: tuple(map(int, a[1:5])) for a in (l.strip().split("|") for l in open(r"D:\parts.txt")) if len(a) == 5}
    except FileNotFoundError: return {}
def hover():
    if os.path.exists(r"D:\parts.txt"): os.remove(r"D:\parts.txt")
    for i in range(60): u.SetCursorPos(100 + 25 * i, 1045); time.sleep(.012)
    time.sleep(.4); got = parts(); u.SetCursorPos(1700, 400); time.sleep(.8); return got
def cpu_(): pass
def spots_open():
    for f in (r"D:\qs.txt", r"D:\spots.txt"):
        if os.path.exists(f): os.remove(f)
def open_panel():
    time.sleep(5); hover()
    for z, at_ in sorted(read(r"D:\spots.txt").items()):
        move(at_); time.sleep(.8); click(); time.sleep(2.5)
        if os.path.exists(r"D:\qs.txt"): return
    raise RuntimeError("the panel didn't open")
def forget():
    for f in (cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt", r"D:\perf.txt"):
        if os.path.exists(f): os.remove(f)
# Liquid glass: resizing controls, with where each frame's time goes.
def resizes(tag, shown):
    global R
    spots_open(); forget()
    p = start("after", r"D:\out\rz" + tag, **common_(**dict(look_of("color"), show_in_recordings=shown, weather=True)))
    try:
        open_panel(); move(spot("edit")); time.sleep(.3); click(); time.sleep(1.5)
        x = spot("edit")[0]; R = (x - 300, 180, x + 320, 1080)
        for n, path in (("g:t:Bluetooth", [(0, 50, .6), (0, 0, .5), (0, 90, .5), (0, 0, .5)]), ("g:t:Snip", [(80, 0, .5), (0, 0, .5), (80, 80, .5), (0, 0, .7)]), ("g:t:Wifi", [(0, 90, .6), (0, 0, .6)])):
            pull(n, path, False, measure="rz" + tag + "-" + n[4:])
            time.sleep(.6)
        send("rz" + tag, ImageGrab.grab(R))
    except Exception: traceback.print_exc()
    stop(p)
resizes("-recorded", True)
# The same, watched: what the pictures look like while they glide.
def watched():
    global R
    spots_open(); forget()
    p = start("after", r"D:\out\rzseen", **common_(**dict(look_of("color"), show_in_recordings=True, weather=True)))
    try:
        open_panel(); move(spot("edit")); time.sleep(.3); click(); time.sleep(1.5)
        x = spot("edit")[0]; R = (x - 300, 180, x + 320, 1080)
        for n, path in (("g:t:Bluetooth", [(0, 90, .8), (0, 0, .8)]), ("g:t:Wifi", [(0, 90, .8), (0, 0, .8)]), ("g:t:Snip", [(80, 0, .8), (80, 80, .8), (0, 0, .8)])):
            pull(n, path, True); clip("seen-" + n[4:])
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
watched()
# Settings: the "Pick from" menu coming and going, the rows a switch hides and shows, and a
# dock menu to see it still feels quick.
def settings(look):
    global R
    for f in (r"D:\set.txt", r"D:\perf.txt"):
        if os.path.exists(f): os.remove(f)
    p = start("after", r"D:\out\set-" + look, **common_(**look_of(look)))
    try:
        subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\set-" + look, TMP=r"D:\out\set-" + look)); time.sleep(5)
        def spot_(k): return read(r"D:\set.txt")[k]
        move(spot_("nav9")); time.sleep(.3); click(); time.sleep(6)
        if "wp_from" not in read(r"D:\set.txt"): move(spot_("wp_daily")); time.sleep(.3); click(); time.sleep(1.5)
        x, y = spot_("wp_from"); R = (x - 420, y - 60, x + 140, y + 250)
        def esc(): u.keybd_event(0x1B, 0, 0, 0); u.keybd_event(0x1B, 0, 2, 0)
        move((x, y)); time.sleep(3.0); rec(.15); click(); rec(.6); clip(f"set-{look}-open")
        time.sleep(3.0); rec(.15); esc(); rec(.6); clip(f"set-{look}-close")
        x, y = spot_("wp_daily"); R = (x - 820, y - 90, x + 120, y + 330)
        move((x, y)); time.sleep(1.0); rec(.15); click(); rec(.7); clip(f"rows-{look}-off")
        send(f"rows-{look}-off-end", ImageGrab.grab(R))
        time.sleep(1.0); rec(.15); click(); rec(.7); clip(f"rows-{look}-on")
        send(f"rows-{look}-on-end", ImageGrab.grab(R))
        try: steps = [l for l in open(r"D:\perf.txt").read().split("\n") if " step " in l]
        except FileNotFoundError: steps = []
        print("Z STAT", "steps-" + look, len(steps), "|", " ; ".join(f"{l.split()[0]}:{l.split()[2]}" for l in steps)[:4000], flush=True)
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
settings("color")
logs(r"D:\out\dockafter1")
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
