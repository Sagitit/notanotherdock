import sys
from dw import *
sets = {"a": [("music", "color", "dark"), ("weather", "color", "dark"), ("claude_usage", "color", "dark")], "b": [("steam", "color", "dark"), ("music", "glass", "light"), ("stocks", "glass", "light"), ("resources", "glass", "light")]}
def main(which):
    p = None
    for n, lk, th in sets[which]:
        c = cfg([n], lk, th, 0)
        if p is None: p = start("after", r"D:\out\dw", **c); time.sleep(8); print("Z STAT alive", p.poll()); logs(r"D:\out\dw"); u.SetCursorPos(960, 1040); time.sleep(.6); conf(**cfg([n], lk, th, 1)); time.sleep(1.5); conf(**c); u.SetCursorPos(960, 300); time.sleep(1.5)
        else: conf(**cfg([n], lk, th, 1)); time.sleep(1); conf(**c); time.sleep(1.2)
        s = slots()[n]; mx = s[5]; y = s[1] + 12; ims = []; x0 = s[0] + 1; u.SetCursorPos(x0, y); time.sleep(.5); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.2); N = 13
        for i in range(N + 1):
            x = x0 - int((mx - (s[2] - s[0])) * i / N)
            for q in range(4): u.SetCursorPos(x + 3 - q, y); time.sleep(.02)
            time.sleep(.45); r = slots()[n]; ims.append(ImageGrab.grab((r[0] - 6, r[1] - 6, r[2] + 6, min(sh, r[3] + 6))))
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); print("Z STAT", n, [q.width - 12 for q in ims], mx)
        x = y2 = 0; im = Image.new("RGB", (1500, 1400))
        for q in ims:
            if x + q.width > 1500: x, y2 = 0, y2 + ims[0].height + 6
            im.paste(q, (x, y2)); x += q.width + 6
        send(f"width-{n}-{lk}-{th}", im.crop((0, 0, 1500, y2 + ims[0].height)))
    if which == "a":
        rows = []
        for k in (0, 1):
            conf(**cfg(["music", "weather", "stocks"], "glass", "light", k)); time.sleep(1); rows.append(strip())
        stack("mix-glass", rows)
    if which == "b":
        conf(**cfg(["stocks", "music", "weather"], "color", "dark", 1)); time.sleep(1)
        r = slots()["stocks"]; c = cen(r); u.SetCursorPos(*c); time.sleep(.8); right(); send("menu", ImageGrab.grab((max(0, c[0] - 330), sh - 760, c[0] + 330, sh))); key(0x1B); time.sleep(.8)
        for n in ("stocks", "music"):
            r = slots()[n]; c = cen(r); u.SetCursorPos(r[0] + 20, c[1]); time.sleep(.8); down(); time.sleep(1); send("panel-" + n, ImageGrab.grab((max(0, c[0] - 330), sh - 640, c[0] + 330, sh))); key(0x1B); time.sleep(.8)
    stop(p); logs(r"D:\out\dw")
