from common import *
import traceback, ctypes as C
def move(x, y): u.SetCursorPos(int(x), int(y))
def dn(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
def click(t=.09): dn(); time.sleep(t); up()
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0)
def lines(f):
    try: return [l.strip().split("|") for l in open(f, errors="replace")]
    except FileNotFoundError: return []
def rec(name, box, secs, act, n=21, cols=3):
    t0 = time.time(); fr = [(0, ImageGrab.grab(box))]
    th = threading.Thread(target=act); th.start()
    while time.time() - t0 < secs: g = ImageGrab.grab(box); fr.append(((time.time() - t0) * 1000, g))
    th.join()
    dif = [i for i in range(1, len(fr)) if ImageChops.difference(fr[i][1], fr[i - 1][1]).point(lambda v: 255 if v > 24 else 0).getbbox()]
    a, b = (max(dif[0] - 1, 0), dif[-1]) if dif else (0, len(fr) - 1)
    pick = sorted({a + round((b - a) * i / (n - 1)) for i in range(n)})
    w, h = fr[0][1].size
    sh = Image.new("RGB", (cols * (w + 3), -(-len(pick) // cols) * (h + 3)), (255, 0, 255)); d = ImageDraw.Draw(sh)
    for i, k_ in enumerate(pick):
        x, y = i % cols * (w + 3), i // cols * (h + 3); sh.paste(fr[k_][1], (x, y))
        d.rectangle((x, y, x + 30, y + 10), fill=(0, 0, 0)); d.text((x + 2, y), f"{fr[k_][0]:.0f}", fill=(255, 255, 255))
    print("Z STAT", name, "frames", len(fr), "changing", len(dif), "from", round(fr[a][0]), "to", round(fr[b][0]), flush=True); send(name, sh)
out = r"D:\out\moves"
common = dict(background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", show_in_recordings=False, magnification=1.0, auto_hide=False, window_previews=False, weather=False, resources=False, now_playing=False, stocks=False, battery_hub=False, claude_usage=False, codex_usage=False, pinned=base["pinned"][:3])
def settings():
    p = start("after", out, **common, top_bar=False)
    subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST=TEST)); time.sleep(8)
    u.FindWindowW.restype = H
    h = H(u.FindWindowW("HarborDockSettings", None)); u.SetForegroundWindow(h); time.sleep(1)
    o = W.POINT(0, 0); u.ClientToScreen(h, C.byref(o))
    move(o.x + 600, o.y + 400); time.sleep(.3); move(o.x + 610, o.y + 405); time.sleep(.8)
    got = lines(r"D:\tabs.txt")
    tabs = [(l[1], o.x + float(l[2]), o.y + float(l[3]), o.x + float(l[4]), o.y + float(l[5])) for l in got if l[0] == "tab"]
    toggles = [(l[1], o.x + float(l[2]), o.y + float(l[3]), o.x + float(l[4]), o.y + float(l[5])) for l in got if l[0] == "toggle"]
    print("Z STAT tabs", tabs, "toggles", toggles, flush=True)
    mid = [((t[1] + t[3]) / 2, (t[2] + t[4]) / 2) for t in tabs]
    box = (int(tabs[0][1]) - 20, int(tabs[0][2]) - 20, int(tabs[-1][3]) + 20, int(tabs[0][4]) + 20)
    def go(i): move(*mid[i]); time.sleep(1.2)
    go(2); rec("tab-click", box, 1.2, lambda: (time.sleep(.2), click()))
    go(0); move(*mid[0]); click(); time.sleep(1.2)
    def quick():
        for i in (1, 3, 2): move(*mid[i]); time.sleep(.02); click(.05); time.sleep(.09)
    go(1); rec("tab-quick", box, 1.4, quick, n=27)
    move(*mid[0]); click(); time.sleep(1.2)
    def hold(): move(*mid[2]); time.sleep(.15); dn(); time.sleep(.7); up()
    rec("tab-hold-other", box, 1.5, hold, n=21); time.sleep(1)
    def drag():
        time.sleep(.2); dn(); time.sleep(.4)
        for k_ in range(1, 41): move(mid[2][0] + (mid[0][0] - mid[2][0]) * k_ / 40, mid[2][1]); time.sleep(.015)
        time.sleep(.3); up()
    go(2); rec("tab-drag-from-pill", box, 2.0, drag, n=30)
    move(*mid[0]); click(); time.sleep(1.5)
    if toggles:
        t = toggles[0]; y = (t[2] + t[4]) / 2; r_ = t[3]; tb = (int(r_) - 90, int(y) - 30, int(r_) + 20, int(y) + 30)
        for n_, x in (("switch-click-end", r_ - 6), ("switch-click-end2", r_ - 48), ("switch-click-knob", r_ - 36)):
            move(x, y); time.sleep(1); rec(n_, tb, 1.2, lambda: (time.sleep(.2), click(.25)), n=12, cols=6); time.sleep(.8)
    subprocess.run(["taskkill", "/F", "/IM", "dockhunt.exe"], capture_output=True); time.sleep(2)
def white():
    Image.new("RGB", (1920, 1080), (236, 238, 242)).save(r"D:\white.bmp"); u.SystemParametersInfoW(20, 0, r"D:\white.bmp", 3); time.sleep(2)
def wall(): u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(2)
def center():
    cw = ["weather-medium", "stocks-medium", "calendar-small", "clock-small", "clock-medium", "batteries-medium"]
    for bg in ("wall", "white"):
        (wall if bg == "wall" else white)()
        cfg = dict(common, top_bar=True, weather_city="London", center_widgets=cw, liquid_widgets="color")
        if os.path.exists(r"D:\bar.txt"): os.remove(r"D:\bar.txt")
        p = start("after", out, **cfg); move(960, 500); time.sleep(8)
        spot = {l[0]: (int(l[1]), int(l[2])) for l in lines(r"D:\bar.txt") if len(l) == 3}
        print("Z STAT bar", spot, flush=True)
        move(*spot["clock"]); time.sleep(.4); click(); time.sleep(6); move(1100, 600); time.sleep(1)
        box = (1180, 30, 1920, 1080)
        a = ImageGrab.grab(box)
        json.dump(dict(base, **dict(cfg, liquid_widgets="glass")), open(cfgd + r"\config.json", "w")); time.sleep(4)
        b = ImageGrab.grab(box)
        two = Image.new("RGB", (a.width * 2 + 10, a.height), (255, 0, 255)); two.paste(a, (0, 0)); two.paste(b, (a.width + 10, 0)); send(f"center-{bg}-colour-glass", two)
        e = lines(r"D:\edit.txt")
        if e:
            move(int(e[0][0]), int(e[0][1])); time.sleep(.4); click(); time.sleep(4); move(300, 60); time.sleep(.5)
            send(f"center-{bg}-gallery-glass", ImageGrab.grab())
            json.dump(dict(base, **cfg), open(cfgd + r"\config.json", "w")); time.sleep(4)
            send(f"center-{bg}-gallery-colour", ImageGrab.grab())
        stop(p)
def panel():
    wall(); got = []
    for look in ("color", "glass"):
        cfg = dict(common, top_bar=False, weather=True, weather_city="London", liquid_widgets=look)
        if os.path.exists(r"D:\spots.txt"): os.remove(r"D:\spots.txt")
        p = start("after", out, **cfg); move(400, 1040); time.sleep(8); move(410, 1045); time.sleep(1)
        w = [l for l in lines(r"D:\spots.txt") if l[0] == "widget" and l[1] == "Weather"]
        x, y = int(w[0][2]), int(w[0][3]); move(x, y); time.sleep(1); click(); time.sleep(3)
        got.append(ImageGrab.grab((max(x - 260, 0), y - 520, min(x + 260, 1920), y + 40))); stop(p)
    two = Image.new("RGB", (got[0].width + got[1].width + 10, got[0].height), (255, 0, 255)); two.paste(got[0], (0, 0)); two.paste(got[1], (got[0].width + 10, 0)); send("panel-colour-glass", two)
for f in (settings, center, panel):
    try: f()
    except Exception: traceback.print_exc()
    subprocess.run(["taskkill", "/F", "/IM", "dockhunt.exe"], capture_output=True); time.sleep(2)
logs(out)
