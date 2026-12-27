# Reads a timing log: how long each step took, and what happened in the longest waits between
# two widget pictures.   powershell -File summarize.ps1 perf.txt
param([string]$Log)
$rows = foreach ($l in Get-Content $Log) { $a = $l -split ' '; if ($a.Count -eq 3) { [pscustomobject]@{ t = [double]$a[0] / 1000; name = $a[1]; ms = [double]$a[2] / 1000 } } }
foreach ($g in $rows | Group-Object name) {
  $v = @($g.Group.ms | Sort-Object)
  "{0,-12} n={1,6} median={2,7:N2} p95={3,7:N2} max={4,7:N2} ms" -f $g.Name, $v.Count, $v[[int]($v.Count / 2)], $v[[math]::Floor($v.Count * 0.95)], $v[-1]
}
$ends = @($rows | Where-Object name -eq 'widgetdraw')
$gaps = for ($i = 1; $i -lt $ends.Count; $i++) { [pscustomobject]@{ from = $ends[$i - 1].t; to = $ends[$i].t; gap = $ends[$i].t - $ends[$i - 1].t } }
"Longest waits between widget pictures (waits over 500 ms left out):"
foreach ($w in $gaps | Where-Object gap -lt 500 | Sort-Object gap -Descending | Select-Object -First 8) {
  $in = $rows | Where-Object { $_.t -gt $w.from -and $_.t -le $w.to }
  "  {0:N1} ms: {1}" -f $w.gap, (($in | ForEach-Object { "{0} {1:N1}" -f $_.name, $_.ms }) -join ', ')
}
