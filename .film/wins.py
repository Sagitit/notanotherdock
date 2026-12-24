from kit import *
out = r"D:\out\wins"; paper(); p = start("after", out, **look(magic_lamp=True, show_running_apps=True)); time.sleep(4)
for f in ("One", "Two"): open(rf"D:\{f}.txt", "w").write(f); subprocess.Popen(["notepad.exe", rf"D:\{f}.txt"]); time.sleep(2.5)
def tops():
    got = []
    def one(h, _):
        b = C.create_unicode_buffer(99); u.GetWindowTextW(H(h), b, 99)
        if ".txt" in b.value and u.IsWindowVisible(H(h)): got.append((b.value, bool(u.IsIconic(H(h)))))
        return True
    u.EnumWindows(EP(one), None); return got
M = (0, 0, 520, 420)
print("Z STAT", tops())
x, y = mid("Windows"); at(x, y); down(); pic("menu-1", M); u.SetCursorPos(x + 20, 50); time.sleep(.3); down(); time.sleep(1.5); print("Z STAT after Minimize", tops())
at(x, y); down(); pic("menu-2", M)
# Every row down the menu until the minimized one comes back.
for y2 in range(110, 400, 14):
    if not any(m for _, m in tops()): break
    u.SetCursorPos(x + 60, y2); time.sleep(.25); was = tops()
    if y2 == 110: pass
u.SetCursorPos(x + 60, 60)
def shots(name): film(name, [(.1, click)], (0, 0, 1920, 1080), 1.6, 5, 2)
h = u.FindWindowW("HarborDockMenu", None); print("Z STAT menu", rect("HarborDockMenu"))
import sys
key(0x26); time.sleep(.3); pic("menu-3", M)
film("back", [(.1, lambda: key(0x0D))], (300, 100, 1700, 1080), 1.6, 5, 2); time.sleep(.5); print("Z STAT after picking the last row", tops())
at(*mid("Widget(Music)")); right(); pic("size", (420, 0, 1100, 330)); away()
subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4); r = rect("HarborDockSettings"); X, Y = r[0], r[1]
at(X + 100, Y + 257); down(); u.SetCursorPos(X + 600, Y + 500); u.mouse_event(0x800, 0, 0, C.c_ulong(-3000 & 0xffffffff), 0); time.sleep(1.2); pic("tip", r)
stop(p); logs(out)
