from nc import *
p, c = begin("ncf", theme="dark", center_widgets=["clock-small", "weather-small", "calendar-medium"]); openit(); clear(); u.SetCursorPos(*editat()); time.sleep(.3); down(); time.sleep(1.5); n = nc(); print("Z STAT edit", n); shot_("edit", right_)
k_ = "weather-small"; r = n[k_]; print("Z STAT pulling", k_, r)
drag((r[2] - 8, r[3] - 8), (sw - 1, r[3] - 6), lambda: shot_("size", right_)); print("Z STAT after size", saved(), nc()); shot_("after", right_)
stop(p)
