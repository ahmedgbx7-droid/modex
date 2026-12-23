#!/system/bin/sh
set -eu
: "${ENGINE_RELEASE_URL:?set ENGINE_RELEASE_URL to the armv7 engine executable/release asset URL}"
OUT=${1:-render.mp4}
BIN=${TMPDIR:-/data/local/tmp}/modex-engine-armv7
command -v curl >/dev/null 2>&1 || { echo 'curl is required' >&2; exit 1; }
command -v ffmpeg >/dev/null 2>&1 || { echo 'ffmpeg is required' >&2; exit 1; }
curl -L --fail --silent --show-error "$ENGINE_RELEASE_URL" -o "$BIN"
chmod 700 "$BIN"
exec "$BIN" --scene two_balls --width 1920 --height 1080 --fps 30 --output "$OUT"
