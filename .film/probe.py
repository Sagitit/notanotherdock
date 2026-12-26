import ctypes as C, ctypes.wintypes as W, subprocess, time
sh = C.WinDLL("shlwapi"); shell = C.WinDLL("shell32"); ole = C.OleDLL("ole32"); ole.CoInitialize(None)
NAMES = ["ms-clock:", "outlookcal:", "ms-actioncenter:", "ms-screenclip:", "ms-settings:", "ms-settings:dateandtime", "ms-settings-displays-topology:projection",
         "ms-settings-connectabledevices:devicediscovery", "ms-availablenetworks:", "steam:", "nothing-at-all:"]
def assoc(scheme, what):
    b = C.create_unicode_buffer(600); n = W.DWORD(600)
    hr = sh.AssocQueryStringW(0x1000, what, scheme, "open", b, C.byref(n))   # ASSOCF_IS_PROTOCOL
    return (hr & 0xffffffff, b.value if hr == 0 else "")
class GUID(C.Structure): _fields_ = [("d", C.c_byte * 16)]
def guid(s):
    g = GUID(); ole.CLSIDFromString(s, C.byref(g)); return g
def handlers(scheme):
    p = C.c_void_p()
    try: shell.SHAssocEnumHandlersForProtocolByApplication.restype = C.c_long
    except AttributeError: return "no api"
    hr = shell.SHAssocEnumHandlersForProtocolByApplication(scheme, C.byref(guid("{973810ae-9599-4b88-9e4d-6ee98c9552da}")), C.byref(p))
    if hr: return hex(hr & 0xffffffff)
    vt = C.cast(C.cast(p, C.POINTER(C.c_void_p))[0], C.POINTER(C.c_void_p))
    Next = C.WINFUNCTYPE(C.c_long, C.c_void_p, C.c_ulong, C.POINTER(C.c_void_p), C.POINTER(C.c_ulong))(vt[3])
    n = 0
    while n < 9:
        h = C.c_void_p(); got = C.c_ulong()
        if Next(p, 1, C.byref(h), C.byref(got)) or not got.value: break
        n += 1
    return n
ps = r'''
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.System.Launcher,Windows.System,ContentType=WindowsRuntime]
$as = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
foreach ($u in $args) { $t = $as.MakeGenericMethod([Windows.System.LaunchQuerySupportStatus]).Invoke($null, @([Windows.System.Launcher]::QueryUriSupportAsync([Uri]$u, 'Uri'))); $t.Wait(); "$u $($t.Result)" }
'''
open("q.ps1", "w").write(ps)
print(subprocess.run(["powershell", "-NoProfile", "-File", "q.ps1", *NAMES], capture_output=True, text=True))
for u in NAMES:
    s = u.split(":")[0]
    print("Z", u, "command", assoc(s, 1), "app", assoc(s, 4), "appid", assoc(s, 21), "handlers", handlers(s), flush=True)
