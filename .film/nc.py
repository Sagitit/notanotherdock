from kit import *
import http.server, datetime
u.SystemParametersInfoW(0x9F, 1, None, 1); time.sleep(2); paper()
class AI(C.Structure): _fields_ = [("n", C.c_uint), ("on", C.c_int)]
a = AI(8, 1); u.SystemParametersInfoW(0x49, 8, C.byref(a), 0); u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 0)
sw = u.GetSystemMetrics(0); sh = u.GetSystemMetrics(1); print("Z STAT screen", sw, sh)
now = datetime.datetime.now(); D0 = now.date()
def ev(i, day, a, b, title, place=""):
    f = lambda m: (datetime.datetime.combine(D0, datetime.time()) + datetime.timedelta(days=day, minutes=m)).strftime("%Y%m%dT%H%M%S")
    return f"BEGIN:VEVENT\r\nUID:{i}\r\nDTSTART:{f(a)}\r\nDTEND:{f(b)}\r\nSUMMARY:{title}\r\n" + (f"LOCATION:{place}\r\n" if place else "") + "END:VEVENT\r\n"
m0 = now.hour * 60 + now.minute; q = (m0 // 30 + 1) * 30
ics = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n" + ev(1, 0, q, q + 30, "Design review", "Room 2") + ev(2, 0, q + 60, q + 105, "Lunch with Omar") + ev(3, 0, q + 180, q + 210, "Dentist") + ev(4, 1, 600, 660, "Team call", "Online") + ev(5, 1, 900, 930, "Pick up the car") + "END:VCALENDAR\r\n"
class S(http.server.BaseHTTPRequestHandler):
    def do_GET(s): b = ics.encode(); s.send_response(200); s.send_header("Content-Type", "text/calendar"); s.send_header("Content-Length", str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(s, *a): pass
threading.Thread(target=http.server.HTTPServer(("127.0.0.1", 8099), S).serve_forever, daemon=True).start()
def nc(): return {l.split("|")[0]: tuple(map(int, l.strip().split("|")[1:])) for l in open(r"D:\nc.txt")}
def cen(r): return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def editat(): return tuple(map(int, open(r"D:\nce.txt").read().split()))
def saved(): return json.load(open(cfgd + r"\config.json")).get("center_widgets")
right_ = (sw - 500, 0, sw, sh); full = (0, 0, sw, sh)
off = dict(weather=False, stocks=False, battery_hub=False)
def begin(name, **m):
    c = look(**dict(off, **m)); p = start("after", rf"D:\out\{name}", **c); time.sleep(8); return p, c
def openit(w=1.8): u.SetCursorPos(*mid("Clock")); time.sleep(.4); down(); time.sleep(w); u.SetCursorPos(sw // 2, 200); time.sleep(.5)
def shot_(n, box=full): pic(n, box)

u.SetCursorPos = nudge
import common, kit
def at(x, y): nudge(x, y); time.sleep(.35)
def clear(): at(sw - 33, 77); down(); time.sleep(1.5); at(sw // 2, 200)
