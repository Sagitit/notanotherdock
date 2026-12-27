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

# The wallpaper first, the old version before the new: the new one changes how the desktop draws.
class DD(C.Structure):
    _fields_ = [("cb", C.c_uint), ("name", C.c_wchar * 32), ("string", C.c_wchar * 128), ("flags", C.c_uint), ("id", C.c_wchar * 128), ("key", C.c_wchar * 128)]
a = DD(); a.cb = C.sizeof(DD); u.EnumDisplayDevicesW(None, 0, C.byref(a), 0)
m = DD(); m.cb = C.sizeof(DD); u.EnumDisplayDevicesW(a.name, 0, C.byref(m), 1); monitor = m.id
print("MONITOR", monitor, flush=True)
walls = os.environ["LOCALAPPDATA"] + r"\HarborDock\wallpapers"
def light(v):
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    for n in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(k, n, 0, winreg.REG_DWORD, v)
    u.SendMessageTimeoutW(H(0xFFFF), 0x1A, H(0), "ImmersiveColorSet", 2, 1000, None)
def wallpaper(which):
    for d in ("own", "applied"): os.makedirs(walls + "\\" + d, exist_ok=True)
    for f in os.listdir(walls + r"\applied"): os.remove(walls + r"\applied" + "\\" + f)
    red, blue = Image.new("RGB", (1920, 1080), (200, 40, 40)), Image.new("RGB", (1920, 1080), (30, 60, 200))
    red.save(walls + r"\own\own-check", "TIFF", save_all=True, append_images=[blue])
    first = walls + r"\applied\own-check-first.png"; red.save(first)
    light(1); u.SystemParametersInfoW(20, 0, first, 3); time.sleep(2)
    json.dump({"own": [{"id": "own-check", "name": "check", "size": [1920, 1080], "plan": {"looks": {"light": 0, "dark": 1}}}],
               "screens": {monitor: {"id": "own-check", "frame": 0}}}, open(walls + r"\state.json", "w"))
    p = start(which, show_in_recordings=True)
    for n, v in enumerate((0, 1, 0)):
        seen, t0 = [], time.time(); light(v)
        while time.time() - t0 < 5:
            px = ImageGrab.grab((1300, 300, 1301, 301)).getpixel((0, 0))[:3]
            if not seen or px != seen[-1][1]: seen.append((int((time.time() - t0) * 1000), px))
        print("FADE", which, n, "steps", len(seen), seen[:4], "...", seen[-3:], flush=True)
    stop(p)
    print("STATE_JSON", open(walls + r"\state.json").read()[:600])
    for f in os.listdir(walls + r"\applied"): print("APPLIED", f)
for which in ("before", "after"):
    try: wallpaper(which)
    except Exception: traceback.print_exc()
os.remove(walls + r"\state.json"); light(0); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)

for which in ("before", "after"):
    try:
        p = start(which, search_shortcut="ctrl_space", **LOOKS["liquid"])
        u.SetCursorPos(1716, 500); time.sleep(1)
        bg = ImageGrab.grab(BOX).convert("RGB")
        for name, way in (("mouse", by_mouse), ("shortcut", by_shortcut), ("post", by_post)):
            way(); time.sleep(1.5); state(p, f"{which} {name}"); send(f"{which}-{name}-open", ImageGrab.grab().convert("RGB").resize((960, 540)))
            seen = u.GetForegroundWindow(); shut()
        film(f"{which}-1type", lambda n: (by_mouse(), time.sleep(1.5), typing(n)), 3, bg); state(p, which + " typed"); shut()
        film(f"{which}-2again", lambda n: by_mouse(), 2.5, bg); state(p, which + " again")
        film(f"{which}-3keys", lambda n: (key(0x28), time.sleep(.5), key(0x28)), 1, bg); shut()
        stop(p)
    except Exception: traceback.print_exc()
