# TEMPORARY: a control's corner pulled slowly and quickly, on 5816fd8 and on this branch.
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
import threading
def where():
    d = {}
    for l in open(r"D:\qs.txt"):
        a = l.strip().split("|")
        if len(a) == 3: d[a[0]] = (int(a[1]), int(a[2]))
    return d
def path(points, step):
    for (a, b, secs) in points:
        n = max(1, int(secs / step))
        for i in range(1, n + 1):
            u.SetCursorPos(a[0] + (b[0] - a[0]) * i // n, a[1] + (b[1] - a[1]) * i // n); u.mouse_event(1, 0, 0, 0, 0); time.sleep(step)
def film(tag, do, box):
    got, stop_at = [], [False]
    def run():
        t0 = time.time()
        while not stop_at[0]:
            got.append((int((time.time() - t0) * 1000), ImageGrab.grab(box).convert("RGB"))); time.sleep(.008)
    t = threading.Thread(target=run); t.start(); time.sleep(.2); do(); time.sleep(.6); stop_at[0] = True; t.join()
    keep, last = [], None
    for ms, f in got:
        if last is None or ms - last >= 33: keep.append((ms, f)); last = ms
    print("FRAMES", tag, len(got), len(keep), flush=True)
    for ms, f in keep: send(f"{tag}~{ms:05d}", f.resize((f.width * 3 // 5, f.height * 3 // 5), Image.LANCZOS))
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
def pulls(grip, legs):
    g = where()[grip]
    u.SetCursorPos(*g); time.sleep(.3); down(); at = g
    for dx, dy, secs, hold in legs:
        to = (g[0] + dx, g[1] + dy); path([(at, to, secs)], .012); at = to; time.sleep(hold)
    up(); time.sleep(.8)
for which in ("after",):
    for f in (r"D:\qs.txt", r"D:\bar.txt", r"D:\t.txt"):
        if os.path.exists(f): os.remove(f)
    try:
        p = start(which, top_bar=False, **LOOKS["liquid"])
        click(spot(r"D:\bar.txt", "controls")); time.sleep(3)
        e = spot(r"D:\qs.txt", "edit")
        BOX = (e[0] - 250, 200, e[0] + 250, 1080)
        def toggles():
            for i in range(4):
                click(where()["edit"]); time.sleep(1.2)
        film(which + "-edit", toggles, BOX)
        click(where()["edit"]); time.sleep(2)
        print("GRIPS", [k for k in where() if k.startswith("g:")], flush=True)
        film("after-wide", lambda: pulls("g:playing", [(70, 0, 1.0, .5)]), BOX)
        film("after-back", lambda: pulls("g:playing", [(-200, 0, 1.0, .4)]), BOX)
        time.sleep(1)
        film(which + "-slow", lambda: pulls("g:t:Mute", [(0, 110, 1.4, .5), (110, 110, 1.2, .5), (-120, -90, 1.6, .5), (10, 10, 1.0, .3)]), BOX)
        film(which + "-quick", lambda: pulls("g:t:Mute", [(100, 100, .2, .6)]), BOX)
        film(which + "-small", lambda: pulls("g:t:Mute", [(-130, -100, .2, .6)]), BOX)
        film("after-playing", lambda: pulls("g:playing", [(0, -90, 1.0, .4), (70, 0, 1.0, .4), (0, 0, .8, .3)]), BOX)
        for l in open(r"D:\t.txt"): print("TIME", which, l.strip(), flush=True)
        stop(p)
    except Exception: traceback.print_exc()
