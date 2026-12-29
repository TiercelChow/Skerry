use super::*;
use crate::infra::sqlite_store::SqliteStore;
use crate::models::book_wiki::{BookKind, ReaderBook};
use crate::models::wiki_topics::{TopicDraftImportRequest, TopicImportSource};
use std::sync::Arc;
struct Fixture {
    _dir: tempfile::TempDir,
    db: Arc<SqliteStore>,
    service: BookWikiService,
    base: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        std::fs::create_dir(&book).unwrap();
        std::fs::write(
            book.join("source.md"),
            "# 原理\n\n读入 1200 个请求，耗时 20ms。\n",
        )
        .unwrap();
        let db = Arc::new(SqliteStore::new(&dir.path().join("skerry.db")).unwrap());
        let store = BookWikiStore::new(db.clone());
        store
            .save_reader_books(&[ReaderBook {
                id: "book".into(),
                path: book.display().to_string(),
                kind: BookKind::Folder,
                name: "书籍".into(),
                description: String::new(),
                category: String::new(),
                added_at: 1,
                progress: None,
            }])
            .unwrap();
        let service = BookWikiService::new(store);
        let base = service
            .initialize_and_sync("book")
            .unwrap()
            .knowledge_base
            .id;
        Self {
            _dir: dir,
            db,
            service,
            base,
        }
    }
    fn request(&self) -> TopicDraftImportRequest {
        let docs = self
            .service
            .store()
            .list_current_source_documents(&self.base)
            .unwrap();
        let span = self
            .service
            .store()
            .list_topic_source_sections(&self.base, &docs[0].id, 0, 1)
            .unwrap()
            .remove(0);
        let excerpt = self
            .service
            .store()
            .topic_excerpt(&self.base, &span.id, 0, 12_000)
            .unwrap()
            .unwrap();
        TopicDraftImportRequest {
            page_id: None,
            expected_revision_id: None,
            title: "请求原理".into(),
            markdown: "## 原理\n\n1200 个请求耗时 20ms。[S1]".into(),
            sources: vec![TopicImportSource {
                document_id: excerpt.document_id,
                span_id: excerpt.span_id,
                version_id: excerpt.version_id,
                offset: 0,
                length: excerpt.content.chars().count(),
                quote: None,
                quote_start: None,
                quote_end: None,
            }],
            links: None,
        }
    }
    fn runs(&self) -> i64 {
        self.db
            .with_connection(|conn| {
                conn.query_row("SELECT COUNT(*) FROM agent_runs", [], |row| row.get(0))
                    .map_err(Into::into)
            })
            .unwrap()
    }
}
#[test]
fn test_import_idempotent_edit_publish_and_citations_without_agent_runs() {
    let f = Fixture::new();
    let request = f.request();
    let page = f
        .service
        .import_topic_draft(&f.base, request.clone())
        .unwrap();
    let id = page.draft.as_ref().unwrap().id.clone();
    assert_eq!(page.draft.as_ref().unwrap().run_id, "");
    assert_eq!(page.draft.as_ref().unwrap().evidence_count, 1);
    let repeated = f.service.import_topic_draft(&f.base, request).unwrap();
    assert_eq!(repeated.draft.unwrap().id, id);
    let citations = f
        .service
        .store()
        .list_topic_revision_citations(&f.base, &id)
        .unwrap();
    assert!(citations[0].content_md.contains("1200"));
    let edited = f
        .service
        .edit_topic_draft(
            &f.base,
            &page.page.id,
            &id,
            "## 请求\n\n原文为 1200 个请求。[S1]",
        )
        .unwrap();
    let edited_id = edited.draft.unwrap().id;
    assert_eq!(
        f.service
            .store()
            .list_topic_revision_citations(&f.base, &edited_id)
            .unwrap()
            .len(),
        1
    );
    let published = f
        .service
        .publish_topic(&f.base, &page.page.id, &edited_id)
        .unwrap();
    assert!(published.published.is_some());
    assert_eq!(f.runs(), 0);
    assert!(f
        .service
        .topic_review_status(&f.base)
        .unwrap()
        .suspected
        .is_empty());
}
#[test]
fn test_import_rejects_stale_versions_unknown_citations_and_optimistic_conflicts() {
    let f = Fixture::new();
    let mut stale = f.request();
    stale.sources[0].version_id = "old".into();
    assert!(f.service.import_topic_draft(&f.base, stale).is_err());
    let mut invalid = f.request();
    invalid.markdown = "未知引用[S2]".into();
    assert!(f.service.import_topic_draft(&f.base, invalid).is_err());
    assert!(f
        .service
        .store()
        .list_topic_pages(&f.base)
        .unwrap()
        .is_empty());
    let mut request = f.request();
    let page = f
        .service
        .import_topic_draft(&f.base, request.clone())
        .unwrap();
    request.markdown = "新的正文[S1]".into();
    assert!(f
        .service
        .import_topic_draft(&f.base, request.clone())
        .is_err());
    request.page_id = Some(page.page.id);
    request.expected_revision_id = Some(page.draft.unwrap().id);
    assert!(f.service.import_topic_draft(&f.base, request).is_ok());
    assert_eq!(f.runs(), 0);
}
#[test]
fn test_reader_selection_draft_uses_no_agent_run() {
    let f = Fixture::new();
    let page = f
        .service
        .draft_reader_selection(&f.base, "source.md", "读入 1200 个请求，耗时 20ms。", None)
        .unwrap();
    assert!(page.draft.is_some());
    assert_eq!(f.runs(), 0);
}
#[test]
fn test_native_import_becomes_stale_after_source_sync() {
    let f = Fixture::new();
    let page = f.service.import_topic_draft(&f.base, f.request()).unwrap();
    let id = page.draft.unwrap().id;
    std::fs::write(f._dir.path().join("book/source.md"), "# 更新\n\n新的来源").unwrap();
    f.service.sync(&f.base).unwrap();
    assert!(f
        .service
        .publish_topic(&f.base, &page.page.id, &id)
        .is_err());
    assert_eq!(f.runs(), 0);
}
#[test]
fn test_split_markdown_sections_ignores_headings_inside_fences() {
    let content = "# 第一章\n正文\n```md\n# 不是标题\n```\n# 第二章\n内容";
    let sections = split_markdown_sections(content, "demo.md", "source-1", "version-1");

    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0].title, "第一章");
    assert_eq!(sections[1].title, "第二章");
    assert!(sections[0].content_md.contains("# 不是标题"));
}
#[test]
fn test_split_markdown_sections_only_splits_at_top_level_headings() {
    let content = "引言\n\n## 甲章\n甲正文\n### 甲.1\n细节\n#### 甲.1.a\n更深\n\n## 乙章\n乙正文";
    let sections = split_markdown_sections(content, "demo.md", "source-1", "version-1");

    // 顶层是 ##：只按 ## 切，### / #### 保留在父段正文里
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].title, "demo");
    assert_eq!(sections[0].content_md.trim(), "引言");
    assert_eq!(sections[1].title, "甲章");
    assert!(sections[1].content_md.contains("### 甲.1"));
    assert!(sections[1].content_md.contains("#### 甲.1.a"));
    assert_eq!(sections[2].title, "乙章");
    assert_eq!(sections[1].line_start, 3);
    assert_eq!(sections[1].line_end, 9);
    assert_eq!(sections[2].line_start, 10);
}
#[test]
fn test_split_markdown_sections_descends_only_when_section_exceeds_span_cap() {
    let big = "词 ".repeat(20_000); // 40,000 字符 > 32,000 上限
    let content = format!("## 大章\n{big}\n### 子一\n{big}\n### 子二\n小内容\n## 小章\n微小");
    let sections = split_markdown_sections(&content, "demo.md", "source-1", "version-1");

    // 大章超限 → 下沉到 ### ；子段仍超限但无更深层标题 → 保持整段
    assert_eq!(sections.len(), 4);
    assert_eq!(sections[0].title, "大章");
    assert_eq!(sections[1].title, "子一");
    assert_eq!(sections[2].title, "子二");
    assert_eq!(sections[3].title, "小章");
    assert!(sections[0].content_md.chars().count() > MARKDOWN_SPAN_MAX_CHARACTERS);
    assert!(sections[3].content_md.chars().count() < 100);
}
#[test]
fn test_split_markdown_sections_keeps_oversize_section_without_deeper_headings() {
    let content = format!("## 巨章\n{}\n## 尾章\nx", "词 ".repeat(20_000));
    let sections = split_markdown_sections(&content, "demo.md", "source-1", "version-1");

    assert_eq!(sections.len(), 2);
    assert!(sections[0].content_md.chars().count() > MARKDOWN_SPAN_MAX_CHARACTERS);
}
#[test]
fn test_split_markdown_sections_keeps_entry_identity_but_versions_source_spans() {
    let content = "# 第一章\n相同内容";
    let first = split_markdown_sections(content, "demo.md", "source-1", "version-1");
    let second = split_markdown_sections(content, "demo.md", "source-1", "version-2");

    assert_eq!(first[0].entry_id, second[0].entry_id);
    assert_eq!(first[0].slug, second[0].slug);
    assert_ne!(first[0].id, second[0].id);
}

