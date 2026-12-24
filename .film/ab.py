from dw import *
import dw
u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
rows = {}
for which in ("before", "after"):
    for th in ("dark", "light"):
        c = cfg(["battery", "weather"], "glass", th, battery_hub=True); c.pop("liquid_rim"); c.pop("liquid_dark"); c["liquid_bend"] = 24.0; c["liquid_blur"] = 1.0 if which == "before" else 1.6
        p = start(which, rf"D:\out\ab{which}{th}", **c); time.sleep(8); s = slots(); y = s["battery"][1]; x = max(v[2] for v in s.values()) + 8
        a = ImageGrab.grab((x - 330, y - 14, x + 390, y + 92)); rows[which, th] = a.resize((a.width * 2, a.height * 2), Image.LANCZOS); stop(p)
stack("glass-ab", [rows["before", "dark"], rows["after", "dark"], rows["before", "light"], rows["after", "light"]])
