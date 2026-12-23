# Measures the native release build footprint.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\benchmark.ps1

param(
    [string]$Exe = "target\release\shortcut-ai.exe"
)

$ErrorActionPreference = "Stop"
$exePath = Resolve-Path $Exe -ErrorAction Stop
$data = Join-Path $env:TEMP ("shortcut-ai-bench-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $data | Out-Null
$env:SHORTCUT_AI_DATA = $data

$started = Get-Date
$process = Start-Process -FilePath $exePath -ArgumentList "--settings" -PassThru
Start-Sleep -Seconds 5
$app = Get-Process -Id $process.Id -ErrorAction SilentlyContinue

Write-Output ("binary_MB      : " + [math]::Round((Get-Item $exePath).Length / 1MB, 2))
if ($app) {
    Write-Output ("app_rss_MB     : " + [math]::Round($app.WorkingSet64 / 1MB, 1))
    Write-Output ("private_MB     : " + [math]::Round($app.PrivateMemorySize64 / 1MB, 1))
    Write-Output ("threads        : " + $app.Threads.Count)
    Write-Output ("handles        : " + $app.HandleCount)
} else {
    Write-Output "app process exited early"
}

$logFile = Get-ChildItem (Join-Path $data "logs") -File -ErrorAction SilentlyContinue | Select-Object -First 1
if ($logFile) {
    Write-Output ("log            : " + $logFile.FullName)
    Get-Content $logFile.FullName | Select-Object -Last 5
}

Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500
Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item Env:SHORTCUT_AI_DATA -ErrorAction SilentlyContinue
