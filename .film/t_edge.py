from tkit import *
# A full dock on a small screen: does it stay on the screen, at rest and with the mouse on its icons?
which = sys.argv[1]; out = r"D:\out\edge" + which; paper(); open(r"D:\song.txt", "w").write("x"); dm.w, dm.h = 1366, 768; u.ChangeDisplaySettingsW(C.byref(dm), 0); time.sleep(4)
B = dict(background_color="acrylic", clock_seconds=True, codex_usage=False, claude_usage=False, widget_order=["left:music", "left:weather", "right:resources", "right:stocks", "right:battery"]); p = start(which, out, **look(**B)); time.sleep(8)
for mag in (1.0, 1.25, 1.6):
    conf(**look(**dict(B, magnification=mag))); time.sleep(3); off(); time.sleep(1.5); pic(f"rest-{mag}", (0, 628, 1366, 768)); say(mag, "rest", zones())
    for x in (420, 640, 830): u.SetCursorPos(x, 735); time.sleep(.1); u.mouse_event(1, 1, 0, 0, 0); time.sleep(1.4); pic(f"over-{mag}-{x}", (0, 628, 1366, 768)); say(mag, x, {k: v for k, v in zones().items() if k in ("Apps", "Clock")})
done(p, out)
