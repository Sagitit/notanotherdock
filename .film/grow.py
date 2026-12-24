from nc import *
def sett(): return rect("HarborDockSettings")
def close(): h = u.FindWindowW("HarborDockSettings", None); u.PostMessageW(H(h), 0x10, 0, 0)
allw = dict(weather=True, stocks=True, battery_hub=True, resources=True, claude_usage=True, codex_usage=True, now_playing=True)
for th in ("dark",):
    p, c = begin("g" + th, theme=th, glass_theme=th); shot_("bar-" + th, (0, 0, sw, 60))
    t = [n for n in parts() if n.startswith("Tray")]
    for n in ["Tray(0)"]:
        u.SetCursorPos(*mid(n)); time.sleep(.4); down(); time.sleep(1.2)
        if rect("HarborDockMenu"): break
    x, y = mid(n); print("Z STAT tray", n, x, y)
    film("open-tray-" + th, [(.4, lambda: nudge(x, 86)), (.7, click)], full, 2.2); time.sleep(.6); print("Z STAT settings", sett()); shot_("settings-" + th)
    film("close-tray-" + th, [(.3, close)], full, 1.4); print("Z STAT gone", sett()); time.sleep(.5); shot_("after-close-" + th)
    if th == "dark":
        u.SetCursorPos(*mid("Widget(Resources)")); time.sleep(.4); down(); time.sleep(1.5); shot_("resources", (sw - 1100, 0, sw, 620)); key(0x1B); time.sleep(.6)
    stop(p)
p, c = begin("net", resources_network=True, calendar_links="http://a.example/x.ics")
u.SetCursorPos(*mid("Widget(Resources)")); time.sleep(.4); down(); time.sleep(1.5); shot_("network", (sw - 1100, 0, sw, 620))
r = rect("HarborDockMenu"); print("Z STAT panel", r)
X, Y = mid("Widget(Resources)")[0], (r[3] - 26 if r else 290)
film("open-panel", [(.4, lambda: nudge(X, Y)), (.7, click)], full, 2.0); print("Z STAT settings", sett()); time.sleep(.5); shot_("settings-panel")
film("close-panel", [(.3, close)], full, 1.0); time.sleep(.6)
u.SetCursorPos(*mid("Clock")); time.sleep(.4); down(); time.sleep(2); shot_("nc", (sw - 760, 0, sw, 620)); key(0x1B); stop(p)
