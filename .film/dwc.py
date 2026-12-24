from dw import *
p = start("after", r"D:\out\dw", **cfg(["weather", "resources", "stocks"], "color", "dark", 1)); time.sleep(8)
r = slots()["stocks"]; c = cen(r); u.SetCursorPos(*c); time.sleep(.9); down(); time.sleep(.6); print("Z STAT menu", rect("HarborDockMenu")); key(0x1B); time.sleep(1); print("Z STAT after esc", rect("HarborDockMenu")); send("esc", ImageGrab.grab((0, sh - 640, sw, sh)))
conf(**cfg(["music", "battery", "claude_usage"], "color", "light", 1)); print("Z STAT A", slots())
u.SetCursorPos(960, 300); time.sleep(3); print("Z STAT B", slots()); send("away", ImageGrab.grab((0, sh - 640, sw, sh)))
stop(p); p = start("after", r"D:\out\dw", **cfg(["music", "battery", "claude_usage"], "color", "light", 1)); time.sleep(6)
for n in ["music", "battery", "claude_usage"]:
    r = slots()[n]; c = cen(r); u.SetCursorPos(r[0] + 30, c[1]); time.sleep(.6); down(); time.sleep(.6); send("panel-" + n, ImageGrab.grab((max(0, c[0] - 330), sh - 640, c[0] + 330, sh)))
    if n == "music":
        m = (c[0], r[1] - 140)
        for y in range(r[1] - 200, r[1] - 60, 20): pass
    u.SetCursorPos(960, 200); down(); time.sleep(.8)
# One battery by itself fills its pill; then the settings row, and the settings opened from a panel.
r = slots()["battery"]; c = cen(r); u.SetCursorPos(*c); time.sleep(.5); down(); time.sleep(.6); q = 26
u.SetCursorPos(c[0], r[1] - 28); time.sleep(.3); film("grow", [(.1, click)], (0, 0, sw, sh), 1.6, cols=4, every=2); send("set", ImageGrab.grab())
stop(p); logs(r"D:\out\dw")
