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
WHICH = ["after"]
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

ntdll = C.WinDLL("ntdll"); k.OpenThread.restype = H
class TE(C.Structure):
    _fields_ = [("size", W.DWORD), ("usage", W.DWORD), ("tid", W.DWORD), ("pid", W.DWORD), ("pri", C.c_long), ("delta", C.c_long), ("flags", W.DWORD)]
def threads(p):
    out = {}; snap = H(k.CreateToolhelp32Snapshot(4, 0)); e = TE(); e.size = C.sizeof(e)
    ok = k.Thread32First(snap, C.byref(e))
    while ok:
        if e.pid == p.pid:
            h = H(k.OpenThread(0x0040 | 0x0800, False, e.tid))
            if h:
                t = [W.FILETIME() for _ in range(4)]; k.GetThreadTimes(h, *map(C.byref, t))
                at = H(); ntdll.NtQueryInformationThread(h, 9, C.byref(at), C.sizeof(at), None)
                name = C.create_unicode_buffer(400); psapi.GetMappedFileNameW(H(int(p._handle)), at, name, 400)
                out[e.tid] = (name.value.split("\\")[-1] or "?", sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7)
                k.CloseHandle(h)
        ok = k.Thread32Next(snap, C.byref(e))
    k.CloseHandle(snap); return out
k.CreateToolhelp32Snapshot.restype = H
def fizz(look, **more):
    fresh(); tag = f"fizz-{look}{'-still' if more else ''}"
    p = start("after", rf"D:\out\{tag}", **cfg_(**dict(look_of(look), battery_hub=True, **more)))
    try:
        time.sleep(10); u.SetCursorPos(960, 300); time.sleep(2)
        a = threads(p); n0 = len(lines()); t0 = time.time(); time.sleep(30); b = threads(p); el = time.time() - t0
        by = {}
        for tid, (m, c) in b.items(): by[m] = by.get(m, 0) + c - a.get(tid, (m, 0))[1]
        print("Z PERF", tag, "cpu by where the thread started, % of a core:", {m: round(v / el * 100, 2) for m, v in sorted(by.items(), key=lambda x: -x[1]) if v > 0.01}, "threads", len(b), flush=True)
        summary(tag, lines()[n0:], el); send(tag, ImageGrab.grab((0, 960, 1920, 1080)))
    except Exception: traceback.print_exc()
    stop(p)
def still_settings(look, page_y):
    fresh(); tag = f"settings-{look}-{page_y}"
    p = start("after", rf"D:\out\{tag}", **cfg_(**look_of(look)))
    try:
        env = dict(os.environ, TEMP=rf"D:\out\{tag}", TMP=rf"D:\out\{tag}")
        subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=env); time.sleep(5)
        h = u.FindWindowW("HarborDockSettings", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r))
        move((r.left + 100, r.top + page_y)); time.sleep(.3); click(); time.sleep(8)
        def count(label):
            n0 = len(lines()); c0 = stats(p)["cpu"]; time.sleep(5); by = {}
            for l_ in lines()[n0:]:
                a = l_.split()
                by[a[1]] = by.get(a[1], 0) + 1
            print("Z PERF", tag, label, f"cpu={(stats(p)['cpu']-c0)/5*100:.1f}% in 5s:", by, flush=True)
        count("opened, untouched")
        move(((r.left + r.right) // 2 + 100, (r.top + r.bottom) // 2)); time.sleep(.5)
        for i in range(40): u.mouse_event(0x800, 0, 0, C.c_int(-120 if (i // 15) % 2 == 0 else 120), 0); time.sleep(.03)
        time.sleep(2); count("2s after scrolling"); time.sleep(30); count("37s after scrolling")
        send(tag, ImageGrab.grab((r.left, r.top, r.right, r.bottom)))
    except Exception: traceback.print_exc()
    stop(p)
fizz("color"); fizz("board"); fizz("color", battery_motion=False)
for y in (194, 238): still_settings("board", y)
