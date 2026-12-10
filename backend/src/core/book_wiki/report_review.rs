use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{estimated_tokens, model_json, topic_pages, BookWikiService};
use crate::error::SkerryError;
use crate::infra::book_wiki_store::{
    AgentRunCitation, ReportReviewApproval, ReportReviewEdit, ReportReviewReplay,
    ResearchStageClaim,
};
use crate::models::book_wiki::{KnowledgeTask, ResearchPlan, ResearchStageContent, RuntimeProfile};

const REVIEW_RULES: &str = include_str!("../../../prompts/wiki/report-review.md");
pub(super) const REPORT_REVIEW_TASK: &str = "knowledge_task_report_review";
const REVIEW_INPUT_LIMIT: u64 = 22_000;
const REVIEW_OUTPUT_TOKENS: u32 = 8_192;
const REVIEW_BLOCK_CHARACTERS: usize = 2_400;
const REVIEW_PACKET_BLOCKS: usize = 24;
const REVIEW_CONFIRMATION_PASSES: usize = 3;

struct ReviewPolicy {
    output_tokens: u32,
    input_limit: u64,
    timeout_seconds: u64,
    bounded_extraction: bool,
}

fn review_policy(round: i64) -> ReviewPolicy {
    if round == 1 {
        ReviewPolicy {
            output_tokens: REVIEW_OUTPUT_TOKENS,
            input_limit: REVIEW_INPUT_LIMIT,
            timeout_seconds: 180,
            bounded_extraction: true,
        }
    } else {
        ReviewPolicy {
            output_tokens: 16_384,
            input_limit: 96_000,
            timeout_seconds: 480,
            bounded_extraction: false,
        }
    }
}

#[derive(Clone, Copy)]
struct ReviewBlock<'a> {
    id: usize,
    line: usize,
    start: usize,
    text: &'a str,
    table: bool,
    editable: bool,
    section_start: usize,
    section: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewResponse {
    issues: Vec<ReviewIssue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewIssue {
    block: usize,
    quote: String,
    reason: String,
    citation: Option<usize>,
    source_quote: Option<String>,
    replacement: Option<String>,
}

struct ReportIssue {
    line: usize,
    location: Range<usize>,
    reason: String,
    edit: Option<ReportReviewEdit>,
}

struct ReviewRound {
    runs: Vec<String>,
    blocks: usize,
    excerpts_limited: bool,
    issues: Vec<ReportIssue>,
}

struct ReviewSourceRead {
    citation_index: usize,
    text: String,
}

struct ReviewPacketPrompt {
    prompt: String,
    sources: BTreeMap<usize, String>,
    limited: bool,
    source_reads: Vec<ReviewSourceRead>,
}

struct ReportReviewContext<'a> {
    task: &'a KnowledgeTask,
    plan: &'a ResearchPlan,
    profile: &'a RuntimeProfile,
    claim: &'a ResearchStageClaim,
    validation_run: &'a str,
    report_run: &'a str,
    citations: &'a [AgentRunCitation],
    full_sources: &'a [AgentRunCitation],
}

fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::KnowledgeValidation(message.into())
}

fn review_blocks(report: &str) -> Vec<ReviewBlock<'_>> {
    let mut blocks = Vec::new();
    // Keep the title and preamble with the first authored chapter. Later H2
    // chapters establish independent evidence scopes, including uncited rows.
    let mut sections = vec![0];
    let mut first_chapter = true;
    for (event, range) in Parser::new_ext(report, Options::ENABLE_TABLES).into_offset_iter() {
        if matches!(
            event,
            Event::Start(Tag::Heading {
                level: HeadingLevel::H2,
                ..
            })
        ) {
            if first_chapter {
                first_chapter = false;
            } else {
                sections.push(range.start);
            }
        }
    }
    let mut covered_until = 0;
    let mut cursor = 0;
    let mut line = 1;
    for (event, range) in
        Parser::new_ext(report, Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES)
            .into_offset_iter()
    {
        let Event::Start(tag) = event else { continue };
        let (table, editable) = match tag {
            Tag::TableHead | Tag::TableRow => (true, true),
            Tag::CodeBlock(_) | Tag::HtmlBlock => (false, false),
            Tag::Paragraph | Tag::Heading { .. } | Tag::Item => (false, true),
            _ => continue,
        };
        if range.start < covered_until {
            continue;
        }
        covered_until = range.end;
        let mut start = range.start;
        while start < range.end {
            line += report[cursor..start]
                .bytes()
                .filter(|&byte| byte == b'\n')
                .count();
            cursor = start;
            let remaining = &report[start..range.end];
            let text = match remaining.char_indices().nth(REVIEW_BLOCK_CHARACTERS) {
                None => remaining,
                Some((limit, _)) => {
                    let first = &remaining[..limit];
                    let end = first
                        .rfind(['\n', '。', '；', '！', '？'])
                        .map(|index| {
                            index + first[index..].chars().next().map_or(1, char::len_utf8)
                        })
                        .filter(|end| *end > limit / 2)
                        .unwrap_or(limit);
                    &first[..end]
                }
            };
            let section = sections
                .partition_point(|&offset| offset <= start)
                .saturating_sub(1);
            let section_start = sections[section];
            blocks.push(ReviewBlock {
                id: blocks.len() + 1,
                line,
                start,
                text,
                table,
                editable,
                section_start,
                section: &report
                    [section_start..sections.get(section + 1).copied().unwrap_or(report.len())],
            });
            start += text.len();
        }
    }
    blocks
}

fn review_input_limit(profile: &RuntimeProfile, output_tokens: u32, input_limit: u64) -> u64 {
    let cap = super::effective_output_cap(profile, Some(output_tokens)).unwrap_or(output_tokens);
    let context = profile
        .provider_config
        .as_ref()
        .and_then(|provider| provider.context_window);
    let capacity = crate::models::agent_budget::context_capacity(context);
    let reserve = u64::from(cap).min(capacity.saturating_sub(4_096));
    capacity
        .saturating_sub(reserve)
        .saturating_sub(2_048)
        .min(input_limit)
}

fn block_card(block: &ReviewBlock<'_>) -> Value {
    json!({"block":block.id,"line":block.line,"text":block.text,
        "section_citations":topic_pages::citation_numbers(block.section)})
}

fn packet_ranges(blocks: &[ReviewBlock<'_>], budget: u64) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for (index, block) in blocks.iter().enumerate() {
        let cost = estimated_tokens(&block_card(block).to_string()) + 2;
        if index > start
            && (size + cost > budget
                || index - start == REVIEW_PACKET_BLOCKS
                || block.section_start != blocks[start].section_start)
        {
            ranges.push(start..index);
            start = index;
            size = 0;
        }
        size += cost;
    }
    if start < blocks.len() {
        ranges.push(start..blocks.len());
    }
    ranges
}

fn source_card(citation: &AgentRunCitation, excerpt: &str) -> Value {
    json!({
        "citation":citation.citation_index,
        "source":citation.entry.source_path.as_deref().unwrap_or(&citation.entry.title),
        "excerpt_only":excerpt.len() < citation.content_md.len(),
        "text":excerpt,
    })
}

