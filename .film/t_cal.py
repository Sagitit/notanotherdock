from skit import *
# The calendar link: wrong ones, slow ones, no internet, and events that repeat.
out = r"D:\out\cal"; T = dict(OFF, top_bar=True, center_widgets=["calendar-medium", "calendar-large"]); p = start("after", out, **look(**T)); time.sleep(7)
def agenda(): return [r for r in table(r"D:\agenda.txt")]
def openit(w=1.8):
    if not nc_up(): nudge(*mid("Clock")); time.sleep(.4); down(); time.sleep(w)
    nudge(300, 420); time.sleep(.4)
def look_at(name, link, want, wait=8):
    # want: what the card says instead of events, or the titles today.
    conf(**look(**dict(T, calendar_links=link))); t = time.time(); openit(); ms = round((time.time() - t) * 1000); z = []
    for _ in range(wait * 4):
        z = agenda(); esc(0)
        if z and not any("Reading" in "".join(r) for r in z): break
        time.sleep(.25)
    hung = u.IsHungAppWindow(H(win("HarborDockCalendar")[0])); time.sleep(.5); pic(name, (1500, 0, 1920, 760)); say(name, z); why = "".join(z[0][1:]) if z else ""; got = [r[1] for r in z if r[0] == "today"]
    check(f"{name}", (want in why) if isinstance(want, str) else sorted(got) == sorted(want), (want, why, got)); check(f"{name}: not frozen", not hung); esc(2); time.sleep(.5); return z
def links():
    look_at("good", LINK + "/a.ics", ["Design review", "Lunch with Omar"])
    look_at("not-a-calendar", LINK + "/page", "isn't a calendar"); look_at("missing", LINK + "/gone", "Couldn't read"); look_at("words", "my calendar", "isn't right"); look_at("half", "https://", ""); look_at("file", r"C:\Users\me\calendar.ics", ""); look_at("plain-http", "http://example.com/a.ics", "must be https"); look_at("no-such-host", "https://calendar.nowhere.invalid/a.ics", "Couldn't read", 40); look_at("refused", "http://127.0.0.1:1/a.ics", "Couldn't read", 20); look_at("moved", LINK + "/moved", ["Design review", "Lunch with Omar"]); look_at("empty", LINK + "/empty.ics", []); look_at("one-bad-one-good", LINK + "/gone, " + LINK + "/a.ics", ["Design review", "Lunch with Omar", "1 calendar failed"]); look_at("two-bad-one-good", LINK + "/gone, " + LINK + "/a.ics, " + LINK + "/page", ["Design review", "Lunch with Omar", "2 calendars failed"]); look_at("very-long", LINK + "/a.ics?" + "x" * 3000, ""); alive(p, "links")
def slow():
    conf(**look(**dict(T, calendar_links=LINK + "/hang"))); openit(); pic("reading", (1500, 0, 1920, 760)); say("while it waits", agenda()); check("says it's reading", "Reading" in str(agenda()), agenda()); t = time.time(); esc(2); time.sleep(.3); openit(.8); check("opens again while it waits", nc_up()); esc(2); look_at("link-changed-meanwhile", LINK + "/a.ics", ["Design review", "Lunch with Omar"]); time.sleep(42); openit(); check("the slow one doesn't come back later", [r[1] for r in agenda() if r[0] == "today"][:1] == ["Design review"], agenda()); esc(2)
