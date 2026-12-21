---
name: skerry-presentation
description: 在原生 dsh 中按“受众对齐→证据核实与金字塔故事板→声明式设计系统编译原生可编辑 PPTX→几何/中文溢出/视觉接触表闭环 QA”四阶段协议制作高质量、无排版崩坏的演示文稿。
---

# 高质量演示文稿制作（skerry-presentation）

拒绝“把报告硬塞进模板”“满屏要点列表”“AI 蓝紫渐变千篇一律”“中文换行越界重叠”。
通过**金字塔故事板锁定 + 内置零依赖 OOXML 编译器（14 种内容版式 × 4 套主题 × 显式 `<a:ea>` 中文字体）+ 确定性几何与视觉接触表 QA 闭环**，稳定交付原生可编辑、叙事锋利、视觉克制、证据可追溯的 `.pptx`。

## 工作区结构

在工作区建立专题目录 `deck-work/<topic-slug>/`，保证所有稿件可检查、可快速增量修改：

```text
deck-work/<topic-slug>/
├── 00-brief.md          # Stage 0：受众、沟通目标、场景与主题选择
├── 01-storyboard.md     # Stage 1：全稿叙事主线、逐页 Action Title、版式映射与证据清单
├── 02-deck-spec.json    # Stage 2：声明式 PPTX 规格文件（支持一键改主题/调布局重编）
├── assets/              # 可选：matplotlib 高清定量图脚本与 300 DPI PNG
├── <title>.pptx         # 编译生成的原生可编辑演示文稿
├── contact-sheet.png    # Stage 3：整套缩略图视觉接触表
└── audit-report.md      # Stage 3：几何越界、碰撞、中文溢出与节奏审计报告
```

## Stage 0：明确沟通任务（`00-brief.md`）

- 确认 4 个高杠杆决策点：**目标受众**、**沟通目的（理解机制 / 支撑选型决策 / 汇报进展）**、**使用场景（现场讲述 vs 独立阅读）**、**视觉主题**（默认按内容选：`editorial_light` 书籍/学术综合、`executive_slate` 架构/决策对比、`studio_dark` 技术深潜演讲、`warm_paper` 人文/读书笔记）。
- 若存在会明显改变整份稿件结构或深度的歧义，用原生 `userQuestions` 提 **2–3 个简洁选择题**；若需求已明确，直接写 `00-brief.md` 进入下一阶段。

## Stage 1：核实证据与锁定金字塔故事板（`01-storyboard.md`）

1. **只用核实过的一手证据**：
   - 已知 `knowledge_base_id` 时直接调 `knowledge_get_context`（先读编译主题目录与图谱），再用 `knowledge_get_page` 与 `knowledge_read_source`（单次可读 12,000 字）核实所有进入幻灯片的数字、公式、边界条件与反例。
   - **绝不编造数据、绝不补全缺失指标、绝不脱离单位/样本/版本口径对比数字**。
2. **先写故事板，再做页面（SCQA + Assertion-Evidence）**：
   - 封面标题像材料名称，不机械照抄提问；每页只承担**一个独立沟通职责**，相邻页有明确承接关系。
   - **结论式标题（Action Title）**：内容页标题必须表达本页要成立的判断或核心对象（例如“分页管理将 KV 显存碎片率从 60% 降至 <4%”），**严禁使用“背景”“概述”“分析”“总结”等空洞标签**。
   - **按内容关系选版式，相邻内容页不重复**：从 [设计系统与 14 版式速查](references/design-system.md) 中为每页匹配最贴合的版式（`cover` / `section` / `statement` / `metric` / `split` / `grid` / `process` / `state_change` / `chart` / `table` / `timeline` / `figure` / `quote` / `summary`）。
   - **严格控制上屏密度**：每页正文控制在 **≤ 90–140 等效中文字**（一句话 15–25 字，单卡 ≤ 3 条短要点）；所有口头展开、推导细节和完整路径/版本坐标放入 **`speaker_notes`** 与 **`source_details`**。
   - 关键反例、代价与失效条件必须进入主叙事，不能只藏在备注里。

## Stage 2：编写声明式规格并编译 `.pptx`（`02-deck-spec.json`）

- 参照 [deck-spec 示例模板](templates/deck-spec.json) 与 [设计系统与 14 版式速查](references/design-system.md) 编写 `02-deck-spec.json`。
- 若需要复杂多曲线/散点/热力定量图，先用 `matplotlib` 产出与当前主题底色/强调色一致的 300 DPI PNG（保存在 `assets/`，保留 `.py` 绘图脚本），再通过 `figure` 版式嵌入（自动等比缩放不拉伸）。
- 运行内置零依赖编译器生成 100% 原生可编辑 `.pptx`（支持中英双字体 `<a:ea>`/`<a:latin>`、自动安全字号微调、原生表格与演讲者备注）：
  ```bash
  python3 <skill_dir>/scripts/build_deck.py deck-work/<slug>/02-deck-spec.json -o deck-work/<slug>/<title>.pptx
  ```
- 若用户明确提供已有 `.pptx` 模板要求在其上增量编辑，再保留原模板资产进行修改，不强行覆盖。

## Stage 3：确定性 + 视觉接触表闭环 QA（绝不盲交）

编译完成后，**必须运行审计脚本并生成视觉接触表**：

```bash
python3 <skill_dir>/scripts/audit_deck.py deck-work/<slug>/<title>.pptx \
  --spec deck-work/<slug>/02-deck-spec.json \
  --contact-sheet deck-work/<slug>/contact-sheet.png \
  --output deck-work/<slug>/audit-report.md --strict
```

1. 检查 `audit-report.md`：
   - **所有 Error（OOXML 断链、画布越界、前景元素重叠）必须归零**；
   - 逐项处理 Warning：**中文纵向溢出风险**（精简上屏文字或拆页）、**空洞标题**、**连续重复版式**、**高密度文字墙（>260 等效中文字）**、**数据页缺少 `context` 口径或来源**、**缺少 `speaker_notes`**。
2. **检查 `contact-sheet.png`**：查看整套幻灯片的留白比例、版式节奏变化与红框告警，对照 [演示检查说明](references/slide-review.md) 做一轮视觉与叙事精修，改完 `02-deck-spec.json` 后重新编译并复审，直至清零问题。

## Stage 4：交付与迭代

- 交付最终 `.pptx`（让 Skerry 工作台渲染真实可翻页预览），同时在回复中告知 `01-storyboard.md`、`02-deck-spec.json`、`contact-sheet.png` 与 `audit-report.md` 路径、核心主线及已知证据边界。
- 后续用户要求修改单页、增删内容、切换深浅主题或精简文字时，**直接基于现有 `02-deck-spec.json` 增量修订、重编并重跑 `audit_deck.py`**，不重写脱节的新稿。

知识 MCP 只读；制作演示文稿不会自动发布或修改 Wiki。
