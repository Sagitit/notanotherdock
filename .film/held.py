from kit import *
out = r"D:\out\held"; p = start("after", out, **look()); E = dict(os.environ, TEMP=out, TMP=out)
def opened():
    subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E); time.sleep(4); r = rect("HarborDockSettings"); return r
def shut(): u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
for theme in ("dark", "light"):
    conf(**look(theme)); r = opened(); X, Y = r[0], r[1]; P = lambda x, y: (X + int(x * 1.44), Y + int(y * 1.44)); z = lambda b: ImageGrab.grab((X + b[0], Y + b[1], X + b[2], Y + b[3])).resize(((b[2] - b[0]) * 2, (b[3] - b[1]) * 2), Image.LANCZOS)
    T = (255, 60, 1000, 130); rows = [z(T)]
    for b in ((300, 65), (270, 65), (430, 65), (590, 65)): drag(P(232, 65), P(*b), lambda: rows.append(z(T))); at(*P(232, 65)); down()
    stack("tabs-" + theme, rows); print("Z STAT win", r)
    rows = []
    for b in ((530, 225), (600, 225)): drag(P(553, 225), P(*b), lambda: rows.append(z((640, 280, 1000, 400))))
    stack("slider-" + theme, rows)
    at(*P(66, 104)); down(); pic("behaviour-" + theme, r); shut()
for theme in ("dark", "light"):
    for kind in ("system", "acrylic"):
        conf(**dict(look(theme), background_color=kind)); r = opened(); u.SetCursorPos(960, 1000); time.sleep(1); pic(f"windows-{kind}-{theme}", r); shut()
stop(p); logs(out)
