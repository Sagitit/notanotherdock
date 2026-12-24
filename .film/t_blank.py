from tkit import *
# Search open in the dock while its background changes: the last release and now. Then typing goes on.
paper(); T = dict(resources=False, stocks=False, weather=False, search_shortcut="ctrl_space");
for which in ("before", "after"):
    out = r"D:\\out\\blank" + which; p = start(which, out, **look(background_color="acrylic", **T)); time.sleep(4)
    for a, b in (("acrylic", "mica"), ("mica", "acrylic"), ("acrylic", "theme"), ("acrylic", "spacing")):
        quick_conf(**look(background_color=a, **T)); time.sleep(3); at(60, 500); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.9); [key(ord(c)) for c in "NOTE"]; time.sleep(1.2); r = rect("HarborDockSearch"); box = (400, 960, 1520, 1080); x = ImageGrab.grab(box)
        quick_conf(**(look("light", background_color=a, **T) if b == "theme" else look(background_color=a, spacing=12.0, **T) if b == "spacing" else look(background_color=b, **T))); time.sleep(2); y = ImageGrab.grab(box); key(ord("P")); time.sleep(1); z = ImageGrab.grab(box); stack(f"{which}-{a}-{b}", [x, y, z]); esc(3); time.sleep(1); lit = lambda im: sum(im.crop(q).convert("L").point(lambda v: 255 if (v > 170 if b != "theme" or im is x else v < 90) else 0).histogram()[255] for q in [((560 if which == "before" else 560), 20, 1100, 80)]); say(which, a, b, "bright dots in the field", lit(x), lit(y), lit(z)); alive(p, f"{which} {a} {b}")
    stop(p)
say("FAILED:", bad)
