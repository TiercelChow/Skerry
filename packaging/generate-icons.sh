#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
SRC_PNG="$ROOT_DIR/frontend/public/skerry-icon-512.png"
ASSETS_DIR="$ROOT_DIR/packaging/assets"
mkdir -p "$ASSETS_DIR"

if [[ ! -f "$SRC_PNG" ]]; then
  echo "Source icon not found: $SRC_PNG" >&2
  exit 1
fi

# Resolve a working Python 3 interpreter across macOS, Linux, and Windows Git Bash.
PYTHON_BIN=""
for candidate in python3 python; do
  if command -v "$candidate" >/dev/null 2>&1 && "$candidate" -c 'import sys; assert sys.version_info[0] >= 3' >/dev/null 2>&1; then
    PYTHON_BIN="$candidate"
    break
  fi
done
if [[ -z "$PYTHON_BIN" ]]; then
  echo "Python 3 is required to generate desktop icons." >&2
  exit 1
fi

# Generate squircle-masked 1024x1024 master icon & multi-resolution Windows .ico via Python
# (uses Pillow if available; otherwise falls back to pure-Python PNG-in-ICO packer).
"$PYTHON_BIN" - "$SRC_PNG" "$ASSETS_DIR" <<'PYEOF'
import io
import os
import struct
import sys

src_png, assets_dir = sys.argv[1], sys.argv[2]
ico_path = os.path.join(assets_dir, "skerry.ico")
mac_master_path = os.path.join(assets_dir, "skerry-mac-1024.png")

try:
    from PIL import Image, ImageDraw, ImageFilter

    base = Image.open(src_png).convert("RGBA")

    # 1. Windows multi-resolution rounded-square .ico (16..256px)
    def rounded_icon(size: int, inset_ratio: float = 0.04, radius_ratio: float = 0.22):
        canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        inner = max(1, int(round(size * (1.0 - 2.0 * inset_ratio))))
        offset = (size - inner) // 2
        resized = base.resize((inner, inner), Image.Resampling.LANCZOS)
        # Render mask at 4x for silky anti-aliasing
        s4 = inner * 4
        mask4 = Image.new("L", (s4, s4), 0)
        r4 = int(round(s4 * radius_ratio))
        ImageDraw.Draw(mask4).rounded_rectangle([0, 0, s4 - 1, s4 - 1], radius=r4, fill=255)
        mask = mask4.resize((inner, inner), Image.Resampling.LANCZOS)
        canvas.paste(resized, (offset, offset), mask)
        return canvas

    ico_sizes = [16, 24, 32, 48, 64, 128, 256]
    png_blobs = []
    for sz in ico_sizes:
        buf = io.BytesIO()
        rounded_icon(sz, inset_ratio=0.03 if sz >= 32 else 0.0, radius_ratio=0.22).save(buf, format="PNG")
        png_blobs.append((sz, buf.getvalue()))

    # Pack PNG-in-ICO (supported natively on Windows Vista through Windows 11)
    header = struct.pack("<HHH", 0, 1, len(png_blobs))
    entries = bytearray()
    data = bytearray()
    offset = 6 + 16 * len(png_blobs)
    for sz, blob in png_blobs:
        w_byte = 0 if sz >= 256 else sz
        h_byte = 0 if sz >= 256 else sz
        entries.extend(struct.pack("<BBBBHHII", w_byte, h_byte, 0, 0, 1, 32, len(blob), offset))
        data.extend(blob)
        offset += len(blob)
    with open(ico_path, "wb") as f:
        f.write(header + bytes(entries) + bytes(data))

    # 2. macOS 1024x1024 master icon (standard Apple ~10% safe margin, squircle mask + subtle shadow)
    size = 1024
    inner = 824
    pad = (size - inner) // 2
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    # Soft drop shadow matching macOS icon grid
    shadow_mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(shadow_mask).rounded_rectangle(
        [pad, pad + 14, pad + inner - 1, pad + inner + 13], radius=185, fill=90
    )
    shadow_mask = shadow_mask.filter(ImageFilter.GaussianBlur(radius=22))
    shadow_layer = Image.new("RGBA", (size, size), (0, 0, 0, 255))
    shadow_layer.putalpha(shadow_mask)
    canvas.alpha_composite(shadow_layer)

    tile = rounded_icon(inner, inset_ratio=0.0, radius_ratio=0.225)
    canvas.alpha_composite(tile, (pad, pad))
    canvas.save(mac_master_path, format="PNG")

    # 3. macOS menu bar circular stamp template strictly 1:1 from skerry-icon-512.png
    try:
        import numpy as np
        arr = np.array(base.convert("RGB"), dtype=np.int16)
        H, W, _ = arr.shape
        R, G, B = arr[..., 0], arr[..., 1], arr[..., 2]
        yy, xx = np.mgrid[0:H, 0:W]

        foam = (R > 210) & (G > 210) & (B > 185)
        rock_crown = (R > 155) & (G > 125) & (B > 115) & (R > B + 10) & (~foam) & (yy > 150) & (yy < 310)
        rock_dark = (R < 115) & (G < 105) & (B < 120) & (yy > 160) & (yy < 340)
        rock_left = (R >= 80) & (R <= 160) & (G >= 80) & (G <= 155) & (B >= 95) & (B <= 175) & (np.abs(R - G) < 30) & (yy > 170) & (yy < 330)
        rock_all = rock_crown | rock_dark | rock_left
        aqua_wave = (R < 45) & (G > 168) & (B > 168) & (yy > 325)

        cutout_img = Image.fromarray(((rock_all | aqua_wave).astype(np.uint8) * 255), mode="L").filter(ImageFilter.MedianFilter(5))
        cutout = np.array(cutout_img, dtype=np.float32) / 255.0

        dist = np.sqrt((xx - 255.5) ** 2 + (yy - 255.5) ** 2)
        circ_alpha = np.clip(255.0 - dist, 0.0, 1.0)
        stamp_alpha_512 = circ_alpha * (1.0 - cutout)

        m512 = Image.fromarray(np.clip(stamp_alpha_512 * 255.0, 0, 255).astype(np.uint8), mode="L")
        alpha_44 = m512.resize((44, 44), Image.Resampling.LANCZOS)
        tray_tpl = Image.new("RGBA", (44, 44), (0, 0, 0, 0))
        tray_tpl.putalpha(alpha_44)
        tray_tpl.save(os.path.join(os.path.dirname(assets_dir), "tray-template.png"), format="PNG")
    except ImportError:
        pass

    print(f"Generated rounded icons via Pillow: {ico_path}, {mac_master_path}")
