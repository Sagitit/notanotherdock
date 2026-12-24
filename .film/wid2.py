from nc import *
L = ["calendar-large", "weather-large", "stocks-large", "batteries-large", "calendar-small", "weather-small", "stocks-small", "clock-small", "batteries-medium", "clock-medium"]
link = "http://127.0.0.1:8099/a.ics"
for th in ("dark", "light"):
    p, c = begin("s" + th, theme=th, calendar_links=link, center_widgets=L[:3]); openit(3.5); shot_("large1-" + th, right_)
    for i in range(12): u.SetCursorPos(sw - 200, 500); u.mouse_event(0x800, 0, 0, C.c_uint32(-120), 0); time.sleep(.05)
    time.sleep(1); shot_("large1b-" + th, right_); key(0x1B); time.sleep(1)
    conf(**dict(c, center_widgets=L[4:8] + ["batteries-medium", "clock-medium"])); openit(); shot_("small-" + th, right_); key(0x1B); time.sleep(1)
    conf(**dict(c, center_widgets=["batteries-large", "calendar-large"], calendar_links="")); openit(); shot_("large2-" + th, right_)
    if th == "dark":
        # A click beside the cards reaches what's below: the panel closes and Notepad takes it.
        key(0x1B); time.sleep(1); conf(**c); subprocess.Popen(["notepad.exe"]); time.sleep(3); h = u.GetForegroundWindow(); u.MoveWindow(H(h), sw - 900, 200, 860, 500, True); time.sleep(.5)
        film("opening", [(.3, lambda: u.SetCursorPos(*mid("Clock"))), (.7, click)], right_, 2.2, 7)
        u.SetCursorPos(sw - 700, 450); time.sleep(.4); ex = lambda c_: hex(u.GetWindowLongW(H(u.FindWindowW(c_, None)), -20)); b = C.create_unicode_buffer(99); hh = u.WindowFromPoint; hh.restype = H; hh.argtypes = [W.POINT]; g = hh(W.POINT(sw - 700, 450)); u.GetClassNameW(H(g), b, 99); print("Z STAT below", b.value); u.SetCursorPos(*cen(list(nc().values())[0])); time.sleep(.4); q = cen(list(nc().values())[0]); g = hh(W.POINT(*q)); u.GetClassNameW(H(g), b, 99); print("Z STAT on card", b.value)
        u.SetCursorPos(sw - 700, 450); time.sleep(.3); down(); time.sleep(.8); u.GetClassNameW(H(u.GetForegroundWindow()), b, 99); print("Z STAT front after", b.value); shot_("after-click", full); subprocess.run(["taskkill", "/IM", "notepad.exe"], capture_output=True); time.sleep(1)
        # One place only: with the weather in the bar, neither the list nor the gallery has it.
        conf(**dict(c, weather=True, center_widgets=["weather-medium", "calendar-medium", "stocks-small"])); openit(); print("Z STAT weather in bar", list(nc())); clear(); at(*editat()); down(); time.sleep(1.5); print("Z STAT gallery", list(nc())); shot_("gallery-less"); key(0x1B); time.sleep(.5); key(0x1B); time.sleep(.8)
        # And Settings' widgets page while weather is in the notification center.
        conf(**dict(c, center_widgets=["weather-medium", "calendar-medium"])); subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\sdark", TMP=r"D:\out\sdark")); time.sleep(5); r = rect("HarborDockSettings"); at(r[0] + 101, r[1] + 367); down(); time.sleep(1); shot_("settings", r); u.SetCursorPos(r[0] + 780, r[1] + 600)
        for i in range(14): u.mouse_event(0x800, 0, 0, C.c_uint32(-120), 0); time.sleep(.05)
        time.sleep(1.2); shot_("settings2", r)
        # The other glass types keep their calendar.
        u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); conf(**dict(c, background_color="acrylic", top_bar=False)); time.sleep(1); shot_("other")
    stop(p)
logs(r"D:\out\sdark")
