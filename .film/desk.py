from common import *
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0)
def find(d, key):
    if isinstance(d, dict):
        if key in d: return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None: return r
def logs(out):
    for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True): print("LOG", f, open(f, errors="replace").read()[-6000:])
import traceback
CARDS = ["calendar-medium@40,70","clock-small@490,70","weather-medium@720,70","stocks-medium@1170,70","batteries-small@1620,70",
 "music-medium@40,300","usage-medium@490,300","downloads-medium@940,300","codex-medium@1390,300","claude-small@40,530"]
def cfg(): return json.load(open(cfgd + r"\config.json", encoding="utf8"))
def state(tag):
    c = cfg()
    print("Z STAT", tag, "desktop", find(c, "desktop_widgets"), "center", find(c, "center_widgets"), "weather", find(c, "weather"), "resources", find(c, "resources"), "hint_seen", find(c, "move_hint_seen"), flush=True)
def full(n): send(n, ImageGrab.grab((0, 0, 1920, 1080)).resize((1280, 720), Image.LANCZOS))
def move(x, y): u.SetCursorPos(int(x), int(y))
def btn(f): u.mouse_event(f, 0, 0, 0, 0)
def drag(a, b, shot_name=None):
    move(*a); time.sleep(.4); btn(2); time.sleep(.2)
    for i in range(1, 26):
        move(a[0] + (b[0] - a[0]) * i / 25, a[1] + (b[1] - a[1]) * i / 25); time.sleep(.03)
    time.sleep(.8)
    if shot_name: full(shot_name)
    btn(4); time.sleep(3)
def spots():
    out = {}
    try:
        for l in open(r"D:\spots.txt"):
            a = l.strip().split("|")
            if a[0] == "widget": out[a[1]] = (int(a[2]), int(a[3]))
    except FileNotFoundError: pass
    return out
def cost(tag, p, secs=30):
    class FT(C.Structure): _fields_ = [("lo", C.c_uint), ("hi", C.c_uint)]
    def cpu():
        a = [FT(), FT(), FT(), FT()]; k.GetProcessTimes(H(int(p._handle)), *[C.byref(x) for x in a])
        return sum((x.hi << 32) + x.lo for x in a[2:]) / 1e7
    c0 = cpu(); time.sleep(secs); used = cpu() - c0
    r = subprocess.run(["powershell", "-NoProfile", "-c", f"$p=Get-Process -Id {p.pid}; \"$([int]($p.PrivateMemorySize64/1MB)) MB, $($p.HandleCount) handles\""], capture_output=True, text=True).stdout.strip()
    print("Z STAT COST", tag, f"{used / secs * 100:.2f}% of one core,", r, flush=True)
def toggle_desktop():
    for vk, f in [(0x5B, 0), (0x44, 0), (0x44, 2), (0x5B, 2)]: u.keybd_event(vk, 0, f, 0); time.sleep(.05)
    time.sleep(4)
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(u.GetForegroundWindow()), b, 200); print("Z STAT front after Win+D", repr(b.value), flush=True)
def stop(p): print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
out = r"D:\out\desk"
common = dict(weather=False, stocks=False, battery_hub=False, resources=False, now_playing=False, claude_usage=False, codex_usage=False, weather_city="London", stock_symbols="AAPL,MSFT,NVDA",
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=True, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=True, window_previews=False, hide_taskbar=True)
def scene(name, fn, **kw):
    try:
        os.path.exists(r"D:\spots.txt") and os.remove(r"D:\spots.txt")
        p = start("after", out, **dict(common, **kw))
        try: fn(p)
        finally: stop(p)
    except Exception: traceback.print_exc()
def cards(p):
    move(960, 700); time.sleep(8); full("1-all-cards")
    cost("ten cards on a bare desktop", p)
    n = subprocess.Popen([r"C:\Windows\System32\charmap.exe"]); time.sleep(3)
    h = u.GetForegroundWindow(); u.ShowWindow(H(h), 3); time.sleep(2); full("2-window-over-them")
    u.SetWindowPos(H(h), None, 0, 0, 1920, 1080, 0x40); time.sleep(3); full("2b-covered")
    cost("ten cards covered", p)
    toggle_desktop(); full("3-show-desktop"); toggle_desktop(); full("4-windows-back")
    n.kill(); subprocess.run(["taskkill", "/F", "/IM", "charmap.exe"], capture_output=True)
def none(p):
    move(960, 700); time.sleep(8); cost("no desktop cards", p)
    n = subprocess.Popen([r"C:\Windows\System32\charmap.exe"]); time.sleep(3)
    u.SetWindowPos(H(u.GetForegroundWindow()), None, 0, 0, 1920, 1080, 0x40); time.sleep(3)
    cost("no desktop cards, window open", p)
    n.kill(); subprocess.run(["taskkill", "/F", "/IM", "charmap.exe"], capture_output=True)
def moving(p):
    move(960, 700); time.sleep(8); full("5-hint"); state("start")
    s = spots(); print("Z STAT dock widgets", s, flush=True)
    if "Resources" in s: drag(s["Resources"], (600, 500), "6-dragging-from-dock"); state("dock-to-desktop"); full("7-on-desktop")
    drag((820, 170), (1100, 560), "8-dragging-card"); state("card-moved")
    drag((1100, 560), (900, 14), "9-dragging-to-bar"); state("card-to-bar"); full("10-in-bar")
    drag((593, 170), (1915, 500), "11-dragging-to-center"); state("clock-to-center")
    move(820, 170); time.sleep(1)
    move(245, 170); btn(8); btn(16); time.sleep(2); full("12-card-menu"); esc(); time.sleep(1)
    drag((1394, 15), (700, 600), "13-dragging-from-bar"); state("bar-to-desktop"); full("13b-from-bar")
def docked(p):
    move(960, 700); time.sleep(8); s = spots(); print("Z STAT dock widgets", s, flush=True); full("15-dock-widgets")
    if "Resources" in s: drag(s["Resources"], (600, 500), "16-dragging-from-dock"); state("dock-to-desktop"); full("17-on-desktop")
scene("docked", docked, desktop_widgets=[], center_widgets=[], top_bar=False, resources=True, move_hint_seen=True)
scene("none", none)
scene("cards", cards, desktop_widgets=CARDS, center_widgets=[], move_hint_seen=True)
scene("moving", moving, desktop_widgets=["calendar-medium@40,70", "clock-small@490,70", "weather-medium@720,70"], center_widgets=[], resources=True, move_hint_seen=False)
scene("light", lambda p: (move(960, 700), time.sleep(8), full("14-light-windows-look")), desktop_widgets=CARDS, center_widgets=[], background_color="blur", glass_theme="light", theme="light", top_bar=False, move_hint_seen=True)
logs(out)
