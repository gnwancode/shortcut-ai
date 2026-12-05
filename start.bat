@echo off
setlocal
title shortcutAI
cd /d "%~dp0"

if exist "target\release\rightclick-ai.exe" (
    start "" "target\release\rightclick-ai.exe"
    exit /b 0
)

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] Rust toolchain not found.
    echo         Install it from https://rustup.rs then run this file again.
    pause
    exit /b 1
)

echo [Build] First run: compiling the release binary ^(a few minutes^)...
cargo build --release -p rightclick-ai
if errorlevel 1 (
    echo [ERROR] Build failed. See the output above.
    pause
    exit /b 1
)

start "" "target\release\rightclick-ai.exe"
