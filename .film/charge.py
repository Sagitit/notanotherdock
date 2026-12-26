from kit import *
out = r"D:\out\charge"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
def animations(on): u.SystemParametersInfoW(0x1043, 0, H(1 if on else 0), 0)
animations(True)
off = {k: False for k in wid if isinstance(wid[k], bool)}
FOUR = "MX mouse:46:1,Keychron keyboard:61:0,Arctis headset:12:0,DualSense:88:1"
def cfg(look, theme, **k):
    m = dict(background_color="liquid", liquid_widgets=look, liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    return dict(wid, **dict(dict(off, battery_hub=True), **dict(m, glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:3], **k)))
def run(devs, **c):
    os.environ["DEVS"] = devs
    p = start("after", out, **c); time.sleep(3)
    for i in range(10): u.SetCursorPos(700 + 50 * i, 1035); time.sleep(.05)
    time.sleep(.5); u.SetCursorPos(300, 300); time.sleep(1.5)
    return p, parts()["Battery"]
def frames(r, n=6, gap=.17):
    box = (r[0] - 8, r[1], r[2] + 8, r[3]); v = []
    for i in range(n): v.append(ImageGrab.grab(box)); time.sleep(gap)
    return v
def row(v):
    im = Image.new("RGB", (sum(i.width + 8 for i in v), max(i.height for i in v)), (255, 0, 255)); x = 0
    for i in v: im.paste(i, (x, 0)); x += i.width + 8
    return im
def moved(v): return sum(ImageChops.difference(a, b).crop((12, 4, a.width - 12, a.height - 4)).getbbox() is not None for a, b in zip(v, v[1:]))
for theme in ("dark", "light"):
    for look in ("color", "glass", "board", "tiles", "flyouts"):
        rows = []
        for devs in ("MX mouse:46:1", FOUR):
            p, r = run(devs, **cfg(look, theme)); v = frames(r); rows.append(row(v)); print("Z STAT", theme, look, devs[:12], r, "moved", moved(v)); stop(p)
        stack(f"{theme}-{look}", rows)
# Faisal's case: mouse and keyboard on the board, neither charging. Then near full, full, and everything that stills it.
REST = "MX mouse:73:0,Keychron keyboard:89:0"
for name, devs, more, anim in (("rest", REST, {}, True), ("near", "MX mouse:92:1,DualSense:100:1", {}, True), ("switch-off", FOUR, dict(battery_motion=False), True), ("windows-off", FOUR, {}, False)):
    animations(anim)
    for look in ("board", "color"):
        p, r = run(devs, **cfg(look, "dark", **more)); v = frames(r, 6, .3); print("Z STAT", name, look, "moved", moved(v)); stack(f"{name}-{look}", [row(v)]); stop(p)
animations(True)
# What it costs: processor seconds of the dock and of the desktop's compositor over 30 s, at rest.
k.GetProcessTimes.argtypes = [H] + [C.POINTER(C.c_ulonglong)] * 4
def cpu(p):
    t = [C.c_ulonglong() for _ in range(4)]; k.GetProcessTimes(H(int(p._handle)), *map(C.byref, t)); return (t[2].value + t[3].value) / 1e7
def dwm_cpu(): return float(subprocess.run(["powershell", "-NoProfile", "-c", "(Get-Process dwm | Measure-Object CPU -Sum).Sum"], capture_output=True, text=True).stdout.strip() or 0)
print("Z STAT cores", os.cpu_count())
for look in ("board", "color"):
    for name, devs in (("rest", REST), ("charging", FOUR)):
        for motion in (False, True, False, True):
            p, r = run(devs, **cfg(look, "dark", battery_motion=motion)); time.sleep(5)
            a, d, t = cpu(p), dwm_cpu(), time.time(); time.sleep(30); s = time.time() - t
            print("Z STAT cpu", look, name, "motion" if motion else "still", "dock %.2f%%" % ((cpu(p) - a) / s * 100), "dwm %.2f%%" % ((dwm_cpu() - d) / s * 100), flush=True); stop(p)
logs(out)
