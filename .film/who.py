# TEMPORARY: which code the dock's processor time goes to while Edit Controls changes.
exec(open(r".film\glass.py").read().split("# (The last:")[0])
exec("def names(h):" + open(r".film\cc.py").read().split("def names(h):")[1].split("BOX = ")[0])
import psutil, threading, collections
C_ = C
k = C_.WinDLL("kernel32", use_last_error=True); nt = C_.WinDLL("ntdll"); ps = C_.WinDLL("psapi")
H = C_.c_void_p
k.OpenProcess.restype = H; k.OpenThread.restype = H
k.SuspendThread.argtypes = [H]; k.ResumeThread.argtypes = [H]; k.CloseHandle.argtypes = [H]; k.GetThreadContext.argtypes = [H, C_.c_void_p]
nt.NtQueryInformationThread.argtypes = [H, C_.c_int, C_.c_void_p, C_.c_ulong, C_.c_void_p]
ps.EnumProcessModulesEx.argtypes = [H, C_.c_void_p, C_.c_ulong, C_.c_void_p, C_.c_ulong]
ps.GetModuleBaseNameW.argtypes = [H, H, C_.c_wchar_p, C_.c_ulong]
ps.GetModuleInformation.argtypes = [H, H, C_.c_void_p, C_.c_ulong]
class MI(C_.Structure): _fields_ = [("base", C_.c_void_p), ("size", C_.c_ulong), ("entry", C_.c_void_p)]
def modules(pid):
    h = k.OpenProcess(0x0410, False, pid)
    arr = (H * 1024)(); need = C_.c_ulong()
    ps.EnumProcessModulesEx(h, arr, C_.sizeof(arr), C_.byref(need), 3)
    got = []
    for i in range(need.value // C_.sizeof(H)):
        name = C_.create_unicode_buffer(260); ps.GetModuleBaseNameW(h, arr[i], name, 260)
        mi = MI(); ps.GetModuleInformation(h, arr[i], C_.byref(mi), C_.sizeof(mi))
        got.append((mi.base or 0, (mi.base or 0) + mi.size, name.value.lower()))
    k.CloseHandle(h)
    return got
def where(mods, a):
    for lo, hi, n in mods:
        if lo <= a < hi: return n
    return "(code made at run time)"
raw = C_.create_string_buffer(1232 + 16)
ctx = (C_.addressof(raw) + 15) & ~15
def rip(h):
    C_.c_ulong.from_address(ctx + 0x30).value = 0x100001
    if k.SuspendThread(h) == 0xFFFFFFFF: return None
    ok = k.GetThreadContext(h, ctx)
    k.ResumeThread(h)
    return C_.c_uint64.from_address(ctx + 0xF8).value if ok else None
def times(pid): return {t.id: t.user_time + t.system_time for t in psutil.Process(pid).threads()}
def watch(pid, secs, act=None):
    # Every few ms: where each thread that used processor time since the last look is.
    mods = modules(pid); handles = {}; seen = collections.Counter(); spent = collections.Counter()
    before = times(pid); last = dict(before)
    if act: act()
    end = time.time() + secs
    while time.time() < end:
        now = times(pid)
        for i, v in now.items():
            if i not in handles: handles[i] = k.OpenThread(0x005A, False, i)
            if v > last.get(i, v):
                a = rip(handles[i])
                if a is not None: n = where(mods, a); seen[(i, n)] += 1
        last = now
        time.sleep(.004)
    for i, v in times(pid).items(): spent[i] = round((v - before.get(i, 0)) * 1000)
    starts = {}
    for i in spent:
        h = handles.get(i) or k.OpenThread(0x005A, False, i)
        a = C_.c_void_p()
        nt.NtQueryInformationThread(h, 9, C_.byref(a), C_.sizeof(a), None)
        starts[i] = where(mods, a.value or 0); k.CloseHandle(h)
    return spent, starts, seen, mods

u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 3)
u.SystemParametersInfoW(20, 0, r"D:\stripes.bmp", 3); time.sleep(1.5)
out = r"D:\out\full-who"
p = start("full", out, **opts(move_hint_seen=True))
u.SetCursorPos(960, 300); time.sleep(1.5)
print("Z STAT control center", openpanel("HarborDockQuickSettings")); time.sleep(2.5)
h = u.FindWindowW("HarborDockQuickSettings", None)
pid = next(q.pid for q in psutil.process_iter(["name"]) if (q.info["name"] or "").lower() == "dockhunt.exe")
ui = u.GetWindowThreadProcessId(h, None)
def find(word):
    got = [x for x in names(h) if x[0].lower().startswith(word.lower()) and x[3] > 2 and x[4] > 2]
    return got[0] if got else None
total_spent = collections.Counter(); total_where = collections.Counter(); by_start = collections.Counter()
for k_, word in enumerate(["rest", "edit", "done", "edit", "done", "edit", "done"]):
    act = None
    if word != "rest":
        n = find("Done") or find("Edit buttons")
        if not n: print("Z STAT no button for", word); continue
        u.SetCursorPos(int(n[1] + n[3] / 2), int(n[2] + n[4] / 2)); time.sleep(.6)
        act = lambda: (u.mouse_event(2, 0, 0, 0, 0), time.sleep(.05), u.mouse_event(4, 0, 0, 0, 0))
    spent, starts, seen, mods = watch(pid, 1.6, act)
    print("Z STAT", word, "cpu ms: dock window thread", spent.get(ui, 0), "| all other threads", sum(v for i, v in spent.items() if i != ui))
    print("Z STAT", word, "busy threads (ms, started by):", [(v, starts[i], "window thread" if i == ui else "") for i, v in spent.most_common(12) if v > 0])
    mod = collections.Counter()
    for (i, m), c in seen.items():
        if i != ui: mod[m] += c
    print("Z STAT", word, "other threads caught working in:", mod.most_common(8))
    if word != "rest": total_where.update(mod)
    time.sleep(.6)
print("Z STAT all clicks, other threads caught working in:", total_where.most_common(12))
print("Z STAT graphics modules loaded:", [n for _, _, n in mods if any(w in n for w in ("warp", "d3d", "d2d", "dxgi", "nvwgf", "amd", "ig"))])
stop(p)
