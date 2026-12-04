@echo off
cd /d "%~dp0"
title Reel Maker

where ffmpeg >nul 2>nul || (
  echo [!] ffmpeg was not found on PATH.
  echo     Install it with:  winget install Gyan.FFmpeg
  echo     or set its full path in config.toml under [tools].
  echo.
)
where yt-dlp >nul 2>nul || (
  echo [!] yt-dlp was not found on PATH.
  echo     Install it with:  winget install yt-dlp.yt-dlp
  echo     or set its full path in config.toml under [tools].
  echo.
)

"%~dp0reelmaker.exe" %*
pause
