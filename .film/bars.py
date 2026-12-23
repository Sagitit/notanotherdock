from kit import *
out = r"D:\out\bars"; p = start("after", out, **look()); time.sleep(6); print("Z STAT", parts())
for theme in ("dark", "light"):
    rows = []
    for style in ("clear", "blur", "progressive", "solid"):
        conf(**look(theme, bar_style=style)); rows.append(ImageGrab.grab((0, 0, 1920, 60)))
    stack("styles-" + theme, rows)
rows = []
for size in ("small", "medium", "large"): conf(**look(bar_size=size)); rows.append(ImageGrab.grab((0, 0, 1920, 60)))
stack("sizes", rows)
conf(**look(bar_size="medium", bar_widgets={w: "small" for w in ("music", "weather", "resources", "stocks", "battery", "claude_usage", "codex_usage")})); a = ImageGrab.grab((0, 0, 1920, 60))
conf(**look(bar_widgets={w: "large" for w in ("music", "weather", "resources", "stocks", "battery")}, codex_usage=False)); stack("widget-sizes", [a, ImageGrab.grab((0, 0, 1920, 60))])
conf(**look(now_playing=False, stocks=False, codex_usage=False)); pic("whole-dark"); print("Z STAT before", list(parts()))
w = [n for n in parts() if n.startswith("Widget")]
drag(mid(w[0]), mid(w[-1]), lambda: pic("dragging-widget", (900, 0, 1920, 60))); print("Z STAT widgets", w, "->", [n for n in parts() if n.startswith("Widget")])
t = [n for n in parts() if n.startswith("Tray")]; print("Z STAT tray", t)
time.sleep(25); t = [n for n in parts() if n.startswith("Tray")]; print("Z STAT tray later", t); pic("tray-0", (1200, 0, 1920, 60))
if len(t) > 1: drag(mid(t[0]), mid(t[-1]), lambda: pic("dragging-tray", (1200, 0, 1920, 60))); pic("tray-1", (1200, 0, 1920, 60))
if t:
    x, y = mid(t[0]); drag((x, y), (x - 20, y + 90), lambda: pic("dragging-out", (1200, 0, 1920, 160))); print("Z STAT tray after", [n for n in parts() if n.startswith("Tray")]); pic("tray-2", (1200, 0, 1920, 60))
stop(p); logs(out)
