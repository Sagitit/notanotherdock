# TEMPORARY: the glass before and after, search's results changing size, and whether an open
# pop-up's glass is drawn again as things move behind it.
from common import *
def wall(name):
    if name == "tahoe":
        import urllib.request
        if not os.path.exists(r"D:\tahoe.bmp"):
            q = urllib.request.Request("https://images.macrumors.com/article-new/2025/05/macos-tahoe-control-center.jpg", headers={"User-Agent": "Mozilla/5.0"})
            src = Image.open(io.BytesIO(urllib.request.urlopen(q, timeout=60).read())).convert("RGB").resize((2000, 1125))
            src.crop((0, 340, 980, 891)).resize((1920, 1080), Image.BICUBIC).save(r"D:\tahoe.bmp")
        u.SystemParametersInfoW(20, 0, r"D:\tahoe.bmp", 3); time.sleep(1.5); return
    if name == "busy": u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5); return
    w, h = 960, 540; im = Image.new("RGB", (w, h)); d = ImageDraw.Draw(im)
    for y in range(h):
        f = y / h
        d.line([(0, y), (w, y)], fill=(int(252 - 14 * f), int(246 - 20 * f), int(236 - 10 * f)))
    for i, c in enumerate([(245, 215, 190), (200, 225, 245), (255, 255, 255)]):
        d.ellipse((i * 330 - 80, 360 - i * 60, i * 330 + 260, 640 - i * 30), fill=c)
    f = rf"D:\{name}.bmp"; im.resize((1920, 1080), Image.BICUBIC).save(f); u.SystemParametersInfoW(20, 0, f, 3); time.sleep(1.5)
u.FindWindowW.restype = H
def seen(n):
    h = u.FindWindowW(n, None); return bool(h and u.IsWindowVisible(H(h)))
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.6)
def key(c): u.keybd_event(c, 0, 0, 0); u.keybd_event(c, 0, 2, 0)
def search(): u.keybd_event(18, 0, 0, 0); key(32); u.keybd_event(18, 0, 2, 0)
def openpanel(cls):
    for x in range(1890, 1300, -14):
        at(x, 14); down()
        if seen(cls): return True
        if seen("HarborDockQuickSettings") or seen("HarborDockCalendar"): esc()
    return False
def panel(cls):
    print("Z STAT", cls, openpanel(cls)); u.SetCursorPos(500, 500); time.sleep(1.5)
    g = ImageGrab.grab((1360, 0, 1920, 860)); esc(); return g
def sheet(k, rows):
    a = rows[0][0]; im = Image.new("RGB", ((a.width + 8) * len(rows[0]) - 8, (a.height + 8) * len(rows)), (255, 0, 255))
    for y, row in enumerate(rows):
        for x, g in enumerate(row): im.paste(g, (x * (a.width + 8), y * (a.height + 8)))
    send(k, im)
FIND = (600, 480, 1320, 1080)
def opts(theme, **more): return dict(background_color="liquid", theme=theme, glass_theme=theme, show_in_recordings=True, top_bar=True, liquid_follow=True, search_shortcut="alt_space", **more)
# Colours: rows are wallpapers, left the dock as released, right the new one.
got = {}
LOOKS = (("busy", "dark"), ("tahoe", "dark"), ("pale", "light"))
for paper, theme in LOOKS:
    wall(paper)
    for which in ("before", "after"):
        p = start(which, rf"D:\out\{which}{paper}", **opts(theme, liquid_widgets="glass"))
        got[paper, which, "dock"] = shot()
        g = ImageGrab.grab((0, 0, 1920, 48)); both = Image.new("RGB", (960, 96)); both.paste(g.crop((0, 0, 960, 48)), (0, 0)); both.paste(g.crop((960, 0, 1920, 48)), (0, 48)); got[paper, which, "bar"] = both
        got[paper, which, "quick"] = panel("HarborDockQuickSettings")
        got[paper, which, "center"] = panel("HarborDockCalendar")
        u.SetCursorPos(760, 1040); time.sleep(1); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.5)
        got[paper, which, "menu"] = ImageGrab.grab((480, 600, 1200, 1080)); esc(); stop(p)
        p = start(which, rf"D:\out\cards{which}{paper}", **opts(theme, liquid_widgets="glass", weather=False, resources=False, now_playing=False, desktop_widgets=["weather-medium@120,120", "batteries-small@520,120", "clock-small@720,120"]))
        got[paper, which, "cards"] = ImageGrab.grab((80, 80, 960, 340)); stop(p)
