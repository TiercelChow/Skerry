# Skerry

<img src="frontend/public/skerry-icon-192.png" alt="Skerry 礁石图标" width="96" height="96" />

> Your private sanctuary of clarity.

本地优先的 Rust 知识引擎与个人工作台，把 Markdown/PDF/EPUB 阅读、时光机小记、个人任务和按书维护的 LLM Wiki 放在同一个空间，并通过 Tool API / MCP 向外提供能力。

**[访问产品官网与完整使用指南](https://tiercelchow.github.io/Skerry/)**

## 功能

### 阅境轩（本地书籍阅读器）

- Markdown、PDF、EPUB 统一书架；EPUB 按章节加载，支持目录、三主题、阅读进度和章节书签（不支持 DRM，暂不支持 EPUB 离线快照及 Wiki 编译）
- 浏览本地任意文件夹，递归文件树导航
- Markdown 全格式渲染 + 语法高亮 + 行号
- Mermaid 图表渲染，点击全屏缩放/拖拽
- LaTeX 数学公式（KaTeX）
- 文档内链接跳转（相对路径解析、代码文件预览弹窗、锚点滚动）
- 全屏沉浸阅读（H1 毛玻璃固定 + 文字穿过效果）
- 翻页切换动画（方向跟随文件顺序）
- 历史记录（服务端共享、命名、置顶、删除）

### 时光机
- 类似朋友圈的碎片想法记录，支持 Markdown + 图片
- 关键词搜索 + 时间筛选 + 标签
- SQLite 独立保存小记，支持编辑正文、标签、附件和删除；保留记录时间，版本冲突不覆盖
- 原图保存在应用数据目录；删除或移除附件会清理无引用原图和缩略图，共享图片保留
- 缩略图默认 256 MiB 的字节容量上限，超限按 LRU 淘汰，支持调整上限和清空缓存
- 旧图片只复制迁入、不改动旧库；缺图保留小记并提供重试入口，不再依赖 Obsidian 或插件

### 阅境轩·书籍知识库（Book Wiki）
- 为 Markdown 文集建立知识库，保留来源版本、章节定位、知识正文、引用和审核历史；原书只读
- 通过独立标准 MCP 向原生 dsh 提供知识检索、正文和原文读取，不依赖聊天页面或 Agent Run
- 工作台采用 Skerry 专属界面，复用官方 dsh 客户端；连续会话、模型、工具、审批、子代理和历史均由 dsh 管理
- Skills 管理完整文件包，支持指令、参考资料、脚本、资源、ZIP 导入导出与版本回滚；Skerry 导入包时不执行脚本
- 编译由原生 dsh Skill 生成草稿，用户显式导入后审核发布；Skerry 只做版本、结构和引用校验
- 研究、报告与 PPT 在原生会话中完成；旧研究成果只读保留，不再启动旧研究队列

### 任务中枢
- 短期待办记录标题、描述、日期和重要程度
- 长期任务支持多级子任务、进展记录、状态审计和归档
- 任务、子任务与每条进展支持附件上传、下载和移除；每文件最多 50 MB，每区最多 20 个，附件合计最多 1 GB
- 任务视图与月历视图适配桌面和手机端
- 任务数据以本地 SQLite 为唯一事实来源

桌面根任务的信息和附件分别与下方拆解、进展两列对齐；手机详情和桌面子任务弹窗依次显示任务信息和附件。点击附件区的回形针上传，文件行点击下载。记录进展时可直接选取多个附件，与文字一起提交，无需保存后再补传。上传失败留在同一表单重试，已保存的文字和成功上传的文件不会重复创建；也可点击已有进展补充附件。文件保存在数据库同级 `tasks/attachments/`，编辑或归档任务不删除附件。完整备份需同时保留数据库和附件目录，单独的数据库快照不包含文件。

### 其他
- 代码仓（「日常」下：注册、详情、VS Code 打开）
- 首页个人工作台（今日任务与逾期提醒、最近阅读、Wiki 编译/研究/审核动态、最近小记及系统存储概况；卡片可直接定位到对应内容）

导航统一为「日常」和「知识」，不再提供「管理」分组。已移除的模块不再出现在页面或工具列表中，已有本地记录和迁移历史保留，不自动清理用户数据。

## 快速开始

当前仓库尚未提供预编译 Release，需要在目标电脑上从源码构建。支持情况如下：

| 系统 | 架构 | 构建方式 |
|---|---|---|
| macOS | Apple Silicon（arm64） | 在 Apple Silicon Mac 上原生构建 |
| macOS | Intel（x86_64） | 在 Intel Mac 上原生构建 |
| Windows 10 / 11 | x86_64 | 使用 MSVC 工具链原生构建 |

Windows ARM64 当前未经验证。macOS 会按当前终端架构生成二进制；Apple Silicon 用户可通过 `uname -m` 确认终端没有运行在 Rosetta 的 x86_64 模式下。

### 从源码构建

macOS 需要 Git、Node.js 18+、Rust 1.75+ 和 Xcode Command Line Tools：

```bash
git clone https://github.com/TiercelChow/Skerry.git
cd Skerry
make build          # 构建前端 + 后端（release 模式）
make install        # 安装到 ~/.local/bin/
```

构建产物是单个二进制文件 `backend/target/release/skerry`，前端已嵌入其中（`rust-embed`）。阅境轩、时光机和任务中枢运行时不需要 Node.js；若启用默认的 DeepSeek Harness 知识问答/研究任务，系统中仍需有可用的 `npm` / `npx`。

Windows x86_64 需要另外安装 Visual Studio Build Tools 的“使用 C++ 的桌面开发”工作负载，然后在 PowerShell 中执行：

```powershell
git clone https://github.com/TiercelChow/Skerry.git
Set-Location Skerry\frontend
npm ci
npx vue-tsc -b
npm run build
Set-Location ..\backend
cargo build --release
```

产物位于 `backend\target\release\skerry.exe`。将它复制到固定目录并把该目录加入当前用户的 `Path`。

### 拿到二进制后怎么用

如果你拿到了编译好的 `skerry` 二进制（无需从源码构建），直接放到 PATH 里即可：

```bash
# 方式 1：手动复制
cp skerry /usr/local/bin/

# 方式 2：放到用户目录
mkdir -p ~/.local/bin
cp skerry ~/.local/bin/
export PATH="$HOME/.local/bin:$PATH"  # 加到 ~/.zshrc 或 ~/.bashrc
```

然后验证安装：

```bash
skerry version
# 输出：
# skerry 0.1.0
# Data directory: /Users/yourname/.skerry
```

### CLI 命令

```bash
# 启动（后台守护进程模式，默认绑定 0.0.0.0:9876）
skerry start

# 前台运行（调试用，日志直接输出到终端）
skerry start --foreground

# 指定绑定地址和端口
skerry start --host 127.0.0.1 --port 8080

# 停止
skerry stop

# 查看运行状态（PID、运行时间、工具数、数据库路径）
skerry status

# 查看版本
skerry version
```

启动后浏览器访问 `http://localhost:9876`（本机）或 `http://<你的IP>:9876`（局域网）。

### 开发模式

```bash
# 终端 1：后端（前台运行）
cd backend && cargo run

# 终端 2：前端（HMR 热更新）
cd frontend && npm run dev
```

访问 `http://localhost:5173`（Vite dev server，自动代理 `/v1` 到后端）。

需要使用隔离数据库进行预览或手工测试时，环境变量前缀后也要保留双下划线：

```bash
cd backend
SKERRY__SERVER__PORT=9988 \
SKERRY__STORAGE__DB_PATH=/tmp/skerry-preview.db \
cargo run -- start --foreground
```

也可以设置 `SKERRY_DATA_DIR=/tmp/skerry-preview`，一次隔离数据库、日志和时光机图片。图片跟随配置后的数据库目录保存。不要使用少一个下划线的 `SKERRY_STORAGE__DB_PATH`，它不会覆盖正式数据库路径。

### 产品官网

产品介绍与使用指南位于独立的 `website/` 静态站中，不连接本地 `/v1` API：

```bash
cd website
npm install
npm run dev
```

官网由 `.github/workflows/deploy-pages.yml` 自动构建并发布到 GitHub Pages。首次发布前需在仓库的 **Settings → Pages** 中将 Source 设置为 **GitHub Actions**。

### 启用书籍知识库与原生 dsh

1. 将 Markdown 文件夹加入阅境轩书架，在“书籍知识库”初始化并同步来源。
2. 打开“Wiki 配置”，粘贴现有 dsh Web 的本机地址或登录链接；也可启动一个常驻原生实例。应用锁定 `@deepseek-ai/dsh@0.2.2-rc.5`，启动需要 Node.js 与 `npx`。
3. 在“工作台”选择模型、参考知识库和 Skill，发送后在同一原生会话中继续。新会话固定使用数据目录下的 `workspaces/Skerry`，可在“Wiki 配置”查看路径。页内会话栏只显示新版 Skerry 创建的会话，其他会话和旧记录仍可在 dsh 查看。原生历史只保存在 dsh；Skerry 不重复保存聊天、Prompt 或工具轨迹。页面切换保留输入，刷新不重放消息。待回应或有未发送草稿时会提示离开；强制刷新可能结束 dsh 的阻塞式提问。
4. 对独立运行的 dsh，在 Wiki 配置中显式展开“知识 MCP 配置”，复制生成的连接与 Skills 配置。连接入口为 `http://127.0.0.1:9876/v1/mcp/knowledge`，需要本地连接凭据。自建连接可限定知识库范围并撤销或轮换。
5. 在原生会话中使用 `skerry-*` Skills 检索、研究、写作或生成演示。用户自己的 Skills 和原生工具继续有效，审批由 dsh 处理。
6. 如需发布知识，把 dsh 生成的草稿导入 Wiki 工作台，检查引用和来源版本，再审核发布。历史研究页只用于读取已有报告和成果文件。

独立启动 dsh Web 的例子：

```bash
npx -y @deepseek-ai/dsh@0.2.2-rc.5 --profile web --no-open
```

使用生成的配置补丁时，启动器参数 `--patch` 必须位于 Web 参数 `--no-open` 等之前。模型供应商与本地密钥以 dsh 原生设置为准，不使用钥匙串；已有 Skerry 配置在首次协助启动原生实例时进行一次性导入，保留原生已有路由和密钥。

知识 MCP 只提供读取能力；知识发布是单独的显式领域操作，不会因为一次聊天完成而自动写入。MCP 的知识范围不改变用户给 dsh 的原生文件和其他工具权限。


## 配置

### 配置优先级

从低到高：

1. **代码默认值** — 内置在二进制中
2. **`config/default.toml`** — 开发时从 `backend/config/` 读取（安装后的二进制不依赖此文件）
3. **环境变量** — `SKERRY__SERVER__HOST`、`SKERRY__SERVER__PORT` 等（`__` 分隔层级）
4. **数据库配置** — 通过 `skerry config set` 设置，持久化到 `~/.skerry/skerry.db`；首页仅展示状态，功能配置在对应模块管理
5. **CLI 参数** — `--host`、`--port`（仅当次启动有效，优先级最高）

### 可配置项

| 配置项 | CLI 设置命令 | 说明 | 默认值 |
|---|---|---|---|
| `server.host` | `config set server.host "0.0.0.0"` | 绑定地址。`0.0.0.0` 允许局域网访问，`127.0.0.1` 仅本机 | `0.0.0.0` |
| `server.port` | `config set server.port 9876` | 服务端口 | `9876` |
| `storage.db_path` | `config set storage.db_path "/path/to/skerry.db"` | SQLite 数据库路径 | `~/.skerry/skerry.db` |

### 配置命令

```bash
# 查看所有已保存的配置
skerry config show

# 获取单个配置项
skerry config get server.port

# 设置配置项（持久化到数据库，重启后生效）
skerry config set server.host "0.0.0.0"
skerry config set server.port 9876
```

时光机「图片存储」可查看原图目录、缓存用量、缺图和清理状态；保存缓存上限立即生效（0–4096 MiB，0 表示不缓存）。模型供应商和密钥统一在原生 dsh 设置中管理；原有 Skerry 配置只作为首次启动时的一次性导入来源。

### 局域网访问

默认绑定 `0.0.0.0`，局域网内其他设备可直接访问 `http://<你的IP>:9876`。

如果无法访问：
1. 确认配置：`skerry config get server.host` 应为 `0.0.0.0`
2. 检查 macOS 防火墙：系统设置 → 网络 → 防火墙 → 允许 `skerry` 入站连接
3. 确认 IP 地址：`ifconfig | grep inet` 获取局域网 IP

如需仅本机访问：`skerry config set server.host "127.0.0.1"`，然后重启。

### 时光机旧图片迁移与数据完整性

系统不再调用 Obsidian Local REST API，也不再从月份 Markdown 文件同步增删小记。已有 SQLite 小记的 ID、时间、内容、标签和图片引用保持不变。

时光机不会在启动时自动扫描 Obsidian 旧库或搬运外部照片。只需在时光机「图片存储」输入含 `Timeline/` 的旧库根目录，点击「复制旧图片」，一次性复制小记已引用的图片到本地原图目录。迁移可重复执行，旧库的 Markdown 和原图不会被修改、删除。缺失或不支持的图片会被报告，不会丢弃小记。

也可使用一次性命令 `skerry migrate-timeline-images --database <已有数据库路径> --source <旧库根目录>`。它不启动服务、不连接 Obsidian，先创建包含 WAL 的一致数据库快照，保留已有备份，再复制图片；返回目标目录、快照路径与 copied/missing 结果。正式迁移前确认两个路径指向自己的数据。

支持 PNG、JPEG、GIF、WebP，每条最多 9 张、每张最多 20 MiB，并验证真实格式与解码尺寸。删除小记或移除图片时，事务先更新记录与持久化清理队列，再删除无引用原图和缓存；失败每 5 分钟及下次启动重试。取消编辑会释放新增暂存图片；异常中断的未引用暂存图片 24 小时后回收。

**完整备份应在退出应用后复制整个系统数据目录。** 数据库同级的 `timeline/images/` 和 `artifacts/` 分别保存原图与研究交付物，不能只复制数据库；缓存可重建，无需备份。Wiki 配置不再提供手动快照和恢复入口，迁移、删库等高风险操作前的自动数据库安全备份仍保留。数据库快照不包含照片，恢复数据库也不会恢复已经物理删除的原图；旧库照片需保留至确认迁移完成。

## 技术栈

| 层 | 技术 |
|---|---|
| 后端 | Rust + Axum + Tokio + rusqlite (bundled) |
| 前端 | Vue 3 + Element Plus + Pinia + Vite |
| Markdown | unified + remark/rehype + highlight.js + Mermaid + KaTeX |
| 交互 | panzoom（图表缩放）、Fullscreen API |
| Agent Runtime | DeepSeek Harness + Agent Client Protocol（ACP） |
| 打包 | rust-embed（前端嵌入单二进制）+ clap（CLI） |

## 架构

```
Skerry/
├── backend/
│   ├── src/
│   │   ├── main.rs              # CLI 入口（start/stop/status/config/version）
│   │   ├── daemon.rs           # 后台进程管理（fork/setsid/PID/日志）
│   │   ├── paths.rs            # 数据目录解析（~/.skerry/）
│   │   ├── frontend_assets.rs  # rust-embed 嵌入前端
│   │   ├── api/                # HTTP 路由 + 工具调用
│   │   ├── core/               # 业务逻辑（Book Wiki, timeline, tasks, reader...）
│   │   ├── infra/              # SQLite、本地图片/LRU 缓存、来源与知识索引
│   │   └── tools/              # Tool 注册 + 各模块 handler
│   ├── migrations/             # SQLite schema（编译时嵌入）
│   └── config/                 # 应用默认配置
├── frontend/
│   ├── src/
│   │   ├── views/              # 页面与知识工作台
│   │   ├── components/reader/  # 阅境轩组件（FileTree, MermaidViewer, PathPreviewModal）
│   │   ├── markdown/           # unified 语法树、Obsidian 扩展、公式与安全 HTML
│   │   ├── workers/            # Markdown 后台解析 Worker
│   │   ├── composables/        # useMarkdownRender（异步渲染与懒增强管线）
│   │   └── stores/             # Pinia（主题、滚动状态）
│   ├── dist/                   # 前端构建产物（rust-embed 编译时嵌入）
│   └── vite.config.ts
├── Makefile                    # build / install / clean
└── docs/                       # 设计文档
```

## 开发设计

- [三端完整离线与双向同步](docs/development/2026-12-11-local-first-bidirectional-sync.md)：阅境轩选定书籍、时光机与任务中枢的本机优先架构、协议、冲突处理和分批验收；当前同步基础开发中，业务尚未接入。

## 从旧版本升级

安装新版本后，先退出旧版后台服务，再执行 `skerry start`。使用默认目录的安装会在首次启动时自动迁移书架、阅读进度、小记、任务、Wiki、原图、附件和本地文件式模型凭据，完成后使用 `~/.skerry/skerry.db`。原数据归档到原目录同级的 `skerry-upgrade-backup-*`，不会直接删除。

迁移先生成包含 WAL 的 SQLite 一致快照并校验文件，再切换目录。中途退出后可重新启动重试或恢复；旧服务存活、目标已有数据库/文件或校验失败时会明确停止，不会用空库继续运行。即使已有新库看起来为空，也不会自动覆盖。

旧目录自定义，或希望手动执行时：

```bash
skerry migrate-data --source /path/to/old-data
# 指定新位置后，启动时使用同一目录
skerry migrate-data --source /path/to/old-data --target /path/to/skerry-data
SKERRY_DATA_DIR=/path/to/skerry-data skerry start
```

该命令要求旧目录包含 `brain.db`；其他自定义数据库文件名需先人工确认。显式指定新数据目录或数据库时，不会自动扫描其他位置。迁移不访问钥匙串，旧版仅存于钥匙串的密钥需在新版本重新填写。

## 数据目录

默认运行时数据位于 `~/.skerry/`；时光机图片跟随 `storage.db_path` 所在目录：

运行时仅使用 `skerry` 命令、`SKERRY_DATA_DIR` 与 `SKERRY__…` 环境变量。默认数据位于 `~/.skerry/skerry.db`；不再读取旧名称的目录、环境变量或启动别名。

默认 `skerry.db` 使用同级 `timeline/`。自定义数据库文件名使用同级 `timeline-<文件名哈希>/`，避免同目录内的不同数据库误清理对方图片；以时光机「图片存储」显示的实际原图目录为准。

```
~/.skerry/
├── skerry.db              # SQLite（书架、Book Wiki、小记/附件元数据、个人任务、配置）
├── backups/              # 受管 SQLite 一致快照
├── exports/              # 单书 JSONL / Markdown Wiki 导出
├── artifacts/            # PPTX 等研究成果
├── timeline/
│   ├── images/           # 时光机原图（不参与缓存淘汰）
│   └── cache/            # 缩略图（默认 256 MiB，按 LRU 淘汰）
├── skerry.pid    # PID 文件
└── skerry.log    # 日志
```

## 项目结构

本项目采用前后端一体化架构：Rust 后端编译时将 Vue 前端嵌入二进制（`rust-embed`），核心工作台分发时只需一个可执行文件；协助启动原生 dsh Web 时额外依赖 Node.js / npx，连接已运行的实例无需 Skerry 按次启动进程。

业务页面通过 HTTP API 调用 Rust 后端；工作台使用 Skerry 自身 Vue 界面，通过 `/dsh/` 代理和官方无界面客户端连接 Web Host。dsh 自行执行模型与工具调用，通过独立知识 MCP 读取来源和 Wiki；Skerry 校验显式导入的草稿并保留审核发布流程。

## License

Private
