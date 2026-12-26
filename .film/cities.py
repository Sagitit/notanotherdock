from common import *
def rows():
    out = {}
    try:
        for l in open(r"D:\rows.txt"):
            a = l.strip().split("|"); out[a[0]] = (int(a[1]), int(a[2]))
    except FileNotFoundError: pass
    return out
def cfg(): return json.load(open(cfgd + r"\config.json", encoding="utf8"))
def state(tag): w = cfg(); w = w.get("widgets", w); print("Z STAT", tag, w.get("clock_cities"), "small", w.get("clock_small_city"), flush=True)
def full(n): time.sleep(.3); send(n, ImageGrab.grab((0, 0, 1920, 1080)).resize((1280, 720), Image.LANCZOS))
def click(x, y, right=False):
    u.SetCursorPos(int(x), int(y)); time.sleep(.4); u.mouse_event(8 if right else 2, 0, 0, 0, 0); time.sleep(.08); u.mouse_event(16 if right else 4, 0, 0, 0, 0); time.sleep(1.5)
def key(vk): u.keybd_event(vk, 0, 0, 0); u.keybd_event(vk, 0, 2, 0); time.sleep(.03)
def type_(text):
    for c in text:
        u.keybd_event(0, ord(c), 4, 0); u.keybd_event(0, ord(c), 6, 0); time.sleep(.05)
def on(k, name=None):
    r = rows()
    if k not in r: print("Z STAT no row", k, sorted(r), flush=True); return False
    click(*r[k]); 
    if name: full(name)
    return True
import traceback
out = r"D:\out\cities"
common = dict(weather=False, stocks=False, battery_hub=False, resources=False, now_playing=False, claude_usage=False, codex_usage=False,
    background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=True, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=True, window_previews=False, hide_taskbar=True, move_hint_seen=True, desktop_widgets=["clock-medium@300,200"], center_widgets=[])
def scene(name, fn, **kw):
    try:
        os.path.exists(r"D:\rows.txt") and os.remove(r"D:\rows.txt")
        p = start("after", out, **dict(common, **kw))
        try: fn(p)
        finally: stop(p)
    except Exception: traceback.print_exc()
def pick(k, i, name=None):
    # a row's drop-down: its i-th entry
    r = rows()
    if k not in r: print("Z STAT no row", k, sorted(r), flush=True); return
    x, y = r[k]; click(x, y)
    if name: full(name)
    click(x, y + 18 + 25 + 28 * i)
def edit(p):
    u.SetCursorPos(960, 700); time.sleep(8); full("50-four")
    click(500, 300, right=True); full("51-menu"); click(580, 300 + 153); time.sleep(3); full("52-settings")
    pick("clock_city_0", 1, "53-row-menu"); state("change-first"); time.sleep(1); full("54-changing")
    if on("clock_search"):
        type_("Amman"); key(13); time.sleep(8); full("55-found")
        on("clock_hit_0"); state("used"); time.sleep(1); full("56-used")
    pick("clock_city_3", 3, "57-last-row-menu"); state("removed"); time.sleep(1); full("58-three")
    pick("clock_small", 1, "59-small-menu"); state("small"); full("60-small-picked")
    key(27); time.sleep(.5); u.PostMessageW(u.GetForegroundWindow(), 0x10, 0, 0); time.sleep(3); full("61-desktop-three")
def show(n):
    def run(p): u.SetCursorPos(960, 700); time.sleep(8); full(n)
    return run
AMMAN, LONDON = "Amman|Jordan Standard Time", "London|GMT Standard Time"
scene("edit", edit)
scene("one", show("62-one"), clock_cities=[AMMAN])
scene("two", show("63-two"), clock_cities=[AMMAN, LONDON])
scene("small", show("64-small"), desktop_widgets=["clock-small@300,200"], clock_small_city=AMMAN)
scene("small-light", show("65-small-light"), desktop_widgets=["clock-small@300,200"], clock_small_city="Tokyo|Tokyo Standard Time", glass_theme="light", theme="light")
logs(out)
