# Read-only look at what Not Another Dock's glass is really doing on this PC. Changes nothing.
# Run while the dock is showing, as the signed-in user. Open search (or the control center)
# first and leave it open if you can; its window is then listed too. If glass-probe.exe is beside
# this script, it is run too: have a video playing on each screen for those 20 seconds.
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -TypeDefinition @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Look {
  public delegate bool EachWindow(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string device; public ushort spec, driver, size, extra; public uint fields;
    public int x, y; public uint orientation, fixedOutput; public short color, duplex, yres, tt, collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string form; public ushort logPixels; public uint bpp, width, height, flags, hz;
    public uint a, b, c, d, e, f, g, h; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Device { public int cb;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string text;
    public int state; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string key; }
  [DllImport("user32.dll")] static extern bool EnumWindows(EachWindow f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplayDevices(string d, uint i, ref Device dd, uint f);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int m, ref Mode mode);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static List<string> Windows(uint pid) {
    var all = new List<string>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p != pid) return true;
      var c = new StringBuilder(200); GetClassName(h, c, 200); uint a; bool ok = GetWindowDisplayAffinity(h, out a); RECT r; GetWindowRect(h, out r);
      if (c.ToString().StartsWith("HarborDock")) all.Add(string.Format("{0}  visible={1}  affinity={2}  at {3},{4} size {5}x{6}", c, IsWindowVisible(h), ok ? a.ToString() : "?", r.L, r.T, r.R - r.L, r.B - r.T));
      return true; }, IntPtr.Zero);
    return all;
  }
  public static List<string> Screens() {
    var all = new List<string>();
    for (uint i = 0; ; i++) { var d = new Device(); d.cb = Marshal.SizeOf(typeof(Device)); if (!EnumDisplayDevices(null, i, ref d, 0)) break;
      if ((d.state & 1) == 0) continue; var m = new Mode(); m.size = (ushort)Marshal.SizeOf(typeof(Mode)); if (!EnumDisplaySettings(d.name, -1, ref m)) continue;
      all.Add(string.Format("{0}  {1}x{2} at {3},{4}  {5} Hz  turned={6}  ({7})", d.name, m.width, m.height, m.x, m.y, m.hz, m.orientation * 90, d.text)); }
    return all;
  }
}
'@
[void][Look]::SetProcessDPIAware()
"--- Windows"
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'; "build $($v.CurrentBuild).$($v.UBR) $($v.DisplayVersion)"
"transparency effects: $((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize').EnableTransparency)"
Get-CimInstance Win32_VideoController | ForEach-Object { "graphics: $($_.Name), driver $($_.DriverVersion)" }
[Look]::Screens()
"--- HARBOR_LIQUID_TEST (user, machine, this shell)"
"'$([Environment]::GetEnvironmentVariable('HARBOR_LIQUID_TEST','User'))' '$([Environment]::GetEnvironmentVariable('HARBOR_LIQUID_TEST','Machine'))' '$env:HARBOR_LIQUID_TEST'"
"--- Dock settings"
$c = Get-Content "$env:APPDATA\HarborDock\config.json" -Raw | ConvertFrom-Json
"show_in_recordings=$($c.behavior.show_in_recordings)$($c.show_in_recordings)"
foreach ($n in 'background_color','liquid_blur','liquid_vivid','liquid_dark','liquid_bend','liquid_widgets','glass_theme') { "$n=$($c.appearance.$n)$($c.$n)" }
"--- Dock process and its windows (affinity 17 = the glass copies the screen live; 0 = it does not: wallpaper or Windows blur)"
foreach ($p in Get-Process | Where-Object { $_.Path -match 'Harbor Dock|not-another-dock|Not Another Dock|NotAnotherDock|dockhunt' }) {
  "$($p.ProcessName) $($p.FileVersion) started $($p.StartTime) from $($p.Path)"
  "parent: $((Get-Process -Id (Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)").ParentProcessId).ProcessName)"
  [Look]::Windows($p.Id)
  $a = $p.TotalProcessorTime; Start-Sleep 5; $p.Refresh(); "dock CPU over 5 s: $([int]($p.TotalProcessorTime - $a).TotalMilliseconds) ms"
}
"--- Glass lines from the dock's log"
Get-Content "$env:TEMP\HarborDock\harbor-dock.log" | Where-Object { $_ -match 'liquid|glass|captur|lens|graphics|DWM|composit' } | Select-Object -Last 40
"--- What Windows hands a screen copy here"
$probe = Join-Path $PSScriptRoot 'glass-probe.exe'
if (Test-Path $probe) { & $probe } else { "glass-probe.exe not beside this script" }
