# Wiki 草稿导入格式与确定性打包规范

知识 MCP 只读。Skerry 支持两种用户显式导入端点：
- **批量变更包导入（推荐）**：`POST /v1/knowledge/bases/{base_id}/topics/import-batch`（支持一次导入全书多篇主题 + 双向 `links` + 全书导览 `overview`）
- **单页导入**：`POST /v1/knowledge/bases/{base_id}/topics/import`

## 推荐工作流：写 Markdown + Frontmatter → 运行 `pack_drafts.py`

不要手算 Unicode 字符 `offset` / `length`。请按以下两步产出零错误导入文件：

### 1. 缓存读过的原文片段（`sources-cache/`）

每次调用 `knowledge_read_source`（单次最多可读 `12,000` 字符）后，将返回结果保存到 `wiki-work/<base_id>/sources-cache/<span_id>.json`。

### 2. 在 `drafts/<slug>.md` 编写带 Frontmatter 的草稿

在 `sources` 中直接贴入原文精确摘录 `quote`（或跨长段时写 `quote_start` + `quote_end`），`scripts/pack_drafts.py`（以及 Skerry 服务端导入接口）均支持确定性换算精确 Unicode `offset` 和 `length`：

```yaml
---
title: "KV Cache 分页管理"
category: mechanism
aliases: ["PagedAttention", "分页 KV 缓存"]
links:
  - target: "显存碎片与吞吐瓶颈"
    relation: "解决的问题"
    reason: "分页机制直接消除连续预分配导致的内部与外部显存碎片"
sources:
  - document_id: "doc-1"
    span_id: "span-12"
    version_id: "ver-3"
    quote: "将连续的 KV 张量切分为固定大小的物理块，通过块表实现按需映射。"
---

# KV Cache 分页管理

核心思想是将逻辑连续的 KV 序列映射到非连续的物理显存块中 [S1]。
```

- 仅当更新已有页面时填写 `page_id` 与 `expected_revision_id`（存在未发布草稿时必须取草稿修订号，不能用旧发布版本冒充；禁止猜测修订号）。
- 如需复杂元信息，也可使用同名 JSON 侧车 `drafts/<slug>.meta.json` 覆盖 frontmatter。

### 3. 运行脚本生成最终导入包

```bash
python3 <skill_dir>/scripts/pack_drafts.py wiki-work/<base_id> --strict
```

脚本会产出：
- **`import-bundle.json`**：直接兼容 Skerry 批量导入（`{"overview": "...", "pages": [...]}`），每页均包含 `title`、`markdown`、`sources` 与结构化 `links`（`[{"target_title": "...", "reason": "..."}]`），用户在 Wiki 页面一次选文件即可整批导入审核。
- **`imports/<slug>.json`**：单页独立导入文件（便于单独重导某一页）。

## Skerry 服务端硬校验约束（脚本已内置同步校验）

- `title`：非空，最多 **120** Unicode 字符。
- `markdown`：非空，最多 **12,000** Unicode 字符；正文中必须至少出现 1 个有效 `[S<n>]`（代码块、链接和图片内的标记不计入）。
- `sources`：**1–24** 项；每项支持 `(offset, length)` 或 `quote` / `quote_start`+`quote_end`，单段 **1–12,000** 字符，单页合计不超过 **20,000** 字符；所有 `document_id`、`span_id`、`version_id` 必须与当前版本完全一致。
- `links`（可选）：最多 **24** 条，每项提供 `target_title` 或 `target_page_id` 及 `reason`；导入时自动解析目标 ID 并写入主题图谱（延伸阅读与反向链接）。
- 批量导入 `import-batch`：单批 **1–60** 篇草稿，`overview` 最多 **8,000** 字符，整批原子校验提交（任一页失败则整批回滚并标明具体失败页）。
- 遇版本冲突或来源失效时，必须重新读取当前原文并修订草稿，禁止通过删除校验字段绕过冲突。

导入只形成待审核草稿，发布由用户另行决定；草稿打包成功不能描述为已经导入或发布。
