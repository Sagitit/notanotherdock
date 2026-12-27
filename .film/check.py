# TEMPORARY: search opening, typing and closing; and a changing wallpaper turned by the dock.
import base64, ctypes as C, io, json, math, os, subprocess, threading, time, traceback, winreg
from PIL import Image, ImageChops, ImageDraw, ImageGrab
src = open(r".film\resize.py").read()
exec(src[:src.index("def pull(")])
u.FindWindowW.restype = H; u.GetForegroundWindow.restype = H
def cls(h):
    b = C.create_unicode_buffer(100); u.GetClassNameW(H(h), b, 100); return b.value
def state(p, tag):
    found = []
    def one(h, _):
        pid = C.c_ulong(); u.GetWindowThreadProcessId(H(h), C.byref(pid))
        if pid.value == p.pid and u.IsWindowVisible(H(h)):
            r = (C.c_long * 4)(); a = C.c_uint(); u.GetWindowRect(H(h), r); u.GetWindowDisplayAffinity(H(h), C.byref(a)); found.append((cls(h), list(r), a.value))
        return True
    u.EnumWindows(EP(one), None)
    front = u.GetForegroundWindow()
    print("STATE", tag, "front", front and cls(front), found, flush=True)
def key(vk):
    u.keybd_event(vk, 0, 0, 0); time.sleep(.03); u.keybd_event(vk, 0, 2, 0)
def by_mouse(): click((1716, 16))
def by_shortcut():
    u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0)
def by_post(): u.PostMessageW(H(u.FindWindowW("HarborDockController", None)), 0x8000 + 116, 0, 0)
BOX = (480, 300, 1440, 1080)
def sheet(tag, frames):
    kept, last = [], None
    for ms, note, f in frames:
        b = f.tobytes()
        if b != last: kept.append((ms, note, f)); last = b
    if len(kept) > 20: kept = [kept[i * (len(kept) - 1) // 19] for i in range(20)]
    w, h = (BOX[2] - BOX[0]) // 2, (BOX[3] - BOX[1]) // 2
    out = Image.new("RGB", (w * 5, h * ((len(kept) + 4) // 5 or 1))); d = ImageDraw.Draw(out)
    for i, (ms, note, f) in enumerate(kept):
        x, y = w * (i % 5), h * (i // 5); out.paste(f.resize((w, h)), (x, y)); d.text((x + 6, y + 6), f"{ms} {note}", fill=(255, 0, 0))
    send(tag, out)
def film(tag, do, seconds, bg):
    frames, note, stop, t0 = [], [""], [], time.time()
    def run():
        while not stop: frames.append((int((time.time() - t0) * 1000), note[0], ImageGrab.grab(BOX).convert("RGB"))); time.sleep(.01)
    th = threading.Thread(target=run); th.start(); time.sleep(.2)
    do(note); time.sleep(seconds); stop.append(1); th.join()
    mid = (330, 0, 630, BOX[3] - BOX[1]); tops, last = [], None
    for ms, n, f in frames:
        b = ImageChops.difference(f.crop(mid), bg.crop(mid)).convert("L").point(lambda v: 255 if v > 18 else 0).getbbox()
        t = BOX[1] + (b[1] if b else mid[3])
        if last is None or abs(t - last) > 3: tops.append(f"{ms}:{n}:{t}"); last = t
    print("TOPS", tag, " ".join(tops), flush=True)
    sheet(tag, frames)
def typing(note):
    for c in "asdasda": key(ord(c.upper())); note[0] += c; time.sleep(.18)
def shut():
    key(0x1B); time.sleep(.4); key(0x1B); time.sleep(1.5)

def letters(text, note):
    for c in text: key(ord(c.upper())); note[0] += c; time.sleep(.18)
def clear():
    u.keybd_event(0x11, 0, 0, 0); key(0x41); u.keybd_event(0x11, 0, 2, 0); key(0x08)
pins = [{"name": n, "path": "C:\\Windows\\System32\\" + n + ".exe"} for n in ("notepad", "cmd", "charmap", "mspaint", "taskmgr", "write", "cleanmgr", "control")]
for which in ("before", "after"):
    try:
        p = start(which, pinned=pins, **LOOKS["liquid"])
        u.SetCursorPos(1716, 500); time.sleep(1)
        bg = ImageGrab.grab(BOX).convert("RGB")
        film(f"{which}-1set", lambda n: (by_mouse(), time.sleep(1.2), letters("set", n)), 1.2, bg); state(p, which + " set")
        film(f"{which}-2arrows", lambda n: (key(0x28), n.__setitem__(0, "down"), time.sleep(.6), key(0x28), n.__setitem__(0, "down2")), 1, bg)
        clear(); shut()
        film(f"{which}-3again", lambda n: by_mouse(), 2.5, bg); state(p, which + " again")
        film(f"{which}-4nothing", lambda n: letters("asdasda", n), 3, bg)
        shut()
        stop(p)
    except Exception: traceback.print_exc()
