import sys
from dw import *
def frames(box, secs, act):
    th = threading.Thread(target=act); t0 = time.time(); fr = []; th.start()
    while time.time() - t0 < secs: fr.append(ImageGrab.grab(box))
    th.join(); return fr
def sheet(name, fr, most, W_=1500):
    fr = [f for i, f in enumerate(fr) if i == 0 or ImageChops.difference(f, fr[i - 1]).getbbox()]
    if len(fr) > most: fr = [fr[int(i * (len(fr) - 1) / (most - 1))] for i in range(most)]
    if not fr: return
    w, h = fr[0].size; cols = max(1, W_ // (w + 4)); im = Image.new("RGB", (cols * (w + 4), -(-len(fr) // cols) * (h + 4)), (255, 0, 255))
    for i, f in enumerate(fr): im.paste(f, (i % cols * (w + 4), i // cols * (h + 4)))
    print("Z STAT", name, len(fr)); send(name, im)
def main(names, extra):
    p = None
    for n in names:
        c = cfg([n], "color", "dark", 0)
        if p is None: p = start("after", r"D:\out\dw", **c); time.sleep(8); conf(**cfg([n], "color", "dark", 1)); conf(**c)
        else: conf(**cfg([n], "color", "dark", 1)); conf(**c)
        time.sleep(1); s = slots()[n]; mx = s[5]; print("Z STAT", n, s); y = s[1] + 12; box = (s[0] - 8, s[1] - 4, s[2] + 8, min(sh, s[3] + 4))
        if n in ("stocks", "resources", "battery"):
            u.SetCursorPos(*cen(s)); time.sleep(.9)
            sheet("scroll-" + n, frames(box, .7, lambda: (time.sleep(.05), u.mouse_event(0x800, 0, 0, C.c_uint32(-120).value, 0))), 20)
            conf(**cfg([n], "color", "dark", 1)); conf(**c); s = slots()[n]
        want = min(mx, 330 if n != "claude_usage" else mx); far = int(want - (s[2] - s[0])); x0 = s[0] + 1; u.SetCursorPos(x0, y); time.sleep(.6); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.2)
        def go(a, b, secs):
            def f():
                N = int(secs / .016)
                for i in range(N + 1): u.SetCursorPos(int(a + (b - a) * i / N), y); time.sleep(.012)
                time.sleep(.4)
            return f
        big = (s[2] - want - 12, s[1] - 4, s[2] + 8, min(sh, s[3] + 4))
        sheet("wider-" + n, frames(big, 3.2, go(x0, x0 - far, 2.4)), 44)
        u.SetCursorPos(x0 - (mx - (s[2] - s[0])) - 260, y); time.sleep(.7); r = slots()[n]; past = ImageGrab.grab((s[2] - mx - 30, s[1] - 6, s[2] + 10, min(sh, s[3] + 6)))
        u.SetCursorPos(x0 - far, y); time.sleep(.7)
        sheet("back-" + n, frames(big, 3.2, go(x0 - far, x0, 2.4)), 44)
        u.SetCursorPos(x0 + 260, y); time.sleep(.6); q = ImageGrab.grab(box); im = Image.new("RGB", (past.width + q.width + 6, past.height)); im.paste(past); im.paste(q, (past.width + 6, 0)); send("past-" + n, im)
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(.8); u.SetCursorPos(960, 300)
    if extra:
        rows = []
        for th, lk in [("dark", "color"), ("light", "color"), ("dark", "glass"), ("light", "glass")]:
            conf(**cfg(["music", "weather", "steam"], lk, th, 1)); time.sleep(1.2); rows.append(strip())
        stack("looks", rows)
        n = "battery"; conf(**cfg([n], "color", "dark", 1)); time.sleep(1); r = slots()[n]; c = cen(r); u.SetCursorPos(r[0] + 20, c[1]); time.sleep(.8); down(); time.sleep(1); send("panel-battery", ImageGrab.grab((max(0, c[0] - 330), sh - 640, c[0] + 330, sh)))
    stop(p); logs(r"D:\out\dw")