#[test]
fn test_native_migration_preserves_legacy_and_imported_revisions_and_source_links() {
    let f = Fixture::new();
    let request = f.request();
    let imported = f
        .service
        .import_topic_draft(&f.base, request.clone())
        .unwrap();
    let native_id = imported.draft.unwrap().id;
    let old = f
        .service
        .store()
        .start_agent_run(
            &f.base,
            "historical",
            "wiki_topic_compile",
            &serde_json::json!({}),
        )
        .unwrap();
    f.db.with_connection(|conn|{
  conn.execute("INSERT INTO wiki_topic_pages(id,knowledge_base_id,topic_key,title,created_at) VALUES('historical-page',?1,'historical','历史主题','2026-01-01')",[&f.base])?;
  conn.execute("INSERT INTO wiki_topic_revisions(id,page_id,run_id,input_hash,markdown,created_at) VALUES('historical-revision','historical-page',?1,'legacy','历史正文','2026-01-01')",[&old.id])?;
  conn.execute("INSERT INTO wiki_topic_revision_sources(revision_id,source_document_id,source_version_id) VALUES('historical-revision',?1,?2)",rusqlite::params![request.sources[0].document_id,request.sources[0].version_id])?;
  conn.execute("DELETE FROM _migrations WHERE version=71",[])?;Ok(())
 }).unwrap();
    let reopened = SqliteStore::new(f.db.database_path()).unwrap();
    reopened.with_connection(|conn|{
  let historical:(String,String)=conn.query_row("SELECT run_id,markdown FROM wiki_topic_revisions WHERE id='historical-revision'",[],|row|Ok((row.get(0)?,row.get(1)?)))?;assert_eq!(historical,(old.id,"历史正文".into()));
  let refs:i64=conn.query_row("SELECT COUNT(*) FROM wiki_topic_revision_sources WHERE revision_id='historical-revision'",[],|row|row.get(0))?;assert_eq!(refs,1);
  let citations:i64=conn.query_row("SELECT COUNT(*) FROM wiki_topic_revision_citations WHERE revision_id=?1",[native_id],|row|row.get(0))?;assert_eq!(citations,1);
  let foreign_keys:i64=conn.query_row("PRAGMA foreign_keys",[],|row|row.get(0))?;assert_eq!(foreign_keys,1);
  let violations:i64=conn.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check",[],|row|row.get(0))?;assert_eq!(violations,0);Ok(())
 }).unwrap();
}

