from common import *
import traceback
u.FindWindowW.restype = H
def move(x, y): u.SetCursorPos(int(x), int(y))
def btn(f): u.mouse_event(f, 0, 0, 0, 0)
def key(vk): u.keybd_event(vk, 0, 0, 0); u.keybd_event(vk, 0, 2, 0); time.sleep(.15)
def grab(n): send(n, ImageGrab.grab((0, 0, 1920, 1080)).resize((640, 360), Image.LANCZOS))
def cfg():
    w = json.load(open(cfgd + r"\config.json", encoding="utf8")); return w.get("widgets", w)
def state(tag):
    w = cfg(); print("Z STAT", tag, "weather", w.get("weather"), "desktop", w.get("desktop_widgets"), "center", [c for c in (w.get("center_widgets") or []) if "weather" in c], flush=True)
def drag(tag, a, b):
    move(*a); time.sleep(1); btn(2); time.sleep(.3)
    for i in range(1, 11):
        move(a[0] + (b[0] - a[0]) * i / 10, a[1] + (b[1] - a[1]) * i / 10); time.sleep(.1)
    time.sleep(.5); grab(tag + "-over"); btn(4); time.sleep(3); grab(tag + "-after"); state(tag)
def click(x, y, right=False):
    move(x, y); time.sleep(.5); btn(8 if right else 2); time.sleep(.1); btn(16 if right else 4); time.sleep(2)
out = r"D:\out\back"
common = dict(weather=False, stocks=False, battery_hub=False, resources=True, now_playing=False, claude_usage=False, codex_usage=False, weather_city="London",
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=False, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=True, window_previews=False, hide_taskbar=True, move_hint_seen=True, desktop_widgets=["weather-medium@700,300"], center_widgets=[])
def scene(name, fn, **kw):
    try:
        for f in (r"D:\spots.txt", r"D:\cards.txt"): os.path.exists(f) and os.remove(f)
        p = start("after", out, **dict(common, **kw))
        try: move(960, 500); time.sleep(8); grab(name + "-start"); fn(name)
        finally: stop(p)
    except Exception: traceback.print_exc()
# the card's middle: 344x164 at 125%
MID = (915, 402)
box = lambda n: drag(n, MID, (960, 960))
ondock = lambda n: drag(n, MID, (960, 1040))
def menu(n):
    click(*MID, right=True); grab(n + "-menu"); key(38); key(38); grab(n + "-picked"); key(13); time.sleep(3); grab(n + "-after"); state(n)
many = [dict(name="App%d" % i, path=p) for i, p in enumerate([r'C:\Windows\explorer.exe', r'C:\Windows\System32\notepad.exe', r'C:\Windows\System32\charmap.exe', r'C:\Windows\System32\Taskmgr.exe', r'C:\Windows\System32\cmd.exe', r'C:\Windows\regedit.exe', r'C:\Windows\System32\mspaint.exe'] * 4)]
full = dict(pinned=many, corner_radius=21.0, stocks=True, now_playing=True, claude_usage=True, codex_usage=True, battery_hub=True)
def center(n):
    h = u.FindWindowW("HarborDockWindow", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); b = W.RECT(); u.GetWindowRgnBox(H(h), C.byref(b))
    click(r.left + b.right - 60, r.top + b.bottom - 35); time.sleep(3); grab(n + "-open")
    c = {a[0].split("-")[0]: (int(a[1]), int(a[2])) for a in [l.strip().split("|") for l in open(r"D:\cards.txt")]}
    print("Z STAT cards", c, flush=True)
    drag(n, c["weather"], (960, 1040))
scene("drag-box", box)
scene("drag-dock", ondock)
scene("menu", menu)
scene("glass-dock", ondock, liquid_widgets="glass")
scene("windows-dock", ondock, background_color="blur", theme="light", glass_theme="light")
scene("full-drag", ondock, **full)
scene("full-menu", menu, **full)
scene("bar-drag", lambda n: drag(n, MID, (960, 10)), top_bar=True)
scene("center-dock", center, desktop_widgets=[], center_widgets=["weather-medium"])
scene("under", lambda n: drag(n, MID, (1500, 1060)))
logs(out)
