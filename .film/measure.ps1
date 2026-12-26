# Times fast scrolling in the Settings window, old build against new, in Liquid glass and in Board.
#   powershell -ExecutionPolicy Bypass -File measure.ps1
# (before.exe and after.exe beside this file.) Takes about 3 minutes; don't touch the PC meanwhile.
# Closes a running dock, puts its settings back afterwards and starts it again.
param([string]$Before = "$PSScriptRoot\before.exe", [string]$After = "$PSScriptRoot\after.exe", [switch]$Check, [string]$Only)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint ms);
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4)); [void][W]::timeBeginPeriod(1)
$cfgDir = "$env:APPDATA\HarborDock"; $cfg = "$cfgDir\config.json"; $keep = "$env:TEMP\scroll-timing-keep"; $log = "$env:TEMP\scroll-timing.log"
New-Item -ItemType Directory -Force $cfgDir, $keep | Out-Null
$running = @(Get-Process | Where-Object { $_.ProcessName -match '^(not-another-dock|NotAnotherDock|HarborDock|before|after)$' })
$was = $running | ForEach-Object { $_.Path } | Where-Object { $_ } | Select-Object -First 1
$running | Stop-Process -Force; Start-Sleep 2
foreach ($n in 'config.json','run-without-installing.txt','setup-done') { Remove-Item "$keep\$n" -ErrorAction SilentlyContinue; if (Test-Path "$cfgDir\$n") { Copy-Item "$cfgDir\$n" "$keep\$n" } }

function Rect { $r = New-Object W+RECT; [void][W]::GetWindowRect($script:h, [ref]$r); $r }
function Click($x, $y) { $r = Rect; [void][W]::SetCursorPos($r.L + [int]($x * $script:s), $r.T + [int]($y * $script:s)); Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,[IntPtr]::Zero); [W]::mouse_event(4,0,0,0,[IntPtr]::Zero) }
function Wheel([int]$dir) { [W]::mouse_event(0x800, 0, 0, $dir * 120, [IntPtr]::Zero) }
function OverPage { $r = Rect; [void][W]::SetCursorPos([int](($r.L + $r.R) / 2 + 100 * $script:s), [int](($r.T + $r.B) / 2)) }
function Cpu($p) { if ($p) { $p.Refresh(); $p.TotalProcessorTime.TotalMilliseconds } else { 0 } }
function Shot { $r = Rect; $b = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($r.L, $r.T, 0, 0, $b.Size); $g.Dispose(); $b }

