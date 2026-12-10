use super::*;
use crate::infra::book_wiki_store::{ResearchAuthorCheckpoint, ResearchChapter};
use crate::models::book_wiki::ResearchSectionCheck;

#[path = "argument_review.rs"]
mod argument_review;
use argument_review::ArgumentReview;
#[path = "chapter_patch.rs"]
mod chapter_patch;
use chapter_patch::ChapterPatch;
#[path = "outline_review.rs"]
mod outline_review;
use outline_review::OutlineReview;

pub(super) fn outline_review_rules() -> &'static str {
    outline_review::RULES
}

pub(super) fn argument_rules() -> &'static str {
    argument_review::RULES
}

pub(super) fn patch_rules() -> &'static str {
    chapter_patch::RULES
}

pub(super) const RULES: &str = include_str!("../../../../prompts/wiki/research-long.md");
pub(super) const EDITORIAL_RULES: &str =
    include_str!("../../../../prompts/wiki/report-editorial.md");
const MIN_CHAPTER_BODY: u32 = 512;
const MAX_CHAPTERS: usize = 24;
const EDIT_INPUT_RESERVE: u64 = 1_500;
const MAX_EDITORIAL_REVISIONS: usize = 2;
const MAX_OUTCOME_CHARS: usize = 600;
const MAX_THESIS_CHARS: usize = 1200;
const MAX_ARC_CHARS: usize = 2400;
const MAX_PURPOSE_CHARS: usize = 2000;
const MAX_EXAMPLE_CHARS: usize = 1600;
const INITIAL_BODY_TOLERANCE: u64 = 3;
const REWRITE_BODY_TARGET: u64 = 2;
const REWRITE_BODY_TOLERANCE_NUMERATOR: u64 = 5;
const REWRITE_BODY_TOLERANCE_DENOMINATOR: u64 = 2;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct WritingOutline {
    reader_outcome: String,
    thesis: String,
    narrative_arc: String,
    #[serde(default)]
    shared_example: Option<SharedExample>,
    chapters: Vec<ChapterBrief>,
}

/// Only the outline review can promote a candidate into a writing contract.
struct ApprovedWritingOutline(WritingOutline);

