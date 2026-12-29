#!/usr/bin/env python3
"""Deterministic OOXML geometry, CJK overflow, narrative & visual QA auditor.

Works on ANY `.pptx` file using Python 3 stdlib (`zipfile` + `xml.etree.ElementTree`).
Optionally generates a visual `contact-sheet.png` via headless LibreOffice +
pdftoppm (when installed) or Pillow layout renderer (with macOS/Linux CJK font
auto-detection) so agents can visually inspect slide balance and pacing.
"""

from __future__ import annotations

import argparse
import json
import math
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path
from typing import Any

EMU_PER_IN = 914_400
NS = {
    "p": "http://schemas.openxmlformats.org/presentationml/2006/main",
    "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
    "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "rel": "http://schemas.openxmlformats.org/package/2006/relationships",
}

GENERIC_TITLES = {
    "背景",
    "简介",
    "概述",
    "目录",
    "分析",
    "结论",
    "总结",
    "回顾",
    "问题",
    "方案",
    "background",
    "overview",
    "introduction",
    "agenda",
    "analysis",
    "summary",
    "conclusion",
}


def is_cjk(ch: str) -> bool:
    code = ord(ch)
    return (
        0x4E00 <= code <= 0x9FFF
        or 0x3400 <= code <= 0x4DBF
        or 0x3000 <= code <= 0x303F
        or 0xFF00 <= code <= 0xFFEF
    )


def has_cjk(text: str) -> bool:
    return any(is_cjk(ch) for ch in text)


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


def estimate_lines(text: str, box_w_in: float, font_pt: float) -> int:
    usable_w_pt = max(24.0, (box_w_in - 0.16) * 72.0)
    per_line = max(1.0, usable_w_pt / max(6.0, font_pt))
    total = 0
    for para in text.splitlines() or [""]:
        if not para.strip():
            total += 1
        else:
            total += max(1, math.ceil(visual_width_em(para) / per_line))
    return total


def boxes_overlap(a: dict[str, float], b: dict[str, float], ratio: float = 0.12) -> bool:
    ix1 = max(a["x"], b["x"])
    iy1 = max(a["y"], b["y"])
    ix2 = min(a["x"] + a["w"], b["x"] + b["w"])
    iy2 = min(a["y"] + a["h"], b["y"] + b["h"])
    if ix1 >= ix2 or iy1 >= iy2:
        return False
    inter = (ix2 - ix1) * (iy2 - iy1)
    min_area = min(a["w"] * a["h"], b["w"] * b["h"])
    return min_area > 0 and (inter / min_area) > ratio


def parse_xfrm(elem: ET.Element) -> dict[str, float] | None:
    off = elem.find("a:off", NS)
    ext = elem.find("a:ext", NS)
    if off is None or ext is None:
        return None
    try:
        return {
            "x": int(off.attrib["x"]) / EMU_PER_IN,
            "y": int(off.attrib["y"]) / EMU_PER_IN,
            "w": int(ext.attrib["cx"]) / EMU_PER_IN,
            "h": int(ext.attrib["cy"]) / EMU_PER_IN,
        }
    except Exception:
        return None


def extract_fill(sp_pr: ET.Element | None) -> str | None:
    if sp_pr is None:
        return None
    clr = sp_pr.find("a:solidFill/a:srgbClr", NS)
    return clr.attrib.get("val") if clr is not None else None


