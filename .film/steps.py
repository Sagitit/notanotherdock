exec(open(".film/shots.py").read())
W_ = lambda: C.c_void_p(u.FindWindowW("HarborDockSettings", None))
def state():
    h = u.FindWindowW("HarborDockSettings", None)
    return "gone" if not h or not u.IsWindowVisible(C.c_void_p(h)) else "min" if u.IsIconic(C.c_void_p(h)) else "max" if u.IsZoomed(C.c_void_p(h)) else "normal"
def press(x, y): l, t = window()[:2]; u.SetCursorPos(l + x, t + y); time.sleep(.15); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.08); u.mouse_event(4, 0, 0, 0, 0)
def opened(kind, quick=False, scrolled=False):
    cfgd_ = cfgd; resolution(1920, 1080); os.makedirs(cfgd_, exist_ok=True)
    json.dump(dict(background_color=kind, theme="dark", glass_theme="dark", hide_taskbar=True, smart_hide=False, auto_hide=False, top_bar=False), open(cfgd_ + r"\config.json", "w"))
    open(cfgd_ + r"\run-without-installing.txt", "w").write(exe); open(cfgd_ + r"\setup-done", "w").write("1")
    import shutil
    if quick: shutil.rmtree(store, ignore_errors=True)
    p = subprocess.Popen([exe, "--settings"]); time.sleep(9)
    press(100, 149 if kind == "liquid" else 194); time.sleep(0.4 if quick else 8)
    if scrolled: wheel(6)
    return p
def done(p): subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
for kind in ("liquid", "system"):
    soft = kind == "liquid"
    at = dict(min=(51, 27), max=(73, 27), close=(29, 27)) if soft else dict(min=(927, 14), max=(969, 14), close=(1011, 14))
    want = dict(min="min", max="max", close="gone")
    for when in ("loaded", "loading", "scrolled"):
        for b in ("max", "min", "close"):
            p = opened(kind, quick=when == "loading", scrolled=when == "scrolled")
            press(*at[b]); time.sleep(3); print("CHECK", kind, when, b, state(), "OK" if state() == want[b] else "FAIL", flush=True); done(p)
    p = opened(kind)
    l, t = window()[:2]; u.SetCursorPos(l + 500, t + 12); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0)
    for i in range(1, 11): u.SetCursorPos(l + 500 + 8 * i, t + 12 + 5 * i); time.sleep(.03)
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.5)
    print("CHECK", kind, "drag moved", window()[0] - l, window()[1] - t, "OK" if window()[0] != l else "FAIL")
    press(500, 12); time.sleep(.05); press(500, 12); time.sleep(2); print("CHECK", kind, "double-click", state(), "OK" if state() == "max" else "FAIL")
    shot(kind + "-maxed")
    u.keybd_event(0x12, 0, 0, 0); u.keybd_event(0x73, 0, 0, 0); u.keybd_event(0x73, 0, 2, 0); u.keybd_event(0x12, 0, 2, 0); time.sleep(3)
    print("CHECK", kind, "alt+f4", state(), "OK" if state() == "gone" else "FAIL"); done(p)
    p = opened(kind); u.keybd_event(0x1B, 0, 0, 0); u.keybd_event(0x1B, 0, 2, 0); time.sleep(2); print("CHECK", kind, "esc", state()); done(p)
