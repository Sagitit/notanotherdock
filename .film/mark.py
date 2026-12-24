from kit import *
out = r"D:\out\mark"
def art(name, f, bg=(0, 0, 0, 0)): im = Image.new("RGBA", (512, 512), bg); f(ImageDraw.Draw(im)); im.save(rf"D:\{name}.png")
def heart(d): d.ellipse((100, 120, 270, 290), fill=(0, 0, 0, 255)); d.ellipse((242, 120, 412, 290), fill=(0, 0, 0, 255)); d.polygon([(112, 250), (400, 250), (256, 420)], fill=(0, 0, 0, 255))
art("heart", heart); art("sun", lambda d: (d.ellipse((60, 60, 452, 452), fill=(255, 150, 40, 255)), d.ellipse((170, 170, 342, 342), fill=(230, 40, 90, 255))))
open(r"D:\broken.png", "w").write("no")
cases = [("dock", dict()), ("windows", dict(bar_icon="windows")), ("heart", dict(bar_icon="picture", bar_picture=r"D:\heart.png")), ("sun", dict(bar_icon="picture", bar_picture=r"D:\sun.png")), ("broken", dict(bar_icon="picture", bar_picture=r"D:\broken.png")), ("gone", dict(bar_icon="picture", bar_picture=r"D:\none.png")), ("windows-large", dict(bar_icon="windows", bar_size="large")), ("heart-small", dict(bar_icon="picture", bar_picture=r"D:\heart.png", bar_size="small"))]
paper(); p = start("after", out, **look()); time.sleep(5)
for low in (20, 170):
    paper(low); rows = []
    for n, c in cases:
        conf(**look(**c)); u.SetCursorPos(700, 700); time.sleep(.8); rows.append(ImageGrab.grab((0, 0, 200, 38)).resize((800, 152), Image.LANCZOS))
    stack(f"marks-{low}", rows)
conf(**look(bar_icon="windows")); at(*mid("Dock")); down(); pic("menu", (0, 0, 420, 420)); away()
subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=dict(os.environ, TEMP=out, TMP=out)); time.sleep(4)
r = rect("HarborDockSettings"); X, Y = r[0], r[1]
at(X + 480, Y + 94); down(); pic("set", r)
at(X + 935, Y + 327); down(); pic("set-list", r); u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.5)
conf(**look(bar_icon="picture", bar_picture=r"D:\heart.png")); pic("set-own", r); at(X + 935, Y + 388); down(); time.sleep(2); pic("choose", (0, 0, 1920, 1080)); print("Z STAT dock alive", p.poll() is None)
stop(p); logs(out)
