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
command -v unzip >/dev/null 2>&1 || { echo "unzip is required" >&2; exit 1; }
if unzip -tq "$PKG" >/dev/null 2>&1; then
  unzip -o "$PKG" -d "$DIR"
  BIN="$DIR/physics_bench"
else
  BIN="$DIR/physics_bench"
  cp "$PKG" "$BIN"
fi
chmod 700 "$BIN"
exec "$BIN"
