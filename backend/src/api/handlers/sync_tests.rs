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
            "/v2/sync/push" => Some("pushResponse"),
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
    let source = if name == "pushResponse" {
        include_str!("../../../../contracts/sync/task-write.schema.json")
    } else {
        include_str!("../../../../contracts/sync/task-feed.schema.json")
    };
    let schema: Value = serde_json::from_str(source).unwrap();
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
    let (status, error) = post(&app, "/v2/sync/selections", json!({})).await;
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

fn sync_update(hello: &Value, device: &str, original: &Value, title: &str) -> Value {
    use sha2::{Digest, Sha256};
    let aggregate = hex::encode(Sha256::digest(
        original["storage_path"].as_str().unwrap().as_bytes(),
    ));
    json!({"protocol":2,"identity":hello["identity"],"device_id":device,"operations":[{"operation_id":uuid::Uuid::new_v4().to_string(),"kind":"task.update","entity_id":original["root"]["id"],"aggregate_id":aggregate,"base":{"server_revision":1},"depends_on":[],"preconditions":{"title":"初始任务"},"patch":{"title":title},"client_time":"2026-12-12T00:00:00Z"}]})
}

#[tokio::test]
async fn sync_push_updates_real_task_and_replays_exactly_the_original_receipt() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let request = sync_update(&hello, &device, &original, "手机修改");
    let (status, first) = post(&app, "/v2/sync/push", request.clone()).await;
    assert_eq!(status, 200, "{first}");
    assert_eq!(first["results"][0]["status"], "accepted", "{first}");
    let (_, again) = post(&app, "/v2/sync/push", request.clone()).await;
    assert_eq!(again, first);
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":original["root"]["id"]}}),
    )
    .await;
    assert_eq!(detail["result"]["root"]["title"], "手机修改");
    assert_eq!(detail["result"]["document_version"]["revision"], 2);
    let count: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(c.query_row("SELECT COUNT(*) FROM sync_change_log", [], |r| r.get(0))?)
        })
        .unwrap();
    assert_eq!(count, 2);
    let mut changed = request.clone();
    changed["operations"][0]["patch"]["title"] = json!("复用编号");
    let (_, error) = post(&app, "/v2/sync/push", changed).await;
    assert_eq!(error["results"][0]["error_code"], "OPERATION_ID_REUSED");
    let (_,receipts)=post(&app,"/v2/sync/receipts",json!({"identity":hello["identity"],"device_id":device,"operation_ids":[request["operations"][0]["operation_id"]]})).await;
    assert_eq!(
        receipts["results"][0]["receipt"],
        first["results"][0]["receipt"]
    );
}

#[tokio::test]
async fn sync_push_merges_independent_fields_and_rejects_conflicts_and_invalid_dates() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let (_,web)=post(&app,"/v1/tools/call",json!({"tool":"update_task","arguments":{"task_id":original["root"]["id"],"patch":{"description":"电脑描述"},"expected_version":original["document_version"]}})).await;
    assert_eq!(web["status"], "success");
    let request = sync_update(&hello, &device, &original, "手机标题");
    let (_, result) = post(&app, "/v2/sync/push", request).await;
    assert_eq!(result["results"][0]["status"], "accepted", "{result}");
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":original["root"]["id"]}}),
    )
    .await;
    assert_eq!(detail["result"]["root"]["description"], "电脑描述");
    assert_eq!(detail["result"]["root"]["title"], "手机标题");
    let mut stale = sync_update(&hello, &device, &original, "另一标题");
    stale["durable_failures"] = json!(true);
    let (_, conflict) = post(&app, "/v2/sync/push", stale.clone()).await;
    let (_, replayed) = post(&app, "/v2/sync/push", stale.clone()).await;
    assert_eq!(replayed, conflict);
    let (_,lookup)=post(&app,"/v2/sync/receipts",json!({"identity":hello["identity"],"device_id":device,"operation_ids":[stale["operations"][0]["operation_id"]],"include_failures":true})).await;
    assert_eq!(lookup["results"][0], conflict["results"][0]);
    assert_eq!(conflict["results"][0]["status"], "conflict", "{conflict}");
    let mut bad = sync_update(&hello, &device, &original, "unused");
    bad["operations"][0]["base"] = json!({"server_revision":3});
    bad["operations"][0]["patch"] = json!({"start_date":"2026-12-20"});
    bad["operations"][0]["preconditions"] = json!({"start_date":"2026-12-11"});
    let (_, invalid) = post(&app, "/v2/sync/push", bad).await;
    assert_eq!(invalid["results"][0]["status"], "rejected", "{invalid}");
    let receipts: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(
                c.query_row("SELECT COUNT(*) FROM sync_operation_receipts", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(receipts, 1);
}

#[tokio::test]
async fn sync_push_journal_failure_rolls_back_business_and_receipt() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    ctx.db.with_connection(|c|{c.execute_batch("CREATE TRIGGER sync_push_fail BEFORE INSERT ON sync_change_log BEGIN SELECT RAISE(ABORT,'injected failure'); END;")?;Ok(())}).unwrap();
    let (_, result) = post(
        &app,
        "/v2/sync/push",
        sync_update(&hello, &device, &original, "must roll back"),
    )
    .await;
    assert_eq!(result["results"][0]["status"], "deferred", "{result}");
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":original["root"]["id"]}}),
    )
    .await;
    assert_eq!(detail["result"]["root"]["title"], "初始任务");
    let count: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(
                c.query_row("SELECT COUNT(*) FROM sync_operation_receipts", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn sync_push_batch_preserves_dependency_bases_and_isolates_unsupported_commands() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let mut batch = sync_update(&hello, &device, &original, "first");
    let first = batch["operations"][0].clone();
    let mut next = first.clone();
    next["operation_id"] = json!(uuid::Uuid::new_v4().to_string());
    next["depends_on"] = json!([first["operation_id"]]);
    next["base"] = json!({"operation_id":first["operation_id"]});
    next["preconditions"] = json!({"title":"first"});
    next["patch"] = json!({"title":"second"});
    let mut reused = first.clone();
    reused["kind"] = json!("task.create");
    let mut unsupported = reused.clone();
    unsupported["kind"] = json!("task.delete");
    unsupported["operation_id"] = json!(uuid::Uuid::new_v4().to_string());
    batch["operations"] = json!([first, next, reused, unsupported]);
    let (status, result) = post(&app, "/v2/sync/push", batch).await;
    assert_eq!(status, 200, "{result}");
    assert_eq!(result["results"][0]["status"], "accepted");
    assert_eq!(result["results"][1]["status"], "accepted", "{result}");
    assert_eq!(result["results"][2]["error_code"], "OPERATION_ID_REUSED");
    assert_eq!(result["results"][3]["status"], "unsupported");
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":original["root"]["id"]}}),
    )
    .await;
    assert_eq!(detail["result"]["root"]["title"], "second");
    assert_eq!(detail["result"]["document_version"]["revision"], 3);
}

