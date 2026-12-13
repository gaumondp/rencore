#!/bin/sh
# Builds REncore.app, the macOS application: double-click it and the window
# opens, with no terminal. A bare executable would open a Terminal window.
#
# Usage: packaging/macos/build-app.sh PATH/TO/rencore [OUTPUT_FOLDER]
set -eu

BINARY="${1:?usage: build-app.sh PATH/TO/rencore [OUTPUT_FOLDER]}"
OUT="${2:-dist}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
APP="$OUT/REncore.app"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/rencore"
cp "$ROOT/assets/icon.icns" "$APP/Contents/Resources/icon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>REncore</string>
  <key>CFBundleDisplayName</key><string>REncore</string>
  <key>CFBundleIdentifier</key><string>io.github.gaumondp.rencore</string>
  <key>CFBundleExecutable</key><string>rencore</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>GNU General Public License, version 3 or later</string>
</dict>
</plist>
PLIST

# A signature, even a local one, keeps macOS from calling the app damaged.
if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP"
fi

echo "$APP"
