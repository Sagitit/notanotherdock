exec(open(".film/shots.py").read())
# The published site itself, as anyone gets it.
import urllib.request, hashlib
SITE = "https://sagitit.github.io/afterimage-wallpapers/"
def get(path, head=False):
    r = urllib.request.urlopen(urllib.request.Request(SITE + path, method="HEAD" if head else "GET"), timeout=60)
    body = r.read()
    print("LIVE", r.status, path or "(page)", r.headers.get("content-type"), r.headers.get("content-length"), len(body))
    return body
items = json.loads(get("wallpapers.json"))["wallpapers"]
print("LIVE entries", len(items), [i["name"] for i in items[:3]])
for i in (items[0], items[len(items) // 2], items[-1]):
    get(i["thumb"])
    with urllib.request.urlopen(urllib.request.Request(i["file"], method="HEAD", headers={"User-Agent": "Mozilla/5.0"}), timeout=60) as r:
        print("LIVE full", r.status, i["file"], r.headers.get("content-type"), r.headers.get("content-length"), "listed", i["bytes"])
page = get("")
print("LIVE page matches main:", page.replace(b"\r\n", b"\n") == subprocess.check_output(["git", "-C", "site", "show", "origin/main:index.html"]).replace(b"\r\n", b"\n"))
p, soft = run("glass", "liquid", 1920, 1080)
click(949, 371, 1.5); shot("glass-3-daily-on"); click(949, 371, 1.5); shot("glass-4-daily-off")
click(785, 252, 0.3); time.sleep(15); shot("glass-4b-set"); print("paper", paper()); files(); time.sleep(70); wheel(1); wheel(-3); shot("glass-5-later"); stop(p)
p, soft = run("windows", "system", 1920, 1080)
stop(p)
