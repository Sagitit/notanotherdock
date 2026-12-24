from tkit import *
paper(); out = r"D:\out\lang"
ps = lambda c: subprocess.run(["powershell", "-c", c], capture_output=True, text=True).stdout.strip()
def langs(*l): say("languages", ps("$l = New-WinUserLanguageList " + l[0] + "; " + "".join(f"$l.Add('{x}'); " for x in l[1:]) + "Set-WinUserLanguageList $l -Force; (Get-WinUserLanguageList).InputMethodTips -join ' '")); time.sleep(3)
u.GetKeyboardLayout.restype = C.c_size_t
def typing(h): return hex(u.GetKeyboardLayout(u.GetWindowThreadProcessId(H(h), None)) & 0xffff)
langs("en-US")
q, a = app("Letter", 300, 200, 700, 500)
p = start("after", out, **look()); time.sleep(5); R = (1100, 0, 1920, 420)
check("one keyboard: no badge", part("Language") is None, list(parts()))
langs("en-US", "ar-SA", "de-DE"); front(a); time.sleep(3)
def bar_menu():
    check("three keyboards: badge", part("Language") is not None, list(parts())); pic("bar", (900, 0, 1920, 34)); say("app types in", typing(a))
    for want, code in (("Arabic", "0x401"), ("German", "0x407"), ("U.S.", "0x409")):
        at(*mid("Language")); down(); time.sleep(.5)
        if want == "Arabic": pic("menu", R); say("menu", [n for n, _ in menu()])
        off() if False else None
        ok = pick(want); time.sleep(1.3); check(f"picking {want} changes the app's language", ok and typing(a) == code, typing(a))
        b = parts()["Language"]; send("badge-" + want.strip("."), ImageGrab.grab((b[0] - 20, 0, b[2] + 20, 32)).resize(((b[2] - b[0] + 40) * 4, 128), Image.LANCZOS))
        check("the app still has the focus", u.GetForegroundWindow() == a, u.GetForegroundWindow())
def name():
    at(*mid("Language")); down(); pick("Show Language Name"); time.sleep(1.2); pic("named", (900, 0, 1920, 34)); check("language name saved", cfg().get("bar_language_name") is True, cfg().get("bar_language_name"))
    for w in ("Arabic", "German"): at(*mid("Language")); down(); pick(w); time.sleep(1.2); pic("named-" + w, (900, 0, 1920, 34))
    at(*mid("Language")); down(); time.sleep(.4); pic("menu-named", R); pick("Hide Language Name"); time.sleep(1); check("name off again", cfg().get("bar_language_name") is False)
def keys():
    # Windows' own way, Win+Space.
    front(a); was = typing(a); u.keybd_event(0x5B, 0, 0, 0); key(0x20); u.keybd_event(0x5B, 0, 2, 0); time.sleep(1.5); say("Win+Space", was, "->", typing(a)); check("Win+Space still works", was != typing(a)); pic("after-winspace", (900, 0, 1920, 34))
    # The menu opened and closed with nothing picked, by a second click, Escape and a click elsewhere.
    was = typing(a)
    at(*mid("Language")); down(); check("menu opens", menu_up()); down(); time.sleep(.5); check("a second click closes it", not menu_up())
    at(*mid("Language")); down(); esc(); time.sleep(.4); check("Escape closes it", not menu_up())
    at(*mid("Language")); down(); at(500, 400); down(); time.sleep(.4); check("a click elsewhere closes it", not menu_up()); check("nothing changed", typing(a) == was)
    for i in range(12): at(*mid("Language")); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.09)
    time.sleep(1); esc(2); alive(p, "after fast clicks on the badge")
    # Gliding along the bar with a menu open.
    at(*mid("Language")); down(); 
    for n in ("Network", "Widget(Stocks)", "Language", "Dock", "Language"):
        if n in parts(): u.SetCursorPos(*mid(n)); time.sleep(.7); say("over", n, [m for m, _ in menu()][:4])
    pic("glided", R); check("back on the badge shows its own menu", any(m.startswith("source:") for m, _ in menu())); esc(2)
def in_settings():
    r = settings(out); at(*mid("Language")); down(); pick("Arabic"); time.sleep(1); pic("settings-arabic", (900, 0, 1920, 34)); 
    page(6); shut(); front(a)
    at(*mid("Language")); down(); pick("U.S."); time.sleep(1)
def light(): conf(**look("light")); at(*mid("Language")); down(); time.sleep(.5); pic("menu-light", R); esc()
def others():
    # In the dock, with the other glass types.
    conf(**look(background_color="acrylic")); time.sleep(3); front(a); z = zones(); say("zones", z); check("the label is in the dock", "Language" in z, z)
    D = (900, 560, 1920, 1080); pic("dock", (600, 940, 1920, 1080))
    for want, code in (("Arabic", "0x401"), ("German", "0x407"), ("English", "0x409")):
        at(*zmid("Language")); down(); time.sleep(.5)
        if want == "Arabic": pic("dock-menu", D); say("menu", [n for n, _ in menu()])
        ok = pick(want); time.sleep(1.4); off(); time.sleep(.6); check(f"dock: picking {want}", ok and typing(a) == code, typing(a)); pic("dock-" + want, (1200, 980, 1920, 1080))
    at(*zmid("Language")); right(); pic("dock-right", D); say("right", [n for n, _ in menu()]); esc()
    conf(**look(background_color="acrylic", dock_edge="left")); time.sleep(3); pic("side", (0, 0, 500, 1080)); at(*zmid("Language")); down(); time.sleep(.5); pic("side-menu", (0, 300, 600, 1080)); esc()
def back_to_one():
    conf(**look()); time.sleep(2); langs("en-US"); front(a); time.sleep(4); check("one keyboard again: badge gone", part("Language") is None, list(parts())); pic("one-again", (900, 0, 1920, 34))
    langs("en-US", "ar-SA"); front(a); time.sleep(4); check("and back", part("Language") is not None)
for f in (bar_menu, name, keys, in_settings, light, others, back_to_one): section(f)
q.kill(); done(p, out)
