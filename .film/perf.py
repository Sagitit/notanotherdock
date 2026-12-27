# TEMPORARY: measures the dock on a runner, the old build ("before") against the new ("after").
from common import *
import traceback, sys
exec(open(r".film\lib.py").read())
TEST = "1"
os.environ["DEVS"] = "Keyboard:76:0,MX Master:42:1,AirPods Pro:18:0"
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
L = dict(background_color="liquid", liquid_dark=9.0)
def look_of(n): return dict(L, liquid_widgets=n) if n in ("color", "glass") else dict(background_color="system", widget_style=n)
OFF = dict(weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False, now_playing=False)
def cfg_(**more): return dict(OFF, **dict(dict(glass_theme="dark", theme="dark", top_bar=False, magnification=1.0, auto_hide=False, show_running_apps=False, stocks_scroll=False, widget_forms={}, show_in_recordings=True), **more))
WHICH = ["before", "after"]
psapi = C.WinDLL("psapi"); ub = C.WinDLL("user32")
class PMC(C.Structure):
    _fields_ = [("cb", C.c_uint), ("faults", C.c_uint), ("v", C.c_size_t * 9)]
def stats(p):
    h = C.c_void_p(int(p._handle))
    t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(h, *map(C.byref, t))
    cpu = sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7
    n = W.DWORD(); k.GetProcessHandleCount(h, C.byref(n))
    m = PMC(); m.cb = C.sizeof(m); psapi.GetProcessMemoryInfo(h, C.byref(m), m.cb)
    return dict(cpu=cpu, handles=n.value, ws=m.v[1] // 1048576, private=m.v[8] // 1048576, gdi=ub.GetGuiResources(h, 0), user=ub.GetGuiResources(h, 1))
def lines(): 
    try: return open(r"D:\perf.txt").read().split("\n")[:-1]
    except FileNotFoundError: return []
def summary(tag, ls, secs):
    by = {}
    for l in ls:
        a = l.split()
        if len(a) == 3: by.setdefault(a[1], []).append(int(a[2]))
    for name, v in sorted(by.items(), key=lambda x: -sum(x[1])):
        s = sorted(v)
        print("Z PERF", tag, f"{name:11} n={len(s):5} /s={len(s)/secs:6.1f} median={s[len(s)//2]/1000:7.2f}ms p95={s[int(len(s)*.95)]/1000:7.2f}ms max={s[-1]/1000:7.2f}ms total={sum(s)/1000:8.0f}ms", flush=True)
def fresh():
    for f in (r"D:\perf.txt", r"D:\qs.txt", r"D:\spots.txt", r"D:\parts.txt"):
        if os.path.exists(f): os.remove(f)
def hover():
    for i in range(70): u.SetCursorPos(100 + 25 * i, 1045); time.sleep(.012)
    time.sleep(.5)
    try: return {a[0]: tuple(map(int, a[1:5])) for a in (l.strip().split("|") for l in open(r"D:\parts.txt")) if len(a) == 5}
    except FileNotFoundError: return {}
def fast(a, b, secs, hz=240):
    n = max(2, int(secs * hz)); t0 = time.perf_counter()
    for i in range(1, n + 1):
        u.SetCursorPos(int(a[0] + (b[0] - a[0]) * i / n), int(a[1] + (b[1] - a[1]) * i / n))
        while time.perf_counter() - t0 < i / hz: pass
def stretch_stocks(which, look):
    fresh(); tag = f"{which} stocks-{look}"
    p = start(which, rf"D:\out\{which}{look}", **cfg_(**dict(look_of(look), stocks=True, stocks_symbols="AAPL, MSFT, NVDA, GOOG, AMZN", widget_order=["left:stocks"], widget_widths={"stocks": 220})))
    try:
        time.sleep(6); parts = hover()
        l, t, r, b = parts["Stocks"]; y = b - 40
        u.SetCursorPos(l + 2, y); time.sleep(.6)
        n0 = len(lines()); c0 = stats(p)["cpu"]; t0 = time.time()
        u.mouse_event(2, 0, 0, 0, 0); at_ = (l + 2, y)
        for dx in (-240, 20, -240, 20, -140, -200):
            to = (l + 2 + dx, y); fast(at_, to, .8); at_ = to
        u.mouse_event(4, 0, 0, 0, 0); secs = time.time() - t0
        ls = lines()[n0:]
        summary(tag, ls, secs)
        print("Z PERF", tag, f"cpu={(stats(p)['cpu']-c0)/secs*100:.0f}% of a core over {secs:.1f}s", flush=True)
        ends = sorted(int(x.split()[0]) for x in ls if x.split()[1] == "widgetdraw")
        g = sorted((b_ - a_) / 1000 for a_, b_ in zip(ends, ends[1:]))
        if g: print("Z PERF", tag, f"gap between widget pictures median={g[len(g)//2]:.1f}ms p95={g[int(len(g)*.95)]:.1f}ms max={g[-1]:.1f}ms", flush=True)
        time.sleep(1); send(f"{which}-stocks-{look}", ImageGrab.grab((0, 900, 1920, 1080)))
    except Exception: traceback.print_exc()
    stop(p)
def edit(which, look):
    fresh(); tag = f"{which} edit-{look}"
    p = start(which, rf"D:\out\{which}e{look}", **cfg_(**dict(look_of(look), weather=True)))
    try:
        time.sleep(4); hover()
        for z, at_ in sorted(read(r"D:\spots.txt").items()):
            move(at_); time.sleep(.8); click(); time.sleep(2.5)
            if os.path.exists(r"D:\qs.txt"): break
        secs = 0; n0 = len(lines()); c0 = stats(p)["cpu"]; t0 = time.time()
        for _ in range(4):
            move(spot("edit")); time.sleep(.15); click(); time.sleep(.9)
            move(spot("edit")); time.sleep(.15); click(); time.sleep(.9)
        secs = time.time() - t0; ls = lines()[n0:]
        summary(tag, ls, secs)
        print("Z PERF", tag, f"cpu={(stats(p)['cpu']-c0)/secs*100:.0f}% of a core over {secs:.1f}s", flush=True)
        move(spot("edit")); time.sleep(.2); click(); time.sleep(1.5); send(f"{which}-edit-{look}", ImageGrab.grab((1200, 100, 1920, 1080)))
    except Exception: traceback.print_exc()
    stop(p)
def rest(which, name, secs=60, **more):
    fresh(); tag = f"{which} rest-{name}"
    t0 = time.time()
    p = start(which, rf"D:\out\{which}r{name}", **cfg_(**more))
    try:
        time.sleep(20); n0 = len(lines()); a = stats(p); t0 = time.time()
        time.sleep(secs); b = stats(p); el = time.time() - t0
        print("Z PERF", tag, f"cpu={(b['cpu']-a['cpu'])/el*100:.2f}% of a core, handles={b['handles']} gdi={b['gdi']} user={b['user']} working={b['ws']}MB private={b['private']}MB", flush=True)
        summary(tag, lines()[n0:], el)
    except Exception: traceback.print_exc()
    stop(p)
def startup(which):
    open(cfgd + r"\run-without-installing.txt", "w").write("D:\\run\\before\\dockhunt.exe\nD:\\run\\after\\dockhunt.exe"); open(cfgd + r"\setup-done", "w").write("1")
    for i in range(3):
        fresh()
        json.dump(dict(base, **cfg_(**dict(look_of("color"), weather=True, stocks=True, resources=True, top_bar=True))), open(cfgd + r"\config.json", "w"))
        u.SetCursorPos(960, 300); t0 = time.time(); out = rf"D:\out\{which}s"
        p = subprocess.Popen([rf"D:\run\{which}\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out))
        h = None
        while time.time() - t0 < 30:
            h = u.FindWindowW("HarborDockWindow", None)
            if h and u.IsWindowVisible(H(h)): break
            time.sleep(.005)
        shown = time.time() - t0
        time.sleep(8); s = stats(p)
        print("Z PERF", which, "start", f"window after {shown*1000:.0f}ms, cpu used in first {shown+8:.0f}s {s['cpu']:.2f}s, private={s['private']}MB handles={s['handles']} found={bool(h)}", flush=True)
        stop(p)
def churn(which, rounds=40):
    fresh(); tag = f"{which} churn"
    p = start(which, rf"D:\out\{which}c", **cfg_(**dict(look_of("color"), weather=True, stocks=True, resources=True, battery_hub=True, top_bar=True)))
    try:
        time.sleep(5); hover()
        def panel():
            for z, at_ in sorted(read(r"D:\spots.txt").items()):
                if os.path.exists(r"D:\qs.txt"): os.remove(r"D:\qs.txt")
                move(at_); time.sleep(.8); click(); time.sleep(2.2)
                opened = os.path.exists(r"D:\qs.txt")
                u.keybd_event(0x1B, 0, 0, 0); u.keybd_event(0x1B, 0, 2, 0); u.SetCursorPos(400, 300); time.sleep(.6)
                if opened: return True
            return False
        def settings():
            subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=rf"D:\out\{which}c", TMP=rf"D:\out\{which}c")); time.sleep(1.5)
            u.keybd_event(0x12, 0, 0, 0); u.keybd_event(0x73, 0, 0, 0); u.keybd_event(0x73, 0, 2, 0); u.keybd_event(0x12, 0, 2, 0); time.sleep(.8)
        ok = panel(); settings(); time.sleep(3)
        first = stats(p); print("Z PERF", tag, "panel opens:", ok, "after 1:", first, flush=True)
        for i in range(1, rounds + 1):
            panel()
            if i % 2 == 0: settings()
            if i % 10 == 0: time.sleep(3); print("Z PERF", tag, f"after {i}:", stats(p), flush=True)
        time.sleep(30); print("Z PERF", tag, "after resting 30s:", stats(p), flush=True)
    except Exception: traceback.print_exc()
    stop(p)
def bar_film(which):
    fresh()
    if os.path.exists(r"D:\bar.txt"): os.remove(r"D:\bar.txt")
    p = start(which, rf"D:\out\{which}bar", **cfg_(**dict(look_of("color"), stocks=True, stocks_symbols="AAPL, MSFT, NVDA", top_bar=True, bar_widgets={"stocks": "large"})))
    try:
        time.sleep(7)
        l, t, r, b = [tuple(map(int, a[1:5])) for a in (x.split("|") for x in open(r"D:\bar.txt").read().split("\n")) if a[0] == "Stocks"][0]
        y = (t + b) // 2; box = (max(0, l - 320), 0, min(1920, r + 120), 60)
        u.SetCursorPos(l + 2, y); time.sleep(.6)
        shots = []
        def grab(secs):
            t0 = time.time()
            while time.time() - t0 < secs: shots.append(ImageGrab.grab(box)); time.sleep(.02)
        u.mouse_event(2, 0, 0, 0, 0); x = l + 2
        for step in (60, 120, 190, 260, 190, 120, 60, 0):
            to = l + 2 + step
            for k_ in range(1, 9):
                u.SetCursorPos(x + (to - x) * k_ // 8, y); shots.append(ImageGrab.grab(box)); time.sleep(.015)
            x = to; grab(.25)
        u.mouse_event(4, 0, 0, 0, 0); grab(.6)
        keep = shots[::2][:80]
        w_, h_ = keep[0].size
        sheet = Image.new("RGB", (w_ * 2, h_ * ((len(keep) + 1) // 2)), "white")
        for i, f in enumerate(keep):
            sheet.paste(f, ((i % 2) * w_, (i // 2) * h_)); ImageDraw.Draw(sheet).text(((i % 2) * w_ + 2, (i // 2) * h_ + h_ - 12), str(i), fill="red")
        send(f"{which}-barfilm", sheet)
    except Exception: traceback.print_exc()
    stop(p)
def settings_still(which, look):
    fresh(); tag = f"{which} settings-{look}"
    p = start(which, rf"D:\out\{which}set", **cfg_(**look_of(look)))
    try:
        subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=rf"D:\out\{which}set", TMP=rf"D:\out\{which}set")); time.sleep(4)
        h = u.FindWindowW("HarborDockSettings", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r))
        move((r.left + 100, r.top + 194)); time.sleep(.3); click(); time.sleep(8)
        move(((r.left + r.right) // 2 + 100, (r.top + r.bottom) // 2)); time.sleep(.5)
        for i in range(40): u.mouse_event(0x800, 0, 0, C.c_int(-120 if (i // 15) % 2 == 0 else 120), 0); time.sleep(.03)
        time.sleep(2); n0 = len(lines()); time.sleep(3)
        by = {}
        for l_ in lines()[n0:]:
            a = l_.split()
            if a[1].startswith("stick"): by[(a[1], a[2])] = by.get((a[1], a[2]), 0) + 1
        print("Z PERF", tag, "settings steps in 3s of stillness:", by, flush=True)
        send(f"{which}-settings", ImageGrab.grab((r.left, r.top, r.right, r.bottom)))
    except Exception: traceback.print_exc()
    stop(p)
def cover():
    return subprocess.Popen([sys.executable, "-c", "import tkinter as t; r=t.Tk(); r.attributes('-fullscreen', True); r.configure(bg='navy'); r.mainloop()"])
def covered(which, look, **more):
    fresh(); tag = f"{which} lively-{look}"
    p = start(which, rf"D:\out\{which}l{look}", **cfg_(**dict(look_of(look), battery_hub=True, weather=True, stocks=True, resources=True, clock_seconds=True, **more)))
    try:
        time.sleep(12); hover(); u.SetCursorPos(960, 300); time.sleep(2)
        for state in ("seen", "covered"):
            q = cover() if state == "covered" else None
            if q: time.sleep(4); u.SetCursorPos(960, 300); click(); time.sleep(3)
            n0 = len(lines()); a = stats(p); t0 = time.time(); time.sleep(20); b = stats(p); el = time.time() - t0
            print("Z PERF", tag, state, f"cpu={(b['cpu']-a['cpu'])/el*100:.2f}% of a core", flush=True)
            summary(tag + " " + state, lines()[n0:], el)
            if state == "covered": send(f"{which}-covered-{look}", ImageGrab.grab((0, 800, 1920, 1080)))
            if q: q.kill(); time.sleep(2)
    except Exception: traceback.print_exc()
    stop(p)
os.environ["DEVS"] = "Keyboard:76:0,MX Master:42:1,AirPods Pro:18:0"
for w in WHICH:
    covered(w, "color"); covered(w, "color", top_bar=True)
for w in WHICH: bar_film(w)
for w in WHICH: settings_still(w, "board")
for w in WHICH: startup(w)
for w in WHICH:
    for look in ("color", "board"): stretch_stocks(w, look)
for w in WHICH: edit(w, "color")
for w in WHICH:
    rest(w, "plain", **look_of("color"))
    rest(w, "widgets", **dict(look_of("color"), weather=True, stocks=True, resources=True, battery_hub=True, claude_usage=True, codex_usage=True, now_playing=True, top_bar=True, clock_seconds=True))
for w in WHICH: churn(w)
logs(r"D:\out\afterc")
