from tkit import *
# Search with hidden side pills, the wheel over the bar, held controls, first openings.
paper(); out = r"D:\out\hold"; open(r"D:\song.txt", "w").write("x"); B = dict(background_color="acrylic", clock_seconds=False, resources=False, stocks=False, search_shortcut="ctrl_space", search_whole_dock=True); p = start("after", out, **look(**B)); time.sleep(7); off()
def srch(): u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0)
D_ = (0, 900, 1920, 1080)
def pills():
    for st in ("board", "flyouts", "tiles"):
        for gap in (0, 8):
            conf(**look(**dict(B, widget_style=st, pill_spacing=gap))); time.sleep(3); at(60, 500); down(); time.sleep(1); a = ImageGrab.grab(D_); film(f"in-{st}-{gap}", [(.03, srch)], D_, 1.6, 3, 2); check("search opens", visible("HarborDockSearch")); film(f"out-{st}-{gap}", [(.03, lambda: key(27))], D_, 1.6, 3, 2); esc(2); time.sleep(2); b = ImageGrab.grab(D_); d_ = far(a, b); check(f"{st} {gap}: the pills are back as they were", d_[0] < 300, d_); pair(f"back-{st}-{gap}", b, a) if d_[0] >= 300 else None
            for t in (.05, .15, .3, .45):
                for i in range(5): srch(); time.sleep(t); key(27); time.sleep(t)
                esc(2); time.sleep(2.5); check(f"closed after toggling {int(t * 1000)}", not visible("HarborDockSearch")); b = ImageGrab.grab(D_); d_ = far(a, b); check(f"{st} {gap}: back after opening and closing {int(t * 1000)} ms apart", d_[0] < 300, d_); pair(f"fast-{st}-{gap}-{int(t * 1000)}", b, a) if d_[0] >= 300 else None
def halfway():
    conf(**look(**dict(B, show_running_apps=True))); time.sleep(3); at(60, 500); down(); a = ImageGrab.grab(D_)
    for t in (.1, .3, .6):
        srch(); time.sleep(t); q, h = app("Bye", 500, 300, 500, 300); time.sleep(.6); pic(f"half-in-{int(t * 1000)}", D_); esc(3); q.kill(); time.sleep(t); srch(); time.sleep(1.2); pic(f"half-again-{int(t * 1000)}", D_); esc(3); at(60, 500); down(); time.sleep(3); b = ImageGrab.grab(D_); d_ = far(a, b); check(f"an app came {int(t * 1000)} ms into search: back as it was", d_[0] < 300, d_); pair(f"half-{int(t * 1000)}", b, a) if d_[0] >= 300 else None
    q, h = app("Bye", 500, 300, 500, 300); time.sleep(1.5); srch(); time.sleep(.2); q.kill(); time.sleep(1.4); pic("half-gone", D_); esc(3); at(60, 500); down(); time.sleep(3); d_ = far(a, ImageGrab.grab(D_)); check("an app closed as search opens: back as it was", d_[0] < 300, d_)
def bar_wheel():
    W = dict(resources=True, stocks=True, stocks_symbols="AAPL, MSFT, NVDA, AMZN", clock_seconds=False)
    conf(**look(**W)); time.sleep(4); off(); say(parts())
    for n in [x for x in parts() if x.startswith("Widget")]:
        if "Resources" in n: continue
        r = parts()[n]; box = (r[0] - 4, 0, r[2] + 4, 30); at(*mid(n)); time.sleep(1); a = ImageGrab.grab(box); wheel(-120); time.sleep(1.3); b = ImageGrab.grab((r[0] - 4, 0, r[2] + 4, 30)); turned = far(a, b)[0] > 10; wheel(120); time.sleep(1.3); c = ImageGrab.grab(box); say(n, "turns", turned); check(f"{n}: a turn and back", far(a, c)[0] < 20, far(a, c))
        for i in range(3): wheel(-30); time.sleep(.08)
        time.sleep(1); check(f"{n}: small steps don't turn it yet", far(a, ImageGrab.grab(box))[0] < 20); wheel(-30); time.sleep(1.3); check(f"{n}: four small steps make one turn", (far(a, ImageGrab.grab(box))[0] > 10) == turned); wheel(120); time.sleep(1.3)
        if turned: film(f"wheel-{re.sub(chr(92) + 'W', '', n)}", [(.03 + .13 * i, lambda i=i: wheel(-120 if i < 5 else 120)) for i in range(10)], (r[0] - 60, 0, r[2] + 60, 32), 2.2, 3, 2); time.sleep(1); check(f"{n}: five on and five back", far(a, ImageGrab.grab(box))[0] < 20, far(a, ImageGrab.grab(box)))
        off()
    P = parts(); o = sorted(P.values()); check("nothing overlaps in the bar", all(x[2] <= y[0] + 1 for x, y in zip(o, o[1:])), P); at(500, 500); alive(p, "the wheel")
