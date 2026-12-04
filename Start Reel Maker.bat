@echo off
cd /d "%~dp0"
title Reel Maker
if not exist "target\release\reelmaker.exe" (
  echo First run: building Reel Maker. This takes a few minutes, only once...
  cargo build --release || (echo Build failed. & pause & exit /b 1)
)
"target\release\reelmaker.exe"
pause
