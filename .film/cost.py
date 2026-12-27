# TEMPORARY: what the glass costs to draw, before and after.
from common import *
open("w.py", "w").write('''import sys, tkinter as tk, ctypes as C
C.windll.user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
r = tk.Tk(); r.overrideredirect(True); r.geometry("1920x500+0+" + sys.argv[1]); c = tk.Canvas(r, bg="#245", highlightthickness=0); c.pack(fill="both", expand=True)
for i in range(90): c.create_rectangle(i * 44 - 1000, (i * 37) % 460, i * 44 - 970, (i * 37) % 460 + 40, fill=f"#{(i*53)%200+55:02x}{(i*91)%200+55:02x}{(i*29)%200+55:02x}")
n = 0
def go():
    global n
    n += 1; c.move("all", 3 if n // 200 % 2 == 0 else -3, 0); r.after(8, go)
go(); r.mainloop()''')
def times(pid):
    h = k.OpenProcess(0x1000, 0, pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
dp = int(subprocess.check_output(["powershell", "-c", "(Get-Process dwm | select -First 1).Id"])); res = {}
def measure(p, secs, move=False):
    a, b, t0, n = times(dp), times(p.pid), time.perf_counter(), 0
    while (t := time.perf_counter() - t0) < secs:
        if move: u.SetCursorPos(int(960 + 300 * math.sin(t * 2)), 1030)
        dwm.DwmFlush(); n += 1
    return (times(dp) - a) / secs / 10, (times(p.pid) - b) / secs / 10, n / secs
mine = dict(background_color="liquid", theme="dark", glass_theme="dark", top_bar=True, resources=False, clock_seconds=False, show_in_recordings=False, liquid_widgets="color")
def count(out):
    text = "".join(open(f, errors="replace").read() for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True))
    return (text.count("lens drew"), text.count("glass msg"), text.count("changed 1") + text.count("changed 2"), len(text))
cases = [("before", "before", {}), ("after", "after", {}), ("after, lens not drawn", "after", {"HARBOR_LENS_NODRAW": "1"}), ("after, counted", "after", {"HARBOR_LENS_TRACE": "1"})]
for turn in range(3):
    for name, which, env in (cases if turn % 2 == 0 else cases[::-1]):
        os.environ.update(env); out = rf"D:\out\cost{which}{turn}{len(env)}{''.join(env)}"
        p = start(which, out, **mine); got = [("idle", measure(p, 6))]; time.sleep(1)
        for what, y in (("moving behind the dock", 580), ("moving elsewhere", 60)):
            w = subprocess.Popen([sys.executable, "w.py", str(y)], creationflags=0x08000000); time.sleep(8)
            n0 = count(out); got.append((what, measure(p, 8))); n1 = count(out)
            if "HARBOR_LENS_TRACE" in env: print("Z STAT counts in 8 s,", what, ": lens draws", n1[0] - n0[0], "frames handled", n1[1] - n0[1], "with a change", n1[2] - n0[2], "log", n0[3], n1[3], flush=True)
            w.kill(); time.sleep(1)
        for what, v in got: res.setdefault((what, name), []).append(v)
        stop(p)
        for k_ in env: del os.environ[k_]
logs(r"D:\out\costafter00")
for key, v in sorted(res.items()):
    m = [sorted(x)[len(x) // 2] for x in zip(*v)]
    print(f"COST {key}: Windows' drawing {m[0]:.1f}% of a core, dock {m[1]:.1f}%, {m[2]:.0f} frames/s; all {[tuple(round(y, 1) for y in x) for x in v]}", flush=True)
