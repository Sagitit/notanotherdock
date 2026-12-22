# film.py <dock.exe> <outdir>: types into search and films the panel
import base64, io, os, subprocess, sys, threading, time, ctypes as C
from PIL import ImageGrab, Image, ImageChops
u = C.WinDLL("user32"); u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
exe, out = sys.argv[1:3]; os.makedirs(out, exist_ok=True)
u.SetCursorPos(5, 5)
sh = subprocess.run(['powershell', '-c', '(New-Object -ComObject Shell.Application).MinimizeAll()'])
u.GetForegroundWindow.restype = C.c_void_p; time.sleep(1)
b = subprocess.Popen(['notepad.exe']); time.sleep(3); u.MoveWindow(C.c_void_p(u.GetForegroundWindow()), 40, 20, 300, 200, 1)
W, H = u.GetSystemMetrics(0), u.GetSystemMetrics(1); print("screen", W, H)
dock = subprocess.Popen([exe], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST='1')); time.sleep(9)
def aff(h):
    a = C.c_uint(); u.GetWindowDisplayAffinity(C.c_void_p(h), C.byref(a)); return a.value
TOG = 0x8000 + 116; u.FindWindowW.restype = C.c_void_p
def toggle(): u.PostMessageW(C.c_void_p(u.FindWindowW('HarborDockController', None)), TOG, 0, 0)
def state(tag):
    v = []; EP = C.WINFUNCTYPE(C.c_bool, C.c_void_p, C.c_void_p)
    u.EnumWindows(EP(lambda h, _: v.append(h) or True), None)
    for h in v:
        pid = C.c_ulong(); u.GetWindowThreadProcessId(C.c_void_p(h), C.byref(pid))
        if pid.value != dock.pid: continue
        c, t = C.create_unicode_buffer(100), C.create_unicode_buffer(100); u.GetClassNameW(C.c_void_p(h), c, 100); u.GetWindowTextW(C.c_void_p(h), t, 100)
        r = (C.c_long * 4)(); u.GetWindowRect(C.c_void_p(h), r); print("WIN", tag, c.value, repr(t.value), u.IsWindowVisible(C.c_void_p(h)), list(r), 'affinity', aff(h), flush=True)
    import glob
    for f in glob.glob(os.environ["APPDATA"] + "/HarborDock/*.log") + glob.glob(out + "/**/*.log", recursive=True) + glob.glob(os.environ["LOCALAPPDATA"] + "/HarborDock/*.log"): print("LOG", f, open(f, errors="replace").read()[-1500:])
    print("FILES", os.listdir(os.environ["APPDATA"] + "/HarborDock"))
def key(k, *mods):
    for m in mods: u.keybd_event(m, 0, 0, 0)
    u.keybd_event(k, 0, 0, 0); u.keybd_event(k, 0, 2, 0)
    for m in mods: u.keybd_event(m, 0, 2, 0)
box = (0, 0, W, H)
def grab(): return ImageGrab.grab(box).convert("RGB")
def dump(name, img):
    b = io.BytesIO(); img.save(b, "JPEG", quality=62); d = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(d), 4000): print(f"B64 {name} {d[i:i+4000]}")
    sys.stdout.flush()
def film(name, steps, tail=1.6):
    bg = grab(); toggle(); time.sleep(1.2)
    fr, log, stop = [], [], []
    def run():
        t0 = time.time()
        while not stop: fr.append((time.time() - t0, len(log), grab()))
    th = threading.Thread(target=run); th.start(); time.sleep(.15)
    text = ""
    for ch, gap in steps:
        if ch == "<": key(8); text = text[:-1]
        else: key(0x20 if ch == " " else ord(ch.upper())); text += ch
        log.append(text); time.sleep(gap)
    time.sleep(tail); stop.append(1); th.join()
    key(0x1B); time.sleep(.3); key(0x1B); time.sleep(1.2)
    # Top of the panel in every frame: first row that differs from the empty desktop.
    tops = []
    x0, x1 = W // 2 - 60, W // 2 + 60
    for t, n, f in fr:
        d = ImageChops.difference(f.crop((x0, 0, x1, H)), bg.crop((x0, 0, x1, H))).convert("L").point(lambda v: 255 if v > 14 else 0).getbbox()
        tops.append(d[1] if d else H)
    moves = sum(abs(b - a) > 2 for a, b in zip(tops, tops[1:])); travel = sum(abs(b - a) for a, b in zip(tops, tops[1:]))
    print(f"TOPS {name} frames {len(fr)} moving {moves} travel {travel}px: " + " ".join(f"{t:.2f}:{(log[n-1] if n else '')!r}:{y}" for (t, n, _), y in zip(fr, tops)))
    pick = fr[::max(1, len(fr) // 30)][:30]; cw = 620; top = H - 420
    sheet = Image.new("RGB", (cw * 5 // 2, 210 * 6))
    for i, (t, n, f) in enumerate(pick): sheet.paste(f.crop((W // 2 - cw // 2, top, W // 2 + cw // 2, H)).resize((cw // 2, 210)), (i % 5 * (cw // 2), i // 5 * 210))
    dump(name, sheet)
g = .22
state("start"); toggle(); time.sleep(1.2); state("open"); dump("open", grab()); key(0x1B); time.sleep(1)
film("warm", [(c, g) for c in "tak man"])
film("tak", [(c, g) for c in "tak manh<<<<ma"])
film("none", [(c, g) for c in "taskqqq<<<<"])
film("zin", [(c, .3) for c in "zin<<<big ch"])
grab().save(out + "/x.png"); dump("last", grab()); print("alive", dock.poll() is None)
