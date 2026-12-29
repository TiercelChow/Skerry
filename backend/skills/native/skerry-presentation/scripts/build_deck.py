#!/usr/bin/env python3
"""Zero-dependency, native-editable OOXML (.pptx) presentation compiler for Skerry.

Compiles a declarative `deck-spec.json` into a clean, 16:9 widescreen PowerPoint
(.pptx) file with:
  - 4 curated, non-cliche editorial/executive color themes
  - Explicit CJK (<a:ea>) + Latin (<a:latin>) typography so Chinese/English
    renders crisply across PowerPoint, Keynote, Google Slides, and OfficeKit
  - 14 content-driven slide archetypes (cover, section, statement, metric,
    split, grid, process, state_change, chart, table, timeline, figure, quote,
    summary)
  - CJK-aware text-wrapping estimation & safe auto-fit so body copy never
    silently overflows boxes
  - Real editable PowerPoint shapes, native tables, speaker notes, and embedded
    aspect-ratio-preserved figures (PNG/JPEG)

Uses ONLY Python 3 standard library (+ optional Pillow for reading image aspect
ratios; falls back to header parsing if Pillow is absent).
"""

from __future__ import annotations

import argparse
import json
import math
import struct
import sys
import zipfile
from pathlib import Path
from typing import Any
from xml.sax.saxutils import escape

# Standard 16:9 Widescreen in EMUs (13.333 in x 7.5 in)
EMU_PER_IN = 914_400
SLIDE_W = int(round(13.333333 * EMU_PER_IN))  # 12,192,000
SLIDE_H = int(round(7.5 * EMU_PER_IN))        # 6,858,000

MARGIN_X = 0.65
CONTENT_W = 13.333 - 2 * MARGIN_X  # ~12.033 in

THEMES: dict[str, dict[str, str]] = {
    "editorial_light": {
        "bg": "FAF8F5",
        "surface": "FFFFFF",
        "surface_alt": "F2EFE9",
        "border": "E4DFD6",
        "ink": "18181B",
        "muted": "52525B",
        "faint": "71717A",
        "accent": "B45309",
        "accent_soft": "FEF3C7",
        "accent2": "1D4ED8",
        "accent2_soft": "DBEAFE",
        "danger": "B91C1C",
        "danger_soft": "FEE2E2",
        "success": "15803D",
        "success_soft": "DCFCE7",
        "hero_bg": "1C1917",
        "hero_ink": "FAF8F5",
        "hero_muted": "D6D3D1",
        "ea_font": "PingFang SC",
        "latin_font": "Helvetica Neue",
    },
    "executive_slate": {
        "bg": "F8FAFC",
        "surface": "FFFFFF",
        "surface_alt": "EFF4F9",
        "border": "CBD5E1",
        "ink": "0F172A",
        "muted": "475569",
        "faint": "64748B",
        "accent": "0F766E",
        "accent_soft": "CCFBF1",
        "accent2": "2563EB",
        "accent2_soft": "DBEAFE",
        "danger": "BE123C",
        "danger_soft": "FFE4E6",
        "success": "047857",
        "success_soft": "D1FAE5",
        "hero_bg": "0F172A",
        "hero_ink": "F8FAFC",
        "hero_muted": "CBD5E1",
        "ea_font": "PingFang SC",
        "latin_font": "Helvetica Neue",
    },
    "studio_dark": {
        "bg": "111318",
        "surface": "1B1F27",
        "surface_alt": "242A35",
        "border": "333C4B",
        "ink": "F4F4F5",
        "muted": "CBD5E1",
        "faint": "94A3B8",
        "accent": "F59E0B",
        "accent_soft": "3B2F15",
        "accent2": "38BDF8",
        "accent2_soft": "142C3D",
        "danger": "FB7185",
        "danger_soft": "3B1822",
        "success": "34D399",
        "success_soft": "123328",
        "hero_bg": "090B0E",
        "hero_ink": "FFFFFF",
        "hero_muted": "A1A1AA",
        "ea_font": "PingFang SC",
        "latin_font": "Helvetica Neue",
    },
    "warm_paper": {
        "bg": "FBF7F0",
        "surface": "FFFFFF",
        "surface_alt": "F3ECE1",
        "border": "E2D7C5",
        "ink": "27201C",
        "muted": "5C4F46",
        "faint": "857569",
        "accent": "166534",
        "accent_soft": "DCFCE7",
        "accent2": "9F1239",
        "accent2_soft": "FFE4E6",
        "danger": "991B1B",
        "danger_soft": "FEE2E2",
        "success": "166534",
        "success_soft": "DCFCE7",
        "hero_bg": "27201C",
        "hero_ink": "FBF7F0",
        "hero_muted": "D6C7B8",
        "ea_font": "PingFang SC",
        "latin_font": "Georgia",
    },
}

VALID_LAYOUTS = {
    "cover",
    "section",
    "statement",
    "metric",
    "split",
    "grid",
    "process",
    "state_change",
    "chart",
    "table",
    "timeline",
    "figure",
    "quote",
    "summary",
}


def in_emu(inches: float) -> int:
    return int(round(inches * EMU_PER_IN))


def is_cjk(ch: str) -> bool:
    code = ord(ch)
    return (
        0x4E00 <= code <= 0x9FFF
        or 0x3400 <= code <= 0x4DBF
        or 0x3000 <= code <= 0x303F
        or 0xFF00 <= code <= 0xFFEF
    )


def visual_width_em(text: str) -> float:
    w = 0.0
    for ch in text:
        if is_cjk(ch):
            w += 1.04
        elif ch.isupper():
            w += 0.68
        elif ch in " ilI1.,;:|!'":
            w += 0.34
        else:
            w += 0.56
    return w


def estimate_wrapped_lines(text: str, box_w_in: float, font_pt: float) -> int:
    usable_w_pt = max(24.0, (box_w_in - 0.16) * 72.0)
    chars_per_line_em = max(1.0, usable_w_pt / font_pt)
    total = 0
    for para in text.splitlines() or [""]:
        if not para.strip():
            total += 1
            continue
        w = visual_width_em(para)
        total += max(1, math.ceil(w / chars_per_line_em))
    return total


def fit_font_pt(
    text: str,
    box_w_in: float,
    box_h_in: float,
    desired_pt: float,
    min_pt: float = 11.0,
    line_spacing: float = 1.28,
) -> tuple[float, bool]:
    """Shrink font gently inside [min_pt, desired_pt] if text would overflow box_h_in."""
    usable_h_pt = max(12.0, box_h_in * 72.0)
    pt = desired_pt
    while pt > min_pt:
        lines = estimate_wrapped_lines(text, box_w_in, pt)
        needed = pt * 1.15 if lines == 1 else lines * pt * line_spacing
        if needed <= usable_h_pt:
            return round(pt, 1), False
        pt -= 1.0
    lines = estimate_wrapped_lines(text, box_w_in, min_pt)
    needed = min_pt * 1.15 if lines == 1 else lines * min_pt * line_spacing
    overflow = needed > usable_h_pt * 1.12
    return min_pt, overflow


def read_image_size(path: Path) -> tuple[int, int, str]:
    """Return (width_px, height_px, ext) for PNG or JPEG without requiring PIL."""
    raw = path.read_bytes()
    if raw[:8] == b"\x89PNG\r\n\x1a\n" and len(raw) >= 24:
        w, h = struct.unpack(">II", raw[16:24])
        return w, h, "png"
    if raw[:2] == b"\xff\xd8":
        i = 2
        while i + 9 < len(raw):
            if raw[i] != 0xFF:
                break
            marker = raw[i + 1]
            if marker in (0xC0, 0xC1, 0xC2):
                h, w = struct.unpack(">HH", raw[i + 5 : i + 9])
                return w, h, "jpeg"
            if i + 4 > len(raw):
                break
            seg_len = struct.unpack(">H", raw[i + 2 : i + 4])[0]
            i += 2 + seg_len
    try:
        from PIL import Image  # type: ignore

        with Image.open(path) as img:
            fmt = (img.format or "PNG").lower()
            ext = "jpeg" if fmt in {"jpg", "jpeg"} else "png"
            return img.width, img.height, ext
    except Exception as exc:
        raise ValueError(f"Unsupported or unreadable image: {path} ({exc})") from exc


