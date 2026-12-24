from kit import *
out = r"D:\out\sets"; p = start("after", out, **look()); E = dict(os.environ, TEMP=out, TMP=out)
for theme in ("dark", "light"):
    conf(**look(theme)); subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E); time.sleep(4)
    r = rect("HarborDockSettings"); X, Y = r[0], r[1]; P = lambda x, y: (X + int(x * 1.44), Y + int(y * 1.44)); z = lambda n, b: send(n, ImageGrab.grab((X + b[0], Y + b[1], X + b[2], Y + b[3])).resize(((b[2] - b[0]) * 2, (b[3] - b[1]) * 2), Image.LANCZOS))
    z("previews-" + theme, (255, 120, 1000, 260))
    drag(P(553, 225), P(530, 225), lambda: z("held-slider-" + theme, (640, 280, 1000, 400)))
    drag(P(232, 65), P(380, 65), lambda: z("held-tab-" + theme, (255, 60, 1000, 130))); pic("top-bar-page-" + theme, r)
    at(*P(333, 65)); down(); pic("top-bar-page2-" + theme, r)
    u.SetCursorPos(*P(400, 400)); u.mouse_event(0x800, 0, 0, C.c_ulong(-1200 & 0xffffffff), 0); time.sleep(1); pic("top-bar-page3-" + theme, r)
    at(*P(66, 204)); down(); pic("widgets-" + theme, r); at(*P(430, 200)); 
    for i in range(3): u.SetCursorPos(*P(430, 300)); u.mouse_event(0x800, 0, 0, C.c_ulong(-600 & 0xffffffff), 0); time.sleep(1); pic(f"widgets-{theme}-{i}", r)
    at(*P(66, 104)); down(); pic("behaviour-" + theme, r)
    for i in range(8): u.SetCursorPos(*P(230 + 45 * i, 120 + 40 * i)); time.sleep(.05)
    time.sleep(.5); pic("behaviour-hovered-" + theme, r)
    u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
print("Z STAT cfg", {k: v for k, v in json.load(open(cfgd + r"\config.json")).items() if k.startswith("bar_") or k in ("top_bar", "liquid_bend")}); stop(p); logs(out)
