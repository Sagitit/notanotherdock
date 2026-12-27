# TEMPORARY: with "Show the dock in recordings" off, does each glass surface follow what's behind
# it? Columns: red behind, then blue (the pop-up stays open), then a white square moved under it.
# Rows: the dock as released, then the new one. Above y=620 the window behind is always grey-green.
from common import *
SHOOT = r"D:\shoot"; os.environ["HARBOR_SHOOT"] = SHOOT
u.FindWindowW.restype = H
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def key(c): u.keybd_event(c, 0, 0, 0); u.keybd_event(c, 0, 2, 0)
def esc(): key(27); time.sleep(.6)
def search(): u.keybd_event(18, 0, 0, 0); key(32); u.keybd_event(18, 0, 2, 0)
def openpanel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): return True
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): esc()
    return False
def behind(low, square=(-1, -1)):
    open(r"D:\behind.txt", "w").write(f"#7d9a8c {low} {square[0]} {square[1]}")
def shoot(box):
    time.sleep(1.5); open(SHOOT, "w").close(); time.sleep(.6); g = ImageGrab.grab(box); os.remove(SHOOT); time.sleep(.3); return g
def three(box, square):
    behind("#d83a2e"); a = shoot(box); behind("#2255d8"); b = shoot(box); behind("#2255d8", square); c = shoot(box); behind("#d83a2e"); return [a, b, c]
def sheet(k, rows):
    a = rows[0][0]; im = Image.new("RGB", ((a.width + 8) * len(rows[0]) - 8, (a.height + 8) * len(rows)), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
    send(k, im)
DOCK, BAR, PANEL, FIND, MENU = (300, 850, 1620, 1080), (960, 0, 1920, 56), (1360, 0, 1920, 860), (600, 480, 1320, 1080), (480, 600, 1200, 1080)
def opts(**more): return dict(dict(background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=False, top_bar=True, liquid_follow=True, search_shortcut="alt_space", liquid_widgets="glass"), **more)
u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
behind("#d83a2e"); win = subprocess.Popen([sys.executable, r".film\behind.py"]); time.sleep(3)
def run(which, out, **more):
    if os.path.exists(SHOOT): os.remove(SHOOT)
    p = start(which, out, **opts(**more)); return p
def search_open(): search(); time.sleep(1.5)
def menu_open(): u.SetCursorPos(760, 1040); time.sleep(1); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.2)
SURFACES = (
    ("dock", DOCK, None, (800, 990), None),
    ("bar", BAR, None, (1500, 0), None),
    ("search", FIND, search_open, (900, 760), "HarborDockSearch"),
    ("quick", PANEL, lambda: (openpanel("HarborDockQuickSettings"), u.SetCursorPos(500, 500)), (1650, 650), "HarborDockQuickSettings"),
    ("center", PANEL, lambda: (openpanel("HarborDockCalendar"), u.SetCursorPos(500, 500)), (1650, 650), "HarborDockCalendar"),
    ("menu", MENU, menu_open, (700, 850), None),
)
got = {}
for which in ("before", "after"):
    for name, box, opening, square, cls in SURFACES:
        p = run(which, rf"D:\out\{which}{name}")
        if opening: opening()
        if cls: print("Z STAT", which, name, "open", seen(cls))
        got[name, which] = three(box, square)
        if cls: print("Z STAT", which, name, "still open", seen(cls))
        if opening: esc(); esc()
        stop(p)
    # The switch turned off while the dock runs.
    p = run(which, rf"D:\out\{which}flip", show_in_recordings=True)
    time.sleep(2); json.dump(dict(base, **opts()), open(cfgd + r"\config.json", "w")); time.sleep(6)
    got["flip-dock", which] = three(DOCK, (800, 990)); search_open(); got["flip-search", which] = three(FIND, (900, 760)); esc(); esc(); stop(p)
    logs(rf"D:\out\{which}flip")
for name in [s[0] for s in SURFACES] + ["flip-dock", "flip-search"]:
    sheet("live-" + name, [got[name, w] for w in ("before", "after")])
win.kill()
# The desktop's cards: only the wallpaper is behind them. Does their glass follow when it changes?
rows = []
for which in ("before", "after"):
    u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
    p = run(which, rf"D:\out\{which}cards", weather=False, resources=False, now_playing=False, desktop_widgets=["weather-medium@120,120", "batteries-small@520,120", "clock-small@720,120"])
    a = shoot((80, 80, 960, 340))
    Image.new("RGB", (1920, 1080), (40, 170, 90)).save(r"D:\green.bmp"); u.SystemParametersInfoW(20, 0, r"D:\green.bmp", 3); time.sleep(5)
    rows.append([a, shoot((80, 80, 960, 340))]); stop(p)
sheet("live-cards", rows)
# How many lens pictures are drawn in 3 s with a moving window behind an open pop-up, and still.
os.environ["HARBOR_LENS_TRACE"] = "1"; os.remove(SHOOT) if os.path.exists(SHOOT) else None
def kinds(out):
    t = "".join(open(f, errors="replace").read() for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True))
    return {k: t.count("lens drew " + k) for k in ("Panel", "Card", "Bar", "Dock")}
cycle = "import tkinter as t,sys\nr=t.Tk();r.overrideredirect(True);r.geometry('1920x1000+0+60')\nc=['#c0392b','#2980b9','#27ae60','#f1c40f'];n=[0]\ndef step():\n n[0]+=1;r.configure(bg=c[n[0]%4]);r.after(80,step)\n" + "if len(sys.argv)>1: step()\nelse: r.configure(bg='#2980b9')\nr.after(60000,r.destroy);r.mainloop()"
for name, opening in (("control center", "HarborDockQuickSettings"), ("notification center", "HarborDockCalendar")):
    for moving in (False, True):
        out = rf"D:\out\count{opening}{int(moving)}"
        for f in glob.glob(cfgd + r"\**\*.log", recursive=True): os.remove(f)
        p = run("after", out)
        w = subprocess.Popen([sys.executable, "-c", cycle] + (["go"] if moving else [])); time.sleep(2)
        openpanel(opening); u.SetCursorPos(500, 500); time.sleep(2); a = kinds(out); time.sleep(3); b = kinds(out)
        print("Z STAT live", name, "behind moving" if moving else "behind still", "pictures drawn in 3 s", {k: b[k] - a[k] for k in b})
        esc(); w.kill(); stop(p)
