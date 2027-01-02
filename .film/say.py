# TEMPORARY: writes the pictures into the log, where they can be fetched from.
import base64, glob, os
for f in sorted(glob.glob(r"D:\pics\*.jpg")):
    s = base64.b64encode(open(f, "rb").read()).decode(); n = os.path.basename(f)[:-4]
    for i in range(0, len(s), 8000): print("ZPIC", n, i // 8000, s[i:i + 8000])
