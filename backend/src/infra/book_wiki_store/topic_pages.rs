use std::collections::{BTreeSet, HashMap};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row};
use uuid::Uuid;

use super::{
    knowledge_fts_cjk_terms, knowledge_fts_query, knowledge_fts_strict_query, stable_id,
    BookWikiStore,
};
use crate::error::SkerryError;
use crate::models::wiki_topics::{
    TopicExcerpt, TopicLink, TopicLinkedPage, TopicPage, TopicPageSummary, TopicQuestion,
    TopicRevision, TopicRevisionSummary, TopicSection, TopicSectionMatch, TopicSourceSection,
    TopicWritebackKind,
};

const PAGE_COLUMNS: &str = "p.id, p.title, p.published_id, p.draft_id,
    EXISTS(SELECT 1 FROM wiki_topic_stale_revisions stale WHERE stale.revision_id = p.published_id),
    COALESCE(julianday(p.attempt_deadline) > julianday('now'), 0),
    CASE WHEN p.running_attempt IS NOT NULL AND julianday(p.attempt_deadline) <= julianday('now')
         THEN '主题编译已超时，可以重试' ELSE p.last_error END,
    p.last_request_json";

struct TopicPageRow {
    summary: TopicPageSummary,
    published_id: Option<String>,
    draft_id: Option<String>,
    last_request: Option<String>,
}

