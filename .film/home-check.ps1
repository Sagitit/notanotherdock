# Read-only look at what Not Another Dock's glass is really doing on this PC. Changes nothing.
# Run while the dock is showing, as the signed-in user. Open search (or the control center)
# first and leave it open if you can; its window is then listed too. For the last part, have a
# video playing right behind the dock and rest the pointer on the dock so it stays out; with
# glass-probe.exe beside this script it takes about 20 seconds.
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
  [DllImport("user32.dll")] static extern int GetWindowRgnBox(IntPtr h, out RECT r);
  public static List<string> Windows(uint pid) {
    var all = new List<string>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p != pid) return true;
      var c = new StringBuilder(200); GetClassName(h, c, 200); uint a; bool ok = GetWindowDisplayAffinity(h, out a); RECT r; GetWindowRect(h, out r);
      if (c.ToString().StartsWith("HarborDock")) {
        var line = string.Format("{0}  visible={1}  affinity={2}  at {3},{4} size {5}x{6}", c, IsWindowVisible(h), ok ? a.ToString() : "?", r.L, r.T, r.R - r.L, r.B - r.T);
        RECT g; if (c.ToString() == "HarborDockWindow" && GetWindowRgnBox(h, out g) != 0) line += string.Format("  shows {0}x{1} of it (a thin strip = slid away)", g.R - g.L, g.B - g.T);
        all.Add(line); }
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
}
"--- Glass lines from the dock's log"
Get-Content "$env:TEMP\HarborDock\harbor-dock.log" | Where-Object { $_ -match 'liquid|glass|captur|lens|graphics|DWM|composit' } | Select-Object -Last 40
"--- What Windows hands a screen copy here, and what the dock does meanwhile"
$dock = Get-Process | Where-Object { $_.Path -match 'Harbor Dock|not-another-dock|Not Another Dock|NotAnotherDock|dockhunt' } | Select-Object -First 1
$probe = Join-Path $PSScriptRoot 'glass-probe.exe'
$out = Join-Path $env:TEMP "glass-probe-$PID.txt"
$cpu = if ($dock) { $dock.TotalProcessorTime }
$clock = [Diagnostics.Stopwatch]::StartNew()
$run = if (Test-Path $probe) { Start-Process $probe -NoNewWindow -PassThru -RedirectStandardOutput $out } else { "glass-probe.exe not beside this script" | Write-Host }
$used = @()
do {
  if ($dock) {
    $c = (Get-Counter "\GPU Engine(pid_$($dock.Id)_*)\Utilization Percentage").CounterSamples
    $used += ($c | Measure-Object CookedValue -Sum).Sum
    "  second $([int]$clock.Elapsed.TotalSeconds): dock window $(([Look]::Windows($dock.Id) | Where-Object { $_ -match '^HarborDockWindow ' }) -replace '^.*?shows ', 'shows ')"
  }
  Start-Sleep -Milliseconds 1500
} while (($run -and -not $run.HasExited) -or $clock.Elapsed.TotalSeconds -lt 6)
if ($dock) {
  $dock.Refresh()
  "dock CPU: $([int](($dock.TotalProcessorTime - $cpu).TotalMilliseconds / $clock.Elapsed.TotalSeconds)) ms a second over $([int]$clock.Elapsed.TotalSeconds) s"
  "dock graphics use: average $([math]::Round(($used | Measure-Object -Average).Average, 2)) %, highest $([math]::Round(($used | Measure-Object -Maximum).Maximum, 2)) %"
}
if (Test-Path $out) { Get-Content $out; Remove-Item $out }
