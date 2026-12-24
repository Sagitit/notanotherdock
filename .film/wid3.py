from nc import *
link = "http://127.0.0.1:8099/a.ics"
p, c = begin("n", calendar_links=link, top_bar=False, clock=True, status_area=True)
import ctypes
print("Z STAT", rect("HarborDock"), rect("HarborDockWindow")); shot_("dock")
g = ImageGrab.grab().convert("RGB")
nudge(1736, 1034); time.sleep(.4); down()
time.sleep(1.5); shot_("up"); at(*editat()); down(); time.sleep(1.5); shot_("up-edit"); key(0x1B); time.sleep(.5); key(0x1B); time.sleep(1)
conf(**c, ) if 0 else conf(**dict(c, top_bar=True)); openit(); clear(); at(*editat()); down(); time.sleep(1.5)
n = nc(); at(*cen(n["show calendar-small"])); shot_("hover"); down(); time.sleep(1); print("Z STAT added", list(nc())[:8], saved()); shot_("added")
b_ = C.create_unicode_buffer(99); u.GetClassNameW(H(u.GetForegroundWindow()), b_, 99); print("Z STAT front", b_.value); u.keybd_event(0x11, 0, 0, 0); time.sleep(.1); key(0x5A); u.keybd_event(0x11, 0, 2, 0); time.sleep(1); print("Z STAT undone", saved())
at(*cen(n["done"]))
wp = u.WindowFromPoint; wp.restype = H; wp.argtypes = [W.POINT]
def who():
    b = C.create_unicode_buffer(99); g = wp(W.POINT(*cen(n["done"]))); u.GetClassNameW(H(g), b, 99); print("Z STAT under", b.value)
    def each(h, _):
        r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); x, y = cen(n["done"])
        if u.IsWindowVisible(H(h)) and r.left <= x < r.right and r.top <= y < r.bottom: u.GetClassNameW(H(h), b, 99); print("Z STAT   ", b.value, (r.left, r.top, r.right, r.bottom), hex(u.GetWindowLongW(H(h), -20) & 0xffffffff))
        return True
    u.EnumWindows(EP(each), None)
who(); down(); u.GetClassNameW(H(u.GetForegroundWindow()), b_, 99); print("Z STAT front after done", b_.value); time.sleep(1); n = nc(); r = n["calendar-medium"]; at(*cen(r)); T = lambda: datetime.datetime.now().strftime("%M:%S.%f")[:9]; print("Z STAT right at", T()); right(); shot_("menu3", right_); print("Z STAT keys at", T()); key(0x28); key(0x28); key(0x28); key(0x0D); time.sleep(1.2); print("Z STAT large by menu", saved()); shot_("large", right_)
n = nc(); r = n["weather-medium"] ; print("Z STAT", n); at(*cen(r)); down(); time.sleep(4); shot_("clicked"); openit(); n = nc(); print("Z STAT", n); r = list(n.values())[0]; at(*cen(r)); shot_("last", right_)
print("Z STAT calls", len(open(r"D:\calls.txt").read()))
for l in open(r"D:\calls.txt"): print("Z STAT", l.strip())
stop(p); logs(r"D:\out\n")
