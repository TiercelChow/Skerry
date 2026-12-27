# Contributing to Skerry

感谢你对 **Skerry** 的兴趣！欢迎通过 Issue、Discussion 或 Pull Request 参与共建。

## 开发环境准备

- **Rust**：最新稳定版 toolchain（含 `rustfmt` 与 `clippy`）
- **Node.js**：22.18+ 与 npm
- **Python 3**：用于验证内置 Native Skills 配套脚本（零第三方依赖）
- **Linux 桌面托盘构建依赖**（仅在 Linux 上编译 `--features desktop` 时需要）：
  ```bash
  sudo apt-get install -y libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
  ```

## 本地开发流程

```bash
# 1. 安装前端依赖（首次）
cd frontend && npm ci && cd ..

# 2. 终端 1：启动 Rust 后端（默认监听 127.0.0.1:9876）
cd backend && cargo run -- start --foreground

# 3. 终端 2：启动 Vue 前端热重载（Vite :5173，代理 /v1 到 9876）
cd frontend && npm run dev
```

使用独立临时数据目录进行隔离测试，避免影响个人日常数据：

```bash
SKERRY_DATA_DIR=/tmp/skerry-dev cargo run -- start --foreground
```

## 提交前必须通过的检查

所有 PR 在合入 `main` 前都需要通过以下检查（与 `.github/workflows/ci.yml` 一致）：

```bash
# 后端格式、静态检查（含 desktop 特性）与测试
cd backend
cargo fmt -- --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features desktop -- -D warnings
cargo test

# 前端测试与类型/生产构建
cd ../frontend
npm test
npm run build

# 官网测试与构建
cd ../website
npm test
npm run build

# 后端脚本与 Skills Python 语法检查
cd ..
node --test backend/scripts/*.test.mjs
python3 -m py_compile backend/skills/native/*/scripts/*.py
```

## 编码与架构约定

- **严格本地边界**：Skerry 以 SQLite（`~/.skerry/skerry.db`）和本地受管目录为事实来源，不引入外部云依赖，不回写或迁移用户原始书籍文件。
- **分层依赖**：`api/` → `core/` → `infra/`，禁止反向依赖；生产代码避免 `.unwrap()` / `.expect()`。
- **安全约束**：不得放宽 CORS 到通配 `Any`，不得将默认监听改为公网可访问且无提示。
- **Commit 规范**：采用 [Conventional Commits](https://www.conventionalcommits.org/)（如 `feat(reader): ...`、`fix(desktop): ...`、`docs(readme): ...`）。

## 提交 Pull Request

1. 从 `main` 切出清晰命名的特性/修复分支（如 `feat/reader-search`、`fix/tray-autostart`）。
2. 为新增功能或 Bug 修复补充对应的单元测试或回归测试。
3. 遵循 PR 模板填写改动背景、验证步骤与截图（如涉及 UI 改动）。
