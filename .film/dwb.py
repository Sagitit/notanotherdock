from dw import *
first = True
def go(g, lk, th, k=None, **m):
    global first, p
    c = cfg(g, lk, th, k, **m)
    if first: p = start("after", r"D:\out\dw", **c); time.sleep(8); first = False
    else: conf(**c)
for g, lk in [(["weather"], "color"), (["claude_usage"], "color"), (["stocks"], "color"), (["battery"], "color"), (["resources"], "color"), (["steam"], "glass"), (["music"], "color"), (["weather"], "glass")]:
    n = g[0]; go(g, lk, "dark", 0); s = slots()[n]; mn, mx = s[4], s[5]; y = (s[1] + s[3]) // 2; print("Z STAT", n, s)
    # Pulled wider bit by bit, a picture at each width, then quickly.
    ims = []; x0 = s[0] + 1; u.SetCursorPos(x0, y); time.sleep(.5); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.2)
    N = 13
    for i in range(N + 1):
        x = x0 - int((mx - (s[2] - s[0])) * i / N)
        for q in range(4): u.SetCursorPos(x + 3 - q, y); time.sleep(.02)
        time.sleep(.42); r = slots()[n]; ims.append(ImageGrab.grab((r[0] - 6, r[1] - 6, r[2] + 6, min(sh, r[3] + 6))))
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8)
    W_ = 1500; x = y2 = 0; im = Image.new("RGB", (W_, 1400))
    for q in ims:
        if x + q.width > W_: x, y2 = 0, y2 + ims[0].height + 6
        im.paste(q, (x, y2)); x += q.width + 6
    send(f"width-{n}-{lk}", im.crop((0, 0, W_, y2 + ims[0].height)))
go(["weather", "resources", "stocks"], "color", "dark", 1)
for n in ["weather", "resources", "stocks"]:
    r = slots()[n]; c = cen(r); u.SetCursorPos(*c); time.sleep(.9); a = strip(); down(); time.sleep(.6); send("panel-" + n, ImageGrab.grab((max(0, c[0] - 330), sh - 640, c[0] + 330, sh))); key(0x1B); time.sleep(.8)
    if n == "resources": send("hover", a); right(); send("menu", ImageGrab.grab((max(0, c[0] - 330), sh - 760, c[0] + 330, sh))); key(0x1B); time.sleep(.6)
go(["music", "battery", "claude_usage"], "color", "light", 1); time.sleep(2); u.SetCursorPos(960, 1040); time.sleep(1); u.SetCursorPos(960, 300); time.sleep(1); print("Z STAT", slots())
for n in ["music", "battery", "claude_usage"]:
    if n not in slots(): continue
    r = slots()[n]; c = cen(r); u.SetCursorPos(r[0] + 30, c[1]); time.sleep(.6); down(); time.sleep(.6); send("panel-" + n, ImageGrab.grab((max(0, c[0] - 330), sh - 640, c[0] + 330, sh))); key(0x1B); time.sleep(.8)
stop(p); logs(r"D:\out\dw")
