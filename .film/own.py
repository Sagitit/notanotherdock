from nc import *
import winreg
def hide(on):
    k = winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Control Panel\NotifyIconSettings"); i = 0
    while True:
        try: n = winreg.EnumKey(k, i)
        except OSError: break
        i += 1; s = winreg.OpenKey(k, n, 0, winreg.KEY_ALL_ACCESS)
        try: e = winreg.QueryValueEx(s, "ExecutablePath")[0]
        except OSError: e = ""
        print("Z STAT icon", n, e); winreg.SetValueEx(s, "IsPromoted", 0, winreg.REG_DWORD, 0 if on else 1)
p, c = begin("own"); shot_("bar")
P = parts(); print("Z STAT parts", list(P))
t = [n for n in P if n.startswith("Tray")]
for n in t[:3]:
    u.SetCursorPos(*mid(n)); time.sleep(.4); down(); time.sleep(1.4); shot_("in-bar-" + n.strip("()").replace("(", "")); key(0x1B); time.sleep(.6)
stop(p); hide(1); p, c = begin("own2"); shot_("bar2"); print("Z STAT parts2", list(parts()))
if "Hidden" in parts():
    u.SetCursorPos(*mid("Hidden")); time.sleep(.4); down(); time.sleep(1.4); shot_("hidden"); r = rect("HarborDockTrayOverflow"); print("Z STAT panel", r)
    if r:
        g = ImageGrab.grab(); x0 = (r[0] + r[2]) // 2; y = mid("Hidden")[1] + 45
        u.SetCursorPos(x0, y); time.sleep(.5); down(); time.sleep(1.4); shot_("from-hidden"); u.SetCursorPos(x0, y + 40); time.sleep(.5); shot_("from-hidden2")
stop(p)