for part in ("dock", "bar", "quick", "center", "menu", "cards"):
    sheet(f"col-{part}", [[got[paper, w, part] for w in ("before", "after")] for paper, _ in LOOKS])
# Search: the results' glass as they grow and shrink. Columns: open, 60 ms after typing, 1.5 s
# after, then again with letters nothing matches. Rows: released, new.
for paper in ("tahoe", "busy"):
    wall(paper); rows = []
    for which in ("before", "after"):
        p = start(which, rf"D:\out\find{which}{paper}", **opts("dark"))
        search(); time.sleep(2.0); row = [ImageGrab.grab(FIND)]
        for word in ("NOTEP", "QZXJV"):
            for c in word: key(ord(c)); time.sleep(.04)
            time.sleep(.06); row.append(ImageGrab.grab(FIND)); time.sleep(1.5); row.append(ImageGrab.grab(FIND))
        for i in range(10): key(8); time.sleep(.04)
        time.sleep(1.5); row.append(ImageGrab.grab(FIND)); print("Z STAT search", which, seen("HarborDockSearch"))
        esc(); esc(); rows.append(row); stop(p)
    sheet(f"find-{paper}", rows)
# The control center's editing view.
wall("tahoe"); edits = []
for which in ("before", "after"):
    p = start(which, rf"D:\out\edit{which}", **opts("dark"))
    openpanel("HarborDockQuickSettings"); u.SetCursorPos(500, 500); time.sleep(2)
    at(1731, 435); down(); time.sleep(.08); early = ImageGrab.grab((1360, 0, 1920, 1080)); time.sleep(2)
    u.SetCursorPos(500, 500); time.sleep(1); edits.append([early, ImageGrab.grab((1360, 0, 1920, 1080))]); esc(); esc(); stop(p)
sheet("editing", edits)
# With the dock left out of recordings (so its glass copies the screen): are the lens pictures
# of an open pop-up drawn again while a window behind it changes? (A screenshot can't show the
# glass then, so this counts its pictures.)
os.environ["HARBOR_LENS_TRACE"] = "1"
def drew(out):
    return sum(open(f, errors="replace").read().count("lens drew " + k) for k in ("Panel", "Card", "Bar", "Dock") for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True))
def kinds(out):
    t = "".join(open(f, errors="replace").read() for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True))
    return {k: t.count("lens drew " + k) for k in ("Panel", "Card", "Bar", "Dock")}
behind = "import tkinter as t,sys\nr=t.Tk();r.overrideredirect(True);r.geometry('1920x1000+0+60')\nc=['#c0392b','#2980b9','#27ae60','#f1c40f'];n=[0]\ndef step():\n n[0]+=1;r.configure(bg=c[n[0]%4]);r.after(80,step)\n" + "if len(sys.argv)>1: step()\nelse: r.configure(bg='#2980b9')\nr.after(60000,r.destroy);r.mainloop()"
for name, how in (("search", "search"), ("control center", "quick"), ("notification center", "center")):
    for moving in (False, True):
        out = rf"D:\out\live{how}{int(moving)}"
        for f in glob.glob(cfgd + r"\**\*.log", recursive=True): os.remove(f)
        p = start("after", out, **dict(opts("dark"), show_in_recordings=False))
        w = subprocess.Popen([sys.executable, "-c", behind] + (["go"] if moving else [])); time.sleep(2)
        if how == "search": search(); time.sleep(1)
        else: openpanel("HarborDockQuickSettings" if how == "quick" else "HarborDockCalendar"); u.SetCursorPos(500, 500)
        time.sleep(2); a = kinds(out); time.sleep(3); b = kinds(out)
        print("Z STAT live", name, "behind moving" if moving else "behind still", "pictures drawn in 3 s", {k: b[k] - a[k] for k in b})
        esc(); esc(); w.kill(); stop(p)
del os.environ["HARBOR_LENS_TRACE"]
