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
def center_cards():
    out = {}
    try:
        for l in open(r"D:\cards.txt"):
            a = l.strip().split("|"); out[a[0].split("-")[0]] = (int(a[1]), int(a[2]))
    except FileNotFoundError: pass
    return out
def cover():
    n = subprocess.Popen([r"C:\Windows\System32\charmap.exe"]); time.sleep(3)
    u.SetWindowPos(H(u.GetForegroundWindow()), None, 0, 0, 1920, 1080, 0x40); time.sleep(3); return n
def uncover(n): n.kill(); subprocess.run(["taskkill", "/F", "/IM", "charmap.exe"], capture_output=True)
def costs(tag):
    def run(p):
        move(960, 700); time.sleep(15); cost(tag, p, 60)
        n = cover(); full("cost-" + tag.split()[0]); cost(tag + ", window over them", p, 60); uncover(n)
    return run
def panel(p):
    move(960, 700); time.sleep(8)
    move(1840, 15); time.sleep(.5); btn(2); time.sleep(.1); btn(4); time.sleep(4); full("20-center-open")
    c = center_cards(); print("Z STAT center cards", c, flush=True)
    if "weather" in c: drag(c["weather"], (600, 600), "21-dragging-out-of-center"); state("center-to-desktop"); full("22-after-drop")
    if center_cards().get("calendar"):
        # Only let go elsewhere on the panel: it must stay.
        a = center_cards()["calendar"]; drag(a, (a[0], a[1] + 60)); state("moved-within-panel")
    esc(); time.sleep(2); full("23-closed")
    move(1840, 15); time.sleep(.5); btn(2); time.sleep(.1); btn(4); time.sleep(4); full("24-center-again")
LARGE = ["calendar-large@20,60", "weather-large@490,60", "stocks-large@960,60", "batteries-large@1430,60",
 "usage-large@20,520", "downloads-large@490,520", "music-medium@960,520", "codex-medium@1430,520", "clock-medium@960,780", "claude-medium@1430,780"]
def large(name):
    def run(p): move(960, 1000); time.sleep(20); full(name); state(name)
    return run
# SCENES
if __name__ == "__main__":
    scene("panel", panel, desktop_widgets=[], center_widgets=["calendar-medium", "clock-small", "weather-medium"], move_hint_seen=True)
    scene("large", large("30-large-dark"), desktop_widgets=LARGE, center_widgets=[], move_hint_seen=True)
    scene("large-light", large("31-large-light"), desktop_widgets=LARGE, center_widgets=[], background_color="blur", glass_theme="light", theme="light", top_bar=False, move_hint_seen=True)
    scene("none", costs("none"), desktop_widgets=[], center_widgets=[], move_hint_seen=True)
    scene("three", costs("three widgets"), desktop_widgets=["calendar-medium@40,70", "clock-small@490,70", "weather-medium@720,70"], center_widgets=[], move_hint_seen=True)
    logs(out)
