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
for i in range(8): print("SAME taskbars", i, every(), flush=True); time.sleep(2)
pic("rest")
import tkinter
open("t.py", "w").write("""import tkinter as tk
r = tk.Tk(); r.geometry('900x800+500+80'); r.configure(bg='#fdf6e3')
t = tk.Text(r, font=('Segoe UI', 15), bg='#fdf6e3', fg='#222'); t.pack(fill='both', expand=True)
for i in range(40): t.insert('end', f'{i}: a line of text to see through the glass, number {i * 37}\\n')
r.mainloop()""")
t = subprocess.Popen([sys.executable, "t.py"], creationflags=0x08000000); time.sleep(3)
at(1694, 14); down(); time.sleep(1); pic("search")
def key(v): u.keybd_event(v, 0, 0, 0); u.keybd_event(v, 0, 2, 0); time.sleep(.12)
for ch in "PAINT": key(ord(ch))
time.sleep(2); pic("search-typed"); print("SAME taskbars after search", every())
key(27); key(27); time.sleep(.6); at(300, 600); down()
at(1729, 14); down(); time.sleep(.4); at(300, 300); pic("quick-over"); q = W.RECT(); u.GetWindowRect(H(u.FindWindowW("HarborDockQuickSettings", None)), C.byref(q))
at(q.left + 165, 376); down(); pic("quick-edit", (1400, 0, 1920, 900))
at(300, 600); down(); t.kill()
json.dump(dict(base, **dict(liquid, glass_theme="dark")), open(cfgd + r"\config.json", "w")); time.sleep(4); at(1694, 14); down(); time.sleep(1)
for ch in "PAINT": key(ord(ch))
time.sleep(2); pic("search-dark"); key(27); key(27); print("SAME taskbars end", every()); stop(p); logs(out)
p = start("after", out, **liquid); print("SAME second start", every()); pic("second"); stop(p)
