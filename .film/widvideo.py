from nc import *
import subprocess as sp, imageio_ffmpeg
SLOW = 6.0; ff = imageio_ffmpeg.get_ffmpeg_exe()
def rec(name, moves, box, secs, k=1):
    # moves and secs in the film's own time
    fr = []; t0 = time.time()
    def go():
        for w, f in moves:
            time.sleep(max(0, w * SLOW - (time.time() - t0))); f()
    th = threading.Thread(target=go); th.start()
    while time.time() - t0 < secs * SLOW: g = ImageGrab.grab(box); fr.append(((time.time() - t0) / SLOW, g))
    th.join(); w, h = fr[0][1].size; w -= w % 2; h -= h % 2
    f = sp.Popen([ff, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", "60", "-i", "-", "-vf", f"scale=1600:-2:flags=lanczos", "-c:v", "libx264", "-crf", "17", "-preset", "veryfast", "-pix_fmt", "yuv420p", rf"D:\{name}.mp4"], stdin=sp.PIPE)
    i = 0
    for n in range(int(secs * 60)):
        while i + 1 < len(fr) and fr[i + 1][0] <= n / 60: i += 1
        f.stdin.write(fr[i][1].convert("RGB").crop((0, 0, w, h)).tobytes())
    f.stdin.close(); f.wait(); t = base64.b64encode(open(rf"D:\{name}.mp4", "rb").read()).decode()
    print("Z STAT", name, len(fr), "frames", len(t))
    for j in range(0, len(t), 4000): print("Z MP4", name, t[j:j + 4000], flush=True)
dn = lambda: u.mouse_event(2, 0, 0, 0, 0); up = lambda: u.mouse_event(4, 0, 0, 0, 0)
def slide(a, b, secs, n=40):
    def f():
        for i in range(1, n + 1):
            t = i / n; t = t * t * (3 - 2 * t); u.SetCursorPos(int(a[0] + (b[0] - a[0]) * t), int(a[1] + (b[1] - a[1]) * t)); time.sleep(secs * SLOW / n)
    return f

p, c = begin("v", calendar_links="http://127.0.0.1:8099/a.ics", anim_speed=25, popup_speed=67, center_widgets=["calendar-medium", "clock-small", "batteries-small", "weather-medium"])
openit(8); clear(); time.sleep(6); e = editat(); u.SetCursorPos(*e); time.sleep(1); down(); time.sleep(8); n = nc(); print("Z STAT", n)
key(0x1B); time.sleep(8); u.SetCursorPos(1300, 1040); time.sleep(1)
C_ = cen(n["calendar-medium"]); Wt = cen(n["weather-medium"]); ck = n["clock-small"]; bt = n["batteries-small"]; dn_ = cen(n["done"]); sm = n.get("show calendar-large"); add = cen(n["show calendar-small"])
click_ = lambda: (dn(), time.sleep(.1), up())
wt2 = (Wt[0] - 60, C_[1] - 10)
grip = (ck[2] - 10, ck[1] + 225 + ck[3] - ck[1] - 10)   # the clock is one row lower once the weather is on top
M = [(.2, slide((1300, 1040), e, .5)), (.8, click_),
     (1.9, slide(e, (Wt[0] - 60, Wt[1]), .4)), (2.5, dn), (2.7, slide((Wt[0] - 60, Wt[1]), wt2, .7)), (3.8, up),
     (4.4, slide(wt2, grip, .4)), (5.0, dn), (5.2, slide(grip, (grip[0] + 190, grip[1]), .6)), (6.1, up),
     (6.8, slide((grip[0] + 190, grip[1]), add, .6)), (7.7, dn), (7.9, slide(add, (C_[0] - 90, C_[1] + 215), .8)), (9.1, up),
     (9.8, slide((C_[0] - 90, C_[1] + 215), dn_, .5)), (10.6, click_), (11.0, slide(dn_, (1100, 500), .4))]
rec("edit", M, (0, 0, sw, sh), 12.2); print("Z STAT", saved())
stop(p); logs(r"D:\out\v")
