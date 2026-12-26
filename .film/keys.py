# TEMPORARY: drives the dock with real key presses and reads what a screen reader sees.
from common import *
from common import u, H
import uiautomation as auto
auto.uiautomation.SetGlobalSearchTimeout(2)
KEYS = dict(win=0x5B, shift=0x10, ctrl=0x11, tab=9, enter=13, space=32, esc=27, left=37, up=38, right=39, down=40, home=36, end=35, f6=0x75, f10=0x79, t=0x54, apps=0x5D)
EXT = {"left", "up", "right", "down", "home", "end", "win", "apps"}
def key(*names, wait=0.7):
    for n in names: u.keybd_event(KEYS[n], u.MapVirtualKeyW(KEYS[n], 0), 1 if n in EXT else 0, 0); time.sleep(.04)
    for n in reversed(names): u.keybd_event(KEYS[n], u.MapVirtualKeyW(KEYS[n], 0), (1 if n in EXT else 0) | 2, 0); time.sleep(.04)
    time.sleep(wait)
u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
def front():
    h = u.GetForegroundWindow(); b = C.create_unicode_buffer(100); u.GetClassNameW(H(h), b, 100); return h, b.value
def say(c):
    if c is None: return "none"
    s = f"{c.ControlTypeName.replace('Control','')} '{c.Name}'"
    for get, name, attr in [(c.GetPattern, "value", (auto.PatternId.ValuePattern, "Value")), (c.GetPattern, "toggle", (auto.PatternId.TogglePattern, "ToggleState")), (c.GetPattern, "selected", (auto.PatternId.SelectionItemPattern, "IsSelected")), (c.GetPattern, "range", (auto.PatternId.RangeValuePattern, "Value"))]:
        try:
            p = get(attr[0])
            if p: s += f" {name}={getattr(p, attr[1])!r}"
        except Exception: pass
    return s
def focus():
    try: return say(auto.GetFocusedControl())
    except Exception as e: return "focus error " + str(e)
def press(label, *names, **kw):
    key(*names, **kw); print(f"  {label or '+'.join(names):14} -> [{front()[1]}] {focus()}", flush=True)
def tree(hwnd, title, limit=90):
    print(f"TREE {title}:", flush=True)
    try:
        root = auto.ControlFromHandle(hwnd); print("  root", say(root))
        kids = root.GetChildren(); print("  count", len(kids))
        for c in kids[:limit]:
            r = c.BoundingRectangle
            print("   ", say(c), (r.left, r.top, r.width(), r.height()), flush=True)
    except Exception as e: print("  tree error", e)
def snap(name, box=None):
    im = ImageGrab.grab(box); im.thumbnail((1280, 720)); send(name, im)
def until(name):
    """Tabs until the focused element's name contains `name`."""
    for i in range(80):
        c = auto.GetFocusedControl()
        if c and name.lower() in c.Name.lower(): print(f"  found {say(c)} after {i} tabs", flush=True); return True
        key("tab", wait=.25)
    print("  NOT FOUND by tab:", name, flush=True); return False
cfg = dict(background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=True, auto_hide=False, show_running_apps=True, pinned=base["pinned"][:4], weather=True, resources=True, now_playing=False, desktop_widgets=[], status_area=True)
L = dict(background_color="liquid")
LOOKS = {"liquid": {}, "flyouts": dict(background_color="system", widget_style="flyouts", top_bar=False), "board": dict(background_color="system", widget_style="board", top_bar=False, theme="light", glass_theme="light"), "tiles": dict(background_color="system", widget_style="tiles", top_bar=False)}
def docks():
    return u.FindWindowW("HarborDock", None) or u.FindWindowW("HarborDockWindow", None)
for look, more in LOOKS.items():
    print("=====", look, flush=True)
    p = start("after", rf"D:\out\{look}", **dict(cfg, **more))
    try:
        u.SetCursorPos(960, 200)
        press("Win+T", "win", "t", wait=1.5); dock = front()[0]
        tree(dock, "dock"); snap(f"{look}-1-dock")
        for n in range(5): press(None, "tab")
        press(None, "shift", "tab"); press(None, "right"); press(None, "left"); press(None, "end"); press(None, "home")
        press("menu key", "shift", "f10", wait=1.2); tree(front()[0], "app menu"); snap(f"{look}-2-menu")
        press(None, "down"); press(None, "down"); press(None, "esc", wait=1.2)
        if look == "liquid":
            press("F6 top bar", "f6"); tree(front()[0], "top bar"); snap(f"{look}-3-topbar"); press(None, "tab"); press("F6 back", "shift", "f6"); press("Win+T again", "win", "t")
            press(None, "esc")
            press("Win+T", "win", "t")
        if until("Network") or until("Volume"):
            press("Enter quick", "enter", wait=1.8); tree(front()[0], "quick settings"); snap(f"{look}-4-quick")
            for n in range(3): press(None, "tab")
            if until("Volume"):
                if "Slider" not in focus(): until("Volume")
                press(None, "right"); press(None, "right"); press(None, "left")
            press(None, "esc", wait=1.5)
        if until("Notifications") or until("Clock"):
            press("Enter clock", "enter", wait=1.8); tree(front()[0], "notification center"); snap(f"{look}-5-center")
            press(None, "tab"); press(None, "tab"); press(None, "esc", wait=1.5)
        if until("Dock menu"):
            press("Enter menu", "enter", wait=1.2); tree(front()[0], "dock menu")
            if until("Settings"):
                press("Enter settings", "enter", wait=3)
                st = u.FindWindowW("HarborDockSettings", None); tree(st, "settings", 70)
                for n in range(4): press(None, "tab")
                if until("Behaviour"):
                    press(None, "enter", wait=1.5); tree(st, "behaviour", 70)
                    if until("preview") or until("Hide"):
                        press("Space", "space", wait=1.2); press("Space", "space", wait=1.2)
                    snap(f"{look}-6-settings")
                if until("Animations"):
                    press(None, "enter", wait=1.5); tree(st, "animations", 40); snap(f"{look}-7-animations")
                press("F? close", "esc")
                u.PostMessageW(H(st), 0x10, 0, 0); time.sleep(2)
        press("Win+T", "win", "t", wait=1.2)
        press("Esc leaves", "esc")
        u.SetCursorPos(400, 300); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1); snap(f"{look}-8-mouse")
    except Exception as e:
        import traceback; traceback.print_exc()
    stop(p); logs(rf"D:\out\{look}")
# Processor time at rest, before and after, with nothing using the keyboard or a screen reader.
k.GetProcessTimes.argtypes = [H] + [C.c_void_p] * 4
def cpu(p):
    t = [C.c_ulonglong() for _ in range(4)]; k.GetProcessTimes(H(int(p._handle)), *[C.byref(x) for x in t]); return (t[2].value + t[3].value) / 1e7
for turn in range(2):
    for which in ("before", "after"):
        p = start(which, rf"D:\out\cpu-{which}", **dict(cfg)); u.SetCursorPos(960, 200); time.sleep(15)
        a = cpu(p); time.sleep(30); print("Z CPU", which, turn, f"{(cpu(p) - a) / 30 * 100:.2f}% of a core", flush=True); stop(p)
