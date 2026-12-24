from kit import *
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(2); paper()
sw = u.GetSystemMetrics(0); sh = u.GetSystemMetrics(1); print("Z STAT screen", sw, sh)
def quick(): return {l.split("|")[0]: tuple(map(int, l.strip().split("|")[1:])) for l in open(r"D:\quick.txt")}
def cen(r): return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def hit(xy, w=1.2): at(*xy); time.sleep(.3); down(); time.sleep(w)
def grabbed(n, box, k=1): g = ImageGrab.grab(box); send(n, g.resize((g.width * k, g.height * k), Image.LANCZOS))
def settle(n, go, box, secs, cols=6):
    film(n, [(.3, go)], box, secs, cols)
for th in ("dark", "light"):
    out = r"D:\out\m" + th; c = look(th) if th == "dark" else look(th); p = start("after", out, **c); E = dict(os.environ, TEMP=out, TMP=out); time.sleep(8)
    u.SetCursorPos(sw // 2, sh // 2); time.sleep(.6); print("Z STAT", parts())
    r = parts()["Clock"]; 
    for i, m in enumerate((dict(), dict(bar_date=False))):
        conf(**dict(c, **m)); r = parts()["Clock"]; u.SetCursorPos(*cen(r)); time.sleep(.8); grabbed(f"clock{i}-{th}", (r[0] - 20, 0, r[2] + 20, r[3] + 6), 4)
    conf(**c); at(*mid("Clock")); time.sleep(.3); down(); time.sleep(1.5); grabbed("notes-" + th, (sw - 420, 0, sw, sh)); key(0x1B); time.sleep(.8)
    hit(mid("Controls"), 1.5); grabbed("quick-" + th, (sw - 420, 0, sw, sh)); q = quick(); print("Z STAT", q)
    for n in q:
        if n in ("Volume", "Mic") or n.startswith("Bright"):
            l = q[n]; b = (l[0] - 40, l[1] - 45, l[2] + 40, l[3] + 25); a = (l[0] + (l[2] - l[0]) // 2, (l[1] + l[3]) // 2)
            u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.5); g = [ImageGrab.grab(b)]; u.SetCursorPos(a[0] + 40, a[1]); time.sleep(.3); g.append(ImageGrab.grab(b)); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5); g.append(ImageGrab.grab(b)); stack(f"held-{n[:3]}-{th}", [x.resize((x.width * 3, x.height * 3), Image.LANCZOS) for x in g]); break
    pw = cen(q["Power"]); hit(pw); grabbed("power-" + th, (sw - 640, 0, sw, sh)); 
    # Restart's question, never answered with yes: Escape closes it.
    key(0x28); key(0x28); key(0x28); key(0x28); time.sleep(.4); grabbed("power-lit-" + th, (sw - 640, 0, sw, sh)); key(0x1B); time.sleep(.8)
    hit(mid("Controls"), 1.5) if not rect("HarborDockQuick") else None
    q = quick(); n = next((x for x in q if "ower" in x and x != "Power"), None); print("Z STAT mode", n, list(q))
    if n: x = q[n]; hit((x[2] - 14, x[1] + 14)); grabbed("mode-" + th, (sw - 640, 0, sw, sh)); key(0x1B); key(0x1B)
    away(); time.sleep(.6)
    # Settings coming and going.
    box = (sw // 2 - 760, 40, sw // 2 + 760, sh - 60)
    settle("open-" + th, lambda: subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E), box, 3.5)
    settle("close-" + th, lambda: u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0), box, 1.6); print("Z STAT gone", u.FindWindowW("HarborDockSettings", None))
    if th == "light":
        conf(**dict(wid, background_color="system", theme="dark", glass_theme="dark", show_in_recordings=True)); time.sleep(1)
        settle("open-win", lambda: subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E), box, 3.5)
        settle("close-win", lambda: u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0), box, 1.6)
    stop(p); logs(out)
