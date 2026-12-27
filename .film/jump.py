# TEMPORARY: the dock while its icon size and magnification change, picture by picture, before and after.
exec(open(r".film\glass.py").read().split("# (The last:")[0])
exec("def names(h):" + open(r".film\cc.py").read().split("def names(h):")[1].split("BOX = ")[0])
Image.new("RGB", (1920, 1080), (120, 120, 126)).save(r"D:\flat.bmp")
cfgf = cfgd + r"\config.json"
PLACES = {"bottom": (300, 820, 1620, 1080), "left": (0, 130, 260, 950), "right": (1660, 130, 1920, 950)}
def box_of(f, wall): return ImageChops.difference(f, wall).convert("L").point(lambda v: 255 if v > 30 else 0).getbbox()
def look(name, t0, fr, wall):
    uniq = []
    for tm, f in fr:
        if not uniq or ImageChops.difference(f, uniq[-1][1]).getbbox(): uniq.append((tm, f))
    seq = [box_of(f, wall) for _, f in uniq]
    a, b = seq[0], seq[-1]
    # A picture is wrong if the dock reaches, on any side, past where it starts and where it ends up.
    odd = [i for i, s in enumerate(seq) if s is None or any(s[k] < min(a[k], b[k]) - 3 or s[k] > max(a[k], b[k]) + 3 for k in range(4))
           or (s[2] - s[0]) * (s[3] - s[1]) < .9 * min((x[2] - x[0]) * (x[3] - x[1]) for x in (a, b))]
    print("Z STAT", name, "pictures", len(uniq), "of", len(fr), "start", a, "end", b, "ODD", [(i, seq[i]) for i in odd][:8], flush=True)
    keep = uniq if len(uniq) <= 16 else [uniq[0]] + [uniq[i] for i in sorted(set(odd[:8]))] + uniq[1:14]
    keep = sorted({id(f): (tm, f) for tm, f in keep + [uniq[-1]]}.values(), key=lambda x: x[0])[:18]
    w, h = keep[0][1].size
    cols = 3 if w > h else 9
    sheet = Image.new("RGB", (cols * (w + 6), ((len(keep) + cols - 1) // cols) * (h + 6)), (255, 0, 255))
    for i, (_, f) in enumerate(keep): sheet.paste(f, ((i % cols) * (w + 6), (i // cols) * (h + 6)))
    send(name, sheet.resize((sheet.width // 2, sheet.height // 2)))
STEPS = [("bigger", dict(icon_size=60.0)), ("smaller", dict(icon_size=40.0)), ("magup", dict(icon_size=40.0, magnification=1.7)), ("magdown", dict(icon_size=40.0, magnification=1.1))]
for which in ("before", "full"):
    for edge, box in PLACES.items():
        u.SystemParametersInfoW(20, 0, r"D:\flat.bmp", 3); time.sleep(1.5)
        wall = ImageGrab.grab(box).convert("RGB")
        state = dict(dock_edge=edge, move_hint_seen=True, top_bar=False, icon_size=46.0, magnification=1.25)
        p = start(which, rf"D:\out\{which}-{edge}", **opts(**state)); u.SetCursorPos(960, 300); time.sleep(3)
        for step, change in STEPS:
            state.update(change)
            t0, fr = film(box, lambda: json.dump(dict(base, **opts(**state)), open(cfgf, "w")), 2.5)
            look(f"{which}-{edge}-{step}", t0, fr, wall); time.sleep(1)
        stop(p)
    # The Settings slider: the icon size dragged by hand.
    wall = None; u.SystemParametersInfoW(20, 0, r"D:\flat.bmp", 3); time.sleep(1.5)
    box = (300, 900, 1620, 1080); wall = ImageGrab.grab(box).convert("RGB")
    state = dict(dock_edge="bottom", move_hint_seen=True, top_bar=False, icon_size=46.0, magnification=1.25)
    p = start(which, rf"D:\out\{which}-slider", **opts(**state))
    subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=rf"D:\out\{which}-slider", TMP=rf"D:\out\{which}-slider", HARBOR_LIQUID_TEST="1"))
    h = None
    for _ in range(40):
        h = u.FindWindowW("HarborDockSettings", None)
        if h and u.IsWindowVisible(H(h)): break
        time.sleep(.25)
    time.sleep(2.5)
    def find(word):
        got = [x for x in names(h) if x[0].lower().startswith(word.lower()) and x[3] > 4 and x[4] > 4]
        print("UIA", word, got[:3]); return got[0] if got else None
    def click(x, y): u.SetCursorPos(int(x), int(y)); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.2)
    tab = find("Icons")
    if tab: click(tab[1] + tab[3] / 2, tab[2] + tab[4] / 2)
    row = find("Icon size")
    if row:
        y = row[2] + row[4] / 2
        def drag():
            u.SetCursorPos(int(row[1] + row[3] * .3), int(y)); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0)
            for k in range(1, 11): u.SetCursorPos(int(row[1] + row[3] * (.3 + .06 * k)), int(y)); time.sleep(.12)
            u.mouse_event(4, 0, 0, 0, 0)
        t0, fr = film(box, drag, 3.0)
        look(f"{which}-slider", t0, fr, wall)
        send(f"{which}-settings", ImageGrab.grab().convert("RGB").resize((960, 540)))
    u.SendMessageW(H(h), 0x10, 0, 0); time.sleep(1)
    stop(p)