def audit_pptx(pptx_path: Path, spec_path: Path | None = None) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    errors: list[str] = []
    warnings: list[str] = []
    slides_visual: list[dict[str, Any]] = []

    if not pptx_path.is_file():
        raise FileNotFoundError(f"PPTX not found: {pptx_path}")

    with zipfile.ZipFile(pptx_path, "r") as zf:
        names = set(zf.namelist())
        for req in ("[Content_Types].xml", "_rels/.rels", "ppt/presentation.xml"):
            if req not in names:
                errors.append(f"OOXML 缺少必需部件：{req}")

        # Validate XML well-formedness & relationship targets
        for name in sorted(names):
            if name.endswith(".xml") or name.endswith(".rels"):
                try:
                    root = ET.fromstring(zf.read(name))
                except ET.ParseError as exc:
                    errors.append(f"XML 解析失败 ({name}): {exc}")
                    continue
                if name.endswith(".rels"):
                    base_dir = Path(name).parent.parent
                    for rel in root.findall("rel:Relationship", NS):
                        if rel.attrib.get("TargetMode") == "External":
                            continue
                        target = rel.attrib.get("Target", "")
                        if not target:
                            continue
                        resolved = (base_dir / target).as_posix()
                        # Normalize '..' segments
                        parts: list[str] = []
                        for seg in resolved.split("/"):
                            if seg in ("", "."):
                                continue
                            if seg == ".." and parts:
                                parts.pop()
                            else:
                                parts.append(seg)
                        norm = "/".join(parts)
                        if norm not in names:
                            errors.append(f"关系断链 ({name}): 目标 '{norm}' 不存在")

        # Slide dimensions & order
        pres_root = ET.fromstring(zf.read("ppt/presentation.xml"))
        sld_sz = pres_root.find("p:sldSz", NS)
        slide_w = int(sld_sz.attrib["cx"]) / EMU_PER_IN if sld_sz is not None else 13.333
        slide_h = int(sld_sz.attrib["cy"]) / EMU_PER_IN if sld_sz is not None else 7.5

        pres_rels_root = ET.fromstring(zf.read("ppt/_rels/presentation.xml.rels"))
        rid_to_target = {
            rel.attrib["Id"]: rel.attrib["Target"]
            for rel in pres_rels_root.findall("rel:Relationship", NS)
        }
        slide_targets: list[str] = []
        for sld_id in pres_root.findall("p:sldIdLst/p:sldId", NS):
            rid = sld_id.attrib.get(f"{{{NS['r']}}}id", "")
            tgt = rid_to_target.get(rid, "")
            if tgt:
                slide_targets.append("ppt/" + tgt.lstrip("/"))

        per_slide: list[dict[str, Any]] = []
        for idx, slide_part in enumerate(slide_targets, start=1):
            if slide_part not in names:
                errors.append(f"Slide {idx}: 文件缺失 {slide_part}")
                continue
            s_root = ET.fromstring(zf.read(slide_part))
            bg_clr_el = s_root.find(".//p:bg//a:solidFill/a:srgbClr", NS)
            bg_hex = bg_clr_el.attrib.get("val", "FFFFFF") if bg_clr_el is not None else "FFFFFF"

            # Read speaker notes & slide image relationships
            notes_text = ""
            slide_img_rels: dict[str, str] = {}
            rels_part = f"ppt/slides/_rels/{Path(slide_part).name}.rels"
            if rels_part in names:
                s_rels = ET.fromstring(zf.read(rels_part))
                for rel in s_rels.findall("rel:Relationship", NS):
                    rtype = rel.attrib.get("Type", "")
                    if rtype.endswith("/notesSlide"):
                        n_target = "ppt/" + rel.attrib["Target"].replace("../", "")
                        if n_target in names:
                            n_root = ET.fromstring(zf.read(n_target))
                            notes_text = "\n".join(
                                (t.text or "") for t in n_root.findall(".//a:t", NS)
                            ).strip()
                    elif rtype.endswith("/image"):
                        i_target = "ppt/" + rel.attrib["Target"].replace("../", "")
                        if i_target in names:
                            slide_img_rels[rel.attrib["Id"]] = i_target

            s_errors: list[str] = []
            s_warnings: list[str] = []
            fg_boxes: list[dict[str, Any]] = []
            visual_elems: list[dict[str, Any]] = []
            total_visual_em = 0.0
            first_title = ""

            sp_tree = s_root.find(".//p:spTree", NS)
            if sp_tree is not None:
                for child in list(sp_tree):
                    tag = child.tag.split("}")[-1]
                    if tag == "sp":
                        nv = child.find("p:nvSpPr/p:cNvPr", NS)
                        name = nv.attrib.get("name", "Shape") if nv is not None else "Shape"
                        sp_pr = child.find("p:spPr", NS)
                        xfrm = sp_pr.find("a:xfrm", NS) if sp_pr is not None else None
                        box = parse_xfrm(xfrm) if xfrm is not None else None
                        if not box:
                            continue
                        fill = extract_fill(sp_pr)
                        texts = []
                        min_pt = 999.0
                        max_pt = 0.0
                        missing_ea = False
                        fg_color = "18181B"
                        for p_el in child.findall("p:txBody/a:p", NS):
                            line_parts = []
                            for r_el in p_el.findall("a:r", NS):
                                t_el = r_el.find("a:t", NS)
                                txt = t_el.text if t_el is not None and t_el.text else ""
                                line_parts.append(txt)
                                rpr = r_el.find("a:rPr", NS)
                                if rpr is not None:
                                    if "sz" in rpr.attrib:
                                        pt = int(rpr.attrib["sz"]) / 100.0
                                        min_pt = min(min_pt, pt)
                                        max_pt = max(max_pt, pt)
                                    clr = rpr.find("a:solidFill/a:srgbClr", NS)
                                    if clr is not None:
                                        fg_color = clr.attrib.get("val", fg_color)
                                    if has_cjk(txt) and rpr.find("a:ea", NS) is None:
                                        missing_ea = True
                            texts.append("".join(line_parts))
                        text = "\n".join(texts).strip()

                        # Bounds check
                        flagged = False
                        if (
                            box["x"] < -0.05
                            or box["y"] < -0.05
                            or box["x"] + box["w"] > slide_w + 0.05
                            or box["y"] + box["h"] > slide_h + 0.05
                        ):
                            s_errors.append(
                                f"[{name}] 超出画布边界 ({box['x']:.2f},{box['y']:.2f} {box['w']:.2f}x{box['h']:.2f}in)"
                            )
                            flagged = True

                        if text:
                            if not first_title and name in {"ActionTitle", "CoverTitle", "SectionTitle"}:
                                first_title = text
                            eff_pt = min_pt if min_pt < 999.0 else 14.0
                            is_meta_slot = name in {"FooterSource", "PageNumber", "Kicker"} or name.startswith("StageHdr")
                            if not is_meta_slot:
                                total_visual_em += visual_width_em(text)
                            if not is_meta_slot and eff_pt < 10.0:
                                s_warnings.append(f"[{name}] 字号过小 ({eff_pt:.1f}pt)")
                            if missing_ea:
                                s_warnings.append(f"[{name}] 中文内容缺少显式 <a:ea> 字体声明")
                            est_lines = estimate_lines(text, box["w"], max_pt or eff_pt)
                            needed_h = (est_lines * (max_pt or eff_pt) * 1.24) / 72.0
                            if needed_h > box["h"] * 1.15 and box["h"] > 0.35:
                                s_warnings.append(
                                    f"[{name}] 文字可能纵向溢出（估算需 {needed_h:.2f}in > 容器 {box['h']:.2f}in）"
                                )
                                flagged = True
                            fg_boxes.append({"name": name, "box": box})

                        visual_elems.append(
                            {
                                "kind": "text" if text else "rect",
                                "name": name,
                                "box": box,
                                "fill": fill,
                                "fg": fg_color,
                                "text": text,
                                "pt": max_pt if max_pt > 0 else 13.0,
                                "flagged": flagged,
                            }
                        )
                    elif tag in {"graphicFrame", "pic"}:
                        nv = child.find(f"p:nv{tag[0].upper()}{tag[1:]}Pr/p:cNvPr", NS)
                        name = nv.attrib.get("name", tag) if nv is not None else tag
                        xfrm = child.find("p:xfrm", NS) if tag == "graphicFrame" else child.find("p:spPr/a:xfrm", NS)
                        box = parse_xfrm(xfrm) if xfrm is not None else None
                        if not box:
                            continue
                        flagged = False
                        if (
                            box["x"] < -0.05
                            or box["y"] < -0.05
                            or box["x"] + box["w"] > slide_w + 0.05
                            or box["y"] + box["h"] > slide_h + 0.05
                        ):
                            s_errors.append(f"[{name}] 超出画布边界")
                            flagged = True
                        fg_boxes.append({"name": name, "box": box})
                        tbl_text = " ".join((t.text or "") for t in child.findall(".//a:t", NS)).strip()
                        total_visual_em += visual_width_em(tbl_text)
                        img_part = None
                        table_rows: list[list[tuple[str, str | None, str]]] = []
                        if tag == "pic":
                            blip = child.find("p:blipFill/a:blip", NS)
                            if blip is not None:
                                rid = blip.attrib.get(f"{{{NS['r']}}}embed", "")
                                img_part = slide_img_rels.get(rid)
                        elif tag == "graphicFrame":
                            for tr in child.findall(".//a:tbl/a:tr", NS):
                                row_cells = []
                                for tc in tr.findall("a:tc", NS):
                                    ctext = " ".join((t.text or "") for t in tc.findall(".//a:t", NS)).strip()
                                    cfill_el = tc.find("a:tcPr/a:solidFill/a:srgbClr", NS)
                                    cfill = cfill_el.attrib.get("val") if cfill_el is not None else "FFFFFF"
                                    cfg_el = tc.find(".//a:rPr/a:solidFill/a:srgbClr", NS)
                                    cfg = cfg_el.attrib.get("val") if cfg_el is not None else "18181B"
                                    row_cells.append((ctext, cfill, cfg))
                                if row_cells:
                                    table_rows.append(row_cells)
                        visual_elems.append(
                            {
                                "kind": tag,
                                "name": name,
                                "box": box,
                                "fill": "E2E8F0",
                                "fg": "0F172A",
                                "text": "" if (img_part or table_rows) else (tbl_text[:120] or f"[{name}]"),
                                "pt": 11.0,
                                "img_part": img_part,
                                "table_rows": table_rows,
                                "flagged": flagged,
                            }
                        )

            # Foreground-to-foreground overlap detection
            for i in range(len(fg_boxes)):
                for j in range(i + 1, len(fg_boxes)):
                    a, b = fg_boxes[i], fg_boxes[j]
                    if boxes_overlap(a["box"], b["box"], ratio=0.14):
                        s_errors.append(f"前景元素重叠：[{a['name']}] 与 [{b['name']}]")

            # Content density & generic title checks (skip slide 1 cover)
            if idx > 1:
                if total_visual_em > 260:
                    s_warnings.append(
                        f"页面信息密度偏高（约 {int(total_visual_em)} 等效中文字），建议精简上屏文字或移入演讲者备注"
                    )
                if first_title and first_title.strip().lower() in GENERIC_TITLES:
                    s_warnings.append(
                        f"标题「{first_title}」为空洞标签，请改为表达本页核心观点的结论式标题（Action Title）"
                    )
                if not notes_text:
                    s_warnings.append("缺少演讲者备注（speaker_notes）")

            errors.extend(f"Slide {idx}: {e}" for e in s_errors)
            warnings.extend(f"Slide {idx}: {w}" for w in s_warnings)
            per_slide.append(
                {
                    "slide": idx,
                    "title": first_title,
                    "visual_chars_em": round(total_visual_em, 1),
                    "has_notes": bool(notes_text),
                    "errors": s_errors,
                    "warnings": s_warnings,
                }
            )
            slides_visual.append(
                {
                    "slide": idx,
                    "w": slide_w,
                    "h": slide_h,
                    "bg": bg_hex,
                    "elements": visual_elems,
                    "has_error": bool(s_errors),
                }
            )

    # Optional spec-level pacing & evidence checks
    if spec_path and spec_path.is_file():
        spec = json.loads(spec_path.read_text(encoding="utf-8"))
        slides = spec.get("slides") or []
        prev_layout = ""
        for idx, s in enumerate(slides, start=1):
            layout = str(s.get("layout") or "")
            if layout not in {"cover", "section"} and layout == prev_layout:
                warnings.append(f"Slide {idx}: 与上一页重复使用版式 '{layout}'，建议调整视觉节奏")
            prev_layout = layout
            if layout in {"metric", "chart"}:
                ctx = str(
                    (s.get("chart") or {}).get("context")
                    or s.get("context")
                    or ""
                ).strip()
                if not ctx:
                    warnings.append(f"Slide {idx} ({layout}): 缺少测量口径/前提说明 (context)")
                if not s.get("citations") and not s.get("source_note"):
                    warnings.append(f"Slide {idx} ({layout}): 数据页缺少来源标注 (citations/source_note)")

    report = {
        "file": str(pptx_path),
        "slide_count": len(per_slide),
        "error_count": len(errors),
        "warning_count": len(warnings),
        "passed": len(errors) == 0,
        "errors": errors,
        "warnings": warnings,
        "slides": per_slide,
    }
    return report, slides_visual


