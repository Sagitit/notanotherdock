from tkit import *
# The Windows look: does what lights up under the mouse get the click?
paper(); out = r"D:\out\win"; open(r"D:\song.txt", "w").write("x"); q, a = app("Letter", 100, 60, 500, 300)
A = dict(background_color="acrylic", search_shortcut="ctrl_space"); p = start("after", out, **look(widget_style="flyouts", **A)); time.sleep(7); off()
def scan(name, box, step=(26, 14), wait=.32, park=(60, 500)):
    # Runs over the whole panel and keeps every lit area; the pointer has to be inside it.
    u.SetCursorPos(*park); time.sleep(.6); base = ImageGrab.grab(box); boxes = {}; wrong = []
    for y in range(box[1] + 6, box[3] - 4, step[1]):
        for x in range(box[0] + 8, box[2] - 6, step[0]):
            u.SetCursorPos(x, y); time.sleep(wait); g = ImageGrab.grab(box); d = ImageChops.difference(g, base).convert("L").point(lambda v: 255 if v > 5 else 0).getbbox()
            if not d: continue
            b = (d[0] + box[0], d[1] + box[1], d[2] + box[0], d[3] + box[1]); boxes[b] = boxes.get(b, 0) + 1
            if not (b[0] - 2 <= x <= b[2] + 1 and b[1] - 2 <= y <= b[3] + 1): wrong.append(((x, y), b))
    im = base.copy(); d = ImageDraw.Draw(im)
    for b in boxes: d.rectangle((b[0] - box[0], b[1] - box[1], b[2] - box[0] - 1, b[3] - box[1] - 1), outline=(255, 60, 60))
    send("scan-" + name, im); say("scan", name, len(boxes), "lit areas", sorted(boxes.items(), key=lambda v: (v[0][1], v[0][0]))[:40]); check(f"{name}: the lit area is under the mouse", len(wrong) <= 1, wrong[:8]); return boxes
def one(z, cls, name, secs=1.0): at(*zmid(z)); down(); time.sleep(secs); check(name + " opens", visible(cls)); return rect(cls)
def clip(r): return (max(0, r[0]), max(0, r[1]), min(1920, r[2]), min(1080, r[3]))
def quick():
    Q = "HarborDockQuickSettings"; r = clip(one("System", Q, "quick settings")); say("quick at", r); pic("quick", r); scan("quick", r)
    L, T = r[0] + (r[2] - r[0] - 360) // 2, r[1]; say("left", L); shots = []
    theme = lambda: subprocess.run(["reg", "query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"], capture_output=True, text=True).stdout.split()[-1:]
    # The bottom row from the right: power, settings, pencil. Then the edit view.
    foot = r[3] - 24 - (r[3] - r[1] > 0 and 0); H_ = 1080
    for dx, n in ((358 - 24 + 8 - 18 + 0, "power"), (360 - 24 - 48, "settings"), (360 - 24 - 88, "pencil")):
        if not visible(Q): one("System", Q, "again")
        at(L + dx, foot); down(); time.sleep(.8); pic("quick-" + n, (1100, 420, 1920, 1080)); say(n, "windows", {c: visible(c) for c in (Q, "HarborDockMenu", "HarborDockSettings")}, "front", u.GetForegroundWindow())
        if n == "settings": shut() if visible("HarborDockSettings") else None
        if n != "pencil": esc(2); off(); down()
    r = clip(rect(Q)); scan("quick-edit", r); c = cfg(); T = r[1]
    for i in range(3): at(L + 24 + 108 * i + 48, T + 24 + 24); down(); time.sleep(.8); n = cfg(); say("edit click tile", i, {k_: v for k_, v in n.items() if v != c.get(k_)}); pic(f"edit-{i}", clip(rect(Q))); T = rect(Q)[1]
    esc(2); off(); down(); time.sleep(.5)
def notes():
    C_ = "HarborDockCalendar"; r = clip(one("Clock", C_, "notifications")); pic("notes", r); say("calendar at", r); boxes = scan("notes", r, (24, 13)); W_ = 360
    L = r[0] + (r[2] - r[0] - W_) // 2; T = r[1]
    # The first card's cross, a swipe, the months, then clear all.
    u.SetCursorPos(L + 180, T + 44 + 34); time.sleep(.5); pic("notes-hover", r); at(r[2] - (L - r[0]) - 16 - 32 + 15, T + 44 + 3 + 13); pic("notes-cross", r); down(); time.sleep(.8); r = clip(rect(C_)); pic("notes-one-gone", r); check("still open", visible(C_))
    at(L + W_ - 16 - 52 + 30, r[1] + 23); pic("clear-hover", r); down(); time.sleep(1); r = clip(rect(C_)); pic("notes-cleared", r); scan("calendar", r, (24, 13)); esc(2); off(); down()
def menus():
    for t, n in ((410, "app"),):
        x = (zones()["Widget music"][2] + zones()["Hidden"][0]) // 2; at(x, 1040); right(); time.sleep(.4); m = [v for k_, v in menu() if k_.startswith(("item", "group"))]; say("dock menu", [k_ for k_, _ in menu()]); b = (int(min(v[0] for v in m)) - 12, int(min(v[1] for v in m)) - 12, int(max(v[2] for v in m)) + 12, int(max(v[3] for v in m)) + 12); g = scan("dock-menu", b, (40, 6)); esc(2); off(); down()
    for w in ("battery", "stocks", "resources", "weather", "codex_usage", "claude_usage", "music"):
        z = zones().get("Widget " + w)
        if not z or z[2] - z[0] < 5: say("not shown", w); continue
        at(*zmid("Widget " + w)); down(); time.sleep(.9); m = [v for _, v in menu()]; b = clip(rect("HarborDockMenu")); pic("panel-" + w, b); say(w, "rows", menu())
        if w in ("battery", "stocks", "weather"): scan("panel-" + w, b, (30, 12))
        esc(2); off(); down()
def search():
    for mode in (dict(), dict(search_floating=True)):
        n = "-".join(mode) or "dock"; conf(**look(widget_style="flyouts", **A, **mode)); time.sleep(1); at(60, 500); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.8); check("search opens " + n, visible("HarborDockSearch"))
        for ch in "NOTE": key(ord(ch))
        time.sleep(1.8); r = clip(rect("HarborDockSearch")); say("search at", r); pic("search-" + n, r); base = None; seen = []
        for y in range(r[1] + 4, r[3] - 60 if not mode else r[3] - 4, 12):
            u.SetCursorPos((r[0] + r[2]) // 2, y); time.sleep(.35); g = ImageGrab.grab(r)
            if base is None: base = g; last = g; continue
            d = ImageChops.difference(g, last).convert("L").point(lambda v: 255 if v > 5 else 0).getbbox(); seen.append((y, d and (d[1] + r[1], d[3] + r[1]))); last = g
        say("search light moves", n, seen); esc(2); time.sleep(.6)
def settings_page():
    conf(**look(widget_style="flyouts", **A)); time.sleep(1); r = settings(out); page(1); tab("Hiding"); s = rect("HarborDockSettings"); pic("settings", s); scan("settings", (s[0] + 8, s[1] + 60, s[2] - 8, min(s[3], s[1] + 560)), (70, 13)); shut()
for f in (quick, notes, menus, search, settings_page): section(f)
q.kill(); done(p, out)
