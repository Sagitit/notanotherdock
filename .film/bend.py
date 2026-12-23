import base64, io, ctypes as C
C.windll.user32.SetProcessDpiAwarenessContext(C.c_void_p(-4))
from PIL import ImageGrab
im = ImageGrab.grab((0, 0, 900, 700)).convert("RGB")
for m in range(10):
    x0, y0 = 20 + 300 * (m % 3), 20 + 100 * (m // 3)
    col = [round((im.getpixel((x0 + 120, y0 + y))[1] - 20) / 2 - 10 - y) for y in range(0, 66, 3)]
    row = [round((im.getpixel((x0 + x, y0 + 33))[0] - 5) * 1.25 - 20 - x) for x in list(range(0, 36, 3)) + list(range(204, 240, 3))]
    print("LOG mode", m, "down off by", col, "across", row, flush=True)
b = io.BytesIO(); im.save(b, "PNG"); t = base64.b64encode(b.getvalue()).decode()
for i in range(0, len(t), 4000): print("Z PIC bend", t[i:i + 4000], flush=True)
