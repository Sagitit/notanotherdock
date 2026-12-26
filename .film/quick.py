# TEMPORARY: films widgets changing form as they're resized, a tile carried out of the Windows
# looks' panel, and the smallest dock.
from common import *
import traceback
exec(open(r".film\lib.py").read())
os.environ["DEVS"] = "Keyboard:76:0,MX Master:42:1,AirPods Pro:18:0"
L = dict(background_color="liquid", liquid_dark=9.0)
def look_of(n): return dict(L, liquid_widgets="color") if n == "color" else dict(background_color="system", widget_style=n)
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
for tag, shown in (("-recorded", True), ("-hidden", False)): resizes(tag, shown)
# A tile carried out of each Windows look's panel.
def carry(look):
    global R
    spots_open(); forget()
    p = start("after", r"D:\out\carry-" + look, **common_(**dict(look_of(look), weather=True)))
    try:
        open_panel(); move(spot("edit")); time.sleep(.3); click(); time.sleep(1.5)
        a = spot("t:Snip"); R = (0, 0, 1920, 1080); move(a); time.sleep(.3); down(); glide(a, (a[0] - 260, a[1]), .5, False); time.sleep(.6)
        send("carry-" + look + "-left", ImageGrab.grab().resize((960, 540)))
        glide((a[0] - 260, a[1]), (120, 200), .8, False); time.sleep(.6); send("carry-" + look + "-far", ImageGrab.grab().resize((960, 540)))
        glide((120, 200), (a[0] - 420, a[1] - 100), .5, False); up()
        for i in range(10): frames.append((time.time(), ImageGrab.grab().resize((640, 360)))); time.sleep(.02)
        clip("carry-" + look + "-home"); time.sleep(.8); send("carry-" + look + "-after", ImageGrab.grab().resize((960, 540)))
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
for look in ("flyouts", "board", "tiles"): carry(look)
# Widgets on the bar along the top, in Colour and in Glass.
def bar_(tag, **more):
    p = start("after", r"D:\out\bar-" + tag, **common_(**dict(dict(L, **more), top_bar=True, weather=True, stocks=True, resources=True, battery_hub=True)))
    time.sleep(9); send("bar-" + tag, ImageGrab.grab((760, 0, 1920, 48)).resize((2320, 96))); stop(p)
bar_("color", liquid_widgets="color"); bar_("glass", liquid_widgets="glass")
# Settings: rows that come and go, and the middle button.
def settings(look):
    global R
    if os.path.exists(r"D:\set.txt"): os.remove(r"D:\set.txt")
    p = start("after", r"D:\out\set-" + look, **common_(**look_of(look)))
    try:
        subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\set-" + look, TMP=r"D:\out\set-" + look)); time.sleep(5)
        def spot_(k): return read(r"D:\set.txt")[k]
        move(spot_("nav9")); time.sleep(.3); click(); time.sleep(6)
        if "wp_from" not in read(r"D:\set.txt"): move(spot_("wp_daily")); time.sleep(.3); click(); time.sleep(1.5)
        x, y = spot_("wp_daily"); R = (x - 800, y - 200, x + 120, y + 320)
        move((x, y)); time.sleep(.5); click(); rec(.7); click(); rec(.7); clip("set-" + look + "-rows")
        move(spot_("nav0")); time.sleep(.3); click(); time.sleep(2)
        at_ = (x - 300, y + 60); R = (x - 800, y - 260, x + 120, y + 400)
        move(at_); time.sleep(.4); u.mouse_event(0x20, 0, 0, 0, 0); rec(.2)
        glide(at_, (at_[0], at_[1] + 140), .4, True); rec(.5); send("set-" + look + "-marker", ImageGrab.grab(R)); glide((at_[0], at_[1] + 140), (at_[0], at_[1] - 120), .5, True); rec(.3); u.mouse_event(0x40, 0, 0, 0, 0); rec(.6)
        send("set-" + look + "-held-done", ImageGrab.grab(R))
        u.mouse_event(0x20, 0, 0, 0, 0); u.mouse_event(0x40, 0, 0, 0, 0); glide(at_, (at_[0], at_[1] + 90), .3, True); rec(.6); click(); rec(.5)
        clip("set-" + look + "-middle")
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
for look in ("color", "board"): settings(look)
logs(r"D:\out\dockafter1")
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
