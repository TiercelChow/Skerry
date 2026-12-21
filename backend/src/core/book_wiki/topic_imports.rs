use std::collections::HashSet;

use super::topic_pages::validate_topic_output;
use super::{hash_text, BookWikiService};
use crate::error::SkerryError;
use crate::infra::book_wiki_store::{topic_id, PreparedTopicImport};
use crate::models::wiki_topics::{
    TopicDraftBatchImportRequest, TopicDraftBatchImportResponse, TopicDraftImportRequest,
    TopicExcerpt, TopicImportLink, TopicImportSource, TopicLink, TopicPage,
};

const MAX_IMPORT_SOURCES: usize = 24;
const MAX_BATCH_PAGES: usize = 60;
const MAX_LINKS_PER_PAGE: usize = 24;
const MAX_OVERVIEW_CHARS: usize = 8_000;

fn normalize_ws(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl BookWikiService {
    fn resolve_import_source(
        &self,
        base_id: &str,
        source: &TopicImportSource,
    ) -> Result<TopicExcerpt, SkerryError> {
        let quote = source
            .quote
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let quote_start = source
            .quote_start
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let quote_end = source
            .quote_end
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if quote.is_some() || quote_start.is_some() || quote_end.is_some() {
            let full = self
                .store
                .topic_span_full(base_id, &source.span_id)?
                .filter(|excerpt| {
                    excerpt.document_id == source.document_id
                        && excerpt.version_id == source.version_id
                })
                .ok_or_else(|| {
                    SkerryError::KnowledgeConflict(
                        "导入的来源版本或片段已失效，请重新读取原文".into(),
                    )
                })?;
            let (byte_start, byte_end) = if let Some(needle) = quote {
                let start = full.content.find(needle).ok_or_else(|| {
                    SkerryError::KnowledgeConflict(
                        "引用的原文摘录未在当前版本片段中逐字匹配，请重新读取原文".into(),
                    )
                })?;
                (start, start + needle.len())
            } else {
                let (Some(start_anchor), Some(end_anchor)) = (quote_start, quote_end) else {
                    return Err(SkerryError::KnowledgeValidation(
                        "使用起止锚点定位时需同时提供 quote_start 与 quote_end".into(),
                    ));
                };
                let start = full.content.find(start_anchor).ok_or_else(|| {
                    SkerryError::KnowledgeConflict(
                        "quote_start 未在当前版本片段中匹配，请重新读取原文".into(),
                    )
                })?;
                let after = start + start_anchor.len();
                let rel_end = full.content[after..].find(end_anchor).ok_or_else(|| {
                    SkerryError::KnowledgeConflict(
                        "quote_end 未在 quote_start 之后匹配，请重新读取原文".into(),
                    )
                })?;
                (start, after + rel_end + end_anchor.len())
            };
            let matched = &full.content[byte_start..byte_end];
            let char_len = matched.chars().count();
            if char_len == 0 || char_len > 12_000 {
                return Err(SkerryError::KnowledgeValidation(
                    "每段来源必须为 1–12000 字符的有效范围".into(),
                ));
            }
            let char_offset = full.content[..byte_start].chars().count();
            return Ok(TopicExcerpt {
                span_id: full.span_id,
                document_id: full.document_id,
                version_id: full.version_id,
                source_path: full.source_path,
                heading: full.heading,
                offset: char_offset,
                content: matched.to_string(),
            });
        }

        if source.length == 0 || source.length > 12_000 || source.offset > i32::MAX as usize {
            return Err(SkerryError::KnowledgeValidation(
                "每段来源必须为 1–12000 字符的有效范围".into(),
            ));
        }
        self.store
            .topic_excerpt(base_id, &source.span_id, source.offset, source.length)?
            .filter(|excerpt| {
                excerpt.document_id == source.document_id
                    && excerpt.version_id == source.version_id
                    && excerpt.content.chars().count() == source.length
            })
            .ok_or_else(|| {
                SkerryError::KnowledgeConflict("导入的来源版本或范围已失效，请重新读取原文".into())
            })
    }

    fn resolve_import_links(
        &self,
        base_id: &str,
        self_page_id: &str,
        raw_links: Option<&[TopicImportLink]>,
    ) -> Result<Option<Vec<TopicLink>>, SkerryError> {
        let Some(links) = raw_links else {
            return Ok(None);
        };
        if links.len() > MAX_LINKS_PER_PAGE {
            return Err(SkerryError::KnowledgeValidation(format!(
                "单页关联主题不能超过 {MAX_LINKS_PER_PAGE} 条"
            )));
        }
        let mut resolved = Vec::new();
        let mut seen = HashSet::new();
        for item in links {
            let explicit_id = item
                .target_page_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let explicit_title = item
                .target_title
                .as_deref()
                .map(normalize_ws)
                .filter(|s| !s.is_empty());
            let (target_id, title) = match (explicit_id, explicit_title) {
                (Some(pid), Some(title)) => (pid.to_string(), title),
                (Some(pid), None) => {
                    let title = self
                        .store
                        .find_topic_page(base_id, pid)?
                        .map(|p| p.page.title)
                        .ok_or_else(|| {
                            SkerryError::KnowledgeValidation(format!("关联目标主题不存在：{pid}"))
                        })?;
                    (pid.to_string(), title)
                }
                (None, Some(title)) => (topic_id(base_id, &title), title),
                (None, None) => {
                    return Err(SkerryError::KnowledgeValidation(
                        "每条主题关联需提供 target_title 或 target_page_id".into(),
                    ));
                }
            };
            if target_id == self_page_id || !seen.insert(target_id.clone()) {
                continue;
            }
            let reason: String = item.reason.trim().chars().take(240).collect();
            resolved.push(TopicLink {
                page_id: target_id,
                title: title.chars().take(120).collect(),
                reason,
            });
        }
        Ok(Some(resolved))
    }

    fn prepare_topic_import(
        &self,
        base_id: &str,
        mut request: TopicDraftImportRequest,
    ) -> Result<PreparedTopicImport, SkerryError> {
        request.title = normalize_ws(&request.title);
        request.markdown = request.markdown.trim().to_string();
        if request.title.is_empty()
            || request.title.chars().count() > 120
            || !(1..=MAX_IMPORT_SOURCES).contains(&request.sources.len())
        {
            return Err(SkerryError::KnowledgeValidation(format!(
                "请填写最多 120 字的标题并提交 1–{MAX_IMPORT_SOURCES} 个来源范围"
            )));
        }
        validate_topic_output(&request.markdown, request.sources.len(), true)?;
        let mut excerpts = Vec::with_capacity(request.sources.len());
        let mut normalized_sources = Vec::with_capacity(request.sources.len());
        let mut total = 0usize;
        for source in &request.sources {
            let excerpt = self.resolve_import_source(base_id, source)?;
            let char_len = excerpt.content.chars().count();
            total += char_len;
            if total > 20_000 {
                return Err(SkerryError::KnowledgeValidation(
                    "单次导入来源合计不能超过 20000 字符".into(),
                ));
            }
            normalized_sources.push(TopicImportSource {
                document_id: excerpt.document_id.clone(),
                span_id: excerpt.span_id.clone(),
                version_id: excerpt.version_id.clone(),
                offset: excerpt.offset,
                length: char_len,
                quote: None,
                quote_start: None,
                quote_end: None,
            });
            excerpts.push(excerpt);
        }
        let self_page_id = request
            .page_id
            .clone()
            .unwrap_or_else(|| topic_id(base_id, &request.title));
        let links = self.resolve_import_links(base_id, &self_page_id, request.links.as_deref())?;
        request.sources = normalized_sources;
        // Page ID and optimistic version are transport guards; content + links define repeat identity.
        let hash = hash_text(
            &serde_json::json!([request.title, request.markdown, request.sources, links])
                .to_string(),
        );
        Ok(PreparedTopicImport {
            request,
            excerpts,
            links,
            input_hash: hash,
        })
    }

    pub fn import_topic_draft(
        &self,
        base_id: &str,
        request: TopicDraftImportRequest,
    ) -> Result<TopicPage, SkerryError> {
        self.store.get_active_base(base_id)?;
        let prepared = self.prepare_topic_import(base_id, request)?;
        self.store.import_topic_draft(base_id, &prepared)
    }

    pub fn import_topic_draft_batch(
        &self,
        base_id: &str,
        request: TopicDraftBatchImportRequest,
    ) -> Result<TopicDraftBatchImportResponse, SkerryError> {
        self.store.get_active_base(base_id)?;
        if request.pages.is_empty() || request.pages.len() > MAX_BATCH_PAGES {
            return Err(SkerryError::KnowledgeValidation(format!(
                "批量导入需包含 1–{MAX_BATCH_PAGES} 篇主题草稿"
            )));
        }
        let overview = request
            .overview
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if overview.is_some_and(|text| text.chars().count() > MAX_OVERVIEW_CHARS) {
            return Err(SkerryError::KnowledgeValidation(format!(
                "全书导览 overview 不能超过 {MAX_OVERVIEW_CHARS} 字符"
            )));
        }
        let mut prepared = Vec::with_capacity(request.pages.len());
        let mut seen_pages = HashSet::new();
        for (index, page) in request.pages.into_iter().enumerate() {
            let label = normalize_ws(&page.title);
            let item = self.prepare_topic_import(base_id, page).map_err(|err| {
                let name = if label.is_empty() {
                    format!("第 {} 篇", index + 1)
                } else {
                    format!("《{label}》")
                };
                match err {
                    SkerryError::KnowledgeValidation(msg) => {
                        SkerryError::KnowledgeValidation(format!("{name}：{msg}"))
                    }
                    SkerryError::KnowledgeConflict(msg) => {
                        SkerryError::KnowledgeConflict(format!("{name}：{msg}"))
                    }
                    other => other,
                }
            })?;
            let pid = item
                .request
                .page_id
                .clone()
                .unwrap_or_else(|| topic_id(base_id, &item.request.title));
            if !seen_pages.insert(pid) {
                return Err(SkerryError::KnowledgeValidation(format!(
                    "批量导入包含重复主题：《{}》",
                    item.request.title
                )));
            }
            prepared.push(item);
        }
        let pages = self
            .store
            .import_topic_draft_batch(base_id, overview, &prepared)?;
        Ok(TopicDraftBatchImportResponse {
            imported: pages.len(),
            pages,
        })
    }

    pub fn draft_reader_selection(
        &self,
        base_id: &str,
        source_path: &str,
        selection: &str,
        title: Option<&str>,
    ) -> Result<TopicPage, SkerryError> {
        self.store.get_syncable_base(base_id)?;
        let source_path = source_path.trim().trim_start_matches('/');
        let selection = selection.trim();
        if source_path.is_empty() || selection.is_empty() || selection.chars().count() > 5_000 {
            return Err(SkerryError::KnowledgeValidation(
                "请选择不超过 5000 字的已同步原文".into(),
            ));
        }
        let excerpt = self
            .store
            .reader_selection_excerpt(base_id, source_path, selection)?
            .ok_or_else(|| {
                SkerryError::KnowledgeValidation(
                    "未能在当前原文中定位选区，请同步来源后重试".into(),
                )
            })?;
        let title = format!(
            "摘录 · {}",
            title
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .unwrap_or(selection)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(48)
                .collect::<String>()
        );
        let markdown = format!(
            "## 原文摘录\n\n{}\n\n[S1]",
            selection
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('[', "&#91;")
                .lines()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        self.import_topic_draft(
            base_id,
            TopicDraftImportRequest {
                page_id: None,
                expected_revision_id: None,
                title,
                markdown,
                sources: vec![TopicImportSource {
                    document_id: excerpt.document_id,
                    span_id: excerpt.span_id,
                    version_id: excerpt.version_id,
                    offset: excerpt.offset,
                    length: excerpt.content.chars().count(),
                    quote: None,
                    quote_start: None,
                    quote_end: None,
                }],
                links: None,
            },
        )
    }
}