#[test]
fn test_imported_publication_exports_source_citations_in_json_and_markdown() {
    use crate::core::book_wiki_export::{export_book_wiki, BookWikiExportFormat};
    use std::io::Read;
    let fixture = Fixture::new();
    let page = fixture
        .service
        .import_topic_draft(&fixture.base, fixture.request())
        .unwrap();
    fixture
        .service
        .publish_topic(&fixture.base, &page.page.id, &page.draft.unwrap().id)
        .unwrap();
    for format in [BookWikiExportFormat::Json, BookWikiExportFormat::Markdown] {
        let exported = export_book_wiki(&fixture.db, &fixture.base, format).unwrap();
        let mut archive =
            zip::ZipArchive::new(std::fs::File::open(exported.path).unwrap()).unwrap();
        let mut text = String::new();
        match format {
            BookWikiExportFormat::Json => {
                archive
                    .by_name("topic-citations.jsonl")
                    .unwrap()
                    .read_to_string(&mut text)
                    .unwrap();
                let citation: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
                assert_eq!(citation["source_path"], "source.md");
                assert_eq!(citation["citation_index"], 1);
            }
            BookWikiExportFormat::Markdown => {
                archive
                    .by_name(&format!("topics/{}.md", page.page.id))
                    .unwrap()
                    .read_to_string(&mut text)
                    .unwrap();
                assert!(text.contains("[S1] source.md"));
                assert!(text.contains("1200"));
            }
        }
    }
    assert_eq!(fixture.runs(), 0);
}

#[test]
fn test_saved_historical_answer_writeback_creates_a_native_draft_without_another_run() {
    use crate::models::wiki_topics::TopicWritebackRequest;
    let fixture = Fixture::new();
    let request = fixture.request();
    let source = request.sources[0].clone();
    let page = fixture
        .service
        .import_topic_draft(&fixture.base, request)
        .unwrap();
    let published_id = page.draft.unwrap().id;
    fixture
        .service
        .publish_topic(&fixture.base, &page.page.id, &published_id)
        .unwrap();
    let excerpt = fixture
        .service
        .store()
        .topic_excerpt(&fixture.base, &source.span_id, 0, source.length)
        .unwrap()
        .unwrap();
    let historical_run = fixture
        .service
        .store()
        .start_agent_run(
            &fixture.base,
            "historical",
            "knowledge_qa",
            &serde_json::json!({"question":"历史提问"}),
        )
        .unwrap();
    fixture
        .service
        .store()
        .record_visible_agent_evidence(
            &historical_run.id,
            "source_span",
            &source.span_id,
            &source.version_id,
            &serde_json::json!({"content_md":excerpt.content, "offset_chars":0}),
        )
        .unwrap();
    fixture
        .service
        .store()
        .complete_agent_run(
            &historical_run.id,
            &serde_json::json!({"answer":"## 补充\n\n已保存的历史答复引用了 1200 个请求。[S1]"}),
        )
        .unwrap();
    let before = fixture.runs();
    let draft = fixture
        .service
        .draft_topic_from_material(
            &fixture.base,
            &page.page.id,
            TopicWritebackRequest {
                run_id: historical_run.id,
                expected_revision_id: published_id,
                passages: vec![0],
            },
        )
        .unwrap()
        .draft
        .unwrap();
    assert!(draft.run_id.is_empty());
    assert!(draft.markdown.contains("历史答复"));
    assert_eq!(fixture.runs(), before);
}

