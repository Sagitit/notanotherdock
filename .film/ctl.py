from kit import *
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(2); paper()
out = r"D:\out\ctl"; p = start("after", out, **look()); E = dict(os.environ, TEMP=out, TMP=out)
def opened():
    subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E); time.sleep(4); return rect("HarborDockSettings")
def shut(): u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
def hold(a, b, n, box, steps=10):
    # held from a to b: pictures at rest, just pressed, on the way and held still, then let go
    fr = [ImageGrab.grab(box)]; u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); t = time.time()
    while time.time() - t < .35: fr.append(ImageGrab.grab(box))
    for i in range(1, steps + 1):
        u.SetCursorPos(int(a[0] + (b[0] - a[0]) * i / steps), int(a[1] + (b[1] - a[1]) * i / steps)); time.sleep(.016)
        if i % 2 == 0: fr.append(ImageGrab.grab(box))
    time.sleep(.5); fr.append(ImageGrab.grab(box)); u.mouse_event(4, 0, 0, 0, 0); t = time.time()
    while time.time() - t < .5: fr.append(ImageGrab.grab(box))
    keep = [fr[0]]
    for f in fr[1:]:
        if ImageChops.difference(f, keep[-1]).point(lambda v: 255 if v > 6 else 0).getbbox(): keep.append(f)
    return keep[:24]
def sheet(n, fr, cols, k):
    w, h = fr[0].width * k, fr[0].height * k; im = Image.new("RGB", (cols * (w + 4), -(-len(fr) // cols) * (h + 4)))
    for i, f in enumerate(fr): im.paste(f.resize((w, h), Image.LANCZOS), (i % cols * (w + 4), i // cols * (h + 4)))
    send(n, im)
for th in ("dark", "light"):
    conf(**look(th)); r = opened(); X, Y = r[0], r[1]; print("Z STAT", th, r); pic("win-" + th, r)
    # (Found by looking: the window is 125% of its own measures here.)
    q = lambda x, y: (X + int(x * 1.25), Y + int(y * 1.25)); W0 = (r[2] - r[0]) / 1.25
    L, R = 252, W0 - 28; each = (R - L) / 5
    b = (*q(L - 12, 66), *q(R + 12, 122)); sheet("tabs-" + th, hold(q(L + each * .5, 93), q(L + each * 2.0, 93), "t", b), 1, 2)
    at(*q(L + each * .5, 93)); down(); time.sleep(.6)
    g = ImageGrab.grab(r).convert("RGB"); w, h = g.size
    green = [(x, y) for y in range(int(h * .3), h, 2) for x in range(int(w * .7), w - 4, 2) if (lambda c: c[1] > 150 and c[0] < 90 and c[2] < 120)(g.getpixel((x, y)))]
    if green:
        y0 = green[0][1]; xs = [x for x, y in green if y0 <= y < y0 + 30]; ys = [y for x, y in green if y0 <= y < y0 + 32]; cx, cy = (min(xs), max(xs)), (min(ys) + max(ys)) // 2
        a = (X + min(xs) + 40, Y + cy); b = (X + min(xs) + 14, Y + cy); box = (X + min(xs) - 24, Y + cy - 34, X + min(xs) + 96, Y + cy + 34)
        sheet("switch-off-" + th, hold(a, b, "s", box), 6, 3); time.sleep(.5); sheet("switch-on-" + th, hold(b, a, "s", box), 6, 3)
    blue = [(x, y) for y in range(int(h * .35), h, 2) for x in range(int(w * .5), w, 2) if (lambda c: c[2] > 200 and c[0] < 70 and c[1] < 150)(g.getpixel((x, y)))]
    if blue:
        y0 = blue[0][1]; xs = [x for x, y in blue if y0 <= y < y0 + 6]; x1 = X + max(xs) + 8; cy = Y + y0 + 1
        sheet("slider-" + th, hold((x1, cy), (x1 + 40, cy), "l", (x1 - 90, cy - 30, x1 + 110, cy + 30)), 4, 3)
    shut()
stop(p); logs(out)
