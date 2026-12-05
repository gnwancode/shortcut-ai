@echo off
setlocal
title shortcutAI (dev)
cd /d "%~dp0"
set RIGHTCLICK_AI_LOG=debug,rightclick_core=debug
cargo run -p rightclick-ai
