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
def dump_menu(name):
    press("menu key", "shift", "f10", wait=1.5); tree(front()[0], name + " menu"); press(None, "down"); snap(name + "-menu"); press(None, "esc", wait=1.2)
def section(name, config, body):
    print("=====", name, flush=True)
    p = start("after", rf"D:\out\{name}", **dict(cfg, **config))
    try:
        u.SetCursorPos(960, 200); body()
    except Exception:
        import traceback; traceback.print_exc()
    stop(p); logs(rf"D:\out\{name}")
def bar_panel(target, label):
    press("Win+T", "win", "t", wait=1.2); press("F6", "f6", wait=1)
    if until(target):
        press("Enter " + label, "enter", wait=2); h = front()[0]; tree(h, label); 
        for n in range(3): press(None, "tab")
        snap("liquid-" + label)
        return True
def liquid():
    if bar_panel("Quick settings", "quick"):
        if until("Volume"): press(None, "right"); press(None, "right")
        press(None, "esc", wait=1.5)
    if bar_panel("Clock and", "center"):
        press("menu key", "shift", "f10", wait=1.5); tree(front()[0], "widget menu"); press(None, "esc", wait=1.5); press(None, "esc", wait=1.5)
    if bar_panel("hidden icons", "hidden"): press(None, "esc", wait=1.5)
    if bar_panel("Search", "search"):
        u.keybd_event(0x4E, 0, 0, 0); u.keybd_event(0x4E, 0, 2, 0); u.keybd_event(0x4F, 0, 0, 0); u.keybd_event(0x4F, 0, 2, 0); time.sleep(2)
        tree(front()[0], "search typed"); press(None, "down"); press(None, "up"); snap("liquid-search-typed"); press(None, "esc", wait=1.5); press(None, "esc", wait=1.5)
    press("Win+T", "win", "t", wait=1.2); dump_menu("liquid-app")
    if until("Dock menu"):
        press("Enter menu", "enter", wait=1.5)
        if until("Settings"):
            press("Enter settings", "enter", wait=3)
            st = u.FindWindowW("HarborDockSettings", None)
            if until("Behaviour"):
                press(None, "enter", wait=1.5)
                if until("Automatically hide"): press("Space on", "space", wait=1.5); press("Space off", "space", wait=1.5)
                if until("Hide delay"): press(None, "right", wait=1); press(None, "right", wait=1); press(None, "left", wait=1)
                press("shift+tab", "shift", "tab"); snap("liquid-behaviour")
            if until("Search"):
                u.keybd_event(0x44, 0, 0, 0); u.keybd_event(0x44, 0, 2, 0)
            u.PostMessageW(H(st), 0x10, 0, 0); time.sleep(2)
    press("Win+T", "win", "t", wait=1.2); press("F6", "f6"); press("F6", "f6", wait=1); tree(front()[0], "after two F6"); snap("liquid-desktop-widgets")
    press(None, "tab"); press("menu key", "shift", "f10", wait=1.5); tree(front()[0], "desktop widget menu"); press(None, "esc", wait=1.5)
    press("ctrl+right", "ctrl", "right", wait=1); press("esc", "esc")
section("liquid", dict(desktop_widgets=["clock-small@300,200", "weather-medium@600,200"]), liquid)
def looks(name):
    def body():
        press("Win+T", "win", "t", wait=1.5); dump_menu(name + "-widget")
        for n in range(3): press(None, "tab")
        dump_menu(name + "-app")
    return body
for name in ("flyouts", "board"):
    section(name, LOOKS[name], looks(name))
def smart():
    press("Win+T hidden dock", "win", "t", wait=2); snap("smart-1"); press(None, "tab"); time.sleep(3); snap("smart-2"); press(None, "esc", wait=2); snap("smart-3")
section("smart", dict(auto_hide=True), smart)
def taskbar():
    press("Win+T taskbar shown", "win", "t", wait=1.5); snap("taskbar-winT")
section("taskbar", dict(hide_taskbar=False), taskbar)
