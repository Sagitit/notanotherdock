from skit import *
# The dock's widgets with liquid glass and no bar at the top, in colour or on the glass.
what = sys.argv[1]; look_ = sys.argv[2] if len(sys.argv) > 2 else "color"; out = r"D:\out\soft" + what + look_; os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x")
ALLW = ("now_playing", "weather", "resources", "stocks", "battery_hub", "claude_usage", "codex_usage"); only = lambda *w: {n: n in w for n in ALLW}
A = only("now_playing", "weather", "resources", "stocks"); B_ = only("battery_hub", "claude_usage", "codex_usage"); T = dict(top_bar=False, clock_seconds=True, magnification=1.25, search_shortcut="ctrl_space", liquid_widgets=look_, stocks_symbols="AAPL, MSFT, NVDA, AMZN")
p = start("after", out, **look(**dict(T, **A))); time.sleep(8); BOT = (0, SH - 110, SW, SH)
def rest(): subprocess.run(["taskkill", "/F", "/IM", "msedge.exe"], capture_output=True) if what == "tiny" else 0; rest_()
def rest_(): u.SetCursorPos(SW // 2, 300); u.mouse_event(1, 1, 0, 0, 0); time.sleep(.5)
def strip(): return {n[7:]: r for n, r in zones().items() if n.startswith("Widget") and r[2] - r[0] > 4}
def bot(): return ImageGrab.grab(BOT)
def same(a, b): return far(a.crop((0, 0, 1190, a.height)), b.crop((0, 0, 1190, b.height)), 40)
def width(n): r = strip().get(n, (0, 0, 0, 0)); return r[2] - r[0]
def whole(name):
    v = sorted(strip().values()); ap = zones()["Apps"]; c = zones().get("Clock"); check(name + ": none on another", all(a[2] <= b[0] + 1 for a, b in zip(v, v[1:])) and all(r[2] <= ap[0] + 1 or r[0] >= ap[2] - 1 for r in v) and (not v or v[0][0] >= 0) and (not c or c[2] <= SW), (strip(), ap, c))
def looks():
    for theme in ("dark", "light"):
        for tag, W_ in (("a", A), ("b", B_)):
            conf(**look(theme, **dict(T, **W_))); time.sleep(6); rest(); whole(f"{theme} {tag}"); got = [bot()]; say(theme, tag, strip())
            for size in ("Small", "Medium", "Large"):
                for n in list(strip()):
                    r = strip()[n]; at(*cen(r)); right(); names_ = [x for x, _ in menu()]
                    if size == "Small" and theme == "dark": say("menu", n, names_); check(f"{n}: three sizes in its menu", all(any(z in x for x in names_) for z in ("Small", "Medium", "Large")), names_)
                    pick(size); time.sleep(.3); esc(2); time.sleep(.5)
                rest(); time.sleep(2.5); whole(f"{theme} {tag} {size}"); say(theme, tag, size, {n: width(n) for n in strip()}, cfg().get("widget_widths")); got.append(bot())
            stack(f"sizes-{theme}-{tag}", got)
def panels():
    for tag, W_ in (("a", A), ("b", B_)):
        for theme in ("dark", "light"):
            conf(**look(theme, **dict(T, **W_))); time.sleep(6); rest()
            for n in list(strip()):
                r = strip()[n]; x = r[0] + 24 if n == "music" else cen(r)[0]; at(x, cen(r)[1]); down(); time.sleep(.8); up = menu_up(); m = rect("HarborDockMenu"); check(f"{theme} {n}: a click opens its panel", up, [q for q, _ in menu()][:6])
                if up: P = [q for z, q in menu() if z == "panel" or 1]; x0, x1, y0, y1 = min(q[0] for q in P), max(q[2] for q in P), min(q[1] for q in P), max(q[3] for q in P); check(f"{theme} {n}: over its widget, on the screen", x0 - 10 <= cen(r)[0] <= x1 + 10 and x0 >= 0 and x1 <= SW and y1 <= r[1] + 6 and y0 >= 0, (r, (x0, y0, x1, y1))); send(f"panel-{theme}-{n}", ImageGrab.grab((max(0, cen(r)[0] - 330), 380, min(SW, cen(r)[0] + 330), SH)))
                esc(2); time.sleep(.4); check(f"{theme} {n}: closes", not menu_up())
def pulls():
    for W_ in (A, B_):
        conf(**look(**dict(T, **W_))); time.sleep(4); rest()
        for n in list(strip()):
            ap = zones()["Apps"]
            for by in (160, -500, 90):
                q = strip()[n]; left = q[0] < ap[0]; x = q[0] + 1 if left else q[2] - 2; y = cen(q)[1]; w0 = width(n); fr = []
                u.SetCursorPos(x, y); time.sleep(.35); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
                for i in range(1, 31):
                    u.SetCursorPos(x + (-by if left else by) * i // 30, y); time.sleep(.02)
                    if i % 4 == 0: fr.append(ImageGrab.grab(BOT))
                u.mouse_event(4, 0, 0, 0, 0); time.sleep(.15); fr.append(bot()); rest(); time.sleep(1.4); fr.append(bot()); w1 = width(n); say("pull", n, by, w0, "->", w1); check(f"{n} pulled by {by}", w1 >= w0 - 2 if by > 0 else w1 <= w0 + 2, (w0, w1)); whole(f"{n} pulled by {by}")
                if by < 0 or n in ("music", "weather"): stack(f"pull-{n}-{by}", fr)
    conf(**look(**dict(T, **only("now_playing")))); time.sleep(3); fr = []
    for w in range(40, 380, 20): quick_conf(**look(**dict(T, widget_widths=dict(music=w), **only("now_playing")))); time.sleep(1.1); r = strip().get("music"); fr.append(ImageGrab.grab((500, SH - 80, 760, SH)).resize((520, 160)))
    sh = Image.new("RGB", (4 * 524, -(-len(fr) // 4) * 164)); [sh.paste(g, (i % 4 * 524, i // 4 * 164)) for i, g in enumerate(fr)]; send("music-widths", sh); alive(p, "music's widths")
def scrolls():
    conf(**look(**dict(T, widget_widths=dict(stocks=150, resources=80, battery=70, weather=170), **only("weather", "resources", "stocks", "battery_hub")))); time.sleep(5); rest()
    for n in list(strip()):
        r = strip()[n]; x, y = cen(r); at(x, y); time.sleep(.9); box = (r[0] - 12, SH - 84, r[2] + 12, SH); a = ImageGrab.grab(box); fr = []; th = threading.Thread(target=lambda: [(wheel(-120 if i < 14 else 120), time.sleep((.03, .07, .12)[i % 3])) for i in range(22)]); t0 = time.time(); th.start()
        while th.is_alive() or time.time() - t0 < 2.2: fr.append(ImageGrab.grab(box))
        w_, h_ = a.size; bad_ = 0
        for g in fr: d_ = ImageChops.difference(g, a).convert("L").point(lambda v: 255 if v > 16 else 0); d_.paste(0, (12, 12, w_ - 12, h_ - 8)); bad_ += d_.getbbox() is not None
        check(f"{n}: scrolled fast, nothing beside its glass", bad_ == 0, (bad_, "of", len(fr))); keep = [fr[0]]; [keep.append(g) for g in fr if far(g, keep[-1], 8)[0]]; keep = keep[::max(1, len(keep) // 16)][:16]; sh = Image.new("RGB", (4 * (w_ * 2 + 4), -(-len(keep) // 4) * (h_ * 2 + 4))); [sh.paste(g.resize((w_ * 2, h_ * 2)), (i % 4 * (w_ * 2 + 4), i // 4 * (h_ * 2 + 4))) for i, g in enumerate(keep)]; send("scroll-" + n, sh); rest()
def switches():
    other = "glass" if look_ == "color" else "color"; W_ = dict(T, **only("now_playing", "weather", "battery_hub", "stocks")); W_["stocks_symbols"] = "AAPL"; conf(**look(**W_)); time.sleep(4); rest(); a = bot(); fr = [a]
    for m in (dict(liquid_widgets=other), dict(background_color="acrylic"), dict(background_color="mica", widget_style="tiles"), dict(background_color="liquid"), dict(top_bar=True), dict(dock_edge="left"), {}): conf(**look(**dict(W_, **m))); time.sleep(2.5); fr.append(bot()); alive(p, str(m))
    stack("switched", fr); d_ = same(a, fr[-1]); check("back as it was after all the switching", d_[0] < 400, d_)
    for i in range(14): quick_conf(**look(**dict(W_, **[dict(liquid_widgets=other), dict(background_color="acrylic"), {}][i % 3]))); time.sleep((.05, .15, .4, .7)[i % 4])
    quick_conf(**look(**W_)); time.sleep(4); d_ = same(a, bot()); check("back as it was after quick switching", d_[0] < 400, d_); alive(p, "quick switching"); pic("switched-fast", BOT)
def ctrl_space(): u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0)
def strips(name, act, secs=1.1):
    fr = []; t0 = time.time(); th = threading.Timer(.08, act); th.start(); b = (0, SH - 130, SW, SH)
    while time.time() - t0 < secs: fr.append((time.time() - t0, ImageGrab.grab(b)))
    th.join(); keep = [fr[0]]
    for f in fr[1:]:
        if far(f[1], keep[-1][1], 10)[0] > 40: keep.append(f)
    keep = keep[:16]; sh = Image.new("RGB", (1920, 134 * len(keep)), (255, 0, 255))
    for i, (t, g) in enumerate(keep): sh.paste(g, (0, i * 134)); ImageDraw.Draw(sh).text((4, i * 134 + 4), f"{t * 1000:.0f}", fill=(255, 0, 0))
    send(name, sh)
def search():
    W1 = dict(T, search_whole_dock=True, stocks_symbols="AAPL", **only("now_playing", "weather", "stocks", "battery_hub", "claude_usage"))
    for tag, m in (("soft", {}), ("light", dict(glass_theme="light")), ("board", dict(background_color="acrylic", widget_style="board")), ("mag", dict(magnification=2.0))):
        L_ = look("light" if tag == "light" else "dark", **{k_: v for k_, v in dict(W1, **m).items() if k_ != "glass_theme"}); conf(**L_); time.sleep(5); rest(); a = bot(); z0 = strip()
        strips(f"search-in-{tag}", ctrl_space); time.sleep(.5); pic(f"search-open-{tag}", (0, SH - 420, SW, SH)); [key(ord(c)) for c in "NOTE"]; time.sleep(1); pic(f"search-typed-{tag}", (0, SH - 420, SW, SH)); esc(1); time.sleep(.2); strips(f"search-out-{tag}", lambda: key(27)); esc(2); rest(); time.sleep(1.5); d_ = same(a, bot()); check(f"{tag}: whole again after search", d_[0] < 600 and strip() == z0, (d_, z0, strip())); pair(f"search-back-{tag}", a, bot())
    # Opened and closed in a hurry, and the look changed while it's open, then closed at once.
    conf(**look(**W1)); time.sleep(4); rest(); a = bot()
    for i in range(10): ctrl_space(); time.sleep((.05, .12, .2, .3, .45)[i % 5]); key(27); key(27); time.sleep((.05, .15, .35)[i % 3])
    esc(3); rest(); time.sleep(2); d_ = same(a, bot()); check("whole after opening and closing in a hurry", d_[0] < 600, d_); pair("search-hurry", a, bot())
    other = "glass" if look_ == "color" else "color"
    for tag, m in (("other", dict(liquid_widgets=other)), ("acrylic", dict(background_color="acrylic")), ("size", dict(icon_size=60.0))):
        quick_conf(**look(**W1)); time.sleep(3.5); quick_conf(**look(**dict(W1, **m))); time.sleep(3.5); rest(); b = bot(); quick_conf(**look(**W1)); time.sleep(3.5); rest(); ctrl_space(); time.sleep(.8); quick_conf(**look(**dict(W1, **m))); time.sleep(1.6); pic(f"search-changed-{tag}", BOT); strips(f"search-changed-out-{tag}", lambda: (key(27), key(27))); esc(1); rest(); time.sleep(2); d_ = same(b, bot()); check(f"changed to {tag} while searching: whole after it", d_[0] < 600, d_); pair(f"search-changed-back-{tag}", b, bot())
        quick_conf(**look(**W1)); time.sleep(.35); strips(f"search-just-after-{tag}", ctrl_space); esc(3); rest(); time.sleep(2.5); d_ = same(a, bot()); check(f"search right after changing from {tag}: whole after it", d_[0] < 600, d_)
    alive(p, "search")
def tiny():
    fr = []
    for icon, pad in ((16.0, 0.0), (32.0, 0.0), (32.0, 9.0), (16.0, 30.0), (96.0, 0.0)):
        for g in ("color", "glass", "board", "flyouts", "tiles"):
            m = dict(T, icon_size=icon, padding=pad, **A); m.update(dict(liquid_widgets=g) if g in ("color", "glass") else dict(background_color="acrylic", widget_style=g)); quick_conf(**look(**m)); time.sleep(2.6)
            if p.poll() is not None: check(f"icons {icon} padding {pad} {g}: no crash", False, p.poll()); return
            time.sleep(.6); rest(); fr.append((icon, bot() if icon < 90 else ImageGrab.grab((0, SH - 160, SW, SH)))); z = strip()
            if z.get("music"): r = z["music"]; at(*cen(r)); wheel(-120); time.sleep(.3); down(); time.sleep(.5); esc(2); ap = zones()["Apps"]; at(*cen(ap)); time.sleep(.3)
            rest(); alive(p, f"icons {icon} padding {pad} {g}")
    for icon in (16.0, 32.0, 96.0): stack(f"tiny-{int(icon)}", [g for i, g in fr if i == icon])
def langs(*l): r = subprocess.run(["powershell", "-c", "$l = New-WinUserLanguageList " + l[0] + "; " + "".join(f"$l.Add('{x}'); " for x in l[1:]) + "Set-WinUserLanguageList $l -Force"], capture_output=True, text=True); say(r.stderr[-200:]); time.sleep(3)
def clock():
    langs("en-US", "ar-SA", "de-DE"); q, h = app("Letter", 300, 200, 700, 500); front(h)
    for theme in ("dark", "light"):
        for sec in (False, True):
            conf(**look(theme, **dict(T, clock_seconds=sec, **only("weather")))); time.sleep(3.5); z = zones(); say("status", {n: r for n, r in z.items() if not n.startswith("Widget")}); check(f"{theme} seconds {sec}: the language is there", "Language" in z and "Clock" in z, list(z)); s = [r for n, r in z.items() if not n.startswith("Widget") and n != "Apps"]; b = (min(r[0] for r in s) - 20, SH - 80, max(r[2] for r in s) + 20, SH); send(f"clock-{theme}-{sec}", ImageGrab.grab(b).resize(((b[2] - b[0]) * 3, 240), Image.LANCZOS))
    at(*zmid("Language")); down(); time.sleep(.5); check("the language's menu opens", menu_up(), [n for n, _ in menu()]); pick("Arabic"); time.sleep(1.5); r = zones()["Language"]; send("clock-arabic", ImageGrab.grab((r[0] - 60, SH - 80, min(SW, r[2] + 220), SH)).resize(((min(SW, r[2] + 220) - r[0] + 60) * 3, 240), Image.LANCZOS)); at(*zmid("Clock")); down(); time.sleep(1.5); check("a click on the clock opens the notification center", nc_up()); pic("clock-center", (900, 0, 1920, 1080)); esc(2); q.kill(); alive(p, "the clock")
for f in dict(look=(looks, panels, pulls, scrolls, switches), search=(search,), tiny=(tiny, clock))[what]: section(f)
done(p, out)
