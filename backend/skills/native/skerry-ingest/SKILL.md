---
name: skerry-ingest
description: 在原生 dsh 中按 Karpathy LLM Wiki 编译范式把书籍或资料库编译为互联、可核实、可增量维护的 Wiki 草稿包，支持整库分档 Map-Reduce、单源增量更新、问答/研究回流草稿与确定性脚本校验打包。
---

# Wiki 编译与增量维护（skerry-ingest）

将不可变原文编译为**互联、跨章节贯通、每条关键论断均可回溯原文版本**的 Wiki 草稿。知识 MCP 只读，所有草稿先落盘工作区并经确定性脚本校验，再由用户显式导入与发布。

## 第一步：路由工作模式

根据用户指令和当前知识库状态，选择对应模式执行：

1. **首次整库冷启动**（知识库尚无已发布主题，或用户要求全库重建）：
   - 先拉取全库清单计算可读总字数，按体量**自动分档**：
     - **小型库（可读总字符 ≤ 50,000）**：单代理按文档逐源精读，每读完 1 份文档立即落盘章节证据卡并更新关联主题。
     - **中大型库（可读总字符 > 50,000）**：启用 **dsh 并行子代理 Map-Reduce**（见 [整库 Map-Reduce 指南](references/whole-library.md)），禁止单会话硬吞全书导致上下文压缩遗忘。
2. **增量维护**（已有已发布 Wiki，部分来源新增/更新/删除）：
   - 仅精读发生变更或尚未覆盖的来源，遵循 **Karpathy 单源增量纪律**：识别受影响的 3–10 个关联主题，只更新受影响页面、链接与 `log.md`，保留未变页面的有效结构与人工修订。
3. **问答 / 研究回流（File-Back）**（用户要求把本次问答或研究结论沉淀为 Wiki 草稿）：
   - 直接复用本会话已核实的原文坐标与版本，按主题整理为 1–3 篇独立草稿（新建或修订已有页），走脚本校验并生成导入文件。

## 第二步：初始化标准工作区

在工作区建立固定目录 `wiki-work/<base_id>/`（便于断点续跑与后续增量复用）：

```text
wiki-work/<base_id>/
├── manifest.json          # 全库文档/版本/字数/覆盖状态清单
├── catalog.json           # 当前已发布主题目录快照
├── sources-cache/         # 缓存读取过的原文 span JSON（供脚本自动算 offset/length）
├── book-map.md            # 全书结构地图与主题规划
├── notes/                 # 逐文档抽取的结构化章节证据卡（doc-<id>.md）
├── drafts/                # 可阅读的 Markdown 主题草稿（含 frontmatter）、overview.md、index.md
├── imports/               # 脚本校验生成的 Skerry 确定性导入 JSON（<slug>.json）
├── import-bundle.json     # 汇总包（含 overview、links、分类与校验结果）
├── coverage-report.md     # 脚本生成的覆盖率报告
├── pack-report.md         # 脚本生成的校验与图谱报告
└── log.md                 # 追加式维护日志（## [YYYY-MM-DD] ingest | ...）
```

## 第三步：建立完整来源视野与上下文

- 若提示词已提供 `knowledge_base_id`，直接调用 `knowledge_get_context`（一次即可读取用途说明 `knowledge.md`、已有 `overview`、已发布目录及主题间 `outgoing_links` / `incoming_link_count`），保存目录到 `catalog.json`。
- 调用 `knowledge_list_sources(include_outline=true)` 分页枚举**全部**当前文档及其字数（`total_chars`、`total_library_chars`）和一级/二级章节标题（`headings`），快速判断 5 万字分档阈值；再按需逐文档列出可读片段（`document_id`），写入 `manifest.json`（每项含 `document_id`, `relative_path`, `version_id`, `total_chars`, `status`, `linked_topics`, `reason`）。
- **硬规则**：
  - `knowledge_search` 只能找线索，不能代替 `knowledge_list_sources` 的全库清单。
  - 预览（`preview_only` / `candidate_only`）绝不能冒充已读正文；必须用 `knowledge_read_source` 携带精确 `source_version_id` 分页读完完整段落、公式、表格与条件。
  - 每读完一个关键 span，将原文内容按 `{"span_id", "document_id", "version_id", "offset_chars", "content"}` 存入 `sources-cache/<span_id>.json`，让后续打包脚本自动计算精确 Unicode 偏移量。

