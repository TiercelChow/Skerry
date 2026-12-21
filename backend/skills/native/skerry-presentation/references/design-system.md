# Skerry 演示文稿设计系统与 14 版式速查

本设计系统内置于 `scripts/build_deck.py`（16:9 宽屏 `13.333 × 7.5 in`，安全边距 `0.65 in`，显式 `<a:ea typeface="PingFang SC"/>` + `<a:latin>` 双字体声明，杜绝中文字体回退错位）。

## 一、四套精选主题（按内容气质选择，拒绝廉价蓝紫渐变）

| `theme` 值 | 气质与配色 | 推荐场景 |
| :--- | :--- | :--- |
| `editorial_light`（默认） | 暖象牙底 `#FAF8F5` + 墨黑 `#18181B` + 琥珀棕 `#B45309` / 钴蓝 `#1D4ED8` | 书籍知识综合、学术原理讲解、读书分享 |
| `executive_slate` | 瓷白底 `#F8FAFC` + 深岩灰 `#0F172A` + 墨绿 `#0F766E` / 靛蓝 `#2563EB` | 技术方案选型、架构评审、管理层决策汇报 |
| `studio_dark` | 深炭底 `#111318` + 柔白 `#F4F4F5` + 琥珀金 `#F59E0B` / 冰蓝 `#38BDF8` | 主题演讲、工程深潜、发布会风格分享 |
| `warm_paper` | 纸张米白 `#FBF7F0` + 浓缩咖 `#27201C` + 森林绿 `#166534` / 勃艮第红 `#9F1239` | 人文社科、长文思辨、读书笔记分享 |

如需品牌定制，可在顶层传入 `theme_overrides`（如 `{"accent": "0D9488"}`），但整套幻灯片主辅强调色不超过 2 个。

## 二、14 种内容驱动版式映射表

**铁律**：按信息关系选版式；**任意两页相邻内容页不得重复同一 `layout`**；没有真实数据绝不用 `metric` / `chart`，没有可核对原话绝不用 `quote`。

| `layout` | 适用信息关系 | 专属核心字段 |
| :--- | :--- | :--- |
| `cover` | 封面 | `kicker`, `title`, `subtitle`, `meta` |
| `section` | 章节过渡页（深色高对比节奏切换） | `number` (如 `"02"`), `title`, `takeaway` |
| `statement` | 强判断 / 核心论点 + 2–3 个支撑支柱 | `headline` (核心大字判断), `points` (2–3 条支撑) |
| `metric` | 1–3 个改变判断的关键量化指标 | `metrics: [{label, value, detail}]`, **`context`** (必填口径), `points` |
| `split` | 两方案 / 两组观点 / 利弊同维度对照 | `left: {title, summary?, points[]}`, `right: {title, summary?, points[]}` |
| `grid` | 3 列或 2×2 模块化结构（最多 4 张卡） | `cards: [{tag?, title, body}]` (`body` 可为短文或 2–3 条列表) |
| `process` | 3–5 步严格先后顺序的流水线/机制 | `steps: [{title, detail}]`, `note?` |
| `state_change` | 改造前瓶颈 → 关键机制变更 → 变化后效果与代价 | `before: {title?, points[]}`, `change: {title?, points[]}`, `after: {title?, points[]}` |
| `chart` | 2–7 个同口径数值的原生条形图 + 右侧解读 | `chart: {title?, unit?, context, data: [{label, value, highlight?}]}`, `points?` |
| `table` | 多维度结构化方案对比表（建议 ≤5 列 × 5 行） | `table: {headers[], rows[][], highlight_col?, context?}` |
| `timeline` | 多资源泳道 × 时序阶段的并发/重叠/等待示意 | `stages[]` (≤6), `lanes: [{name, blocks: [{start, span, label, kind}]}]`, `context?` |
| `figure` | 嵌入高清自定义图表/架构图 PNG + 右侧图解 | `image` (相对 spec 的 PNG/JPG 路径), `caption?`, `notes_title?`, `points?` |
| `quote` | 值得单独呈现的原书/一手原话 + 评析 | `quote`, `attribution`, `commentary?` |
| `summary` | 收束核心结论 + 右侧深色下一步行动栏 | `points[]` (≤4), `next_steps[]` (≤3，可选) |

### 通用页面字段（除 `cover` / `section` 外均支持）
- `kicker`：左上角小眉标（章节定位，如 `"02 · 核心机制"`）
- `title`：结论式标题（Action Title，建议 ≤ 26 中文字）
- `takeaway`：副标题/核心收获句（补充条件或边界，不复述标题，建议 ≤ 45 中文字）
- `citations` / `source_note`：页脚简洁来源标记（如 `["[S1]", "[S3]"]` 或 `"来源：ch03.md L42-88"`）
- `speaker_notes`：演讲者备注（2–5 句自然讲述词，包含展开解释与衔接下一页的话术）
- `source_details`：完整可追溯路径、版本 ID 与行号列表（自动写入备注末尾）

## 三、反 AI 味（Anti-Slop）红线

1. **禁止文字墙**：单页上屏正文建议 ≤ 120 等效中文字，超 200 字必须拆页或把细节下沉到 `speaker_notes`。
2. **禁止假装饰**：不用无意义几何波浪、装饰图标或空洞三段式口号填空；留白是高级感来源，保持 30–40% 呼吸空间。
3. **禁止“冒号短语”失效**：列表项推荐使用 `短关键词：核心说明` 格式，编译器会自动加粗前置关键词提升扫读速度。
4. **图表与指标必带口径**：`metric` 和 `chart` 必须填写真实测量条件（版本、样本量、并发、基线或明确写“来源未提供测试条件”）。
