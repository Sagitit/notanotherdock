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
u.SetCursorPos(200, 187); time.sleep(.4); pic("menu-3", M); film("back", [(.1, click)], (0, 0, 1700, 1080), 1.6, 5, 2); time.sleep(.5); print("Z STAT after picking the minimized one", tops())
stop(p); logs(out)
