from tkit import *
# The other glass types beside 1.5.0, with the widgets off (those are new on purpose).
off_ = dict(now_playing=False, weather=False, resources=False, stocks=False, battery_hub=False, claude_usage=False, codex_usage=False); paper(); got = {}
CL = ("HarborDockQuickSettings", "HarborDockCalendar")
def seen(c): h = u.FindWindowW(c, None); return bool(h and u.IsWindowVisible(H(h)))
G = [("acrylic", "dark"), ("acrylic", "light"), ("system", "dark"), ("mica", "dark"), ("#FFFFFF14", "dark"), ("#000000FF", "dark")]
for which in ("before", "after"):
    p = start(which, r"D:\out\old" + which, **look(show_running_apps=True, **off_)); time.sleep(3); q, h = app("Letter", 300, 200, 700, 500)
    for g, th in G:
        n = g.strip("#") + "-" + th; m = dict(off_, background_color=g, show_running_apps=True, clock_seconds=False); conf(**look(th, **m)); time.sleep(2.5); off(); got[which, n, "dock"] = ImageGrab.grab((300, 940, 1800, 1080))
        at(960, 1040); time.sleep(.6); got[which, n, "hover"] = ImageGrab.grab((300, 900, 1800, 1080)); right(); got[which, n, "menu"] = ImageGrab.grab((560, 520, 1360, 1080)); esc(2); off()
        for c in CL:
            for x in range(1500, 1000, -22):
                at(x, 1035); down(); time.sleep(.4)
                if seen(c): break
                esc()
            time.sleep(.5); u.SetCursorPos(500, 300); time.sleep(.6); got[which, n, c] = ImageGrab.grab((960, 200, 1920, 1080)) ; esc(2); off(); down()
    for edge in ("left", "right"): conf(**look(**dict(off_, background_color="acrylic", dock_edge=edge))); time.sleep(2.5); off(); got[which, edge, "side"] = ImageGrab.grab()
    alive(p, which); say(which, stat(p)); q.kill(); stop(p)
for (w_, n, c), b in list(got.items()):
    if w_ == "after": continue
    a = got.get(("after", n, c)); d_ = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 12 else 0); say("differs", n, c, d_.histogram()[255], d_.getbbox())
    if d_.histogram()[255] > 300: im = Image.new("RGB", (a.width, a.height * 2 + 8)); im.paste(b, (0, 0)); im.paste(a, (0, a.height + 8)); send(f"old-{n}-{c}", im)
say("FAILED:", bad)
