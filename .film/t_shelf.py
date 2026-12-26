from skit import *
# The widgets in the notification center, used like a person would. Which: bar, dock (the bar is off), two (displays), small, tall.
which = sys.argv[1]; out = r"D:\out\shelf" + which; BAR = which != "dock"; T = dict(OFF, top_bar=BAR, calendar_links=LINK + "/a.ics", display="all" if which == "two" else "main"); random.seed(3); os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x")
if which in ("small", "tall"):
    if which == "small": dm.w, dm.h = 1366, 768
    else: dm.fields |= 0x80; dm.u[2] = 1; dm.w, dm.h = 1080, 1920
    r = u.ChangeDisplaySettingsW(C.byref(dm), 0); time.sleep(4); SW, SH = u.GetSystemMetrics(0), u.GetSystemMetrics(1); say("screen", r, SW, SH)
p = start("after", out, **look(**T)); time.sleep(8); ALL = (0, 0, SW, SH); MON = [0, 0]
def clockat():
    if MON[0] or MON[1]: r = {q[0]: tuple(map(int, q[1:])) for q in table(rf"D:\parts_{MON[0]}.txt")}["Clock"]; return cen(r)
    return mid("Clock") if BAR else zmid("Clock")
def openit(w=1.8):
    if not nc_up(): nudge(*clockat()); time.sleep(.4); down(); time.sleep(w)
    nudge(MON[0] + 300, MON[1] + 420); time.sleep(.5); return nc_up()
def shutit(): esc(1); esc(1); time.sleep(.7); esc(2) if nc_up() else None; time.sleep(.4)
def card(n):
    # The card, scrolled to where it can be reached.
    for _ in range(25):
        r = next(r for q, r in cards() if q.startswith(n)); y = cen(r)[1]
        if MON[1] + 60 < y and min(r[3], y + 150) < MON[1] + SH - (0 if BAR else 90): return r
        nudge(*cxy()); wheel(-120 if y > MON[1] + SH / 2 else 120); time.sleep(.45)
    return r
def cxy(): r = cards()[0][1] if cards() else nc()["panel"]; return r[0] + 60, MON[1] + SH // 2
def edit():
    for _ in range(40):
        if editat()[1] < MON[1] + SH - (12 if BAR else 88): break
        nudge(*cxy()); wheel(-120); time.sleep(.3)
    time.sleep(.9); say("Edit Widgets at", editat()); snap(f"edit-at-{int(time.time()) % 1000}") if which in ("small", "two") else None; nudge(*editat()); time.sleep(.4); down(); time.sleep(1.4); return "done" in nc()
