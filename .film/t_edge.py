from tkit import *
# A full dock on a small screen: does it stay on the screen, at rest and with the mouse on its icons?
which = sys.argv[1]; out = r"D:\out\edge" + which; paper(); open(r"D:\song.txt", "w").write("x"); dm.w, dm.h = 1366, 768; u.ChangeDisplaySettingsW(C.byref(dm), 0); time.sleep(4)
B = dict(top_bar=False, background_color="acrylic", clock_seconds=True, codex_usage=False, claude_usage=False, widget_order=["left:music", "left:weather", "right:resources", "right:stocks", "right:battery"]); p = start(which, out, **look(**B)); time.sleep(8)
runs = [(a, m_) for a in ("color", "glass") for m_ in (1.25, 1.6, 3.0)] if which == "after" else [("board", m_) for m_ in (1.25, 1.6, 3.0)] + [("flyouts", 1.6), ("tiles", 1.6), ("flyouts", 3.0), ("tiles", 3.0)] if which == "after" else [("board", 3.0)]
for st, mag in runs:
    conf(**look(**dict(B, magnification=mag, **(dict(background_color="liquid", liquid_widgets=st) if st in ("color", "glass") else dict(widget_style=st))))); time.sleep(3); u.SetCursorPos(683, 300); time.sleep(2.2); name = f"{st}-{mag}"; rows_ = [ImageGrab.grab((0, 608, 1366, 768))]; right_ = []
    for x in (410, 520, 640, 740, 830): u.SetCursorPos(x, 735); time.sleep(.1); u.mouse_event(1, 1, 0, 0, 0); time.sleep(1.6); rows_.append(ImageGrab.grab((0, 608, 1366, 768))); right_.append((zones().get("Clock") or (0, 0, 0))[2])
    # Sweeping over the icons and off again.
    for x in list(range(380, 900, 8)) + list(range(900, 380, -8)): u.SetCursorPos(x, 735); u.mouse_event(1, 1, 0, 0, 0); time.sleep(.012)
    rows_.append(ImageGrab.grab((0, 608, 1366, 768))); u.SetCursorPos(683, 300); time.sleep(1.8); rows_.append(ImageGrab.grab((0, 608, 1366, 768))); stack(name, rows_); r_ = rect("HarborDockWindow"); say(name, right_, r_); which == "after" and check(name + ": the clock stays on the screen", max(right_) <= 1366, right_); check(name + ": back as it was", far(rows_[0].crop((380, 100, 860, 150)), rows_[-1].crop((380, 100, 860, 150)), 40)[0] < 300, far(rows_[0].crop((380, 100, 860, 150)), rows_[-1].crop((380, 100, 860, 150)), 40))
done(p, out)
