#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${SKERRY_VERSION:-$(awk -F'"' '/^version =/{print $2; exit}' "$ROOT_DIR/backend/Cargo.toml")}"

BIN_PATH="${SKERRY_WIN_BIN:-$ROOT_DIR/backend/target/x86_64-pc-windows-gnu/release/skerry-desktop.exe}"
if [[ ! -f "$BIN_PATH" && -f "$ROOT_DIR/backend/target/x86_64-pc-windows-msvc/release/skerry-desktop.exe" ]]; then
  BIN_PATH="$ROOT_DIR/backend/target/x86_64-pc-windows-msvc/release/skerry-desktop.exe"
fi
if [[ ! -f "$BIN_PATH" && -f "$ROOT_DIR/backend/target/release/skerry-desktop.exe" ]]; then
  BIN_PATH="$ROOT_DIR/backend/target/release/skerry-desktop.exe"
fi
if [[ ! -f "$BIN_PATH" ]]; then
  echo "Windows desktop binary not found at $BIN_PATH" >&2
  exit 1
fi

DIST_DIR="$ROOT_DIR/dist"
STAGE_DIR="$DIST_DIR/windows-x64-stage"
ZIP_PATH="$DIST_DIR/Skerry-${VERSION}-windows-x64.zip"
SETUP_PATH="$DIST_DIR/Skerry-${VERSION}-windows-x64-setup.exe"

rm -rf "$STAGE_DIR" "$ZIP_PATH" "$SETUP_PATH"
mkdir -p "$STAGE_DIR"

cp "$BIN_PATH" "$STAGE_DIR/Skerry.exe"
cat > "$STAGE_DIR/使用说明.txt" <<EOF
Skerry ${VERSION} — Your private sanctuary of clarity.

使用方法：
1. 双击 Skerry.exe 启动，启动后不会弹出终端或空白窗口，会在任务栏右下角出现 Skerry 托盘图标。
2. 点击右下角 Skerry 图标即可一键：
   - 打开 Skerry（默认浏览器访问 http://127.0.0.1:9876）
   - 复制本地 / 局域网访问地址（供手机端 App 连接）
   - 开启/关闭开机自启动、重启服务、打开数据目录（%USERPROFILE%\.skerry）或退出服务
3. 若服务已在运行，再次双击 Skerry.exe 将直接打开浏览器页面。
EOF

(cd "$STAGE_DIR" && zip -q -r "$ZIP_PATH" .)
rm -rf "$STAGE_DIR"
echo "Built Windows portable archive: $ZIP_PATH"

if command -v makensis >/dev/null 2>&1; then
  makensis \
    -DVERSION="$VERSION" \
    -DBINARY_PATH="$BIN_PATH" \
    -DICON_PATH="$ROOT_DIR/packaging/assets/skerry.ico" \
    -DOUT_FILE="$SETUP_PATH" \
    "$ROOT_DIR/packaging/windows/skerry.nsi"
  echo "Built Windows NSIS installer: $SETUP_PATH"
else
  echo "Note: makensis not installed — skipped NSIS .exe installer (install with 'brew install nsis' or build via GitHub Actions Release)."
fi