fn packet_prompt(
    context: &ReportReviewContext<'_>,
    blocks: &[ReviewBlock<'_>],
    limit: u64,
    confirmation: bool,
    reconsideration: bool,
) -> Result<ReviewPacketPrompt, SkerryError> {
    let cards = blocks.iter().map(block_card).collect::<Vec<_>>();
    let task = context.task;
    let requested_scope: String = task.description.chars().take(1_000).collect();
    let requirements = |items: &[String]| {
        items
            .iter()
            .take(12)
            .map(|item| item.chars().take(400).collect::<String>())
            .collect::<Vec<_>>()
    };
    let mut input = json!({"goal":task.title,"requested_scope":requested_scope,
        "constraints":requirements(&context.plan.constraints),
        "acceptance":requirements(&context.plan.acceptance),
        "purpose":task.brief.purpose,"blocks":cards,"sources":[]});
    let mut prefix = format!("{REVIEW_RULES}\n\n");
    if confirmation {
        prefix.push_str("本轮复核已经改过的文字。只评价每段 revised 中的修改是否有原文依据，是否与该段剩余文字相接，是否留下原来要解决的事实错误。text 的其他内容提供上下文。\n\n");
    } else if reconsideration {
        prefix.push_str("本轮终审裁决快筛提出的全部怀疑和修订建议，见 review_reconsideration。意见与建议不是事实证明，须重新对照原句、完整的本轮来源和实际限制。撤回原文支持的内容及快筛误判；也不能把快筛的修订不加核对地照抄。算式先按单位、取整和前提逐步复算，注意等价的拆分写法；书内的实验、开发或假设编号是对象标识，不等同于本报告的 [S<n>] 引用。若有确切错误，给出能直接放回原处且原文支持的修订。来源只是节选时，不以缺少某个细节证明整份报告错误；仍无法确认的实质缺口保留为意见。\n\n");
        prefix.push_str("对于没有依据的精确数值、对象编号、实现细节或收益状态，先查找本轮所有实际提供的来源，而不只读原句旁边的编号。若原文已支持核心机制、但未确认某个附加细节，可以给出有正向原文引语支持的限定性修订，并明确该细节尚待核对；不得把未知说成已证实错误，也不得用泛化或删除研究目标所必需的条件来掩盖实质证据缺口。\n\n");
    }
    prefix.push_str("<report_review>\n");
    let mut remaining = limit
        .checked_sub(estimated_tokens(&input.to_string()) + estimated_tokens(&prefix) + 256)
        .ok_or_else(|| invalid("报告审稿输入超过当前模型容量，已保存报告草稿"))?;
    let referenced = blocks
        .iter()
        .flat_map(|block| topic_pages::citation_numbers(block.section))
        .collect::<BTreeSet<_>>();
    let direct = blocks
        .iter()
        .flat_map(|block| topic_pages::citation_numbers(block.text))
        .collect::<BTreeSet<_>>();
    let mut sources = BTreeMap::new();
    let mut sent_cards = Vec::new();
    let mut excerpts_limited = false;
    let expanded = confirmation || reconsideration;
    let mut source_reads = Vec::new();
    let available = if expanded {
        context.full_sources
    } else {
        context.citations
    };
    let mut ordered: Vec<_> = available.iter().collect();
    ordered.sort_by_key(|citation| {
        (
            !direct.contains(&citation.citation_index),
            !referenced.contains(&citation.citation_index),
        )
    });
    let mut previews = ordered
        .iter()
        .filter(|source| referenced.contains(&source.citation_index))
        .map(|source| {
            let cited = blocks
                .iter()
                .filter(|block| {
                    topic_pages::citation_numbers(block.text).contains(&source.citation_index)
                })
                .map(|block| block.text)
                .collect::<Vec<_>>();
            let focus = if cited.is_empty() {
                blocks.iter().map(|block| block.text).collect::<Vec<_>>()
            } else {
                cited
            }
            .join("\n");
            let excerpt = super::topic_review::review_excerpt(&focus, &source.content_md);
            let cost = estimated_tokens(&source_card(source, &excerpt).to_string()) + 2;
            (source.citation_index, (excerpt, cost))
        })
        .collect::<BTreeMap<_, _>>();
    let mut reserved = previews.values().map(|(_, cost)| cost).sum::<u64>();
    let mut mandatory_left = referenced.len();
    for citation in ordered {
        let mandatory = referenced.contains(&citation.citation_index);
        let preview = previews.remove(&citation.citation_index);
        let full = source_card(citation, &citation.content_md);
        let max_cost = if mandatory {
            reserved = reserved.saturating_sub(preview.as_ref().map_or(0, |(_, cost)| *cost));
            let allowed = remaining
                .saturating_sub(reserved)
                .max(remaining / mandatory_left.max(1) as u64);
            mandatory_left = mandatory_left.saturating_sub(1);
            allowed
        } else {
            remaining
        };
        let full_cost = estimated_tokens(&full.to_string()) + 2;
        if full_cost <= max_cost {
            sent_cards.push(full);
            sources.insert(citation.citation_index, citation.content_md.clone());
            if expanded && citation.kind != "external" {
                source_reads.push(ReviewSourceRead {
                    citation_index: citation.citation_index,
                    text: citation.content_md.clone(),
                });
            }
            remaining -= full_cost;
        } else if mandatory {
            excerpts_limited = true;
            let (excerpt, _) = preview.ok_or_else(|| invalid("报告来源节选目录不完整"))?;
            let card = source_card(citation, &excerpt);
            let cost = estimated_tokens(&card.to_string()) + 2;
            if cost <= max_cost && !excerpt.trim().is_empty() {
                sent_cards.push(card);
                sources.insert(citation.citation_index, excerpt.clone());
                if expanded && citation.kind != "external" {
                    source_reads.push(ReviewSourceRead {
                        citation_index: citation.citation_index,
                        text: excerpt,
                    });
                }
                remaining -= cost;
            }
        }
    }
    input["sources"] = json!(sent_cards);
    Ok(ReviewPacketPrompt {
        prompt: format!("{prefix}{input}\n</report_review>"),
        sources,
        limited: excerpts_limited,
        source_reads,
    })
}

fn without_repeated_context<'a>(replacement: &'a str, before: &str, after: &str) -> &'a str {
    let prefix = replacement
        .char_indices()
        .rev()
        .map(|(index, _)| index)
        .find(|&index| {
            index >= 12
                && replacement[..index].chars().count() >= 8
                && before.ends_with(&replacement[..index])
        });
    let replacement = &replacement[prefix.unwrap_or(0)..];
    replacement
        .strip_suffix(['。', '！', '？', '；'])
        .filter(|trimmed| after.starts_with(&replacement[trimmed.len()..]))
        .unwrap_or(replacement)
}

fn matches_source_quote(mut source: &str, quote: &str) -> bool {
    quote.trim().split("\n\n").all(|part| {
        let part = part.trim();
        if part.is_empty() {
            return false;
        }
        let Some(offset) = source.find(part) else {
            return false;
        };
        source = &source[offset + part.len()..];
        true
    })
}

fn table_signature(row: &str) -> (usize, bool, bool) {
    let row = row.trim();
    let (mut separators, mut first, mut last) = (0, false, false);
    let mut escaped = false;
    for (offset, character) in row.char_indices() {
        if character == '\\' {
            escaped = !escaped;
            continue;
        }
        if character == '|' && !escaped {
            separators += 1;
            first |= offset == 0;
            last = offset + 1 == row.len();
        }
        escaped = false;
    }
    (separators, first, last)
}

fn preserves_table_row(block: &ReviewBlock<'_>, location: Range<usize>, replacement: &str) -> bool {
    let mut revised = block.text.to_owned();
    revised.replace_range(location, replacement);
    table_signature(block.text) == table_signature(&revised)
}

