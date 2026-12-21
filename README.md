<div align="center">

<img src="frontend/public/skerry-icon-512.png" alt="Skerry" width="96" height="96" />

# Skerry

**Your private sanctuary of clarity.**

面向个人深度思考与知识沉淀的本地优先工作台。  
一个单二进制 Rust 服务，把 **阅境轩（Markdown / PDF / EPUB）**、**时光机**、**任务中枢**、**代码仓** 与 **每书独立 LLM Wiki（原生 `dsh` + 只读知识 MCP + 5 大文件式 Skills）** 融为一体。

[产品官网](https://tiercelchow.github.io/Skerry/) · [使用手册](https://tiercelchow.github.io/Skerry/manual/) · [LLM Wiki 架构](https://tiercelchow.github.io/Skerry/llm-wiki/) · [问题反馈](https://github.com/TiercelChow/Skerry/issues)

</div>

---

## 为什么做 Skerry

大多数知识工具要么强绑定云端账号，要么要求你把原始文档迁进私有格式；而很多 AI 知识助手又在服务端硬编码黑盒 Agent 循环，导致问答难以核对、知识库日渐漂移。

Skerry 选择更清晰的分工与本地边界：

- **基础能力独立、零模型依赖**：阅境轩、时光机、任务中枢、代码仓全部离线本地运行，不需要 Obsidian，不需要配置任何 API Key。
- **原文只读，数据归己**：书籍原文保留在你电脑上的原始路径，不被迁移或改写；结构化知识、阅读进度、书签、小记与任务保存在本机 SQLite（默认 `~/.skerry/skerry.db`）。
- **原生执行 + 显式审核**：书籍知识工作流采用 **原生 `dsh` Web Host + 独立只读知识 MCP + 文件式 Skills** 架构——对话、模型配置、子代理与工具执行留在原生 `dsh`，Skerry 专注知识资产、版本化引用、批量草稿校验与人工审核发布。

---

## 核心功能

### 1. 阅境轩（Reader）
- **多格式本地书架**：直接登记本地 **Markdown 文件夹**、单个 **PDF** 或 **EPUB**，无需迁移原文。
- **富文本与技术阅读**：支持 CommonMark / GFM、表格、代码高亮、行内与块级 KaTeX 数学公式、含公式的 Mermaid 图表（支持放大拖拽查看）、Obsidian 风格链接与 Callout、H1–H6 实时目录。
- **进度同步与书签笔记**：按文件分别记录 Markdown 滚动位置、PDF 页码与 EPUB 阅读进度，同步至服务端 SQLite（浏览器 `localStorage` 作为即时缓存）；支持在 Markdown / PDF / EPUB 中添加书签与阅读笔记并一键定位。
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
- **5 大内置文件式 Native Skills（`~/.skerry/skills/`）**：真实目录管理，支持 ZIP 导入/导出、在线编辑与版本回滚，配套确定性 Python 工具脚本：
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
- **双尺度管理**：区分 **短期待办** 与 **长期任务**，支持紧迫度分组、状态与类型筛选、逾期/今日/受阻快捷视图。
- **多级拆解与附件**：支持多级子任务树（支持拖拽或编辑调整层级并防止循环）、节点级进展记录与明确完成度、任务附件管理、关闭说明与归档历史。
- **月历视图**：按月呈现顶层任务起止日程，点击日期展开当日有效子任务，电脑端支持双击日期快速建单。

### 5. 首页工作台与代码仓（Home & Code Repo）
- **首页聚合概览**：一站式查看待办聚焦、最近阅读、最新小记、书籍 Wiki 状态与存储信息，点击条目直达目标视图。
- **本地代码仓（桌面端）**：登记本机 Git 仓库路径，快速查看当前分支、未提交变更、语言占比与最近提交，支持一键在 VSCode 打开。

---

## 技术架构

| 层级 | 技术栈 |
|------|--------|
| 后端引擎 | Rust (Edition 2021)、Axum、Tokio、SQLite（`rusqlite` + FTS5）、`rust-embed` |
| 前端界面 | Vue 3、TypeScript、Vite、Pinia、Element Plus、KaTeX、Mermaid、PDF.js、EPUB.js |
| 智能执行层 | 原生 `dsh` Web Host（锁定 `0.2.2-rc.5`，`/dsh/` 同源代理）+ 独立只读知识 MCP（Streamable HTTP）+ 文件式 Native Skills |
| 交付编译 | 零依赖纯 Python OOXML PPTX 编译器与几何审计器 + 研究/编译/体检确定性脚本 |
| 官网与手册 | 独立静态多页站点（`website/`，Vite 构建，发布至 GitHub Pages） |

- **严格本地边界**：仅连接本机数据库与本地文件系统，不依赖 Obsidian 或系统钥匙串；模型配置与本地文件凭据由原生 `dsh` 自行管理；Skerry 不双写聊天会话、不在服务端运行隐藏 Agent Loop。

---

## 快速开始

### 环境要求

- **Rust**：最新稳定版 toolchain（`rustup`）
- **Node.js**：22.18+ 与 npm（仅构建前端与需要由 Skerry 启动原生 `dsh Web` 时需要）
- **Python 3**：运行内置 Skills 配套的编译、研究审计、体检与 PPTX 脚本时使用

### macOS（Apple Silicon / Intel）

```bash
git clone https://github.com/TiercelChow/Skerry.git
cd Skerry/frontend
npm ci
cd ..
make install
```

- `make install` 会构建前端并嵌入 Rust release 二进制，安装到 `~/.local/bin/skerry`（无需 `sudo`）。
- 仅构建不安装可运行 `make build`。
- 若提示找不到命令，请将 `export PATH="$HOME/.local/bin:$PATH"` 加入 `~/.zshrc`。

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

### 启动与常用命令

```bash
skerry start               # 后台启动服务（默认 http://localhost:9876）
skerry status              # 查看运行状态
skerry stop                # 停止服务
skerry restart             # 重启服务
skerry start --foreground  # 前台运行（便于查看日志排错）
skerry version             # 查看版本信息
```

启动后在浏览器访问 `http://localhost:9876` 即可开始使用阅境轩、时光机与任务中枢。  
若需启用书籍 Wiki 的智能工作流，在「Wiki 配置 → 连接与 Skills」中连接已有 `dsh` 实例或启动常驻 `dsh Web`，并在原生设置中配置模型供应商与本地知识 MCP。

---

## 配置与数据目录

### 默认目录结构（`~/.skerry/`）

```text
~/.skerry/
├── skerry.db          # SQLite 数据库（书架、进度、书签、小记、任务、Wiki、索引）
├── timeline/
│   ├── images/        # 时光机受管原图
│   └── cache/         # 可重建 LRU 缩略图缓存（默认上限 256 MB）
├── attachments/       # 任务与历史受管附件
├── skills/            # 文件式 Native Skills（<slug>/SKILL.md + references/ + scripts/ + assets/）
├── skerry.pid         # 后台进程 PID
└── logs/              # 运行日志
```

### 环境变量与配置优先级

配置加载顺序（后者覆盖前者）：

1. 仓库默认配置 `backend/config/default.toml`
2. 自定义配置文件：`skerry --config /path/to/config.toml start`
3. 环境变量（`SKERRY__` 前缀，`__` 分隔嵌套层级，如 `SKERRY__SERVER__PORT=9876`）

使用独立数据目录（便于隔离测试或多环境运行）：

```bash
SKERRY_DATA_DIR=/path/to/data skerry start --foreground
```

### 局域网访问

默认仅监听 `127.0.0.1:9876`。如需在同一受信任局域网的手机或平板访问，可将 `server.host` 设为 `0.0.0.0`（或设置 `SKERRY__SERVER__HOST=0.0.0.0`），在设备浏览器打开 `http://<电脑局域网IP>:9876`。请勿将服务端口直接暴露至公网。

### 从旧版本升级与备份

- **自动升级**：先停止旧版服务，安装新版后执行 `skerry start`，首次启动会自动迁移默认目录下的书架、进度、小记、任务、Wiki、图片、附件与本地凭据文件，并将旧数据归档保留为同级 `skerry-upgrade-backup-*` 目录。自定义旧目录可使用 `skerry migrate-data --source /path/to/old-data`。
- **完整备份**：SQLite 单文件快照不包含时光机原图、附件、Skills 目录以及 `dsh` 原生会话历史与凭据。完整备份请先执行 `skerry stop`，再复制整个 `~/.skerry/` 目录与 `DSH_HOME` 目录。

---

## 开发与测试

### 本地热重载开发

```bash
# 终端 1：启动 Rust 后端（默认端口 9876）
cd backend && cargo run

# 终端 2：启动 Vue 前端开发服务器
cd frontend && npm run dev
```

### 运行测试与检查

```bash
# 后端检查与测试
cd backend && cargo fmt -- --check && cargo clippy --all-targets -- -D warnings && cargo test

# 前端类型检查、测试与构建
cd frontend && npm test && npm run build

# 官网静态站点测试与构建
cd website && npm test && npm run build
```

### 官网与使用手册

`website/` 目录包含独立静态产品官网（首页、使用手册、LLM Wiki 架构说明），通过 `.github/workflows/deploy-pages.yml` 自动部署到 GitHub Pages：

```bash
cd website
npm ci
npm run dev    # 本地预览
npm run build  # 生成 website/dist
```

---

## 目录结构

```text
Skerry/
├── backend/       # Rust 核心服务（Axum API、SQLite 存储、Knowledge MCP、Native Skills、dsh 代理）
├── frontend/      # Vue 3 + TypeScript 前端应用（通过 rust-embed 嵌入二进制）
├── website/       # 独立静态官网、使用手册与 LLM Wiki 架构文档
├── docs/          # 顶层设计、需求设计与开发设计文档
├── Makefile       # 一键构建、安装与开发脚本
└── AGENTS.md      # 面向编码 Agent 的仓库协作规范
```

---

## License

MIT
