# TEMPORARY: is an old picture of the screen left in the glass? A red window is behind the
# notification center while the glass copies the screen; then "Show the dock in recordings" is
# switched on and the red window closed. No red may be left anywhere in the glass.
from common import *
u.FindWindowW.restype = H
import common; common.TEST = "0"
RED = "import tkinter as t; r=t.Tk(); r.overrideredirect(True); r.configure(bg='#ff1010'); r.geometry('1000x980+920+40'); r.mainloop()"
def names(h):
    ps = r'''Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$w=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr][int64]$env:HW)
foreach($x in $w.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){ $r=$x.Current.BoundingRectangle; "{0}|{1}|{2}|{3}|{4}" -f $x.Current.Name,$r.X,$r.Y,$r.Width,$r.Height }'''
    out = subprocess.run(["powershell", "-NoProfile", "-Command", ps], env=dict(os.environ, HW=str(h)), capture_output=True, text=True).stdout
    return [l.split("|") for l in out.splitlines() if l.count("|") == 4]
def config(out, **more):
    json.dump(dict(base, **more), open(cfgd + r"\config.json", "w"))
def reds(im):
    r, g, b = im.convert("RGB").split()
    m = ImageChops.multiply(r.point(lambda v: 255 if v > 55 else 0), ImageChops.subtract(r, g).point(lambda v: 255 if v > 28 else 0))
    m = ImageChops.multiply(m, ImageChops.subtract(r, b).point(lambda v: 255 if v > 28 else 0))
    return m.histogram()[255]
def center_open(): 
    h = u.FindWindowW("HarborDockCalendar", None); return bool(h and u.IsWindowVisible(H(h)))
for which in ["before", "after"]:
    u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3); time.sleep(1.5)
    more = dict(background_color="liquid", liquid_bend=3.0, clock_seconds=False, resources=False, now_playing=False, weather=False, top_bar=False)
    p = start(which, rf"D:\out\old{which}", show_in_recordings=True, **more)
    d = u.FindWindowW("HarborDockWindow", None)
    es = names(d)
    for e in es: print("UIA dock", which, e)
    clock = [e for e in es if ":" in e[0] or "clock" in e[0].lower() or "Notification" in e[0]]
    if not clock: print("Z STAT old", which, "no clock found"); stop(p); continue
    e = clock[-1]; spot = (int(float(e[1]) + float(e[3]) / 2), int(float(e[2]) + float(e[4]) / 2))
    def click(): u.SetCursorPos(*spot); time.sleep(.4); down(); time.sleep(1.5)
    def shut(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(1.2)
    click(); plain = ImageGrab.grab(); print("Z STAT old", which, "open", center_open(), "red with only the wallpaper", reds(plain.crop((1400, 40, 1920, 950)))); shut()
    # The glass copies the screen now, with red behind it.
    config(None, show_in_recordings=False, **more); time.sleep(4)
    red = subprocess.Popen(["python", "-c", RED]); time.sleep(3)
    click(); print("Z STAT old", which, "open over red", center_open()); shut()
    click(); shut()
    # Shown in recordings again (the wallpaper, not the screen), and the red is gone.
    config(None, show_in_recordings=True, **more); time.sleep(4)
    red.kill(); time.sleep(1.5)
    click(); after = ImageGrab.grab(); print("Z STAT old", which, "open", center_open(), "red left in the glass", reds(after.crop((1400, 40, 1920, 950))))
    sheet = Image.new("RGB", (1040, 910), (255, 0, 255)); sheet.paste(plain.crop((1400, 40, 1920, 950)), (0, 0)); sheet.paste(after.crop((1400, 40, 1920, 950)), (520, 0))
    send(f"old-{which}", sheet); shut(); logs(rf"D:\out\old{which}"); stop(p)
