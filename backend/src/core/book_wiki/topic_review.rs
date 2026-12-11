use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

use super::topic_pages::citation_numbers;
use super::BookWikiService;
use crate::error::SkerryError;
use crate::infra::book_wiki_store::topic_review_snapshot;
use crate::models::wiki_review::{
    TopicReviewIssue, TopicReviewKind, TopicReviewLocation, TopicReviewPage, TopicReviewStatus,
};

const MAX_REVIEW_FLAGS: usize = 32;

struct Passage<'a> {
    page: &'a TopicReviewPage,
    heading: String,
    line: usize,
    text: String,
}

impl Passage<'_> {
    fn location(&self, quote: String) -> TopicReviewLocation {
        TopicReviewLocation {
            page_id: self.page.id.clone(),
            title: self.page.title.clone(),
            heading: self.heading.clone(),
            line: self.line,
            quote,
        }
    }
}

struct PageMaterial<'a> {
    passages: Vec<Passage<'a>>,
    citations: HashMap<usize, String>,
}

impl BookWikiService {
    pub fn topic_review_status(&self, base_id: &str) -> Result<TopicReviewStatus, SkerryError> {
        self.store.get_base(base_id)?;
        let pages = self.store.topic_review_pages(base_id)?;
        let snapshot = topic_review_snapshot(&pages);
        let material = self.topic_review_material(base_id, &pages)?;
        let suspected = material
            .iter()
            .flat_map(lexical_findings)
            .take(MAX_REVIEW_FLAGS)
            .collect();
        let latest = self.store.latest_topic_review(base_id, &snapshot)?;
        Ok(TopicReviewStatus { suspected, latest })
    }

    fn topic_review_material<'a>(
        &self,
        base_id: &str,
        pages: &'a [TopicReviewPage],
    ) -> Result<Vec<PageMaterial<'a>>, SkerryError> {
        pages
            .iter()
            .filter(|page| !page.stale)
            .map(|page| {
                let citations = if page.run_id.is_empty() {
                    self.store
                        .list_topic_revision_citations(base_id, &page.revision)?
                        .into_iter()
                        .map(|citation| (citation.citation_index, citation.content_md))
                        .collect()
                } else {
                    self.store
                        .list_agent_run_citations(&page.run_id)?
                        .into_iter()
                        .filter(|citation| citation.kind == "source_span")
                        .map(|citation| (citation.citation_index, citation.content_md))
                        .collect()
                };
                Ok(PageMaterial {
                    passages: markdown_passages(page),
                    citations,
                })
            })
            .collect()
    }
}

fn markdown_passages(page: &TopicReviewPage) -> Vec<Passage<'_>> {
    let mut passages = Vec::new();
    let mut heading = page.title.clone();
    let mut text = String::new();
    let mut active = None;
    let mut line = 0;
    let mut depth = 0_usize;
    for (event, offset) in
        Parser::new_ext(&page.markdown, Options::ENABLE_TABLES).into_offset_iter()
    {
        match event {
            Event::Start(tag) => {
                if active.is_none()
                    && matches!(
                        tag,
                        Tag::Paragraph | Tag::Item | Tag::TableRow | Tag::Heading { .. }
                    )
                {
                    active = Some(tag.to_end());
                    line = page.markdown[..offset.start]
                        .bytes()
                        .filter(|&byte| byte == b'\n')
                        .count()
                        + 1;
                }
                if active.is_some() {
                    depth += 1;
                }
            }
            Event::End(tag) if active.is_some() => {
                depth -= 1;
                if tag == TagEnd::TableCell {
                    text.push(' ');
                }
                if depth == 0 && active == Some(tag) {
                    active = None;
                    let block = std::mem::take(&mut text);
                    let block = block.trim();
                    if matches!(tag, TagEnd::Heading(_)) {
                        heading = block.to_string();
                    } else if block.chars().count() >= 12 {
                        passages.push(Passage {
                            page,
                            heading: heading.clone(),
                            line,
                            text: block.to_owned(),
                        });
                    }
                }
            }
            Event::Text(content) | Event::Code(content) if active.is_some() => {
                text.push_str(&content)
            }
            Event::SoftBreak | Event::HardBreak if active.is_some() => text.push(' '),
            _ => {}
        }
    }
    passages
}

