# TEMPORARY: the pictures on a plain wallpaper colour, and the notes, as text in the log.
import base64, glob, io, json, lzma, os, sys
from PIL import Image
D = "D:\\out\\"
rows = [json.loads(l) for l in open(D + "notes.jsonl", encoding="utf8")]
def send(name, b):
    t = base64.b64encode(b).decode()
    for i in range(0, len(t), 4000): print("PIC", name, t[i:i + 4000])
send("notes.xz", lzma.compress(json.dumps(rows).encode()))
# Every picture, stacked per look, theme and scale: 8 to a widget, evenly spread over its widths.
groups = {}
for r in rows: groups.setdefault((r["look"], r["light"], r["scale"], bool(r.get("panel"))), []).append(r)
for (look, light, scale, panel), rs in groups.items():
    names = list(dict.fromkeys(r["name"] for r in rs)); lines = []
    for n in names:
        mine = [r for r in rs if r["name"] == n]
        if not panel:
            free, wide, turned = mine[:1], sorted((r for r in mine[1:] if r["step"] == 0), key=lambda r: r["w"]), [r for r in mine if r["step"]]
            k = min(7, len(wide)); wide = [wide[round(i * (len(wide) - 1) / max(k - 1, 1))] for i in range(k)]
            mine = free + wide + turned
        lines.append(mine)
    if panel: lines = [sum(lines, [])[i:i + 6] for i in range(0, len(names), 6)]
    gap = 12
    W = max(sum(r["pw"] + gap for r in l) for l in lines) + gap; H = sum(max(r["ph"] for r in l) + gap for l in lines) + gap
    bg = (222, 226, 234) if light else (44, 46, 54)
    im = Image.new("RGB", (W, H), (150, 160, 175) if light else (90, 100, 115)); y = gap; index = []
    for l in lines:
        x = gap
        for r in l:
            pic = Image.frombuffer("RGBA", (r["pw"], r["ph"]), open(D + f"{r['n']}.raw", "rb").read(), "raw", "BGRa", 0, 1)
            im.paste(bg, (x, y, x + r["pw"], y + r["ph"])); im.paste(pic, (x, y), pic); index.append([r["n"], x, y]); x += r["pw"] + gap
        y += max(r["ph"] for r in l) + gap
    b = io.BytesIO(); im.save(b, "PNG"); name = f"{look}-{'light' if light else 'dark'}-{int(scale * 100)}{'-panels' if panel else ''}"
    send(name + ".png", b.getvalue()); send(name + ".json", json.dumps(index).encode())
print("ROWS", len(rows))
