exec(open(r".film\desk.py").read().split("# SCENES")[0])
MON = C.WINFUNCTYPE(C.c_bool, H, H, C.POINTER(W.RECT), H)
def screens():
    out = []
    def one(m, dc, r, l): out.append((r[0].left, r[0].top, r[0].right, r[0].bottom)); return True
    u.EnumDisplayMonitors(None, None, MON(one), None); return sorted(out, key=lambda r: (r[0], r[1]))
def both(n):
    im = ImageGrab.grab(all_screens=True); send(n, im.resize((im.width // 2, im.height // 2), Image.LANCZOS))
all_ = screens(); print("Z STAT screens", all_, flush=True)
assert len(all_) > 1, "no second screen"
x0, y0, x1, y1 = [r for r in all_ if (r[0], r[1]) != (0, 0)][0]
def two(p):
    move(960, 700); time.sleep(10); both("40-two-screens"); state("start")
    drag((820, 170), (x0 + 700, y0 + 500), "41-over-second"); state("card-to-second")
    both("42-on-second")
    subprocess.run(["DisplaySwitch.exe", "/internal"]); time.sleep(10); print("Z STAT screens", screens(), flush=True); full("43-unplugged"); state("unplugged")
    subprocess.run(["DisplaySwitch.exe", "/extend"]); time.sleep(10); print("Z STAT screens", screens(), flush=True); both("44-plugged-back"); state("plugged-back")
scene("two", two, desktop_widgets=["calendar-medium@40,70", "weather-medium@720,70", "clock-small@%d,%d" % (x0 + 100, y0 + 100)], center_widgets=[], move_hint_seen=True)
logs(out)
