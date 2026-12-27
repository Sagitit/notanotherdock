# TEMPORARY: the dock left alone for hours while its widgets' readings keep changing.
from common import *
psapi = C.WinDLL("psapi")
class PMC(C.Structure):
    _fields_ = [("cb", C.c_uint), ("faults", C.c_uint), ("v", C.c_size_t * 9)]
def stats(p):
    h = C.c_void_p(int(p._handle))
    t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(h, *map(C.byref, t))
    cpu = sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7
    n = W.DWORD(); k.GetProcessHandleCount(h, C.byref(n))
    m = PMC(); m.cb = C.sizeof(m); psapi.GetProcessMemoryInfo(h, C.byref(m), m.cb)
    return cpu, f"handles={n.value} gdi={u.GetGuiResources(h, 0)} user={u.GetGuiResources(h, 1)} working={m.v[1] // 1048576}MB private={m.v[8] // 1048576}MB"
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
p = start("after", r"D:\out\long", background_color="liquid", liquid_dark=9.0, liquid_widgets="color", weather=True, stocks=True, resources=True, battery_hub=True, clock_seconds=True, top_bar=True, stocks_symbols="AAPL, MSFT, NVDA, GOOG, AMZN", show_in_recordings=True, auto_hide=False, show_running_apps=False)
time.sleep(30); last, _ = stats(p); t = time.time()
pic("start", (0, 0, 1920, 60)); pic("startdock", (0, 900, 1920, 1080))
for i in range(1, 16):
    time.sleep(600); cpu, s = stats(p); el = time.time() - t
    print("Z LONG", f"minute {i*10}: cpu={(cpu-last)/el*100:.2f}% of a core {s} alive={p.poll() is None}", flush=True)
    last, t = cpu, time.time()
    if i in (7, 15): pic(f"end{i}", (0, 900, 1920, 1080))
logs(r"D:\out\long")
stop(p)
