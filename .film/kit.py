from common import *
wid = dict(now_playing=True, weather=True, weather_city="London", resources=True, stocks=True, stocks_symbols="AAPL, MSFT, NVDA", battery_hub=True, claude_usage=True, codex_usage=True)
def look(theme="dark", **m): return dict(dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=45.0, liquid_dark=9.0, glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=True, magnification=1.25), **dict(wid, **m))
def conf(**m):
    json.dump(dict(base, **m), open(cfgd + r"\config.json.tmp", "w"))
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); break
        except PermissionError: time.sleep(.05)
    time.sleep(2.5)
def parts():
    got = {}
    for l in open(r"D:\parts.txt"):
        n, *r = l.strip().split("|"); got[n] = tuple(map(int, r))
    return got
def mid(n): r = parts()[n]; return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def right(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.2)
def away(): at(300, 700); down()
def key(v): u.keybd_event(v, 0, 0, 0); u.keybd_event(v, 0, 2, 0); time.sleep(.12)
def rect(c):
    h = u.FindWindowW(c, None)
    if not h: return None
    r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); return r.left, r.top, r.right, r.bottom
def drag(a, b, hold=None, steps=24):
    u.SetCursorPos(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.1)
    for i in range(1, steps + 1): u.SetCursorPos(int(a[0] + (b[0] - a[0]) * i / steps), int(a[1] + (b[1] - a[1]) * i / steps)); time.sleep(.02)
    time.sleep(.35)
    if hold: hold()
    u.mouse_event(4, 0, 0, 0, 0); time.sleep(.9)
def stack(name, rows):
    im = Image.new("RGB", (max(r.width for r in rows), sum(r.height + 6 for r in rows)))
    y = 0
    for r in rows: im.paste(r, (0, y)); y += r.height + 6
    send(name, im)
