#!/usr/bin/env bash
# Build the M0 demo APK (debug-signed). Output: target/android/morpho-demo.apk
# Usage: android/build-apk.sh            (emulator ABI for this Mac)
#        ABIS="arm64-v8a x86_64" android/build-apk.sh
set -euo pipefail
cd "$(dirname "$0")/.."

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}"
BT="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)"
PLATFORM_JAR="$ANDROID_HOME/platforms/android-34/android.jar"

if [[ -z "${ABIS:-}" ]]; then
  [[ "$(uname -m)" == "arm64" ]] && ABIS="arm64-v8a" || ABIS="x86_64"
fi

OUT=target/android
rm -rf "$OUT" && mkdir -p "$OUT/lib"
for abi in $ABIS; do
  cargo ndk -t "$abi" --platform 26 -o "$OUT/lib" build -p morpho-android --release
done

( cd "$OUT" && "$BT/aapt2" link -o base.apk -I "$PLATFORM_JAR" \
    --manifest ../../android/AndroidManifest.xml --min-sdk-version 26 --target-sdk-version 34 )
# Native libraries go in uncompressed and page-aligned.
( cd "$OUT" && zip -q -0 -r base.apk lib && "$BT/zipalign" -p -f 4 base.apk aligned.apk )

KEYSTORE="$HOME/.android/debug.keystore"
if [[ ! -f "$KEYSTORE" ]]; then
  mkdir -p "$HOME/.android"
  keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US"
fi
"$BT/apksigner" sign --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android \
  --out "$OUT/morpho-demo.apk" "$OUT/aligned.apk"
echo "Built $OUT/morpho-demo.apk"
