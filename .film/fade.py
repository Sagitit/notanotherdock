from kit import *
which = sys.argv[1]; out = rf"D:\out\{which}"
# 125%, as on a display where the bar isn't a multiple of ten high.
print("Z STAT scale", u.SystemParametersInfoW(0x9F, 1, None, 1)); time.sleep(4)
w, h = 1920, 1080; im = Image.new("RGB", (w, h)); d = ImageDraw.Draw(im)
for x in range(w): d.line([(x, 0), (x, h)], fill=(150 + int(50 * math.sin(x / 300)), 110 + int(40 * math.sin(x / 210 + 2)), 215))
d.line([(300, 60), (340, 0)], fill=(255, 235, 230), width=6); im.save(r"D:\wall2.bmp"); u.SystemParametersInfoW(20, 0, r"D:\wall2.bmp", 3)
p = start(which, out, **look(bar_style="progressive")); time.sleep(4); r = rect("HarborDockTopBar"); print("Z STAT bar", r)
for theme in ("dark", "light"):
    for style in ("progressive", "blur", "clear", "solid"):
        conf(**look(theme, bar_style=style)); g = ImageGrab.grab((0, 0, 1920, 60)); send(f"{which}-{theme}-{style}", g)
        for x in (700, 760): print("Z STAT", theme, style, x, [sum(g.getpixel((x, y))) for y in range(44)])
conf(**look(bar_style="progressive")); subprocess.Popen(["notepad.exe"]); time.sleep(3); n = u.GetForegroundWindow(); u.ShowWindow(H(n), 3); time.sleep(2); send(which + "-window", ImageGrab.grab((0, 0, 1920, 120)))
stop(p); logs(out)
