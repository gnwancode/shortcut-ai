# Measures the native release build footprint.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\benchmark.ps1
# Runs the settings window cold and warm (second run reuses compiled shaders/OS cache).

param(
    [string]$Exe = "target\release\shortcut-ai.exe",
    [int]$Runs = 2
)

$ErrorActionPreference = "Stop"
$exePath = (Resolve-Path $Exe -ErrorAction Stop).Path
$data = Join-Path $env:TEMP ("shortcut-ai-bench-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $data | Out-Null
$env:SHORTCUT_AI_DATA = $data

Write-Output ("binary_MB      : " + [math]::Round((Get-Item $exePath).Length / 1MB, 2))

for ($run = 1; $run -le $Runs; $run++) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $process = Start-Process -FilePath $exePath -ArgumentList "--settings" -PassThru
    $readyMs = $null
    for ($i = 0; $i -lt 300; $i++) {
        Start-Sleep -Milliseconds 50
        $proc = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
        if (-not $proc) { break }
        if ($proc.MainWindowTitle -like "*Pengaturan*") {
            $readyMs = [math]::Round($sw.Elapsed.TotalMilliseconds)
            break
        }
    }
    Start-Sleep -Milliseconds 800
    $app = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
    Write-Output ("[run $run]")
    Write-Output ("  startup_to_settings_ms : " + $(if ($null -ne $readyMs) { $readyMs } else { "timeout" }))
    if ($app) {
        Write-Output ("  app_rss_MB            : " + [math]::Round($app.WorkingSet64 / 1MB, 1))
        Write-Output ("  private_MB            : " + [math]::Round($app.PrivateMemorySize64 / 1MB, 1))
        Write-Output ("  threads / handles     : " + $app.Threads.Count + " / " + $app.HandleCount)
    }
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 600
}

$logFile = Get-ChildItem (Join-Path $data "logs") -File -ErrorAction SilentlyContinue | Select-Object -First 1
if ($logFile) {
    Write-Output ("log            : " + $logFile.FullName)
    Get-Content $logFile.FullName | Select-Object -Last 3
}

Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item Env:SHORTCUT_AI_DATA -ErrorAction SilentlyContinue
