from kit import *
out = r"D:\out\sets"; p = start("after", out, **look())
for theme in ("dark", "light"):
    conf(**look(theme))
    subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4)
    r = rect("HarborDockSettings"); print("Z STAT settings", r); pic("settings-" + theme, r)
    x, y = r[0] + (r[2] - r[0]) * 2 // 3, r[1] + (r[3] - r[1]) // 2
    for i in range(7): u.SetCursorPos(x, y); u.mouse_event(0x800, 0, 0, C.c_ulong(-480 & 0xffffffff), 0); time.sleep(.9); pic(f"settings-{theme}-{i}", r)
    u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
stop(p); logs(out)
