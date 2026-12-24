from kit import *
import sys
os.environ["HARBOR_POWER_TEST"] = "1"
W_ = sys.argv[1]; paper(); out = r"D:\out\eng"
def off(): u.SetCursorPos(700, 700); time.sleep(.4)
def powers(): return sum(open(f, errors="replace").read().count("power (test") for f in set(glob.glob(cfgd + r"\**\*.log", recursive=True) + glob.glob(out + r"\**\*.log", recursive=True)))
p = start(W_, out, **look(stocks_symbols="AAPL, MSFT, NVDA, TSLA, AMZN")); time.sleep(8)
find = lambda t: [n for n in parts() if t in n][0]
# 1. A click on each stock.
for y in range(70, 290, 24):
    x = mid(find("Stocks"))[0]; at(x, 15); down()
    if y == 70: pic("stocks", (x - 210, 0, x + 210, 420))
    n = powers(); u.SetCursorPos(x, y); time.sleep(.3); down(); time.sleep(.4)
    print("Z STAT stocks y", y, "power actions", powers() - n)
    if y == 94: pic("stocks-after", (x - 210, 0, x + 210, 420))
    away(); time.sleep(.4)
# 5. Dragging a widget along the bar.
def cpu():
    h = k.OpenProcess(0x1000, 0, p.pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
a = mid(find("Weather")); B = (480, 0, 1500, 34); rows = []; u.SetCursorPos(*a); time.sleep(.4); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); t0 = time.time(); g = threading.Event()
def move():
    # As fast as a good mouse reports.
    while (t := time.time() - t0) < 2.0: u.SetCursorPos(int(a[0] + 200 * min(1, t / 1.6)), 15); time.sleep(.001)
th = threading.Thread(target=move); th.start()
while time.time() - t0 < 2.6: rows.append(ImageGrab.grab(B)); time.sleep(.05)
th.join(); c = cpu(); t1 = time.time()
while (t := time.time() - t1) < 4: u.SetCursorPos(int(a[0] + 190 + 8 * math.sin(t * 9)), 15); time.sleep(.001)
print("Z STAT dragging to and fro in one place: dock", round((cpu() - c) / 40, 1), "% of a core")
c = cpu(); time.sleep(3); print("Z STAT held still: dock", round((cpu() - c) / 30, 1), "%")
u.mouse_event(4, 0, 0, 0, 0)
for _ in range(5): rows.append(ImageGrab.grab(B)); time.sleep(.08)
time.sleep(.6); rows.append(ImageGrab.grab(B)); stack("drag", rows[:30]); print("Z STAT order", sorted([n for n in parts() if "Widget" in n], key=lambda n: parts()[n]))
c = cpu(); off(); time.sleep(4); print("Z STAT after: dock", round((cpu() - c) / 44, 1), "%")
t = [n for n in parts() if n.startswith("Tray")]
if len(t) > 1: drag(mid(t[0]), (mid(t[-1])[0] + 8, 15), lambda: pic("tray", (1200, 0, 1920, 60)))
# 4. The dock tucked away: do the numbers go on?
conf(**look(auto_hide=True, auto_hide_delay_ms=0)); off(); time.sleep(3); pic("tucked", (0, 0, 1920, 1080)); a = parts()[find("Resources")]; rows = []
for _ in range(10): rows.append(ImageGrab.grab((a[0] - 12, 0, a[2] + 12, 32))); time.sleep(1.1)
stack("numbers", rows); print("Z STAT numbers: different pictures", sum(ImageChops.difference(x, y).point(lambda v: 255 if v > 40 else 0).getbbox() is not None for x, y in zip(rows, rows[1:])), "of 9")
conf(**look())
# 2 and 3. Settings on the bar's section, then the bar is switched off.
subprocess.Popen([rf"D:\run\{W_}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4)
r = rect("HarborDockSettings"); X, Y = r[0], r[1]; P = lambda x, y: (X + int(x * 1.44), Y + int(y * 1.44))
at(*P(380, 65)); down(); at(*P(333, 65)); down(); pic("set-bar", r)
conf(**look(background_color="system")); pic("set-gone", r); at(*P(632, 48)); down(); time.sleep(1); pic("set-reset", (0, 0, 1920, 1080)); print("Z STAT dock alive", p.poll() is None)
stop(p); logs(out)
