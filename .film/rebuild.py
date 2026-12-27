# TEMPORARY: change one setting after another and look at every picture for a dock with parts missing.
from common import *
import common
common.TEST = "1"
BOX = (0, 900, 1920, 1080)
changes = [("icon_size", 58), ("icon_size", 48), ("magnification", 1.8), ("spacing", 14), ("pill_spacing", 14), ("padding", 14),
    ("corner_radius", 30), ("bottom_margin", 18), ("icon_style", "clay"), ("icon_shape", "circle"), ("indicator_style", "line"),
    ("animation_ms", 220), ("reduce_motion", True), ("reduce_motion", False), ("bounce_on_launch", False), ("reserve_space", False),
    ("show_in_recordings", False), ("show_in_recordings", True), ("background_color", "acrylic"), ("background_color", "liquid"),
    ("liquid_bend", 12.0), ("liquid_blur", 5.0), ("clock_seconds", False), ("resources", False), ("resources", True), ("codex_usage", False)]
u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
bare = ImageGrab.grab(BOX).convert("RGB")
def there(im):
    return ImageChops.difference(im, bare).convert("L").point(lambda v: 255 if v > 30 else 0).histogram()[255]
for which in ["before", "after"]:
    more = dict(background_color="liquid", show_in_recordings=True, liquid_bend=3.0, top_bar=False, codex_usage=True)
    p = start(which, rf"D:\out\re{which}", **more); time.sleep(3); u.SetCursorPos(960, 200)
    for key, value in changes:
        was = ImageGrab.grab(BOX).convert("RGB")
        more[key] = value
        frames = []
        json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
        t0 = time.time()
        while time.time() - t0 < 2.6:
            frames.append(ImageGrab.grab(BOX).convert("RGB"))
        time.sleep(.6)
        now = ImageGrab.grab(BOX).convert("RGB")
        full = min(there(was), there(now))
        scores = [there(f) / max(full, 1) for f in frames]
        low = min(range(len(scores)), key=scores.__getitem__)
        missing = sum(s < .8 for s in scores)
        print("Z STAT rebuild", which, key, value, "frames", len(frames), "with parts missing", missing, "lowest", round(scores[low], 2))
        if missing or key == "icon_size":
            sheet = Image.new("RGB", (1920, 3 * 180), (255, 0, 255))
            for i, f in enumerate([was, frames[low], now]): sheet.paste(f, (0, i * 180))
            send(f"re-{which}-{key}-{value}", sheet.resize((1280, 360)))
        if key in ("icon_size", "magnification"):
            # Every picture that differs from the one before it, up to 14.
            steps, last = [], was
            for i, f in enumerate(frames):
                if ImageChops.difference(f, last).convert("L").point(lambda v: 255 if v > 30 else 0).histogram()[255] > 300: steps.append(i)
                last = f
            steps = steps[:14]
            strip = Image.new("RGB", (900, 140 * (len(steps) + 1)), (255, 0, 255))
            for n, i in enumerate(steps): strip.paste(frames[i].crop((510, 40, 1410, 180)), (0, n * 140))
            strip.paste(now.crop((510, 40, 1410, 180)), (0, len(steps) * 140))
            print("Z STAT rebuild", which, key, value, "changing pictures", steps)
            send(f"st-{which}-{key}-{value}", strip)
    logs(rf"D:\out\re{which}")
    stop(p)
