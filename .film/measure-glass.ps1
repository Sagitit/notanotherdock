# Measures what the dock costs while it runs. Changes nothing.
# Run with the dock open:  powershell -ExecutionPolicy Bypass -File measure-glass.ps1
param([int]$Seconds = 30, [string[]]$Name = @('NotAnotherDock', 'HarborDock', 'not-another-dock'))
$p = Get-Process -Name $Name -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $p) { "The dock isn't running."; exit 1 }
$dwm = Get-Process -Name dwm -ErrorAction SilentlyContinue | Select-Object -First 1
function GpuOf($id) {
    $c = Get-Counter "\GPU Engine(pid_${id}_*engtype_3D)\Utilization Percentage" -ErrorAction SilentlyContinue
    if ($c) { ($c.CounterSamples | Measure-Object CookedValue -Sum).Sum } else { $null }
}
function Show($values) {
    $v = @($values | Where-Object { $_ -ne $null })
    if (-not $v.Count) { return "not available on this PC" }
    "{0:N1}% average, {1:N1}% peak" -f ($v | Measure-Object -Average).Average, ($v | Measure-Object -Maximum).Maximum
}
$hz = (Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate | ForEach-Object CurrentRefreshRate) -join ', '
"Screen refresh: $hz Hz. Measuring for $Seconds seconds..."
$cpu0 = $p.CPU; $start = Get-Date; $dock = @(); $win = @()
while (((Get-Date) - $start).TotalSeconds -lt $Seconds) {
    $dock += GpuOf $p.Id
    if ($dwm) { $win += GpuOf $dwm.Id }
    Start-Sleep -Milliseconds 500
}
$p.Refresh()
$took = ((Get-Date) - $start).TotalSeconds
"Dock CPU: {0:N1}% of one core" -f (100 * ($p.CPU - $cpu0) / $took)
"Dock graphics card: $(Show $dock)"
"Windows drawing the screen (dwm), graphics card: $(Show $win)"
"Dock memory: {0:N0} MB" -f ($p.PrivateMemorySize64 / 1MB)
