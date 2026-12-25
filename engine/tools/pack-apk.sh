#!/usr/bin/env bash
# Pack a debug APK around libengine_app.so (armeabi-v7a NativeActivity).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SO="${1:?usage: pack-apk.sh path/to/libengine_app.so [out.apk]}"
OUT="${2:-$ROOT/target/modex-engine.apk}"
SDK="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
if [[ -z "$SDK" ]]; then
  echo "ANDROID_SDK_ROOT or ANDROID_HOME required" >&2
  exit 1
fi
BT="$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -1)"
PLATFORM="$(ls -d "$SDK"/platforms/android-* 2>/dev/null | sort -V | tail -1)"
if [[ -z "$BT" || -z "$PLATFORM" ]]; then
  echo "missing build-tools or platforms under $SDK" >&2
  exit 1
fi
AAPT="$BT/aapt"
ZIPALIGN="$BT/zipalign"
APKSIGNER="$BT/apksigner"
ANDROID_JAR="$PLATFORM/android.jar"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/lib/armeabi-v7a"
cp "$SO" "$WORK/lib/armeabi-v7a/libengine_app.so"
cp "$ROOT/android/src/main/AndroidManifest.xml" "$WORK/AndroidManifest.xml"
(
  cd "$WORK"
  "$AAPT" package -f -M AndroidManifest.xml -I "$ANDROID_JAR" -F base.apk
  "$AAPT" add base.apk lib/armeabi-v7a/libengine_app.so
)
"$ZIPALIGN" -f -p 4 "$WORK/base.apk" "$WORK/aligned.apk"
KEYSTORE="$WORK/debug.keystore"
keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android \
  -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
  -dname "CN=Modex,O=Modex,C=US"
mkdir -p "$(dirname "$OUT")"
"$APKSIGNER" sign --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android \
  --out "$OUT" "$WORK/aligned.apk"
echo "APK written to $OUT"
