#!/usr/bin/env python3
"""Deterministic structural and graph health linter for a Skerry Wiki snapshot.

Expected workspace layout (`lint-work/<base_id>/`):
  - `catalog.json`: output of `knowledge_get_context` (or `{"items": [...]}`)
  - `sources.json`: output of `knowledge_list_sources` (or `{"items": [...]}`)
  - `pages/*.json`: outputs of `knowledge_get_page` for published pages
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

OVERSIZE_CHARS = 8_000
THIN_CHARS = 250
WIKILINK_RE = re.compile(r"\[\[([^\]|#]+)(?:#[^\]|]+)?(?:\|[^\]]+)?\]\]")


def normalize_title(title: str) -> str:
    return re.sub(r"[\s\-_·•:：/\\()（）]+", "", title.strip().lower())


def load_items(path: Path, nested_key: str | None = None) -> list[dict[str, Any]]:
    if not path.is_file():
        return []
    raw = json.loads(path.read_text(encoding="utf-8"))
    if nested_key and isinstance(raw, dict) and isinstance(raw.get(nested_key), dict):
        raw = raw[nested_key]
    if isinstance(raw, dict) and isinstance(raw.get("items"), list):
        return [x for x in raw["items"] if isinstance(x, dict)]
    if isinstance(raw, list):
        return [x for x in raw if isinstance(x, dict)]
    return []


def lint_workspace(workspace: Path) -> dict[str, Any]:
    catalog = load_items(workspace / "catalog.json", nested_key="catalog")
    sources = load_items(workspace / "sources.json")
    pages_dir = workspace / "pages"
    pages: list[dict[str, Any]] = []
    if pages_dir.is_dir():
        for path in sorted(pages_dir.glob("*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                if isinstance(data, dict):
                    pages.append(data)
            except Exception:
                continue

    # Map current sources
    current_versions: dict[str, str] = {}
    source_paths: dict[str, str] = {}
    for src in sources:
        doc_id = str(src.get("id") or src.get("document_id") or "").strip()
        ver = str(src.get("current_version_id") or src.get("version_id") or "").strip()
        rel = str(src.get("relative_path") or src.get("title") or doc_id).strip()
        if doc_id:
            current_versions[doc_id] = ver
            source_paths[doc_id] = rel

    # Map pages
    page_by_id: dict[str, dict[str, Any]] = {}
    title_to_ids: dict[str, list[str]] = defaultdict(list)
    norm_title_to_pages: dict[str, list[tuple[str, str]]] = defaultdict(list)

    for item in catalog:
        pid = str(item.get("id") or item.get("page_id") or "").strip()
        title = str(item.get("title") or "").strip()
        if pid:
            page_by_id[pid] = {"id": pid, "title": title, "needs_review": bool(item.get("needs_review"))}
        if title:
            title_to_ids[title].append(pid or title)
            norm_title_to_pages[normalize_title(title)].append((pid, title))

    for page in pages:
        pid = str(page.get("id") or page.get("page_id") or "").strip()
        title = str(page.get("title") or "").strip()
        if pid and pid not in page_by_id:
            page_by_id[pid] = {"id": pid, "title": title, "needs_review": bool(page.get("needs_review"))}
            if title:
                title_to_ids[title].append(pid)
                norm_title_to_pages[normalize_title(title)].append((pid, title))

    incoming: Counter[str] = Counter()
    outgoing: dict[str, set[str]] = defaultdict(set)
    cited_doc_ids: set[str] = set()
    missing_link_mentions: Counter[str] = Counter()

    stale_pages: list[dict[str, Any]] = []
    broken_links: list[dict[str, Any]] = []
    oversized_pages: list[dict[str, Any]] = []
    thin_pages: list[dict[str, Any]] = []
    uncited_pages: list[dict[str, Any]] = []

    for page in pages:
        pid = str(page.get("id") or page.get("page_id") or "").strip()
        title = str(page.get("title") or pid).strip()
        body = str(page.get("content_md") or page.get("markdown") or "")
        total_chars = int(page.get("total_chars") or len(body))

        if total_chars > OVERSIZE_CHARS:
            oversized_pages.append({"page_id": pid, "title": title, "chars": total_chars})
        elif 0 < total_chars < THIN_CHARS:
            thin_pages.append({"page_id": pid, "title": title, "chars": total_chars})

        raw_sources = page.get("sources")
        src_items = (
            raw_sources.get("items", [])
            if isinstance(raw_sources, dict)
            else raw_sources if isinstance(raw_sources, list) else []
        )
        if not src_items:
            uncited_pages.append({"page_id": pid, "title": title})

        stale_reasons: list[str] = []
        if page.get("needs_review") or page_by_id.get(pid, {}).get("needs_review"):
            stale_reasons.append("marked needs_review")
        for src in src_items:
            if not isinstance(src, dict):
                continue
            doc_id = str(src.get("document_id") or src.get("source_document_id") or "").strip()
            ver = str(src.get("version_id") or src.get("source_version_id") or "").strip()
            if doc_id:
                cited_doc_ids.add(doc_id)
                cur = current_versions.get(doc_id)
                if cur is not None and ver and cur != ver:
                    stale_reasons.append(f"{source_paths.get(doc_id, doc_id)} version {ver} != {cur}")
        if stale_reasons:
            stale_pages.append({"page_id": pid, "title": title, "reasons": sorted(set(stale_reasons))})

        raw_rels = page.get("relations")
        rel_items = (
            raw_rels.get("items", [])
            if isinstance(raw_rels, dict)
            else raw_rels if isinstance(raw_rels, list) else []
        )
        for rel in rel_items:
            if not isinstance(rel, dict):
                continue
            target_id = str(rel.get("page_id") or rel.get("related_entry_id") or "").strip()
            target_title = str(rel.get("title") or target_id).strip()
            if target_id and target_id in page_by_id:
                if target_id != pid:
                    outgoing[pid].add(target_id)
                    incoming[target_id] += 1
            elif target_id:
                broken_links.append(
                    {"page_id": pid, "title": title, "target": target_title, "target_id": target_id}
                )

        for target_title in set(m.group(1).strip() for m in WIKILINK_RE.finditer(body)):
            matched = title_to_ids.get(target_title)
            if matched:
                for tid in matched:
                    if tid != pid:
                        outgoing[pid].add(tid)
                        incoming[tid] += 1
            else:
                missing_link_mentions[target_title] += 1

    orphan_pages = [
        {"page_id": pid, "title": info["title"]}
        for pid, info in sorted(page_by_id.items())
        if len(page_by_id) > 1 and incoming[pid] == 0
    ]

    duplicate_titles = [
        {"normalized": norm, "pages": items}
        for norm, items in sorted(norm_title_to_pages.items())
        if norm and len(items) > 1
    ]

    uncovered_sources = [
        {"document_id": doc_id, "relative_path": rel}
        for doc_id, rel in sorted(source_paths.items())
        if doc_id not in cited_doc_ids
    ]

    missing_concepts = [
        {"concept": concept, "mentions": count}
        for concept, count in missing_link_mentions.most_common(20)
        if count >= 2
    ]

    return {
        "catalog_pages": len(page_by_id),
        "inspected_pages": len(pages),
        "source_documents": len(current_versions),
        "stale_pages": stale_pages,
        "broken_links": broken_links,
        "orphan_pages": orphan_pages,
        "oversized_pages": oversized_pages,
        "thin_pages": thin_pages,
        "uncited_pages": uncited_pages,
        "duplicate_titles": duplicate_titles,
        "uncovered_sources": uncovered_sources,
        "missing_concepts": missing_concepts,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines = [
        "# Wiki 结构与图谱体检报告（确定性检查）",
        "",
        f"- 目录主题数：{report['catalog_pages']}（本次读取详页 {report['inspected_pages']} 篇）",
        f"- 当前来源文档数：{report['source_documents']}（未被任何已读主题引用的文档：{len(report['uncovered_sources'])} 篇）",
        "",
    ]

    def add_section(heading: str, rows: list[str]) -> None:
        if not rows:
            return
        lines.append(f"## {heading}（{len(rows)}）")
        lines.extend(rows)
        lines.append("")

    add_section(
        "高优先级：来源陈旧或待复核页面",
        [f"- **{p['title']}** (`{p['page_id']}`)：{'; '.join(p['reasons'])}" for p in report["stale_pages"]],
    )
    add_section(
        "高优先级：缺少原文来源的页面",
        [f"- **{p['title']}** (`{p['page_id']}`)" for p in report["uncited_pages"]],
    )
    add_section(
        "中优先级：断链",
        [f"- **{b['title']}** → 缺失目标 `{b['target']}` (`{b['target_id']}`)" for b in report["broken_links"]],
    )
    add_section(
        "中优先级：疑似重复标题",
        [
            f"- 归一名 `{d['normalized']}`：" + ", ".join(f"{t} (`{pid}`)" for pid, t in d["pages"])
            for d in report["duplicate_titles"]
        ],
    )
    add_section(
        "中优先级：高频提及但尚未建页的概念",
        [f"- `{c['concept']}`（被引用 {c['mentions']} 次）" for c in report["missing_concepts"]],
    )
    add_section(
        "中优先级：未被主题覆盖的来源文档",
        [f"- `{s['relative_path']}` (`{s['document_id']}`)" for s in report["uncovered_sources"]],
    )
    add_section(
        "低优先级：孤立页面（零入链）",
        [f"- **{p['title']}** (`{p['page_id']}`)" for p in report["orphan_pages"]],
    )
    add_section(
        "低优先级：过长页面（建议拆分）",
        [f"- **{p['title']}** (`{p['page_id']}`)：{p['chars']} 字符" for p in report["oversized_pages"]],
    )
    add_section(
        "低优先级：过薄页面（建议扩充或合并）",
        [f"- **{p['title']}** (`{p['page_id']}`)：{p['chars']} 字符" for p in report["thin_pages"]],
    )

    if len(lines) <= 5:
        lines.append("当前检查范围内未发现确定性结构问题。")
        lines.append("")

    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Run deterministic structural lint on a Skerry Wiki snapshot.")
    parser.add_argument("workspace", help="Path to lint-work/<base_id> directory")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--output", help="Optional output file path")
    args = parser.parse_args(argv)

    workspace = Path(args.workspace)
    if not workspace.is_dir():
        print(f"Error: workspace directory not found: {workspace}", file=sys.stderr)
        return 2

    report = lint_workspace(workspace)
    rendered = (
        json.dumps(report, ensure_ascii=False, indent=2)
        if args.json
        else render_markdown(report)
    )
    if args.output:
        Path(args.output).write_text(rendered, encoding="utf-8")
    else:
        print(rendered)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
