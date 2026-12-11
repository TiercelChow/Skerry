use super::*;
use axum::{body::Body, http::Request};
use serde_json::{json, Value};
use tower::ServiceExt;

#[tokio::test]
async fn test_register_all_tools_excludes_retired_modules_and_keeps_daily_tools() {
    let (ctx, _dir, _vault) = AppContext::for_test();
    register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    for name in [
        "get_inspiration",
        "get_radar",
        "add_to_vault",
        "dismiss_radar_item",
        "search_notes",
        "get_note",
        "list_recent_notes",
        "list_files",
        "get_memory_stats",
        "sync_memos",
        "ask_book_knowledge",
        "execute_knowledge_task",
        "create_knowledge_task",
        "compile_book_knowledge_base",
        "cancel_book_knowledge_compile",
        "verify_agent_runtime",
        "save_agent_runtime_profile",
        "verify_llm",
        "save_model_provider",
        "delete_model_provider",
        "list_model_providers",
        "start_wiki_skill_benchmark",
        "preview_knowledge_task_brief",
        "regenerate_knowledge_presentation",
    ] {
        assert!(
            ctx.tool_registry.get(name).await.is_none(),
            "retired tool {name}"
        );
    }
    for name in [
        "list_code_repos",
        "get_repo_detail",
        "open_in_vscode",
        "browse_timeline",
        "update_memo",
        "delete_memo",
        "get_timeline_storage",
        "list_tasks",
        "list_book_knowledge_bases",
    ] {
        assert!(
            ctx.tool_registry.get(name).await.is_some(),
            "retained tool {name}"
        );
    }
    assert!(ctx
        .tool_registry
        .list()
        .await
        .iter()
        .all(|tool| !["inspiration", "radar"].contains(&tool.module.as_str())));
}

#[tokio::test]
async fn test_retired_tool_calls_return_tool_not_found() {
    let (ctx, _dir, _vault) = AppContext::for_test();
    register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    for name in [
        "get_inspiration",
        "get_radar",
        "add_to_vault",
        "dismiss_radar_item",
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/tools/call")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"tool": name, "arguments": {}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let result: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(result["error"]["code"], "TOOL_NOT_FOUND");
        assert_eq!(result["tool"], name);
    }
}

#[tokio::test]
async fn test_native_import_and_retired_execution_endpoints_create_no_agent_runs() {
    use crate::models::book_wiki::{BookKind, ReaderBook};
    let (ctx, dir, _vault) = AppContext::for_test();
    register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let path = dir.path().join("native-source");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("intro.md"), "# 知识\n\n本地知识来源。").unwrap();
    let store = ctx.book_wiki_service.store();
    store
        .save_reader_books(&[ReaderBook {
            id: "http-native".into(),
            name: "知识书".into(),
            path: path.display().to_string(),
            kind: BookKind::Folder,
            description: String::new(),
            category: String::new(),
            added_at: 1,
            progress: None,
        }])
        .unwrap();
    let base = ctx
        .book_wiki_service
        .initialize_and_sync("http-native")
        .unwrap()
        .knowledge_base
        .id;
    let document = store
        .list_current_source_documents(&base)
        .unwrap()
        .remove(0);
    let span = store
        .list_topic_source_sections(&base, &document.id, 0, 1)
        .unwrap()
        .remove(0);
    let source = store
        .topic_excerpt(&base, &span.id, 0, 12_000)
        .unwrap()
        .unwrap();
    let app = crate::api::router::create_router(ctx.clone());
    let response=app.clone().oneshot(Request::builder().method("POST").uri(format!("/v1/knowledge/bases/{base}/topics/import")).header("content-type","application/json").body(Body::from(json!({"title":"本地知识","markdown":"## 来源\n\n本地知识来源。[S1]","sources":[{"document_id":source.document_id,"span_id":source.span_id,"version_id":source.version_id,"offset":0,"length":source.content.chars().count()}]}).to_string())).unwrap()).await.unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    for endpoint in [
        "/v1/knowledge/chat/stream".into(),
        format!("/v1/knowledge/bases/{base}/topics"),
        format!("/v1/knowledge/bases/{base}/topics/build"),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(endpoint)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"question":"旧入口不能执行任务"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(!response.status().is_success());
    }
    for tool in [
        "ask_book_knowledge",
        "create_knowledge_task",
        "execute_knowledge_task",
        "compile_book_knowledge_base",
        "verify_llm",
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/tools/call")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({"tool":tool,"arguments":{"knowledge_base_id":base}}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["error"]["code"], "TOOL_NOT_FOUND");
    }
    let runs: i64 = ctx
        .db
        .with_connection(|conn| {
            conn.query_row("SELECT COUNT(*) FROM agent_runs", [], |row| row.get(0))
                .map_err(Into::into)
        })
        .unwrap();
    assert_eq!(runs, 0);
    assert!(store.list_tasks(None).unwrap().is_empty());
}
