from nc import *
def sett(): return rect("HarborDockSettings")
def close(): h = u.FindWindowW("HarborDockSettings", None); u.PostMessageW(H(h), 0x10, 0, 0)
allw = dict(weather=True, stocks=True, battery_hub=True, resources=True, claude_usage=True, codex_usage=True, now_playing=True)
p, c = begin("gdark"); u.SetCursorPos(*mid("Tray(0)")); time.sleep(.4); down(); time.sleep(1.2)
film("open-tray-dark", [(.4, lambda: nudge(mid("Tray(0)")[0], 86)), (.7, click)], (560, 100, 1360, 600), 2.0); stop(p)
p, c = begin("net", resources_network=True, calendar_links="http://a.example/x.ics")
u.SetCursorPos(*mid("Widget(Resources)")); time.sleep(.4); down(); time.sleep(1.5); shot_("network", (sw - 1100, 0, sw, 620))
r = rect("HarborDockMenu"); print("Z STAT panel", r)
X, Y = sw - 960, 375
film("open-panel", [(.4, lambda: nudge(X, Y)), (.7, click)], full, 2.0); print("Z STAT settings", sett()); time.sleep(.5); shot_("settings-panel")
film("close-panel", [(.3, close)], full, 1.0); time.sleep(.6)
u.SetCursorPos(*mid("Clock")); time.sleep(.4); down(); time.sleep(2); shot_("nc", (sw - 760, 0, sw, 620)); key(0x1B); stop(p)
