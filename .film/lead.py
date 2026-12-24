from kit import *
import sys
W_ = sys.argv[1]; paper(); out = r"D:\out\lead"
def go(**m):
    p = start(W_, out, **look(**m)); time.sleep(6); return p
def off(): u.SetCursorPos(700, 700); time.sleep(.5)
p = go(); R = (1240, 0, 1920, 760); ps = parts(); print("Z STAT parts", ps)
res = [n for n in ps if "Resources" in n][0]; a = ps[res]; rows = []
at(*mid(res)); t0 = time.time()
while time.time() - t0 < 9: b = parts()[res]; rows.append(ImageGrab.grab((b[0] - 12, 0, b[2] + 12, 32)).resize(((b[2] - b[0] + 24) * 3, 96), Image.LANCZOS)); time.sleep(.55)
stack("one-digit", rows)
b = parts()[res]; film("digit", [], (b[0] - 40, 0, b[2] + 40, 32), 3.4, 3)
for n in ("Resources", "Network", "Weather", "Dock"):
    k = [x for x in ps if n in x][0]; at(*mid(k)); down(); time.sleep(4 if n in ("Resources", "Network") else 1.2); x = mid(k)[0]; l = max(0, min(1920 - 420, x - 210)); pic("panel-" + n, (l, 0, l + 420, 460)); away(); time.sleep(.6)
x, y = mid("Controls"); at(x, y); down(); off(); time.sleep(.6); pic("quick", R)
b = open(r"D:\edit.txt").read().split(); u.SetCursorPos(*map(int, b)); time.sleep(.3); film("edit", [(.1, click)], R, .8, 5); pic("edit-open", R)
# One gone: the power button is last in a row with others.
u.SetCursorPos(1920 - 12 - 292 + 8, 6 + 38 + 2 * 76 + 8); time.sleep(.3)
away(); time.sleep(.5)
# The highlight while a widget is dragged by its edge.
at(300, 500); a = parts()[res]; B = (max(0, a[0] - 260), 0, min(1920, a[2] + 160), 34)
def pull(dx, name):
    a = parts()[res]; sx = a[0] + 2; u.SetCursorPos(sx, 15); time.sleep(.3); rows = []
    u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, 25):
        u.SetCursorPos(sx + dx * i // 24, 15); time.sleep(.03)
        if i % 2 == 0: rows.append(ImageGrab.grab(B))
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5); rows.append(ImageGrab.grab(B)); stack(name, rows)
pull(100, "pull-narrow"); pull(-140, "pull-wide")
# Menus' capitals.
at(820, 1040); right(); pic("dock-icon-menu", (560, 560, 1180, 1080)); away(); time.sleep(.4)
at(*mid([n for n in parts() if "Music" in n][0])); down(); time.sleep(1); pic("music", (500, 0, 1240, 260)); away()
stop(p)
# Light wallpaper, in both themes.
paper(170)
for th in ("dark", "light"):
    p = go(theme=th); pic("beige-bar-" + th, (0, 0, 1920, 34)); x, y = mid("Clock"); at(x, y); down(); off(); time.sleep(.6); pic("beige-nc-" + th, R); away(); time.sleep(.6)
    x, y = mid("Controls"); at(x, y); down(); off(); time.sleep(.6); pic("beige-quick-" + th, R)
    if th == "dark":
        b = open(r"D:\edit.txt").read().split(); u.SetCursorPos(*map(int, b)); click(); time.sleep(1.2); pic("beige-edit", R)
    stop(p)
logs(out)
