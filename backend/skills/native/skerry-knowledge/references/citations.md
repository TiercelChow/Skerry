# 引用、分页与版本

## 选择合适的阅读入口

| 需求 | 工具与定位信息 |
|---|---|
| 发现允许访问的库 | `knowledge_list_bases`，继续 `offset` / `limit` |
| 阅读用途、建模说明与目录 | `knowledge_get_context`，目录使用 `offset`，配置正文使用 `offset_chars` |
| 找候选材料 | `knowledge_search`，显式 `knowledge_base_ids`，保留结果 `kind` |
| 阅读已发布知识页 | `knowledge_get_page`，使用 `page_id`、`kind` 和返回的 `revision` |
| 浏览来源文档与片段 | `knowledge_list_sources`；提供 `document_id` 后返回片段 ID 和来源版本 |
| 核对原文 | `knowledge_read_source`，传入 `source_span_id` 与精确的 `source_version_id` |

`kind=topic` 是已发布主题；`kind=entry` 是已有编译条目。两者的 ID 和修订号不能互换。
工具参数中的 `revision` 是字符串；旧条目的数值修订号应按字符串传入。

## 继续读取

- 以工具返回的下一偏移和 `has_more` 判断是否还有正文，不用预览长度推断全文长度。
- 来源正文位于 `span.content`；知识正文和配置正文使用 `content_md`。
- 字符偏移按 Unicode 字符计数，不是 UTF-8 字节数；中文、表情和换行都影响范围。
- `knowledge_get_page` 的正文偏移为 `offset_chars`；来源和关系元数据另用 `metadata_offset`。
- 来源与关系各有分页信息，不能因为正文读完就认为引用也已枚举完。
- `knowledge_get_context` 中每份配置都有自己的正文长度与继续读取信息；目录分页独立。
- 请求大小遵循工具公布的单次限制。需要更多内容时继续读取，不把响应保护解释成研究预算。

## 从候选到引用

检索结果中的 `preview_only`、`candidate_only` 或相近标记说明它仍是候选。
先读对应正文，再判断它是否支持当前论断；命中同一个关键词并不等于支持同一个结论。

记录原文的文档 ID、片段 ID、版本、相对路径、实际读取行号及字符范围。
保留“作者提出某种解释”与“该解释已经得到验证”的区别。
一个结论依赖多个条件时，引用应覆盖这些条件；单个例子不能自动支持普遍规律。

来源已变更时，重新读取当前版本并检查相关论断；旧页引用旧版本的事实应保留为历史信息。
若当前只读接口无法取得某个历史正文，明确这个限制，不用当前文字冒充旧版内容。
`current_source_url` 适合帮助用户打开当前文档；版本身份仍由版本 ID 和范围记录承担。