#[test]
fn test_legacy_entry_citations_preserve_exact_old_versions_and_reject_other_bases() {
    let fixture = Fixture::new();
    let original = fixture.request().sources.remove(0);
    fixture.db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO knowledge_entries(id,knowledge_base_id,entry_type,slug,title,created_at,updated_at)
             VALUES('legacy-entry',?1,'concept','legacy','已编译知识','2026-01-01','2026-01-01')",
            [&fixture.base],
        )?;
        conn.execute(
            "INSERT INTO knowledge_citations(id,knowledge_base_id,entry_id,source_span_id,quote_text,created_at)
             VALUES('exact-citation',?1,'legacy-entry',?2,?3,'2026-01-01')",
            rusqlite::params![fixture.base, original.span_id, "原".repeat(400)],
        )?;
        Ok(())
    }).unwrap();
    std::fs::write(
        fixture._dir.path().join("book/source.md"),
        "# 更新\n\n新的原文版本。",
    )
    .unwrap();
    fixture.service.sync(&fixture.base).unwrap();
    let mut books = fixture.service.store().list_reader_books().unwrap();
    let mut other = books[0].clone();
    other.id = "other-book".into();
    let other_path = fixture._dir.path().join("other-book");
    std::fs::create_dir(&other_path).unwrap();
    std::fs::write(other_path.join("source.md"), "# 另一本书\n\n其他范围原文。").unwrap();
    other.path = other_path.display().to_string();
    books.push(other);
    fixture.service.store().save_reader_books(&books).unwrap();
    let other_base = fixture
        .service
        .initialize_and_sync("other-book")
        .unwrap()
        .knowledge_base
        .id;
    assert_ne!(other_base, fixture.base);
    let other_doc = fixture
        .service
        .store()
        .list_current_source_documents(&other_base)
        .unwrap()
        .remove(0);
    let other_span = fixture
        .service
        .store()
        .list_topic_source_sections(&other_base, &other_doc.id, 0, 1)
        .unwrap()
        .remove(0);
    fixture.db.with_connection(|conn| {
        // A malformed legacy row must never cross the request's authorized scope.
        conn.execute(
            "INSERT INTO knowledge_citations(id,knowledge_base_id,entry_id,source_span_id,quote_text,created_at)
             VALUES('cross-base-citation',?1,'legacy-entry',?2,'隐藏的其他书来源','2026-01-01')",
            rusqlite::params![fixture.base, other_span.id],
        )?;
        Ok(())
    }).unwrap();
    let citations = fixture
        .service
        .store()
        .entry_source_citations(&fixture.base, "legacy-entry")
        .unwrap();
    assert_eq!(citations.len(), 1);
    assert_eq!(citations[0]["id"], "exact-citation");
    assert_eq!(citations[0]["span_id"], original.span_id);
    assert_eq!(citations[0]["version_id"], original.version_id);
    assert_eq!(citations[0]["document_id"], original.document_id);
    assert_eq!(citations[0]["quote"].as_str().unwrap().chars().count(), 300);
    assert!(fixture
        .service
        .store()
        .entry_source_citations(&other_base, "legacy-entry")
        .is_err());
    assert_eq!(fixture.runs(), 0);
}

