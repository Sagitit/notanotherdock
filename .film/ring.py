# TEMPORARY: what shows while search opens again after typing.
import base64, ctypes as C, io, json, math, os, subprocess, time
from PIL import Image, ImageDraw, ImageGrab
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
def key(vk):
    u.keybd_event(vk, 0, 0, 0); time.sleep(.03); u.keybd_event(vk, 0, 2, 0); time.sleep(.12)
def opens():
    u.keybd_event(0x11, 0, 0, 0); u.keybd_event(0x20, 0, 0, 0); time.sleep(.03); u.keybd_event(0x20, 0, 2, 0); u.keybd_event(0x11, 0, 2, 0)
def shoot(tag):
    frames = []; t0 = time.time()
    opens()
    while time.time() - t0 < 2.6:
        frames.append((int((time.time() - t0) * 1000), ImageGrab.grab().resize((640, 360), Image.BICUBIC)))
        time.sleep(.05)
    kept, last = [], None
    for ms, f in frames:
        b = f.tobytes()
        if b != last: kept.append((ms, f)); last = b
    kept = kept[:24]
    sheet = Image.new("RGB", (640 * 4, 360 * ((len(kept) + 3) // 4) or 360))
    d = ImageDraw.Draw(sheet)
    for i, (ms, f) in enumerate(kept):
        x, y = 640 * (i % 4), 360 * (i // 4); sheet.paste(f, (x, y)); d.text((x + 8, y + 24), f"{ms} ms", fill=(255, 0, 0))
    send(tag, sheet)
for which in ("before", "after"):
    for look in ("liquid", "board"):
        p = start(which, top_bar=True, search_shortcut="ctrl_space", **LOOKS[look])
        shoot(f"{which}-{look}-1first")
        time.sleep(1); key(0x41); key(0x53); time.sleep(.8); key(0x1B); key(0x1B); time.sleep(1.5)
        shoot(f"{which}-{look}-2again")
        time.sleep(1); key(0x1B); time.sleep(1)
        stop(p)