#[tokio::test]
async fn sync_push_and_legacy_task_writes_share_the_same_aggregate_lock() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx.clone());
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let request = sync_update(&hello, &device, &original, "phone");
    let lock = ctx
        .task_service
        .aggregate_lock(request["operations"][0]["aggregate_id"].as_str().unwrap())
        .unwrap();
    let guard = lock.lock_owned().await;
    let a = app.clone();
    let sync = tokio::spawn(async move { post(&a, "/v2/sync/push", request).await });
    let a = app.clone();
    let web_request = json!({"tool":"update_task","arguments":{"task_id":original["root"]["id"],"patch":{"title":"web"},"expected_version":original["document_version"]}});
    let web = tokio::spawn(async move { post(&a, "/v1/tools/call", web_request).await });
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    assert!(!sync.is_finished());
    assert!(!web.is_finished());
    drop(guard);
    let (_, sync) = sync.await.unwrap();
    let (_, web) = web.await.unwrap();
    let success = usize::from(sync["results"][0]["status"] == "accepted")
        + usize::from(web["status"] == "success");
    assert_eq!(success, 1, "{sync} {web}");
}

#[tokio::test]
async fn sync_push_accepts_a_valid_batch_larger_than_the_read_endpoint_body_limit() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    let original = task(&app).await;
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let mut request = sync_update(&hello, &device, &original, "unused");
    let mut op = request["operations"][0].clone();
    op["patch"] = json!({"description":"中".repeat(10000)});
    op["preconditions"] = json!({"description":""});
    request["operations"] = json!([op, op, op]);
    assert!(request.to_string().len() > 64 * 1024);
    let (status, result) = post(&app, "/v2/sync/push", request).await;
    assert_eq!(status, 200, "{result}");
    assert!(
        result["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "accepted"),
        "{result}"
    );
    assert_eq!(
        result["results"][0]["receipt"],
        result["results"][2]["receipt"]
    );
}

fn creation_chain() -> Vec<Value> {
    serde_json::from_str(include_str!(
        "../../../../contracts/sync/task-create-vectors.json"
    ))
    .unwrap()
}

async fn push_operations(
    app: &axum::Router,
    hello: &Value,
    device: &str,
    ops: Vec<Value>,
) -> Value {
    let body =
        json!({"protocol":2,"identity":hello["identity"],"device_id":device,"operations":ops});
    let (status, result) = post(app, "/v2/sync/push", body).await;
    assert_eq!(status, 200, "{result}");
    result["results"].clone()
}

