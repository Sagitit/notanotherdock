from skit import *
# Large widgets in the top bar: all fit, on a wide and on a small screen.
out = r"D:\out\large"; os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x"); K = ("weather", "stocks", "battery", "resources", "claude_usage", "codex_usage", "music"); p = start("after", out, **look()); time.sleep(8); off()
def fits(name):
    P = parts(); w = sorted([(n, r) for n, r in P.items() if n.startswith("Widget")], key=lambda q: q[1][0]); l = max(r[2] for n, r in P.items() if n in ("Dock", "App", "Windows")); say(name, [(n[7:-1], r[2] - r[0]) for n, r in w], "left end", l); check(f"{name}: none on another", all(a[1][2] <= b[1][0] + 1 for a, b in zip(w, w[1:])) and (not w or w[0][1][0] >= l), (l, w)); send(name.replace(" ", "-"), ImageGrab.grab((0, 0, SW, 60))); return [n for n, _ in w]
def run_():
    for z in ("large", "medium", "small"): conf(**look(bar_widgets={n: z for n in K})); time.sleep(2); n = fits(f"all {z}"); check(f"all {z}: all seven are there", len(n) == 7, n)
    for some in (K[:3], K[2:6], ("music", "weather"), ("claude_usage", "codex_usage", "music")): conf(**look(bar_widgets={n: "large" if n in some else "medium" for n in K})); time.sleep(2); fits("large " + " ".join(some))
    # A long title in the middle, and one pulled larger when there's no room.
    q, h = app("A window with a very long name indeed", 300, 200, 800, 500); conf(**look(bar_widgets={n: "large" for n in K})); time.sleep(2); fits("with a window"); q.kill(); time.sleep(1); o = [n for n in parts() if "Stocks" in n][0]
    conf(**look(bar_widgets=dict({n: "large" for n in K}, stocks="small"))); time.sleep(2); a = parts()[o]; drag((a[0] + 2, 15), (a[0] - 320, 15)); time.sleep(1.2); say("pulled", a, parts().get(o), cfg()["bar_widgets"]); fits("one pulled larger")
def small():
    global SW
    dm.w, dm.h = 1366, 768; u.ChangeDisplaySettingsW(C.byref(dm), 0); time.sleep(5); SW = 1366
    for z in ("large", "medium", "small"): conf(**look(bar_widgets={n: z for n in K})); time.sleep(2); fits(f"small screen {z}")
for f in (run_, small): section(f)
done(p, out)
