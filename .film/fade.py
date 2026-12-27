# TEMPORARY: does Windows fade a changed wallpaper, and does message 0x052C make it?
import ctypes as C, time, uuid
from PIL import Image, ImageGrab
u = C.WinDLL("user32"); o = C.WinDLL("ole32"); H = C.c_void_p
u.SystemParametersInfoW(0x1043, 0, H(1), 3); u.SystemParametersInfoW(0x49, 8, (C.c_uint * 2)(8, 1), 3)
for n, c in (("red", (200, 30, 30)), ("blue", (30, 30, 200))):
    Image.new("RGB", (1024, 768), c).save(rf"D:\{n}.png")
def guid(s): return (C.c_ubyte * 16)(*uuid.UUID(s).bytes_le)
o.CoInitializeEx(None, 2)
wall = C.c_void_p()
hr = o.CoCreateInstance(guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD"), None, 4, guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), C.byref(wall))
print("create", hex(hr & 0xffffffff), flush=True)
vt = C.cast(C.cast(wall, C.POINTER(C.c_void_p))[0], C.POINTER(C.c_void_p))
def method(i, *types): return C.WINFUNCTYPE(C.c_long, H, *types)(vt[i])
set_wall = method(3, C.c_wchar_p, C.c_wchar_p)
path_at = method(5, C.c_uint, C.POINTER(C.c_wchar_p))
monitor = C.c_wchar_p(); path_at(wall, 0, C.byref(monitor))
u.FindWindowW.restype = H
EP = C.WINFUNCTYPE(C.c_bool, H, H)
def hide(h, _):
    b = C.create_unicode_buffer(200); u.GetClassNameW(H(h), b, 200)
    if "CASCADIA" in b.value or "Console" in b.value or b.value == "#32770": u.ShowWindow(H(h), 0)
    return True
u.EnumWindows(EP(hide), None)
def change(label, name):
    seen, began = [], time.time()
    set_wall(wall, monitor.value, rf"D:\{name}.png")
    while time.time() - began < 2.5:
        r, g, b = ImageGrab.grab((500, 300, 502, 302)).getpixel((0, 0))[:3]
        if not seen or seen[-1][1] != (r, g, b): seen.append((int((time.time() - began) * 1000), (r, g, b)))
    print(label, name, len(seen), seen[:20], flush=True)
change("plain", "red"); time.sleep(2); change("plain", "blue"); time.sleep(2); change("plain", "red"); time.sleep(2)
progman = u.FindWindowW("Progman", None)
for w, l in ((0, 0), (0xD, 1)):
    out = C.c_size_t()
    ok = u.SendMessageTimeoutW(H(progman), 0x052C, C.c_size_t(w), C.c_ssize_t(l), 0, 1000, C.byref(out))
    print("sent", w, l, ok, flush=True); time.sleep(3)
    change(f"after-{w}", "blue"); time.sleep(2); change(f"after-{w}", "red"); time.sleep(2)