#[tokio::test]
async fn sync_create_offline_chain_replays_once_and_reaches_v1_and_a_second_device() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    let device = uuid::Uuid::new_v4().to_string();
    let reader = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    post(&app, "/v2/sync/handshake", handshake(&reader)).await;
    let (_, summary) = post(
        &app,
        "/v2/sync/bootstrap",
        json!({"identity":hello["identity"],"device_id":reader}),
    )
    .await;
    let ops = creation_chain();
    let results = push_operations(&app, &hello, &device, ops.clone()).await;
    for i in 0..3 {
        assert_eq!(results[i]["status"], "accepted", "{results}");
        assert_eq!(
            results[i]["receipt"]["result"]["document_version"]["revision"],
            i + 1
        );
    }
    assert!(hello["capabilities"]
        .as_array()
        .unwrap()
        .contains(&json!("task_creations")));
    assert_eq!(
        results,
        push_operations(&app, &hello, &device, ops.clone()).await
    );
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":ops[1]["entity_id"]}}),
    )
    .await;
    let task = &detail["result"];
    assert_eq!(task["root"]["id"], ops[0]["entity_id"], "{detail}");
    assert_eq!(task["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(task["progress"].as_array().unwrap().len(), 1);
    assert_eq!(task["progress"][0]["id"], ops[2]["entity_id"]);
    assert_eq!(task["progress"][0]["task_id"], ops[1]["entity_id"]);
    assert_eq!(task["progress"][0]["recorded_at"], "2026-12-12T02:00:00Z");
    assert_eq!(task["document_version"]["revision"], 3);
    let (_,delta)=post(&app,"/v2/sync/pull",json!({"identity":hello["identity"],"device_id":reader,"cursor":summary["cursor"],"limit":20})).await;
    let txs = delta["transactions"].as_array().unwrap();
    assert_eq!(txs.len(), 3);
    for (tx, result) in txs.iter().zip(results.as_array().unwrap()) {
        assert_eq!(tx["changes"], result["receipt"]["canonical_changes"]);
    }
}

#[tokio::test]
async fn sync_create_rejects_overwrites_injected_paths_and_wrong_parent_receipts() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let ops = creation_chain();
    let mut clash = ops[0].clone();
    clash["operation_id"] = json!(uuid::Uuid::new_v4());
    clash["patch"]["title"] = json!("不要覆盖");
    let mut extra = ops[0].clone();
    extra["patch"]["storage_path"] = json!("db:short:wrong");
    let mut wrong = ops[2].clone();
    wrong["patch"]["task_id"] = ops[0]["entity_id"].clone();
    let mut bad = ops[2].clone();
    bad["patch"]["percent_after"] = json!(101);
    let mut other = ops[1].clone();
    other["aggregate_id"] = json!("c".repeat(64));
    let results = push_operations(
        &app,
        &hello,
        &device,
        vec![
            ops[1].clone(),
            extra,
            ops[0].clone(),
            clash,
            other,
            ops[1].clone(),
            wrong,
            bad,
            ops[2].clone(),
        ],
    )
    .await;
    assert_eq!(results[0]["error_code"], "DEPENDENCY_PENDING", "{results}");
    for i in [1, 4, 6, 7] {
        assert_eq!(results[i]["status"], "rejected", "{results}");
    }
    for i in [2, 5, 8] {
        assert_eq!(results[i]["status"], "accepted", "{results}");
    }
    assert_eq!(results[3]["status"], "conflict");
    let count: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(
                c.query_row("SELECT COUNT(*) FROM sync_operation_receipts", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(count, 3);
}

#[tokio::test]
async fn sync_create_short_forbids_children_and_progress_and_rolls_back_failed_receipt() {
    use sha2::{Digest, Sha256};
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let mut ops = creation_chain();
    let root = ops[0]["entity_id"].as_str().unwrap().to_string();
    ops[0]["patch"]["kind"] = json!("short");
    let agg = hex::encode(Sha256::digest(format!("db:short:{root}")));
    for op in &mut ops {
        op["aggregate_id"] = json!(agg);
    }
    ops[2]["patch"]["task_id"] = json!(root);
    ops[2]["base"] = ops[1]["base"].clone();
    ops[2]["depends_on"] = ops[1]["depends_on"].clone();
    ctx.db.transaction(|c|{c.execute_batch("CREATE TRIGGER abort_create BEFORE INSERT ON sync_operation_receipts BEGIN SELECT RAISE(ABORT,'injected'); END")?; Ok(())}).unwrap();
    let results = push_operations(&app, &hello, &device, vec![ops[0].clone()]).await;
    assert_eq!(results[0]["status"], "deferred", "{results}");
    ctx.db.transaction(|c|{
        let count:i64=c.query_row("SELECT (SELECT COUNT(*) FROM task_documents)+(SELECT COUNT(*) FROM sync_change_log)+(SELECT COUNT(*) FROM sync_entity_heads)",[],|r|r.get(0))?;
        assert_eq!(count,0);
        c.execute_batch("DROP TRIGGER abort_create")?;
        Ok(())
    }).unwrap();
    let results = push_operations(&app, &hello, &device, ops).await;
    assert_eq!(results[0]["status"], "accepted", "{results}");
    assert_eq!(results[1]["status"], "rejected");
    assert_eq!(results[2]["status"], "rejected");
}

#[tokio::test]
async fn sync_create_merges_siblings_after_a_concurrent_edit_and_keeps_progress_ids_unique() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    crate::tools::handlers::register_all_tools(&ctx.tool_registry, ctx.clone()).await;
    let app = crate::api::router::create_router(ctx);
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let ops = creation_chain();
    let root = ops[0]["entity_id"].clone();
    let mut edit = ops[0].clone();
    edit["operation_id"] = json!(uuid::Uuid::new_v4());
    edit["kind"] = json!("task.update");
    edit["preconditions"] = json!({"title":"准备出行"});
    edit["patch"] = json!({"title":"新标题"});
    edit["base"] = ops[1]["base"].clone();
    edit["depends_on"] = ops[1]["depends_on"].clone();
    let mut sibling = ops[1].clone();
    sibling["operation_id"] = json!(uuid::Uuid::new_v4());
    sibling["entity_id"] = json!(uuid::Uuid::new_v4());
    sibling["base"] = json!({"server_revision":1});
    sibling["depends_on"] = json!([]);
    let mut collision = ops[2].clone();
    collision["operation_id"] = json!(uuid::Uuid::new_v4());
    let mut deleted = ops[2].clone();
    deleted["operation_id"] = json!(uuid::Uuid::new_v4());
    deleted["patch"]["task_id"] = json!(uuid::Uuid::new_v4());
    let mut batch = vec![
        ops[0].clone(),
        edit,
        ops[1].clone(),
        sibling,
        ops[2].clone(),
        collision,
        deleted,
    ];
    let mut future = batch[3].clone();
    future["entity_id"] = json!(uuid::Uuid::new_v4());
    future["operation_id"] = json!(uuid::Uuid::new_v4());
    future["base"] = json!({"server_revision":1000});
    batch.push(future);
    let results = push_operations(&app, &hello, &device, batch).await;
    for i in 0..5 {
        assert_eq!(results[i]["status"], "accepted", "{results}");
    }
    assert_eq!(
        results[2]["receipt"]["result"]["task_id"],
        ops[1]["entity_id"]
    );
    assert_eq!(results[5]["error_code"], "CONFLICT");
    assert_eq!(results[6]["error_code"], "ENTITY_DELETED");
    assert_eq!(results[7]["error_code"], "CONFLICT");
    let (_, detail) = post(
        &app,
        "/v1/tools/call",
        json!({"tool":"get_task","arguments":{"task_id":root}}),
    )
    .await;
    let task = &detail["result"];
    assert_eq!(task["root"]["title"], "新标题");
    assert_eq!(task["tasks"][2]["position"], 1);
    assert_eq!(task["progress"].as_array().unwrap().len(), 1);
    assert_eq!(task["document_version"]["revision"], 5);
}

fn task_action(op: &Value, kind: &str, conditions: Value, patch: Value) -> Value {
    let mut request = op.clone();
    request["operation_id"] = json!(uuid::Uuid::new_v4());
    request["kind"] = json!(kind);
    request["base"] = json!({"server_revision":1});
    request["depends_on"] = json!([]);
    request["preconditions"] = conditions;
    request["patch"] = patch;
    request
}
#[tokio::test]
async fn sync_actions_cascade_checks_tree_and_replays_audit_once() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let ops = creation_chain();
    push_operations(&app, &hello, &device, ops.clone()).await;
    let root = &ops[0];
    let child = &ops[1];
    let tree = json!([
        [root["entity_id"], null, 0, "planned"],
        [child["entity_id"], root["entity_id"], 0, "planned"]
    ]);
    let close = task_action(
        root,
        "task.set_status",
        json!({"status":"planned","closure_note":null,"tree":tree}),
        json!({"status":"completed","closure_note":"完成","cascade":true}),
    );
    let mut stale = close.clone();
    stale["preconditions"]["tree"].as_array_mut().unwrap().pop();
    let mut no_cascade = close.clone();
    no_cascade["patch"]["cascade"] = json!(false);
    no_cascade["preconditions"]
        .as_object_mut()
        .unwrap()
        .remove("tree");
    let archive = task_action(
        root,
        "task.archive",
        json!({"archived":false}),
        json!({"archived":true}),
    );
    let restore = task_action(
        root,
        "task.archive",
        json!({"archived":true}),
        json!({"archived":false}),
    );
    let reopen = task_action(
        root,
        "task.set_status",
        json!({"status":"completed","closure_note":"完成"}),
        json!({"status":"planned","cascade":false}),
    );
    let mut wrong = close.clone();
    wrong["operation_id"] = json!(uuid::Uuid::new_v4());
    let batch = vec![
        stale,
        no_cascade,
        close.clone(),
        close,
        wrong,
        archive,
        restore,
        reopen,
    ];
    let result = push_operations(&app, &hello, &device, batch).await;
    assert_eq!(result[0]["status"], "conflict", "{result}");
    assert_eq!(result[1]["status"], "rejected");
    assert_eq!(result[2]["status"], "accepted", "{result}");
    assert_eq!(result[2], result[3]);
    assert_eq!(result[4]["status"], "conflict");
    for i in [5, 6, 7] {
        assert_eq!(result[i]["status"], "accepted", "{result}");
    }
    let audits: i64 = ctx
        .db
        .with_connection(|c| {
            Ok(c.query_row("SELECT COUNT(*) FROM task_audit_events", [], |r| r.get(0))?)
        })
        .unwrap();
    assert_eq!(audits, 5);
    let detail = ctx
        .task_service
        .get_task(uuid::Uuid::parse_str(root["entity_id"].as_str().unwrap()).unwrap())
        .await
        .unwrap();
    assert!(detail.root.archived_at.is_none());
    assert_eq!(detail.root.status.as_str(), "planned");
    assert_eq!(detail.tasks[1].status.as_str(), "completed");
    assert!(detail
        .audit
        .iter()
        .any(|a| a.id.to_string() == result[2]["operation_id"]));
}

