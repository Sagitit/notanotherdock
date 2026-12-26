from kit import *
paper(); got = {}
CL = {"quick": "HarborDockQuickSettings", "calendar": "HarborDockCalendar"}
def seen(n):
    h = u.FindWindowW(CL[n], None); return h and u.IsWindowVisible(H(h))
for th in ("dark", "light"):
  for which in ("after", "before"):
    p = start(which, rf"D:\out\o{which}{th}", **dict(background_color="acrylic", theme=th, glass_theme=th, show_in_recordings=True)); time.sleep(3)
    shot_ = ImageGrab.grab((0, 900, 1920, 1080)); got[which, th, "dock"] = shot_
    for n in CL:
        for x in range(1500, 1000, -22):
            at(x, 1035); down(); time.sleep(.5)
            if seen(n): break
            u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.2)
        print("Z STAT", which, th, n, x, bool(seen(n)), rect(CL[n])); u.SetCursorPos(500, 300); time.sleep(.8)
        got[which, th, n] = ImageGrab.grab((960, 200, 1920, 1080)); u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.6)
    stop(p)
for th in ("dark", "light"):
  for n in ("dock", "quick", "calendar"):
    a, b = got["before", th, n], got["after", th, n]; print("Z STAT differs", th, n, sum(ImageChops.difference(a, b).convert("L").histogram()[9:]))
    im = Image.new("RGB", (a.width + b.width + 8, a.height)); im.paste(a, (0, 0)); im.paste(b, (a.width + 8, 0)); send(f"{n}-{th}", im)