impl BookWikiStore {
    pub fn list_topic_pages(&self, base_id: &str) -> Result<Vec<TopicPageSummary>, SkerryError> {
        self.get_base(base_id)?;
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {PAGE_COLUMNS} FROM wiki_topic_pages p WHERE p.knowledge_base_id = ?1
                 ORDER BY p.title COLLATE NOCASE, p.id"
            ))?;
            let rows = stmt.query_map([base_id], |row| Ok(topic_page_row(row)?.summary))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    pub fn topic_page(&self, base_id: &str, page_id: &str) -> Result<TopicPage, SkerryError> {
        self.find_topic_page(base_id, page_id)?
            .ok_or_else(|| SkerryError::KnowledgeNotFound(page_id.into()))
    }

    pub(crate) fn find_topic_page(
        &self,
        base_id: &str,
        page_id: &str,
    ) -> Result<Option<TopicPage>, SkerryError> {
        self.db.with_connection(|conn| {
            let Some(row) = conn.query_row(
                &format!("SELECT {PAGE_COLUMNS} FROM wiki_topic_pages p WHERE p.knowledge_base_id = ?1 AND p.id = ?2"),
                params![base_id, page_id],
                topic_page_row,
            ).optional()? else { return Ok(None); };
            let mut stmt = conn.prepare(
                "SELECT id, created_at, published_at FROM wiki_topic_revisions
                 WHERE page_id = ?1 ORDER BY created_at DESC, id LIMIT 25"
            )?;
            let revisions = stmt.query_map([page_id], |row| Ok(TopicRevisionSummary {
                id: row.get(0)?, created_at: row.get(1)?, published_at: row.get(2)?,
            }))?.collect::<Result<Vec<_>, _>>()?;
            let mut questions = conn.prepare(
                "SELECT id, question, created_at, resolved_at FROM wiki_topic_questions WHERE page_id = ?1
                 ORDER BY resolved_at IS NOT NULL, created_at DESC, id LIMIT 40"
            )?;
            let questions = questions.query_map([page_id], |row| Ok(TopicQuestion {
                id: row.get(0)?, question: row.get(1)?, created_at: row.get(2)?, resolved_at: row.get(3)?,
            }))?.collect::<Result<Vec<_>, _>>()?;
            Ok(Some(TopicPage {
                page: row.summary,
                published: row.published_id.map(|id| read_topic_revision(conn, base_id, page_id, &id)).transpose()?,
                draft: row.draft_id.map(|id| read_topic_revision(conn, base_id, page_id, &id)).transpose()?,
                last_request: row.last_request.map(|raw| serde_json::from_str(&raw)).transpose()
                    .map_err(|error| SkerryError::Internal(format!("主题编译请求读取失败: {error}")))?,
                revisions,
                questions,
                backlinks: read_topic_backlinks(conn, base_id, page_id)?,
            }))
        })
    }

    pub fn topic_revision(
        &self,
        base_id: &str,
        page_id: &str,
        revision_id: &str,
    ) -> Result<TopicRevision, SkerryError> {
        self.db
            .with_connection(|conn| read_topic_revision(conn, base_id, page_id, revision_id))
    }

    pub(crate) fn topic_revision_source_documents(
        &self,
        base_id: &str,
        revision_id: &str,
    ) -> Result<Vec<String>, SkerryError> {
        self.db.with_connection(|conn| {
            let mut query = conn.prepare(
                "SELECT s.source_document_id FROM wiki_topic_revision_sources s
                 JOIN wiki_topic_revisions r ON r.id = s.revision_id
                 JOIN wiki_topic_pages p ON p.id = r.page_id
                 WHERE p.knowledge_base_id = ?1 AND s.revision_id = ?2",
            )?;
            let rows = query.query_map(params![base_id, revision_id], |row| row.get(0))?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    pub fn list_topic_source_sections(
        &self,
        base_id: &str,
        document_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<TopicSourceSection>, SkerryError> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.heading, s.line_start, length(s.content)
                 FROM source_spans s JOIN source_documents d ON d.current_version_id = s.source_version_id
                 WHERE d.knowledge_base_id = ?1 AND d.id = ?2 AND d.sync_status = 'current'
                   AND s.knowledge_base_id = d.knowledge_base_id AND length(trim(s.content)) > 0
                 ORDER BY s.ordinal LIMIT ?3 OFFSET ?4",
            )?;
            let rows = stmt.query_map(params![base_id, document_id, limit.clamp(1, 100), offset], |row| {
                Ok(TopicSourceSection {
                    id: row.get(0)?, heading: row.get(1)?, line_start: row.get(2)?, total_chars: row.get(3)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }

    pub(crate) fn topic_excerpt(
        &self,
        base_id: &str,
        span_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Option<TopicExcerpt>, SkerryError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT d.id, s.source_version_id, d.relative_path, s.heading, substr(s.content, ?3 + 1, ?4)
                 FROM source_spans s JOIN source_documents d ON d.current_version_id = s.source_version_id
                 WHERE s.id = ?2 AND d.knowledge_base_id = ?1 AND s.knowledge_base_id = ?1
                   AND d.sync_status = 'current' AND length(s.content) > ?3",
                params![base_id, span_id, offset, limit],
                |row| Ok(TopicExcerpt {
                    span_id: span_id.into(), document_id: row.get(0)?, version_id: row.get(1)?,
                    source_path: row.get(2)?, heading: row.get(3)?, offset, content: row.get(4)?,
                }),
            ).optional().map_err(Into::into)
        })
    }

    pub(crate) fn topic_span_full(
        &self,
        base_id: &str,
        span_id: &str,
    ) -> Result<Option<TopicExcerpt>, SkerryError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT d.id, s.source_version_id, d.relative_path, s.heading, s.content
                 FROM source_spans s JOIN source_documents d ON d.current_version_id = s.source_version_id
                 WHERE s.id = ?2 AND d.knowledge_base_id = ?1 AND s.knowledge_base_id = ?1
                   AND d.sync_status = 'current'",
                params![base_id, span_id],
                |row| Ok(TopicExcerpt {
                    span_id: span_id.into(),
                    document_id: row.get(0)?,
                    version_id: row.get(1)?,
                    source_path: row.get(2)?,
                    heading: row.get(3)?,
                    offset: 0,
                    content: row.get(4)?,
                }),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub(crate) fn publish_topic_drafts_sections(
        &self,
        base_id: &str,
        pages: &[crate::models::wiki_topics::TopicPublication],
    ) -> Result<usize, SkerryError> {
        self.db.transaction(|conn| {
            let mut published = 0usize;
            for page in pages {
                if publish_topic_revision(
                    conn,
                    base_id,
                    &page.page_id,
                    &page.revision_id,
                    &page.sections,
                )? {
                    published += 1;
                }
            }
            Ok(published)
        })
    }

    pub(crate) fn reader_selection_excerpt(
        &self,
        base_id: &str,
        source_path: &str,
        selection: &str,
    ) -> Result<Option<TopicExcerpt>, SkerryError> {
        fn visible(character: char) -> bool {
            !character.is_whitespace() && !"*_`#[]()>~".contains(character)
        }
        let selected: String = selection.chars().filter(|&c| visible(c)).collect();
        if selected.is_empty() {
            return Ok(None);
        }
        let selected_chars = selected.chars().count();
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT s.id, d.id, d.current_version_id, s.heading, s.content
                 FROM source_documents d JOIN source_spans s ON s.source_version_id = d.current_version_id
                 WHERE d.knowledge_base_id = ?1 AND d.relative_path = ?2 AND d.sync_status = 'current'
                   AND s.knowledge_base_id = d.knowledge_base_id
                 ORDER BY length(s.content), s.ordinal",
            )?;
            let mut rows = stmt.query(params![base_id, source_path])?;
            while let Some(row) = rows.next()? {
                let body: String = row.get(4)?;
                let indexed = body.chars().enumerate().filter(|&(_, c)| visible(c));
                let normalized: String = indexed.clone().map(|(_, c)| c).collect();
                if let Some(start) = normalized.find(&selected) {
                    let skip = normalized[..start].chars().count();
                    let mut positions = indexed.skip(skip);
                    if let (Some((offset, _)), Some((end, _))) =
                        (positions.clone().next(), positions.nth(selected_chars - 1))
                    {
                        return Ok(Some(TopicExcerpt {
                            span_id: row.get(0)?, document_id: row.get(1)?, version_id: row.get(2)?,
                            heading: row.get(3)?, source_path: source_path.to_string(), offset,
                            content: body.chars().skip(offset).take(end - offset + 1).collect(),
                        }));
                    }
                }
            }
            Ok(None)
        })
    }

    pub(crate) fn topic_evidence_is_current(
        &self,
        base_id: &str,
        revisions: &[String],
        excerpts: &[TopicExcerpt],
    ) -> Result<bool, SkerryError> {
        self.db.with_connection(|conn| {
            let mut pages = conn.prepare(
                "SELECT EXISTS(SELECT 1 FROM wiki_topic_pages p
                 WHERE p.knowledge_base_id = ?1 AND p.published_id = ?2
                   AND NOT EXISTS(SELECT 1 FROM wiki_topic_stale_revisions WHERE revision_id = ?2))",
            )?;
            for revision in revisions {
                if !pages.query_row(params![base_id, revision], |row| row.get::<_, bool>(0))? {
                    return Ok(false);
                }
            }
            topic_source_versions_current(conn, base_id, excerpts)
        })
    }

    pub(crate) fn topic_revision_counts(
        &self,
        base_id: &str,
    ) -> Result<(usize, usize), SkerryError> {
        self.db.with_connection(|conn| {
            conn.query_row(
                "SELECT COUNT(*), COUNT(stale.revision_id) FROM wiki_topic_pages p
                 LEFT JOIN (SELECT DISTINCT revision_id FROM wiki_topic_stale_revisions) stale
                   ON stale.revision_id = p.published_id
                 WHERE p.knowledge_base_id = ?1 AND p.published_id IS NOT NULL",
                [base_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(Into::into)
        })
    }

    pub fn save_topic_question(
        &self,
        base_id: &str,
        page_id: &str,
        run_id: &str,
    ) -> Result<TopicPage, SkerryError> {
        self.db.transaction(|conn| {
            ensure_active_base(conn, base_id)?;
            let question: String = conn.query_row(
                "SELECT trim(json_extract(r.input_json, '$.question'))
                 FROM agent_runs r JOIN wiki_topic_pages p ON p.knowledge_base_id = r.knowledge_base_id
                 WHERE r.id = ?1 AND p.id = ?2 AND p.knowledge_base_id = ?3 AND p.published_id IS NOT NULL
                   AND r.task_type = 'knowledge_qa' AND r.status = 'completed'
                   AND length(trim(json_extract(r.input_json, '$.question'))) BETWEEN 1 AND 2000",
                params![run_id, page_id, base_id], |row| row.get(0),
            ).optional()?.ok_or_else(|| SkerryError::KnowledgeValidation("请选择本书已完成的问答和已发布的主题页".into()))?;
            conn.execute(
                "INSERT INTO wiki_topic_questions(id, page_id, run_id, question, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5) ON CONFLICT(page_id, question) DO NOTHING",
                params![Uuid::new_v4().to_string(), page_id, run_id, question, Utc::now().to_rfc3339()],
            )?;
            Ok(())
        })?;
        self.topic_page(base_id, page_id)
    }

    pub(crate) fn topic_writeback_origin(
        &self,
        base_id: &str,
        run_id: &str,
    ) -> Result<(TopicWritebackKind, String), SkerryError> {
        self.db.with_connection(|conn| {
            ensure_active_base(conn, base_id)?;
            read_writeback_origin(conn, base_id, run_id)
        })
    }

    pub fn resolve_topic_question(
        &self,
        base_id: &str,
        page_id: &str,
        question_id: &str,
    ) -> Result<TopicPage, SkerryError> {
        self.db.transaction(|conn| {
            ensure_active_base(conn, base_id)?;
            let updated = conn.execute(
                "UPDATE wiki_topic_questions SET resolved_at=COALESCE(resolved_at, ?4)
                 WHERE id = ?3 AND page_id = ?2 AND page_id IN (
                   SELECT id FROM wiki_topic_pages WHERE knowledge_base_id = ?1
                 )",
                params![base_id, page_id, question_id, Utc::now().to_rfc3339()],
            )?;
            if updated == 0 {
                return Err(SkerryError::KnowledgeNotFound(question_id.into()));
            }
            Ok(())
        })?;
        self.topic_page(base_id, page_id)
    }

    pub(crate) fn edit_topic_markdown(
        &self,
        base_id: &str,
        page_id: &str,
        draft_id: &str,
        markdown: &str,
        citations: &BTreeSet<usize>,
    ) -> Result<TopicPage, SkerryError> {
        let citations = serde_json::to_string(citations)
            .map_err(|error| SkerryError::Internal(format!("主题引用编号保存失败: {error}")))?;
        self.db.transaction(|conn| {
            ensure_active_base(conn, base_id)?;
            let id = Uuid::new_v4().to_string();
            let moved = conn.execute(
                "UPDATE wiki_topic_pages SET draft_id = ?4 WHERE id = ?2 AND knowledge_base_id = ?1
                   AND draft_id = ?3 AND COALESCE(julianday(attempt_deadline) <= julianday('now'), 1)",
                params![base_id, page_id, draft_id, id],
            )?;
            if moved == 0 { return Err(SkerryError::KnowledgeConflict("草稿已变化或正在编译，请刷新后重试".into())); }
            conn.execute(
                "INSERT INTO wiki_topic_revisions(id, page_id, parent_id, run_id, input_hash, markdown, created_at, links_json)
                 SELECT ?2, page_id, id, run_id, input_hash, ?3, ?4, links_json FROM wiki_topic_revisions WHERE id = ?1",
                params![draft_id, id, markdown, Utc::now().to_rfc3339()],
            )?;
            conn.execute(
                "INSERT INTO wiki_topic_revision_sources(revision_id, source_document_id, source_version_id)
                 SELECT DISTINCT r.id, v.source_document_id, v.id FROM wiki_topic_revisions r
                 JOIN agent_run_citations c ON c.run_id = r.run_id AND c.kind = 'source_span'
                 JOIN source_versions v ON v.id = c.version_id
                 WHERE r.id = ?1 AND c.citation_index IN (SELECT value FROM json_each(?2))",
                params![id, citations],
            )?;
            conn.execute("INSERT INTO wiki_topic_revision_citations(revision_id,citation_index,source_document_id,source_span_id,source_version_id,offset_chars,length_chars) SELECT ?1,citation_index,source_document_id,source_span_id,source_version_id,offset_chars,length_chars FROM wiki_topic_revision_citations WHERE revision_id=?2",params![id,draft_id])?;
            conn.execute("INSERT INTO wiki_topic_revision_sources(revision_id,source_document_id,source_version_id) SELECT ?1,source_document_id,source_version_id FROM wiki_topic_revision_citations WHERE revision_id=?2 AND citation_index IN(SELECT value FROM json_each(?3)) ON CONFLICT DO NOTHING",params![id,draft_id,citations])?;
            Ok(())
        })?;
        self.topic_page(base_id, page_id)
    }

    pub(crate) fn publish_topic_sections(
        &self,
        base_id: &str,
        page_id: &str,
        revision_id: &str,
        sections: &[TopicSection],
    ) -> Result<TopicPage, SkerryError> {
        self.db.transaction(|conn| {
            publish_topic_revision(conn, base_id, page_id, revision_id, sections)
        })?;
        self.topic_page(base_id, page_id)
    }

    pub(crate) fn search_topic_sections(
        &self,
        base_id: &str,
        query: &str,
        overview: bool,
    ) -> Result<Vec<TopicSectionMatch>, SkerryError> {
        let strict = if overview {
            None
        } else {
            knowledge_fts_strict_query(Some(query))
        };
        let fts = if overview {
            None
        } else {
            knowledge_fts_query(Some(query))
        };
        if !overview && fts.is_none() {
            return Ok(Vec::new());
        }
        let (constraint, order) = if overview {
            (
                "AND f.ordinal < 2",
                "f.ordinal, p.title COLLATE NOCASE, p.id",
            )
        } else {
            (
                "AND wiki_topic_sections_fts MATCH ?2",
                "bm25(wiki_topic_sections_fts, 0.0, 0.0, 9.0, 4.0, 1.0, 1.0), p.id, f.ordinal",
            )
        };
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT p.id, r.id, COALESCE(r.run_id,''), p.title, f.heading, f.markdown
                 FROM wiki_topic_sections_fts f JOIN wiki_topic_pages p ON p.id = f.page_id
                 JOIN wiki_topic_revisions r ON r.id = p.published_id
                 WHERE p.knowledge_base_id = ?1
                   AND NOT EXISTS(SELECT 1 FROM wiki_topic_stale_revisions stale WHERE stale.revision_id = r.id)
                   {constraint} ORDER BY {order} LIMIT 24"
            ))?;
            if overview {
                let rows = stmt.query_map([base_id], |row| Ok(TopicSectionMatch {
                    page_id: row.get(0)?, revision_id: row.get(1)?, run_id: row.get(2)?, title: row.get(3)?,
                    section: TopicSection { heading: row.get(4)?, markdown: row.get(5)? },
                }))?;
                return rows.collect::<Result<Vec<_>, _>>().map_err(Into::into);
            }
            let mut passes = Vec::new();
            if let Some(strict_q) = strict.as_deref() {
                passes.push(strict_q);
            }
            if let Some(broad_q) = fts.as_deref() {
                if passes.first().copied() != Some(broad_q) {
                    passes.push(broad_q);
                }
            }
            let mut results = Vec::new();
            let mut seen = BTreeSet::new();
            for pass in passes {
                if results.len() >= 24 {
                    break;
                }
                let rows = stmt.query_map(params![base_id, pass], |row| {
                    Ok(TopicSectionMatch {
                        page_id: row.get(0)?,
                        revision_id: row.get(1)?,
                        run_id: row.get(2)?,
                        title: row.get(3)?,
                        section: TopicSection {
                            heading: row.get(4)?,
                            markdown: row.get(5)?,
                        },
                    })
                })?;
                for row in rows {
                    let hit = row?;
                    if seen.insert((hit.page_id.clone(), hit.section.heading.clone())) {
                        results.push(hit);
                        if results.len() >= 24 {
                            break;
                        }
                    }
                }
            }
            Ok(results)
        })
    }
}