impl std::ops::Deref for ApprovedWritingOutline {
    type Target = WritingOutline;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct SharedExample {
    owner_chapter_id: String,
    description: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChapterBrief {
    id: String,
    title: String,
    purpose: String,
    role: ChapterRole,
    #[serde(default)]
    depends_on: Vec<String>,
    question_ids: Vec<String>,
    body_tokens: u32,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ChapterRole {
    Main,
    Appendix,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EditorialReview {
    verdict: EditorialVerdict,
    summary: String,
    checks: EditorialChecks,
    chapters: Vec<ChapterEdit>,
    section_checks: Vec<ResearchSectionCheck>,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum EditorialVerdict {
    Pass,
    Revise,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EditorialCheck {
    passed: bool,
    reason: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EditorialChecks {
    goal_alignment: EditorialCheck,
    argument_flow: EditorialCheck,
    readability: EditorialCheck,
    consistency: EditorialCheck,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChapterEdit {
    id: String,
    title: String,
    #[serde(default)]
    transition: String,
    #[serde(default)]
    omit_repeated_intro: bool,
    revision_instructions: Vec<String>,
    #[serde(default)]
    full_rewrite: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ChapterBodyBudget {
    chapter_id: String,
    allocated_body_tokens: u32,
    body_characters: u64,
    estimated_body_tokens: u64,
    recommended_max_characters: u64,
    expansion_ratio: f64,
    was_rewritten: bool,
    maximum_estimated_body_tokens: u64,
    rewrite_target_estimated_tokens: u64,
    #[serde(rename = "exceeds_local_planning_margin")]
    requires_compression: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ManuscriptBodyBudget {
    chapters: Vec<ChapterBodyBudget>,
    total_allocated_body_tokens: u64,
    total_estimated_body_tokens: u64,
    manuscript_compression_required: bool,
}

fn defer_argument_review(budget: &ManuscriptBodyBudget) -> bool {
    budget.total_estimated_body_tokens
        > budget
            .total_allocated_body_tokens
            .saturating_mul(INITIAL_BODY_TOLERANCE)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ApplicationChapterRevision {
    chapter_id: String,
    instruction: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ApplicationEditorialReview {
    source: String,
    readability: EditorialCheck,
    chapter_revisions: Vec<ApplicationChapterRevision>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EditorialDecision {
    model_review: EditorialReview,
    #[serde(default)]
    argument_review: Option<ArgumentReview>,
    application_review: ApplicationEditorialReview,
}

pub(super) fn output_contract(phase: &str) -> Option<Value> {
    Some(match phase {
        "report_argument_review" => argument_review::contract(),
        "report_patch" => chapter_patch::contract(),
        "report_outline_review" => outline_review::contract(),
        "report_outline" => json!({
            "reader_outcome":"读者读完后能解释或决定的具体问题",
            "thesis":"统领各节的有界中心判断",
            "narrative_arc":"从问题经过机制与代价变化到答案的阅读顺序",
            "shared_example":null,
            "chapters":[{"id":"chapter_a","title":"面向读者的节标题",
                "purpose":"此节独立承担的论证职责","role":"main","depends_on":[],
                "question_ids":["使用实际取证主题ID"],"body_tokens":1200}],
        }),
        "report_chapter" | "report_rewrite" => json!({
            "title":"严格沿用大纲所分配的标题","summary":"本节要点摘要",
            "content_md":"带本轮原文引用的完整 Markdown 正文",
            "findings":[{"finding":"本节中实际写出的有界判断","status":"partial",
                "citation_indices":[],"limitations":["具体缺失依据"]}],
        }),
        "report_editorial_review" => json!({
            "verdict":"revise",
            "summary":"研究阶段的简短内容摘要，不自动插入正式报告；正式导语须存在于已审正文，不在此新增算例、判断或审稿过程",
            "checks":{
                "goal_alignment":{"passed":false,"reason":"具体哪处偏离读者目标"},
                "argument_flow":{"passed":true,"reason":"章节间已经建立的具体递进关系"},
                "readability":{"passed":true,"reason":"正文与附录、概念与案例的安排依据"},
                "consistency":{"passed":true,"reason":"跨节角色、算例方向与术语口径的核对结果"}
            },
            "chapters":[{"id":"已写章节的ID","title":"最终标题",
                "transition":"可为空的衔接句","omit_repeated_intro":false,
                "full_rewrite":false,
                "revision_instructions":["指出需要重写的段落、问题及读者应得到的解释；通过的章节留空数组"]}],
            "section_checks":[{"question_id":"使用实际取证主题ID","revision":1,
                "assessment":"insufficient","note":"取得的证据与仍缺的条件"}],
        }),
        _ => return None,
    })
}

fn validation(message: &str) -> SkerryError {
    SkerryError::KnowledgeValidation(format!("报告写作：{message}"))
}

fn chapter_body_capacity(profile: &RuntimeProfile) -> u32 {
    ResearchResources::declared_section_output_capacity(profile, 1)
        .map_or(120_000, |capacity| capacity.visible_body_ceiling_tokens)
}

impl WritingOutline {
    fn validate_total_budget(&self, planned_body: u32) -> Result<(), SkerryError> {
        let allocated = self
            .chapters
            .iter()
            .map(|chapter| u64::from(chapter.body_tokens))
            .sum::<u64>();
        let maximum = outline_total_body_ceiling(planned_body);
        if allocated > maximum {
            return Err(validation(&format!("chapters[].body_tokens 总分配为 {allocated}，超过全文正文规划 {planned_body} 的10%容差上限 {maximum}；请合并重复章节职责或缩减非必要正文，不得扩大总规划来绕过篇幅检查")));
        }
        Ok(())
    }

    fn validate(&self, plan: &ResearchPlan, body_capacity: u32) -> Result<(), SkerryError> {
        if !(1..=MAX_CHAPTERS).contains(&self.chapters.len()) {
            return Err(validation(&format!(
                "chapters 需要 1 至 {MAX_CHAPTERS} 个有阅读职责的章节，当前 {} 个",
                self.chapters.len()
            )));
        }
        validate_internal_text("reader_outcome", &self.reader_outcome, MAX_OUTCOME_CHARS)?;
        validate_internal_text("thesis", &self.thesis, MAX_THESIS_CHARS)?;
        validate_internal_text("narrative_arc", &self.narrative_arc, MAX_ARC_CHARS)?;
        let notes = plan
            .questions
            .iter()
            .map(|question| question.id.as_str())
            .collect::<HashSet<_>>();
        let mut seen_ids = HashSet::new();
        let mut seen_titles = HashSet::new();
        let mut assigned = HashSet::new();
        let mut appendix_started = false;
        for (index, chapter) in self.chapters.iter().enumerate() {
            let path = format!("chapters[{index}]");
            validate_internal_text(
                &format!("{path}.purpose"),
                &chapter.purpose,
                MAX_PURPOSE_CHARS,
            )?;
            if !prose(&chapter.title, 160) {
                return Err(validation(&format!("{path}.title 必须是 1 至 160 字符的单行纯文本读者标题，不能含 Markdown 标记或换行；当前 {} 字符",chapter.title.chars().count())));
            }
            if (appendix_started && chapter.role == ChapterRole::Main)
                || chapter.depends_on.iter().any(|id| !seen_ids.contains(id))
                || chapter.depends_on.iter().collect::<HashSet<_>>().len()
                    != chapter.depends_on.len()
            {
                return Err(validation(&format!(
                    "{path}.depends_on 只能指向前文且不能重复，正文须在附录之前"
                )));
            }
            appendix_started |= chapter.role == ChapterRole::Appendix;
            if !(1..=48).contains(&chapter.id.len())
                || !chapter
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
                || !seen_ids.insert(&chapter.id)
            {
                return Err(validation(&format!(
                    "{path}.id 必须是唯一的 1 至 48 位 ASCII 字母、数字、下划线或短横线标识"
                )));
            }
            if !seen_titles.insert(reader_heading_key(&chapter.title)) {
                return Err(validation(&format!("{path}.title 与其他章节标题重复")));
            }
            if chapter.question_ids.is_empty() {
                return Err(validation(&format!("{path}.question_ids 需要实际取证主题")));
            }
            if !(MIN_CHAPTER_BODY..=body_capacity).contains(&chapter.body_tokens) {
                return Err(validation(&format!(
                    "{path}.body_tokens 应在 {MIN_CHAPTER_BODY} 至 {body_capacity} 之间，当前 {}",
                    chapter.body_tokens
                )));
            }
            let chapter_notes = chapter
                .question_ids
                .iter()
                .map(String::as_str)
                .collect::<HashSet<_>>();
            if chapter_notes.len() != chapter.question_ids.len() || !chapter_notes.is_subset(&notes)
            {
                return Err(validation(&format!(
                    "{path}.question_ids 引用了未知或重复的取证主题"
                )));
            }
            assigned.extend(chapter_notes);
        }
        if assigned != notes {
            return Err(validation("大纲需要为每个已取证主题安排章节"));
        }
        if self.chapters[0].role != ChapterRole::Main {
            return Err(validation("报告至少需要一个回答读者问题的正文章节"));
        }
        if let Some(example) = &self.shared_example {
            validate_internal_text(
                "shared_example.description",
                &example.description,
                MAX_EXAMPLE_CHARS,
            )?;
            if !seen_ids.contains(&example.owner_chapter_id) {
                return Err(validation(
                    "shared_example.owner_chapter_id 需要指定实际负责完整讲解的章节",
                ));
            }
        }
        Ok(())
    }
}

fn outline_total_body_ceiling(planned: u32) -> u64 {
    u64::from(planned) + u64::from(planned) / 10
}

fn recommended_body_characters(characters: u64, estimated: u64, target: u64) -> u64 {
    if characters == 0 || estimated == 0 {
        return target.saturating_mul(9) / 20;
    }
    characters.saturating_mul(target).saturating_mul(9) / estimated / 10
}

fn chapter_length_guidance(content: Option<&str>, target: u64) -> Value {
    let characters = content.map_or(0, |body| body.chars().count() as u64);
    let estimated = content.map_or(0, estimated_tokens);
    json!({
        "current_characters":characters,
        "current_estimated_tokens":estimated,
        "target_estimated_tokens":target,
        "recommended_max_characters":recommended_body_characters(characters, estimated, target),
        "counting_rule":"应用估算：每个汉字计2，其余字符按UTF-8字节数除3向上取整；不是供应商tokenizer。建议字符数按完整现稿的实际混排比例换算并预留10%余量，无现稿时按汉字估算。",
        "instruction":"建议字符数只计算content_md，不包含JSON、findings和推理。以此安排可完成的解释，目标不是写满；重组段落和删掉重复审计，不截断文字。先保留动机、改动、为何有效及真正改变判断的条件。",
    })
}

fn editorial_policy() -> Value {
    json!({
        "version":"reader-causal-body-budget-v6",
        "reader_editorial_prompt_hash":hash_text(EDITORIAL_RULES),
        "native_reviewer":manuscript_review_config(),
        "independence":"读者编辑不接收推导复核的诊断，独立通读正文；两类意见由应用合并，任一阻断仍须修订。",
        "local_patch_prompt_hash":hash_text(chapter_patch::RULES),
        "local_patch_runtime":{"native_role":manuscript_patch_config(),"context":"current-chapter-requested-edits-frozen-sources-v1","author_skills":false},
        "revision_policy":"默认按逐字定位局部修正，保留其他正文与冻结引用。只有职责或结构确需重组时full_rewrite=true；不能因一个局部算例有误重写整章。审稿意见不是新事实，无法确认的实现细节保留条件或退回核对。",
        "argument_review":argument_review::policy(),
        "argument_defer_condition":"仅全文保守估算超过总正文规划3倍时先压缩；局部章节偏差不推迟完整推导复核。",
        "initial_body_tolerance_multiplier":INITIAL_BODY_TOLERANCE,
        "rewritten_body_target_multiplier":REWRITE_BODY_TARGET,
        "rewritten_body_tolerance_multiplier":2.5,
        "budget_basis":"对完整content_md用保守UTF-8/CJK估算；用于检查正文相对规划是否明显扩写，不是供应商tokenizer、最大输出、推理余量或计费量。不截断正文。",
        "readability_gate":"全文超过各章容差之和时才触发程序压缩，局部规划允许互相调剂。初稿容差3倍、改写目标2倍与容差2.5倍均为编辑估算，不是模型容量；未超全文规划不能仅因单章偏差造成失败。语义审查仍须通过。",
        "length_guidance":"每章提供完整字符数及按现稿实际混排比例折算的建议字符上限，保留10%余量。估算按汉字2、其余UTF-8字节/3计算，不能把目标估算token直接当成相同数量的汉字。建议只辅助重写，复审始终计算实际正文，不截断。",
        "reader_view":"审查输入只提供完整读者正文、真实用户目标及取证身份版本目录，不用旧大纲purpose、笔记摘要、发现或术语表补齐读者尚未读到的定义。缺失的首次定义与比较基准必须在正文修复。章节标题已按真实发布规则统一，不把原始组件格式当成最终版式问题。",
        "consistency_checks":[
            "逐项核对各章的分类定义及计量对象，不能在一处按读取字节分类、另一处却按元素身份或逻辑内容分类而沿用同一类别；定义、对象、分母、统计范围和基准必须一致。",
            "检查带max、加法、比率、向上取整的推导：列明比较前后的路径、共同基准、必要条件与充分条件；用同一最小例子验证建议方向。",
            "区分改变执行结构与在某个固定结构中局部加速：不能把局部非关键路径的结论外推为从串行改成重叠也无收益；逐项写清关键路径和前提。",
            "涉及关键路径max时实际核算比较前后：理想串行a+b改成max(a,b)可节省min(a,b)，其中一段较长并不推出结构重叠无益；已重叠后再缩短非关键段可能不改变总时间。这是不同基准的两个命题，不能混用。",
            "理解原理以正向因果链为主；重要反例在其影响的判断旁交代一次，不把各章都重写成基线审计或负面免责声明。"
        ],
        "model_review_contract":output_contract("report_editorial_review"),
    })
}

fn manuscript_body_budget(
    outline: &WritingOutline,
    chapters: &[(String, String, ResearchChapter)],
    rewritten: &HashSet<String>,
) -> Result<ManuscriptBodyBudget, SkerryError> {
    let mut budgets = Vec::with_capacity(chapters.len());
    for (id, _, chapter) in chapters {
        let brief = outline
            .chapters
            .iter()
            .find(|brief| brief.id == *id)
            .ok_or_else(|| validation("正文预算缺少对应的大纲章节"))?;
        let allocated = u64::from(brief.body_tokens);
        let characters = chapter.content_md.chars().count() as u64;
        let estimated = estimated_tokens(&chapter.content_md);
        let was_rewritten = rewritten.contains(id);
        let maximum = if was_rewritten {
            allocated.saturating_mul(REWRITE_BODY_TOLERANCE_NUMERATOR)
                / REWRITE_BODY_TOLERANCE_DENOMINATOR
        } else {
            allocated.saturating_mul(INITIAL_BODY_TOLERANCE)
        };
        budgets.push(ChapterBodyBudget {
            chapter_id: id.clone(),
            allocated_body_tokens: brief.body_tokens,
            body_characters: characters,
            estimated_body_tokens: estimated,
            recommended_max_characters: recommended_body_characters(
                characters,
                estimated,
                allocated.saturating_mul(REWRITE_BODY_TARGET),
            ),
            expansion_ratio: estimated as f64 / allocated.max(1) as f64,
            was_rewritten,
            maximum_estimated_body_tokens: maximum,
            rewrite_target_estimated_tokens: allocated.saturating_mul(REWRITE_BODY_TARGET),
            requires_compression: estimated > maximum,
        });
    }
    let total_estimated_body_tokens = budgets
        .iter()
        .map(|budget| budget.estimated_body_tokens)
        .sum::<u64>();
    let manuscript_compression_required = total_estimated_body_tokens
        > budgets
            .iter()
            .map(|budget| budget.maximum_estimated_body_tokens)
            .sum::<u64>();
    Ok(ManuscriptBodyBudget {
        total_allocated_body_tokens: budgets
            .iter()
            .map(|budget| u64::from(budget.allocated_body_tokens))
            .sum(),
        total_estimated_body_tokens,
        manuscript_compression_required,
        chapters: budgets,
    })
}

impl EditorialDecision {
    fn new(
        model_review: EditorialReview,
        budget: &ManuscriptBodyBudget,
        argument_review: Option<ArgumentReview>,
    ) -> Self {
        let manuscript_overgrown = budget.manuscript_compression_required;
        let revisions=budget.chapters.iter().filter(|chapter|manuscript_overgrown && chapter.requires_compression).map(|chapter|ApplicationChapterRevision {
            chapter_id:chapter.chapter_id.clone(),
            instruction:format!("程序正文规划检查：本章完整正文 {} 字符，保守估算 {} token，已批准正文规划 {}，超过当前复核上限 {}。重写后content_md建议不超过 {} 字符，目标估算不高于 {} token；汉字每个计2，其余按UTF-8字节/3估算，字符建议按现稿混排比例计算且已留10%余量。先安排能在此篇幅内完成的解释，用正向因果链保留原路径成本、实际改变、减少的成本或新增能力、最小必要算例和会改变判断的条件。把逐行审计、重复基线/反证/版本矩阵与反复负面铺垫移出正文；完整细节仍可在已保存的取证笔记和初稿运行中查看，不得截断句子或丢掉关键条件。",
                chapter.body_characters,chapter.estimated_body_tokens,chapter.allocated_body_tokens,chapter.maximum_estimated_body_tokens,chapter.recommended_max_characters,chapter.rewrite_target_estimated_tokens),
        }).collect::<Vec<_>>();
        let passed = revisions.is_empty();
        Self {
            model_review,
            argument_review,
            application_review: ApplicationEditorialReview {
                source: "application_body_budget".into(),
                readability: EditorialCheck {
                    passed,
                    reason: if passed {
                        "完整正文在当前正文规划宽容线内；该检查不替代语义可读性评审".into()
                    } else {
                        format!("程序检查发现 {} 章明显偏离正文规划；即使模型标记可读，也必须完成压缩改写并复审",revisions.len())
                    },
                },
                chapter_revisions: revisions,
            },
        }
    }

    fn passed(&self) -> bool {
        self.model_review.verdict == EditorialVerdict::Pass
            && self.application_review.readability.passed
            && self
                .argument_review
                .as_ref()
                .is_some_and(ArgumentReview::passed)
    }

    fn effective_edits(&self) -> Vec<ChapterEdit> {
        self.model_review
            .chapters
            .iter()
            .map(|edit| {
                let mut effective = edit.clone();
                if let Some(review) = &self.argument_review {
                    effective
                        .revision_instructions
                        .extend(review.instructions(&edit.id));
                }
                for revision in &self.application_review.chapter_revisions {
                    if revision.chapter_id == edit.id {
                        effective.full_rewrite = true;
                        effective
                            .revision_instructions
                            .push(revision.instruction.clone());
                    }
                }
                effective
            })
            .collect()
    }

    fn rewrite_fingerprint(&self, editorial_fingerprint: &str) -> String {
        let feedback = self
            .effective_edits()
            .iter()
            .map(|edit| {
                json!({"id":edit.id,"title":edit.title,"transition":edit.transition,
            "instructions":edit.rewrite_instructions()})
            })
            .collect::<Vec<_>>();
        hash_text(&json!({"editorial_fingerprint":editorial_fingerprint,"decision":self,"dispatched_feedback":feedback}).to_string())
    }
}

fn editorial_fingerprint(
    outline: &WritingOutline,
    chapters: &[(String, String, ResearchChapter)],
    budget: &ManuscriptBodyBudget,
    reader: &Value,
    policy: &Value,
) -> String {
    hash_text(&json!({"outline":outline,"chapters":chapters,"body_budget":budget,"reader_contract":reader,"editorial_policy":policy}).to_string())
}

fn validate_internal_text(path: &str, value: &str, limit: usize) -> Result<(), SkerryError> {
    let actual = value.chars().count();
    if value.trim().is_empty() || actual > limit || value.contains('\0') {
        return Err(validation(&format!(
            "{path} 需要非空说明，允许技术记法和行内代码，上限 {limit} 字符；当前 {actual} 字符"
        )));
    }
    Ok(())
}

fn outline_field_constraints() -> Value {
    json!({
        "reader_outcome":{"max_characters":MAX_OUTCOME_CHARS},
        "thesis":{"max_characters":MAX_THESIS_CHARS},
        "narrative_arc":{"max_characters":MAX_ARC_CHARS},
        "chapters[].title":{"max_characters":160,"single_line_plain_text":true},
        "chapters[].purpose":{"max_characters":MAX_PURPOSE_CHARS,"technical_notation_and_inline_code_allowed":true},
        "shared_example.description":{"max_characters":MAX_EXAMPLE_CHARS,"technical_notation_and_inline_code_allowed":true},
    })
}

impl EditorialReview {
    fn validate(&self, chapters: &[(String, String, ResearchChapter)]) -> Result<(), SkerryError> {
        let checks = [
            &self.checks.goal_alignment,
            &self.checks.argument_flow,
            &self.checks.readability,
            &self.checks.consistency,
        ];
        if self.summary.trim().is_empty()
            || self.summary.chars().count() > 2000
            || checks
                .iter()
                .any(|check| check.reason.trim().is_empty() || check.reason.chars().count() > 1000)
        {
            return Err(validation("全篇编辑须给出逐项判断及可定位的理由"));
        }
        let mut revisions = 0;
        for chapter in &self.chapters {
            if chapter.revision_instructions.len() > 12
                || chapter.revision_instructions.iter().any(|instruction| {
                    instruction.trim().is_empty() || instruction.chars().count() > 1600
                })
            {
                return Err(validation("改写指令须指出具体段落、问题和应补充的解释"));
            }
            revisions +=
                chapter.revision_instructions.len() + usize::from(chapter.omit_repeated_intro);
        }
        let passed = checks.iter().all(|check| check.passed);
        if self.verdict == EditorialVerdict::Pass {
            if let Some((index, _)) = self
                .chapters
                .iter()
                .enumerate()
                .find(|(_, chapter)| chapter.needs_rewrite())
            {
                return Err(validation(&format!("chapters[{index}] 仍有去重意图或改写指令，不能标为 pass；正文修改须在 revise 阶段完成重写并复审，通过时 omit_repeated_intro 必须为 false 且 revision_instructions 为空")));
            }
        }
        if (self.verdict == EditorialVerdict::Pass && (!passed || revisions != 0))
            || (self.verdict == EditorialVerdict::Revise && revisions == 0)
        {
            return Err(validation(
                "编辑结论与检查结果、改写要求不一致；存在阻断问题时不能标为通过",
            ));
        }
        validate_chapter_edits(&self.chapters, chapters)?;
        Ok(())
    }
}

impl ChapterEdit {
    fn needs_rewrite(&self) -> bool {
        self.omit_repeated_intro || !self.revision_instructions.is_empty()
    }

    fn rewrite_instructions(&self) -> Vec<String> {
        let mut instructions = self.revision_instructions.clone();
        if self.omit_repeated_intro {
            instructions.push("改写与其他章节概念重复的开场，将必要前提压缩为进入本节新论证的衔接；保留本节独有事实、条件和引用，不直接删除首段。".into());
        }
        instructions
    }
}

fn prose(value: &str, limit: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= limit
        && !value.contains(['\r', '\n', '[', ']', '`', '|'])
        && !value.trim_start().starts_with('#')
}

fn validate_chapter_edits(
    edits: &[ChapterEdit],
    chapters: &[(String, String, ResearchChapter)],
) -> Result<(), SkerryError> {
    if edits.len() != chapters.len() {
        return Err(validation("全文编辑必须保留每个已经成稿的章节"));
    }
    let mut seen = HashSet::new();
    for edit in edits {
        if !chapters.iter().any(|(id, _, _)| *id == edit.id) {
            return Err(validation("全文编辑引用了尚未成稿的章节"));
        }
        if !seen.insert(&edit.id)
            || !prose(&edit.title, 160)
            || (!edit.transition.trim().is_empty() && !prose(&edit.transition, 240))
        {
            return Err(validation("全文编辑需要唯一章节、可读标题和简短的衔接句"));
        }
    }
    Ok(())
}

fn edited_chapters(
    edits: &[ChapterEdit],
    chapters: &[(String, String, ResearchChapter)],
) -> Result<Vec<(String, ResearchChapter)>, SkerryError> {
    validate_chapter_edits(edits, chapters)?;
    if edits.iter().any(ChapterEdit::needs_rewrite) {
        return Err(validation(
            "正文仍有待改写的编辑意见；必须先完成章节重写和全文复审，不能在装配时静默删除段落",
        ));
    }
    let chapters = chapters
        .iter()
        .map(|(id, run, chapter)| (id.as_str(), (run, chapter)))
        .collect::<HashMap<_, _>>();
    edits
        .iter()
        .map(|edit| {
            let (run, chapter) = chapters
                .get(edit.id.as_str())
                .ok_or_else(|| validation("全文编辑引用了尚未成稿的章节"))?;
            let mut edited = (*chapter).clone();
            edited.title = edit.title.clone();
            if !edit.transition.trim().is_empty() {
                edited.content_md = format!("{}\n\n{}", edit.transition.trim(), edited.content_md);
            }
            Ok(((*run).clone(), edited))
        })
        .collect()
}

fn neutral_citations(text: &str) -> String {
    text.replace("[S", "〔旧引文 S")
}

fn tail_preview(text: &str, characters: usize) -> String {
    let skip = text.chars().count().saturating_sub(characters);
    neutral_citations(&text.chars().skip(skip).collect::<String>())
}

fn editorial_reader_scope(
    outline: &WritingOutline,
    chapters: &[(String, String, ResearchChapter)],
    manifest: &Value,
) -> Result<Value, SkerryError> {
    let notes = manifest["sections"]
        .as_array()
        .ok_or_else(|| validation("全篇编辑缺少取证身份与版本目录"))?;
    Ok(json!({
        "saved_outline_record":{
            "chapters":outline.chapters.iter().map(|chapter|json!({
                "id":chapter.id,"title":chapter.title,"role":chapter.role,
                "depends_on":chapter.depends_on,"question_ids":chapter.question_ids,
            })).collect::<Vec<_>>(),
            "shared_example_owner":outline.shared_example.as_ref().map(|example|&example.owner_chapter_id),
        },
        "integration_manifest":{
            "sections":notes.iter().map(|note|json!({"question_id":note["question_id"],"revision":note["revision"]})).collect::<Vec<_>>(),
            "purpose":"只追踪实际取证主题的覆盖与版本，不提供正文之外的定义、摘要、发现或推导。section_checks记录正文与主题的对应及解释边界，不宣称重做原文核验；事实与引用由后续独立审校检查。",
        },
        "manuscript":editorial_manuscript(chapters),
        "manuscript_is_complete":true,
        "reader_view_notice":"按完整读者正文独立检查理解路径：只有正文中已经介绍的定义、前提与例子可用于判断读者能否理解，不能借取证笔记、旧大纲目的或外部词汇表补齐正文缺失。正文层级采用实际发布规则，原始章节格式不会直接拼接。",
    }))
}

fn editorial_manuscript(chapters: &[(String, String, ResearchChapter)]) -> Value {
    json!(chapters.iter().map(|(id, _, chapter)| json!({
        "id":id,"title":chapter.title,
        "content_md":neutral_citations(&crate::infra::book_wiki_store::research_chapter_reader_view(&chapter.title,&chapter.content_md)),
        "citation_notice":"各章原有编号属于各章原始运行，审查内容完整；此处编号不能用作新事实引用",
    })).collect::<Vec<_>>())
}

fn editorial_capacity_error(error: &SkerryError) -> SkerryError {
    match error {
        SkerryError::KnowledgeValidation(_) => validation(&format!(
            "(research_editorial_input_limit) 完整正文无法放入当前模型的全篇编辑输入；未用摘要冒充全文检查。大纲和已写章节已保存，请提高实际上下文容量后恢复。原原因：{error}"
        )),
        _ => SkerryError::Internal(format!("准备全篇编辑输入失败：{error}")),
    }
}

pub(super) fn report_body_budget(plan: &ResearchPlan, brief: &ResearchBrief) -> u32 {
    let depth = if brief.confirmed {
        brief.depth.as_str()
    } else {
        plan.depth.as_str()
    };
    let base: u32 = match depth {
        "brief" => 2400,
        "deep" => 12_000,
        _ => 6000,
    };
    // Research-note allocation protects evidence collection, rather than
    // prescribing how much a reader must read. The outline owns the allocation.
    base.saturating_add((plan.questions.len().saturating_sub(6) as u32).saturating_mul(400))
        .min(24_000)
}

fn reader_goal(task: &KnowledgeTask) -> String {
    format!("{}\n{}", task.title.trim(), task.description.trim())
}

fn reader_contract(task: &KnowledgeTask) -> Value {
    json!({
        "goal":reader_goal(task),"task_title":task.title,"task_description":task.description,
        "brief":task.brief,
        "priority":"真实任务及确认简报决定交付目标。历史取证计划、未审大纲与审计约定只用于定位材料；经过目标与结构审查的章节职责用于当前写作取舍，仍不能覆盖用户目标。",
        "reader_approach":match task.brief.purpose.as_str() {
            "decision"=>"围绕读者决策给出判据、选项、收益与代价、必要条件及推荐依据。",
            "reference"=>"先给可定位的结论与定义，再安排条件、例外与出处，便于按问题查阅。",
            "teach"=>"按必要概念、机制、最小算例和迁移应用递进；概念在首次使用时定义。",
            _=>"用正向因果链组织解释：原路径的成本 → 实际改变 → 减少什么成本或带来何种能力 → 必要成立条件。先讲已经明确的机制，再就近一次交代重要反例；不以否定和实验审计开篇。",
        },
        "information_hierarchy":"研究层的完整反证、基线、版本审计、代码布局和实验矩阵保留在取证笔记与初稿记录。正文只保留解释所需的动机、机制、最小算例和会改变判断的条件；不要求每章重复全套Observed/Mechanistic/Hypothesis/Measured标签或实验矩阵。深度来自因果解释与必要推导，不来自重复审计。",
        "opening_and_closing":if matches!(task.brief.purpose.as_str(),"understand"|"teach") {
            "开篇用直接答案与优化地图建立整体理解；完整checkout/revision、配置表、验证分级和实验矩阵留在取证记录，只有直接改变某个机制判断时才在该处说明。结尾收束优化动机、改动及收益来源，不再复述实现明细或实验计划。"
        } else { "开篇回应实际任务，结尾完成相同目标；复现与审计细节按其对读者判断的必要性安排。" },
        "verification_scope":if matches!(task.task_type.as_str(),"review"|"refresh") {
            "保留真实核验对象、具体主张及其支持/反证/变化；使用research_coverage中的实际对象与section_checks中的主题版本，不能把核验任务改成泛泛介绍。"
        } else { "取证分工是材料覆盖记录，不能把某个实验的复现协议扩成全文交付要求。" },
    })
}

struct ReportAuthor<'a> {
    service: &'a BookWikiService,
    task: &'a KnowledgeTask,
    profile: &'a RuntimeProfile,
    review_profile: RuntimeProfile,
    plan: &'a ResearchPlan,
    manifest: Value,
    generation: String,
    requested_body: u32,
}

pub(super) fn chapter_was_wholly_rewritten(
    store: &BookWikiStore,
    task: &str,
    generation: &str,
    chapter_id: &str,
    run: &str,
) -> Result<bool, SkerryError> {
    let base = store.get_task(task)?.knowledge_base_id;
    let original_slot = format!("chapter:{chapter_id}");
    let edited_slot = format!("{original_slot}:edit:");
    let mut next = run.to_owned();
    let mut visited = HashSet::new();
    for _ in 0..256 {
        if !visited.insert(next.clone()) {
            return Err(SkerryError::KnowledgeConflict(
                "章节修订来源出现循环，原稿保留".into(),
            ));
        }
        let current = store.get_agent_run(&next)?;
        let checkpoint = &current.input["research_author_checkpoint"];
        if current.status != "completed"
            || current.knowledge_base_id.as_deref() != Some(base.as_str())
            || current.input["knowledge_task_id"].as_str() != Some(task)
            || checkpoint["generation"].as_str() != Some(generation)
        {
            return Err(SkerryError::KnowledgeConflict(
                "章节修订来源的任务、代次或状态不一致，原稿保留".into(),
            ));
        }
        let slot = checkpoint["slot"].as_str().unwrap_or_default();
        let source = current.input["research_patch_source_run_id"].as_str();
        match source {
            Some(source) if !source.is_empty() && slot.starts_with(&edited_slot) => {
                // Local corrections inherit budget state, without pretending
                // to be a whole rewrite or erasing an earlier whole rewrite.
                next = source.to_owned();
            }
            None if slot == original_slot => return Ok(false),
            None if slot.starts_with(&edited_slot) => return Ok(true),
            _ => {
                return Err(SkerryError::KnowledgeConflict(
                    "章节修订来源缺少完整的写作身份，原稿保留".into(),
                ))
            }
        }
    }
    Err(SkerryError::KnowledgeConflict(
        "章节修订来源过长，无法安全确认篇幅状态，原稿保留".into(),
    ))
}

impl ReportAuthor<'_> {
    fn checkpoint(&self, slot: impl Into<String>) -> ResearchAuthorCheckpoint {
        ResearchAuthorCheckpoint {
            generation: self.generation.clone(),
            slot: slot.into(),
        }
    }

    fn phase(
        &self,
        phase: &'static str,
        checkpoint: &ResearchAuthorCheckpoint,
        body_tokens: u32,
        mut payload: Value,
    ) -> Result<ResearchPhase<'_>, SkerryError> {
        let profile = if matches!(
            phase,
            "report_argument_review" | "report_editorial_review" | "report_patch"
        ) {
            &self.review_profile
        } else {
            self.profile
        };
        let store = &self.service.store;
        let question = ResearchQuestion {
            id: checkpoint.slot.clone(),
            title: "报告编辑".into(),
            question: reader_goal(self.task),
            required_evidence: vec!["交付材料的完整论证与证据边界".into()],
            expected_output_tokens: Some(body_tokens),
            target_entry_ids: vec![],
        };
        let previous = store.latest_truncated_research_author_run(&self.task.id, checkpoint)?;
        let mut budget_plan = self.plan.clone();
        budget_plan.goal = reader_goal(self.task);
        budget_plan.constraints.clear();
        budget_plan.acceptance.clear();
        if self.task.brief.confirmed {
            budget_plan.depth = self.task.brief.depth.clone();
        }
        let mut resources = ResearchResources::new(profile, Some(&budget_plan), Some(&question), 0);
        if phase == "report_argument_review" {
            resources.fit_argument_review_output(
                profile,
                payload["manuscript"].as_array().map_or(0, Vec::len),
                estimated_tokens(&payload["manuscript"].to_string()),
            )?;
        } else if is_independent_research_review(phase) {
            resources.fit_editorial_review_output(
                profile,
                self.plan.questions.len() + payload["manuscript"].as_array().map_or(0, Vec::len),
            )?;
        }
        let resources = self.service.resume_research_phase_resources(
            profile,
            resources,
            previous.as_deref(),
        )?;
        payload["research_author_checkpoint"] = json!(checkpoint);
        payload["frozen_source_receipts"] = json!([]);
        payload
            .as_object_mut()
            .ok_or_else(|| validation("写作阶段输入必须为对象"))?
            .remove("plan");
        payload["research_coverage"] = json!({
            "topics":self.plan.questions.iter().map(|question|json!({"id":question.id,"title":question.title,"target_entry_ids":question.target_entry_ids})).collect::<Vec<_>>(),
            "terminology":self.plan.terminology,
            "notice":"这是取证覆盖、术语与真实核验对象的记录；旧研究goal/constraints/acceptance不作为写作目标传入。",
        });
        if is_focused_research_phase(phase) {
            payload
                .as_object_mut()
                .ok_or_else(|| validation("编辑输入必须为对象"))?
                .remove("research_coverage");
        }
        payload["reader_contract"] = reader_contract(self.task);
        payload["request_reasoning_policy"] = json!(profile
            .provider_config
            .as_ref()
            .map(|provider| provider.reasoning_policy.as_str()));
        // Keep credentials/configuration validation on the canonical profile.
        // The recorded effort is applied only when building this request.
        Ok(ResearchPhase {
            task: self.task,
            profile: self.profile,
            key: "synthesis".into(),
            phase,
            payload,
            resources,
            evidence: vec![],
        })
    }

    fn extra_input(&self, phase: &ResearchPhase<'_>) -> Result<u64, SkerryError> {
        let (prompt, _) = self.service.research_phase_prompt(phase)?;
        Ok(phase
            .resources
            .prompt_token_limit
            .saturating_sub(estimated_tokens(&prompt))
            .saturating_sub(EDIT_INPUT_RESERVE))
    }

    async fn outline(&self) -> Result<ApprovedWritingOutline, SkerryError> {
        if let Some((outline, review)) = self
            .service
            .store
            .written_research_author_outline::<WritingOutline, OutlineReview>(
                &self.task.id,
                &self.generation,
            )?
        {
            // Planning capacity may change on recovery; it cannot change the
            // responsibilities of chapters already written under this approval.
            outline.validate(self.plan, u32::MAX)?;
            review.validate(&outline)?;
            if !review.passed() {
                return Err(validation("已写章节的批准大纲没有通过结构审查"));
            }
            return Ok(ApprovedWritingOutline(outline));
        }
        let mut outline = match self
            .service
            .store
            .latest_research_author_outline::<WritingOutline>(&self.task.id, &self.generation)?
        {
            Some((_, outline)) => outline,
            None => self.outline_candidate(None).await?,
        };
        for revision in 0..=MAX_EDITORIAL_REVISIONS {
            let fingerprint=hash_text(&json!({"outline":outline,"reader":reader_contract(self.task),"policy":hash_text(outline_review::RULES),"native_reviewer":manuscript_review_config()}).to_string());
            let checkpoint = self.checkpoint(format!("outline-editorial:{fingerprint}"));
            let saved = self
                .service
                .store
                .get_research_author_checkpoint::<OutlineReview>(&self.task.id, &checkpoint)?;
            let review = if let Some((_, review)) = saved {
                review.validate(&outline)?;
                review
            } else {
                let tokens = (1000 + outline.chapters.len() as u32 * 150)
                    .min(chapter_body_capacity(self.profile));
                let phase = self.phase(
                    "report_outline_review",
                    &checkpoint,
                    tokens,
                    json!({"candidate_outline":outline}),
                )?;
                self.extra_input(&phase).map_err(|error|match error {
                    SkerryError::KnowledgeValidation(_)=>validation(&format!("(research_outline_review_input_limit) 候选大纲无法放入当前审查容量；取证与候选已保存，尚未开始正文，请调整实际模型容量后恢复。原原因：{error}")),
                    other=>other,
                })?;
                self.service
                    .persist_model_research_phase(phase, |claim, run, answer| {
                        let review: OutlineReview = parse_phase(answer)?;
                        review.validate(&outline)?;
                        self.service.store.save_research_author_checkpoint(
                            claim,
                            run,
                            &checkpoint,
                            &review,
                            None,
                            if review.passed() {
                                "阅读大纲已通过目标与结构审查，开始分章成稿"
                            } else {
                                "大纲仍受旧材料组织牵引，正在按读者目标重新编排；未开始正文"
                            },
                        )?;
                        Ok(review)
                    })
                    .await?
            };
            if review.passed() {
                return Ok(ApprovedWritingOutline(outline));
            }
            if revision == MAX_EDITORIAL_REVISIONS {
                return Err(validation("(research_outline_revision_limit) 大纲两轮修订后仍未通过目标与结构审查；取证、大纲及具体意见已保存，尚未生成正文"));
            }
            let edit=hash_text(&json!({"candidate":outline,"review":review,"policy":hash_text(outline_review::RULES)}).to_string());
            outline = self
                .outline_candidate(Some((&edit, &outline, &review)))
                .await?;
        }
        Err(validation("大纲审查未产生明确结论"))
    }

    async fn outline_candidate(
        &self,
        revision: Option<(&str, &WritingOutline, &OutlineReview)>,
    ) -> Result<WritingOutline, SkerryError> {
        let checkpoint = self.checkpoint(revision.map_or_else(
            || "outline".to_owned(),
            |(hash, _, _)| format!("outline:edit:{hash}"),
        ));
        let store = &self.service.store;
        if let Some((_, outline)) =
            store.get_research_author_checkpoint(&self.task.id, &checkpoint)?
        {
            return Ok(outline);
        }
        let capacity = chapter_body_capacity(self.profile);
        let body_tokens = (self.plan.questions.len() as u32 * 320 + 1200).min(capacity);
        let mut phase = self.phase(
            "report_outline",
            &checkpoint,
            body_tokens,
            json!({
                "report_body_budget":self.requested_body,
                "maximum_total_allocated_body_tokens":outline_total_body_ceiling(self.requested_body),
                "budget_notice":"正文预算不是篇幅任务；各章body_tokens总分配最多可有10%规划容差，超出须合并职责。取证笔记可以远长于交付正文。正文规划与供应商最大输出、推理余量分开计算。",
                "maximum_chapter_body_tokens":capacity,
                "minimum_chapter_body_tokens":MIN_CHAPTER_BODY,
                "maximum_chapters":MAX_CHAPTERS,
                "field_constraints":outline_field_constraints(),
                "outline_revision":revision.map(|(_,previous,review)|json!({"previous_outline":previous,"review":review,
                    "instruction":"按具体意见实质重排职责和细节取舍，输出完整新大纲；所有取证主题仍有归属，不把材料的实验协议当作用户目标，不只改标题。"})),
            }),
        )?;
        let additional = self.extra_input(&phase)?;
        phase.payload["integration_manifest"] =
            project_integration_manifest(&self.manifest, additional)?;
        self.service
            .persist_model_research_phase(phase, |claim, run, answer| {
                let outline: WritingOutline = parse_phase(answer)?;
                outline.validate(self.plan, capacity)?;
                outline.validate_total_budget(self.requested_body)?;
                if revision.is_some_and(|(_,previous,_)|json!(previous)==json!(&outline)) {
                    return Err(validation("(research_outline_no_change) 修订后的大纲与候选完全相同，未落实结构反馈；请实质修改职责与取舍，不能保存成虚假的新修订"));
                }
                store.save_research_author_checkpoint(
                    claim,
                    run,
                    &checkpoint,
                    &outline,
                    None,
                    &format!("已确认报告阅读大纲，待写 {} 节", outline.chapters.len()),
                )?;
                Ok(outline)
            })
            .await
    }

    async fn chapter(
        &self,
        outline: &ApprovedWritingOutline,
        index: usize,
        previous: Option<&ResearchChapter>,
        revision: Option<(&str, &ChapterEdit, &str, &ResearchChapter)>,
    ) -> Result<(String, ResearchChapter), SkerryError> {
        let chapter = &outline.chapters[index];
        let checkpoint = self.checkpoint(match revision {
            Some((review_hash, _, _, _)) => format!("chapter:{}:edit:{review_hash}", chapter.id),
            None => format!("chapter:{}", chapter.id),
        });
        let store = &self.service.store;
        if let Some(saved) = store.get_research_author_checkpoint(&self.task.id, &checkpoint)? {
            return Ok(saved);
        }
        if let Some((_, edit, source, current)) = revision {
            if !edit.full_rewrite {
                return self
                    .patch_chapter(outline, index, &checkpoint, source, current, edit)
                    .await;
            }
        }
        if chapter.body_tokens > chapter_body_capacity(self.profile) {
            return Err(validation(
                "此节计划超出当前模型输出预算，已完成章节仍保留，请恢复原有输出能力后继续",
            ));
        }
        let mut phase = self.phase(if revision.is_some() { "report_rewrite" } else { "report_chapter" }, &checkpoint, chapter.body_tokens, json!({
            "saved_outline_record":{"thesis":outline.thesis,"reader_outcome":outline.reader_outcome,"narrative_arc":outline.narrative_arc,
                "notice":"这是已通过目标与结构审查的阅读大纲。按当前章节职责取舍材料，其他章负责的内容不在本章重讲；资料中的旧研究协议不能覆盖真实任务。"},
            "shared_example":outline.shared_example,
            "outline":outline.chapters.iter().map(|chapter| json!({"id":chapter.id,"title":chapter.title,"role":chapter.role,"depends_on":chapter.depends_on,"purpose":chapter.purpose})).collect::<Vec<_>>(),
            "chapter":{"id":chapter.id,"title":chapter.title,"role":chapter.role,"depends_on":chapter.depends_on,
                "question_ids":chapter.question_ids,"body_tokens":chapter.body_tokens,"purpose":chapter.purpose,
                "reader_duty":reader_contract(self.task)["reader_approach"]},
            "writing_body_budget":{"allocated_body_tokens":chapter.body_tokens,
                "target_estimated_body_tokens":u64::from(chapter.body_tokens)*REWRITE_BODY_TARGET,
                "initial_review_tolerance_tokens":u64::from(chapter.body_tokens)*INITIAL_BODY_TOLERANCE,
                "notice":"完整正文按保守估算规划，保留正向因果解释和真正改变判断的条件，移出重复审计细节；这不是模型最大输出或含推理的请求token数，不截断文字。"},
            "length_guidance":chapter_length_guidance(revision.map(|(_,_,_,current)|current.content_md.as_str()), u64::from(chapter.body_tokens)*REWRITE_BODY_TARGET),
            "prior_chapter":previous.map(|chapter| json!({"title":chapter.title,"closing":tail_preview(&chapter.content_md,320)})),
            "editorial_revision":revision.map(|(_, edit, _, current)|json!({
                "instructions":edit.rewrite_instructions(),
                "current_chapter":{
                    "title":current.title,"summary":neutral_citations(&current.summary),
                    "content_md":neutral_citations(&current.content_md),
                },
                "citation_notice":"草稿原有编号仅用于识别旧段落；改写正文须重新引用本轮 frozen_sources 或本轮工具实际读取的编号",
            })),
            "available_originals":"长原文按保存的实际读取范围提供；更多条件、算例与反证可通过取证笔记定位",
        }))?;
        let available = self.extra_input(&phase)?;
        let notes = self.manifest["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|note| {
                note["question_id"]
                    .as_str()
                    .is_some_and(|id| chapter.question_ids.iter().any(|item| item == id))
            })
            .collect::<Vec<_>>();
        let manifest = json!({"sections":notes});
        let sources =
            store.research_author_sources_in(&self.task.id, Some(&chapter.question_ids))?;
        let (cards, receipts, used) = select_frozen_sources(&sources, available * 3 / 5);
        phase.payload["frozen_sources"] = json!(cards);
        phase.payload["frozen_source_receipts"] = json!(receipts);
        let remaining = available.saturating_sub(used);
        phase.payload["integration_manifest"] =
            project_integration_manifest(&manifest, remaining * 2 / 3)?;
        let preview_chars = usize::try_from(remaining / (9 * chapter.question_ids.len() as u64))
            .unwrap_or(0)
            .min(12_000);
        if preview_chars >= 100 {
            let mut previews = Vec::new();
            for id in &chapter.question_ids {
                let first =
                    store.read_research_section_page(&self.task.id, id, 0, preview_chars)?;
                let total = first["total_chars"].as_u64().unwrap_or(0) as usize;
                let tail = if total > preview_chars {
                    store.read_research_section_page(
                        &self.task.id,
                        id,
                        total.saturating_sub(preview_chars),
                        preview_chars,
                    )?["content_md"]
                        .clone()
                } else {
                    Value::Null
                };
                previews.push(json!({"id":id,"opening":first["content_md"],"closing":tail,"total_chars":total}));
            }
            phase.payload["note_previews"] = json!(previews);
        }
        self.service
            .persist_model_research_phase(phase, |claim, run, answer| {
                let draft: ResearchChapter = parse_phase(answer)?;
                if draft.title != chapter.title {
                    return Err(validation("分节成稿标题须沿用已保存大纲"));
                }
                store.save_research_author_checkpoint(
                    claim,
                    run,
                    &checkpoint,
                    &draft,
                    Some(&draft),
                    &format!(
                        "报告{} {}/{} 节",
                        if revision.is_some() {
                            "已改写"
                        } else {
                            "已成稿"
                        },
                        index + 1,
                        outline.chapters.len()
                    ),
                )?;
                Ok((run.to_string(), draft))
            })
            .await
    }

    async fn patch_chapter(
        &self,
        outline: &WritingOutline,
        index: usize,
        checkpoint: &ResearchAuthorCheckpoint,
        source_run: &str,
        current: &ResearchChapter,
        edit: &ChapterEdit,
    ) -> Result<(String, ResearchChapter), SkerryError> {
        let instructions = edit.rewrite_instructions();
        let tokens = (1000 + instructions.len() as u32 * 240)
            .min(8192)
            .min(chapter_body_capacity(self.profile));
        let mut phase=self.phase("report_patch",checkpoint,tokens,json!({
            "chapter_id":outline.chapters[index].id,"current_chapter":current,
            "patch_source_run_id":source_run,"instructions":instructions,
            "citation_notice":"只继承该原稿的冻结来源编号，不是其他运行的编号；本轮不新增来源事实。应用会在局部修改后统一编号并保留原始来源出处。",
        }))?;
        // A critic can identify a mismatch without knowing the source-specific
        // meaning. Give the local editor the exact evidence the draft used,
        // keeping its original numbering and read boundaries. These are not new
        // reads or a new citation allocation; rebase still checks the old ledger.
        phase.payload["patch_sources"] = json!(self
            .service
            .store
            .list_agent_run_citations(source_run)?
            .into_iter()
            .map(|source| json!({
                "citation":format!("[S{}]",source.citation_index),
                "kind":source.kind,"object_id":source.object_id,
                "version_id":source.version_id,"title":source.entry.title,
                "source_path":source.entry.source_path,"content_md":source.content_md,
                "read_ranges":source.read_ranges,
            }))
            .collect::<Vec<_>>());
        self.extra_input(&phase)?;
        self.service
            .persist_model_research_phase(phase, |claim, run, answer| {
                let patch: ChapterPatch = parse_phase(answer)?;
                let updated = patch.apply(current)?;
                let mut materialized = vec![(source_run.to_owned(), updated)];
                self.service.store.rebase_research_author_chapters(
                    claim,
                    run,
                    checkpoint,
                    &mut materialized,
                )?;
                let (_, updated) = materialized
                    .into_iter()
                    .next()
                    .ok_or_else(|| validation("局部修订没有生成完整章节"))?;
                self.service.store.save_research_author_checkpoint(
                    claim,
                    run,
                    checkpoint,
                    &updated,
                    Some(&updated),
                    &format!(
                        "报告已局部修订 {}/{} 节，其他正文与原始出处保留",
                        index + 1,
                        outline.chapters.len()
                    ),
                )?;
                Ok((run.to_owned(), updated))
            })
            .await
    }

    async fn review_arguments(
        &self,
        chapters: &[(String, String, ResearchChapter)],
    ) -> Result<ArgumentReview, SkerryError> {
        use argument_review::ReviewScope;
        if chapters.len() == 1 {
            return self
                .review_argument_scope(chapters, ReviewScope::Complete)
                .await;
        }
        let mut local = Vec::with_capacity(chapters.len());
        // All these runs own the synthesis claim. Keep them sequential so a
        // sibling call cannot overwrite a claim or the task cancellation owner.
        for chapter in chapters {
            local.push(
                self.review_argument_scope(std::slice::from_ref(chapter), ReviewScope::Chapter)
                    .await?,
            );
        }
        let cross = if local.iter().all(ArgumentReview::passed) {
            Some(
                self.review_argument_scope(chapters, ReviewScope::CrossChapter)
                    .await?,
            )
        } else {
            None
        };
        argument_review::combine(chapters, &local, cross)
    }

    async fn review_argument_scope(
        &self,
        chapters: &[(String, String, ResearchChapter)],
        kind: argument_review::ReviewScope,
    ) -> Result<ArgumentReview, SkerryError> {
        let mut scope = kind.input(chapters);
        let fingerprint = hash_text(
            &json!({
                "scope":scope,"reader":reader_contract(self.task),
                "model_route":super::super::presentation_storyboard::model_route(&self.review_profile),
            })
            .to_string(),
        );
        let checkpoint = self.checkpoint(format!("arguments:{}:{fingerprint}", kind.key()));
        let submission = json!(chapters
            .iter()
            .map(|(id, run, _)| json!({"chapter_id":id,"run_id":run}))
            .collect::<Vec<_>>());
        if let Some((run, saved)) = self
            .service
            .store
            .get_research_author_checkpoint::<ArgumentReview>(&self.task.id, &checkpoint)?
        {
            saved.validate(chapters)?;
            // Passing reviews follow the actual prose. Rejections also follow
            // the editor submission: an editor may retain correct prose after
            // checking a mistaken critique, and that must receive a real recheck.
            // Resuming that same submission still reuses its bounded decision.
            if saved.passed()
                || self.service.store.get_agent_run(&run)?.input["argument_review_submission"]
                    == submission
            {
                return Ok(saved);
            }
        }
        scope["argument_review_submission"] = submission;
        let tokens = (chapters.len() as u32 * 150 + 1600).min(chapter_body_capacity(self.profile));
        let phase = self.phase("report_argument_review", &checkpoint, tokens, scope)?;
        self.extra_input(&phase)
            .map_err(|error| editorial_capacity_error(&error))?;
        self.service
            .persist_model_research_phase(phase, |claim, run, answer| {
                let review: ArgumentReview = parse_phase(answer)?;
                review.validate(chapters)?;
                self.service.store.save_research_author_checkpoint(
                    claim,
                    run,
                    &checkpoint,
                    &review,
                    None,
                    if review.passed() {
                        "当前范围的独立推导复核通过，结果已保存；其他必需审查仍须完成"
                    } else {
                        "独立推导复核已定位比较基准或条件问题，具体意见与完整草稿均已保存"
                    },
                )?;
                Ok(review)
            })
            .await
    }

    async fn edit(
        &self,
        chapters: &[(String, String, ResearchChapter)],
        outline: &WritingOutline,
    ) -> Result<Option<(String, EditorialDecision)>, SkerryError> {
        let manuscript_hash =
            hash_text(&json!({"outline":outline,"chapters":chapters}).to_string());
        let mut rewritten = HashSet::new();
        for (id, run, _) in chapters {
            if chapter_was_wholly_rewritten(
                &self.service.store,
                &self.task.id,
                &self.generation,
                id,
                run,
            )? {
                rewritten.insert(id.clone());
            }
        }
        let body_budget = manuscript_body_budget(outline, chapters, &rewritten)?;
        let mut policy = editorial_policy();
        policy["model_route"] = json!(super::super::presentation_storyboard::model_route(
            &self.review_profile
        ));
        policy["argument_model_route"] = json!(super::super::presentation_storyboard::model_route(
            &self.review_profile
        ));
        let reader = reader_contract(self.task);
        let review_fingerprint =
            editorial_fingerprint(outline, chapters, &body_budget, &reader, &policy);
        let checkpoint = self.checkpoint(format!("editorial:{review_fingerprint}"));
        if let Some((_, saved)) = self
            .service
            .store
            .get_research_author_checkpoint::<EditorialDecision>(&self.task.id, &checkpoint)?
        {
            saved.model_review.validate(chapters)?;
            if let Some(review) = &saved.argument_review {
                review.validate(chapters)?;
            }
            let decision =
                EditorialDecision::new(saved.model_review, &body_budget, saved.argument_review);
            return Ok(Some((
                decision.rewrite_fingerprint(&review_fingerprint),
                decision,
            )));
        }
        let capacity = chapter_body_capacity(self.profile);
        let body_tokens =
            ((chapters.len() + self.plan.questions.len()) as u32 * 260 + 1400).min(capacity);
        // First remove gross growth; a focused reasoning review then reads the
        // complete deliverable rather than spending attention on an oversized draft.
        let argument_review = if defer_argument_review(&body_budget) {
            None
        } else {
            Some(self.review_arguments(chapters).await?)
        };
        let mut scope = editorial_reader_scope(outline, chapters, &self.manifest)?;
        scope["manuscript_hash"] = json!(manuscript_hash);
        scope["editorial_policy"] = policy;
        scope["editorial_policy_fingerprint"] = json!(review_fingerprint);
        scope["body_budget"] = json!(body_budget);
        let phase = self.phase("report_editorial_review", &checkpoint, body_tokens, scope)?;
        self.extra_input(&phase)
            .map_err(|error| editorial_capacity_error(&error))?;
        self.service
            .persist_model_research_phase(phase, |claim, run, answer| {
                let edit: EditorialReview = parse_phase(answer)?;
                edit.validate(chapters)?;
                let decision = EditorialDecision::new(edit, &body_budget, argument_review.clone());
                if !decision.passed() {
                    let progress=if decision.application_review.chapter_revisions.is_empty() {
                        "全篇编辑已定位问题，正在改写受影响章节；取证与已写正文均已保存".to_owned()
                    } else {
                        format!("全篇编辑发现 {} 章明显超出篇幅规划，正在收敛重复内容、按读者目标重写；完整取证与初稿保留",
                            decision.application_review.chapter_revisions.len())
                    };
                    self.service.store.save_research_author_checkpoint(
                        claim,
                        run,
                        &checkpoint,
                        &decision,
                        None,
                        &progress,
                    )?;
                    return Ok(Some((
                        decision.rewrite_fingerprint(&review_fingerprint),
                        decision,
                    )));
                }
                let mut chapters = edited_chapters(&decision.model_review.chapters, chapters)?;
                self.service.store.rebase_research_author_chapters(
                    claim,
                    run,
                    &checkpoint,
                    &mut chapters,
                )?;
                self.service.store.save_research_manuscript(
                    claim,
                    run,
                    &ResearchManuscript {
                        summary: decision.model_review.summary,
                        chapters: chapters.into_iter().map(|(_, chapter)| chapter).collect(),
                        section_checks: decision.model_review.section_checks,
                    },
                )?;
                Ok(None)
            })
            .await
    }
}

impl BookWikiService {
    pub(super) async fn write_research_report(
        &self,
        task: &KnowledgeTask,
        profile: &RuntimeProfile,
        plan: &ResearchPlan,
        requested_body: u32,
    ) -> Result<(), SkerryError> {
        if chapter_body_capacity(profile) < MIN_CHAPTER_BODY {
            return Err(validation("(research_author_output_limit) 当前模型的单次正文容量不足以完成最小报告章节；已完成取证保留，请提高输出容量后恢复"));
        }
        let generation = self.store.research_author_generation(&task.id)?;
        let author = ReportAuthor {
            service: self,
            task,
            profile,
            review_profile: manuscript_review_profile(profile),
            plan,
            manifest: self.store.research_integration_manifest(&task.id)?,
            generation,
            requested_body,
        };
        let outline = author.outline().await?;
        let mut saved: Vec<(String, String, ResearchChapter)> =
            Vec::with_capacity(outline.chapters.len());
        for (index, chapter) in outline.chapters.iter().enumerate() {
            let (run, content) = match self.store.latest_research_author_chapter(
                &task.id,
                &author.generation,
                &chapter.id,
            )? {
                Some(saved) => saved,
                None => {
                    author
                        .chapter(
                            &outline,
                            index,
                            saved.last().map(|(_, _, chapter)| chapter),
                            None,
                        )
                        .await?
                }
            };
            saved.push((chapter.id.clone(), run, content));
        }
        for round in 0..=MAX_EDITORIAL_REVISIONS {
            let Some((review_hash, decision)) = author.edit(&saved, &outline).await? else {
                return Ok(());
            };
            if round == MAX_EDITORIAL_REVISIONS {
                return Err(validation("(research_editorial_revision_limit) 全篇编辑两轮改写后仍未通过；已保存大纲、正文与具体编辑意见，请查看研究阶段后调整材料目标或写作配置再继续"));
            }
            let edits = decision.effective_edits();
            for (index, brief) in outline.chapters.iter().enumerate() {
                let edit = edits
                    .iter()
                    .find(|edit| edit.id == brief.id)
                    .ok_or_else(|| validation("编辑意见缺少实际章节"))?;
                if !edit.needs_rewrite() {
                    continue;
                }
                let (run, content) = author
                    .chapter(
                        &outline,
                        index,
                        index.checked_sub(1).map(|previous| &saved[previous].2),
                        Some((&review_hash, edit, &saved[index].1, &saved[index].2)),
                    )
                    .await?;
                saved[index] = (brief.id.clone(), run, content);
            }
        }
        Err(validation("全篇编辑未产出最终结论"))
    }
}

#[cfg(test)]
#[path = "scoped_argument_tests.rs"]
mod scoped_argument_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argument_review_phase_uses_request_effort_and_preserves_canonical_profile() {
        let (_dir, service, task, _) = super::super::tests::plan_repair_fixture(false);
        let provider = service
            .store
            .save_model_provider_profile(
                "review-route",
                "Known DeepSeek",
                "openai-completions",
                "https://www.micuapi.ai/v1",
                "deepseek-v4.1-flash",
                "environment",
                "PUBLIC_TEST_KEY",
                false,
                true,
                None,
                Some(32768),
                "auto",
                0,
            )
            .unwrap();
        let mut profile = service.active_runtime_profile().unwrap();
        profile.model = provider.model.clone();
        profile.provider_id = Some(provider.provider_id.clone());
        profile.provider_config = Some(provider);
        let plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        let author = ReportAuthor {
            service: &service,
            task: &task,
            profile: &profile,
            review_profile: manuscript_review_profile(&profile),
            plan: &plan,
            manifest: json!({"sections":[]}),
            generation: "profile-test".into(),
            requested_body: 6000,
        };
        for (kind, expected) in [
            ("report_argument_review", "low"),
            ("report_editorial_review", "low"),
            ("report_patch", "low"),
            ("report_outline_review", "auto"),
            ("report_chapter", "auto"),
        ] {
            let phase = author
                .phase(
                    kind,
                    &author.checkpoint(kind),
                    1750,
                    json!({"manuscript":[{"id":"mechanism","content_md":"已保存的完整机制解释"}]}),
                )
                .unwrap();
            assert_eq!(
                phase.payload["request_reasoning_policy"], expected,
                "{kind}"
            );
            assert_eq!(
                phase
                    .profile
                    .provider_config
                    .as_ref()
                    .unwrap()
                    .reasoning_policy,
                "auto",
                "credential checks must receive the saved canonical configuration"
            );
            assert!(phase.resources.output_tokens <= 32768);
        }
        let short = author.phase("report_argument_review", &author.checkpoint("short"), 1750,
            json!({"manuscript":[{"id":"mechanism","content_md":"串行a+b改为max(a,b)，节省min(a,b)。"}]})).unwrap();
        let long = author.phase("report_argument_review", &author.checkpoint("long"), 1750,
            json!({"manuscript":[{"id":"mechanism","content_md":"每一项关系需要保持其比较前提与条件。".repeat(1500)}]})).unwrap();
        assert!(long.resources.reasoning_output_tokens > short.resources.reasoning_output_tokens,
            "a short review JSON cannot be the only measure of reasoning work for an entire long chapter");
        assert_eq!(
            long.resources.content_output_tokens,
            short.resources.content_output_tokens
        );
        assert!(long.resources.output_tokens <= 32768);
        assert_eq!(
            profile.provider_config.as_ref().unwrap().reasoning_policy,
            "auto"
        );
    }

    #[test]
    fn test_reader_authoring_requires_substantive_editorial_review() {
        let contract = output_contract("report_editorial_review")
            .expect("every report requires an independently checked editorial verdict");
        assert_eq!(contract["verdict"], "revise");
        assert!(contract["checks"]["goal_alignment"]["reason"].is_string());
        assert!(contract["chapters"][0]["revision_instructions"].is_array());
    }

    fn chapter() -> Vec<(String, String, ResearchChapter)> {
        vec![(
            "chapter_a".into(),
            "run_a".into(),
            ResearchChapter {
                title: "正文解释".into(),
                summary: "明确的解释".into(),
                content_md: "首段\n\n中间发生了角色混淆\n\n结尾".into(),
                findings: vec![],
            },
        )]
    }

    #[test]
    fn test_editorial_verdict_cannot_pass_failed_checks_or_pending_rewrites() {
        let mut candidate = output_contract("report_editorial_review").unwrap();
        candidate["verdict"] = json!("pass");
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(review.validate(&chapter()).is_err());
        candidate["checks"]["goal_alignment"]["passed"] = json!(true);
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(review.validate(&chapter()).is_err());
        candidate["chapters"][0]["id"] = json!("chapter_a");
        candidate["chapters"][0]["revision_instructions"] = json!([]);
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(review.validate(&chapter()).is_ok());
        candidate["verdict"] = json!("revise");
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(review.validate(&chapter()).is_err());
    }

    fn dedup_review_fixture() -> (Value, Vec<(String, String, ResearchChapter)>) {
        let mut chapters = chapter();
        chapters[0].2.content_md = "先解释一项等待成本。\n\n完整机制与条件保留。".into();
        let mut next = chapters[0].2.clone();
        next.title = "成本改动的机制".into();
        next.content_md = "首先回顾同一类等待是怎样产生的。\n\n本节独有的机制与条件。".into();
        chapters.push(("chapter_b".into(), "run_b".into(), next));
        let mut review = output_contract("report_editorial_review").unwrap();
        review["chapters"] = json!([
            {"id":"chapter_a","title":"正文解释","transition":"","omit_repeated_intro":false,"revision_instructions":[]},
            {"id":"chapter_b","title":"成本改动的机制","transition":"","omit_repeated_intro":true,"revision_instructions":["把与前节概念重复的开场改成进入新机制的衔接，保留本节独有事实及出处"]}
        ]);
        (review, chapters)
    }

    #[test]
    fn test_editorial_dedup_intent_accepts_conceptual_repetition_for_rewrite() {
        let (candidate, chapters) = dedup_review_fixture();
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(
            review.validate(&chapters).is_ok(),
            "conceptually repeated openings are an instruction to rewrite, not a literal deletion"
        );
        assert!(review.chapters[1].needs_rewrite());
        assert_eq!(review.chapters[1].rewrite_instructions().len(), 2);
        assert!(
            review.chapters[1].rewrite_instructions()[1].contains("保留本节独有事实、条件和引用")
        );
    }

    #[test]
    fn test_editorial_dedup_intent_cannot_pass_or_silently_delete_even_identical_intro() {
        let (mut candidate, mut chapters) = dedup_review_fixture();
        chapters[1].2.content_md = chapters[0].2.content_md.clone();
        candidate["verdict"] = json!("pass");
        for check in candidate["checks"].as_object_mut().unwrap().values_mut() {
            check["passed"] = json!(true);
        }
        candidate["chapters"][1]["revision_instructions"] = json!([]);
        let review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        assert!(
            review.validate(&chapters).is_err(),
            "a pass cannot contain pending prose edits"
        );
        assert!(edited_chapters(&review.chapters, &chapters).is_err());
    }

    #[test]
    fn test_editorial_input_retains_every_middle_paragraph_and_final_character() {
        let mut chapters = chapter();
        chapters[0].2.content_md = format!(
            "{}\nUNIQUE_ROLE_CONTRADICTION\n{}\nFINAL_CONDITION",
            "段落".repeat(18000),
            "正文".repeat(18000)
        );
        let input = editorial_manuscript(&chapters);
        assert_eq!(
            input[0]["content_md"]
                .as_str()
                .unwrap()
                .strip_prefix(&format!("## {}\n\n", chapters[0].2.title))
                .unwrap()
                .trim_end_matches('\n'),
            chapters[0].2.content_md
        );
        assert!(input[0]["content_md"]
            .as_str()
            .unwrap()
            .contains("UNIQUE_ROLE_CONTRADICTION"));
        assert!(input[0]["content_md"]
            .as_str()
            .unwrap()
            .trim_end_matches('\n')
            .ends_with("FINAL_CONDITION"));
    }

    #[test]
    fn test_reader_outline_allows_merging_notes_and_rejects_forward_dependencies() {
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        plan.questions[0].id = "q1".into();
        let mut second = plan.questions[0].clone();
        second.id = "q2".into();
        plan.questions.push(second);
        let mut outline = output_contract("report_outline").unwrap();
        outline["chapters"][0]["question_ids"] = json!(["q1", "q2"]);
        let value: WritingOutline = parse_phase(&outline.to_string()).unwrap();
        assert!(value.validate(&plan, 4000).is_ok());
        outline["chapters"][0]["depends_on"] = json!(["later_chapter"]);
        let value: WritingOutline = parse_phase(&outline.to_string()).unwrap();
        assert!(value.validate(&plan, 4000).is_err());
    }

    #[test]
    fn test_outline_internal_purpose_accepts_technical_notation_and_reports_exact_bounds() {
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        plan.questions[0].id = "q1".into();
        let mut outline = output_contract("report_outline").unwrap();
        outline["chapters"][0]["question_ids"] = json!(["q1"]);
        outline["chapters"][0]["purpose"] = json!(format!(
            "解释 `enable_vector_path` 对 [16, 16] 布局和 state_i 的影响；{}",
            "技术条件与前后步骤。".repeat(60)
        ));
        let value: WritingOutline = parse_phase(&outline.to_string()).unwrap();
        assert!(value.chapters[0].purpose.chars().count() > 400);
        assert!(value.validate(&plan, 4000).is_ok());
        assert_eq!(
            outline_field_constraints()["chapters[].purpose"]["max_characters"],
            MAX_PURPOSE_CHARS
        );
        outline["chapters"][0]["purpose"] = json!("x".repeat(MAX_PURPOSE_CHARS + 1));
        let value: WritingOutline = parse_phase(&outline.to_string()).unwrap();
        let error = value.validate(&plan, 4000).unwrap_err().to_string();
        assert!(error.contains("chapters[0].purpose"));
        assert!(error.contains("2001"));
        assert!(error.contains("2000"));
        outline["chapters"][0]["purpose"] = json!("说明内部技术职责");
        outline["chapters"][0]["title"] = json!("标题\n破坏层级");
        let value: WritingOutline = parse_phase(&outline.to_string()).unwrap();
        assert!(value
            .validate(&plan, 4000)
            .unwrap_err()
            .to_string()
            .contains("chapters[0].title"));
    }

    #[test]
    #[ignore = "local diagnostic: validates a saved private outline without copying source content into the repository"]
    fn test_validate_saved_private_reader_outline() {
        let path = std::path::PathBuf::from(std::env::var("WIKI_AUTHOR_OUTLINE").unwrap())
            .canonicalize()
            .unwrap();
        assert!(
            path.starts_with("/private/tmp")
                || path.starts_with(std::env::temp_dir().canonicalize().unwrap())
        );
        let outline: WritingOutline = parse_phase(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        let template = plan.questions[0].clone();
        let ids = outline
            .chapters
            .iter()
            .flat_map(|chapter| chapter.question_ids.iter())
            .collect::<HashSet<_>>();
        plan.questions = ids
            .into_iter()
            .map(|id| {
                let mut question = template.clone();
                question.id = id.clone();
                question
            })
            .collect();
        outline.validate(&plan, 120_000).unwrap();
        println!(
            "saved outline: {} chapters satisfy the advertised field constraints",
            outline.chapters.len()
        );
    }

    #[test]
    #[ignore = "local diagnostic: reads private saved editorial feedback without copying its text into the repository"]
    fn test_validate_saved_private_editorial_feedback() {
        let path = std::path::PathBuf::from(std::env::var("WIKI_EDITORIAL_REVIEW").unwrap())
            .canonicalize()
            .unwrap();
        assert!(
            path.starts_with("/private/tmp")
                || path.starts_with(std::env::temp_dir().canonicalize().unwrap())
        );
        let review: EditorialReview = parse_phase(&std::fs::read_to_string(path).unwrap()).unwrap();
        let chapters = review
            .chapters
            .iter()
            .enumerate()
            .map(|(index, edit)| {
                (
                    edit.id.clone(),
                    format!("diagnostic-chapter-{index}"),
                    ResearchChapter {
                        title: edit.title.clone(),
                        summary: "用于验证反馈合同的合成章节".into(),
                        content_md: format!(
                            "以第 {index} 种表述铺垫同一概念。\n\n本节独有的事实和条件需保留。"
                        ),
                        findings: vec![],
                    },
                )
            })
            .collect::<Vec<_>>();
        review.validate(&chapters).unwrap();
        let original = review
            .chapters
            .iter()
            .map(|chapter| chapter.revision_instructions.len())
            .sum::<usize>();
        let dedup = review
            .chapters
            .iter()
            .filter(|chapter| chapter.omit_repeated_intro)
            .count();
        let dispatched = review
            .chapters
            .iter()
            .map(|chapter| chapter.rewrite_instructions().len())
            .sum::<usize>();
        assert_eq!(dispatched, original + dedup);
        println!("saved critique: {} chapters, {original} original instructions and {dedup} dedup intents retained",review.chapters.len());
    }

    #[test]
    fn test_report_body_budget_does_not_inherit_research_note_length() {
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        let expected = report_body_budget(&plan, &ResearchBrief::default());
        plan.questions[0].expected_output_tokens = Some(120_000);
        assert_eq!(
            report_body_budget(&plan, &ResearchBrief::default()),
            expected
        );
    }

    #[test]
    fn test_chapter_length_guidance_calibrates_characters_from_complete_draft() {
        let body = "机制先解释，再给条件。".repeat(100);
        let guidance = chapter_length_guidance(Some(&body), 1000);
        assert_eq!(guidance["current_characters"], body.chars().count());
        assert_eq!(
            guidance["current_estimated_tokens"],
            estimated_tokens(&body)
        );
        let advised = guidance["recommended_max_characters"].as_u64().unwrap();
        assert!(advised > 0 && advised < body.chars().count() as u64);
        assert!(estimated_tokens(&"机".repeat(advised as usize)) <= 1000);
        assert!(guidance["counting_rule"].as_str().unwrap().contains("2"));
        assert_eq!(body.matches("机制先解释，再给条件。").count(), 100);
    }

    #[test]
    fn test_chapter_length_guidance_handles_no_draft_and_mixed_utf8_without_truncation() {
        let initial = chapter_length_guidance(None, 1200);
        assert_eq!(initial["recommended_max_characters"], 540);
        let body = "机制😀 abc [S1]".repeat(20);
        let guidance = chapter_length_guidance(Some(&body), 100);
        assert_eq!(
            guidance["current_estimated_tokens"],
            estimated_tokens(&body)
        );
        assert!(guidance["recommended_max_characters"].as_u64().unwrap() > 0);
        assert!(body.ends_with("[S1]"));
    }

    #[test]
    fn test_author_target_comes_from_reader_task_without_old_audit_plan_leaking_into_scope() {
        let (_dir, service, mut task, _) = super::super::tests::plan_repair_fixture(false);
        task.title = "理解机制的原理".into();
        task.description = "逐点解释动机、改动和减少的成本".into();
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        plan.goal = "OLD_AUDIT_GOAL".into();
        plan.constraints = vec!["OLD_AUDIT_CONSTRAINT".into()];
        plan.acceptance = vec!["OLD_AUDIT_ACCEPTANCE".into()];
        let profile = service.active_runtime_profile().unwrap();
        let author = ReportAuthor {
            service: &service,
            task: &task,
            profile: &profile,
            review_profile: manuscript_review_profile(&profile),
            plan: &plan,
            manifest: json!({"sections":[]}),
            generation: "fixture".into(),
            requested_body: 6000,
        };
        let checkpoint = author.checkpoint("chapter:sample");
        let phase = author
            .phase("report_chapter", &checkpoint, 768, json!({}))
            .unwrap();
        assert!(
            phase.payload.get("plan").is_none(),
            "a source research plan cannot remain the author's goal"
        );
        assert!(phase.payload["reader_contract"]["goal"]
            .as_str()
            .unwrap()
            .contains(&task.description));
        for old in [
            "OLD_AUDIT_GOAL",
            "OLD_AUDIT_CONSTRAINT",
            "OLD_AUDIT_ACCEPTANCE",
        ] {
            assert!(!phase.payload.to_string().contains(old));
        }
    }

    #[test]
    fn test_editorial_reader_scope_does_not_supply_explanations_missing_from_the_manuscript() {
        let mut value = output_contract("report_outline").unwrap();
        value["thesis"] = json!("PRIVATE_NOTE_DEFINITION");
        value["narrative_arc"] = json!("PRIVATE_NOTE_DEFINITION");
        value["chapters"][0]["purpose"] = json!("PRIVATE_NOTE_DEFINITION");
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let manifest = json!({"sections":[{"question_id":"topic_one","revision":7,"title":"原理取证",
            "summary":"PRIVATE_NOTE_DEFINITION","findings":[{"finding":"PRIVATE_NOTE_DEFINITION"}]}]});
        let mut chapters = chapter();
        chapters[0].2.content_md =
            "# 正文解释\n\n首次使用一个未定义缩写。\n\n## 推导\n完整中段。\n\n末句。".into();
        let scope = editorial_reader_scope(&outline, &chapters, &manifest).unwrap();
        assert!(!scope.to_string().contains("PRIVATE_NOTE_DEFINITION"));
        assert_eq!(
            scope["integration_manifest"]["sections"][0]["question_id"],
            "topic_one"
        );
        assert_eq!(scope["integration_manifest"]["sections"][0]["revision"], 7);
        assert!(scope["manuscript"][0]["content_md"]
            .as_str()
            .unwrap()
            .contains("首次使用一个未定义缩写。"));
        assert_eq!(scope["manuscript_is_complete"], true);
        assert!(editorial_reader_scope(&outline, &chapters, &json!({})).is_err());
    }

    #[test]
    fn test_editorial_manuscript_uses_the_published_heading_rules_without_changing_saved_content() {
        let mut chapters = chapter();
        chapters[0].2.title = "正文解释".into();
        let original = "# 正文解释\n\n完整开头。[S1]\n\n## 成本与机制\n完整中段。\n\n最后条件。";
        chapters[0].2.content_md = original.into();
        let view = editorial_manuscript(&chapters);
        let body = view[0]["content_md"].as_str().unwrap();
        assert!(body.starts_with("## 正文解释\n\n完整开头。"));
        assert_eq!(body.matches("正文解释").count(), 1);
        assert!(body.contains("### 成本与机制\n完整中段。"));
        assert!(body.contains("最后条件。"));
        assert_eq!(chapters[0].2.content_md, original);
    }

    #[test]
    fn test_reader_editor_prompt_does_not_borrow_plan_glossary_to_explain_unintroduced_terms() {
        let (_dir, service, task, _) = super::super::tests::plan_repair_fixture(false);
        let configuration = service
            .store
            .list_config_documents(Some(&task.knowledge_base_id))
            .unwrap()
            .remove(0);
        service
            .store
            .save_config_document(
                &configuration.id,
                "PRIVATE_CONFIGURATION_GLOSSARY",
                configuration.revision,
            )
            .unwrap();
        let mut plan: ResearchPlan = parse_phase(&phase_contract("plan").to_string()).unwrap();
        plan.terminology = vec!["PRIVATE_GLOSSARY_DEFINITION".into()];
        let profile = service.active_runtime_profile().unwrap();
        let author = ReportAuthor {
            service: &service,
            task: &task,
            profile: &profile,
            review_profile: manuscript_review_profile(&profile),
            plan: &plan,
            manifest: json!({"sections":[]}),
            generation: "fixture".into(),
            requested_body: 6000,
        };
        let phase = author
            .phase(
                "report_editorial_review",
                &author.checkpoint("editorial:reader"),
                768,
                json!({"manuscript":[]}),
            )
            .unwrap();
        let prompt = service.research_phase_prompt(&phase).unwrap().0;
        assert!(!prompt.contains("PRIVATE_GLOSSARY_DEFINITION"));
        assert!(!prompt.contains("PRIVATE_CONFIGURATION_GLOSSARY"));
        assert!(prompt.contains(EDITORIAL_RULES));
        assert!(
            !prompt.contains(RULES),
            "reader review must not inherit the chapter writer's role"
        );
        assert!(
            !prompt.contains(RESEARCH_INSTRUCTIONS),
            "closed-book review must not inherit evidence collection and report generation instructions"
        );
        let writer = author
            .phase(
                "report_chapter",
                &author.checkpoint("chapter:fixture"),
                768,
                json!({}),
            )
            .unwrap();
        let writer_prompt = service.research_phase_prompt(&writer).unwrap().0;
        assert!(writer_prompt.contains("PRIVATE_GLOSSARY_DEFINITION"));
        assert!(writer_prompt.contains("PRIVATE_CONFIGURATION_GLOSSARY"));
    }

    #[test]
    fn test_manuscript_body_budget_separates_initial_margin_rewrite_target_and_tolerance() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(512);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let mut chapters = chapter();
        chapters[0].2.content_md = "x".repeat(512 * 3 * 3);
        let at_limit = manuscript_body_budget(&outline, &chapters, &HashSet::new()).unwrap();
        assert_eq!(at_limit.chapters[0].estimated_body_tokens, 1536);
        assert!(!at_limit.chapters[0].requires_compression);
        chapters[0].2.content_md.push('x');
        let over = manuscript_body_budget(&outline, &chapters, &HashSet::new()).unwrap();
        assert!(over.chapters[0].requires_compression);
        assert_eq!(over.total_estimated_body_tokens, 1537);
        let rewritten = HashSet::from(["chapter_a".to_owned()]);
        chapters[0].2.content_md = "x".repeat(1280 * 3);
        let at_target = manuscript_body_budget(&outline, &chapters, &rewritten).unwrap();
        assert!(at_target.chapters[0].was_rewritten);
        assert!(!at_target.chapters[0].requires_compression);
        chapters[0].2.content_md.push('x');
        let above_target = manuscript_body_budget(&outline, &chapters, &rewritten).unwrap();
        assert!(above_target.chapters[0].requires_compression);
        assert_eq!(
            above_target.chapters[0].rewrite_target_estimated_tokens,
            1024
        );
        assert_eq!(above_target.chapters[0].maximum_estimated_body_tokens, 1280);
    }

    #[test]
    fn test_rewrite_planning_variance_is_not_a_capacity_failure_but_gross_overgrowth_is_blocked() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(512);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let mut chapters = chapter();
        let rewritten = HashSet::from(["chapter_a".to_owned()]);
        chapters[0].2.content_md = "x".repeat(1152 * 3);
        let modest = manuscript_body_budget(&outline, &chapters, &rewritten).unwrap();
        assert!(
            modest.chapters[0].estimated_body_tokens
                > modest.chapters[0].rewrite_target_estimated_tokens
        );
        assert!(!modest.chapters[0].requires_compression,
            "a modest variance from a soft chapter plan cannot alone force another rewrite or fail a semantically approved report");
        chapters[0].2.content_md = "x".repeat(1536 * 3);
        let excessive = manuscript_body_budget(&outline, &chapters, &rewritten).unwrap();
        assert!(excessive.chapters[0].requires_compression);
    }

    #[test]
    fn test_a_local_chapter_overrun_does_not_defer_reasoning_review_of_a_manageable_manuscript() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(512);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let mut chapters = chapter();
        let rewritten = HashSet::from(["chapter_a".to_owned()]);
        chapters[0].2.content_md = "x".repeat(1400 * 3);
        let local = manuscript_body_budget(&outline, &chapters, &rewritten).unwrap();
        assert!(local.chapters[0].requires_compression);
        assert!(!defer_argument_review(&local));
        chapters[0].2.content_md = "x".repeat(1600 * 3);
        assert!(defer_argument_review(
            &manuscript_body_budget(&outline, &chapters, &rewritten).unwrap()
        ));
    }

    #[test]
    fn test_body_planning_can_redistribute_space_between_chapters_without_forcing_a_full_rewrite() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(512);
        let mut second = value["chapters"][0].clone();
        second["id"] = json!("chapter_b");
        second["title"] = json!("第二部分");
        value["chapters"].as_array_mut().unwrap().push(second);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let mut chapters = chapter();
        let mut second = chapters[0].clone();
        second.0 = "chapter_b".into();
        second.2.title = "第二部分".into();
        second.2.content_md = "短的说明。".into();
        chapters.push(second);
        chapters[0].2.content_md = "x".repeat(1400 * 3);
        let budget = manuscript_body_budget(
            &outline,
            &chapters,
            &HashSet::from(["chapter_a".into(), "chapter_b".into()]),
        )
        .unwrap();
        assert!(budget.chapters[0].requires_compression);
        assert!(!budget.manuscript_compression_required);
        let serialized = serde_json::to_value(&budget).unwrap();
        assert!(serialized["chapters"][0]
            .get("requires_compression")
            .is_none());
        assert_eq!(
            serialized["chapters"][0]["exceeds_local_planning_margin"],
            true
        );
    }

    #[test]
    fn test_outline_total_allocation_cannot_inflate_body_budget_past_explicit_tolerance() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(1100);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        assert!(outline.validate_total_budget(1000).is_ok());
        value["chapters"][0]["body_tokens"] = json!(1101);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let error = outline.validate_total_budget(1000).unwrap_err().to_string();
        for required in ["chapters[].body_tokens", "1101", "1000", "1100"] {
            assert!(error.contains(required));
        }
    }

    #[test]
    fn test_editorial_and_rewrite_fingerprints_include_policy_budgets_and_effective_feedback() {
        let mut value = output_contract("report_outline").unwrap();
        value["chapters"][0]["body_tokens"] = json!(512);
        let outline: WritingOutline = parse_phase(&value.to_string()).unwrap();
        let mut chapters = chapter();
        chapters[0].2.content_md = "x".repeat(6000);
        let budget = manuscript_body_budget(&outline, &chapters, &HashSet::new()).unwrap();
        let reader = json!({"goal":"解释原路径成本、机制与条件"});
        let policy = editorial_policy();
        let fingerprint = editorial_fingerprint(&outline, &chapters, &budget, &reader, &policy);
        let legacy = hash_text(&json!({"outline":outline,"chapters":chapters}).to_string());
        assert_ne!(
            fingerprint, legacy,
            "a pre-policy critique cannot hit the new editorial checkpoint"
        );
        let mut next_policy = policy.clone();
        next_policy["version"] = json!("next-policy");
        assert_ne!(
            fingerprint,
            editorial_fingerprint(&outline, &chapters, &budget, &reader, &next_policy)
        );
        let mut revised_budget =
            manuscript_body_budget(&outline, &chapters, &HashSet::from(["chapter_a".into()]))
                .unwrap();
        assert_ne!(
            fingerprint,
            editorial_fingerprint(&outline, &chapters, &revised_budget, &reader, &policy)
        );
        revised_budget.chapters[0].allocated_body_tokens += 1;
        assert_ne!(
            fingerprint,
            editorial_fingerprint(&outline, &chapters, &revised_budget, &reader, &policy)
        );
        let mut candidate = output_contract("report_editorial_review").unwrap();
        candidate["verdict"] = json!("pass");
        for check in candidate["checks"].as_object_mut().unwrap().values_mut() {
            check["passed"] = json!(true);
        }
        candidate["chapters"] = json!([{"id":"chapter_a","title":"正文解释","transition":"","omit_repeated_intro":false,"revision_instructions":[]}]);
        let model_review: EditorialReview = parse_phase(&candidate.to_string()).unwrap();
        model_review.validate(&chapters).unwrap();
        let mut decision = EditorialDecision::new(model_review, &budget, None);
        assert!(
            !decision.passed(),
            "application readability rejects a model pass above the budget"
        );
        let previous = decision.rewrite_fingerprint(&fingerprint);
        decision.application_review.chapter_revisions[0]
            .instruction
            .push_str("以不同措辞保留同一必要条件。");
        assert_ne!(
            previous,
            decision.rewrite_fingerprint(&fingerprint),
            "changed actual instructions cannot reuse a previous rewrite"
        );
    }
}
