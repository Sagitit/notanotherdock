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
for which in ("before", "after"):
    p = start(which, r"D:\out\leak" + which, **liquid); at(300, 600); down(); time.sleep(5)
    print("Z STAT", which, "start", stat(p.pid), flush=True)
    for name, f, n in (("rest", rest, 20), ("glass type", glass, 16), ("sliders", slider, 30), ("full screen", full, 16), ("resolution", size, 12), ("quick", quick, 16), ("search", search, 12), ("pointer", hover, 20), ("recordings", rec, 16)):
        for i in range(3): f(i)
        if name == "resolution": f(3)
        a = stat(p.pid)
        for i in range(n): f(i)
        time.sleep(2); print("Z STAT", which, f"{name} x{n}:", a, "->", stat(p.pid), flush=True)
    conf(auto_hide=True); time.sleep(2)
    for i in range(3): hide(i)
    a = stat(p.pid)
    for i in range(20): hide(i)
    time.sleep(2); print("Z STAT", which, "hide x20:", a, "->", stat(p.pid), flush=True)
    stop(p)
