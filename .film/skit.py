# TEMPORARY: helpers for the notification center's widgets.
from tkit import *
import http.server, datetime, random
a_ = (C.c_uint * 2)(8, 1); u.SystemParametersInfoW(0x49, 8, a_, 0); u.SystemParametersInfoW(0x1043, 0, C.c_void_p(1), 0); paper()
VX, VY, VW, VH = (u.GetSystemMetrics(i) for i in (76, 77, 78, 79)); SW, SH = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
def nudge(x, y): u.SetCursorPos(int(x) + 1, int(y)); u.mouse_event(1, C.c_uint32(-1), 0, 0, 0)
def at(x, y): nudge(x, y); time.sleep(.35)
class Srv(http.server.BaseHTTPRequestHandler):
    hits = []
    def do_GET(s):
        Srv.hits.append(s.path); f = PAGES.get(s.path)
        if s.path == "/hang": time.sleep(40)
        if s.path == "/moved": s.send_response(302); s.send_header("Location", "/a.ics"); s.end_headers(); return
        b = (f() if callable(f) else f or "nothing here").encode("utf8"); s.send_response(200 if f else 404); s.send_header("Content-Type", "text/calendar"); s.send_header("Content-Length", str(len(b))); s.end_headers()
        try: s.wfile.write(b)
        except OSError: pass
    def log_message(s, *a): pass
now = datetime.datetime.now(); D0 = datetime.datetime.combine(now.date(), datetime.time()); F = "%Y%m%dT%H%M%S"
def ev(i, start, mins, title, *extra, z=""): return "\r\n".join(["BEGIN:VEVENT", f"UID:{i}", f"DTSTART{z}:{start.strftime(F)}", f"DTEND{z}:{(start + datetime.timedelta(minutes=mins)).strftime(F)}", f"SUMMARY:{title}", *extra, "END:VEVENT", ""])
def cal(*e): return "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n" + "".join(e) + "END:VCALENDAR\r\n"
soon = D0 + datetime.timedelta(hours=now.hour + 1); PAGES = {"/a.ics": cal(ev(1, soon, 30, "Design review", "LOCATION:Room 2"), ev(2, soon + datetime.timedelta(minutes=60), 45, "Lunch with Omar"), ev(3, D0 + datetime.timedelta(days=1, hours=10), 60, "Team call")), "/page": "<html>hello</html>", "/empty.ics": cal()}
threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 8099), Srv).serve_forever, daemon=True).start()
LINK = "http://127.0.0.1:8099"; OFF = dict(weather=False, stocks=False, battery_hub=False, clock_seconds=True)
def raw():
    # The dock may be writing it: whole once the panel's own line (the last) is there.
    for _ in range(20):
        t = table(r"D:\nc.txt")
        if t and t[-1][0] == "panel" and len(t[-1]) == 5: break
        time.sleep(.03)
    return [(r[0], tuple(map(int, r[1:5]))) for r in t if len(r) == 5]
def nc(): return dict(raw())
def cards(): return [(n[5:], r) for n, r in raw() if n.startswith("card ")]
def names(): return [n for n, _ in cards()]
def cen(r): return (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
def saved(): return cfg().get("center_widgets")
def nc_up(): return visible("HarborDockCalendar")
def editat(): return tuple(map(int, open(r"D:\nce.txt").read().split()))
def spread(l, x, y): nudge(x, y); time.sleep(.3)
def pull(a, b, steps=24, hold=None, drop=True):
    nudge(*a); time.sleep(.3); u.mouse_event(2, 0, 0, 0, 0); time.sleep(.08)
    for i in range(1, steps + 1): nudge(a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps); time.sleep(.015)
    time.sleep(.45)
    if hold: hold()
    if drop: u.mouse_event(4, 0, 0, 0, 0); time.sleep(1)
def undo(): u.keybd_event(0x11, 0, 0, 0); time.sleep(.05); key(0x5A); u.keybd_event(0x11, 0, 2, 0); time.sleep(.9)
def under(x, y):
    f = u.WindowFromPoint; f.restype = H; f.argtypes = [W.POINT]; h = f(W.POINT(x, y)); b = C.create_unicode_buffer(99); u.GetClassNameW(H(h), b, 99); return b.value
def fgname(): b = C.create_unicode_buffer(99); u.GetWindowTextW(H(u.GetForegroundWindow()), b, 99); return b.value
