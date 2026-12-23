import base64, glob, io, os, struct
from PIL import Image, ImageChops
def load(f):
    b = open(f, "rb").read(); w, h = struct.unpack("<II", b[:8]); return Image.frombuffer("RGB", (w, h), b[8:], "raw", "BGRX", 0, 1)
for f in sorted(glob.glob(r"D:\film\after\*.bin")):
    n = os.path.basename(f)[:-4]; a = load(f); o = rf"D:\film\before\{n}.bin"
    if n.startswith("liquid"):
        for name, im in ((n, a),) + (((n + "-before", load(o)),) if n in ("liquid-light-0-0",) else ()):
            b = io.BytesIO(); im.save(b, "JPEG", quality=88, subsampling=0); t = base64.b64encode(b.getvalue()).decode()
            for i in range(0, len(t), 4000): print("PIC", name, t[i:i + 4000])
    else:
        d = ImageChops.difference(a, load(o)); print("SAME", n, a.size, "largest difference", max(x for _, x in d.getextrema()), d.getbbox())
