# TEMPORARY: photographs the dock's own notification pop-ups.
import ctypes as C, io, json, os, subprocess, sys, time, traceback, winreg
from PIL import Image, ImageGrab
import numpy as np, psutil
u = C.WinDLL("user32"); H = C.c_void_p; u.SetProcessDpiAwarenessContext(H(-4))
class DM(C.Structure):
    _fields_ = [("name", C.c_wchar * 32), ("v", C.c_ushort * 4), ("fields", C.c_uint), ("u", C.c_int * 4), ("c", C.c_short * 5), ("form", C.c_wchar * 32), ("lp", C.c_ushort), ("bpp", C.c_uint), ("w", C.c_uint), ("h", C.c_uint), ("rest", C.c_uint * 10)]
dm = DM(); dm.v[2] = C.sizeof(DM); u.EnumDisplaySettingsW(None, -1, C.byref(dm)); dm.w, dm.h, dm.fields = 1920, 1080, 0x180000; u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(1)
u.SystemParametersInfoW(0x1043, 0, H(1), 3)
class R(C.Structure): _fields_ = [(k, C.c_int) for k in "ltrb"]
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def cls(h): b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200); return b.value
def every(f):
    u.EnumWindows(EP(lambda h, _: (f(h), True)[1]), None)
def hide(h):
    if "CASCADIA" in cls(h) or "Console" in cls(h) or cls(h) == "#32770": u.ShowWindow(H(h), 0)
every(hide)
yy, xx = np.mgrid[:1080, :1920].astype("float32")
k = np.sin(xx / 90 + np.sin(yy / 130) * 2) * .5 + .5; d = np.exp(-(((xx - 1700) / 260) ** 2 + ((yy - 300) / 220) ** 2))
exe, looks = sys.argv[1], sys.argv[2:]
def put(name, im):
    os.makedirs(r"D:\pics", exist_ok=True); im.convert("RGB").save(rf"D:\pics\{name}.jpg", quality=90)
def move(x, y): u.SetCursorPos(int(x), int(y)); u.mouse_event(1, 1, 0, 0, 0); u.mouse_event(1, -1, 0, 0, 0)
def pops():
    o = []
    def f(h):
        if cls(h) == "HarborDockPopup" and u.IsWindowVisible(H(h)):
            r = R(); u.GetWindowRect(H(h), C.byref(r)); o.append((r.l + 12, r.t + 12, r.r - 12, r.b - 12))
    every(f); return sorted(o, key=lambda r: r[1])
def until(f, secs=8):
    t = time.time()
    while time.time() - t < secs:
        if f(): return round((time.time() - t) * 1000)
        time.sleep(.005)
    return None
N = ["1\tMicrosoft Edge\tMSEdge\tNew chat with Lina Haddad\t",
     "2\tCalendar\tMicrosoft.Windows.Explorer\tTeam call in 15 minutes\tRoom 2",
     "3\tMail\tMicrosoft.Windows.ControlPanel\tOmar sent you the photos\tHere are all of them from the weekend, tell me which ones you would like to have printed and how large they should be",
     "4\tNo Icon App\t\tA made-up notification with a title far too long for one line\tShort words"]
