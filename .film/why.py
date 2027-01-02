# TEMPORARY: what Windows here says about notifications, apart from the dock.
import asyncio, os, subprocess, time, winreg
from winrt.windows.ui.notifications.management import UserNotificationListener
from winrt.windows.ui.notifications import NotificationKinds
D = os.environ["LOCALAPPDATA"] + r"\Microsoft\Windows\Notifications"
def times():
    o = {}
    for f in os.listdir(D):
        p = os.path.join(D, f)
        if os.path.isfile(p): s = os.stat(p); o[f] = (s.st_mtime, s.st_size)
    return o
ps = r'''[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime];[void][Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]
$n=[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe')
while($l=[Console]::In.ReadLine()){$x=New-Object Windows.Data.Xml.Dom.XmlDocument;$x.LoadXml("<toast><visual><binding template='ToastGeneric'><text>Test $l</text><text>Made-up</text></binding></visual></toast>");$n.Show([Windows.UI.Notifications.ToastNotification]::new($x));[Console]::Out.WriteLine("sent $l "+$n.Setting);[Console]::Out.Flush()}'''
async def main():
    li = UserNotificationListener.current
    print("access", li.get_access_status())
    try: print("asked", await asyncio.wait_for(li.request_access_async(), 10))
    except Exception as e: print("ask failed", repr(e))
    s = subprocess.Popen(["powershell", "-NoProfile", "-Command", ps], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    for i in range(1, 5):
        a = times(); s.stdin.write(f"{i}\n"); s.stdin.flush(); print(s.stdout.readline().strip()); t = time.time(); seen = {}
        while time.time() - t < 3:
            for f, v in times().items():
                if a.get(f) != v: seen.setdefault(f, []).append((round((time.time() - t) * 1000), v[1])); a[f] = v
            await asyncio.sleep(.02)
        print("  files written (ms, size)", seen)
        try:
            t = time.time(); l = list(await li.get_notifications_async(NotificationKinds.TOAST)); print("  listed", len(l), "in ms", round((time.time() - t) * 1000), [(n.id, n.creation_time.isoformat()) for n in l][:6])
        except Exception as e: print("  list failed", repr(e))
    s.kill()
print(subprocess.run("sc query wpnservice & sc query type= userservice state= all | findstr /i wpn & query session", shell=True, capture_output=True, text=True).stdout)
asyncio.run(main())
