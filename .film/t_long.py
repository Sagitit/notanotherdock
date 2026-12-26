from tkit import *
import random, sys
glass, mins = sys.argv[1], float(sys.argv[2]); paper(); out = r"D:\out\long" + glass; random.seed(7)
os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x")
p = start("after", out, **look(background_color=glass, clock_seconds=True)); time.sleep(10); q, h = app("Letter", 300, 200, 700, 500); say(0, "start", stat(p))
MODES = [{}, dict(top_bar=False, liquid_widgets="color", search_whole_dock=True, search_shortcut="ctrl_space"), dict(top_bar=False, liquid_widgets="glass", search_whole_dock=True, search_shortcut="ctrl_space")]; BAR = True
def spots():
    if glass == "liquid" and BAR: return [((r[0] + r[2]) // 2, (r[1] + r[3]) // 2) for r in parts().values()]
    return [((r[0] + r[2]) // 2, (r[1] + r[3]) // 2) for r in zones().values()]
acts = 0
def step():
    # What a person does all day: opens panels, moves over the dock, switches apps, types, minimizes.
    k_ = random.random()
    if k_ < .22 and glass == 'liquid': at(*(mid('Clock') if BAR else zmid('Clock'))); down(); time.sleep(.9); [(u.SetCursorPos(1700 + random.randint(-150, 150), random.randint(100, 900)), wheel(random.choice((-120, 120))), time.sleep(.05)) for _ in range(12)]; random.random() < .3 and (u.SetCursorPos(*map(int, open(r'D:\nce.txt').read().split())), time.sleep(.3), down()); esc(3); at(500, 500); down()
    elif k_ < .3 and not BAR: at(60, 500); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.7); [key(ord(c)) for c in 'NOT']; time.sleep(.6); esc(3)
    elif k_ < .45: at(*random.choice(spots())); down(); time.sleep(.6); esc(2); at(500, 500); down()
    elif k_ < .7:
        for x in range(560, 1360, 14): u.SetCursorPos(x, 1040); time.sleep(.006)
        u.SetCursorPos(500, 420)
    elif k_ < .85: u.PostMessageW(H(h), 0x112, 0xF020, 0); time.sleep(1); u.PostMessageW(H(h), 0x112, 0xF120, 0); time.sleep(1)
    else:
        for x in range(0, 60): u.SetWindowPos(H(h), None, 300 + 8 * x, 200 + 6 * x, 0, 0, 0x15); time.sleep(.012)
log = [(0, stat(p))]; t0 = time.time(); nxt = 120; MODE = 0
while time.time() - t0 < mins * 60 and p.poll() is None:
    m_ = int((time.time() - t0) / 100) % 3
    if glass == 'liquid' and m_ != MODE: MODE = m_; BAR = m_ == 0; esc(3); conf(**look(background_color=glass, clock_seconds=True, **MODES[m_])); time.sleep(2.5)
    step(); acts += 1
    if time.time() - t0 > nxt:
        esc(2); time.sleep(3); s = stat(p); log.append((round((time.time() - t0) / 60, 1), s)); say(round((time.time() - t0) / 60, 1), "min", acts, "actions", s); nxt += 120
esc(3); u.SetCursorPos(500, 400); time.sleep(5); say("at rest", share(p, 20), "% of a core"); s = stat(p); say("end", s, "after", acts, "actions"); mid_ = log[len(log) // 3][1]; check("memory settles", s["mb"] - mid_["mb"] < 30 and s["handles"] - mid_["handles"] < 150, (mid_, s)); pic("end"); q.kill(); done(p, out)
