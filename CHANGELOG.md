# Changelog

All notable changes to **Skerry** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-12-30

Windows 平台专项修复与大屏视觉体验升级版本。

### Fixed

- **Windows 路径与文件系统兼容性全面修复**
  - 移除 `canonicalize()` 产生的 Windows 扩展路径前缀（`\\?\C:\...`），消除工作区、阅读器、代码仓、路径选择器及 `file://` URI 中 `C:` 前多余斜杠或前缀的问题。
  - 修复前端工作区路径规范化对 Windows 盘符路径的误处理，支持 `C:\...` / `C:/...` 正常读写与 VSCode 一键打开。
  - 修复 Windows 数据目录检测（优先回退 `USERPROFILE` / `HOMEDRIVE+HOMEPATH`）、文件监听排除规则反斜杠匹配、Skills 相对路径规范化、升级迁移文件落盘权限（`ERROR_ACCESS_DENIED`）、SQLite 内置技能迁移哈希 CRLF 归一化，以及 CLI `daemon` 子进程后台无黑窗运行与 `tasklist` CSV 状态解析。
  - 修复全部 6 个内置 Python 技能脚本在 Windows GBK/CP1252 控制台下的 UTF-8 输出乱码问题，并补充 PPTX 视觉审计脚本的 Windows 中文字体回退。
- **Windows 原生工作台（`dsh`）连接诊断与恢复**
  - 针对 Windows 环境下因 Node.js 版本不足或子进程启动失败引发的 `workspaceController / sessionController is unavailable` 错误：增加明确的 **Node.js `>= 24.9.0`** 预检与中文提示、完整透出 `dsh` 启动 stderr 诊断日志、启动前自动清理僵尸进程，并在 Wiki 配置页提供「重启工作台」一键恢复按钮。

### Improved

- **Windows 文字渲染与材质清晰度优化**
  - 自动识别运行平台并写入 `data-os` 渲染提示，保持 macOS 原生液态玻璃视觉不变。
  - 补齐 `--font-display`、`--font-sans`、`--font-mono` 及衬线阅读模式的 Windows 字体栈（优先 `Microsoft YaHei UI` / `Cascadia Mono`），修复中文标题与代码内中文回退为宋体的问题。
  - 在 Windows 与低 DPI（`< 1.5dppx`）屏幕下对主内容卡片关闭 `backdrop-filter` 并切换为高清晰卡片层，同时恢复 `-webkit-font-smoothing: auto`、整数基础字号与 1px 像素对齐边线，全面恢复原生 **ClearType** 亚像素文字锐度、增强标准 sRGB 屏层次对比并显著提升 2K/4K 滚动流畅度。
  - 移除覆盖自定义滚动条的 `scrollbar-width: thin`，优化 Windows 半透明胶囊滚动条观感。
  - 为 Windows 桌面程序嵌入 **Per-Monitor V2 高 DPI 感知清单**（含长路径支持），并将 Windows/Linux 托盘图标采样提升至 64×64，消除高缩放任务栏下图标与右键菜单模糊。
- **2K / 4K / 带鱼屏大屏布局与比例升级**
  - 新增 `>= 1680px` 与 `>= 2160px` 大屏响应阶梯，平滑扩展侧边栏宽度（`232px` → `248px` → `260px`）、正文基础字号与页边距，并修复 `App.vue` 侧边栏内联宽度未消费 `--sidebar-width` 的问题。
  - 统一首页、书架、知识库、代码仓、Wiki 配置、任务中枢与时光机的大屏居中容器宽度：修复 Wiki 配置页标题与内容错位及右侧大片留白，限制 Wiki 专题文章单行阅读宽为 `900px`，大屏下同步放大书架封面与扩展 AI 工作台对话/输入框栏宽（`800px` → `920px` → `980px`）及多栏工作区比例。

### Engineering

- 新增 GitHub Actions `backend-windows`（`windows-latest`）常驻 CI 门禁，持续验证 Windows 编译、desktop clippy、全部 531 项 Rust 单元测试与 Python 脚本语法检查。

## [1.0.0] - 2026-12-28

Skerry 首个正式稳定版本发布 —— **Your private sanctuary of clarity.**

### Added

- **跨平台桌面托盘应用与一键安装包**
  - 新增零 WebView 冗余的轻量原生托盘宿主 `skerry-desktop`：支持 macOS（Apple Silicon `arm64` / Intel `x64` `.dmg`）、Windows（`x64` NSIS 安装器与便携 `.zip`）、Linux（`amd64` `.deb` 与 `.tar.gz`）以及各平台独立 CLI 归档。
  - 双击手动启动后自动在默认浏览器打开 Skerry；开机自启自动使用 `--background` 静默驻留托盘；托盘支持一键切换「允许局域网访问（手机/平板）」、复制本地/局域网地址、重启服务、打开数据目录与日志、查看使用手册及「关于 Skerry」。
