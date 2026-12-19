# Passive local sampling. No keyboard, mouse, configuration or process changes.
[CmdletBinding()]
param([ValidateRange(5,3600)][int]$Seconds = 30)
$ErrorActionPreference = 'Stop'
$dock = @(Get-Process -Name HarborDock)
if ($dock.Count -ne 1) { throw 'Expected one installed Harbor Dock process.' }
$dock = $dock[0]
if (-not ('DockProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DockProbe {
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeoutW(IntPtr hwnd,uint msg,IntPtr w,IntPtr l,uint flags,uint timeout,out IntPtr result);
}
'@
}
$window = [DockProbe]::FindWindow('HarborDockController','Not Another Dock Controller')
[uint32]$owner = 0
[void][DockProbe]::GetWindowThreadProcessId($window,[ref]$owner)
if ($owner -ne $dock.Id) { throw 'Current controller does not belong to Harbor Dock.' }
$gpuPaths = @()
try {
    $gpuPaths = @((Get-Counter '\GPU Engine(*)\Utilization Percentage').CounterSamples |
        Where-Object InstanceName -Like "pid_$($dock.Id)_*" | ForEach-Object Path)
} catch { Write-Verbose 'GPU counters unavailable' }
$durations = [Collections.Generic.List[double]]::new()
$failed = 0
$watch = [Diagnostics.Stopwatch]::StartNew()
$dock.Refresh()
$startCpu = $dock.CPU
$rows = for ($i=0; $i -le $Seconds; $i++) {
    if ($dock.HasExited) { throw 'Dock exited while measuring.' }
    $dock.Refresh()
    $peak = $null
    if ($gpuPaths.Count) {
        try {
            $engines = (Get-Counter -Counter $gpuPaths).CounterSamples | Where-Object Status -In 0,1
            $peak = ($engines | Measure-Object CookedValue -Maximum).Maximum
        } catch { Write-Verbose 'GPU sample unavailable' }
    }
    [pscustomobject]@{PrivateMiB=$dock.PrivateMemorySize64/1MB; WorkingMiB=$dock.WorkingSet64/1MB; Threads=$dock.Threads.Count; Handles=$dock.HandleCount; BusiestEngine=$peak}
    $answer = [IntPtr]::Zero
    $ping = [Diagnostics.Stopwatch]::StartNew()
    if ([DockProbe]::SendMessageTimeoutW($window,0,0,0,2,500,[ref]$answer) -ne [IntPtr]::Zero) {
        $durations.Add($ping.Elapsed.TotalMilliseconds)
    } else { $failed++ }
    if ($i -lt $Seconds) { Start-Sleep -Milliseconds ([int][math]::Max(0.,1000*($i+1)-$watch.Elapsed.TotalMilliseconds)) }
}
$dock.Refresh()
$durations.Sort()
[pscustomobject]@{
    Seconds=[math]::Round($watch.Elapsed.TotalSeconds,2)
    CPUPercentOneCore=[math]::Round(100*($dock.CPU-$startCpu)/$watch.Elapsed.TotalSeconds,2)
    FailedPings=$failed
    ControllerP95ms=if ($durations.Count) {[math]::Round($durations[[math]::Ceiling($durations.Count*.95)-1],3)}
} | Format-List
foreach ($key in 'PrivateMiB','WorkingMiB','Handles','Threads','BusiestEngine') {
    $values = @($rows | ForEach-Object { $_.$key } | Where-Object { $null -ne $_ })
    if (!$values.Count) { Write-Output "$key unavailable"; continue }
    $stats = $values | Measure-Object -Minimum -Maximum -Average
    '{0} (n={1}) first={2:N2} last={3:N2} min={4:N2} max={5:N2} mean={6:N2}' -f $key,$values.Count,$values[0],$values[-1],$stats.Minimum,$stats.Maximum,$stats.Average
}
