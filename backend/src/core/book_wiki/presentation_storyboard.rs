//! Content planning and whole-deck review precede layout and package checks.

use super::*;
use crate::core::presentation::{
    heading_identity, PresentationLayout, PresentationRole, PresentationSourceNote,
    PresentationSpec, MAX_CORE_MESSAGE_CHARACTERS, MAX_SLIDE_TITLE_CHARACTERS,
};
use serde_json::{json, Value};

const STORY_RULES: &str = include_str!("../../../prompts/wiki/presentation-storyboard.md");
const REVIEW_RULES: &str = include_str!("../../../prompts/wiki/presentation-coherence.md");
const MAX_EDITORIAL_REVISIONS: usize = 2;
const CRITERIA: [&str; 6] = [
    "reader_goal",
    "progression",
    "causal_explanation",
    "coverage",
    "redundancy",
    "scope",
];

pub(super) fn model_route(profile: &RuntimeProfile) -> String {
    let provider = profile.provider_config.as_ref();
    hash_text(&json!({"model":profile.model,"provider_id":profile.provider_id,
        "base_url":provider.map(|value|&value.base_url),"protocol":provider.map(|value|&value.api_protocol),
        "context":provider.and_then(|value|value.context_window),"output":provider.and_then(|value|value.max_output_tokens),
        "reasoning":provider.map(|value|&value.reasoning_policy)}).to_string())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Storyboard {
    audience_outcome: String,
    core_message: String,
    sections: Vec<StorySection>,
    pages: Vec<StoryPage>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StorySection {
    id: String,
    title: String,
    purpose: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoryPage {
    id: String,
    section_id: String,
    role: PresentationRole,
    title: String,
    takeaway: String,
    depends_on: Vec<String>,
    report_sections: Vec<String>,
    citations: Vec<String>,
    estimated_seconds: u32,
    visual_intent: VisualIntent,
    visual_description: String,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum VisualIntent {
    Explanation,
    Comparison,
    StateChange,
    Timeline,
    Quantities,
    Summary,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CoherenceReview {
    verdict: String,
    checks: Vec<CoherenceCheck>,
    issues: Vec<CoherenceIssue>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoherenceCheck {
    criterion: String,
    passed: bool,
    reason: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoherenceIssue {
    pages: Vec<String>,
    problem: String,
    remedy: String,
}

fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::KnowledgeValidation(format!("演示编排：{}", message.into()))
}
fn text_fits(value: &str, limit: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= limit
}
fn identifier(value: &str) -> bool {
    (1..=48).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn phase_label(name: &str) -> &str {
    match name {
        "storyboard" => "讲述大纲",
        "storyboard_coherence" => "讲述大纲复审",
        "presentation_coherence" => "逐页内容复审",
        _ => "演示编排",
    }
}

impl Storyboard {
    fn validate(
        &self,
        paging: PresentationPagingPlan,
        report_headings: &[String],
        source_count: usize,
    ) -> Result<(), SkerryError> {
        if !text_fits(&self.audience_outcome, 600)
            || !text_fits(&self.core_message, MAX_CORE_MESSAGE_CHARACTERS)
            || !(paging.min_total..=paging.max_total).contains(&(self.pages.len() + 1))
        {
            return Err(invalid("需要明确的读者收获、中心判断与符合要求的总页数"));
        }
        let mut sections = HashSet::new();
        for section in &self.sections {
            if !identifier(&section.id)
                || !sections.insert(section.id.as_str())
                || !text_fits(&section.title, 120)
                || !text_fits(&section.purpose, 400)
            {
                return Err(invalid("叙事分组须有唯一标识、具体标题和解释职责"));
            }
        }
        if sections.is_empty() {
            return Err(invalid("缺少叙事分组"));
        }
        let mut ids = HashSet::new();
        let mut titles = HashSet::new();
        let mut seen_sections = HashSet::new();
        let mut previous_section = "";
        let mut appendix = false;
        let mut last_body_role = None;
        let mut seconds = 10u32;
        for (index, page) in self.pages.iter().enumerate() {
            if !identifier(&page.id)
                || ids.contains(page.id.as_str())
                || !text_fits(&page.title, MAX_SLIDE_TITLE_CHARACTERS)
                || !titles.insert(heading_identity(&page.title))
                || !text_fits(&page.takeaway, 500)
                || !text_fits(&page.visual_description, 600)
                || !sections.contains(page.section_id.as_str())
            {
                return Err(invalid(format!(
                    "pages[{index}] 缺少独立职责、可读标题或实际分组"
                )));
            }
            if page.section_id != previous_section
                && !seen_sections.insert(page.section_id.as_str())
            {
                return Err(invalid(format!(
                    "pages[{index}] 回跳已结束分组，需按讲述关系重排"
                )));
            }
            previous_section = &page.section_id;
            let is_appendix = page.role == PresentationRole::Appendix;
            if index == 0
                && matches!(
                    page.role,
                    PresentationRole::Summary | PresentationRole::Action
                )
            {
                return Err(invalid("首张正文须先建立主题或判断，不能直接作为收束页"));
            }
            if (appendix && !is_appendix)
                || (is_appendix && page.estimated_seconds != 0)
                || (!is_appendix && !(15..=300).contains(&page.estimated_seconds))
            {
                return Err(invalid(format!(
                    "pages[{index}] 正文须先于附录，讲述时长须有效"
                )));
            }
            appendix |= is_appendix;
            if !is_appendix {
                last_body_role = Some(page.role);
            }
            if (index > 0 && !is_appendix && page.depends_on.is_empty())
                || page.depends_on.iter().any(|id| !ids.contains(id.as_str()))
                || page.depends_on.iter().collect::<HashSet<_>>().len() != page.depends_on.len()
            {
                return Err(invalid(format!(
                    "pages[{index}] 前提只能引用此前已经讲过的实际页面"
                )));
            }
            if page.report_sections.is_empty()
                || page
                    .report_sections
                    .iter()
                    .any(|title| !report_headings.contains(title))
            {
                return Err(invalid(format!(
                    "pages[{index}] 必须指向报告中实际存在的章节"
                )));
            }
            let closing = matches!(
                page.role,
                PresentationRole::Summary | PresentationRole::Action
            );
            if (!closing && page.citations.is_empty())
                || page.citations.len() > 4
                || page.citations.iter().collect::<HashSet<_>>().len() != page.citations.len()
                || page.citations.iter().any(|citation| {
                    citation
                        .strip_prefix('S')
                        .and_then(|id| id.parse::<usize>().ok())
                        .is_none_or(|id| id == 0 || id > source_count)
                })
            {
                return Err(invalid(format!(
                    "pages[{index}] 须使用报告中支持该页的实际引用"
                )));
            }
            seconds = seconds.saturating_add(page.estimated_seconds);
            ids.insert(page.id.as_str());
        }
        if seen_sections != sections
            || self
                .pages
                .iter()
                .filter(|page| page.role != PresentationRole::Appendix)
                .count()
                < 2
            || !matches!(
                last_body_role,
                Some(PresentationRole::Summary | PresentationRole::Action)
            )
        {
            return Err(invalid(
                "所有分组须实际使用，最后一张正文须回应原问题并收束",
            ));
        }
        if paging
            .speaking_seconds_limit
            .is_some_and(|limit| seconds > limit)
        {
            return Err(invalid("讲述时间含封面，已超过指定时长"));
        }
        Ok(())
    }

    pub(super) fn total(&self) -> usize {
        self.pages.len() + 1
    }

    pub(super) fn rendering_contract(&self) -> String {
        format!("\n<approved_storyboard>\n{}\n</approved_storyboard>\n故事板已通过编排审查。本轮输出可编辑演示规格，slides 必须与 pages 顺序、title、role、estimated_seconds 一一对应，core_message 原样沿用。每页引用至少保留其故事板出处中的一个。state_change 和 timeline 意图必须使用同名版式表达变化；其他意图选择相符构图。讲者说明 speaker_notes 写出讲解这一页的因果与转场，不能仅重复标题或来源编号。来源定位 source_notes 由应用补全，模型无需编写。不要新增封面、擅自增删页或把这份故事板当作来源证据。\n",
            json!(self))
    }

    pub(super) fn validate_spec(&self, spec: &PresentationSpec) -> Result<(), SkerryError> {
        if spec.slides.len() != self.pages.len() || spec.core_message != self.core_message {
            return Err(invalid("生成稿须沿用已批准的故事板页数和中心判断"));
        }
        for (index, (slide, page)) in spec.slides.iter().zip(&self.pages).enumerate() {
            let visual_ok = match page.visual_intent {
                VisualIntent::StateChange => slide.layout == PresentationLayout::StateChange,
                VisualIntent::Timeline => slide.layout == PresentationLayout::Timeline,
                _ => true,
            };
            if slide.title != page.title
                || slide.role != Some(page.role)
                || slide.estimated_seconds != Some(page.estimated_seconds)
                || !visual_ok
                || !text_fits(&slide.speaker_notes, 2400)
                || (!page.citations.is_empty()
                    && !slide.citations.iter().any(|id| page.citations.contains(id)))
            {
                return Err(invalid(format!("slides[{index}] 须兑现故事板的标题、职责、时长、图示意图与出处，并提供实际讲解说明")));
            }
        }
        Ok(())
    }
}

impl CoherenceReview {
    fn validate(&self, storyboard: &Storyboard) -> Result<(), SkerryError> {
        let criteria = self
            .checks
            .iter()
            .map(|check| check.criterion.as_str())
            .collect::<HashSet<_>>();
        if self.checks.len() != CRITERIA.len()
            || criteria != CRITERIA.into_iter().collect()
            || self
                .checks
                .iter()
                .any(|check| !text_fits(&check.reason, 1000))
        {
            return Err(invalid("编排审查须逐项填写完整的六项判断与具体理由"));
        }
        let passed = self.checks.iter().all(|check| check.passed);
        match self.verdict.as_str() {
            "pass" if passed && self.issues.is_empty() => Ok(()),
            "revise" if !passed && !self.issues.is_empty() => {
                for issue in &self.issues {
                    if issue.pages.is_empty()
                        || issue
                            .pages
                            .iter()
                            .any(|id| !storyboard.pages.iter().any(|page| &page.id == id))
                        || !text_fits(&issue.problem, 1000)
                        || !text_fits(&issue.remedy, 1500)
                    {
                        return Err(invalid("修订意见必须定位实际页面并说明具体问题和改法"));
                    }
                }
                Ok(())
            }
            _ => Err(invalid("审查结论与逐项检查或修改意见不一致")),
        }
    }
    pub(super) fn passed(&self) -> bool {
        self.verdict == "pass"
    }
    pub(super) fn repair_reason(&self, storyboard: &Storyboard) -> String {
        self.issues
            .iter()
            .map(|issue| {
                let positions = issue
                    .pages
                    .iter()
                    .filter_map(|id| storyboard.pages.iter().position(|page| &page.id == id))
                    .map(|index| format!("slides[{index}]"))
                    .collect::<Vec<_>>()
                    .join("、");
                format!("{positions}：{}；修正：{}", issue.problem, issue.remedy)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub(super) struct PresentationDirector<'a> {
    pub service: &'a BookWikiService,
    pub task: &'a KnowledgeTask,
    pub profile: &'a RuntimeProfile,
    pub report_run: &'a str,
    pub report: &'a str,
    pub source_count: usize,
    pub paging: PresentationPagingPlan,
    pub report_headings: Vec<String>,
}

impl PresentationDirector<'_> {
    fn context(&self) -> Value {
        json!({"title":self.task.title,"description":self.task.description,"brief":self.task.brief,
            "pagination":self.paging,"report_sections":self.report_headings,
            "citation_count":self.source_count,"report_run_id":self.report_run,
            "model_route":model_route(self.profile)})
    }

    async fn phase<T, F>(
        &self,
        name: &str,
        prompt: String,
        claim: &mut ResearchStageClaim,
        input: &mut Value,
        resources: &mut research_policy::ResearchResources,
        validate: F,
    ) -> Result<(String, T), SkerryError>
    where
        T: serde::de::DeserializeOwned,
        F: Fn(&T) -> Result<(), SkerryError>,
    {
        let mut prompt = prompt;
        input["output_expansion_attempt"] = json!(0);
        for repair in 0..=MAX_EDITORIAL_REVISIONS {
            resources.check_prompt(&prompt)?;
            input["presentation_phase"] = json!(name);
            input["presentation_model_route"] = json!(model_route(self.profile));
            input["research_claim_id"] = json!(claim.claim_id);
            input["research_claim_attempt"] = json!(claim.attempt);
            input["presentation_contract_hash"] = json!(hash_text(&prompt));
            let cached = self
                .service
                .store
                .cached_presentation_phase(
                    claim,
                    self.report_run,
                    name,
                    &stable_id("prompt", &prompt),
                )?
                .filter(|run| {
                    run_uses_active_model_route(&run.input, self.profile)
                        && run.input["presentation_model_route"] == model_route(self.profile)
                });
            let (run, answer, replayed) = match cached {
                Some(run) => {
                    let answer = run
                        .output
                        .as_ref()
                        .and_then(|out| out["answer"].as_str())
                        .unwrap_or_default()
                        .to_string();
                    self.service.store.append_agent_run_event(
                        &run.id,
                        "run.phase_changed",
                        Some(name),
                        "复用同报告与完整提示词的演示编排断点",
                        &json!({"billing_usage":"not_applicable","current_attempt":claim.attempt}),
                    )?;
                    (run.id, answer, true)
                }
                None => {
                    if let Some(previous) = self
                        .service
                        .store
                        .truncated_presentation_phase(
                            claim,
                            self.report_run,
                            name,
                            &stable_id("prompt", &prompt),
                        )?
                        .filter(|run| {
                            run_uses_active_model_route(&run.input, self.profile)
                                && run.input["presentation_model_route"]
                                    == model_route(self.profile)
                        })
                    {
                        if let Some(output) = previous.input["request_max_output_tokens"]
                            .as_u64()
                            .and_then(|output| u32::try_from(output).ok())
                        {
                            if let Some(size) = self
                                .service
                                .store
                                .list_agent_run_events(&previous.id)?
                                .iter()
                                .rev()
                                .find(|event| event.event_type == "run.usage")
                                .and_then(|event| event.payload["context_size"].as_u64())
                            {
                                resources.observe_capacity(size);
                            }
                            if resources.output_tokens <= output {
                                *resources = resources
                                    .clone()
                                    .expand_output_after_truncation(self.profile, output)
                                    .map_err(presentation_output_limit_error)?;
                            }
                            resources
                                .fit_expansion_to_input(estimated_tokens(&prompt), output)
                                .map_err(presentation_output_limit_error)?;
                            input["research_resources"] = json!(resources);
                            input["request_max_output_tokens"] = json!(resources.output_tokens);
                            input["request_timeout_seconds"] =
                                json!(resources.policy.timeout_seconds);
                            input["research_retry_parent_run_id"] = json!(previous.id);
                        }
                    }
                    let (run, answer) = self
                        .service
                        .run_presentation_plan_with_output_retries(
                            self.task,
                            self.profile,
                            &prompt,
                            claim,
                            input,
                            resources,
                        )
                        .await?;
                    (run, answer, false)
                }
            };
            let parsed = model_json::single_json_object(&answer)
                .and_then(|(value, _)| {
                    serde_json::from_value::<T>(value)
                        .map_err(|error| invalid(format!("{name} 输出合同无效：{error}")))
                })
                .and_then(|value| {
                    validate(&value)?;
                    Ok(value)
                });
            match parsed {
                Ok(value) => {
                    if !replayed {
                        self.service.store.checkpoint_presentation_phase(
                            claim,
                            &run,
                            self.report_run,
                            &format!("已保存{}，继续后续编排", phase_label(name)),
                        )?;
                        *claim = self
                            .service
                            .store
                            .claim_research_stage(&self.task.id, "presentation")?;
                    }
                    return Ok((run, value));
                }
                Err(error) => {
                    if repair == MAX_EDITORIAL_REVISIONS {
                        return Err(error);
                    }
                    if !replayed {
                        self.service
                            .store
                            .fail_research_stage(claim, &error.to_string(), false)?;
                        *claim = self
                            .service
                            .store
                            .claim_research_stage(&self.task.id, "presentation")?;
                    }
                    prompt=format!("{prompt}\n<contract_repair>\n{}\n</contract_repair>\n根据具体错误重新输出本轮完整JSON，不改变用户目标。",
                        json!({"error":error.to_string(),"previous_response":answer}));
                }
            }
        }
        Err(invalid("编排合同修复次数已用尽"))
    }

    pub(super) async fn approve_storyboard(
        &self,
        claim: &mut ResearchStageClaim,
        input: &mut Value,
        resources: &mut research_policy::ResearchResources,
    ) -> Result<(String, Storyboard), SkerryError> {
        let base = format!(
            "{STORY_RULES}\n<context>\n{}\n</context>\n<research_report>\n{}\n</research_report>",
            self.context(),
            self.report
        );
        let mut prompt = base.clone();
        for revision in 0..=MAX_EDITORIAL_REVISIONS {
            let (run, storyboard) = self
                .phase(
                    "storyboard",
                    prompt,
                    claim,
                    input,
                    resources,
                    |value: &Storyboard| {
                        value.validate(self.paging, &self.report_headings, self.source_count)
                    },
                )
                .await?;
            let (_, review) = self
                .review(&storyboard, None, claim, input, resources)
                .await?;
            if review.passed() {
                return Ok((run, storyboard));
            }
            if revision == MAX_EDITORIAL_REVISIONS {
                return Err(invalid(format!(
                    "故事板仍未形成可讲述的主线，保留编排断点供恢复：{}",
                    review.repair_reason(&storyboard)
                )));
            }
            prompt=format!("{base}\n<editorial_revision>\n{}\n</editorial_revision>\n根据具体意见重排并输出完整故事板，允许合并、拆分、重定页数；继续遵守用户分页与时长要求。",
                json!({"previous_storyboard":storyboard,"review":review}));
        }
        Err(invalid("故事板修订次数已用尽"))
    }

    pub(super) async fn review(
        &self,
        storyboard: &Storyboard,
        spec: Option<&PresentationSpec>,
        claim: &mut ResearchStageClaim,
        input: &mut Value,
        resources: &mut research_policy::ResearchResources,
    ) -> Result<(String, CoherenceReview), SkerryError> {
        let phase = if spec.is_some() {
            "presentation_coherence"
        } else {
            "storyboard_coherence"
        };
        let prompt=format!("{REVIEW_RULES}\n<context>\n{}\n</context>\n<research_report>\n{}\n</research_report>\n<candidate>\n{}\n</candidate>",
            self.context(),self.report,json!({"storyboard":storyboard,"presentation_spec":spec}));
        self.phase(
            phase,
            prompt,
            claim,
            input,
            resources,
            |review: &CoherenceReview| review.validate(storyboard),
        )
        .await
    }
}

/// Source locations come exclusively from the frozen report ledger. Model
/// supplied locations are discarded before creating the canonical artifact.
pub(super) fn with_source_notes(
    mut spec: PresentationSpec,
    sources: &[crate::infra::book_wiki_store::AgentRunCitation],
) -> Result<PresentationSpec, SkerryError> {
    for slide in &mut spec.slides {
        let mut notes = Vec::new();
        for citation in &slide.citations {
            let id = citation
                .strip_prefix('S')
                .and_then(|index| index.parse::<usize>().ok())
                .ok_or_else(|| invalid("页面来源编号无效"))?;
            let source = sources
                .iter()
                .find(|source| source.citation_index == id)
                .ok_or_else(|| invalid("页面来源未保存在当前报告中"))?;
            let path = source
                .entry
                .source_path
                .as_deref()
                .unwrap_or("库内冻结原文");
            let location = if Path::new(path).is_absolute() {
                Path::new(path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("库内冻结原文")
            } else {
                path
            };
            let range = source
                .citations
                .first()
                .and_then(|citation| {
                    citation
                        .line_start
                        .map(|start| format!("，行 {start}–{}", citation.line_end.unwrap_or(start)))
                })
                .unwrap_or_default();
            notes.push(PresentationSourceNote {
                citation: citation.clone(),
                title: source.entry.title.clone(),
                location: format!("{location}{range}"),
                version: source.version_id.clone(),
            });
        }
        slide.source_notes = notes;
    }
    Ok(spec)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::core::book_wiki) fn planning_answer(prompt: &str) -> Option<String> {
        if prompt.contains("# 演示编排审查") {
            return Some(json!({"verdict":"pass","checks":CRITERIA.into_iter().map(|criterion|
                json!({"criterion":criterion,"passed":true,"reason":"当前页面先建立职责，再说明依赖和变化范围，最终回到任务目标。"}))
                .collect::<Vec<_>>(),"issues":[]}).to_string());
        }
        if !prompt.contains("# 演示故事板") {
            return None;
        }
        let context: Value = serde_json::from_str(
            prompt
                .split_once("<context>\n")
                .unwrap()
                .1
                .split_once("\n</context>")
                .unwrap()
                .0,
        )
        .unwrap();
        let headings = context["report_sections"].clone();
        let mut pages = vec![
            json!({"id":"dependency","section_id":"architecture","role":"claim","title":"分层首先是依赖约束","takeaway":"清晰的单向依赖比层数本身更重要。","depends_on":[],"report_sections":headings,"citations":["S1"],"estimated_seconds":30,"visual_intent":"explanation","visual_description":"展示界面、服务和存储的职责边界"}),
            json!({"id":"boundaries","section_id":"architecture","role":"comparison","title":"职责与依赖需要同时对齐","takeaway":"职责区分与稳定调用方向共同约束变更。","depends_on":["dependency"],"report_sections":headings,"citations":["S1"],"estimated_seconds":40,"visual_intent":"comparison","visual_description":"对照职责与依赖约束"}),
            json!({"id":"request","section_id":"architecture","role":"mechanism","title":"三层协作形成完整请求链路","takeaway":"请求逐层流动，职责保持明确。","depends_on":["boundaries"],"report_sections":headings,"citations":["S1"],"estimated_seconds":50,"visual_intent":"explanation","visual_description":"从接收意图到规则编排再到持久化"}),
            json!({"id":"conclusion","section_id":"architecture","role":"action","title":"用下一次变更检验分层价值","takeaway":"以变更范围检验边界。","depends_on":["request"],"report_sections":headings,"citations":[],"estimated_seconds":25,"visual_intent":"summary","visual_description":"收束已经建立的职责与依赖约束"}),
        ];
        if context["pagination"]["max_total"] == 3 {
            pages.drain(1..3);
            pages[1]["depends_on"] = json!(["dependency"]);
        }
        Some(json!({"audience_outcome":"能用职责与依赖解释分层的价值", "core_message":"界面、服务与存储的单向依赖让变更更可预测。",
            "sections":[{"id":"architecture","title":"依赖与职责","purpose":"解释分层如何约束变更范围"}],"pages":pages}).to_string())
    }

    fn story() -> Storyboard {
        serde_json::from_value(json!({"audience_outcome":"解释缓存复用为何减少重复准备","core_message":"复用稳定状态避免重复准备。",
            "sections":[{"id":"mechanism","title":"复用机制","purpose":"从原路径解释状态复用"}],
            "pages":[{"id":"cost","section_id":"mechanism","role":"claim","title":"重复准备来自哪里","takeaway":"稳定状态每轮重复准备。","depends_on":[],"report_sections":["复用机制"],"citations":["S1"],"estimated_seconds":40,"visual_intent":"state_change","visual_description":"原路径与复用路径的准备动作对照"},
                {"id":"answer","section_id":"mechanism","role":"summary","title":"缓存复用节省准备工作","takeaway":"状态不变时复用已有结果。","depends_on":["cost"],"report_sections":["复用机制"],"citations":["S1"],"estimated_seconds":30,"visual_intent":"summary","visual_description":"收束优化与适用条件"}]})).unwrap()
    }

    #[test]
    fn test_storyboard_rejects_unrenderable_titles_and_role_sequence_before_layout_generation() {
        let paging = PresentationPagingPlan::new(&ResearchBrief::default(), &[]);
        let headings = vec!["复用机制".to_string()];
        let mut value = story();
        value.core_message = "判".repeat(MAX_CORE_MESSAGE_CHARACTERS + 1);
        assert!(value.validate(paging, &headings, 1).is_err());
        let mut value = story();
        value.pages[0].title = "题".repeat(MAX_SLIDE_TITLE_CHARACTERS + 1);
        assert!(value.validate(paging, &headings, 1).is_err());
        let mut value = story();
        value.pages[0].role = PresentationRole::Summary;
        assert!(value.validate(paging, &headings, 1).is_err());
        let mut value = story();
        value.pages[1].title = format!("{}。", value.pages[0].title);
        assert!(value.validate(paging, &headings, 1).is_err());
    }

    #[test]
    fn test_storyboard_rejects_missing_prerequisites_and_unknown_report_material() {
        let mut storyboard = story();
        let paging = PresentationPagingPlan::new(&ResearchBrief::default(), &[]);
        let headings = vec!["复用机制".to_string()];
        assert!(storyboard.validate(paging, &headings, 1).is_ok());
        storyboard.pages[1].depends_on = vec!["future_page".into()];
        assert!(storyboard
            .validate(paging, &headings, 1)
            .unwrap_err()
            .to_string()
            .contains("前提"));
        storyboard.pages[1].depends_on = vec!["cost".into()];
        storyboard.pages[0].report_sections = vec!["报告中并不存在的基准实验".into()];
        assert!(storyboard
            .validate(paging, &headings, 1)
            .unwrap_err()
            .to_string()
            .contains("实际存在"));
        storyboard.pages[0].report_sections = headings.clone();
        storyboard.pages[0].citations = vec!["S2".into()];
        assert!(storyboard
            .validate(paging, &headings, 1)
            .unwrap_err()
            .to_string()
            .contains("实际引用"));
    }

    #[test]
    fn test_automatic_storyboard_can_select_short_or_long_narrative_without_a_twenty_four_page_target(
    ) {
        let mut storyboard = story();
        let paging = PresentationPagingPlan::new(&ResearchBrief::default(), &[]);
        let headings = vec!["复用机制".to_string()];
        assert!(storyboard.validate(paging, &headings, 1).is_ok());
        let ending = storyboard.pages.pop().unwrap();
        for index in 1..29 {
            let mut page = storyboard.pages[0].clone();
            page.id = format!("mechanism_{index}");
            page.title = format!("解释第 {index} 个实际机制变化");
            page.depends_on = vec![storyboard.pages.last().unwrap().id.clone()];
            storyboard.pages.push(page);
        }
        storyboard.pages.push(ending);
        assert!(storyboard.validate(paging, &headings, 1).is_ok());
        let selected = paging.bind_storyboard(storyboard.total()).unwrap();
        assert_eq!(selected.preferred_total, 31);
        let fixed = PresentationPagingPlan::new(
            &ResearchBrief {
                presentation_pagination: crate::models::book_wiki::PresentationPagination::Fixed {
                    total_slides: 3,
                },
                ..ResearchBrief::default()
            },
            &[],
        );
        assert!(storyboard.validate(fixed, &headings, 1).is_err());
    }

    #[test]
    fn test_coherence_review_rejects_empty_approval_and_requires_actionable_feedback() {
        let storyboard = story();
        let mut review = CoherenceReview {
            verdict: "pass".into(),
            checks: vec![],
            issues: vec![],
        };
        assert!(review.validate(&storyboard).is_err());
        review.checks = CRITERIA
            .into_iter()
            .map(|criterion| CoherenceCheck {
                criterion: criterion.into(),
                passed: true,
                reason: "与实际页面内容对应的说明".into(),
            })
            .collect();
        assert!(review.validate(&storyboard).is_ok());
        review.verdict = "revise".into();
        review.checks[2].passed = false;
        review.issues = vec![CoherenceIssue {
            pages: vec!["missing".into()],
            problem: "没有原路径".into(),
            remedy: "补原路径".into(),
        }];
        assert!(review.validate(&storyboard).is_err());
        review.issues[0].pages = vec!["cost".into()];
        assert!(review.validate(&storyboard).is_ok());
        assert!(review.repair_reason(&storyboard).contains("slides[0]"));
    }

    #[test]
    fn test_storyboard_requires_actual_visual_and_speaker_explanation() {
        let storyboard = story();
        let mut spec:PresentationSpec=serde_json::from_value(json!({"schema_version":"2.0","title":"缓存复用","subtitle":"专题","audience":"研发","core_message":storyboard.core_message,
            "slides":[{"layout":"statement","role":"claim","estimated_seconds":40,"title":"重复准备来自哪里","takeaway":"稳定状态每轮重复准备。","body":["准备路径"],"citations":["S1"]},
                {"layout":"summary","role":"summary","estimated_seconds":30,"title":"缓存复用节省准备工作","takeaway":"状态不变时复用已有结果。","body":["状态变更时重新准备"],"citations":["S1"]}]})).unwrap();
        assert!(storyboard
            .validate_spec(&spec)
            .unwrap_err()
            .to_string()
            .contains("slides[0]"));
        spec.slides[0].layout = serde_json::from_value(json!("state_change")).unwrap();
        for slide in &mut spec.slides {
            slide.speaker_notes = "先指出原路径中的重复工作，再说明复用成立的状态条件。".into();
        }
        assert!(storyboard.validate_spec(&spec).is_ok());
        spec.slides[1].title = "另一个无关结论".into();
        assert!(storyboard
            .validate_spec(&spec)
            .unwrap_err()
            .to_string()
            .contains("slides[1]"));
    }
}
