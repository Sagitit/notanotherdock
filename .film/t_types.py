from tkit import *
paper(); out = r"D:\out\types"; p = start("after", out, **look(display="main")); time.sleep(6); r = settings(out); W0 = work(); say("work area with the bar", W0, stat(p))
KIN = ["system", "liquid", "acrylic", "mica", "clear", "black"]
def choose(kind):
    page(0); tab("Background"); r, raw = show_row("background"); opts = raw[6][7:].split(","); i = opts.index(kind); n = len(opts)
    # The pictures: three or so to a row.
    s = rect("HarborDockSettings")
    for cols in (n, 3, 4, 2):
        rows_ = -(-n // cols); x = r[0] + (r[2] - r[0]) * (2 * (i % cols) + 1) // (2 * cols); y = r[1] + (r[3] - r[1]) * (2 * (i // cols) + 1) // (2 * rows_)
        at(x, y - 8); down(); time.sleep(.9)
        now = cfg()["background_color"]
        if now == {"clear": "#FFFFFF14", "black": "#000000FF"}.get(kind, kind): return True
    return False
def round_trip():
    for j, kind in enumerate(["acrylic", "liquid", "mica", "liquid", "system", "liquid", "clear", "liquid", "black", "liquid"]):
        ok = choose(kind); check(f"{j} choosing {kind} by its picture", ok, cfg()["background_color"]); time.sleep(1.2); lit = kind == "liquid"
        check(f"{j} {kind}: bar {'there' if lit else 'gone'}", visible("HarborDockTopBar") == lit); check(f"{j} {kind}: windows' room", (work()[1] > 0) == lit, work())
        if j < 5: pic(f"t{j}-{kind}")
    say("after ten changes", stat(p))
def many():
    a = stat(p)
    for j in range(25): conf(**look(background_color="acrylic")); conf(**look())
    time.sleep(4); b = stat(p); say("25 times back and forth", a, "->", b); check("no growth from switching glass", b["handles"] - a["handles"] < 150 and b["mb"] - a["mb"] < 40, (a, b)); alive(p, "after switching")
def themes():
    shut() if visible("HarborDockSettings") else None
    for g in KIN:
        for th in ("dark", "light"):
            conf(**look(th, background_color={"clear": "#FFFFFF14", "black": "#000000FF"}.get(g, g))); off(); time.sleep(.6); pic(f"desk-{g}-{th}", (0, 900, 1920, 1080))
def options():
    # Things that change with liquid glass on: every option of the bar and the widgets' row off and on.
    for m in (dict(top_bar=False), dict(dock_edge="left"), dict(dock_edge="right"), dict(reserve_space=True), dict(auto_hide=True), dict(status_area=False), dict(reduce_motion=True), dict(hide_taskbar=False), dict(bar_size="large", bar_style="solid"), dict(clock_seconds=True, bar_date=False, bar_search=False, bar_window_menu=False), dict(oled_care=True)):
        conf(**look(**m)); time.sleep(1.5); off(); pic("opt-" + "-".join(m)); say(m, "work", work(), "bar", bar())
    conf(**look()); time.sleep(1)
def search():
    for g in ("liquid", "acrylic"):
        for mode in (dict(), dict(search_whole_dock=True), dict(search_floating=True)):
            conf(**look(background_color=g, search_shortcut="ctrl_space", **mode)); time.sleep(1); n = "-".join(mode) or "dock"
            if g == "liquid": at(*mid("Search")); down()
            else: at(960, 955); u.keybd_event(0x11, 0, 0, 0); key(0x20); u.keybd_event(0x11, 0, 2, 0); time.sleep(.8)
            if not visible("HarborDockSearch"): say("search not open", g, n); continue
            for ch in "NOTE": key(ord(ch))
            time.sleep(1.8); pic(f"search-{g}-{n}"); key(0x28); key(0x26); time.sleep(.3)
            for _ in range(4): key(8)
            time.sleep(.8); pic(f"search-empty-{g}-{n}"); esc(2); time.sleep(.6); check(f"search closes: {g} {n}", not visible("HarborDockSearch")); off(); time.sleep(.4); tb = u.FindWindowW("Shell_TrayWnd", None); pic(f"search-after-{g}-{n}", (0, 900, 1920, 1080))
    for i in range(8): conf(**look()) if i == 0 else None; at(*mid("Search")); down(); esc(2)
    alive(p, "after search")
for f in (round_trip, many, themes, options, search): section(f)
done(p, out)
