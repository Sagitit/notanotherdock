# TEMPORARY: Edit Controls in Liquid glass, timed, before and after the one material.
exec(open(r".film\glass.py").read().split("# (The last:")[0])
exec("def names(h):" + open(r".film\cc.py").read().split("def names(h):")[1].split("BOX = ")[0])
def click(x, y): u.SetCursorPos(int(x), int(y)); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
BOX = (1400, 40, 1920, 1000)
import psutil
def cpu(name):
    t = 0.0
    for p_ in psutil.process_iter(["name"]):
        if (p_.info["name"] or "").lower() == name:
            try: c = p_.cpu_times(); t += c.user + c.system
            except Exception as e: print("Z STAT cpu", name, e)
    return t
# Test machines have Windows' "Animation effects" off, which skips the slide altogether.
u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 3)
on_ = W.BOOL(); u.SystemParametersInfoW(0x1042, 0, C.byref(on_), 0); print("Z STAT animation effects on:", bool(on_.value))
def threads(name):
    got = {}
    for p_ in psutil.process_iter(["name"]):
        if (p_.info["name"] or "").lower() == name:
            try: got.update({t.id: t.user_time + t.system_time for t in p_.threads()})
            except Exception as e: print("Z STAT threads", e)
    return got
for which in ("before", "full", "norim", "nolens"):
    u.SystemParametersInfoW(20, 0, r"D:\stripes.bmp", 3); time.sleep(1.5)
    out = rf"D:\out\{which}-edit"
    p = start(which, out, **opts(move_hint_seen=True))
    u.SetCursorPos(960, 300); time.sleep(1.5)
    print("Z STAT", which, "control center", openpanel("HarborDockQuickSettings")); time.sleep(2.5)
    h = u.FindWindowW("HarborDockQuickSettings", None)
    def find(word):
        got = [x for x in names(h) if x[0].lower().startswith(word.lower()) and x[3] > 2 and x[4] > 2]
        return got[0] if got else None
    c0 = (cpu("dwm.exe"), cpu("dockhunt.exe")); time.sleep(2.0)
    print("Z STAT", which, "at rest cpu ms in 2 s: dwm", round((cpu("dwm.exe") - c0[0]) * 1000), "dock", round((cpu("dockhunt.exe") - c0[1]) * 1000))
    clicks = []
    for k, word in enumerate(["edit", "done", "edit", "done", "edit", "add", "done"]):
        n = find("Add") if word == "add" else (find("Done") or find("Edit buttons"))
        if k in (1,): print("Z STAT", which, "names while editing", [x[0] for x in names(h)])
        if not n: print("Z STAT", which, "no", word, [x[0] for x in names(h)][:40]); continue
        print("Z STAT", which, "click", word, "on", n[0])
        at_ = (n[1] + n[3] / 2, n[2] + n[4] / 2)
        u.SetCursorPos(int(at_[0]), int(at_[1])); time.sleep(.5)
        c0 = (cpu("dwm.exe"), cpu("dockhunt.exe")); th0 = threads("dockhunt.exe"); ui = u.GetWindowThreadProcessId(h, None)
        t0, fr = film(BOX, lambda: (u.mouse_event(2, 0, 0, 0, 0), time.sleep(.05), u.mouse_event(4, 0, 0, 0, 0)), 1.8)
        uniq = [fr[0]]
        for tm, f in fr[1:]:
            if ImageChops.difference(f, uniq[-1][1]).getbbox(): uniq.append((tm, f))
        used = (round((cpu("dwm.exe") - c0[0]) * 1000), round((cpu("dockhunt.exe") - c0[1]) * 1000))
        th = {i: (v - th0.get(i, 0)) * 1000 for i, v in threads("dockhunt.exe").items()}
        others = sorted((v for i, v in th.items() if i != ui), reverse=True)
        print("Z STAT", which, word, "cpu ms in 2 s: dwm", used[0], "dock", used[1], "| dock window thread", round(th.get(ui, 0)), "| other threads", [round(v) for v in others[:6]], "of", sum(v > 5 for v in others), "busy")
        clicks.append((word, t0, [(tm - t0) * 1000 for tm, _ in uniq[1:]], (len(fr) - 1) * 1000 / max((fr[-1][0] - fr[0][0]) * 1000, 1)))
        if k == 0: send(f"{which}-editing", fr[-1][1])
        time.sleep(.8)
    lines = []
    for f in glob.glob(out + r"\t.log"):
        for l in open(f):
            at_, name, ms = l.split(); lines.append((float(at_), name, float(ms)))
    print("Z STAT", which, "timed lines", len(lines))
    for word, t0, shown, rate in clicks:
        now = [x for x in lines if t0 - .01 <= x[0] <= t0 + 1.8]
        total = {}
        for _, name, ms in now:
            c = total.setdefault(name, [0, 0.0, 0.0]); c[0] += 1; c[1] += ms; c[2] = max(c[2], ms)
        frames = sorted(x[0] for x in now if x[1] == "quick.on_frame")
        gaps = [round((b - a) * 1000) for a, b in zip(frames, frames[1:])]
        first = [round((x[0] - t0) * 1000) for x in now if x[1] == "quick.toggle_editing"]
        print("Z STAT", which, word, "| frames", len(frames), "first at", round((frames[0] - t0) * 1000) if frames else None, "longest gaps", sorted(gaps)[-5:], "| pictures at", [round(x) for x in shown[:14]], "| capture/s", round(rate * 1000 if rate < 1 else rate), "| handled at", first)
        for name, (n, sm, mx) in sorted(total.items(), key=lambda x: (not x[0].startswith("mark"), -x[1][1]))[:8]:
            print("Z STAT      %-28s n %3d  total %7.1f ms  longest %6.1f" % (name, n, sm, mx))
    stop(p)
