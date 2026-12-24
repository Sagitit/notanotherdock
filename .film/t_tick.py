from tkit import *
paper(); out = r"D:\out\tick"; open(r"D:\song.txt", "w").write("x"); p = start("after", out, **look(resources=True)); time.sleep(8); off()
def held(phase, ms):
    # One click, pressed at `phase` of a second and held for `ms`.
    now = time.time(); time.sleep(max(0, math.floor(now) + 1 + phase - now)); u.mouse_event(2, 0, 0, 0, 0); time.sleep(ms / 1000); u.mouse_event(4, 0, 0, 0, 0)
def wide(n): time.sleep(.7); r = parts()[n]; return r[2] - r[0]
def sizes(phase):
    got = []
    for n in ("Widget(Weather)", "Widget(Resources)"):
        at(*mid(n)); right(); time.sleep(.4)
        for i in range(8):
            want = "Small" if i % 2 == 0 else "Large"; r = next(r for m, r in menu() if want in m); u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.2); a = wide(n); held(phase, 100); b = wide(n); got.append(((b < a) if want == "Small" else (b > a)) or None if a != b else False)
        esc(2); off()
    return [bool(g) for g in got]
def go():
    # The menu gets new contents each second. Small/Large each time makes it change size.
    for name, ph in (("in the middle of a second", .45), ("while the clock ticks", .95)): g = sizes(ph); check(f"16 clicks {name} (100 ms each)", all(g), (sum(g), "of", len(g), g))
def kept():
    n = "Widget(Weather)"; at(*mid(n)); right(); time.sleep(.3); pick("Large"); time.sleep(.5); esc(2); off(); time.sleep(1.5); a = {x: r[2] - r[0] for x, r in parts().items() if "Widget" in x}; c = cfg().get("bar_widgets"); say("saved", c); global p
    stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(12); off(); time.sleep(3); b = {x: r[2] - r[0] for x, r in parts().items() if "Widget" in x}; check("sizes after a restart", a == b and cfg().get("bar_widgets") == c, (a, b, cfg().get("bar_widgets")))
for f in (go, kept): section(f)
done(p, out)
