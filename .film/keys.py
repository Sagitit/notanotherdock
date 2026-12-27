# TEMPORARY: drives the dock with real key presses and reads what a screen reader sees.
from common import *
from common import u, H
import uiautomation as auto
auto.uiautomation.SetGlobalSearchTimeout(2)
KEYS = dict(win=0x5B, shift=0x10, ctrl=0x11, tab=9, ins=0x2D, x=0x58, enter=13, space=32, esc=27, left=37, up=38, right=39, down=40, home=36, end=35, f6=0x75, f10=0x79, t=0x54, apps=0x5D)
EXT = {"ins", "left", "up", "right", "down", "home", "end", "win", "apps"}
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
        seen = [c.Name for c in kids if c.ControlTypeName != "TextControl"]
        print("  DUPLICATES", sorted({n for n in seen if seen.count(n) > 1}), flush=True)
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
def section(name, config, body):
    print("=====", name, flush=True)
    for f in ("quick-layout.txt", "quick-tiles.txt"):
        try: os.remove(cfgd + "\\" + f)
        except OSError: pass
    p = start("after", rf"D:\out\{name}", **dict(cfg, **config))
    try:
        u.SetCursorPos(960, 200); body()
    except Exception:
        import traceback; traceback.print_exc()
    stop(p); logs(rf"D:\out\{name}")
def away():
    u.SetCursorPos(1400, 500); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.2)
def names():
    root = auto.ControlFromHandle(front()[0]); return [c.Name for c in root.GetChildren()]
def open_quick(look):
    away(); press("Win+T", "win", "t", wait=1.5)
    if look == "liquid":
        press("F6", "f6", wait=1); ok = until("Quick settings")
    else:
        ok = until("Network")
    if ok: press("Enter quick", "enter", wait=2.5)
    return ok
def control_center(look):
    if not open_quick(look): return
    tree(front()[0], look + " quick"); snap(look + "-quick")
    if until("Edit buttons"): press("Enter edit", "enter", wait=2)
    tree(front()[0], look + " editing")
    press("Home", "home")
    for i in range(2):
        before = names(); press("ctrl+right", "ctrl", "right", wait=1.5); after = names()
        print("  MOVED" if before != after else "  NOT MOVED", after[:6], flush=True)
    snap(look + "-edit-first")
    if look == "liquid":
        press("grow", "ctrl", "shift", "right", wait=1.5); press("grow", "ctrl", "shift", "right", wait=1.5); snap("liquid-ring-large")
    if until("Done"): press("Enter done", "enter", wait=2)
    if look == "liquid":
        press("Home", "home"); snap("liquid-ring-large-done"); press("tab", "tab"); snap("liquid-ring-second")
    press("esc", "esc", wait=2); snap(look + "-after-esc")
def dock_moves(look):
    away(); press("Win+T", "win", "t", wait=1.5)
    if until("Explorer"):
        print("  BEFORE", names(), flush=True)
        press("ctrl+right", "ctrl", "right", wait=2); print("  AFTER1", names(), flush=True)
        press("ctrl+right", "ctrl", "right", wait=2); print("  AFTER2", names(), flush=True); snap(look + "-moved")
        press("ctrl+left", "ctrl", "left", wait=2); press("ctrl+left", "ctrl", "left", wait=2); print("  BACK", names(), flush=True)
    for label in ("Weather", "Resources"):
        if until(label):
            print("  BEFORE", names(), flush=True); press("ctrl+right", "ctrl", "right", wait=2); print("  AFTER", names(), flush=True); snap(look + "-widget-ring"); break
def volume():
    if not open_quick("liquid"): return
    if until("Volume"):
        for k in ("right", "right", "right", "left"): press(k, k, wait=1)
        snap("liquid-volume")
    press("esc", "esc", wait=2)
def center_shapes():
    away(); press("Win+T", "win", "t", wait=1.2); press("F6", "f6", wait=1)
    if until("Clock and"):
        press("Enter center", "enter", wait=2.5); tree(front()[0], "center")
        if until("Calendar"): snap("liquid-center-ring")
        press("esc", "esc", wait=2)
    away(); press("Win+T", "win", "t", wait=1.2); press("F6", "f6"); press("F6", "f6", wait=1); snap("liquid-desktop-ring")
def clip():
    return subprocess.run(["powershell", "-NoProfile", "-Command", "Get-Clipboard -Raw"], capture_output=True, text=True, timeout=30).stdout.strip()
def heard(label, *keys, wait=2.5):
    if keys: key(*keys, wait=wait)
    subprocess.run(["powershell", "-NoProfile", "-Command", "Set-Clipboard -Value 'nothing'"], timeout=30)
    key("ins", "ctrl", "x", wait=1.2)
    print(f"  HEARD {label:16} | {clip()!r} | focus {focus()}", flush=True)
def narrator():
    os.startfile(r"C:\Windows\System32\Narrator.exe")
    time.sleep(12); print("  narrator alive", "Narrator.exe" in subprocess.run("tasklist", capture_output=True, text=True).stdout, flush=True); snap("narrator-start")
    # Its welcome window takes the keyboard: close it (and minimise what stays).
    for turn in range(2):
        h, cls = front(); print("  in front:", cls, repr(auto.ControlFromHandle(h).Name), flush=True)
        if cls in ("Progman", "Shell_TrayWnd") or cls.startswith("HarborDock"): break
        u.PostMessageW(H(h), 0x10, 0, 0); time.sleep(3); u.ShowWindow(H(h), 6); time.sleep(2)
    snap("narrator-closed")
    away(); heard("Win+T", "win", "t"); heard("tab", "tab"); heard("tab", "tab"); heard("F6", "f6")
    if until("Quick settings"):
        heard("on quick button"); heard("open quick", "enter"); heard("tab", "tab"); heard("tab", "tab")
        snap("narrator-quick")
        if until("Edit buttons"):
            heard("edit button"); heard("editing", "enter"); heard("home", "home"); heard("move", "ctrl", "right")
        heard("esc", "esc")
    subprocess.run("taskkill /F /IM Narrator.exe", shell=True, capture_output=True)
top = dict(desktop_widgets=["clock-small@300,200", "weather-medium@600,200"])
def widgets():
    away(); press("Win+T", "win", "t", wait=1.5)
    for label, keys in (("Weather", ("right", "left", "left", "right")), ("Resources", ("right", "right", "left", "left"))):
        if until(label):
            for n, way in enumerate(keys):
                press("ctrl+" + way, "ctrl", way, wait=2.5); print("  NOW", names()[:8], flush=True); snap(f"{label}-{n}", (480, 960, 1440, 1080))
section("narrator", {}, narrator)
