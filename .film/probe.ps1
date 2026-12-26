Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null=[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null=[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$asTask=([System.WindowsRuntimeSystemExtensions].GetMethods()|?{$_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'})[0]
function Await($op,$t){$task=$asTask.MakeGenericMethod($t).Invoke($null,@($op));$task.Wait(-1)|Out-Null;$task.Result}
(Get-CimInstance Win32_OperatingSystem).Caption
function Codecs { foreach($p in "*HEIF*","*HEVC*"){ Get-AppxPackage $p | ForEach-Object { "$($_.Name) $($_.Version)" } } }
Codecs
function Probe {
  foreach($n in 'day','plain'){
    try{
      $f=Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync((Resolve-Path ".film\$n.heic").Path)) ([Windows.Storage.StorageFile])
      $s=Await ($f.OpenAsync('Read')) ([Windows.Storage.Streams.IRandomAccessStream])
      $d=Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($s)) ([Windows.Graphics.Imaging.BitmapDecoder])
      "$n frames=$($d.FrameCount) size=$($d.PixelWidth)x$($d.PixelHeight)"
      for($i=0;$i -lt $d.FrameCount;$i++){
        $fr=Await ($d.GetFrameAsync($i)) ([Windows.Graphics.Imaging.BitmapFrame])
        $px=Await ($fr.GetPixelDataAsync()) ([Windows.Graphics.Imaging.PixelDataProvider])
        $b=$px.DetachPixelData(); $m=[int]($b.Length/2); "  frame $i $($fr.PixelWidth)x$($fr.PixelHeight) mid=$($b[$m]),$($b[$m+1]),$($b[$m+2])"
      }
    }catch{ "$n failed: $($_.Exception.InnerException.Message) $($_.Exception.Message)" }
  }
}
Probe
if(-not (Get-AppxPackage *HEVCVideo*) -or -not (Get-AppxPackage *HEIF*)){
  'trying the Store'
  foreach($id in '9PMMSR1CGPWG','9N4WGH0Z6VHQ'){ winget install --id $id --source msstore --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1 | Select-Object -Last 4 }
  Codecs
  Probe
}
