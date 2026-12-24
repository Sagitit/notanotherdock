# TEMPORARY: the tester's helpers. Everything is done with the mouse and keyboard, like a person would.
import re, traceback
from kit import *
os.environ["HARBOR_POWER_TEST"] = "1"
sys.stdout.reconfigure(encoding="utf8", errors="replace")
k.GetProcessHandleCount.argtypes = [H, C.POINTER(W.DWORD)]
psapi = C.WinDLL("psapi")
class PMC(C.Structure): _fields_ = [("cb", W.DWORD), ("pf", W.DWORD)] + [(n, C.c_size_t) for n in ("peakws", "ws", "a", "b", "c", "d", "pagefile", "peakpf", "private")]
def say(*a): print("Z STAT", *a, flush=True)
bad = []
def check(name, ok, info=""):
    print("Z CHECK", "ok  " if ok else "FAIL", name, "|", info, flush=True)
    if not ok: bad.append(name)
def stat(p):
    h = k.OpenProcess(0x410, 0, p.pid); n = W.DWORD(); k.GetProcessHandleCount(H(h), C.byref(n)); m = PMC(); m.cb = C.sizeof(m); psapi.GetProcessMemoryInfo(H(h), C.byref(m), m.cb)
    r = dict(handles=n.value, gdi=u.GetGuiResources(H(h), 0), user=u.GetGuiResources(H(h), 1), mb=round(m.private / 1e6, 1)); k.CloseHandle(H(h)); return r
def cpu(p):
    h = k.OpenProcess(0x1000, 0, p.pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
def share(p, s): a = cpu(p); t = time.time(); time.sleep(s); return round((cpu(p) - a) / (time.time() - t) / 10, 1)
def alive(p, where): check("dock still running: " + where, p.poll() is None, p.poll())
def table(f):
    for _ in range(20):
        try: return [l.rstrip("\n").split("|") for l in open(f, encoding="utf8") if l.strip()]
        except (OSError, UnicodeDecodeError): time.sleep(.05)
    return []
def zones(): return {r[0]: tuple(map(int, r[1:5])) for r in table(r"D:\zones.txt")}
def zmid(n): r = next(v for q, v in zones().items() if q.startswith(n)); return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def menu(): return [(r[0], tuple(float(v) for v in r[1:5])) for r in table(r"D:\menu.txt")]
def menu_up(): h = u.FindWindowW("HarborDockMenu", None); return bool(h and u.IsWindowVisible(H(h)))
def pick(text, tries=12):
    for _ in range(tries):
        for n, r in menu():
            if text.lower() in n.lower(): at(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); down(); return True
        time.sleep(.1)
    say("not in the menu:", text, [n for n, _ in menu()]); return False
def esc(n=1):
    for _ in range(n): key(27); time.sleep(.25)
def cfg():
    for _ in range(40):
        try: return json.load(open(cfgd + r"\config.json", encoding="utf8"))
        except (ValueError, OSError): time.sleep(.05)
def settings(out):
    subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4); return rect("HarborDockSettings")
def shut(): u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(.8)
def rows(): return table(r"D:\set.txt")
def spot(kind, name):
    X, Y = rect("HarborDockSettings")[:2]
    for r in rows():
        if r[0] == kind and r[1] == str(name): return tuple(int(float(v)) + o for v, o in zip(r[2:6], (X, Y, X, Y))), r
    return None, None
