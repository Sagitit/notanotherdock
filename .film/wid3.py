from nc import *
link = "http://127.0.0.1:8099/a.ics"
p, c = begin("n", calendar_links=link, top_bar=False, clock=True, status_area=True)
import ctypes
print("Z STAT", rect("HarborDock"), rect("HarborDockWindow")); shot_("dock")
g = ImageGrab.grab().convert("RGB")
u.keybd_event(0x5B, 0, 0, 0)
u.keybd_event(0x5B, 0, 2, 0); time.sleep(1); key(0x1B)
for x in range(1560, 1100, -30):
    nudge(x, 1030); down(); time.sleep(.8); h = u.FindWindowW("HarborDockCalendar", None)
    if h and u.IsWindowVisible(H(h)): print("Z STAT clock at", x); break
time.sleep(1.5); shot_("up"); at(*editat()); down(); time.sleep(1.5); shot_("up-edit"); key(0x1B); time.sleep(.5); key(0x1B); time.sleep(1)
conf(**c, ) if 0 else conf(**dict(c, top_bar=True)); openit(); clear(); at(*editat()); down(); time.sleep(1.5)
n = nc(); at(*cen(n["show calendar-small"])); shot_("hover"); down(); time.sleep(1); print("Z STAT added", list(nc())[:8], saved()); shot_("added")
u.keybd_event(0x11, 0, 0, 0); key(0x5A); u.keybd_event(0x11, 0, 2, 0); time.sleep(1); print("Z STAT undone", saved())
at(*cen(n["done"])); down(); time.sleep(1); n = nc(); r = n["calendar-medium"]; at(*cen(r)); right(); key(0x28); key(0x28); key(0x28); key(0x0D); time.sleep(1.2); print("Z STAT large by menu", saved()); shot_("large", right_)
n = nc(); r = n["weather-medium"] ; print("Z STAT", n); at(*cen(r)); down(); time.sleep(2); shot_("clicked")
stop(p); logs(r"D:\out\n")
