@echo off
setlocal
title Shortcut AI (dev)
cd /d "%~dp0"
set SHORTCUT_AI_LOG=debug,rightclick_core=debug
cargo run -p shortcut-ai
