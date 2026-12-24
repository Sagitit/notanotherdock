from skit import *
# A widget is in one place only: the notification center, or the dock and the bar.
out = r"D:\out\place"; BASE = dict(clock_seconds=False, stocks=False, battery_hub=False, now_playing=False, claude_usage=False, codex_usage=False, resources=True); p = start("after", out, **look(**dict(BASE, weather=False, top_bar=False, center_widgets=["weather-medium", "clock-small"]))); time.sleep(7)
def openit(bar):
    nudge(*(mid("Clock") if bar else zmid("Clock"))); time.sleep(.4); down(); time.sleep(1.8); nudge(300, 420); time.sleep(.4)
def offers(bar):
    # What "Add widget" lists, from the right-click menu of a widget that's there.
    r = next(v for n, v in (parts() if bar else zones()).items() if n.startswith("Widget") and "eather" not in n); nudge((r[0] + r[2]) // 2, (r[1] + r[3]) // 2); time.sleep(.4); right(); m = [n for n, _ in menu()]
    if pick("Add widget", 3): time.sleep(.7); m = [n for n, _ in menu()]
    pic(f"menu-{'bar' if bar else 'dock'}-{len(glob.glob('x'))}"); esc(3); off(); return m
def onset():
    settings(out); page(5); time.sleep(.6); pic("settings", rect("HarborDockSettings")); r, raw = show_row("weather"); return r, raw
def there(bar): openit(bar); g = names(); esc(2); time.sleep(.5); return g
def center():
    for bar in (False, True):
        T = dict(BASE, weather=False, top_bar=bar, center_widgets=["weather-medium", "clock-small"]); conf(**look(**T)); time.sleep(2); m = offers(bar); say("offered", "bar" if bar else "dock", m); check(f"weather isn't offered by the menu ({'bar' if bar else 'dock'})", len(m) > 3 and not any("eather" in n for n in m) and any("tock" in n for n in m), m); check("it's in the notification center", "weather-medium" in there(bar), names())
    r, raw = onset(); say("Settings row", raw); nudge(rect("HarborDockSettings")[0] + 420, (r[1] + r[3]) // 2); time.sleep(.3); down(); time.sleep(.8); a = {x[1]: x[7] for x in rows() if x[0] == "row"}; say("inside", a); pic("settings-weather", rect("HarborDockSettings"))
    if "weather" in a: s, _ = spot("row", "weather"); nudge(s[2] - 18, (s[1] + s[3]) // 2); time.sleep(.3); down(); time.sleep(.6)
    check("its switch in Settings does nothing", cfg().get("weather") in (False, None) and a.get("weather") == "false", (cfg().get("weather"), a)); shut()
def gallery():
    conf(**look(**dict(BASE, weather=True, top_bar=True, center_widgets=["weather-medium", "clock-small"]))); time.sleep(2); g = there(True); check("with weather in the bar it isn't in the notification center", g == ["clock-small"], g); check("the list still remembers it", cfg()["center_widgets"] == ["weather-medium", "clock-small"], cfg().get("center_widgets")); openit(True); nudge(*editat()); time.sleep(.3); down(); time.sleep(1.3); z = nc(); check("nor in the gallery", not any("weather" in n for n in z) and "show stocks-small" in z, list(z)); pic("gallery"); esc(3); time.sleep(.6)
    # Taken off the bar while the panel is open, and put back.
    openit(True); quick_conf(**look(**dict(BASE, weather=False, top_bar=True, center_widgets=["weather-medium", "clock-small"]))); time.sleep(17); check("off the bar with the panel open: it comes in", "weather-medium" in names(), names()); quick_conf(**look(**dict(BASE, weather=True, top_bar=True, center_widgets=["weather-medium", "clock-small"]))); time.sleep(17); check("on the bar again: it goes", names() == ["clock-small"], names()); esc(3)
def switched():
    T = dict(BASE, weather=False, top_bar=True, center_widgets=["weather-medium", "clock-small", "stocks-small"]); conf(**look(**T)); there(True); c = cfg()["center_widgets"]
    for g in ("acrylic", "mica", "black"):
        c0 = cfg(); c0["background_color"] = COL.get(g, g); c0["resources"] = True; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(4); off(); z = zones(); check(f"{g}: weather isn't on the dock by itself", "Widget weather" not in z, list(z)); check(f"{g}: the list is kept", cfg().get("center_widgets") == c, cfg().get("center_widgets")); m = offers(False); check(f"{g}: weather can be added to the dock there", any("eather" in n for n in m), m); r = zmid("Clock"); nudge(*r); time.sleep(.3); down(); time.sleep(1.2); pic(f"calendar-{g}"); check(f"{g}: the calendar opens", visible("HarborDockCalendar")); esc(2)
        # Added there, then back to liquid glass.
        c0 = cfg(); c0["weather"] = g == "mica"; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(2.5); c0 = cfg(); c0["background_color"] = "liquid"; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(4); q = there(True); check(f"back from {g}: in one place", ("weather-medium" in q) != (g == "mica") and "clock-small" in q, q); alive(p, f"back from {g}"); c0 = cfg(); c0["weather"] = False; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(2)
    # Switched with the panel open and being edited.
    openit(True); nudge(*editat()); time.sleep(.3); down(); time.sleep(1); c0 = cfg(); c0["background_color"] = "acrylic"; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(3); pic("switched-while-editing"); alive(p, "switched while editing"); esc(3); time.sleep(.5); c0 = cfg(); c0["background_color"] = "liquid"; json.dump(c0, open(cfgd + r"\config.json", "w")); time.sleep(4); q = there(True); check("fine after it", "clock-small" in q, q); check("the list is as it was", cfg()["center_widgets"] == c, cfg()["center_widgets"])
for f in (center, gallery, switched): section(f)
done(p, out)
