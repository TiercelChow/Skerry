#!/usr/bin/env python3
"""Deterministic coverage auditor for Skerry wiki compilation workspaces.

Reads `<workspace>/manifest.json` and verifies document coverage, character
coverage, unread items, and read documents that have not been linked to any
Wiki topic draft yet.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

VALID_STATUSES = {"read", "reused", "excluded", "unreadable", "pending"}
COVERED_STATUSES = {"read", "reused", "excluded", "unreadable"}


def load_manifest(path: Path) -> list[dict[str, Any]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, dict) and isinstance(data.get("documents"), list):
        return data["documents"]
    if isinstance(data, list):
        return data
    raise ValueError("manifest.json must be a list or an object with a 'documents' list")


def analyze_coverage(documents: list[dict[str, Any]]) -> dict[str, Any]:
    counts = {status: 0 for status in VALID_STATUSES}
    counts["invalid"] = 0
    total_chars = 0
    covered_chars = 0
    pending_docs: list[dict[str, Any]] = []
    unlinked_read_docs: list[dict[str, Any]] = []
    errors: list[str] = []
    seen_ids: set[str] = set()

    for idx, doc in enumerate(documents):
        if not isinstance(doc, dict):
            errors.append(f"Row {idx}: entry must be a JSON object")
            counts["invalid"] += 1
            continue
        doc_id = str(doc.get("document_id") or "").strip()
        rel_path = str(doc.get("relative_path") or "").strip()
        version_id = str(doc.get("version_id") or "").strip()
        status = str(doc.get("status") or "pending").strip().lower()
        chars = doc.get("total_chars")
        chars_int = int(chars) if isinstance(chars, int) and chars >= 0 else 0
        total_chars += chars_int

        label = rel_path or doc_id or f"row-{idx}"
        if not doc_id:
            errors.append(f"{label}: missing document_id")
        elif doc_id in seen_ids:
            errors.append(f"{label}: duplicate document_id '{doc_id}'")
        else:
            seen_ids.add(doc_id)

        if not version_id and status != "unreadable":
            errors.append(f"{label}: missing version_id")

        if status not in VALID_STATUSES:
            errors.append(f"{label}: invalid status '{status}'")
            counts["invalid"] += 1
            continue

        counts[status] += 1
        if status in COVERED_STATUSES:
            covered_chars += chars_int

        if status == "pending":
            pending_docs.append(
                {
                    "document_id": doc_id,
                    "relative_path": rel_path,
                    "version_id": version_id,
                    "total_chars": chars_int,
                }
            )
        elif status in {"excluded", "unreadable"} and not str(doc.get("reason") or "").strip():
            errors.append(f"{label}: status '{status}' requires a non-empty 'reason'")

        linked = doc.get("linked_topics")
        if status in {"read", "reused"} and (not isinstance(linked, list) or len(linked) == 0):
            unlinked_read_docs.append(
                {
                    "document_id": doc_id,
                    "relative_path": rel_path,
                    "status": status,
                }
            )

    total_docs = len(documents)
    covered_docs = sum(counts[s] for s in COVERED_STATUSES)
    doc_pct = round((covered_docs / total_docs * 100.0), 1) if total_docs else 100.0
    char_pct = round((covered_chars / total_chars * 100.0), 1) if total_chars else 100.0

    return {
        "total_documents": total_docs,
        "covered_documents": covered_docs,
        "document_coverage_pct": doc_pct,
        "total_chars": total_chars,
        "covered_chars": covered_chars,
        "char_coverage_pct": char_pct,
        "counts": counts,
        "pending_documents": pending_docs,
        "unlinked_read_documents": unlinked_read_docs,
        "errors": errors,
        "complete": total_docs > 0 and len(pending_docs) == 0 and len(errors) == 0,
    }


def render_markdown(report: dict[str, Any], documents: list[dict[str, Any]]) -> str:
    counts = report["counts"]
    lines = [
        "# 资料覆盖率检查报告",
        "",
        f"- 文档覆盖：**{report['covered_documents']} / {report['total_documents']}**（{report['document_coverage_pct']}%）",
        f"- 字符覆盖：**{report['covered_chars']} / {report['total_chars']}**（{report['char_coverage_pct']}%）",
        f"- 状态统计：已读 {counts['read']} · 复用 {counts['reused']} · 排除 {counts['excluded']} · 不可解析 {counts['unreadable']} · 待读 {counts['pending']}",
        f"- 整库覆盖判定：**{'已完成' if report['complete'] else '未完成（存在待读或异常项）'}**",
        "",
    ]

    if report["errors"]:
        lines.append("## 清单错误（必须修正）")
        for err in report["errors"]:
            lines.append(f"- {err}")
        lines.append("")

    if report["pending_documents"]:
        lines.append("## 待补读文档")
        for doc in report["pending_documents"]:
            lines.append(
                f"- `{doc['relative_path'] or doc['document_id']}` (id=`{doc['document_id']}`, version=`{doc['version_id']}`, chars={doc['total_chars']})"
            )
        lines.append("")

    if report["unlinked_read_documents"]:
        lines.append("## 已读但尚未关联任何主题的文档（请确认是否漏综合）")
        for doc in report["unlinked_read_documents"]:
            lines.append(
                f"- `{doc['relative_path'] or doc['document_id']}` ({doc['status']})"
            )
        lines.append("")

    lines.extend(
        [
            "## 逐文档覆盖明细",
            "",
            "| 文档路径 | 版本 ID | 状态 | 关联主题 | 备注 / 原因 |",
            "|---|---|---|---|---|",
        ]
    )
    for doc in documents:
        if not isinstance(doc, dict):
            continue
        rel = str(doc.get("relative_path") or doc.get("document_id") or "")
        ver = str(doc.get("version_id") or "")
        status = str(doc.get("status") or "pending")
        topics = ", ".join(str(t) for t in (doc.get("linked_topics") or []))
        reason = str(doc.get("reason") or "")
        lines.append(f"| `{rel}` | `{ver}` | {status} | {topics} | {reason} |")
    lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Audit Skerry wiki manifest coverage.")
    parser.add_argument("manifest", help="Path to manifest.json or workspace directory containing manifest.json")
    parser.add_argument("--format", choices=["markdown", "json"], default="markdown")
    parser.add_argument("--output", help="Optional output file path")
    parser.add_argument("--strict", action="store_true", help="Exit 1 if coverage is incomplete or manifest has errors")
    args = parser.parse_args(argv)

    target = Path(args.manifest)
    if target.is_dir():
        target = target / "manifest.json"
    if not target.is_file():
        print(f"Error: manifest file not found: {target}", file=sys.stderr)
        return 2

    try:
        documents = load_manifest(target)
        report = analyze_coverage(documents)
    except Exception as exc:
        print(f"Error parsing manifest: {exc}", file=sys.stderr)
        return 2

    rendered = (
        json.dumps(report, ensure_ascii=False, indent=2)
        if args.format == "json"
        else render_markdown(report, documents)
    )
    if args.output:
        Path(args.output).write_text(rendered, encoding="utf-8")
    else:
        print(rendered)

    if args.strict and not report["complete"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
