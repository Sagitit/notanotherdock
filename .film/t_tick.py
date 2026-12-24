from tkit import *
paper(); out = r"D:\out\tick"; open(r"D:\song.txt", "w").write("x"); p = start("after", out, **look(resources=True)); time.sleep(8); off()
def held(phase, ms):
    # One click, pressed at `phase` of a second and held for `ms`.
    now = time.time(); time.sleep(max(0, math.floor(now) + 1 + phase - now)); u.mouse_event(2, 0, 0, 0, 0); time.sleep(ms / 1000); u.mouse_event(4, 0, 0, 0, 0)
def wide(n): time.sleep(.7); r = parts()[n]; return r[2] - r[0]
def sizes(phase):
    got = []
    for n in ("Widget(Weather)", "Widget(Resources)"):
        at(*mid(n)); right(); time.sleep(.4)
        for i in range(8):
            want = "Small" if i % 2 == 0 else "Large"; r = next(r for m, r in menu() if want in m); u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.2); a = wide(n); held(phase, 100); b = wide(n); got.append(((b < a) if want == "Small" else (b > a)) or None if a != b else False)
        esc(2); off()
    return [bool(g) for g in got]
def go():
    # The menu gets new contents each second. Small/Large each time makes it change size.
    for name, ph in (("in the middle of a second", .45), ("while the clock ticks", .95)): g = sizes(ph); check(f"16 clicks {name} (100 ms each)", all(g), (sum(g), "of", len(g), g))
def kept():
    n = "Widget(Weather)"; at(*mid(n)); right(); time.sleep(.3); pick("Large"); time.sleep(.5); esc(2); off(); time.sleep(1.5); a = {x: r[2] - r[0] for x, r in parts().items() if "Widget" in x}; c = cfg().get("bar_widgets"); say("saved", c); global p
    stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(12); off(); time.sleep(3); b = {x: r[2] - r[0] for x, r in parts().items() if "Widget" in x}; check("sizes after a restart", a == b and cfg().get("bar_widgets") == c, (a, b, cfg().get("bar_widgets")))
u.GetKeyboardLayout.restype = C.c_size_t
def languages():
    ps = "$l = New-WinUserLanguageList en-US; $l.Add('ar-SA'); $l.Add('de-DE'); Set-WinUserLanguageList $l -Force"; subprocess.run(["powershell", "-c", ps]); q, a = app("Letter", 300, 200, 700, 500); front(a); time.sleep(4); typing = lambda: hex(u.GetKeyboardLayout(u.GetWindowThreadProcessId(H(a), None)) & 0xffff); D = {"liquid": (("Arabic", "0x401"), ("U.S.", "0x409")), "acrylic": (("Arabic", "0x401"), ("English", "0x409"))}
    for g in ("liquid", "acrylic"):
        conf(**look(background_color=g)); time.sleep(3); front(a)
        for ph in (.45, .95):
            got = []
            for want, code in D[g] * 4:
                at(*(mid("Language") if g == "liquid" else zmid("Language"))); down(); time.sleep(.3); r = next(r for m, r in menu() if want in m); u.SetCursorPos(int((r[0] + r[2]) / 2), int((r[1] + r[3]) / 2)); time.sleep(.2); held(ph, 100); time.sleep(1.2); got.append(typing() == code); esc() if menu_up() else None
            check(f"{g} language menu, 8 clicks at {ph}", all(got), got)
    q.kill()
def music():
    # The panel of a widget in the dock: a held click on its settings button.
    conf(**look(background_color="acrylic", widget_style="tiles")); time.sleep(3); got = []
    for ph in (.45, .95) * 3:
        at(*zmid("Widget resources")); down(); time.sleep(.6); say(menu()) if not got else None; r = [r for m, r in menu() if "Settings" in m or "settings" in m]; b = rect("HarborDockMenu")
        x, y = (int((r[-1][0] + r[-1][2]) / 2), int((r[-1][1] + r[-1][3]) / 2)) if r else (b[2] - 70, b[3] - 40); u.SetCursorPos(x, y); time.sleep(.3); pic("resources", b) if not got else None; held(ph, 100); time.sleep(2.5); got.append((ph, visible("HarborDockSettings"))); shut(); esc()
    check("resources panel: Settings opens each time", all(g[1] for g in got), got)
for f in (go, kept, languages, music): section(f)
done(p, out)