fn read_writeback_origin(
    conn: &Connection,
    base_id: &str,
    run_id: &str,
) -> Result<(TopicWritebackKind, String), SkerryError> {
    let question = conn
        .query_row(
            "SELECT trim(json_extract(input_json,'$.question'))
             FROM agent_runs WHERE id=?1 AND knowledge_base_id=?2
               AND task_type='knowledge_qa' AND status='completed'
               AND json_type(output_json,'$.answer')='text'
               AND length(trim(json_extract(input_json,'$.question')))>0",
            params![run_id, base_id],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(question) = question {
        return Ok((TopicWritebackKind::Answer, question));
    }
    let report = conn
        .query_row(
            "SELECT task.title FROM agent_runs r
             JOIN knowledge_research_stages stage
               ON stage.task_id=json_extract(r.input_json,'$.knowledge_task_id')
                AND stage.content_run_id=r.id AND stage.stage_key='report' AND stage.status='completed'
             JOIN knowledge_research_stages validation
               ON validation.task_id=stage.task_id AND validation.stage_key='validation'
                AND validation.status='completed' AND julianday(validation.updated_at)>=julianday(stage.updated_at)
             JOIN knowledge_tasks task ON task.id=stage.task_id AND task.knowledge_base_id=r.knowledge_base_id
             WHERE r.id=?1 AND r.knowledge_base_id=?2 AND r.status='completed'
               AND r.task_type='knowledge_task_report' AND json_extract(r.input_json,'$.research_stage_key')='report'
               AND stage.content_md=json_extract(r.output_json,'$.answer')",
            params![run_id, base_id],
            |row| row.get(0),
        )
        .optional()?;
    report
        .map(|title| (TopicWritebackKind::Report, title))
        .ok_or_else(|| {
            SkerryError::KnowledgeValidation(
                "请选择本书已完成的问答或通过校验的当前研究报告".into(),
            )
        })
}

pub(super) fn publish_topic_revision(
    conn: &Connection,
    base_id: &str,
    page_id: &str,
    revision_id: &str,
    sections: &[TopicSection],
) -> Result<bool, SkerryError> {
    ensure_active_base(conn, base_id)?;
    let (title, published_id, draft_id, compiling) = conn.query_row(
        "SELECT title, published_id, draft_id, COALESCE(julianday(attempt_deadline) > julianday('now'), 0)
         FROM wiki_topic_pages WHERE id = ?1 AND knowledge_base_id = ?2",
        params![page_id, base_id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, bool>(3)?)),
    ).optional()?.ok_or_else(|| SkerryError::KnowledgeNotFound(page_id.into()))?;
    if published_id.as_deref() == Some(revision_id) {
        return Ok(false);
    }
    if compiling || draft_id.as_deref() != Some(revision_id) {
        return Err(SkerryError::KnowledgeConflict(
            "草稿已变化，请刷新主题页后再发布".into(),
        ));
    }
    let stale: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM wiki_topic_stale_revisions WHERE revision_id = ?1)",
        [revision_id],
        |row| row.get(0),
    )?;
    if stale {
        return Err(SkerryError::KnowledgeConflict(
            "草稿引用的原文已更新，请重新编译该主题".into(),
        ));
    }
    conn.execute(
        "UPDATE wiki_topic_revisions SET published_at = ?2 WHERE id = ?1",
        params![revision_id, Utc::now().to_rfc3339()],
    )?;
    conn.execute("UPDATE wiki_topic_pages SET published_id = ?2, draft_id = NULL, last_error = NULL WHERE id = ?1", params![page_id, revision_id])?;
    conn.execute(
        "DELETE FROM wiki_topic_sections_fts WHERE page_id = ?1",
        [page_id],
    )?;
    let mut index = conn.prepare("INSERT INTO wiki_topic_sections_fts(page_id, ordinal, title, heading, markdown, cjk_terms) VALUES(?1, ?2, ?3, ?4, ?5, ?6)")?;
    for (ordinal, section) in sections.iter().enumerate() {
        let terms = knowledge_fts_cjk_terms(&[&title, &section.heading, &section.markdown]);
        index.execute(params![
            page_id,
            ordinal,
            title,
            section.heading,
            section.markdown,
            terms
        ])?;
    }
    Ok(true)
}

