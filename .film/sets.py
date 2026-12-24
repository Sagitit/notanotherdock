from kit import *
out = r"D:\out\sets"; E = dict(os.environ, TEMP=out, TMP=out)
cfg = lambda theme, style: dict(wid, background_color="system", glass_theme=theme, theme=theme, show_in_recordings=True, top_bar=False, stocks=False, codex_usage=False, battery_hub=False, widget_style=style, pinned=base["pinned"][2:4])
def combo(v): u.keybd_event(0x5B, 0, 0, 0); u.keybd_event(v, 0, 0, 0); u.keybd_event(v, 0, 2, 0); u.keybd_event(0x5B, 0, 2, 0); time.sleep(2.5)
import winreg
for theme, on in (("dark", 0), ("light", 1)):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
        for n in ("AppsUseLightTheme", "SystemUsesLightTheme"): winreg.SetValueEx(key, n, 0, winreg.REG_DWORD, on)
    u.SendMessageTimeoutW(H(0xffff), 0x1A, 0, "ImmersiveColorSet", 2, 2000, None); time.sleep(2)
    for n, v in (("quick", 0x41), ("calendar", 0x4E)): combo(v); pic(f"windows-{n}-{theme}", (1320, 300, 1920, 1080)); combo(v)
print("Z STAT transparency", subprocess.run(["reg", "query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"], capture_output=True, text=True).stdout)
p = start("after", out, **cfg("dark", "board"))
for theme in ("dark", "light"):
    conf(**cfg(theme, "board")); subprocess.Popen([r"D:\run\after\dockhunt.exe", "--settings"], env=E); time.sleep(4)
    r = rect("HarborDockSettings"); X, Y = r[:2]; print("Z STAT", r)
    for i in (5,): at(X + 95, Y + 382); down(); at(X + 500, Y + 20); time.sleep(1); pic(f"settings-{theme}-{i}", r)
    u.PostMessageW(H(u.FindWindowW("HarborDockSettings", None)), 0x10, 0, 0); time.sleep(1)
with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key: winreg.SetValueEx(key, "EnableTransparency", 0, winreg.REG_DWORD, 0)
u.SendMessageTimeoutW(H(0xffff), 0x1A, 0, "ImmersiveColorSet", 2, 2000, None); time.sleep(2)
for theme in ("dark", "light"):
    conf(**cfg(theme, "flyouts")); [(u.SetCursorPos(1200 + 4 * i, 1040), time.sleep(.05)) for i in range(8)]; time.sleep(1); r = parts()["Resources"]
    at((r[0] + r[2]) // 2, 1040); down(); time.sleep(.8); pic(f"solid-{theme}", (0, 600, 1000, 1080)); u.keybd_event(27, 0, 0, 0); u.keybd_event(27, 0, 2, 0); time.sleep(.6)
stop(p); logs(out)