#[tokio::test]
async fn sync_actions_move_rejects_cycles_and_stale_order() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx);
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let ops = creation_chain();
    let root = &ops[0];
    let child = &ops[1];
    let mut sibling = child.clone();
    sibling["operation_id"] = json!(uuid::Uuid::new_v4());
    sibling["entity_id"] = json!("22345678-1234-4678-9123-000000000003");
    push_operations(
        &app,
        &hello,
        &device,
        vec![root.clone(), child.clone(), sibling.clone()],
    )
    .await;
    let tree = json!([
        [root["entity_id"], null, 0, "planned"],
        [child["entity_id"], root["entity_id"], 0, "planned"],
        [sibling["entity_id"], root["entity_id"], 1, "planned"]
    ]);
    let move_op = task_action(
        child,
        "task.move",
        json!({"tree":tree}),
        json!({"new_parent_id":sibling["entity_id"],"position":0}),
    );
    let mut stale = move_op.clone();
    stale["operation_id"] = json!(uuid::Uuid::new_v4());
    let mut next = tree.clone();
    next[1][1] = sibling["entity_id"].clone();
    next[2][2] = json!(0);
    let cycle = task_action(
        &sibling,
        "task.move",
        json!({"tree":next}),
        json!({"new_parent_id":child["entity_id"],"position":0}),
    );
    let result = push_operations(&app, &hello, &device, vec![move_op, stale, cycle]).await;
    assert_eq!(result[0]["status"], "accepted", "{result}");
    assert_eq!(result[1]["status"], "conflict");
    assert_eq!(result[2]["status"], "rejected");
}

