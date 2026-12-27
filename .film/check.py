# TEMPORARY: the picked row in search, and that the mouse and typing bring no outline up.
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
def key(vk):
    u.keybd_event(vk, 0, 0, 0); time.sleep(.03); u.keybd_event(vk, 0, 2, 0); time.sleep(.2)
def grab(box=(460, 330, 1460, 1080)): return ImageGrab.grab(box).convert("RGB")
def sheet(tag, shots):
    w, h = shots[0][1].width // 2, shots[0][1].height // 2
    out = Image.new("RGB", (w * len(shots), h)); d = ImageDraw.Draw(out)
    for i, (note, f) in enumerate(shots):
        out.paste(f.resize((w, h), Image.LANCZOS), (w * i, 0)); d.text((w * i + 6, 6), note, fill=(255, 0, 0))
    send(tag, out)
pins = [{"name": n, "path": "C:\\Windows\\System32\\" + n + ".exe"} for n in ("notepad", "cmd", "charmap", "mspaint", "taskmgr", "write", "cleanmgr", "control")]
for name, look in LOOKS.items():
    for theme in ("dark", "light"):
        try:
            p = start("after", pinned=pins, **dict(look, theme=theme, glass_theme=theme))
            click((1716, 16)); time.sleep(1.2)
            for c in "c": key(ord(c.upper()))
            time.sleep(1.2); a = grab()
            key(0x28); key(0x28); time.sleep(.6); b = grab()
            sheet(f"search-{name}-{theme}", [("typed", a), ("arrowed down twice", b)])
            key(0x1B); key(0x1B); time.sleep(1); stop(p)
        except Exception: traceback.print_exc()
try:
    p = start("after", pinned=pins, **LOOKS["liquid"])
    click((1716, 16)); time.sleep(1.2); key(ord("C")); key(0x1B); key(0x1B); time.sleep(1.2)
    a = grab((0, 0, 1920, 1080))
    click(spot(r"D:\bar.txt", "controls")); time.sleep(2); key(ord("A")); key(0x10); time.sleep(.5); b = grab((0, 0, 1920, 1080))
    key(0x28); time.sleep(.6); c = grab((0, 0, 1920, 1080))
    sheet("elsewhere", [("search closed after typing", a), ("controls by mouse, letters typed", b), ("then an arrow: outline expected", c)])
    stop(p)
except Exception: traceback.print_exc()
