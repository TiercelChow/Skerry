#!/usr/bin/env python3
"""Deterministic citation and completeness auditor for Skerry research workspaces."""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

CIT_TOKEN_RE = re.compile(r"\[((?:S|E|R)\d+|\^\d+)\]")
NUM_CLAIM_RE = re.compile(
    r"(?:\d+(?:\.\d+)?\s*(?:%|％|倍|ms|us|ns|s|GB|MB|KB|TB|tokens?|TPS|QPS|x))"
)
LOCATOR_RE = re.compile(r"(version_id|source_version_id|span_id|source_span_id|https?://)", re.I)
REF_HEADING_RE = re.compile(
    r"^(?:参考(?:资料|文献|来源)?|来源(?:列表|清单)?|引用(?:列表|清单|来源)|references|sources)\b",
    re.I,
)


def strip_code_blocks(text: str) -> str:
    return re.sub(r"```[\s\S]*?```", "", text)


def split_sections(markdown: str) -> list[tuple[str, str]]:
    sections: list[tuple[str, str]] = []
    heading = "(开头摘要)"
    buf: list[str] = []
    for line in markdown.splitlines():
        if re.match(r"^#{1,3}\s+", line):
            if buf:
                sections.append((heading, "\n".join(buf)))
                buf = []
            heading = line.lstrip("#").strip()
        else:
            buf.append(line)
    if buf:
        sections.append((heading, "\n".join(buf)))
    return sections


def audit_research(workspace: Path) -> dict[str, Any]:
    required_files = ["00-brief.md", "01-plan.md", "02-matrix.md", "report.md"]
    missing_files = [name for name in required_files if not (workspace / name).is_file()]

    evidence_dir = workspace / "evidence"
    evidence_files = sorted(evidence_dir.glob("*.md")) if evidence_dir.is_dir() else []
    evidence_without_locators: list[str] = []
    defined_ids: set[str] = set()

    for path in evidence_files:
        text = path.read_text(encoding="utf-8")
        if not LOCATOR_RE.search(text):
            evidence_without_locators.append(path.name)
        for m in CIT_TOKEN_RE.finditer(text):
            defined_ids.add(m.group(1))

    report_path = workspace / "report.md"
    uncited_numeric_sections: list[dict[str, Any]] = []
    undefined_citations: list[str] = []
    report_citations: set[str] = set()
    report_chars = 0

    if report_path.is_file():
        raw_report = report_path.read_text(encoding="utf-8")
        report_chars = len(raw_report)
        clean = strip_code_blocks(raw_report)
        sections = split_sections(clean)

        ref_ids: set[str] = set()
        body_sections: list[tuple[str, str]] = []
        for heading, content in sections:
            if REF_HEADING_RE.search(heading.strip()):
                for m in CIT_TOKEN_RE.finditer(content):
                    ref_ids.add(m.group(1))
            else:
                body_sections.append((heading, content))

        known_ids = defined_ids | ref_ids
        for heading, content in body_sections:
            sec_cits = {m.group(1) for m in CIT_TOKEN_RE.finditer(content)}
            report_citations.update(sec_cits)
            nums = NUM_CLAIM_RE.findall(content)
            if nums and not sec_cits:
                uncited_numeric_sections.append(
                    {"heading": heading, "sample_numbers": nums[:5]}
                )

        if known_ids:
            undefined_citations = sorted(report_citations - known_ids)

    issues: list[str] = []
    if missing_files:
        issues.append(f"缺少标准研究工作文件：{', '.join(missing_files)}")
    if not evidence_files:
        issues.append("evidence/ 目录为空，缺少子代理或分轴取证记录")
    if evidence_without_locators:
        issues.append(
            f"以下证据包缺少可追溯定位坐标（version_id/span_id/URL）：{', '.join(evidence_without_locators)}"
        )
    if undefined_citations:
        issues.append(
            f"正文引用了未在参考文献或证据包中定义的编号：{', '.join(f'[{c}]' for c in undefined_citations)}"
        )
    if uncited_numeric_sections:
        for sec in uncited_numeric_sections:
            issues.append(
                f"章节「{sec['heading']}」包含量化表述（{', '.join(sec['sample_numbers'])}）但缺少行内引用"
            )
    if report_path.is_file() and not report_citations:
        issues.append("report.md 正文未检测到标准行内引用标记（如 [S1] / [E1]）")

    return {
        "workspace": str(workspace),
        "report_chars": report_chars,
        "evidence_packet_count": len(evidence_files),
        "citation_count": len(report_citations),
        "missing_files": missing_files,
        "evidence_without_locators": evidence_without_locators,
        "undefined_citations": undefined_citations,
        "uncited_numeric_sections": uncited_numeric_sections,
        "issues": issues,
        "passed": len(issues) == 0,
    }


def render_markdown(report: dict[str, Any]) -> str:
    lines = [
        "# 研究报告确定性审计清单",
        "",
        f"- 报告字数：{report['report_chars']}",
        f"- 证据包数量：{report['evidence_packet_count']}",
        f"- 正文去重引用数：{report['citation_count']}",
        f"- 确定性检查结论：**{'PASS' if report['passed'] else 'NEEDS REVISION'}**",
        "",
    ]
    if report["issues"]:
        lines.append("## 发现的问题（建议在交付前逐项处理）")
        for issue in report["issues"]:
            lines.append(f"- {issue}")
        lines.append("")
    else:
        lines.append("未发现缺失工作文件、无定义引用或无引用的量化章节。请继续完成语义与反证 Critic 审校。")
        lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description="Audit a Skerry research workspace.")
    parser.add_argument("workspace", help="Path to research/<topic-slug> directory")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--output", help="Optional output markdown/json file path")
    parser.add_argument("--strict", action="store_true", help="Exit 1 if issues exist")
    args = parser.parse_args(argv)

    workspace = Path(args.workspace)
    if not workspace.is_dir():
        print(f"Error: workspace not found: {workspace}", file=sys.stderr)
        return 2

    report = audit_research(workspace)
    rendered = (
        json.dumps(report, ensure_ascii=False, indent=2)
        if args.json
        else render_markdown(report)
    )
    if args.output:
        Path(args.output).write_text(rendered, encoding="utf-8")
    else:
        print(rendered)

    if args.strict and not report["passed"]:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
