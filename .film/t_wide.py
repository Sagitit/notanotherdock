from tkit import *
# Widgets made wider, scrolled fast, and the batteries' levels coming to rest.
paper(); out = r"D:\out\wide"; open(r"D:\song.txt", "w").write("x"); B = dict(background_color="acrylic", clock_seconds=True, widget_order=["left:music", "left:weather", "left:claude_usage", "left:codex_usage", "right:resources", "right:stocks", "right:battery"]); p = start("after", out, **look(**B)); time.sleep(7); off()
def strip(): return {n[7:]: r for n, r in zones().items() if n.startswith("Widget")}
def shown(z): return {n: r for n, r in z.items() if r[2] - r[0] > 4}
def split(z):
    a = zones()["Apps"]; v = sorted(shown(z).items(), key=lambda q: q[1][0]); return [q for q in v if q[1][0] < a[0]], [q for q in v if q[1][0] >= a[0]]
def split_(z):
    v = sorted(shown(z).items(), key=lambda q: q[1][0]); gaps = [(b[1][0] - a[1][2], i) for i, (a, b) in enumerate(zip(v, v[1:]))]; g, i = max(gaps); return v[:i + 1], v[i + 1:]
def look_at(name, was, W_=1920):
    z = strip(); v = sorted(shown(z).values()); ap = zones()['Apps']; mid_ = (ap[0] + ap[2]) / 2; clock = zones().get("Clock")
    check(f"{name}: none lost", len(shown(z)) == len(shown(was)), (list(shown(was)), list(shown(z)))); check(f"{name}: none overlap", all(a[2] <= b[0] + 1 for a, b in zip(v, v[1:])) and v[0][0] >= 0 and v[-1][2] <= (clock[0] if clock else W_), (v, clock)); check(f"{name}: apps in the middle", abs(mid_ - W_ / 2) <= 3, mid_); return z
def widen(n, by):
    z = strip(); l, r = split(z); left = n in [x[0] for x in l]; q = z[n]; y = (q[1] + q[3]) // 2; x = q[0] + 1 if left else q[2] - 1; drag((x, y), (x - by if left else x + by, y), lambda: pic(f"hold-{n}-{by}", (0, 940, 1920, 1080)), 30); off(); time.sleep(2.2)
def kept(name):
    global p
    a = strip(); c = {q: cfg().get(q) for q in ("widget_widths", "widget_forms")}; stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(14); off(); b = strip(); check(f"{name}: sizes kept after a restart", all(abs((a[n][2] - a[n][0]) - (b[n][2] - b[n][0])) <= 2 for n in a if n in b) and list(a) == list(b), (a, b, c)); pic(name.replace(" ", "-") + "-restarted", (0, 940, 1920, 1080))
