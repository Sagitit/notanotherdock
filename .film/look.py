from common import *
liquid = dict(background_color="liquid", liquid_bend=23.0, liquid_blur=1.0, liquid_rim=65.0, liquid_dark=9.0, glass_theme="light", show_in_recordings=True, top_bar=True, magnification=1.25)
out = r"D:\out\look"; p = start("after", out, **liquid); print("SAME bar", bar()); 
def bars(): h = u.FindWindowW("Shell_TrayWnd", None); r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); c = C.create_unicode_buffer(60); return h, bool(u.IsWindowVisible(H(h))), r.top, r.bottom, r.right
def every():
    got = []
    def one(h, _):
        b = C.create_unicode_buffer(60); u.GetClassNameW(H(h), b, 60)
        if "TrayWnd" in b.value: r = W.RECT(); u.GetWindowRect(H(h), C.byref(r)); got.append((h, bool(u.IsWindowVisible(H(h))), r.left, r.top, r.right, r.bottom))
        return True
    u.EnumWindows(EP(one), None); return got

def right(): u.mouse_event(8, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(16, 0, 0, 0, 0); time.sleep(1.6)
R = (1200, 0, 1920, 700)
at(1560, 14); right(); pic("tray-a", R); at(300, 600); down()
at(1595, 14); right(); pic("tray-b", R); at(300, 600); down()
at(1627, 14); down(); time.sleep(.5); pic("hidden", R)
x0 = 1575
for i, x in enumerate((1590, 1620, 1655)): at(x, 66); right(); pic(f"hidden-{i}", R); at(300, 600); down(); at(1627, 14); down(); time.sleep(.4)
stop(p); logs(out)
p = start("after", out, **dict(liquid, background_color="acrylic")); pic("acrylic"); at(1246, 1040); right(); pic("acrylic-tray", (900, 500, 1920, 1080)); stop(p)