def hex_to_rgb(value: str | None, fallback: tuple[int, int, int] = (240, 240, 240)) -> tuple[int, int, int]:
    if not value or len(value) != 6:
        return fallback
    try:
        return int(value[0:2], 16), int(value[2:4], 16), int(value[4:6], 16)
    except ValueError:
        return fallback


def find_cjk_font() -> str | None:
    candidates = [
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/STHeiti Medium.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/Library/Fonts/Arial Unicode.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/simsun.ttc",
    ]
    for path in candidates:
        if Path(path).is_file():
            return path
    return None


def render_contact_sheet(
    pptx_path: Path, slides_visual: list[dict[str, Any]], out_png: Path
) -> str:
    """Render a visual contact sheet (LibreOffice+pdftoppm if available, else Pillow layout preview)."""
    soffice = shutil.which("soffice") or shutil.which("libreoffice")
    pdftoppm = shutil.which("pdftoppm")
    from PIL import Image, ImageDraw, ImageFont  # type: ignore

    thumbs: list[Image.Image] = []
    mode = "pillow-layout-preview"

    if soffice and pdftoppm:
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            proc = subprocess.run(
                [soffice, "--headless", "--convert-to", "pdf", "--outdir", str(tdir), str(pptx_path)],
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            pdf_file = tdir / f"{pptx_path.stem}.pdf"
            if proc.returncode == 0 and pdf_file.is_file():
                p2 = subprocess.run(
                    [pdftoppm, "-png", "-r", "120", str(pdf_file), str(tdir / "slide")],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                )
                if p2.returncode == 0:
                    pngs = sorted(tdir.glob("slide-*.png"))
                    if pngs:
                        thumbs = [Image.open(p).convert("RGB").resize((640, 360)) for p in pngs]
                        mode = "libreoffice-rendered"

    if not thumbs:
        import io

        font_path = find_cjk_font()
        font_cache: dict[int, Any] = {}

        def get_font(px_sz: int) -> Any:
            if px_sz not in font_cache:
                try:
                    font_cache[px_sz] = (
                        ImageFont.truetype(font_path, px_sz) if font_path else ImageFont.load_default()
                    )
                except Exception:
                    font_cache[px_sz] = ImageFont.load_default()
            return font_cache[px_sz]

        def wrap_for_px(text: str, max_px: int, px_sz: int) -> list[str]:
            per_line_em = max(2.0, (max_px - 6) / max(6.0, px_sz))
            out_lines: list[str] = []
            for para in text.splitlines():
                if not para.strip():
                    continue
                cur = ""
                cur_w = 0.0
                for ch in para:
                    cw = visual_width_em(ch)
                    if cur and cur_w + cw > per_line_em:
                        out_lines.append(cur)
                        cur = ch
                        cur_w = cw
                    else:
                        cur += ch
                        cur_w += cw
                if cur:
                    out_lines.append(cur)
            return out_lines

        tw, th = 640, 360
        with zipfile.ZipFile(pptx_path, "r") as zf:
            for sv in slides_visual:
                img = Image.new("RGB", (tw, th), hex_to_rgb(sv["bg"], (250, 248, 245)))
                draw = ImageDraw.Draw(img)
                sx = tw / max(1.0, sv["w"])
                sy = th / max(1.0, sv["h"])
                for el in sv["elements"]:
                    b = el["box"]
                    x1, y1 = int(b["x"] * sx), int(b["y"] * sy)
                    x2, y2 = int((b["x"] + b["w"]) * sx), int((b["y"] + b["h"]) * sy)
                    if el.get("img_part"):
                        try:
                            pic = Image.open(io.BytesIO(zf.read(el["img_part"]))).convert("RGB")
                            pic = pic.resize((max(1, x2 - x1), max(1, y2 - y1)))
                            img.paste(pic, (x1, y1))
                        except Exception:
                            draw.rectangle([x1, y1, x2, y2], fill=(226, 232, 240))
                        continue
                    if el.get("table_rows"):
                        trows = el["table_rows"]
                        nrows = max(1, len(trows))
                        ncols = max(1, len(trows[0]))
                        rh = (y2 - y1) / nrows
                        cw = (x2 - x1) / ncols
                        f_tbl = get_font(8)
                        for ri, row in enumerate(trows):
                            for ci, (ctext, cfill, cfg) in enumerate(row):
                                cx1, cy1 = int(x1 + ci * cw), int(y1 + ri * rh)
                                cx2, cy2 = int(x1 + (ci + 1) * cw), int(y1 + (ri + 1) * rh)
                                draw.rectangle([cx1, cy1, cx2, cy2], fill=hex_to_rgb(cfill), outline=(203, 213, 225), width=1)
                                draw.text((cx1 + 4, cy1 + max(2, int((rh - 10) / 2))), ctext[:14], fill=hex_to_rgb(cfg), font=f_tbl)
                        continue
                    if el["fill"]:
                        draw.rectangle([x1, y1, x2, y2], fill=hex_to_rgb(el["fill"]))
                    if el["flagged"]:
                        draw.rectangle([x1, y1, x2, y2], outline=(220, 38, 38), width=2)
                    elif el["kind"] == "rect" and el["fill"] and (y2 - y1) > 12 and (x2 - x1) > 12:
                        draw.rectangle([x1, y1, x2, y2], outline=(215, 211, 204), width=1)
                    if el["text"]:
                        px_sz = max(7, min(20, int(el["pt"] * 0.66)))
                        font = get_font(px_sz)
                        wrapped = wrap_for_px(el["text"], max(20, x2 - x1), px_sz)
                        line_h = int(px_sz * 1.28)
                        cur_y = y1 + 3
                        for ln in wrapped:
                            if cur_y + px_sz > y2 + 2:
                                break
                            draw.text((x1 + 3, cur_y), ln, fill=hex_to_rgb(el["fg"], (24, 24, 27)), font=font)
                            cur_y += line_h
                draw.rectangle([0, 0, tw - 1, th - 1], outline=(220, 38, 38) if sv["has_error"] else (148, 163, 184), width=2)
                thumbs.append(img)

    cols = min(3, max(1, len(thumbs)))
    rows = math.ceil(len(thumbs) / cols)
    pad = 18
    sheet = Image.new("RGB", (cols * 640 + (cols + 1) * pad, rows * 360 + (rows + 1) * pad), (226, 232, 240))
    for i, thumb in enumerate(thumbs):
        r, c = divmod(i, cols)
        sheet.paste(thumb, (pad + c * (640 + pad), pad + r * (360 + pad)))
    out_png.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_png)
    return mode