class SlideBuilder:
    def __init__(self, slide_index: int, theme: dict[str, str], bg_color: str | None = None):
        self.slide_index = slide_index
        self.theme = theme
        self.bg_color = bg_color or theme["bg"]
        self.shapes: list[str] = []
        self.next_id = 2
        self.media_rels: list[tuple[str, str, bytes, str]] = []  # (rId, target, bytes, ext)
        self.warnings: list[str] = []
        self.notes_text = ""

    def _alloc_id(self) -> int:
        sid = self.next_id
        self.next_id += 1
        return sid

    def add_rect(
        self,
        x: float,
        y: float,
        w: float,
        h: float,
        *,
        fill: str | None = None,
        border: str | None = None,
        border_pt: float = 0.75,
        radius: float | None = None,
        name: str = "Rect",
    ) -> None:
        sid = self._alloc_id()
        prst = "roundRect" if radius is not None else "rect"
        av_lst = (
            f'<a:avLst><a:gd name="adj" fmla="val {int(radius * 100000)}"/></a:avLst>'
            if radius is not None
            else "<a:avLst/>"
        )
        fill_xml = f'<a:solidFill><a:srgbClr val="{fill}"/></a:solidFill>' if fill else "<a:noFill/>"
        if border:
            ln_xml = (
                f'<a:ln w="{int(border_pt * 12700)}">'
                f'<a:solidFill><a:srgbClr val="{border}"/></a:solidFill>'
                f"</a:ln>"
            )
        else:
            ln_xml = "<a:ln><a:noFill/></a:ln>"
        self.shapes.append(
            f"""<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvSpPr/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="{in_emu(x)}" y="{in_emu(y)}"/><a:ext cx="{in_emu(w)}" cy="{in_emu(h)}"/></a:xfrm>
    <a:prstGeom prst="{prst}">{av_lst}</a:prstGeom>
    {fill_xml}
    {ln_xml}
  </p:spPr>
</p:sp>"""
        )

    def add_arrow(self, x: float, y: float, w: float, h: float, color: str, name: str = "Arrow") -> None:
        sid = self._alloc_id()
        self.shapes.append(
            f"""<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvSpPr/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="{in_emu(x)}" y="{in_emu(y)}"/><a:ext cx="{in_emu(w)}" cy="{in_emu(h)}"/></a:xfrm>
    <a:prstGeom prst="rightArrow"><a:avLst/></a:prstGeom>
    <a:solidFill><a:srgbClr val="{color}"/></a:solidFill>
    <a:ln><a:noFill/></a:ln>
  </p:spPr>
</p:sp>"""
        )

    def add_text(
        self,
        x: float,
        y: float,
        w: float,
        h: float,
        text: str,
        *,
        size: float = 15.0,
        min_size: float = 11.0,
        color: str | None = None,
        bold: bool = False,
        align: str = "l",
        valign: str = "t",
        line_spacing: float = 1.26,
        space_after_pt: float = 4.0,
        fill: str | None = None,
        border: str | None = None,
        radius: float | None = None,
        pad_x: float = 0.08,
        pad_y: float = 0.05,
        auto_fit: bool = True,
        name: str = "Text",
    ) -> None:
        clean = str(text or "").strip()
        if not clean and not fill:
            return
        actual_size = size
        if auto_fit and clean:
            actual_size, overflow = fit_font_pt(
                clean, max(0.3, w - 2 * pad_x), max(0.2, h - 2 * pad_y), size, min_size, line_spacing
            )
            if overflow:
                self.warnings.append(
                    f"Slide {self.slide_index} [{name}]: text may overflow ({len(clean)} chars in {w:.2f}x{h:.2f}in at {actual_size}pt)"
                )

        sid = self._alloc_id()
        fg = color or self.theme["ink"]
        ea_font = self.theme["ea_font"]
        latin_font = self.theme["latin_font"]
        prst = "roundRect" if radius is not None else "rect"
        av_lst = (
            f'<a:avLst><a:gd name="adj" fmla="val {int(radius * 100000)}"/></a:avLst>'
            if radius is not None
            else "<a:avLst/>"
        )
        fill_xml = f'<a:solidFill><a:srgbClr val="{fill}"/></a:solidFill>' if fill else "<a:noFill/>"
        ln_xml = (
            f'<a:ln w="9525"><a:solidFill><a:srgbClr val="{border}"/></a:solidFill></a:ln>'
            if border
            else "<a:ln><a:noFill/></a:ln>"
        )

        paras: list[str] = []
        lines = clean.splitlines() if clean else [""]
        for idx, line in enumerate(lines):
            spc_aft = f'<a:spcAft><a:spcPts val="{int(space_after_pt * 100)}"/></a:spcAft>' if idx < len(lines) - 1 else ""
            b_attr = ' b="1"' if bold else ""
            sz_val = int(round(actual_size * 100))
            ln_spc = int(round(line_spacing * 100000))
            paras.append(
                f"""<a:p>
      <a:pPr algn="{align}"><a:lnSpc><a:spcPct val="{ln_spc}"/></a:lnSpc>{spc_aft}</a:pPr>
      <a:r>
        <a:rPr lang="zh-CN" altLang="en-US" sz="{sz_val}"{b_attr} dirty="0">
          <a:solidFill><a:srgbClr val="{fg}"/></a:solidFill>
          <a:latin typeface="{escape(latin_font)}"/>
          <a:ea typeface="{escape(ea_font)}"/>
          <a:cs typeface="{escape(latin_font)}"/>
        </a:rPr>
        <a:t>{escape(line)}</a:t>
      </a:r>
    </a:p>"""
            )

        body_pr = (
            f'<a:bodyPr wrap="square" lIns="{in_emu(pad_x)}" rIns="{in_emu(pad_x)}" '
            f'tIns="{in_emu(pad_y)}" bIns="{in_emu(pad_y)}" anchor="{valign}"><a:normAutofit/></a:bodyPr>'
        )
        self.shapes.append(
            f"""<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvSpPr txBox="1"/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="{in_emu(x)}" y="{in_emu(y)}"/><a:ext cx="{in_emu(w)}" cy="{in_emu(h)}"/></a:xfrm>
    <a:prstGeom prst="{prst}">{av_lst}</a:prstGeom>
    {fill_xml}
    {ln_xml}
  </p:spPr>
  <p:txBody>
    {body_pr}
    <a:lstStyle/>
    {''.join(paras)}
  </p:txBody>
</p:sp>"""
        )

    def add_bullets(
        self,
        x: float,
        y: float,
        w: float,
        h: float,
        items: list[str],
        *,
        size: float = 14.5,
        min_size: float = 11.0,
        color: str | None = None,
        bullet_color: str | None = None,
        name: str = "Bullets",
    ) -> None:
        clean_items = [str(item).strip() for item in items if str(item).strip()]
        if not clean_items:
            return
        combined = "\n".join(f"• {item}" for item in clean_items)
        actual_size, overflow = fit_font_pt(combined, w - 0.25, h - 0.1, size, min_size, 1.32)
        if overflow:
            self.warnings.append(
                f"Slide {self.slide_index} [{name}]: bullet list may overflow ({len(combined)} chars in {w:.2f}x{h:.2f}in)"
            )
        sid = self._alloc_id()
        fg = color or self.theme["ink"]
        bc = bullet_color or self.theme["accent"]
        ea_font = self.theme["ea_font"]
        latin_font = self.theme["latin_font"]
        sz_val = int(round(actual_size * 100))

        paras = []
        for idx, item in enumerate(clean_items):
            spc_aft = '<a:spcAft><a:spcPts val="700"/></a:spcAft>' if idx < len(clean_items) - 1 else ""
            # Support bold lead-in "标题：说明" automatically for scannability
            lead, rest = ("", item)
            for sep in ("：", ": "):
                if sep in item:
                    parts = item.split(sep, 1)
                    if 1 <= len(parts[0]) <= 18:
                        lead, rest = parts[0] + sep, parts[1]
                        break
            runs = [
                f"""<a:r>
        <a:rPr lang="zh-CN" sz="{sz_val}" b="1" dirty="0">
          <a:solidFill><a:srgbClr val="{bc}"/></a:solidFill>
          <a:latin typeface="{escape(latin_font)}"/><a:ea typeface="{escape(ea_font)}"/>
        </a:rPr>
        <a:t>▪  </a:t>
      </a:r>"""
            ]
            if lead:
                runs.append(
                    f"""<a:r>
        <a:rPr lang="zh-CN" sz="{sz_val}" b="1" dirty="0">
          <a:solidFill><a:srgbClr val="{fg}"/></a:solidFill>
          <a:latin typeface="{escape(latin_font)}"/><a:ea typeface="{escape(ea_font)}"/>
        </a:rPr>
        <a:t>{escape(lead)}</a:t>
      </a:r>"""
                )
            runs.append(
                f"""<a:r>
        <a:rPr lang="zh-CN" sz="{sz_val}" dirty="0">
          <a:solidFill><a:srgbClr val="{fg}"/></a:solidFill>
          <a:latin typeface="{escape(latin_font)}"/><a:ea typeface="{escape(ea_font)}"/>
        </a:rPr>
        <a:t>{escape(rest)}</a:t>
      </a:r>"""
            )
            paras.append(
                f"""<a:p>
      <a:pPr marL="228600" indent="-228600"><a:lnSpc><a:spcPct val="128000"/></a:lnSpc>{spc_aft}</a:pPr>
      {''.join(runs)}
    </a:p>"""
            )

        self.shapes.append(
            f"""<p:sp>
  <p:nvSpPr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvSpPr txBox="1"/>
    <p:nvPr/>
  </p:nvSpPr>
  <p:spPr>
    <a:xfrm><a:off x="{in_emu(x)}" y="{in_emu(y)}"/><a:ext cx="{in_emu(w)}" cy="{in_emu(h)}"/></a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
    <a:noFill/><a:ln><a:noFill/></a:ln>
  </p:spPr>
  <p:txBody>
    <a:bodyPr wrap="square" lIns="45720" rIns="45720" tIns="36576" bIns="36576" anchor="t"><a:normAutofit/></a:bodyPr>
    <a:lstStyle/>
    {''.join(paras)}
  </p:txBody>
</p:sp>"""
        )

    def add_table(
        self,
        x: float,
        y: float,
        w: float,
        h: float,
        headers: list[str],
        rows: list[list[str]],
        highlight_col: int | None = None,
        name: str = "Table",
    ) -> None:
        sid = self._alloc_id()
        ncols = max(1, len(headers))
        nrows = 1 + len(rows)
        col_w = in_emu(w / ncols)
        row_h = in_emu(h / max(1, nrows))
        ea_font = self.theme["ea_font"]
        latin_font = self.theme["latin_font"]
        border_c = self.theme["border"]

        grid_cols = "".join(f'<a:gridCol w="{col_w}"/>' for _ in range(ncols))

        def make_cell(text: str, fill: str, fg: str, bold: bool, sz: int, align: str = "l") -> str:
            b_attr = ' b="1"' if bold else ""
            return f"""<a:tc>
          <a:txBody>
            <a:bodyPr wrap="square" lIns="91440" rIns="91440" tIns="54864" bIns="54864" anchor="ctr"/>
            <a:lstStyle/>
            <a:p>
              <a:pPr algn="{align}"><a:lnSpc><a:spcPct val="118000"/></a:lnSpc></a:pPr>
              <a:r>
                <a:rPr lang="zh-CN" sz="{sz}"{b_attr} dirty="0">
                  <a:solidFill><a:srgbClr val="{fg}"/></a:solidFill>
                  <a:latin typeface="{escape(latin_font)}"/><a:ea typeface="{escape(ea_font)}"/>
                </a:rPr>
                <a:t>{escape(text)}</a:t>
              </a:r>
            </a:p>
          </a:txBody>
          <a:tcPr anchor="ctr">
            <a:lnL w="6350"><a:noFill/></a:lnL>
            <a:lnR w="6350"><a:noFill/></a:lnR>
            <a:lnT w="6350"><a:solidFill><a:srgbClr val="{border_c}"/></a:solidFill></a:lnT>
            <a:lnB w="9525"><a:solidFill><a:srgbClr val="{border_c}"/></a:solidFill></a:lnB>
            <a:solidFill><a:srgbClr val="{fill}"/></a:solidFill>
          </a:tcPr>
        </a:tc>"""

        tr_xml = []
        hdr_cells = "".join(
            make_cell(
                str(col),
                self.theme["accent"] if highlight_col == ci else self.theme["hero_bg"],
                self.theme["hero_ink"],
                True,
                1300,
            )
            for ci, col in enumerate(headers)
        )
        tr_xml.append(f'<a:tr h="{row_h}">{hdr_cells}</a:tr>')

        body_sz = 1250 if len(rows) <= 5 else 1100
        for ri, row in enumerate(rows):
            base_fill = self.theme["surface"] if ri % 2 == 0 else self.theme["surface_alt"]
            cells = []
            for ci in range(ncols):
                val = str(row[ci]) if ci < len(row) else ""
                is_hi = highlight_col == ci
                fill = self.theme["accent_soft"] if is_hi else base_fill
                fg = self.theme["ink"]
                cells.append(make_cell(val, fill, fg, ci == 0 or is_hi, body_sz))
            tr_xml.append(f'<a:tr h="{row_h}">{"".join(cells)}</a:tr>')

        self.shapes.append(
            f"""<p:graphicFrame>
  <p:nvGraphicFramePr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr>
    <p:nvPr/>
  </p:nvGraphicFramePr>
  <p:xfrm><a:off x="{in_emu(x)}" y="{in_emu(y)}"/><a:ext cx="{in_emu(w)}" cy="{in_emu(h)}"/></p:xfrm>
  <a:graphic>
    <a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table">
      <a:tbl>
        <a:tblPr firstRow="1" bandRow="1"/>
        <a:tblGrid>{grid_cols}</a:tblGrid>
        {''.join(tr_xml)}
      </a:tbl>
    </a:graphicData>
  </a:graphic>
</p:graphicFrame>"""
        )

    def add_image(self, x: float, y: float, max_w: float, max_h: float, image_path: Path, name: str = "Figure") -> None:
        w_px, h_px, ext = read_image_size(image_path)
        aspect = w_px / max(1, h_px)
        box_aspect = max_w / max(0.01, max_h)
        if aspect >= box_aspect:
            draw_w = max_w
            draw_h = max_w / aspect
        else:
            draw_h = max_h
            draw_w = max_h * aspect
        draw_x = x + (max_w - draw_w) / 2.0
        draw_y = y + (max_h - draw_h) / 2.0

        rid = f"rIdImg{len(self.media_rels) + 1}"
        media_name = f"slide{self.slide_index}_img{len(self.media_rels) + 1}.{ext}"
        self.media_rels.append((rid, f"../media/{media_name}", image_path.read_bytes(), ext))
        sid = self._alloc_id()
        self.shapes.append(
            f"""<p:pic>
  <p:nvPicPr>
    <p:cNvPr id="{sid}" name="{escape(name)}"/>
    <p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>
    <p:nvPr/>
  </p:nvPicPr>
  <p:blipFill>
    <a:blip r:embed="{rid}"/>
    <a:stretch><a:fillRect/></a:stretch>
  </p:blipFill>
  <p:spPr>
    <a:xfrm><a:off x="{in_emu(draw_x)}" y="{in_emu(draw_y)}"/><a:ext cx="{in_emu(draw_w)}" cy="{in_emu(draw_h)}"/></a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
  </p:spPr>
</p:pic>"""
        )

    def render_slide_xml(self) -> str:
        return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
       xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="{self.bg_color}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      {''.join(self.shapes)}
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sld>"""


def render_header_and_footer(
    sb: SlideBuilder,
    slide: dict[str, Any],
    slide_num: int,
    total_slides: int,
    deck_title: str,
) -> float:
    """Draw consistent eyebrow + action title + subtle footer; return body top Y."""
    t = sb.theme
    kicker = str(slide.get("kicker") or slide.get("section") or "").strip()
    title = str(slide.get("title") or "").strip()
    subtitle = str(slide.get("takeaway") or slide.get("subtitle") or "").strip()

    y = 0.42
    if kicker:
        sb.add_text(
            MARGIN_X,
            y,
            CONTENT_W * 0.75,
            0.28,
            kicker.upper(),
            size=10.5,
            min_size=9.5,
            color=t["accent"],
            bold=True,
            pad_x=0.0,
            pad_y=0.0,
            name="Kicker",
        )
        y += 0.28

    title_lines = estimate_wrapped_lines(title, CONTENT_W, 24.0)
    title_h = 0.48 if title_lines <= 1 else 0.84
    sb.add_text(
        MARGIN_X,
        y,
        CONTENT_W,
        title_h,
        title,
        size=24.0,
        min_size=18.0,
        color=t["ink"],
        bold=True,
        line_spacing=1.18,
        pad_x=0.0,
        pad_y=0.0,
        name="ActionTitle",
    )
    y += title_h + 0.05

    if subtitle:
        sub_lines = estimate_wrapped_lines(subtitle, CONTENT_W, 13.5)
        sub_h = 0.34 if sub_lines <= 1 else 0.54
        sb.add_text(
            MARGIN_X,
            y,
            CONTENT_W,
            sub_h,
            subtitle,
            size=13.5,
            min_size=11.0,
            color=t["muted"],
            line_spacing=1.22,
            pad_x=0.0,
            pad_y=0.0,
            name="Takeaway",
        )
        y += sub_h + 0.06

    # Hairline rule separating header from visual body
    sb.add_rect(MARGIN_X, y + 0.02, CONTENT_W, 0.015, fill=t["border"], name="HeaderRule")
    y += 0.18

    # Subtle footer (source citation badge left, page number right)
    citations = slide.get("citations") or []
    footer_left = str(slide.get("source_note") or "").strip()
    if not footer_left and citations:
        footer_left = "来源：" + " ".join(str(c) for c in citations[:6])
    if not footer_left:
        footer_left = deck_title
    sb.add_text(
        MARGIN_X,
        7.05,
        CONTENT_W - 1.2,
        0.28,
        footer_left,
        size=9.5,
        min_size=9.0,
        color=t["faint"],
        pad_x=0.0,
        pad_y=0.0,
        auto_fit=False,
        name="FooterSource",
    )
    sb.add_text(
        MARGIN_X + CONTENT_W - 1.1,
        7.05,
        1.1,
        0.28,
        f"{slide_num} / {total_slides}",
        size=9.5,
        min_size=9.0,
        color=t["faint"],
        align="r",
        pad_x=0.0,
        pad_y=0.0,
        auto_fit=False,
        name="PageNumber",
    )
    return y


def build_slide(
    slide: dict[str, Any],
    slide_num: int,
    total_slides: int,
    theme: dict[str, str],
    deck_title: str,
    spec_dir: Path,
) -> SlideBuilder:
    layout = str(slide.get("layout") or "statement").strip().lower()
    if layout not in VALID_LAYOUTS:
        raise ValueError(f"Slide {slide_num}: unknown layout '{layout}' (valid: {sorted(VALID_LAYOUTS)})")

    is_dark_hero = layout in {"cover", "section"}
    sb = SlideBuilder(slide_num, theme, bg_color=theme["hero_bg"] if is_dark_hero else theme["bg"])

    # Build speaker notes (combining explicit speaker_notes + source details)
    notes_parts = []
    if slide.get("speaker_notes"):
        notes_parts.append(str(slide["speaker_notes"]).strip())
    if slide.get("source_details"):
        details = slide["source_details"]
        if isinstance(details, list):
            notes_parts.append("来源核对：\n" + "\n".join(f"- {d}" for d in details))
        else:
            notes_parts.append(f"来源核对：{details}")
    sb.notes_text = "\n\n".join(notes_parts)

    if layout == "cover":
        sb.add_rect(0.0, 0.0, 0.24, 7.5, fill=theme["accent"], name="CoverAccentBar")
        kicker = str(slide.get("kicker") or "SKERRY KNOWLEDGE BRIEFING").strip()
        sb.add_text(
            0.95, 1.35, 11.2, 0.38, kicker.upper(),
            size=12.0, color=theme["accent"], bold=True, pad_x=0.0, name="CoverKicker",
        )
        sb.add_text(
            0.95, 1.90, 11.2, 1.95, str(slide.get("title") or deck_title),
            size=40.0, min_size=28.0, color=theme["hero_ink"], bold=True, line_spacing=1.18, pad_x=0.0, name="CoverTitle",
        )
        if slide.get("subtitle") or slide.get("takeaway"):
            sb.add_text(
                0.95, 4.05, 10.6, 1.15, str(slide.get("subtitle") or slide.get("takeaway")),
                size=18.0, min_size=14.0, color=theme["hero_muted"], line_spacing=1.32, pad_x=0.0, name="CoverSubtitle",
            )
        meta = str(slide.get("meta") or "").strip()
        if meta:
            sb.add_rect(0.95, 5.75, 11.2, 0.015, fill=theme["border"], name="CoverRule")
            sb.add_text(
                0.95, 5.95, 11.2, 0.45, meta,
                size=12.0, color=theme["hero_muted"], pad_x=0.0, name="CoverMeta",
            )
        return sb

    if layout == "section":
        sb.add_rect(0.0, 0.0, 13.333, 0.14, fill=theme["accent"], name="SectionTopBar")
        sec_num = str(slide.get("number") or f"{slide_num:02d}").strip()
        sb.add_text(
            0.95, 1.55, 2.5, 1.2, sec_num,
            size=54.0, color=theme["accent"], bold=True, pad_x=0.0, name="SectionNumber",
        )
        sb.add_text(
            0.95, 2.85, 11.2, 1.35, str(slide.get("title") or ""),
            size=34.0, min_size=24.0, color=theme["hero_ink"], bold=True, line_spacing=1.2, pad_x=0.0, name="SectionTitle",
        )
        if slide.get("takeaway") or slide.get("subtitle"):
            sb.add_text(
                0.95, 4.40, 10.2, 1.25, str(slide.get("takeaway") or slide.get("subtitle")),
                size=16.0, min_size=13.0, color=theme["hero_muted"], line_spacing=1.35, pad_x=0.0, name="SectionLead",
            )
        return sb

    body_y = render_header_and_footer(sb, slide, slide_num, total_slides, deck_title)
    body_h = 6.85 - body_y

    if layout == "statement":
        headline = str(slide.get("headline") or "").strip()
        points = [str(p) for p in (slide.get("points") or slide.get("body") or []) if str(p).strip()]
        if headline:
            hero_h = min(2.15, body_h * 0.46)
            sb.add_rect(MARGIN_X, body_y, CONTENT_W, hero_h, fill=theme["surface"], border=theme["border"], radius=0.06, name="StatementCard")
            sb.add_rect(MARGIN_X, body_y, 0.12, hero_h, fill=theme["accent"], name="StatementAccent")
            sb.add_text(
                MARGIN_X + 0.36, body_y + 0.22, CONTENT_W - 0.60, hero_h - 0.44, headline,
                size=22.0, min_size=16.0, color=theme["ink"], bold=True, valign="ctr", line_spacing=1.28, name="StatementHeadline",
            )
            sub_y = body_y + hero_h + 0.28
            sub_h = 6.82 - sub_y
            if points:
                cols = min(3, max(1, len(points)))
                gap = 0.25
                cw = (CONTENT_W - gap * (cols - 1)) / cols
                for i, pt in enumerate(points[:3]):
                    cx = MARGIN_X + i * (cw + gap)
                    sb.add_rect(cx, sub_y, cw, sub_h, fill=theme["surface_alt"], border=theme["border"], radius=0.05, name=f"PillarCard{i+1}")
                    sb.add_text(cx + 0.20, sub_y + 0.16, 0.5, 0.32, f"0{i+1}", size=13.0, color=theme["accent"], bold=True, pad_x=0.0, name=f"PillarNum{i+1}")
                    sb.add_text(cx + 0.20, sub_y + 0.50, cw - 0.40, sub_h - 0.68, pt, size=14.0, min_size=11.0, color=theme["ink"], line_spacing=1.3, pad_x=0.0, name=f"PillarBody{i+1}")
        else:
            sb.add_rect(MARGIN_X, body_y, CONTENT_W, body_h, fill=theme["surface"], border=theme["border"], radius=0.05, name="StatementBox")
            sb.add_bullets(MARGIN_X + 0.30, body_y + 0.25, CONTENT_W - 0.60, body_h - 0.50, points, size=15.5, name="StatementBullets")

    elif layout == "metric":
        metrics = slide.get("metrics") or []
        if not metrics:
            raise ValueError(f"Slide {slide_num} (metric): requires non-empty 'metrics' list")
        n = min(3, len(metrics))
        gap = 0.28
        cw = (CONTENT_W - gap * (n - 1)) / n
        card_h = min(3.15, body_h * 0.64)
        for i, m in enumerate(metrics[:3]):
            cx = MARGIN_X + i * (cw + gap)
            sb.add_rect(cx, body_y, cw, card_h, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"MetricCard{i+1}")
            sb.add_rect(cx, body_y, cw, 0.08, fill=theme["accent"] if i == 0 else theme["accent2"], name=f"MetricTop{i+1}")
            sb.add_text(
                cx + 0.24, body_y + 0.26, cw - 0.48, 0.38, str(m.get("label") or ""),
                size=13.0, color=theme["muted"], bold=True, pad_x=0.0, name=f"MetricLabel{i+1}",
            )
            sb.add_text(
                cx + 0.24, body_y + 0.72, cw - 0.48, 1.10, str(m.get("value") or ""),
                size=38.0, min_size=24.0, color=theme["accent"] if i == 0 else theme["ink"], bold=True, valign="ctr", pad_x=0.0, name=f"MetricVal{i+1}",
            )
            detail = str(m.get("detail") or m.get("delta") or "").strip()
            if detail:
                sb.add_text(
                    cx + 0.24, body_y + 1.92, cw - 0.48, card_h - 2.10, detail,
                    size=13.0, min_size=11.0, color=theme["muted"], line_spacing=1.28, pad_x=0.0, name=f"MetricDetail{i+1}",
                )
        # Context + supporting notes strip at bottom
        bottom_y = body_y + card_h + 0.24
        bottom_h = 6.82 - bottom_y
        ctx = str(slide.get("context") or "").strip()
        notes = [str(p) for p in (slide.get("points") or []) if str(p).strip()]
        if bottom_h >= 0.7:
            sb.add_rect(MARGIN_X, bottom_y, CONTENT_W, bottom_h, fill=theme["surface_alt"], border=theme["border"], radius=0.05, name="MetricContextBox")
            text = f"测量口径与前提：{ctx}" if ctx else ""
            if notes:
                text = (text + "\n" if text else "") + " · ".join(notes)
            sb.add_text(
                MARGIN_X + 0.24, bottom_y + 0.14, CONTENT_W - 0.48, bottom_h - 0.28, text,
                size=12.5, min_size=10.5, color=theme["ink"], valign="ctr", line_spacing=1.3, pad_x=0.0, name="MetricContext",
            )

    elif layout == "split":
        left = slide.get("left") or {}
        right = slide.get("right") or {}
        gap = 0.32
        col_w = (CONTENT_W - gap) / 2.0
        for idx, (col, accent_key) in enumerate([(left, "accent"), (right, "accent2")]):
            cx = MARGIN_X + idx * (col_w + gap)
            sb.add_rect(cx, body_y, col_w, body_h, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"SplitCard{idx+1}")
            sb.add_rect(cx, body_y, col_w, 0.48, fill=theme[accent_key + "_soft"], name=f"SplitHeadBg{idx+1}")
            sb.add_text(
                cx + 0.24, body_y + 0.08, col_w - 0.48, 0.34, str(col.get("title") or f"维度 {idx+1}"),
                size=15.0, min_size=12.0, color=theme[accent_key], bold=True, valign="ctr", pad_x=0.0, name=f"SplitTitle{idx+1}",
            )
            pts = [str(p) for p in (col.get("points") or []) if str(p).strip()]
            summary = str(col.get("summary") or "").strip()
            inner_y = body_y + 0.62
            if summary:
                sb.add_text(cx + 0.24, inner_y, col_w - 0.48, 0.72, summary, size=13.5, min_size=11.0, color=theme["muted"], line_spacing=1.28, pad_x=0.0, name=f"SplitSum{idx+1}")
                inner_y += 0.80
            sb.add_bullets(cx + 0.20, inner_y, col_w - 0.40, body_y + body_h - inner_y - 0.18, pts, size=14.0, bullet_color=theme[accent_key], name=f"SplitBullets{idx+1}")

    elif layout == "grid":
        cards = slide.get("cards") or []
        if not cards:
            raise ValueError(f"Slide {slide_num} (grid): requires non-empty 'cards' list")
        cards = cards[:4]
        if len(cards) <= 3:
            cols, rows = len(cards), 1
        else:
            cols, rows = 2, 2
        gap_x, gap_y = 0.26, 0.24
        cw = (CONTENT_W - gap_x * (cols - 1)) / cols
        ch = (body_h - gap_y * (rows - 1)) / rows
        for idx, card in enumerate(cards):
            r, c = divmod(idx, cols)
            cx = MARGIN_X + c * (cw + gap_x)
            cy = body_y + r * (ch + gap_y)
            sb.add_rect(cx, cy, cw, ch, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"GridCard{idx+1}")
            badge = str(card.get("tag") or f"0{idx+1}").strip()
            sb.add_text(
                cx + 0.22, cy + 0.18, cw - 0.44, 0.30, badge,
                size=11.5, color=theme["accent"], bold=True, pad_x=0.0, name=f"GridTag{idx+1}",
            )
            sb.add_text(
                cx + 0.22, cy + 0.48, cw - 0.44, 0.48, str(card.get("title") or ""),
                size=16.5, min_size=13.0, color=theme["ink"], bold=True, pad_x=0.0, name=f"GridTitle{idx+1}",
            )
            detail = card.get("body") or card.get("detail") or ""
            if isinstance(detail, list):
                sb.add_bullets(cx + 0.18, cy + 1.02, cw - 0.36, ch - 1.18, [str(x) for x in detail], size=13.5, name=f"GridList{idx+1}")
            else:
                sb.add_text(cx + 0.22, cy + 1.02, cw - 0.44, ch - 1.20, str(detail), size=13.5, min_size=11.0, color=theme["muted"], line_spacing=1.32, pad_x=0.0, name=f"GridBody{idx+1}")

    elif layout == "process":
        steps = (slide.get("steps") or [])[:5]
        if not steps:
            raise ValueError(f"Slide {slide_num} (process): requires non-empty 'steps' list")
        n = len(steps)
        arrow_w = 0.28
        gap = 0.12
        total_gaps = (n - 1) * (arrow_w + 2 * gap)
        step_w = (CONTENT_W - total_gaps) / n
        has_note = bool(slide.get("note") or slide.get("context"))
        step_h = body_h - (1.05 if has_note else 0.15)
        for i, st in enumerate(steps):
            sx = MARGIN_X + i * (step_w + arrow_w + 2 * gap)
            sb.add_rect(sx, body_y, step_w, step_h, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"StepCard{i+1}")
            sb.add_rect(sx, body_y, step_w, 0.44, fill=theme["accent"] if i == n - 1 else theme["surface_alt"], name=f"StepBanner{i+1}")
            sb.add_text(
                sx + 0.14, body_y + 0.06, step_w - 0.28, 0.32, f"STEP {i+1}",
                size=11.0, color=theme["hero_ink"] if i == n - 1 else theme["accent"], bold=True, valign="ctr", pad_x=0.0, name=f"StepNum{i+1}",
            )
            sb.add_text(
                sx + 0.16, body_y + 0.56, step_w - 0.32, 0.62, str(st.get("title") or ""),
                size=15.0, min_size=12.0, color=theme["ink"], bold=True, line_spacing=1.2, pad_x=0.0, name=f"StepTitle{i+1}",
            )
            sb.add_text(
                sx + 0.16, body_y + 1.24, step_w - 0.32, step_h - 1.42, str(st.get("detail") or ""),
                size=12.5, min_size=10.5, color=theme["muted"], line_spacing=1.30, pad_x=0.0, name=f"StepDetail{i+1}",
            )
            if i < n - 1:
                sb.add_arrow(sx + step_w + gap, body_y + step_h / 2.0 - 0.14, arrow_w, 0.28, theme["accent"], name=f"StepArrow{i+1}")
        if has_note:
            ny = body_y + step_h + 0.20
            sb.add_rect(MARGIN_X, ny, CONTENT_W, 0.78, fill=theme["surface_alt"], border=theme["border"], radius=0.05, name="ProcessNoteBg")
            sb.add_text(MARGIN_X + 0.22, ny + 0.10, CONTENT_W - 0.44, 0.58, str(slide.get("note") or slide.get("context")), size=12.5, min_size=10.5, color=theme["ink"], valign="ctr", pad_x=0.0, name="ProcessNote")

    elif layout == "state_change":
        before = slide.get("before") or {}
        change = slide.get("change") or {}
        after = slide.get("after") or {}
        arrow_w = 0.32
        gap = 0.14
        cw = (CONTENT_W - 2 * (arrow_w + 2 * gap)) / 3.0
        specs = [
            ("原有状态 / 瓶颈", before, "danger", "danger_soft"),
            ("关键机制变更", change, "accent", "accent_soft"),
            ("变化后效果与代价", after, "success", "success_soft"),
        ]
        for idx, (default_lbl, data, fg_k, bg_k) in enumerate(specs):
            cx = MARGIN_X + idx * (cw + arrow_w + 2 * gap)
            sb.add_rect(cx, body_y, cw, body_h, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"StateCard{idx+1}")
            sb.add_rect(cx, body_y, cw, 0.48, fill=theme[bg_k], name=f"StateHead{idx+1}")
            sb.add_text(cx + 0.20, body_y + 0.08, cw - 0.40, 0.32, str(data.get("title") or default_lbl), size=14.0, color=theme[fg_k], bold=True, valign="ctr", pad_x=0.0, name=f"StateTitle{idx+1}")
            pts = [str(p) for p in (data.get("points") or []) if str(p).strip()]
            if not pts and data.get("detail"):
                pts = [str(data["detail"])]
            sb.add_bullets(cx + 0.16, body_y + 0.64, cw - 0.32, body_h - 0.82, pts, size=13.5, bullet_color=theme[fg_k], name=f"StateBullets{idx+1}")
            if idx < 2:
                sb.add_arrow(cx + cw + gap, body_y + body_h / 2.0 - 0.15, arrow_w, 0.30, theme["accent"], name=f"StateArrow{idx+1}")

    elif layout == "chart":
        chart = slide.get("chart") or {}
        items = (chart.get("data") or [])[:7]
        if not items:
            raise ValueError(f"Slide {slide_num} (chart): requires chart.data list")
        unit = str(chart.get("unit") or "").strip()
        max_val = max(float(item.get("value") or 0) for item in items) or 1.0
        has_insights = bool(slide.get("points") or slide.get("insight"))
        chart_w = CONTENT_W * (0.64 if has_insights else 1.0)
        ctx = str(chart.get("context") or slide.get("context") or "来源未提供完整测试条件").strip()
        chart_h = body_h - 0.72

        sb.add_rect(MARGIN_X, body_y, chart_w, chart_h, fill=theme["surface"], border=theme["border"], radius=0.06, name="ChartPanel")
        chart_title = str(chart.get("title") or "").strip()
        top_pad = 0.22
        if chart_title:
            sb.add_text(MARGIN_X + 0.24, body_y + 0.16, chart_w - 0.48, 0.34, chart_title, size=14.0, color=theme["ink"], bold=True, pad_x=0.0, name="ChartTitle")
            top_pad = 0.58

        usable_h = chart_h - top_pad - 0.22
        row_h = usable_h / len(items)
        label_w = min(2.45, chart_w * 0.30)
        val_w = 1.15
        bar_max_w = max(1.0, chart_w - label_w - val_w - 0.68)
        track_x_base = MARGIN_X + 0.24 + label_w
        sb.add_rect(track_x_base - 0.02, body_y + top_pad, 0.015, usable_h, fill=theme["border"], name="ChartAxis")

        for idx, item in enumerate(items):
            ry = body_y + top_pad + idx * row_h
            val = float(item.get("value") or 0)
            bar_h = min(0.36, row_h * 0.52)
            bar_y = ry + (row_h - bar_h) / 2.0
            bar_w = max(0.08, bar_max_w * (val / max_val))
            is_hi = bool(item.get("highlight")) or idx == 0
            sb.add_text(
                MARGIN_X + 0.20, ry, label_w, row_h, str(item.get("label") or ""),
                size=12.5, min_size=10.5, color=theme["ink"], bold=is_hi, valign="ctr", align="r", pad_x=0.06, name=f"BarLabel{idx+1}",
            )
            track_x = MARGIN_X + 0.24 + label_w
            sb.add_rect(track_x, bar_y, bar_max_w, bar_h, fill=theme["surface_alt"], radius=0.18, name=f"BarTrack{idx+1}")
            sb.add_rect(track_x, bar_y, bar_w, bar_h, fill=theme["accent"] if is_hi else theme["accent2"], radius=0.18, name=f"BarFill{idx+1}")
            val_str = f"{val:g}{unit}"
            sb.add_text(
                track_x + bar_max_w + 0.08, ry, val_w, row_h, val_str,
                size=12.5, min_size=10.5, color=theme["accent"] if is_hi else theme["ink"], bold=True, valign="ctr", pad_x=0.02, name=f"BarVal{idx+1}",
            )

        if has_insights:
            ix = MARGIN_X + chart_w + 0.28
            iw = CONTENT_W - chart_w - 0.28
            sb.add_rect(ix, body_y, iw, chart_h, fill=theme["surface_alt"], border=theme["border"], radius=0.06, name="ChartInsightPanel")
            sb.add_text(ix + 0.22, body_y + 0.20, iw - 0.44, 0.34, "关键解读", size=14.0, color=theme["accent"], bold=True, pad_x=0.0, name="ChartInsightHeading")
            pts = [str(p) for p in (slide.get("points") or []) if str(p).strip()]
            if slide.get("insight"):
                pts.insert(0, str(slide["insight"]))
            sb.add_bullets(ix + 0.18, body_y + 0.62, iw - 0.36, chart_h - 0.80, pts, size=13.5, name="ChartInsights")

        # Mandatory chart context bar
        sb.add_rect(MARGIN_X, body_y + chart_h + 0.14, CONTENT_W, 0.54, fill=theme["surface_alt"], border=theme["border"], radius=0.04, name="ChartContextBg")
        sb.add_text(
            MARGIN_X + 0.20, body_y + chart_h + 0.20, CONTENT_W - 0.40, 0.42, f"口径与条件：{ctx}",
            size=11.0, min_size=10.0, color=theme["muted"], valign="ctr", pad_x=0.0, name="ChartContext",
        )

    elif layout == "table":
        tbl = slide.get("table") or {}
        headers = [str(h) for h in (tbl.get("headers") or [])]
        rows = [[str(c) for c in r] for r in (tbl.get("rows") or [])]
        if not headers or not rows:
            raise ValueError(f"Slide {slide_num} (table): requires table.headers and table.rows")
        has_ctx = bool(slide.get("context") or tbl.get("context"))
        th = body_h - (0.68 if has_ctx else 0.08)
        sb.add_table(MARGIN_X, body_y, CONTENT_W, th, headers, rows, highlight_col=tbl.get("highlight_col"), name="ComparisonTable")
        if has_ctx:
            ctx = str(tbl.get("context") or slide.get("context"))
            sb.add_text(MARGIN_X, body_y + th + 0.14, CONTENT_W, 0.46, f"比较口径：{ctx}", size=11.5, min_size=10.0, color=theme["muted"], valign="ctr", pad_x=0.0, name="TableContext")

    elif layout == "timeline":
        lanes = (slide.get("lanes") or [])[:4]
        stages = (slide.get("stages") or [])[:6]
        if not lanes or not stages:
            raise ValueError(f"Slide {slide_num} (timeline): requires non-empty 'lanes' and 'stages'")
        lane_lbl_w = 1.9
        grid_w = CONTENT_W - lane_lbl_w - 0.12
        col_w = grid_w / len(stages)
        hdr_h = 0.44
        has_note = bool(slide.get("context") or slide.get("note"))
        lanes_h = body_h - hdr_h - (0.66 if has_note else 0.10)
        lane_h = lanes_h / len(lanes)

        for si, stage in enumerate(stages):
            sx = MARGIN_X + lane_lbl_w + 0.12 + si * col_w
            sb.add_text(sx, body_y, col_w - 0.06, hdr_h, str(stage), size=12.0, color=theme["muted"], bold=True, align="ctr", valign="ctr", name=f"StageHdr{si+1}")

        for li, lane in enumerate(lanes):
            ly = body_y + hdr_h + li * lane_h
            sb.add_rect(MARGIN_X, ly + 0.06, CONTENT_W, lane_h - 0.12, fill=theme["surface"] if li % 2 == 0 else theme["surface_alt"], border=theme["border"], radius=0.04, name=f"LaneRow{li+1}")
            sb.add_text(MARGIN_X + 0.14, ly + 0.08, lane_lbl_w - 0.18, lane_h - 0.16, str(lane.get("name") or ""), size=13.0, color=theme["ink"], bold=True, valign="ctr", pad_x=0.0, name=f"LaneName{li+1}")
            for bi, blk in enumerate(lane.get("blocks") or []):
                start = max(0, int(blk.get("start", 0)))
                span = max(1, int(blk.get("span", 1)))
                bx = MARGIN_X + lane_lbl_w + 0.16 + start * col_w
                bw = min(grid_w - start * col_w - 0.08, span * col_w - 0.10)
                if bw <= 0.2:
                    continue
                kind = str(blk.get("kind") or "work")
                bg_k = "accent_soft" if kind == "work" else "accent2_soft" if kind == "overlap" else "border"
                fg_k = "accent" if kind == "work" else "accent2" if kind == "overlap" else "muted"
                sb.add_text(
                    bx, ly + 0.18, bw, lane_h - 0.36, str(blk.get("label") or ""),
                    size=11.5, min_size=9.5, color=theme[fg_k], bold=True, align="ctr", valign="ctr",
                    fill=theme[bg_k], border=theme[fg_k], radius=0.08, name=f"Lane{li+1}Blk{bi+1}",
                )
        if has_note:
            ny = body_y + hdr_h + lanes_h + 0.12
            sb.add_text(MARGIN_X, ny, CONTENT_W, 0.48, str(slide.get("context") or slide.get("note")), size=11.0, min_size=10.0, color=theme["muted"], valign="ctr", pad_x=0.0, name="TimelineNote")

    elif layout == "figure":
        img_rel = str(slide.get("image") or "").strip()
        img_path = (spec_dir / img_rel).resolve() if img_rel else None
        if not img_path or not img_path.is_file():
            raise ValueError(f"Slide {slide_num} (figure): image file not found: {img_rel}")
        pts = [str(p) for p in (slide.get("points") or []) if str(p).strip()]
        fig_w = CONTENT_W * (0.62 if pts else 1.0)
        sb.add_rect(MARGIN_X, body_y, fig_w, body_h, fill=theme["surface"], border=theme["border"], radius=0.06, name="FigureFrame")
        caption = str(slide.get("caption") or "").strip()
        img_h = body_h - (0.62 if caption else 0.28)
        sb.add_image(MARGIN_X + 0.16, body_y + 0.14, fig_w - 0.32, img_h, img_path, name="FigureImage")
        if caption:
            sb.add_text(MARGIN_X + 0.20, body_y + img_h + 0.18, fig_w - 0.40, 0.36, caption, size=11.0, color=theme["muted"], align="ctr", valign="ctr", name="FigureCaption")
        if pts:
            ix = MARGIN_X + fig_w + 0.28
            iw = CONTENT_W - fig_w - 0.28
            sb.add_rect(ix, body_y, iw, body_h, fill=theme["surface_alt"], border=theme["border"], radius=0.06, name="FigureNotesPanel")
            sb.add_text(ix + 0.22, body_y + 0.20, iw - 0.44, 0.34, str(slide.get("notes_title") or "图解要点"), size=14.0, color=theme["accent"], bold=True, pad_x=0.0, name="FigureNotesTitle")
            sb.add_bullets(ix + 0.18, body_y + 0.62, iw - 0.36, body_h - 0.80, pts, size=13.5, name="FigureNotes")

    elif layout == "quote":
        quote_text = str(slide.get("quote") or "").strip()
        if not quote_text:
            raise ValueError(f"Slide {slide_num} (quote): requires non-empty 'quote'")
        q_h = min(3.0, body_h * 0.62)
        sb.add_rect(MARGIN_X, body_y, CONTENT_W, q_h, fill=theme["surface"], border=theme["border"], radius=0.06, name="QuoteCard")
        sb.add_rect(MARGIN_X, body_y, 0.14, q_h, fill=theme["accent"], name="QuoteBar")
        sb.add_text(
            MARGIN_X + 0.44, body_y + 0.30, CONTENT_W - 0.80, q_h - 0.95, f"“{quote_text}”",
            size=21.0, min_size=15.0, color=theme["ink"], bold=True, valign="ctr", line_spacing=1.35, name="QuoteBody",
        )
        attr = str(slide.get("attribution") or "").strip()
        if attr:
            sb.add_text(MARGIN_X + 0.44, body_y + q_h - 0.52, CONTENT_W - 0.80, 0.36, f"— {attr}", size=13.0, color=theme["accent"], bold=True, align="r", name="QuoteAttribution")
        commentary = str(slide.get("commentary") or "").strip()
        if commentary:
            cy = body_y + q_h + 0.24
            sb.add_text(MARGIN_X + 0.10, cy, CONTENT_W - 0.20, 6.82 - cy, commentary, size=14.5, min_size=12.0, color=theme["muted"], line_spacing=1.34, name="QuoteCommentary")

    elif layout == "summary":
        items = [str(p) for p in (slide.get("points") or slide.get("takeaways") or []) if str(p).strip()][:4]
        next_steps = [str(p) for p in (slide.get("next_steps") or []) if str(p).strip()][:3]
        if next_steps:
            left_w = CONTENT_W * 0.58
            right_x = MARGIN_X + left_w + 0.30
            right_w = CONTENT_W - left_w - 0.30
            sb.add_rect(MARGIN_X, body_y, left_w, body_h, fill=theme["surface"], border=theme["border"], radius=0.06, name="SummaryMainCard")
            sb.add_text(MARGIN_X + 0.26, body_y + 0.20, left_w - 0.52, 0.36, "核心结论", size=15.0, color=theme["accent"], bold=True, pad_x=0.0, name="SummaryHeading")
            sb.add_bullets(MARGIN_X + 0.22, body_y + 0.66, left_w - 0.44, body_h - 0.86, items, size=14.5, name="SummaryBullets")

            sb.add_rect(right_x, body_y, right_w, body_h, fill=theme["hero_bg"], radius=0.06, name="NextStepsCard")
            sb.add_text(right_x + 0.26, body_y + 0.22, right_w - 0.52, 0.36, "建议下一步", size=15.0, color=theme["accent"], bold=True, pad_x=0.0, name="NextStepsHeading")
            sb.add_bullets(right_x + 0.22, body_y + 0.70, right_w - 0.44, body_h - 0.90, next_steps, size=14.0, color=theme["hero_ink"], bullet_color=theme["accent"], name="NextStepsBullets")
        else:
            n = max(1, len(items))
            gap = 0.20
            row_h = (body_h - gap * (n - 1)) / n
            for i, item in enumerate(items):
                ry = body_y + i * (row_h + gap)
                sb.add_rect(MARGIN_X, ry, CONTENT_W, row_h, fill=theme["surface"], border=theme["border"], radius=0.06, name=f"SummaryRow{i+1}")
                sb.add_text(MARGIN_X + 0.24, ry, 0.75, row_h, f"0{i+1}", size=20.0, color=theme["accent"], bold=True, valign="ctr", pad_x=0.0, name=f"SummaryNum{i+1}")
                sb.add_text(MARGIN_X + 1.05, ry + 0.10, CONTENT_W - 1.30, row_h - 0.20, item, size=15.5, min_size=12.0, color=theme["ink"], valign="ctr", line_spacing=1.28, pad_x=0.0, name=f"SummaryText{i+1}")

    return sb


def render_notes_xml(notes_text: str) -> str:
    paras = []
    for line in (notes_text.splitlines() if notes_text else [""]):
        paras.append(
            f'<a:p><a:r><a:rPr lang="zh-CN" sz="1200"/><a:t>{escape(line)}</a:t></a:r></a:p>'
        )
    return f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
         xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
         xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="2" name="Notes Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
        <p:spPr/>
        <p:txBody><a:bodyPr/><a:lstStyle/>{''.join(paras)}</p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:notes>"""