def shown(n):
    # A widget in the gallery, scrolled to where it can be seen whole.
    for _ in range(40):
        z = nc(); r, s_, d = z["show " + n], z["sheet"], z["done"]; low = r[1] < s_[1] + 50
        if not low and r[3] < d[1] - 12: break
        nudge(s_[0] + (s_[2] - s_[0]) * 7 // 10, (s_[1] + s_[3]) // 2); wheel(120 if low else -60); time.sleep(.35)
    return cen(r)
def done_(): nudge(*cen(nc()["done"])); time.sleep(.3); down(); time.sleep(.9)
def snap(n): im = ImageGrab.grab(all_screens=True); im = im.crop((MON[0] - VX, MON[1] - VY, MON[0] - VX + SW, MON[1] - VY + SH)) if which == "two" else ImageGrab.grab(); send(n, im.resize((im.width * 3 // 4, im.height * 3 // 4), Image.LANCZOS))
def inside(name):
    z = nc(); pr = z["panel"]; q = z.get("sheet"); check(f"{name}: on the screen", pr[0] >= MON[0] - 2 and pr[2] <= MON[0] + SW + 2 and all(r[0] >= MON[0] and r[2] <= MON[0] + SW for _, r in cards()) and (not q or (q[0] >= MON[0] and q[1] >= MON[1] and q[3] <= MON[1] + SH and q[2] <= pr[0] + 16)), z)
def reset(l): conf(**look(**dict(T, center_widgets=l))); time.sleep(.6)
def same(name): time.sleep(.5); a, b = names(), saved(); check(f"{name}: kept as shown", a == b, (a, b)); return a
def basics():
    check("opens from the clock", openit()); snap("open"); s = names(); say("first", s, saved()); check("starts with five", len(s) == 5 and s == saved(), (s, saved())); check("Edit Widgets opens the gallery", edit(), nc()); inside("editing"); snap("edit")
    a = names(); nudge(*shown("clock-medium")); time.sleep(.5); down(); b = same("added by click"); check("added at the end", b == a + ["clock-medium"], b); snap("added")
    n = nc(); nudge(*shown("clock-small")); time.sleep(.4); click(); time.sleep(.12); nudge(*cen(n["done"])); time.sleep(.03); click(); time.sleep(1.2); c = same("Done right after adding"); check("the last one is there", len(c) == 7, c); check("editing ended", "sheet" not in nc()); time.sleep(16); check("still there 16 s later", names() == c == saved(), (names(), saved())); shutit(); openit(); check("there when opened again", names() == c, names())
def moves():
    reset(["calendar-medium", "clock-small", "batteries-small", "weather-medium"]); openit(); edit(); a = names(); n = nc()
    pull(shown("clock-small"), (cen(card("calendar"))[0] - 60, card("calendar")[1] + 30), hold=lambda: snap("dragging-in")); b = same("dragged in"); check("dragged in near the top", len(b) == 5 and "clock-small" in b[:2], b)
    pull(cen(card("batteries-small")), (card("calendar")[0] + 40, card("calendar")[1] + 20), hold=lambda: snap("moving")); c = same("moved"); check("moved, none lost", sorted(c) == sorted(b) and c != b, (b, c))
    r = card("calendar"); pull((r[2] - 9, r[3] - 9), (r[2], r[3] + 150), hold=lambda: snap("sizing")); d = same("resized by the corner"); check("large now", "calendar-large" in d, d)
    undo(); check("Ctrl+Z: size back", same("undo") == c, names()); undo(); check("Ctrl+Z: place back", same("undo 2") == b, names()); undo(); check("Ctrl+Z: gone again", same("undo 3") == a, names()); undo(); undo(); check("more Ctrl+Z does nothing", names() == a, names())
    # Escape in the middle, and let go of over the gallery.
    pull(cen(card("weather")), (card("calendar")[0] + 60, card("calendar")[1] + 20), drop=False); key(27); time.sleep(.5); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); check("Escape while moving: as it was, still editing", same("escape") == a and "sheet" in nc(), names()); snap("escaped")
    pull(shown("clock-small"), cen(card("calendar")), drop=False); key(27); time.sleep(.5); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); check("Escape while dragging in: as it was", same("escape 2") == a and "sheet" in nc(), names())
    r = card("clock-small"); pull((r[2] - 9, r[3] - 9), (r[2] + 130, r[3]), drop=False); key(27); time.sleep(.5); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); check("Escape while resizing: as it was", same("escape 3") == a, names())
    s = nc()["sheet"]; pull(shown("clock-small"), (s[0] + 330, s[1] + 40)); check("let go over the gallery: not added", same("let go") == a, names()); snap("let-go")
    # Dragged off the panel, and off the screen's edge.
    pull(cen(card("weather")), (MON[0] + 200, MON[1] + 300)); e = same("dragged out"); say("a card dragged far away", a, "->", e); check("none lost by dragging it away", len(e) == len(a), e)
    # Quick presses.
    for i in range(6): nudge(*shown("clock-small")); click(); time.sleep(.09)
    time.sleep(1.2); check("six quick clicks add six", len(same("quick")) == len(e) + 6, names()); [undo() for _ in range(6)]; check("and Ctrl+Z takes each back", same("quick undone") == e, names())
    r = card("calendar"); nudge(r[0] + 5, r[1] + 5); time.sleep(.3); down(); f = same("removed by its badge"); check("one less", len(f) == len(e) - 1 and "calendar-medium" not in f, f); done_()
    g = same("after Done"); check("Done keeps it", g == f, g)
def corners():
    # A small card in each column, made larger by its corner in every direction a person would try.
    for col in (0, 1):
        for way, (dx, dy) in dict(right=(170, 0), down=(0, 170), both=(170, 170), left=(-170, 0)).items():
            reset(["batteries-small", "weather-small"]); openit(); edit(); n = ("batteries", "weather")[col]; r = card(n); pull((r[2] - 9, r[3] - 9), (min(r[2] - 9 + dx, MON[0] + SW - 1), r[3] - 9 + dy), hold=(lambda: snap(f"corner-{col}-{way}")) if way == "right" else None); say("corner", ("left column", "right column")[col], way, "->", same(f"corner {col} {way}")[col]); esc(2); time.sleep(.4); shutit()
def gaps():
    # The wheel while the mouse is between two cards, and a failing calendar.
    reset(["clock-small", "batteries-small", "calendar-large", "weather-large", "stocks-large", "clock-medium"]); openit(2.4); c = dict(cards()); a, b = c["clock-small"], c["batteries-small"]; g = ((a[2] + b[0]) // 2, cen(a)[1]); check("between the cards the window below is reached", under(*g) != "HarborDockCalendar", under(*g)); nudge(*g); time.sleep(.3)
    for _ in range(4): wheel(-120); time.sleep(.1)
    time.sleep(.9); d = dict(cards())["clock-small"][1]; check("the wheel between two cards scrolls", d < a[1] - 60, (a[1], d)); nudge(g[0], 300)
    for _ in range(12): wheel(120); time.sleep(.05)
    time.sleep(.9); check("and back", dict(cards())["clock-small"][1] == a[1], dict(cards())["clock-small"]); shutit()
def menus():
    reset(["calendar-medium", "clock-small", "batteries-small"]); openit(); r = card("calendar"); nudge(*cen(r)); time.sleep(.3); right(); say("menu", [n for n, _ in menu()]); snap("menu"); pick("Large"); time.sleep(.8); check("larger by its menu", same("menu")[0] == "calendar-large", names()); nudge(*cen(card("clock"))); time.sleep(.3); right(); pick("Remove"); time.sleep(.8); check("removed by its menu", same("menu 2") == ["calendar-large", "batteries-small"], names()); nudge(*cen(card("calendar"))); time.sleep(.3); right(); esc(1); time.sleep(.6); say("after Escape in the menu: open", nc_up())
    openit(); nudge(*cen(card("calendar"))); time.sleep(.3); right(); pick("Edit Widgets"); time.sleep(1.2); check("editing from its menu", "sheet" in nc()); nudge(*cen(card("batteries"))); time.sleep(.3); right(); say("menu while editing", [n for n, _ in menu()]); pick("Medium"); time.sleep(.8); check("resized while editing", same("menu 3")[1] == "batteries-medium", names()); undo(); check("Ctrl+Z after a menu", same("menu undo")[1] == "batteries-small", names())
    for c in "STOCK": key(ord(c))
    time.sleep(.9); snap("found"); check("search finds stocks", [n for n in nc() if n.startswith("show ")] == ["show stocks-small", "show stocks-medium", "show stocks-large"], list(nc())); [key(8) for _ in range(5)]; [key(ord(c)) for c in "ZZ"]; time.sleep(.6); snap("found-none"); check("nothing found", not [n for n in nc() if n.startswith("show ")]); [key(8) for _ in range(2)]; esc(1); time.sleep(.6); check("Escape ends editing first", nc_up() and "sheet" not in nc()); esc(1); time.sleep(.8); check("then closes", not nc_up())
def many():
    global p
    L = ["calendar-large", "weather-large", "stocks-large", "batteries-large", "clock-medium", "calendar-small", "weather-small", "stocks-small", "clock-small", "batteries-medium"]; reset(L); openit(2.6); snap("many"); check("all there", names() == L, names()); nudge(*cxy())
    for i in range(30): wheel(-120); time.sleep(.03)
    time.sleep(1.3); snap("many-end"); z = nc(); check("scrolled to the end", cards()[-1][1][3] <= MON[1] + SH, (cards()[-1], z["panel"])); e = editat(); say("edit button at", e); check("Edit Widgets can be reached", e[1] < MON[1] + SH, e); check("and works there", edit()); snap("many-edit"); pull(cen(cards()[-1][1]), (cen(cards()[-1][1])[0], nc()["panel"][1] + 20), hold=lambda: (time.sleep(2.5), snap("many-drag"))); d = same("dragged up while it scrolls"); check("moved up the list", d.index(L[-1]) < 6 and sorted(d) == sorted(L), d); done_()
    for i in range(40): wheel(120); time.sleep(.03)
    time.sleep(1); shutit(); w = saved(); stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(13); openit(2.6); check("the same after a restart", names() == w == saved(), (w, names())); snap("restarted")
def none_():
    reset([]); openit(); snap("none"); check("none stays none", names() == [] and saved() == [], (names(), saved())); check("can still be edited", edit()); nudge(*shown("clock-small")); time.sleep(.3); down(); check("the first one added", same("first") == ["clock-small"], names()); done_(); shutit()
def beside():
    reset(["clock-small", "calendar-medium"]); q, h = app("Letter", MON[0] + max(SW - 900, 20), MON[1] + 120, min(860, SW - 60), 560 if SH > 800 else 400); openit(); z = nc(); pr = z["panel"]; r = card("clock-small"); spots = [(r[2] + 80, r[1] + 80), (pr[0] - 60, MON[1] + 300), (pr[0] + 4, r[1] + 60)]; snap("beside")
    for x, y in spots: nudge(x, y); time.sleep(.3); say("under", (x, y), under(x, y))
    nudge(*cen(r)); time.sleep(.3); check("the card itself takes the mouse", under(*cen(r)) == "HarborDockCalendar", under(*cen(r)))
    for i, (x, y) in enumerate(spots):
        openit(); nudge(x, y); time.sleep(.25); down(); time.sleep(.7); check(f"a click beside the cards reaches the window below {i}", fgname() == "Letter" and not nc_up(), (fgname(), nc_up()))
        # Without resting first.
        openit(); nudge(x, y); click(); time.sleep(1); check(f"also a quick one {i}", fgname() == "Letter" and not nc_up(), (fgname(), nc_up()))
    openit(); nudge(*spots[0]); time.sleep(.25); a = ImageGrab.grab((MON[0] + SW - 880, MON[1] + 160, MON[0] + SW - 420, MON[1] + 500)) if which != "two" else None; q.kill(); shutit()
def clicks():
    reset(["calendar-medium", "clock-small"]); conf(**look(**dict(T, calendar_links="", center_widgets=["calendar-medium", "weather-medium", "clock-small"]))); openit(); snap("no-link"); nudge(*cen(card("calendar"))); time.sleep(.3); down(); time.sleep(3); check("the calendar without a link opens Settings", visible("HarborDockSettings") and any(r[1] == "calendar_links" for r in rows()), [r[1] for r in rows() if r[0] == "row"]); pic("settings-calendar", rect("HarborDockSettings")); shut()
    conf(**look(**dict(T, calendar_links="", center_widgets=["calendar-large", "clock-medium"]))); openit(); r = card("calendar"); snap("large"); 
    for d in (-38, -38): nudge(r[2] + d, r[1] + 30); time.sleep(.3); down(); time.sleep(.6)
    snap("large-later"); esc(2) if nc_up() else shut() if visible("HarborDockSettings") else None
def restless():
    reset(["calendar-medium", "clock-small", "batteries-small", "weather-medium", "stocks-medium"]); openit(); edit(); a = stat(p); t = time.time()
    while time.time() - t < 75 and p.poll() is None:
        z = raw(); b = [r for n, r in z if n.startswith(("card", "show")) and MON[1] < cen(r)[1] < MON[1] + SH - 20] or [(MON[0] + 900, MON[1] + 400, MON[0] + 910, MON[1] + 410)]
        if "done" not in nc() or not nc_up(): openit(); edit(); continue
        k_ = random.random(); c = random.choice(b)
        if k_ < .5: pull(cen(c), (random.randint(MON[0] + 300, MON[0] + SW - 20), random.randint(MON[1] + 60, MON[1] + SH - 60)), 8); 
        elif k_ < .6: undo()
        elif k_ < .75 and len(cards()) > 6: r = random.choice(cards())[1]; nudge(r[0] + 5, max(r[1] + 5, MON[1] + 40)); click(); time.sleep(.2)
        elif k_ < .85: pull((c[2] - 9, c[3] - 9), (c[2] + random.randint(-200, 200), c[3] + random.randint(-150, 200)), 6)
        else: nudge(*cen(c)); [(wheel(random.choice((-120, 120))), time.sleep(.02)) for _ in range(9)]
    time.sleep(1); snap("restless"); same("after a minute of everything"); b = stat(p); say("a minute of everything", a, b, len(cards())); alive(p, "a minute of everything"); esc(3); time.sleep(1); shutit()
def cost():
    # What it takes of the processor while it's open.
    reset(["calendar-medium", "clock-small", "batteries-small", "weather-medium", "stocks-medium"]); n = os.cpu_count(); go = [False, True]
    def run_():
        t = 0.
        while go[1]:
            if go[0]: t += .07; u.SetCursorPos(int(SW / 2 + SW * .45 * math.sin(t * 1.3)), int(SH / 2 + SH * .42 * math.cos(t))); u.mouse_event(1, 1, 0, 0, 0)
            time.sleep(.004)
    th = threading.Thread(target=run_, daemon=True); th.start(); esc(2); time.sleep(3); got = {}
    def two_(name): time.sleep(2); got[name + ", still"] = share(p, 8); go[0] = True; got[name + ", mouse fast"] = share(p, 8); go[0] = False; time.sleep(.3)
    two_("closed"); openit(); two_("open"); check("still open", nc_up()); edit(); two_("editing"); shutit(); time.sleep(2); L_ = [share(p, 6) for _ in range(6)]; say("after closing, every 6 s", L_); openit(); shutit(); time.sleep(20); got["closed 20 s"] = share(p, 12); got["closed after"] = min(L_[-3:]); go[1] = False; say("COST % of one core, of", n, "cores:", got); check("nothing left running after closing", got["closed after"] < got["closed, still"] + 2, got)
def second():
    m = []; u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, H, H, C.POINTER(W.RECT), H)(lambda a, d, r, l: m.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0); say("displays", m); s = next(x for x in m if x[:2] != (0, 0)); global SW, SH; MON[:] = s[:2]; SW, SH = s[2] - s[0], s[3] - s[1]
    for f in (basics, moves, menus, beside, none_): section(f)
    MON[:] = [0, 0]; SW, SH = u.GetSystemMetrics(0), u.GetSystemMetrics(1); openit(); snap("back-on-first"); inside("back on the first display"); shutit()
S = dict(bar=(gaps, corners), dock=(basics, corners, moves, many, cost), two=(second,), small=(basics, moves, menus, many, none_), tall=(moves, many))[which]
for f in S: section(f)
done(p, out)
