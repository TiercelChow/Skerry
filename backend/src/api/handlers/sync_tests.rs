use axum::{
    body::{to_bytes, Body},
    http::Request,
};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn post(app: &axum::Router, path: &str, value: Value) -> (u16, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::post(path)
                .header("host", "localhost:9876")
                .header("content-type", "application/json")
                .body(Body::from(value.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), 2 * 1024 * 1024)
        .await
        .unwrap();
    let value = serde_json::from_slice(&body)
        .unwrap_or_else(|_| json!({"raw":String::from_utf8_lossy(&body)}));
    if status == 200 {
        let definition = match path {
            "/v2/sync/handshake" => Some("handshakeResponse"),
            "/v2/sync/bootstrap" => Some("bootstrapSummary"),
            "/v2/sync/pull" => Some("pullResponse"),
            p if p.starts_with("/v2/sync/bootstrap/") && p.ends_with("/release") => {
                Some("releaseResponse")
            }
            _ => None,
        };
        if let Some(name) = definition {
            wire(name, &value);
        }
    }
    (status, value)
}
fn wire(name: &str, value: &Value) {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../../contracts/sync/task-feed.schema.json"
    ))
    .unwrap();
    let schema =
        json!({"definitions":schema["definitions"],"$ref":format!("#/definitions/{name}")});
    let validator = jsonschema::JSONSchema::compile(&schema).unwrap();
    if let Err(errors) = validator.validate(value) {
        panic!(
            "{name}: {:?}",
            errors.map(|e| e.to_string()).collect::<Vec<_>>()
        );
    };
}
fn handshake(device: &str) -> Value {
    json!({"protocol":2,"device_id":device,"client_schema":2,"known_identity":null,"subscriptions":{"tasks":"text"}})
}
async fn task(app: &axum::Router) -> Value {
    let (status,result)=post(app,"/v1/tools/call",json!({"tool":"create_task","arguments":{"kind":"long","title":"初始任务","start_date":"2026-12-11","end_date":"2026-12-12","importance":"normal"}})).await;
    assert_eq!(status, 200);
    assert_eq!(result["status"], "success");
    result["result"]["task"].clone()
}

