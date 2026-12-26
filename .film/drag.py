from common import *
import traceback
def move(x, y): u.SetCursorPos(int(x), int(y))
def btn(f): u.mouse_event(f, 0, 0, 0, 0)
def grab(n): send(n, ImageGrab.grab((0, 380, 1920, 1080)).resize((640, 233), Image.LANCZOS))
def state(tag):
    w = json.load(open(cfgd + r"\config.json", encoding="utf8")); w = w.get("widgets", w)
    print("Z STAT", tag, "weather", w.get("weather"), "desktop", w.get("desktop_widgets"), flush=True)
def spot():
    for l in open(r"D:\spots.txt"):
        a = l.strip().split("|")
        if a[0] == "widget" and a[1] == "Weather": return (int(a[2]), int(a[3]))
def glide(a, b, n=8):
    for i in range(1, n + 1): move(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n); time.sleep(.08)
    time.sleep(.9)
out = r"D:\out\drag"
common = dict(weather=True, stocks=False, battery_hub=False, resources=True, now_playing=False, claude_usage=False, codex_usage=False, weather_city="London",
    background_color="blur", widget_style="board", glass_theme="dark", theme="dark", top_bar=False, show_in_recordings=False, magnification=1.25, auto_hide=False,
    show_running_apps=True, window_previews=False, hide_taskbar=True, move_hint_seen=True, desktop_widgets=[], center_widgets=[])
def scene(name, fn, **kw):
    try:
        if os.path.exists(r"D:\spots.txt"): os.remove(r"D:\spots.txt")
        p = start("after", out, **dict(common, **kw))
        try: move(960, 500); time.sleep(10); grab(name + "-0start"); fn(name)
        finally: stop(p)
    except Exception: traceback.print_exc()
def off(n):
    a = spot(); print("Z STAT spot", a, flush=True); up = (a[0] + 60, a[1] - 60); far = (960, 560); back = (a[0] + 90, a[1])
    move(*a); time.sleep(1); btn(2); time.sleep(.3)
    glide(a, up); grab(n + "-1near")
    glide(up, far); grab(n + "-2far")
    glide(far, back); grab(n + "-3back")
    glide(back, far); grab(n + "-4out")
    btn(4); time.sleep(4); grab(n + "-5after"); state(n)
def onto(n):
    mid = (915, 402); h = u.FindWindowW("HarborDockWindow", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r))
    dock = (700, 1040); far = (700, 600)
    move(*mid); time.sleep(1); btn(2); time.sleep(.3)
    glide(mid, far); grab(n + "-1far")
    glide(far, dock); grab(n + "-2dock")
    glide(dock, far); grab(n + "-3off")
    glide(far, dock); grab(n + "-4dock")
    btn(4); time.sleep(4); grab(n + "-5after"); state(n)
scene("off", off)
scene("onto", onto, weather=False, desktop_widgets=["weather-medium@700,300"])
logs(out)
