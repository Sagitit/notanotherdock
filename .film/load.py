# TEMPORARY: how smoothly windows come back. load.py name=exe ...
import ctypes as C, ctypes.wintypes as W, glob, json, os, subprocess, sys, threading, time
u = C.WinDLL("user32"); k32 = C.WinDLL("kernel32"); dwm = C.WinDLL("dwmapi"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4)); u.FindWindowW.restype = H; k32.OpenProcess.restype = H
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; print("resolution", u.ChangeDisplaySettingsW(C.byref(dm), 1)); time.sleep(2)
pids = [int(l.split('","')[1]) for l in subprocess.check_output(["tasklist", "/fi", "imagename eq dwm.exe", "/fo", "csv", "/nh"], text=True).splitlines() if "dwm" in l]
procs = [k32.OpenProcess(0x1000, False, p) for p in pids]; print("dwm", pids, procs)
def cpu(hs):
    t = 0
    for h in hs:
        a = [W.FILETIME() for _ in range(4)]
        if k32.GetProcessTimes(H(h), *map(C.byref, a)): t += sum((x.dwHighDateTime << 32) + x.dwLowDateTime for x in a[2:]) / 1e4
    return t
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
open("w.py", "w").write('''import sys, tkinter as tk
i = int(sys.argv[1]); r = tk.Tk(); r.title(f"Load{i}"); r.geometry(f"900x640+{60 + i * 150}+{30 + i * 45}")
t = tk.Text(r, font=("Segoe UI", 11), bg=["#fff", "#eef", "#efe", "#fee", "#ffe", "#eff"][i]); t.pack(fill="both", expand=True)
t.insert("1.0", "\\n".join(f"Line {n}: every row of this page flows into its icon" for n in range(60))); r.mainloop()''')
wins = []
for i in range(6):
    subprocess.Popen([sys.executable, "w.py", str(i)], creationflags=0x08000000); h = None
    while not h: time.sleep(.2); h = u.FindWindowW(None, f"Load{i}")
    wins.append(h)
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True); base = json.load(open(r".film\config.json"))
def key(k, up): u.keybd_event(k, 0, 2 if up else 0, 0)
def win_d(): key(0x5B, 0); time.sleep(.05); key(0x44, 0); key(0x44, 1); key(0x5B, 1)
def lamp(out): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
def watch(p):
    a, d = cpu(procs), cpu([p]); fr = []; t0 = time.perf_counter(); win_d()
    while time.perf_counter() - t0 < 1.3: dwm.DwmFlush(); fr.append(time.perf_counter() - t0)
    gaps = [(y - x) * 1000 for x, y in zip(fr, fr[1:]) if .15 < x < .8]
    return len(gaps) / .65, max(gaps), cpu(procs) - a, cpu([p]) - d
med = lambda v: sorted(v)[len(v) // 2]
exes = [a.split("=") for a in sys.argv[1:]]; exes = [(e[0], e[1], e[2] if len(e) > 2 else "") for e in exes]
for rnd in range(2):
    for name, exe, most in exes:
        for style in (("genie", "scale") if name == "main" else ("genie",)):
            json.dump(dict(base, lamp_style=style, hide_taskbar=False), open(cfgd + r"\config.json", "w"))
            open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
            out = rf"D:\out\{name}{style}{rnd}"; os.makedirs(out)
            p = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LAMP_LOG="1", FILM_MOST=most)); time.sleep(7); ph = k32.OpenProcess(0x1000, False, p.pid)
            for n in (1, 3, 6):
                for i, h in enumerate(wins): u.ShowWindow(H(h), 4 if i < n else 0)
                u.SetForegroundWindow(H(wins[n - 1])); u.SetCursorPos(1915, 5); time.sleep(3); res = {"away": [], "back": []}
                for _ in range(6):
                    for way in res:
                        res[way].append(watch(ph)); time.sleep(1.2)
                        want = way == "away"; got = [bool(u.IsIconic(H(h))) for h in wins[:n]]
                        if got != [want] * n: print("   unexpected", name, n, way, got)
                for way, v in res.items():
                    print(f"LOAD round {rnd} {name:7} {style} {n} windows {way}: {med([x[0] for x in v]):5.1f} fps, longest gap {med([x[1] for x in v]):5.0f} ms, dwm {med([x[2] for x in v]):6.0f} ms, dock {med([x[3] for x in v]):5.0f} ms", flush=True)
            print("alive", p.poll() is None, "set up ms", " ".join(l.split(" in ")[1] for l in lamp(out).splitlines() if "strips set up" in l)[-400:]); p.kill(); time.sleep(2)
