# Installs into a throw-away folder, measures the idle app, uninstalls, and looks for leftovers.
param([string]$Setup, [string]$Dir)
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SAWT'
if (Test-Path $key) { 'SAWT is already installed here, not touching it'; exit 1 }
Start-Process $Setup -ArgumentList '/S', "/D=$Dir" -Wait
"installed: {0:N0} MB, files: {1}" -f ((Get-ChildItem $Dir -Recurse -File | Measure-Object Length -Sum).Sum / 1MB), ((Get-ChildItem $Dir -File).Name -join ', ')
New-Item -ItemType Directory "$Dir\data" -Force | Out-Null   # portable mode: keep the real profile untouched
'{"onboarded":true}' | Set-Content "$Dir\data\settings.json" -Encoding ascii
$t = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process "$Dir\sawt.exe" -ArgumentList '--hidden' -PassThru
Start-Sleep 8; $p.Refresh()
$kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)")
$c0 = $p.TotalProcessorTime; $s0 = (Get-Counter "\Process(sawt)\IO Data Operations/sec" -ErrorAction SilentlyContinue)
Start-Sleep 30; $p.Refresh()
"idle 30 s: CPU time {0:N0} ms, working set {1:N1} MB, private {2:N1} MB, threads {3}, child processes {4}, connections {5}" -f ($p.TotalProcessorTime - $c0).TotalMilliseconds, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.Threads.Count, $kids.Count, @(Get-NetTCPConnection -OwningProcess $p.Id -ErrorAction SilentlyContinue).Count
Stop-Process $p -Force; $p.WaitForExit()
Start-Process "$Dir\uninstall.exe" -ArgumentList '/S', "_?=$Dir" -Wait; Start-Sleep 2
"after uninstall: registry key {0}, start menu {1}, left in folder: {2}" -f (Test-Path $key), (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\SAWT.lnk"), ((Get-ChildItem $Dir -Name -ErrorAction SilentlyContinue) -join ', ')
Remove-Item $Dir -Recurse -Force -ErrorAction SilentlyContinue
