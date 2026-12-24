from common import *
wid = dict(now_playing=True, weather=True, weather_city="London", resources=True, stocks=True, stocks_symbols="AAPL, MSFT, NVDA", battery_hub=True, claude_usage=True, codex_usage=True)
def look(theme="dark", **m): return dict(dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0, glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=True, magnification=1.25), **dict(wid, **m))
def conf(**m):
    json.dump(dict(base, **m), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.05)
    time.sleep(2.5)
def parts():
    got = {}
    for l in open(r"D:\parts.txt"):
        n, *r = l.strip().split("|"); got[n] = tuple(map(int, r))
    return got
def mid(n): r = parts()[n]; return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def right(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.2)
def away(): at(300, 700); down()
def key(v): u.keybd_event(v, 0, 0, 0); u.keybd_event(v, 0, 2, 0); time.sleep(.12)
def rect(c):
    h = u.FindWindowW(c, None)
    if not h: return None
    r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return r.left, r.top, r.right, r.bottom
def drag(a, b, hold=None, steps=24):
    u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, steps + 1): u.SetCursorPos(int(a[0] + (b[0] - a[0]) * i / steps), int(a[1] + (b[1] - a[1]) * i / steps)); time.sleep(.02)
    time.sleep(.35)
    if hold: hold()
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.9)
def stack(name, rows):
    im = Image.new("RGB", (max(r.width for r in rows), sum(r.height + 6 for r in rows)))
    y = 0
    for r in rows: im.paste(r, (0, y)); y += r.height + 6
    send(name, im)
def film(name, moves, box, secs, cols=5, every=1):
    # moves: [(when, action)] on a thread of its own while this one grabs.
    t0 = time.time()
    def go():
        for w, f in moves:
            time.sleep(max(0, w - (time.time() - t0))); f()
    th = threading.Thread(target=go); th.start(); fr = []
    while time.time() - t0 < secs: g = ImageGrab.grab(box); fr.append((time.time() - t0, g))
    th.join(); print("Z STAT", name, len(fr), "frames", [round(t * 1000) for t, _ in fr][:40])
    # Only the ones that differ from the last kept.
    keep = [fr[0]]
    for f in fr[1:]:
        if ImageChops.difference(f[1], keep[-1][1]).point(lambda v: 255 if v > 8 else 0).getbbox(): keep.append(f)
    keep = keep[::every][:36]; w, h = keep[0][1].width * 6 // 10, keep[0][1].height * 6 // 10
    sh = Image.new("RGB", (cols * (w + 4), -(-len(keep) // cols) * (h + 4))); d = ImageDraw.Draw(sh)
    for i, (t, g) in enumerate(keep): x, y = i % cols * (w + 4), i // cols * (h + 4); sh.paste(g.resize((w, h), Image.LANCZOS), (x, y)); d.text((x + 4, y + h - 14), f"{t * 1000:.0f}", fill=(255, 0, 0))
    send(name, sh)
to = lambda n: (lambda: u.SetCursorPos(*mid(n)))
click = lambda: (u.mouse_event(2, 0, 0, 0, 0), u.mouse_event(4, 0, 0, 0, 0))
def paper(low=78):
    # A warm, softly folded wallpaper like the one in the reference pictures.
    import math
    w, h = 480, 270; im = Image.new("RGB", (w, h)); px = im.load()
    for y in range(h):
        for x in range(w):
            t = (x * .8 + y) / 90; v = .5 + .5 * math.sin(t + 1.6 * math.sin(x / 95 - y / 60)); v = v ** 1.6
            px[x, y] = (int(low + (208 - low) * v), int(low - 10 + (210 - low) * v), int(low - 16 + (206 - low) * v))
    im = im.resize((1920, 1080), Image.BICUBIC); f = r"D:\paper.bmp"; im.save(f)
    u.SystemParametersInfoW(20, 0, f, 3); time.sleep(1.5)

_set = u.SetCursorPos
def nudge(x, y): _set(int(x) + 1, int(y)); u.mouse_event(1, C.c_uint32(-1), 0, 0, 0)
