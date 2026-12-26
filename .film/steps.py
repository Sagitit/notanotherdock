exec(open(".film/shots.py").read())
import shutil, statistics
times = os.environ["TEMP"] + r"\times.txt"; parts = os.environ["TEMP"] + r"\parts.txt"
u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 3)
def mark(n): open(times, "a").write("== " + n + "\n")
def start(kind, w, h, fresh=True):
    resolution(w, h); os.makedirs(cfgd, exist_ok=True)
    json.dump(dict(background_color=kind, theme="dark", glass_theme="dark", hide_taskbar=True, smart_hide=False, auto_hide=False, top_bar=False), open(cfgd + r"\config.json", "w"))
    open(cfgd + r"\run-without-installing.txt", "w").write(exe); open(cfgd + r"\setup-done", "w").write("1")
    if fresh: shutil.rmtree(store, ignore_errors=True)
    p = subprocess.Popen([exe, "--settings"]); time.sleep(9); return p
def end(p): print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
def measure(tag):
    global exe
    exe = os.path.abspath(tag + ".exe")
    if os.path.exists(times): os.remove(times)
    p = start("liquid", 1920, 1080)
    mark("open+load"); click(100, 149, 10)
    l, t = window()[:2]
    mark("hover")
    for i in range(60): u.SetCursorPos(l + 280 + (i % 12) * 58, t + 420 + (i // 12) * 45); time.sleep(.06)
    mark("scroll+load"); 
    for _ in range(40): wheel(1, 0.08)
    mark("scroll");
    for _ in range(40): wheel(-1, 0.03)
    for _ in range(40): wheel(1, 0.03)
    wheel(-45)
    mark("pick"); click(500, 580, 1.5); click(660, 580, 1.5); click(820, 580, 1.5)
    end(p)
    sec, rows = None, {}
    for line in open(times):
        if line.startswith("=="): sec = line[3:].strip()
        elif sec:
            n, v = line.split(); rows.setdefault((sec, n), []).append(float(v))
    for (sec, n), v in rows.items():
        v.sort(); print(f"TIME {tag} {sec:12} {n:6} n={len(v):4} median={statistics.median(v):6.2f} p95={v[int(len(v)*.95)]:6.2f} max={v[-1]:7.2f} total={sum(v):7.0f}", flush=True)
def part(k):
    for line in open(parts):
        a = line.split()
        if int(a[0]) == k: return int(a[1]), int(a[2])
    raise SystemExit(f"no part {k}: " + open(parts).read())
def go(k, wait=1.2): click(*part(k), wait)
def paper_shot(name): desk(name)
def desk(name):
    u.ShowWindow(C.c_void_p(u.FindWindowW("HarborDockSettings", None)), 0); time.sleep(2.5); send(name, ImageGrab.grab().resize((640, 512)))
    u.ShowWindow(C.c_void_p(u.FindWindowW("HarborDockSettings", None)), 5); time.sleep(1.5)
def strip(name, k):
    l, t = window()[:2]; x, y = part(k); u.SetCursorPos(l + x, t + y); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
    frames = []
    for i in range(5): frames.append(ImageGrab.grab((l + 250, t + 80, l + 1010, t + 420)).resize((380, 170))); time.sleep(.03)
    time.sleep(1); frames.append(ImageGrab.grab((l + 250, t + 80, l + 1010, t + 420)).resize((380, 170)))
    img = Image.new("RGB", (1140, 340))
    for i, f in enumerate(frames): img.paste(f, ((i % 3) * 380, (i // 3) * 170))
    send(name, img)
measure("before"); measure("after")
# One screen: Fit and Center, on a screen that isn't the picture's shape.
exe = os.path.abspath("after.exe")
p = start("liquid", 1280, 1024); click(100, 149, 9); shot("one-1")
go(51, .8); shot("one-2-fit"); go(100, 12); desk("one-3-desk-fit")
go(53, .8); go(100, 6); desk("one-4-desk-center"); files(); end(p)
# Two made-up screens: the switch on its way, both, across.
os.environ["FAKE_SCREENS"] = "1"
for kind in ("liquid", "system"):
    p = start(kind, 1920, 1080, fresh=False); click(100, 149 if kind == "liquid" else 194, 9); shot(kind + "-1-tall")
    strip(kind + "-2-switch", 1); strip(kind + "-3-both", 2); go(54, 1.5); shot(kind + "-4-across"); go(51, 1.5); shot(kind + "-5-both-fit"); end(p)
