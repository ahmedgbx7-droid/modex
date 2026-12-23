#!/system/bin/sh
# Run the release armv7 physics bench from CI artifact engine-armv7-bin.
# Usage: ENGINE_RELEASE_URL=<zip-or-elf> bench.sh
# The zip entry is physics_bench. A raw ELF URL is run as-is.
set -eu
: "${ENGINE_RELEASE_URL:?set ENGINE_RELEASE_URL to the engine-armv7-bin zip or the physics_bench ELF}"
command -v curl >/dev/null 2>&1 || { echo "curl is required" >&2; exit 1; }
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
  BIN="$DIR/physics_bench"
else
  BIN="$DIR/physics_bench"
  cp "$PKG" "$BIN"
fi
chmod 700 "$BIN"
exec "$BIN"
