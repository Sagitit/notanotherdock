from tkit import *
paper(); out = r"D:\out\again"; open(r"D:\song.txt", "w").write("x"); p = start("after", out, **look()); time.sleep(8); off()
def weather():
    global p
    wide = lambda: (lambda r: r[2] - r[0])(parts()["Widget(Weather)"])
    for size in ("large", "medium", "large", "large"):
        conf(**look(bar_widgets=dict(weather=size))); time.sleep(3); a = wide(); stop(p); t = time.time(); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); got = []
        while time.time() - t < 150:
            time.sleep(3)
            try: got.append((round(time.time() - t), wide()))
            except Exception: continue
            if got[-1][1] == a and time.time() - t > 8: break
        pic("weather-" + size, (900, 0, 1920, 34)); check(f"weather {size} is back after a restart", got and got[-1][1] == a, (a, got[:3], got[-1:]))
u.GetKeyboardLayout.restype = C.c_size_t
def languages():
    subprocess.run(["powershell", "-c", "$l = New-WinUserLanguageList en-US; $l.Add('ar-SA'); $l.Add('de-DE'); Set-WinUserLanguageList $l -Force"]); q, a = app("Letter", 300, 200, 700, 500); front(a); time.sleep(4); typing = lambda: hex(u.GetKeyboardLayout(u.GetWindowThreadProcessId(H(a), None)) & 0xffff)
    conf(**look(background_color="acrylic")); time.sleep(3); front(a); got = []
    for i in range(40):
        want, code = (("Arabic", "0x401"), ("English", "0x409"))[i % 2]; at(*zmid("Language")); down(); m = menu_up(); time.sleep(.3); s = (time.time() % 1); r = next((r for n, r in menu() if want in n), None); fr = u.GetForegroundWindow(); u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.2); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.09); u.mouse_event(4, 0, 0, 0, 0); time.sleep(1.2); t = typing()
        if t != code: time.sleep(2); say("missed", i, want, "menu was up", m, "phase", round(s, 2), "front before", fr, "now", u.GetForegroundWindow(), a, "later", typing()); pic(f"missed-{i}")
        got.append(t == code); esc() if menu_up() else None
    check("40 picks from the language list", all(got), (sum(got), 40)); q.kill()
def panel():
    for st in ("tiles", "flyouts", "board"):
        conf(**look(background_color="acrylic", widget_style=st)); time.sleep(3); got = []
        for i in range(6):
            at(*zmid("Widget resources")); down(); time.sleep(.6); s = [r for n, r in menu() if n == "spot"]; r = max(s, key=lambda r: r[0]); u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.3); now = time.time(); ph = (.45, .95)[i % 2]; time.sleep(math.floor(now) + 1 + ph - now); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1); u.mouse_event(4, 0, 0, 0, 0); time.sleep(3); got.append((ph, visible("HarborDockSettings"))); shut(); esc(); at(60, 500); down()
        check(f"{st}: the panel's settings button, 6 clicks", all(g[1] for g in got), (got, s))
for f in (weather, languages, panel): section(f)
done(p, out)
