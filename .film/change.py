from kit import *
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(2); paper()
class AI(C.Structure): _fields_ = [("n", C.c_uint), ("on", C.c_int)]
a = AI(8, 0); u.SystemParametersInfoW(0x48, 8, C.byref(a), 0); print("Z STAT windows animations were", a.on); a.on = 1; u.SystemParametersInfoW(0x49, 8, C.byref(a), 0); u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 0)
sw = u.GetSystemMetrics(0); sh = u.GetSystemMetrics(1)
out = r"D:\out\ch"; c = look(); p = start("after", out, **c); E = dict(os.environ, TEMP=out, TMP=out); time.sleep(8)
win = dict(wid, background_color="system", theme="dark", glass_theme="dark", show_in_recordings=True, top_bar=True)
def write(m):
    json.dump(dict(base, **m), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.05)
u.SetCursorPos(sw // 2, sh // 2)
# The wheel over the bar's widgets.
def wheel(d): u.mouse_event(0x800, 0, 0, C.c_uint32(d), 0)
for n in ("Widget(Stocks)", "Widget(Resources)", "Widget(Battery)", "Widget(Music)", "Widget(ClaudeUsage)"):
    if n not in parts(): print("Z STAT no", n, list(parts())); continue
    r = parts()[n]; u.SetCursorPos(*cen(r)) if 0 else u.SetCursorPos((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); time.sleep(1)
    b = (max(0, r[0] - 60), 0, r[2] + 40, r[3] + 6); film("wheel-" + n[7:-1], [(.2, lambda: wheel(-120)), (1.0, lambda: wheel(-120)), (1.12, lambda: wheel(-120)), (2.0, lambda: wheel(120))], b, 2.8, 6)
u.SetCursorPos(sw // 2, sh // 2); time.sleep(.6)
low = (sw // 2 - 700, sh - 150, sw // 2 + 700, sh); top = (sw - 900, 0, sw, 60)
kinds = [("glass", win), ("liquid", c), ("mica", dict(win, background_color="mica")), ("acrylic", dict(win, background_color="acrylic")), ("solid", dict(win, background_color="#000000FF")), ("liquid2", c)]
for n, k_ in kinds: film("dock-" + n, [(.2, lambda: write(k_))], low, 1.6, 3); time.sleep(.8)
for n, k_ in (("glass", win), ("liquid", c)): film("bar-" + n, [(.2, lambda: write(k_))], top, 1.6, 4); time.sleep(.8)
box = (sw // 2 - 700, 40, sw // 2 + 700, sh - 60); shut = lambda: u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); opened = lambda: subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E)
film("open-liquid", [(.2, opened)], box, 2.2, 5); time.sleep(.5)
for n, k_ in kinds[:3]: film("settings-" + n, [(.2, lambda: write(k_))], box, 1.6, 5); time.sleep(.8)
film("close-win", [(.2, shut)], box, 1.2, 5); time.sleep(.5); film("open-win", [(.2, opened)], box, 2.2, 5); shut(); time.sleep(.6)
film("notepad", [(.2, lambda: subprocess.Popen(["notepad.exe"]))], (0, 0, sw, sh - 60), 2.5, 5); subprocess.run(["taskkill", "/IM", "notepad.exe"], capture_output=True)
stop(p); logs(out)