#[tokio::test]
async fn sync_files_verify_identity_digest_ownership_replay_and_delete() {
    use sha2::{Digest, Sha256};
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let ops = creation_chain();
    push_operations(&app, &hello, &device, ops.clone()).await;
    let session = format!(
        "dataset_id={}&generation={}&device_id={device}",
        hello["identity"]["dataset_id"].as_str().unwrap(),
        hello["identity"]["generation"].as_str().unwrap()
    );
    let digest = hex::encode(Sha256::digest(b"verified"));
    let id = uuid::Uuid::new_v4().to_string();
    let task = ops[1]["entity_id"].as_str().unwrap();
    let progress = ops[2]["entity_id"].as_str().unwrap();
    let path = format!(
        "/v2/sync/task-files/{id}?{session}&task_id={task}&progress_id={progress}&sha256={digest}"
    );
    let split_id = uuid::Uuid::new_v4().to_string();
    let split = path.replace(&format!("{id}?"), &format!("{split_id}/chunks?"))
        + "&size=8&filename=sample.txt";
    for (start, bytes, next) in [
        (0, "ver", 3),
        (0, "ver", 3),
        (0, "", 3),
        (3, "ified", 8),
        (0, "", 8),
    ] {
        let reply = app
            .clone()
            .oneshot(
                Request::post(format!("{split}&offset={start}"))
                    .body(Body::from(bytes))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(reply.status(), 200);
        let state: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(state["offset"], next);
        assert_eq!(state["item"].is_null(), next != 8);
    }
    let reply = app
        .clone()
        .oneshot(
            Request::get(format!("{split}&offset=3"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(reply.status(), 206);
    assert_eq!(
        &to_bytes(reply.into_body(), 4096).await.unwrap()[..],
        b"ified"
    );
    let erase = path.replace(&id, &split_id);
    assert_eq!(
        app.clone()
            .oneshot(Request::delete(erase).body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status(),
        204
    );
    let upload = |url: &str| {
        Request::post(url).header("content-type","multipart/form-data; boundary=boundary").body(Body::from("--boundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"test.txt\"\r\nContent-Type: application/octet-stream\r\n\r\nverified\r\n--boundary--\r\n")).unwrap()
    };
    let request = |method: &str, path: &str| {
        Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap()
    };
    for bad in [
        path.replace(task, ops[0]["entity_id"].as_str().unwrap()),
        path.replace(&device, &uuid::Uuid::new_v4().to_string()),
        path.replace(&digest, &"0".repeat(64)),
    ] {
        assert!(!app
            .clone()
            .oneshot(upload(&bad))
            .await
            .unwrap()
            .status()
            .is_success());
    }
    for _ in 0..2 {
        let response = app.clone().oneshot(upload(&path)).await.unwrap();
        assert_eq!(response.status(), 200);
    }
    let list = format!("/v2/sync/task-files?{session}");
    let response = app.clone().oneshot(request("GET", &list)).await.unwrap();
    let page: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["sha256"], digest);
    assert_eq!(page["items"][0]["id"], id);
    let legacy = crate::infra::task_attachments::TaskAttachmentStore::new(ctx.db.clone());
    assert_eq!(legacy.list(task, Some(progress)).unwrap().len(), 1);
    let response = app.clone().oneshot(request("GET", &path)).await.unwrap();
    assert_eq!(
        &to_bytes(response.into_body(), 4096).await.unwrap()[..],
        b"verified"
    );
    assert!(!app
        .clone()
        .oneshot(request("DELETE", &path.replace(&digest, &"0".repeat(64))))
        .await
        .unwrap()
        .status()
        .is_success());
    for _ in 0..2 {
        assert!(app
            .clone()
            .oneshot(request("DELETE", &path))
            .await
            .unwrap()
            .status()
            .is_success());
    }
    assert!(!app
        .clone()
        .oneshot(upload(&path))
        .await
        .unwrap()
        .status()
        .is_success());
    assert!(legacy.list(task, Some(progress)).unwrap().is_empty());
    let cancelled = path.replace(&id, &uuid::Uuid::new_v4().to_string());
    assert_eq!(
        app.clone()
            .oneshot(request("DELETE", &cancelled))
            .await
            .unwrap()
            .status(),
        204
    );
    assert!(!app
        .clone()
        .oneshot(upload(&cancelled))
        .await
        .unwrap()
        .status()
        .is_success());
    // Existing mobile and web clients share the same file inventory.
    let old = format!("/v1/tasks/{task}/attachments?progress_id={progress}");
    assert_eq!(
        app.clone().oneshot(upload(&old)).await.unwrap().status(),
        200
    );
    let response = app.clone().oneshot(request("GET", &list)).await.unwrap();
    let page: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(page["items"][0]["sha256"], digest);
    let old_id = page["items"][0]["id"].as_str().unwrap();
    assert_eq!(
        app.clone()
            .oneshot(request(
                "DELETE",
                &format!("/v1/tasks/attachments/{old_id}")
            ))
            .await
            .unwrap()
            .status(),
        204
    );
    assert_eq!(
        app.clone()
            .oneshot(request("DELETE", &path.replace(&id, old_id)))
            .await
            .unwrap()
            .status(),
        204
    );
}

#[tokio::test]
async fn sync_memos_preserve_time_merge_v1_edits_and_never_resurrect() {
    use crate::models::timeline::MemoCreateRequest;
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let page =
        |after: Value| json!({"identity":hello["identity"],"device_id":device,"after":after});
    let id = uuid::Uuid::new_v4().to_string();
    let mut op = json!({"operation_id":uuid::Uuid::new_v4(),"kind":"memo.create","entity_id":id,"aggregate_id":format!("memo:{id}"),"base":null,"depends_on":[],"preconditions":{},"client_time":"2026-01-02T01:00:00+08:00","patch":{"content":"a\nb\nc","tags":[],"images":[],"date":"2026-01-02"}});
    let saved = push_operations(&app, &hello, &device, vec![op.clone()]).await;
    assert_eq!(saved[0]["status"], "accepted", "{saved}");
    assert_eq!(
        push_operations(&app, &hello, &device, vec![op.clone()]).await,
        saved
    );
    let (_, first) = post(&app, "/v2/sync/memos", page(json!("0"))).await;
    assert_eq!(first["changes"][0]["payload"]["date"], "2026-01-02");
    assert_eq!(
        ctx.memo_manager
            .get_memo(&id)
            .unwrap()
            .timestamp
            .to_rfc3339(),
        "2026-01-01T17:00:00+00:00"
    );
    ctx.memo_manager
        .update_memo(
            &id,
            1,
            MemoCreateRequest {
                content: "A\nb\nc".into(),
                tags: vec!["web".into()],
                images: vec![],
            },
        )
        .await
        .unwrap();
    op["operation_id"] = json!(uuid::Uuid::new_v4());
    op["kind"] = json!("memo.update");
    op["base"] = json!({"server_revision":1});
    op["patch"] = json!({"content":"a\nb\nC","tags":[],"images":[]});
    let merged = push_operations(&app, &hello, &device, vec![op.clone()]).await;
    assert_eq!(merged[0]["status"], "accepted", "{merged}");
    let memo = ctx.memo_manager.get_memo(&id).unwrap();
    assert_eq!(memo.content, "A\nb\nC");
    assert_eq!(memo.tags, ["web"]);
    op["kind"] = json!("memo.delete");
    op["patch"] = json!({});
    op["operation_id"] = json!(uuid::Uuid::new_v4());
    assert_eq!(
        push_operations(&app, &hello, &device, vec![op.clone()]).await[0]["status"],
        "conflict"
    );
    ctx.memo_manager.delete_memo(&id, 3).await.unwrap();
    let (_, last) = post(&app, "/v2/sync/memos", page(first["next_cursor"].clone())).await;
    assert_eq!(last["changes"][0]["deleted"], true);
    assert_eq!(last["changes"].as_array().unwrap().len(), 1);
    assert_eq!(
        push_operations(&app, &hello, &device, vec![op]).await[0]["error_code"],
        "ENTITY_DELETED"
    );
}

#[tokio::test]
async fn sync_memos_paging_resumes_after_v1_changes_without_stale_duplicates() {
    use crate::models::timeline::MemoCreateRequest;
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let page =
        |after: Value| json!({"identity":hello["identity"],"device_id":device,"after":after});
    let mut ids = vec![];
    for n in 0..52 {
        let memo = ctx
            .memo_manager
            .create_memo(MemoCreateRequest {
                content: n.to_string(),
                images: vec![],
                tags: vec![],
            })
            .await
            .unwrap();
        ids.push(memo.id);
    }
    let (_, first) = post(&app, "/v2/sync/memos", page(json!("0"))).await;
    assert_eq!(first["changes"].as_array().unwrap().len(), 50);
    assert_eq!(first["has_more"], true);
    ctx.memo_manager.delete_memo(&ids[50], 1).await.unwrap();
    ctx.memo_manager
        .update_memo(
            &ids[0],
            1,
            MemoCreateRequest {
                content: "updated".into(),
                images: vec![],
                tags: vec![],
            },
        )
        .await
        .unwrap();
    let (_, next) = post(&app, "/v2/sync/memos", page(first["next_cursor"].clone())).await;
    assert_eq!(next["changes"].as_array().unwrap().len(), 3);
    assert_eq!(next["changes"][1]["deleted"], true);
    assert_eq!(next["changes"][2]["payload"]["content"], "updated");
    assert_eq!(next["has_more"], false);
    let (_, empty) = post(&app, "/v2/sync/memos", page(next["next_cursor"].clone())).await;
    assert_eq!(empty["changes"], json!([]));
    assert_eq!(empty["next_cursor"], next["next_cursor"]);
    let mut foreign = page(json!("0"));
    foreign["identity"]["generation"] = json!(uuid::Uuid::new_v4());
    assert_ne!(post(&app, "/v2/sync/memos", foreign).await.0, 200);
}

#[tokio::test]
async fn sync_reader_device_positions_are_causal_and_legacy_edits_survive() {
    let (ctx, _dir, _) = crate::AppContext::for_test();
    ctx.db.with_connection(|c|{
        c.execute("INSERT INTO reader_books(id,path,kind,name,added_at) VALUES ('test-book','/read','folder','read',1)",[])?;
        Ok(())
    }).unwrap();
    let app = crate::api::router::create_router(ctx.clone());
    let a = uuid::Uuid::new_v4().to_string();
    let b = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&a)).await;
    post(&app, "/v2/sync/handshake", handshake(&b)).await;
    let pos = |device: &str, n: i64, seen: i64, page: i64| {
        json!({
            "kind":"reader.position.record","operation_id":uuid::Uuid::new_v4().to_string(),
            "entity_id":format!("{device}:test-book"),"aggregate_id":"position:test-book",
            "base":null,"depends_on":[],"preconditions":{},"client_time":"2026-12-10T10:00:00Z",
            "patch":{"device_id":device,"device_seq":n,"observed":seen,"book_id":"test-book","session_id":uuid::Uuid::new_v4().to_string(),
                "file":"/read/x.pdf","progress":{"kind":"pdf","position":page,"updatedAt":1,"pageCount":100}}
        })
    };
    let current = || {
        ctx.db.with_connection(|c|Ok(c.query_row("SELECT json_extract(progress_json,'$.position') FROM reader_books WHERE id='test-book'",[],|r|r.get::<_,f64>(0))?)).unwrap()
    };
    let first = pos(&a, 1, 0, 84);
    let reply = push_operations(&app, &hello, &a, vec![first.clone()]).await;
    assert_eq!(reply[0]["status"], "accepted", "{reply}");
    assert_eq!(reply, push_operations(&app, &hello, &a, vec![first]).await);
    let result = push_operations(&app, &hello, &b, vec![pos(&b, 1, 0, 10)]).await;
    assert_eq!(result[0]["status"], "accepted", "{result}");
    assert_eq!(current(), 84.);
    let req = json!({"identity":hello["identity"],"device_id":b,"after":"0"});
    let (_, feed) = post(&app, "/v2/sync/reader", req.clone()).await;
    assert_eq!(feed["changes"].as_array().unwrap().len(), 2, "{feed}");
    let seen = feed["next_cursor"].as_str().unwrap().parse().unwrap();
    let results = push_operations(
        &app,
        &hello,
        &b,
        vec![
            pos(&b, 2, seen, 3),
            pos(&b, 1, seen, 73),
            pos(&a, 3, seen, 24),
        ],
    )
    .await;
    assert_eq!(results[0]["status"], "accepted");
    assert_eq!(results[1]["status"], "conflict");
    assert_eq!(results[2]["status"], "rejected");
    assert_eq!(current(), 3.);
    ctx.db.with_connection(|c|{
        c.execute("UPDATE reader_books SET progress_json=json_set(progress_json,'$.position',20,'$.byFile.\"/read/x.pdf\".position',20) WHERE id='test-book'",[])?;
        Ok(())
    }).unwrap();
    let (_, feed) = post(&app, "/v2/sync/reader", req).await;
    assert_eq!(
        feed["changes"][2]["payload"]["device_id"], "legacy",
        "{feed}"
    );
    assert_eq!(feed["changes"][2]["payload"]["progress"]["position"], 20);
    push_operations(&app, &hello, &b, vec![pos(&b, 3, seen, 5)]).await;
    assert_eq!(current(), 20.);
}

#[tokio::test]
async fn shelf_versions_guard_full_saves_and_merge_independent_fields() {
    use crate::infra::book_wiki_store::BookWikiStore;
    let (ctx, _dir, _) = crate::AppContext::for_test();
    let store = BookWikiStore::new(ctx.db.clone());
    let app = crate::api::router::create_router(ctx.clone());
    let device = uuid::Uuid::new_v4().to_string();
    let (_, hello) = post(&app, "/v2/sync/handshake", handshake(&device)).await;
    let book = serde_json::from_value(
        json!({"id":"one","kind":"folder","path":"/read","name":"A","addedAt":10}),
    )
    .unwrap();
    let (_, initial) = store.save_versioned_shelf(&[book], Some("0")).unwrap();
    let (mut books, version) = store.versioned_shelf().unwrap();
    assert_eq!(initial, version);
    assert_eq!(
        store
            .save_versioned_shelf(&books, Some(&version))
            .unwrap()
            .1,
        initial
    );
    let req = json!({"identity":hello["identity"],"device_id":device,"after":"0"});
    let (_, feed) = post(&app, "/v2/sync/shelf", req).await;
    let rev = feed["changes"][0]["revision"].clone();
    assert_eq!(rev.to_string(), initial);
    books[0].category = "分类".into();
    store.save_versioned_shelf(&books, Some(&version)).unwrap();
    assert!(store.save_versioned_shelf(&[], Some(&version)).is_err());
    let op = |name: &str| {
        json!({"operation_id":uuid::Uuid::new_v4().to_string(),"kind":"reader.book.update","entity_id":"one","aggregate_id":"book:one",
        "base":{"server_revision":rev},"depends_on":[],"client_time":"2026-12-13T00:00:00Z",
        "preconditions":{"name":"A","path":"/read","kind":"folder"},"patch":{"name":name}})
    };
    let edit = op("B");
    let mut bad = op("bad");
    bad["patch"] = json!({"path":"/other"});
    let results = push_operations(
        &app,
        &hello,
        &device,
        vec![edit.clone(), edit, op("C"), bad],
    )
    .await;
    assert_eq!(results[0]["status"], "accepted", "{results}");
    assert_eq!(results[0], results[1]);
    assert_eq!(results[2]["status"], "conflict");
    assert_eq!(results[3]["status"], "rejected");
    let (books, version) = store.versioned_shelf().unwrap();
    assert_eq!(books[0].name, "B");
    assert_eq!(books[0].category, "分类");
    let mut remove = op("ignored");
    remove["kind"] = json!("reader.book.remove");
    remove["patch"] = json!({});
    remove["preconditions"] =
        json!({"path":"/read","kind":"folder","name":"A","category":"","description":""});
    assert_eq!(
        push_operations(&app, &hello, &device, vec![remove]).await[0]["status"],
        "conflict"
    );
    store.save_versioned_shelf(&[], Some(&version)).unwrap();
    store.save_versioned_shelf(&books, None).unwrap();
    let mut stale = op("after");
    stale["base"] = json!({"server_revision":version.parse::<i64>().unwrap()});
    stale["preconditions"]["name"] = json!("B");
    assert_eq!(
        push_operations(&app, &hello, &device, vec![stale]).await[0]["status"],
        "conflict"
    );
}
