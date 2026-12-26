from common import *
import traceback
def anim(on): u.SystemParametersInfoW(0x1043, 0, H(1 if on else 0), 0)
def spots(f=r"D:\spots.txt"):
    out = {}
    for l in open(f, errors="replace"):
        a = l.strip().split("|")
        out[(a[0], a[1]) if a[0] in ("item", "zone", "widget") else a[0]] = (int(a[-2]), int(a[-1]))
    return out
def item(n): return spots()[("item", n)]
def move(x, y): u.SetCursorPos(int(x), int(y))
def press_(): u.mouse_event(2, 0, 0, 0, 0)
def release(): u.mouse_event(4, 0, 0, 0, 0)
def click(): press_(); time.sleep(.05); release()
def rclick(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0)
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0)
def rec(name, box, secs, act=None, n=14):
    """Grabs as fast as it can while `act` runs; sends frames evenly spread over the changing part."""
    t0 = time.time(); fr = []
    th = threading.Thread(target=act) if act else None
    fr.append((0, ImageGrab.grab(box)))
    if th: th.start()
    while time.time() - t0 < secs: g = ImageGrab.grab(box); fr.append(((time.time() - t0) * 1000, g))
    if th: th.join()
    dif = [i for i in range(1, len(fr)) if ImageChops.difference(fr[i][1], fr[i - 1][1]).point(lambda v: 255 if v > 24 else 0).getbbox()]
    a, b = (max(dif[0] - 1, 0), dif[-1]) if dif else (0, len(fr) - 1)
    pick = sorted({a + round((b - a) * i / (n - 1)) for i in range(n)})
    w, h = fr[0][1].size; s = min(1.0, 330 / w); w, h = int(w * s), int(h * s); cols = 7
    sh = Image.new("RGB", (cols * (w + 3), -(-len(pick) // cols) * (h + 3)), (255, 0, 255)); d = ImageDraw.Draw(sh)
    for i, k_ in enumerate(pick):
        x, y = i % cols * (w + 3), i // cols * (h + 3); sh.paste(fr[k_][1].resize((w, h), Image.LANCZOS), (x, y))
        d.rectangle((x, y, x + 34, y + 11), fill=(0, 0, 0)); d.text((x + 2, y), f"{fr[k_][0]:.0f}", fill=(255, 255, 255))
    print("Z STAT", name, "frames", len(fr), "changing", len(dif), "from", round(fr[a][0]), "to", round(fr[b][0])); send(name, sh)
def around(p, l=200, t=230, r=200, b=60): return (max(p[0] - l, 0), max(p[1] - t, 0), min(p[0] + r, 1920), min(p[1] + b, 1080))
WID = dict(now_playing=False, weather=True, weather_city="London", resources=False, stocks=False, battery_hub=False, claude_usage=False, codex_usage=False)
def cfg(top, **k):
    return dict(dict(WID, background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0, glass_theme="dark", theme="dark", show_in_recordings=False, top_bar=top,
        magnification=1.25, anim_speed=25.0, auto_hide=False, show_running_apps=True, status_area=True, window_previews=True), **k)
out = r"D:\out\moves"
ONLY = os.environ.get("SCENES", "").split()
def kill(exe): subprocess.run(["taskkill", "/F", "/IM", exe], capture_output=True)
def scene(tag, top, name, fn, **more):
    if ONLY and name not in ONLY: return
    print("Z STAT scene", tag, top, name, flush=True)
    anim(True)
    p = start(tag, out, **cfg(top, **more))
    try:
        move(960, 300); time.sleep(2); fn(f"{tag}-{'bar' if top else 'nobar'}-{name}", top)
    except Exception: traceback.print_exc()
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(1.5)
def sh_press(n, top):
    p = item("Notepad"); move(*p); time.sleep(3)
    rec(n, around(p, 90, 110, 90, 45), 1.6, lambda: (time.sleep(.2), press_(), time.sleep(.8), move(p[0], p[1] - 4)), n=7)
    move(960, 300); release()
def sh_bounce(n, top):
    p = item("Paint"); move(*p); time.sleep(3)
    rec(n, around(p, 70, 170, 70, 45), 13, lambda: (click(), time.sleep(.3), move(960, 300)), n=28); kill("charmap.exe")
def sh_close(n, top):
    subprocess.Popen(["mspaint.exe"]) if os.path.exists(r"C:\Windows\System32\mspaint.exe") else subprocess.Popen(["write.exe"] if os.path.exists(r"C:\Windows\write.exe") else ["winver.exe"]); time.sleep(6)
    s = [k_ for k_ in spots() if k_[0] == "item"]; print("items", s); p = spots()[s[-1]]
    def go():
        time.sleep(.3)
        for e in ("mspaint.exe", "winver.exe", "wordpad.exe"): kill(e)
    rec(n, around(p, 260, 80, 100, 45), 4, go, n=14)
def sh_drag(n, top):
    p = item("Tasks")
    def go():
        move(*p); time.sleep(.4); press_(); time.sleep(.2)
        for i in range(1, 16): move(p[0], p[1] - 11 * i); time.sleep(.05)
        time.sleep(1.2); release()
    rec(n, around(p, 160, 240, 160, 45), 4.5, go, n=21)
def sh_hide(n, top):
    time.sleep(2); box = (610, 900, 1310, 1080)
    move(960, 1079); time.sleep(3); e = item("Notepad")
    rec(n + "-away", box, 3.5, lambda: move(960, 300), n=14)
    time.sleep(2)
    rec(n + "-back", box, 3.5, lambda: move(960, 1079), n=14)
def sh_menu(n, top):
    z = sorted([(int(k_[1]), v) for k_, v in spots().items() if k_[0] == "zone"])
    seen = spots()
    for label, p in (("app", item("Notepad")), ("widget", seen.get(("widget", "Weather"))), ("clock", z[-1][1] if z else None)):
        if p is None: print("Z STAT no", label); continue
        move(*p); time.sleep(3)
        rec(f"{n}-{label}-open", around(p, 200, 330, 200, 45), 2, rclick, n=14); time.sleep(1); esc(); move(960, 300); time.sleep(1.5)
def sh_panels(n, top):
    for w in ("Weather", "Stocks", "Resources"):
        p = spots().get(("widget", w))
        if p is None: print("Z STAT no", w); continue
        move(*p); time.sleep(3)
        rec(f"{n}-{w}", around(p, 260, 460, 260, 45), 3, click, n=14); time.sleep(1); esc(); move(960, 300); time.sleep(2)
def sh_widget(n, top):
    top = top and os.path.exists(r"D:\bar.txt") and "widget" in spots(r"D:\bar.txt")
    p = spots(r"D:\bar.txt")["widget"] if top else spots()[("widget", "Weather")]
    box = (p[0] - 260, 0, p[0] + 260, 460) if top else around(p, 260, 460, 260, 45)
    box = (max(box[0], 0), box[1], min(box[2], 1920), box[3]); move(*p); time.sleep(3)
    rec(n + "-open", box, 4, click, n=14); time.sleep(1.5); rec(n + "-close", box, 2, esc, n=7)
def sh_preview(n, top):
    subprocess.Popen(["notepad.exe"]); time.sleep(5)
    s = item("Notepad"); box = around(s, 220, 330, 220, 45)
    rec(n + "-open", box, 4.5, lambda: move(*s), n=14); time.sleep(1); rec(n + "-close", box, 2.5, lambda: move(960, 300), n=7); kill("notepad.exe")
def panel(n, top, which):
    if top: p = spots(r"D:\bar.txt")["controls" if which == "quick" else "clock"]
    else:
        z = sorted([(int(k_[1]), v) for k_, v in spots().items() if k_[0] == "zone"])
        p = z[-2][1] if which == "quick" else z[-1][1]
    print("click at", p)
    box = (1220, 0, 1920, 820) if top else (1020, 260, 1920, 1080)
    move(*p); time.sleep(3)
    rec(n + "-open", box, 5, click, n=14); time.sleep(2); rec(n + "-close", box, 2.5, esc, n=14)
def sh_gallery(n, top):
    open(r"D:\edit.txt", "w").close()
    if top: p = spots(r"D:\bar.txt")["clock"]
    else: p = sorted([(int(k_[1]), v) for k_, v in spots().items() if k_[0] == "zone"])[-1][1]
    move(*p); time.sleep(3)
    rec(n, (0, 0, 1920, 1080), 3, click, n=7); time.sleep(1.5)
    g = ImageGrab.grab((0, 0, 1920, 1080)).resize((1280, 720), Image.LANCZOS); send(n + "-full", g)
    os.remove(r"D:\edit.txt"); esc(); time.sleep(1); esc(); move(960, 300)
def sh_quick(n, top): panel(n, top, "quick")
def sh_center(n, top): panel(n, top, "center")
SCENES = [("press", sh_press, {}), ("bounce", sh_bounce, {}), ("close", sh_close, {}), ("drag", sh_drag, {}), ("hide", sh_hide, dict(auto_hide=True)),
    ("menu", sh_menu, {}), ("panels", sh_panels, dict(stocks=True, resources=True)), ("widget", sh_widget, {}), ("preview", sh_preview, {}), ("quick", sh_quick, {}), ("center", sh_center, {}), ("gallery", sh_gallery, {})]
for name, fn, more in SCENES:
    for top in (False, True):
        for tag in ("before", "after"): scene(tag, top, name, fn, **more)
# Windows' "Animation effects" off: nothing may move.
def off(n, top):
    anim(False); time.sleep(1)
    sh = dict((s[0], s[1]) for s in SCENES)
    for k_ in ("bounce", "menu", "quick", "center"): sh[k_](n + "-" + k_, top)
    anim(True)
scene("after", False, "off", off)
logs(out)