def write(n): open(r"D:\fake.tmp", "w", encoding="utf-8").write("\n".join(N[i - 1] for i in n)); os.replace(r"D:\fake.tmp", r"D:\fake.txt"); os.utime(r"D:\fake.txt")
cfgd = os.environ["APPDATA"] + r"\HarborDock"; os.makedirs(cfgd, exist_ok=True)
base = json.load(open(r".film\config.json"))
def start(look, on=True):
    kind, tone, *more = look.split("-"); light = tone == "light"
    a = np.stack([60 + 120 * k + 60 * d, 60 + 50 * k + 90 * d, 150 - 60 * k + 40 * d], -1) + (60 if light else 0)
    Image.fromarray(a.clip(0, 255).astype("uint8")).save(r"D:\wall.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
    key = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    for v in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(key, v, 0, winreg.REG_DWORD, int(light))
    winreg.SetValueEx(key, "EnableTransparency", 0, winreg.REG_DWORD, 1)
    c = dict(base, window_previews=False, glass_theme="light" if light else "dark", theme="light" if light else "dark", show_in_recordings=True, move_hint_seen=True, own_popups=on,
             background_color="liquid" if kind == "liquid" else kind, language="ar" if "ar" in more else "en", dock_edge="right" if "right" in more else "bottom")
    json.dump(c, open(cfgd + r"\config.json", "w", encoding="utf-8"))
    open(cfgd + r"\run-without-installing.txt", "w").write(os.path.abspath(exe)); open(cfgd + r"\setup-done", "w").write("1")
    return subprocess.Popen([exe])
def cpu(p, secs): q = psutil.Process(p.pid); q.cpu_percent(None); time.sleep(secs); return q.cpu_percent(None)
def film(look):
    write([]); move(900, 500); p = start(look); time.sleep(13); up = not look.startswith("liquid"); ar = "-ar" in look
    box = (0 if ar else 1400, 640 if up else 0, 520 if ar else 1920, 1080 if up else 440)
    grab = lambda: ImageGrab.grab(box)
    try:
        write([1]); ms = until(pops); frames = []; t0 = time.time()
        while time.time() - t0 < .45: frames.append((round((time.time() - t0) * 1000), grab()))
        time.sleep(.6); print(look, "shown after ms", ms, pops(), "frames", len(frames), flush=True); put(look + "-1", grab())
        pick = [frames[int(i * (len(frames) - 1) / 7)] for i in range(8)]; strip = Image.new("RGB", (4 * 260, 2 * 220))
        for i, (t, f) in enumerate(pick): strip.paste(f.resize((260, 220)), (i % 4 * 260, i // 4 * 220))
        put(look + "-coming", strip); print("  times", [t for t, _ in pick])
        write([1, 2, 3]); time.sleep(1.6); put(look + "-3", grab()); r = pops(); print("  three", r, flush=True)
        x = (lambda a: a[0] + 20) if ar else (lambda a: a[2] - 20)
        move(x(r[0]), r[0][1] + 20); time.sleep(.3); put(look + "-hover", grab())
        u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.6); print("  after x:", pops(), flush=True); put(look + "-closed-one", grab())
        r = pops(); q = r[0]; cx, cy = (q[0] + q[2]) // 2, (q[1] + q[3]) // 2; out = -1 if ar else 1
        move(cx, cy); time.sleep(.15); u.mouse_event(2, 0, 0, 0, 0)
        for i in range(12): move(cx + out * i * 5, cy); time.sleep(.012)
        put(look + "-pulled", grab()); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5); print("  pulled 55, back:", pops())
        move(cx, cy); time.sleep(.1); u.mouse_event(2, 0, 0, 0, 0)
        for i in range(12): move(cx + out * i * 10, cy); time.sleep(.012)
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5); print("  pulled 110, gone:", pops(), flush=True); move(900, 500)
        write([1, 2, 3, 4]); time.sleep(1.2); put(look + "-4", grab()); print("  with a fourth", pops()); print("  all gone after ms", until(lambda: not pops(), 12), flush=True)
    except Exception: traceback.print_exc()
    print("  alive", p.poll() is None, flush=True); p.kill(); p.wait()
def real():
    ps = r'''[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime];[void][Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]
$n=[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe')
while($l=[Console]::In.ReadLine()){$x=New-Object Windows.Data.Xml.Dom.XmlDocument;$x.LoadXml("<toast><visual><binding template='ToastGeneric'><text>Test $l</text><text>A line of made-up text</text></binding></visual></toast>");$n.Show([Windows.UI.Notifications.ToastNotification]::new($x));[Console]::Out.WriteLine("sent $l "+$n.Setting)}'''
    wal = os.environ["LOCALAPPDATA"] + r"\Microsoft\Windows\Notifications\wpndatabase.db-wal"
    s = subprocess.Popen(["powershell", "-NoProfile", "-Command", ps], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    def send(i): s.stdin.write(f"{i}\n"); s.stdin.flush(); return s.stdout.readline().strip()
    print(send(0), flush=True); time.sleep(2)
    for on in (False, True):
        p = start("acrylic-dark", on); time.sleep(14); print("own_popups", on, "cpu % of a core at rest", cpu(p, 8), flush=True)
        if on:
            for i in range(1, 6):
                n = len(pops()); said = send(i); ms = until(lambda: len(pops()) > n); print(said, "popped up after ms", ms, flush=True)
                if i == 1: time.sleep(.7); put("real", ImageGrab.grab((1400, 640, 1920, 1080)))
                until(lambda: not pops(), 9); time.sleep(.13 * i)
            m = []; t = time.time()
            while time.time() - t < 6:
                v = os.stat(wal).st_mtime if os.path.exists(wal) else None
                if not m or m[-1] != v: m.append(v)
                time.sleep(.05)
            print("record written at rest, times:", len(m) - 1, "exists", os.path.exists(wal))
        print("alive", p.poll() is None); p.kill(); p.wait()
    s.kill()
for l in looks:
    t = time.time()
    try: real() if l == "real" else film(l)
    except Exception: traceback.print_exc()
    print("took", round(time.time() - t), flush=True)
