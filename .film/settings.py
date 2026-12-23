import base64, glob, io, os, struct
from PIL import Image, ImageChops
def load(f):
    b = open(f, "rb").read(); w, h = struct.unpack("<II", b[:8]); return Image.frombuffer("RGB", (w, h), b[8:], "raw", "BGRX", 0, 1)
for f in sorted(glob.glob(r"D:\film\after\*.bin")):
    n = os.path.basename(f)[:-4]; a = load(f); o = rf"D:\film\before\{n}.bin"
    if n.startswith("liquid"):
        b = io.BytesIO(); a.save(b, "JPEG", quality=88, subsampling=0); t = base64.b64encode(b.getvalue()).decode()
        for i in range(0, len(t), 4000): print("Z PIC", n, t[i:i + 4000])
    elif os.path.exists(o):
        d = ImageChops.difference(a, load(o)); print("SAME", n, a.size, "largest difference", max(x for _, x in d.getextrema()), d.getbbox())
