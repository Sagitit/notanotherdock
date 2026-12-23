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
    import ctypes.wintypes as W
    def times(pid):
        h = k.OpenProcess(0x1000, 0, pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
    dp = int(subprocess.check_output(["powershell", "-c", "(Get-Process dwm | select -First 1).Id"])); res = {}
    def measure(p, secs, move=False):
        a, b, t0, n = times(dp), times(p.pid), time.perf_counter(), 0
        while (t := time.perf_counter() - t0) < secs:
            if move: u.SetCursorPos(int(960 + 300 * math.sin(t * 2)), 1030)
            dwm.DwmFlush(); n += 1
        return (times(dp) - a) / secs / 10, (times(p.pid) - b) / secs / 10, n / secs
    mine = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=3.0, liquid_rim=20.0, liquid_dark=15.0, liquid_vivid=1.45, top_bar=True, resources=False, show_in_recordings=False)
looks = [("before", "before", mine), ("after", "after", mine), ("system glass", "after", dict(mine, background_color="system"))]
def mem(pid): return int(subprocess.check_output(["powershell", "-c", f"(Get-Process -Id {pid}).PrivateMemorySize64"])) / 1e6
for turn in range(3):
    for name, which, look in (looks if turn % 2 == 0 else looks[::-1]):
        p = start(which, r"D:\out\cost", **look); print("SAME bar", bar()); idle = measure(p, 6); m0 = mem(p.pid); hov = measure(p, 6, True); u.SetCursorPos(960, 300); time.sleep(1.5)
        got = [("idle", idle), ("pointer moving", hov)]
        for what, y in (("moving behind the dock", 580), ("moving elsewhere", 60)):
            w = subprocess.Popen([sys.executable, "w.py", str(y)], creationflags=0x08000000); time.sleep(3); got.append((what, measure(p, 8))); w.kill(); time.sleep(1)
        for what, v in got: res.setdefault((what, name), []).append(v)
        print("SAME memory", name, m0, mem(p.pid)); stop(p)
logs(r"D:\out\cost")
for key, v in sorted(res.items()):
    m = [sorted(x)[len(x) // 2] for x in zip(*v)]
    print(f"COST {key}: Windows' drawing {m[0]:.1f}% of a core, dock {m[1]:.1f}%, {m[2]:.0f} frames/s; all {[tuple(round(y, 1) for y in x) for x in v]}", flush=True)