#[test]
fn test_cutover_retires_schema70_leases_without_changing_saved_history() {
    fn snapshot(db: &SqliteStore, table: &str, filter: &str) -> Vec<Vec<String>> {
        db.with_connection(|conn| {
            let mut query =
                conn.prepare(&format!("SELECT * FROM {table} {filter} ORDER BY rowid"))?;
            let columns = query.column_count();
            let rows = query.query_map([], |row| {
                (0..columns)
                    .map(|index| row.get_ref(index).map(|value| format!("{value:?}")))
                    .collect()
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
        .unwrap()
    }
    let fixture = Fixture::new();
    let source = fixture.request().sources.remove(0);
    // Recreate the real v70 revision schema, including its NOT NULL Run FK.
    // All remaining source/domain tables already have exactly their v70 shape.
    fixture.db.with_connection(|conn| {
        conn.execute_batch(
            "PRAGMA foreign_keys=OFF;
             DROP TABLE wiki_topic_revision_citations;
             DROP TABLE legacy_execution_retirements;
             DROP VIEW wiki_topic_stale_revisions;
             DROP TABLE wiki_topic_revisions;"
        )?;
        conn.execute_batch(include_str!("../../../migrations/062_wiki_topic_pages.sql"))?;
        conn.execute_batch(
            "ALTER TABLE wiki_topic_revisions ADD COLUMN links_json TEXT NOT NULL DEFAULT '[]';
             DELETE FROM _migrations WHERE version>=71;
             PRAGMA foreign_keys=ON;"
        )?;
        let required: bool = conn.query_row(
            "SELECT \"notnull\" FROM pragma_table_info('wiki_topic_revisions') WHERE name='run_id'",
            [], |row| row.get(0)
        )?;
        assert!(required);
        for (id,status,summary) in [
            ("retired-running-task","running","已保存的部分研究结果"),
            ("retired-queued-task","queued","重试前已保存的报告"),
            ("completed-task","completed","已完成的报告正文"),
        ] {
            conn.execute(
                "INSERT INTO knowledge_tasks(id,knowledge_base_id,title,description,task_type,status,
                    result_summary,created_at,updated_at,next_attempt_at,lease_expires_at,last_heartbeat_at)
                 VALUES(?1,?2,?1,'原始用户请求','research',?3,?4,'2026-01-01','2026-01-02',
                    CASE WHEN ?3 IN ('queued','running') THEN '2099-01-01' END,
                    CASE WHEN ?3='running' THEN '2099-01-01' END,
                    CASE WHEN ?3='running' THEN '2026-01-02' END)",
                rusqlite::params![id,fixture.base,status,summary]
            )?;
        }
        for (id,status) in [("running-run","running"),("queued-run","queued"),("completed-run","completed")] {
            conn.execute(
                "INSERT INTO agent_runs(id,knowledge_base_id,runtime,task_type,status,input_json,
                    output_json,started_at,finished_at,created_at)
                 VALUES(?1,?2,'deepseek_harness','knowledge_task_research',?3,
                    '{\"question\":\"原始提问\"}','{\"answer\":\"已保存的原始输出[S1]\"}',
                    '2026-01-01',CASE WHEN ?3='completed' THEN '2026-01-02' END,'2026-01-01')",
                rusqlite::params![id,fixture.base,status]
            )?;
        }
        conn.execute(
            "INSERT INTO agent_run_capabilities(id,run_id,token_hash,allowed_tools_json,expires_at,created_at)
             VALUES('old-capability','running-run','fixture-only-hash','[]','2099-01-01','2026-01-01')",[]
        )?;
        for task in ["retired-running-task","completed-task"] {
            conn.execute(
                "INSERT INTO knowledge_research_workspaces(task_id,knowledge_base_id,
                    original_request_json,original_request_hash,created_at,updated_at)
                 VALUES(?1,?2,'{\"title\":\"原始研究请求\"}','request-hash','2026-01-01','2026-01-01')",
                rusqlite::params![task,fixture.base]
            )?;
        }
        conn.execute_batch(
            "INSERT INTO knowledge_research_stages(task_id,stage_key,title,kind,ordinal,status,
                claim_id,claimed_attempt,run_id,content_run_id,content_md,findings_json,evidence_json,updated_at)
             VALUES('retired-running-task','section:one','研究章节','section',1,'running',
                'old-claim',2,'running-run','completed-run','已保存章节正文','[{\"finding\":\"保留论断\"}]','[1]','2026-01-01');
             INSERT INTO knowledge_research_stages(task_id,stage_key,title,kind,ordinal,status,content_md,updated_at)
             VALUES('completed-task','report','完成报告','report',1,'completed','已完成的报告正文','2026-01-01');
             INSERT INTO knowledge_research_stage_versions(task_id,stage_key,revision,snapshot_json,created_at)
             VALUES('retired-running-task','section:one',1,'{\"content_md\":\"旧版章节快照\"}','2026-01-01');"
        )?;
        let build = serde_json::json!({"id":"running-build","status":"running","phase":"writing",
            "stop_requested":false,"outdated":false,"reviewed_groups":1,"total_groups":2,
            "sources":[{"path":"source.md","page_ids":["saved-topic"],"total_sections":1,
                "linked_sections":1,"status":"linked","error":null}],
            "pages":[{"page_id":"saved-topic","title":"保存主题","revision_id":"saved-revision","error":null}],
            "failed_groups":[],"error":null,"overview":"已保存的编译说明"});
        conn.execute(
            "INSERT INTO wiki_topic_book_builds(knowledge_base_id,attempt_id,status,state_json,updated_at)
             VALUES(?1,'running-build','running',?2,'2026-01-01')",rusqlite::params![fixture.base,build.to_string()]
        )?;
        conn.execute(
            "INSERT INTO wiki_topic_build_log(attempt_id,knowledge_base_id,status,source_count,
                linked_sources,written_pages,planned_pages,recorded_at)
             VALUES('completed-build',?1,'ready',1,1,1,1,'2026-01-01')",[&fixture.base]
        )?;
        conn.execute(
            "INSERT INTO wiki_topic_pages(id,knowledge_base_id,topic_key,title,published_id,draft_id,
                running_attempt,attempt_deadline,last_request_json,created_at)
             VALUES('saved-topic',?1,'saved','保存主题','saved-revision','saved-revision',
                'old-topic-attempt','2099-01-01','{\"title\":\"原始编译请求\"}','2026-01-01')",[&fixture.base]
        )?;
        conn.execute(
            "INSERT INTO wiki_topic_pages(id,knowledge_base_id,topic_key,title,attempt_deadline,created_at)
             VALUES('orphaned-deadline',?1,'orphaned','中断的来源选择','2099-01-01','2026-01-01')",
            [&fixture.base],
        )?;
        conn.execute_batch(
            "INSERT INTO wiki_topic_revisions(id,page_id,run_id,input_hash,markdown,created_at,published_at)
             VALUES('saved-revision','saved-topic','completed-run','original-hash','已发布知识正文[S1]','2026-01-01','2026-01-02');"
        )?;
        conn.execute(
            "INSERT INTO wiki_topic_revision_sources(revision_id,source_document_id,source_version_id)
             VALUES('saved-revision',?1,?2)",rusqlite::params![source.document_id,source.version_id]
        )?;
        conn.execute(
            "INSERT INTO knowledge_artifacts(id,knowledge_base_id,knowledge_task_id,agent_run_id,
                artifact_type,title,relative_path,mime_type,content_hash,size_bytes,validation_state,created_at)
             VALUES('saved-artifact',?1,'completed-task','completed-run','report','历史成果',
                'saved-report.md','text/markdown','artifact-hash',12,'valid','2026-01-01')",[&fixture.base]
        )?;
        Ok(())
    }).unwrap();
    assert!(fixture
        .service
        .store()
        .set_base_lifecycle(&fixture.base, "paused")
        .is_err());
    assert!(fixture
        .service
        .store()
        .delete_base(&fixture.base, &fixture.base)
        .is_err());
    let unchanged = [
        ("knowledge_tasks", "WHERE status='completed'"),
        ("agent_runs", "WHERE status='completed'"),
        ("knowledge_research_stages", "WHERE status='completed'"),
        ("knowledge_research_workspaces", ""),
        ("knowledge_research_stage_versions", ""),
        ("knowledge_artifacts", ""),
        ("knowledge_citations", ""),
        ("wiki_topic_revisions", ""),
        ("wiki_topic_revision_sources", ""),
        ("wiki_topic_build_log", ""),
    ]
    .map(|(table, filter)| (table, filter, snapshot(&fixture.db, table, filter)));
    let reopened = Arc::new(SqliteStore::new(fixture.db.database_path()).unwrap());
    for (table, filter, before) in unchanged {
        assert_eq!(snapshot(&reopened, table, filter), before, "{table}");
    }
    reopened.with_connection(|conn| {
        for table in ["knowledge_tasks","agent_runs","wiki_topic_book_builds"] {
            let active:i64=conn.query_row(&format!("SELECT COUNT(*) FROM {table} WHERE status IN ('queued','running')"),[],|row|row.get(0))?;assert_eq!(active,0,"{table}");
        }
        let leases:i64=conn.query_row("SELECT COUNT(*) FROM knowledge_tasks WHERE lease_expires_at IS NOT NULL OR next_attempt_at IS NOT NULL OR last_heartbeat_at IS NOT NULL",[],|row|row.get(0))?;assert_eq!(leases,0);
        let run:(String,String)=conn.query_row("SELECT output_json,finished_at FROM agent_runs WHERE id='running-run'",[],|row|Ok((row.get(0)?,row.get(1)?)))?;assert!(run.0.contains("已保存的原始输出"));assert!(!run.1.is_empty());
        let body:String=conn.query_row("SELECT result_summary FROM knowledge_tasks WHERE id='retired-running-task'",[],|row|row.get(0))?;assert_eq!(body,"已保存的部分研究结果");
        let stage:(String,String,Option<String>)=conn.query_row("SELECT status,content_md,claim_id FROM knowledge_research_stages WHERE task_id='retired-running-task'",[],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?)))?;assert_eq!(stage,("cancelled".into(),"已保存章节正文".into(),None));
        let cap:bool=conn.query_row("SELECT revoked_at IS NOT NULL FROM agent_run_capabilities WHERE id='old-capability'",[],|row|row.get(0))?;assert!(cap);
        let reason:String=conn.query_row("SELECT reason FROM legacy_execution_retirements WHERE kind='task' AND object_id='retired-queued-task'",[],|row|row.get(0))?;assert!(reason.contains("已退役"));
        let flags:i64=conn.query_row("SELECT COUNT(*) FROM wiki_topic_pages WHERE running_attempt IS NOT NULL OR attempt_deadline IS NOT NULL",[],|row|row.get(0))?;assert_eq!(flags,0);
        Ok(())
    }).unwrap();
    let service = BookWikiService::new(BookWikiStore::new(reopened));
    let build = service
        .store()
        .topic_book_build(&fixture.base)
        .unwrap()
        .unwrap();
    assert_eq!(build.status, "failed");
    assert_eq!(build.phase, "retired");
    assert_eq!(build.overview, "已保存的编译说明");
    assert_eq!(
        build.pages[0].revision_id.as_deref(),
        Some("saved-revision")
    );
    service.sync(&fixture.base).unwrap();
    service
        .store()
        .set_base_lifecycle(&fixture.base, "paused")
        .unwrap();
    service
        .store()
        .set_base_lifecycle(&fixture.base, "active")
        .unwrap();
    service
        .store()
        .delete_base(&fixture.base, &fixture.base)
        .unwrap();
}

