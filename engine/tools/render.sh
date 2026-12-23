#!/system/bin/sh
# Record a demo with the armv7 render_video executable from CI artifact
# engine-armv7-bin (a zip of render_video + physics_bench), or a raw ELF.
# Usage: ENGINE_RELEASE_URL=<zip-or-elf> render.sh [shop|cow] [out.mp4]
set -eu
: "${ENGINE_RELEASE_URL:?set ENGINE_RELEASE_URL to the engine-armv7-bin zip or the render_video ELF}"
SCENE=${1:-shop}
OUT=${2:-${SCENE}.mp4}
case "$SCENE" in
  shop|cow) ;;
  *) echo "scene must be shop or cow (render_video <scene> [out.mp4])" >&2; exit 1 ;;
esac
command -v curl >/dev/null 2>&1 || { echo "curl is required" >&2; exit 1; }
command -v ffmpeg >/dev/null 2>&1 || { echo "ffmpeg is required" >&2; exit 1; }
DIR=${TMPDIR:-/data/local/tmp}/modex-engine
mkdir -p "$DIR"
PKG="$DIR/download.bin"
curl -L --fail --silent --show-error "$ENGINE_RELEASE_URL" -o "$PKG"
if python3 -c 'import sys; raise SystemExit(0 if open(sys.argv[1],"rb").read(2)==b"PK" else 1)' "$PKG" 2>/dev/null; then
  if command -v unzip >/dev/null 2>&1; then
    unzip -o "$PKG" -d "$DIR"
  else
    python3 -c 'import sys,zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$PKG" "$DIR"
  fi
  BIN="$DIR/render_video"
else
  BIN="$DIR/render_video"
  cp "$PKG" "$BIN"
fi
chmod 700 "$BIN"
exec "$BIN" "$SCENE" "$OUT"
