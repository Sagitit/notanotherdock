# TEMPORARY: the two light-or-dark choices side by side, then each part's own glass, set in Settings.
exec(open(r".film\glass.py").read().split("# (The last:")[0])
exec("def names(h):" + open(r".film\cc.py").read().split("def names(h):")[1].split("BOX = ")[0])
def shots(which, tag, **more):
    u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
    p = start(which, rf"D:\out\{tag}", **opts(move_hint_seen=True, **more))
    u.SetCursorPos(960, 300); time.sleep(1.5)
    send(f"dock-{tag}", ImageGrab.grab(DOCK).convert("RGB"))
    u.SetCursorPos(760, 1040); time.sleep(1.2); menu(); time.sleep(1.2)
    send(f"menu-{tag}", ImageGrab.grab((480, 560, 1120, 1080)).convert("RGB")); esc(); esc()
    search(); time.sleep(2.0); send(f"search-{tag}", ImageGrab.grab((600, 480, 1320, 1080)).convert("RGB")); esc(); esc()
    u.SetCursorPos(960, 300); time.sleep(1)
    print("Z STAT", tag, "control center", openpanel("HarborDockQuickSettings")); u.SetCursorPos(500, 400); time.sleep(2)
    send(f"control-{tag}", ImageGrab.grab((1400, 40, 1920, 800)).convert("RGB")); esc()
    return p
stop(shots("full", "now"))
stop(shots("dark", "alldark"))
# Settings: the switch off, Menus picked, two of its sliders moved.
def window(cls):
    for _ in range(40):
        h = u.FindWindowW(cls, None)
        if h and u.IsWindowVisible(H(h)): return h
        time.sleep(.25)
def find(h, word):
    got = [x for x in names(h) if x[0].lower().startswith(word.lower()) and x[3] > 4 and x[4] > 4]
    print("UIA find", word, got[:3])
    return got[0] if got else None
def click(x, y): u.SetCursorPos(int(x), int(y)); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.2)
def middle(n, fx=.5): click(n[1] + n[3] * fx, n[2] + n[4] / 2)
def saved():
    c = json.load(open(cfgd + r"\config.json"))
    return {k: c.get(k) for k in ("liquid_same", "liquid_parts", "liquid_bend", "liquid_dark")}
u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
p = start("full", r"D:\out\ui", **opts(move_hint_seen=True))
subprocess.Popen([r"D:\run\full\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\ui", TMP=r"D:\out\ui", HARBOR_LIQUID_TEST="1"))
h = window("HarborDockSettings"); print("Z STAT settings window", bool(h)); time.sleep(3)
r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); box = (r.left, r.top, r.right, r.bottom)
def snap(name): time.sleep(.6); send(name, ImageGrab.grab(box).convert("RGB"))
def show(word):
    # Scrolls until the row is on the page, whichever way it is.
    for _ in range(20):
        n = find(h, word)
        if n and box[1] + 130 < n[2] and n[2] + n[4] < box[3] - 30: return n
        down = not n or n[2] + n[4] >= box[3] - 30
        u.SetCursorPos((box[0] + box[2]) // 2 + 150, (box[1] + box[3]) // 2); u.mouse_event(0x800, 0, 0, C.c_ulong((-120 if down else 120) & 0xffffffff), 0); time.sleep(.7)
    print("Z STAT not on the page:", word)
snap("ui-page")
n = show("Same glass everywhere"); snap("ui-same")
if n: middle(n, .97)
print("Z STAT switch off:", saved()); snap("ui-off")
n = show("Change the glass of")
if n:
    middle(n, .9)
    m = window("HarborDockMenu"); snap("ui-picker")
    item = find(m, "Menus") if m else None
    if item: middle(item)
snap("ui-menus")
for word, at_ in (("Tint strength", .85), ("Edge bending", .15)):
    n = show(word)
    if n: middle(n, at_)
    print("Z STAT", word, "for menus:", saved())
snap("ui-changed")
n = show("Match the dock"); snap("ui-match")
u.SendMessageW(H(h), 0x10, 0, 0); time.sleep(1.5)
print("Z STAT after closing:", saved())
u.SetCursorPos(760, 1040); time.sleep(1.2); menu(); time.sleep(1.2)
send("menu-own", ImageGrab.grab((480, 560, 1120, 1080)).convert("RGB")); esc(); esc()
send("dock-own", ImageGrab.grab(DOCK).convert("RGB"))
logs(r"D:\out\ui")
stop(p)
