exec(open(".film/shots.py").read())
for tag, kind in (("glass", "liquid"), ("windows", "system")):
    p, soft = run(tag, kind, 1920, 1080)
    wheel(3); shot(tag + "-3-grid"); wheel(30); shot(tag + "-4-end"); wheel(-40)
    print("window", window()); print("before", paper())
    stop(p)
