from nc import *
def sett(): return rect("HarborDockSettings")
def close(): h = u.FindWindowW("HarborDockSettings", None); u.PostMessageW(H(h), 0x10, 0, 0)
allw = dict(weather=True, stocks=True, battery_hub=True, resources=True, claude_usage=True, codex_usage=True, now_playing=True)
for th in ("dark", "light"):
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
big = {k: "large" for k in ("weather", "stocks", "battery", "resources", "claude_usage", "codex_usage", "music", "steam")}
rows = []
for sz in (big, {k: "medium" for k in big}):
    p, c = begin("z", bar_widgets=sz, **allw); rows.append(ImageGrab.grab((0, 0, sw, 60))); print("Z STAT parts", {k: v for k, v in parts().items() if k.startswith("Widget")}); stop(p)
stack("sizes", rows)
