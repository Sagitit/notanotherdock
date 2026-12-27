# TEMPORARY: run the read-only check against the released dock, with colours changing behind it.
from common import *
u.SystemParametersInfoW(20, 0, r"D:\wall.bmp", 3)
cfg = dict(background_color="liquid", theme="dark", glass_theme="dark", show_in_recordings=False, top_bar=True, liquid_follow=True, search_shortcut="alt_space")
behind = "import tkinter as t\nr=t.Tk();r.overrideredirect(True);r.geometry('1920x1000+0+60')\nc=['#c0392b','#2980b9','#27ae60','#f1c40f'];n=[0]\ndef step():\n n[0]+=1;r.configure(bg=c[n[0]%4]);r.after(80,step)\nstep();r.after(90000,r.destroy);r.mainloop()"
p = start("after", r"D:\out\try", **cfg)
w = subprocess.Popen([sys.executable, "-c", behind]); time.sleep(3)
u.keybd_event(18, 0, 0, 0); u.keybd_event(32, 0, 0, 0); u.keybd_event(32, 0, 2, 0); u.keybd_event(18, 0, 2, 0); time.sleep(1)
r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", r"D:\check\home-check.ps1"], capture_output=True, text=True, timeout=120)
print(r.stdout); print("ERR", r.stderr)
w.kill(); stop(p)
