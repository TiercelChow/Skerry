use super::topic_pages::validate_topic_output;
use super::{hash_text, BookWikiService};
use crate::error::SkerryError;
use crate::models::wiki_topics::{TopicDraftImportRequest, TopicImportSource, TopicPage};
impl BookWikiService {
    pub fn import_topic_draft(
        &self,
        base_id: &str,
        mut request: TopicDraftImportRequest,
    ) -> Result<TopicPage, SkerryError> {
        self.store.get_active_base(base_id)?;
        request.title = request
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        request.markdown = request.markdown.trim().to_string();
        if request.title.is_empty()
            || request.title.chars().count() > 120
            || !(1..=12).contains(&request.sources.len())
        {
            return Err(SkerryError::KnowledgeValidation(
                "请填写最多 120 字的标题并提交 1–12 个来源范围".into(),
            ));
        }
        validate_topic_output(&request.markdown, request.sources.len(), true)?;
        let mut excerpts = Vec::new();
        let mut total = 0;
        for source in &request.sources {
            if source.length == 0 || source.length > 12_000 || source.offset > i32::MAX as usize {
                return Err(SkerryError::KnowledgeValidation(
                    "每段来源必须为 1–12000 字符的有效范围".into(),
                ));
            }
            let excerpt = self
                .store
                .topic_excerpt(base_id, &source.span_id, source.offset, source.length)?
                .filter(|excerpt| {
                    excerpt.document_id == source.document_id
                        && excerpt.version_id == source.version_id
                        && excerpt.content.chars().count() == source.length
                })
                .ok_or_else(|| {
                    SkerryError::KnowledgeConflict(
                        "导入的来源版本或范围已失效，请重新读取原文".into(),
                    )
                })?;
            total += source.length;
            if total > 20_000 {
                return Err(SkerryError::KnowledgeValidation(
                    "单次导入来源合计不能超过 20000 字符".into(),
                ));
            }
            excerpts.push(excerpt);
        }
        // Page ID and optimistic version are transport guards; content defines repeat identity.
        let hash = hash_text(
            &serde_json::json!([request.title, request.markdown, request.sources]).to_string(),
        );
        self.store
            .import_topic_draft(base_id, &request, &excerpts, &hash)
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
                }],
            },
        )
    }
}
