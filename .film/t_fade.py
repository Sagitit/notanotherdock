from tkit import *
import random, sys
# Backgrounds that change, also fast one after another, with things open and on two displays.
two = len(sys.argv) > 1; paper(); out = r"D:\out\fade"; random.seed(5); KIN = ["acrylic", "liquid", "mica", "system", "clear", "black"]
A = dict(resources=False, stocks=False, weather=False, clock_seconds=False, display="all" if two else "main", search_shortcut="ctrl_space"); L_ = lambda g, **m: look(background_color=COL.get(g, g), **dict(A, **m))
p = start("after", out, **L_("acrylic")); time.sleep(6); off()
def grab():
    if two: return allscreens()
    return ImageGrab.grab((0, 0, 1920, 1080))
def still(g, **m):
    # As it is when it came slowly.
    quick_conf(**L_(g, **m)); off(); time.sleep(3.5); return grab()
def mask(im):
    # The clock and the bar's words can tick on: leave the minute out.
    return im
REF = {}
def refs():
    for g in KIN: still(g); REF[g] = still(g)
    for g in KIN: n, b = far(still(g), REF[g]); say("itself again", g, n, b)
    stop_ = stat(p); say("start", stop_)
def same(name, g):
    im = grab(); n, b = far(im, REF[g]); ok = n < 500
    if not ok: time.sleep(4); im = grab(); n2, b2 = far(im, REF[g]); n = (n, "after 4 s more", n2); b = (b, b2); ok = False
    check(f"{name}: looks as it does when changed slowly ({g})", ok, (n, b))
    if not ok: box = (0, im.height - 200, im.width, im.height); pair("diff-" + re.sub(r"\W+", "-", name), im.crop(box), REF[g].crop(box)); send("whole-" + re.sub(r"\W+", "-", name), im.resize((im.width // 2, im.height // 2)))
def film_():
    for a, b in (("acrylic", "liquid"), ("liquid", "acrylic"), ("acrylic", "black"), ("mica", "liquid")):
        quick_conf(**L_(a)); off(); time.sleep(3); film(f"fade-{a}-{b}", [(.05, lambda: quick_conf(**L_(b)))], (0, 860, 1920, 1080), 1.6, 3, 1)
    quick_conf(**L_("acrylic")); time.sleep(3); film("bar-comes", [(.05, lambda: quick_conf(**L_("liquid")))], (900, 0, 1920, 60), 1.6, 2, 1); time.sleep(2); film("bar-goes", [(.05, lambda: quick_conf(**L_("acrylic")))], (900, 0, 1920, 60), 1.6, 2, 1)
def fast():
    for gap in (.03, .1, .18, .25, .35, .45):
        for g in ("acrylic", "liquid", "mica"):
            for _ in range(7): quick_conf(**L_(random.choice(KIN))); time.sleep(gap)
            quick_conf(**L_(g)); off(); time.sleep(3.2); same(f"8 changes {int(gap * 1000)} ms apart", g); alive(p, f"{gap}") if p.poll() is not None else None
    b = [h for h in win("HarborDockTopBar")]; say("bars left", len(b)); quick_conf(**L_("acrylic")); time.sleep(3); b = win("HarborDockTopBar"); check("no bar left behind", not [h for h in b if u.IsWindowVisible(H(h))], b); check("room given back", work()[1] == 0, work())
def bar_only():
    # The bar going and coming with the glass kept.
    for gap in (.05, .15, .3):
        for i in range(8): quick_conf(**L_("liquid", top_bar=i % 2 == 0)); time.sleep(gap)
        quick_conf(**L_("liquid")); off(); time.sleep(3.5); same(f"the bar on and off {int(gap * 1000)} ms apart", "liquid"); check("room for the bar", work()[1] > 0, work())
def clicks():
    # Right-clicks on an app while it fades: they must land.
    for gap in (.02, .12, .25, .4):
        for a, b in (("acrylic", "liquid"), ("liquid", "acrylic"), ("mica", "black")):
            quick_conf(**L_(a)); time.sleep(2.5); quick_conf(**L_(b)); time.sleep(gap); at(960, 1035); right(); ok = menu_up(); check(f"right-click {int(gap * 1000)} ms into {a} to {b}", ok, [n for n, _ in menu()][:4] if ok else "")
            esc(2); off()
def opened():
    # A menu or search on screen while it changes.
    for a, b in (("acrylic", "liquid"), ("liquid", "acrylic"), ("acrylic", "mica")):
        quick_conf(**L_(a)); time.sleep(2.5); at(960, 1035); right(); quick_conf(**L_(b)); time.sleep(1.5); pic(f"menu-{a}-{b}", (400, 500, 1520, 1080)); say("menu still up", menu_up()); esc(2); at(60, 500); down(); off(); time.sleep(3.5); same(f"menu open, {a} to {b}", b)
        for mode in (dict(), dict(search_whole_dock=True), dict(search_floating=True)):
            n = "-".join(mode) or "dock"; quick_conf(**L_(a, **mode)); time.sleep(2.5); at(60, 500); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.9); [key(ord(c)) for c in "NOTE"]; time.sleep(1); o = visible("HarborDockSearch"); quick_conf(**L_(b, **mode)); time.sleep(1.8); pic(f"search-{n}-{a}-{b}", (200, 400, 1720, 1080)); say("search", n, "open before", o, "after", visible("HarborDockSearch"))
            esc(3); at(60, 500); down(); off(); time.sleep(3.5); check(f"search closes {n} {a} to {b}", not visible("HarborDockSearch")); same(f"search {n} open, {a} to {b}", b)
            # And halfway opening.
            u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.1); quick_conf(**L_(a, **mode)); time.sleep(1.5); esc(3); at(60, 500); down(); off(); time.sleep(3.5); same(f"changed as search {n} opens, {b} to {a}", a)
def settings_():
    r = settings(out); page(0); tab("Background"); time.sleep(.6); r, raw = show_row("background"); opts = raw[6][7:].split(","); n = len(opts); s = rect("HarborDockSettings"); pic("settings-page", s); spots_ = {}
    for cols in (3, 4, 2, n):
        rows_ = -(-n // cols); f = lambda i: (r[0] + (r[2] - r[0]) * (2 * (i % cols) + 1) // (2 * cols), r[1] + (r[3] - r[1]) * (2 * (i // cols) + 1) // (2 * rows_) - 8); got = []
        for i, o in enumerate(opts): at(*f(i)); down(); got.append(cfg()["background_color"])
        if len(set(got)) == n: break
    say("pictures", cols, got); at(*f(opts.index("acrylic"))); down(); time.sleep(1.5); u.SetCursorPos(s[0] + 330, s[3] - 8); time.sleep(.5); clean = ImageGrab.grab(s)
    film("settings-fade", [(.05, lambda: (u.SetCursorPos(*f(opts.index("liquid"))), click()))], s, 1.4, 4, 1); time.sleep(1)
    for gap in (.08, .2, .3):
        for i in range(9): u.SetCursorPos(*f(random.randrange(n))); time.sleep(.03); click(); time.sleep(gap)
        u.SetCursorPos(*f(opts.index("acrylic"))); time.sleep(.05); click(); time.sleep(2.5); u.SetCursorPos(s[0] + 330, s[3] - 8); time.sleep(1.2); im = ImageGrab.grab(s); d_ = far(im, clean); check(f"Settings after fast clicks {int(gap * 1000)} ms apart", cfg()["background_color"] == "acrylic" and d_[0] < 500, (cfg()["background_color"], d_))
        if d_[0] >= 500: pair(f"settings-{int(gap * 1000)}", im, clean)
    shut()
def many():
    quick_conf(**L_("acrylic")); time.sleep(5); a = stat(p)
    for i in range(120): quick_conf(**L_(KIN[i % 6])); time.sleep(.5)
    quick_conf(**L_("acrylic")); time.sleep(8); b = stat(p); say("120 changes", a, "->", b); check("no growth from 120 changes", b["handles"] - a["handles"] < 150 and b["mb"] - a["mb"] < 40, (a, b)); same("120 changes", "acrylic")
for f in ((refs, fast, clicks, many) if two else (refs, film_, fast, bar_only, clicks, opened, settings_, many)): section(f)
done(p, out)
