from tkit import *
# The Windows look's quick settings and notifications: each button by its own place.
paper(); out = r"D:\out\win"; open(r"D:\song.txt", "w").write("x"); q, a = app("Letter", 100, 60, 500, 300)
A = dict(background_color="acrylic", search_shortcut="ctrl_space"); p = start("after", out, **look(**A)); time.sleep(7); off(); Q, K = "HarborDockQuickSettings", "HarborDockCalendar"
def hits():
    x, y = 60, 500; r = rect(NOW[0]); u.SetCursorPos((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); time.sleep(.15); u.SetCursorPos((r[0] + r[2]) // 2 + 3, (r[1] + r[3]) // 2); time.sleep(.3); return {r[0]: tuple(map(int, r[1:5])) for r in table(r"D:\hits.txt")}
NOW = [Q]
def opened(z, cls):
    NOW[0] = cls
    if not visible(cls): at(*zmid(z)); down(); time.sleep(.9)
    check(z + " opens", visible(cls)); return hits()
def lights(name, Z, only=None):
    # Each button lights up where it is, from its middle to near its corners, and only there.
    b = Z["panel"]; b = tuple(b); u.SetCursorPos(60, 500); time.sleep(.7); base = ImageGrab.grab(b); im = base.copy(); d = ImageDraw.Draw(im); bad_, none = [], []
    for n, r in Z.items():
        if n == "panel" or (only and not only(n)): continue
        d.rectangle((r[0] - b[0], r[1] - b[1], r[2] - b[0] - 1, r[3] - b[1] - 1), outline=(255, 60, 60))
        for x, y in (((r[0] + r[2]) // 2, (r[1] + r[3]) // 2), (r[0] + 3, r[1] + 3), (r[2] - 4, r[3] - 4)):
            u.SetCursorPos(x, y); time.sleep(.45); g = ImageChops.difference(ImageGrab.grab(b), base).convert("L").point(lambda v: 255 if v > 5 else 0).getbbox()
            if not g: none.append(n); continue
            g = (g[0] + b[0], g[1] + b[1], g[2] + b[0], g[3] + b[1])
            if not (g[0] - 4 <= x <= g[2] + 4 and g[1] - 4 <= y <= g[3] + 4): bad_.append((n, (x, y), g))
    send("lights-" + name, im); say(name, "buttons", len(Z) - 1, "nothing lit:", sorted(set(none)), [none.count(n) for n in sorted(set(none))]); check(f"{name}: what lights up is under the mouse", not bad_, bad_[:6])
def click_(r): at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.6)
P = (1100, 420, 1920, 1080)
def quick():
    Z = opened("System", Q); say("hits", Z); lights("quick", Z)
    Z = opened("System", Q); click_(Z["Power"]); say("power", [n for n, _ in menu()], menu_up(), visible(Q)); pic("quick-power", P); esc(3); off(); down(); time.sleep(.5)
    Z = opened("System", Q); click_(Z["Settings"]); time.sleep(1.5); say("settings", visible("HarborDockSettings")); pic("quick-settings"); shut(); esc(); off(); down(); time.sleep(.5); u.SetForegroundWindow(H(a))
    Z = opened("System", Q); n = next(k_ for k_ in Z if k_.startswith("Devices")) if any(k_.startswith("Devices") for k_ in Z) else None
    if n: click_(Z[n]); pic("quick-devices", P); say("devices", [n for n, _ in menu()]); esc(3)
    reg = lambda: subprocess.run(["reg", "query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"], capture_output=True, text=True).stdout.split()[-1:]
    Z = opened("System", Q); w = reg(); click_(Z["Tile(3)"]); time.sleep(2); n = reg(); check("Dark mode switches Windows", w != n, (w, n)); pic("quick-dark", P); Z = opened("System", Q); click_(Z["Tile(3)"]); time.sleep(2); check("and back", reg() == w, reg())
    Z = opened("System", Q); click_(Z["Edit"]); time.sleep(.6); Z = hits(); pic("edit", P); lights("edit", Z); names = lambda: sorted(k_ for k_ in hits() if k_.startswith(("Tile", "Spare")))
    Z = hits(); c0 = cfg(); n0 = names(); click_(Z["Tile(1)"]); n1 = names(); pic("edit-less", P); check("a tile is taken away", len([k_ for k_ in n1 if "Tile" in k_]) == len([k_ for k_ in n0 if "Tile" in k_]) - 1, (n0, n1)); Z = hits(); click_(Z["Spare(0)"]); n2 = names(); pic("edit-more", P); check("a spare is added", len([k_ for k_ in n2 if "Tile" in k_]) == len([k_ for k_ in n1 if "Tile" in k_]) + 1, (n1, n2))
    Z = hits(); m = lambda r: ((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); drag(m(Z["Tile(0)"]), m(Z["Tile(4)"]), lambda: pic("edit-drag", P)); pic("edit-dragged", P); c1 = cfg(); say("changed settings", {k_: v for k_, v in c1.items() if v != c0.get(k_)}); Z = hits(); click_(Z["Edit"]); pic("edit-done", P); check("still open after finishing", visible(Q)); esc(2); off(); down(); time.sleep(.5)
def notes():
    Z = opened("Clock", K); say("hits", {k_: v for k_, v in Z.items() if "Day" not in k_}); lights("notes", Z, lambda n: "Day" not in n or n in ("Day(8)", "Day(20)")); n_ = lambda Z: sum(k_.startswith("Note(") for k_ in Z)
    Z = opened("Clock", K); u.SetCursorPos(*[(Z["Note(0)"][i] + Z["Note(0)"][i + 2]) // 2 for i in (0, 1)]); time.sleep(.5); r = Z["Dismiss(0)"]; at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); pic("cross", Z["panel"]); down(); time.sleep(1); W_ = hits(); check("one notification goes", visible(K) and n_(W_) == n_(Z) - 1, (n_(Z), n_(W_))); pic("one-gone", W_["panel"])
    for b in ("Prev", "Next", "Next"): click_(hits()[b]); pic("month-" + b, hits()["panel"])
    click_(hits()["ClearAll"]); time.sleep(.8); W_ = hits(); check("Clear all clears", n_(W_) == 0 and visible(K), n_(W_)); pic("cleared", W_["panel"]); esc(2); off(); down()
def search():
    for mode in (dict(), dict(search_floating=True)):
        n = "-".join(mode) or "dock"
        for edge in ("top", "bottom"):
            conf(**look(**A, **mode)); time.sleep(1); at(60, 500); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.8)
            for ch in "NOTE": key(ord(ch))
            time.sleep(1.8); r = rect("HarborDockSearch"); x = (r[0] + r[2]) // 2
            # Notepad is lit first, right by the field. An arrow key lights the next one: the two of them are where the pictures differ.
            box = (max(0, r[0]) + 60, max(0, r[1]), min(1920, r[2]) - 60, min(1080, r[3])); grab = lambda: ImageGrab.grab(box); same = lambda g, h: sum(ImageChops.difference(g, h).convert("L").histogram()[4:]); u.SetCursorPos(40, 500); time.sleep(.5); A_ = grab(); key(0x28 if mode else 0x26); time.sleep(.6); B_ = grab(); key(0x26 if mode else 0x28); time.sleep(.6); d = ImageChops.difference(A_, B_).convert("L").point(lambda v: 255 if v > 5 else 0).getbbox()
            if not d or d[3] - d[1] < 60: check(f"search {n}: rows found", False, d); esc(2); continue
            T, B__ = d[1] + box[1], d[3] + box[1]; M = (T + B__) // 2; rows_ = [(T, M), (M, B__)]; got = []
            for y in (T + 3, M - 4, M + 4, B__ - 3): u.SetCursorPos(x, y); time.sleep(.6); g = grab(); got.append("Notepad" if same(g, A_) < same(g, B_) else "next")
            want = ["Notepad", "Notepad", "next", "next"] if mode else ["next", "next", "Notepad", "Notepad"]; check(f"search {n}: the row under the mouse lights up", got == want, (rows_, got))
            t = rows_[0] if mode else rows_[-1]; at(x, t[0] + 3 if edge == "top" else t[1] - 3); pic(f"search-{n}-{edge}", (max(0, r[0]), max(0, r[1]), r[2], min(1080, r[3]))); down(); time.sleep(2.5); f = u.GetForegroundWindow(); b = C.create_unicode_buffer(200); u.GetWindowTextW(H(f), b, 200); check(f"search {n}: a click near the {edge} edge opens Notepad", "Notepad" in b.value, b.value); u.PostMessageW(H(f), 0x10, 0, 0) if "Notepad" in b.value else None; time.sleep(.8); esc(2)
for f in (quick, notes, search): section(f)
q.kill(); done(p, out)