def write_pptx(spec: dict[str, Any], out_path: Path, spec_dir: Path) -> list[str]:
    theme_name = str(spec.get("theme") or "editorial_light").strip()
    if theme_name not in THEMES:
        raise ValueError(f"Unknown theme '{theme_name}' (valid: {sorted(THEMES)})")
    theme = dict(THEMES[theme_name])
    if isinstance(spec.get("theme_overrides"), dict):
        for k, v in spec["theme_overrides"].items():
            if k in theme and isinstance(v, str) and v.strip():
                theme[k] = v.strip().lstrip("#")

    slides_spec = spec.get("slides")
    if not isinstance(slides_spec, list) or not slides_spec:
        raise ValueError("deck-spec.json requires a non-empty 'slides' array")
    deck_title = str(spec.get("title") or slides_spec[0].get("title") or "Skerry Presentation").strip()

    built: list[SlideBuilder] = []
    warnings: list[str] = []
    for idx, slide_data in enumerate(slides_spec, start=1):
        sb = build_slide(slide_data, idx, len(slides_spec), theme, deck_title, spec_dir)
        built.append(sb)
        warnings.extend(sb.warnings)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        # Static minimal valid OOXML presentation skeleton
        media_exts: set[str] = set()
        for sb in built:
            for _, _, _, ext in sb.media_rels:
                media_exts.add(ext)

        ext_defaults = [
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>',
            '<Default Extension="xml" ContentType="application/xml"/>',
        ]
        if "png" in media_exts:
            ext_defaults.append('<Default Extension="png" ContentType="image/png"/>')
        if "jpeg" in media_exts:
            ext_defaults.append('<Default Extension="jpeg" ContentType="image/jpeg"/>')

        overrides = [
            '<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>',
            '<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>',
            '<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>',
            '<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>',
            '<Override PartName="/ppt/presProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/>',
            '<Override PartName="/ppt/viewProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/>',
            '<Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/>',
        ]
        for i in range(1, len(built) + 1):
            overrides.append(
                f'<Override PartName="/ppt/slides/slide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>'
            )
            overrides.append(
                f'<Override PartName="/ppt/notesSlides/notesSlide{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>'
            )

        zf.writestr(
            "[Content_Types].xml",
            f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
            f'{"".join(ext_defaults)}{"".join(overrides)}</Types>',
        )
        zf.writestr(
            "_rels/.rels",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>'
            "</Relationships>",
        )

        # Presentation & rels
        sld_ids = "".join(
            f'<p:sldId id="{255 + i}" r:id="rIdSlide{i}"/>' for i in range(1, len(built) + 1)
        )
        zf.writestr(
            "ppt/presentation.xml",
            f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                saveSubsetFonts="1">
  <p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rIdMaster1"/></p:sldMasterIdLst>
  <p:sldIdLst>{sld_ids}</p:sldIdLst>
  <p:sldSz cx="{SLIDE_W}" cy="{SLIDE_H}" type="screen16x9"/>
  <p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>""",
        )
        pres_rels = [
            '<Relationship Id="rIdMaster1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>',
            '<Relationship Id="rIdTheme1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>',
            '<Relationship Id="rIdPresProps" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps" Target="presProps.xml"/>',
            '<Relationship Id="rIdViewProps" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps" Target="viewProps.xml"/>',
            '<Relationship Id="rIdTableStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/>',
        ]
        for i in range(1, len(built) + 1):
            pres_rels.append(
                f'<Relationship Id="rIdSlide{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{i}.xml"/>'
            )
        zf.writestr(
            "ppt/_rels/presentation.xml.rels",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            + "".join(pres_rels)
            + "</Relationships>",
        )

        # Master, layout, theme, props
        zf.writestr(
            "ppt/slideMasters/slideMaster1.xml",
            """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rIdLayout1"/></p:sldLayoutIdLst>
</p:sldMaster>""",
        )
        zf.writestr(
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rIdLayout1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>'
            '<Relationship Id="rIdTheme1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>'
            "</Relationships>",
        )
        zf.writestr(
            "ppt/slideLayouts/slideLayout1.xml",
            """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
             xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
             xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>""",
        )
        zf.writestr(
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
            '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
            '<Relationship Id="rIdMaster1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>'
            "</Relationships>",
        )
        zf.writestr(
            "ppt/theme/theme1.xml",
            f"""<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="SkerryTheme">
  <a:themeElements>
    <a:clrScheme name="Skerry">
      <a:dk1><a:srgbClr val="{theme['ink']}"/></a:dk1>
      <a:lt1><a:srgbClr val="{theme['bg']}"/></a:lt1>
      <a:dk2><a:srgbClr val="{theme['muted']}"/></a:dk2>
      <a:lt2><a:srgbClr val="{theme['surface_alt']}"/></a:lt2>
      <a:accent1><a:srgbClr val="{theme['accent']}"/></a:accent1>
      <a:accent2><a:srgbClr val="{theme['accent2']}"/></a:accent2>
      <a:accent3><a:srgbClr val="{theme['success']}"/></a:accent3>
      <a:accent4><a:srgbClr val="{theme['danger']}"/></a:accent4>
      <a:accent5><a:srgbClr val="{theme['muted']}"/></a:accent5>
      <a:accent6><a:srgbClr val="{theme['faint']}"/></a:accent6>
      <a:hlink><a:srgbClr val="{theme['accent2']}"/></a:hlink>
      <a:folHlink><a:srgbClr val="{theme['muted']}"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="SkerryFonts">
      <a:majorFont><a:latin typeface="{escape(theme['latin_font'])}"/><a:ea typeface="{escape(theme['ea_font'])}"/><a:cs typeface="{escape(theme['latin_font'])}"/></a:majorFont>
      <a:minorFont><a:latin typeface="{escape(theme['latin_font'])}"/><a:ea typeface="{escape(theme['ea_font'])}"/><a:cs typeface="{escape(theme['latin_font'])}"/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="SkerryFormat">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>""",
        )
        zf.writestr(
            "ppt/presProps.xml",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentationPr xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>',
        )
        zf.writestr(
            "ppt/viewProps.xml",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:viewPr xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>',
        )
        zf.writestr(
            "ppt/tableStyles.xml",
            '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>',
        )

        # Slides + Notes + Media
        for idx, sb in enumerate(built, start=1):
            zf.writestr(f"ppt/slides/slide{idx}.xml", sb.render_slide_xml())
            s_rels = [
                '<Relationship Id="rIdLayout" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>',
                f'<Relationship Id="rIdNotes" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{idx}.xml"/>',
            ]
            for rid, target, data, _ in sb.media_rels:
                s_rels.append(
                    f'<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="{target}"/>'
                )
                zf.writestr("ppt/media/" + Path(target).name, data)
            zf.writestr(
                f"ppt/slides/_rels/slide{idx}.xml.rels",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                + "".join(s_rels)
                + "</Relationships>",
            )
            zf.writestr(f"ppt/notesSlides/notesSlide{idx}.xml", render_notes_xml(sb.notes_text))
            zf.writestr(
                f"ppt/notesSlides/_rels/notesSlide{idx}.xml.rels",
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                f'<Relationship Id="rIdSlide" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{idx}.xml"/>'
                "</Relationships>",
            )

    return warnings


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Compile a Skerry deck-spec.json into a native editable .pptx.")
    parser.add_argument("spec", help="Path to deck-spec.json")
    parser.add_argument("-o", "--output", required=True, help="Output .pptx path")
    args = parser.parse_args(argv)

    spec_path = Path(args.spec)
    if not spec_path.is_file():
        print(f"Error: spec file not found: {spec_path}", file=sys.stderr)
        return 2

    try:
        spec = json.loads(spec_path.read_text(encoding="utf-8"))
        warnings = write_pptx(spec, Path(args.output), spec_path.parent)
    except Exception as exc:
        print(f"Error compiling PPTX: {exc}", file=sys.stderr)
        return 2

    print(
        json.dumps(
            {
                "output": str(args.output),
                "slides": len(spec.get("slides") or []),
                "theme": spec.get("theme") or "editorial_light",
                "warnings": warnings,
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
