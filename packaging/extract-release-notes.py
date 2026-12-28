#!/usr/bin/env python3
"""Extract a version section from CHANGELOG.md and render GitHub Release notes."""

from __future__ import annotations

import re
import sys
from pathlib import Path


def extract_version_section(changelog_text: str, version: str) -> str | None:
    """Return the markdown body under `## [<version>] ...` up to the next `## ` heading."""
    pattern = re.compile(
        rf"^##\s+\[{re.escape(version)}\][^\n]*\n(.*?)(?=^##\s+\[|\Z)",
        re.MULTILINE | re.DOTALL,
    )
    match = pattern.search(changelog_text)
    if not match:
        return None
    body = match.group(1).strip()
    return body or None


def build_release_notes(tag: str, changelog_text: str) -> str:
    version = tag.lstrip("v")
    section = extract_version_section(changelog_text, version)
    if not section:
        section = f"Skerry {tag} 正式发布。完整变更记录请查看 [CHANGELOG.md](https://github.com/TiercelChow/Skerry/blob/main/CHANGELOG.md)。"

    return f"""{section}

---

### 📦 下载与安装指南

| 平台 | 推荐安装包 | 说明 |
| --- | --- | --- |
| **macOS（Apple Silicon M1–M4）** | `Skerry-{version}-macos-arm64.dmg` | 打开 DMG 并将 `Skerry.app` 拖入「应用程序」 |
| **macOS（Intel）** | `Skerry-{version}-macos-x64.dmg` | 打开 DMG 并将 `Skerry.app` 拖入「应用程序」 |
| **Windows（x64 安装版，推荐）** | `Skerry-{version}-windows-x64-setup.exe` | 免管理员权限，自动创建开始菜单与桌面快捷方式 |
| **Windows（x64 绿色便携版）** | `Skerry-{version}-windows-x64.zip` | 解压即用，双击 `Skerry.exe` 启动 |
| **Linux（Debian / Ubuntu amd64）** | `skerry_{version}_amd64.deb` | `sudo dpkg -i skerry_{version}_amd64.deb` |
| **Linux（通用 amd64 压缩包）** | `Skerry-{version}-linux-amd64.tar.gz` | 解压后运行 `./skerry-desktop` |
| **命令行独立版（CLI / 无头模式）** | `Skerry-{version}-cli-*.tar.gz` / `.zip` | 仅包含 `skerry` CLI 单文件 |

> **macOS 首次打开提示**：若未签名应用触发系统拦截，可执行：
> ```bash
> xattr -dr com.apple.quarantine /Applications/Skerry.app
> ```
>
> **Windows SmartScreen 提示**：首次运行如弹出未知发布者提示，点击「更多信息」→「仍要运行」即可。

### 🔒 完整性校验（SHA-256）

下载对应安装包与 `SHA256SUMS.txt` 到同一目录后执行：

```bash
# macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing

# Linux
sha256sum -c --ignore-missing SHA256SUMS.txt
```

### 🔗 相关链接

- 产品官网与在线交互沙盒：https://tiercelchow.github.io/Skerry/
- 完整使用手册：https://tiercelchow.github.io/Skerry/manual/
- 完整变更日志：[CHANGELOG.md](https://github.com/TiercelChow/Skerry/blob/main/CHANGELOG.md)
"""


def main(argv: list[str]) -> int:
    if len(argv) != 4:
        print(f"Usage: {argv[0]} <tag> <changelog_path> <output_path>", file=sys.stderr)
        return 2

    tag, changelog_path, output_path = argv[1], Path(argv[2]), Path(argv[3])
    changelog_text = changelog_path.read_text(encoding="utf-8")
    notes = build_release_notes(tag, changelog_text)
    Path(output_path).write_text(notes, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
