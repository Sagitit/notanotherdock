# The app slowed down SLOW times, filmed, and the film sped up again: smooth however slow this machine is.
from kit import *
import subprocess as sp, imageio_ffmpeg
SLOW = 6.0; ff = imageio_ffmpeg.get_ffmpeg_exe()
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(2); paper()
sw = u.GetSystemMetrics(0); sh = u.GetSystemMetrics(1)
def rec(name, moves, box, secs, k=1):
    # moves and secs in the film's own time
    fr = []; t0 = time.time()
    def go():
        for w, f in moves:
            time.sleep(max(0, w * SLOW - (time.time() - t0))); f()
    th = threading.Thread(target=go); th.start()
    while time.time() - t0 < secs * SLOW: g = ImageGrab.grab(box); fr.append(((time.time() - t0) / SLOW, g))
    th.join(); w, h = fr[0][1].size; w -= w % 2; h -= h % 2
    f = sp.Popen([ff, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", "60", "-i", "-", "-vf", f"scale={w*k}:{h*k}:flags=lanczos", "-c:v", "libx264", "-crf", "17", "-preset", "veryfast", "-pix_fmt", "yuv420p", rf"D:\{name}.mp4"], stdin=sp.PIPE)
    i = 0
    for n in range(int(secs * 60)):
        while i + 1 < len(fr) and fr[i + 1][0] <= n / 60: i += 1
        f.stdin.write(fr[i][1].convert("RGB").crop((0, 0, w, h)).tobytes())
    f.stdin.close(); f.wait(); t = base64.b64encode(open(rf"D:\{name}.mp4", "rb").read()).decode()
    print("Z STAT", name, len(fr), "frames", len(t))
    for j in range(0, len(t), 4000): print("Z MP4", name, t[j:j + 4000], flush=True)
out = r"D:\out\v"; c = look(); p = start("after", out, **c); E = dict(os.environ, TEMP=out, TMP=out); time.sleep(6)
which = sys.argv[1]
dn = lambda: u.mouse_event(2, 0, 0, 0, 0); up = lambda: u.mouse_event(4, 0, 0, 0, 0)
def slide(a, b, secs, n=40):
    def f():
        for i in range(1, n + 1):
            t = i / n; t = t * t * (3 - 2 * t); u.SetCursorPos(int(a[0] + (b[0] - a[0]) * t), int(a[1] + (b[1] - a[1]) * t)); time.sleep(secs * SLOW / n)
    return f
opened = lambda: sp.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E)
def write(m):
    json.dump(dict(base, **m), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.05)
if which == "glassvideo":
    for th in ("dark", "light"):
        conf(**look(th)); opened(); time.sleep(5); r = rect("HarborDockSettings"); X, Y = r[0], r[1]; q = lambda x, y: (X + int(x * 1.25), Y + int(y * 1.25)); W0 = (r[2] - r[0]) / 1.25
        L, R = 252, W0 - 28; e = (R - L) / 5; a, m, b = q(L + e * .5, 93), q(L + e * 2.5, 93), q(L + e * 1.5, 93)
        u.SetCursorPos(*a); time.sleep(3)
        rec("tabs-" + th, [(.2, dn), (.8, slide(a, m, .7)), (1.9, up)], (*q(L - 14, 64), *q(R + 14, 124)), 2.7)
        u.SetCursorPos(*a); dn(); up(); time.sleep(5)
        g = ImageGrab.grab(r).convert("RGB"); w, h = g.size
        green = [(x, y) for y in range(int(h * .3), h, 2) for x in range(int(w * .7), w - 4, 2) if (lambda c: c[1] > 150 and c[0] < 90 and c[2] < 120)(g.getpixel((x, y)))]; y0 = green[0][1]
        xs = [x for x, y in green if y0 <= y < y0 + 30]; ys = [y for x, y in green if y0 <= y < y0 + 32]; cy = Y + (min(ys) + max(ys)) // 2; x0 = X + min(xs)
        on, off = (x0 + 46, cy), (x0 + 18, cy); u.SetCursorPos(*on); time.sleep(3)
        rec("switch-" + th, [(.2, dn), (.7, slide(on, off, .35)), (1.4, up), (2.0, dn), (2.4, slide(off, on, .35)), (3.0, up)], (x0 - 30, cy - 36, x0 + 100, cy + 36), 3.7, 2)
        blue = [(x, y) for y in range(int(h * .35), h, 2) for x in range(int(w * .5), w, 2) if (lambda c: c[2] > 200 and c[0] < 70 and c[1] < 150)(g.getpixel((x, y)))]; y0 = blue[0][1]
        xs = [x for x, y in blue if y0 <= y < y0 + 6]; s0, s1 = (X + max(xs) + 8, Y + y0 + 1), (X + max(xs) + 60, Y + y0 + 1); u.SetCursorPos(*s0); time.sleep(3)
        rec("slider-" + th, [(.2, dn), (.7, slide(s0, s1, .5)), (1.4, slide(s1, s0, .5)), (2.1, up)], (s0[0] - 90, s0[1] - 32, s0[0] + 130, s0[1] + 32), 2.8, 2)
        u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(2)
else:
    win = dict(wid, background_color="system", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True)
    opened(); time.sleep(5); u.SetCursorPos(200, 500); time.sleep(3)
    ks = [win, c, dict(win, background_color="mica"), dict(win, background_color="acrylic"), dict(win, background_color="#000000FF"), c]
    rec("changes", [(.3 + i * 1.0, (lambda k: (lambda: write(k)))(k)) for i, k in enumerate(ks)], (0, 0, sw, sh), 6.5)
    u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(3)
    r = parts(); w = lambda n: (lambda: u.SetCursorPos((r[n][0] + r[n][2]) // 2, 18)); wh = lambda: u.mouse_event(0x800, 0, 0, C.c_uint32(-120), 0); mv = []
    for i, n in enumerate(x for x in ("Widget(Stocks)", "Widget(Resources)", "Widget(BatteryHub)") if x in r): mv += [(.1 + i * 2.2, w(n))] + [(.5 + i * 2.2 + j * .55, wh) for j in range(3)]
    print("Z STAT", list(r)); rec("wheel", mv, (sw - 960, 0, sw, 44), 6.8, 2)
stop(p); logs(out)