fn literals(text: &str) -> Vec<&str> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    let Some(pattern) = PATTERN.get_or_init(|| Regex::new(
        r"(?i)\d{4}-\d{1,2}-\d{1,2}|[+-]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?:\s*(?:%|％|毫秒|微秒|秒|分钟|字节|ms|ns|μs|µs|us|[KMGTP]i?B|rps|tps|tokens?|个位置|个请求))?"
    ).ok()) else { return Vec::new(); };
    pattern
        .find_iter(text)
        .filter_map(|value| {
            let raw = value.as_str();
            // Skip generated source numbers and low-information bare counts.
            let before = &text[..value.start()];
            if before.ends_with("[S") && text[value.end()..].starts_with(']') {
                return None;
            }
            let digits = raw.bytes().filter(u8::is_ascii_digit).count();
            (digits >= 4
                || raw.contains('.')
                || raw.chars().any(|character| {
                    character.is_alphabetic() || character == '%' || character == '％'
                }))
            .then_some(raw)
        })
        .collect()
}

fn normalized_number(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace() && *character != ',')
        .collect::<String>()
        .replace("毫秒", "ms")
        .replace("微秒", "us")
        .replace(['µ', 'μ'], "u")
        .replace('％', "%")
}

fn quotations(text: &str) -> Vec<&str> {
    static PATTERN: OnceLock<Option<Regex>> = OnceLock::new();
    let Some(pattern) =
        PATTERN.get_or_init(|| Regex::new(r#"“([^”\n]{15,150})”|"([^"\n]{24,150})""#).ok())
    else {
        return Vec::new();
    };
    pattern
        .captures_iter(text)
        .filter_map(|groups| {
            groups
                .get(1)
                .or_else(|| groups.get(2))
                .map(|item| item.as_str())
        })
        .collect()
}

fn lexical_findings(page: &PageMaterial<'_>) -> Vec<TopicReviewIssue> {
    let mut findings = Vec::new();
    let mut seen_values = HashSet::new();
    let mut seen_quotes = HashSet::new();
    for passage in &page.passages {
        let mut cited = citation_numbers(&passage.text)
            .into_iter()
            .filter_map(|number| page.citations.get(&number))
            .collect::<Vec<_>>();
        let source_scope = if cited.is_empty() {
            // Some tables and short passages use a nearby citation.
            cited.extend(page.citations.values());
            "该主题保存的"
        } else {
            "行内引用的"
        };
        let values = cited
            .iter()
            .flat_map(|citation| literals(citation))
            .map(normalized_number)
            .collect::<HashSet<_>>();
        for literal in literals(&passage.text) {
            let normalized = normalized_number(literal);
            if !values.contains(&normalized) && seen_values.insert(normalized) {
                findings.push(TopicReviewIssue {
                    kind: TopicReviewKind::Number,
                    location: passage.location(passage.text.chars().take(200).collect()),
                    related: None,
                    detail: format!(
                        "本段的「{literal}」未在{source_scope}原文范围找到。请核对单位、推导或出处。"
                    ),
                });
            }
        }
        for quote in quotations(&passage.text) {
            let needle = quote.split_whitespace().collect::<Vec<_>>().join(" ");
            if !cited.iter().any(|citation| {
                citation
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(&needle)
            }) && seen_quotes.insert(needle)
            {
                findings.push(TopicReviewIssue {
                    kind: TopicReviewKind::Quotation,
                    location: passage.location(quote.to_owned()),
                    related: None,
                    detail: format!("该段引语未在{source_scope}原文中逐字匹配，请核对是否为转述。"),
                });
            }
        }
        if findings.len() >= MAX_REVIEW_FLAGS {
            break;
        }
    }
    findings
}
