from common import *
import traceback
def move(x, y): u.SetCursorPos(int(x), int(y))
def btn(f): u.mouse_event(f, 0, 0, 0, 0)
def lines(f):
    try: return [l.strip().split("|") for l in open(f)]
    except FileNotFoundError: return []
def grab(n): send(n, ImageGrab.grab((0, 0, 1920, 1080)).resize((640, 360), Image.LANCZOS))
def pull(tag, a, step, n=15):
    move(*a); time.sleep(1); grab(tag + "-00"); btn(2); time.sleep(.3)
    for i in range(1, n + 1):
        move(a[0] + step[0] * i, a[1] + step[1] * i); time.sleep(.12); grab("%s-%02d" % (tag, i))
    # back where it was, and let go
    move(*a); time.sleep(.6); btn(4); time.sleep(2)
def click(x, y): move(x, y); time.sleep(.5); btn(2); time.sleep(.1); btn(4); time.sleep(4)
out = r"D:\out\pull"
common = dict(weather=False, stocks=False, battery_hub=False, resources=False, now_playing=False, claude_usage=False, codex_usage=False, weather_city="London",
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=True, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=True, window_previews=False, hide_taskbar=True, move_hint_seen=True, desktop_widgets=[], center_widgets=[])
def scene(name, fn, **kw):
    try:
        for f in (r"D:\spots.txt", r"D:\cards.txt"): os.path.exists(f) and os.remove(f)
        p = start("after", out, **dict(common, **kw))
        try: fn(p)
        finally: stop(p)
    except Exception: traceback.print_exc()
def center(tag):
    def run(p):
        move(960, 700); time.sleep(8); click(1840, 15)
        c = {a[0].split("-")[0]: (int(a[1]), int(a[2])) for a in lines(r"D:\cards.txt")}
        print("Z STAT cards", c, flush=True)
        # taken hold of near a corner
        x, y = c["calendar"]; pull(tag, (x + 150, y + 70), (-30, 6))
    return run
def desk(tag):
    def run(p):
        move(960, 700); time.sleep(10); pull(tag, (700, 440), (-20, 10))
    return run
def dock(tag):
    def run(p):
        move(960, 700); time.sleep(10)
        s = {a[1]: (int(a[2]), int(a[3])) for a in lines(r"D:\spots.txt") if a[0] == "widget"}
        print("Z STAT dock", s, flush=True)
        if "Resources" in s: pull(tag, s["Resources"], (12, -28))
    return run
def bar(p):
    move(960, 700); time.sleep(10); pull("bar", (1394, 15), (-14, 14))
CENTER = ["clock-small", "calendar-medium", "weather-medium"]
scene("center-glass", center("centerglass"), center_widgets=CENTER, liquid_widgets="glass")
scene("center-colour", center("centercolour"), center_widgets=CENTER)
scene("desk-glass", desk("deskglass"), desktop_widgets=["calendar-medium@300,200", "clock-small@900,200"], liquid_widgets="glass")
scene("desk-colour", desk("deskcolour"), desktop_widgets=["calendar-medium@300,200", "clock-small@900,200"])
scene("dock-colour", dock("dockcolour"), top_bar=False, resources=True)
scene("dock-glass", dock("dockglass"), top_bar=False, resources=True, liquid_widgets="glass")
scene("dock-windows", dock("dockwindows"), top_bar=False, resources=True, background_color="blur", theme="light", glass_theme="light")
scene("bar", bar, weather=True, resources=True)
logs(out)
