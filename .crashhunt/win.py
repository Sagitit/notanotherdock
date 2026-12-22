# A test window: win.py <title> <plain|paint> <w> <h> <x> <y>
import sys, tkinter as tk
t, mode, w, h, x, y = sys.argv[1], sys.argv[2], *map(int, sys.argv[3:7])
r = tk.Tk(); r.title(t); r.geometry(f"{w}x{h}+{x}+{y}")
c = tk.Canvas(r, bg="#4080c0"); c.pack(fill="both", expand=True)
c.create_text(100, 60, text=t, fill="white", font=("Segoe UI", 20))
bar = c.create_rectangle(0, 0, 40, h, fill="white")
n = 0
def tick():
    global n
    n += 7; c.coords(bar, n % w, 0, n % w + 40, h); r.after(16, tick)
if mode == "paint": tick()
r.mainloop()
