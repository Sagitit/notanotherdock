# Times fast scrolling in the Settings window, the version before against the new one, in Liquid
# glass and in Board. before.exe and after.exe have to be beside this file.
#   powershell -ExecutionPolicy Bypass -File measure.ps1
# About 2 minutes. Stops at once if the mouse or keyboard is used, puts the dock's settings back
# and starts the dock that was running again.
param([string]$Only, [int]$Seconds = 5)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out PT p);
  [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("winmm.dll")] public static extern uint timeBeginPeriod(uint ms);
  public static bool AnyKey() { for (int k = 1; k < 255; k++) if ((GetAsyncKeyState(k) & 0x8000) != 0) return true; return false; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr](-4)); [void][W]::timeBeginPeriod(1)
$cfgDir = "$env:APPDATA\HarborDock"; $cfg = "$cfgDir\config.json"; $keep = "$env:TEMP\scroll-timing-keep"
$log = "$env:TEMP\scroll-ticks.log"; $seen = "$env:TEMP\scroll-seen.log"
New-Item -ItemType Directory -Force $cfgDir, $keep | Out-Null
$files = 'config.json','run-without-installing.txt','setup-done'
$running = @(Get-Process | Where-Object { $_.ProcessName -match '^(not-another-dock|NotAnotherDock|HarborDock)$' -or $_.MainWindowTitle -eq 'Not Another Dock Settings' })
$was = $running | ForEach-Object { $_.Path } | Where-Object { $_ } | Select-Object -First 1
$running | Stop-Process -Force; Start-Sleep 2
foreach ($n in $files) { Remove-Item "$keep\$n" -ErrorAction SilentlyContinue; if (Test-Path "$cfgDir\$n") { Copy-Item "$cfgDir\$n" "$keep\$n" } }
$script:mine = $null

function Yours { $p = New-Object W+PT; [void][W]::GetCursorPos([ref]$p); if (($script:mine -and ([math]::Abs($p.X - $script:mine[0]) + [math]::Abs($p.Y - $script:mine[1])) -gt 3) -or [W]::AnyKey()) { throw 'Stopped: the mouse or keyboard was used.' } }
function Rest([double]$s) { $c = [Diagnostics.Stopwatch]::StartNew(); while ($c.Elapsed.TotalSeconds -lt $s) { Yours; Start-Sleep -Milliseconds 40 } }
function To($x, $y) { [void][W]::SetCursorPos($x, $y); $script:mine = @($x, $y) }
function Rect { $r = New-Object W+RECT; [void][W]::GetWindowRect($script:h, [ref]$r); $r }
function Cpu($p) { if ($p) { $p.Refresh(); $p.TotalProcessorTime.TotalMilliseconds } else { 0 } }
# A notch every 30 ms, down fifteen and up fifteen.
function Spin { $c = [Diagnostics.Stopwatch]::StartNew(); $n = 0; while ($c.Elapsed.TotalSeconds -lt $Seconds) { Yours; [W]::mouse_event(0x800, 0, 0, $(if ([math]::Floor($n / 15) % 2) { 120 } else { -120 }), [IntPtr]::Zero); $n++; Start-Sleep -Milliseconds 30 }; $c.Elapsed.TotalSeconds }

