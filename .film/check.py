# TEMPORARY: a notification swiped and a dock app dragged, far past their windows.
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
def grab(): return ImageGrab.grab((760, 0, 1920, 1080)).convert("RGB")
def sheet(tag, shots):
    w, h = shots[0][1].width // 2, shots[0][1].height // 2
    out = Image.new("RGB", (w * len(shots), h)); d = ImageDraw.Draw(out)
    for i, (note, f) in enumerate(shots):
        out.paste(f.resize((w, h), Image.LANCZOS), (w * i, 0)); d.text((w * i + 6, 6), note, fill=(255, 0, 0))
    send(tag, out)
def down(): u.mouse_event(2, 0, 0, 0, 0)
def up(): u.mouse_event(4, 0, 0, 0, 0)
def glide(a, b, n=20):
    for i in range(1, n + 1): u.SetCursorPos(a[0] + (b[0] - a[0]) * i // n, a[1] + (b[1] - a[1]) * i // n); time.sleep(.016)
    time.sleep(.5)
pins = [{"name": n, "path": "C:\\Windows\\System32\\" + n + ".exe"} for n in ("notepad", "cmd", "charmap", "mspaint", "taskmgr")]
for f in (r"D:\cal.txt", r"D:\dock.txt"):
    if os.path.exists(f): os.remove(f)
for name, more in (("liquid", dict(LOOKS["liquid"], top_bar=False)), ("board", dict(LOOKS["board"], top_bar=False))):
    try:
        p = start("after", pinned=pins, **more)
        time.sleep(3)
        click(spot(r"D:\dock.txt", "clock")); time.sleep(3)
        n = spot(r"D:\cal.txt", "note1"); u.SetCursorPos(*n); time.sleep(.5); shots = [("open", grab())]
        down(); at = n
        for dx in (-250, 60, 120, 400):
            to = (n[0] + dx, n[1]); glide(at, to); at = to; shots.append((f"held {dx}", grab()))
        glide(at, (n[0] + 20, n[1])); up(); time.sleep(1); shots.append(("let go", grab()))
        u.SetCursorPos(*n); time.sleep(.4); down(); glide(n, (n[0] + 180, n[1])); up(); time.sleep(.08); shots.append(("dismissing", grab())); time.sleep(1); shots.append(("gone", grab()))
        sheet(f"note-{name}", shots)
        u.keybd_event(0x1B, 0, 0, 0); u.keybd_event(0x1B, 0, 2, 0); time.sleep(1.5)
        a = spot(r"D:\dock.txt", "app"); shots = []
        u.SetCursorPos(*a); time.sleep(.5); down(); at = a
        for dy in (60, 150, 320, 600):
            to = (a[0], a[1] - dy); glide(at, to); at = to; shots.append((f"app up {dy}", grab()))
        glide(at, a); up(); time.sleep(.5)
        sheet(f"app-{name}", shots)
        stop(p)
    except Exception: traceback.print_exc()
