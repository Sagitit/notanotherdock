from common import *
liquid = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=65.0, liquid_dark=9.0, glass_theme="light", show_in_recordings=True, top_bar=True, magnification=1.25)
out = r"D:\out\look"; p = start("after", out, **liquid); print("SAME bar", bar()); time.sleep(6)
pic("bar", (0, 0, 1920, 60)); pic("dock", (300, 900, 1620, 1080)); pic("all")
shots = []
for i in range(12): shots.append(ImageGrab.grab((0, 0, 1920, 40))); time.sleep(.5)
box = [ImageChops.difference(a, b).getbbox() for a, b in zip(shots, shots[1:])]; print("SAME bar changes", box)
send("bar-a", shots[0].crop((1200, 0, 1920, 40)).resize((1440, 80))); send("bar-b", shots[4].crop((1200, 0, 1920, 40)).resize((1440, 80)))
quick = None; R = (1200, 0, 1920, 900)
def shown(): h = u.FindWindowW("HarborDockQuickSettings", None); return bool(h and u.IsWindowVisible(H(h)))
for x in range(1800, 1500, -9):
    at(x, 12); down(); time.sleep(.4)
    if shown(): quick = x; break
    at(700, 600); down()
print("SAME quick at", quick); at(700, 300) ; pic("quick", R)
q = W.RECT(); u.GetWindowRect(H(u.FindWindowW("HarborDockQuickSettings", None)), C.byref(q)); print("SAME quick window", q.left, q.top, q.right, q.bottom)
def find():  # The panel's left and top, from where the window says its panel is.
    return (q.left, q.top)
json.dump([q.left, q.top, q.right, q.bottom], open("q.json", "w"))
for fx, fy, n in ((.3, 60, "quick-hover"), (.18, 200, "quick-hover2")):
    at(int(q.left + (q.right - q.left) * fx), q.top + fy); pic(n, R)
at(700, 600); down()
# Each widget in the bar, clicked.
for i, x in enumerate(range(quick - 60, quick - 420, -60)):
    at(x, 12); time.sleep(.4); down(); pic(f"widget{i}", (1000, 0, 1920, 500)); at(700, 600); down()
json.dump(dict(base, **dict(liquid, glass_theme="dark")), open(cfgd + r"\config.json", "w")); time.sleep(4)
at(quick, 12); down(); time.sleep(.6); at(700, 300); pic("quick-dark", R)
for y in range(q.bottom - 20, q.top + 300, -12):  # "Edit Controls"
    pass
stop(p); logs(out)
p = start("after", out, **dict(liquid, background_color="acrylic")); pic("acrylic-all"); print("SAME acrylic bar", bar()); stop(p)
