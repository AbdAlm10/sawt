# Collects the llama.cpp engine into src-tauri/engine so it can be bundled.
# Source: the official winget package (winget install ggml.llamacpp), or any folder passed as -From.
param([string]$From = "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\ggml.llamacpp_Microsoft.Winget.Source_8wekyb3d8bbwe")
$ErrorActionPreference = 'Stop'
$to = Join-Path $PSScriptRoot '..\src-tauri\engine'
New-Item -ItemType Directory -Force $to | Out-Null
$files = 'llama-server.exe', 'llama-server-impl.dll', 'llama-common.dll', 'llama.dll', 'mtmd.dll', 'ggml.dll', 'ggml-base.dll',
         'ggml-vulkan.dll', 'libomp.dll', 'LICENSE-LLVM-OpenMP'
$files += Get-ChildItem $From -Filter 'ggml-cpu-*.dll' | ForEach-Object Name
foreach ($f in $files) { Copy-Item (Join-Path $From $f) $to -Force }
'{0} files, {1:N0} MB' -f $files.Count, ((Get-ChildItem $to | Measure-Object Length -Sum).Sum / 1MB)
