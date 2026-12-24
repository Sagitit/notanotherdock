from nc import *
link = "http://127.0.0.1:8099/a.ics"
for th in ("dark", "light"):
    p, c = begin(th, theme=th, calendar_links=link); openit(); time.sleep(2); key(0x1B); time.sleep(1); openit(); print("Z STAT", saved(), nc()); shot_("open-" + th, right_)
    clear(); e = editat(); print("Z STAT edit", e); u.SetCursorPos(*e); time.sleep(.3); down(); time.sleep(1.5); shot_("edit-" + th); print("Z STAT", nc())
    n = nc()
    if th == "dark" and "show clock-medium" in n:
        u.SetCursorPos(*cen(n["show clock-medium"])); time.sleep(.6); shot_("hover-" + th); down(); time.sleep(1); print("Z STAT after click", list(nc())[:7], saved())
        n = nc(); drag(cen(n["weather-medium"]), (cen(n["calendar-medium"])[0], cen(n["calendar-medium"])[1] - 20), lambda: shot_("drag", full)); print("Z STAT after drag", list(nc())[:7], saved())
        n = nc(); r = n["clock-small"]; drag((r[2] - 10, r[3] - 10), (r[2] + 110, r[3] - 6), lambda: shot_("size", right_)); print("Z STAT after size", list(nc())[:7], saved())
        n = nc(); k = next(x for x in n if x.startswith("batteries")); r = n[k]; at(r[0] + 5, r[1] + 5); down(); time.sleep(.8); print("Z STAT after remove", list(nc())[:7], saved()); shot_("removed")
        for ch in "stock": key(ord(ch.upper()))
        time.sleep(.8); shot_("search"); n = nc(); print("Z STAT", n)
        if "show stocks-small" in n: drag(cen(n["show stocks-small"]), cen(n["calendar-medium"] if "calendar-medium" in n else list(n.values())[0]), lambda: shot_("dragin")); print("Z STAT after drag in", list(nc())[:8], saved())
        n = nc(); at(*cen(n["done"])); down(); time.sleep(1); shot_("done", right_); was = saved()
        r = list(nc().values())[0]; at(*cen(r)); right(); shot_("menu", right_); key(0x1B); time.sleep(.5); key(0x1B); time.sleep(1)
        stop(p); E = dict(os.environ, TEMP=r"D:\out\x", TMP=r"D:\out\x"); os.makedirs(r"D:\out\x", exist_ok=True); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=E); time.sleep(12); openit(); print("Z STAT same after restart", saved() == was, list(nc())); shot_("again", right_)
    stop(p)
logs(r"D:\out\dark")
