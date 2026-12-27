# TEMPORARY: drag the Settings sliders and watch whether the dock stays. Put back before review.
from common import *
u.FindWindowW.restype = H
TEST = "1"
import common; common.TEST = "1"
BOX = (0, 940, 1920, 1080)
FIND = r'''
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
while (($l = [Console]::In.ReadLine()) -ne $null) {
  $w=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr][int64]$l)
  $all=$w.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach($x in $all){ $r=$x.Current.BoundingRectangle; [Console]::Out.WriteLine(("{0}|{1}|{2}|{3}|{4}|{5}|{6}" -f $x.Current.Name,$x.Current.ControlType.ProgrammaticName,$r.X,$r.Y,$r.Width,$r.Height,$x.Current.IsOffscreen)) }
  [Console]::Out.WriteLine("END"); [Console]::Out.Flush()
}
'''
open(r".film\find.ps1", "w").write(FIND)
asker = subprocess.Popen(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r".film\find.ps1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, errors="replace")
def elements(h):
    asker.stdin.write(f"{h}\n"); asker.stdin.flush(); out = []
    while True:
        l = asker.stdout.readline()
        if not l or l.strip() == "END": return out
        p = l.strip().split("|")
        if len(p) == 7:
            try: out.append((p[0], p[1], float(p[2]), float(p[3]), float(p[4]), float(p[5]), p[6] == "True"))
            except ValueError: pass
def near(a, b, tol):
    return ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v < tol else 0)
def run(which, rec):
    tag = f"{which} recordings {'on' if rec else 'off'}"
    wall = r"D:\wall.bmp"; u.SystemParametersInfoW(20, 0, wall, 3); time.sleep(1.5)
    bare = ImageGrab.grab(BOX).convert("RGB")
    p = start(which, rf"D:\out\{which}{int(rec)}", background_color="liquid", show_in_recordings=rec, liquid_bend=3.0, liquid_rim=62.0, top_bar=False)
    exe = rf"D:\run\{which}\dockhunt.exe"; subprocess.Popen([exe, "--settings"]); time.sleep(5)
    h = u.FindWindowW("HarborDockSettings", None)
    if not h: print("Z STAT", tag, "no settings window"); stop(p); return
    u.SetWindowPos(H(h), H(0), 200, 10, 0, 0, 0x15); time.sleep(1.5)
    u.SetCursorPos(960, 200); time.sleep(.5)
    ref = ImageGrab.grab(BOX).convert("RGB")
    mask = ImageChops.difference(ref, bare).convert("L").point(lambda v: 255 if v > 70 else 0)
    total = mask.histogram()[255]
    def score(im):
        return ImageChops.multiply(near(im, ref, 45), mask).histogram()[255] / max(total, 1)
    print("Z STAT", tag, "dock pixels", total)
    listed = False
    for name in ["Edge highlight", "Edge bending", "Blur", "Tint strength", "Colour boost"]:
        found = None
        for turn in range(10):
            es = elements(h)
            if not listed:
                for e in es: print("UIA", e)
                listed = True
            wr = W.RECT(); u.GetWindowRect(H(h), C.byref(wr))
            hit = [e for e in es if e[0] == name and "Slider" in e[1]] or [e for e in es if e[0].startswith(name) and "Slider" in e[1]]
            if hit and not hit[0][6] and hit[0][3] > wr.top + 80 and hit[0][3] + hit[0][5] < wr.bottom - 10:
                found = hit[0]; break
            u.SetCursorPos((wr.left + wr.right) // 2 + 100, (wr.top + wr.bottom) // 2)
            down_turn = -240 if not hit or hit[0][3] > wr.top + 80 else 240
            u.mouse_event(0x0800, 0, 0, C.c_uint(down_turn & 0xffffffff), 0); time.sleep(.7)
        if not found: print("Z STAT", tag, name, "slider not found"); continue
        _, kind, x, y, w, hh, _ = found
        print("Z STAT", tag, name, "slider at", x, y, w, hh)
        cy = int(y + hh / 2); frames = []; done = threading.Event()
        def watch():
            while not done.is_set():
                im = ImageGrab.grab(BOX).convert("RGB"); frames.append((score(im), len(frames), im))
        u.SetCursorPos(int(x + w * .5), cy); time.sleep(.6)
        t = threading.Thread(target=watch); t.start(); time.sleep(.3)
        u.mouse_event(2, 0, 0, 0, 0)
        for i in range(150):
            u.SetCursorPos(int(x + w * (.5 + .4 * math.sin(i / 12))), cy); time.sleep(.016)
        u.mouse_event(4, 0, 0, 0, 0); time.sleep(2.0); done.set(); t.join()
        missing = [f for f in frames if f[0] < .5]
        worst = min(frames)
        print("Z STAT", tag, name, "frames", len(frames), "with the dock gone", len(missing), "lowest", round(worst[0], 2), "after", round(frames[-1][0], 2))
        if missing or name == "Edge highlight":
            pick = [frames[0], worst, frames[len(frames) // 2], frames[-1]]
            sheet = Image.new("RGB", (1920, 4 * 148), (255, 0, 255))
            for i, f in enumerate(pick): sheet.paste(f[2], (0, i * 148))
            send(f"{which}{int(rec)}-{name.replace(' ', '')}", sheet.resize((1280, 395)))
        # (Where the look was before, for the next slider's reference.)
        u.SetCursorPos(960, 200); time.sleep(1.0)
        ref = ImageGrab.grab(BOX).convert("RGB")
        mask = ImageChops.difference(ref, bare).convert("L").point(lambda v: 255 if v > 70 else 0)
        total = mask.histogram()[255]
    logs(rf"D:\out\{which}{int(rec)}")
    stop(p)
for which, rec in [("released", True), ("before", True), ("after", True), ("after", False)]:
    run(which, rec)
