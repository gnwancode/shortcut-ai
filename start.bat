@echo off
setlocal
title Shortcut AI
cd /d "%~dp0"

if exist "target\release\shortcut-ai.exe" (
    start "" "target\release\shortcut-ai.exe"
    exit /b 0
)

if exist "target\release\rightclick-ai.exe" (
    start "" "target\release\rightclick-ai.exe"
    exit /b 0
)

if exist "dist\shortcut-ai.exe" (
    start "" "dist\shortcut-ai.exe"
    exit /b 0
)

if exist "dist\rightclick-ai.exe" (
    start "" "dist\rightclick-ai.exe"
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
cargo build --release -p shortcut-ai
if errorlevel 1 (
    echo [ERROR] Build failed. See the output above.
    pause
    exit /b 1
)

start "" "target\release\shortcut-ai.exe"
