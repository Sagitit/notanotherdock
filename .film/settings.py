from kit import *
import subprocess
out = r"D:\out\settings"
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
os.environ["DEVS"] = "MX mouse:46:1,Keychron keyboard:61:0"
off = {k: False for k in wid if isinstance(wid[k], bool)}
def cfg(theme, bg, **k):
    return dict(wid, **dict(dict(off, battery_hub=True), **dict(background_color=bg, glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, status_area=False, liquid_widgets="color", **k)))
for theme in ("dark", "light"):
    for name, bg, page in (("liquid-widgets", "liquid", "5"), ("windows-widgets", "system", "5"), ("background", "liquid", "0:2")):
        os.environ["PAGE"] = page
        p = start("after", out, **cfg(theme, bg)); subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(6)
        r = rect("HarborDockSettings"); print("Z STAT", name, theme, r)
        if r: pic(f"set-{name}-{theme}", r)
        u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1); stop(p)
# The wizard's "Pick a look" page.
logs(out)
