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
        r = hover()[part]; x, y = r[0] + 3, r[3] - 36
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
for look in ("color",):
    for name, part, flag in (("stocks", "Stocks", "stocks"), ("weather", "Weather", "weather"), ("battery", "Battery", "battery_hub"), ("resources", "Resources", "resources")):
        resize(look, name, part, flag)
# A tile carried out of the Windows looks' panel.
open(r"D:\noact.txt", "w").write("x")
def carry():
    global R
    for f in (r"D:\qs.txt", r"D:\spots.txt", cfgd + r"\quick-layout.txt", cfgd + r"\quick-tiles.txt"):
        if os.path.exists(f): os.remove(f)
    p = start("after", r"D:\out\carry", **common_(background_color="acrylic", weather=True))
    try:
        time.sleep(5); hover(); print("Z STAT spots", read(r"D:\spots.txt"), flush=True)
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
# The weather panel's sky, at real size, and what keeping it moving costs.
def cpu(p):
    r = subprocess.run(["powershell", "-NoProfile", "-c", f"(Get-Process -Id {p.pid}).TotalProcessorTime.TotalMilliseconds"], capture_output=True, text=True)
    return float(r.stdout.strip() or 0)
def sky(look, wx):
    global R
    os.environ["WX"] = wx
    p = start("after", r"D:\out\sky-" + look, **common_(**dict(look_of(look), weather=True, widget_order=["left:weather"], pinned=base["pinned"][:4])))
    try:
        time.sleep(6)
        r = hover()["Weather"]; u.SetCursorPos((r[0] + r[2]) // 2, r[3] - 36); time.sleep(.4); click(); time.sleep(2.0)
        c0 = cpu(p); time.sleep(8); c1 = cpu(p)
        print("Z STAT", "sky-" + look, "cpu-ms-in-8s-panel-open", round(c1 - c0), flush=True)
        send("sky-" + look, ImageGrab.grab().resize((1280, 720)))
        R = (max(0, r[0] - 190), 560, r[0] + 330, r[1]); rec(5.0); clip("sky-" + look)
        u.SetCursorPos(1700, 300); click(); time.sleep(2)
        c0 = cpu(p); time.sleep(8); c1 = cpu(p)
        print("Z STAT", "sky-" + look, "cpu-ms-in-8s-panel-closed", round(c1 - c0), flush=True)
    except Exception: traceback.print_exc(); frames.clear()
    stop(p); os.environ.pop("WX", None)
for look, wx in (("color", "2,0"), ("board", "2,0"), ("flyouts", "61,1"), ("tiles", "45,0")): sky(look, wx)
# Settings: a menu open over it, and the rows a switch shows and hides.
def settings(look):
    global R
    if os.path.exists(r"D:\set.txt"): os.remove(r"D:\set.txt")
    p = start("after", r"D:\out\set-" + look, **common_(**look_of(look)))
    try:
        subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\set-" + look, TMP=r"D:\out\set-" + look)); time.sleep(5)
        move(read(r"D:\set.txt")["nav9"]); time.sleep(.3); click(); time.sleep(6)
        def spot_(k): return read(r"D:\set.txt")[k]
        print("Z STAT set-" + look, sorted(read(r"D:\set.txt")), flush=True)
        send("set-" + look, ImageGrab.grab().resize((1280, 720)))
        if "wp_from" not in read(r"D:\set.txt"): move(spot_("wp_daily")); time.sleep(.3); click(); time.sleep(1.5)
        move(spot_("wp_from")); time.sleep(.5); R = (0, 0, 1920, 1080); click()
        for i in range(10): frames.append((time.time(), ImageGrab.grab().resize((640, 360)))); time.sleep(.01)
        time.sleep(1.0); send("set-" + look + "-menu", ImageGrab.grab().resize((1280, 720)))
        clip("set-" + look + "-menu")
        u.keybd_event(0x1B, 0, 0, 0); u.keybd_event(0x1B, 0, 2, 0); time.sleep(.8); send("set-" + look + "-after", ImageGrab.grab().resize((1280, 720)))
    except Exception: traceback.print_exc(); frames.clear()
    stop(p)
for look in ("color", "board"): settings(look)
logs(r"D:\out\dockafter1")
