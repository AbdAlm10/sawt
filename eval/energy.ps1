# Measures real battery drain (mW) per device: engine idle but loaded, and while transcribing.
# Run on battery power, with the machine otherwise quiet.
param([string]$Model, [string]$Mmproj, [string]$Server, [int]$Seconds = 20)
$clips = Get-ChildItem "$PSScriptRoot\clips\syr_*.wav" | Select-Object -First 20
function Drain([scriptblock]$Work) {
  $s = @(); $n = 0; $t = [Diagnostics.Stopwatch]::StartNew()
  while ($t.Elapsed.TotalSeconds -lt $Seconds) {
    if ($Work) { & $Work $n; $n++ } else { Start-Sleep -Milliseconds 900 }
    $s += (Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus | Select-Object -First 1).DischargeRate
  }
  [pscustomobject]@{ mW = [int](($s | Select-Object -Skip 3 | Measure-Object -Average).Average); n = $n }
}
if (-not (Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus | Select-Object -First 1).Discharging) { 'Not on battery'; exit 1 }
$base = Drain $null
"baseline            {0,6} mW" -f $base.mW
foreach ($d in 'Vulkan1', 'Vulkan0', 'none') {
  $port = 8900 + (Get-Random -Maximum 90)
  $a = @('-m', "`"$Model`"", '--mmproj', "`"$Mmproj`"", '--host', '127.0.0.1', '--port', $port, '-c', '2048', '-np', '1', '--cache-ram', '0', '--no-ui', '-t', '4', '--device', $d)
  $a += if ($d -eq 'none') { '-ngl', '0', '--no-mmproj-offload' } else { '-ngl', '99' }
  $p = Start-Process $Server -ArgumentList $a -PassThru -WindowStyle Hidden
  do { Start-Sleep -Milliseconds 200; try { $ok = (Invoke-WebRequest "http://127.0.0.1:$port/health" -UseBasicParsing -TimeoutSec 1).StatusCode -eq 200 } catch { $ok = $false } } until ($ok -or $p.HasExited)
  $send = { param($i) $b = [Convert]::ToBase64String([IO.File]::ReadAllBytes($clips[$i % $clips.Count].FullName))
    $j = '{"messages":[{"role":"user","content":[{"type":"input_audio","input_audio":{"data":"' + $b + '","format":"wav"}}]}],"temperature":0,"max_tokens":300}'
    Invoke-RestMethod "http://127.0.0.1:$port/v1/chat/completions" -Method Post -Body $j -ContentType 'application/json' | Out-Null }
  & $send 0; & $send 1; Start-Sleep 6
  $idle = Drain $null
  $busy = Drain $send
  Stop-Process $p -Force; $p.WaitForExit(); Start-Sleep 5
  $joule = ($busy.mW - $base.mW) / 1000 * $Seconds / [math]::Max($busy.n, 1)
  "{0,-8} loaded idle {1,6} mW ({2:+0;-0} vs baseline) | busy {3,6} mW, {4,3} clips, {5:N1} J per clip" -f $d, $idle.mW, ($idle.mW - $base.mW), $busy.mW, $busy.n, $joule
}
