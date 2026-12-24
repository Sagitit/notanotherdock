from skit import *
# What the dock takes of the processor with the notification center closed: no calendar link, a small one, a very large one.
out = r"D:\out\idle"; T = dict(OFF, clock_seconds=False, now_playing=False, top_bar=True, center_widgets=["calendar-medium", "clock-small", "batteries-small"]); BIG = cal(*[ev(1000 + i, D0 - datetime.timedelta(days=i % 3000, hours=-(i % 24)), 30, f"Old {i}", *(["RRULE:FREQ=DAILY"] if i % 400 == 0 else [])) for i in range(30000)]); PAGES["/big.ics"] = BIG; p = start("after", out, **look(**T)); time.sleep(20)
def closed(name, secs=280):
    l = []; a = cpu(p); t0 = t = time.time(); Srv.hits.clear()
    while t - t0 < secs: time.sleep(4); b = cpu(p); n = time.time(); l.append(round((b - a) / (n - t) / 10, 1)); a, t = b, n
    s = sorted(l); say(name, "| middle", s[len(s) // 2], "most", s[-1], "average", round(sum(l) / len(l), 2), "| asked for the calendar", len(Srv.hits), "times |", l); return s[len(s) // 2]
def opened():
    nudge(*mid("Clock")); time.sleep(.4); down(); time.sleep(3); nudge(300, 420); esc(2); time.sleep(3); check("closed", not nc_up())
def run_():
    closed("never opened, no link", 60)
    for name, link in (("no link", ""), ("small calendar", "/a.ics"), ("30,000 events", "/big.ics")):
        conf(**look(**dict(T, calendar_links=link and LINK + link))); time.sleep(3); opened(); closed("closed, " + name); say(stat(p))
    conf(**look(**dict(T, calendar_links=LINK + "/big.ics"))); nudge(*mid("Clock")); time.sleep(.4); down(); time.sleep(3); nudge(300, 420); check("open", nc_up()); closed("open, 30,000 events", 60); esc(2)
section(run_); done(p, out)
