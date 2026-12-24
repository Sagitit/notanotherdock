from kit import *
out = r"D:\out\drag2"; p = start("after", out, **look(now_playing=False, stocks=False)); time.sleep(5)
tr = lambda: [n for n in parts() if n.startswith("Tray")]; R = (1200, 0, 1920, 160)
print("Z STAT first", tr())
x, y = mid("Hidden"); at(x, y); down(); time.sleep(.6); tx = mid("Tray(0)")[0]; drag((x + 40, 66), (tx - 4, 15), lambda: pic("in-1", R)); time.sleep(1); away(); print("Z STAT after pulling one in", tr()); pic("in-2", R)
t = tr(); a, b = mid(t[0]), mid(t[-1]); pic("order-0", R); drag(a, (b[0] + (8 if b[0] > a[0] else -8), b[1]), lambda: pic("order-1", R)); time.sleep(1); pic("order-2", R)
x, y = mid("Controls"); at(x, y); down(); q = rect("HarborDockQuickSettings")
for i, py in enumerate((374, 318, 346)):
    at(q[0] + 316, 237); down(); at(q[0] + 290, py); down(); time.sleep(1); at(q[0] - 200, 600); pic(f"mode-{i}", (q[0], 0, 1920, 420))
    print("Z STAT", subprocess.run(["powercfg", "/getactivescheme"], capture_output=True, text=True).stdout.strip())
stop(p); logs(out)
