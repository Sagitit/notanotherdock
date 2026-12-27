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
    for ms, f in keep: send(f"{tag}~{ms:05d}", f.resize((f.width * 2 // 3, f.height * 2 // 3), Image.LANCZOS))
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
# Each kind of control: (dx, dy, seconds) of the corner from where it was taken, one after the other, held.
RUNS = {
    "wifi": ("g:t:Wifi", [(90, 90, 1.4), (-90, -30, 1.4), (10, 0, 1.0)]),
    "playing": ("g:playing", [(0, -90, 1.2), (0, 0, 1.2), (70, 0, 1.2), (0, 0, 1.2)]),
    "round": ("g:t:DarkMode", [(90, 0, 1.0), (90, 90, 1.0), (0, 0, 1.2)]),
}
for name, (grip, legs) in RUNS.items():
    for f in (r"D:\qs.txt", r"D:\bar.txt"):
        if os.path.exists(f): os.remove(f)
    try:
        p = start("after", **LOOKS["liquid"])
        click(spot(r"D:\bar.txt", "controls")); time.sleep(2.5)
        click(spot(r"D:\qs.txt", "edit")); time.sleep(2)
        d = where(); print("GRIPS", [k for k in d if k.startswith("g:")], flush=True)
        g = d.get(grip)
        if not g: print("MISSING", grip); stop(p); continue
        xs = [v[0] for v in d.values()]
        box = (min(xs) - 70, 0, max(xs) + 90, 640)
        def act():
            u.SetCursorPos(*g); time.sleep(.3); down(); at = g
            for dx, dy, secs in legs:
                to = (g[0] + dx, g[1] + dy); path([(at, to, secs)], .012); at = to; time.sleep(.25)
            up(); time.sleep(.5)
        film(name, act, box)
        stop(p)
    except Exception: traceback.print_exc()
