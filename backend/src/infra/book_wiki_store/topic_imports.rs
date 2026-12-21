//! Deterministic import and citation access, independent from Agent Runs.
use super::topic_pages::{ensure_active_base, topic_id, topic_key, topic_source_versions_current};
use super::BookWikiStore;
use crate::error::SkerryError;
use crate::models::wiki_topics::{
    TopicDraftImportRequest, TopicExcerpt, TopicLink, TopicPage, TopicRevisionCitation,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

pub(crate) struct PreparedTopicImport {
    pub request: TopicDraftImportRequest,
    pub excerpts: Vec<TopicExcerpt>,
    pub links: Option<Vec<TopicLink>>,
    pub input_hash: String,
}

fn upsert_overview_doc(
    conn: &Connection,
    base_id: &str,
    overview: &str,
) -> Result<(), SkerryError> {
    let now = Utc::now().to_rfc3339();
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM knowledge_config_documents
             WHERE knowledge_base_id = ?1 AND scope = 'book' AND name = 'overview.md'
             LIMIT 1",
            [base_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        conn.execute(
            "UPDATE knowledge_config_documents
             SET content_md = ?2, revision = revision + 1, updated_at = ?3
             WHERE id = ?1",
            params![id, overview, now],
        )?;
    } else {
        conn.execute(
            "INSERT INTO knowledge_config_documents
             (id, knowledge_base_id, scope, name, content_md, created_at, updated_at)
             VALUES (?1, ?2, 'book', 'overview.md', ?3, ?4, ?4)",
            params![Uuid::new_v4().to_string(), base_id, overview, now],
        )?;
    }
    Ok(())
}

fn import_topic_in_tx(
    conn: &Connection,
    base_id: &str,
    prepared: &PreparedTopicImport,
) -> Result<String, SkerryError> {
    let request = &prepared.request;
    let excerpts = &prepared.excerpts;
    let input_hash = &prepared.input_hash;
    let page_id = request
        .page_id
        .clone()
        .unwrap_or_else(|| topic_id(base_id, &request.title));
    ensure_active_base(conn, base_id)?;
    if !topic_source_versions_current(conn, base_id, excerpts)? {
        return Err(SkerryError::KnowledgeConflict(
            "导入的来源版本已变化，请重新读取原文".into(),
        ));
    }
    let current = conn
        .query_row(
            "SELECT title,draft_id,published_id FROM wiki_topic_pages
             WHERE id=?1 AND knowledge_base_id=?2",
            params![page_id, base_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    if request.page_id.is_some() && current.is_none() {
        return Err(SkerryError::KnowledgeNotFound(page_id.clone()));
    }
    let parent = if let Some((title, draft, published)) = current {
        if title != request.title {
            return Err(SkerryError::KnowledgeConflict("已有主题标题不匹配".into()));
        }
        let active = draft.or(published.clone());
        if let Some(id) = &active {
            let same: bool = conn.query_row(
                "SELECT input_hash=?2 AND NOT EXISTS(
                    SELECT 1 FROM wiki_topic_stale_revisions WHERE revision_id=?1)
                 FROM wiki_topic_revisions WHERE id=?1",
                params![id, input_hash],
                |row| row.get(0),
            )?;
            if same {
                return Ok(page_id);
            }
        }
        if request.expected_revision_id != active {
            return Err(SkerryError::KnowledgeConflict(
                "主题版本已变化，请先读取并审核当前草稿".into(),
            ));
        }
        published
    } else {
        if request.expected_revision_id.is_some() {
            return Err(SkerryError::KnowledgeConflict(
                "新主题不能指定已有版本".into(),
            ));
        }
        conn.execute(
            "INSERT INTO wiki_topic_pages(id,knowledge_base_id,topic_key,title,created_at)
             VALUES(?1,?2,?3,?4,?5)",
            params![
                page_id,
                base_id,
                topic_key(&request.title),
                request.title,
                Utc::now().to_rfc3339()
            ],
        )?;
        None
    };
    let explicit_links_json = prepared
        .links
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| SkerryError::Internal(format!("主题链接序列化失败: {e}")))?;
    let id = Uuid::new_v4().to_string();
    if let Some(links_json) = explicit_links_json {
        conn.execute(
            "INSERT INTO wiki_topic_revisions(id,page_id,parent_id,run_id,input_hash,markdown,created_at,links_json)
             VALUES(?1,?2,?3,NULL,?4,?5,?6,?7)",
            params![
                id,
                page_id,
                parent,
                input_hash,
                request.markdown,
                Utc::now().to_rfc3339(),
                links_json
            ],
        )?;
    } else {
        conn.execute(
            "INSERT INTO wiki_topic_revisions(id,page_id,parent_id,run_id,input_hash,markdown,created_at,links_json)
             VALUES(?1,?2,?3,NULL,?4,?5,?6,COALESCE((
                SELECT r.links_json FROM wiki_topic_pages p
                JOIN wiki_topic_revisions r ON r.id=COALESCE(p.draft_id,p.published_id)
                WHERE p.id=?2),'[]'))",
            params![
                id,
                page_id,
                parent,
                input_hash,
                request.markdown,
                Utc::now().to_rfc3339()
            ],
        )?;
    }
    for (index, excerpt) in excerpts.iter().enumerate() {
        conn.execute(
            "INSERT INTO wiki_topic_revision_sources(revision_id,source_document_id,source_version_id)
             VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            params![id, excerpt.document_id, excerpt.version_id],
        )?;
        conn.execute(
            "INSERT INTO wiki_topic_revision_citations(revision_id,citation_index,source_document_id,
                source_span_id,source_version_id,offset_chars,length_chars)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                id,
                index + 1,
                excerpt.document_id,
                excerpt.span_id,
                excerpt.version_id,
                excerpt.offset,
                excerpt.content.chars().count()
            ],
        )?;
    }
    conn.execute(
        "UPDATE wiki_topic_pages SET draft_id=?2,running_attempt=NULL,
            attempt_deadline=NULL,last_error=NULL WHERE id=?1",
        params![page_id, id],
    )?;
    Ok(page_id)
}