def repeats():
    n = now; h = soon; back = lambda days, x=h: x - datetime.timedelta(days=days); D = "MO TU WE TH FR SA SU".split()[n.weekday()]; O = "MO TU WE TH FR SA SU".split()[(n.weekday() + 2) % 7]; utc = datetime.datetime.now(datetime.timezone.utc).replace(tzinfo=None); f = lambda d: d.strftime(F); m = [ev(10, back(400), 30, "Daily", "RRULE:FREQ=DAILY"), ev(11, back(70), 30, "Weekly", f"RRULE:FREQ=WEEKLY;BYDAY={D}"), ev(12, back(70), 30, "NOT other weekday", f"RRULE:FREQ=WEEKLY;BYDAY={O}"), ev(13, back(10), 30, "NOT skipped today", "RRULE:FREQ=DAILY", f"EXDATE:{f(h)}"), ev(14, back(10), 30, "NOT finished", "RRULE:FREQ=DAILY;COUNT=5"), ev(15, back(10), 30, "NOT until", f"RRULE:FREQ=DAILY;UNTIL={f(back(2))}Z"), ev(16, back(7), 30, "NOT every 2 weeks", "RRULE:FREQ=WEEKLY;INTERVAL=2"), ev(17, back(14), 30, "Every 2 weeks", "RRULE:FREQ=WEEKLY;INTERVAL=2"), ev(18, h.replace(year=h.year - 3), 30, "Birthday", "RRULE:FREQ=YEARLY"), ev(19, back(20), 30, "NOT the moved one", "RRULE:FREQ=DAILY"), ev(19, h + datetime.timedelta(minutes=45), 30, "Moved today", f"RECURRENCE-ID:{f(h)}"), ev(20, D0 - datetime.timedelta(days=1), 60 * 72, "Three days away"), ev(21, back(30), 30, "NOT cancelled", "RRULE:FREQ=DAILY", "STATUS:CANCELLED"), "BEGIN:VEVENT\r\nUID:22\r\nDTSTART;VALUE=DATE:" + n.strftime("%Y%m%d") + "\r\nSUMMARY:All day\\, with a comma and a very\r\n  long folded title\r\nEND:VEVENT\r\n", ev(23, D0, 1, "NOT over already")]
    PAGES["/r.ics"] = cal(*m); z = look_at("repeating", LINK + "/r.ics", ["Daily", "Weekly", "Every 2 weeks", "Birthday", "Moved today", "Three days away", "All day, with a comma and a very long folded title"]); say("tomorrow", [r for r in z if r[0] == "tomorrow"]); check("skipped today is there tomorrow", any("skipped" in r[1] for r in z if r[0] == "tomorrow"), z)
    PAGES["/big.ics"] = lambda: cal(*[ev(1000 + i, D0 - datetime.timedelta(days=i % 3000, hours=-(i % 24)), 30, f"Old {i}", *(["RRULE:FREQ=DAILY"] if i % 400 == 0 else [])) for i in range(30000)]); b = stat(p); t = time.time(); conf(**look(**dict(T, calendar_links=LINK + "/big.ics"))); openit(); time.sleep(12); z = agenda(); say("30,000 events", len(z), b, stat(p)); check("a very large calendar is read", len(z) > 5 and not any("Reading" in str(r) for r in z), z[:4]); pic("big", (1500, 0, 1920, 760)); esc(2); PAGES["/junk.ics"] = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:9999\r\nRRULE:FREQ=DAILY;INTERVAL=0;COUNT=-4\r\nSUMMARY:\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:20261332T256199\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nDTSTART:19000101T000000\r\nRRULE:FREQ=SECONDLY\r\nSUMMARY:s\r\nEND:VEVENT\r\n\0\xff:::;;;\r\n"; look_at("broken-inside", LINK + "/junk.ics", ""); alive(p, "broken calendar")
def typed():
    conf(**look(**dict(T, calendar_links=""))); settings(out); page(5); time.sleep(.6); s = rect("HarborDockSettings")
    for _ in range(30): nudge((s[0] + s[2] * 2) // 3, (s[1] + s[3]) // 2); wheel(-120); time.sleep(.04)
    time.sleep(1); pic("settings-widgets", s); say("rows", [r[:7] for r in rows() if r[0] == "row"][-3:])
    # The Calendar card is the last one: under the last widget's row.
    sp = [q for q in rows() if q[0] == "row" and q[1] == "card"][-1]; nudge(s[0] + 420, s[1] + int((float(sp[3]) + float(sp[5])) / 2)); time.sleep(.3); down(); time.sleep(.9); say("inside", [q[1] for q in rows() if q[0] == "row"]); pic("settings-inside", s); q, _ = spot("row", "calendar_links")
    if q:
        nudge((q[0] + q[2]) // 2, (q[1] + q[3]) // 2); time.sleep(.3); down(); t = LINK + "/a.ics"; subprocess.run(["powershell", "-c", f"Set-Clipboard '{t}'"]); u.keybd_event(0x11, 0, 0, 0); key(0x56); u.keybd_event(0x11, 0, 2, 0); time.sleep(.5); pic("settings-pasted", s); key(13); time.sleep(1); check("a pasted link is saved", cfg().get("calendar_links") == t, cfg().get("calendar_links")); shut(); openit(); time.sleep(2.5); check("and its events come", "Design review" in str(agenda()), agenda()); esc(2)
    else: shut(); check("the calendar's settings are found", False)
def named():
    # What Settings says about them.
    for i, l in enumerate((LINK + "/a.ics, " + LINK + "/gone", "http://example.com/a.ics", LINK + "/a.ics")):
        conf(**look(**dict(T, calendar_links=l))); openit(); time.sleep(4); esc(2); settings(out); page(5); time.sleep(.6); s = rect("HarborDockSettings")
        for _ in range(30): nudge((s[0] + s[2] * 2) // 3, (s[1] + s[3]) // 2); wheel(-120); time.sleep(.04)
        time.sleep(1); pic(f"settings-says-{i}", s); shut()
for f in (links, named, typed): section(f)
# The link is private: it may not be in any log.
for f in glob.glob(cfgd + r"\**\*", recursive=True) + glob.glob(out + r"\**\*", recursive=True):
    if os.path.isfile(f) and not f.endswith("config.json"):
        b = open(f, "rb").read()
        if b"8099" in b or "8099".encode("utf-16le") in b: say("the link is in", f)
done(p, out)