def render_markdown(report: dict[str, Any]) -> str:
    lines = [
        "# PPTX 质量与排版审计报告",
        "",
        f"- 文件：`{report['file']}`",
        f"- 页数：{report['slide_count']}",
        f"- 严重错误（越界/重叠/OOXML损坏）：**{report['error_count']}**",
        f"- 优化建议（溢出风险/密度/标题/节奏/备注）：**{report['warning_count']}**",
        f"- 结论：**{'PASS' if report['passed'] else 'FAIL'}**",
        "",
    ]
    if report["errors"]:
        lines.append("## 必须修复的错误")
        for err in report["errors"]:
            lines.append(f"- {err}")
        lines.append("")
    if report["warnings"]:
        lines.append("## 建议优化项")
        for warn in report["warnings"]:
            lines.append(f"- {warn}")
        lines.append("")
    lines.extend(["## 逐页密度与备注概览", "", "| 页码 | 标题 | 上屏密度(等效中文字) | 备注 | 问题 |", "|---:|---|---:|---|---|"])
    for s in report["slides"]:
        issues = "; ".join(s["errors"] + s["warnings"]) or "OK"
        lines.append(f"| {s['slide']} | {s['title'] or '-'} | {s['visual_chars_em']} | {'有' if s['has_notes'] else '无'} | {issues} |")
    lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Audit a .pptx file for geometry, CJK overflow, and slide quality.")
    parser.add_argument("pptx", help="Path to .pptx file")
    parser.add_argument("--spec", help="Optional path to source deck-spec.json for pacing/evidence audit")
    parser.add_argument("--contact-sheet", help="Optional output path for visual contact-sheet PNG")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--output", help="Optional path to save markdown/json audit report")
    parser.add_argument("--strict", action="store_true", help="Exit 1 if any error exists")
    args = parser.parse_args(argv)

    try:
        report, visual = audit_pptx(Path(args.pptx), Path(args.spec) if args.spec else None)
    except Exception as exc:
        print(f"Error auditing PPTX: {exc}", file=sys.stderr)
        return 2

    if args.contact_sheet:
        try:
            mode = render_contact_sheet(Path(args.pptx), visual, Path(args.contact_sheet))
            report["contact_sheet"] = args.contact_sheet
            report["contact_sheet_mode"] = mode
        except Exception as exc:
            report["contact_sheet_error"] = str(exc)

    rendered = json.dumps(report, ensure_ascii=False, indent=2) if args.json else render_markdown(report)
    if args.output:
        Path(args.output).write_text(rendered, encoding="utf-8")
    else:
        print(rendered)

    if args.strict and not report["passed"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