def one(tag, W_=1920, **m):
    conf(**look(**dict(B, **m))); time.sleep(5); off(); z = strip(); say(tag, z, zones().get("Clock")); pic(f"{tag}-start", (0, W_ * 9 // 16 - 140, W_, W_ * 9 // 16)); was = look_at(tag + " at the start", z, W_)
    for n in list(shown(z)):
        for by in (120, 400, -500):
            w0 = strip()[n]; widen(n, by); z1 = look_at(f"{tag}: {n} by {by}", was, W_); say(n, by, w0[2] - w0[0], "->", z1[n][2] - z1[n][0], {k_: v[2] - v[0] for k_, v in z1.items()})
        pic(f"{tag}-{n}", (0, W_ * 9 // 16 - 140, W_, W_ * 9 // 16))
    n = list(shown(z))[0]; widen(n, 160); kept(tag); alive(p, tag)
def bottom():
    for st in ("board", "flyouts", "tiles"): one(st, widget_style=st, codex_usage=False)
def full(): one("full", stocks_symbols="AAPL, MSFT, NVDA, AMZN, GOOG")
def few(): one("few", stocks=False, codex_usage=False, claude_usage=False, resources=False)
def small():
    dm.w, dm.h = 1366, 768; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(4); one("small", 1366, codex_usage=False, claude_usage=False); dm.w, dm.h = 1920, 1080; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(4); conf(**look(**B)); time.sleep(2); look_at("back on the large screen", strip())
def scrolls():
    for st in ("board", "flyouts", "tiles"):
        for edge in ("bottom", "left", "right"):
            conf(**look(**dict(B, widget_style=st, dock_edge=edge, resources=True, stocks_symbols="AAPL, MSFT, NVDA, AMZN, GOOG", widget_widths=dict(stocks=150, battery=70, battery_hub=70, resources=80)))); time.sleep(5); off()
            z = zones(); say(st, edge, z)
            if edge != "bottom": pic(f"side-{st}-{edge}", (0, 0, 420, 1080) if edge == "left" else (1500, 0, 1920, 1080))
            for n in ("stocks", "battery", "resources", "weather"):
                r = z.get("Widget " + n)
                if not r or r[2] - r[0] < 5: continue
                if edge != "bottom": continue
                x, y = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2; at(x, y); time.sleep(.8); box = (r[0] - 14, r[1] - 14, r[2] + 14, r[3] + 12); a = ImageGrab.grab(box); fr = []; t0 = time.time(); go = [True]
                th = threading.Thread(target=lambda: [(wheel(-120 if i < 14 else 120), time.sleep((.03, .07, .12)[i % 3])) for i in range(22)]); th.start()
                while th.is_alive() or time.time() - t0 < 2.2: fr.append(ImageGrab.grab(box))
                bad_ = 0; w_, h_ = a.size
                for g in fr:
                    d_ = ImageChops.difference(g, a).convert("L").point(lambda v: 255 if v > 14 else 0); d_.paste(0, (13, 13, w_ - 13, h_ - 12)); bad_ += d_.getbbox() is not None
                check(f"{st}: {n} scrolled fast stays inside its glass", bad_ == 0, (bad_, "of", len(fr))); pair(f"outside-{st}-{n}", a.resize((w_ * 5, h_ * 5)), fr[len(fr) // 2].resize((w_ * 5, h_ * 5))) if bad_ else None
                keep = [fr[0]]; [keep.append(g) for g in fr if far(g, keep[-1], 8)[0]]; keep = keep[::max(1, len(keep) // 24)][:24]; sh = Image.new("RGB", (4 * (w_ + 4), -(-len(keep) // 4) * (h_ + 4))); [sh.paste(g, (i % 4 * (w_ + 4), i // 4 * (h_ + 4))) for i, g in enumerate(keep)]; send(f"scroll-{st}-{n}", sh); off(); time.sleep(.6)
        alive(p, "scrolled " + st)
def side():
    # On a side dock: the wheel up and down over the whole length.
    for edge in ("left", "right"):
        for st in ("board", "flyouts", "tiles"):
            conf(**look(**dict(B, widget_style=st, dock_edge=edge))); time.sleep(3.5); off(); r = rect("HarborDockWindow"); X = 45 if edge == "left" else 1875; b = (0, 0, 130, 1080) if edge == "left" else (1790, 0, 1920, 1080); a = ImageGrab.grab(b); strips = [a]
            for y in range(60, 1040, 90):
                u.SetCursorPos(X, y); time.sleep(.15)
                for i in range(6): wheel(-120); time.sleep(.05)
                strips.append(ImageGrab.grab(b)) if y % 180 == 60 else None
            off(); time.sleep(2); strips.append(ImageGrab.grab(b)); sh = Image.new("RGB", (len(strips) * 134, 1080)); [sh.paste(g, (i * 134, 0)) for i, g in enumerate(strips)]; send(f"side-{edge}-{st}", sh); alive(p, f"{edge} {st}")
def liquid():
    for st in ("board", "tiles", "flyouts"):
        conf(**look(**dict(B, widget_style=st, resources=False, stocks=False, now_playing=False, weather=False, codex_usage=False, claude_usage=False))); time.sleep(4); off(); a = share(p, 6); z = strip(); n = next(iter(z)); r = z[n]; c = ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); drag(c, (c[0] + 60, c[1]), None, 12); off(); b = share(p, 1.2); film(f"liquid-{st}", [(.02, lambda: drag(((lambda q: ((q[0] + q[2]) // 2, (q[1] + q[3]) // 2))(strip()[n])), c, None, 10))], (max(0, r[0] - 120), 960, r[2] + 120, 1080), 2.4, 4, 2); off(); time.sleep(4); d_ = share(p, 6); say(st, "% of a core: before", a, "just after", b, "at rest again", d_); check(f"{st}: at rest again after swinging", d_ < a + 2, (a, b, d_))
def quotes():
    # Several quotes: one click lists them, each line opens its own page.
    def pages(): return set(re.findall(r"https?://finance[^\s\"]+", subprocess.run(["powershell", "-c", "Get-CimInstance Win32_Process | % CommandLine"], capture_output=True, text=True).stdout))
    def quiet(): [subprocess.run(["taskkill", "/F", "/IM", x], capture_output=True) for x in ("msedge.exe", "firefox.exe", "chrome.exe")]; time.sleep(1.2)
    looks_ = [("board", dict(background_color="acrylic", widget_style="board")), ("flyouts", dict(background_color="acrylic", widget_style="flyouts")), ("tiles", dict(background_color="acrylic", widget_style="tiles")), ("colour", dict(background_color="liquid", top_bar=False, liquid_widgets="color")), ("glass", dict(background_color="liquid", top_bar=False, liquid_widgets="glass"))]
    for st, m in looks_:
        conf(**look(**dict(B, **dict(m, stocks_symbols="AAPL, MSFT, NVDA, AMZN")))); time.sleep(5); off()
        def lst(): r = strip()["stocks"]; at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.9); return [q for n, q in menu() if n != "panel" and not n.startswith("header")]
        quiet(); L = lst(); say(st, menu()); pic(f"quotes-{st}", (900, 500, 1920, 1080)); check(f"{st}: one click lists, no page", menu_up() and not pages(), pages()); big_ = [i for i, q in enumerate(L) if q[2] - q[0] > 60 and q[3] - q[1] > 30]; esc(2); got = []
        for i in big_:
            quiet(); L = lst()
            if len(L) <= i: continue
            q = L[i]; at(int((q[0] + q[2]) / 2), int((q[1] + q[3]) / 2)); down(); time.sleep(.8)
            if st == "board" and i > big_[0]: pic(f"board-picked-{i}", (900, 500, 1920, 1080)); q = L[big_[0]]; at(int((q[0] + q[2]) / 2), int((q[1] + q[3]) / 2)); down()
            time.sleep(3); got.append((i, sorted(x[-5:] for x in pages()), menu_up())); esc(2); [u.PostMessageW(H(h), 0x10, 0, 0) for h in win("HarborDockSettings")]
        say(st, "lines", got); check(f"{st}: all four pages can be opened", {x[-4:] for _, g, _ in got for x in g} >= {"AAPL", "MSFT", "NVDA", "AMZN"}, got); quiet()
        conf(**look(**dict(B, **dict(m, stocks_symbols="AAPL")))); time.sleep(9); off(); lst(); time.sleep(2.5); say(st, "one quote, a click:", "panel", menu_up(), "page", pages()); pic(f"one-quote-{st}", (900, 500, 1920, 1080)); esc(2); quiet()
for f in (quotes,): section(f)
done(p, out)
