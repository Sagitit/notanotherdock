from tkit import *
# Windows' own animations and shadows on, as on a real PC.
a = (C.c_uint * 2)(8, 1); u.SystemParametersInfoW(0x49, 8, a, 0); os.environ["HARBOR_LAMP_LOG"] = "1"; paper(); out = r"D:\out\mini"
p = start("after", out, **look(show_running_apps=True, lamp_style="genie", window_previews=True)); time.sleep(6)
w = [app(f"Paper {i}", 260 + 220 * i, 90 + 60 * i, 640, 480) for i in range(3)]; hs = [x[1] for x in w]; time.sleep(3)
def lamp(): return "".join(open(f, errors="replace").read() for f in glob.glob(out + "/**/harbor-lamp.log", recursive=True))
icon = lambda h: bool(u.IsIconic(H(h)))
def film3(name, act, secs=1.0): u.SetCursorPos(960, 640); time.sleep(.3); film(name, [(.05, act)], (0, 0, 1920, 1080), secs, 4, 2)
def one():
    for g in ("liquid", "acrylic"):
        for style in ("genie", "scale"):
            conf(**look(show_running_apps=True, background_color=g, lamp_style=style)); time.sleep(1); front(hs[1]); n = len(lamp()); cap(hs[1], 0); time.sleep(.4); act = click
            film(f"min-{g}-{style}", [(.05, act)], (0, 0, 1920, 1080), 1.0, 4, 2); time.sleep(1.2); check(f"{g} {style}: minimized", icon(hs[1])); pic(f"down-{g}-{style}"); u.PostMessageW(H(hs[1]), 0x112, 0xF120, 0); time.sleep(1.5); check(f"{g} {style}: restored", not icon(hs[1])); say(g, style, "log", lamp()[n:][-700:].replace("\n", " // ")); pic(f"restored-{g}-{style}") if style == "genie" else None
def all_():
    conf(**look(show_running_apps=True, lamp_style="genie")); time.sleep(1); wind = lambda: (u.keybd_event(0x5B, 0, 0, 0), time.sleep(.06), key(0x44), u.keybd_event(0x5B, 0, 2, 0))
    film3("wind-away", wind, 1.2); time.sleep(1.5); check("Win+D minimizes all", all(map(icon, hs)), list(map(icon, hs))); pic("wind-desktop"); film3("wind-back", wind, 1.2); time.sleep(2); check("Win+D brings all back", not any(map(icon, hs)), list(map(icon, hs))); pic("wind-back-after")
    for i in range(12): wind(); time.sleep(.45)
    time.sleep(3); say("after fast Win+D", list(map(icon, hs))); alive(p, "fast Win+D"); pic("after-fast"); say("effect windows", [(r.left, r.top, r.right, r.bottom, bool(u.IsWindowVisible(H(h)))) for h in win("HarborDockLamp") for r in [W.RECT()] if u.GetWindowRect(H(h), C.byref(r)) or 1])
    for h in hs: u.ShowWindow(H(h), 9)
def bar_buttons():
    front(hs[2]); time.sleep(.5); at(*mid("Windows")); down(); say("window menu", [n for n, _ in menu()]); pic("window-menu", (0, 0, 620, 420)); pick("Minimize"); time.sleep(1.5); check("Minimize from the bar", icon(hs[2])); u.ShowWindow(H(hs[2]), 9); time.sleep(1.2); front(hs[0]); time.sleep(.6); at(*mid("Windows")); down(); pick("Paper 2"); time.sleep(1.5); check("the list brings a window to the front", u.GetForegroundWindow() == hs[2], (u.GetForegroundWindow(), hs))
    at(*mid("Windows")); down(); pick("Maximize"); time.sleep(1.2); check("Maximize from the bar", bool(u.IsZoomed(H(hs[2])))); pic("maximized"); at(*mid("Windows")); down(); pick("Restore"); time.sleep(1); check("restore size from the bar", not u.IsZoomed(H(hs[2])))
    at(*mid("App")); down(); pic("app-menu", (0, 0, 620, 420)); say("app menu", [n for n, _ in menu()]); esc()
    q, h = app("Bye", 500, 300, 500, 300); front(h); time.sleep(1.2); at(*mid("App")); down(); pick("Close Window"); time.sleep(1.5); check("Close Window from the bar", not u.IsWindow(H(h)))
    at(*mid("Dock")); down(); pic("dock-menu", (0, 0, 620, 480)); say("dock menu", [n for n, _ in menu()]); pick("Restart PC"); time.sleep(.8); say("asks", [n for n, _ in menu()]); pic("ask", (0, 0, 620, 420)); check("restart asks first", any("Cancel" in n for n, _ in menu())); pick("Cancel"); time.sleep(.5)
def hide():
    conf(**look(auto_hide=True, smart_hide=False, show_running_apps=True)); off(); time.sleep(2.5); pic("hidden"); u.SetCursorPos(960, 1079); time.sleep(1.2); pic("shown"); off(); time.sleep(2); conf(**look()); time.sleep(1)
for f in (one, all_, bar_buttons, hide): section(f)
for q, _ in w: q.kill()
done(p, out)
