#!/usr/bin/env sh
# Reel Maker launcher for macOS / Linux.
cd "$(dirname "$0")" || exit 1

for tool in ffmpeg yt-dlp; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "[!] $tool was not found on PATH."
    echo "    macOS: brew install $tool    Linux: sudo apt install $tool  (yt-dlp: pip install -U yt-dlp)"
    echo "    or set its full path in config.toml under [tools]."
    echo
  fi
done

exec ./reelmaker "$@"
