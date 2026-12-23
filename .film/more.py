from kit import *
import colorsys
out = r"D:\out\more"; p = start("after", out, **look()); time.sleep(4)
# The highlight in a menu, a moment after the pointer moved on.
x, y = mid("Dock"); at(x, y); down(); rows = []
for i in range(9): u.SetCursorPos(90, 62 + 28 * i); time.sleep(.012); rows.append(ImageGrab.grab((0, 30, 260, 370)))
w = Image.new("RGB", (260 * 9, 340)); [w.paste(a, (260 * i, 0)) for i, a in enumerate(rows)]; send("trail", w); away()
# A dock icon's menu, the dock's own, and the power question.
at(820, 1040); right(); pic("dock-icon-menu", (560, 560, 1180, 1080)); away()
at(745, 1040); right(); pic("dock-own-menu", (460, 460, 1180, 1080)); away()
x, y = mid("Dock"); at(x, y); down(); at(60, 271); down(); time.sleep(.6); pic("question", (0, 0, 620, 420)); key(27); key(27); away()
x, y = mid("Hidden"); at(x, y); down(); time.sleep(.5); pic("hidden-icons", (x - 310, 0, x + 310, 300)); at(x, 66); right(); pic("hidden-menu", (x - 310, 0, x + 310, 500)); key(27); away()
# Power button: each press goes on to the next.
x, y = mid("Controls"); at(x, y); down(); q = rect("HarborDockQuickSettings"); print("Z STAT quick", q)
for i in range(4): at(q[0] + 275, 237); down(); time.sleep(.6); pic(f"power-{i}", (q[0], 0, 1920, 420))
at(q[0] + 200, 376); down(); time.sleep(.5); pic("quick-edit", (q[0] - 60, 0, 1920, 760)); key(27); away()
x, y = mid("Search"); at(x, y); down(); time.sleep(.5)
for ch in "PAINT": key(ord(ch))
time.sleep(2); pic("search", (500, 100, 1420, 900)); key(27); key(27); away()
subprocess.Popen([r"C:\Windows\System32\notepad.exe"]); time.sleep(3); x, y = mid("App"); at(x, y); down(); pic("app-menu", (0, 0, 620, 420)); key(27); x, y = mid("Windows"); at(x, y); down(); pic("windows-menu", (0, 0, 620, 420)); key(27)
stop(p); logs(out)
