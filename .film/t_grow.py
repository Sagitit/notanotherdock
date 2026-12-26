from skit import *
import winreg
# Settings growing out of what opened it and going back, in every way it can be opened, and in a hurry.
two = len(sys.argv) > 1; out = r"D:\out\grow"; S_ = "HarborDockSettings"; T = dict(top_bar=True, stocks=False, clock_seconds=False, center_widgets=["calendar-medium", "clock-small"], display="all" if two else "main"); p = start("after", out, **look(**T)); time.sleep(8); esc(1)
hw = lambda: [h for h in win(S_) if u.IsWindowVisible(H(h))]
def spawn(): return subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out))
def close_(): [u.PostMessageW(H(h), 0x10, 0, 0) for h in hw()]
def cloaked(h): v = W.DWORD(); dwm.DwmGetWindowAttribute(H(h), 14, C.byref(v), 4); return v.value
def there(name, wait=1.6):
    # Really on the screen: one window, shown, not cloaked, no moving picture left, and its page is what's seen.
    time.sleep(wait); h = hw(); ok = len(h) == 1 and not cloaked(h[0]) and not win("HarborDockGrow") and not u.IsHungAppWindow(H(h[0])) and not u.IsIconic(H(h[0])); info = (len(h), [cloaked(x) for x in h], win("HarborDockGrow"), p.poll())
    if ok: r = rect(S_); g = ImageGrab.grab(all_screens=True).crop((r[0] - VX, r[1] - VY, r[2] - VX, r[3] - VY)); d, _ = far(g, BACK.crop((r[0] - VX, r[1] - VY, r[2] - VX, r[3] - VY)), 24); ok = d > 6000; info = (r, "pixels of it", d); under_ = under((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); ok = ok and under_ == S_; info += (under_, "keyboard:", u.GetForegroundWindow() == h[0])
    check(name, ok, info)
    if not ok: send("bad-" + re.sub(r"\W+", "-", name)[:40], ImageGrab.grab(all_screens=True).resize((VW // 2, VH // 2)))
    return ok
def gone(name, wait=1.2):
    time.sleep(wait); check(name + ": gone", not win(S_) and not win("HarborDockGrow"), (win(S_), win("HarborDockGrow")))
def button(): s = rect(S_); u.SetCursorPos(s[0] + 29, s[1] + 27); time.sleep(.25); click()
def item(text):
    # Rests on it in the menu that's open.
    for _ in range(15):
        r = next((r for n, r in menu() if text in n), None)
        if r and menu_up(): u.SetCursorPos(int((r[0] + r[2]) / 2) + 1, int((r[1] + r[3]) / 2)); u.mouse_event(1, 1, 0, 0, 0); time.sleep(.45); return True
        time.sleep(.1)
    say("not in the menu:", text, [n for n, _ in menu()]); return False
def bar_icon(): nudge(*mid("Dock")); time.sleep(.3); down(); return item("ettings")
def tray_icon():
    for n in [n for n in parts() if n.startswith("Tray")]:
        nudge(*mid(n)); time.sleep(.4); down(); time.sleep(.5)
        if menu_up() and any("ettings" in q for q, _ in menu()): return item("ettings")
        esc(2)
    return False
def widget_menu(): nudge(*mid("Widget(Weather)")); time.sleep(.4); right(); return item("ettings")
def no_calendar(): nudge(*mid("Clock")); time.sleep(.4); down(); time.sleep(1.8); r = next(r for n, r in cards() if n.startswith("calendar")); nudge(*cen(r)); time.sleep(.5); return True
def dock_menu(): nudge(*(zmid("Apps")[0] - 60, SH - 30)); time.sleep(.5); right(); return item("ettings") or item("ustomize")
def ways():
    global BACK
    for name, way in (("the icon in the bar", bar_icon), ("its own icon by the clock", tray_icon), ("a widget's menu", widget_menu), ("the calendar card", no_calendar)):
        nudge(300, 700); time.sleep(.6); BACK = allscreens(); t = re.sub(r"\W+", "-", name)
        try: ok = way()
        except Exception as e: ok = False; say(repr(e))
        if not ok: check("found: " + name, False); send("not-found-" + t, ImageGrab.grab((960, 0, 1920, 700))); esc(3); continue
        film("open-" + t, [(.15, click)], (0, 0, 1920, 1080), 1.3, 5); there("from " + name); film("close-" + t, [(.1, close_)], (0, 0, 1920, 1080), .9, 5); gone("closed, from " + name); esc(2)
    BACK = allscreens(); film("open-by-itself", [(.05, spawn)], (0, 0, 1920, 1080), 1.6, 5); there("started a second time"); button(); gone("closed by its button")
def hurry():
    global BACK
    conf(**look(**T)); nudge(300, 700); time.sleep(1); BACK = allscreens()
    for gap in (0, .03, .08, .15, .25, .35, .5):
        # Reopened from the menu while it goes back.
        spawn() if not hw() else None; time.sleep(2.2)
        if not bar_icon(): check("menu", False); esc(2); continue
        close_(); time.sleep(gap); click(); there(f"reopened {int(gap * 1000)} ms after closing"); close_(); time.sleep(1)
    for gap in (0, .02, .06, .12, .2, .3, .4, .5):
        if not bar_icon(): check("menu", False); esc(2); continue
        click(); t = time.time()
        while not hw() and time.time() - t < 3: time.sleep(.002)
        time.sleep(gap); close_(); gone(f"closed {int(gap * 1000)} ms after it came"); bar_icon(); click(); there("and opens again"); close_(); time.sleep(1)
    for gap in (.02, .15, .3):
        # Opened twice, and minimized on the way.
        bar_icon(); click(); time.sleep(gap); spawn(); there(f"asked for twice, {int(gap * 1000)} ms apart", 2.5); close_(); time.sleep(1); bar_icon(); click(); t = time.time()
        while not hw() and time.time() - t < 3: time.sleep(.002)
        time.sleep(gap); [u.ShowWindow(H(h), 6) for h in hw()]; time.sleep(1.2); spawn(); there(f"minimized {int(gap * 1000)} ms after it came, then opened", 2.5); close_(); time.sleep(1)
    spawn(); time.sleep(2.5); [u.ShowWindow(H(h), 6) for h in hw()]; time.sleep(1); [u.PostMessageW(H(h), 0x10, 0, 0) for h in win(S_)]; gone("closed while minimized"); bar_icon(); click(); there("and opens after that"); close_(); close_(); gone("closed twice at once")
    # The background changes on the way.
    for gap in (.05, .2, .35):
        for a, b in (("liquid", "acrylic"), ("acrylic", "liquid")):
            quick_conf(**look(**dict(T, background_color=a))); time.sleep(2.5); BACK = allscreens(); spawn(); t = time.time()
            while not hw() and time.time() - t < 4: time.sleep(.002)
            time.sleep(gap); quick_conf(**look(**dict(T, background_color=b))); there(f"{a} to {b} {int(gap * 1000)} ms after it came", 3); close_(); time.sleep(1.2)
    quick_conf(**look(**T)); time.sleep(3); alive(p, "in a hurry")
def typing():
    # Typed, closed and opened again at once: it's there.
    global BACK
    for i, gap in enumerate((0, .1, .25)):
        BACK = allscreens(); spawn(); time.sleep(2.6); page(5)
        if not any(r[0] == "row" and r[1] == "weather_city" for r in rows()): r, _ = show_row("weather"); s = rect(S_); at(s[0] + 420, (r[1] + r[3]) // 2); down(); time.sleep(.6)
        r, _ = show_row("weather_city"); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); key(0x23); [key(8) for _ in range(12)]; w = ("PARIS", "CAIRO", "ROME")[i]; [key(ord(c)) for c in w]; button(); time.sleep(gap); spawn(); there(f"typed, reopened {int(gap * 1000)} ms after", 2.6); c = cfg().get("weather_city"); check(f"typed text kept ({int(gap * 1000)} ms)", c and c.lower() == w.lower(), (w, c)); close_(); time.sleep(1)
def often():
    # Closed by its button and asked for again at once, many times: with something typed or not, in both looks.
    global BACK
    for g in ("liquid", "acrylic"):
        quick_conf(**look(**dict(T, background_color=g))); time.sleep(3); off(); BACK = allscreens()
        for typed_ in (True, False):
            lost = []
            for i in range(16):
                spawn(); time.sleep(2.2); s = rect(S_)
                if not s: lost.append(("didn't come", i)); continue
                if typed_:
                    page(5)
                    if not any(r[0] == "row" and r[1] == "weather_city" for r in rows()): r, _ = show_row("weather"); at(s[0] + 420, (r[1] + r[3]) // 2); down(); time.sleep(.6)
                    r, _ = show_row("weather_city"); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); key(0x23); key(0x41 + i)
                t = time.time(); u.SetCursorPos(*((s[0] + 29, s[1] + 27) if g == "liquid" else (s[2] - 21, s[1] + 14))); time.sleep(.25); click(); time.sleep((i % 8) * .01); spawn(); seen = []; t = time.time()
                while time.time() - t < 2.4: v = (len(win(S_)), len(hw())); seen.append((round(time.time() - t, 2), v)) if not seen or seen[-1][1] != v else None; time.sleep(.004)
                if not hw() or cloaked(hw()[0]): lost.append((i, (i % 8) * 10, seen, [cloaked(h) for h in win(S_)]))
                close_(); time.sleep(1)
            check(f"{g}, {'typed' if typed_ else 'nothing typed'}: comes back each time", not lost, lost)
def many():
    a = stat(p)
    for i in range(40): spawn(); time.sleep(.55 + .1 * (i % 5)); close_(); time.sleep(.3)
    time.sleep(5); close_(); time.sleep(1); b = stat(p); say("opened 40 times", a, b); check("no growth", b["handles"] - a["handles"] < 120 and b["mb"] - a["mb"] < 40, (a, b)); gone("after 40 times")
def quits():
    global p, BACK
    for when in ("opens", "closes"):
        for gap in (.02, .15, .3):
            nudge(*mid("Dock")); time.sleep(.3); 
            if when == "closes": spawn(); time.sleep(2.5); nudge(*mid("Dock")); time.sleep(.3)
            down()
            if not item("Quit"): check("Quit in the menu", False); esc(2); continue
            if when == "opens":
                spawn(); t = time.time()
                while not hw() and time.time() - t < 4: time.sleep(.002)
            else: close_()
            time.sleep(gap); click(); t = time.time()
            while p.poll() is None and time.time() - t < 8: time.sleep(.05)
            check(f"quit {int(gap * 1000)} ms after it {when}: ends properly", p.poll() == 0, (p.poll(), round(time.time() - t, 1), menu_up())); time.sleep(1); check("nothing left of it", not any(win(c) for c in ("HarborDockWindow", S_, "HarborDockGrow"))); stop(p) if p.poll() is None else None
            p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(9); off()
def larger():
    u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(6)
    global BACK
    try: nudge(300, 700); BACK = allscreens(); bar_icon(); film("open-125", [(.15, click)], (0, 0, 1920, 1080), 1.3, 5); there("at 125%"); film("close-125", [(.1, close_)], (0, 0, 1920, 1080), .9, 5); gone("at 125%")
    finally: u.SystemParametersInfoW(0x9F, 0, None, 1); time.sleep(4)
def second():
    global BACK, SW, SH
    m = []; u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, H, H, C.POINTER(W.RECT), H)(lambda a, d, r, l: m.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0); s = next(x for x in m if x[:2] != (0, 0)); say("displays", m); P = lambda: {r[0]: tuple(map(int, r[1:5])) for r in table(rf"D:\parts_{s[0]}.txt")}; Q = {r[0]: tuple(map(int, r[1:5])) for r in table(r"D:\parts_0.txt")} or parts(); say("bars", P(), Q)
    for i, where in enumerate((P, lambda: Q, P)):
        nudge(300, 700); time.sleep(.6); BACK = allscreens(); r = where()["Dock"]; nudge(*cen(r)); time.sleep(.3); down()
        if not item("ettings"): check("menu on this display", False); send(f"menu-{i}", allscreens()); esc(2); continue
        shootall(f"open-{i}", click); there(f"opened from bar {i}"); say("window at", rect(S_)); shootall(f"close-{i}", close_); gone(f"bar {i}")
    # Opened from one display, moved to the other, closed.
    r = P()["Dock"]; nudge(*cen(r)); time.sleep(.3); down(); item("ettings"); click(); time.sleep(1.5); u.SetWindowPos(H(hw()[0]), None, 400, 200, 0, 0, 0x15); there("moved to the other display"); shootall("close-moved", close_); gone("moved")
    alive(p, "two displays")
def shootall(name, act, secs=1.2):
    fr = []; t0 = time.time(); th = threading.Timer(.1, act); th.start()
    while time.time() - t0 < secs: fr.append(ImageGrab.grab(all_screens=True))
    th.join(); keep = [fr[0]]
    for f in fr[1:]:
        if far(f, keep[-1], 12)[0] > 60: keep.append(f)
    keep = keep[:12]; w, h = VW // 4, VH // 4; sh = Image.new("RGB", (4 * (w + 4), -(-len(keep) // 4) * (h + 4)))
    for i, g in enumerate(keep): sh.paste(g.resize((w, h), Image.LANCZOS), (i % 4 * (w + 4), i // 4 * (h + 4)))
    send(name, sh)
for f in ((second,) if two else (ways, typing)): section(f)
done(p, out)
