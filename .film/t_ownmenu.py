from skit import *
import winreg
# The dock's own menu: from its icon in the bar, from the hidden icons, at 125%, with a dock at the side, with the bar off.
out = r"D:\out\ownmenu"; T = dict(top_bar=True, stocks=False, clock_seconds=True); p = start("after", out, **look(**T)); time.sleep(8); esc(1)
def hide(on):
    k_ = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Control Panel\NotifyIconSettings"); i = 0
    while True:
        try: n = winreg.EnumKey(k_, i)
        except OSError: break
        i += 1; s = winreg.OpenKey(k_, n, 0, winreg.KEY_ALL_ACCESS); winreg.SetValueEx(s, "IsPromoted", 0, winreg.REG_DWORD, 0 if on else 1)
def own(): return menu_up() and any("ettings" in n for n, _ in menu()) and any("Quit" in n for n, _ in menu())
def hangs(name, r):
    # Below (or above) what was clicked, near it, whole on the screen.
    m = rect("HarborDockMenu"); its = [q for _, q in menu()]; x0, x1 = min(q[0] for q in its), max(q[2] for q in its); y0, y1 = min(q[1] for q in its), max(q[3] for q in its); cx = (r[0] + r[2]) / 2
    near = min(abs(y0 - r[3]), abs(r[1] - y1)); check(name + ": hangs from it", x0 - 30 <= cx <= x1 + 30 and near < 60 and x0 >= 0 and x1 <= SW and y0 >= 0 and y1 <= SH, (r, (x0, y0, x1, y1), m)); snap(name)
def snap(name): send(re.sub(r"\W+", "-", name), ImageGrab.grab().resize((1280, 720), Image.LANCZOS))
def bar_(tag):
    for n in [n for n in parts() if n.startswith("Tray")]:
        for how, press in (("left", down), ("right", right)):
            r = parts()[n]; nudge(*cen(r)); time.sleep(.4); press(); time.sleep(.7)
            if own(): hangs(f"{tag} {how}", r); film(re.sub(r"\W+", "-", f"{tag}-{how}-shut"), [(.05, lambda: key(27))], (960, 0, 1920, 700), .6, 5) if how == "left" else None; esc(2); done_ = True
            else: say(tag, n, how, "isn't the dock's own"); esc(2); done_ = False
        if done_: return True
    check(tag + ": the dock's own icon is in the bar", False, list(parts())); snap(tag + " none"); return False
def hidden_(tag, zone):
    nudge(*cen(zone)); time.sleep(.4); down(); time.sleep(1.2); r = rect("HarborDockTrayOverflow"); say(tag, "panel", r)
    if not r or not visible("HarborDockTrayOverflow"): check(tag + ": panel opens", False, r); snap(tag + " no panel"); return
    snap(tag + " panel")
    for y in range(r[1] + 24, r[3] - 10, 38):
        for x in range(r[0] + 24, r[2] - 10, 38):
            if under(x, y) != "HarborDockTrayOverflow": continue
            nudge(x, y); time.sleep(.35); down(); time.sleep(.5)
            if own(): hangs(tag, zone); u.SetCursorPos(x, y); time.sleep(.2); check(tag + ": Escape closes it", (esc(1), time.sleep(.5), not menu_up())[-1]); return
            esc(2)
            if not visible("HarborDockTrayOverflow"): nudge(*cen(zone)); time.sleep(.4); down(); time.sleep(1)
    check(tag + ": the dock's own icon is in there", False); snap(tag + " none")
def each(tag, **m): conf(**look(**dict(T, **m))); time.sleep(2.5); return bar_(tag)
def shown():
    each("bar"); each("light", theme="light", glass_theme="light") ; each("side left", dock_edge="left"); each("side right", dock_edge="right")
def off_():
    conf(**look(**dict(T, top_bar=False))); time.sleep(3); off(); z = zones(); say("dock's zones", z)
    for n in [n for n in z if n.startswith("Tray")]:
        nudge(*zmid(n)); time.sleep(.5); down(); time.sleep(.6)
        if own(): hangs("bar off", zones()[n]); esc(2); return
        esc(2)
    say("own icon isn't in the dock's pill"); snap("bar off none")
def larger():
    u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(6)
    try: each("at 125"); hide(True); time.sleep(3); conf(**look(**T)); hidden_("hidden 125", parts()["Hidden"]) if "Hidden" in parts() else say("no hidden button", list(parts()))
    finally: u.SystemParametersInfoW(0x9F, 0, None, 1); time.sleep(4)
def behind():
    global p
    hide(True); stop(p); p = start("after", out, **look(**T)); time.sleep(8); say("parts", list(parts())); hidden_("hidden", parts()["Hidden"]) if "Hidden" in parts() else check("a button for the hidden icons", False, list(parts())); conf(**look(**dict(T, top_bar=False))); time.sleep(3); z = zones(); hidden_("hidden, bar off", z["Hidden"]) if "Hidden" in z else say("none in the dock", z)
for f in (shown, off_, behind, larger): section(f)
done(p, out)