## 第四步：抽取证据与跨章综合成页

- **先建地图（`book-map.md`）**：根据 `knowledge.md` 建模规则与全书目录，规划**围绕读者理解的知识主题**（核心概念 / 关键机制 / 对比权衡 / 案例实证 / 跨章综合），**禁止“一个文件一篇摘要”式机械照搬原书目录**。
- **逐源抽取（`notes/doc-<id>.md`）**：主代理（小型库）或并行子代理（> 5 万字库）逐文档精读，抽取定义、原理、公式/数据、前提条件、反例与原文锚点句，并实时更新 `manifest.json` 的 `status`（`read` / `reused` / `excluded` / `unreadable`）。
- **跨章综合写草稿（`drafts/<slug>.md`）**：按 [主题草稿模板](templates/topic-draft.md) 撰写：
  - 单页聚焦一个独立知识单元，建议 **600–2,500 字**（Skerry 硬上限 12,000 字 / 12 条来源），过大则拆分为子主题并互链。
  - 正文包含清晰的行内引用 `[S1]`、前提/适用条件、跨章节语境差异；冲突观点保留双方依据，自行推断显式标注。
  - 在 frontmatter 中填写 `category`、`aliases`、`links`（关联其他草稿或已有已发布主题），正文末尾保留 `[[关联主题]]` 延伸阅读，避免孤立页。
  - 同步生成 `drafts/overview.md`（全书概念地图）与 `drafts/index.md`（按类分组的目录路由表），并向 `log.md` 追加本次操作记录。

## 第五步：确定性脚本校验与打包（禁止手算偏移）

**永远不要靠肉眼手算 Unicode `offset` / `length` 或手动检查 `[S1]` 编号。** 草稿写完后，调用本 Skill 目录下的确定性脚本（路径相对于本 `SKILL.md` 所在目录）：

1. 检查覆盖率：
   ```bash
   python3 <skill_dir>/scripts/check_coverage.py wiki-work/<base_id> --output wiki-work/<base_id>/coverage-report.md --strict
   ```
   若存在未读文档（`pending`）或已读未关联主题的文档，先补读或补充排除原因，再继续。
2. 自动换算引用坐标、校验合同、检查图谱断链并打包导入 JSON：
   ```bash
   python3 <skill_dir>/scripts/pack_drafts.py wiki-work/<base_id> --strict
   ```
   - 脚本会依据 `sources-cache/` 中的原文把 frontmatter 里的 `quote` / `quote_start`+`quote_end` 精确换算为 Unicode `offset` / `length`；
   - 校验标题、字数、来源上限、`[S<n>]` 合法性与跨页链接，输出 `imports/<slug>.json`、`import-bundle.json` 与 `pack-report.md`。
   - 若脚本报错（`FAIL`），根据 `pack-report.md` 逐项修正草稿并重跑直至全部 `PASS`。

详细格式与校验规则见 [Wiki 草稿导入格式](references/import-format.md)。

## 第六步：交付与人工审核边界

交付时向用户清晰列出：
1. 本次覆盖边界（已读/复用/排除/未覆盖文档数与覆盖率报告路径）；
2. 新增、拟更新与复用的主题清单，以及新建的交叉关联结构；
3. 未解决的观点冲突、待核实问题与局限性；
4. 可直接导入的文件位置：`wiki-work/<base_id>/imports/*.json` 与可读稿 `drafts/`。

知识 MCP 只读，文件写入成功不等于导入或发布；导入与发布由用户在 Skerry 中显式审核完成。
