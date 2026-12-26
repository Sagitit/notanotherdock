from common import *
import traceback
def read(f):
    out = {}
    try:
        for l in open(f, errors="replace"):
            a = l.strip().split("|")
            if len(a) >= 3: out["|".join(a[:-2])] = (int(a[-2]), int(a[-1]))
    except FileNotFoundError: pass
    return out
def move(x, y): u.SetCursorPos(int(x), int(y))
def click(): u.mouse_event(2, 0, 0, 0, 0); time.sleep(.05); u.mouse_event(4, 0, 0, 0, 0)
def esc(): u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0)
def rec(name, box, secs, act=None, n=14):
    t0 = time.time(); fr = [(0, ImageGrab.grab(box))]
    th = threading.Thread(target=act) if act else None
    if th: th.start()
    while time.time() - t0 < secs: g = ImageGrab.grab(box); fr.append(((time.time() - t0) * 1000, g))
    if th: th.join()
    dif = [i for i in range(1, len(fr)) if ImageChops.difference(fr[i][1], fr[i - 1][1]).point(lambda v: 255 if v > 24 else 0).getbbox()]
    a, b = (max(dif[0] - 1, 0), dif[-1]) if dif else (0, len(fr) - 1)
    pick = sorted({a + round((b - a) * i / (n - 1)) for i in range(n)})
    w, h = fr[0][1].size; s = min(1.0, 330 / w); w, h = int(w * s), int(h * s); cols = 7
    sh = Image.new("RGB", (cols * (w + 3), -(-len(pick) // cols) * (h + 3)), (255, 0, 255)); d = ImageDraw.Draw(sh)
    for i, k_ in enumerate(pick):
        x, y = i % cols * (w + 3), i // cols * (h + 3); sh.paste(fr[k_][1].resize((w, h), Image.LANCZOS), (x, y))
        d.rectangle((x, y, x + 34, y + 11), fill=(0, 0, 0)); d.text((x + 2, y), f"{fr[k_][0]:.0f}", fill=(255, 255, 255))
    print("Z STAT", name, "frames", len(fr), "changing", len(dif), "from", round(fr[a][0]), "to", round(fr[b][0]), flush=True); send(name, sh)
out = r"D:\out\moves"
pins = base["pinned"] + [dict(name="Tools", path="", folder=[dict(name=n, path=p) for n, p in [("Notepad", r"C:\Windows\System32\notepad.exe"), ("Registry", r"C:\Windows\regedit.exe"), ("Terminal", r"C:\Windows\System32\cmd.exe")]])]
for top in (False, True):
    for tag in ("before", "after"):
        for f in (r"D:\spots.txt", r"D:\bar.txt"):
            if os.path.exists(f): os.remove(f)
        n = f"{tag}-{'bar' if top else 'nobar'}"
        p = start(tag, out, pinned=pins, weather=False, resources=False, now_playing=False, stocks=False, battery_hub=False, claude_usage=False, codex_usage=False,
            background_color="liquid", liquid_dark=9.0, glass_theme="dark", theme="dark", top_bar=top, show_in_recordings=False, magnification=1.25, anim_speed=25.0, auto_hide=False, show_running_apps=True, window_previews=False, tray_original_menus=True)
        try:
            move(960, 500); time.sleep(3)
            spots = read(r"D:\spots.txt")
            if top: arrow = read(r"D:\bar.txt").get("hidden")
            else: arrow = spots.get("zone|0")
            folder = spots.get("item|Tools")
            print("Z STAT", n, "arrow", arrow, "folder", folder, flush=True)
            for label, at_ in (("hidden", arrow), ("folder", folder)):
                if at_ is None: continue
                x, y = at_
                box = (max(x - 220, 0), 0, min(x + 220, 1920), 300) if (top and label == "hidden") else (max(x - 220, 0), y - 320, min(x + 220, 1920), min(y + 40, 1080))
                move(x, y); time.sleep(2.5)
                rec(f"{n}-{label}-open", box, 2.5, click); time.sleep(1.5)
                rec(f"{n}-{label}-close", box, 2, esc, n=14); move(960, 500); time.sleep(2)
        except Exception: traceback.print_exc()
        print("alive", p.poll() is None); subprocess.run(["taskkill", "/F", "/PID", str(p.pid)], capture_output=True); time.sleep(2)
logs(out)
