#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${SKERRY_VERSION:-$(awk -F'"' '/^version =/{print $2; exit}' "$ROOT_DIR/backend/Cargo.toml")}"
ARCH="${1:-amd64}"

BIN_PATH="${SKERRY_LINUX_BIN:-$ROOT_DIR/backend/target/release/skerry-desktop}"
CLI_BIN_PATH="${SKERRY_CLI_BIN:-$ROOT_DIR/backend/target/release/skerry}"
if [[ ! -f "$BIN_PATH" ]]; then
  echo "Linux desktop binary not found at $BIN_PATH" >&2
  exit 1
fi

DIST_DIR="$ROOT_DIR/dist"
PKG_ROOT="$DIST_DIR/linux-deb-stage"
DEB_PATH="$DIST_DIR/skerry_${VERSION}_${ARCH}.deb"
TAR_PATH="$DIST_DIR/Skerry-${VERSION}-linux-${ARCH}.tar.gz"

rm -rf "$PKG_ROOT" "$DEB_PATH" "$TAR_PATH"
mkdir -p \
  "$PKG_ROOT/DEBIAN" \
  "$PKG_ROOT/usr/bin" \
  "$PKG_ROOT/usr/share/applications" \
  "$PKG_ROOT/usr/share/icons/hicolor/512x512/apps"

cp "$BIN_PATH" "$PKG_ROOT/usr/bin/skerry-desktop"
chmod 755 "$PKG_ROOT/usr/bin/skerry-desktop"
if [[ -f "$CLI_BIN_PATH" ]]; then
  cp "$CLI_BIN_PATH" "$PKG_ROOT/usr/bin/skerry"
  chmod 755 "$PKG_ROOT/usr/bin/skerry"
fi
cp "$ROOT_DIR/frontend/public/skerry-icon-512.png" "$PKG_ROOT/usr/share/icons/hicolor/512x512/apps/skerry.png"

cat > "$PKG_ROOT/usr/share/applications/skerry.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Skerry
Comment=Your private sanctuary of clarity.
Exec=/usr/bin/skerry-desktop
Icon=skerry
Terminal=false
Categories=Utility;Office;Education;
StartupNotify=false
EOF

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: skerry
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: TiercelChow <tiercelchow@gmail.com>
Homepage: https://tiercelchow.github.io/Skerry/
Depends: libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1
Description: Skerry — Your private sanctuary of clarity.
 Local-first knowledge engine, reader, timeline, tasks and LLM Wiki with system tray control.
EOF

cat > "$PKG_ROOT/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
EOF
chmod 755 "$PKG_ROOT/DEBIAN/postinst"

cat > "$PKG_ROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
EOF
chmod 755 "$PKG_ROOT/DEBIAN/postrm"

if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DEB_PATH"
  echo "Built Linux deb: $DEB_PATH"
fi

if [[ -f "$PKG_ROOT/usr/bin/skerry" ]]; then
  tar -C "$PKG_ROOT/usr/bin" -czf "$TAR_PATH" skerry-desktop skerry
else
  tar -C "$PKG_ROOT/usr/bin" -czf "$TAR_PATH" skerry-desktop
fi
rm -rf "$PKG_ROOT"
echo "Built Linux tarball: $TAR_PATH"
