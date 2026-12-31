import tkinter as tk, time
r = tk.Tk(); r.overrideredirect(True); r.geometry("700x880+700+200"); c = tk.Canvas(r, bg="#335577", highlightthickness=0); c.pack(fill="both", expand=True); b = c.create_rectangle(0, 0, 60, 880, fill="#ffcc44")
def go():
    x = int(time.time() * 300) % 500; c.coords(b, x, 0, x + 60, 880); r.after(15, go)
go(); r.mainloop()