#[test]
fn test_batch_import_quote_anchors_links_overview_and_batch_publish() {
    use crate::models::wiki_topics::{
        TopicDraftBatchImportRequest, TopicDraftPublishTarget, TopicImportLink,
    };

    let f = Fixture::new();
    let docs = f
        .service
        .store()
        .list_current_source_documents(&f.base)
        .unwrap();
    let span = f
        .service
        .store()
        .list_topic_source_sections(&f.base, &docs[0].id, 0, 1)
        .unwrap()
        .remove(0);

    // Import two linked pages in one batch using quote and quote_start/quote_end (no hand-counted offsets)
    let batch = TopicDraftBatchImportRequest {
        overview: Some("本书系统讲解请求处理与延迟原理。".into()),
        pages: vec![
            TopicDraftImportRequest {
                page_id: None,
                expected_revision_id: None,
                title: "请求吞吐".into(),
                markdown: "# 请求吞吐\n\n系统读入 1200 个请求。[S1]".into(),
                sources: vec![TopicImportSource {
                    document_id: docs[0].id.clone(),
                    span_id: span.id.clone(),
                    version_id: docs[0].current_version_id.clone(),
                    offset: 0,
                    length: 0,
                    quote: Some("读入 1200 个请求".into()),
                    quote_start: None,
                    quote_end: None,
                }],
                links: Some(vec![TopicImportLink {
                    target_page_id: None,
                    target_title: Some("延迟控制".into()),
                    reason: "高吞吐需结合延迟预算".into(),
                }]),
            },
            TopicDraftImportRequest {
                page_id: None,
                expected_revision_id: None,
                title: "延迟控制".into(),
                markdown: "# 延迟控制\n\n处理耗时 20ms。[S1]".into(),
                sources: vec![TopicImportSource {
                    document_id: docs[0].id.clone(),
                    span_id: span.id.clone(),
                    version_id: docs[0].current_version_id.clone(),
                    offset: 0,
                    length: 0,
                    quote: None,
                    quote_start: Some("读入 1200".into()),
                    quote_end: Some("20ms。".into()),
                }],
                links: Some(vec![TopicImportLink {
                    target_page_id: None,
                    target_title: Some("请求吞吐".into()),
                    reason: "延迟随请求量变化".into(),
                }]),
            },
        ],
    };

    let result = f.service.import_topic_draft_batch(&f.base, batch).unwrap();
    assert_eq!(result.imported, 2);
    assert_eq!(result.pages[0].draft.as_ref().unwrap().links.len(), 1);
    assert_eq!(
        result.pages[0].draft.as_ref().unwrap().links[0].link.title,
        "延迟控制"
    );

    // Batch publish both drafts atomically
    let targets = result
        .pages
        .iter()
        .map(|p| TopicDraftPublishTarget {
            page_id: p.page.id.clone(),
            revision_id: p.draft.as_ref().unwrap().id.clone(),
        })
        .collect::<Vec<_>>();
    let published = f.service.publish_topic_drafts(&f.base, &targets).unwrap();
    assert_eq!(published, 2);

    // Verify backlinks, overview, and zero structural issues (no orphans/broken links)
    let page_b = f
        .service
        .store()
        .topic_page(&f.base, &result.pages[1].page.id)
        .unwrap();
    assert_eq!(page_b.backlinks.len(), 1);
    assert_eq!(page_b.backlinks[0].title, "请求吞吐");

    let index = f.service.store().topic_wiki_index(&f.base).unwrap();
    assert_eq!(
        index.overview.as_deref(),
        Some("本书系统讲解请求处理与延迟原理。")
    );
    assert!(index.issues.is_empty());

    // Verify atomic rollback: if one page in a batch has an invalid quote, neither page is updated
    let bad_batch = TopicDraftBatchImportRequest {
        overview: Some("不应该写入的导览".into()),
        pages: vec![
            TopicDraftImportRequest {
                page_id: None,
                expected_revision_id: None,
                title: "合法新页".into(),
                markdown: "# 合法新页\n\n读入 1200 个请求。[S1]".into(),
                sources: vec![TopicImportSource {
                    document_id: docs[0].id.clone(),
                    span_id: span.id.clone(),
                    version_id: docs[0].current_version_id.clone(),
                    offset: 0,
                    length: 0,
                    quote: Some("读入 1200 个请求".into()),
                    quote_start: None,
                    quote_end: None,
                }],
                links: None,
            },
            TopicDraftImportRequest {
                page_id: None,
                expected_revision_id: None,
                title: "坏引用页".into(),
                markdown: "# 坏引用页\n\n内容。[S1]".into(),
                sources: vec![TopicImportSource {
                    document_id: docs[0].id.clone(),
                    span_id: span.id.clone(),
                    version_id: docs[0].current_version_id.clone(),
                    offset: 0,
                    length: 0,
                    quote: Some("原文中根本不存在的句子".into()),
                    quote_start: None,
                    quote_end: None,
                }],
                links: None,
            },
        ],
    };
    assert!(f
        .service
        .import_topic_draft_batch(&f.base, bad_batch)
        .is_err());
    assert_eq!(
        f.service.store().list_topic_pages(&f.base).unwrap().len(),
        2
    );
}