u.GetKeyboardLayout.restype = C.c_size_t
def badge():
    subprocess.run(["powershell", "-c", "$l = New-WinUserLanguageList en-US; $l.Add('ar-SA'); $l.Add('de-DE'); Set-WinUserLanguageList $l -Force"]); q, h = app("Letter", 300, 200, 700, 500); front(h); time.sleep(4); conf(**look(clock_seconds=False)); front(h); time.sleep(2); r = parts().get("Language"); say("language", r); a = ImageGrab.grab((r[0], 0, r[2], 30)); nxt = lambda: (u.keybd_event(0x5B, 0, 0, 0), key(0x20), u.keybd_event(0x5B, 0, 2, 0)); n = part("Batter") or part("Weather")
    film("badge", [(.05, nxt), (.12, lambda: (u.SetCursorPos(*mid(n)), wheel(-120))), (.3, lambda: wheel(-120)), (.6, nxt), (.75, nxt), (.9, lambda: wheel(120)), (1.1, nxt)], (min(r[0], mid(n)[0]) - 200, 0, max(r[2], mid(n)[0]) + 300, 32), 2.4, 2, 1); time.sleep(1.5); pic("badge-after", (900, 0, 1920, 32)); front(h); lay = hex(u.GetKeyboardLayout(u.GetWindowThreadProcessId(H(h), None)) & 0xffff); say("typing in", lay)
    for _ in range(6):
        if hex(u.GetKeyboardLayout(u.GetWindowThreadProcessId(H(h), None)) & 0xffff) == "0x409": break
        nxt(); time.sleep(1)
    time.sleep(1); r2 = parts().get("Language"); check("the badge reads as at the start", far(a, ImageGrab.grab((r2[0], 0, r2[0] + r[2] - r[0], 30)))[0] < 20, (r, r2)); q.kill()