impl BookWikiStore {
    pub(crate) fn import_topic_draft(
        &self,
        base_id: &str,
        prepared: &PreparedTopicImport,
    ) -> Result<TopicPage, SkerryError> {
        let page_id = self
            .db
            .transaction(|conn| import_topic_in_tx(conn, base_id, prepared))?;
        self.topic_page(base_id, &page_id)
    }

    pub(crate) fn import_topic_draft_batch(
        &self,
        base_id: &str,
        overview: Option<&str>,
        items: &[PreparedTopicImport],
    ) -> Result<Vec<TopicPage>, SkerryError> {
        let page_ids = self.db.transaction(|conn| {
            ensure_active_base(conn, base_id)?;
            let mut ids = Vec::with_capacity(items.len());
            for item in items {
                ids.push(import_topic_in_tx(conn, base_id, item)?);
            }
            if let Some(text) = overview.map(str::trim).filter(|s| !s.is_empty()) {
                upsert_overview_doc(conn, base_id, text)?;
            }
            Ok(ids)
        })?;
        page_ids
            .into_iter()
            .map(|id| self.topic_page(base_id, &id))
            .collect()
    }

    /// Historical Run citations remain readable via list_agent_run_citations.
    /// Native revisions carry their own immutable, versioned source ranges.
    pub fn list_topic_revision_citations(
        &self,
        base_id: &str,
        revision_id: &str,
    ) -> Result<Vec<TopicRevisionCitation>, SkerryError> {
        self.db.with_connection(|conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM wiki_topic_revisions r
                 JOIN wiki_topic_pages p ON p.id=r.page_id
                 WHERE r.id=?1 AND p.knowledge_base_id=?2)",
                params![revision_id, base_id],
                |row| row.get(0),
            )?;
            if !exists { return Err(SkerryError::KnowledgeNotFound(revision_id.into())); }
            let mut query = conn.prepare(
                "SELECT c.citation_index,c.source_document_id,c.source_span_id,c.source_version_id,
                    d.relative_path,COALESCE(s.heading,''),c.offset_chars,c.length_chars,
                    substr(s.content,c.offset_chars+1,c.length_chars),s.line_start,s.line_end
                 FROM wiki_topic_revision_citations c
                 JOIN wiki_topic_revisions r ON r.id=c.revision_id
                 JOIN wiki_topic_pages p ON p.id=r.page_id
                 JOIN source_spans s ON s.id=c.source_span_id AND s.source_version_id=c.source_version_id
                 JOIN source_documents d ON d.id=c.source_document_id
                 WHERE c.revision_id=?1 AND p.knowledge_base_id=?2 ORDER BY c.citation_index",
            )?;
            let rows = query.query_map(params![revision_id, base_id], |row| {
                Ok(TopicRevisionCitation {
                    citation_index: row.get(0)?, document_id: row.get(1)?, span_id: row.get(2)?,
                    version_id: row.get(3)?, relative_path: row.get(4)?, heading: row.get(5)?,
                    offset: row.get(6)?, length: row.get(7)?, content_md: row.get(8)?,
                    line_start: row.get(9)?, line_end: row.get(10)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }
}

impl BookWikiStore {
    /// Resolve stored legacy citations against their exact source versions,
    /// including versions superseded by a later source synchronization.
    pub fn entry_source_citations(
        &self,
        base_id: &str,
        entry_id: &str,
    ) -> Result<Vec<serde_json::Value>, SkerryError> {
        self.db.with_connection(|conn| {
            let scoped: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM knowledge_entries
                 WHERE id=?1 AND knowledge_base_id=?2)",
                params![entry_id, base_id],
                |row| row.get(0),
            )?;
            if !scoped {
                return Err(SkerryError::KnowledgeNotFound(entry_id.into()));
            }
            let mut query = conn.prepare(
                "SELECT kc.id,sd.id,ss.id,sv.id,sd.relative_path,ss.heading,
                    ss.line_start,ss.line_end,substr(kc.quote_text,1,300)
                 FROM knowledge_citations kc
                 JOIN knowledge_entries ke ON ke.id=kc.entry_id
                 JOIN source_spans ss ON ss.id=kc.source_span_id
                 JOIN source_versions sv ON sv.id=ss.source_version_id
                 JOIN source_documents sd ON sd.id=sv.source_document_id
                 WHERE kc.entry_id=?1 AND kc.knowledge_base_id=?2
                    AND ke.knowledge_base_id=?2 AND ss.knowledge_base_id=?2
                    AND sd.knowledge_base_id=?2
                 ORDER BY kc.id",
            )?;
            let rows = query.query_map(params![entry_id, base_id], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "document_id": row.get::<_, String>(1)?,
                    "span_id": row.get::<_, String>(2)?,
                    "version_id": row.get::<_, String>(3)?,
                    "source_path": row.get::<_, String>(4)?,
                    "heading": row.get::<_, Option<String>>(5)?,
                    "line_start": row.get::<_, Option<i64>>(6)?,
                    "line_end": row.get::<_, Option<i64>>(7)?,
                    "quote": row.get::<_, Option<String>>(8)?,
                }))
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }
}
