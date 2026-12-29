<div align="center">

<img src="frontend/public/skerry-icon-512.png" alt="Skerry" width="96" height="96" />

# Skerry

**Your private sanctuary of clarity.**

[![Release](https://img.shields.io/github/v/release/TiercelChow/Skerry?display_name=tag&style=flat-square)](https://github.com/TiercelChow/Skerry/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/TiercelChow/Skerry/ci.yml?branch=main&label=CI&style=flat-square)](https://github.com/TiercelChow/Skerry/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Linux-555?style=flat-square)](https://github.com/TiercelChow/Skerry/releases)

面向个人深度思考与知识沉淀的本地优先工作台。  
一个单二进制 Rust 服务 + 轻量原生系统托盘，把 **阅境轩（Markdown / PDF / EPUB）**、**时光机**、**任务中枢**、**代码仓** 与 **每书独立 LLM Wiki（原生 `dsh` + 只读知识 MCP + 5 大文件式 Skills）** 融为一体。

[下载 v1.0.0 安装包](https://github.com/TiercelChow/Skerry/releases/latest) · [产品官网](https://tiercelchow.github.io/Skerry/) · [在线交互沙盒](https://tiercelchow.github.io/Skerry/demo/) · [使用手册](https://tiercelchow.github.io/Skerry/manual/) · [LLM Wiki 架构](https://tiercelchow.github.io/Skerry/llm-wiki/) · [问题反馈](https://github.com/TiercelChow/Skerry/issues)

</div>

---

## 为什么做 Skerry

大多数知识工具要么强绑定云端账号，要么要求你把原始文档迁进私有格式；而很多 AI 知识助手又在服务端硬编码黑盒 Agent 循环，导致问答难以核对、知识库日渐漂移。

Skerry 选择更清晰的分工与本地边界：

- **基础能力独立、零模型依赖**：阅境轩、时光机、任务中枢、代码仓全部离线本地运行，不需要 Obsidian，不需要配置任何 API Key，不需要 Docker。
- **原文只读，数据归己**：书籍原文保留在你电脑上的原始路径，不被迁移或改写；结构化知识、阅读进度、书签、小记与任务保存在本机 SQLite（默认 `~/.skerry/skerry.db`）。
- **开箱即安全**：默认仅监听本机回环地址 `127.0.0.1:9876`，收紧跨站 CORS 防护；需要手机/平板在受信任局域网访问时，在桌面托盘一键开启即可。
- **原生执行 + 显式审核**：书籍知识工作流采用 **原生 `dsh` Web Host + 独立只读知识 MCP + 文件式 Skills** 架构——对话、模型配置、子代理与工具执行留在原生 `dsh`，Skerry 专注知识资产、版本化引用、批量草稿校验与人工审核发布。

---

## 核心功能

### 1. 阅境轩（Reader）
- **多格式本地书架**：直接登记本地 **Markdown 文件夹**、单个 **PDF** 或 **EPUB**，无需迁移原文；内置可视化本地目录选择器。
- **富文本与技术阅读**：支持 CommonMark / GFM、表格、代码高亮、行内与块级 KaTeX 数学公式、含公式的 Mermaid 图表（支持放大拖拽查看）、Obsidian 风格链接与 Callout、H1–H6 实时目录。
- **进度同步与书签笔记**：按文件分别记录 Markdown 滚动位置、PDF 页码（虚拟化按需渲染）与 EPUB 阅读进度，同步至服务端 SQLite（浏览器 `localStorage` 作为即时缓存）；支持在 Markdown / PDF / EPUB 中添加书签、划词工具栏与阅读笔记并一键定位。
- **沉浸与多端体验**：支持沉浸全屏、目录内文件名快速搜索，以及桌面与手机响应式阅读界面。

### 2. 书籍知识库 & 原生 `dsh` 工作台（LLM Wiki）
为阅境轩中的 Markdown 文件夹建立 **每书独立知识库**，将阅读转化为可浏览、可溯源、可维护的主题 Wiki 与研究交付：

- **独立只读知识 MCP（`/v1/mcp/knowledge`）**：基于 Streamable HTTP，持久授权、不绑定单次 Run，支持 Skerry 工作台或外部 `dsh` 直接接入，提供 6 个显式范围与版本校验工具：
  - `knowledge_list_bases`：列出已授权知识库。
  - `knowledge_get_context`：读取知识库 `overview` 概览、配置文档、主题目录与双向关系（`outgoing_links` / `incoming_link_count`）。
  - `knowledge_search`：精度优先的 SQLite FTS5 检索（`AND` 优先 + 标题加权 + `OR` 回填），支持按 `kinds`、`document_id`、`path_prefix` 过滤。
  - `knowledge_get_page`：分页读取主题正文、版本化引用与关联页面。
  - `knowledge_list_sources`：列出原书文档、分段标识与可选大纲（`include_outline=true` 返回字符统计与标题骨架）。
  - `knowledge_read_source`：支持单次最高 `12,000` 字符窗口读取指定版本原文与相邻片段。
- **5 大内置文件式 Native Skills（`~/.skerry/skills/`）**：真实目录管理，支持 ZIP 导入/导出、在线编辑与版本回滚，配套零第三方依赖的确定性 Python 工具脚本：
  - **`skerry-ingest`（知识编译）**：按语料规模自动分级（`≤ 50k` 字符单代理顺序编译；`> 50k` 字符自动调度多子代理 Map-Reduce 并行编译），配套 `scripts/check_coverage.py`（覆盖率核验）与 `scripts/pack_drafts.py`（从缓存原文自动计算 Unicode `offset`/`length`、校验引用与链接并打包批量导入 JSON）。
  - **`skerry-knowledge`（知识问答）**：Fast / Deep 问答分流，遵循「目录优先 → 关系跳转 → 原文核验」三段检索漏斗；工作台支持将经核验的高价值问答结论一键 **沉淀回 Wiki 草稿（File-Back）**。
  - **`skerry-research`（深度研究）**：四阶段工作区协议（`00-brief.md` → STORM 多视角并行取证 `evidence/` → 论点-证据矩阵与大纲锁定 `02-matrix.md` → 分节撰写 `report.md` 与 Critic 审校），配套 `scripts/audit_report.py` 自动化核查引用与结构。
  - **`skerry-lint`（知识库体检）**：借鉴 Karpathy LLM Wiki 理念，通过 `scripts/lint_wiki.py` 与评分标准排查孤岛页面、失效链接、过期来源与覆盖盲区。
  - **`skerry-presentation`（原生 PPTX 生成）**：四阶段故事板优先协议，内置零依赖纯 Python OOXML 编译器 `scripts/build_deck.py`（14 种专业版式原型、4 套主题、中英文双字体排印、原生表格/图表/演讲者备注/图片嵌入）与几何/溢出自检脚本 `scripts/audit_deck.py`，输出真正可编辑的高质量 `.pptx`。
- **显式草稿导入与人工审核闸门**：支持单页导入（`POST /v1/knowledge/bases/:base_id/topics/import`）与批量导入（`POST /v1/knowledge/bases/:base_id/topics/import-batch`，单批最多 60 页并可同步更新 `overview.md`），支持 `quote` / `quote_start`+`quote_end` 服务端原文锚定解析、单页最多 24 条来源引用、结构化主题链接持久化，以及批量审核发布（`POST /v1/knowledge/bases/:base_id/topics/publish-drafts`）。
- **历史成果只读归档**：完整保留历史研究报告、引用与文件下载。

### 3. 时光机（Timeline）
- **轻量图文流**：按时间倒序记录灵感与碎片笔记，支持 Markdown 正文、标签与单条最多 9 张图片（支持剪贴板直接粘贴，单图最大 20 MB，支持 PNG / JPEG / GIF / WebP）。
- **检索与维护**：支持关键词防抖检索、标签与日期范围筛选、版本冲突保护下的编辑与删除。
- **独立图片存储与有界缓存**：SQLite 为唯一事实来源；原图保存在应用数据目录 `timeline/images/`；缩略图保存在 `timeline/cache/`，默认上限 256 MB 并按 LRU 自动淘汰（可配 0–4096 MB）。支持手动单次复制迁移旧目录图片，不修改旧库文件。

### 4. 任务中枢（Tasks）
- **双尺度管理**：区分 **短期待办** 与 **长期任务**，支持紧迫度分组、状态与类型筛选、逾期/今日/受阻/归档快捷视图。
- **多级拆解与附件**：支持多级子任务树（支持拖拽或编辑调整层级并防止循环）、节点级进展记录与明确完成度、任务附件管理、关闭说明与归档历史。
- **月历视图**：支持连续跨天任务条展示，点击日期展开当日有效子任务，电脑端支持双击日期快速建单。

### 5. 首页工作台、全局指令与代码仓
- **首页聚合概览**：1 秒快捷记小记/问工作台、待办聚焦、精装书继续阅读卡、最新小记、书籍 Wiki 状态与首次上手三步引导。
- **全局搜索与指令面板（`⌘K` / `Ctrl+K`）**：跨模块瞬时检索书籍、任务、小记、Wiki 与代码仓；输入 `>` 进入指令模式快速切主题、新建任务或直接存小记。
- **本地代码仓（桌面端）**：支持可视化选择本机 Git 仓库目录，查看分支、脏状态、语言占比与最近提交，一键在 VSCode 打开或安全移出列表（不删除本地文件）。
- **浅色 / 深色 / 护眼三主题 + 桌面系统托盘**：轻量原生菜单栏/托盘宿主，支持双击即开浏览器、开机自启（静默后台）、一键切换局域网访问、查看日志与「关于 Skerry」诊断弹窗。

---

## 快速安装（推荐：桌面一键安装包）

直接从 [**GitHub Releases**](https://github.com/TiercelChow/Skerry/releases/latest) 下载对应平台的桌面安装包（内含嵌入前端的单二进制服务与系统托盘宿主，**基础功能（阅读、时光机、任务、代码仓）无需安装 Rust、Node.js 或 Python**；若需一键启动原生 AI 工作台 `dsh Web`，需本机已安装 **Node.js >= 24.9.0**；运行内置 Skills 配套脚本需 Python 3，并附 `SHA256SUMS.txt` 校验文件）：

| 平台 | 架构 | 推荐安装包 | 说明 |
| :--- | :--- | :--- | :--- |
| **macOS** | Apple Silicon（M1–M4） | `Skerry-1.0.0-macos-arm64.dmg` | 拖拽 `Skerry.app` 到「应用程序」即可 |
| **macOS** | Intel | `Skerry-1.0.0-macos-x64.dmg` | 拖拽 `Skerry.app` 到「应用程序」即可 |
| **Windows 10 / 11** | x86_64 | `Skerry-1.0.0-windows-x64-setup.exe` | 标准安装向导（用户目录安装，无需管理员权限），另提供便携版 `.zip` |
| **Linux** | amd64（Debian / Ubuntu） | `skerry_1.0.0_amd64.deb` | 同时包含 `skerry-desktop` 托盘与 `skerry` CLI，另提供 `.tar.gz` |
| **纯 CLI（无头/终端）** | macOS / Windows / Linux | `Skerry-1.0.0-cli-*.tar.gz` / `.zip` | 仅包含 `skerry` 命令行单二进制，适合服务器或纯终端用户 |

> [!TIP]
> **首次运行桌面安装包的安全提示**（v1.0.0 暂未购置商业代码签名证书）：
> - **macOS**：若系统提示“无法验证开发者”或“已损坏”，请右键点击 `Skerry.app` 选择「打开」，或在终端执行一次 `xattr -cr /Applications/Skerry.app` 后正常双击启动。
> - **Windows**：若遇到 SmartScreen「Windows 已保护你的电脑」提示，点击「更多信息」→「仍要运行」即可。

**双击启动后**：Skerry 会自动在默认浏览器打开 `http://127.0.0.1:9876`，并在顶部菜单栏（macOS）或右下角托盘（Windows / Linux）常驻图标。点击托盘图标可一键切换 **允许局域网访问（供手机/平板连接）**、开启开机自启动、打开数据目录或查看日志。

---

## 从源码构建与 CLI 使用

如果你偏好命令行运行或参与二次开发，可从源码编译（需要 Rust stable toolchain、Node.js `22.18+`；运行内置 Skills 脚本需要 Python 3）：

### macOS / Linux

```bash
git clone https://github.com/TiercelChow/Skerry.git
cd Skerry/frontend
npm ci
cd ..
make install
```

- `make install` 会构建前端并嵌入 Rust release 二进制，安装到 `~/.local/bin/skerry`（无需 `sudo`）。
- 仅构建不安装可运行 `make build`；构建 macOS `.dmg` 桌面安装包可运行 `make package-macos`。
- 若提示找不到命令，请将 `export PATH="$HOME/.local/bin:$PATH"` 加入 `~/.zshrc` 或 `~/.bashrc`。

### Windows 10 / 11（x86_64 MSVC）

先安装 Git、Node.js 22.18+、Rustup（默认 `x86_64-pc-windows-msvc`）以及 Visual Studio Build Tools（「使用 C++ 的桌面开发」工作负载），在 PowerShell 中执行：

```powershell
git clone https://github.com/TiercelChow/Skerry.git
Set-Location Skerry\frontend
npm ci
npx vue-tsc -b
npm run build
Set-Location ..\backend
cargo build --release
```

将生成的 `backend\target\release\skerry.exe` 复制到固定目录（如 `%LOCALAPPDATA%\Skerry\bin\`）并加入用户环境变量 `Path`。

### CLI 常用命令

```bash
skerry start                              # 后台启动服务（默认 http://127.0.0.1:9876）
skerry status                             # 查看运行状态与端口健康信息
skerry restart                            # 重启后台服务
skerry stop                               # 停止服务
skerry start --foreground                 # 前台运行（便于查看日志排错）
skerry --config /path/to/config.toml start # 使用自定义配置文件启动
skerry config show                        # 查看已持久化的配置
skerry version                            # 查看版本与数据目录
```

启动后访问 `http://127.0.0.1:9876` 即可使用阅境轩、时光机与任务中枢。  
若需启用书籍 Wiki 的智能工作流，在「Wiki 配置 → 连接与 Skills」中连接已有 `dsh` 实例或启动常驻 `dsh Web`（需系统具备 `npm`/`npx`），并在原生设置中配置模型供应商与本地知识 MCP。

---

## 配置、数据目录与安全边界

### 默认目录结构（`~/.skerry/`）

```text
~/.skerry/
├── skerry.db          # SQLite 数据库（书架、进度、书签、小记、任务、Wiki、FTS5 索引）
├── timeline/
│   ├── images/        # 时光机受管原图
│   └── cache/         # 可重建 LRU 缩略图缓存（默认上限 256 MB）
├── attachments/       # 任务与历史受管附件
├── skills/            # 文件式 Native Skills（<slug>/SKILL.md + references/ + scripts/ + assets/）
├── skerry.pid         # 后台进程 PID
└── skerry.log         # 运行日志（超过 10 MB 启动时自动轮转为 skerry.log.1）
```

### 环境变量与配置优先级

配置加载顺序（后者覆盖前者）：

1. 仓库默认配置 `backend/config/default.toml`
2. 自定义配置文件：`skerry --config /path/to/config.toml start`
3. 环境变量（`SKERRY__` 前缀，`__` 分隔嵌套层级，如 `SKERRY__SERVER__PORT=9876`）
4. 数据库持久配置（`skerry config set ...` 或托盘局域网开关），命令行 `--host` / `--port` 覆盖最高优先级

使用独立数据目录（便于隔离测试或多环境运行）：

```bash
SKERRY_DATA_DIR=/path/to/data skerry start --foreground
```

### 局域网访问与安全提示

- 默认仅监听 `127.0.0.1:9876` 并拒绝外部网站的跨站 CORS 请求。
- 如需在同一受信任局域网的手机或平板访问：在桌面托盘勾选 **「允许局域网访问（手机/平板）」**，或执行 `skerry config set server.host 0.0.0.0 && skerry restart`（也可设置 `SKERRY__SERVER__HOST=0.0.0.0`），随后访问 `http://<电脑局域网IP>:9876`。
- 请勿在公共 Wi-Fi 开启局域网模式，也不要将服务端口直接暴露至公网。详见 [SECURITY.md](SECURITY.md)。

### 从旧版本升级与备份

- **自动升级**：先停止旧版服务，安装新版后启动即可自动迁移默认目录下的书架、进度、小记、任务、Wiki、图片、附件与本地凭据文件，并将旧数据归档保留为同级 `skerry-upgrade-backup-*` 目录。自定义旧目录可使用 `skerry migrate-data --source /path/to/old-data`。
- **完整备份**：SQLite 单文件快照不包含时光机原图、附件、Skills 目录以及 `dsh` 原生会话历史与凭据。完整备份请先退出应用（或执行 `skerry stop`），再复制整个 `~/.skerry/` 目录与 `DSH_HOME` 目录。

---

## 技术架构与开发测试

| 层级 | 技术栈 |
| :--- | :--- |
| 后端引擎 | Rust (Edition 2021)、Axum、Tokio、SQLite（`rusqlite` + FTS5）、`rust-embed` |
| 桌面宿主 | 原生系统托盘（`tray-icon` + `tao`，零 WebView 冗余） |
| 前端界面 | Vue 3、TypeScript、Vite、Pinia、Element Plus、KaTeX、Mermaid、PDF.js、EPUB.js |
| 智能执行层 | 原生 `dsh` Web Host（锁定 `0.2.2-rc.5`，`/dsh/` 同源代理）+ 独立只读知识 MCP（Streamable HTTP）+ 5 大文件式 Native Skills |
| 交付编译 | 零依赖纯 Python OOXML PPTX 编译器与几何审计器 + 研究/编译/体检确定性脚本 |
| 官网与沙盒 | 独立静态多页站点（`website/`，Vite 构建，自动部署至 GitHub Pages） |

```bash
# 本地热重载开发
cd backend && cargo run -- start --foreground   # 终端 1：Rust 后端 (:9876)
cd frontend && npm run dev                      # 终端 2：Vue 前端 (:5173)

# 全量测试与质量门禁
cd backend && cargo fmt -- --check && cargo clippy --all-targets -- -D warnings && cargo clippy --all-targets --features desktop -- -D warnings && cargo test
cd frontend && npm test && npm run build
cd website && npm test && npm run build
node --test backend/scripts/*.test.mjs && python3 -m py_compile backend/skills/native/*/scripts/*.py
```

---

## 目录结构

```text
Skerry/
├── backend/       # Rust 核心服务（Axum API、SQLite、Knowledge MCP、Native Skills、桌面托盘宿主）
├── frontend/      # Vue 3 + TypeScript 前端应用（通过 rust-embed 嵌入二进制）
├── packaging/     # macOS DMG、Windows NSIS/ZIP、Linux DEB 打包脚本与图标生成
├── website/       # 独立静态官网、在线交互沙盒、使用手册与 LLM Wiki 架构文档
├── docs/          # 顶层设计、需求设计与开发设计文档
├── contracts/     # 离线与双向同步协议契约与测试向量
├── Makefile       # 一键构建、安装与桌面打包脚本
├── CHANGELOG.md   # 版本更新记录
├── CONTRIBUTING.md# 贡献指南
├── SECURITY.md    # 安全边界与漏洞上报政策
└── LICENSE        # MIT License
```

---

## 相关文档与开源协议

- 更新记录：[CHANGELOG.md](CHANGELOG.md)
- 参与贡献：[CONTRIBUTING.md](CONTRIBUTING.md)
- 安全策略：[SECURITY.md](SECURITY.md)
- 开源协议：[MIT License](LICENSE)
