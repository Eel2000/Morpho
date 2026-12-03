#!/bin/zsh
# Build the M0 demo app for the iOS simulator. Output: target/ios/Morpho.app
set -euo pipefail
cd "$(dirname "$0")/.."

case "$(uname -m)" in
  arm64) RUST_TARGET=aarch64-apple-ios-sim; SWIFT_TARGET=arm64-apple-ios15.0-simulator ;;
  *)     RUST_TARGET=x86_64-apple-ios;      SWIFT_TARGET=x86_64-apple-ios15.0-simulator ;;
esac

cargo build -p morpho-ios --target "$RUST_TARGET"

APP=target/ios/Morpho.app
rm -rf "$APP" && mkdir -p "$APP"
swiftc -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" -target "$SWIFT_TARGET" \
  -import-objc-header ios/Morpho.h -o "$APP/MorphoDemo" ios/main.swift \
  "target/$RUST_TARGET/debug/libmorpho_ios.a" \
  -lc++ -lz -framework UIKit -framework CoreGraphics -framework CoreText \
  -framework CoreFoundation -framework Foundation -framework ImageIO -framework MobileCoreServices
cp ios/Info.plist "$APP/Info.plist"
codesign --force --sign - "$APP"
echo "Built $APP"
