from skit import *
# Windows pouring into their icons and back.
two = len(sys.argv) > 1; out = r"D:\out\genie"; T = dict(OFF, now_playing=False, resources=False, claude_usage=False, codex_usage=False, show_running_apps=True, magic_lamp=True, lamp_style="genie", lamp_speed=100, magnification=1.0, top_bar=False, display="all" if two else "main"); u.SystemParametersInfoW(0x49, 8, a_, 0)
p = start("after", out, **look(**T)); time.sleep(6)
def wr(h): r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return r.left, r.top, r.right, r.bottom
icon_ = lambda h: bool(u.IsIconic(H(h)))
SC_ = [1.0]
def note(t, *g):
    f = app(t, *g)
    if u.GetForegroundWindow() != f[1]: u.SetCursorPos(*[(a + b) // 2 for a, b in zip(wr(f[1])[:2], wr(f[1])[2:])]); time.sleep(.2); click(); time.sleep(.4)
    return f
def mini(h):
    if SC_[0] != 1.0: w = wr(h); u.SetCursorPos(w[2] - 154, w[1] + 20); time.sleep(.06); click(); return
    # A real click on the minimize button.
    w, r = W.RECT(), W.RECT(); u.GetWindowRect(H(h), C.byref(w)); dwm.DwmGetWindowAttribute(H(h), 5, C.byref(r), 16); n = (r.right - r.left) / 3; f = SC_[0]; u.SetCursorPos(int(w.left + (r.left + n * .5) * f), int(w.top + (r.top + r.bottom) / 2 * f) + 4); time.sleep(.06); click()
def shoot(name, act, secs=1.5, box=None):
    fr = []; t0 = time.time(); th = threading.Timer(.12, act); th.start()
    while time.time() - t0 < secs: fr.append((time.time() - t0, ImageGrab.grab(box, all_screens=box is None)))
    th.join(); keep = [fr[0]]
    for f in fr[1:]:
        if far(f[1], keep[-1][1], 12)[0] > 60: keep.append(f)
    keep = keep[:20]; w, h = keep[0][1].width // 3, keep[0][1].height // 3; sh = Image.new("RGB", (5 * (w + 4), -(-len(keep) // 5) * (h + 4))); d = ImageDraw.Draw(sh)
    for i, (t, g) in enumerate(keep): sh.paste(g.resize((w, h), Image.LANCZOS), (i % 5 * (w + 4), i // 5 * (h + 4))); d.text((i % 5 * (w + 4) + 4, i // 5 * (h + 4) + 4), f"{t * 1000:.0f}", fill=(255, 0, 0))
    send(name, sh); say(name, len(fr), "frames,", len(keep), "different"); return len(keep)
def running():
    # The running app's icon: right of the pinned ones, found by what changes when it starts.
    z = zones()["Apps"]; return z
def icon_at(g0, g1): b = far(g0, g1, 30)[1]; return b
def each(tag, mag=1.0, glass="liquid", scale=1.0):
    conf(**look(background_color=glass, **dict(T, magnification=mag))); time.sleep(2); off(); q, h = note("Letter", 460, 120, 900, 560); time.sleep(1.5); off(); clean = ImageGrab.grab(); r0 = wr(h); z = running(); X = int(z[2] - (z[2] - z[0]) * .15); Y = z[1] + 28; found = None
    n = shoot(f"{tag}-min", lambda: mini(h)); check(f"{tag}: minimized", icon_(h)); check(f"{tag}: seen moving", n >= 4, n); time.sleep(.8); off(); gone = ImageGrab.grab(); 
    # Its icon: tried from the right (the bin is last).
    for x in range(int(z[2]) - int(92 * scale), int(z[0]), -int(54 * scale)):
        nudge(x, Y); time.sleep(.9); down()
        if not icon_(h): found = x; break
        off()
    check(f"{tag}: back by its icon", bool(found) and wr(h) == r0, (found, wr(h), r0)); time.sleep(1); off(); time.sleep(.8); d_ = far(ImageGrab.grab((420, 100, 1400, 700)), clean.crop((420, 100, 1400, 700)), 40); check(f"{tag}: nothing left on the screen", d_[0] < 400, d_)
    if found:
        # With the mouse resting on the (large) icon: minimize by its icon, then back.
        nudge(found, Y); time.sleep(.9); a = shoot(f"{tag}-icon-min", click); check(f"{tag}: minimized by its icon", icon_(h)); time.sleep(.7); b = shoot(f"{tag}-icon-back", click); check(f"{tag}: and back", not icon_(h) and wr(h) == r0, wr(h)); say(tag, "seen", a, b)
        # Changing your mind halfway.
        for i in range(8): click(); time.sleep((.08, .16, .25, .4)[i % 4])
        time.sleep(1.6); s = icon_(h); check(f"{tag}: quick clicks end somewhere whole", s or wr(h) == r0, (s, wr(h))); off(); time.sleep(.6); pic(f"{tag}-after-quick"); u.ShowWindow(H(h), 9); time.sleep(1)
    # Behind the dock: a window that reaches the screen's end.
    u.ShowWindow(H(h), 3); time.sleep(1); shoot(f"{tag}-max-min", lambda: mini(h)); check(f"{tag}: a maximized one", icon_(h)); shoot(f"{tag}-max-back", lambda: u.PostMessageW(H(h), 0x112, 0xF120, 0)); check(f"{tag}: maximized again", bool(u.IsZoomed(H(h)))); q.kill(); time.sleep(1); alive(p, tag)
def plain(): each("plain")
def magnified(): each("magnified", 1.6)
def acrylic(): each("acrylic", 1.3, "acrylic")
def larger():
    u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(5)
    SC_[0] = 1.25
    try: each("at-125", 1.3, scale=1.25)
    finally: SC_[0] = 1.0; u.SystemParametersInfoW(0x9F, 0, None, 1); time.sleep(4)
def together():
    conf(**look(**T)); time.sleep(1.5); a = [note(f"Page {i}", 120 + 260 * i, 90 + 70 * i, 640, 420) for i in range(4)]; off(); time.sleep(1); clean = ImageGrab.grab(); R = [wr(h) for _, h in a]
    def wind(): u.keybd_event(0x5B, 0, 0, 0); u.keybd_event(0x44, 0, 0, 0); u.keybd_event(0x44, 0, 2, 0); u.keybd_event(0x5B, 0, 2, 0)
    shoot("win-d", wind, 2); time.sleep(.8); st = [(icon_(h), bool(u.IsWindowVisible(H(h)))) for _, h in a]; pic("win-d-after"); say("after Win+D", st); shoot("win-d-back", wind, 2); time.sleep(1); check("all back after Win+D twice", [wr(h) for _, h in a] == R and not any(icon_(h) for _, h in a), [wr(h) for _, h in a]); pic("win-d-back-after"); d_ = far(ImageGrab.grab((0, 60, 1920, 900)), clean.crop((0, 60, 1920, 900)), 40); check("looks as before", d_[0] < 1500, d_)
    for i in range(5): wind(); time.sleep((.1, .3, .7)[i % 3])
    time.sleep(2.5); [u.ShowWindow(H(h), 9) for _, h in a]; time.sleep(2); check("whole after Win+D five times fast", [wr(h) for _, h in a] == R, [wr(h) for _, h in a]); shoot("all-at-once", lambda: [u.PostMessageW(H(h), 0x112, 0xF020, 0) for _, h in a], 2); check("four at once", all(icon_(h) for _, h in a)); [u.PostMessageW(H(h), 0x112, 0xF120, 0) for _, h in a]; time.sleep(2); check("and back", [wr(h) for _, h in a] == R); s = stat(p)
    for i in range(40): h = a[i % 4][1]; u.PostMessageW(H(h), 0x112, 0xF020, 0); time.sleep(.45); u.PostMessageW(H(h), 0x112, 0xF120, 0); time.sleep(.45)
    time.sleep(3); e = stat(p); say("40 times", s, e); check("no growth", e["handles"] - s["handles"] < 60 and e["mb"] - s["mb"] < 30, (s, e)); [q.kill() for q, _ in a]; alive(p, "Win+D")
def sides():
    for e in ("left", "right"):
        conf(**look(**dict(T, dock_edge=e))); time.sleep(3); q, h = note("Side", 500, 200, 800, 500); off(); r0 = wr(h); shoot(f"side-{e}-min", lambda: mini(h)); shoot(f"side-{e}-back", lambda: u.PostMessageW(H(h), 0x112, 0xF120, 0)); check(f"{e}: whole again", wr(h) == r0); q.kill(); time.sleep(.6)
def behind():
    # The minimize button of a window that isn't the active one, slow and quick, on each display.
    m = []; u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, H, H, C.POINTER(W.RECT), H)(lambda a, d, r, l: m.append((r[0].left, r[0].top)) or 1), 0); m.sort(key=lambda r: r != (0, 0)); m = m if two else m * 2
    for n in range(3):
        a = [note(f"Turn {i}", d[0] + 100 + 60 * i, d[1] + 100 + 330 * i * (not two), 640, 300) for i, d in enumerate(m)]; off(); time.sleep(1.2); h = a[0][1]; say("behind", n, "active before:", u.GetForegroundWindow() == h); shoot(f"behind-{n}-min", lambda: mini(h), 1.2); check(f"behind {n}: minimized", icon_(h)); shoot(f"front-{n}-min", lambda: mini(a[1][1]), 1.2); [q.kill() for q, _ in a]; time.sleep(1)
def screens():
    m = []; u.EnumDisplayMonitors(None, None, C.WINFUNCTYPE(C.c_int, H, H, C.POINTER(W.RECT), H)(lambda a, d, r, l: m.append((r[0].left, r[0].top, r[0].right, r[0].bottom)) or 1), 0); m.sort(key=lambda r: r[:2] != (0, 0)); say("displays", m)
    a = [note(f"On {i}", d[0] + 200, d[1] + 120, 700, 440) for i, d in enumerate(m)]; R = [wr(h) for _, h in a]; off()
    for i, (_, h) in enumerate(a): shoot(f"screen-{i}-min", lambda: mini(h), 1.2); check(f"display {i}: minimized", icon_(h)); shoot(f"screen-{i}-back", lambda: u.PostMessageW(H(h), 0x112, 0xF120, 0), 1.2); check(f"display {i}: back", wr(h) == R[i], wr(h))
    shoot("screens-both-min", lambda: (mini(a[0][1]), mini(a[1][1])), 1.4); shoot("screens-both-back", lambda: [u.PostMessageW(H(h), 0x112, 0xF120, 0) for _, h in a], 1.4); check("both back where they were", [wr(h) for _, h in a] == R)
    # From one display to the other, then minimized there.
    h = a[0][1]; u.SetWindowPos(H(h), None, m[1][0] + 150, m[1][1] + 200, 0, 0, 0x15); time.sleep(1); r = wr(h); shoot("moved-over-min", lambda: mini(h), 1.2); u.PostMessageW(H(h), 0x112, 0xF120, 0); time.sleep(1.2); check("moved over and back", wr(h) == r, (wr(h), r)); [q.kill() for q, _ in a]; alive(p, "two displays")
for f in ((behind,) if two else (larger, behind)): section(f)
done(p, out)