fn parse_review(
    answer: &str,
    blocks: &[ReviewBlock<'_>],
    sources: &BTreeMap<usize, String>,
) -> Result<Vec<ReportIssue>, SkerryError> {
    let (value, _) = model_json::single_json_object(answer)?;
    let response: ReviewResponse = serde_json::from_value(value)
        .map_err(|error| invalid(format!("报告审稿返回了无效的格式：{error}")))?;
    response
        .issues
        .into_iter()
        .map(|issue| {
            let invalid_locator = || {
                invalid(format!(
                    "审稿第 {} 项的位置和原文引语必须能逐字定位。请核对原句：{}",
                    issue.block,
                    issue.quote.chars().take(120).collect::<String>()
                ))
            };
            let block = blocks
                .iter()
                .find(|block| block.id == issue.block)
                .ok_or_else(invalid_locator)?;
            if issue.quote.trim().is_empty()
                || issue.quote.chars().count() > 360
                || issue.reason.trim().is_empty()
                || issue.reason.chars().count() > 600
            {
                return Err(invalid_locator());
            }
            let mut matches = block.text.match_indices(&issue.quote);
            let (offset, _) = matches.next().ok_or_else(invalid_locator)?;
            if matches.next().is_some() {
                return Err(invalid_locator());
            }
            let grounded = match (issue.citation, issue.source_quote.as_deref()) {
                (Some(index), Some(quote)) if !quote.trim().is_empty() => sources
                    .get(&index)
                    .filter(|source| matches_source_quote(source, quote))
                    .map(|_| index),
                (None, None) => None,
                _ => return Err(invalid_locator()),
            };
            if issue.citation.is_some() && grounded.is_none() {
                return Err(invalid(format!("审稿第 {} 项的 source_quote 未能在本轮提供的 [S{}] 原文中逐字定位。请重新复制原文，保留空格、代码标记与标点；无法确认时撤回修订或将 citation、source_quote、replacement 全部填 null。",issue.block,issue.citation.unwrap_or_default())));
            }
            let start = block.start + offset;
            let location = start..start + issue.quote.len();
            let edit = issue
                .replacement
                .map(|mut replacement| {
                    let invalid_edit = || invalid(format!(
                        "审稿第 {} 段的替换需有已提供的原文依据，并保持单行和表格结构。请核对替换范围：{}",
                        issue.block, issue.quote
                    ));
                    let source_index = grounded.ok_or_else(invalid_edit)?;
                    let old_references = topic_pages::citation_numbers(&issue.quote);
                    let marker = format!("[S{source_index}]");
                    let remaining = &block.text[offset + issue.quote.len()..];
                    replacement = without_repeated_context(&replacement, &block.text[..offset], remaining).to_owned();
                    if remaining.trim_start().starts_with(&marker)
                        && !old_references.contains(&source_index)
                    {
                        if let Some(text) = replacement.trim_end().strip_suffix(&marker) {
                            replacement = text.trim_end().to_owned();
                        }
                    }
                    if issue.quote.trim_end().ends_with(&marker)
                        && old_references == BTreeSet::from([source_index])
                        && !replacement.trim().is_empty()
                        && topic_pages::citation_numbers(&replacement).is_empty()
                    {
                        replacement = format!("{} {marker}", replacement.trim_end());
                    }
                    let new_references = topic_pages::citation_numbers(&replacement);
                    let changes_references = new_references != old_references;
                    if !block.editable
                        || replacement == issue.quote
                        || replacement.trim().is_empty()
                        || replacement.chars().count() > 500
                        || replacement.contains(['\n', '\r'])
                        || issue.quote.contains(['\n', '\r'])
                        || (block.table && !preserves_table_row(block, offset..offset + issue.quote.len(), &replacement))
                        || (changes_references && (!new_references.contains(&source_index)
                            || new_references.difference(&old_references).any(|number|*number != source_index)))
                    {
                        return Err(invalid_edit());
                    }
                    Ok(ReportReviewEdit {
                        start: location.start,
                        end: location.end,
                        expected: issue.quote,
                        replacement,
                        source_indices: BTreeSet::from([source_index]),
                    })
                })
                .transpose()?;
            Ok(ReportIssue {
                line: block.line,
                location,
                reason: issue.reason,
                edit,
            })
        })
        .collect()
}

fn parse_review_packet(
    answer: &str,
    blocks: &[ReviewBlock<'_>],
    sources: &BTreeMap<usize, String>,
    markdown: &str,
) -> Result<Vec<ReportIssue>, SkerryError> {
    let issues = parse_review(answer, blocks, sources)?;
    let mut edits = issues
        .iter()
        .filter_map(|issue| issue.edit.clone())
        .collect::<Vec<_>>();
    edits.sort_by_key(|edit| edit.start);
    edits.dedup();
    if !edits.is_empty() {
        // Reject markup changes and overlapping edits inside this packet's
        // repair loop, before paying to review the remaining report packets.
        crate::infra::book_wiki_store::apply_report_review_edits(markdown, &edits)?;
    }
    Ok(issues)
}

fn revised_ranges(edits: &[ReportReviewEdit]) -> Vec<Range<usize>> {
    let mut prior_end = 0;
    let mut revised_end = 0;
    edits
        .iter()
        .map(|edit| {
            let start = revised_end + (edit.start - prior_end);
            revised_end = start + edit.replacement.len();
            prior_end = edit.end;
            start..revised_end
        })
        .collect()
}

fn refine_review_edits(
    original: &str,
    edits: &[ReportReviewEdit],
    candidate: &str,
    corrections: &[ReportReviewEdit],
) -> Result<Vec<ReportReviewEdit>, SkerryError> {
    use crate::infra::book_wiki_store::apply_report_review_edits;
    if apply_report_review_edits(original, edits)? != candidate {
        return Err(invalid("复核修订的初稿版本不一致"));
    }
    let corrected = apply_report_review_edits(candidate, corrections)?;
    if corrected == candidate {
        return Err(invalid("复核修订没有产生有效变化，已保留当前稿和取证"));
    }
    let mut refined = edits.to_vec();
    let mut located = 0;
    for (edit, range) in refined.iter_mut().zip(revised_ranges(edits)) {
        let mut replacement = String::new();
        let mut offset = 0;
        for correction in corrections
            .iter()
            .filter(|correction| range.start <= correction.start && correction.end <= range.end)
        {
            let start = correction.start - range.start;
            let end = correction.end - range.start;
            if offset > start
                || edit.replacement.get(start..end) != Some(correction.expected.as_str())
            {
                return Err(invalid("复核修订重叠或无法定位到当前修改"));
            }
            replacement.push_str(&edit.replacement[offset..start]);
            replacement.push_str(&correction.replacement);
            offset = end;
            edit.source_indices.extend(&correction.source_indices);
            located += 1;
        }
        replacement.push_str(&edit.replacement[offset..]);
        edit.replacement = replacement;
    }
    if located != corrections.len() {
        return Err(invalid("复核修订超出原修改范围，已保留当前稿和取证"));
    }
    if apply_report_review_edits(original, &refined)? != corrected {
        return Err(invalid("复核修订无法与原报告安全合并"));
    }
    Ok(refined)
}

fn overlaps(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

impl BookWikiService {
    pub(super) async fn audit_research_report(
        &self,
        task: &KnowledgeTask,
        plan: &ResearchPlan,
        profile: &RuntimeProfile,
        claim: &ResearchStageClaim,
        validation_run: &str,
        report: &ResearchStageContent,
    ) -> Result<Option<ReportReviewApproval>, SkerryError> {
        let report_run = report
            .content_run_id
            .as_deref()
            .ok_or_else(|| invalid("报告缺少可审稿的版本"))?;
        let origin = self.store.get_agent_run(report_run)?;
        if !origin
            .output
            .as_ref()
            .is_some_and(|output| output["authored_report"] == true)
        {
            return Ok(None);
        }
        let citations = self.store.list_agent_run_citations(report_run)?;
        let full_sources =
            self.store
                .prepare_report_review_sources(claim, validation_run, report_run)?;
        let context = ReportReviewContext {
            task,
            plan,
            profile,
            claim,
            validation_run,
            report_run,
            citations: &citations,
            full_sources: &full_sources,
        };
        let mut round = self
            .review_report_round(&context, &report.content_md, &[], &[])
            .await?;
        if !round.issues.is_empty() {
            let checked = self
                .review_report_round(&context, &report.content_md, &[], &round.issues)
                .await?;
            round.issues = checked.issues;
            round.runs.extend(checked.runs);
            round.excerpts_limited |= checked.excerpts_limited;
        }
        let mut edits = Vec::new();
        for issue in &round.issues {
            let Some(edit) = &issue.edit else {
                return Err(review_blocked(&round.issues));
            };
            edits.push(edit.clone());
        }
        edits.sort_by_key(|edit| edit.start);
        edits.dedup();
        if !edits.is_empty() {
            for pass in 0..REVIEW_CONFIRMATION_PASSES {
                self.store.append_agent_run_event(validation_run,"run.phase_changed",Some("validating"),
                    &format!("正在进行修订复核第 {}/{} 轮",pass+1,REVIEW_CONFIRMATION_PASSES),
                    &json!({"review_confirmation_pass":pass+1,"max_passes":REVIEW_CONFIRMATION_PASSES}))?;
                let candidate = crate::infra::book_wiki_store::apply_report_review_edits(
                    &report.content_md,
                    &edits,
                )?;
                let changed = revised_ranges(&edits);
                let checked = self
                    .review_report_round(&context, &candidate, &changed, &[])
                    .await?;
                round.runs.extend(checked.runs);
                round.excerpts_limited |= checked.excerpts_limited;
                if checked.issues.is_empty() {
                    break;
                }
                if pass + 1 == REVIEW_CONFIRMATION_PASSES {
                    return Err(review_blocked(&checked.issues));
                }
                let mut corrections = checked
                    .issues
                    .iter()
                    .map(|issue| {
                        issue
                            .edit
                            .clone()
                            .ok_or_else(|| review_blocked(&checked.issues))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                corrections.sort_by_key(|edit| edit.start);
                corrections.dedup();
                edits = refine_review_edits(&report.content_md, &edits, &candidate, &corrections)?;
            }
        }
        Ok(Some(ReportReviewApproval {
            report_run_id: report_run.to_owned(),
            runs: round.runs,
            reviewed_blocks: round.blocks,
            excerpts_limited: round.excerpts_limited,
            edits,
        }))
    }

    async fn review_report_round(
        &self,
        context: &ReportReviewContext<'_>,
        markdown: &str,
        changed: &[Range<usize>],
        blockers: &[ReportIssue],
    ) -> Result<ReviewRound, SkerryError> {
        let confirmation = !changed.is_empty();
        let reconsideration = !blockers.is_empty();
        let round = if confirmation {
            2
        } else if reconsideration {
            3
        } else {
            1
        };
        let in_scope = |location: &Range<usize>| {
            if confirmation {
                changed.iter().any(|range| overlaps(range, location))
            } else if reconsideration {
                blockers
                    .iter()
                    .any(|issue| overlaps(&issue.location, location))
            } else {
                true
            }
        };
        let blocks = review_blocks(markdown)
            .into_iter()
            .filter(|block| in_scope(&(block.start..block.start + block.text.len())))
            .collect::<Vec<_>>();
        if blocks.is_empty() {
            return Err(invalid("报告缺少可审查的 Markdown 正文"));
        }
        let policy = review_policy(round);
        let limit = review_input_limit(context.profile, policy.output_tokens, policy.input_limit);
        let body_limit = limit.saturating_sub(estimated_tokens(REVIEW_RULES) + 384) * 2 / 3;
        let packets = packet_ranges(&blocks, body_limit)
            .into_iter()
            .map(|range| &blocks[range])
            .collect::<Vec<_>>();
        let packet_count = packets.len();
        let mut result = ReviewRound {
            runs: Vec::new(),
            blocks: blocks.len(),
            excerpts_limited: false,
            issues: Vec::new(),
        };
        for (index, slice) in packets.into_iter().enumerate() {
            self.store.ensure_report_review_is_current(
                context.claim,
                context.validation_run,
                context.report_run,
            )?;
            let ReviewPacketPrompt {
                prompt,
                sources: originals,
                limited,
                source_reads,
            } = packet_prompt(context, slice, limit, confirmation, reconsideration)?;
            let prompt = if confirmation {
                let amendments = slice
                    .iter()
                    .map(|block| {
                        let region = block.start..block.start + block.text.len();
                        let text = changed
                            .iter()
                            .filter(|range| overlaps(range, &region))
                            .map(|range| {
                                &markdown[range.start.max(region.start)..range.end.min(region.end)]
                            })
                            .collect::<Vec<_>>();
                        json!({"block":block.id,"revised":text})
                    })
                    .collect::<Vec<_>>();
                format!(
                    "{prompt}\n<review_changes>\n{}\n</review_changes>",
                    json!(amendments)
                )
            } else if reconsideration {
                let issues = blockers.iter().filter(|issue|slice.iter().any(|block|
                    overlaps(&issue.location, &(block.start..block.start+block.text.len()))))
                    .map(|issue|json!({"line":issue.line,"quote":&markdown[issue.location.clone()],"reason":issue.reason,"proposed_replacement":issue.edit.as_ref().map(|edit|&edit.replacement)}))
                    .collect::<Vec<_>>();
                format!(
                    "{prompt}\n<review_reconsideration>\n{}\n</review_reconsideration>",
                    json!(issues)
                )
            } else {
                prompt
            };
            // Register only actual source text in this packet, not all bodies
            // loaded as candidates. Existing report numbering is inherited.
            for read in source_reads {
                let source = context
                    .full_sources
                    .iter()
                    .find(|source| source.citation_index == read.citation_index)
                    .ok_or_else(|| invalid("报告补读来源编号不对应"))?;
                let byte = source
                    .content_md
                    .find(&read.text)
                    .ok_or_else(|| invalid("报告补读片段不是同版本原文的连续区间"))?;
                let mut offset = source.content_md[..byte].chars().count();
                let characters = read.text.chars().collect::<Vec<_>>();
                for chunk in characters.chunks(12_000) {
                    let text = chunk.iter().collect::<String>();
                    let index = self.store.record_visible_agent_evidence(
                        context.validation_run,
                        &source.kind,
                        &source.object_id,
                        &source.version_id,
                        &json!({"content_md":text,"offset_chars":offset,"origin":"report_review"}),
                    )?;
                    if index != source.citation_index {
                        return Err(invalid("报告补读的引用编号发生变化"));
                    }
                    offset += chunk.len();
                }
            }
            let mut output = None;
            let mut retry = None;
            for attempt in 0..=1 {
                let prompt = match &retry {
                    Some(prior) => format!(
                        "{prompt}\n上一轮包含未通过定位或引用校验的意见。逐项对照下面的初稿与报告，保留有材料依据的实质问题，纠正引用与替换范围，撤回误判。原句与替换必须覆盖同一个范围。\n<rejected_review>\n{prior}\n</rejected_review>"
                    ),
                    None => prompt.clone(),
                };
                let budget = topic_pages::topic_output_budget(
                    context.profile,
                    &prompt,
                    policy.output_tokens,
                )?;
                let input = json!({
                    "knowledge_task_id": context.task.id,
                    "research_claim_attempt": context.claim.attempt,
                    "validation_run_id": context.validation_run,
                    "reviewed_report_run_id": context.report_run,
                    "report_review_round": round,
                    "review_packet": index + 1,
                    "review_packets": packet_count,
                    "review_packet_first_line": slice[0].line,
                    "request_max_output_tokens": budget,
                    "request_timeout_seconds": policy.timeout_seconds,
                    "bounded_extraction": policy.bounded_extraction && context.profile.provider_config.as_ref()
                        .is_some_and(|provider|provider.reasoning_policy=="auto"),
                });
                self.store.append_agent_run_event(
                    context.validation_run,
                    "run.phase_changed",
                    Some("validating"),
                    &format!("正在独立核对报告第 {}/{} 组段落", index + 1, packet_count),
                    &input,
                )?;
                for saved in self.store.find_saved_report_review_packets(
                    &context.task.id,
                    context.report_run,
                    round,
                    &prompt,
                )? {
                    let Some(answer) = saved
                        .output
                        .as_ref()
                        .and_then(|value| value["answer"].as_str())
                    else {
                        continue;
                    };
                    let Ok(issues) = parse_review_packet(answer, slice, &originals, markdown)
                    else {
                        continue;
                    };
                    // Replayed repairs remain proposals: they go through the
                    // same bounded refinement and final confirmation. Never
                    // freeze an unresolved evidence gap into the checkpoint.
                    if round != 1 && issues.iter().any(|issue| issue.edit.is_none()) {
                        continue;
                    }
                    let run = self.store.replay_report_review_packet(
                        context.claim,
                        context.validation_run,
                        context.report_run,
                        ReportReviewReplay {
                            source_run: &saved.id,
                            prompt: &prompt,
                            input: &input,
                        },
                    )?;
                    self.store.append_agent_run_event(
                        context.validation_run,
                        "run.phase_changed",
                        Some("validating"),
                        &format!("已本地复验并复用审稿第 {}/{} 组", index + 1, packet_count),
                        &json!({"revalidated_review_run_id":saved.id,"run_id":run}),
                    )?;
                    output = Some((run, issues));
                    break;
                }
                if output.is_some() {
                    break;
                }
                let (run, answer) = self
                    .run_audited(
                        &context.task.knowledge_base_id,
                        REPORT_REVIEW_TASK,
                        &input,
                        context.profile,
                        prompt,
                        None,
                    )
                    .await?;
                match parse_review_packet(&answer, slice, &originals, markdown) {
                    Ok(mut issues) => {
                        issues.retain(|issue| in_scope(&issue.location));
                        output = Some((run, issues));
                        break;
                    }
                    Err(error) if attempt == 0 => {
                        retry = Some(json!({"error":error.to_string(),
                            "draft":answer.chars().take(6_000).collect::<String>()}));
                        self.store.append_agent_run_event(
                            &run,
                            "run.validation_rejected",
                            Some("validating"),
                            "审稿摘录未能精确定位，重新核对一次",
                            &json!({"reason":error.to_string()}),
                        )?;
                    }
                    Err(error) => return Err(error),
                }
            }
            let (run, issues) = output.ok_or_else(|| invalid("未收到有效的独立审稿意见"))?;
            result.runs.push(run);
            result.issues.extend(issues);
            result.excerpts_limited |= limited;
        }
        Ok(result)
    }
}

fn review_blocked(issues: &[ReportIssue]) -> SkerryError {
    let detail = issues
        .iter()
        .take(3)
        .map(|issue| format!("第 {} 行：{}", issue.line, issue.reason))
        .collect::<Vec<_>>()
        .join("；");
    invalid(format!(
        "独立审稿发现 {} 项待复核问题，已保留当前稿和取证。{detail}",
        issues.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_review_adjudication_and_confirmation_allow_reasoning_with_larger_budgets() {
        let screening = review_policy(1);
        assert!(screening.bounded_extraction);
        for round in [2, 3] {
            let policy = review_policy(round);
            assert!(!policy.bounded_extraction);
            assert!(policy.output_tokens > screening.output_tokens);
            assert!(policy.input_limit > screening.input_limit);
            assert!(policy.timeout_seconds > screening.timeout_seconds);
        }
    }

    #[test]
    fn test_review_evidence_budget_uses_declared_capacity_and_reserves_the_reply_space() {
        let fixture = crate::core::book_wiki::topic_page_tests::Fixture::new();
        let mut profile = fixture.service.active_runtime_profile().unwrap();
        profile.provider_config = Some(crate::models::book_wiki::ModelProviderProfile {
            provider_id: "test".into(),
            display_name: "test".into(),
            api_protocol: "openai-completions".into(),
            base_url: "https://never-contact.example/v1".into(),
            model: "test".into(),
            credential_source: "environment".into(),
            api_key_env: "UNUSED".into(),
            api_key_configured: false,
            enabled: true,
            context_window: Some(1_000_000),
            max_output_tokens: Some(65_536),
            reasoning_policy: "auto".into(),
            revision: 1,
            updated_at: String::new(),
        });
        let policy = review_policy(3);
        assert_eq!(
            review_input_limit(&profile, policy.output_tokens, policy.input_limit),
            96_000
        );
        profile.provider_config.as_mut().unwrap().context_window = None;
        assert_eq!(
            review_input_limit(&profile, policy.output_tokens, policy.input_limit),
            96_000,
            "未声明容量应复用统一的应用预算，不能暗中退回 32k"
        );
        profile.provider_config.as_mut().unwrap().context_window = Some(32_768);
        let limit = review_input_limit(&profile, policy.output_tokens, policy.input_limit);
        assert!(limit + u64::from(policy.output_tokens) + 2_048 <= 32_768);
    }

    const BAD: &str = "过期读取与策略选择无关";
    const FIX: &str = "过期校验由读路径负责，改变淘汰策略是否影响过期读取率仍待实测";
    const SOURCE: &str = "切换淘汰策略不能替代 TTL 修复";

    #[test]
    fn test_review_refinement_composes_utf8_ranges_and_keeps_both_grounding_sources() {
        let original = "中文起点。错误判断。[S1]\n\n尾巴";
        let start = original.find("错误判断").unwrap();
        let edits = vec![ReportReviewEdit {
            start,
            end: start + "错误判断".len(),
            expected: "错误判断".into(),
            replacement: "中间判断：无条件有效[S2]".into(),
            source_indices: BTreeSet::from([2]),
        }];
        let candidate =
            crate::infra::book_wiki_store::apply_report_review_edits(original, &edits).unwrap();
        let start = candidate.find("无条件有效").unwrap();
        let correction = ReportReviewEdit {
            start,
            end: start + "无条件有效".len(),
            expected: "无条件有效".into(),
            replacement: "只有证据满足时有效[S3]".into(),
            source_indices: BTreeSet::from([3]),
        };
        let refined = refine_review_edits(
            original,
            &edits,
            &candidate,
            std::slice::from_ref(&correction),
        )
        .unwrap();
        assert_eq!(refined[0].source_indices, BTreeSet::from([2, 3]));
        assert_eq!(
            crate::infra::book_wiki_store::apply_report_review_edits(original, &refined).unwrap(),
            "中文起点。中间判断：只有证据满足时有效[S3][S2]。[S1]\n\n尾巴"
        );
        assert!(refine_review_edits(
            original,
            &edits,
            &candidate,
            &[correction.clone(), correction]
        )
        .is_err());
    }

    #[test]
    fn test_review_refinement_rejects_no_progress_and_edits_outside_the_revised_span() {
        let original = "错误判断。[S1]\n\n保留的邻段。";
        let edits = vec![ReportReviewEdit {
            start: 0,
            end: "错误判断".len(),
            expected: "错误判断".into(),
            replacement: "带条件的判断".into(),
            source_indices: BTreeSet::from([1]),
        }];
        let candidate =
            crate::infra::book_wiki_store::apply_report_review_edits(original, &edits).unwrap();
        let noop = ReportReviewEdit {
            start: 0,
            end: "带条件的判断".len(),
            expected: "带条件的判断".into(),
            replacement: "带条件的判断".into(),
            source_indices: BTreeSet::from([1]),
        };
        assert!(refine_review_edits(original, &edits, &candidate, &[noop]).is_err());
        let start = candidate.find("保留的邻段").unwrap();
        let outside = ReportReviewEdit {
            start,
            end: start + "保留的邻段".len(),
            expected: "保留的邻段".into(),
            replacement: "不应被修改".into(),
            source_indices: BTreeSet::from([1]),
        };
        assert!(refine_review_edits(original, &edits, &candidate, &[outside]).is_err());
    }

    #[test]
    fn test_report_audit_keeps_neighboring_clauses_and_punctuation_once() {
        let revised = without_repeated_context(
            "最直接的缺口是 P99 实测，因为书内只报告平均延迟。",
            "其中最直接的缺口是 P99 实测，因为",
            "。其余条件也需要验证。",
        );
        assert_eq!(revised, "书内只报告平均延迟");
        assert_eq!(
            without_repeated_context("P99<2 ms", "门槛是 ", "。"),
            "P99<2 ms"
        );
    }

    #[test]
    fn test_report_audit_locates_multiple_exact_excerpts_in_their_source_order() {
        let source = "条件和版本范围。\n\n实验结果及其限制。\n\n可验证建议。";
        assert!(matches_source_quote(
            source,
            "条件和版本范围。\n\n可验证建议。"
        ));
        assert!(!matches_source_quote(
            source,
            "可验证建议。\n\n条件和版本范围。"
        ));
        assert!(!matches_source_quote(
            source,
            "条件和版本范围。\n\n不可定位的结论。"
        ));
    }

    #[test]
    fn test_report_audit_repairs_a_table_cell_and_preserves_the_correct_paragraph() {
        let report = format!(
            "# 验收报告\n\n## 上线判断\n\n| 条件 | 结论 |\n| --- | --- |\n| 线上服务 | {BAD} [S1] |\n\n过期校验由读路径负责，两组事件率需要实测。[S1]\n"
        );
        let blocks = review_blocks(&report);
        let affected = blocks
            .iter()
            .find(|block| block.text.contains(BAD))
            .unwrap();
        let answer = json!({"issues":[{
            "block":affected.id,"quote":BAD,"reason":"职责分开不足以判断事件率。",
            "citation":1,"source_quote":SOURCE,"replacement":FIX
        }]});
        let sources = BTreeMap::from([(1, SOURCE.to_owned())]);
        let issues = parse_review(&answer.to_string(), &blocks, &sources).unwrap();
        let edit = issues[0].edit.as_ref().unwrap();
        assert_eq!(&report[edit.start..edit.end], BAD);
        assert_eq!(edit.replacement, FIX);
        assert_eq!(affected.line, 7);
    }

    #[test]
    fn test_report_audit_accepts_a_grounded_row_revision_without_changing_columns() {
        let report = "| 对象 | 机制 | 证据状态 |\n| --- | --- | --- |\n| 北辰 Cache | 降低查询延迟 | 已证实 [S1] |\n";
        let blocks = review_blocks(report);
        let row = blocks.last().unwrap();
        let source = "机制推测降低查询延迟，尚未测量收益。";
        let response = json!({"issues":[{"block":row.id,"quote":"北辰 Cache | 降低查询延迟 | 已证实",
            "reason":"机制判断未经过收益测量。","citation":1,"source_quote":source,
            "replacement":"北辰 Cache | 降低查询延迟 | 待验证"}]});
        let issues = parse_review(
            &response.to_string(),
            &blocks,
            &BTreeMap::from([(1, source.into())]),
        )
        .unwrap();
        let edited = crate::infra::book_wiki_store::apply_report_review_edits(
            report,
            &[issues[0].edit.clone().unwrap()],
        )
        .unwrap();
        assert!(edited.contains("| 北辰 Cache | 降低查询延迟 | 待验证 [S1] |"));
        assert_eq!(edited.lines().count(), report.lines().count());
    }

    #[test]
    fn test_report_audit_rejects_row_revisions_that_add_remove_or_escape_a_separator() {
        let report = "| 对象 | 状态 |\n| --- | --- |\n| 北辰 Cache | 已证实 [S1] |\n";
        let blocks = review_blocks(report);
        let source = "机制仍待验证。";
        for replacement in [
            "北辰 Cache | 待验证 | 新列",
            "北辰 Cache 待验证",
            "北辰 Cache \\| 待验证",
            "北辰 Cache | 待验证\n新行",
        ] {
            let response = json!({"issues":[{"block":blocks.last().unwrap().id,"quote":"北辰 Cache | 已证实",
                "reason":"机制仍待验证。","citation":1,"source_quote":source,"replacement":replacement}]});
            assert!(
                parse_review(
                    &response.to_string(),
                    &blocks,
                    &BTreeMap::from([(1, source.into())])
                )
                .is_err(),
                "{replacement}"
            );
        }
    }

    #[test]
    fn test_report_audit_counts_escaped_table_separators_and_keeps_outer_boundaries() {
        assert_eq!(table_signature("| A\\|B | 条件 |"), (3, true, true));
        assert_eq!(table_signature("| A\\\\|B | 条件 |"), (4, true, true));
        assert_eq!(table_signature("| 条件 | A\\|"), (2, true, false));
        assert_ne!(table_signature("| A | B |"), table_signature("A | B | C |"));
    }

    #[test]
    fn test_report_review_packets_keep_section_context_for_uncited_table_rows() {
        let markdown = "# 报告\n\n## 延迟\n\n延迟实测见 [S9]。\n\n| 机制 | 状态 |\n| --- | --- |\n| 缓存 | 实测 |\n\n## 时效\n\n| 条件 | 状态 |\n| --- | --- |\n| TTL | 待测 |\n\n时效边界与限制见 [S3]。\n";
        let blocks = review_blocks(markdown);
        let row = blocks
            .iter()
            .find(|block| block.text.contains("TTL"))
            .unwrap();
        assert_eq!(block_card(row)["section_citations"], json!([3]));
        assert_eq!(packet_ranges(&blocks, u64::MAX).len(), 2);
    }

    #[test]
    fn test_report_audit_checks_markup_inside_the_current_packet_repair_boundary() {
        let report = "| 条件 | 结论 |\n| --- | --- |\n| 线上 | 待验证 [S1] |";
        let blocks = review_blocks(report);
        let source = "该场景仍需验证。";
        let sources = BTreeMap::from([(1, source.into())]);
        let response = json!({"issues":[{"block":blocks.last().unwrap().id,"quote":"待验证",
            "reason":"不能添加未提供的网页内容。","citation":1,"source_quote":source,"replacement":"<img src=x>"}]});
        assert!(parse_review(&response.to_string(), &blocks, &sources).is_ok());
        assert!(parse_review_packet(&response.to_string(), &blocks, &sources, report).is_err());
    }

    #[test]
    fn test_report_audit_accepts_grounded_inline_code_edits_without_allowing_new_links() {
        let report = "使用 `cache` 时总能降低延迟。[S1]";
        let blocks = review_blocks(report);
        let source = "cache 仅在热点命中时减少重复计算，须检查命中条件。";
        let sources = BTreeMap::from([(1, source.into())]);
        let mut response = json!({"issues":[{"block":1,"quote":"使用 `cache` 时总能降低延迟",
            "reason":"收益要求热点命中条件。","citation":1,"source_quote":source,
            "replacement":"`cache` 仅在 `hot` 命中条件成立时减少重复计算"}]});
        assert!(parse_review_packet(&response.to_string(), &blocks, &sources, report).is_ok());
        response["issues"][0]["replacement"] = json!("请访问 [新页面](https://example.invalid)");
        assert!(parse_review_packet(&response.to_string(), &blocks, &sources, report).is_err());
    }

    #[test]
    #[ignore = "local diagnostic: revalidate a saved reviewer packet without model calls"]
    fn test_revalidate_saved_review_packet() {
        let path = std::path::PathBuf::from(std::env::var("WIKI_REVIEW_CASE").unwrap())
            .canonicalize()
            .unwrap();
        assert!(
            path.starts_with(std::env::temp_dir().canonicalize().unwrap())
                || path.starts_with("/private/tmp")
        );
        let case: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let markdown = case["markdown"].as_str().unwrap();
        let blocks = review_blocks(markdown)
            .into_iter()
            .filter(|block| {
                case["block_ids"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(block.id))
            })
            .collect::<Vec<_>>();
        let sources: BTreeMap<usize, String> = case["sources"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, text)| (id.parse().unwrap(), text.as_str().unwrap().into()))
            .collect();
        let parsed = parse_review_packet(
            case["answer"].as_str().unwrap(),
            &blocks,
            &sources,
            markdown,
        )
        .unwrap();
        println!(
            "saved packet revalidation: {} located issues, {} structurally valid local edits",
            parsed.len(),
            parsed.iter().filter(|issue| issue.edit.is_some()).count()
        );
        if let Some(refinements) = case["refinements"].as_array() {
            let mut edits = parsed
                .into_iter()
                .map(|issue| issue.edit.unwrap())
                .collect::<Vec<_>>();
            edits.sort_by_key(|edit| edit.start);
            for refinement in refinements {
                let candidate =
                    crate::infra::book_wiki_store::apply_report_review_edits(markdown, &edits)
                        .unwrap();
                let blocks = review_blocks(&candidate)
                    .into_iter()
                    .filter(|block| {
                        refinement["block_ids"]
                            .as_array()
                            .unwrap()
                            .contains(&json!(block.id))
                    })
                    .collect::<Vec<_>>();
                let issues = parse_review_packet(
                    refinement["answer"].as_str().unwrap(),
                    &blocks,
                    &sources,
                    &candidate,
                )
                .unwrap();
                let mut corrections = issues
                    .into_iter()
                    .map(|issue| issue.edit.unwrap())
                    .collect::<Vec<_>>();
                corrections.sort_by_key(|edit| edit.start);
                edits = refine_review_edits(markdown, &edits, &candidate, &corrections).unwrap();
            }
            println!(
                "saved refinement revalidation: {} rounds safely composed into {} original ranges",
                refinements.len(),
                edits.len()
            );
        }
    }

    #[test]
    fn test_report_audit_rejects_fabricated_locators_and_unverified_citation_changes() {
        let report = format!("工作判断是 {BAD} [S1]。");
        let blocks = review_blocks(&report);
        let sources = BTreeMap::from([(1, SOURCE.to_owned())]);
        let mut issue = json!({"issues":[{
            "block":1,"quote":BAD,"reason":"职责分开不足以判断事件率。",
            "citation":1,"source_quote":"原文没有这样写","replacement":FIX
        }]});
        assert!(parse_review(&issue.to_string(), &blocks, &sources).is_err());
        issue["issues"][0]["source_quote"] = json!(SOURCE);
        issue["issues"][0]["replacement"] = json!(format!("{FIX} [S2]"));
        assert!(parse_review(&issue.to_string(), &blocks, &sources).is_err());
        issue["issues"][0]["replacement"] = json!(format!("{FIX} [S1]"));
        let issues = parse_review(&issue.to_string(), &blocks, &sources).unwrap();
        assert_eq!(issues[0].edit.as_ref().unwrap().replacement, FIX);
        let mismatched = review_blocks("过期读取与策略选择无关 [S2]");
        issue["issues"][0]["quote"] = json!(format!("{BAD} [S2]"));
        let corrected = parse_review(&issue.to_string(), &mismatched, &sources).unwrap();
        assert_eq!(
            corrected[0].edit.as_ref().unwrap().replacement,
            format!("{FIX} [S1]")
        );
        issue["issues"][0]["replacement"] = json!(FIX);
        issue["issues"][0]["quote"] = json!("报告中不存在这个句子");
        assert!(parse_review(&issue.to_string(), &blocks, &sources).is_err());
    }

    #[test]
    fn test_report_audit_allows_threshold_expressions_and_rejects_new_html() {
        let source = "门槛是 P99<2 ms，采样窗口未规定。";
        let report = "| 项目 | 要求 |\n| --- | --- |\n| 门槛 | 尚未规定 [S1] |";
        let blocks = review_blocks(report);
        let sources = BTreeMap::from([(1, source.to_owned())]);
        let mut response = json!({"issues":[{"block":blocks.last().unwrap().id,"quote":"尚未规定",
            "reason":"原文列有门槛","citation":1,"source_quote":source,"replacement":"门槛 P99<2 ms"}]});
        let issues = parse_review(&response.to_string(), &blocks, &sources).unwrap();
        let revised = crate::infra::book_wiki_store::apply_report_review_edits(
            report,
            &[issues[0].edit.clone().unwrap()],
        )
        .unwrap();
        assert!(revised.contains("P99<2 ms [S1]"));
        response["issues"][0]["replacement"] = json!("<img src=x>");
        let issues = parse_review(&response.to_string(), &blocks, &sources).unwrap();
        assert!(crate::infra::book_wiki_store::apply_report_review_edits(
            report,
            &[issues[0].edit.clone().unwrap()],
        )
        .is_err());
    }

    #[tokio::test]
    async fn test_report_audit_blocks_delivery_and_resumes_from_the_saved_manuscript() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        use async_trait::async_trait;

        use crate::infra::book_wiki_store::BookWikiStore;
        use crate::infra::deepseek_harness::{AgentPromptRequest, AgentRuntime};
        use crate::infra::sqlite_store::SqliteStore;
        use crate::models::book_wiki::{BookKind, ReaderBook};

        const INTERMEDIATE: &str = "过期校验由读路径负责，改变淘汰策略能降低过期读取率";

        struct ReviewerRuntime {
            audit_rounds: AtomicUsize,
            writing_calls: AtomicUsize,
        }

        #[async_trait]
        impl AgentRuntime for ReviewerRuntime {
            async fn prompt(&self, request: AgentPromptRequest) -> Result<String, SkerryError> {
                if let Some((_, payload)) = request.prompt.split_once("<report_review>\n") {
                    let (payload, _) = payload.split_once("\n</report_review>").unwrap();
                    let material: Value = serde_json::from_str(payload).unwrap();
                    let round = self.audit_rounds.fetch_add(1, Ordering::SeqCst);
                    if round == 3 {
                        assert!(payload.contains(INTERMEDIATE));
                        assert!(!payload.contains(BAD));
                        let block = material["blocks"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|block| block["text"].as_str().unwrap().contains(INTERMEDIATE))
                            .unwrap();
                        return Ok(json!({"issues":[{"block":block["block"],
                            "quote":"改变淘汰策略能降低过期读取率","reason":"原文未给出发生率实测。",
                            "citation":1,"source_quote":SOURCE,
                            "replacement":"改变淘汰策略是否影响过期读取率仍待实测"}]}).to_string());
                    }
                    if round == 4 {
                        assert!(payload.contains(FIX));
                        assert!(!payload.contains(BAD));
                        return Ok(json!({"issues":[]}).to_string());
                    }
                    let block = material["blocks"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|block| block["text"].as_str().unwrap().contains(BAD))
                        .unwrap();
                    assert!(material["sources"][0]["text"]
                        .as_str()
                        .unwrap()
                        .contains(SOURCE));
                    return Ok(json!({"issues":[{
                        "block":block["block"],"quote":BAD,"reason":"能力归属不能断言事件率。",
                        "citation":1,"source_quote":SOURCE,"replacement":if round<2 {None} else {Some(INTERMEDIATE)}
                    }]}).to_string());
                }
                self.writing_calls.fetch_add(1, Ordering::SeqCst);
                if request
                    .prompt
                    .contains("<research_phase>plan</research_phase>")
                {
                    return Ok(json!({"goal":"核对过期数据","report_title":"过期读取验收",
                        "constraints":["按原文解释"],"acceptance":["区分职责和观测结果"],"depth":"brief","terminology":[],
                        "questions":[{"id":"condition","title":"过期校验的条件","question":"过期如何核对","required_evidence":["读路径职责"],"expected_output_tokens":400}]
                    }).to_string());
                }
                if request
                    .prompt
                    .contains("<research_phase>section</research_phase>")
                {
                    assert!(request.prompt.contains(SOURCE));
                    return Ok(json!({"summary":"过期校验的职责",
                        "content_md":format!("{SOURCE}。[S1] 两组指标仍缺实测。"),
                        "findings":[{"finding":"缺发生率数据","status":"partial","citation_indices":[1],"limitations":["需测试"]}]
                    }).to_string());
                }
                if let Some(answer) =
                    super::super::research_workflow::tests::authored_report_answer(&request.prompt)
                {
                    if request
                        .prompt
                        .contains("<research_phase>report_chapter</research_phase>")
                    {
                        let mut chapter: Value = serde_json::from_str(&answer).unwrap();
                        chapter["summary"] = json!("保留对照实验");
                        chapter["content_md"]=json!(format!("| 条件 | 判断 |\n| --- | --- |\n| 灰度 | {BAD} [S1] |\n\n两组指标仍缺实测。[S1]"));
                        chapter["findings"] = json!([{"finding":"缺发生率数据","status":"partial","citation_indices":[1],"limitations":["需测试"]}]);
                        return Ok(chapter.to_string());
                    }
                    return Ok(answer);
                }
                panic!("unexpected report audit fixture request")
            }
        }

        let runtime = Arc::new(ReviewerRuntime {
            audit_rounds: AtomicUsize::new(0),
            writing_calls: AtomicUsize::new(0),
        });
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir(&book).unwrap();
        std::fs::write(
            book.join("过期.md"),
            format!("# 过期校验的条件\n\n{SOURCE}。"),
        )
        .unwrap();
        let store = BookWikiStore::new(Arc::new(
            SqliteStore::new(&dir.path().join("audit.db")).unwrap(),
        ));
        store
            .save_reader_books(&[ReaderBook {
                id: "review-book".into(),
                path: book.to_string_lossy().into_owned(),
                kind: BookKind::Folder,
                name: "校验来源".into(),
                description: String::new(),
                category: String::new(),
                added_at: 1,
                progress: None,
            }])
            .unwrap();
        let service = BookWikiService::new(store.clone(), runtime.clone());
        let base = service
            .initialize_and_sync("review-book")
            .unwrap()
            .knowledge_base;
        let task = store
            .create_task(
                &base.id,
                "过期校验的条件",
                "需要核对 TTL 与淘汰职责",
                "research",
            )
            .unwrap();
        let initial_error = service.execute_task(&task.id).await.unwrap_err();
        assert!(
            initial_error.to_string().contains("待复核"),
            "{initial_error}"
        );
        let saved_authoring_calls = runtime.writing_calls.load(Ordering::SeqCst);
        let draft = service.get_task_result(&task.id).unwrap();
        assert!(!draft.report_verified);
        assert!(draft.task.result_summary.contains(BAD));
        let old_revision = store
            .get_research_stage_content(&task.id, "report", None)
            .unwrap()
            .stage
            .revision;

        // A chapter's source directory must not divide the budget so evenly
        // that the statement's actual source is clipped despite spare room.
        {
            let seed = store
                .list_agent_run_citations(&draft.run_id)
                .unwrap()
                .remove(0);
            let sources = (1..=10)
                .map(|index| {
                    let mut source = seed.clone();
                    source.citation_index = index;
                    source.content_md = if index == 1 {
                        format!("{}末尾的边界必须保留。", "依据。\n".repeat(1_000))
                    } else {
                        "directory details\n".repeat(400)
                    };
                    source
                })
                .collect::<Vec<_>>();
            let report = "核对机制。[S1]\n\n来源目录 [S2][S3][S4][S5][S6][S7][S8][S9][S10]";
            let blocks = review_blocks(report);
            let plan = store
                .get_research_workspace(&task.id)
                .unwrap()
                .unwrap()
                .plan
                .unwrap();
            let profile = service.active_runtime_profile().unwrap();
            let claim = ResearchStageClaim {
                task_id: task.id.clone(),
                stage_key: "validation".into(),
                claim_id: "fixture".into(),
                attempt: 1,
            };
            let context = ReportReviewContext {
                task: &task,
                plan: &plan,
                profile: &profile,
                claim: &claim,
                validation_run: "fixture",
                report_run: &draft.run_id,
                citations: &sources,
                full_sources: &sources,
            };
            let packet = packet_prompt(&context, &blocks[..1], 20_000, false, true).unwrap();
            assert!(packet.sources[&1].ends_with("末尾的边界必须保留。"));
            assert!(estimated_tokens(&packet.prompt) <= 20_000);
        }

        let result = service.execute_task(&task.id).await.unwrap();
        assert!(result.report_verified);
        assert_eq!(
            result.task.result_summary,
            draft.task.result_summary.replace(BAD, FIX)
        );
        assert_ne!(result.run_id, draft.run_id);
        assert_eq!(result.evidence, draft.evidence);
        assert_eq!(
            runtime.writing_calls.load(Ordering::SeqCst),
            saved_authoring_calls,
            "fact-audit resume must preserve the already completed writing and argument review"
        );
        assert_eq!(runtime.audit_rounds.load(Ordering::SeqCst), 5);
        assert!(store
            .get_research_stage_content(&task.id, "report", Some(old_revision))
            .unwrap()
            .content_md
            .contains(BAD));
        let outline = store.research_report_outline(&result.run_id).unwrap();
        let end = outline[0]["byte_end"].as_u64().unwrap() as usize;
        assert_eq!(end, result.task.result_summary.len());
        let validation = store
            .get_research_stage_content(&task.id, "validation", None)
            .unwrap();
        assert!(validation.stage.summary.contains("修订 1 处"));
    }
}
