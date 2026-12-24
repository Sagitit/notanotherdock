from common import *
liquid = dict(background_color="liquid", top_bar=True, show_in_recordings=False, auto_hide=False, smart_hide=False)
def stat(pid):
    t = subprocess.check_output(["powershell", "-c", f"$p=Get-Process -Id {pid}; \"$($p.HandleCount) $($p.Threads.Count) $([math]::Round($p.PrivateMemorySize64/1e6,1))\""], text=True).strip()
    return t
def conf(**m):
    json.dump(dict(base, **dict(liquid, **m)), open(cfgd + r"\config.json.tmp", "w")); 
    for _ in range(40):
        try: os.replace(cfgd + r"\config.json.tmp", cfgd + r"\config.json"); return
        except PermissionError: time.sleep(.05)
open("full.py", "w").write("import tkinter as tk,sys\nr = tk.Tk(); r.attributes('-fullscreen', True); r.after(1200, r.destroy); r.mainloop()")
def full(i): subprocess.Popen([sys.executable, "full.py"], creationflags=0x08000000).wait(); time.sleep(.8)
def glass(i): conf(background_color="acrylic"); time.sleep(.9); conf(); time.sleep(1.1)
def slider(i): conf(liquid_blur=1.0 + i % 5 * .4, liquid_bend=10.0 + i % 7); time.sleep(.7)
def size(i):
    dm.w, dm.h = (1600, 900) if i % 2 == 0 else (1920, 1080); u.ChangeDisplaySettingsW(C.byref(dm), 1); time.sleep(1.8)
def quick(i): at(1729, 14); down(); at(300, 600); down()
def hover(i):
    for x in range(700, 1240, 12): u.SetCursorPos(x, 1040); time.sleep(.008)
    u.SetCursorPos(300, 300); time.sleep(.3)
def search(i): at(1694, 14); down(); u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.5); at(300, 600); down()
def rec(i): conf(show_in_recordings=True); time.sleep(.9); conf(); time.sleep(.9)
def rest(i): time.sleep(1)
def hide(i):
    u.SetCursorPos(960, 1079); time.sleep(.7); u.SetCursorPos(400, 300); time.sleep(1.3)

dp = int(subprocess.check_output(["powershell", "-c", "(Get-Process dwm | select -First 1).Id"]))
def times(pid):
    h = k.OpenProcess(0x1000, 0, pid); t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(H(h), *map(C.byref, t)); k.CloseHandle(H(h)); return sum(((f.dwHighDateTime << 32) + f.dwLowDateTime) / 1e4 for f in t[2:])
def cost(name, f, *a):
    x, d, t0 = times(p.pid), times(dp), time.perf_counter(); f(*a); s = time.perf_counter() - t0
    print("Z COST", which, name, f"dock {(times(p.pid) - x) / s / 10:.0f}% dwm {(times(dp) - d) / s / 10:.0f}% over {s:.1f}s", flush=True)
def cleanlog():
    for f in glob.glob(r"D:\out\st*\**\*.log", recursive=True): print("Z LOG", open(f, errors="replace").read()[-6000:].replace("\n", "\nZ LOG "), flush=True)
def churn(i):
    open(r"D:\churn.txt", "w").close(); u.PostMessageW(H(0xffff), 0x7e, 32, 0); time.sleep(1.2); os.remove(r"D:\churn.txt"); u.PostMessageW(H(0xffff), 0x7e, 32, 0); time.sleep(1.8)
for which, look in (("liquid", {}), ("acrylic", dict(background_color="acrylic"))):
    p = start("after", r"D:\out\st" + which, **dict(liquid, **look)); at(300, 600); down(); time.sleep(4)
    cost("rest", time.sleep, 6)
    subprocess.Popen([rf"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=r"D:\out\st" + which, TMP=r"D:\out\st" + which)); time.sleep(4); sw = u.FindWindowW("HarborDockSettings", None); print("Z settings", sw); pic("settings-" + which)
    if sw:
        r = W.RECT(); u.GetWindowRect(H(sw), C.byref(r)); w, h = r.right - r.left, r.bottom - r.top; at(r.left - 40, r.top + 300)
        cost("settings open", time.sleep, 6)
        def move(low):
            t0 = time.perf_counter()
            while (t := time.perf_counter() - t0) < 6: u.SetWindowPos(H(sw), None, int(400 + 300 * math.sin(t * 2)), int((250 if low else 60) + 20 * math.sin(t * 3)), 0, 0, 0x15); time.sleep(.007)
        cost("settings moving, away from the dock", move, False); cost("settings moving, over the dock", move, True)
        u.SetWindowPos(H(sw), None, r.left, r.top, 0, 0, 0x15); time.sleep(1)
        def sweep():
            t0 = time.perf_counter()
            while (t := time.perf_counter() - t0) < 6: u.SetCursorPos(int(r.left + w * (.6 + .3 * math.sin(t * 3))), int(r.top + h * (.55 + .35 * math.sin(t * 5)))); time.sleep(.007)
        cost("pointer over settings", sweep); at(r.left - 40, r.top + 300); time.sleep(1)
        def bars():
            for i in range(4): conf(**dict(look, top_bar=False)); time.sleep(1.5); conf(**look); time.sleep(1.5)
        cost("bar off and on, 4 times", bars); time.sleep(2); u.PostMessageW(H(sw), 0x10, 0, 0); time.sleep(1); cost("bar off and on, settings closed", bars)
    if which == "liquid" or 1:
        for i in range(3): churn(i)
        a = stat(p.pid)
        for i in range(20): churn(i)
        time.sleep(3); print("Z STAT", which, "displays gone and back x20:", a, "->", stat(p.pid), flush=True)
    stop(p)
cleanlog()