function Run($tag, $exe, $style) {
  $c = if (Test-Path "$keep\config.json") { Get-Content "$keep\config.json" -Raw | ConvertFrom-Json } else { New-Object psobject }
  $look = if ($style -eq 'Liquid') { @{ background_color = 'liquid' } } else { @{ background_color = 'system'; widget_style = 'board' } }
  foreach ($k in $look.Keys) { $c | Add-Member -NotePropertyName $k -NotePropertyValue $look[$k] -Force }
  [IO.File]::WriteAllText($cfg, ($c | ConvertTo-Json -Depth 20)); [IO.File]::WriteAllText("$cfgDir\run-without-installing.txt", $exe); [IO.File]::WriteAllText("$cfgDir\setup-done", "1")
  $env:HARBOR_FRAME_LOG = $log; $env:HARBOR_SEEN_LOG = $seen
  Remove-Item "$seen*" -ErrorAction SilentlyContinue
  $script:proc = $p = Start-Process $exe -ArgumentList '--settings' -PassThru
  Rest 6
  $script:h = [W]::FindWindowW('HarborDockSettings', [NullString]::Value)
  if ($script:h -eq [IntPtr]::Zero) { throw "no Settings window from $exe" }
  [void][W]::SetForegroundWindow($script:h); $s = [W]::GetDpiForWindow($script:h) / 96.0
  foreach ($page in $(if ($style -eq 'Liquid') { 'Appearance' }), 'Wallpapers' | Where-Object { $_ }) { # (Board's Appearance page fits its window: nothing to scroll.)
    $y = if ($style -eq 'Liquid') { @{ Appearance = 113; Wallpapers = 149 }[$page] } else { @{ Appearance = 150; Wallpapers = 194 }[$page] }
    $r = Rect; To ($r.L + [int](100 * $s)) ($r.T + [int]($y * $s)); Start-Sleep -Milliseconds 200
    [W]::mouse_event(2,0,0,0,[IntPtr]::Zero); [W]::mouse_event(4,0,0,0,[IntPtr]::Zero); Start-Sleep -Milliseconds 100
    To ([int](($r.L + $r.R) / 2 + 100 * $s)) ([int](($r.T + $r.B) / 2)); Rest 4
    # 1: what it costs.
    $dwm = Get-Process dwm -ErrorAction SilentlyContinue | Select-Object -First 1
    $gpu = Start-Job { param($ids, $n) Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage' -SampleInterval 1 -MaxSamples $n -ErrorAction SilentlyContinue | ForEach-Object { foreach ($s in $_.CounterSamples) { foreach ($id in $ids) { if ($s.InstanceName -like "pid_${id}_*") { "$id $($s.CookedValue)" } } } } } -ArgumentList @($p.Id, $dwm.Id), ($Seconds - 1)
    Rest 1
    Remove-Item $log -ErrorAction SilentlyContinue; $c0 = Cpu $p; $d0 = Cpu $dwm
    $secs = Spin
    $cpu = ((Cpu $p) - $c0) / $secs / 10; $dcpu = ((Cpu $dwm) - $d0) / $secs / 10
    $lines = @(Get-Content $log -ErrorAction SilentlyContinue)
    $ms = @($lines | Where-Object { $_ -like '0 *' } | ForEach-Object { [double]($_ -split ' ')[1] } | Sort-Object)
    $drew = @($lines | Where-Object { $_ -like 'P *' } | ForEach-Object { [double]($_ -split ' ')[1] })
    $g = @(Receive-Job $gpu -Wait -AutoRemoveJob)
    $share = foreach ($id in $p.Id, $dwm.Id) { ((@($g | Where-Object { $_ -like "$id *" } | ForEach-Object { [double]($_ -split ' ')[1] }) | Measure-Object -Sum).Sum) / ($Seconds - 1) }
    Rest 1; Remove-Item $log -ErrorAction SilentlyContinue; Rest 1.5
    $idle = @(Get-Content $log -ErrorAction SilentlyContinue).Count
    # 2: the pictures that really reach the screen, and the time between them.
    New-Item "$seen.on" -ItemType File -Force | Out-Null; Rest 0.6
    [void](Spin); Remove-Item "$seen.on"; Rest 0.5
    $t = @(Get-Content $seen -ErrorAction SilentlyContinue)
    if ($t.Count -gt 20 -and "$($t[0])" -notlike 'error*') {
      $at = $t | ForEach-Object { [double]$_ / 10000 }
      $gap = @(for ($i = 1; $i -lt $at.Count; $i++) { $at[$i] - $at[$i - 1] }); $o = @($gap | Sort-Object)
      $mid = $o[[int]($o.Count / 2)]
      $screen = "pictures/s {0:N0}, gap median {1:N1} ms p95 {2:N1} max {3:N1}, over 1.5x {4:N0}%" -f (1000 * $gap.Count / ($at[-1] - $at[0])), $mid, $o[[math]::Floor($o.Count * 0.95)], $o[-1], (100 * @($gap | Where-Object { $_ -gt 1.5 * $mid }).Count / $gap.Count)
    } else { $screen = "pictures not measured ($($t | Select-Object -First 1))" }
    "RESULT {0,-6} {1,-6} {2,-10} {3} | CPU dock {4:N1}% dwm {5:N1}% | GPU dock {6:N1}% dwm {7:N1}% | dock per step median {8:N2} p95 {9:N2} max {10:N2} ms | drawn {12} times, {13:N1} Mpx | steps while still {11}" -f $tag, $style, $page, $screen, $cpu, $dcpu, $share[0], $share[1], $(if ($ms) { $ms[[int]($ms.Count / 2)] }), $(if ($ms) { $ms[[math]::Floor($ms.Count * 0.95)] }), $(if ($ms) { $ms[-1] }), $idle, $drew.Count, ((@($drew | Where-Object { $_ -gt 0 }) | Measure-Object -Sum).Sum / 1e6)
  }
  if ($p.HasExited) { "RESULT $tag $style CLOSED BY ITSELF" }
  Stop-Process -Id $p.Id -Force; $script:proc = $null; $script:mine = $null; Start-Sleep 1
}

try {
  foreach ($style in 'Liquid','Board') { if (!$Only -or $Only -eq $style) { Run 'before' "$PSScriptRoot\before.exe" $style; Run 'after' "$PSScriptRoot\after.exe" $style } }
} finally {
  if ($script:proc -and !$script:proc.HasExited) { Stop-Process -Id $script:proc.Id -Force; Start-Sleep 1 }
  Remove-Item "$seen*", $log -ErrorAction SilentlyContinue
  foreach ($n in $files) { if (Test-Path "$keep\$n") { Copy-Item "$keep\$n" "$cfgDir\$n" -Force } else { Remove-Item "$cfgDir\$n" -ErrorAction SilentlyContinue } }
  $env:HARBOR_FRAME_LOG = $null; $env:HARBOR_SEEN_LOG = $null
  if ($was) { Start-Process $was }
}
