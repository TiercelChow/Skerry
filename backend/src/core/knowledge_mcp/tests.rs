use super::*;
use crate::{infra::sqlite_store::SqliteStore, models::book_wiki::ReaderBook};

fn fixture() -> (
    KnowledgeMcpService,
    tempfile::TempDir,
    BookWikiStore,
    String,
    String,
) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(SqliteStore::new(&dir.path().join("test.db")).unwrap());
    let store = BookWikiStore::new(db);
    for id in ["one", "two"] {
        let book:ReaderBook=serde_json::from_value(json!({"id":id,"name":id,"path":format!("/tmp/{id}"),"kind":"folder","description":"","category":"","addedAt":1})).unwrap();
        let mut books = store.list_reader_books().unwrap();
        books.push(book);
        store.save_reader_books(&books).unwrap();
        store.initialize_base(id).unwrap();
    }
    let one = store.get_base_by_book_id("one").unwrap().unwrap().id;
    let two = store.get_base_by_book_id("two").unwrap().unwrap().id;
    let service = KnowledgeMcpService::new(store.clone(), dir.path()).unwrap();
    (service, dir, store, one, two)
}
#[test]
fn test_persistent_scopes_rotation_and_read_only_calls_without_run() {
    let (service, dir, store, one, two) = fixture();
    let connection = service
        .create_connection("external", vec![one.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();
    let bases = service
        .call(token, "knowledge_list_bases", json!({}))
        .unwrap();
    assert_eq!(bases["items"].as_array().unwrap().len(), 1);
    assert_eq!(bases["items"][0]["id"], one);
    assert!(service
        .call(
            token,
            "knowledge_get_context",
            json!({"knowledge_base_id":two})
        )
        .is_err());
    assert!(service
        .call(
            token,
            "knowledge_search",
            json!({"knowledge_base_ids":[one.clone(),two],"query":"test"})
        )
        .is_err());
    assert!(service
        .call(
            token,
            "knowledge_get_context",
            json!({"knowledge_base_id":one.clone()})
        )
        .is_ok());
    let restarted = KnowledgeMcpService::new(store.clone(), dir.path()).unwrap();
    assert!(restarted.validate_token(token).is_ok());
    let rotated = restarted.rotate_connection(&connection.id).unwrap();
    assert!(restarted.validate_token(token).is_err());
    let new_token = rotated.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();
    assert!(restarted.validate_token(new_token).is_ok());
    restarted.revoke_connection(&connection.id).unwrap();
    assert!(restarted.validate_token(new_token).is_err());
    assert!(store.list_unfinished_qa_runs(&one, 10).unwrap().is_empty());
    assert!(store.list_tasks(None).unwrap().is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(dir.path().join("knowledge-mcp-connections.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[tokio::test]
async fn test_standard_sdk_client_handshake_tools_errors_and_no_run_writes() {
    use axum::{
        extract::{Request, State},
        routing::any,
        Router,
    };
    use rmcp::{
        transport::streamable_http_client::{
            StreamableHttpClientTransport, StreamableHttpClientTransportConfig,
        },
        ServiceExt,
    };
    let (service, dir, _store, one, two) = fixture();
    let connection = service
        .create_connection("SDK client", vec![one.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap()
        .to_string();
    let service = Arc::new(service);
    let app = Router::new()
        .route(
            "/mcp",
            any(
                |State(service): State<Arc<KnowledgeMcpService>>, request: Request| async move {
                    crate::api::handlers::knowledge_mcp::serve(service, request).await
                },
            ),
        )
        .with_state(service.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let endpoint = format!("http://{address}/mcp");
    let transport = StreamableHttpClientTransport::from_config(
        StreamableHttpClientTransportConfig::with_uri(endpoint.clone()).auth_header(token.clone()),
    );
    let client = tokio::time::timeout(std::time::Duration::from_secs(10), ().serve(transport))
        .await
        .unwrap()
        .unwrap();
    let tools = client.list_tools(None).await.unwrap();
    assert_eq!(tools.tools.len(), 6);
    let result = client
        .call_tool(
            CallToolRequestParams::new("knowledge_get_context").with_arguments(
                json!({"knowledge_base_id":one})
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await
        .unwrap();
    assert_ne!(result.is_error, Some(true));
    let forbidden = client
        .call_tool(
            CallToolRequestParams::new("knowledge_get_context").with_arguments(
                json!({"knowledge_base_id":two})
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(forbidden.is_error, Some(true));
    let http = reqwest::Client::new();
    let notification = http
        .post(&endpoint)
        .bearer_auth(&token)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-03-26")
        .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await
        .unwrap();
    assert_eq!(notification.status(), 202);
    let ping = http
        .post(&endpoint)
        .bearer_auth(&token)
        .header("Accept", "application/json, text/event-stream")
        .header("MCP-Protocol-Version", "2025-03-26")
        .json(&json!({"jsonrpc":"2.0","id":10,"method":"ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(ping.status(), 200);
    assert_eq!(ping.json::<Value>().await.unwrap()["result"], json!({}));
    let unauthorized = http
        .post(&endpoint)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(unauthorized.status(), 401);
    service.revoke_connection(&connection.id).unwrap();
    let revoked = http
        .post(&endpoint)
        .bearer_auth(&token)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 401);
    let db = SqliteStore::new(&dir.path().join("test.db")).unwrap();
    db.with_connection(|conn| {
        for table in [
            "agent_runs",
            "knowledge_conversations",
            "knowledge_messages",
            "agent_run_events",
            "agent_run_inspections",
        ] {
            let count: i64 =
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })?;
            assert_eq!(count, 0, "{table} changed during independent MCP calls");
        }
        Ok(())
    })
    .unwrap();
    client.cancel().await.unwrap();
    server.abort();
}

#[test]
fn test_source_versions_unicode_pagination_and_cross_base_objects() {
    use crate::infra::book_wiki_store::{MarkdownSourceDraft, SourceSectionDraft};
    let (service, _dir, store, one, two) = fixture();
    let text = "# Mechanism\n中文🙂 evidence needle\nqualification after match";
    let source = MarkdownSourceDraft {
        id: "document-one".into(),
        version_id: "version-one".into(),
        original_path: "/tmp/one/chapter.md".into(),
        relative_path: "chapter.md".into(),
        title: "Mechanism".into(),
        ordinal: 0,
        content_hash: "test-hash".into(),
        size_bytes: text.len() as i64,
        modified_at: None,
        sections: vec![SourceSectionDraft {
            id: "span-one".into(),
            entry_id: "entry-one".into(),
            slug: "mechanism".into(),
            title: "Mechanism".into(),
            summary: "summary".into(),
            content_md: text.into(),
            line_start: 1,
            line_end: 3,
            content_hash: "span-hash".into(),
        }],
    };
    store.sync_markdown_sources(&one, &[source]).unwrap();
    let connection = service
        .create_connection("both", vec![one.clone(), two.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();
    let search = service
        .call(
            token,
            "knowledge_search",
            json!({"knowledge_base_ids":[one.clone()],"query":"needle"}),
        )
        .unwrap();
    let hit = search["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["kind"] == "source")
        .unwrap();
    assert_eq!(hit["source_version_id"], "version-one");
    let sources = service
        .call(
            token,
            "knowledge_list_sources",
            json!({"knowledge_base_id":one,"document_id":"document-one","limit":1}),
        )
        .unwrap();
    assert_eq!(sources["items"][0]["id"], "span-one");
    let read = |base: &str, version: &str, offset: usize| {
        service.call(token,"knowledge_read_source",json!({"knowledge_base_id":base,"source_span_id":"span-one","source_version_id":version,"offset_chars":offset,"max_chars":8}))
    };
    let first = read(&one, "version-one", 0).unwrap();
    let second = read(&one, "version-one", 8).unwrap();
    assert_eq!(
        format!(
            "{}{}",
            first["span"]["content"].as_str().unwrap(),
            second["span"]["content"].as_str().unwrap()
        ),
        text.chars().take(16).collect::<String>()
    );
    assert_eq!(first["span"]["has_more"], true);
    assert!(read(&one, "wrong-version", 0).is_err());
    assert!(read(&two, "version-one", 0).is_err());
    let end = read(&one, "version-one", usize::MAX).unwrap();
    assert_eq!(end["span"]["content"], "");
    assert_eq!(end["span"]["has_more"], false);
}

#[test]
fn test_published_topic_body_search_and_imported_citations_without_agent_run() {
    use crate::infra::book_wiki_store::{MarkdownSourceDraft, SourceSectionDraft};
    use crate::models::wiki_topics::{TopicDraftImportRequest, TopicImportSource, TopicSection};
    let (service, dir, store, one, two) = fixture();
    let text = "Original quasarword describes a mechanism and its boundary.";
    store
        .sync_markdown_sources(
            &one,
            &[MarkdownSourceDraft {
                id: "compiled-doc".into(),
                version_id: "compiled-version".into(),
                original_path: "/tmp/one/nested/chapter.md".into(),
                relative_path: "nested/chapter.md".into(),
                title: "Original".into(),
                ordinal: 0,
                content_hash: "compiled-test-hash".into(),
                size_bytes: text.len() as i64,
                modified_at: None,
                sections: vec![SourceSectionDraft {
                    id: "compiled-span".into(),
                    entry_id: "compiled-entry".into(),
                    slug: "original".into(),
                    title: "Original".into(),
                    summary: "Original mechanism".into(),
                    content_md: text.into(),
                    line_start: 1,
                    line_end: 1,
                    content_hash: "compiled-span-hash".into(),
                }],
            }],
        )
        .unwrap();
    let markdown=format!("# Mechanism\n\nThis overview stays generic. [S1]\n\n## Detailed mechanism\n\n{} quasarword appears only deep within the published body. [S1]\n", "Background paragraph. ".repeat(60));
    let domain = crate::core::book_wiki::BookWikiService::new(store.clone());
    let draft = domain
        .import_topic_draft(
            &one,
            TopicDraftImportRequest {
                title: "Mechanism".into(),
                page_id: None,
                expected_revision_id: None,
                markdown: markdown.clone(),
                sources: vec![TopicImportSource {
                    document_id: "compiled-doc".into(),
                    span_id: "compiled-span".into(),
                    version_id: "compiled-version".into(),
                    offset: 0,
                    length: text.chars().count(),
                    quote: None,
                    quote_start: None,
                    quote_end: None,
                }],
                links: None,
            },
        )
        .unwrap();
    let id = draft.page.id;
    let revision = draft.draft.unwrap().id;
    store
        .publish_topic_sections(
            &one,
            &id,
            &revision,
            &[TopicSection {
                heading: "Detailed mechanism".into(),
                markdown: markdown.clone(),
            }],
        )
        .unwrap();
    let connection = service
        .create_connection("compiled", vec![one.clone(), two.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();
    let search = service
        .call(
            token,
            "knowledge_search",
            json!({"knowledge_base_ids":[one.clone()],"query":"quasarword"}),
        )
        .unwrap();
    let topic = search["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["kind"] == "topic")
        .unwrap();
    assert_eq!(topic["id"], id);
    assert!(topic["preview"].as_str().unwrap().contains("quasarword"));
    let page=service.call(token,"knowledge_get_page",json!({"knowledge_base_id":one,"page_id":id,"revision":revision,"offset_chars":10,"max_chars":30})).unwrap();
    assert_eq!(
        page["content_md"],
        markdown.chars().skip(10).take(30).collect::<String>()
    );
    assert_eq!(page["sources"]["items"][0]["span_id"], "compiled-span");
    assert_eq!(
        page["sources"]["items"][0]["version_id"],
        "compiled-version"
    );
    assert_eq!(page["has_more"], true);
    assert!(service
        .call(
            token,
            "knowledge_get_page",
            json!({"knowledge_base_id":two,"page_id":id})
        )
        .is_err());
    let db = SqliteStore::new(&dir.path().join("test.db")).unwrap();
    db.with_connection(|conn| {
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM agent_runs", [], |row| row.get(0))?;
        assert_eq!(count, 0);
        Ok(())
    })
    .unwrap();
}

#[test]
fn test_context_preserves_native_schema_document_and_continuable_content() {
    let (service, _dir, store, one, _two) = fixture();
    let schema = store
        .list_config_documents(Some(&one))
        .unwrap()
        .into_iter()
        .find(|doc| doc.name == "knowledge.md")
        .unwrap();
    let text = "原文🙂 schema content\n".repeat(500);
    store
        .save_config_document(&schema.id, &text, schema.revision)
        .unwrap();
    let connection = service
        .create_connection("context", vec![one.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();
    let read = |offset| {
        service
            .call(
                token,
                "knowledge_get_context",
                json!({"knowledge_base_id":one,"offset_chars":offset,"max_chars":20}),
            )
            .unwrap()
    };
    let first = read(0);
    let second = read(20);
    let first = &first["configuration"][0];
    let second = &second["configuration"][0];
    assert_eq!(first["type"], "knowledge.md");
    assert_eq!(first["revision"], schema.revision + 1);
    assert_eq!(first["has_more"], true);
    assert_eq!(
        format!(
            "{}{}",
            first["content_md"].as_str().unwrap(),
            second["content_md"].as_str().unwrap()
        ),
        text.chars().take(40).collect::<String>()
    );
}

#[test]
fn test_precision_first_search_filters_outline_graph_and_12k_source_window() {
    use crate::infra::book_wiki_store::{MarkdownSourceDraft, SourceSectionDraft};
    let (service, _dir, store, one, _two) = fixture();
    let long_body = format!(
        "# 架构\n{} 显存碎片与 PagedAttention 核心机制。\n{}",
        "甲".repeat(5000),
        "乙".repeat(5000)
    );
    store
        .sync_markdown_sources(
            &one,
            &[
                MarkdownSourceDraft {
                    id: "doc-noise".into(),
                    version_id: "ver-noise".into(),
                    original_path: "/tmp/noise.md".into(),
                    relative_path: "ch01/noise.md".into(),
                    title: "噪声章".into(),
                    ordinal: 0,
                    content_hash: "h-noise".into(),
                    size_bytes: 120,
                    modified_at: None,
                    sections: vec![SourceSectionDraft {
                        id: "span-noise".into(),
                        entry_id: "entry-noise".into(),
                        slug: "noise".into(),
                        title: "噪声".into(),
                        summary: "只提显存".into(),
                        content_md: "这里反复讨论显存显存显存但没有分页主题。".into(),
                        line_start: 1,
                        line_end: 1,
                        content_hash: "sh-noise".into(),
                    }],
                },
                MarkdownSourceDraft {
                    id: "doc-target".into(),
                    version_id: "ver-target".into(),
                    original_path: "/tmp/target.md".into(),
                    relative_path: "ch02/target.md".into(),
                    title: "目标章".into(),
                    ordinal: 1,
                    content_hash: "h-target".into(),
                    size_bytes: long_body.len() as i64,
                    modified_at: None,
                    sections: vec![SourceSectionDraft {
                        id: "span-target".into(),
                        entry_id: "entry-target".into(),
                        slug: "target".into(),
                        title: "架构".into(),
                        summary: "核心机制".into(),
                        content_md: long_body.clone(),
                        line_start: 1,
                        line_end: 3,
                        content_hash: "sh-target".into(),
                    }],
                },
            ],
        )
        .unwrap();

    let connection = service
        .create_connection("phase2", vec![one.clone()])
        .unwrap();
    let token = connection.headers["Authorization"]
        .strip_prefix("Bearer ")
        .unwrap();

    // 1. Precision-first AND search puts doc-target (both terms) ahead of doc-noise (only 1 term)
    let search = service
        .call(
            token,
            "knowledge_search",
            json!({
                "knowledge_base_ids": [one],
                "query": "显存碎片 PagedAttention",
                "kinds": ["source"]
            }),
        )
        .unwrap();
    let items = search["items"].as_array().unwrap();
    assert!(!items.is_empty());
    assert_eq!(items[0]["id"], "span-target");
    assert_eq!(items[0]["source_document_id"], "doc-target");

    // 2. path_prefix narrows results
    let filtered = service
        .call(
            token,
            "knowledge_search",
            json!({
                "knowledge_base_ids": [one],
                "query": "显存",
                "kinds": ["source"],
                "path_prefix": "ch02/"
            }),
        )
        .unwrap();
    assert_eq!(filtered["items"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["items"][0]["id"], "span-target");

    // 3. knowledge_read_source supports up to 12000 chars in one call
    let read = service
        .call(
            token,
            "knowledge_read_source",
            json!({
                "knowledge_base_id": one,
                "source_span_id": "span-target",
                "source_version_id": "ver-target",
                "offset_chars": 0,
                "max_chars": 12000
            }),
        )
        .unwrap();
    assert_eq!(read["span"]["has_more"], false);
    assert_eq!(
        read["span"]["content"].as_str().unwrap().chars().count(),
        long_body.chars().count()
    );

    // 4. knowledge_list_sources with include_outline returns total_chars & headings
    let outline = service
        .call(
            token,
            "knowledge_list_sources",
            json!({"knowledge_base_id": one, "include_outline": true}),
        )
        .unwrap();
    assert!(outline["total_library_chars"].as_u64().unwrap() > 10000);
    let target_doc = outline["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "doc-target")
        .unwrap();
    assert_eq!(target_doc["headings"], json!(["架构"]));
}