fn topic_page_row(row: &Row<'_>) -> rusqlite::Result<TopicPageRow> {
    let published_id: Option<String> = row.get(2)?;
    let draft_id: Option<String> = row.get(3)?;
    Ok(TopicPageRow {
        summary: TopicPageSummary {
            id: row.get(0)?,
            title: row.get(1)?,
            has_publication: published_id.is_some(),
            has_draft: draft_id.is_some(),
            draft_revision_id: draft_id.clone(),
            needs_review: row.get(4)?,
            compiling: row.get(5)?,
            last_error: row.get(6)?,
        },
        published_id,
        draft_id,
        last_request: row.get(7)?,
    })
}

fn read_topic_revision(
    conn: &Connection,
    base_id: &str,
    page_id: &str,
    id: &str,
) -> Result<TopicRevision, SkerryError> {
    let mut revision = conn
        .query_row(
            "SELECT r.id, r.markdown, COALESCE(r.run_id,''), r.created_at,
                (SELECT COUNT(*) FROM agent_run_citations c WHERE c.run_id = r.run_id) + (SELECT COUNT(*) FROM wiki_topic_revision_citations c WHERE c.revision_id=r.id),
                r.parent_id
         FROM wiki_topic_revisions r JOIN wiki_topic_pages p ON p.id = r.page_id
         WHERE p.knowledge_base_id = ?1 AND r.page_id = ?2 AND r.id = ?3",
            params![base_id, page_id, id],
            |row| {
                Ok(TopicRevision {
                    id: row.get(0)?,
                    markdown: row.get(1)?,
                    run_id: row.get(2)?,
                    created_at: row.get(3)?,
                    evidence_count: row.get(4)?,
                    parent_id: row.get(5)?,
                    links: Vec::new(),
                })
            },
        )
        .optional()?
        .ok_or_else(|| SkerryError::KnowledgeNotFound(id.into()))?;
    revision.links = read_topic_links(conn, base_id, id)?;
    Ok(revision)
}