def page(i): r, _ = spot("nav", i); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.5)
def tab(n): r, _ = spot("tab", n); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.5)
def show_row(key_):
    # Scrolls until it can be clicked.
    for _ in range(40):
        s = rect("HarborDockSettings"); r, raw = spot("row", key_)
        if not r: return None, None
        if r[1] >= s[1] + 190 and r[3] <= s[3] - 14: return r, raw
        u.SetCursorPos((s[0] * 1 + s[2] * 2) // 3, (s[1] + s[3]) // 2); u.mouse_event(0x800, 0, 0, C.c_ulong((120 if r[1] < s[1] + 190 else -120) & 0xffffffff), 0); time.sleep(.35)
        if r == spot("row", key_)[0] : return r, raw
    return r, raw
def win(cls):
    got = []
    def f(h, _):
        b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
        if b.value == cls: got.append(h)
        return True
    u.EnumWindows(EP(f), None); return got
def visible(cls): return any(u.IsWindowVisible(H(h)) for h in win(cls))
def app(title, *geo, full=False, mode=""):
    # A plain window with a text box.
    f = r"D:\app.py"; open(f, "w").write("""import tkinter as tk, sys
r = tk.Tk(); r.title(sys.argv[1]); x, y, w, h, full = map(int, sys.argv[2:7]); r.geometry(f'{w}x{h}+{x}+{y}'); c = tk.Text(r, bg='#f4f4f0', font=('Segoe UI', 14)); c.pack(fill='both', expand=1); c.insert('1.0', 'The quick brown fox jumps over the lazy dog\\n' * 60)
if full: r.update(); import ctypes; U = ctypes.windll.user32; h = U.GetParent(r.winfo_id()); U.SetWindowLongW(h, -16, 0x96000000 - (1 << 32)); U.SetWindowPos(h, 0, x, y, w, h_ := int(sys.argv[5]), 0x24)
r.after(200, lambda: (r.focus_force(), c.focus_set())); r.mainloop()""")
    x, y, w, h = geo; q = subprocess.Popen([sys.executable, f, title, *map(str, (x, y, w, h, int(full)))], creationflags=0x08000000)
    for _ in range(100):
        h_ = u.FindWindowW(None, title)
        if h_ and u.IsWindowVisible(H(h_)): break
        time.sleep(.1)
    time.sleep(1); return q, h_
def cap(h, i):
    # Clicks a title bar button like a person: 0 minimize, 1 maximize, 2 close.
    w, r = W.RECT(), W.RECT(); u.GetWindowRect(H(h), C.byref(w)); dwm.DwmGetWindowAttribute(H(h), 5, C.byref(r), 16); n = (r.right - r.left) / 3
    u.SetCursorPos(int(w.left + r.left + n * (i + .5)), w.top + (r.top + r.bottom) // 2 + 4)
def front(h): 
    u.keybd_event(0x12, 0, 0, 0); u.SetForegroundWindow(H(h)); u.keybd_event(0x12, 0, 2, 0); time.sleep(.6)
def part(t): return next((n for n in parts() if t in n), None)
def off(): u.SetCursorPos(700, 700); time.sleep(.4)
def section(f):
    try: f()
    except Exception: print("Z CHECK FAIL script", f.__name__, "|", traceback.format_exc().replace("\n", " // "), flush=True); bad.append(f.__name__); esc(3); u.mouse_event(4, 0, 0, 0, 0)
def done(p, out):
    alive(p, "at the end"); stop(p)
    for f in set(glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True)): print("Z LOG", os.path.basename(f), open(f, errors="replace").read()[-5000:].replace("\n", "\nZ LOG "), flush=True)
    for f in glob.glob(cfgd + r"\**\*crash*", recursive=True): say("crash file", f)
    say("FAILED:", bad)
# ---- For the changes that fade and glide.
COL = {"clear": "#FFFFFF14", "black": "#000000FF"}
def quick_conf(**m):
    json.dump(dict(base, **m), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.02)
def far(a, b, by=26):
    # How many pixels clearly differ, and where.
    if a.size != b.size: return -1, None
    g = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > by else 0); return g.histogram()[255], g.getbbox()
def allscreens(): return ImageGrab.grab(all_screens=True)
def pair(name, a, b):
    im = Image.new("RGB", (a.width, a.height + b.height + 6), (255, 0, 255)); im.paste(a, (0, 0)); im.paste(b, (0, a.height + 6)); send(name, im)
def wheel(n): u.mouse_event(0x800, 0, 0, C.c_ulong(n & 0xffffffff), 0)
