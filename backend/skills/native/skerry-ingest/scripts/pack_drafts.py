#!/usr/bin/env python3
"""Deterministic validator and packer for Skerry Wiki topic drafts.

Converts human-readable Markdown drafts (with YAML frontmatter or sibling
`.meta.json`) + cached source spans into Skerry-compatible import JSON files:
  - Automatically computes exact Unicode codepoint `offset` and `length` from
    `quote` or (`quote_start`, `quote_end`) against `sources-cache/`.
  - Mirrors Skerry's import validation rules (title <= 120 chars, markdown <=
    12000 chars, 1..=12 sources, total source chars <= 20000, valid `[S<n>]`
    citations outside fenced code blocks / links / images).
  - Checks cross-topic links (`links` metadata & `[[wikilinks]]`) for broken
    targets and orphan pages.
  - Emits per-page import files in `<workspace>/imports/<slug>.json` (strictly
    matching Skerry's current `/topics/import` schema) plus an aggregate
    `<workspace>/import-bundle.json` and `<workspace>/pack-report.md`.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

MAX_TITLE_CHARS = 120
MAX_MARKDOWN_CHARS = 12_000
MAX_SOURCES_PER_PAGE = 24
MAX_SINGLE_SOURCE_CHARS = 12_000
MAX_TOTAL_SOURCE_CHARS = 20_000

WIKILINK_RE = re.compile(r"\[\[([^\]|#]+)(?:#[^\]|]+)?(?:\|[^\]]+)?\]\]")
CITATION_RE = re.compile(r"\[S(\d+)\]")


def strip_non_prose_for_citations(markdown: str) -> str:
    """Remove fenced code blocks, inline code, and markdown links/images.

    Mirrors `citation_numbers` in `backend/src/core/book_wiki/topic_pages.rs`.
    """
    out: list[str] = []
    in_fence = False
    fence_char = ""
    fence_len = 0
    for line in markdown.splitlines(keepends=True):
        stripped = line.lstrip()
        if not in_fence:
            match = re.match(r"^(`{3,}|~{3,})", stripped)
            if match:
                in_fence = True
                fence_char = match.group(1)[0]
                fence_len = len(match.group(1))
                continue
            out.append(line)
        else:
            if re.match(rf"^{re.escape(fence_char)}{{{fence_len},}}\s*$", stripped):
                in_fence = False
    text = "".join(out)
    # Remove inline code spans
    text = re.sub(r"`+[^`]*?`+", " ", text)
    # Remove images and links ![alt](url) or [label](url)
    text = re.sub(r"!?\[[^\]]*\]\([^)]*\)", " ", text)
    return text


def extract_citations(markdown: str) -> list[int]:
    prose = strip_non_prose_for_citations(markdown)
    return sorted({int(m.group(1)) for m in CITATION_RE.finditer(prose)})


def extract_wikilinks(markdown: str) -> list[str]:
    prose = strip_non_prose_for_citations(markdown)
    return sorted({m.group(1).strip() for m in WIKILINK_RE.finditer(prose) if m.group(1).strip()})


def parse_scalar(raw: str) -> Any:
    val = raw.strip()
    if not val or val in {"null", "~"}:
        return None
    if val == "true":
        return True
    if val == "false":
        return False
    if (val.startswith('"') and val.endswith('"')) or (val.startswith("'") and val.endswith("'")):
        if val.startswith('"'):
            try:
                return json.loads(val)
            except json.JSONDecodeError:
                return val[1:-1]
        return val[1:-1].replace("''", "'")
    if val.startswith("[") or val.startswith("{"):
        try:
            return json.loads(val)
        except json.JSONDecodeError:
            pass
    if re.fullmatch(r"-?\d+", val):
        return int(val)
    return val


def parse_simple_yaml(text: str) -> dict[str, Any]:
    """Minimal stdlib YAML subset parser supporting mappings and lists of scalars/dicts."""
    lines = [
        line.rstrip("\r\n")
        for line in text.splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
    result: dict[str, Any] = {}
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith(" "):
            raise ValueError(f"Unexpected indentation at frontmatter line: {line}")
        if ":" not in line:
            raise ValueError(f"Expected key: value at frontmatter line: {line}")
        key, rest = line.split(":", 1)
        key = key.strip()
        rest = rest.strip()
        if rest:
            result[key] = parse_scalar(rest)
            i += 1
            continue

        # Nested block (list or dict)
        i += 1
        items: list[Any] = []
        mapping: dict[str, Any] = {}
        block_mode: str | None = None
        while i < len(lines) and lines[i].startswith(" "):
            sub = lines[i]
            indent = len(sub) - len(sub.lstrip(" "))
            content = sub.strip()
            if content.startswith("- "):
                block_mode = "list"
                item_body = content[2:].strip()
                if ":" in item_body and not (
                    item_body.startswith('"') or item_body.startswith("'")
                ):
                    k2, v2 = item_body.split(":", 1)
                    entry: dict[str, Any] = {k2.strip(): parse_scalar(v2)}
                    i += 1
                    while i < len(lines):
                        nxt = lines[i]
                        nxt_indent = len(nxt) - len(nxt.lstrip(" "))
                        if nxt_indent <= indent:
                            break
                        if ":" in nxt.strip():
                            k3, v3 = nxt.strip().split(":", 1)
                            entry[k3.strip()] = parse_scalar(v3)
                        i += 1
                    items.append(entry)
                else:
                    items.append(parse_scalar(item_body))
                    i += 1
            else:
                if block_mode is None:
                    block_mode = "dict"
                if ":" in content:
                    k2, v2 = content.split(":", 1)
                    mapping[k2.strip()] = parse_scalar(v2)
                i += 1
        result[key] = items if block_mode == "list" else mapping if block_mode == "dict" else None
    return result


def split_frontmatter(text: str) -> tuple[dict[str, Any], str]:
    normalized = text.lstrip("\ufeff")
    if not normalized.startswith("---\n") and not normalized.startswith("---\r\n"):
        return {}, normalized.strip()
    lines = normalized.splitlines(keepends=True)
    end_idx = None
    for idx in range(1, len(lines)):
        if lines[idx].strip() == "---":
            end_idx = idx
            break
    if end_idx is None:
        raise ValueError("Unclosed YAML frontmatter (missing closing '---')")
    fm_text = "".join(lines[1:end_idx])
    body = "".join(lines[end_idx + 1 :]).strip()
    return parse_simple_yaml(fm_text), body


def load_sources_cache(cache_dir: Path) -> dict[tuple[str, str], dict[str, Any]]:
    """Index cached span contents by (span_id, version_id) and (span_id, '')."""
    chunks: dict[tuple[str, str], list[tuple[int, str, str]]] = {}
    if not cache_dir.is_dir():
        return {}

    def register(entry: dict[str, Any]) -> None:
        if isinstance(entry.get("structuredContent"), dict):
            entry = entry["structuredContent"]
        span = entry.get("span") if isinstance(entry.get("span"), dict) else entry
        span_id = str(span.get("span_id") or span.get("id") or "").strip()
        version_id = str(span.get("source_version_id") or span.get("version_id") or "").strip()
        doc_id = str(span.get("source_document_id") or span.get("document_id") or "").strip()
        content = span.get("content")
        offset_chars = span.get("offset_chars", 0)
        if not span_id or not isinstance(content, str):
            return
        off = int(offset_chars) if isinstance(offset_chars, int) and offset_chars >= 0 else 0
        chunks.setdefault((span_id, version_id), []).append((off, content, doc_id))

    for path in sorted(cache_dir.rglob("*.json")):
        try:
            payload = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            continue
        if isinstance(payload, dict):
            if isinstance(payload.get("spans"), list):
                for item in payload["spans"]:
                    if isinstance(item, dict):
                        register(item)
            else:
                register(payload)
        elif isinstance(payload, list):
            for item in payload:
                if isinstance(item, dict):
                    register(item)

    index: dict[tuple[str, str], dict[str, Any]] = {}
    for (span_id, version_id), parts in chunks.items():
        parts.sort(key=lambda item: item[0])
        base_offset = parts[0][0]
        merged = parts[0][1]
        doc_id = next((d for _, _, d in parts if d), "")
        for off, content, _ in parts[1:]:
            rel = off - base_offset
            if rel == len(merged):
                merged += content
            elif 0 <= rel < len(merged) and rel + len(content) > len(merged):
                merged = merged[:rel] + content
        record = {
            "span_id": span_id,
            "version_id": version_id,
            "document_id": doc_id,
            "content": merged,
            "base_offset": base_offset,
        }
        index[(span_id, version_id)] = record
        if version_id:
            index.setdefault((span_id, ""), record)
    return index


def resolve_source_range(
    source: dict[str, Any],
    cache: dict[tuple[str, str], dict[str, Any]],
) -> tuple[dict[str, Any] | None, str | None]:
    doc_id = str(source.get("document_id") or "").strip()
    span_id = str(source.get("span_id") or "").strip()
    version_id = str(source.get("version_id") or "").strip()

    cached = cache.get((span_id, version_id)) or cache.get((span_id, ""))
    if not doc_id and cached:
        doc_id = cached.get("document_id", "")

    if not doc_id or not span_id or not version_id:
        return None, "missing document_id, span_id, or version_id"

    offset = source.get("offset")
    length = source.get("length")
    quote = source.get("quote")
    quote_start = source.get("quote_start")
    quote_end = source.get("quote_end")

    if isinstance(quote, str) and quote:
        if not cached:
            return None, f"span '{span_id}' not found in sources-cache/ to resolve quote"
        content = cached["content"]
        pos = content.find(quote)
        if pos < 0:
            return None, f"quote not found verbatim in cached span '{span_id}'"
        offset = cached["base_offset"] + pos
        length = len(quote)
    elif isinstance(quote_start, str) and quote_start and isinstance(quote_end, str) and quote_end:
        if not cached:
            return None, f"span '{span_id}' not found in sources-cache/ to resolve quote_start/quote_end"
        content = cached["content"]
        start_pos = content.find(quote_start)
        if start_pos < 0:
            return None, f"quote_start not found in cached span '{span_id}'"
        end_pos = content.find(quote_end, start_pos + len(quote_start))
        if end_pos < 0:
            return None, f"quote_end not found after quote_start in cached span '{span_id}'"
        offset = cached["base_offset"] + start_pos
        length = (end_pos + len(quote_end)) - start_pos
    else:
        if offset is None:
            offset = 0
        if not isinstance(offset, int) or offset < 0:
            return None, "offset must be a non-negative integer"
        if not isinstance(length, int) or length <= 0:
            return None, "length must be a positive integer (or provide 'quote' with sources-cache/)"
        if cached and cached["base_offset"] == 0:
            span_len = len(cached["content"])
            if offset + length > span_len:
                return (
                    None,
                    f"offset ({offset}) + length ({length}) exceeds cached span length ({span_len})",
                )

    if length <= 0 or length > MAX_SINGLE_SOURCE_CHARS:
        return None, f"source length ({length}) must be within 1..{MAX_SINGLE_SOURCE_CHARS}"

    return (
        {
            "document_id": doc_id,
            "span_id": span_id,
            "version_id": version_id,
            "offset": offset,
            "length": length,
        },
        None,
    )


def pack_workspace(workspace: Path) -> dict[str, Any]:
    drafts_dir = workspace / "drafts"
    imports_dir = workspace / "imports"
    cache = load_sources_cache(workspace / "sources-cache")

    if not drafts_dir.is_dir():
        raise FileNotFoundError(f"drafts directory not found: {drafts_dir}")

    # Load optional existing catalog titles for link checking
    known_titles: set[str] = set()
    catalog_path = workspace / "catalog.json"
    if catalog_path.is_file():
        try:
            catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
            items = catalog.get("items", catalog) if isinstance(catalog, dict) else catalog
            if isinstance(items, list):
                for item in items:
                    if isinstance(item, dict) and item.get("title"):
                        known_titles.add(str(item["title"]).strip())
        except Exception:
            pass

    draft_files = sorted(
        p
        for p in drafts_dir.glob("*.md")
        if p.name.lower() not in {"index.md", "overview.md", "log.md"}
    )

    pages_report: list[dict[str, Any]] = []
    bundle_pages: list[dict[str, Any]] = []
    valid_imports: list[tuple[str, dict[str, Any]]] = []
    draft_titles: set[str] = set()

    parsed_drafts: list[tuple[Path, dict[str, Any], str]] = []
    for path in draft_files:
        raw = path.read_text(encoding="utf-8")
        meta, body = split_frontmatter(raw)
        sidecar = path.with_suffix(".meta.json")
        if sidecar.is_file():
            sidecar_meta = json.loads(sidecar.read_text(encoding="utf-8"))
            if isinstance(sidecar_meta, dict):
                meta.update(sidecar_meta)
        title = " ".join(str(meta.get("title") or "").split())
        if title:
            draft_titles.add(title)
        parsed_drafts.append((path, meta, body))

    all_titles = known_titles | draft_titles
    incoming_links: dict[str, int] = {title: 0 for title in draft_titles}
    outgoing_links: dict[str, list[str]] = {}

    for path, meta, body in parsed_drafts:
        slug = path.stem
        errors: list[str] = []
        warnings: list[str] = []

        title = " ".join(str(meta.get("title") or "").split())
        if not title:
            errors.append("missing title")
        elif len(title) > MAX_TITLE_CHARS:
            errors.append(f"title exceeds {MAX_TITLE_CHARS} chars ({len(title)})")

        markdown = body.strip()
        if not markdown:
            errors.append("markdown body is empty")
        elif len(markdown) > MAX_MARKDOWN_CHARS:
            errors.append(f"markdown exceeds {MAX_MARKDOWN_CHARS} chars ({len(markdown)})")

        page_id = str(meta.get("page_id") or "").strip() or None
        expected_revision_id = str(meta.get("expected_revision_id") or "").strip() or None
        if page_id and not expected_revision_id:
            errors.append("updating an existing page requires expected_revision_id")
        if expected_revision_id and not page_id:
            errors.append("expected_revision_id cannot be set without page_id")

        raw_sources = meta.get("sources")
        resolved_sources: list[dict[str, Any]] = []
        total_source_chars = 0
        if not isinstance(raw_sources, list) or len(raw_sources) == 0:
            errors.append("at least 1 source is required")
        else:
            if len(raw_sources) > MAX_SOURCES_PER_PAGE:
                errors.append(
                    f"too many sources ({len(raw_sources)}); Skerry allows at most {MAX_SOURCES_PER_PAGE} per page"
                )
            for idx, src in enumerate(raw_sources, start=1):
                if not isinstance(src, dict):
                    errors.append(f"source #{idx} must be an object")
                    continue
                resolved, err = resolve_source_range(src, cache)
                if err or resolved is None:
                    errors.append(f"source [S{idx}]: {err}")
                else:
                    total_source_chars += resolved["length"]
                    resolved_sources.append(resolved)

            if total_source_chars > MAX_TOTAL_SOURCE_CHARS:
                errors.append(
                    f"total source chars ({total_source_chars}) exceeds limit ({MAX_TOTAL_SOURCE_CHARS})"
                )

        cited = extract_citations(markdown)
        if not cited:
            errors.append("markdown has no inline [S<n>] citation")
        else:
            max_idx = len(raw_sources) if isinstance(raw_sources, list) else 0
            invalid_nums = [n for n in cited if n == 0 or n > max_idx]
            if invalid_nums:
                errors.append(
                    f"out-of-range citations: {', '.join(f'[S{n}]' for n in invalid_nums)} (declared {max_idx})"
                )
            unused = [i for i in range(1, max_idx + 1) if i not in cited]
            if unused:
                warnings.append(
                    f"declared but uncited sources: {', '.join(f'[S{n}]' for n in unused)}"
                )

        # Link extraction (structured links + [[wikilinks]])
        declared_links = meta.get("links") if isinstance(meta.get("links"), list) else []
        targets: list[str] = []
        structured_links: list[dict[str, Any]] = []
        for link in declared_links:
            if isinstance(link, dict) and link.get("target"):
                t = str(link["target"]).strip()
                targets.append(t)
                structured_links.append(
                    {
                        "target": t,
                        "relation": str(link.get("relation") or "related").strip(),
                        "reason": str(link.get("reason") or "").strip(),
                    }
                )
            elif isinstance(link, str) and link.strip():
                t = link.strip()
                targets.append(t)
                structured_links.append({"target": t, "relation": "related", "reason": ""})

        for wl in extract_wikilinks(markdown):
            if wl not in targets:
                targets.append(wl)

        for target in targets:
            if target == title:
                continue
            if target not in all_titles:
                warnings.append(f"unresolved cross-link target: '{target}'")
            elif target in incoming_links:
                incoming_links[target] += 1

        if title:
            outgoing_links[title] = [t for t in targets if t != title]

        import_links: list[dict[str, str]] = []
        seen_link_targets: set[str] = set()
        for link in structured_links:
            target = link["target"]
            if target == title or target in seen_link_targets:
                continue
            seen_link_targets.add(target)
            reason = link["reason"] or link["relation"]
            import_links.append({"target_title": target, "reason": reason})
        for wl in extract_wikilinks(markdown):
            if wl == title or wl in seen_link_targets or wl not in all_titles:
                continue
            seen_link_targets.add(wl)
            import_links.append({"target_title": wl, "reason": "正文交叉引用"})

        import_payload: dict[str, Any] = {
            "title": title,
            "markdown": markdown,
            "sources": resolved_sources,
        }
        if import_links:
            import_payload["links"] = import_links
        if page_id and expected_revision_id:
            import_payload["page_id"] = page_id
            import_payload["expected_revision_id"] = expected_revision_id

        ok = len(errors) == 0
        if ok:
            valid_imports.append((slug, import_payload))

        bundle_pages.append(
            {
                "slug": slug,
                "category": str(meta.get("category") or "concept").strip(),
                "aliases": meta.get("aliases") if isinstance(meta.get("aliases"), list) else [],
                "links": structured_links,
                "import_payload": import_payload,
                "valid": ok,
                "errors": errors,
                "warnings": warnings,
            }
        )
        pages_report.append(
            {
                "slug": slug,
                "file": path.name,
                "title": title,
                "chars": len(markdown),
                "source_count": len(resolved_sources),
                "total_source_chars": total_source_chars,
                "valid": ok,
                "errors": errors,
                "warnings": warnings,
            }
        )

    orphan_titles = [
        title
        for title in sorted(draft_titles)
        if len(draft_titles) > 1
        and incoming_links.get(title, 0) == 0
        and len(outgoing_links.get(title, [])) == 0
    ]

    imports_dir.mkdir(parents=True, exist_ok=True)
    for slug, payload in valid_imports:
        (imports_dir / f"{slug}.json").write_text(
            json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )

    overview_path = drafts_dir / "overview.md"
    overview_text = overview_path.read_text(encoding="utf-8").strip() if overview_path.is_file() else ""

    # Directly compatible with POST /v1/knowledge/bases/{base_id}/topics/import-batch
    batch_import_payload: dict[str, Any] = {
        "pages": [payload for _, payload in valid_imports],
    }
    if overview_text:
        batch_import_payload["overview"] = overview_text
    (workspace / "import-bundle.json").write_text(
        json.dumps(batch_import_payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (workspace / "pack-summary.json").write_text(
        json.dumps(
            {
                "schema_version": 1,
                "total_pages": len(pages_report),
                "valid_pages": len(valid_imports),
                "failed_pages": len(pages_report) - len(valid_imports),
                "orphan_titles": orphan_titles,
                "pages": bundle_pages,
            },
            ensure_ascii=False,
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )

    report_lines = [
        "# Wiki 草稿校验与打包报告",
        "",
        f"- 草稿总数：{len(pages_report)}",
        f"- 通过校验（已输出至 `imports/*.json`）：**{len(valid_imports)}**",
        f"- 校验失败：**{len(pages_report) - len(valid_imports)}**",
        "",
    ]
    if orphan_titles:
        report_lines.append("## 孤立草稿（无入链且无出链，建议补充交叉链接）")
        for title in orphan_titles:
            report_lines.append(f"- {title}")
        report_lines.append("")

    report_lines.extend(
        [
            "## 逐页检查结果",
            "",
            "| 文件 | 标题 | 字数 | 来源数 / 总字符 | 状态 | 诊断 |",
            "|---|---|---:|---:|---|---|",
        ]
    )
    for item in pages_report:
        status = "PASS" if item["valid"] else "FAIL"
        notes = "; ".join(
            [f"ERR: {e}" for e in item["errors"]] + [f"WARN: {w}" for w in item["warnings"]]
        )
        report_lines.append(
            f"| `{item['file']}` | {item['title'] or '(无标题)'} | {item['chars']} | "
            f"{item['source_count']} / {item['total_source_chars']} | {status} | {notes or 'OK'} |"
        )
    report_lines.append("")
    (workspace / "pack-report.md").write_text("\n".join(report_lines), encoding="utf-8")

    return {
        "total_pages": len(pages_report),
        "valid_pages": len(valid_imports),
        "failed_pages": len(pages_report) - len(valid_imports),
        "orphan_titles": orphan_titles,
        "pages": pages_report,
    }


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Validate and pack Skerry Wiki drafts.")
    parser.add_argument("workspace", help="Path to wiki-work/<base_id> directory")
    parser.add_argument("--json", action="store_true", help="Print JSON summary to stdout")
    parser.add_argument("--strict", action="store_true", help="Exit 1 if any draft fails validation")
    args = parser.parse_args(argv)

    workspace = Path(args.workspace)
    try:
        summary = pack_workspace(workspace)
    except Exception as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2))
    else:
        print((workspace / "pack-report.md").read_text(encoding="utf-8"))

    if args.strict and (summary["failed_pages"] > 0 or summary["total_pages"] == 0):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
