from kit import *
import winreg, ctypes
from datetime import datetime, timezone
paper()
def used(ago):
    now = int((datetime.now(timezone.utc) - datetime(1601, 1, 1, tzinfo=timezone.utc)).total_seconds() * 1e7)
    k = winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam\NonPackaged\C:#Windows#System32#notepad.exe")
    for n, a in (("LastUsedTimeStart", ago + 600), ("LastUsedTimeStop", ago)): winreg.SetValueEx(k, n, 0, winreg.REG_QWORD, now - int(a * 1e7))
used(60)
out = r"D:\out\soft"; p = start("after", out, **look()); time.sleep(6)
ps = parts(); print("Z STAT parts", ps)
R = (1240, 0, 1920, 900)
ws = sorted([n for n in ps if n.startswith("Widget")], key=lambda n: ps[n][0])
# Centred: every widget lit in turn.
at(*mid(ws[0])); rows = []
for w in ws: u.SetCursorPos(*mid(w)); time.sleep(.6); a = parts()[w]; rows.append(ImageGrab.grab((a[0] - 12, 0, a[2] + 12, 34)).resize(((a[2] - a[0] + 24) * 3, 102), Image.LANCZOS))
stack("centred", rows)
x, y = mid("Controls"); u.SetCursorPos(x, y); time.sleep(.5); film("quick-open", [(.1, click)], R, .8, 5); u.SetCursorPos(x, 300); time.sleep(.6); pic("quick-dark", R)
q = rect("HarborDockQuickSettings"); print("Z STAT quick", q)
u.SetCursorPos(1920 - 12 - 292 + 150, 420); time.sleep(.5); pic("quick-hover", R)
used(4000)
away(); time.sleep(.5); at(x, y); down(); time.sleep(.9); pic("quick-plain", R)
b = open(r"D:\edit.txt").read().split() if os.path.exists(r"D:\edit.txt") else None; print("Z STAT edit", b)
if b:
    ex, ey = map(int, b); u.SetCursorPos(ex, ey); time.sleep(.3); film("edit-open", [(.1, click)], R, .9, 5); time.sleep(.4); pic("edit", R)
    # Take the third away, and put it back by dragging the last over.
    u.SetCursorPos(1920 - 12 - 292 + 30, 38 + 2 * 76 + 20); time.sleep(.3); film("edit-remove", [(.1, click)], R, .7, 5); time.sleep(.4)
    b = open(r"D:\edit.txt").read().split(); ex, ey = map(int, b); u.SetCursorPos(ex, ey); time.sleep(.3); film("edit-close", [(.1, click)], R, .9, 5); pic("edit-closed", R)
away(); time.sleep(.6)
x, y = mid("Clock"); u.SetCursorPos(x, y); time.sleep(.5); film("nc-open", [(.1, click)], R, .9, 5); u.SetCursorPos(1300, 700); time.sleep(.6); pic("nc-dark", R)
u.SetCursorPos(1920 - 200, 90); time.sleep(.5); pic("nc-hover", R)
u.SetCursorPos(1920 - 16 - 344 + 4, 85); time.sleep(.4); film("nc-dismiss", [(.1, click)], R, .9, 5)
time.sleep(.5); u.SetCursorPos(1896, 62); time.sleep(.4); film("nc-clear", [(.1, click)], (1300, 0, 1920, 34), 1.2, 2); time.sleep(.5); pic("nc-empty", R)
u.SetCursorPos(1300, 700); film("nc-close", [(.1, click)], R, .7, 5)
time.sleep(1); print("Z STAT parts", parts())
# The bar by itself: a widget dragged wider and narrower.
w = [n for n in ws if "Resources" in n or "Claude" in n][0]; a = parts()[w]; B = (max(0, a[0] - 420), 0, min(1920, a[2] + 160), 60)
def pull(dx, name):
    a = parts()[w]; sx = a[0] + 2; u.SetCursorPos(sx, 15); time.sleep(.3); rows = []
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, 25):
        u.SetCursorPos(sx + dx * i // 24, 15); time.sleep(.03)
        if i % 3 == 0: rows.append(ImageGrab.grab(B))
    u.mouse_event(4, 0, 0, 0, 0)
    for _ in range(4): time.sleep(.06); rows.append(ImageGrab.grab(B))
    time.sleep(.8); rows.append(ImageGrab.grab(B)); stack(name, rows); print("Z STAT", name, a, parts()[w])
pull(-200, "pull-wide"); pull(330, "pull-narrow")
os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x")
stop(p)
p = start("after", out, **look("light")); time.sleep(6)
x, y = mid("Controls"); at(x, y); down(); time.sleep(1); u.SetCursorPos(1300, 700); time.sleep(.4); pic("quick-light", R); away(); time.sleep(.6)
x, y = mid("Clock"); at(x, y); down(); time.sleep(1); u.SetCursorPos(1300, 700); time.sleep(.4); pic("nc-light", R); away()
# The light on the dock's edge: with and without it following.
D = (460, 960, 1460, 1080)
for f in (True, False):
    conf(**look("dark", liquid_follow=f, liquid_rim=90.0)); u.SetCursorPos(960, 700); time.sleep(1); g = ImageGrab.grab(D); u.SetCursorPos(860, 1030); time.sleep(.8); h = ImageGrab.grab(D); send(f"follow-{f}", h); print("Z STAT follow", f, sum(ImageChops.difference(g, h).convert("L").histogram()[12:]))
# OLED care: the bar drifts and dims while nobody's there, and wakes with the mouse.
conf(**look("dark", oled_care=True)); T = (1100, 0, 1920, 36); rows = []
at(300, 700); down(); t0 = time.time()
while time.time() - t0 < 14: rows.append(ImageGrab.grab(T)); time.sleep(1.5)
u.mouse_event(1, 3, 3, 0, 0); time.sleep(1.2); rows.append(ImageGrab.grab(T)); stack("oled", rows)
# The menus' wording.
for n in ("Dock", "App", "Window"):
    k = [x for x in parts() if x.startswith(n)]
    if k: at(*mid(k[0])); down(); time.sleep(1); pic("menu-" + n, (0, 0, 700, 460)); away(); time.sleep(.5)
stop(p); logs(out)
