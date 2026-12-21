# 引用、分页与检索技巧

## 工具速查

| 需求 | 工具与关键参数 |
|---|---|
| 仅当未提供库 ID 时发现可访问库 | `knowledge_list_bases`（`offset` / `limit`） |
| 读取用途、全书导览与主题图谱目录 | `knowledge_get_context`（返回 `overview`、目录项含 `outgoing_links` / `incoming_link_count`） |
| 精准检索主题或原文片段 | `knowledge_search`（显式 `knowledge_base_ids` + 可选 `kinds: ["topic"|"source"]`、`document_id`、`path_prefix`） |
| 读取已发布主题/条目正文与关系 | `knowledge_get_page`（`page_id`、`kind`、`revision`、`offset_chars`、`metadata_offset`） |
| 浏览文档目录大纲或某文档片段 | `knowledge_list_sources`（`include_outline=true` 一次拿全书字数与章节标题；传 `document_id` 列片段） |
| 精读指定版本原文与相邻定位 | `knowledge_read_source`（单次支持高达 `12,000` 字符；传 `source_span_id` + 精确 `source_version_id`） |

`kind=topic`（已发布主题）与 `kind=entry`（历史条目）的 ID 和修订号不可互换；参数 `revision` 一律按字符串传入。

## 规避 FTS `OR` 噪音的查询策略

当前全文检索对中文按 bigram 切分并以 `OR` 组合，直接输入一整句提问会引入大量弱相关命中：

- **错误示例**：`"为什么大模型推理中 KV Cache 会导致显存碎片以及 PagedAttention 怎么解决"`（拆出几十个高频双字词，极易撞上候选上限）。
- **正确做法**：拆成 2–3 次短查询：
  1. `"PagedAttention"` 或 `"分页"`
  2. `"KV Cache 碎片"`
  3. 英文原词 / 缩写（如 `"block table"`, `"prefill"`）
- 命中后观察 `locator.heading_path`、`previous_span_id`、`next_span_id`，顺着相邻 span 补读完整论证，比盲目重复搜索更快更准。

## 分页与版本核对纪律

- 通过返回的 `has_more` 和 `next_offset_chars` 判断是否读完，切勿把 240 字预览或单次 4,000 字片段当成全文。
- 偏移量一律按 **Unicode 字符计数**，不是 UTF-8 字节数。
- `knowledge_get_page` 的正文（`offset_chars`）与来源/关系元数据（`metadata_offset`）分页独立，正文读完不代表引用列表已枚举完。
- 遇到 `Source version changed` 冲突时，重新通过 `knowledge_list_sources` 或 `knowledge_search` 取得最新 `source_version_id` 后再读取，**禁止把两个版本的文字拼成同一条证据**。
- `current_source_url` 指向当前本地文件，不能描述为永久不变的历史版本链接；历史版本身份以 `source_version_id` 和字符/行号范围为准。
