from common import *
import traceback
out = r"D:\out\look"
u.FindWindowW.restype = H; k.OpenProcess.restype = H
KINDS = [("batteries", "Battery"), ("claude", "ClaudeUsage"), ("codex", "CodexUsage"), ("usage", "Resources"), ("weather", "Weather"), ("stocks", "Stocks"), ("downloads", "Steam")]
AT = {kind: (20 + 450 * (i % 4), 20 + 240 * (i // 4)) for i, (kind, _) in enumerate(KINDS)}
CARDS = [f"{kind}-medium@{x},{y}" for kind, (x, y) in AT.items()]
common = dict(weather=True, stocks=True, battery_hub=True, resources=True, now_playing=False, claude_usage=True, codex_usage=True, steam_downloads=True,
    weather_city="London", background_color="system", top_bar=False, status_area=False, show_in_recordings=False, magnification=1.0, auto_hide=False, pinned=[], recycle_bin=False,
    show_running_apps=False, window_previews=False, hide_taskbar=True, move_hint_seen=True, center_widgets=[], clock_seconds=False)
def spots():
    got = {}
    for l in open(r"D:\spots.txt"):
        a = l.strip().split("|")
        if a[0] == "widget": got[a[1]] = (int(a[2]), int(a[3]), int(a[4]))
    return got
def scene(name, fn, **kw):
    try:
        if os.path.exists(r"D:\spots.txt"): os.remove(r"D:\spots.txt")
        p = start("after", out, **dict(common, **kw))
        try: u.SetCursorPos(1900, 700); time.sleep(8); fn(name, p)
        finally: stop(p)
    except Exception: traceback.print_exc()
def pairs(n, p):
    s = spots(); full = ImageGrab.grab(); W_, H_ = 740, 232
    sheet = Image.new("RGB", (W_ * 2, H_ * 4), (128, 128, 128))
    for i, (kind, wid) in enumerate(KINDS):
        cx, cy = (i % 2) * W_, (i // 2) * H_
        if wid in s:
            x, y, w = s[wid]; crop = full.crop((x - 4, y - 44, x + w + 4, y + 44)); sheet.paste(crop.crop((0, 0, min(crop.width, 285), 88)), (cx + 6, cy + 70))
        x, y = AT[kind]; sheet.paste(full.crop((x - 6, y - 6, x + 436, y + 211)), (cx + 294, cy + 6))
    print("Z STAT widths", n, {k_: v[2] for k_, v in s.items()}, flush=True)
    send(n, sheet)
    a = full.crop((20, 20, 450, 225)); time.sleep(.6); b = ImageGrab.grab((20, 20, 450, 225))
    print("Z STAT moved", n, ImageChops.difference(a, b).getbbox(), flush=True)
def cpu(p):
    h = k.OpenProcess(0x1000, False, p.pid); t = [W.FILETIME() for _ in range(4)]
    k.GetProcessTimes(H(h), *[C.byref(x) for x in t]); k.CloseHandle(H(h))
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in t[2:])
def cost(cover=False):
    def f(n, p):
        q = None
        if cover:
            q = subprocess.Popen(["notepad.exe"]); time.sleep(3); u.ShowWindow(H(u.GetForegroundWindow()), 3); time.sleep(4); send(n, ImageGrab.grab().resize((640, 360)))
        time.sleep(5); a = cpu(p); t = time.time(); time.sleep(30); b = cpu(p)
        print("Z STAT cpu", n, round((b - a) / (time.time() - t) * 100, 2), "percent of one core", flush=True)
        if q: q.kill()
    return f
# Windows' own animations are off on these machines: the dock and the cards keep still then.
u.SystemParametersInfoW(0x1043, 0, H(1), 2)
got = W.BOOL(); u.SystemParametersInfoW(0x1042, 0, C.byref(got), 0); print("Z STAT animations", got.value, flush=True)
scene("warm", lambda n, p: time.sleep(3))
for look, theme in [("board", "dark"), ("board", "light"), ("flyouts", "light"), ("tiles", "dark")]:
        scene(f"{look}-{theme}", pairs, widget_style=look, glass_theme=theme, theme=theme, desktop_widgets=CARDS)
idle = dict(widget_style="board", glass_theme="dark", theme="dark", weather=False, stocks=False, battery_hub=False, resources=False, claude_usage=False, codex_usage=False, steam_downloads=False)
scene("cost-nocards", cost(), desktop_widgets=[], **idle)
scene("cost-cards", cost(), desktop_widgets=CARDS, **idle)
scene("cost-cards-nobattery", cost(), desktop_widgets=CARDS[1:], **idle)
scene("cost-flyouts", cost(), desktop_widgets=CARDS, **dict(idle, widget_style="flyouts"))
scene("cost-tiles", cost(), desktop_widgets=CARDS, **dict(idle, widget_style="tiles"))
scene("cost-cards-covered", cost(True), desktop_widgets=CARDS, **idle)
scene("cost-dock-battery", cost(), desktop_widgets=[], **dict(idle, battery_hub=True))
logs(out)
for f in glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True):
    for l in [l for l in open(f, errors="replace").read().splitlines() if "LAYER" in l or "liquid" in l][-60:]: print("Z STAT", l, flush=True)
