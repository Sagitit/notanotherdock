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
def resize(look, name, part, flag):
    global R
    p = start("after", r"D:\out\w-" + look + name, **common_(**dict(look_of(look), **{flag: True, "widget_order": ["left:" + name], "widget_widths": {name: 90}, "pinned": base["pinned"][:4]})))
    try:
        time.sleep(6)
        r = hover()[part]; x, y = r[0] + 3, (r[1] + r[3]) // 2
        R = (max(0, r[0] - 420), r[1], r[2] + 20, r[3])
        u.SetCursorPos(x, y); time.sleep(.5); down(); time.sleep(.2); rec(.3)
        at_ = (x, y)
        for dx, secs in ((-110, .7), (-60, .4), (-180, .7), (-340, 1.0), (-150, .7), (-200, .3), (0, 1.0)):
            to = (x + dx, y); glide(at_, to, secs, True); at_ = to; rec(.25)
        up(); rec(.8)
        clip("w-" + look + "-" + name)
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
paper()
for look in ("color", "flyouts", "board", "tiles"):
    for name, part, flag in (("stocks", "Stocks", "stocks"), ("weather", "Weather", "weather"), ("battery", "Battery", "battery_hub"), ("resources", "Resources", "resources")):
        resize(look, name, part, flag)
# A tile carried out of the Windows looks' panel.
open(r"D:\noact.txt", "w").write("x")
def carry():
    global R
    for f in (r"D:\qs.txt", r"D:\spots.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
        if os.path.exists(f): os.remove(f)
    p = start("after", r"D:\out\carry", **common_(background_color="acrylic"))
    try:
        for z, at_ in sorted(read(r"D:\spots.txt").items()):
            move(at_); time.sleep(.8); click(); time.sleep(2.5)
            if os.path.exists(r"D:\qs.txt"): break
        move(spot("edit")); time.sleep(.3); click(); time.sleep(1.5)
        a = spot("t:Snip"); R = (0, 0, 1920, 1080); move(a); time.sleep(.3); down(); glide(a, (a[0] - 260, a[1]), .5, False); time.sleep(.6)
        send("carry-left", ImageGrab.grab().resize((960, 540)))
        glide((a[0] - 260, a[1]), (120, 200), .8, False); time.sleep(.6); send("carry-far", ImageGrab.grab().resize((960, 540)))
        R = (0, 0, 1920, 1080); glide((120, 200), (a[0] - 420, a[1] - 100), .5, False); up()
        for i in range(8): frames.append((time.time(), ImageGrab.grab().resize((640, 360)))); time.sleep(.02)
        clip("carry-home"); time.sleep(.8); send("carry-after", ImageGrab.grab().resize((960, 540)))
    except Exception: traceback.print_exc()
    stop(p)
carry()
# The smallest dock, and white words over a light wallpaper.
def strip(n): send(n, ImageGrab.grab((300, 980, 1620, 1080)))
for look in ("tiles", "color", "flyouts"):
    p = start("after", r"D:\out\small-" + look, **common_(**dict(look_of(look), icon_size=32.0, padding=0.0, weather=True, stocks=True, now_playing=True, resources=True, pinned=base["pinned"][:3])))
    time.sleep(8); strip("small-" + look); stop(p)
Image.new("RGB", (1920, 1080), (236, 236, 240)).save(r"D:\light.bmp"); u.SystemParametersInfoW(20, 0, r"D:\light.bmp", 3); time.sleep(2)
for look in ("color",):
    p = start("after", r"D:\out\light-" + look, **common_(**dict(look_of(look), weather=True, stocks=True, resources=True, pinned=base["pinned"][:3])))
    time.sleep(9); strip("light-" + look); stop(p)
logs(r"D:\out\dockafter1")
