exec(open(r".film\desk.py").read().split("# SCENES")[0])
def paper(name, color):
    im = Image.new("RGB", (1920, 1080), color); d = ImageDraw.Draw(im)
    # A little to see through the glass: stripes and discs.
    for x in range(-1080, 1920, 160): d.line([(x, 0), (x + 1080, 1080)], fill=tuple(max(0, min(255, c + (-45 if sum(color) > 380 else 45))) for c in color), width=60)
    for x, y, c in [(300, 200, (230, 80, 80)), (800, 420, (60, 170, 110)), (1400, 250, (70, 110, 230))]: d.ellipse([x - 170, y - 170, x + 170, y + 170], fill=c)
    p = rf"D:\{name}.bmp"; im.save(p); u.SystemParametersInfoW(20, 0, p, 3); time.sleep(6)
CARDS = ["calendar-medium@40,70", "clock-small@490,70", "weather-medium@720,70", "stocks-medium@1170,70", "batteries-small@1620,70",
 "usage-medium@40,320", "music-medium@490,320", "claude-small@940,320"]
def glass(tag):
    def run(p):
        move(960, 1000); time.sleep(15); full(tag + "-1-colourful")
        paper("light", (238, 236, 230)); full(tag + "-2-light-paper")
        paper("black", (14, 16, 24)); full(tag + "-3-dark-paper")
        u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(5)
        drag((140, 130), (900, 600), tag + "-4-dragging"); state(tag); full(tag + "-5-dropped")
    return run
def three(p):
    move(960, 700); time.sleep(15); cost("three glass widgets", p, 60); full("glass-cost")
def panel(p):
    move(960, 700); time.sleep(8); move(1840, 15); time.sleep(.5); btn(2); time.sleep(.1); btn(4); time.sleep(4); full("glass-center")
    c = center_cards()
    if "weather" in c: drag(c["weather"], (600, 600), "glass-ghost"); state("glass-center-drag"); full("glass-center-dropped")
scene("glass-dark", glass("glass-dark"), desktop_widgets=CARDS, center_widgets=[], move_hint_seen=True, liquid_widgets="glass")
scene("glass-light", glass("glass-light"), desktop_widgets=CARDS, center_widgets=[], move_hint_seen=True, liquid_widgets="glass", theme="light", glass_theme="light")
scene("glass-three", three, desktop_widgets=CARDS[:3], center_widgets=[], move_hint_seen=True, liquid_widgets="glass")
scene("glass-panel", panel, desktop_widgets=[], center_widgets=["calendar-medium", "weather-medium"], move_hint_seen=True, liquid_widgets="glass")
logs(out)