function Run($tag, $exe, $style) {
  $exe = (Resolve-Path $exe).Path
  $c = if (Test-Path "$keep\config.json") { Get-Content "$keep\config.json" -Raw | ConvertFrom-Json } else { New-Object psobject }
  $look = if ($style -eq 'liquid') { @{ background_color = 'liquid' } } else { @{ background_color = 'system'; widget_style = 'board' } }
  foreach ($k in $look.Keys) { $c | Add-Member -NotePropertyName $k -NotePropertyValue $look[$k] -Force }
  [IO.File]::WriteAllText($cfg, ($c | ConvertTo-Json -Depth 20))
  [IO.File]::WriteAllText("$cfgDir\run-without-installing.txt", $exe); [IO.File]::WriteAllText("$cfgDir\setup-done", "1")
  $env:HARBOR_FRAME_LOG = $log
  $p = Start-Process $exe -ArgumentList '--settings' -PassThru
  Start-Sleep 8
  $script:h = [W]::FindWindowW('HarborDockSettings', [NullString]::Value)
  if ($script:h -eq [IntPtr]::Zero) { throw "no Settings window from $exe" }
  [void][W]::SetForegroundWindow($script:h); $script:s = [W]::GetDpiForWindow($script:h) / 96.0
  $pages = if ($style -eq 'liquid') { @{ Appearance = 113; Wallpapers = 149 } } else { @{ Appearance = 150; Wallpapers = 194 } }
  foreach ($page in 'Appearance','Wallpapers') {
    Click 100 $pages[$page]; Start-Sleep 6; OverPage; Start-Sleep 1
    Remove-Item $log -ErrorAction SilentlyContinue
    $dwm = Get-Process dwm -ErrorAction SilentlyContinue | Select-Object -First 1
    $c0 = Cpu $p; $d0 = Cpu $dwm
    $gpu = Start-Job { param($ids) Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage' -SampleInterval 1 -MaxSamples 8 -ErrorAction SilentlyContinue | ForEach-Object { foreach ($s in $_.CounterSamples) { foreach ($id in $ids) { if ($s.InstanceName -like "pid_${id}_*") { "$id $($s.CookedValue)" } } } } } -ArgumentList (,@($p.Id, $dwm.Id))
    Start-Sleep 2
    $c0 = Cpu $p; $d0 = Cpu $dwm
    Remove-Item $log -ErrorAction SilentlyContinue
    $clock = [Diagnostics.Stopwatch]::StartNew(); $n = 0
    # A notch every 30 ms, down ten and up ten.
    while ($clock.Elapsed.TotalSeconds -lt 6) { Wheel $(if ([math]::Floor($n / 10) % 2) { 1 } else { -1 }); $n++; Start-Sleep -Milliseconds 30 }
    $secs = $clock.Elapsed.TotalSeconds
    $cpu = (Cpu $p) - $c0; $dcpu = (Cpu $dwm) - $d0
    $lines = @(Get-Content $log -ErrorAction SilentlyContinue | ForEach-Object { [double]($_ -split ' ')[1] } | Sort-Object)
    $g = @(Receive-Job $gpu -Wait -AutoRemoveJob)
    $share = foreach ($id in $p.Id, $dwm.Id) { $v = @($g | Where-Object { $_ -like "$id *" } | ForEach-Object { [double]($_ -split ' ')[1] }); ($v | Measure-Object -Sum).Sum / 6 }
    Start-Sleep 2; Remove-Item $log -ErrorAction SilentlyContinue; Start-Sleep 3
    $idle = @(Get-Content $log -ErrorAction SilentlyContinue).Count
    $m = $lines.Count
    "{0,-6} {1,-7} {2,-10} pictures/s {3,6:N1}  ms per picture median {4,6:N2} p95 {5,6:N2} max {6,7:N2}  CPU dock {7,5:N1}% dwm {8,5:N1}%  GPU dock {9,5:N1}% dwm {10,5:N1}%  drawn while still {11}" -f `
      $tag, $(if ($style -eq 'liquid') { 'Liquid' } else { 'Board' }), $page, ($m / $secs), $(if ($m) { $lines[[int]($m / 2)] }), $(if ($m) { $lines[[int][math]::Floor($m * 0.95)] }), $(if ($m) { $lines[$m - 1] }), ($cpu / $secs / 10), ($dcpu / $secs / 10), $share[0], $share[1], $idle
    if ($Check) {
      # Does the moved picture match one drawn whole? (Scrolled part of the way, pointer off the window.)
      foreach ($i in 1..30) { Wheel 1; Start-Sleep -Milliseconds 20 }; Start-Sleep 2
      foreach ($i in 1..3) { Wheel -1; Start-Sleep -Milliseconds 70 }
      [void][W]::SetCursorPos((Rect).R + 40, (Rect).T + 40); Start-Sleep 3
      $a = Shot; [void][W]::SendMessageW($script:h, 0x31A, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 3; $b = Shot
      $d = New-Object Drawing.Bitmap $a.Width, $a.Height; $max = 0; $big = 0; $diff = 0; $x0 = 99999; $y0 = 99999; $x1 = 0; $y1 = 0; for ($y = 0; $y -lt $a.Height; $y++) { for ($x = 0; $x -lt $a.Width; $x++) { $p1 = $a.GetPixel($x, $y); $p2 = $b.GetPixel($x, $y); if ($p1 -ne $p2) { $m = [math]::Max([math]::Abs($p1.R - $p2.R), [math]::Max([math]::Abs($p1.G - $p2.G), [math]::Abs($p1.B - $p2.B))); $max = [math]::Max($max, $m); if ($m -gt 6) { $big++ }; $d.SetPixel($x, $y, [Drawing.Color]::White); $diff++; $x0 = [math]::Min($x0,$x); $y0 = [math]::Min($y0,$y); $x1 = [math]::Max($x1,$x); $y1 = [math]::Max($y1,$y) } } }
      "CHECK $tag $style $page : $diff pixels differ from a full redraw, within $x0,$y0 to $x1,$y1; largest difference $max of 255, $big over 6"
      $d.Save("$PSScriptRoot\$tag-$style-$page-diff.png")
      $a.Save("$PSScriptRoot\$tag-$style-$page-moved.png"); $b.Save("$PSScriptRoot\$tag-$style-$page-whole.png")
      foreach ($i in 1..30) { OverPage; Wheel 1; Start-Sleep -Milliseconds 20 }
    }
  }
  "alive $(-not $p.HasExited)"
  Stop-Process -Id $p.Id -Force; Start-Sleep 2
}

try {
  if ($Only) { Run 'after' $After $Only } else { foreach ($style in 'liquid','system') { Run 'before' $Before $style; Run 'after' $After $style } }
} finally {
  foreach ($n in 'config.json','run-without-installing.txt','setup-done') { if (Test-Path "$keep\$n") { Copy-Item "$keep\$n" "$cfgDir\$n" -Force } else { Remove-Item "$cfgDir\$n" -ErrorAction SilentlyContinue } }
  $env:HARBOR_FRAME_LOG = $null
  if ($was) { Start-Process $was }
}
