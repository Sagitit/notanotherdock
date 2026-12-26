from common import *
import traceback
def read(f):
    out = {}
    try:
        for l in open(f, errors="replace"):
            a = l.strip().split("|")
            if len(a) >= 3: out["|".join(a[:-2])] = (int(a[-2]), int(a[-1]))
    except FileNotFoundError: pass
    return out
def move(x, y): u.SetCursorPos(int(x), int(y))
def click(): u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
def rclick(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0)
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0)
def rm(f):
    if os.path.exists(f): os.remove(f)
def find(d, key):
    if isinstance(d, dict):
        if key in d: return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None: return r
W_ = [("Weather", "weather", "weather"), ("Stocks", "stocks", "stocks"), ("Battery", "battery_hub", "batteries")]
def state(tag, name, flag, card):
    c = json.load(open(cfgd + r"\config.json", encoding="utf8"))
    on = bool(find(c, flag)); lst = find(c, "center_widgets") or []
    inc = any(w.startswith(card) for w in lst)
    print("Z STAT", tag, name, "saved: on_dock_or_bar", on, "listed_in_center", inc, "list", lst, flush=True)
def places(top):
    if top: return {k_.split(":")[1]: v for k_, v in read(r"D:\bar.txt").items() if ":" in k_}
    return {k_.split("|")[1]: v for k_, v in read(r"D:\spots.txt").items() if k_.startswith("widget|")}
def clock(top):
    if top: return read(r"D:\bar.txt")["clock"]
    return sorted((int(k_.split("|")[1]), v) for k_, v in read(r"D:\spots.txt").items() if k_.startswith("zone|"))[-1][1]
def open_center(top):
    rm(r"D:\cards.txt"); move(*clock(top)); time.sleep(1); click(); time.sleep(3)
def close(): esc(); time.sleep(.7); move(960, 500); time.sleep(1.2)
def pick(at_, label, tag):
    rm(r"D:\menu.txt"); move(*at_); time.sleep(1); rclick(); time.sleep(2)
    m = read(r"D:\menu.txt"); print("Z STAT", tag, "menu items", list(m), flush=True)
    hit = next((v for k_, v in m.items() if k_.lower() == label.lower()), None)
    small(tag + "-menu")
    # (A dock widget's menu is drawn this much higher than the harness works out; seen in the pictures.)
    if hit and tag.endswith("-in") and tag.startswith("nobar"): hit = (hit[0], hit[1] - 140)
    if hit is None: print("Z STAT", tag, "NO ITEM", label); close(); return False
    rm(r"D:\picked.txt"); rm(r"D:\moved.txt"); move(*hit); time.sleep(.6); print("Z STAT", tag, "click at", hit, "items", m, flush=True); small(tag + "-hover"); click(); time.sleep(3)
    for f in (r"D:\picked.txt", r"D:\moved.txt"):
        print("Z STAT", tag, f, open(f).read() if os.path.exists(f) else None, flush=True)
    return True
def small(n): send(n, ImageGrab.grab((0, 0, 1920, 1080)).resize((960, 540), Image.LANCZOS))
out = r"D:\out\moves"
for top in [t for t in (False, True) if not os.environ.get("SCENES") or ("bar" if t else "nobar") in os.environ["SCENES"].split()]:
    bar = "bar" if top else "nobar"
    for f in (r"D:\spots.txt", r"D:\bar.txt"): rm(f)
    p = start("after", out, weather=True, weather_city="London", stocks=True, battery_hub=True, resources=False, now_playing=False, claude_usage=False, codex_usage=False,
        center_widgets=["calendar-medium", "clock-small"], background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=top, show_in_recordings=False, magnification=1.25, auto_hide=False, show_running_apps=True, window_previews=False)
    try:
        move(960, 500); time.sleep(3)
        for name, flag, card in W_:
            tag = f"{bar}-{name}"
            print("Z STAT", tag, "start: places", list(places(top)), flush=True)
            at_ = places(top).get(name)
            if at_ is None: print("Z STAT", tag, "NOT THERE to begin with"); continue
            if not pick(at_, "Move to Notification Center", tag + "-in"): continue
            move(960, 500); time.sleep(1.5); state(tag + "-in", name, flag, card)
            open_center(top)
            cards = read(r"D:\cards.txt")
            print("Z STAT", tag, "after moving in: places", list(places(top)), "cards", list(cards), flush=True)
            small(tag + "-in-after")
            at_ = next((v for k_, v in cards.items() if k_.startswith(card)), None)
            if at_ is None: print("Z STAT", tag, "NO CARD"); close(); continue
            if not pick(at_, "Move to Top Bar" if top else "Move to Dock", tag + "-out"): continue
            state(tag + "-out", name, flag, card)
            print("Z STAT", tag, "after moving back: places", list(places(top)), "cards", list(read(r"D:\cards.txt")), flush=True)
            small(tag + "-out-after"); close()
            print("Z STAT", tag, "closed: places", list(places(top)), flush=True)
        # The gallery's line, with widgets in the dock or bar.
        open(r"D:\edit.txt", "w").close(); open_center(top); time.sleep(1)
        send(bar + "-gallery", ImageGrab.grab((0, 0, 1920, 1080)).resize((1600, 900), Image.LANCZOS))
        os.remove(r"D:\edit.txt"); close(); close()
    except Exception: traceback.print_exc()
    print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
logs(out)
