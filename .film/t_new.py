from tkit import *
# Liquid glass: the bar's first icon, minimized windows in its menu, the words.
paper(); out = r"D:\out\new"; p = start("after", out, **look(show_running_apps=True)); time.sleep(6); off(); Z = (0, 0, 420, 34)
def big(n): send(n, ImageGrab.grab((0, 0, 120, 30)).resize((960, 240), Image.LANCZOS))
def windows():
    w = [app(f"Paper {i}", 260 + 220 * i, 90 + 60 * i, 640, 480)[1] for i in range(3)]; time.sleep(1); icon = lambda h: bool(u.IsIconic(H(h)))
    for i in (0, 2): cap(w[i], 0) if front(w[i]) is None else None; time.sleep(.3); click(); time.sleep(1.3)
    check("two are minimized", [icon(h) for h in w] == [True, False, True], [icon(h) for h in w]); at(*mid("Windows")); down(); time.sleep(.4); say("window menu", [n for n, _ in menu()]); pic("window-menu", (0, 0, 620, 460)); esc()
    for i in (2, 0):
        at(*mid("Windows")); down(); time.sleep(.2); film(f"back-{i}", [(.05, lambda: pick(f"Paper {i}"))], (0, 0, 1920, 1080), 1.6, 4, 2); time.sleep(1); check(f"Paper {i} is back and in front", not icon(w[i]) and u.GetForegroundWindow() == w[i], (icon(w[i]), u.GetForegroundWindow(), w))
    # All of them minimized: the menu still brings them back.
    u.keybd_event(0x5B, 0, 0, 0); time.sleep(.06); key(0x44); u.keybd_event(0x5B, 0, 2, 0); time.sleep(2); at(*mid("Windows")); down(); time.sleep(.3); say("menu after Win+D", [n for n, _ in menu()]); pic("after-wind", (0, 0, 620, 460)); pick("Paper 1"); time.sleep(1.6); check("one back after Win+D", not icon(w[1])); [u.PostMessageW(H(h), 0x10, 0, 0) for h in w]; time.sleep(1)
def choose(f):
    r, raw = show_row("bar_picture"); check("Choose can be clicked", raw and raw[7] == "true", raw); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
    for _ in range(40):
        d = u.FindWindowW("#32770", "Choose an icon for the top bar"); time.sleep(.25)
        if d: break
    check("the picture dialog opens", bool(d)); time.sleep(1.2); u.SendMessageW.restype = C.c_ssize_t
    ed = []
    def look_(h, _):
        b = C.create_unicode_buffer(99); u.GetClassNameW(H(h), b, 99)
        if b.value == "Edit" and u.IsWindowVisible(H(h)): ed.append(h)
        return True
    u.EnumChildWindows(H(d), EP(look_), None); say("edits", len(ed)); pic("dialog"); b = C.create_unicode_buffer(f); [u.SendMessageW(H(h), 0x0C, 0, b) for h in ed]; time.sleep(.4); u.PostMessageW(H(d), 0x111, 1, 0); time.sleep(2)
def icons():
    im = Image.new("RGBA", (256, 256), (0, 0, 0, 0)); d = ImageDraw.Draw(im); d.ellipse((10, 10, 246, 246), fill=(240, 60, 60, 255)); d.rectangle((110, 40, 146, 216), fill=(255, 230, 0, 255)); im.save(r"D:\colour.png")
    im = Image.new("RGBA", (300, 200), (0, 0, 0, 0)); d = ImageDraw.Draw(im); d.polygon([(150, 5), (290, 195), (10, 195)], fill=(0, 0, 0, 255)); im.save(r"D:\shape.png"); Image.new("RGB", (400, 400), (20, 120, 240)).save(r"D:\photo.jpg"); open(r"D:\broken.png", "w").write("this is not a picture"); Image.new("RGB", (5000, 5000), (0, 200, 0)).save(r"D:\huge.png"); Image.new("L", (12000, 10000), 90).save(r"D:\toobig.png")
    # A photo taken sideways: its top (blue) is on the left in the file, and it's marked as turned.
    im = Image.new("RGB", (4608, 3456), (230, 200, 40)); ImageDraw.Draw(im).rectangle((0, 0, 1500, 3456), fill=(20, 60, 230)); ex = Image.Exif(); ex[0x112] = 6; im.save(r"D:\sideways.jpg", exif=ex); im.transpose(Image.ROTATE_90).save(r"D:\plain.jpg")
    big("icon-dock"); r = settings(out); page(0); tab("Top bar"); r, raw = show_row("bar_icon"); say("row", raw); s = rect("HarborDockSettings"); pic("top-bar-page", s)
    def pick_kind(n): r, _ = show_row("bar_icon"); at((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); down(); time.sleep(.3); ok = pick(n); time.sleep(1); return ok
    pick_kind("Windows"); check("Windows icon saved", cfg().get("bar_icon") == "windows", cfg().get("bar_icon")); big("icon-windows"); pick_kind("Your own"); check("own saved", cfg().get("bar_icon") == "picture"); big("icon-none-yet")
    for f in ("colour", "shape"): choose(rf"D:\{f}.png"); say(f, cfg().get("bar_picture")); check(f + " is kept as a copy", "bar-icon" in (cfg().get("bar_picture") or "") and f in cfg()["bar_picture"]); time.sleep(.8); big("icon-" + f)
    pic("page-own", s)
    for f in ("huge.png", "sideways.jpg"): was = cfg().get("bar_picture"); choose("D:\\" + f); time.sleep(1.5); c = cfg().get("bar_picture") or ""; check(f"{f} is taken", c != was and "bar-icon" in c, c); big("icon-" + f[:-4]); say(f, Image.open(c).size if os.path.exists(c) else None, os.path.getsize(c) if os.path.exists(c) else None); [u.PostMessageW(H(d), 0x10, 0, 0) for d in win("#32770")]
    for f in ("broken.png", "toobig.png"): was = cfg().get("bar_picture"); choose("D:\\" + f); pic("after-" + f[:-4]); say(f, "before", was, "after", cfg().get("bar_picture")); esc(); [u.PostMessageW(H(d), 0x10, 0, 0) for d in win("#32770")]; time.sleep(.6)
    choose(r"D:\colour.png"); a = cfg()["bar_picture"]; os.remove(r"D:\colour.png"); shut(); at(*mid("Dock")); down(); check("the menu still opens from the icon", menu_up()); pic("menu-from-icon", (0, 0, 420, 400)); esc(); off()
    conf(**look("light", bar_icon="picture", bar_picture=a, bar_size="large")); time.sleep(1); big("icon-large"); global p
    stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(12); off(); big("icon-restarted"); check("copy is still there after a restart", os.path.exists(a), a); os.remove(a); conf(**look(bar_icon="picture", bar_picture=a)); stop(p); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(12); off(); big("icon-copy-gone"); alive(p, "with the copy gone")
def words():
    conf(**look()); at(*mid(part("Music"))); right(); say("size menu", [n for n, _ in menu()][:1]); check("heading in Title Case", any(n == "header:Now Playing" for n, _ in menu())); esc(); settings(out); page(4); time.sleep(.5); pic("tip-liquid", rect("HarborDockSettings")); shut(); conf(**look(background_color="acrylic")); settings(out); page(4); time.sleep(.5); pic("tip-acrylic", rect("HarborDockSettings")); shut()
for f in (windows, icons, words): section(f)
done(p, out)