#[tokio::test]
async fn sync_http_bootstrap_then_v1_write_is_visible_in_incremental_feed() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    let device = uuid::Uuid::new_v4().to_string();
    let original = task(&app).await;
    let (status, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    assert_eq!(status, 200, "{hello}");
    assert_eq!(hello["protocol"], 2);
    assert!(!hello["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "bidirectional_commands"));
    let session = json!({"identity":hello["identity"],"device_id":device});
    let (status, bootstrap) = post(&app, "/v2/sync/bootstrap", session.clone()).await;
    assert_eq!(status, 200, "{bootstrap}");
    let uri = format!(
        "/v2/sync/bootstrap/{}/pages?device_id={}&dataset_id={}&generation={}&page=0",
        bootstrap["bootstrap_id"].as_str().unwrap(),
        device,
        hello["identity"]["dataset_id"].as_str().unwrap(),
        hello["identity"]["generation"].as_str().unwrap()
    );
    let response = app
        .clone()
        .oneshot(
            Request::get(uri)
                .header("host", "localhost:9876")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let page: Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    wire("bootstrapPage", &page);
    assert_eq!(page["page_index"], 0);
    let frozen: Value = serde_json::from_str(page["fragment"].as_str().unwrap()).unwrap();
    assert!(frozen["entities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "task" && e["payload"]["title"] == "初始任务"));
    let id = original["root"]["id"].clone();
    let (status,update)=post(&app,"/v1/tools/call",json!({"tool":"update_task","arguments":{"task_id":id,"patch":{"title":"电脑修改"},"expected_version":original["document_version"]}})).await;
    assert_eq!(status, 200);
    assert_eq!(update["status"], "success", "{update}");
    let (status,delta)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":bootstrap["cursor"],"limit":20})).await;
    assert_eq!(status, 200, "{delta}");
    assert!(delta["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["changes"].as_array().unwrap())
        .any(|c| c["kind"] == "task" && c["payload"]["title"] == "电脑修改"));
    assert!(delta["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["changes"].as_array().unwrap())
        .all(|c| c["deleted"] == false));
    let (status,empty)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":delta["next_cursor"],"limit":20})).await;
    assert_eq!(status, 200);
    assert_eq!(empty["transactions"], json!([]));
}

#[tokio::test]
async fn sync_http_rejects_cursor_theft_restore_and_unsupported_complete_scopes() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let a = uuid::Uuid::new_v4().to_string();
    let b = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&a)).await;
    assert_eq!(hello["protocol"], 2);
    let (_, bootstrap) = post(
        &app,
        "/v2/sync/bootstrap",
        json!({"identity":hello["identity"],"device_id":a}),
    )
    .await;
    post(&app, "/v2/sync/handshake", handshake(&b)).await;
    let (status, error) = post(
        &app,
        "/v2/sync/pull",
        json!({"identity":hello["identity"],"device_id":b,"cursor":bootstrap["cursor"],"limit":20}),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(error["error_code"], "CURSOR_INVALID");
    let mut all = handshake(&a);
    all["subscriptions"]["tasks"] = json!("all");
    assert_eq!(post(&app, "/v2/sync/handshake", all).await.0, 409);
    ctx.db
        .set_state("offline_generation", &uuid::Uuid::new_v4().to_string())
        .unwrap();
    let (status, error) = post(
        &app,
        "/v2/sync/pull",
        json!({"identity":hello["identity"],"device_id":a,"cursor":bootstrap["cursor"],"limit":20}),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(error["error_code"], "IDENTITY_MISMATCH");
}

#[tokio::test]
async fn sync_http_rejects_foreign_browser_origins_and_duplicate_json_keys() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx);
    let body = handshake(&uuid::Uuid::new_v4().to_string()).to_string();
    let response = app
        .clone()
        .oneshot(
            Request::post("/v2/sync/handshake")
                .header("host", "localhost:9876")
                .header("origin", "https://evil.example")
                .body(Body::from(body.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    let duplicate = body.replacen("\"protocol\":2", "\"protocol\":1,\"protocol\":2", 1);
    let response = app
        .oneshot(
            Request::post("/v2/sync/handshake")
                .header("host", "localhost:9876")
                .body(Body::from(duplicate))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 422);
}

#[tokio::test]
async fn sync_http_journal_failure_rolls_back_the_legacy_task_write() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    ctx.db.with_connection(|c|{c.execute_batch("CREATE TRIGGER sync_fail BEFORE INSERT ON sync_change_log BEGIN SELECT RAISE(ABORT,'injected journal failure'); END;")?;Ok(())}).unwrap();
    let (_,update)=post(&app,"/v1/tools/call",json!({"tool":"update_task","arguments":{"task_id":original["root"]["id"],"patch":{"title":"must rollback"},"expected_version":original["document_version"]}})).await;
    assert_ne!(update["status"], "success");
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":original["root"]["id"]}}),
    )
    .await;
    assert_eq!(detail["result"]["root"]["title"], "初始任务");
}
#[tokio::test]
async fn sync_http_large_utf8_baseline_is_frozen_and_releasable() {
    use sha2::{Digest, Sha256};
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    let mut root = task(&app).await;
    for i in 0..10 {
        let (_,result)=post(&app,"/v1/tools/call",json!({"tool":"add_subtask","arguments":{"parent_id":root["root"]["id"],"title":format!("child {i}"),"description":"中文字".repeat(3000),"start_date":"2026-12-11","end_date":"2026-12-12","importance":"normal","expected_version":root["document_version"]}})).await;
        assert_eq!(result["status"], "success", "{result}");
        root = result["result"]["task"].clone();
    }
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let session = json!({"identity":hello["identity"],"device_id":device});
    let (_, summary) = post(&app, "/v2/sync/bootstrap", session.clone()).await;
    assert!(summary["chunk_count"].as_u64().unwrap() > 1);
    let mut text = String::new();
    for index in 0..summary["chunk_count"].as_u64().unwrap() {
        let uri = format!(
            "/v2/sync/bootstrap/{}/pages?device_id={}&dataset_id={}&generation={}&page={index}",
            summary["bootstrap_id"].as_str().unwrap(),
            device,
            hello["identity"]["dataset_id"].as_str().unwrap(),
            hello["identity"]["generation"].as_str().unwrap()
        );
        let response = app
            .clone()
            .oneshot(
                Request::get(uri)
                    .header("host", "localhost:9876")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let page: Value = serde_json::from_slice(
            &to_bytes(response.into_body(), 2 * 1024 * 1024)
                .await
                .unwrap(),
        )
        .unwrap();
        wire("bootstrapPage", &page);
        let part = page["fragment"].as_str().unwrap();
        assert!(part.len() <= 256 * 1024);
        assert_eq!(
            hex::encode(Sha256::digest(part.as_bytes())),
            page["fragment_sha256"]
        );
        text.push_str(part);
    }
    assert_eq!(
        hex::encode(Sha256::digest(text.as_bytes())),
        summary["snapshot_sha256"]
    );
    let snapshot: Value = serde_json::from_str(&text).unwrap();
    wire("snapshot", &snapshot);
    let release = format!(
        "/v2/sync/bootstrap/{}/release",
        summary["bootstrap_id"].as_str().unwrap()
    );
    assert_eq!(
        post(&app, &release, session.clone()).await.1["released"],
        true
    );
    assert_eq!(post(&app, &release, session).await.1["released"], false);
    let (status, error) = post(&app, "/v2/sync/push", json!({})).await;
    assert_eq!(status, 409);
    assert_eq!(error["error_code"], "PROTOCOL_UNSUPPORTED");
}

#[tokio::test]
async fn sync_http_baseline_limits_and_cursor_history_are_bounded() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let session = json!({"identity":hello["identity"],"device_id":device});
    let (_, summary) = post(&app, "/v2/sync/bootstrap", session.clone()).await;
    ctx.db.transaction(|c|{
        for _ in 0..1100 {c.execute("INSERT INTO sync_feed_cursors(token,dataset_id,generation,device_id,scope,seq,expires_at) VALUES(?1,?2,?3,?4,'tasks-text-v1',0,?5)",rusqlite::params![uuid::Uuid::new_v4().to_string(),hello["identity"]["dataset_id"].as_str().unwrap(),hello["identity"]["generation"].as_str().unwrap(),device,chrono::Utc::now().timestamp()+86400])?;}
        Ok(())
    }).unwrap();
    task(&app).await;
    let (status,delta)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":summary["cursor"],"limit":20})).await;
    assert_eq!(status, 200, "{delta}");
    let count: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(c.query_row("SELECT COUNT(*) FROM sync_feed_cursors", [], |r| r.get(0))?)
        })
        .unwrap();
    assert!(count <= 1028, "cursor history grew to {count}");
    assert_eq!(post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":summary["cursor"],"limit":20})).await.0,200,"active snapshot cursor was pruned");
    // Reject an oversized database before loading its task documents into memory.
    ctx.db
        .with_connection(|c| {
            c.execute(
                "UPDATE task_nodes SET description=replace(hex(zeroblob(17*1024*1024)),'0','x')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let (status, error) = post(&app, "/v2/sync/bootstrap", session).await;
    assert_eq!(status, 413, "{error}");
    assert_eq!(error["error_code"], "LIMIT_EXCEEDED");
}

#[tokio::test]
async fn sync_http_unknown_receipt_does_not_mean_rejection() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx);
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let operation = uuid::Uuid::new_v4().to_string();
    let (status, result) = post(
        &app,
        "/v2/sync/receipts",
        json!({"identity":hello["identity"],"device_id":device,"operation_ids":[operation]}),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        result["results"][0],
        json!({"operation_id":operation,"status":"unknown","receipt":null})
    );
    assert_eq!(post(&app,"/v2/sync/receipts",json!({"identity":hello["identity"],"device_id":uuid::Uuid::new_v4().to_string(),"operation_ids":[operation]})).await.0,409);
}

#[tokio::test]
async fn sync_http_oversized_transactions_require_rebase_only_for_subscribed_entities() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let session = json!({"identity":hello["identity"],"device_id":device});
    let (_, summary) = post(&app, "/v2/sync/bootstrap", session).await;
    let insert = |kind: &str| {
        ctx.db.transaction(|c|{
        let changes=json!([{"kind":kind,"entity_id":uuid::Uuid::new_v4().to_string(),"revision":1,"deleted":false,"payload":{"description":"x".repeat(1100000)}}]);
        c.execute("INSERT INTO sync_change_log(dataset_id,generation,transaction_id,device_id,operation_id,aggregate_id,changes_json,created_at) VALUES(?1,?2,?3,'server',?4,'test',?5,'2026-12-12')",rusqlite::params![hello["identity"]["dataset_id"].as_str().unwrap(),hello["identity"]["generation"].as_str().unwrap(),uuid::Uuid::new_v4().to_string(),uuid::Uuid::new_v4().to_string(),changes.to_string()])?;
        Ok(())
    })
    };
    insert("memo").unwrap();
    let (status,delta)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":summary["cursor"],"limit":20})).await;
    assert_eq!(status, 200, "{delta}");
    assert_eq!(delta["transactions"], json!([]));
    assert_ne!(delta["next_cursor"], summary["cursor"]);
    insert("task").unwrap();
    let (status,error)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":device,"cursor":delta["next_cursor"],"limit":20})).await;
    assert_eq!(status, 409, "{error}");
    assert_eq!(error["error_code"], "REBASE_REQUIRED");
}
