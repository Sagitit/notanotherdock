from tkit import *
out = r"D:\out\scr"; mons = []
def displays():
    mons.clear(); u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, H, H, C.POINTER(W.RECT), H)(lambda m, d, r, l: mons.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0); mons.sort(key=lambda m: m[:2] != (0, 0)); return list(mons)
say("displays", displays()); check("two displays on the test PC", len(mons) == 2, mons)
def allpic(n): im = ImageGrab.grab(all_screens=True); send(n, im.resize((im.width // 2, im.height // 2), Image.LANCZOS))
def bars():
    got = []
    for h in win("HarborDockTopBar"):
        r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); got.append((r.left, r.top, r.right, r.bottom, bool(u.IsWindowVisible(H(h)))))
    return sorted(got)
def docks(): return len([h for h in win("HarborDockWindow") if u.IsWindowVisible(H(h))])
p = start("after", out, **look(display="all")); time.sleep(8); off()
def two():
    m = displays(); b = bars(); say("bars", b, "docks", docks()); check("a bar on each display", len(b) == len(m) and all(any(x[:2] == n[:2] and x[2] == n[2] and x[4] for x in b) for n in m), (m, b)); allpic("two")
    s = next(x for x in m if x[:2] != (0, 0)); P = {r[0]: tuple(map(int, r[1:])) for r in table(rf"D:\parts_{s[0]}.txt")}; say("second bar", P)
    for n in ("Dock", "Controls", "Clock", "Network", next(q for q in P if q.startswith("Widget"))):
        r = P[n]; at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.8); 
        im = ImageGrab.grab(all_screens=True); ox = min(q[0] for q in m); oy = min(q[1] for q in m); send("second-" + re.sub(r"\W", "", n), im.crop((max(s[0], r[0] - 500) - ox, s[1] - oy, min(s[2], r[0] + 600) - ox, s[1] - oy + 700))); esc(2); at(500, 500); down(); time.sleep(.3)
def fullscreen():
    m = displays()
    for i, d in enumerate(m):
        f, h = app(f"Film{i}", d[0], d[1], d[2] - d[0], d[3] - d[1], full=True); front(h); time.sleep(1.5); b = bars(); check(f"full screen on display {i + 1}: only its bar goes", [x[4] for x in b if x[:2] == d[:2]] == [False] and all(x[4] for x in b if x[:2] != d[:2]), b); allpic(f"full-{i}")
        o = m[1 - i]; q, g = app("Note", o[0] + 200, o[1] + 200, 600, 400); front(g); time.sleep(1.2); b = bars(); check(f"typing on the other display keeps it away", [x[4] for x in b if x[:2] == d[:2]] == [False], b); q.kill(); f.kill(); time.sleep(1.5); b = bars(); check("both back after", all(x[4] for x in b), b)
def maximized():
    for i, d in enumerate(displays()):
        q, h = app("Big", d[0] + 100, d[1] + 100, 700, 500); u.ShowWindow(H(h), 3); time.sleep(1.2); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); b = [x for x in bars() if x[:2] == d[:2]][0]; check(f"a maximized window stays below the bar {i + 1}", b[3] - 10 <= r.top <= b[3], (r.top, b)); allpic(f"max-{i}"); q.kill(); time.sleep(.6)
def unplug():
    a = stat(p)
    for i in range(4):
        subprocess.run(["DisplaySwitch.exe", "/internal"]); time.sleep(5); m = displays(); b = bars(); check(f"{i} one display: one bar", len(b) == len(m), (m, b)); subprocess.run(["DisplaySwitch.exe", "/extend"]); time.sleep(6); m = displays(); b = bars(); check(f"{i} two again: two bars", len(b) == len(m) == 2, (m, b))
        if i == 0: allpic("replugged")
    say("unplugged 4 times", a, stat(p)); alive(p, "after unplugging")
def sleepy():
    # Screens turned off and on, as when the PC is left alone.
    a = stat(p)
    for i in range(3): u.SendMessageTimeoutW(H(0xffff), 0x112, 0xF170, 2, 2, 1000, None); time.sleep(4); u.SendMessageTimeoutW(H(0xffff), 0x112, 0xF170, -1, 2, 1000, None); u.mouse_event(1, 5, 5, 0, 0); time.sleep(4)
    say("screens off and on 3 times", a, stat(p), bars()); a = stat(p)
    for i in range(25): open(r"D:\churn.txt", "w").close(); u.PostMessageW(H(0xffff), 0x7e, 32, 0); time.sleep(1); os.remove(r"D:\churn.txt"); u.PostMessageW(H(0xffff), 0x7e, 32, 0); time.sleep(1.6)
    time.sleep(3); b = stat(p); say("displays gone and back 25 times", a, b); check("no growth from screens going", b["handles"] - a["handles"] < 120 and b["mb"] - a["mb"] < 40, (a, b)); check("bars are back", len(bars()) == 2 and all(x[4] for x in bars()), bars()); allpic("after-sleep")
def sizes():
    for w_, h_ in ((1280, 720), (1600, 900), (1366, 768), (1920, 1080)):
        dm.w, dm.h = w_, h_; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(3.5); m = displays(); b = bars(); check(f"{w_}x{h_}: bar fits", any(x[:3] == (0, 0, m[0][2]) for x in b), (m, b)); pic(f"res-{w_}", (0, 0, m[0][2], m[0][3])); P = parts() if False else {r[0]: tuple(map(int, r[1:])) for r in table(r"D:\parts_0.txt")}; o = sorted(P.values()); check(f"{w_}: nothing overlaps", all(x[2] <= y[0] + 1 for x, y in zip(o, o[1:])), P)
for f in (two, fullscreen, maximized, unplug, sleepy, sizes): section(f)
done(p, out)
