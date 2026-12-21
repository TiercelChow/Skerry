use super::{source_structure, BookWikiService};
use crate::error::SkerryError;
use crate::models::wiki_topics::{
    TopicDraftPublishTarget, TopicPage, TopicPublication, TopicSection,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::BTreeSet;
mod writeback;
pub(super) const PAGE_CHARS: usize = 12_000;
impl BookWikiService {
    pub fn publish_topic(
        &self,
        base_id: &str,
        page_id: &str,
        revision_id: &str,
    ) -> Result<TopicPage, SkerryError> {
        let draft = self.store.topic_revision(base_id, page_id, revision_id)?;
        let sections = split_topic_sections(&draft.markdown);
        self.store
            .publish_topic_sections(base_id, page_id, revision_id, &sections)
    }
    pub fn publish_topic_drafts(
        &self,
        base_id: &str,
        targets: &[TopicDraftPublishTarget],
    ) -> Result<usize, SkerryError> {
        if targets.is_empty() || targets.len() > 100 {
            return Err(SkerryError::KnowledgeValidation(
                "批量发布需选择 1–100 篇待审核草稿".into(),
            ));
        }
        let mut seen = BTreeSet::new();
        let mut publications = Vec::with_capacity(targets.len());
        for target in targets {
            if !seen.insert(&target.page_id) {
                return Err(SkerryError::KnowledgeValidation(
                    "批量发布列表包含重复的主题 ID".into(),
                ));
            }
            let draft = self
                .store
                .topic_revision(base_id, &target.page_id, &target.revision_id)?;
            publications.push(TopicPublication {
                page_id: target.page_id.clone(),
                revision_id: draft.id,
                sections: split_topic_sections(&draft.markdown),
            });
        }
        self.store
            .publish_topic_drafts_sections(base_id, &publications)
    }
    pub fn publish_topic_build(
        &self,
        base_id: &str,
        attempt_id: &str,
    ) -> Result<usize, SkerryError> {
        let build = self
            .store
            .topic_book_build(base_id)?
            .filter(|build| {
                build.id == attempt_id
                    && build.phase == "finished"
                    && !build.outdated
                    && build.error.is_none()
            })
            .ok_or_else(|| {
                SkerryError::KnowledgeConflict("请刷新并选择已结束且原文有效的编译批次".into())
            })?;
        let mut pages = Vec::new();
        for page in build
            .pages
            .iter()
            .filter(|page| page.focus.is_some() && page.error.is_none())
        {
            if let Some(revision_id) = &page.revision_id {
                let current = self.store.topic_page(base_id, &page.page_id)?;
                if let Some(draft) = current.draft.filter(|draft| &draft.id == revision_id) {
                    pages.push(TopicPublication {
                        page_id: page.page_id.clone(),
                        revision_id: draft.id,
                        sections: split_topic_sections(&draft.markdown),
                    });
                }
            }
        }
        self.store
            .publish_topic_build_sections(base_id, attempt_id, &pages)
    }
    pub fn edit_topic_draft(
        &self,
        base_id: &str,
        page_id: &str,
        revision_id: &str,
        markdown: &str,
    ) -> Result<TopicPage, SkerryError> {
        let draft = self.store.topic_revision(base_id, page_id, revision_id)?;
        validate_topic_output(markdown, draft.evidence_count, true)?;
        self.store.edit_topic_markdown(
            base_id,
            page_id,
            revision_id,
            markdown.trim(),
            &citation_numbers(markdown),
        )
    }
}
fn split_topic_sections(markdown: &str) -> Vec<TopicSection> {
    let headings = source_structure::parse_document(markdown).headings;
    let starts = std::iter::once((0, "导读".to_string()))
        .chain(
            headings
                .into_iter()
                .filter(|heading| heading.level <= 2)
                .map(|heading| (heading.start, heading.title)),
        )
        .collect::<Vec<_>>();
    starts
        .iter()
        .enumerate()
        .filter_map(|(index, (start, title))| {
            let end = starts
                .get(index + 1)
                .map_or(markdown.len(), |(start, _)| *start);
            let section = markdown[*start..end].trim();
            (!section.is_empty()).then(|| TopicSection {
                heading: title.clone(),
                markdown: section.into(),
            })
        })
        .collect()
}
pub(super) fn validate_topic_output(
    markdown: &str,
    count: usize,
    is_page: bool,
) -> Result<(), SkerryError> {
    let output = markdown.trim();
    if output.is_empty() || is_page && output.chars().count() > PAGE_CHARS {
        return Err(SkerryError::KnowledgeValidation(
            "草稿正文为空或超过 12000 字符".into(),
        ));
    }
    let references = citation_numbers(output);
    if let Some(number) = references
        .iter()
        .find(|&&number| number == 0 || number > count)
    {
        return Err(SkerryError::KnowledgeValidation(format!(
            "正文使用了未分配的原文引用 [S{number}]"
        )));
    }
    if is_page && references.is_empty() {
        return Err(SkerryError::KnowledgeValidation(
            "主题稿缺少可核对的行内原文引用，请重试".into(),
        ));
    }
    Ok(())
}
pub(super) fn citation_numbers(markdown: &str) -> BTreeSet<usize> {
    let mut numbers = BTreeSet::new();
    let mut skipped = 0usize;
    let mut text = String::new();
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. }) => {
                numbers.extend(citation_markers(&text).map(|(_, _, number)| number));
                text.clear();
                skipped += 1;
            }
            Event::End(TagEnd::CodeBlock | TagEnd::Link | TagEnd::Image) => {
                skipped = skipped.saturating_sub(1)
            }
            Event::Text(value) if skipped == 0 => text.push_str(&value),
            _ => {
                numbers.extend(citation_markers(&text).map(|(_, _, number)| number));
                text.clear();
            }
        }
    }
    numbers.extend(citation_markers(&text).map(|(_, _, number)| number));
    numbers
}
fn citation_markers(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    text.match_indices("[S").filter_map(|(start, _)| {
        let tail = &text[start + 2..];
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0 && tail.as_bytes().get(digits) == Some(&b']')).then(|| {
            (
                start,
                start + 3 + digits,
                tail[..digits].parse().unwrap_or(usize::MAX),
            )
        })
    })
}
