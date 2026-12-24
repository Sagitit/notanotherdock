from skit import *
# The weather panel: how soon it's there, the first time and later, in each style and at 125%.
out = r"D:\out\first"; os.path.exists(r"D:\song.txt") or open(r"D:\song.txt", "w").write("x"); T = dict(clock_seconds=True, stocks=False, claude_usage=False, codex_usage=False, resources=False, now_playing=False, battery_hub=False, weather=True); p = start("after", out, **look(**dict(T, background_color="acrylic")))
def go(tag, wait, **m):
    global p
    if p: stop(p)
    json.dump(dict(base, **look(**dict(T, **m))), open(cfgd + r"\config.json", "w")); p = subprocess.Popen([r"D:\run\after\dockhunt.exe"], env=dict(os.environ, TEMP=out, TMP=out, HARBOR_LIQUID_TEST="1")); time.sleep(wait); got = []
    for i in range(3):
        x, y = zmid("Widget weather"); nudge(x, y - 5); time.sleep(.5); t = time.time(); click(); seen = None
        while time.time() - t < 3:
            if menu_up(): seen = seen or round((time.time() - t) * 1000); break
            time.sleep(.001)
        fr = [(time.time() - t, ImageGrab.grab((max(0, x - 420), 300, x + 420, 1000))) for _ in range(14)]; got.append(seen)
        if i == 0: ks = fr[::2]; w_, h_ = ks[0][1].width // 2, ks[0][1].height // 2; sh = Image.new("RGB", (4 * (w_ + 4), 2 * (h_ + 4))); d = ImageDraw.Draw(sh); [(sh.paste(g.resize((w_, h_), Image.LANCZOS), (k_ % 4 * (w_ + 4), k_ // 4 * (h_ + 4))), d.text((k_ % 4 * (w_ + 4) + 4, k_ // 4 * (h_ + 4) + 4), f"{q * 1000:.0f} ms", fill=(255, 0, 0))) for k_, (q, g) in enumerate(ks)]; send("weather-" + tag, sh)
        time.sleep(.6); esc(2); off(); time.sleep(.6)
    say(tag, "ms until it's there", got); check(f"{tag}: at once, also the first time", all(g is not None and g < 120 for g in got), got); alive(p, tag)
def styles():
    for st in ("board", "flyouts", "tiles"):
        for wait in (14, 5): go(f"{st}-{wait}s", wait, background_color="acrylic", widget_style=st)
def scale():
    u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(4)
    try: [go(f"{st}-125", 14, background_color="acrylic", widget_style=st) for st in ("board", "flyouts", "tiles")]
    finally: u.SystemParametersInfoW(0x9F, 0, None, 1); time.sleep(3)
    # Still running when the scale changes.
    x, y = zmid("Widget weather"); nudge(x, y - 5); time.sleep(.5); t = time.time(); click()
    while not menu_up() and time.time() - t < 3: time.sleep(.001)
    say("after the scale changed back", round((time.time() - t) * 1000), "ms"); esc(2)
for f in (styles, scale): section(f)
done(p, out)