pub(crate) fn read_topic_links(
    conn: &Connection,
    base_id: &str,
    revision_id: &str,
) -> Result<Vec<TopicLinkedPage>, SkerryError> {
    let mut query = conn.prepare(
        "SELECT json_extract(rel.value, '$.page_id'),
                COALESCE(target.title, json_extract(rel.value, '$.title')),
                json_extract(rel.value, '$.reason'), target.published_id IS NOT NULL
         FROM wiki_topic_revisions AS revision
         JOIN wiki_topic_pages AS page ON page.id=revision.page_id AND page.knowledge_base_id=?1
         CROSS JOIN json_each(revision.links_json) AS rel
         LEFT JOIN wiki_topic_pages AS target ON target.id=json_extract(rel.value, '$.page_id')
              AND target.knowledge_base_id=page.knowledge_base_id
         WHERE revision.id=?2 ORDER BY rel.key",
    )?;
    let rows = query.query_map(params![base_id, revision_id], |row| {
        Ok(TopicLinkedPage {
            link: TopicLink {
                page_id: row.get(0)?,
                title: row.get(1)?,
                reason: row.get(2)?,
            },
            published: row.get(3)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn read_topic_backlinks(
    conn: &Connection,
    base_id: &str,
    page_id: &str,
) -> Result<Vec<TopicLink>, SkerryError> {
    let mut query = conn.prepare(
        "SELECT page.id, page.title, json_extract(rel.value, '$.reason')
         FROM wiki_topic_pages AS page
         JOIN wiki_topic_revisions AS revision ON revision.id=page.published_id
         CROSS JOIN json_each(revision.links_json) AS rel
         WHERE page.knowledge_base_id=?1 AND json_extract(rel.value, '$.page_id')=?2
         ORDER BY page.title, page.id",
    )?;
    let rows = query.query_map(params![base_id, page_id], |row| {
        Ok(TopicLink {
            page_id: row.get(0)?,
            title: row.get(1)?,
            reason: row.get(2)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub(super) fn ensure_active_base(conn: &Connection, base_id: &str) -> Result<(), SkerryError> {
    let active: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM knowledge_bases WHERE id = ?1 AND lifecycle = 'active')",
        [base_id],
        |row| row.get(0),
    )?;
    if !active {
        return Err(SkerryError::KnowledgeConflict(
            "知识库已暂停、归档或删除".into(),
        ));
    }
    Ok(())
}

pub(super) fn topic_source_versions_current(
    conn: &Connection,
    base_id: &str,
    excerpts: &[TopicExcerpt],
) -> Result<bool, SkerryError> {
    let mut checked = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT EXISTS(SELECT 1 FROM source_documents WHERE id = ?1 AND knowledge_base_id = ?2
           AND current_version_id = ?3 AND sync_status = 'current')",
    )?;
    for excerpt in excerpts {
        if let Some(previous) = checked.insert(&excerpt.document_id, &excerpt.version_id) {
            if previous != &excerpt.version_id {
                return Ok(false);
            }
        } else if !stmt.query_row(
            params![excerpt.document_id, base_id, excerpt.version_id],
            |row| row.get::<_, bool>(0),
        )? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn topic_id(base_id: &str, title: &str) -> String {
    stable_id("topic", &format!("{base_id}:{}", topic_key(title)))
}

pub(super) fn topic_key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
