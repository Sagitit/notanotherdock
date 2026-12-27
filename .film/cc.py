# TEMPORARY: the control center while its controls move and change size, picture by picture.
from common import *
import common
common.TEST = "1"
u.FindWindowW.restype = H
exec(open(r".film\glass.py").read().split("def seen(n):")[0].split("common.TEST = \"1\"")[1])   # the striped wallpaper
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def openpanel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): return True
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.8)
    return False
def names(h):
    ps = r'''Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$w=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr][int64]$env:HW)
foreach($x in $w.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){ $r=$x.Current.BoundingRectangle; "{0}|{1}|{2}|{3}|{4}" -f $x.Current.Name,$r.X,$r.Y,$r.Width,$r.Height }'''
    out = subprocess.run(["powershell", "-NoProfile", "-Command", ps], env=dict(os.environ, HW=str(h)), capture_output=True, text=True, errors="replace").stdout
    got = []
    for l in out.splitlines():
        p = l.split("|")
        if len(p) == 5:
            try: got.append((p[0], float(p[1]), float(p[2]), float(p[3]), float(p[4])))
            except ValueError: pass
    return got
BOX = (1380, 30, 1920, 1040)
def drawn():
    got = {"lens": [], "copy": []}
    for f in glob.glob(r"D:\out\**\harbor-dock.log", recursive=True):
        for l in open(f, errors="replace"):
            for k in got:
                if "Z DRAW " + k in l: got[k].append(l)
    return {k: len(v) for k, v in got.items()}
def forget():
    for f in glob.glob(r"D:\out\**\harbor-dock.log", recursive=True):
        try: os.remove(f)
        except OSError: pass
def film(name, act, secs, n=18):
    frames = []; done = threading.Event()
    def watch():
        while not done.is_set(): frames.append((time.time(), ImageGrab.grab(BOX).convert("RGB")))
    t = threading.Thread(target=watch); t.start(); time.sleep(.3)
    forget(); t0 = time.time(); act(); time.sleep(secs); done.set(); t.join()
    print("Z STAT", name, "glass drawn", drawn())
    steps, last = [], frames[0][1]
    for i, (_, f) in enumerate(frames):
        if ImageChops.difference(f, last).convert("L").point(lambda v: 255 if v > 24 else 0).histogram()[255] > 400: steps.append(i)
        last = f
    pick = steps if len(steps) <= n else [steps[int(k * (len(steps) - 1) / (n - 1))] for k in range(n)]
    pick = pick + [len(frames) - 1]
    w, h = frames[0][1].size
    sheet = Image.new("RGB", (6 * (w + 6), ((len(pick) + 5) // 6) * (h + 6)), (255, 0, 255))
    for k, i in enumerate(pick): sheet.paste(frames[i][1], ((k % 6) * (w + 6), (k // 6) * (h + 6)))
    print("Z STAT", name, "frames", len(frames), "changing", len(steps), "shown ms", [int((frames[i][0] - t0) * 1000) for i in pick])
    send(name, sheet.resize((sheet.width // 2, sheet.height // 2)))
def drag(a, b, secs=.7):
    u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, 41):
        u.SetCursorPos(int(a[0] + (b[0] - a[0]) * i / 40), int(a[1] + (b[1] - a[1]) * i / 40)); time.sleep(secs / 40)
    time.sleep(.3); u.mouse_event(4, 0, 0, 0, 0)
for which in [w for w in ("before", "full") if os.path.exists(rf"D:\run\{w}\dockhunt.exe")]:
    u.SystemParametersInfoW(20, 0, r"D:\stripes.bmp", 3); time.sleep(1.5)
    p = start(which, rf"D:\out\cc{which}", background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True, liquid_follow=False, liquid_bend=40.0, liquid_blur=2.0, liquid_dark=0.0, liquid_rim=0.0, liquid_vivid=1.6, liquid_widgets="glass")
    u.SetCursorPos(960, 300); time.sleep(1)
    print("Z STAT", which, "control center", openpanel("HarborDockQuickSettings")); u.SetCursorPos(1300, 500); time.sleep(2)
    h = u.FindWindowW("HarborDockQuickSettings", None)
    es = names(h)
    for e in es: print("UIA cc", which, e)
    edit = [e for e in es if e[0].startswith("Edit")]
    if not edit: print("Z STAT", which, "no edit button"); stop(p); continue
    e = edit[-1]; spot = (int(e[1] + e[3] / 2), int(e[2] + e[4] / 2))
    def click(): u.SetCursorPos(*spot); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); u.SetCursorPos(1300, 500)
    film(f"edit-{which}", click, 2.0)
    # The controls the person saw go dark: added, then each made another size and back.
    es = names(h)
    for x in es: print("UIA edit", which, x)
    def tap(x, y): u.SetCursorPos(x, y); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); u.SetCursorPos(1300, 500)
    for label, spot_ in (("night", (1648, 396)), ("access", (1874, 396))):
        film(f"add{label}-{which}", lambda: tap(*spot_), 1.4, 12)
        for x in names(h): print("UIA added", which, label, x)
        pic(f"added{label}-{which}", BOX)
    def tile(word, fallback):
        got = [x for x in names(h) if word in x[0].lower() and x[4] >= 40]
        return got[0][1:] if got else fallback
    for label, word, fallback, by in (("night", "night", (1768, 266, 64, 64), (80, 0)), ("dark", "dark mode", (1768, 190, 64, 64), (80, 0)), ("power", "power mode", (1616, 266, 140, 64), (-80, 0)), ("access", "accessib", (1844, 266, 64, 64), (0, 90))):
        x, y, wide, tall = tile(word, fallback); grip = (int(x + wide - 8), int(y + tall - 8))
        print("Z STAT", which, "resizing", label, (x, y, wide, tall))
        film(f"size{label}-{which}", lambda: drag(grip, (grip[0] + by[0], grip[1] + by[1])), 1.6, 18)
        x, y, wide, tall = tile(word, (x, y, wide + by[0], tall + by[1])); grip = (int(x + wide - 8), int(y + tall - 8))
        film(f"back{label}-{which}", lambda: drag(grip, (grip[0] - by[0], grip[1] - by[1])), 1.6, 18)
    u.SetCursorPos(1300, 500); time.sleep(2); pic(f"after-{which}", BOX)
    logs(rf"D:\out\cc{which}"); stop(p)
