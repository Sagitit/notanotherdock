from kit import *
WHICH = ("before", "after")
exec(open(r".film\move.py").read().split("styles = [")[0].split("from kit import *")[1])
WID = dict(weather=True, battery_hub=True, stocks=True, claude_usage=True, resources=True, now_playing=True, pinned=base["pinned"][:3], status_area=False)
def go(which, style, order):
    out = rf"D:\out\{which}"
    p = start(which, out, **cfg(style, WID, animation_ms=140)); time.sleep(6)
    print("Z STAT", which, style, "made ahead", [l.strip() for l in open(r"D:\perf.txt") if " made " in l][:40] if os.path.exists(r"D:\perf.txt") else None)
    for turn in (1, 2):
        for n in order:
            for i in range(8): u.SetCursorPos(900 + 4 * i, 1030); time.sleep(.05)
            time.sleep(.8); r = parts().get(n)
            if not r: print("Z STAT no", n); continue
            if os.path.exists(r"D:\perf.txt"): open(r"D:\perf.txt", "w").close()
            x = (r[0] + r[2]) // 2 if n != "Music" else r[0] + 20
            u.SetCursorPos(x, 1035); time.sleep(.6)
            u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); t = time.time()
            box = (max(0, x - 230), 380, x + 230, 1080); v = film(box, [.06, .12, .2, .3, .45, .7, 1.2], t); time.sleep(1.2)
            if n in ("Weather", "Stocks") : send(f"{which}-{style}-{n}-{turn}", row([i.resize((230, 350)) for i in v]))
            L = [l.split() for l in open(r"D:\perf.txt")]; c = [float(l[0]) for l in L if l[1] == "CLICK"]; c = c[0] if c else 0
            say = [f"{' '.join(l[1:-1])}@{float(l[0]) - c:.0f}={l[-1]}" for l in L if l[1] in ("entries", "layout", "shown", "CLICK")]
            pa = [float(l[-1]) for l in L if l[1] == "paint"]; em = [float(l[-1]) for l in L if l[1] == "emoji"]
            print("Z STAT", which, style, n, turn, say, "paints", len(pa), "first", pa[:4], "mean", round(sum(pa[1:]) / max(1, len(pa) - 1), 2), "max", max(pa[1:] or [0]), "emoji", em[:6], "made", sum(l[1] == "made" for l in L), "later", round(sum(em[6:]) / max(1, len(em) - 6), 2))
            u.SetCursorPos(300, 300); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1)
    stop(p); logs(out)
allw = ["Weather", "Stocks"]
for which in WHICH: 
    for style in ("board", "flyouts"): go(which, style, allw)
