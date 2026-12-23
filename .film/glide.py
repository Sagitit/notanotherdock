from kit import *
out = r"D:\out\glide"; p = start("after", out, **look()); time.sleep(6)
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
        if ImageChops.difference(f[1], keep[-1][1]).point(lambda v: 255 if v > 24 else 0).getbbox(): keep.append(f)
    keep = keep[::every][:30]; w, h = keep[0][1].width * 6 // 10, keep[0][1].height * 6 // 10
    sh = Image.new("RGB", (cols * (w + 4), -(-len(keep) // cols) * (h + 4))); d = ImageDraw.Draw(sh)
    for i, (t, g) in enumerate(keep): x, y = i % cols * (w + 4), i // cols * (h + 4); sh.paste(g.resize((w, h), Image.LANCZOS), (x, y)); d.text((x + 4, y + h - 14), f"{t * 1000:.0f}", fill=(255, 0, 0))
    send(name, sh)
ps = parts(); print("Z STAT parts", ps)
ws = sorted([n for n in ps if n.startswith("Widget")], key=lambda n: ps[n][0]); print("Z STAT", ws)
to = lambda n: (lambda: u.SetCursorPos(*mid(n)))
click = lambda: (u.mouse_event(2, 0, 0, 0, 0), u.mouse_event(4, 0, 0, 0, 0))
L = max(0, ps[ws[0]][0] - 260); B = (L, 0, min(1920, ps[ws[-1]][2] + 200), 560)
at(*mid(ws[0])); film("open", [(.15, click)], (L, 0, L + 700, 560), .9)
time.sleep(1)
film("step", [(.1, to(ws[1])), (.8, to(ws[2]))], B, 1.5, 4)
film("run", [(.1 + .09 * i, to(n)) for i, n in enumerate(ws[3:] + ws[::-1][1:])], B, 2.2, 4)
time.sleep(1.5); pic("rest", B)
film("titles", [(.1, to("Dock")), (.6, to("App")), (1.0, to("Windows")), (1.4, to(ws[0]))], (0, 0, 1500, 560), 2.2, 4)
film("network", [(.1, to("Network"))], (1100, 0, 1920, 560), .9, 4)
time.sleep(3); pic("network-rest", (1300, 0, 1920, 400))
film("close", [(.1, lambda: (u.SetCursorPos(300, 700), click()))], (1100, 0, 1920, 560), .7, 4)
x, y = mid("Controls"); u.SetCursorPos(x, y); time.sleep(.4); film("quick", [(.1, click)], (1300, 0, 1920, 760), .8, 5); away()
at(820, 1040); right(); pic("dock-icon-menu", (560, 560, 1180, 1080)); away()
stop(p); logs(out)
