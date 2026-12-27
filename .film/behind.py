# TEMPORARY: a window behind the dock, coloured as D:\behind.txt says (upper colour, lower colour,
# where a white square stands, or -1), with one blinking pixel so the screen keeps changing.
import tkinter as tk
r = tk.Tk(); r.overrideredirect(True); r.geometry("1920x1080+0+0")
c = tk.Canvas(r, width=1920, height=1080, highlightthickness=0, bd=0); c.pack()
up = c.create_rectangle(0, 0, 1920, 620, width=0); low = c.create_rectangle(0, 620, 1920, 1080, width=0)
sq = c.create_rectangle(0, 0, 0, 0, width=0, fill="#ffffff"); dot = c.create_rectangle(0, 1077, 3, 1080, width=0)
n = [0]
def step():
    n[0] += 1
    try:
        a, b, x, y = open(r"D:\behind.txt").read().split()
        c.itemconfig(up, fill=a); c.itemconfig(low, fill=b)
        if int(x) < 0: c.coords(sq, 0, 0, 0, 0)
        else: c.coords(sq, int(x), int(y), int(x) + 110, int(y) + 110)
    except Exception: pass
    c.itemconfig(dot, fill="#000000" if n[0] % 2 else "#ffffff"); r.after(40, step)
step(); r.mainloop()
