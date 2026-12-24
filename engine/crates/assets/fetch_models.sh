#!/bin/sh
# Downloads the CC0 models used by the `store` scene (Khronos glTF-Sample-Assets).
# Usage: sh fetch_models.sh [folder]
set -eu
dir="${1:-models}"
mkdir -p "$dir"
for name in Lantern WaterBottle Avocado BoomBox Corset; do
  [ -s "$dir/$name.glb" ] && continue
  curl -fL --retry 3 -o "$dir/$name.glb.part" \
    "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/$name/glTF-Binary/$name.glb"
  mv "$dir/$name.glb.part" "$dir/$name.glb"
done