def held():
    for g in ("liquid", "acrylic"):
        conf(**look(background_color=g, clock_seconds=False)); settings(out); page(1); time.sleep(.6); s = rect("HarborDockSettings"); T = [r[1] for r in rows() if r[0] == "row" and r[6] == "toggle" and r[7] == "true" and r[1] not in ("startup", "auto_update", "auto_hide", "hide_taskbar")][:2]; say(g, "switches", T)
        for t in T:
            r, _ = show_row(t); y = (r[1] + r[3]) // 2; c0 = cfg(); x = r[2] - 18
            u.SetCursorPos(x, y); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.7); send(f"held-switch-{g}-{t}", ImageGrab.grab((r[2] - 90, y - 26, r[2] + 16, y + 26)).resize((848, 416), Image.LANCZOS)); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); c1 = cfg(); check(f"{g} {t}: held long, then let go", c1 != c0, "")
            # Dragged across and back: as it was. Then dragged over: changed once.
            u.SetCursorPos(x, y); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0)
            for d_ in list(range(0, 40, 4)) + list(range(40, -40, -4)): u.SetCursorPos(x + d_, y); time.sleep(.02)
            time.sleep(.4); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); r_, _ = show_row(t); say("row was", r, "is", r_); r = r_; y = (r[1] + r[3]) // 2; x = r[2] - 18; say(t, "dragged left", {q: v for q, v in cfg().items() if v != c1.get(q)}); drag((x - 10, y), (x + 40, y)); on = cfg(); r, _ = show_row(t); y = (r[1] + r[3]) // 2; x = r[2] - 18; pic(f"dragged-on-{g}-{t}"); drag((x, y), (x - 50, y)); off_ = cfg(); check(f"{g} {t}: dragged right is on, left is off", [(on[q], off_[q]) for q in on if on[q] != off_[q]] == [(True, False)], [(q, on[q], off_[q]) for q in on if on[q] != off_[q]])
        for pg in range(9):
            page(pg); tabs_ = [r for r in rows() if r[0] == "tab"]
            if len(tabs_) > 1: break
        a, b = tabs_[0], tabs_[-1]; m = lambda t: (s[0] + int((float(t[2]) + float(t[4])) / 2), s[1] + int((float(t[3]) + float(t[5])) / 2)); n0 = [r[1] for r in rows() if r[0] == "row"]; tab(a[1]); box = (m(a)[0] - 90, m(a)[1] - 30, m(b)[0] + 90, m(b)[1] + 30); film(f"tab-{g}", [(.03, lambda: drag(m(a), m(b), None, 30))], box, 2, 2, 2); time.sleep(.5); send(f"tabs-after-{g}", ImageGrab.grab(box)); check(f"{g}: the tab dragged to is on show", [r[1] for r in rows() if r[0] == "row"] != n0, "")
        for pg in range(9):
            page(pg); sl = [r[1] for r in rows() if r[0] == "row" and r[6] == "slider" and r[7] == "true"]
            if sl: break
        r, _ = show_row(sl[0]); y = (r[1] + r[3]) // 2; c0 = cfg(); drag((r[0] + (r[2] - r[0]) // 2, y), (r[0] + (r[2] - r[0]) * 3 // 4, y), lambda: send(f"held-slider-{g}", ImageGrab.grab((r[0] - 20, y - 26, r[2] + 20, y + 26)).resize((3 * (r[2] - r[0] + 40), 156), Image.LANCZOS))); c1 = cfg(); check(f"{g}: slider {sl[0]}", c1 != c0, {q: (c0.get(q), v) for q, v in c1.items() if v != c0.get(q)}); shut(); conf(**look(background_color=g, clock_seconds=False))
        # Quick settings: its slider held, and both power menus.
        Q = "HarborDockQuickSettings"; at(*(mid("Controls") if g == "liquid" else zmid("System"))); down(); time.sleep(.9); q = rect(Q); [(u.SetCursorPos((q[0] + q[2]) // 2 + i, (q[1] + q[3]) // 2), time.sleep(.2)) for i in (0, 4)]; H_ = {r[0]: tuple(map(int, r[1:5])) for r in table(r"D:\hits.txt")}; say(g, "quick", H_); q = H_.get("panel"); pic(f"quick-{g}", q)
        t = next((v for n, v in H_.items() if n.startswith("Track")), None)
        if t: y = (t[1] + t[3]) // 2; drag((t[0] + 20, y), ((t[0] + t[2]) // 2, y), lambda: pic(f"quick-held-{g}", (t[0] - 60, t[1] - 20, t[2] + 90, t[3] + 20))); time.sleep(.6); pic(f"quick-let-go-{g}", (t[0] - 60, t[1] - 20, t[2] + 90, t[3] + 20)); check(f"{g}: quick settings still open after the slider", visible(Q))
        w = H_.get("Power")
        if w: at((w[0] + w[2]) // 2, (w[1] + w[3]) // 2); down(); time.sleep(.5); say("power", [n for n, _ in menu()]); pic(f"power-{g}"); check(f"{g}: power menu has five", sum(n.startswith(("item", "card")) for n, _ in menu()) >= 5, [n for n, _ in menu()])
        esc(3); off(); down()
    # The bar's own menu asks before restarting; Cancel is picked.
    conf(**look()); at(*mid("Dock")); down(); pick("Restart PC"); time.sleep(.8); m = [n for n, _ in menu()]; say("asks", m); pic("ask", (0, 0, 620, 420)); check("asks before restarting", len(m) >= 3); esc(3)
def first():
    # A click right after the start, and the second time.
    global p
    for g in ("acrylic", "liquid"):
        for wait in (1.2, 2.0, 2.6, 6):
            stop(p); json.dump(dict(base, **look(background_color=g)), open(cfgd + r"\config.json", "w")); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); t = time.time(); cls = "HarborDockTopBar" if g == "liquid" else "HarborDockWindow"
            while not visible(cls) and time.time() - t < 20: time.sleep(.01)
            time.sleep(wait); got = {}
            for rnd in range(2):
                for n, c in (("System" if g == "acrylic" else "Controls", "HarborDockQuickSettings"), ("Clock", "HarborDockCalendar")):
                    try: x = zmid(n) if g == "acrylic" else mid(n)
                    except Exception as e: got[(rnd, n)] = "not there yet"; time.sleep(1); continue
                    u.SetCursorPos(*x); time.sleep(.12); click(); t = time.time()
                    while not visible(c) and time.time() - t < 3: time.sleep(.002)
                    got[(rnd, n)] = round((time.time() - t) * 1000); time.sleep(.9); esc(2); at(500, 500); down()
                u.SetCursorPos(960, 1035); time.sleep(.15); u.mouse_event(8, 0, 0, 0, 0); u.mouse_event(16, 0, 0, 0, 0); t = time.time()
                while not menu_up() and time.time() - t < 3: time.sleep(.002)
                got[(rnd, "menu")] = round((time.time() - t) * 1000); time.sleep(.7); esc(2); at(500, 500); down()
            say(g, "waited", wait, "ms to open", got); check(f"{g}: all open {wait} s after the start", all(isinstance(v, int) and v < 700 for v in got.values()), got); alive(p, f"first openings {g} {wait}")
for f in (held,): section(f)
done(p, out)
