from nc import *
# The two finds: a small card at the right edge made medium with the few pixels there are, and the wheel between two cards.
p, c = begin("ncf", theme="dark", center_widgets=["clock-small", "weather-small", "calendar-medium", "batteries-medium", "stocks-large", "weather-large"]); openit(); print("Z STAT", saved(), nc())
n = nc(); shot_("start", right_); a, b = [v for k_, v in list(n.items())[:2]]; gap = ((a[2] + b[0]) // 2, (a[1] + a[3]) // 2)
nudge(*gap); time.sleep(.5)
for i in range(3): u.mouse_event(0x800, 0, 0, C.c_uint32(-120), 0); time.sleep(.12)
time.sleep(.9); print("Z STAT after wheel in the gap", nc()); shot_("wheel", right_)
for i in range(6): u.mouse_event(0x800, 0, 0, 120, 0); time.sleep(.1)
time.sleep(1); clear(); u.SetCursorPos(*editat()); time.sleep(.3); down(); time.sleep(1.5); n = nc(); ks = list(n)[:6]; print("Z STAT edit", n)
k_ = max((x for x in ks if x.endswith("small")), key=lambda x: n[x][2]); r = n[k_]; print("Z STAT pulling", k_, r)
drag((r[2] - 8, r[3] - 8), (sw - 1, r[3] - 6), lambda: shot_("size", right_)); print("Z STAT after size", nc(), saved())
stop(p)
