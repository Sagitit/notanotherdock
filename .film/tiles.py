# Grey places on the Wallpapers page: missing downloads, or arrived and not painted?
import ctypes, glob, json, os, shutil, subprocess, sys, time
import numpy as np
from ctypes import wintypes as wt
from PIL import ImageGrab
style, folder = sys.argv[1:3]
u = ctypes.windll.user32; u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4)); u.FindWindowW.restype = wt.HWND
cfg = os.path.join(os.environ["APPDATA"], "HarborDock"); os.makedirs(cfg, exist_ok=True)
local = os.path.join(os.environ["LOCALAPPDATA"], "HarborDock"); thumbs = local + "/wallpapers/thumbs"
look = {"glass_theme": "dark", "background_color": "liquid"} if style == "liquid" else {"glass_theme": "dark", "background_color": "system", "widget_style": "board"}
def wheel(n): u.mouse_event(0x800, 0, 0, ctypes.c_ulong(n * 120 & 0xffffffff), 0)
def logs():
    out = []
    for root in (cfg, local):
        for f in glob.glob(root + "/**/*", recursive=True):
            if os.path.isfile(f) and f.endswith((".log", ".txt")): out += [l for l in open(f, errors="ignore").read().splitlines() if "wallpaper" in l or "drawing failed" in l]
    return out
def run(tag, exe, fresh):
    if fresh: shutil.rmtree(thumbs, ignore_errors=True)
    json.dump(look, open(cfg + "/config.json", "w")); open(cfg + "/run-without-installing.txt", "w").write(exe); open(cfg + "/setup-done", "w").write("1")
    old = len(logs())
    p = subprocess.Popen([exe, "--settings"]); time.sleep(6)
    h = u.FindWindowW("HarborDockSettings", None); r = wt.RECT(); u.SetForegroundWindow(h); u.GetWindowRect(h, ctypes.byref(r)); s = u.GetDpiForWindow(h) / 96
    y = 149 if style == "liquid" else 184
    u.SetCursorPos(int(r.left + 100 * s), int(r.top + y * s)); time.sleep(.15); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(4); u.SetCursorPos(int((r.left + r.right) / 2 + 100 * s), int((r.top + r.bottom) / 2))
    for n in range(40): wheel(-1 if n < 24 else 1); time.sleep(.03)
    for _ in range(60): wheel(1); time.sleep(.005)
    time.sleep(20)  # (Long enough for any slow download.)
    shots = []
    for stop in range(10):
        time.sleep(1); shots.append(np.asarray(ImageGrab.grab((r.left + 9, r.top + 2, r.right - 9, r.bottom - 9)).convert("RGB")).astype(np.int16))
        for _ in range(4): wheel(-1); time.sleep(.02)
    print(f"TILES {style} {tag} fresh={fresh} small pictures on disk {len(os.listdir(thumbs)) if os.path.isdir(thumbs) else 0}")
    for l in logs()[old:][:12]: print("   LOG", l[:200])
    p.kill(); p.wait(); time.sleep(1); return shots
b, a = (os.path.abspath(f"{folder}/{n}.exe") for n in ("before", "after"))
base = run("warm-up", b, True); base = run("before", b, False)
for tag, exe, fresh in (("after", a, True), ("before", b, True), ("after", a, True), ("after", a, False), ("before", b, True), ("after", a, True)):
    for i, (x, z) in enumerate(zip(base, run(tag, exe, fresh))):
        n = int((np.abs(x - z).max(2) > 6).sum())
        if n > 60: print(f"   stop {i}: {n} pixels differ")