#[test]
fn test_pack_drafts_script_end_to_end_with_rust_batch_importer_and_mcp_graph() {
    use crate::core::knowledge_mcp::KnowledgeMcpService;
    use crate::models::wiki_topics::{TopicDraftBatchImportRequest, TopicDraftPublishTarget};

    let f = Fixture::new();
    let mcp = KnowledgeMcpService::new(f.service.store().clone(), f._dir.path()).unwrap();
    let conn = mcp.create_connection("e2e", vec![f.base.clone()]).unwrap();
    let token = conn.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();

    // 1. Enumerate sources with outline via MCP
    let listed = mcp
        .call(
            token,
            "knowledge_list_sources",
            serde_json::json!({"knowledge_base_id": f.base, "include_outline": true}),
        )
        .unwrap();
    let doc = &listed["items"][0];
    let doc_id = doc["id"].as_str().unwrap();

    let spans = mcp
        .call(
            token,
            "knowledge_list_sources",
            serde_json::json!({"knowledge_base_id": f.base, "document_id": doc_id}),
        )
        .unwrap();
    let span_id = spans["items"][0]["id"].as_str().unwrap();
    let ver_id = spans["items"][0]["source_version_id"].as_str().unwrap();

    // 2. Read span via MCP and save verbatim response to sources-cache/
    let read_res = mcp
        .call(
            token,
            "knowledge_read_source",
            serde_json::json!({
                "knowledge_base_id": f.base,
                "source_span_id": span_id,
                "source_version_id": ver_id,
                "offset_chars": 0,
                "max_chars": 12000
            }),
        )
        .unwrap();

    let ws = f._dir.path().join("wiki-work");
    std::fs::create_dir_all(ws.join("drafts")).unwrap();
    std::fs::create_dir_all(ws.join("sources-cache")).unwrap();
    std::fs::write(
        ws.join("sources-cache/span.json"),
        serde_json::to_string_pretty(&read_res).unwrap(),
    )
    .unwrap();
    std::fs::write(
        ws.join("drafts/overview.md"),
        "全书导览：由 pack_drafts.py 打包并直接导入。",
    )
    .unwrap();
    std::fs::write(
        ws.join("drafts/a.md"),
        format!(
            "---\ntitle: \"原理概述\"\nlinks:\n  - target: \"性能指标\"\n    relation: \"量化\"\n    reason: \"参见耗时\"\nsources:\n  - document_id: \"{doc_id}\"\n    span_id: \"{span_id}\"\n    version_id: \"{ver_id}\"\n    quote: \"读入 1200 个请求\"\n---\n\n# 原理概述\n\n系统读入 1200 个请求 [S1]，详见 [[性能指标]]。\n"
        ),
    )
    .unwrap();
    std::fs::write(
        ws.join("drafts/b.md"),
        format!(
            "---\ntitle: \"性能指标\"\nsources:\n  - document_id: \"{doc_id}\"\n    span_id: \"{span_id}\"\n    version_id: \"{ver_id}\"\n    quote: \"耗时 20ms。\"\n---\n\n# 性能指标\n\n单批耗时 20ms [S1]，背景见 [[原理概述]]。\n"
        ),
    )
    .unwrap();

    // 3. Run real pack_drafts.py script
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("skills/native/skerry-ingest/scripts/pack_drafts.py");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = std::process::Command::new(python)
        .arg(&script)
        .arg(&ws)
        .arg("--strict")
        .output()
        .expect("python must run pack_drafts.py");
    assert!(
        output.status.success(),
        "pack_drafts.py failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    // 4. Deserialize import-bundle.json directly into Rust TopicDraftBatchImportRequest and import + publish
    let bundle_raw = std::fs::read_to_string(ws.join("import-bundle.json")).unwrap();
    let batch_req: TopicDraftBatchImportRequest = serde_json::from_str(&bundle_raw).unwrap();
    let imported = f
        .service
        .import_topic_draft_batch(&f.base, batch_req)
        .unwrap();
    assert_eq!(imported.imported, 2);

    let targets = imported
        .pages
        .iter()
        .map(|p| TopicDraftPublishTarget {
            page_id: p.page.id.clone(),
            revision_id: p.draft.as_ref().unwrap().id.clone(),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        f.service.publish_topic_drafts(&f.base, &targets).unwrap(),
        2
    );

    // 5. Verify MCP knowledge_get_context now exposes compiled overview + outgoing/incoming graph links!
    let ctx = mcp
        .call(
            token,
            "knowledge_get_context",
            serde_json::json!({"knowledge_base_id": f.base}),
        )
        .unwrap();
    assert_eq!(
        ctx["overview"],
        "全书导览：由 pack_drafts.py 打包并直接导入。"
    );
    let catalog = ctx["catalog"]["items"].as_array().unwrap();
    assert_eq!(catalog.len(), 2);
    for item in catalog {
        assert_eq!(item["outgoing_links"].as_array().unwrap().len(), 1);
        assert_eq!(item["incoming_link_count"], 1);
    }
}