- **阅境轩（Reader）**
  - 原生支持本地 **Markdown 文件夹**、**PDF** 与 **EPUB** 书架登记，原文严格只读、不迁移。
  - 完整 CommonMark / GFM、表格、代码高亮、KaTeX 行内/块级数学公式、含公式 Mermaid 图表缩放查看、Obsidian Callout 与本地链接跳转、H1–H6 实时目录。
  - PDF 虚拟化按需渲染与进度恢复、划词工具栏、三格式统一书签笔记、沉浸阅读与目录文件快速检索。
- **每书独立 LLM Wiki 与原生 `dsh` 工作台**
  - 独立只读知识 MCP（`/v1/mcp/knowledge`，Streamable HTTP）提供 6 个版本校验与显式范围工具。
  - 5 大内置可编辑文件式 Native Skills（`~/.skerry/skills/`）：`skerry-ingest`（自动分层编译 + `check_coverage.py` / `pack_drafts.py`）、`skerry-knowledge`（三段检索漏斗 + 一键 File-Back 沉淀）、`skerry-research`（四阶段 STORM 研究 + `audit_report.py`）、`skerry-lint`（知识库健康体检 + `lint_wiki.py`）、`skerry-presentation`（零依赖纯 Python OOXML 原生 PPTX 编译器 `build_deck.py` + `audit_deck.py`）。
  - 单页与批量草稿导入校验、原文摘录服务端锚定、人工审核发布与修订历史回滚。
- **时光机（Timeline）**
  - 轻量 Markdown 图文流、剪贴板直接粘贴图片（单条最多 9 张 / 20 MB）、独立原图目录与可配上限的 LRU 缩略图缓存、关键词防抖检索、日期范围与标签筛选、版本冲突保护编辑与删除。
- **任务中枢（Tasks）**
  - 短期待办与长期目标双尺度管理、多级子任务树（支持拖拽调整层级并防循环）、节点级进展记录与完成度计算、受管附件管理、归档筛选与月历连续跨天日程条。
- **首页工作台、代码仓与桌面级快捷交互**
  - 首页聚合概览、1 秒快捷记小记 / 问工作台输入栏、零数据首次上手三步引导卡。
  - 全局搜索与指令面板（`⌘K` / `Ctrl+K`，支持 `>` 指令模式与跨模块检索）。
  - 本地 Git 代码仓管理（分支、脏状态、语言占比、最近提交、一键 VSCode 打开、可视化目录选择器与安全移出列表）。
  - 「关于 Skerry」弹窗（运行状态、版本、数据目录、诊断信息一键复制、手册与仓库链接）。
  - 浅色 / 深色 / 护眼三主题与 Apple-native Liquid Glass 材质体系，完整覆盖桌面与手机响应式界面。
- **CLI 与运维能力**
  - 完整命令：`skerry start`、`skerry stop`、`skerry restart`、`skerry status`、`skerry config`、`skerry version`、`skerry --config <path>`、`skerry migrate-data`、`skerry migrate-timeline-images`。
  - 启动日志自动大小轮转（>10 MB 轮转为 `skerry.log.1`）。
- **产品官网、使用手册与在线交互沙盒**
  - 独立静态站点（`website/`），内置无需后端的全功能离线交互沙盒、完整使用手册与 LLM Wiki 架构白皮书。

### Security

- 收紧 HTTP CORS 策略：仅允许同源、本机回环开发源与显式 `SKERRY__SERVER__CORS_ORIGINS`，彻底阻断外部恶意网页跨域读取本地接口与文件。
- 默认绑定地址收口为 `127.0.0.1:9876`（本机回环），局域网访问改为显式一键开启；新增 `SECURITY.md` 安全策略。
- 桌面单实例检查改用 `/v1/health` 身份探测，防止端口被其他程序占用时误打开非 Skerry 服务。
- Release 流水线自动产出所有跨平台安装包的 `SHA256SUMS.txt` 校验文件。

### Changed & Cleaned

- 移除误追踪的根目录 `node_modules/`、未使用根 `package.json` 及已退役的 Qdrant `docker-compose.yml`。
- 统一备份下载文件名为 `skerry-backup.sqlite3`，补齐 MIT `LICENSE`、`CONTRIBUTING.md`、GitHub Issue/PR 模板与 CI 自动化门禁。
