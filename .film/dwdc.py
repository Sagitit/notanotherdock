from nc import *
p, c = begin("net"); u.SetCursorPos(*mid("Tray(0)")); time.sleep(.4); down(); time.sleep(1.2)
film("name", [(.4, lambda: nudge(mid("Tray(0)")[0], 86)), (.7, click)], (0, 0, 420, 40), 2.0, cols=3)
stop(p)
