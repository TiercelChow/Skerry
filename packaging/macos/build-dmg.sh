#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${SKERRY_VERSION:-$(awk -F'"' '/^version =/{print $2; exit}' "$ROOT_DIR/backend/Cargo.toml")}"
ARCH="${1:-$(uname -m)}"
case "$ARCH" in
  arm64|aarch64) ARCH_LABEL="arm64"; TARGET="aarch64-apple-darwin" ;;
  x86_64)        ARCH_LABEL="x64";   TARGET="x86_64-apple-darwin" ;;
  *) echo "Unsupported macOS arch: $ARCH" >&2; exit 1 ;;
esac

BIN_PATH="${SKERRY_DESKTOP_BIN:-$ROOT_DIR/backend/target/release/skerry-desktop}"
if [[ ! -f "$BIN_PATH" && -f "$ROOT_DIR/backend/target/$TARGET/release/skerry-desktop" ]]; then
  BIN_PATH="$ROOT_DIR/backend/target/$TARGET/release/skerry-desktop"
fi
if [[ ! -f "$BIN_PATH" ]]; then
  echo "Desktop binary not found at $BIN_PATH" >&2
  exit 1
fi

ICNS_PATH="$ROOT_DIR/packaging/assets/AppIcon.icns"
if [[ ! -f "$ICNS_PATH" ]]; then
  "$ROOT_DIR/packaging/generate-icons.sh"
fi

DIST_DIR="$ROOT_DIR/dist"
STAGE_DIR="$DIST_DIR/macos-$ARCH_LABEL-stage"
APP_DIR="$STAGE_DIR/Skerry.app"
DMG_PATH="$DIST_DIR/Skerry-${VERSION}-macos-${ARCH_LABEL}.dmg"

rm -rf "$STAGE_DIR" "$DMG_PATH"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN_PATH" "$APP_DIR/Contents/MacOS/Skerry"
chmod +x "$APP_DIR/Contents/MacOS/Skerry"
cp "$ICNS_PATH" "$APP_DIR/Contents/Resources/AppIcon.icns"

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>Skerry</string>
  <key>CFBundleExecutable</key>
  <string>Skerry</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>com.skerry.desktop</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Skerry</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSHumanReadableCopyright</key>
  <string>Copyright © 2026 TiercelChow. MIT License.</string>
</dict>
</plist>
EOF

SIGN_IDENTITY="${APPLE_SIGN_IDENTITY:--}"
codesign --force --deep --sign "$SIGN_IDENTITY" "$APP_DIR"

# Also copy standalone Skerry.app into dist/ for quick local launch
rm -rf "$DIST_DIR/Skerry.app"
cp -R "$APP_DIR" "$DIST_DIR/Skerry.app"

# Create drag-to-Applications DMG
ln -s /Applications "$STAGE_DIR/Applications"
hdiutil create \
  -volname "Skerry ${VERSION}" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  "$DMG_PATH"

rm -rf "$STAGE_DIR"
echo "Built macOS app: $DIST_DIR/Skerry.app"
echo "Built macOS DMG: $DMG_PATH"
