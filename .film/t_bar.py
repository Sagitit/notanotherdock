from tkit import *
paper(); out = r"D:\out\bar"; open(r"D:\song.txt", "w").write("x")
p = start("after", out, **look(bar_widgets=dict(music="large"))); time.sleep(8); off()
ws = lambda: sorted([n for n in parts() if n.startswith("Widget")], key=lambda n: parts()[n]); B = (300, 0, 1920, 36)
pic("start", (0, 0, 1920, 36)); say("start", parts())
def pull(n, left, dx, name, B=B):
    a = parts()[n]; sx = a[0] + 2 if left else a[2] - 3; u.SetCursorPos(sx, 15); time.sleep(.35); rows = []; u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, 31):
        u.SetCursorPos(sx + dx * i // 30, 15); time.sleep(.025)
        if i % 5 == 0: rows.append(ImageGrab.grab(B))
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.12); rows.append(ImageGrab.grab(B)); time.sleep(.9); rows.append(ImageGrab.grab(B)); 
    if name: stack(name, rows)
    b = parts()[n]; return a[2] - a[0], b[2] - b[0]
def edges():
    for n in ws():
        key_ = n[7:-1].lower(); 
        for left, dx in ((True, 260), (True, -330), (False, -330), (False, 330)):
            if n not in parts(): say("gone", n); break
            w0, w1 = pull(n, left, dx, f"pull-{key_}-{'l' if left else 'r'}{dx}" if "Music" in n or "Resources" in n else None); bigger = (dx < 0) == left
            say("pull", n, "left" if left else "right", dx, w0, "->", w1); check(f"{n} pulled {'bigger' if bigger else 'smaller'} by its {'left' if left else 'right'} edge", w1 >= w0 if bigger else w1 <= w0, (w0, w1))
        off(); time.sleep(.3)
    say("saved", cfg()["bar_widgets"])
def order():
    conf(**look()); time.sleep(1); o = ws(); say("order", o)
    for frm, to_ in ((0, -1), (-1, 0), (2, 4), (4, 1)):
        o = ws(); a, b = o[frm], o[to_]; tx = parts()[b][0] + 4 if parts()[b][0] < parts()[a][0] else parts()[b][2] - 4
        hold = lambda: pic(f"carry-{frm}", B); drag(mid(a), (tx, 15), hold, 40); n = ws(); want = [x for x in o if x != a]; want.insert(to_ if to_ >= 0 else len(o) - 1, a); check(f"dragging {a} onto {b}", n == want, (o, n)); time.sleep(.6)
    say("saved order", cfg()["widget_order"]); saved = ws(); pic("ordered", B); gaps = [parts()[y][0] - parts()[x][2] for x, y in zip(saved, saved[1:])]; check("no gaps or overlaps", max(map(abs, gaps)) <= 1, gaps)
    return saved
def fast():
    # A quick flick, and one let go outside the bar.
    o = ws(); a = mid(o[0]); u.SetCursorPos(*a); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0); u.SetCursorPos(a[0] + 300, 15); time.sleep(.02); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1); say("flick", o, "->", ws())
    a = mid(ws()[1]); drag(a, (a[0] + 150, 500)); pic("dropped-outside", B); off(); say("dropped outside", ws())
    a = mid(ws()[1]); u.SetCursorPos(*a); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); u.SetCursorPos(a[0] + 100, 15); time.sleep(.2); key(27); time.sleep(.2); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); pic("escape-while-dragging", B); alive(p, "after drags")
def sizes():
    for n in ws() + ws():
        for s in ("Small", "Large", "Medium"):
            at(*mid(n)); right(); time.sleep(.3)
            if s == "Small": pic("size-menu-" + n[7:-1], (600, 0, 1920, 330)); say("size menu", [m for m, _ in menu()])
            a = parts()[n]; pick(s); time.sleep(1); b = parts()[n]; say(n, s, a[2] - a[0], b[2] - b[0], cfg().get("bar_widgets")); esc(); time.sleep(.3)
        check(n + " size saved", "medium" in cfg()["bar_widgets"].values(), cfg()["bar_widgets"])
    n = part("Stocks"); at(*mid(n)); right(); pick("Remove from the Bar"); time.sleep(1.5); check("removed widget is gone", part("Stocks") is None and cfg()["stocks"] is False, cfg()["stocks"]); pic("removed", B)
def panels():
    # Each panel opened, then along the bar with the button up, slowly and fast.
    for n in ws() + ["Network", "Dock", "App", "Windows"]:
        at(*mid(n)); down(); time.sleep(.9); x = mid(n)[0]; l = max(0, min(1500, x - 210)); pic("open-" + re.sub(r"\W", "", n), (l, 0, l + 420, 480)); check("opens: " + n, menu_up()); at(*mid(n)); down(); time.sleep(.5); check("closes on a second click: " + n, not menu_up()); esc()
    at(*mid(ws()[0])); down()
    for r in range(3):
        for n in ws() + ws()[::-1]: u.SetCursorPos(*mid(n)); time.sleep(.12 if r else .5)
    time.sleep(.8); pic("after-running-along", (300, 0, 1920, 480)); check("one panel is up after running along", menu_up()); esc(2); off(); time.sleep(.4); check("no panel left behind", not menu_up())
    for n in list(parts()):
        if n.startswith("Tray"): continue
        for _ in range(6): u.SetCursorPos(*mid(n)) if n in parts() else None; click(); time.sleep(.07)
        time.sleep(.7); esc(3); off()
    time.sleep(1); pic("after-click-storm"); alive(p, "after a click storm"); check("no menu left", not menu_up()); say("windows up", {c: visible(c) for c in ("HarborDockMenu", "HarborDockQuickSettings", "HarborDockCalendar", "HarborDockSearch", "HarborDockTrayOverflow")})
def full():
    # Full screen: the bar goes, numbers wait, and they go on afterwards.
    conf(**look(clock_seconds=True)); time.sleep(1); check("bar is up", visible("HarborDockTopBar")); f, h = app("Film", 0, 0, 1920, 1080, full=True); front(h); time.sleep(1.5); pic("fullscreen"); check("bar hides for a full screen app", not visible("HarborDockTopBar")); say("cost while full screen", share(p, 6), "%")
    f.kill(); time.sleep(1.2); check("bar comes back", visible("HarborDockTopBar")); a = ImageGrab.grab((0, 0, 1920, 30)); time.sleep(2.2); b = ImageGrab.grab((0, 0, 1920, 30)); check("numbers go on after full screen", ImageChops.difference(a, b).getbbox() is not None); stack("after-fullscreen", [a, b])
def tray():
    t = [n for n in parts() if n.startswith("Tray")]; say("tray", t, "hidden" if part("Hidden") else "none hidden")
    if part("Hidden"): at(*mid("Hidden")); down(); pic("hidden", (900, 0, 1920, 300)); esc(); off()
def keeps():
    a = ws(); c = cfg(); u.PostMessageW(H(u.FindWindowW("HarborDockController", None)), 0x10, 0, 0) if False else None
    global p
    say("kept", c.get("bar_widgets"), a); stop(p); exe = r"D:\run\after\dockhunt.exe"; p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(12); off(); check("order is the same after a restart", ws() == a, (a, ws())); check("sizes are the same after a restart", cfg().get("bar_widgets") == c.get("bar_widgets")); pic("restarted", (0, 0, 1920, 36))
for f in (edges, order, fast, sizes, panels, tray, full, keeps): section(f)
done(p, out)
