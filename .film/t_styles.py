from tkit import *
# The top bar's three backgrounds with Windows at 100% and 125%.
class HD(C.Structure): _fields_ = [("type", C.c_int), ("size", C.c_uint), ("lo", C.c_uint), ("hi", C.c_int), ("id", C.c_uint)]
class GET(C.Structure): _fields_ = [("h", HD), ("min", C.c_int), ("cur", C.c_int), ("max", C.c_int)]
class SET(C.Structure): _fields_ = [("h", HD), ("rel", C.c_int)]
def scale(step):
    np, nm = C.c_uint(), C.c_uint(); u.GetDisplayConfigBufferSizes(2, C.byref(np), C.byref(nm)); P = (C.c_ubyte * (72 * np.value))(); M = (C.c_ubyte * (64 * nm.value))(); u.QueryDisplayConfig(2, C.byref(np), P, C.byref(nm), M, None)
    lo, hi, id_ = C.c_uint.from_buffer(P, 0).value, C.c_int.from_buffer(P, 4).value, C.c_uint.from_buffer(P, 8).value; g = GET(); g.h = HD(-3, C.sizeof(GET), lo, hi, id_); a = u.DisplayConfigGetDeviceInfo(C.byref(g)); s = SET(); s.h = HD(-4, C.sizeof(SET), lo, hi, id_); s.rel = g.min + step; b = u.DisplayConfigSetDeviceInfo(C.byref(s)); time.sleep(3); say("scale", a, (g.min, g.cur, g.max), "set", s.rel, b)
paper(); out = r"D:\out\styles"; open(r"D:\song.txt", "w").write("x"); q, a = app("Letter", 300, 32, 900, 500)
for n, step in (("100", 0), ("125", 1)):
    scale(step); p = start("after", out, **look()); time.sleep(6); off(); b = bar(); d = u.GetDpiForWindow(H(u.FindWindowW("HarborDockTopBar", None))); say(n, "bar", b, "dpi", d); check(f"bar at {n}%", d == int(n) * 96 // 100 and b[1], (d, b))
    for st in ("clear", "blur", "progressive", "solid"):
        for th in ("dark", "light"): conf(**look(th, bar_style=st)); time.sleep(1); off(); h = b[2][3] * 2 + 24; pic(f"{n}-{st}-{th}", (0, 0, 1920, h)); send(f"{n}-{st}-{th}-near", ImageGrab.grab((230, 0, 550, h)).resize((1280, h * 4), Image.NEAREST))
        c = [ImageGrab.grab((1240, 0, 1241, b[2][3] * 2)).getpixel((0, y))[0] for y in range(b[2][3] * 2)]; say(n, st, "column", c); check(f"{n} {st}: no thin lines", max(abs(c[i] - 2 * c[i + 1] + c[i + 2]) for i in range(len(c) - 2)) <= 12, max(abs(c[i] - 2 * c[i + 1] + c[i + 2]) for i in range(len(c) - 2)))
    at(*mid("Clock")); down(); pic(n + "-clock", (1200, 0, 1920, 900)); check(f"{n}: clock panel opens", visible("HarborDockCalendar")); esc(2); off(); down(); alive(p, n); stop(p)
scale(0); q.kill(); say("FAILED:", bad)
