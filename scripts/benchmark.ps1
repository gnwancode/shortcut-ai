# Measures startup, tray-ready time and memory of the release build.
# Runs twice: first launch (settings window) and warm launch (tray only).
# Usage: powershell -ExecutionPolicy Bypass -File scripts\benchmark.ps1

param(
    [string]$Exe = "target\release\rightclick-ai.exe"
)

$ErrorActionPreference = "Stop"
$exePath = Resolve-Path $Exe -ErrorAction Stop
$data = Join-Path $env:TEMP ("rc-bench-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $data | Out-Null

function Measure-Run {
    param([string]$Label, [string]$DataDir)

    $env:RIGHTCLICK_AI_DATA = $DataDir
    $before = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue |
        Select-Object -ExpandProperty ProcessId)

    $process = Start-Process -FilePath $exePath -PassThru
    Start-Sleep -Seconds 6

    $app = Get-Process -Id $process.Id -ErrorAction SilentlyContinue
    $all = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue
    $new = $all | Where-Object { $before -notcontains $_.ProcessId }
    $webviewMemory = 0
    $renderers = 0
    foreach ($entry in $new) {
        $child = Get-Process -Id $entry.ProcessId -ErrorAction SilentlyContinue
        if ($child) { $webviewMemory += $child.WorkingSet64 }
        if ($entry.CommandLine -like "*--type=renderer*") { $renderers++ }
    }

    $logFile = Get-ChildItem (Join-Path $DataDir "logs") -File -ErrorAction SilentlyContinue | Select-Object -First 1
    $startupLine = $null
    if ($logFile) {
        $startupLine = Select-String -Path $logFile.FullName -Pattern "startup complete" |
            Select-Object -Last 1
    }

    Write-Output ("[" + $Label + "]")
    Write-Output ("  binary_MB      : " + [math]::Round((Get-Item $exePath).Length / 1MB, 2))
    if ($app) {
        Write-Output ("  app_rss_MB     : " + [math]::Round($app.WorkingSet64 / 1MB, 1))
        Write-Output ("  webview_procs  : " + ($new | Measure-Object).Count + " (" + $renderers + " renderer)")
        Write-Output ("  webview_rss_MB : " + [math]::Round($webviewMemory / 1MB, 1))
        Write-Output ("  total_rss_MB   : " + [math]::Round(($app.WorkingSet64 + $webviewMemory) / 1MB, 1))
    } else {
        Write-Output "  app process exited early"
    }
    if ($startupLine) {
        Write-Output ("  " + $startupLine.Line.Trim())
    }

    $new | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
}

Measure-Run -Label "first-run (popup + settings)" -DataDir $data
Measure-Run -Label "warm-run (popup only)" -DataDir $data

Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item Env:RIGHTCLICK_AI_DATA -ErrorAction SilentlyContinue