except ImportError:
    # Pure-Python fallback: embed the 512px PNG directly into ICO and copy master PNG.
    with open(src_png, "rb") as f:
        blob = f.read()
    header = struct.pack("<HHH", 0, 1, 1)
    entry = struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(blob), 22)
    with open(ico_path, "wb") as f:
        f.write(header + entry + blob)
    with open(mac_master_path, "wb") as f:
        f.write(blob)
    print(f"Generated fallback icons without Pillow: {ico_path}")
PYEOF

# Build macOS .icns when running on Darwin (iconutil + sips)
if [[ "$(uname -s)" == "Darwin" ]] && command -v iconutil >/dev/null 2>&1 && command -v sips >/dev/null 2>&1; then
  ICONSET_DIR="$ASSETS_DIR/AppIcon.iconset"
  rm -rf "$ICONSET_DIR"
  mkdir -p "$ICONSET_DIR"
  MASTER="$ASSETS_DIR/skerry-mac-1024.png"
  for pair in \
    "16 icon_16x16.png" \
    "32 icon_16x16@2x.png" \
    "32 icon_32x32.png" \
    "64 icon_32x32@2x.png" \
    "128 icon_128x128.png" \
    "256 icon_128x128@2x.png" \
    "256 icon_256x256.png" \
    "512 icon_256x256@2x.png" \
    "512 icon_512x512.png" \
    "1024 icon_512x512@2x.png"
  do
    size="${pair%% *}"
    name="${pair#* }"
    sips -z "$size" "$size" "$MASTER" --out "$ICONSET_DIR/$name" >/dev/null
  done
  iconutil -c icns "$ICONSET_DIR" -o "$ASSETS_DIR/AppIcon.icns"
  rm -rf "$ICONSET_DIR"
  echo "Generated macOS AppIcon.icns: $ASSETS_DIR/AppIcon.icns"
fi
