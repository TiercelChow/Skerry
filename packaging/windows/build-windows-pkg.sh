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
1. 双击 Skerry.exe 启动：首次启动会自动在默认浏览器打开 http://127.0.0.1:9876，并在任务栏右下角驻留 Skerry 托盘图标（不弹出黑色终端窗口）。
2. 默认仅监听本机 127.0.0.1:9876，保护公共 Wi-Fi 下的隐私安全。如需同一受信任局域网内的手机/平板访问，点击托盘图标勾选「允许局域网访问（手机/平板）」即可一键切换并复制局域网地址。
3. 托盘菜单还支持：一键打开 Skerry、重启服务、开启/关闭开机自启动（静默启动不弹窗）、打开数据目录（%USERPROFILE%\.skerry）、查看日志与使用手册。
4. 若服务已在运行，再次双击 Skerry.exe 将直接打开浏览器页面。
5. 首次运行若遇到 Windows SmartScreen 未知发布者提示，点击「更多信息」→「仍要运行」即可。
EOF

if command -v zip >/dev/null 2>&1; then
  (cd "$STAGE_DIR" && zip -q -r "$ZIP_PATH" .)
else
  PYTHON_BIN="$(command -v python3 || command -v python)"
  "$PYTHON_BIN" - "$STAGE_DIR" "$ZIP_PATH" <<'PYEOF'
import os, sys, zipfile
stage_dir, zip_path = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for root, _, files in os.walk(stage_dir):
        for name in sorted(files):
            full = os.path.join(root, name)
            zf.write(full, os.path.relpath(full, stage_dir))
PYEOF
fi
rm -rf "$STAGE_DIR"
echo "Built Windows portable archive: $ZIP_PATH"

if command -v makensis >/dev/null 2>&1; then
  win_path() {
    if command -v cygpath >/dev/null 2>&1; then
      cygpath -w "$1"
    else
      printf '%s' "$1"
    fi
  }
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
      MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL="*" makensis \
        /INPUTCHARSET UTF8 \
        "/DVERSION=$VERSION" \
        "/DBINARY_PATH=$(win_path "$BIN_PATH")" \
        "/DICON_PATH=$(win_path "$ROOT_DIR/packaging/assets/skerry.ico")" \
        "/DOUT_FILE=$(win_path "$SETUP_PATH")" \
        "$(win_path "$ROOT_DIR/packaging/windows/skerry.nsi")"
      ;;
    *)
      makensis \
        -INPUTCHARSET UTF8 \
        -DVERSION="$VERSION" \
        -DBINARY_PATH="$BIN_PATH" \
        -DICON_PATH="$ROOT_DIR/packaging/assets/skerry.ico" \
        -DOUT_FILE="$SETUP_PATH" \
        "$ROOT_DIR/packaging/windows/skerry.nsi"
      ;;
  esac
  echo "Built Windows NSIS installer: $SETUP_PATH"
else
  echo "Note: makensis not installed — skipped NSIS .exe installer (install with 'brew install nsis' or build via GitHub Actions Release)."
fi
