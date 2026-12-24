from nc import *
G = [["music", "weather", "resources"], ["stocks", "battery", "claude_usage"], ["steam", "codex_usage"]]
SZ = dict(resources=[70, 140, 520], battery=[70, 140, 280], stocks=[90, 180, 372], weather=[70, 170, 520], music=[70, 176, 340], steam=[70, 210, 320], claude_usage=[70, 170, 520], codex_usage=[70, 170, 520])
KEY = dict(music="now_playing", weather="weather", resources="resources", stocks="stocks", battery="battery_hub", claude_usage="claude_usage", codex_usage="codex_usage", steam="steam_downloads")
def cfg(g, lk, th, k=None, **m):
    d = {v: False for v in KEY.values()}; d.update({KEY[n]: True for n in g})
    w = {} if k is None else {n: float(SZ[n][k]) for n in g}
    return look(**dict(d, theme=th, top_bar=False, liquid_widgets=lk, resources_network=True, widget_widths=w, widget_forms={n: 0 for n in g} if w else {}, widget_order=["left:" + n for n in g[:2]] + ["right:" + n for n in g[2:]], **m))
def slots(): return {l.split("|")[0]: tuple(map(int, l.strip().split("|")[1:])) for l in open(r"D:\slots.txt")}
def strip():
    s = slots(); l, r = min(v[0] for v in s.values()), max(v[2] for v in s.values()); t, b = [list(s.values())[0][i] for i in (1, 3)]
    return ImageGrab.grab((max(0, l - 20), t - 12, min(sw, r + 20), min(sh, b + 12)))
if __name__ == "__main__":
    n = 0
    for th, lk in [("dark", "color"), ("light", "color"), ("dark", "glass"), ("light", "glass")]:
        for i, g in enumerate(G):
            if n == 0: p = start("after", r"D:\out\dw", **cfg(g, lk, th)); time.sleep(8)
            n += 1; rows = []
            for k in (None, 0, 1, 2):
                conf(**cfg(g, lk, th, k)); time.sleep(.6); print("Z STAT", th, lk, k, slots()); rows.append(strip())
            stack(f"{th}-{lk}-{i}", rows)
    stop(p); logs(r"D:\out\dw")
