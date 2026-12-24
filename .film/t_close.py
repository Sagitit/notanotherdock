from tkit import *
# The Settings window as it comes and goes.
a_ = (C.c_uint * 2)(8, 1); u.SystemParametersInfoW(0x49, 8, a_, 0); paper(); out = r"D:\out\close"; S_ = "HarborDockSettings"; p = start("after", out, **look(background_color="acrylic")); time.sleep(6); off()
hw = lambda: [h for h in win(S_) if u.IsWindowVisible(H(h))]
u.GetWindowLongW.restype = C.c_int
def spawn(): return subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out))
def close_(): [u.PostMessageW(H(h), 0x10, 0, 0) for h in hw()]
def good(name):
    h = hw(); hung = [bool(u.IsHungAppWindow(H(x))) for x in h]; ok = len(h) == 1 and not any(hung)
    if ok:
        try: page(3); a = [r[1] for r in rows() if r[0] == "row"]; page(6); b = [r[1] for r in rows() if r[0] == "row"]; ok = a != b
        except Exception as e: ok = False; hung = repr(e)
    check(name + ": one window, and it answers", ok, (len(h), hung, p.poll()))
def films():
    for g in ("acrylic", "liquid"):
        conf(**look(background_color=g)); off(); film(f"opens-{g}", [(.02, spawn)], (0, 0, 1920, 1080), 2.2, 4, 1); time.sleep(1); h = hw()[0]; st = u.GetWindowLongW(H(h), -16) & 0xffffffff; check(f"{g}: no Windows title bar left on it", st & 0xC00000 != 0xC00000, hex(st)); pic(f"settings-{g}"); film(f"closes-{g}", [(.05, close_)], (0, 0, 1920, 1080), 1, 4, 1); time.sleep(.6); check(f"{g}: gone", not win(S_), win(S_))
def again():
    for gap in (0, .03, .08, .15, .22, .28, .32, .4, .6):
        if not hw(): spawn(); time.sleep(3)
        close_(); time.sleep(gap); spawn(); time.sleep(3); good(f"closed and reopened {int(gap * 1000)} ms later")
    # From the bar's menu: no new process, so quicker still.
    close_(); time.sleep(1); quick_conf(**look()); time.sleep(4)
    for gap in (0, .05, .1, .2, .28, .35):
        if not hw(): spawn(); time.sleep(3)
        at(*mid("Dock")); down(); r = next((r for n, r in menu() if "ettings" in n), None); say([n for n, _ in menu()]) if gap == 0 else None
        if not r: check("Settings in the menu", False); esc(2); break
        u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.2); close_(); time.sleep(gap); click(); time.sleep(3); good(f"reopened from the menu {int(gap * 1000)} ms after closing")
    # Closed as it opens.
    close_(); time.sleep(1)
    for gap in (.05, .1, .2, .3, .5):
        q = spawn(); t = time.time()
        while not win(S_) and time.time() - t < 5: time.sleep(.005)
        time.sleep(gap); [u.PostMessageW(H(h), 0x10, 0, 0) for h in win(S_)]; time.sleep(1.5); check(f"closed {int(gap * 1000)} ms after it's made: gone", not hw(), win(S_)); spawn(); time.sleep(3); good("then opened"); close_(); time.sleep(1)
    for i in range(3): spawn(); time.sleep(.05)
    time.sleep(3.5); good("opened three times at once"); close_(); close_(); time.sleep(1.2); check("closed twice at once", not win(S_)); alive(p, "opening and closing")
def typed():
    for g in ("acrylic", "liquid"): quick_conf(**look(background_color=g)); time.sleep(3); typed_(g)
def typed_(g):
    a = stat(p)
    for i, how in enumerate(("message", "button", "alt+f4", "message", "button")):
        spawn(); time.sleep(3); page(5); found = False
        for _ in range(2):
            if any(r[0] == "row" and r[1] == "weather_city" for r in rows()): found = True; break
            r, raw = show_row("weather"); say("weather row", raw); s = rect(S_); at(s[0] + 420, (r[1] + r[3]) // 2); down(); time.sleep(.6)
        if not found: say("tabs", [r[1] for r in rows() if r[0] == "tab"], [r[1] for r in rows() if r[0] == "row"]); check("the city's box is found", False); close_(); time.sleep(1); continue
        r, raw = show_row("weather_city"); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); key(0x23); [key(8) for _ in range(12)]; w = ("PARIS", "CAIRO", "ROME", "LIMA", "OSLO")[i]; [key(ord(c)) for c in w]; pic("typed-" + g) if i == 0 else None; s = rect(S_)
        if how == "message": close_()
        elif how == "button": u.SetCursorPos(*((s[0] + 29, s[1] + 27) if g == 'liquid' else (s[2] - 21, s[1] + 14))); time.sleep(.05); click()
        else: u.keybd_event(0x12, 0, 0, 0); key(0x73); u.keybd_event(0x12, 0, 2, 0)
        time.sleep(1.5); c = cfg().get("weather_city"); check(f"text typed and closed by {how} is kept", c and c.lower() == w.lower(), (w, c)); check("and it's closed", not hw()); close_(); time.sleep(.8)
    say("typed", a, stat(p))
def dialogs():
    # Minimized, then opened again; and the glass changed as it closes.
    spawn(); time.sleep(3); u.ShowWindow(H(hw()[0]), 6); time.sleep(1); spawn(); time.sleep(3); h = hw()[0]; check("a minimized one comes back", not u.IsIconic(H(h))); close_(); time.sleep(.08); quick_conf(**look()); time.sleep(2.5); check("glass changed as it closes", not win(S_)); alive(p, "changed as it closes"); spawn(); time.sleep(3); good("after that"); close_(); time.sleep(1); quick_conf(**look(background_color="acrylic")); time.sleep(2)
    a = stat(p)
    for i in range(40): spawn(); time.sleep(.9); close_(); time.sleep(.45)
    time.sleep(5); b = stat(p); say("opened 40 times", a, b); check("no growth from 40 openings", b["handles"] - a["handles"] < 120 and b["mb"] - a["mb"] < 40, (a, b))
def quits():
    global p; quick_conf(**look()); time.sleep(4)
    for gap in (0, .1, .25):
        spawn(); time.sleep(3); at(*mid("Dock")); down(); say([n for n, _ in menu()]); r = next((r for n, r in menu() if "Quit" in n), None)
        if not r: say("no Quit", [n for n, _ in menu()]); check("Quit in the menu", False); return
        u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.3); close_(); time.sleep(gap); click(); t = time.time()
        while p.poll() is None and time.time() - t < 8: time.sleep(.05)
        check(f"quit {int(gap * 1000)} ms after closing Settings: ends properly", p.poll() == 0, (p.poll(), round(time.time() - t, 1))); time.sleep(1); check("nothing left of it", not win("HarborDockWindow") and not win(S_)); stop(p) if p.poll() is None else None
        p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(8); off()
for f in (again, typed, dialogs, quits): section(f)
done(p, out)
