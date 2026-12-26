import sys, subprocess
from kit import *
look = sys.argv[1]
out = r"D:\out\m"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
u.SystemParametersInfoW(0x1043, 0, H(1), 0)
os.environ["DEVS"] = "MX mouse:46:1,Keychron keyboard:61:0,Arctis headset:12:0,DualSense:88:1"
off = {k: False for k in wid if isinstance(wid[k], bool)}
def cfg(names, widths):
    m = dict(background_color="liquid", liquid_widgets=look, liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0) if look in ("color", "glass") else dict(background_color="system", widget_style=look)
    return dict(wid, **dict(dict(off, **{n: True for n in names}), **dict(m, glass_theme="dark", theme="dark", show_in_recordings=True, top_bar=False, magnification=1.0, corner_radius=21.0, status_area=False, pinned=base["pinned"][:2], widget_widths=widths, widget_forms={})))
def notes():
    d, b = {}, {}
    if os.path.exists(r"D:\draws.txt"):
        for l in open(r"D:\draws.txt"):
            f = l.split()
            if f and f[0] == "D": d[f[1]] = (float(f[2]) / 1.25, int(f[3]))
            if f and f[0] == "B": b[f[1]] = int(f[2])
    return d, b
def clear():
    if os.path.exists(r"D:\draws.txt"): os.remove(r"D:\draws.txt")
def setw(c, wait=1.1):
    clear()
    json.dump(dict(base, **c), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.05)
    time.sleep(wait)
PAIRS = [(("stocks", "stocks"), ("codex_usage", "codex_usage")), (("claude_usage", "claude_usage"), ("resources", "resources")), (("battery_hub", "battery"), ("weather", "weather"))]
for which in ("before", "after"):
    for pair in PAIRS:
        names = [p[0] for p in pair]; keys = [p[1] for p in pair]
        clear(); os.environ.pop("PAGE", None)
        p = start(which, out, **cfg(names, {})); time.sleep(5)
        auto, _ = notes()
        seen = {k: [] for k in keys}
        for width in [20] + list(range(48, 530, 6)) + [900]:
            setw(cfg(names, {k: float(width) for k in keys}))
            d, b = notes()
            for k in keys:
                if k in d: seen[k].append((width, d[k][0], d[k][1], b.get(k.split("_")[0], -1)))
            if width in (20, 180, 240):
                r = work(); pic(f"{look}-{which}-{keys[0]}-{width}", (0, 1000, 1920, 1080))
        for k in keys:
            s = seen[k]
            if not s: print("Z STAT", look, which, k, "no draws"); continue
            first = {}
            for asked, got, form, both in s:
                first.setdefault(form, round(got))
                if both == 1: first.setdefault("second-inside", round(got))
            print("Z STAT", look, which, k, "auto", round(auto.get(k, (0, 0))[0]), "narrowest", round(min(x[1] for x in s)), "widest", round(max(x[1] for x in s)), "appears", first, flush=True)
        stop(p)
# The Width slider in Settings, dragged from end to end.
if look == "board":
    for which in ("before", "after"):
        for sub_ in range(0, 9):
            if os.path.exists(r"D:\slider.txt"): os.remove(r"D:\slider.txt")
            os.environ["PAGE"] = f"5:{sub_}"
            c = cfg(("stocks",), {})
            p = start(which, out, **c); subprocess.Popen([rf"D:\run\{which}\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(5)
            hit = os.path.exists(r"D:\slider.txt") and open(r"D:\slider.txt").read().split()
            if hit and hit[0] == "width:stocks": break
            u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1); stop(p)
        else:
            print("Z STAT slider not found", which); continue
        r = rect("HarborDockSettings"); l, t, rr, b = [float(v) for v in hit[1:]]; y = r[1] + int((t + b) / 2)
        x0, x1 = r[0] + int(l) + 12, r[0] + int(rr) - 12
        u.SetCursorPos(x0, y); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.3)
        got = []
        for i in range(13):
            clear(); u.SetCursorPos(int(x0 + (x1 - x0) * i / 12), y); time.sleep(.9)
            d, _ = notes(); saved = json.load(open(cfgd + r"\config.json")).get("widget_widths", {}).get("stocks")
            got.append((i, saved and round(saved), d.get("stocks") and round(d["stocks"][0])))
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(.5)
        print("Z STAT slider", which, "(step, saved, drawn)", got)
        pic(f"slider-{which}", r); stop(p)
logs(out)
