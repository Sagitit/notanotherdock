from tkit import *
paper(); out = r"D:\out\pan"; open(r"D:\song.txt", "w").write("x"); p = start("after", out, **look()); time.sleep(7); off(); R = (1240, 0, 1920, 900)
def quick():
    x, y = mid("Controls"); at(x, y); down(); off(); time.sleep(.6); pic("quick", R); check("quick settings open", visible("HarborDockQuickSettings")); at(x, y); down(); time.sleep(.5); check("and close on a second click", not visible("HarborDockQuickSettings"))
    at(x, y); down(); esc(); time.sleep(.5); check("Escape closes quick settings", not visible("HarborDockQuickSettings")); esc()
    at(x, y); down(); at(500, 600); down(); time.sleep(.5); check("a click outside closes it", not visible("HarborDockQuickSettings"))
    at(x, y); down(); q = rect("HarborDockQuickSettings"); say("quick", q)
    # Every button, one after another (each opens or switches something harmless on a test PC).
    b = list(map(int, open(r"D:\edit.txt").read().split())); at(*b); time.sleep(.2); down(); time.sleep(.9); pic("edit", R); before = cfg().get("quick_tiles"); L = 1920 - 12 - 292
    for i in range(3): at(L + 30, 38 + 2 * 76 + 20); down(); time.sleep(.6)
    pic("edit-removed", R); a_ = cfg().get("quick_tiles"); drag((L + 60, 60), (L + 60, 60 + 76)); say('tiles', before, a_, cfg().get('quick_tiles')); check('a control can be dragged', a_ != cfg().get('quick_tiles')); pic("edit-dragged", R); b = list(map(int, open(r"D:\edit.txt").read().split())); at(*b); down(); time.sleep(.8); pic("edit-done", R); alive(p, "quick settings edit"); esc(2); off(); down()
def notes():
    a = parts(); check("bell shows", "Bell" in a); x, y = mid("Bell"); at(x, y); down(); off(); time.sleep(.6); pic("notes", R); check("panel open", visible("HarborDockCalendar"))
    u.SetCursorPos(1700, 110); time.sleep(.5); at(1565, 87); pic('notes-hover', R); down(); check('one can be closed', visible('HarborDockCalendar')); say('bell', mid('Bell')); time.sleep(.6); pic("notes-one-gone", R)
    # Swiped away.
    drag((1700, 110), (1900, 110)); time.sleep(.6); pic("notes-swiped", R); u.SetCursorPos(1893, 62); time.sleep(.3); down(); time.sleep(1.2); pic("notes-cleared", R); say("parts", list(parts())); check("bell goes when all are cleared", "Bell" not in parts(), list(parts())); off(); down(); time.sleep(.6); check("panel closes", not visible("HarborDockCalendar"))
    x, y = mid("Clock"); at(x, y); down(); off(); time.sleep(.6); pic("calendar-empty", R); at(1700, 500); u.mouse_event(0x800, 0, 0, 120, 0); time.sleep(.6); pic("calendar-scrolled", R); esc(2); off(); down(); time.sleep(.4); check("calendar closes", not visible("HarborDockCalendar"))
def between():
    for _ in range(4):
        for n in ("Controls", "Clock", "Search", "Dock"): at(*mid(n)); click(); time.sleep(.35)
    time.sleep(.8); esc(3); off(); down(); time.sleep(.7); up = {c: visible(c) for c in ("HarborDockMenu", "HarborDockQuickSettings", "HarborDockCalendar", "HarborDockSearch")}; check("nothing left open after hopping", not any(up.values()), up); pic("after-hopping")
def windows_widgets():
    for st in ("board", "flyouts", "tiles"):
        for th in ("dark", "light"):
            conf(**look(th, background_color="acrylic", widget_style=st)); time.sleep(2.5); off(); pic(f"w-{st}-{th}", (0, 940, 1920, 1080)); z = [n for n in zones() if n.startswith("Widget")]
            if th == "dark":
                say(st, zones())
                for n in z:
                    if n not in zones(): continue
                    at(*zmid(n)); down(); time.sleep(1); ok = menu_up(); check(f"{st}: click opens {n}", ok); x = zmid(n)[0]; l = max(0, min(1920 - 520, x - 260))
                    pic(f"w-{st}-{n[7:]}", (l, 420, l + 520, 1080)); esc(); off(); down(); time.sleep(.3)
                    at(*zmid(n)); right(); ok = menu_up(); check(f"{st}: right-click menu {n}", ok, [m for m, _ in menu()][:3]); esc(2); off()
            alive(p, f"widgets {st} {th}")
    for edge in ("left", "right"): conf(**look(background_color="acrylic", dock_edge=edge)); time.sleep(2.5); off(); pic("w-side-" + edge)
    conf(**look(background_color="acrylic")); time.sleep(2); z = [n for n in zones() if n.startswith("Widget")]; a = zmid(z[0]); drag(a, (a[0] + 500, a[1]), lambda: pic("w-drag", (0, 940, 1920, 1080)), 40); pic("w-dragged", (0, 940, 1920, 1080)); say(z, "->", [n for n in zones() if n.startswith("Widget")]); alive(p, "dragging a dock widget")
for f in (quick, notes, between, windows_widgets): section(f)
done(p, out)
